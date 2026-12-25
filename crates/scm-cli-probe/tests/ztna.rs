//! The questions of `scm sase ztna connectors quiesce`, `schedule-upgrade` and `cancel-upgrade` in the shipped `scm`,
//! answered on a terminal. Everything else is tested in `crates/scm-cli/tests/shared/ztna/`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const CONNECTORS: &str = "/sse/connector/v2.0/api/connectors";

/// Types `typed` at the question of `connectors <words>`, for the connector `pier`. With `plan`, the command asks what
/// is planned for it, once more after a yes. Expects `change` after a yes. Returns the exit code and what the terminal
/// shows.
fn ask(
    words: &[&str],
    plan: Option<Value>,
    typed: &str,
    change: Option<Expect>,
) -> (Option<i32>, String) {
    let sandbox = Sandbox::new().unwrap_or_else(|error| panic!("{error}"));
    let fixture = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
    let tenant = fixture.tenant();
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\nregion = \"americas\"\n\
         [endpoints]\ntoken = \"{}\"\nsase = \"{}\"\n",
        tenant.tsg_id,
        tenant.client_id,
        tenant.client_secret,
        fixture.token_url(),
        fixture.url()
    );
    for (path, text) in [("tenants/lab.toml", &*file), ("selected-tenant", "lab\n")] {
        assert!(sandbox.write_config(path, text).is_ok());
    }
    let look = || {
        if let Some(plan) = &plan {
            let request = Expect::get(format!("{CONNECTORS}/c1/scheduled-upgrade"));
            let status = if plan.is_null() { 404 } else { 200 };
            let request = request.bearer(&tenant.access_token);
            fixture.expect(request, Reply::json(status, plan.clone()));
        }
    };
    fixture.expect_token(&tenant);
    let list = Expect::get(CONNECTORS)
        .query("limit", "100")
        .query("offset", "0");
    let list = list
        .header("x-panw-region", "americas")
        .bearer(&tenant.access_token);
    let connectors = json!({"data": [{"oid": "c1", "name": "pier"}], "total": 1});
    fixture.expect(list, Reply::json(200, connectors));
    look();
    if let Some(request) = change {
        fixture.expect_token(&tenant);
        look();
        let request = request.bearer(&tenant.access_token);
        fixture.expect(request, Reply::empty(202));
    }
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([&[SCM, "sase", "ztna", "connectors"], words].concat())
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
fn each_asks_first_and_a_no_sends_nothing() {
    let upgrade = format!("{CONNECTORS}/c1/scheduled-upgrade");
    for (words, plan, question, change) in [
        (
            &["quiesce", "pier"][..],
            None,
            "Quiesce the connector pier (ID c1), which takes traffic away from it; nobody has tried what happens to \
             its open sessions? [y/N]",
            Expect::put(format!("{CONNECTORS}/c1/quiesce")).json(json!({"mode": "QUIESCE"})),
        ),
        (
            &["schedule-upgrade", "pier", "--image", "6.2.0"],
            Some(Value::Null),
            "Upgrade the connector pier (ID c1) to the image 6.2.0, at once, the download too; nobody has tried what \
             happens to its open sessions? [y/N]",
            Expect::post(&*upgrade).json(json!({"image_id": "6.2.0"})),
        ),
        (
            &["cancel-upgrade", "pier"],
            Some(json!({"image_id": "6.1.0"})),
            "Cancel the upgrade of the connector pier (ID c1) to the image 6.1.0? [y/N]",
            Expect::delete(&*upgrade),
        ),
    ] {
        let (ended, shown) = ask(words, plan.clone(), "n\n", None);
        assert_eq!(ended, Some(1), "{shown}");
        assert!(shown.contains(question), "{shown}");
        assert!(shown.contains("nothing changed"), "{shown}");
        let (ended, shown) = ask(words, plan, "y\n", Some(change));
        assert_eq!(ended, Some(0), "{shown}");
    }
}
