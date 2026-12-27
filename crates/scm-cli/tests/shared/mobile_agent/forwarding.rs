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
                "folder": "Mobile Users",
                "internal_host_detection": {"ip_address": "192.0.2.1", "fqdn": "lab.example", "deep": 1},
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

/// The SDK can read no source application and no proxy without an ID.
#[test]
fn an_item_without_an_id_is_never_changed() {
    let world = done(World::new(2 + 5));
    let [_, apps, _, proxies] = kinds();
    for kind in [apps, proxies] {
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

/// The vendor documents both ways below `choice`. The service drops that without a word, and has them at the top.
#[test]
fn a_user_location_is_found_in_one_of_two_ways() {
    let world = done(World::new(6));
    let [_, _, Kind { path, item, .. }, _] = kinds();
    let run = |words: &str, ways: Value| {
        let words = format!("sase mobile-agent forwarding-user-locations {words} --output json");
        let mut file = ways;
        file["name"] = "lab".into();
        world.run_with(&words, &file.to_string())
    };
    let addresses = json!(["192.0.2.0/24", "198.51.100.1"]);
    let host = json!({"ip_address": "192.0.2.1", "fqdn": "lab.example"});
    for (ways, says) in [
        (json!({}), "exactly one of `internal_host_detection`"),
        (
            json!({"ip_addresses": addresses, "internal_host_detection": host}),
            "exactly one of `internal_host_detection`",
        ),
        (
            json!({"ip_addresses": [{"name": "192.0.2.0/24"}]}),
            "does not have the fields and types",
        ),
        (
            json!({"ip_addresses": addresses, "choice": {"ip_addresses": addresses}}),
            "ignores `choice`",
        ),
    ] {
        let error = failure(&run("create --dry-run --file -", ways), 1);
        assert!(error.contains(says), "{says}: {error}");
    }

    // An import of the other one leaves nothing of the first.
    let mut other = item.clone();
    other
        .as_object_mut()
        .unwrap()
        .remove("internal_host_detection");
    other["ip_addresses"] = addresses.clone();
    let one = format!("{path}/{}", id(1));
    let change = || run("import --file -", json!({"ip_addresses": addresses}));
    world.expect(users(&path, "200"), list_of(&item));
    world.expect(Expect::get(&one), item.clone());
    world.expect(Expect::put(&one).json(body(&other)), other.clone());
    let import = change();
    assert_eq!(data(&import)[0]["result"], "updated");
    world.expect(users(&path, "200"), list_of(&other));
    assert_eq!(data(&change())[0]["result"], "unchanged");
    world.expect(users(&path, "200"), list_of(&item));
    let old = run(
        "import --file -",
        json!({"choice": {"ip_addresses": addresses}}),
    );
    assert_eq!(old.code(), Some(1), "{}", old.stderr_text());
    assert!(old.stdout_text().contains("ignores `choice`"), "{old:?}");

    // A location that was made with `choice` has neither, and can get one.
    let mut without = other.clone();
    without.as_object_mut().unwrap().remove("ip_addresses");
    world.expect(users(&path, "100"), list_of(&without));
    assert_eq!(data(&run("list", json!({}))), json!([without]));
    world.expect(users(&path, "200").query("name", "lab"), list_of(&without));
    world.expect(Expect::get(&one), without);
    world.expect(
        Expect::put(&one).json(json!({"name": "lab", "ip_addresses": addresses})),
        other,
    );
    let replaced = run("replace lab --file -", json!({"ip_addresses": addresses}));
    assert_eq!(data(&replaced)["ip_addresses"], addresses);

    // What the service says of a refusal comes out.
    let new = json!({"name": "lab", "ip_addresses": addresses});
    let post = Expect::post(&path).query("folder", "Mobile Users");
    world.expect_status(
        post.json(new.clone()),
        400,
        json!({"_errors": [{"code": "E003", "message": "Invalid Object"}]}),
    );
    let error = failure(&run("create --file -", new), 1);
    assert!(error.contains("HTTP 400): Invalid Object"), "{error}");
    let error = failure(
        &world.run("sase mobile-agent forwarding-user-locations create --name a"),
        2,
    );
    assert!(error.contains("--file"), "{error}");
    world.done();
}

/// Unlike the SDK, `scm` can read one, and never changes it.
#[test]
fn a_user_location_without_an_id_is_only_shown() {
    let world = done(World::new(2));
    let [_, _, Kind { path, item, .. }, _] = kinds();
    let mut vendors = item.clone();
    vendors.as_object_mut().unwrap().remove("id");
    let run = |words: &str| {
        world.run(&format!(
            "sase mobile-agent forwarding-user-locations {words} --output json"
        ))
    };
    world.expect(users(&path, "100"), list_of(&vendors));
    assert_eq!(data(&run("list")), json!([vendors]));
    world.expect(users(&path, "200").query("name", "lab"), list_of(&vendors));
    let error = failure(&run("delete lab --force"), 1);
    assert!(error.contains("without its ID"), "{error}");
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
