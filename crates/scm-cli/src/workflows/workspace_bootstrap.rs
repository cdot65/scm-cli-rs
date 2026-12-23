//! `scm workflows workspace-bootstrap`: a scope, a workspace, the binding of both, and roles on the scope.
//!
//! The SDK makes the first three in its own order and deletes a scope that it made if the workspace is surely
//! refused. The roles come after that, one by one, so that one that fails does not keep the others back.

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::airs::gateway::{
    ProvisionCleanup, ProvisionScopeState, ProvisionStage, ProvisionWorkspaceState,
    WorkspaceProvisionOptions, WorkspaceProvisionRecovery, WorkspaceProvisionRequest,
    WorkspaceServiceClient, WorkspaceServiceListOptions,
};
use scm_sdk::shared::iam::{IamClient, generate_workspace_scope_name, validate_scope_name};
use scm_sdk::{ErrorKind, RequestOptions, Session};
use serde_json::Value;

use super::steps::{self, Outcome, Step};
use crate::airs::LIMITS;
use crate::cli::Globals;
use crate::connection::{Connection, OPERATION_TIME, under};
use crate::error::{Error, explain};
use crate::output::Output;
use crate::resource::{IdForm, More, is_plain, read_while};
use crate::shell::{flag, quoted};
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};
use crate::{flags, iam, runtime, terminal};

pub(super) const NAME: &str = "workspace-bootstrap";

const NOTHING: &str = "nothing changed";

/// Follows commands that give a role, which fail if an answer was lost and the service did act.
const ROLE_IS_THERE: &str =
    ". If `assign` fails with HTTP 409, the role is there already and needs nothing more";

pub(super) fn command() -> Command {
    Command::new(NAME)
        .about("Set up a new AIRS workspace with its scope and the roles on it")
        .args([
            text("workspace-name", "NAME", "The name of the new workspace").required(true),
            text("description", "TEXT", "What the workspace and a new scope are for"),
            text(
                "scope-name",
                "SCOPE",
                "The name of the scope [default: made from the name of the workspace, with a random end]",
            ),
            Arg::new("existing-scope")
                .long("existing-scope")
                .action(ArgAction::SetTrue)
                .requires("scope-name")
                .help("Use the scope of `--scope-name`, which is there already"),
            text(
                "assign",
                "PRINCIPAL:ROLE",
                "Give this user or service account this role on the scope; repeat it for more",
            )
            .action(ArgAction::Append),
            text(
                "assign-self",
                "ROLE",
                "Give the service account of the registered tenant this role on the scope",
            ),
            flags::dry_run(),
        ])
        .after_help(
            "It makes a scope, makes the workspace, binds the workspace to the scope, and then gives the roles one \
             by one. Before the first change it looks whether the names are free and the roles exist, and stops if \
             it may not read that. A workspace cannot be deleted, so try it with `--dry-run` first.\n\n\
             PRINCIPAL is the email address of a user or the client ID of a service account. ROLE is the name of a \
             role, or <name>:<TSG ID> for a custom role. The role begins after the last colon, or after the one \
             before it if the last part is a TSG ID, which has only digits. So a principal may have colons too.\n\n\
             Without `--assign` and `--assign-self` nobody gets a role on the scope, and that includes the service \
             account that makes it. A new workspace can then only be used with a role at the root of the tenant. \
             An existing scope keeps its other bindings, and the roles on it then hold for the new workspace \
             too.\n\n\
             IAM has no way to add a binding alone, so `scm` reads the scope and sends it back as a whole. If \
             somebody else changes the same scope at the same time, one of the two changes can be lost.\n\n\
             The report has a row for each step. If not all are done, the error says what is there or may be \
             there, with the commands that finish or undo it. If nothing was left behind, it has no commands: \
             start again when the cause is gone. A new workspace can be `pending` for a while, and the AI Gateway \
             may list it only later. The command does not wait for that.",
        )
}

