//! The four kinds of group in `objects`, and the flags that change one member.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const ADDRESSES: &str = "/config/objects/v1/address-groups";
const FIREWALLS: &str = "firewalls objects address-groups";

/// The resources whose members have flags of their own, and where an item has them.
const WITH_MEMBERS: [(&str, &str); 3] = [
    ("address-groups", "static"),
    ("application-groups", "members"),
    ("service-groups", "members"),
];

fn path(resource: &str) -> String {
    format!("/config/objects/v1/{resource}")
}

fn get(resource: &str) -> Expect {
    Expect::get(format!("{}/{}", path(resource), id(1)))
}

fn put(resource: &str, item: &Value) -> Expect {
    Expect::put(format!("{}/{}", path(resource), id(1))).json(sent(item))
}

/// A group in Texas with these fields too, and one that `scm` does not know.
fn group(fields: Value) -> Value {
    let mut group = json!({
        "id": id(1), "name": "web", "folder": "Texas", "not_known_to_scm": [1, {"deep": true}],
    });
    if let (Value::Object(group), Value::Object(fields)) = (&mut group, fields) {
        group.extend(fields);
    }
    group
}

#[test]
fn both_domains_have_the_four_kinds_of_group() {
    let kinds = [
        (
            "address-groups",
            "--member a --member b --description Web --tag prod",
            json!({"static": ["a", "b"], "description": "Web", "tag": ["prod"]}),
        ),
        (
            "address-groups",
            "--dynamic-filter prod",
            json!({"dynamic": {"filter": "prod"}}),
        ),
        (
            "application-groups",
            "--member dns --member ssl",
            json!({"members": ["dns", "ssl"]}),
        ),
        (
            "service-groups",
            "--member http --tag prod",
            json!({"members": ["http"], "tag": ["prod"]}),
        ),
        (
            "dynamic-user-groups",
            "--filter risky --description Risky --tag prod",
            json!({"filter": "risky", "description": "Risky", "tag": ["prod"]}),
        ),
    ];
    let world = done(World::new(3 * 2 * kinds.len()));
    for domain in DOMAINS {
        for (resource, flags, fields) in &kinds {
            let run = |words: &str| {
                let run = world.run(&format!(
                    "{domain} objects {resource} {words} --folder Texas --output json"
                ));
                let said = run.stderr_text().into_owned();
                (data(&run), said)
            };
            let mut item = group(fields.clone());
            world.expect(
                texas(&path(resource), "100", "0"),
                page(0, std::slice::from_ref(&item), 1),
            );
            assert_eq!(run("list").0, json!([item]), "{domain} {resource}");

            item.as_object_mut()
                .map(|item| item.remove("not_known_to_scm"));
            world.expect(Expect::post(path(resource)).json(sent(&item)), item.clone());
            let (created, said) = run(&format!("create --name web {flags}"));
            assert_eq!(created, item, "{domain} {resource}");
            assert!(said.ends_with(NOT_LIVE), "{said}");

            let mut other = item.clone();
            other["name"] = "www".into();
            world.expect(
                named(&path(resource), "web"),
                page(0, std::slice::from_ref(&item), 1),
            );
            world.expect(get(resource), item.clone());
            world.expect(put(resource, &other), other.clone());
            let (updated, said) = run("update web --name www");
            assert_eq!(updated, other, "{domain} {resource}");
            assert!(said.ends_with(NOT_LIVE), "{said}");
        }
    }
    world.done();
}

#[test]
fn a_change_between_static_and_dynamic_leaves_nothing_of_the_old_kind() {
    let is_static = group(json!({"static": ["a", "b"], "tag": ["prod"]}));
    let is_dynamic = group(json!({"dynamic": {"filter": "prod", "not_known": 1}, "tag": ["prod"]}));
    let now_dynamic = group(json!({"dynamic": {"filter": "test"}, "tag": ["prod"]}));
    let now_static = group(json!({"static": ["c"], "tag": ["prod"]}));
    let world = done(World::new(4));
    for (before, flags, file, after) in [
        (
            &is_static,
            "--dynamic-filter test",
            "{dynamic: {filter: test}, ",
            &now_dynamic,
        ),
        (&is_dynamic, "--member c", "{static: [c], ", &now_static),
    ] {
        world.expect(get("address-groups"), before.clone());
        world.expect(put("address-groups", after), after.clone());
        let update = format!("{FIREWALLS} update {} {flags} --output json", id(1));
        assert_eq!(data(&world.run(&update)), *after);

        let list = page(0, std::slice::from_ref(before), 1);
        world.expect(texas(ADDRESSES, "200", "0"), list);
        world.expect(get("address-groups"), before.clone());
        world.expect(put("address-groups", after), after.clone());
        let import = format!("{FIREWALLS} import --file - --output json");
        let run = world.run_with(&import, &format!("[{file} name: web, folder: Texas}}]"));
        assert_eq!(data(&run)[0]["result"], "updated", "{}", run.stderr_text());
    }
    world.done();
}

