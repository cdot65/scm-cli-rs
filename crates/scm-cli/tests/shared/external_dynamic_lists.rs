//! `objects external-dynamic-lists`: a list is of one of seven kinds and comes from a file, with a password and an
//! address that can have a secret in it.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const PATH: &str = "/config/objects/v1/external-dynamic-lists";
const LISTS: &str = "firewalls objects external-dynamic-lists";
const PASSWORD: &str = "gull-harbour-pass-1";
/// The kinds that a customer has a server for.
const OWN: [&str; 5] = ["ip", "domain", "url", "imsi", "imei"];

fn one() -> Expect {
    Expect::get(format!("{PATH}/{}", id(1)))
}

fn put(item: &Value) -> Expect {
    Expect::put(format!("{PATH}/{}", id(1))).json(sent(item))
}

fn list(kind: &str, settings: &Value) -> Value {
    json!({"id": id(1), "name": "feed", "folder": "Texas", "type": {kind: settings}})
}

fn settings() -> Value {
    json!({
        "url": "https://feeds.example/bad.txt", "description": "Bad ones", "recurring": {"daily": {"at": "03"}},
        "not_known_to_scm": [1],
    })
}

fn with_password() -> Value {
    let mut settings = settings();
    settings["auth"] = json!({"username": "reader", "password": PASSWORD});
    settings
}

/// `item` as `scm` shows it.
fn hidden(item: &Value) -> Value {
    let mut item = item.clone();
    for settings in item["type"]
        .as_object_mut()
        .into_iter()
        .flat_map(|kinds| kinds.values_mut())
    {
        settings["auth"]["password"] = "[redacted]".into();
    }
    item
}

#[track_caller]
fn hides(run: &Run, secret: &str) {
    for text in [run.stdout_text(), run.stderr_text()] {
        assert!(!text.contains(secret), "{secret}: {text}");
    }
}

/// A file for `import` with the one list.
fn import(world: &World, kind: &Value, more: &str) -> Run {
    let file = json!({"name": "feed", "folder": "Texas", "type": kind});
    let import = format!("{LISTS} import --file - --output json{more}");
    world.run_with(&import, &file.to_string())
}

fn listed(world: &World, there: &Value) {
    let items = std::slice::from_ref(there);
    world.expect(texas(PATH, "200", "0"), page(0, items, 1));
}