/// A flag whose value is on one line, with nothing in it that cannot be seen. So the commands in messages can
/// repeat it.
fn text(name: &'static str, value: &'static str, help: &'static str) -> Arg {
    let parse = |text: &str| {
        let is_visible = is_plain(text) && terminal::escape(text) == text;
        // Clap's text is never shown.
        is_visible.then(|| text.to_owned()).ok_or("not a value")
    };
    Arg::new(name)
        .long(name)
        .value_name(value)
        .value_parser(parse)
        .help(help)
}

/// What was typed.
struct Plan {
    name: String,
    description: Option<String>,
    scope: Option<String>,
    existing: bool,
    assignments: Vec<Assignment>,
    /// For the service account of the registered tenant, whose client ID is not known at first.
    own_role: Option<Role>,
}

struct Assignment {
    principal: String,
    role: Role,
    /// Its flag.
    from: &'static str,
}

struct Role {
    /// As a policy names it.
    text: String,
    /// The name and the TSG ID of a custom one.
    custom: Option<(String, String)>,
}

impl Role {
    /// `text` can have something else in front, which comes first in the answer.
    fn split(text: &str) -> Option<(Option<&str>, Self)> {
        let is_name = |name: &str| validate_scope_name(name).is_ok() && !is_tsg_id(name);
        let (rest, last) = parts(text);
        if !is_tsg_id(last) {
            let role = Self {
                text: last.into(),
                custom: None,
            };
            return is_name(last).then_some((rest, role));
        }
        let (rest, name) = parts(rest?);
        let role = Self {
            text: format!("{name}:{last}"),
            custom: Some((name.into(), last.into())),
        };
        is_name(name).then_some((rest, role))
    }
}

/// What is before the last colon, if there is one, and what is after it.
fn parts(text: &str) -> (Option<&str>, &str) {
    match text.rsplit_once(':') {
        Some((before, after)) => (Some(before), after),
        None => (None, text),
    }
}

