//! `objects applications` and `objects application-filters`: the SDK and the vendor's specification name some fields
//! in different ways, and `scm` sends only the others.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const APPLICATIONS: &str = "applications";
const FILTERS: &str = "application-filters";
const BOTH: [&str; 2] = [APPLICATIONS, FILTERS];

fn path(resource: &str) -> String {
    format!("/config/objects/v1/{resource}")
}

fn one(resource: &str) -> Expect {
    Expect::get(format!("{}/{}", path(resource), id(1)))
}

fn put(resource: &str, item: &Value) -> Expect {
    Expect::put(format!("{}/{}", path(resource), id(1))).json(sent(item))
}

/// With every field that both name in the same way.
fn item(resource: &str) -> Value {
    if resource == APPLICATIONS {
        return json!({
            "id": id(1), "name": "payroll", "folder": "Texas", "category": "business-systems",
            "subcategory": "erp-crm", "technology": "client-server", "risk": 2, "description": "Ours",
            "prone_to_misuse": false, "used_by_malware": false,
        });
    }
    json!({
        "id": id(1), "name": "payroll", "folder": "Texas", "category": ["business-systems", "media"],
        "technology": ["browser-based"], "risk": [4, 5], "exclude": ["web-browsing"],
        "saas_certifications": ["soc1"], "saas_risk": ["data-breaches"], "evasive": true,
        "excessive_bandwidth_use": true, "has_known_vulnerabilities": true, "is_saas": true, "new_appid": true,
        "pervasive": true, "prone_to_misuse": true, "transfers_files": true, "tunnels_other_apps": true,
        "used_by_malware": true,
    })
}

/// The flags that make [`item`], without what only a file can say.
fn flags(resource: &str) -> &'static str {
    if resource == APPLICATIONS {
        "--category business-systems --subcategory erp-crm --technology client-server --risk 2 --description Ours \
         --prone-to-misuse false --used-by-malware false"
    } else {
        "--category business-systems --category media --technology browser-based --exclude web-browsing \
         --saas-certification soc1 --saas-risk data-breaches --evasive true --excessive-bandwidth-use true \
         --has-known-vulnerabilities true --is-saas true --new-appid true --pervasive true --prone-to-misuse true \
         --transfers-files true --tunnels-other-apps true --used-by-malware true"
    }
}

/// Fields that only one of the two names, or that both name in different ways.
fn disputed(resource: &str) -> Vec<(&'static str, Value)> {
    if resource == APPLICATIONS {
        return vec![
            ("ports", json!(["tcp/8443"])),
            ("default", json!({"port": ["tcp/8443"]})),
            ("evasive", json!(false)),
            ("evasive_behavior", json!(true)),
            ("excessive_bandwidth_use", json!(true)),
            ("consume_big_bandwidth", json!(true)),
            ("transfers_files", json!(true)),
            ("able_to_transfer_file", json!(true)),
            ("has_known_vulnerabilities", json!(true)),
            ("has_known_vulnerability", json!(true)),
            ("tunnels_other_apps", json!(true)),
            ("tunnel_other_application", json!(true)),
            ("pervasive", json!(true)),
            ("pervasive_use", json!(true)),
            ("no_certifications", json!(true)),
            ("tag", json!(["web"])),
            ("timeout", json!(60)),
            ("parent_app", json!("ssl")),
            ("signature", json!([{"name": "one"}])),
            // Neither knows it.
            ("descripton", json!("Ours")),
        ];
    }
    vec![
        ("sub_category", json!(["erp-crm"])),
        ("subcategory", json!(["erp-crm"])),
        ("tag", json!(["web"])),
        ("tagging", json!({"tag": ["web"]})),
        ("evasiv", json!(true)),
    ]
}

/// What `--technology peer-to-peer` makes of it.
fn changed_technology(resource: &str) -> Value {
    match resource {
        APPLICATIONS => json!("peer-to-peer"),
        _ => json!(["peer-to-peer"]),
    }
}

/// The rows of a report of `import`.
fn report(run: &Run) -> Value {
    serde_json::from_slice(run.stdout()).unwrap_or_default()
}

