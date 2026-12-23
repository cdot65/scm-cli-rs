//! `scm workflows workspace-bootstrap` against the fixture: the plan, each step with a refusal and with a lost
//! answer, and the commands that it prints, which a shell then runs.

use std::time::Duration;

use scm_cli_test_harness::{
    Expect, Fixture, HarnessError, Reply, Run, Runner, Sandbox, Signal, TestTenant,
};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_scm");
const WORKSPACES: &str = "/airs/workspace/v1/workspaces";
const SCOPES: &str = "/iam/v1/scopes";
const SCOPE: &str = "/iam/v1/scopes/harbour_desk";
const POLICIES: &str = "/iam/v1/access_policies";
const NAME: &str = "Harbour Desk";
const ID: &str = "00000000-0000-4000-8000-0000000000a1";
const OTHER_ID: &str = "00000000-0000-4000-8000-0000000000b2";
const MIRA: &str = "mira@example.com";
const ROBOT: &str = "tide:robot@example.com";

/// A new scope and one role.
const NEW: [&str; 6] = [
    "--workspace-name",
    NAME,
    "--scope-name",
    "harbour_desk",
    "--assign",
    "mira@example.com:lab_reader",
];

const BIND: &str = "scm iam scopes bind harbour_desk --workspace-id 00000000-0000-4000-8000-0000000000a1 --tenant lab";
const ASSIGN: &str = "scm iam scopes assign harbour_desk --principal mira@example.com --role lab_reader --tenant lab";
const CREATE_SCOPE: &str = "scm iam scopes create --name harbour_desk --tenant lab";
const LOOK_FOR_SCOPE: &str = "scm iam scopes get harbour_desk --tenant lab";
const DELETE_SCOPE: &str = "scm iam scopes delete harbour_desk --tenant lab";
const LOOK_FOR_WORKSPACE: &str = "scm airs workspaces list --name 'Harbour Desk' --tenant lab";
const GO_ON: &str = "scm workflows workspace-bootstrap --workspace-name 'Harbour Desk' --scope-name harbour_desk \
                     --existing-scope --assign mira@example.com:lab_reader --tenant lab";

struct World {
    sandbox: Sandbox,
    fixture: Fixture,
    tenant: TestTenant,
}

impl World {
    /// The program will sign in `sign_ins` times.
    fn new(sign_ins: usize) -> Self {
        let (sandbox, fixture) = (done(Sandbox::new()), done(Fixture::start()));
        let tenant = fixture.tenant();
        // Only the endpoints that it needs. A request to another would leave this machine.
        let file = format!(
            "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
             [endpoints]\ntoken = \"{}\"\nsase = \"{}\"\n",
            tenant.tsg_id,
            tenant.client_id,
            tenant.client_secret,
            fixture.token_url(),
            fixture.url(),
        );
        done(sandbox.write_config("tenants/lab.toml", file));
        done(sandbox.write_config("selected-tenant", "lab\n"));
        for _ in 0..sign_ins {
            fixture.expect_token(&tenant);
        }
        Self {
            sandbox,
            fixture,
            tenant,
        }
    }

    fn expect(&self, expect: Expect, reply: Reply) {
        let expect = expect.bearer(&self.tenant.access_token);
        self.fixture.expect(expect, reply);
    }

    /// The service has these workspaces with the name.
    fn named(&self, name: &str, workspaces: &[Value]) {
        let expect = Expect::get(WORKSPACES)
            .query("exact_name", name)
            .query("limit", "100")
            .query("offset", "0");
        let count = workspaces.len();
        let answer =
            json!({"workspaces": workspaces, "total_count": count, "limit": 100, "offset": 0});
        self.expect(expect, Reply::json(200, answer));
    }

    fn reads_scope(&self, reply: Reply) {
        self.expect(Expect::get(SCOPE), reply);
    }

    fn has_role(&self, name: &str) {
        let answer = json!({"name": name, "label": "Reader"});
        self.expect(
            Expect::get(format!("/iam/v1/roles/{name}")),
            Reply::json(200, answer),
        );
    }

    /// Everything that is read before the first change of [`NEW`].
    fn is_free(&self) {
        self.named(NAME, &[]);
        self.reads_scope(refused(404));
        self.has_role("lab_reader");
    }

    fn makes_scope(&self, reply: Reply) {
        let body = json!({"name": "harbour_desk", "description": "", "resources": []});
        self.expect(Expect::post(SCOPES).json(body), reply);
    }