fn is_tsg_id(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

impl Plan {
    fn read(matches: &ArgMatches) -> Result<Self, Error> {
        let get = |name: &str| matches.get_one::<String>(name).cloned();
        let mut plan = Self {
            name: get("workspace-name").unwrap_or_default(),
            description: get("description"),
            scope: get("scope-name"),
            existing: matches.get_flag("existing-scope"),
            assignments: Vec::new(),
            own_role: None,
        };
        for (field, most) in LIMITS {
            let (flag, text) = match *field {
                "name" => ("--workspace-name", Some(&plan.name)),
                "description" => ("--description", plan.description.as_ref()),
                _ => ("--scope-name", plan.scope.as_ref()),
            };
            if text.is_some_and(|text| text.chars().count() > *most) {
                let message = format!("`{flag}` must have at most {most} characters");
                return Err(Error::Usage(message));
            }
        }
        if let Some(scope) = &plan.scope
            && validate_scope_name(scope).is_err()
        {
            return Err(Error::Usage(
                "`--scope-name` must start with a letter, a digit or `_`, and have only letters, digits, `_`, `.` \
                 and `-`"
                    .into(),
            ));
        }
        // So that a dry run finds a name that is too long. The one that counts is made later.
        plan.scope_name()?;
        plan.read_roles(matches)?;
        Ok(plan)
    }

    /// The name that the scope gets, which is another one each time unless it was typed.
    fn scope_name(&self) -> Result<String, Error> {
        if let Some(scope) = &self.scope {
            return Ok(scope.clone());
        }
        let name = generate_workspace_scope_name(&self.name)?;
        let mut limits = LIMITS.iter();
        if limits.any(|(field, most)| *field == "scope_name" && name.len() > *most) {
            return Err(Error::Usage(
                "the name of the workspace is too long to make the name of a scope from it; give one with \
                 `--scope-name`"
                    .into(),
            ));
        }
        Ok(name)
    }

    /// Takes the roles that were typed. That of `--assign-self` waits for [`Self::with_own`].
    fn read_roles(&mut self, matches: &ArgMatches) -> Result<(), Error> {
        for typed in matches.get_many::<String>("assign").into_iter().flatten() {
            let split = Role::split(typed).and_then(|(principal, role)| {
                let principal = principal.filter(|principal| is_plain(principal))?;
                Some((principal.to_owned(), role))
            });
            let Some((principal, role)) = split else {
                return Err(Error::Usage(
                    "`--assign` takes PRINCIPAL:ROLE. The role is the name of a role, or <name>:<TSG ID> for a \
                     custom role, and its name has only letters, digits, `_`, `.` and `-`. Everything before the \
                     role is the principal"
                        .into(),
                ));
            };
            self.assign(principal, role, "--assign")?;
        }
        if let Some(typed) = matches.get_one::<String>("assign-self") {
            let Some((None, role)) = Role::split(typed) else {
                return Err(Error::Usage(
                    "`--assign-self` takes the name of a role, or <name>:<TSG ID> for a custom role, and nothing \
                     else"
                        .into(),
                ));
            };
            self.own_role = Some(role);
        }
        Ok(())
    }

    /// `own` is the client ID of the registered tenant.
    fn with_own(mut self, own: &str) -> Result<Self, Error> {
        if let Some(role) = self.own_role.take() {
            self.assign(own.into(), role, "--assign-self")?;
        }
        Ok(self)
    }

    fn assign(&mut self, principal: String, role: Role, from: &'static str) -> Result<(), Error> {
        let is_same =
            |other: &Assignment| other.principal == principal && other.role.text == role.text;
        if self.assignments.iter().any(is_same) {
            let message = "the same principal gets the same role twice";
            return Err(Error::Usage(message.into()));
        }
        self.assignments.push(Assignment {
            principal,
            role,
            from,
        });
        Ok(())
    }

    /// Every step, before one is done.
    fn steps(&self, scope: Option<&str>, outcome: Outcome) -> Vec<Step> {
        let first = match scope {
            Some(scope) => Step::new(format!("the scope {scope}"), outcome),
            None => Step::new("a new scope", outcome)
                .with("its name is chosen when it is made, and ends in random characters"),
        };
        let mut steps = vec![
            first,
            Step::new(format!("the workspace {}", self.name), outcome),
            Step::new("the binding of the workspace to the scope", outcome),
        ];
        if self.existing {
            steps[0].outcome = Outcome::AlreadyThere;
        }
        steps.extend(self.assignments.iter().map(|assignment| {
            let (role, principal) = (&assignment.role.text, &assignment.principal);
            Step::new(format!("the role {role} for {principal}"), outcome)
        }));
        steps
    }
}

/// The clients of the two services.
struct Clients {
    workspaces: WorkspaceServiceClient,
    iam: IamClient,
}

impl Clients {
    fn new(tenant: &Tenant, session: Session) -> Result<Self, Error> {
        let sase = Connection::new(tenant, session)?.client(Service::Sase)?;
        let iam = under(&sase, "/iam/v1")?;
        let workspaces = WorkspaceServiceClient::new(under(&sase, "/airs/workspace/v1")?)?;
        Ok(Self {
            workspaces: workspaces.with_iam_endpoint(iam.endpoint().clone())?,
            iam: IamClient::new(iam)?,
        })
    }
}

/// What is there after the changes.
struct Report {
    scope: String,
    steps: Vec<Step>,
    /// The UUID of the new workspace, and its status.
    workspace: Option<(String, String)>,
    /// The scope was made, and then deleted again.
    is_scope_deleted: bool,
}

const SCOPE: usize = 0;
const WORKSPACE: usize = 1;
const BINDING: usize = 2;
const ROLES: usize = 3;

pub(super) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let plan = Plan::read(matches)?;
    let tenant = Tenant::for_command(program, &globals)?;
    let plan = plan.with_own(tenant.client_id())?;
    let commands = Commands {
        program,
        tenant: tenant.name().to_string(),
    };
    let is_dry = matches.get_flag("dry-run");
    let mut unchecked = Vec::new();
    let mut report = None;
    let result = runtime::block_on(|session| async {
        let clients = Clients::new(&tenant, session)?;
        unchecked = check(&clients, &plan, tenant.tsg_id(), &commands).await?;
        if !is_dry {
            report = Some(carry_out(&clients, &plan).await?);
        }
        Ok(())
    });
    if let Some(report) = report {
        return conclude(&output, &plan, &commands, &report, result);
    }
    result?;
    let mut steps = plan.steps(plan.scope.as_deref(), Outcome::WouldDo);
    for index in unchecked {
        let detail = "the role is of another tenant, so whether it exists was not checked";
        steps[ROLES + index].detail = Some(detail.into());
    }
    output.status(
        "dry run: would set up the workspace in these steps; nothing changed. A workspace cannot be deleted",
    );
    steps::show(&output, &steps)
}

