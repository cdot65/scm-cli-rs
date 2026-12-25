//! What the rules of forwarding profiles name: destinations, source applications, user locations and proxies. They
//! have an ID, by which they are read and changed.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::{LAST, list_of, not_there, path, users};
use crate::{World, data, done, failure, id, sent};

struct Kind {
    command: &'static str,
    path: String,
    /// What the service has.
    item: Value,
    /// The flags of a change, and what it changes.
    change: &'static str,
    changed: (&'static str, Value),
}

fn kinds() -> [Kind; 4] {
    [
        Kind {
            command: "forwarding-destinations",
            path: path("forwarding-profile-destinations"),
            item: json!({
                "id": id(1), "name": "lab", "folder": "Mobile Users", "description": "The lab",
                "fqdn": [{"name": "*.lab.example", "port": 443, "deep": [1]}, {"name": "lab.example"}],
                "ip_addresses": [{"name": "192.0.2.*"}], "not_known_to_scm": {"deep": [1]},
            }),
            change: "--description Other",
            changed: ("/description", json!("Other")),
        },
        Kind {
            command: "forwarding-source-apps",
            path: path("forwarding-profile-source-applications"),
            item: json!({
                "id": id(1), "name": "lab", "applications": ["one.exe", "two, or more"],
                "not_known_to_scm": {"deep": [1]},
            }),
            change: "--application one.exe --application three.exe",
            changed: ("/applications", json!(["one.exe", "three.exe"])),
        },
        Kind {
            command: "forwarding-user-locations",
            path: path("forwarding-profile-user-locations"),
            item: json!({
                "id": id(1), "name": "lab", "description": "The lab",
                "choice": {"internal_host_detection": {"ip_address": "192.0.2.1", "fqdn": "lab.example", "deep": 1}},
                "not_known_to_scm": {"deep": [1]},
            }),
            change: "--description Other",
            changed: ("/description", json!("Other")),
        },
        Kind {
            command: "forwarding-proxies",
            path: path("forwarding-profile-regional-and-custom-proxies"),
            item: json!({
                "id": id(1), "name": "lab", "type": "ztna-agent", "description": "The lab",
                "proxy_1": {"fqdn": "proxy.example", "port": 8080, "location": "us-west-1"},
                "connectivity_preference": [{"name": "tunnel", "enabled": true}, {"name": "masque"}],
                "fallback_option": "fail-safe", "location_preference": "specific-pa-location",
                "prisma_access_locations": [{"name": "americas", "locations": ["us-west-1"]}],
                "not_known_to_scm": {"deep": [1]},
            }),
            change: "--fallback-option fail-open",
            changed: ("/fallback_option", json!("fail-open")),
        },
    ]
}

/// A change sends neither the ID nor the folder.
fn body(item: &Value) -> Value {
    let mut body = sent(item);
    body.as_object_mut().map(|fields| fields.remove("folder"));
    body
}

#[test]
fn each_has_every_everyday_command() {
    // A deletion signs in again after the question.
    let world = done(World::new(4 * 10));
    for kind in kinds() {
        let there = kind.item;
        let one = format!("{}/{}", kind.path, id(1));
        let run = |words: &str, stdin: &str| {
            let words = format!("sase mobile-agent {} {words} --output json", kind.command);
            world.run_with(&words, stdin)
        };
        let find = || {
            world.expect(
                users(&kind.path, "200").query("name", "lab"),
                list_of(&there),
            );
            world.expect(Expect::get(&one), there.clone());
        };

        world.expect(users(&kind.path, "100"), list_of(&there));
        assert_eq!(data(&run("list", "")), json!([there]));

        find();
        assert_eq!(data(&run("get lab", "")), there);

        let create = Expect::post(&kind.path).query("folder", "Mobile Users");
        world.expect(create.json(body(&there)), there.clone());
        let created = run("create --file -", &there.to_string());
        assert_eq!(data(&created), there);

        // A change sends the whole item, also what scm does not know.
        let mut other = there.clone();
        *other.pointer_mut(kind.changed.0).unwrap() = kind.changed.1;
        find();
        world.expect(Expect::put(&one).json(body(&other)), other.clone());
        let updated = run(&format!("update lab {}", kind.change), "");
        assert_eq!(data(&updated), other);

        let mut bare = there.clone();
        bare.as_object_mut().unwrap().remove("not_known_to_scm");
        find();
        world.expect(Expect::put(&one).json(body(&bare)), bare.clone());
        let replaced = run("replace lab --file -", &bare.to_string());
        assert_eq!(data(&replaced), bare);

        world.expect(users(&kind.path, "200"), list_of(&there));
        let file = data(&run("export", ""));
        world.expect(users(&kind.path, "200"), list_of(&there));
        let same = run("import --file -", &file.to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged", "{}", kind.command);

        let by_name = || users(&kind.path, "200").query("name", "lab");
        world.expect(by_name(), list_of(&there));
        world.expect_empty(Expect::delete(&one));
        let deleted = run("delete lab --force", "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());

        for run in [created, updated, replaced, deleted] {
            let said = run.stderr_text();
            assert!(said.ends_with(LAST), "{}: {said}", kind.command);
        }

        // Without a terminal nobody can answer the question, which says what can happen.
        world.expect(by_name(), list_of(&there));
        let error = failure(&run("delete lab", ""), 1);
        assert!(error.contains("--force"), "{error}");
    }
    world.done();
}

#[test]
fn a_deletion_says_what_can_happen_and_a_missing_name_is_an_error() {
    let world = done(World::new(4 * 2));
    for kind in kinds() {
        let run = |words: &str| world.run(&format!("sase mobile-agent {} {words}", kind.command));
        let find = |name: &str| users(&kind.path, "200").query("name", name);
        world.expect(find("lab"), list_of(&kind.item));
        let dry = run("delete lab --dry-run");
        let said = dry.stderr_text().into_owned();
        assert!(
            said.contains("after which rules of forwarding profiles that name it may send"),
            "{said}"
        );

        world.expect_status(find("nowhere"), 404, not_there());
        let error = failure(&run("delete nowhere --force"), 1);
        assert!(error.contains("there is no "), "{error}");
    }
    world.done();
}

/// The SDK can read a destination without an ID, and no user location, source application or proxy.
#[test]
fn an_item_without_an_id_is_never_changed() {
    let world = done(World::new(3 + 5));
    for kind in &kinds()[1..] {
        world.expect(users(&kind.path, "100"), list_of(&sent(&kind.item)));
        let list = format!("sase mobile-agent {} list", kind.command);
        let error = failure(&world.run(&list), 1);
        assert!(error.contains("an item without an ID"), "{error}");
    }

    let [Kind { path, item, .. }, ..] = kinds();
    let (own, vendors) = (item.clone(), json!({"name": "default"}));
    let run = |words: &str, stdin: &str| {
        let words = format!("sase mobile-agent forwarding-destinations {words} --output json");
        world.run_with(&words, stdin)
    };
    let both = || crate::page(0, &[vendors.clone(), own.clone()], 2);
    world.expect(users(&path, "100"), both());
    assert_eq!(data(&run("list", "")), json!([vendors, own]));
    let by_name = users(&path, "200").query("name", "default");
    world.expect(by_name, list_of(&vendors));
    let error = failure(&run("get default", ""), 1);
    assert!(error.contains("without its ID"), "{error}");
    world.expect(users(&path, "200"), both());
    let export = run("export", "");
    assert_eq!(
        data(&export)["name"],
        Value::Null,
        "{}",
        export.stdout_text()
    );
    assert_eq!(data(&export).as_array().map(Vec::len), Some(1));
    assert!(
        export.stderr_text().contains("without an ID"),
        "{}",
        export.stderr_text()
    );
    world.expect(
        users(&path, "200").query("name", "default"),
        list_of(&vendors),
    );
    let error = failure(&run("delete default --force", ""), 1);
    assert!(error.contains("without its ID"), "{error}");
    world.expect(users(&path, "200"), both());
    let import = run("import --file -", "[{name: default, description: Mine}]");
    assert_eq!(import.code(), Some(1), "{}", import.stderr_text());
    let report = import.stdout_text();
    assert!(report.contains("scm only shows it here"), "{report}");
    world.done();
}

/// A change of it would reach further than the mobile users.
#[test]
fn an_item_from_elsewhere_is_only_shown_and_no_file_brings_one() {
    let world = done(World::new(2 * 2));
    let [Kind { path, item, .. }, ..] = kinds();
    let command = "sase mobile-agent forwarding-destinations";
    for (field, name) in [("folder", "All"), ("snippet", "default")] {
        let mut there = item.clone();
        there[field] = name.into();
        world.expect(users(&path, "200").query("name", "lab"), list_of(&there));
        world.expect(Expect::get(format!("{path}/{}", id(1))), there.clone());
        let error = failure(
            &world.run(&format!("{command} update lab --description a")),
            1,
        );
        assert!(
            error.contains("outside the folder `Mobile Users`"),
            "{error}"
        );
        world.expect(users(&path, "200").query("name", "lab"), list_of(&there));
        let error = failure(&world.run(&format!("{command} delete lab --force")), 1);
        assert!(
            error.contains("outside the folder `Mobile Users`"),
            "{error}"
        );

        let create = format!("{command} create --dry-run --file -");
        let error = failure(&world.run_with(&create, &there.to_string()), 1);
        assert!(error.contains(&format!("`{field}`")), "{error}");
    }
    world.done();
}

#[test]
fn a_user_location_is_found_in_one_of_two_ways() {
    let world = done(World::new(1));
    let [_, _, Kind { path, item, .. }, _] = kinds();
    let run = |words: &str, choice: Value| {
        let words = format!("sase mobile-agent forwarding-user-locations {words} --file -");
        world.run_with(
            &words,
            &json!({"name": "lab", "choice": choice}).to_string(),
        )
    };
    let addresses = json!([{"name": "192.0.2.0/24"}]);
    for choice in [
        json!({}),
        json!({"ip_addresses": addresses, "internal_host_detection": {"fqdn": "lab.example"}}),
    ] {
        let error = failure(&run("create --dry-run", choice), 1);
        assert!(error.contains("exactly one of `choice."), "{error}");
    }

    // An import of the other one leaves nothing of the first.
    let mut other = item.clone();
    other["choice"] = json!({"ip_addresses": addresses});
    let one = format!("{path}/{}", id(1));
    world.expect(users(&path, "200"), list_of(&item));
    world.expect(Expect::get(&one), item);
    world.expect(Expect::put(&one).json(body(&other)), other.clone());
    let import = run("import", other["choice"].clone());
    assert_eq!(import.code(), Some(0), "{}", import.stderr_text());

    let error = failure(
        &world.run("sase mobile-agent forwarding-user-locations create --name a"),
        2,
    );
    assert!(error.contains("--file"), "{error}");
    world.done();
}

/// prisma-airs-cli divided there.
#[test]
fn flags_take_no_comma_and_only_known_words() {
    let world = done(World::new(0));
    for (words, expected) in [
        (
            "forwarding-source-apps update lab --application a,b",
            "a comma",
        ),
        ("forwarding-proxies update lab --type other", "gp-and-pac"),
        (
            "forwarding-proxies update lab --fallback-option other",
            "fail-open",
        ),
        (
            "forwarding-proxies update lab --location-preference other",
            "specific-pa-location",
        ),
    ] {
        let error = failure(&world.run(&format!("sase mobile-agent {words}")), 2);
        assert!(error.contains(expected), "{words}: {error}");
    }
    world.done();
}