#[test]
fn both_domains_have_every_everyday_command_for_them() {
    let world = done(World::new(2 * 2 * 10));
    for (domain, resource) in DOMAINS
        .iter()
        .flat_map(|domain| BOTH.map(|one| (domain, one)))
    {
        let run = |words: &str, stdin: &str| {
            let words = format!("{domain} objects {resource} {words} --output json");
            world.run_with(&words, stdin)
        };
        let path = path(resource);
        let there = item(resource);
        let all = || page(0, std::slice::from_ref(&there), 1);
        world.expect(texas(&path, "100", "0"), all());
        assert_eq!(
            data(&run("list --folder Texas", "")),
            json!([there]),
            "{domain}"
        );

        world.expect(one(resource), there.clone());
        assert_eq!(data(&run(&format!("get {}", id(1)), "")), there, "{domain}");

        let mut new = there.clone();
        if resource == FILTERS {
            new.as_object_mut().map(|fields| fields.remove("risk"));
        }
        world.expect(Expect::post(&path).json(sent(&new)), new.clone());
        let create = format!("create --name payroll --folder Texas {}", flags(resource));
        let created = run(&create, "");
        assert_eq!(data(&created), new, "{domain}");
        assert!(created.stderr_text().ends_with(NOT_LIVE), "{domain}");

        world.expect(Expect::post(&path).json(sent(&there)), there.clone());
        let created = run("create --file -", &sent(&there).to_string());
        assert_eq!(data(&created), there, "{domain}");

        // The whole item goes back.
        let mut changed = there.clone();
        changed["technology"] = changed_technology(resource);
        world.expect(named(&path, "payroll"), all());
        world.expect(one(resource), there.clone());
        world.expect(put(resource, &changed), changed.clone());
        let updated = run(
            "update payroll --technology peer-to-peer --folder Texas",
            "",
        );
        assert_eq!(data(&updated), changed, "{domain}");

        world.expect(one(resource), there.clone());
        world.expect(put(resource, &changed), changed.clone());
        let replaced = run(&format!("replace {} --file -", id(1)), &changed.to_string());
        assert_eq!(data(&replaced), changed, "{domain}");

        world.expect(texas(&path, "200", "0"), all());
        let file = data(&run("export --folder Texas", ""));
        world.expect(texas(&path, "200", "0"), all());
        let same = run("import --file -", &file.to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged", "{domain}");

        world.expect(one(resource), there.clone());
        world.expect_empty(Expect::delete(format!("{path}/{}", id(1))));
        let deleted = run(&format!("delete {} --force", id(1)), "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    }
    world.done();
}

/// The service could ignore a wrong name without an error.
#[test]
fn a_file_with_a_field_that_is_not_agreed_on_is_an_error() {
    let world = done(World::new(2 * 2));
    for resource in BOTH {
        let objects = format!("firewalls objects {resource}");
        for (field, value) in disputed(resource) {
            let mut file = sent(&item(resource));
            file[field] = value;
            let run = world.run_with(&format!("{objects} create --file -"), &file.to_string());
            let error = failure(&run, 1);
            assert!(
                error.contains(&format!("scm does not send `{field}`")),
                "{error}"
            );
        }
        let (field, value) = disputed(resource).swap_remove(0);
        let mut file = sent(&item(resource));
        file[field] = value;
        let expected = format!("scm does not send `{field}`");

        world.expect(one(resource), item(resource));
        let run = world.run_with(
            &format!("{objects} replace {} --file -", id(1)),
            &file.to_string(),
        );
        assert!(failure(&run, 1).contains(&expected), "{resource}");

        // A new one and one that is there.
        let mut other = file.clone();
        other["name"] = "other".into();
        world.expect(
            texas(&path(resource), "200", "0"),
            page(0, &[item(resource)], 1),
        );
        let run = world.run_with(
            &format!("{objects} import --file - --output json"),
            &json!([file, other]).to_string(),
        );
        assert_eq!(run.code(), Some(1), "{resource}");
        for row in 0..2 {
            let row = &report(&run)[row];
            assert!(row.to_string().contains(&expected), "{resource}: {row}");
        }
    }
    world.done();
}

/// Nobody knows whether the service would take the field back under the name that it has in the answer.
#[test]
fn an_item_with_such_a_field_is_shown_and_not_changed() {
    let world = done(World::new(2 * 7));
    for resource in BOTH {
        let objects = format!("sase objects {resource}");
        let (field, value) = disputed(resource).swap_remove(0);
        let mut there = item(resource);
        there[field] = value;
        let all = || page(0, std::slice::from_ref(&there), 1);
        let expected = format!("has `{field}`");

        world.expect(one(resource), there.clone());
        let shown = world.run(&format!("{objects} get {} --output json", id(1)));
        assert_eq!(data(&shown), there, "{resource}");

        world.expect(one(resource), there.clone());
        let update = format!(
            "{objects} update {} --technology peer-to-peer --dry-run",
            id(1)
        );
        let error = failure(&world.run(&update), 1);
        assert!(error.contains(&expected), "{resource}: {error}");

        // Without the field in the file, the item would lose it, and scm could not make it again.
        world.expect(one(resource), there.clone());
        let replace = format!("{objects} replace {} --file -", id(1));
        let error = failure(
            &world.run_with(&replace, &sent(&item(resource)).to_string()),
            1,
        );
        assert!(error.contains(&expected), "{resource}: {error}");

        world.expect(texas(&path(resource), "200", "0"), all());
        let export = data(&world.run(&format!("{objects} export --folder Texas --output json")));
        assert_eq!(export[0][field], there[field], "{resource}");
        let import = format!("{objects} import --file - --output json");
        world.expect(texas(&path(resource), "200", "0"), all());
        let same = world.run_with(&import, &export.to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged", "{resource}");

        let mut other = export.clone();
        other[0]["technology"] = changed_technology(resource);
        world.expect(texas(&path(resource), "200", "0"), all());
        let run = world.run_with(&import, &other.to_string());
        assert_eq!(run.code(), Some(1), "{resource}");
        assert!(
            report(&run).to_string().contains(&expected),
            "{resource}: {}",
            report(&run)
        );

        world.expect(one(resource), there.clone());
        let delete = world.run(&format!("{objects} delete {} --dry-run", id(1)));
        let said = delete.stderr_text();
        assert!(
            said.contains("which scm cannot make again"),
            "{resource}: {said}"
        );
        assert!(said.contains(field), "{resource}: {said}");
    }
    world.done();
}

/// The service says with a null that it has nothing there.
#[test]
fn a_null_in_such_a_field_is_no_obstacle_and_is_not_sent() {
    let world = done(World::new(2));
    for resource in BOTH {
        let (field, _) = disputed(resource).swap_remove(0);
        let mut there = item(resource);
        there[field] = Value::Null;
        let mut changed = item(resource);
        changed["prone_to_misuse"] = json!(true);
        if resource == FILTERS {
            there["prone_to_misuse"] = Value::Null;
        }
        world.expect(one(resource), there);
        world.expect(put(resource, &changed), changed.clone());
        let update = format!("firewalls objects {resource} update {}", id(1));
        let run = world.run(&format!("{update} --prone-to-misuse true --output json"));
        assert_eq!(data(&run), changed, "{resource}");
    }
    world.done();
}

#[test]
fn a_null_in_such_a_field_of_a_file_is_no_change() {
    let world = done(World::new(2 * 4));
    for resource in BOTH {
        let objects = format!("firewalls objects {resource}");
        let import = |there: &Value, file: &Value| {
            let all = page(0, std::slice::from_ref(there), 1);
            world.expect(texas(&path(resource), "200", "0"), all);
            let import = format!("{objects} import --file - --output json");
            world.run_with(&import, &file.to_string())
        };
        let there = item(resource);
        let mut file = there.clone();
        for (field, _) in disputed(resource) {
            file[field] = Value::Null;
        }
        assert_eq!(
            data(&import(&there, &file))[0]["result"],
            "unchanged",
            "{resource}"
        );

        // Also beside another such field that the item has.
        let (field, value) = disputed(resource).swap_remove(0);
        let mut more = there.clone();
        more[field] = value.clone();
        let mut same = file.clone();
        same[field] = value;
        assert_eq!(
            data(&import(&more, &same))[0]["result"],
            "unchanged",
            "{resource}"
        );

        // A null for what the item has would take it out.
        let run = import(&more, &file);
        assert_eq!(run.code(), Some(1), "{resource}");
        let expected = format!("has `{field}`");
        assert!(
            report(&run).to_string().contains(&expected),
            "{resource}: {}",
            report(&run)
        );

        let new = sent(&there);
        world.expect(Expect::post(path(resource)).json(new.clone()), there);
        let create = format!("{objects} create --file - --output json");
        let run = world.run_with(&create, &sent(&file).to_string());
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    }
    world.done();
}

/// The vendor's specification: "only True is a valid value".
#[test]
fn a_switch_of_a_filter_is_on_or_not_there() {
    let world = done(World::new(4));
    let filters = "firewalls objects application-filters";
    let create = format!("{filters} create --name payroll --folder Texas --evasive false");
    let error = failure(&world.run(&create), 1);
    assert!(error.contains("`evasive` can only be true"), "{error}");
    assert!(error.contains("`replace`"), "{error}");

    world.expect(one(FILTERS), item(FILTERS));
    let update = format!("{filters} update {}", id(1));
    let error = failure(&world.run(&format!("{update} --is-saas false")), 1);
    assert!(error.contains("`is_saas` can only be true"), "{error}");

    // What the service itself has can stay.
    let mut there = item(FILTERS);
    there["evasive"] = json!(false);
    let mut changed = there.clone();
    changed["category"] = json!(["media"]);
    world.expect(one(FILTERS), there.clone());
    world.expect(put(FILTERS, &changed), changed.clone());
    let run = world.run(&format!("{update} --category media --output json"));
    assert_eq!(data(&run), changed);
    world.expect(
        texas(&path(FILTERS), "200", "0"),
        page(0, std::slice::from_ref(&there), 1),
    );
    let import = format!("{filters} import --file - --output json");
    let same = world.run_with(&import, &there.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");

    let mut without = there.clone();
    without
        .as_object_mut()
        .map(|fields| fields.remove("evasive"));
    world.expect(one(FILTERS), there);
    world.expect(put(FILTERS, &without), without.clone());
    let replace = format!("{filters} replace {} --file - --output json", id(1));
    assert_eq!(
        data(&world.run_with(&replace, &without.to_string())),
        without
    );
    world.done();
}

/// They have no ID, and their risk can be a text.
#[test]
fn what_the_vendor_made_is_shown_and_neither_exported_nor_changed() {
    let world = done(World::new(2 * 4));
    for resource in BOTH {
        let objects = format!("firewalls objects {resource}");
        let mut vendor = sent(&item(resource));
        (vendor["name"], vendor["snippet"], vendor["folder"]) =
            ("adobe".into(), "predefined-snippet".into(), "All".into());
        let mut shown = vendor.clone();
        if resource == APPLICATIONS {
            (vendor["risk"], shown["risk"]) = ("4".into(), 4.into());
            for vendor in [&mut vendor, &mut shown] {
                (vendor["ports"], vendor["is_soc1"]) = (json!(["tcp/80"]), json!(true));
            }
        }
        let both = || page(0, &[vendor.clone(), item(resource)], 2);
        world.expect(texas(&path(resource), "100", "0"), both());
        let list = world.run(&format!("{objects} list --folder Texas --output json"));
        assert_eq!(data(&list), json!([shown, item(resource)]), "{resource}");

        world.expect(texas(&path(resource), "200", "0"), both());
        let export = world.run(&format!("{objects} export --folder Texas --output json"));
        assert_eq!(data(&export), json!([item(resource)]), "{resource}");
        let said = export.stderr_text();
        assert!(
            said.contains("left out 1 application"),
            "{resource}: {said}"
        );

        // `get` finds a name only where the item lives, and `list` also what the folder inherits.
        world.expect(named(&path(resource), "adobe"), vendor.clone());
        let list = world.run(&format!(
            "{objects} list --name adobe --folder Texas --output json"
        ));
        assert_eq!(data(&list), json!([shown]), "{resource}");

        world.expect(named(&path(resource), "adobe"), vendor.clone());
        let run = world.run(&format!(
            "{objects} update adobe --technology peer-to-peer --folder Texas"
        ));
        let error = failure(&run, 1);
        assert!(
            error.contains("scm takes it for one that the service made itself"),
            "{error}"
        );
    }
    world.done();
}

/// A real tenant had 5630 applications.
#[test]
fn a_long_list_is_read_only_as_far_as_needed() {
    let world = done(World::new(4));
    let list = "firewalls objects applications list --folder Texas --output json";
    let many = |from: usize, count: usize| {
        let one = |number| {
            let mut one = sent(&item(APPLICATIONS));
            one["name"] = format!("app-{number}").into();
            one
        };
        let items: Vec<Value> = (from..from + count).map(one).collect();
        page(from, &items, 450)
    };
    let path = path(APPLICATIONS);
    world.expect(texas(&path, "100", "0"), many(0, 100));
    let first = world.run(list);
    assert_eq!(data(&first).as_array().map(Vec::len), Some(100));
    assert!(first.stderr_text().contains("there may be more"));

    for (offset, count) in [(0, 200), (200, 200), (400, 50)] {
        world.expect(
            texas(&path, "200", &offset.to_string()),
            many(offset, count),
        );
    }
    let all = world.run(&format!("{list} --all"));
    assert_eq!(data(&all).as_array().map(Vec::len), Some(450));

    world.expect(named(&path, "app-7"), many(7, 1)["data"][0].clone());
    assert_eq!(
        data(&world.run(&format!("{list} --name app-7")))[0]["name"],
        "app-7"
    );

    world.expect_status(named(&path, "app-x"), 404, json!({}));
    assert_eq!(data(&world.run(&format!("{list} --name app-x"))), json!([]));
    world.done();
}

/// The SDK needs no ID here, but `category` and `risk` of an application, and the types that it knows.
#[test]
fn a_list_that_the_sdk_cannot_read_names_known_causes() {
    let world = done(World::new(2 * 2));
    for (resource, field, cause) in [
        (APPLICATIONS, "risk", "without a `category` or a `risk`"),
        (FILTERS, "risk", "a setting of another type"),
    ] {
        let mut there = item(resource);
        there[field] = json!(["high"]);
        let objects = format!("firewalls objects {resource}");
        world.expect(
            texas(&path(resource), "100", "0"),
            page(0, std::slice::from_ref(&there), 1),
        );
        world.expect(one(resource), there.clone());
        for words in ["list --folder Texas".to_owned(), format!("get {}", id(1))] {
            let error = failure(&world.run(&format!("{objects} {words}")), 1);
            assert!(error.contains(cause), "{words}: {error}");
        }
    }
    world.done();
}

#[test]
fn a_new_application_needs_what_the_sdk_does_and_no_device_has_any() {
    let world = done(World::new(0));
    let create = "firewalls objects applications create --name payroll --folder Texas";
    let error = failure(&world.run(create), 2);
    for flag in ["--category", "--subcategory", "--technology", "--risk"] {
        assert!(error.contains(flag), "{flag}: {error}");
    }
    for resource in BOTH {
        let run = world.run(&format!("firewalls objects {resource} list --device one"));
        assert!(
            failure(&run, 2).contains("unexpected argument"),
            "{resource}"
        );
    }
    for flag in ["--port tcp/1", "--tag web", "--evasive true"] {
        let run = world.run(&format!(
            "firewalls objects applications update {} {flag}",
            id(1)
        ));
        assert!(failure(&run, 2).contains("unexpected argument"), "{flag}");
    }
    for flag in [
        "--sub-category a",
        "--subcategory a",
        "--tag web",
        "--risk 1",
    ] {
        let run = world.run(&format!(
            "firewalls objects application-filters update {} {flag}",
            id(1)
        ));
        assert!(failure(&run, 2).contains("unexpected argument"), "{flag}");
    }
    let run = world.run(&format!(
        "firewalls objects application-filters update {} --category a,b",
        id(1)
    ));
    assert!(failure(&run, 2).contains("`--category` takes one"));
    world.done();
}

#[test]
fn help_says_what_is_held_back_and_how_to_read_a_long_list() {
    let world = done(World::new(0));
    let help = |words: &str| {
        let run = world.run(&format!("firewalls objects {words} --help"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        run.stdout_text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    for (resource, field) in [(APPLICATIONS, "`signature`"), (FILTERS, "`subcategory`")] {
        for words in [resource.to_owned(), format!("{resource} list")] {
            let help = help(&words);
            for part in [
                "every command here worked with one real tenant",
                "--search",
                "--all",
                "`export` leaves out",
            ] {
                assert!(help.contains(part), "{words}, {part}: {help}");
            }
        }
        for verb in ["create", "update", "replace", "import"] {
            let help = help(&format!("{resource} {verb}"));
            for part in ["in the same way", field] {
                assert!(help.contains(part), "{resource} {verb}, {part}: {help}");
            }
        }
    }
    assert!(help("applications list").contains("more than 5000"));
    world.done();
}