/// Looks for everything that would stop the workflow. Returns which roles could not be looked up.
async fn check(
    clients: &Clients,
    plan: &Plan,
    tsg_id: &str,
    commands: &Commands,
) -> Result<Vec<usize>, Error> {
    let unread = |what: &str, error: &scm_sdk::Error| {
        Error::Operational(format!(
            "{NOTHING}, because {what} could not be read: {}",
            explain(error)
        ))
    };
    let refused = |why: &str| Error::Operational(format!("{why}; {NOTHING}"));

    let same = workspaces_named(&clients.workspaces, &plan.name).await?;
    if !same.is_empty() {
        return Err(commands.finish_existing(clients, plan, &same).await);
    }
    if let Some(name) = &plan.scope {
        match (clients.iam.scopes().get(name, None).await, plan.existing) {
            (Ok(scope), true) => {
                let scope = serde_json::to_value(scope);
                let scope = scope.map_err(|_| scm_sdk::Error::new(ErrorKind::Decode))?;
                iam::refuse_lost_fields(&scope)?;
            }
            (Ok(_), false) => {
                return Err(refused(
                    "a scope with the name of `--scope-name` is there already; add `--existing-scope` to use it, or \
                     give another name",
                ));
            }
            (Err(error), true) if error.status() == Some(404) => {
                return Err(refused(
                    "there is no scope with the name of `--scope-name`; leave out `--existing-scope` to make it",
                ));
            }
            (Err(error), false) if error.status() == Some(404) => {}
            (Err(error), _) => return Err(unread("the scope", &error)),
        }
    }
    let mut unchecked = Vec::new();
    let mut found: Vec<&str> = Vec::new();
    for (index, Assignment { role, from, .. }) in plan.assignments.iter().enumerate() {
        if found.contains(&role.text.as_str()) {
            continue;
        }
        let answer = match &role.custom {
            Some((_, owner)) if owner != tsg_id => {
                unchecked.push(index);
                continue;
            }
            Some((name, _)) => clients.iam.custom_roles().get(name, None).await.map(drop),
            None => clients.iam.roles().get(&role.text, None).await.map(drop),
        };
        match answer {
            Ok(()) => found.push(&role.text),
            Err(error) if error.status() == Some(404) => {
                let kind = if role.custom.is_some() {
                    "the tenant has no custom role with that name"
                } else {
                    "there is no built-in role with that name, and a custom role is written <name>:<TSG ID>"
                };
                return Err(refused(&format!(
                    "`{from}` names the role {}, but {kind}",
                    role.text
                )));
            }
            Err(error) => return Err(unread("a role", &error)),
        }
    }
    Ok(unchecked)
}

/// Every workspace with exactly this name.
async fn workspaces_named(
    client: &WorkspaceServiceClient,
    name: &str,
) -> Result<Vec<Value>, Error> {
    let mut same = Vec::new();
    let exact = name.to_owned();
    let read = read_while(
        client.clone(),
        100,
        "/id",
        &[],
        async move |client: WorkspaceServiceClient, size, offset| {
            let mut options = WorkspaceServiceListOptions::default();
            options.limit = Some(size);
            options.offset = Some(offset);
            options.exact_name = Some(exact.clone());
            let page = client.list(&options, None).await?;
            let total = page.total_count.as_u64();
            let total = total.ok_or_else(|| scm_sdk::Error::new(ErrorKind::Decode))?;
            Ok((page.workspaces, More::Total(total)))
        },
        async |page| {
            same.extend(page.iter().filter(|one| one["name"] == name).cloned());
            Ok(false)
        },
    );
    read.await
        .map_err(|error| match error.before_the_change(NOTHING) {
            Error::Operational(why) if !why.ends_with(NOTHING) => Error::Operational(format!(
                "{NOTHING}, because the workspaces could not be read: {why}"
            )),
            other => other,
        })?;
    Ok(same)
}

