//! The question of `security rules delete` in the shipped `scm`, answered on a terminal. Everything else is tested in
//! `crates/scm-cli/tests/shared/security_rules.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::json;

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");

#[test]
fn the_question_names_the_rulebase() {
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
    fixture.expect_token(&tenant);
    let id = "00000000-0000-4000-8000-000000000001";
    let rule = json!({"id": id, "name": "web", "folder": "Texas", "action": "allow"});
    let list = Expect::get("/config/security/v1/security-rules")
        .query("folder", "Texas")
        .query("name", "web")
        .query("limit", "200")
        .query("offset", "0")
        .query("position", "post")
        .bearer(&tenant.access_token);
    let answer = json!({"data": [rule], "total": 1, "offset": 0, "limit": 200});
    fixture.expect(list, Reply::json(200, answer));
    // `--quiet` must not hide what somebody is asked to agree to.
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([SCM, "sase", "security", "rules", "delete", "web"])
        .args(["--folder", "Texas", "--rulebase", "post", "--quiet"])
        .stdin("n\n")
        .run()
        .unwrap_or_else(|error| panic!("{error}"));
    let shown = run.stdout_text().into_owned();
    fixture
        .verify()
        .unwrap_or_else(|error| panic!("{error}: {shown}"));
    assert_eq!(run.code(), Some(1), "{shown}");
    let question = format!(
        "Delete the security rule web (ID {id}) in the rulebase post of the folder Texas? [y/N]"
    );
    assert!(shown.contains(&question), "{shown}");
}
