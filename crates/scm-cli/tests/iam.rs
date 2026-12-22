//! `scm iam` against the fixture: each call of the SDK's IAM clients, and what is particular to IAM.
//! What the shared resource commands do is tested in `crates/scm-cli-probe/tests/resource`.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;

use clap::Command;
use scm_cli_test_harness::{
    Expect, Fixture, HarnessError, Reply, Run, Runner, Sandbox, TestTenant,
};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_scm");
const WORKSPACE: &str = "00000000-0000-4000-8000-000000000001";
const OTHER_WORKSPACE: &str = "00000000-0000-4000-8000-000000000002";
const MADE: &str = "made-s3cret-by-the-service";

/// A request to IAM and the answer.
struct Call(Expect, u16, Value);

fn get(path: &str, answer: Value) -> Call {
    Call(Expect::get(path), 200, answer)
}

fn post(path: &str, body: Value, answer: Value) -> Call {
    Call(Expect::post(path).json(body), 201, answer)
}

fn put(path: &str, body: Value, answer: Value) -> Call {
    Call(Expect::put(path).json(body), 200, answer)
}

fn delete(path: &str) -> Call {
    Call(Expect::delete(path), 204, Value::Null)
}

/// Every item of a list, as IAM sends it.
fn list(path: &str, items: &[Value]) -> Call {
    get(path, json!({"count": items.len(), "items": items}))
}

struct World {
    sandbox: Sandbox,
    fixture: Fixture,
    tenant: TestTenant,
}

impl World {
    /// Has the answers to `calls`. The program will sign in `sign_ins` times.
    fn new(sign_ins: usize, calls: impl IntoIterator<Item = Call>) -> Result<Self, HarnessError> {
        let (sandbox, fixture) = (Sandbox::new()?, Fixture::start()?);
        let tenant = fixture.tenant();
        // Only the endpoints that IAM uses. A request to another would leave this machine.
        let file = format!(
            "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
             [endpoints]\ntoken = \"{}\"\nsase = \"{}\"\n",
            tenant.tsg_id,
            tenant.client_id,
            tenant.client_secret,
            fixture.token_url(),
            fixture.url(),
        );
        sandbox.write_config("tenants/lab.toml", file)?;
        sandbox.write_config("selected-tenant", "lab\n")?;
        for _ in 0..sign_ins {
            fixture.expect_token(&tenant);
        }
        for Call(expect, status, answer) in calls {
            let reply = match status {
                204 => Reply::empty(204),
                _ => Reply::json(status, answer),
            };
            fixture.expect(expect.bearer(&tenant.access_token), reply);
        }
        Ok(Self {
            sandbox,
            fixture,
            tenant,
        })
    }

    /// Expects one more request.
    fn expect(&self, expect: Expect, status: u16, answer: Value) {
        self.fixture.expect(
            expect.bearer(&self.tenant.access_token),
            Reply::json(status, answer),
        );
    }

    fn runner(&self, words: &str) -> Runner<'_> {
        Runner::new(&self.sandbox, SCM).args(words.split_whitespace())
    }

    #[track_caller]
    fn run(&self, words: &str) -> Run {
        done(self.runner(words).run())
    }

    #[track_caller]
    fn run_with(&self, words: &str, file: &Value) -> Run {
        done(self.runner(words).stdin(file.to_string()).run())
    }

    /// Ends the test: the service got exactly the requests that were expected.
    #[track_caller]
    fn done(self) {
        done(self.fixture.verify());
    }
}

#[track_caller]
fn done<T>(result: Result<T, HarnessError>) -> T {
    result.unwrap_or_else(|error| panic!("{error}"))
}

/// Standard output as JSON, after a success.
#[track_caller]
fn data(run: &Run) -> Value {
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    serde_json::from_slice(run.stdout()).unwrap_or_else(|error| panic!("{error}"))
}

/// Standard error, after a failure that printed no data.
#[track_caller]
fn failure(run: &Run, code: i32) -> String {
    let stderr = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(code), "{stderr}");
    assert_eq!(run.stdout_text(), "");
    stderr
}

fn scope(description: &str, resources: Value) -> Value {
    json!({
        "id": "lab-scope:1", "name": "lab-scope", "tsg_id": "1", "description": description,
        "resources": resources,
    })
}

/// How a change to a scope is sent.
fn sent_scope(description: &str, resources: Value) -> Value {
    json!({"name": "lab-scope", "description": description, "resources": resources})
}

fn bound(id: &str) -> Value {
    json!({"resource_type": "airs_workspace", "resource_id": id})
}

fn account() -> Value {
    json!({
        "id": "sa-1", "name": "ci", "client_id": "ci@1.iam.example", "tsg_id": "1",
        "contact_email": "ops@example.test", "description": "old", "type": "service_account",
    })
}

fn custom_role(description: &str) -> Value {
    json!({
        "id": "logs:1", "name": "logs", "label": "Logs", "description": description, "tsg_id": "1",
        "permissions": ["a.b.read"], "aggregated_permissions": ["a.b.read", "a.c.read"],
        "permission_sets": [{"id": "a.logs", "access_types": ["read"]}],
    })
}

fn policy() -> Value {
    json!({"id": "p-1", "principal": "a@example.test", "role": "r-1", "resource": "prn:1::::"})
}