/// Fails only if nothing was sent.
async fn carry_out(clients: &Clients, plan: &Plan) -> Result<Report, Error> {
    let scope = plan.scope_name()?;
    let mut request = WorkspaceProvisionRequest::new(&plan.name).with_scope_name(&scope);
    if let Some(description) = &plan.description {
        request = request.with_description(description);
    }
    let options = WorkspaceProvisionOptions::new().with_existing_scope(plan.existing);
    // One deadline is for all of it. With an existing scope or without, these are at most four requests.
    let time = RequestOptions::with_timeout(4 * OPERATION_TIME)?;
    let answer = clients
        .workspaces
        .provision(&request, &options, Some(&time));
    let mut report = Report {
        steps: plan.steps(Some(&scope), Outcome::NotTried),
        scope,
        workspace: None,
        is_scope_deleted: false,
    };
    match answer.await {
        Ok(result) => {
            for step in &mut report.steps[SCOPE..=BINDING] {
                if step.outcome == Outcome::NotTried {
                    step.outcome = Outcome::Done;
                }
            }
            report.has_workspace(&serde_json::to_value(result.workspace).unwrap_or_default());
        }
        Err(error) => {
            let (error, recovery) = error.into_parts();
            if recovery.stage == ProvisionStage::Preflight {
                return Err(Error::Operational(format!(
                    "{NOTHING}: {}",
                    explain(&error)
                )));
            }
            report.stopped(error, recovery);
            return Ok(report);
        }
    }
    let policies = clients.iam.access_policies();
    for (
        Assignment {
            principal, role, ..
        },
        step,
    ) in plan.assignments.iter().zip(&mut report.steps[ROLES..])
    {
        let answer = policies.assign_scope(principal, &role.text, &report.scope, None);
        match answer.await {
            Ok(_) => step.outcome = Outcome::Done,
            // The principal has the role on the scope.
            Err(error) if error.status() == Some(409) => step.outcome = Outcome::AlreadyThere,
            Err(error) => step.fail(error),
        }
    }
    Ok(report)
}

impl Report {
    fn has_workspace(&mut self, workspace: &Value) {
        let text = |field: &str| workspace[field].as_str().unwrap_or_default().to_owned();
        let (id, status) = (text("id"), text("status"));
        self.steps[WORKSPACE].detail = Some(format!("ID {id}, status {status}"));
        self.workspace = Some((id, status));
    }

    /// Puts in what the SDK says about a run that stopped in the middle.
    fn stopped(&mut self, error: scm_sdk::Error, recovery: WorkspaceProvisionRecovery) {
        if recovery.stage == ProvisionStage::CreateScope {
            self.steps[SCOPE].fail(error);
            return;
        }
        if recovery.scope_state != ProvisionScopeState::Existing {
            self.steps[SCOPE].outcome = Outcome::Done;
        }
        if recovery.workspace_state == ProvisionWorkspaceState::Created {
            self.steps[WORKSPACE].outcome = Outcome::Done;
            self.has_workspace(&serde_json::to_value(recovery.workspace).unwrap_or_default());
            self.steps[BINDING].fail(error);
            return;
        }
        self.steps[WORKSPACE].fail(error);
        if let Some(other) = recovery.workspace {
            // One that the SDK does not take for the new one.
            self.steps[WORKSPACE].detail = Some(format!(
                "the service answered with the workspace {} for the scope {}, which is not what it was asked for",
                other.id, other.scope_name
            ));
        }
        let scope = &mut self.steps[SCOPE];
        if recovery.cleanup == ProvisionCleanup::Deleted {
            // Not `done`, because it is not there.
            scope.outcome = Outcome::Failed;
            scope.detail = Some("made, and deleted again when the workspace was not made".into());
            self.is_scope_deleted = true;
        } else if let Some(error) = recovery.cleanup_error {
            if Outcome::of(&error) == Outcome::NotKnown {
                scope.outcome = Outcome::NotKnown;
            }
            scope.detail = Some(format!(
                "made, and then it could not be deleted: {}",
                Error::from(error)
            ));
        }
    }
}

