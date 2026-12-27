//! `objects log-forwarding-profiles`: matches that name other profiles. The SDK and the vendor's specification each
//! have fields that the other lacks, and none may get lost.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, page, sent, texas};

const PATH: &str = "/config/objects/v1/log-forwarding-profiles";
const PROFILES: &str = "firewalls objects log-forwarding-profiles";

fn one() -> Expect {
    Expect::get(format!("{PATH}/{}", id(1)))
}

fn put(item: &Value) -> Expect {
    Expect::put(format!("{PATH}/{}", id(1))).json(sent(item))
}

fn profile() -> Value {
    json!({
        "id": id(1), "name": "to-collectors", "folder": "Texas", "description": "All logs",
        // Only the SDK has it.
        "enhanced_application_logging": true,
        "match_list": [
            {
                "name": "threats", "log_type": "threat", "filter": "(severity eq high)",
                "action_desc": "The bad ones", "send_http": ["hooks"], "send_syslog": ["collectors"],
                // Only the specification has them.
                "send_snmptrap": ["traps"], "send_email": ["mails"],
                // Only the SDK has them.
                "quarantine": false, "send_to_panorama": true,
                "not_known_to_scm": {"deep": [1]},
            },
            // A type that the SDK does not have.
            {"name": "mobile", "log_type": "gtp", "filter": "All Logs", "send_syslog": ["collectors"]},
        ],
    })
}

#[test]
fn both_domains_manage_a_profile_and_keep_every_field() {
    let world = done(World::new(2 * 7));
    let there = profile();
    let mut fewer = there.clone();
    fewer["match_list"].as_array_mut().unwrap().pop();
    let mut described = there.clone();
    described["description"] = "Another".into();
    for domain in DOMAINS {
        let profiles = format!("{domain} objects log-forwarding-profiles");
        world.expect(Expect::post(PATH).json(sent(&there)), there.clone());
        let create = format!("{profiles} create --file - --output json");
        let created = world.run_with(&create, &sent(&there).to_string());
        assert_eq!(data(&created), there, "{domain}");
        assert!(created.stderr_text().ends_with(NOT_LIVE), "{domain}");

        world.expect(
            texas(PATH, "100", "0"),
            page(0, std::slice::from_ref(&there), 1),
        );
        let list = world.run(&format!("{profiles} list --folder Texas --output json"));
        assert_eq!(data(&list), json!([there]), "{domain}");

        world.expect(one(), there.clone());
        let get = world.run(&format!("{profiles} get {} --output pretty", id(1)));
        for part in ["Matches", "Enhanced application logging", "traps", "mails"] {
            assert!(get.stdout_text().contains(part), "{part}");
        }

        world.expect(one(), there.clone());
        world.expect(put(&described), described.clone());
        let update = format!(
            "{profiles} update {} --description Another --output json",
            id(1)
        );
        assert_eq!(data(&world.run(&update)), described, "{domain}");

        // The list in a file is the whole list.
        world.expect(one(), there.clone());
        world.expect(put(&fewer), fewer.clone());
        let replace = format!("{profiles} replace {} --file - --output json", id(1));
        let replaced = world.run_with(&replace, &fewer.to_string());
        assert_eq!(data(&replaced), fewer, "{domain}");

        world.expect(one(), there.clone());
        world.expect_empty(Expect::delete(format!("{PATH}/{}", id(1))));
        let deleted = world.run(&format!("{profiles} delete {} --force", id(1)));
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    }
    world.done();
}

#[test]
fn an_export_that_is_imported_changes_nothing() {
    let world = done(World::new(2));
    let there = profile();
    let list = || page(0, std::slice::from_ref(&there), 1);
    world.expect(texas(PATH, "200", "0"), list());
    let export = world.run(&format!("{PROFILES} export --folder Texas"));
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    world.expect(texas(PATH, "200", "0"), list());
    let import = format!("{PROFILES} import --file - --output json");
    let report = data(&world.run_with(&import, &export.stdout_text()));
    assert_eq!(report[0]["result"], "unchanged", "{report}");
    world.done();
}

/// Nobody knows whether the service takes it, and the matches need a file.
#[test]
fn what_only_the_sdk_has_and_the_matches_have_no_flag() {
    let world = done(World::new(0));
    for flag in ["--enhanced-application-logging true", "--match-list x"] {
        let update = format!("{PROFILES} update {} {flag}", id(1));
        let error = failure(&world.run(&update), 2);
        assert!(error.contains("unexpected argument"), "{error}");
    }
    let create = format!("{PROFILES} create --folder Texas");
    let error = failure(&world.run(&create), 2);
    assert!(error.contains("--file"), "{error}");
    let file = "{name: to-collectors}";
    let error = failure(&world.run_with(&format!("{create} --file -"), file), 1);
    assert!(error.contains("`match_list` is required"), "{error}");
    world.done();
}

#[test]
fn help_says_what_a_match_needs() {
    let world = done(World::new(0));
    for verb in ["create", "replace", "import"] {
        let help = world.run(&format!("{PROFILES} {verb} --help"));
        let help = help.stdout_text();
        let words = help.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            words.contains("scm does not check whether they are there")
                && words.contains("Put `send_to_panorama` in each match"),
            "{verb}: {help}"
        );
    }
    world.done();
}

/// The SDK can read it, unlike most profiles, so the others in the list still show.
#[test]
fn a_profile_without_an_id_is_only_shown() {
    let world = done(World::new(2));
    let mut vendor = sent(&profile());
    vendor["name"] = "default".into();
    let both = [vendor, profile()];
    world.expect(texas(PATH, "100", "0"), page(0, &both, 2));
    let list = world.run(&format!("{PROFILES} list --folder Texas --output json"));
    assert_eq!(data(&list), json!(both));
    world.expect(texas(PATH, "200", "0"), page(0, &both, 2));
    let export = world.run(&format!("{PROFILES} export --folder Texas"));
    let file = export.stdout_text();
    assert!(
        file.contains("to-collectors") && !file.contains("default"),
        "{file}"
    );
    world.done();
}
