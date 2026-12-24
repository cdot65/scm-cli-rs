//! `setup variables`: the only part of `setup` whose items live in a container.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, texas};

const PATH: &str = "/config/setup/v1/variables";

/// As the service sends it, with everything that only it sets.
fn there() -> Value {
    json!({
        "id": id(1), "name": "$dns", "type": "ip-netmask", "value": "192.0.2.1", "folder": "Texas",
        "description": "DNS", "used_in": [{"name": "rule-1", "type": "security"}], "overridden": false,
        "labels": ["a"], "parent": "All", "snippets": ["default"], "model": "PA-440",
        "serial_number": "000000000001", "device_only": false, "not_known_to_scm": [1, {"deep": true}],
    })
}

/// The same as a change sends it.
fn body() -> Value {
    json!({
        "name": "$dns", "type": "ip-netmask", "value": "192.0.2.1", "folder": "Texas", "description": "DNS",
        "not_known_to_scm": [1, {"deep": true}],
    })
}

fn one(number: usize) -> Expect {
    Expect::get(format!("{PATH}/{}", id(number)))
}

fn put(body: Value) -> Expect {
    Expect::put(format!("{PATH}/{}", id(1))).json(body)
}

#[test]
fn both_domains_have_every_everyday_command_for_variables() {
    let world = done(World::new(2 * 10));
    for domain in DOMAINS {
        let run = |words: &str, stdin: &str| {
            let words = format!("{domain} setup variables {words} --folder Texas --output json");
            world.run_with(&words, stdin)
        };
        let all = || page(0, &[there()], 1);
        let read = || {
            world.expect(named(PATH, "$dns"), there());
            world.expect(one(1), there());
        };

        world.expect(texas(PATH, "100", "0"), all());
        assert_eq!(data(&run("list", "")), json!([there()]), "{domain}");
        read();
        assert_eq!(data(&run("get $dns", "")), there(), "{domain}");

        let mut new = json!({
            "name": "$port", "type": "port", "value": "8080", "description": "Web", "folder": "Texas",
        });
        let request = Expect::post(PATH).json(new.clone());
        new["id"] = id(2).into();
        world.expect(request, new.clone());
        let created = run(
            "create --name $port --type port --value 8080 --description Web",
            "",
        );
        assert_eq!(data(&created), new, "{domain}");

        let (mut changed, mut answer) = (body(), there());
        changed["value"] = "192.0.2.2".into();
        answer["value"] = "192.0.2.2".into();
        read();
        world.expect(put(changed), answer.clone());
        let updated = run("update $dns --value 192.0.2.2", "");
        assert_eq!(data(&updated), answer, "{domain}");

        // A file can have a type that is not in the vendor's list.
        let bare = json!({"name": "$dns", "type": "made-up", "value": "x", "folder": "Texas"});
        read();
        world.expect(put(bare), there());
        let replaced = run(
            "replace $dns --file -",
            "{name: $dns, type: made-up, value: x}",
        );
        assert_eq!(replaced.code(), Some(0), "{}", replaced.stderr_text());

        world.expect(texas(PATH, "200", "0"), all());
        let file = data(&run("export", "")).to_string();
        world.expect(texas(PATH, "200", "0"), all());
        let same = run("import --file -", &file);
        assert_eq!(data(&same)[0]["result"], "unchanged", "{domain}");

        world.expect(texas(PATH, "200", "0"), page(0, &[], 0));
        world.expect(Expect::post(PATH).json(body()), there());
        let imported = run("import --file -", &file);
        assert_eq!(data(&imported)[0]["result"], "created", "{domain}");

        world.expect(named(PATH, "$dns"), there());
        world.expect_empty(Expect::delete(format!("{PATH}/{}", id(1))));
        let deleted = run("delete $dns --force", "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());

        for run in [created, updated, replaced, imported, deleted] {
            let said = run.stderr_text();
            assert!(said.ends_with(NOT_LIVE), "{domain}: {said}");
        }
    }
    world.done();
}

#[test]
fn a_variable_goes_to_another_folder_and_an_inherited_one_does_not() {
    let world = done(World::new(3));
    let (mut above, mut attached) = (there(), there());
    (above["id"], above["name"], above["folder"]) = (id(2).into(), "$up".into(), "All".into());
    (attached["id"], attached["name"]) = (id(3).into(), "$of-snippet".into());
    attached["snippet"] = "default".into();
    let all = [there(), above, attached.clone()];
    world.expect(texas(PATH, "200", "0"), page(0, &all, 3));
    let export = world.run("sase setup variables export --folder Texas");
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    let said = export.stderr_text();
    assert!(
        said.contains("left out 2 variables for other configuration that the container inherits"),
        "{said}"
    );

    let ohio = Expect::get(PATH)
        .query("folder", "Ohio")
        .query("limit", "200")
        .query("offset", "0");
    world.expect(ohio, page(0, &[], 0));
    let mut new = body();
    new["folder"] = "Ohio".into();
    let request = Expect::post(PATH).json(new.clone());
    new["id"] = id(4).into();
    world.expect(request, new);
    let import = "sase setup variables import --folder Ohio --retarget --file - --output json";
    let run = world.run_with(import, &export.stdout_text());
    let expected = json!([{
        "item": "$dns", "from": "folder Texas", "to": "folder Ohio", "result": "created", "detail": null,
    }]);
    assert_eq!(data(&run), expected);

    // It lives in the snippet, and a change would reach every folder that has it.
    world.expect(named(PATH, "$of-snippet"), attached);
    let words = "sase setup variables update $of-snippet --value x --folder Texas";
    let error = failure(&world.run(words), 1);
    assert!(
        error.contains("there is one in the snippet default"),
        "{error}"
    );
    world.done();
}

/// The vendor's answer can have one, and `import` makes no variable of it.
#[test]
fn an_export_says_that_an_empty_value_makes_no_new_variable() {
    let world = done(World::new(2));
    let mut empty = there();
    empty["value"] = "".into();
    let all = page(0, std::slice::from_ref(&empty), 1);
    world.expect(texas(PATH, "200", "0"), all);
    let export = world.run("sase setup variables export --folder Texas");
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    let said = export.stderr_text();
    for part in [
        "`import` does not take this file as it is",
        "$dns",
        "for a new item, `value` must not be empty",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }

    world.expect(texas(PATH, "200", "0"), page(0, &[], 0));
    let import = "sase setup variables import --file - --output json";
    let run = world.run_with(import, &export.stdout_text());
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    let report = run.stdout_text();
    assert!(report.contains("`value` must not be empty"), "{report}");
    world.done();
}

/// The SDK reads only a text (scm-sdk-rs #40). A list without that variable would look complete. If this test fails
/// because the SDK reads it now, show it, and correct DESIGN.
#[test]
fn a_value_that_is_an_object_is_an_error_and_never_a_shorter_list() {
    let world = done(World::new(5));
    let mut odd = there();
    (odd["id"], odd["value"]) = (id(2).into(), json!({"hidden-part": 5}));
    let all = || page(0, &[there(), odd.clone()], 2);
    for (words, request, answer) in [
        ("list --folder Texas", texas(PATH, "100", "0"), all()),
        ("export --folder Texas", texas(PATH, "200", "0"), all()),
        (
            "import --file - --folder Texas",
            texas(PATH, "200", "0"),
            all(),
        ),
        ("get $dns --folder Texas", named(PATH, "$dns"), odd.clone()),
        (&format!("get {}", id(2)), one(2), odd.clone()),
    ] {
        world.expect(request, answer);
        let run = world.run_with(
            &format!("firewalls setup variables {words}"),
            &body().to_string(),
        );
        let error = failure(&run, 1);
        for part in ["a response scm does not understand", "`value` is an object"] {
            assert!(error.contains(part), "{words}: {error}");
        }
        assert!(!error.contains("hidden-part"), "{words}: {error}");
    }
    world.done();
}

/// One folder of a real tenant answers like that, and nobody knows why.
#[test]
fn a_folder_without_an_answer_is_an_ordinary_error() {
    let world = done(World::new(1));
    world.expect_status(texas(PATH, "100", "0"), 400, json!({}));
    let error = failure(
        &world.run("firewalls setup variables list --folder Texas"),
        1,
    );
    assert!(error.contains("HTTP 400"), "{error}");
    assert!(!error.contains("object"), "{error}");
    world.done();
}

#[test]
fn an_ordinary_value_is_shown_whatever_it_looks_like() {
    let world = done(World::new(2));
    let value = "q8Zr-2vXw9_Kt4LmN7pB";
    let mut odd = there();
    (odd["name"], odd["value"]) = ("$api_token".into(), value.into());
    for output in ["json", "table"] {
        world.expect(
            texas(PATH, "100", "0"),
            page(0, std::slice::from_ref(&odd), 1),
        );
        let list = format!("firewalls setup variables list --folder Texas --output {output}");
        let run = world.run(&list);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(run.stdout_text().contains(value), "{}", run.stdout_text());
    }
    world.done();
}

#[test]
fn a_new_variable_needs_a_type_of_the_vendor_a_value_and_a_container() {
    let world = done(World::new(0));
    let create = "firewalls setup variables create --name $x";
    for (words, part) in [
        ("--type made-up --value 1 --folder Texas", "`--type"),
        ("--type port --folder Texas", "--value"),
        ("--value 1 --folder Texas", "--type"),
        ("--type port --value 1", "--folder"),
    ] {
        let run = world.run(&format!("{create} {words}"));
        let error = run.stderr_text();
        assert_ne!(run.code(), Some(0), "{words}: {error}");
        assert!(error.contains(part), "{words}: {error}");
    }
    let help = world.run("firewalls setup variables create --help");
    let help = help.stdout_text();
    for part in ["percent", "qos-profile", "timer", "single quotes", "'$dns'"] {
        assert!(help.contains(part), "{part}: {help}");
    }
    world.done();
}