/// Shows the report, and says what is there and what to do next.
fn conclude(
    output: &Output,
    plan: &Plan,
    commands: &Commands,
    report: &Report,
    result: Result<(), Error>,
) -> Result<(), Error> {
    let shown = steps::show(output, &report.steps);
    // Also if nobody could read the report.
    if let Some(count) = steps::unfinished(&report.steps) {
        let error = Error::Operational(format!("{count}. {}", commands.go_on(plan, report)));
        return Err(match result {
            Err(Error::Interrupted(signal, _)) => Error::Interrupted(signal, Some(Box::new(error))),
            _ => error,
        });
    }
    shown?;
    result?;
    if plan.existing {
        output.status(
            "the roles that users and service accounts already have on the scope hold for the workspace too",
        );
    } else if plan.assignments.is_empty() {
        output.status(&format!(
            "nobody can use the workspace yet but those with a role at the root of the tenant; `{}` says how to \
             give roles on the scope {}",
            commands.assign_help(),
            report.scope
        ));
    }
    if let Some((id, status)) = &report.workspace
        && status != "active"
    {
        output.status(&format!(
            "the workspace is {status}; `{}` shows its status. The AI Gateway may list it only later",
            commands.line("airs workspaces get", std::slice::from_ref(id))
        ));
    }
    Ok(())
}

/// Writes commands that a user can type as they are.
struct Commands {
    program: Program,
    tenant: String,
}

impl Commands {
    /// `more` is quoted already.
    fn line(&self, command: &str, more: &[String]) -> String {
        let more = more.join(" ");
        let tenant = flag("--tenant", &self.tenant);
        format!("{} {more} {tenant}", self.program.spell(command))
    }

    fn bind(&self, scope: &str, id: &str) -> String {
        let id = flag("--workspace-id", id);
        self.line("iam scopes bind", &[quoted(scope), id])
    }

    fn create(&self, scope: &str, plan: &Plan) -> String {
        let mut more = vec![flag("--name", scope)];
        let description = plan.description.iter();
        more.extend(description.map(|text| flag("--description", text)));
        self.line("iam scopes create", &more)
    }

    fn assign(&self, scope: &str, assignment: &Assignment) -> String {
        let principal = flag("--principal", &assignment.principal);
        let role = flag("--role", &assignment.role.text);
        self.line("iam scopes assign", &[quoted(scope), principal, role])
    }

    fn assign_help(&self) -> String {
        format!("{} --help", self.program.spell("iam scopes assign"))
    }

    /// The same workflow again, with this scope or as it was typed.
    fn again(&self, plan: &Plan, scope: Option<&str>) -> String {
        let mut more = vec![flag("--workspace-name", &plan.name)];
        if let Some(name) = scope.or(plan.scope.as_deref()) {
            more.push(flag("--scope-name", name));
        }
        if scope.is_some() || plan.existing {
            more.push("--existing-scope".into());
        }
        if let Some(description) = &plan.description {
            more.push(flag("--description", description));
        }
        for Assignment {
            principal,
            role,
            from,
        } in &plan.assignments
        {
            let value = match *from {
                "--assign" => format!("{principal}:{}", role.text),
                _ => role.text.clone(),
            };
            more.push(flag(from, &value));
        }
        self.line(&format!("workflows {NAME}"), &more)
    }

