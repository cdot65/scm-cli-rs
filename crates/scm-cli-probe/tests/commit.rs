//! The question of `scm firewalls commit` in the shipped `scm`, answered on a terminal. Everything else is tested in
//! `crates/scm-cli/tests/shared/commit.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");

/// All > Texas > Austin, and in Texas a firewall.
fn folders() -> Value {
    let id = |n| format!("00000000-0000-4000-8000-{n:012}");
    json!({"total": 4, "offset": 0, "limit": 200, "data": [
        {"id": id(1), "name": "All", "parent": "", "type": "container"},
        {"id": id(2), "name": "Texas", "parent": "All", "type": "container"},
        {"id": id(3), "name": "fw-1", "parent": "Texas", "type": "on-prem"},
        {"id": id(4), "name": "Austin", "parent": "Texas", "type": "container"},
    ]})
}

/// Answers the question with `typed`, and returns the exit code and what the terminal showed. With `after`, the
/// folders are read again after the question, and are these.
fn ask(typed: &str, after: Option<Value>, pushes: bool) -> (Option<i32>, String) {
    let sandbox = Sandbox::new().unwrap_or_else(|error| panic!("{error}"));
    let fixture = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
    let tenant = fixture.tenant();
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
         [endpoints]\ntoken = \"{}\"\nstrata = \"{}\"\n",
        tenant.tsg_id,
        tenant.client_id,
        tenant.client_secret,
        fixture.token_url(),
        fixture.url()
    );
    for (path, text) in [("tenants/lab.toml", &*file), ("selected-tenant", "lab\n")] {
        assert!(sandbox.write_config(path, text).is_ok());
    }
    let expect = |request: Expect, answer: Value| {
        let request = request.bearer(&tenant.access_token);
        fixture.expect(request, Reply::json(200, answer));
    };
    let list = |path: &str| {
        let list = Expect::get(path).query("limit", "200");
        list.query("offset", "0")
    };
    let read = |answer: Value| expect(list("/config/setup/v1/folders"), answer);
    fixture.expect_token(&tenant);
    read(folders());
    let none = json!({"total": 0, "offset": 0, "limit": 200, "data": []});
    expect(list("/config/operations/v1/jobs"), none);
    if let Some(after) = after {
        fixture.expect_token(&tenant);
        read(after);
    }
    if pushes {
        let push = Expect::post("/config/operations/v1/config-versions/candidate:push");
        let body = json!({"folders": ["Texas"], "admin": ["all"], "description": "ticket-12"});
        let answer = json!({"success": true, "job_id": "7", "message": ""});
        expect(push.json(body), answer);
    }
    // `--quiet` must not hide what somebody is asked to agree to.
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([SCM, "firewalls", "commit", "--folder", "Texas", "--quiet"])
        .args(["--description", "ticket-12", "--admin", "all", "--no-wait"])
        .stdin(typed)
        .run()
        .unwrap_or_else(|error| panic!("{error}"));
    let shown = run.stdout_text().into_owned();
    fixture
        .verify()
        .unwrap_or_else(|error| panic!("{error}: {shown}"));
    (run.code(), shown)
}

#[test]
fn the_question_has_the_text_of_the_dry_run_and_only_yes_pushes() {
    let (ended, shown) = ask("n\n", None, false);
    assert_eq!(ended, Some(1), "{shown}");
    for part in [
        "the tenant lab (TSG ID ",
        "folder Texas, with 1 folder (Austin) and 1 firewall below it",
        "EVERYBODY",
        "description: ticket-12",
        "that have not ended: none",
        "may reach",
        "cannot show the changes themselves",
        "nothing can take it back",
        "[y/N]",
        "nothing changed",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let (ended, shown) = ask("y\n", Some(folders()), true);
    assert_eq!(ended, Some(0), "{shown}");
}

/// Also if there are as many of them as before.
#[test]
fn folders_that_changed_during_the_question_stop_the_push() {
    let other_id = "00000000-0000-4000-8000-000000000009";
    for (entry, field, now) in [
        (1, "id", other_id),
        (2, "parent", "All"),
        (2, "name", "fw-2"),
        (2, "id", other_id),
        (3, "name", "Dallas"),
        (3, "type", "on-prem"),
    ] {
        let mut after = folders();
        after["data"][entry][field] = now.into();
        let (ended, shown) = ask("y\n", Some(after), false);
        assert_eq!(ended, Some(1), "{field}: {shown}");
        assert!(shown.contains("nothing was pushed"), "{field}: {shown}");
    }
}
