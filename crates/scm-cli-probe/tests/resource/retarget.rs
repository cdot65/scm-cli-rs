//! `import --retarget`: items go into the container given, whatever the file says.

use super::*;

const IMPORT: &str = "firewalls objects addresses import --output json --file -";
const TO_OHIO: [&str; 3] = ["--folder", "Ohio", "--retarget"];

/// The whole list of the addresses in Ohio, which is all that such an import may read of a container.
fn expect_ohio(world: &World, items: &[Value]) {
    let request = Expect::get("/addresses")
        .query("folder", "Ohio")
        .query("offset", "0")
        .query("limit", "3");
    world.expect(request, 200, page(items.to_vec(), items.len()));
}

fn in_ohio(number: u32, name: &str) -> Value {
    let mut item = address(number, name);
    item["folder"] = "Ohio".into();
    item
}

/// What is sent for an item with nothing but an `fqdn`, with `more`.
fn sent(name: &str, more: Value) -> Value {
    let mut body = json!({
        "name": name, "folder": "Ohio", "fqdn": "a.example", "ip_netmask": null, "tag": null, "owner": null,
    });
    for (key, value) in more.as_object().into_iter().flatten() {
        body[key] = value.clone();
    }
    body
}

fn failed(run: &Run) -> Value {
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    serde_json::from_slice(run.stdout()).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn it_needs_exactly_one_container() {
    let world = World::new(0);
    let item = "{name: a, fqdn: a.example}";
    for (more, expected) in [
        (&["--retarget"][..], "is required"),
        (
            &["--retarget", "--folder", "Ohio", "--snippet", "web"],
            "cannot be used with",
        ),
    ] {
        let error = failure(&world.run_with(&args(IMPORT, more), item), 2);
        assert!(error.contains(expected), "{error}");
        assert!(error.contains("--folder"), "{error}");
    }
    // Only `import` has it, and only where items live in a container.
    for words in [
        "iam scopes import --file - --retarget",
        "firewalls objects addresses create --file - --folder Ohio --retarget",
    ] {
        let error = failure(&world.run_with(&args(words, &[]), item), 2);
        assert!(error.contains("unexpected argument"), "{words}: {error}");
    }
    world.done();
}

#[test]
fn without_it_the_error_for_another_container_names_it() {
    let world = World::new(0);
    for item in [
        "{name: a, fqdn: a.example, folder: Texas}",
        "{name: a, fqdn: a.example, folder: Texas, snippet: web}",
        "{name: a, fqdn: a.example, folder: Texas, device: fw-1}",
    ] {
        let run = world.run_with(&args(IMPORT, &["--folder", "Ohio"]), item);
        let error = failure(&run, 1);
        for part in ["names another container", "`--retarget`"] {
            assert!(error.contains(part), "{item}: {error}");
        }
    }
    // `create` does not have the flag, and nor does an item without any container need it.
    for (words, item) in [
        (
            "firewalls objects addresses create --folder Ohio --file -",
            "{name: a, fqdn: a.example, folder: Texas}",
        ),
        (IMPORT, "{name: a, fqdn: a.example, folder: ''}"),
        (IMPORT, "{name: a, fqdn: a.example}"),
    ] {
        let error = failure(&world.run_with(&args(words, &[]), item), 1);
        assert!(!error.contains("--retarget"), "{words}: {error}");
    }
    world.done();
}

/// Items of several containers, and one that is in the target already.
#[test]
fn every_item_goes_into_the_container_given_and_the_report_says_from_where() {
    // `there` has the ID and the revision of the item in Texas, which stays as it is.
    let file = format!(
        "- {{name: a, id: {}, revision: 1, folder: Texas, fqdn: a.example}}\n\
         - {{name: there, id: {}, revision: 2, folder: Texas, fqdn: a.example}}\n\
         - {{name: same, id: {}, revision: 3, folder: Utah, ip_netmask: 192.0.2.1/32}}\n\
         - {{name: b, folder: Utah, snippet: web, fqdn: a.example}}\n\
         - {{name: c, device: fw-1, fqdn: a.example}}\n\
         - {{name: d, fqdn: a.example}}\n",
        uuid(1),
        uuid(2),
        uuid(3),
    );
    let there = || [in_ohio(12, "there"), in_ohio(13, "same")];
    let origins = [
        ("a", json!("folder Texas")),
        ("there", json!("folder Texas")),
        ("same", json!("folder Utah")),
        ("b", json!("snippet web")),
        ("c", json!("device fw-1")),
        ("d", Value::Null),
    ];
    let report = |results: [&str; 6]| {
        let rows = origins.iter().zip(results).map(|((item, from), result)| {
            json!({
                "item": item, "from": from, "to": "folder Ohio", "result": result, "detail": null,
            })
        });
        Value::from(rows.collect::<Vec<_>>())
    };
    let get = || Expect::get(format!("/addresses/{}", uuid(12)));

    let world = World::new(3);
    let dry_run = [&args(IMPORT, &TO_OHIO)[..], &["--dry-run"]].concat();
    expect_ohio(&world, &there());
    world.expect(get(), 200, in_ohio(12, "there"));
    let run = world.run_with(&dry_run, &file);
    let (create, update) = ("would create", "would update");
    let expected = report([create, update, "unchanged", create, create, create]);
    assert_eq!(data(&run), expected);

    // As text.
    expect_ohio(&world, &there());
    world.expect(get(), 200, in_ohio(12, "there"));
    let mut table = dry_run;
    let at = table.iter().position(|word| *word == "json").unwrap();
    table[at] = "table";
    let run = world.run_with(&table, &file);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let text = run.stdout_text();
    for part in ["From", "To", "folder Texas", "snippet web", "folder Ohio"] {
        assert!(text.contains(part), "{part}: {text}");
    }

    expect_ohio(&world, &there());
    let post = |body: Value| Expect::post("/addresses").json(body);
    world.expect(post(sent("a", json!({}))), 201, in_ohio(21, "a"));
    world.expect(get(), 200, in_ohio(12, "there"));
    let put = Expect::put(format!("/addresses/{}", uuid(12)));
    let body = sent("there", json!({"revision": 12}));
    world.expect(put.json(body), 200, in_ohio(12, "there"));
    for (number, name) in [(22, "b"), (23, "c"), (24, "d")] {
        world.expect(post(sent(name, json!({}))), 201, in_ohio(number, name));
    }
    let run = world.run_with(&args(IMPORT, &TO_OHIO), &file);
    let (create, update) = ("created", "updated");
    let expected = report([create, update, "unchanged", create, create, create]);
    assert_eq!(data(&run), expected);
    world.done();
}

/// Neither the folder nor the other snippet stays in the item.
#[test]
fn an_item_can_go_into_a_snippet() {
    let world = World::new(1);
    let request = Expect::get("/addresses")
        .query("snippet", "web")
        .query("offset", "0")
        .query("limit", "3");
    world.expect(request, 200, page([], 0));
    let body = sent("a", json!({"folder": null, "snippet": "web"}));
    let mut created = in_ohio(1, "a");
    (created["folder"], created["snippet"]) = (Value::Null, "web".into());
    world.expect(Expect::post("/addresses").json(body), 201, created);
    let run = world.run_with(
        &args(IMPORT, &["--snippet", "web", "--retarget"]),
        "{name: a, folder: Texas, snippet: db, fqdn: a.example}",
    );
    let report = data(&run);
    assert_eq!(report[0]["from"], "snippet db");
    assert_eq!(report[0]["to"], "snippet web");
    world.done();
}

/// Where an item comes from is only of interest if it can be another place.
#[test]
fn without_it_the_report_says_nothing_of_containers() {
    let world = World::new(1);
    expect_ohio(&world, &[]);
    let words = args(IMPORT, &["--folder", "Ohio", "--dry-run"]);
    let run = world.run_with(&words, "{name: a, fqdn: a.example}");
    let expected = json!([{"item": "a", "result": "would create", "detail": null}]);
    assert_eq!(data(&run), expected);
    world.done();
}

/// In the target they would be one item. Nothing is sent, not even to sign in.
#[test]
fn two_items_of_one_name_from_different_folders_are_refused_before_any_change() {
    let world = World::new(0);
    let file = format!(
        "- {{name: other, folder: Texas, fqdn: a.example}}\n\
         - {{name: web, id: {}, folder: Texas, fqdn: a.example}}\n\
         - {{name: web, id: {}, folder: Utah, fqdn: b.example}}\n",
        uuid(1),
        uuid(2),
    );
    for dry_run in [&[][..], &["--dry-run"]] {
        let words = [&args(IMPORT, &TO_OHIO)[..], dry_run].concat();
        let error = failure(&world.run_with(&words, &file), 1);
        for part in [
            "nothing was imported",
            "item 3: another item in the file has the same name",
            "both would be the same item",
        ] {
            assert!(error.contains(part), "{error}");
        }
    }
    world.done();
}

/// One that the target only inherits stays as it is, also if the file has its ID.
#[test]
fn an_item_that_the_target_inherits_is_not_changed() {
    let world = World::new(1);
    let mut inherited = address(1, "web");
    inherited["folder"] = "All".into();
    expect_ohio(&world, &[inherited]);
    let post = Expect::post("/addresses").json(sent("web", json!({})));
    world.expect(post, 201, in_ohio(2, "web"));
    let file = format!(
        "{{name: web, id: {}, folder: All, fqdn: a.example}}",
        uuid(1)
    );
    let run = world.run_with(&args(IMPORT, &TO_OHIO), &file);
    assert_eq!(data(&run)[0]["result"], "created");
    world.done();
}

/// The ID in the file is of no use there, even if it is that of one of them.
#[test]
fn a_name_that_two_items_of_the_target_have_fails() {
    let world = World::new(1);
    expect_ohio(&world, &[in_ohio(1, "web"), in_ohio(2, "web")]);
    let file = format!(
        "{{name: web, id: {}, folder: Ohio, fqdn: b.example}}",
        uuid(1)
    );
    let report = failed(&world.run_with(&args(IMPORT, &TO_OHIO), &file));
    assert_eq!(report[0]["result"], "failed");
    let detail = report[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains("several items there have this name"),
        "{detail}"
    );
    assert!(detail.contains("`--retarget`"), "{detail}");
    world.done();
}

/// The version in a file that does not name another container still says whether somebody changed the item since.
#[test]
fn a_version_counts_only_if_it_is_that_of_the_item_in_the_target() {
    let world = World::new(2);
    for file in [
        "{name: web, revision: 11, folder: Ohio, fqdn: b.example}",
        "{name: web, revision: 11, fqdn: b.example}",
    ] {
        expect_ohio(&world, &[in_ohio(12, "web")]);
        let get = Expect::get(format!("/addresses/{}", uuid(12)));
        world.expect(get, 200, in_ohio(12, "web"));
        let report = failed(&world.run_with(&args(IMPORT, &TO_OHIO), file));
        let detail = report[0]["detail"].as_str().unwrap();
        assert!(detail.contains("somebody else changed it"), "{detail}");
    }
    world.done();
}
