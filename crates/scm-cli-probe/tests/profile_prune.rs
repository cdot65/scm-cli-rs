//! The question of `scm airs runtime profiles prune` in the shipped `scm`, answered on a terminal. Everything
//! else is tested in `crates/scm-cli/tests/airs/runtime/profile_prune.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");

fn id(number: u64) -> String {
    format!("c4000000-0000-4000-8000-{number:012}")
}

/// Types `typed` at the question of `scm airs runtime profiles prune <item>`. The profile kiosk has the
/// revisions 1 to 3 and intranet 1 and 2. Expects a deletion of each of the IDs `deleted`. Returns the exit
/// code and what the terminal shows.
fn prune(item: &[&str], typed: &str, deleted: &[u64]) -> (Option<i32>, String) {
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
    let list = |latest: bool, items: &[Value], times| {
        let request = Expect::get(format!("/aisec/v1/mgmt/profiles/tsg/{}", tenant.tsg_id))
            .query("offset", "0")
            .query("limit", "100")
            .query("latest", latest.to_string())
            .times(times)
            .bearer(&tenant.access_token);
        fixture.expect(request, Reply::json(200, json!({"ai_profiles": items})));
    };
    let of = |number, name, revision| json!({"profile_id": id(number), "profile_name": name, "revision": revision});
    let latest = [of(3, "kiosk", 3), of(5, "intranet", 2)];
    let old = [of(1, "kiosk", 1), of(2, "kiosk", 2), of(4, "intranet", 1)];
    fixture.expect_token(&tenant);
    list(true, &latest, 1 + deleted.len());
    list(false, &[&latest[..], &old].concat(), 1);
    if !deleted.is_empty() {
        fixture.expect_token(&tenant);
    }
    for number in deleted {
        let request = Expect::delete(format!("/aisec/v1/mgmt/profile/{}", id(*number)));
        fixture.expect(
            request.bearer(&tenant.access_token),
            Reply::json(200, json!({})),
        );
    }
    let words = [SCM, "airs", "runtime", "profiles", "prune"];
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([&words[..], item].concat())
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
fn it_asks_first_and_says_how_many_go_and_what_stays() {
    let one = "Delete 2 old revisions (1, 2) of the security profile kiosk in the default workspace and \
               keep only the latest, revision 3? [y/N]";
    let all = "Delete 3 old revisions of 2 security profiles (intranet, kiosk) in the default workspace and \
               keep only the latest of each? [y/N]";
    for (item, question, deleted) in [(&["kiosk"][..], one, &[1, 2][..]), (&[], all, &[4, 1, 2])] {
        let (ended, shown) = prune(item, "y\n", deleted);
        assert_eq!(ended, Some(0), "{shown}");
        assert!(shown.contains(question), "{shown}");
        let (ended, shown) = prune(item, "n\n", &[]);
        assert_eq!(ended, Some(1), "{shown}");
        assert!(shown.contains("nothing changed"), "{shown}");
    }
}