const SCOPES: &str = "/iam/v1/scopes";
const SCOPE: &str = "/iam/v1/scopes/lab-scope";
const POLICIES: &str = "/iam/v1/access_policies";
const ACCOUNTS: &str = "/iam/v1/service_accounts";
const ACCOUNT: &str = "/iam/v1/service_accounts/sa-1";
const ROLES: &str = "/iam/v1/custom_roles";
const ROLE: &str = "/iam/v1/custom_roles/logs";

/// Each public call of the SDK's IAM clients (`scm_sdk::shared::iam`, 0.10.0), a command that makes it,
/// how often that command signs in, and its requests.
fn operations() -> Vec<(&'static str, &'static str, usize, Vec<Call>)> {
    let role = || json!({"name": "r-1", "label": "R 1", "description": "d"});
    let permission = || json!({"name": "a.b.read", "description": "d", "access_types": ["read"]});
    let set = || json!({"name": "a.logs", "display_name": "Logs", "permissions": ["a.b.read"]});
    let user = || json!({"email": "a@example.test", "firstname": "A", "lastname": "B"});
    let secret = || {
        let mut account = account();
        account["client_secret"] = MADE.into();
        account
    };
    let (none, other) = (json!([]), json!({"resource_type": "x", "resource_id": "y"}));
    let new_role = json!({"name": "logs", "description": "new", "permissions": ["a.b.read"]});
    let changed_role = json!({
        "label": "Logs", "description": "new", "permissions": ["a.b.read"],
        "permission_sets": [{"id": "a.logs", "access_types": ["read"]}],
    });
    let changed_account = json!({"contact_email": "ops@example.test", "description": "new"});
    vec![
        (
            "roles.list",
            "roles list",
            1,
            vec![list("/iam/v1/roles", &[role()])],
        ),
        (
            "roles.get",
            "roles get r-1",
            1,
            vec![get("/iam/v1/roles/r-1", role())],
        ),
        (
            "custom_roles.list",
            "custom-roles list",
            1,
            vec![list(ROLES, &[custom_role("d")])],
        ),
        (
            "custom_roles.get",
            "custom-roles get logs",
            1,
            vec![get(ROLE, custom_role("d"))],
        ),
        (
            "custom_roles.create",
            "custom-roles create --name logs --description new --permission a.b.read",
            1,
            vec![post(ROLES, new_role, custom_role("new"))],
        ),
        (
            "custom_roles.update",
            "custom-roles update logs --description new",
            1,
            vec![
                get(ROLE, custom_role("d")),
                put(ROLE, changed_role, custom_role("new")),
            ],
        ),
        (
            "custom_roles.delete",
            "custom-roles delete logs --force",
            2,
            vec![get(ROLE, custom_role("d")), delete(ROLE)],
        ),
        (
            "permissions.list",
            "permissions list",
            1,
            vec![list("/iam/v1/permissions", &[permission()])],
        ),
        (
            "permissions.get",
            "permissions get a.b.read",
            1,
            vec![get("/iam/v1/permissions/a.b.read", permission())],
        ),
        (
            "permission_sets.list",
            "permission-sets list",
            1,
            vec![list("/iam/v1/permission_sets", &[set()])],
        ),
        (
            "permission_sets.get",
            "permission-sets get a.logs",
            1,
            vec![get("/iam/v1/permission_sets/a.logs", set())],
        ),
        (
            "users.verify",
            "users verify --email a@example.test",
            1,
            vec![Call(
                Expect::get("/iam/v1/sso_users").query("email", "a@example.test"),
                200,
                json!({"profile_exists": true}),
            )],
        ),
        (
            "users.create",
            "users create --email a@example.test --firstname A --lastname B",
            1,
            vec![post("/iam/v1/sso_users", user(), user())],
        ),
        (
            "service_accounts.list",
            "service-accounts list",
            1,
            vec![list(ACCOUNTS, &[account()])],
        ),
        (
            "service_accounts.get",
            "service-accounts get sa-1",
            1,
            vec![list(ACCOUNTS, &[account()]), get(ACCOUNT, account())],
        ),
        (
            "service_accounts.create",
            "service-accounts create --name ci --description old --secret-output <new-file>",
            1,
            vec![post(
                ACCOUNTS,
                json!({"name": "ci", "description": "old"}),
                secret(),
            )],
        ),
        (
            "service_accounts.update",
            "service-accounts update ci --description new",
            1,
            vec![
                list(ACCOUNTS, &[account()]),
                get(ACCOUNT, account()),
                put(ACCOUNT, changed_account, account()),
            ],
        ),
        (
            "service_accounts.reset",
            "service-accounts reset ci --force --secret-output <new-file>",
            2,
            vec![
                list(ACCOUNTS, &[account()]),
                Call(
                    Expect::post(format!("{ACCOUNT}/operations/reset")),
                    200,
                    secret(),
                ),
            ],
        ),
        (
            "service_accounts.delete",
            "service-accounts delete ci --force",
            2,
            vec![list(ACCOUNTS, &[account()]), delete(ACCOUNT)],
        ),
        (
            "access_policies.list",
            "access-policies list",
            1,
            vec![list(POLICIES, &[policy()])],
        ),
        (
            "access_policies.get",
            "access-policies get p-1",
            1,
            vec![get("/iam/v1/access_policies/p-1", policy())],
        ),
        (
            "access_policies.create",
            "access-policies create --principal a@example.test --role r-1 --resource prn:1::::",
            1,
            vec![post(
                POLICIES,
                json!({"principal": "a@example.test", "role": "r-1", "resource": "prn:1::::"}),
                policy(),
            )],
        ),
        // `assign_scope_for_tenant` differs only in taking the TSG ID, which is always that of the
        // tenant here. For another one there is `access-policies create`.
        (
            "access_policies.assign_scope access_policies.assign_scope_for_tenant",
            "scopes assign lab-scope --principal a@example.test --role r-1",
            1,
            // The resource has the TSG ID of the tenant; `assigning_names_the_scope` checks the body.
            vec![
                get(SCOPE, scope("d", none.clone())),
                Call(Expect::post(POLICIES).any_body(), 201, policy()),
            ],
        ),
        (
            "access_policies.delete",
            "access-policies delete p-1 --force",
            2,
            vec![
                get("/iam/v1/access_policies/p-1", policy()),
                delete("/iam/v1/access_policies/p-1"),
            ],
        ),
        (
            "scopes.list",
            "scopes list",
            1,
            vec![list(SCOPES, &[scope("d", none.clone())])],
        ),
        (
            "scopes.get",
            "scopes get lab-scope",
            1,
            vec![get(SCOPE, scope("d", none.clone()))],
        ),
        (
            "scopes.create",
            "scopes create --name lab-scope --description new",
            1,
            vec![post(
                SCOPES,
                sent_scope("new", none.clone()),
                scope("new", none.clone()),
            )],
        ),
        (
            "scopes.update",
            "scopes update lab-scope --description new",
            1,
            vec![
                get(SCOPE, scope("d", json!([other]))),
                put(
                    SCOPE,
                    sent_scope("new", json!([other])),
                    scope("new", json!([other])),
                ),
            ],
        ),
        (
            "scopes.bind_workspace",
            "scopes bind lab-scope --workspace-id 00000000-0000-4000-8000-000000000001",
            1,
            vec![
                Call(Expect::get(SCOPE).times(2), 200, scope("d", json!([other]))),
                put(
                    SCOPE,
                    sent_scope("d", json!([other, bound(WORKSPACE)])),
                    scope("d", json!([other, bound(WORKSPACE)])),
                ),
            ],
        ),
        (
            "scopes.bind_resource",
            "scopes bind lab-scope --resource-type x --resource-id y",
            1,
            vec![
                Call(Expect::get(SCOPE).times(2), 200, scope("d", none.clone())),
                put(
                    SCOPE,
                    sent_scope("d", json!([other])),
                    scope("d", json!([other])),
                ),
            ],
        ),
        (
            "scopes.unbind_workspace",
            "scopes unbind lab-scope --workspace-id 00000000-0000-4000-8000-000000000001 --force",
            2,
            vec![
                Call(
                    Expect::get(SCOPE).times(2),
                    200,
                    scope("d", json!([bound(WORKSPACE), bound(OTHER_WORKSPACE)])),
                ),
                put(
                    SCOPE,
                    sent_scope("d", json!([bound(OTHER_WORKSPACE)])),
                    scope("d", json!([bound(OTHER_WORKSPACE)])),
                ),
            ],
        ),
        (
            "scopes.unbind_resource",
            "scopes unbind lab-scope --resource-type x --resource-id y --force",
            2,
            vec![
                Call(Expect::get(SCOPE).times(2), 200, scope("d", json!([other]))),
                put(
                    SCOPE,
                    sent_scope("d", none.clone()),
                    scope("d", none.clone()),
                ),
            ],
        ),
        (
            "scopes.delete",
            "scopes delete lab-scope --force",
            2,
            vec![get(SCOPE, scope("d", none)), delete(SCOPE)],
        ),
        (
            "userinfo.get",
            "user-info get",
            1,
            vec![get(
                "/auth/v1/oauth2/userinfo",
                json!({"sub": "s-1", "email": "ci@example.test"}),
            )],
        ),
    ]
}