    /// The error for a name that one or more workspaces have. Their own scopes count, not the one of the plan.
    async fn finish_existing(&self, clients: &Clients, plan: &Plan, same: &[Value]) -> Error {
        let mut message = match same.len() {
            1 => "a workspace with that name is there already".to_owned(),
            count => format!("{count} workspaces with that name are there already"),
        };
        message.push_str(&format!(
            ", so {NOTHING}. Take another name, or finish what is there"
        ));
        for workspace in same {
            let field = |name: &str| workspace[name].as_str().unwrap_or_default();
            let (id, scope) = (field("id"), field("scope_name"));
            if !IdForm::Uuid.fits(id) || validate_scope_name(scope).is_err() {
                message.push_str(". One has no ID or no scope that scm can use");
                continue;
            }
            // The scope can be gone, for example if the workflow deleted it after HTTP 408 for the workspace.
            let mut finish = Vec::new();
            let state = match clients.iam.scopes().get(scope, None).await {
                Ok(_) => String::new(),
                Err(error) if error.status() == Some(404) => {
                    finish.push(self.create(scope, plan));
                    ", which is not there".into()
                }
                Err(error) => format!(", which could not be read ({})", explain(&error)),
            };
            finish.push(self.bind(scope, id));
            let roles = plan.assignments.iter();
            finish.extend(roles.map(|assignment| self.assign(scope, assignment)));
            if plan.assignments.is_empty() {
                finish.push(self.assign_help());
            }
            message.push_str(&format!(
                ". The workspace {id} is for the scope {scope}{state}: {}",
                list(&finish)
            ));
        }
        if !plan.assignments.is_empty() {
            message.push_str(ROLE_IS_THERE);
        }
        Error::Operational(message)
    }

    /// What is there after a run that did not do everything, and the commands that finish or undo it.
    fn go_on(&self, plan: &Plan, report: &Report) -> String {
        let scope = report.scope.as_str();
        let outcome = |step: usize| report.steps[step].outcome;
        if let Some((id, _)) = &report.workspace {
            let mut finish = Vec::new();
            if !outcome(BINDING).is_there() {
                finish.push(self.bind(scope, id));
            }
            for (assignment, step) in plan.assignments.iter().zip(&report.steps[ROLES..]) {
                if !step.outcome.is_there() {
                    finish.push(self.assign(scope, assignment));
                }
            }
            let mut message = format!(
                "The scope {scope} and the workspace {id} are there, and a workspace cannot be deleted. Finish the \
                 rest with {}",
                list(&finish)
            );
            if !outcome(BINDING).is_there() {
                message.push_str(". If the binding is there already, `bind` changes nothing");
            }
            if report.steps[ROLES..]
                .iter()
                .any(|step| !step.outcome.is_there())
            {
                message.push_str(ROLE_IS_THERE);
            }
            return message;
        }
        let look = self.line("iam scopes get", &[quoted(scope)]);
        let with_scope = self.again(plan, Some(scope));
        let delete = self.line("iam scopes delete", &[quoted(scope)]);
        match (outcome(WORKSPACE), outcome(SCOPE)) {
            (Outcome::NotKnown, _) => {
                let (gone, again) = if report.is_scope_deleted {
                    let gone = format!("The new scope {scope} was deleted again. ");
                    (gone, self.again(plan, None))
                } else {
                    (String::new(), with_scope)
                };
                format!(
                    "{gone}The workspace may be there, and it cannot be deleted. Look with `{}`, and again after a \
                     while, because the service may list it only later. Then type `{again}`. If the workspace is \
                     there, that changes nothing and names the commands that finish it. If not, it makes the workspace",
                    self.line("airs workspaces list", &[flag("--name", &plan.name)])
                )
            }
            (_, Outcome::NotKnown) => format!(
                "The scope {scope} may be there. Look with `{look}`. If it is there, go on with `{with_scope}`, or \
                 delete it with `{delete}`"
            ),
            (_, Outcome::Done) => format!(
                "The scope {scope} is there, and no workspace. Go on with `{with_scope}`, or delete the scope with \
                 `{delete}`"
            ),
            (_, Outcome::AlreadyThere) => {
                format!("No workspace was made, and the scope {scope} is as it was")
            }
            _ if report.is_scope_deleted => "No workspace was made, and nothing is left".into(),
            _ => "The scope comes first, so nothing was made".into(),
        }
    }
}

/// Commands in the order in which to type them.
fn list(commands: &[String]) -> String {
    format!("`{}`", commands.join("`, then `"))
}
