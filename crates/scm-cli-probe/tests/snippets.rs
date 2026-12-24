//! The question of `setup snippets disassociate` in the shipped `scm`, answered on a terminal. Everything else is
//! tested in `crates/scm-cli/tests/shared/associate.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const FOLDERS: &str = "/config/setup/v1/folders";

fn id(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

/// The folder Texas, and what is in it.
fn folders() -> Value {
    json!([
        {"id": id(1), "name": "Texas", "parent": "All", "type": "container", "snippets": ["a", "branch"]},
        {"id": id(2), "name": "Austin", "parent": "Texas", "type": "container"},
    ])
}

/// Answers the question with `typed`, and returns the exit code and what the terminal showed. With `after`, all is
/// read again after the question, and the folders are these.
fn ask(typed: &str, after: Option<Value>, changes: bool) -> (Option<i32>, String) {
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
    let expect = |request: Expect, answer: &Value| {
        let request = request.bearer(&tenant.access_token);
        fixture.expect(request, Reply::json(200, answer.clone()));
    };
    let list = |path: &str| {
        let list = Expect::get(path).query("limit", "200");
        list.query("offset", "0")
    };
    let texas = || format!("{FOLDERS}/{}", id(1));
    let read = |folders: &Value| {
        fixture.expect_token(&tenant);
        let snippet = json!({"id": id(7), "name": "branch", "type": "custom"});
        let by_name = list("/config/setup/v1/snippets").query("name", "branch");
        expect(by_name, &snippet);
        expect(list(FOLDERS).query("name", "Texas"), &folders[0]);
        expect(Expect::get(texas()), &folders[0]);
        let count = folders.as_array().map_or(0, Vec::len);
        let all = json!({"total": count, "offset": 0, "limit": 200, "data": folders});
        expect(list(FOLDERS), &all);
    };
    read(&folders());
    if let Some(after) = &after {
        read(after);
    }
    if changes {
        let mut now = folders()[0].clone();
        now["snippets"] = json!(["a"]);
        let mut body = now.clone();
        body.as_object_mut().map(|fields| fields.remove("id"));
        expect(Expect::put(texas()).json(body), &now);
        expect(Expect::get(texas()), &now);
    }
    // `--quiet` must not hide what somebody is asked to agree to.
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([SCM, "sase", "setup", "snippets", "disassociate", "branch"])
        .args(["--folder", "Texas", "--quiet"])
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
fn the_question_says_what_it_reaches_and_only_yes_detaches() {
    let (ended, shown) = ask("n\n", None, false);
    assert_eq!(ended, Some(1), "{shown}");
    let question = "Detach the snippet branch from the folder Texas, with 1 folder (Austin) and no firewall below it? \
                    [y/N]";
    for part in [question, "nothing changed"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let (ended, shown) = ask("y\n", Some(folders()), true);
    assert_eq!(ended, Some(0), "{shown}");
}

/// Somebody else may have changed the list, and what is sent has all of it.
#[test]
fn a_change_during_the_question_stops_it() {
    for (entry, field, now) in [
        (0, "snippets", json!(["a", "branch", "new"])),
        (0, "description", json!("South")),
        (1, "type", json!("on-prem")),
    ] {
        let mut after = folders();
        after[entry][field] = now;
        let (ended, shown) = ask("y\n", Some(after), false);
        assert_eq!(ended, Some(1), "{field}: {shown}");
        assert!(
            shown.contains("since the question, so nothing changed"),
            "{field}: {shown}"
        );
    }
}
