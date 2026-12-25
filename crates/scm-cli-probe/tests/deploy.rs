//! The question of `scm workflows deploy` in the shipped `scm`, answered on a terminal. Everything else is tested in
//! `crates/scm-cli/tests/shared/deploy.rs`.

use std::fs;

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const TAGS: &str = "/config/objects/v1/tags";

/// Answers the only question with `typed`, and returns the exit code and what the terminal showed.
fn ask(typed: &str, is_yes: bool) -> (Option<i32>, String) {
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
    let dir = sandbox.root().join("config-files");
    assert!(fs::create_dir_all(dir.join("objects")).is_ok());
    let tags = "[{name: web, folder: Texas}, {name: db, folder: Texas}]";
    assert!(fs::write(dir.join("objects/tags.yaml"), tags).is_ok());

    let expect = |request: Expect, answer: Value| {
        let request = request.bearer(&tenant.access_token);
        fixture.expect(request, Reply::json(200, answer));
    };
    let list = |path: &str| {
        let list = Expect::get(path).query("limit", "200");
        list.query("offset", "0")
    };
    let page = |items: Value| {
        let total = items.as_array().map_or(0, Vec::len);
        json!({"total": total, "offset": 0, "limit": 200, "data": items})
    };
    let id = |n| format!("00000000-0000-4000-8000-{n:012}");
    let folders = || {
        let folders = json!([
            {"id": id(1), "name": "All", "parent": "", "type": "container"},
            {"id": id(2), "name": "Texas", "parent": "All", "type": "container"},
        ]);
        expect(list("/config/setup/v1/folders"), page(folders));
    };
    let db = json!({"id": id(3), "name": "db", "folder": "Texas"});
    fixture.expect_token(&tenant);
    folders();
    let tags = || expect(list(TAGS).query("folder", "Texas"), page(json!([db])));
    tags();
    expect(list("/config/operations/v1/jobs"), page(json!([])));
    if is_yes {
        fixture.expect_token(&tenant);
        tags();
        let web = json!({"name": "web", "folder": "Texas"});
        expect(Expect::post(TAGS).json(web.clone()), web);
        fixture.expect_token(&tenant);
        folders();
        let push = Expect::post("/config/operations/v1/config-versions/candidate:push");
        let body = json!({"folders": ["Texas"], "admin": ["all"], "description": "ticket-12"});
        let answer = json!({"success": true, "job_id": "7", "message": ""});
        expect(push.json(body), answer);
    }
    let dir = dir.display().to_string();
    // `--quiet` must not hide what somebody is asked to agree to.
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([SCM, "workflows", "deploy", "--dir", &dir, "--quiet"])
        .args(["--commit", "--commit-folder", "Texas", "--no-wait"])
        .args(["--description", "ticket-12", "--admin", "all"])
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
fn one_question_has_the_changes_and_the_push_and_only_yes_goes_on() {
    let (ended, shown) = ask("n\n", false);
    assert_eq!(ended, Some(1), "{shown}");
    for part in [
        "of 2 items in 1 files, 1 would be created and 0 updated",
        "the tenant lab (TSG ID ",
        "folder Texas",
        "EVERYBODY",
        "description: ticket-12",
        "Change all this and push it now?",
        "[y/N]",
        "nothing changed",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let (ended, shown) = ask("y\n", true);
    assert_eq!(ended, Some(0), "{shown}");
    assert!(shown.contains("created"), "{shown}");
}
