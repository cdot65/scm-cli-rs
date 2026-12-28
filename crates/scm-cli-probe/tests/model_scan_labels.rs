//! The question of `scm airs supplychain model-scans replace-labels` and `unlabel` in the shipped `scm`, answered on
//! a terminal. Everything else is tested in `crates/scm-cli/tests/airs/supplychain/model_scan_labels.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const ID: &str = "7c0d0000-0000-4000-8000-000000000001";

fn scan(labels: Value) -> Value {
    json!({
        "uuid": ID, "tsg_id": "1", "created_at": "2026-04-02T05:06:07Z",
        "updated_at": "2026-04-02T05:09:00Z", "model_uri": "s3://quay/kestrel.onnx", "owner": "pilot",
        "scan_origin": "MODEL_SECURITY_API", "security_group_uuid": ID,
        "security_group_name": "lighthouse", "eval_outcome": "ALLOWED", "source_type": "S3",
        "channel": "API", "labels": labels,
    })
}

/// Types `typed` at the question of `scans <words>`, for a scan with `deck=lower`. Expects `change` after a yes,
/// which leaves `after`. Returns the exit code and what the terminal shows.
fn ask(words: &[&str], typed: &str, change: Option<(Expect, Value)>) -> (Option<i32>, String) {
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
    let expect = |request: Expect, answer| {
        fixture.expect(
            request.bearer(&tenant.access_token),
            Reply::json(200, answer),
        );
    };
    let look = |labels| {
        expect(
            Expect::get(format!("/aims/data/v1/scans/{ID}")),
            scan(labels),
        )
    };
    let before = json!([{"key": "deck", "value": "lower"}]);
    fixture.expect_token(&tenant);
    look(before.clone());
    if let Some((request, after)) = change {
        fixture.expect_token(&tenant);
        look(before);
        expect(request, json!({}));
        look(after);
    }
    let start = [SCM, "airs", "supplychain", "model-scans"];
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([&start[..], words].concat())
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
fn it_asks_first_and_names_the_labels_that_go() {
    let path = format!("/aims/data/v1/scans/{ID}/labels");
    let crew = json!([{"key": "crew", "value": "7"}]);
    let replace = Expect::put(&*path).json(json!({"labels": crew}));
    let remove = Expect::delete(&*path).query("keys", "deck");
    for (words, question, request, after) in [
        (
            ["replace-labels", ID, "--label", "crew=7"],
            format!(
                "Replace labels of the model scan {ID} with only crew=7; it loses deck=lower? [y/N]"
            ),
            replace,
            crew,
        ),
        (
            ["unlabel", ID, "--key", "deck"],
            format!("Unlabel the model scan {ID}; it loses deck=lower? [y/N]"),
            remove,
            json!([]),
        ),
    ] {
        let (ended, shown) = ask(&words, "n\n", None);
        assert_eq!(ended, Some(1), "{shown}");
        assert!(shown.contains(&question), "{shown}");
        assert!(shown.contains("nothing changed"), "{shown}");
        let (ended, shown) = ask(&words, "y\n", Some((request, after)));
        assert_eq!(ended, Some(0), "{shown}");
    }
}