/// The SDK also reads a null for the kind that a group is not of.
#[test]
fn a_null_for_the_other_kind_is_no_change() {
    let is_static = group(json!({"static": ["a"], "dynamic": null}));
    let is_dynamic = group(json!({"static": null, "dynamic": {"filter": "prod"}}));
    let world = done(World::new(7));
    for (before, flags, short) in [
        (&is_static, "--add-member a", "{static: [a], "),
        (
            &is_dynamic,
            "--dynamic-filter prod",
            "{dynamic: {filter: prod}, ",
        ),
    ] {
        world.expect(get("address-groups"), before.clone());
        let run = world.run(&format!(
            "{FIREWALLS} update {} {flags} --output json",
            id(1)
        ));
        assert_eq!(data(&run), *before);
        let said = run.stderr_text();
        assert!(said.contains("no change needed for"), "{said}");

        // The same item, and one without the null.
        let short = format!("[{short} name: web, folder: Texas}}]");
        for file in [json!([before]).to_string(), short] {
            let list = page(0, std::slice::from_ref(before), 1);
            world.expect(texas(ADDRESSES, "200", "0"), list);
            let import = format!("{FIREWALLS} import --file - --output json");
            let run = world.run_with(&import, &file);
            assert_eq!(data(&run)[0]["result"], "unchanged", "{file}");
        }
    }

    // A real change sends nothing of the other kind.
    let after = group(json!({"static": ["a", "b"]}));
    world.expect(get("address-groups"), is_static);
    world.expect(put("address-groups", &after), after.clone());
    let run = world.run(&format!(
        "{FIREWALLS} update {} --add-member b --output json",
        id(1)
    ));
    assert_eq!(data(&run), after);
    world.done();
}

#[test]
fn an_address_group_has_exactly_one_kind() {
    let world = done(World::new(0));
    let create = format!("{FIREWALLS} create --folder Texas");
    for flags in ["--name web", "--name web --member a --dynamic-filter b"] {
        let error = failure(&world.run(&format!("{create} {flags}")), 2);
        assert!(error.contains("--dynamic-filter"), "{error}");
    }
    let file = "{name: web, static: [a], dynamic: {filter: b}}";
    let error = failure(&world.run_with(&format!("{create} --file -"), file), 1);
    assert!(
        error.contains("exactly one of `static`, `dynamic.filter`"),
        "{error}"
    );
    world.done();
}

#[test]
fn one_member_is_added_or_removed_and_no_other_is_touched() {
    let members: Vec<String> = (1..=300).map(|number| format!("m-{number}")).collect();
    let mut changed = members.clone();
    changed.retain(|member| member != "m-7" && member != "m-300");
    changed.extend(["new".to_owned(), "a new".to_owned()]);
    let world = done(World::new(2 * WITH_MEMBERS.len()));
    for (resource, at) in WITH_MEMBERS {
        let before = group(json!({at: members}));
        let after = group(json!({at: changed}));
        world.expect(get(resource).times(2), before);
        world.expect(put(resource, &after), after.clone());
        let id = id(1);
        let words = ["firewalls", "objects", resource, "update", &id];
        let flags = [
            "--add-member",
            "new",
            "--remove-member",
            "m-300",
            "--add-member",
            "a new",
            "--remove-member",
            "m-7",
            "--add-member",
            "new",
            "--output",
            "json",
        ];
        let words = [&words[..], &flags].concat();
        let planned = world.run_words(&[&words[..], &["--dry-run"]].concat());
        assert_eq!(data(&planned), after, "{resource}");
        assert!(
            planned
                .stderr_text()
                .starts_with("dry run: would update the")
        );
        let run = world.run_words(&words);
        assert_eq!(data(&run), after, "{resource}");
        assert!(run.stderr_text().ends_with(NOT_LIVE));
    }
    world.done();
}