    fn makes_workspace(&self, reply: Reply) {
        let body = json!({"name": NAME, "scope_name": "harbour_desk"});
        self.expect(Expect::post(WORKSPACES).json(body), reply);
    }

    fn binds(&self, reply: Reply) {
        self.reads_scope(Reply::json(200, scope(&[])));
        let body = json!({
            "name": "harbour_desk", "description": "",
            "resources": [{"resource_type": "airs_workspace", "resource_id": ID}],
        });
        self.expect(Expect::put(SCOPE).json(body), reply);
    }

    fn assigns(&self, principal: &str, role: &str, reply: Reply) {
        self.expect(
            Expect::post(POLICIES).json(self.policy(principal, role)),
            reply,
        );
    }

    fn policy(&self, principal: &str, role: &str) -> Value {
        let resource = format!("prn:{}::::harbour_desk", self.tenant.tsg_id);
        json!({"principal": principal, "role": role, "resource": resource})
    }

    fn assigned(&self, principal: &str, role: &str) {
        let mut policy = self.policy(principal, role);
        policy["id"] = json!("policy-1");
        self.assigns(principal, role, Reply::json(201, policy));
    }

    fn start(&self, words: &[&str]) -> Runner<'_> {
        let start = ["workflows", "workspace-bootstrap", "--output", "json"];
        Runner::new(&self.sandbox, SCM).args(start).args(words)
    }

    #[track_caller]
    fn run(&self, words: &[&str]) -> Run {
        done(self.start(words).run())
    }

    /// Lets a shell run a command as it was printed.
    #[track_caller]
    fn types(&self, command: &str) -> Run {
        let script = format!("scm() {{ \"$0\" \"$@\"; }}\n{command}");
        let runner = Runner::new(&self.sandbox, "/bin/sh");
        done(runner.args(["-c", &script, SCM]).run())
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

fn refused(status: u16) -> Reply {
    // Without this header, HTTP 403 makes the SDK sign in again.
    Reply::json(status, json!({"message": "no"})).header("x-opa-decision", "false")
}

/// Nobody knows what the service did.
fn lost() -> Reply {
    Reply::empty(502)
}

fn scope(workspaces: &[&str]) -> Value {
    let bound = workspaces
        .iter()
        .map(|id| json!({"resource_type": "airs_workspace", "resource_id": id}));
    let resources: Vec<Value> = bound.collect();
    json!({"id": "harbour_desk:1", "name": "harbour_desk", "tsg_id": "1", "description": "", "resources": resources})
}

fn workspace(id: &str) -> Value {
    json!({
        "id": id, "name": NAME, "description": null, "scope_name": "harbour_desk", "is_default": false, "status": "pending",
        "tsg_id": "1", "created_at": "2026-12-01T00:00:00Z", "updated_at": "2026-12-01T00:00:00Z",
        "created_by": "someone",
    })
}

fn made_scope() -> Reply {
    Reply::json(200, scope(&[]))
}

fn made_workspace() -> Reply {
    Reply::json(201, workspace(ID))
}

fn bound() -> Reply {
    Reply::json(200, scope(&[ID]))
}

/// The rows of the report.
#[track_caller]
fn report(run: &Run) -> Vec<Value> {
    serde_json::from_slice(run.stdout())
        .unwrap_or_else(|error| panic!("{error}: {}", run.stderr_text()))
}

/// The results of the steps, in their order.
#[track_caller]
fn results(run: &Run) -> Vec<String> {
    let report = report(run);
    let results = report.iter().map(|step| step["result"].as_str());
    let results = results.map(|result| result.unwrap_or_default().to_owned());
    results.collect()
}

#[track_caller]
fn details(run: &Run) -> String {
    let report = report(run);
    let details = report.iter().filter_map(|step| step["detail"].as_str());
    details.collect::<Vec<_>>().join("\n")
}

/// The commands in a message, which stand between backticks and begin with a program.
fn commands(run: &Run) -> Vec<String> {
    let text = run.stderr_text().into_owned();
    let quoted = text.split('`').skip(1).step_by(2);
    let commands = quoted.filter(|text| text.starts_with("scm ") || text.starts_with("airs "));
    commands.map(str::to_owned).collect()
}

/// Checks a run that a problem stopped in the middle.
#[track_caller]
fn stops(run: &Run, expected: &[&str], printed: &[&str]) {
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    assert_eq!(results(run), expected, "{}", run.stderr_text());
    assert_eq!(commands(run), printed, "{}", run.stderr_text());
}

/// Checks a run that stopped before it changed something.
#[track_caller]
fn changes_nothing(run: &Run, code: i32) -> String {
    let error = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(code), "{error}");
    assert_eq!(run.stdout_text(), "");
    error
}