#[test]
fn both_domains_manage_a_list_under_both_names_and_hide_its_password() {
    let world = done(World::new(2 * 7));
    let feed = list("ip", &with_password());
    let mut moved = feed.clone();
    moved["type"]["ip"]["url"] = "https://new.example/bad.txt".into();
    let one_path = format!("{PATH}/{}", id(1));
    for (domain, name) in DOMAINS.into_iter().zip(["external-dynamic-lists", "edl"]) {
        let run = |words: &str, stdin: &str| {
            let words = format!("{domain} objects {name} {words} --debug");
            let run = world.run_with(&words, stdin);
            hides(&run, PASSWORD);
            run
        };
        world.expect(Expect::post(PATH).json(sent(&feed)), feed.clone());
        let created = run("create --file - --output json", &feed.to_string());
        assert_eq!(data(&created), hidden(&feed), "{domain}");
        assert!(created.stderr_text().contains(NOT_LIVE), "{domain}");

        world.expect(
            texas(PATH, "100", "0"),
            page(0, std::slice::from_ref(&feed), 1),
        );
        let all = run("list --folder Texas --output json", "");
        assert_eq!(data(&all), json!([hidden(&feed)]), "{domain}");

        world.expect(one(), feed.clone());
        let shown = run(&format!("get {} --output pretty", id(1)), "");
        let shown = shown.stdout_text();
        assert!(shown.contains("https://feeds.example/bad.txt"), "{shown}");
        assert!(!shown.contains("Predefined"), "{shown}");

        world.expect(
            texas(PATH, "200", "0"),
            page(0, std::slice::from_ref(&feed), 1),
        );
        let exported = run("export --folder Texas", "");
        assert!(exported.stdout_text().contains("[redacted]"), "{domain}");

        // The password is in the file again, so it can go to another server.
        world.expect(one(), feed.clone());
        world.expect(put(&moved), moved.clone());
        let words = format!("replace {} --file - --output json", id(1));
        let replaced = run(&words, &moved.to_string());
        assert_eq!(data(&replaced), hidden(&moved), "{domain}");

        world.expect_empty(Expect::delete(&one_path));
        world.expect(one(), moved.clone());
        let deleted = run(&format!("delete {} --force", id(1)), "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    }
    world.done();
}

#[test]
fn no_kind_of_list_shows_a_secret_of_its_own() {
    let world = done(World::new(5 * 3 + 2));
    let addresses = [
        ("https://ann:tern-word-1@feeds.example/a.txt", "tern-word-1"),
        (
            "https://feeds.example/a.txt?token=tern-word-2",
            "tern-word-2",
        ),
        ("https://feeds.example/k3yOfTheTern9/a.txt", "k3yOfTheTern9"),
    ];
    for kind in OWN {
        for (address, secret) in addresses {
            let mut there = list(kind, &with_password());
            there["type"][kind]["url"] = address.into();
            world.expect(one(), there);
            let get = world.run(&format!("{LISTS} get {} --output json --debug", id(1)));
            assert_eq!(get.code(), Some(0), "{}", get.stderr_text());
            hides(&get, PASSWORD);
            hides(&get, secret);
        }
    }
    // Nor does an error in which the service repeats it.
    for (field, secret) in [("auth", PASSWORD), ("url", "tern-word-1")] {
        let mut new = list("ip", &with_password());
        new["type"]["ip"]["url"] = addresses[0].0.into();
        let answer =
            json!({"_errors": [{"code": "E003", "message": format!("{field} is {secret}")}]});
        world.expect_status(Expect::post(PATH).json(sent(&new)), 400, answer);
        let create = format!("{LISTS} create --file - --debug");
        let run = world.run_with(&create, &new.to_string());
        hides(&run, secret);
        failure(&run, 1);
    }
    world.done();
}

/// Whatever the service shows in its place: nobody knows whether that is what it needs.
#[test]
fn a_change_without_the_password_is_refused() {
    let new_url = json!({"url": "https://other.example/x"});
    let world = done(World::new(OWN.len() * 4 * 3));
    for kind in OWN {
        for shown in [
            json!(PASSWORD),
            json!("********"),
            Value::Null,
            json!("absent"),
        ] {
            let mut there = list(kind, &with_password());
            let auth = there["type"][kind]["auth"].as_object_mut().unwrap();
            if shown == "absent" {
                auth.remove("password");
            } else {
                auth.insert("password".into(), shown.clone());
            }
            let field = "`type.*.auth.password`";

            world.expect(one(), there.clone());
            let update = format!("{LISTS} update {} --name other --dry-run", id(1));
            let run = world.run(&update);
            hides(&run, PASSWORD);
            let error = failure(&run, 1);
            assert!(
                error.contains(field) && error.contains("replace"),
                "{error}"
            );

            listed(&world, &there);
            let run = import(&world, &json!({kind: new_url}), " --dry-run");
            hides(&run, PASSWORD);
            assert_eq!(run.code(), Some(1), "{shown}");
            assert!(run.stdout_text().contains(field), "{shown}");

            // A file that has the sign-in, but not its password.
            let mut file = there.clone();
            file["type"][kind]["url"] = new_url["url"].clone();
            let auth = file["type"][kind]["auth"].as_object_mut().unwrap();
            auth.remove("password");
            world.expect(one(), there);
            let replace = format!("{LISTS} replace {} --file -", id(1));
            let error = failure(&world.run_with(&replace, &file.to_string()), 1);
            assert!(error.contains("auth.password`"), "{shown}: {error}");
        }
    }
    world.done();
}

/// A file that says nothing about the sign-in at all, and one that says that it is to go.
#[test]
fn a_sign_in_goes_only_if_the_file_says_so() {
    let world = done(World::new(OWN.len() * 2 + 1 + 3 + 1));
    let field = "`type.*.auth.password`";
    let replace = format!("{LISTS} replace {} --file - --output json", id(1));
    let mut of_another = settings();
    of_another["url"] = "https://other.example/x".into();
    for kind in OWN {
        let there = list(kind, &with_password());
        let file = list(kind, &of_another);
        world.expect(one(), there.clone());
        let run = world.run_with(&replace, &file.to_string());
        hides(&run, PASSWORD);
        let error = failure(&run, 1);
        assert!(error.contains(field), "{kind}: {error}");
        assert!(error.contains("null for `auth`"), "{kind}: {error}");

        let other = if kind == "ip" { "url" } else { "ip" };
        listed(&world, &there);
        let run = import(&world, &json!({other: of_another}), "");
        hides(&run, PASSWORD);
        assert_eq!(run.code(), Some(1), "{kind}");
        assert!(run.stdout_text().contains(field), "{kind}");
    }

    // The service needs a password beside a user name, so this is no way to say that there is none.
    let there = list("ip", &with_password());
    let mut file = there.clone();
    file["type"]["ip"]["auth"]["password"] = Value::Null;
    world.expect(one(), there.clone());
    let error = failure(&world.run_with(&replace, &file.to_string()), 1);
    assert!(error.contains("null for `auth`"), "{error}");

    let mut without = settings();
    without["auth"] = Value::Null;
    for (new, body) in [
        (json!({"ip": without}), json!({"ip": without})),
        (json!({"url": without}), json!({"url": without})),
        (
            json!({"ip": null, "url": settings()}),
            json!({"url": settings()}),
        ),
    ] {
        let mut changed = there.clone();
        changed["type"] = body;
        listed(&world, &there);
        world.expect(one(), there.clone());
        world.expect(put(&changed), changed);
        let run = import(&world, &new, "");
        assert_eq!(data(&run)[0]["result"], "updated", "{new}");
    }
    let changed = list("ip", &without);
    world.expect(one(), there);
    world.expect(put(&changed), changed.clone());
    let run = world.run_with(&replace, &changed.to_string());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn a_mark_or_a_mask_is_never_sent() {
    let world = done(World::new(1));
    for (field, value) in [
        ("password", "[redacted]"),
        ("password", "********"),
        ("url", "https://[redacted]@feeds.example/a.txt"),
        ("url", "https://ann:****@feeds.example/a.txt"),
    ] {
        let mut new = list("domain", &with_password());
        let settings = &mut new["type"]["domain"];
        let place = if field == "url" {
            settings
        } else {
            &mut settings["auth"]
        };
        place[field] = value.into();
        let run = world.run_with(&format!("{LISTS} create --file -"), &new.to_string());
        let error = failure(&run, 1);
        assert!(error.contains(field), "{value}: {error}");
    }
    // The service masked the address itself, so what it has is not known.
    let mut there = list("ip", &settings());
    there["type"]["ip"]["url"] = "https://ann:****@feeds.example/a.txt".into();
    world.expect(one(), there);
    let run = world.run(&format!("{LISTS} update {} --name other", id(1)));
    let error = failure(&run, 1);
    assert!(error.contains(".url`"), "{error}");
    world.done();
}

/// An export has one where the service shows it in place of the password.
#[test]
fn a_new_list_with_an_empty_password_is_refused() {
    let world = done(World::new(OWN.len()));
    for kind in OWN {
        let mut new = list(kind, &with_password());
        new["type"][kind]["auth"]["password"] = "".into();
        let create = format!("{LISTS} create --file - --dry-run");
        let error = failure(&world.run_with(&create, &new.to_string()), 1);
        assert!(error.contains("`type.*.auth.password`"), "{error}");

        world.expect(texas(PATH, "200", "0"), page(0, &[], 0));
        let run = import(&world, &new["type"], "");
        assert_eq!(run.code(), Some(1), "{}", run.stdout_text());
        assert!(run.stdout_text().contains("`type.*.auth.password`"));
    }
    world.done();
}

#[test]
fn an_import_of_another_kind_leaves_nothing_of_the_old_one() {
    let mut kinds: Vec<Value> = OWN.map(|kind| json!({kind: settings()})).into();
    for kind in ["predefined_ip", "predefined_url"] {
        kinds.push(json!({kind: {"url": "panw-known-ip-list"}}));
    }
    let world = done(World::new(kinds.len()));
    for (index, new) in kinds.iter().enumerate() {
        let mut there = list("ip", &with_password());
        there["type"] = kinds[(index + 1) % kinds.len()].clone();
        let mut changed = there.clone();
        changed["type"] = new.clone();
        listed(&world, &there);
        world.expect(one(), there);
        world.expect(put(&changed), changed);
        let run = import(&world, new, "");
        assert_eq!(data(&run)[0]["result"], "updated", "{new}");
    }
    world.done();
}

#[test]
fn an_import_of_another_interval_leaves_nothing_of_the_old_one() {
    let intervals = [
        json!({"five_minute": {}}),
        json!({"hourly": {}}),
        json!({"daily": {"at": "03"}}),
        json!({"weekly": {"day_of_week": "monday", "at": "03"}}),
        json!({"monthly": {"day_of_month": 1, "at": "03"}}),
    ];
    let world = done(World::new(OWN.len() * 5 + 1));
    for kind in OWN {
        for (index, new) in intervals.iter().enumerate() {
            let mut there = list(kind, &settings());
            there["type"][kind]["recurring"] = intervals[(index + 1) % 5].clone();
            let mut changed = there.clone();
            changed["type"][kind]["recurring"] = new.clone();
            listed(&world, &there);
            world.expect(one(), there);
            world.expect(put(&changed), changed);
            let run = import(&world, &json!({kind: {"recurring": new}}), "");
            assert_eq!(data(&run)[0]["result"], "updated", "{kind} {new}");
        }
    }
    let there = list("ip", &settings());
    listed(&world, &there);
    let run = import(&world, &there["type"], "");
    assert_eq!(data(&run)[0]["result"], "unchanged");
    world.done();
}

#[test]
fn a_list_needs_a_file_with_one_kind_and_one_interval() {
    let world = done(World::new(0));
    let create = format!("{LISTS} create --folder Texas");
    let error = failure(&world.run(&create), 2);
    assert!(error.contains("--file"), "{error}");
    let interval = "`type.ip.recurring` needs exactly one of";
    for (kind, expected) in [
        (json!({}), "exactly one of `type.predefined_ip`"),
        (
            json!({"ip": settings(), "url": settings()}),
            "exactly one of `type.predefined_ip`",
        ),
        (json!({"ip": {"url": "https://a.example"}}), interval),
        (
            json!({"ip": {"url": "https://a.example", "recurring": {}}}),
            interval,
        ),
        (
            json!({"ip": {"url": "https://a.example", "recurring": {"hourly": {}, "daily": {"at": "03"}}}}),
            interval,
        ),
    ] {
        let file = json!({"name": "feed", "type": kind}).to_string();
        let error = failure(&world.run_with(&format!("{create} --file -"), &file), 1);
        assert!(error.contains(expected), "{kind}: {error}");
    }
    world.done();
}

/// As a real tenant answered: the vendor's own have no ID, and one of a snippet also names a folder.
#[test]
fn what_lives_elsewhere_is_shown_and_not_changed() {
    let world = done(World::new(5));
    let vendor = json!({
        "name": "Known bad", "snippet": "predefined", "display_name": "Known bad ones",
        "type": {"predefined_ip": {"url": "panw-known-ip-list"}},
    });
    let mut of_snippet = list("ip", &settings());
    (of_snippet["name"], of_snippet["snippet"]) = ("shared".into(), "Branch".into());
    let both = [vendor.clone(), of_snippet.clone()];
    world.expect(texas(PATH, "100", "0"), page(0, &both, 2));
    let all = world.run(&format!("{LISTS} list --folder Texas --output json"));
    assert_eq!(data(&all), json!(both));

    world.expect(texas(PATH, "200", "0"), page(0, &both, 2));
    let exported = world.run(&format!("{LISTS} export --folder Texas --output json"));
    assert_eq!(data(&exported), json!([]));

    world.expect(named(PATH, "Known bad"), vendor);
    let words = [
        "firewalls",
        "objects",
        "edl",
        "delete",
        "Known bad",
        "--folder",
        "Texas",
        "--force",
    ];
    failure(&world.run_words(&words), 1);

    world.expect(named(PATH, "shared"), of_snippet);
    let run = world.run(&format!("{LISTS} delete shared --folder Texas --force"));
    let error = failure(&run, 1);
    assert!(error.contains("Branch"), "{error}");

    world.expect_status(named(PATH, "gone"), 404, json!({}));
    let error = failure(&world.run(&format!("{LISTS} get gone --folder Texas")), 1);
    assert!(
        error.contains("there is no external dynamic list"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_kind_that_scm_does_not_know_is_refused_unless_the_service_has_it() {
    let world = done(World::new(2 * 2 + 1));
    let refused = "`type.asn` is not known; it needs exactly one of `type.predefined_ip`";
    let plain = json!({"url": "https://feeds.example/a.txt", "recurring": {"hourly": {}}});
    let (there, asn) = (list("ip", &plain), json!({"asn": plain}));
    for more in ["", " --dry-run"] {
        let mut file = there.clone();
        file["type"] = asn.clone();
        let words = format!("{LISTS} create --file -{more}");
        let error = failure(&world.run_with(&words, &file.to_string()), 1);
        assert!(error.contains(refused), "{more}: {error}");
        world.expect(one(), there.clone());
        let words = format!("{LISTS} replace {} --file -{more}", id(1));
        let error = failure(&world.run_with(&words, &file.to_string()), 1);
        assert!(error.contains(refused), "{more}: {error}");
        listed(&world, &there);
        let run = import(&world, &asn, more);
        assert_eq!(run.code(), Some(1), "{more}");
        let report = run.stdout_text();
        assert!(report.contains(refused), "{more}: {report}");
    }
    let mut later = there;
    later["type"] = asn.clone();
    listed(&world, &later);
    assert_eq!(data(&import(&world, &asn, ""))[0]["result"], "unchanged");
    world.done();
}
