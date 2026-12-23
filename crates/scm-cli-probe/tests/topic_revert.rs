//! The question of `scm airs runtime topics revert` in the shipped `scm`, answered on a terminal. Everything else
//! is tested in `crates/scm-cli/tests/airs/runtime/topic_revert.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");

const TOPIC: &str = "d2000000-0000-4000-8000-000000000001";
const NOW: &str = "d2000000-0000-4000-8000-0000000000a7";
const THEN: &str = "d2000000-0000-4000-8000-0000000000a8";

fn profile(id: &str, revision: u32, topics: Value) -> Value {
    json!({"profile_id": id, "profile_name": "harbour", "revision": revision, "policy": {
        "ai-security-profiles": [{"model-configuration": {"model-protection": [{
            "name": "topic-guardrails", "action": "allow",
            "topic-list": [{"action": "block", "topic": topics}],
        }]}}],
    }})
}

/// Types `typed` at the question. Expects the change and the deletion only if it is a yes. Returns the exit code
/// and what the terminal shows.
fn revert(typed: &str, is_yes: bool) -> (Option<i32>, String) {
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
    let expect = |request: Expect, answer: Value| {
        let request = request.bearer(&tenant.access_token);
        fixture.expect(request, Reply::json(200, answer));
    };
    let list = |what: &str| {
        Expect::get(format!("/aisec/v1/mgmt/{what}/tsg/{}", tenant.tsg_id))
            .query("offset", "0")
            .query("limit", "100")
    };
    let topics = json!([{"topic_id": TOPIC, "topic_name": "Lighthouses", "revision": 5}]);
    let profiles = json!({"ai_profiles": [profile(NOW, 7, topics)]});
    fixture.expect_token(&tenant);
    let topic = json!({
        "topic_id": TOPIC, "topic_name": "Lighthouses", "revision": 5, "examples": ["a", "b"],
        "description": "Lamps for ships",
    });
    expect(list("topics"), json!({"custom_topics": [topic]}));
    let latest = list("profiles").query("latest", "true");
    expect(latest.times(if is_yes { 3 } else { 2 }), profiles.clone());
    expect(list("profiles").query("latest", "false"), profiles);
    if is_yes {
        fixture.expect_token(&tenant);
        let put = Expect::put(format!("/aisec/v1/mgmt/profile/uuid/{NOW}")).any_body();
        expect(put, profile(THEN, 8, json!(null)));
        let delete = Expect::delete(format!("/aisec/v1/mgmt/topic/{TOPIC}"));
        expect(delete, json!({}));
    }
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([SCM, "airs", "runtime", "topics", "revert", "Lighthouses"])
        .args(["--profile", "harbour"])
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
fn it_asks_first_and_says_that_the_deletion_will_most_likely_fail() {
    let question = format!(
        "Take the custom topic Lighthouses (ID {TOPIC}) out of the security profile harbour (revision 7) in the \
         default workspace and then delete the topic, which the service will most likely refuse as long as it is \
         in revision 7 of the profile? [y/N]"
    );
    let (ended, shown) = revert("y\n", true);
    assert_eq!(ended, Some(0), "{shown}");
    assert!(shown.contains(&question), "{shown}");
    let (ended, shown) = revert("n\n", false);
    assert_eq!(ended, Some(1), "{shown}");
    assert!(shown.contains(&question), "{shown}");
    assert!(shown.contains("nothing changed"), "{shown}");
}