#[track_caller]
fn says(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "`{part}` is missing: {text}");
    }
}

#[test]
fn every_step_is_done() {
    let world = World::new(1);
    let robot = world.tenant.client_id.clone();
    world.is_free();
    world.has_role("lab_writer");
    let custom = json!({"name": "tides", "id": format!("tides:{}", world.tenant.tsg_id)});
    world.expect(
        Expect::get("/iam/v1/custom_roles/tides"),
        Reply::json(200, custom),
    );
    world.expect(
        Expect::post(SCOPES).json(
            json!({"name": "harbour_desk", "description": "For the night shift", "resources": []}),
        ),
        made_scope(),
    );
    world.expect(
        Expect::post(WORKSPACES).json(json!({
            "name": NAME, "scope_name": "harbour_desk", "description": "For the night shift",
        })),
        made_workspace(),
    );
    world.binds(bound());
    let tides = format!("tides:{}", world.tenant.tsg_id);
    world.assigned(MIRA, "lab_reader");
    // The principal has a colon too.
    world.assigned(ROBOT, &tides);
    world.assigned(&robot, "lab_writer");
    let assign = format!("{ROBOT}:{tides}");
    let more = [
        "--description",
        "For the night shift",
        "--assign",
        &assign,
        "--assign-self",
        "lab_writer",
    ];
    let run = world.run(&[&NEW[..], &more].concat());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(results(&run), ["done"; 6]);
    says(&details(&run), &[ID]);
    // It does not wait, and says how to look.
    says(&run.stderr_text(), &["pending", "later"]);
    let look = format!("scm airs workspaces get {ID} --tenant lab");
    assert_eq!(commands(&run), [look]);
    world.done();
}