#[test]
fn a_member_that_needs_no_change_is_named() {
    let world = done(World::new(2));
    let before = group(json!({"static": ["a", "b"]}));
    let update = format!("{FIREWALLS} update {} --output json", id(1));

    world.expect(get("address-groups"), before.clone());
    let run = world.run(&format!(
        "{update} --add-member b --remove-member x --remove-member y"
    ));
    assert_eq!(data(&run), before);
    let said = run.stderr_text();
    assert!(said.contains("already in `static`: b\n"), "{said}");
    assert!(said.contains("not in `static`: x, y\n"), "{said}");
    assert!(said.contains("no change needed for"), "{said}");
    assert!(!said.contains("not live"), "{said}");

    // The rest of the change is made.
    let after = group(json!({"static": ["a", "b", "c"], "description": "Web"}));
    world.expect(get("address-groups"), before);
    world.expect(put("address-groups", &after), after.clone());
    let run = world.run(&format!(
        "{update} --add-member a --add-member c --description Web"
    ));
    assert_eq!(data(&run), after);
    let said = run.stderr_text();
    assert!(said.contains("already in `static`: a\n"), "{said}");
    assert!(said.contains("updated the"), "{said}");
    world.done();
}

#[test]
fn a_dynamic_address_group_has_no_members_to_change() {
    let world = done(World::new(2));
    for (flag, fields) in [
        ("--add-member", json!({"dynamic": {"filter": "prod"}})),
        // With an empty list beside the filter it is still a dynamic one.
        (
            "--remove-member",
            json!({"dynamic": {"filter": "prod"}, "static": []}),
        ),
    ] {
        world.expect(get("address-groups"), group(fields));
        let run = world.run(&format!("{FIREWALLS} update {} {flag} a", id(1)));
        let error = failure(&run, 1);
        assert!(
            error.contains("has `dynamic.filter` in the place of `static`"),
            "{error}"
        );
        assert!(error.contains("`--member`"), "{error}");
    }
    world.done();
}

/// `--member` would be refused for it too, so the error does not name it.
#[test]
fn a_dynamic_group_of_the_vendor_is_refused_for_what_it_is() {
    let world = done(World::new(1));
    let mut vendors = group(json!({"dynamic": {"filter": "prod"}}));
    vendors.as_object_mut().unwrap().remove("folder");
    world.expect(get("address-groups"), vendors);
    let run = world.run(&format!("{FIREWALLS} update {} --add-member a", id(1)));
    let error = failure(&run, 1);
    assert!(
        error.contains("names no folder, snippet or device"),
        "{error}"
    );
    assert!(!error.contains("--member"), "{error}");
    world.done();
}

#[test]
fn what_cannot_be_meant_is_refused_before_a_request() {
    let world = done(World::new(0));
    for (resource, _) in WITH_MEMBERS {
        let id = id(1);
        for (flags, why) in [
            (
                &["--add-member", "a", "--member", "b"][..],
                "cannot be used",
            ),
            (&["--remove-member", "a", "--member", "b"], "cannot be used"),
            (
                &["--add-member", "a", "--remove-member", "a"],
                "the same name",
            ),
            (&["--add-member", "a,b"], "`--add-member` takes one name"),
            (
                &["--remove-member", "a,b"],
                "`--remove-member` takes one name",
            ),
            (&["--add-member", ""], "`--add-member` must not be empty"),
            (
                &["--remove-member", " a"],
                "`--remove-member` must not be empty",
            ),
        ] {
            let words = ["firewalls", "objects", resource, "update", &id];
            let error = failure(&world.run_words(&[&words[..], flags].concat()), 2);
            assert!(error.contains(why), "{resource} {flags:?}: {error}");
        }
    }
    let both = format!(
        "{FIREWALLS} update {} --add-member a --dynamic-filter b",
        id(1)
    );
    failure(&world.run(&both), 2);
    // Only `update` of these three resources has them.
    for words in [
        "address-groups create --name web --folder Texas",
        "dynamic-user-groups update web --folder Texas",
        "tags update web --folder Texas",
    ] {
        failure(
            &world.run(&format!("firewalls objects {words} --add-member a")),
            2,
        );
    }
    world.done();
}

/// The SDK reads no group without an ID, and does not say which one it was.
#[test]
fn a_group_without_an_id_fails_the_list_and_the_error_says_what_it_may_be() {
    let resources = WITH_MEMBERS.map(|(resource, _)| resource);
    let world = done(World::new(4));
    for resource in resources.into_iter().chain(["dynamic-user-groups"]) {
        let vendors = json!({
            "name": "vendor", "snippet": "predefined-snippet", "static": ["a"], "members": ["a"],
            "filter": "a",
        });
        world.expect(texas(&path(resource), "100", "0"), page(0, &[vendors], 1));
        let run = world.run(&format!("firewalls objects {resource} list --folder Texas"));
        let error = failure(&run, 1);
        assert!(error.contains("without an ID"), "{resource}: {error}");
    }
    world.done();
}