#[test]
fn every_call_of_the_sdk_has_a_command() {
    for (operation, words, sign_ins, calls) in operations() {
        let world = done(World::new(sign_ins, calls));
        let path = world.sandbox.home().join("secret");
        let words = words.replace("<new-file>", &path.to_string_lossy());
        let run = world.run(&format!("iam {words} --output json"));
        assert_eq!(run.code(), Some(0), "{operation}: {}", run.stderr_text());
        if !words.contains("delete") {
            assert!(
                data(&run).is_object() || data(&run).is_array(),
                "{operation}"
            );
        }
        world.done();
    }
}

/// A command that is not in the table is either made of the others or missing there.
#[test]
fn every_command_is_in_the_table() {
    fn collect(command: &Command, path: &str, commands: &mut BTreeSet<String>) {
        for inner in command.get_subcommands() {
            let path = format!("{path} {}", inner.get_name());
            if inner.has_subcommands() {
                collect(inner, &path, commands);
            } else {
                commands.insert(path.trim().to_owned());
            }
        }
    }
    let scm = scm_cli::command();
    let mut commands = BTreeSet::new();
    collect(scm.find_subcommand("iam").unwrap(), "", &mut commands);
    for (_, words, _, _) in operations() {
        let name: Vec<&str> = words.split(' ').take(2).collect();
        commands.remove(&name.join(" "));
    }
    let made_of_others = [
        "custom-roles export",
        "custom-roles import",
        "custom-roles replace",
        "scopes export",
        "scopes import",
        "scopes replace",
        "service-accounts export",
        "service-accounts import",
    ];
    assert_eq!(commands, made_of_others.map(String::from).into());
}

