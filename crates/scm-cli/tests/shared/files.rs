//! `export` and `import` of shared configuration, and what a list that is asked for a name answers.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, texas};

const TAGS: &str = "/config/objects/v1/tags";
const ADDRESSES: &str = "/config/objects/v1/addresses";

fn without_id(item: &Value) -> Value {
    let mut item = item.clone();
    item.as_object_mut().map(|fields| fields.remove("id"));
    item
}

/// The error of the service for a name that it does not have.
fn nothing() -> Value {
    json!({"_errors": [{"code": "API_I00013", "message": "Your configuration is not valid"}]})
}

#[test]
fn an_export_can_be_imported_and_then_changes_nothing() {
    let tags = [
        json!({"id": id(1), "name": "web", "folder": "Texas", "color": "Red", "comments": "Web"}),
        json!({"id": id(2), "name": "db", "folder": "Texas", "color": "Ultraviolet"}),
    ];
    let addresses = [
        json!({
            "id": id(1), "name": "www", "folder": "Texas", "fqdn": "www.example", "tag": ["a,b"],
            "description": "Web",
        }),
        json!({"id": id(2), "name": "net", "folder": "Texas", "ip_netmask": "192.0.2.0/24"}),
    ];
    for (resource, path, own) in [("tags", TAGS, tags), ("addresses", ADDRESSES, addresses)] {
        let mut inherited = own[0].clone();
        (inherited["id"], inherited["folder"]) = (id(3).into(), "All".into());
        let mut attached = own[0].clone();
        (attached["id"], attached["snippet"]) = (id(4).into(), "default".into());
        let mut of_vendor = without_id(&own[0]);
        (of_vendor["folder"], of_vendor["snippet"]) = ("All".into(), "predefined-snippet".into());
        if resource == "addresses" {
            // The SDK reads no address without an ID.
            of_vendor["id"] = id(5).into();
        }
        for domain in DOMAINS {
            let world = done(World::new(3));
            let words = format!("{domain} objects {resource}");
            let all = [
                &own[..],
                &[inherited.clone(), attached.clone(), of_vendor.clone()],
            ]
            .concat();
            world.expect(texas(path, "200", "0"), page(0, &all, 5));
            let exported = world.run(&format!("{words} export --folder Texas"));
            assert_eq!(exported.code(), Some(0), "{}", exported.stderr_text());
            let said = exported.stderr_text();
            assert!(said.contains("that the container inherits"), "{said}");
            assert!(!said.contains("does not take"), "{said}");
            let file = exported.stdout_text().into_owned();
            assert!(!file.contains("snippet") && !file.contains("All"), "{file}");

            let import = format!("{words} import --file - --output json");
            let results = |run: &scm_cli_test_harness::Run| {
                let report = data(run);
                let rows = report.as_array().into_iter().flatten();
                rows.map(|row| row["result"].clone()).collect::<Vec<_>>()
            };
            world.expect(texas(path, "200", "0"), page(0, &[], 0));
            for item in &own {
                world.expect(Expect::post(path).json(without_id(item)), item.clone());
            }
            let run = world.run_with(&import, &file);
            assert_eq!(results(&run), ["created", "created"], "{words}");
            assert!(run.stderr_text().ends_with(NOT_LIVE), "{words}");

            world.expect(texas(path, "200", "0"), page(0, &own, 2));
            let run = world.run_with(&import, &file);
            assert_eq!(results(&run), ["unchanged", "unchanged"], "{words}");
            world.done();
        }
    }
}

/// The SDK says that `comments` can be an object, and one such tag stops the import of the whole file.
#[test]
fn an_export_says_which_tag_the_import_would_refuse() {
    let world = done(World::new(1));
    let odd = |number, name: &str| json!({"id": id(number), "name": name, "folder": "Texas", "comments": {"a": "b"}});
    let db = json!({"id": id(2), "name": "db", "folder": "Texas", "comments": "Databases"});
    let all = [odd(1, "web"), db, odd(3, "app")];
    world.expect(texas(TAGS, "200", "0"), page(0, &all, 3));
    let exported = world.run("firewalls objects tags export --folder Texas");
    assert_eq!(exported.code(), Some(0), "{}", exported.stderr_text());
    let said = exported.stderr_text();
    for part in [
        "`import` does not take this file as it is",
        "`comments` must be text",
        &format!("the tag web (ID {}) in the folder Texas", id(1)),
        "and 1 more",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }

    let import = "firewalls objects tags import --file -";
    let error = failure(&world.run_with(import, &exported.stdout_text()), 1);
    assert!(error.contains("`comments` must be text"), "{error}");
    world.done();
}

#[test]
fn an_import_updates_what_differs_and_refuses_another_folder() {
    let world = done(World::new(1));
    let there = json!({"id": id(1), "name": "web", "folder": "Texas", "color": "Red"});
    let import = "firewalls objects tags import --file - --output json";
    let file = "[{name: web, folder: Texas, color: Blue}]";
    let error = failure(&world.run_with(&format!("{import} --folder Ohio"), file), 1);
    assert!(error.contains("names another container"), "{error}");

    let one = format!("{TAGS}/{}", id(1));
    world.expect(
        texas(TAGS, "200", "0"),
        page(0, std::slice::from_ref(&there), 1),
    );
    world.expect(Expect::get(&one), there.clone());
    let mut blue = there;
    blue["color"] = "Blue".into();
    world.expect(Expect::put(&one).json(without_id(&blue)), blue);
    assert_eq!(data(&world.run_with(import, file))[0]["result"], "updated");
    world.done();
}

