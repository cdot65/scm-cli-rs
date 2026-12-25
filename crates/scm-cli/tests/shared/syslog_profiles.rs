//! `objects syslog-profiles`: servers and the texts that they get, which only a file gives.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, page, sent, texas};

const PATH: &str = "/config/objects/v1/syslog-server-profiles";
const PROFILES: &str = "firewalls objects syslog-profiles";

fn one() -> Expect {
    Expect::get(format!("{PATH}/{}", id(1)))
}

fn put(item: &Value) -> Expect {
    Expect::put(format!("{PATH}/{}", id(1))).json(sent(item))
}

fn profile() -> Value {
    json!({
        "id": id(1), "name": "collectors", "folder": "Texas",
        "server": [
            {
                "name": "one", "server": "192.0.2.10", "transport": "UDP", "port": 514, "format": "BSD",
                "facility": "LOG_USER",
            },
            {
                "name": "two", "server": "logs.example", "transport": "TCP", "port": 6514, "format": "IETF",
                "facility": "LOG_LOCAL7", "not_known_to_scm": {"deep": [1]},
            },
        ],
        "format": {
            "traffic": "$receive_time $src", "auth": "$user", "not_known_to_scm": "$other",
            "escaping": {"escape_character": "\\", "escaped_characters": "\"="},
        },
    })
}

#[test]
fn both_domains_manage_a_profile() {
    let world = done(World::new(2 * 7));
    let there = profile();
    let mut fewer = there.clone();
    fewer["server"].as_array_mut().unwrap().pop();
    let mut renamed = there.clone();
    renamed["name"] = "other".into();
    for domain in DOMAINS {
        let profiles = format!("{domain} objects syslog-profiles");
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
        for part in ["Servers", "192.0.2.10", "Formats", "$receive_time $src"] {
            assert!(get.stdout_text().contains(part), "{part}");
        }

        world.expect(one(), there.clone());
        world.expect(put(&renamed), renamed.clone());
        let update = format!("{profiles} update {} --name other --output json", id(1));
        assert_eq!(data(&world.run(&update)), renamed, "{domain}");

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

/// Neither belongs in a profile, but nothing stops a user or the service.
#[test]
fn a_secret_in_a_server_is_hidden_and_goes_back() {
    let world = done(World::new(3));
    let mut there = profile();
    there["server"][0]["server"] = "ann:tern-word-1@logs.example".into();
    there["server"][1]["api_token"] = "tern-word-2".into();
    let mut hidden = there.clone();
    hidden["server"][0]["server"] = "[redacted]@logs.example".into();
    hidden["server"][1]["api_token"] = "[redacted]".into();
    let mut renamed = there.clone();
    renamed["name"] = "other".into();

    world.expect(one(), there.clone());
    let get = world.run(&format!("{PROFILES} get {} --output json --debug", id(1)));
    assert_eq!(data(&get), hidden);
    world.expect(
        texas(PATH, "200", "0"),
        page(0, std::slice::from_ref(&there), 1),
    );
    let export = world.run(&format!("{PROFILES} export --folder Texas"));
    world.expect(one(), there);
    world.expect(put(&renamed), renamed);
    let update = world.run(&format!("{PROFILES} update {} --name other --debug", id(1)));
    assert_eq!(update.code(), Some(0), "{}", update.stderr_text());
    // What scm shows in the place of a secret is never sent.
    let replace = format!("{PROFILES} replace {} --file -", id(1));
    let marked = world.run_with(&replace, &hidden.to_string());
    assert!(failure(&marked, 1).contains("[redacted]"));
    for run in [get, export, update, marked] {
        for text in [run.stdout_text(), run.stderr_text()] {
            assert!(!text.contains("tern-word"), "{text}");
        }
    }
    world.done();
}

#[test]
fn a_profile_needs_a_file_with_servers() {
    let world = done(World::new(0));
    let create = format!("{PROFILES} create --folder Texas");
    let error = failure(&world.run(&create), 2);
    assert!(error.contains("--file"), "{error}");
    let file = "{name: collectors}";
    let error = failure(&world.run_with(&format!("{create} --file -"), file), 1);
    assert!(error.contains("`server` is required"), "{error}");
    world.done();
}

/// The SDK cannot read either, and its own error does not say why.
#[test]
fn a_profile_that_the_sdk_cannot_read_makes_the_list_fail_with_both_causes() {
    let world = done(World::new(2));
    let mut without_facility = profile();
    let server = without_facility["server"][0].as_object_mut().unwrap();
    server.remove("facility");
    for unreadable in [sent(&profile()), without_facility] {
        world.expect(
            texas(PATH, "100", "0"),
            page(0, &[profile(), unreadable], 2),
        );
        let error = failure(&world.run(&format!("{PROFILES} list --folder Texas")), 1);
        for cause in ["a profile without an ID", "a server without", "`facility`"] {
            assert!(error.contains(cause), "{cause}: {error}");
        }
    }
    world.done();
}

/// The vendor's specification allows it. A change that cannot read what is there sends nothing.
#[test]
fn a_server_without_one_of_its_fields_is_refused_everywhere() {
    let world = done(World::new(4));
    let mut there = profile();
    let server = there["server"][0].as_object_mut().unwrap();
    server.remove("facility");
    let file = sent(&there).to_string();
    let create = world.run_with(&format!("{PROFILES} create --file - --dry-run"), &file);
    let error = failure(&create, 1);
    assert!(error.contains("does not have the fields"), "{error}");
    let whole = sent(&profile()).to_string();
    for (command, file) in [
        ("get", ""),
        ("update --name other", ""),
        ("replace --file -", whole.as_str()),
        ("delete --force", ""),
    ] {
        world.expect(one(), there.clone());
        let run = world.run_with(&format!("{PROFILES} {command} {}", id(1)), file);
        let error = failure(&run, 1);
        assert!(error.contains("does not understand"), "{command}: {error}");
    }
    world.done();
}