#[test]
fn without_a_role_only_the_root_can_use_it() {
    let world = World::new(1);
    world.named(NAME, &[]);
    world.reads_scope(refused(404));
    world.makes_scope(made_scope());
    world.makes_workspace(made_workspace());
    world.binds(bound());
    let run = world.run(&NEW[..4]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(results(&run), ["done"; 3]);
    says(&run.stderr_text(), &["nobody", "root"]);
    world.done();
}

#[test]
fn a_scope_without_a_name_gets_one_that_a_dry_run_cannot_know() {
    let world = World::new(2);
    let words = ["--workspace-name", NAME];
    world.named(NAME, &[]);
    let run = world.run(&[&words[..], &["--dry-run"]].concat());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(results(&run), ["would do"; 3]);
    says(&details(&run), &["random"]);

    world.named(NAME, &[]);
    // The name that it sends is not known here either.
    world.expect(Expect::post(SCOPES).any_body(), refused(400));
    let run = world.run(&words);
    stops(&run, &["failed", "not tried", "not tried"], &[]);
    assert!(
        run.stdout_text().contains("ws_harbour_desk_"),
        "{}",
        run.stdout_text()
    );
    world.done();
}

#[test]
fn a_dry_run_looks_and_changes_nothing() {
    let world = World::new(2);
    world.is_free();
    let run = world.run(&[&NEW[..], &["--dry-run"]].concat());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(results(&run), ["would do"; 4]);
    says(
        &run.stderr_text(),
        &["dry run", "nothing changed", "cannot be deleted"],
    );

    world.named(NAME, &[]);
    world.reads_scope(Reply::json(200, scope(&[OTHER_ID])));
    world.has_role("lab_reader");
    let run = world.run(&[&NEW[..], &["--existing-scope", "--dry-run"]].concat());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(
        results(&run),
        ["there already", "would do", "would do", "would do"]
    );
    world.done();
}

#[test]
fn an_existing_scope_keeps_its_bindings() {
    let world = World::new(1);
    world.named(NAME, &[]);
    let old = scope(&[OTHER_ID]);
    world.reads_scope(Reply::json(200, old.clone()));
    world.makes_workspace(made_workspace());
    world.reads_scope(Reply::json(200, old));
    let both = json!([
        {"resource_type": "airs_workspace", "resource_id": OTHER_ID},
        {"resource_type": "airs_workspace", "resource_id": ID},
    ]);
    let body = json!({"name": "harbour_desk", "description": "", "resources": both});
    world.expect(
        Expect::put(SCOPE).json(body),
        Reply::json(200, scope(&[OTHER_ID, ID])),
    );
    let run = world.run(&[&NEW[..4], &["--existing-scope"]].concat());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(results(&run), ["there already", "done", "done"]);
    // Whoever had a role on the scope can use the workspace now.
    let said = run.stderr_text();
    says(&said, &["already have on the scope"]);
    assert!(!said.contains("nobody"), "{said}");
    world.done();
}

#[test]
fn a_scope_that_is_refused_leaves_nothing() {
    let world = World::new(1);
    world.is_free();
    world.makes_scope(refused(403));
    let run = world.run(&NEW);
    stops(
        &run,
        &["failed", "not tried", "not tried", "not tried"],
        &[],
    );
    says(&run.stderr_text(), &["nothing was made"]);
    world.done();
}

#[test]
fn a_scope_with_a_lost_answer_is_not_known() {
    // HTTP 408 does not say how far the request came.
    for reply in [lost(), refused(408)] {
        let world = World::new(3);
        world.is_free();
        world.makes_scope(reply);
        let run = world.run(&NEW);
        stops(
            &run,
            &["not known", "not tried", "not tried", "not tried"],
            &[LOOK_FOR_SCOPE, GO_ON, DELETE_SCOPE],
        );

        world.reads_scope(made_scope());
        assert_eq!(world.types(LOOK_FOR_SCOPE).code(), Some(0));
        world.named(NAME, &[]);
        world.reads_scope(made_scope());
        world.has_role("lab_reader");
        world.makes_workspace(made_workspace());
        world.binds(bound());
        world.assigned(MIRA, "lab_reader");
        let run = world.types(GO_ON);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        world.done();
    }
}

#[test]
fn a_refused_workspace_takes_its_new_scope_along() {
    let world = World::new(1);
    world.is_free();
    world.makes_scope(made_scope());
    world.makes_workspace(refused(400));
    world.expect(Expect::delete(SCOPE), Reply::empty(204));
    let run = world.run(&NEW);
    stops(&run, &["failed", "failed", "not tried", "not tried"], &[]);
    says(&details(&run), &["deleted again"]);
    says(&run.stderr_text(), &["nothing is left"]);
    world.done();
}

#[test]
fn a_scope_that_was_there_is_never_deleted() {
    let world = World::new(1);
    world.named(NAME, &[]);
    world.reads_scope(made_scope());
    world.has_role("lab_reader");
    world.makes_workspace(refused(400));
    let run = world.run(&[&NEW[..], &["--existing-scope"]].concat());
    stops(
        &run,
        &["there already", "failed", "not tried", "not tried"],
        &[],
    );
    world.done();
}

#[test]
fn a_scope_that_could_not_be_deleted_has_its_commands() {
    for (reply, result, printed) in [
        (refused(403), "done", &[GO_ON, DELETE_SCOPE][..]),
        (lost(), "not known", &[LOOK_FOR_SCOPE, GO_ON, DELETE_SCOPE]),
        (
            refused(408),
            "not known",
            &[LOOK_FOR_SCOPE, GO_ON, DELETE_SCOPE],
        ),
    ] {
        let world = World::new(2);
        world.is_free();
        world.makes_scope(made_scope());
        world.makes_workspace(refused(400));
        world.expect(Expect::delete(SCOPE), reply);
        let run = world.run(&NEW);
        stops(&run, &[result, "failed", "not tried", "not tried"], printed);
        // It asks, and nobody is there to answer. It finds the scope first.
        world.reads_scope(made_scope());
        let run = world.types(DELETE_SCOPE);
        says(&run.stderr_text(), &["--force"]);
        world.done();
    }
}

#[test]
fn a_workspace_with_a_lost_answer_is_not_known() {
    let elsewhere = {
        let mut workspace = workspace(ID);
        workspace["scope_name"] = json!("another");
        Reply::json(201, workspace)
    };
    for reply in [lost(), elsewhere] {
        let world = World::new(3);
        world.is_free();
        world.makes_scope(made_scope());
        world.makes_workspace(reply);
        let run = world.run(&NEW);
        stops(
            &run,
            &["done", "not known", "not tried", "not tried"],
            &[LOOK_FOR_WORKSPACE, GO_ON],
        );
        says(&run.stderr_text(), &["cannot be deleted"]);

        world.named(NAME, &[workspace(ID)]);
        assert_eq!(world.types(LOOK_FOR_WORKSPACE).code(), Some(0));
        // It is there after all, so the same workflow changes nothing and says how to finish it.
        world.named(NAME, &[workspace(ID)]);
        world.reads_scope(made_scope());
        let run = world.types(GO_ON);
        changes_nothing(&run, 1);
        assert_eq!(commands(&run), [BIND, ASSIGN]);
        world.done();
    }
}

/// The SDK takes HTTP 408 for a refusal and deletes the scope, but the workspace may be there.
#[test]
fn a_workspace_that_timed_out_is_not_called_failed() {
    let world = World::new(5);
    world.is_free();
    world.makes_scope(made_scope());
    world.makes_workspace(refused(408));
    world.expect(Expect::delete(SCOPE), Reply::empty(204));
    let run = world.run(&NEW);
    let again = GO_ON.replace(" --existing-scope", "");
    stops(
        &run,
        &["failed", "not known", "not tried", "not tried"],
        &[LOOK_FOR_WORKSPACE, &again],
    );
    let said = run.stderr_text();
    assert!(!said.contains("nothing is left"), "{said}");
    says(
        &said,
        &[
            "3 of 4 steps are not done, and it is not known whether 1 more is",
            "scope harbour_desk was deleted again",
        ],
    );

    // It is there after all, and its scope is gone. The commands make that again first.
    world.named(NAME, &[workspace(ID)]);
    world.reads_scope(refused(404));
    let run = world.types(&again);
    changes_nothing(&run, 1);
    says(&run.stderr_text(), &["harbour_desk, which is not there"]);
    assert_eq!(commands(&run), [CREATE_SCOPE, BIND, ASSIGN]);
    world.makes_scope(made_scope());
    let run = world.types(CREATE_SCOPE);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.reads_scope(made_scope());
    world.binds(bound());
    assert_eq!(world.types(BIND).code(), Some(0));
    world.reads_scope(made_scope());
    world.assigned(MIRA, "lab_reader");
    assert_eq!(world.types(ASSIGN).code(), Some(0));
    world.done();
}

#[test]
fn a_binding_that_is_not_done_is_finished_by_its_commands() {
    let other = Reply::json(200, scope(&[]));
    for (reply, result) in [
        (refused(403), "failed"),
        (lost(), "not known"),
        (refused(408), "not known"),
        (other, "not known"),
    ] {
        let world = World::new(3);
        world.is_free();
        world.makes_scope(made_scope());
        world.makes_workspace(made_workspace());
        world.binds(reply);
        let run = world.run(&NEW);
        stops(
            &run,
            &["done", "done", result, "not tried"],
            &[BIND, ASSIGN],
        );
        let count = match result {
            "failed" => "2 of 4 steps are not done.",
            _ => "1 of 4 steps is not done, and it is not known whether 1 more is.",
        };
        says(
            &run.stderr_text(),
            &[count, "cannot be deleted", "`bind` changes nothing"],
        );

        // Each of these commands finds the scope first.
        world.reads_scope(made_scope());
        world.binds(bound());
        assert_eq!(world.types(BIND).code(), Some(0));
        world.reads_scope(made_scope());
        world.assigned(MIRA, "lab_reader");
        assert_eq!(world.types(ASSIGN).code(), Some(0));
        world.done();
    }
}

#[test]
fn one_role_that_fails_does_not_keep_the_others_back() {
    let world = World::new(2);
    world.is_free();
    world.has_role("lab_writer");
    world.makes_scope(made_scope());
    world.makes_workspace(made_workspace());
    world.binds(bound());
    world.assigns(MIRA, "lab_reader", refused(403));
    world.assigns(ROBOT, "lab_reader", lost());
    world.assigns(MIRA, "lab_writer", refused(409));
    world.assigned(ROBOT, "lab_writer");
    let more = [
        "--assign",
        "tide:robot@example.com:lab_reader",
        "--assign",
        "mira@example.com:lab_writer",
        "--assign",
        "tide:robot@example.com:lab_writer",
    ];
    let run = world.run(&[&NEW[..], &more].concat());
    let robot = "scm iam scopes assign harbour_desk --principal tide:robot@example.com --role lab_reader --tenant lab";
    stops(
        &run,
        &[
            "done",
            "done",
            "done",
            "failed",
            "not known",
            "there already",
            "done",
        ],
        &[ASSIGN, robot],
    );
    world.reads_scope(made_scope());
    world.assigned(ROBOT, "lab_reader");
    assert_eq!(world.types(robot).code(), Some(0));
    world.done();
}

#[test]
fn a_role_that_is_there_already_is_no_failure() {
    let world = World::new(1);
    world.is_free();
    world.makes_scope(made_scope());
    world.makes_workspace(made_workspace());
    world.binds(bound());
    world.assigns(MIRA, "lab_reader", refused(409));
    let run = world.run(&NEW);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(results(&run), ["done", "done", "done", "there already"]);
    world.done();
}

/// The answer was lost, but the service did give the role.
#[test]
fn a_role_that_is_not_known_can_be_there_already() {
    let world = World::new(2);
    world.is_free();
    world.makes_scope(made_scope());
    world.makes_workspace(made_workspace());
    world.binds(bound());
    world.assigns(MIRA, "lab_reader", lost());
    let run = world.run(&NEW);
    stops(&run, &["done", "done", "done", "not known"], &[ASSIGN]);
    let said = run.stderr_text();
    says(
        &said,
        &[
            "it is not known whether 1 of 4 steps is done",
            "HTTP 409, the role is there already",
        ],
    );
    assert!(!said.contains("not done"), "{said}");

    // That is what its command then says.
    world.reads_scope(made_scope());
    world.assigns(MIRA, "lab_reader", refused(409));
    let run = world.types(ASSIGN);
    assert_eq!(run.code(), Some(1));
    says(&run.stderr_text(), &["HTTP 409"]);
    world.done();
}

/// Ctrl-C while each step waits for its answer.
#[test]
fn an_interrupted_run_says_what_is_there() {
    // One for signing in and three that read come first.
    let cases: [(usize, &[&str], &[&str]); 4] = [
        (
            5,
            &["not known", "not tried", "not tried", "not tried"],
            &[LOOK_FOR_SCOPE, GO_ON, DELETE_SCOPE],
        ),
        (
            6,
            &["done", "not known", "not tried", "not tried"],
            &[LOOK_FOR_WORKSPACE, GO_ON],
        ),
        (
            8,
            &["done", "done", "not known", "not tried"],
            &[BIND, ASSIGN],
        ),
        (9, &["done", "done", "done", "not known"], &[ASSIGN]),
    ];
    for (requests, expected, printed) in cases {
        let world = World::new(1);
        world.is_free();
        let reply = |at: usize, reply: Reply| {
            if at == requests {
                Reply::stall()
            } else {
                reply
            }
        };
        world.makes_scope(reply(5, made_scope()));
        if requests > 5 {
            world.makes_workspace(reply(6, made_workspace()));
        }
        if requests > 6 {
            world.binds(reply(8, bound()));
        }
        if requests > 8 {
            world.assigns(MIRA, "lab_reader", Reply::stall());
        }
        let running = done(world.start(&NEW).start());
        let limit = Duration::from_secs(20);
        done(world.fixture.wait_for_requests(requests, limit));
        done(running.signal(Signal::Interrupt));
        let run = done(running.finish());
        assert_eq!(run.code(), Some(130), "{}", run.stderr_text());
        assert_eq!(results(&run), expected);
        assert_eq!(commands(&run), printed);
        world.done();
    }
}

#[test]
fn quiet_still_says_how_to_go_on() {
    let world = World::new(1);
    world.is_free();
    world.makes_scope(made_scope());
    world.makes_workspace(made_workspace());
    world.binds(lost());
    let run = world.run(&[&NEW[..], &["--quiet"]].concat());
    assert_eq!(commands(&run), [BIND, ASSIGN]);
    world.done();
}

/// The report can be lost, for example on a full disk, but not what is there now.
#[cfg(target_os = "linux")]
#[test]
fn a_report_that_cannot_be_written_does_not_hide_the_commands() {
    let world = World::new(1);
    world.is_free();
    world.makes_scope(made_scope());
    world.makes_workspace(made_workspace());
    world.binds(lost());
    let full = std::fs::File::options().write(true).open("/dev/full");
    let run = done(world.start(&NEW).stdout_to(full.unwrap()).run());
    assert_eq!(run.code(), Some(1));
    assert_eq!(commands(&run), [BIND, ASSIGN]);
    world.done();
}

#[test]
fn a_workspace_that_is_there_is_finished_with_other_commands() {
    let world = World::new(3);
    for more in [&[][..], &["--dry-run"]] {
        world.named(NAME, &[workspace(ID)]);
        world.reads_scope(made_scope());
        let run = world.run(&[&NEW[..], more].concat());
        let error = changes_nothing(&run, 1);
        says(&error, &["nothing changed", "HTTP 409"]);
        assert_eq!(commands(&run), [BIND, ASSIGN]);
    }
    // Which one is meant, only the user can say. Each has its own scope.
    let mut other = workspace(OTHER_ID);
    other["scope_name"] = json!("night_desk");
    world.named(NAME, &[workspace(ID), other]);
    // Its commands may still work if the scope cannot be read now.
    world.reads_scope(refused(403));
    world.expect(Expect::get("/iam/v1/scopes/night_desk"), made_scope());
    let run = world.run(&NEW);
    let error = changes_nothing(&run, 1);
    says(
        &error,
        &["2 workspaces", "nothing changed", "could not be read"],
    );
    let night = |command: &str| {
        command
            .replace("harbour_desk", "night_desk")
            .replace(ID, OTHER_ID)
    };
    assert_eq!(commands(&run), [BIND, ASSIGN, &night(BIND), &night(ASSIGN)]);
    world.done();
}

#[test]
fn a_scope_that_is_gone_is_made_again_with_its_description() {
    let world = World::new(2);
    let description = "Mira's desk";
    world.named(NAME, &[workspace(ID)]);
    world.reads_scope(refused(404));
    let run = world.run(&[&NEW[..], &["--description", description]].concat());
    changes_nothing(&run, 1);
    let create = commands(&run).swap_remove(0);
    let body = json!({"name": "harbour_desk", "description": description, "resources": []});
    world.expect(Expect::post(SCOPES).json(body), made_scope());
    let run = world.types(&create);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn the_scope_has_to_be_as_the_flags_say() {
    let world = World::new(3);
    world.named(NAME, &[]);
    world.reads_scope(made_scope());
    let error = changes_nothing(&world.run(&NEW), 1);
    says(&error, &["--existing-scope", "nothing changed"]);

    let existing = [&NEW[..], &["--existing-scope"]].concat();
    world.named(NAME, &[]);
    world.reads_scope(refused(404));
    let error = changes_nothing(&world.run(&existing), 1);
    says(&error, &["--existing-scope", "nothing changed"]);

    // The binding would lose what the SDK does not send.
    world.named(NAME, &[]);
    let mut odd = scope(&[]);
    odd["colour"] = json!("blue");
    world.reads_scope(Reply::json(200, odd));
    let error = changes_nothing(&world.run(&existing), 1);
    says(&error, &["would be lost", "nothing changed"]);
    world.done();
}

#[test]
fn a_role_has_to_be_there() {
    let world = World::new(3);
    world.named(NAME, &[]);
    world.reads_scope(refused(404));
    world.expect(Expect::get("/iam/v1/roles/lab_reader"), refused(404));
    let error = changes_nothing(&world.run(&NEW), 1);
    says(&error, &["`--assign`", "TSG ID", "nothing changed"]);

    let own = format!("mira@example.com:tides:{}", world.tenant.tsg_id);
    let words = ["--workspace-name", NAME, "--assign", &own];
    world.named(NAME, &[]);
    world.expect(Expect::get("/iam/v1/custom_roles/tides"), refused(404));
    let error = changes_nothing(&world.run(&words), 1);
    says(&error, &["custom role", "nothing changed"]);

    // The role of another tenant cannot be looked up in this one.
    world.named(NAME, &[]);
    let words = [
        "--workspace-name",
        NAME,
        "--assign",
        "mira@example.com:tides:99",
        "--dry-run",
    ];
    let run = world.run(&words);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    says(&details(&run), &["not checked"]);
    world.done();
}

/// The service account may lack the right to look, and then nothing is changed.
#[test]
fn what_cannot_be_read_stops_it_before_the_first_change() {
    for failing in 0..3 {
        for reply in [|| refused(403), || Reply::json(200, json!([]))] {
            let world = World::new(1);
            if failing == 0 {
                let list = Expect::get(WORKSPACES)
                    .query("exact_name", NAME)
                    .query("limit", "100")
                    .query("offset", "0");
                world.expect(list, reply());
            } else {
                world.named(NAME, &[]);
            }
            match failing {
                0 => {}
                1 => world.reads_scope(reply()),
                _ => {
                    world.reads_scope(refused(404));
                    world.expect(Expect::get("/iam/v1/roles/lab_reader"), reply());
                }
            }
            let error = changes_nothing(&world.run(&NEW), 1);
            says(&error, &["nothing changed"]);
            assert!(!error.contains("may already have acted"), "{error}");
            world.done();
        }
    }
}

/// A shell takes the printed commands as they are, whatever the names have in them.
#[test]
fn printed_commands_survive_a_shell() {
    let name = "--it's \"$HOME\" & `more`; *";
    let principal = "-odd 'one'$x@example.com";
    let world = World::new(3);
    world.named(name, &[]);
    world.reads_scope(refused(404));
    world.has_role("lab_reader");
    world.makes_scope(made_scope());
    let mut body = json!({"name": name, "scope_name": "harbour_desk"});
    world.expect(Expect::post(WORKSPACES).json(body.clone()), lost());
    let assign = format!("--assign={principal}:lab_reader");
    let typed = format!("--workspace-name={name}");
    let words = [&typed, "--scope-name", "harbour_desk", &assign];
    let run = world.run(&words);
    assert_eq!(results(&run)[1], "not known");
    // The name has backticks of its own, so the commands are found by what follows them.
    let error = run.stderr_text().into_owned();
    let command = |start: &str| {
        let from = &error[error.find(start).unwrap()..];
        let end = from.find("--tenant lab`").unwrap() + "--tenant lab".len();
        from[..end].to_owned()
    };
    world.named(name, &[]);
    let run = world.types(&command("scm airs workspaces list"));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

    world.named(name, &[]);
    world.reads_scope(made_scope());
    world.has_role("lab_reader");
    world.expect(Expect::post(WORKSPACES).json(body.take()), made_workspace());
    world.binds(lost());
    let run = world.types(&command("scm workflows"));
    let error = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(1), "{error}");
    let from = &error[error.find("scm iam scopes assign").unwrap()..];
    let assign = &from[..from.find('`').unwrap()];
    done(world.fixture.verify());

    let world = World::new(1);
    world.reads_scope(made_scope());
    world.assigned(principal, "lab_reader");
    let run = world.types(assign);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn what_is_unclear_is_a_usage_error() {
    let world = World::new(0);
    let long = "n".repeat(129);
    let long_scope = "s".repeat(65);
    let long_text = "d".repeat(501);
    let long_for_scope = "n".repeat(60);
    let cases: &[(&[&str], &str)] = &[
        (&[], "--workspace-name"),
        (&["--workspace-name", " "], "--workspace-name"),
        (&["--workspace-name", "a\u{200b}b"], "--workspace-name"),
        (&["--workspace-name", &long], "128"),
        (&["--workspace-name", &long_for_scope], "--scope-name"),
        (&["--workspace-name", "x", "--scope-name", "a b"], "letter"),
        (
            &["--workspace-name", "x", "--scope-name", &long_scope],
            "64",
        ),
        (
            &["--workspace-name", "x", "--description", &long_text],
            "500",
        ),
        (
            &["--workspace-name", "x", "--existing-scope"],
            "--scope-name",
        ),
        (
            &["--workspace-name", "x", "--assign", "s3cret"],
            "PRINCIPAL:ROLE",
        ),
        (
            &["--workspace-name", "x", "--assign", ":s3cret"],
            "PRINCIPAL:ROLE",
        ),
        (
            &["--workspace-name", "x", "--assign", "s3cret:"],
            "PRINCIPAL:ROLE",
        ),
        (
            &["--workspace-name", "x", "--assign", "s3cret :r"],
            "PRINCIPAL:ROLE",
        ),
        // The end is a TSG ID, so there is a role but no principal.
        (
            &["--workspace-name", "x", "--assign", "s3cret:123"],
            "PRINCIPAL:ROLE",
        ),
        (
            &["--workspace-name", "x", "--assign", "s3cret:12:123"],
            "PRINCIPAL:ROLE",
        ),
        (
            &["--workspace-name", "x", "--assign", "s3cret:my role"],
            "PRINCIPAL:ROLE",
        ),
        (
            &["--workspace-name", "x", "--assign-self", "a s3cret"],
            "--assign-self",
        ),
        (
            &[
                "--workspace-name",
                "x",
                "--assign",
                "s3cret:r",
                "--assign",
                "s3cret:r",
            ],
            "twice",
        ),
    ];
    for (words, part) in cases {
        let error = changes_nothing(&world.run(words), 2);
        says(&error, &[part]);
        assert!(!error.contains("s3cret"), "{error}");
        // It is the same without a registered tenant.
        let empty = done(Sandbox::new());
        let runner = Runner::new(&empty, SCM).args(["workflows", "workspace-bootstrap"]);
        changes_nothing(&done(runner.args(*words).run()), 2);
    }
    let own = format!("--assign={}:r", world.tenant.client_id);
    let words = ["--workspace-name", "x", &own, "--assign-self", "r"];
    says(&changes_nothing(&world.run(&words), 2), &["twice"]);
    world.done();
}

#[test]
fn help_says_what_to_know_first() {
    let world = World::new(0);
    let help = world.run(&["--help"]);
    assert_eq!(help.code(), Some(0));
    let help = help.stdout_text().replace('\n', " ");
    says(
        &help,
        &[
            "cannot be deleted",
            "last colon",
            "TSG ID",
            "random",
            "at the same time",
            "--existing-scope",
            "--assign-self",
            "pending",
        ],
    );
    world.done();
}