/// The tag that the address names is not looked up in the other folder.
#[test]
fn an_export_can_be_imported_into_another_folder() {
    let addresses = [
        json!({"id": id(1), "name": "www", "folder": "Texas", "fqdn": "www.example", "tag": ["web"]}),
        json!({"id": id(2), "name": "net", "folder": "Texas", "ip_netmask": "192.0.2.0/24"}),
    ];
    let world = done(World::new(2));
    world.expect(texas(ADDRESSES, "200", "0"), page(0, &addresses, 2));
    let words = "firewalls objects addresses";
    let exported = world.run(&format!("{words} export --folder Texas"));
    assert_eq!(exported.code(), Some(0), "{}", exported.stderr_text());

    let ohio = Expect::get(ADDRESSES)
        .query("folder", "Ohio")
        .query("limit", "200")
        .query("offset", "0");
    world.expect(ohio, page(0, &[], 0));
    for (item, number) in addresses.iter().zip([3, 4]) {
        let mut new = without_id(item);
        new["folder"] = "Ohio".into();
        let request = Expect::post(ADDRESSES).json(new.clone());
        new["id"] = id(number).into();
        world.expect(request, new);
    }
    let import = format!("{words} import --folder Ohio --retarget --file - --output json");
    let run = world.run_with(&import, &exported.stdout_text());
    let row = |name: &str| {
        json!({
            "item": name, "from": "folder Texas", "to": "folder Ohio", "result": "created", "detail": null,
        })
    };
    assert_eq!(data(&run), json!([row("www"), row("net")]));
    world.done();
}

/// The list then answers with the item alone, or with HTTP 404.
#[test]
fn a_list_that_is_asked_for_a_name_need_not_answer_with_a_list() {
    let there = json!({"id": id(1), "name": "web", "folder": "Texas", "color": "Red"});
    let one = format!("{TAGS}/{}", id(1));
    let world = done(World::new(1 + 2 + 5));
    world.expect(named(TAGS, "web").times(2), there.clone());
    world.expect(Expect::get(&one), there.clone());
    let tags = "firewalls objects tags";
    let get = world.run(&format!("{tags} get web --folder Texas --output json"));
    assert_eq!(data(&get), there);
    world.expect_empty(Expect::delete(&one));
    let deleted = world.run(&format!("{tags} delete web --folder Texas --force"));
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());

    let commands = [
        ("get web", ""),
        ("export web", ""),
        ("update web --color Blue", ""),
        ("replace web --file -", "{name: web}"),
        ("delete web --force", ""),
    ];
    for (words, stdin) in commands {
        world.expect_status(named(TAGS, "web"), 404, nothing());
        let run = world.run_with(&format!("{tags} {words} --folder Texas"), stdin);
        let error = failure(&run, 1);
        let expected = "there is no tag with that name or ID; check `--folder` too";
        assert!(error.contains(expected), "{words}: {error}");
    }
    world.done();
}

#[test]
fn a_list_of_a_name_that_is_not_there_is_empty() {
    let world = done(World::new(1));
    let request = Expect::get(TAGS)
        .query("folder", "Texas")
        .query("limit", "200")
        .query("offset", "0")
        .query("name", "web");
    world.expect_status(request, 404, nothing());
    let run = world.run("firewalls objects tags list --name web --folder Texas --output json");
    assert_eq!(data(&run), json!([]));
    world.done();
}

/// An import that took it for an empty folder would create everything again.
#[test]
fn a_whole_list_that_is_not_there_is_an_error() {
    let world = done(World::new(3));
    for (words, limit) in [
        ("list", "100"),
        ("export", "200"),
        ("import --file -", "200"),
    ] {
        world.expect_status(texas(TAGS, limit, "0"), 404, nothing());
        let words = format!("firewalls objects tags {words} --folder Texas");
        let error = failure(&world.run_with(&words, "{name: web}"), 1);
        assert!(error.contains("404"), "{words}: {error}");
    }
    world.done();
}

/// A name with an ID in its form is asked for twice: as an ID, and as a name.
#[test]
fn an_id_that_nothing_has_is_an_error_after_both_requests() {
    let world = done(World::new(1));
    world.expect_status(Expect::get(format!("{TAGS}/{}", id(1))), 404, nothing());
    world.expect_status(named(TAGS, &id(1)), 404, nothing());
    let words = format!("firewalls objects tags get {} --folder Texas", id(1));
    let error = failure(&world.run(&words), 1);
    assert!(error.contains("there is no tag"), "{error}");
    world.done();
}

/// The vendor's own items have none. Nobody has seen an address like that, but one would hide every other. If this
/// test fails, the SDK reads them: correct docs/configuration/areas/foundation-changes.md then.
#[test]
fn the_sdk_reads_no_list_with_an_address_without_an_id() {
    let world = done(World::new(1));
    let own = json!({"id": id(1), "name": "own", "folder": "Texas", "fqdn": "a.example"});
    let other = json!({"name": "web", "snippet": "predefined-snippet", "fqdn": "b.example"});
    world.expect(texas(ADDRESSES, "100", "0"), page(0, &[own, other], 2));
    failure(
        &world.run("firewalls objects addresses list --folder Texas"),
        1,
    );
    world.done();
}