/// IAM needs to be told the tenant in a header.
#[test]
fn a_request_names_the_tenant() {
    let world = done(World::new(1, []));
    let request = Expect::get("/iam/v1/roles").header("x-tsg-id", &world.tenant.tsg_id);
    world.expect(request, 200, json!({"count": 0, "items": []}));
    assert_eq!(data(&world.run("iam roles list --output json")), json!([]));
    world.done();
}

#[test]
fn the_filters_of_iam_reach_the_request() {
    for (words, path, query) in [
        (
            "permissions list --service iam --resource role --action read",
            "/iam/v1/permissions",
            &[("service", "iam"), ("resource", "role"), ("action", "read")][..],
        ),
        (
            "permissions list --service iam",
            "/iam/v1/permissions",
            &[("service", "iam")],
        ),
        (
            "permissions list --resource role",
            "/iam/v1/permissions",
            &[("resource", "role")],
        ),
        (
            "permissions list --action read",
            "/iam/v1/permissions",
            &[("action", "read")],
        ),
        (
            "access-policies list --role r-1",
            POLICIES,
            &[("role", "r-1")],
        ),
        (
            "access-policies list --principal a@example.test",
            POLICIES,
            &[("principal", "a@example.test")],
        ),
    ] {
        let mut request = Expect::get(path);
        for (name, value) in query {
            request = request.query(*name, *value);
        }
        let world = done(World::new(1, [Call(request, 200, json!({"items": []}))]));
        let run = world.run(&format!("iam {words} --output json"));
        assert_eq!(data(&run), json!([]), "{words}");
        world.done();
    }
}

/// The file has nothing but the secret, only the user can read it, and nothing else shows it.
#[test]
fn a_client_secret_goes_to_its_file_only() {
    let made =
        json!({"id": "sa-1", "name": "ci", "client_id": "ci@1.iam.example", "client_secret": MADE});
    for (words, sign_ins, calls) in [
        (
            "service-accounts create --name ci",
            1,
            vec![post(ACCOUNTS, json!({"name": "ci"}), made.clone())],
        ),
        (
            "service-accounts reset ci --force",
            2,
            vec![
                list(ACCOUNTS, &[account()]),
                Call(
                    Expect::post(format!("{ACCOUNT}/operations/reset")),
                    200,
                    made.clone(),
                ),
            ],
        ),
    ] {
        for format in ["json", "pretty"] {
            let world = done(World::new(sign_ins, calls_again(&calls)));
            let path = world.sandbox.home().join("secret");
            let error = failure(&world.run(&format!("iam {words}")), 2);
            assert!(error.contains("`--secret-output"), "{error}");
            let path_text = path.to_string_lossy();
            let run = world.run(&format!(
                "iam {words} --secret-output {path_text} --output {format} --debug"
            ));
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            assert!(!run.stdout_text().contains(MADE));
            assert!(!run.stderr_text().contains(MADE));
            assert!(run.stdout_text().contains("ci@1.iam.example"));
            assert_eq!(fs::read_to_string(&path).unwrap(), MADE);
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
            let traces = world.sandbox.home().join(".local/state/scm-cli/traces");
            for trace in fs::read_dir(traces).unwrap() {
                let trace = fs::read_to_string(trace.unwrap().path()).unwrap();
                assert!(!trace.contains(MADE), "{trace}");
            }
            world.done();
        }
    }
}

fn calls_again(calls: &[Call]) -> Vec<Call> {
    let again = |Call(expect, status, answer): &Call| Call(expect.clone(), *status, answer.clone());
    calls.iter().map(again).collect()
}

