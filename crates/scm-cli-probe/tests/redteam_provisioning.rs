//! The questions of `scm airs redteam eula accept`, `instances delete` and `devices delete` in the shipped `scm`,
//! answered on a terminal. Everything else is tested in `crates/scm-cli/tests/airs/redteam`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const MANAGEMENT: &str = "/ai-red-teaming/mgmt-plane/v1";
const TEXT: &str = "THE PILOT'S TERMS\r\nKeep off the \u{1b}[2Jrocks. \n";

/// Types `typed` at the question of `args`. The service gives each of `before` and then, after another sign-in,
/// each of `after`. Returns the exit code and what the terminal shows.
fn ask(
    args: &[&str],
    typed: &str,
    before: Vec<(Expect, Value)>,
    after: Vec<(Expect, Value)>,
) -> (Option<i32>, String) {
    let sandbox = Sandbox::new().unwrap_or_else(|error| panic!("{error}"));
    let fixture = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
    let tenant = fixture.tenant();
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
         [endpoints]\ntoken = \"{}\"\napps = \"{}\"\n",
        tenant.tsg_id,
        tenant.client_id,
        tenant.client_secret,
        fixture.token_url(),
        fixture.url()
    );
    for (path, text) in [("tenants/lab.toml", &*file), ("selected-tenant", "lab\n")] {
        assert!(sandbox.write_config(path, text).is_ok());
    }
    for steps in [before, after] {
        if !steps.is_empty() {
            fixture.expect_token(&tenant);
        }
        for (request, mut answer) in steps {
            // Only the fixture knows the tenant.
            if answer.get("tsg_id").is_some() {
                answer["tsg_id"] = tenant.tsg_id.as_str().into();
            }
            fixture.expect(
                request.bearer(&tenant.access_token),
                Reply::json(200, answer),
            );
        }
    }
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args(args)
        .stdin(typed)
        .run()
        .unwrap_or_else(|error| panic!("{error}"));
    let shown = run.stdout_text().into_owned();
    fixture
        .verify()
        .unwrap_or_else(|error| panic!("{error}: {shown}"));
    (run.code(), shown)
}

fn content(text: &str) -> (Expect, Value) {
    let request = Expect::get(format!("{MANAGEMENT}/eula/content"));
    (request, json!({"content": text}))
}

fn first_look() -> Vec<(Expect, Value)> {
    let status = Expect::get(format!("{MANAGEMENT}/eula/status"));
    vec![(status, json!({"is_accepted": false})), content(TEXT)]
}

const ACCEPT: [&str; 5] = [SCM, "airs", "redteam", "eula", "accept"];

#[test]
fn the_agreement_is_shown_before_the_question_and_sent_as_it_was_shown() {
    let (ended, shown) = ask(&ACCEPT, "n\n", first_look(), vec![]);
    assert_eq!(ended, Some(1), "{shown}");
    let text = shown.find("Keep off the \\u{1b}[2Jrocks.");
    let question = shown.find("Accept this agreement");
    assert!(text.is_some() && text < question, "{shown}");
    assert!(shown.contains("lab"), "{shown}");
    assert!(shown.contains("legal act"), "{shown}");

    let send =
        Expect::post(format!("{MANAGEMENT}/eula/accept")).json(json!({"eula_content": TEXT}));
    let after = vec![content(TEXT), (send, json!({"is_accepted": true}))];
    let (ended, shown) = ask(&ACCEPT, "y\n", first_look(), after);
    assert_eq!(ended, Some(0), "{shown}");
}

#[test]
fn an_agreement_that_changes_during_the_question_is_not_accepted() {
    let after = vec![content(&TEXT.replace("off", "to"))];
    let (ended, shown) = ask(&ACCEPT, "y\n", first_look(), after);
    assert_eq!(ended, Some(1), "{shown}");
    assert!(shown.contains("nothing was accepted"), "{shown}");
}

/// The question would be on the terminal, and the text somewhere else.
#[test]
fn nobody_is_asked_about_a_text_that_is_not_on_the_terminal() {
    let line = format!(
        "{} 2>\"$HOME/shown\"; code=$?; cat \"$HOME/shown\"; exit $code",
        ACCEPT.join(" ")
    );
    let (ended, shown) = ask(&["/bin/sh", "-c", &line], "", first_look(), vec![]);
    assert_eq!(ended, Some(1), "{shown}");
    assert!(!shown.contains("[y/N]"), "{shown}");
    assert!(
        shown.contains("standard error is not a terminal"),
        "{shown}"
    );
}

#[test]
fn a_deletion_asks_first_and_says_what_nobody_can_see() {
    let path = format!("{MANAGEMENT}/instances/harbour-7");
    let devices = format!("{path}/devices");
    let instance = || {
        let answer = json!({
            "tsg_id": "", "tenant_id": "harbour-7", "app_id": "tidewatch", "region": "north-quay",
        });
        (Expect::get(&*path), answer)
    };
    let start = [SCM, "airs", "redteam"];
    for (words, question, request, answer) in [
        (
            &["instances", "delete", "harbour-7"][..],
            ["Delete the instance harbour-7", "its devices"],
            Expect::delete(&*path),
            json!({"tsg_id": "", "tenant_id": "harbour-7", "is_success": true}),
        ),
        (
            &["devices", "delete", "SN-3", "--instance-id", "harbour-7"],
            [
                "Delete the device SN-3 of the instance harbour-7",
                "no call that shows a device",
            ],
            Expect::delete(&*devices).query("serial_numbers", "SN-3"),
            json!({"devices": [{"serial_number": "SN-3", "status": "DELETED"}]}),
        ),
    ] {
        let args = [&start[..], words].concat();
        let (ended, shown) = ask(&args, "n\n", vec![instance()], vec![]);
        assert_eq!(ended, Some(1), "{shown}");
        let line = shown
            .lines()
            .find(|line| line.contains("[y/N]"))
            .unwrap_or_default();
        for part in question {
            assert!(line.contains(part), "{part}: {shown}");
        }
        assert!(shown.contains("nothing changed"), "{shown}");
        let (ended, shown) = ask(&args, "y\n", vec![instance()], vec![(request, answer)]);
        assert_eq!(ended, Some(0), "{shown}");
    }
}