/// It takes access away or destroys something, so it asks. Here nobody can answer.
#[test]
fn what_takes_something_away_asks_first() {
    let scope = || scope("d", json!([bound(WORKSPACE)]));
    let unbind = format!("scopes unbind lab-scope --workspace-id {WORKSPACE}");
    for (words, calls, question) in [
        (
            "custom-roles delete logs",
            vec![get(ROLE, custom_role("d"))],
            "the custom role logs",
        ),
        (
            "service-accounts delete ci",
            vec![list(ACCOUNTS, &[account()])],
            "account ci (ID sa-1)",
        ),
        (
            "access-policies delete p-1",
            vec![get("/iam/v1/access_policies/p-1", policy())],
            "p-1",
        ),
        (
            "scopes delete lab-scope",
            vec![get(SCOPE, scope())],
            "the scope lab-scope",
        ),
        (
            &unbind,
            vec![get(SCOPE, scope())],
            "the workspace 00000000-0000-4000-8000-000000000001 from the scope lab-scope",
        ),
        (
            "service-accounts reset ci",
            vec![list(ACCOUNTS, &[account()])],
            "account ci (ID sa-1)",
        ),
    ] {
        let world = done(World::new(1, calls_again(&calls)));
        // The file is not made before the answer to the question.
        let more = if words.contains("reset") {
            "--secret-output secret"
        } else {
            ""
        };
        let error = failure(&world.run(&format!("iam {words} {more}")), 1);
        assert!(error.contains("--force"), "{words}: {error}");
        world.done();

        let world = done(World::new(1, calls));
        let run = world.run(&format!("iam {words} --dry-run"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let status = run.stderr_text();
        assert!(status.contains("dry run: would"), "{status}");
        assert!(status.contains(question), "{status}");
        world.done();
    }
}

#[test]
fn a_dry_run_changes_nothing() {
    let scope = || get(SCOPE, scope("d", json!([])));
    let bind = format!("scopes bind lab-scope --workspace-id {WORKSPACE}");
    let assign = "scopes assign lab-scope --principal a@example.test --role r-1";
    let policy =
        "access-policies create --principal a@example.test --role r-1 --resource prn:1::::";
    let accounts = || vec![list(ACCOUNTS, &[account()]), get(ACCOUNT, account())];
    for (words, calls, told) in [
        (&*bind, vec![scope()], "would bind the workspace"),
        (
            assign,
            vec![scope()],
            "would assign the role r-1 to a@example.test on the scope lab-scope",
        ),
        (policy, vec![], "would create the access policy"),
        ("scopes create --name s", vec![], "would create the scope s"),
        (
            "scopes update lab-scope --description x",
            vec![scope()],
            "would update the scope",
        ),
        (
            "custom-roles create --name x --description y",
            vec![],
            "would create the custom role x",
        ),
        (
            "custom-roles update logs --label x",
            vec![get(ROLE, custom_role("d"))],
            "would update the custom role logs",
        ),
        (
            "service-accounts create --name x",
            vec![],
            "would create the service account x",
        ),
        (
            "service-accounts update ci --description x",
            accounts(),
            "would update",
        ),
        (
            "users create --email a@example.test --firstname A --lastname B",
            vec![],
            "would create the user a@example.test",
        ),
    ] {
        let world = done(World::new(usize::from(!calls.is_empty()), calls));
        let run = world.run(&format!("iam {words} --dry-run"));
        assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
        let status = run.stderr_text();
        assert!(status.contains(told), "{words}: {status}");
        world.done();
    }
}

#[test]
fn assigning_names_the_scope_of_this_tenant() {
    let world = done(World::new(1, [get(SCOPE, scope("d", json!([])))]));
    let resource = format!("prn:{}::::lab-scope", world.tenant.tsg_id);
    let body = json!({"principal": "a@example.test", "role": "logs:1", "resource": resource});
    let answer =
        json!({"id": "p-1", "principal": "a@example.test", "role": "logs:1", "resource": resource});
    let request = Expect::post(POLICIES).json(body);
    world.expect(request, 201, answer.clone());
    let words = "iam scopes assign lab-scope --principal a@example.test --role logs:1";
    let run = world.run(&format!("{words} --output json"));
    assert_eq!(data(&run), answer);
    world.done();
}

#[test]
fn nothing_is_assigned_on_a_scope_that_does_not_exist() {
    let world = done(World::new(1, [Call(Expect::get(SCOPE), 404, json!({}))]));
    let run = world.run("iam scopes assign lab-scope --principal a@example.test --role r-1");
    assert!(failure(&run, 1).contains("there is no scope with that name"));
    world.done();
}

/// Its answer would say that access is gone although it is not.
#[test]
fn unbinding_what_is_not_bound_is_an_error() {
    let world = done(World::new(
        1,
        [get(SCOPE, scope("d", json!([bound(OTHER_WORKSPACE)])))],
    ));
    let run = world.run(&format!(
        "iam scopes unbind lab-scope --workspace-id {WORKSPACE} --force"
    ));
    let error = failure(&run, 1);
    assert!(error.contains("is not bound"), "{error}");
    world.done();
}

#[test]
fn a_binding_is_a_workspace_or_a_type_and_an_id() {
    let world = done(World::new(0, []));
    for more in [
        "",
        "--resource-type x",
        "--resource-id y",
        "--workspace-id a --resource-type x --resource-id y",
    ] {
        for verb in ["bind", "unbind"] {
            failure(
                &world.run(&format!("iam scopes {verb} lab-scope {more}")),
                2,
            );
        }
    }
    world.done();

    for flags in [
        "--workspace-id ws-s3cret",
        "--resource-type airs_workspace --resource-id ws-s3cret",
    ] {
        let world = done(World::new(1, [get(SCOPE, scope("d", json!([])))]));
        let error = failure(&world.run(&format!("iam scopes bind lab-scope {flags}")), 2);
        assert!(error.contains("UUID"), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
        world.done();
    }
}

/// The SDK sends only the fields of a scope that it knows, so any other would be lost.
#[test]
fn a_field_of_a_scope_that_would_be_lost_stops_the_change() {
    let at_top = {
        let mut scope = scope("d", json!([bound(WORKSPACE)]));
        scope["owner"] = "somebody".into();
        scope
    };
    let mut in_binding = scope("d", json!([bound(WORKSPACE)]));
    in_binding["resources"][0]["region"] = "somewhere".into();
    for there in [at_top, in_binding] {
        for dry_run in ["", "--dry-run"] {
            for words in [
                "update lab-scope --description new".to_owned(),
                format!("bind lab-scope --workspace-id {OTHER_WORKSPACE}"),
                format!("unbind lab-scope --workspace-id {WORKSPACE}"),
            ] {
                let world = done(World::new(1, [get(SCOPE, there.clone())]));
                let error = failure(&world.run(&format!("iam scopes {words} {dry_run}")), 1);
                assert!(error.contains("would be lost"), "{words}: {error}");
                world.done();
            }
            // The same in a file.
            for (words, calls) in [
                ("create --file -", vec![]),
                (
                    "replace lab-scope --file -",
                    vec![get(SCOPE, scope("d", json!([])))],
                ),
            ] {
                let world = done(World::new(calls.len(), calls));
                let run = world.run_with(&format!("iam scopes {words} {dry_run}"), &there);
                assert!(failure(&run, 1).contains("would be lost"), "{words}");
                world.done();
            }
        }

        // A file for `replace` that leaves it out says that it can go.
        let new = sent_scope("new", json!([]));
        let calls = [
            get(SCOPE, there),
            put(SCOPE, new.clone(), scope("new", json!([]))),
        ];
        let world = done(World::new(1, calls));
        let run = world.run_with("iam scopes replace lab-scope --file -", &new);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        world.done();
    }
}

#[test]
fn an_exported_scope_and_custom_role_can_be_imported() {
    let there = scope("d", json!([bound(WORKSPACE)]));
    for (resource, path, there) in [
        ("scopes", SCOPES, there),
        ("custom-roles", ROLES, custom_role("d")),
    ] {
        let calls = [Call(
            Expect::get(path).times(2),
            200,
            json!({"count": 1, "items": [there]}),
        )];
        let world = done(World::new(2, calls));
        let exported = data(&world.run(&format!("iam {resource} export --output json")));
        let import = format!("iam {resource} import --file - --output json");
        let report = data(&world.run_with(&import, &exported));
        assert_eq!(report[0]["result"], "unchanged");
        world.done();
    }
}

#[test]
fn bindings_and_permission_sets_show_in_pretty_output() {
    for (words, call, shown) in [
        (
            "scopes get lab-scope",
            get(SCOPE, scope("d", json!([bound(WORKSPACE)]))),
            WORKSPACE,
        ),
        (
            "custom-roles get logs",
            get(ROLE, custom_role("d")),
            "a.logs",
        ),
    ] {
        let world = done(World::new(1, [call]));
        let run = world.run(&format!("iam {words}"));
        assert!(run.stdout_text().contains(shown), "{}", run.stdout_text());
        world.done();
    }
}

#[test]
fn airs_iam_is_scm_iam() {
    let answer = json!({"profile_exists": false});
    let request = Expect::get("/iam/v1/sso_users").query("email", "a@example.test");
    let world = done(World::new(2, [Call(request.times(2), 200, answer.clone())]));
    let words = "iam users verify --email a@example.test --output json";
    let airs = done(world.runner(words).through_airs_link().run());
    assert_eq!(data(&airs), answer);
    assert_eq!(airs.stdout(), world.run(words).stdout());
    world.done();
}

/// An empty contact address is nothing to keep, and the SDK would refuse it.
#[test]
fn a_change_to_a_service_account_keeps_what_is_there() {
    let mut without_contact = account();
    without_contact["contact_email"] = "".into();
    let mut odd_contact = account();
    odd_contact["contact_email"] = "a@example.test ".into();
    for (there, flags, sent) in [
        (
            account(),
            "--contact-email new@example.test",
            json!({"contact_email": "new@example.test", "description": "old"}),
        ),
        (
            without_contact,
            "--description new",
            json!({"description": "new"}),
        ),
        // The SDK would not send this one back, but it gets a new one.
        (
            odd_contact,
            "--contact-email new@example.test",
            json!({"contact_email": "new@example.test", "description": "old"}),
        ),
    ] {
        let calls = [
            list(ACCOUNTS, std::slice::from_ref(&there)),
            get(ACCOUNT, there.clone()),
            put(ACCOUNT, sent, there),
        ];
        let world = done(World::new(1, calls));
        let run = world.run(&format!("iam service-accounts update ci {flags}"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        world.done();
    }
}

/// The SDK refuses these too, but only with the request and without saying what is wrong.
#[test]
fn a_dry_run_refuses_what_cannot_be_sent() {
    let found = |contact: &str| {
        let mut there = account();
        there["contact_email"] = contact.into();
        vec![
            list(ACCOUNTS, std::slice::from_ref(&there)),
            get(ACCOUNT, there),
        ]
    };
    let update = "service-accounts update ci";
    let blank = "`contact_email` must not be empty";
    for (words, calls, problem) in [
        (
            "service-accounts create --name x --contact-email=",
            vec![],
            blank,
        ),
        (
            &*format!("{update} --contact-email="),
            found("a@example.test"),
            blank,
        ),
        (
            &*format!("{update} --description new"),
            found("a@example.test "),
            "the `contact_email` that the service account has cannot be sent back",
        ),
        (
            "access-policies create --principal a@example.test --role r-1 --resource=",
            vec![],
            "`resource` must not be empty",
        ),
        (
            "custom-roles update logs --description=",
            vec![],
            "`description` must not be empty",
        ),
        (
            "custom-roles create --name a/b --description d",
            vec![],
            "`name` must start with",
        ),
        (
            "scopes create --name a/b --description d",
            vec![],
            "`name` must start with",
        ),
    ] {
        for dry_run in ["", "--dry-run"] {
            let calls = calls_again(&calls);
            let world = done(World::new(usize::from(!calls.is_empty()), calls));
            let secret = match words.contains("accounts create") {
                true => "--secret-output secret",
                false => "",
            };
            let run = world.run(&format!("iam {words} {secret} {dry_run}"));
            let error = failure(&run, 1);
            assert!(error.contains(problem), "{words}: {error}");
            world.done();
        }
    }

    let file = json!({"name": "s", "resources": [{"resource_type": "x", "resource_id": ""}]});
    for dry_run in ["", "--dry-run"] {
        let world = done(World::new(0, []));
        let run = world.run_with(&format!("iam scopes create --file - {dry_run}"), &file);
        let error = failure(&run, 1);
        assert!(error.contains("needs a `resource_type`"), "{error}");
        world.done();
    }
}

/// Fields and types that the SDK does not take. A dry run says the same as the real one.
#[test]
fn a_dry_run_refuses_a_file_with_wrong_types() {
    const PROBLEM: &str = "does not have the fields and types that the service takes";
    let binding = json!({"resource_type": "x", "resource_id": "y"});
    let mut with_metadata = binding.clone();
    with_metadata["metadata"] = "text".into();
    let there = || scope("old", json!([]));
    for dry_run in ["", "--dry-run"] {
        for (resource, field, value) in [
            ("scopes", "resources", binding.clone()),
            ("scopes", "resources", json!("text")),
            ("scopes", "resources", json!([with_metadata])),
            ("scopes", "resources", Value::Null),
            ("scopes", "description", Value::Null),
            ("custom-roles", "permission_sets", json!("text")),
            ("custom-roles", "permission_sets", json!(["text"])),
            ("custom-roles", "label", Value::Null),
            ("service-accounts", "description", Value::Null),
        ] {
            let mut file = json!({"name": "lab-scope", "description": "d"});
            file[field] = value;
            let secret = match resource {
                "service-accounts" => "--secret-output secret",
                _ => "",
            };
            let world = done(World::new(0, []));
            let words = format!("iam {resource} create --file - {secret} {dry_run}");
            let error = failure(&world.run_with(&words, &file), 1);
            assert!(error.contains(PROBLEM), "{words} {file}: {error}");
            world.done();
            if resource != "scopes" {
                continue;
            }

            let world = done(World::new(1, [get(SCOPE, there())]));
            let words = format!("iam scopes replace lab-scope --file - {dry_run}");
            let error = failure(&world.run_with(&words, &file), 1);
            assert!(error.contains(PROBLEM), "{words} {file}: {error}");
            world.done();

            for calls in [
                vec![list(SCOPES, &[])],
                vec![list(SCOPES, &[there()]), get(SCOPE, there())],
            ] {
                let world = done(World::new(1, calls));
                let words = format!("iam scopes import --file - --output json {dry_run}");
                let run = world.run_with(&words, &json!([file]));
                assert_eq!(run.code(), Some(1), "{words} {file}: {}", run.stderr_text());
                let report: Value = serde_json::from_slice(run.stdout()).unwrap_or_default();
                assert_eq!(report[0]["result"], "failed", "{words} {file}");
                let detail = report[0]["detail"].as_str().unwrap_or_default();
                assert!(detail.contains(PROBLEM), "{words} {file}: {detail}");
                world.done();
            }
        }
    }
}

/// The SDK compares the ID exactly, so it has to get the spelling that the scope has.
#[test]
fn the_case_of_a_workspace_uuid_does_not_matter() {
    let (lower, upper) = (
        "abcdefab-0000-4000-8000-000000000001",
        "ABCDEFAB-0000-4000-8000-000000000001",
    );
    for (verb, there, typed, sent) in [
        ("bind", json!([]), upper, json!([bound(lower)])),
        ("bind", json!([bound(lower)]), upper, json!([bound(lower)])),
        ("bind", json!([bound(upper)]), lower, json!([bound(upper)])),
        ("unbind", json!([bound(lower)]), upper, json!([])),
        ("unbind", json!([bound(upper)]), lower, json!([])),
    ] {
        for flags in [
            "--workspace-id",
            "--resource-type airs_workspace --resource-id",
        ] {
            let (force, sign_ins) = match verb {
                "unbind" => ("--force", 2),
                _ => ("", 1),
            };
            let calls = [
                Call(Expect::get(SCOPE).times(2), 200, scope("d", there.clone())),
                put(
                    SCOPE,
                    sent_scope("d", sent.clone()),
                    scope("d", sent.clone()),
                ),
            ];
            let world = done(World::new(sign_ins, calls));
            let run = world.run(&format!(
                "iam scopes {verb} lab-scope {flags} {typed} {force}"
            ));
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            world.done();
        }
    }

    let both = scope("d", json!([bound(lower), bound(upper)]));
    let world = done(World::new(1, [get(SCOPE, both)]));
    let words = format!("iam scopes unbind lab-scope --workspace-id {lower} --force");
    let error = failure(&world.run(&words), 1);
    assert!(error.contains("more than once"), "{error}");
    world.done();
}

/// Otherwise a dry run would promise what the SDK refuses.
#[test]
fn a_blank_value_is_a_usage_error_that_names_its_flag() {
    let world = done(World::new(0, []));
    for (words, flag) in [
        ("scopes assign s --role x --principal", "--principal"),
        ("scopes assign s --principal x --role", "--role"),
        ("scopes bind s --workspace-id", "--workspace-id"),
        (
            "scopes bind s --resource-type x --resource-id",
            "--resource-id",
        ),
        (
            "scopes unbind s --resource-id x --resource-type",
            "--resource-type",
        ),
        ("users verify --email", "--email"),
        ("access-policies list --role", "--role"),
    ] {
        for blank in ["", " ", " x"] {
            let error = failure(
                &done(world.runner(&format!("iam {words}")).args([blank]).run()),
                2,
            );
            assert!(error.contains(&format!("value for `{flag}")), "{error}");
        }
    }
    world.done();
}

#[test]
fn the_metadata_of_a_binding_is_kept() {
    let mut with_metadata = bound(WORKSPACE);
    with_metadata["metadata"] = json!([{"note": "kept"}]);
    let after = json!([with_metadata, bound(OTHER_WORKSPACE)]);
    let calls = [
        Call(
            Expect::get(SCOPE).times(2),
            200,
            scope("d", json!([with_metadata])),
        ),
        put(
            SCOPE,
            sent_scope("d", after.clone()),
            scope("d", after.clone()),
        ),
    ];
    let world = done(World::new(1, calls));
    let words = format!("iam scopes bind lab-scope --workspace-id {OTHER_WORKSPACE}");
    let run = world.run(&words);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn hand_written_columns_show_their_fields() {
    for (words, calls, shown) in [
        (
            "scopes assign lab-scope --principal a@example.test --role r-1",
            vec![
                get(SCOPE, scope("d", json!([]))),
                Call(Expect::post(POLICIES).any_body(), 201, policy()),
            ],
            "ID:        p-1\nPrincipal: a@example.test\nRole:      r-1\nResource:  prn:1::::\n",
        ),
        (
            "users verify --email a@example.test",
            vec![Call(
                Expect::get("/iam/v1/sso_users").query("email", "a@example.test"),
                200,
                json!({"profile_exists": true}),
            )],
            "Profile exists: true\n",
        ),
    ] {
        let world = done(World::new(1, calls));
        assert_eq!(world.run(&format!("iam {words}")).stdout_text(), shown);
        world.done();
    }
}

/// A part of a list, or an answer that is none, is never shown as the whole or used to find an item.
#[test]
fn a_list_that_is_not_whole_is_an_error() {
    let part = |item: Value| json!({"count": 2, "items": [item]});
    let role = json!({"name": "r-1"});
    for (resource, path, item) in [
        ("roles", "/iam/v1/roles", role.clone()),
        ("custom-roles", ROLES, custom_role("d")),
        ("permissions", "/iam/v1/permissions", role.clone()),
        ("permission-sets", "/iam/v1/permission_sets", role),
        ("service-accounts", ACCOUNTS, account()),
        ("access-policies", POLICIES, policy()),
        ("scopes", SCOPES, scope("d", json!([]))),
    ] {
        for (answer, problem) in [
            (part(item), "fewer different items than it announced"),
            (json!({"count": 3, "items": []}), "than it announced"),
            (json!({}), "does not understand"),
            (json!({"count": 0, "items": null}), "does not understand"),
        ] {
            let world = done(World::new(1, [get(path, answer)]));
            let error = failure(&world.run(&format!("iam {resource} list")), 1);
            assert!(error.contains(problem), "{resource}: {error}");
            world.done();
        }
    }
    for verb in ["delete", "reset --secret-output secret"] {
        let world = done(World::new(1, [get(ACCOUNTS, part(account()))]));
        let run = world.run(&format!("iam service-accounts {verb} ci --force"));
        assert!(failure(&run, 1).contains("than it announced"));
        world.done();
    }
    // What was asked for is there, and a message says that there is more.
    let world = done(World::new(1, [get(ACCOUNTS, part(account()))]));
    let run = world.run("iam service-accounts list --limit 1");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stderr_text().contains("--all"));
    world.done();
}

#[test]
fn verify_hides_what_looks_like_a_secret_and_needs_an_answer() {
    let request = || Expect::get("/iam/v1/sso_users").query("email", "a@example.test");
    let words = "iam users verify --email a@example.test --output json";
    let answer = json!({"profile_exists": true, "access_token": "zz-top", "note": "n"});
    let world = done(World::new(1, [Call(request(), 200, answer)]));
    assert_eq!(
        data(&world.run(words)),
        json!({"profile_exists": true, "access_token": "[redacted]", "note": "n"})
    );
    world.done();

    for answer in [json!({}), json!({"profile_exists": "yes"})] {
        let world = done(World::new(1, [Call(request(), 200, answer)]));
        let error = failure(&world.run(words), 1);
        assert!(error.contains("did not say"), "{error}");
        world.done();
    }
}
