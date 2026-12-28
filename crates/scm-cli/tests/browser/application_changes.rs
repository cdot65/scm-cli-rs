use super::*;

const OF_TYPE: &str = "/seb-api/v1/applications/type";

fn application(kind: &str, more: Value) -> Value {
    let mut item = json!({
        "id": id("AP", 1), "name": "manifest", "type": kind, "category": null, "classification": "Unclassified",
        "tags": [{"id": id("TG", 1), "name": "cargo"}], "metadata": {"createdTime": "2026-01-01T00:00:00Z"},
    });
    for (field, value) in more.as_object().into_iter().flatten() {
        item[field.as_str()] = value.clone();
    }
    item
}

fn custom(urls: &[&str]) -> Value {
    application("custom", json!({"urls": urls}))
}

fn read(world: &World, item: Value) {
    world.expect(one(&format!("/applications/{}", id("AP", 1))), 200, item);
}

fn patch(kind: &str) -> Expect {
    Expect::patch(format!("{OF_TYPE}/{kind}/{}", id("AP", 1)))
}

fn file(world: &World, item: &Value) -> String {
    let file = world.sandbox.home().join("applications.json");
    assert!(fs::write(&file, item.to_string()).is_ok());
    file.display().to_string()
}

/// The service writes a URL in a form of its own, which is no fault. Another URL is one.
#[test]
fn a_new_application_is_read_again() {
    for (now, code) in [("*://cargo.example/*", 0), ("*://quay.example/*", 1)] {
        let world = World::new(1);
        let body =
            json!({"name": "manifest", "type": "custom", "urls": [{"url": "cargo.example"}]});
        let post = Expect::post(format!("{OF_TYPE}/custom")).json(body);
        world.expect(post, 201, json!({"id": id("AP", 1)}));
        read(&world, custom(&[now]));
        let run = world.run(
            "applications create --name manifest --type custom --url cargo.example",
            &[],
        );
        let error = run.stderr_text();
        assert_eq!(run.code(), Some(code), "{error}");
        assert_eq!(
            error.contains("`urls` is not what was asked for"),
            code == 1,
            "{error}"
        );
        world.done();
    }
}

#[test]
fn a_new_application_has_what_its_type_needs_and_no_more() {
    let world = World::new(0);
    let run = |words: &str| {
        let words = format!("applications create --name manifest {words}");
        failure(&world.run(&words, &[]), 1)
    };
    for (words, field) in [
        ("--type custom", "`urls` is required"),
        (
            "--type private --url a.example --primary-url a.example",
            "`routeToPrisma` is required",
        ),
        (
            "--type non-web --address a.example --port 22",
            "`protocol` is required",
        ),
        ("--type custom --url a.example --port 22", "has no `port`"),
        (
            "--type non-web --address a --port 22 --protocol ssh --url a.example",
            "has no `urls`",
        ),
    ] {
        let error = run(words);
        assert!(error.contains(field), "{words}: {error}");
    }
    let catalog = world.run("applications create --name manifest --type catalog", &[]);
    assert_eq!(catalog.code(), Some(2));
    world.done();
}

#[test]
fn a_file_can_say_that_a_url_is_strict() {
    let world = World::new(1);
    let urls = json!([{"url": "https://cargo.example/a", "strict_mode": true}, "b.example"]);
    let given = json!({"name": "manifest", "type": "custom", "urls": urls});
    let mut body = given.clone();
    body["urls"][1] = json!({"url": "b.example"});
    let post = Expect::post(format!("{OF_TYPE}/custom")).json(body);
    world.expect(post, 201, json!({"id": id("AP", 1)}));
    read(
        &world,
        custom(&["*://b.example/*", "https://cargo.example/a"]),
    );
    let file = file(&world, &given);
    let run = world.run("applications create --output json --file", &[&file]);
    data(&run);
    world.done();
}

/// A whole list would take `strict_mode` from the others, which the service does not show.
#[test]
fn a_change_of_the_urls_names_only_those_that_come_and_go() {
    let world = World::new(2);
    read(&world, custom(&["*://a.example/*", "*://b.example/*"]));
    let body = json!({"type": "custom", "urls": {"add": [{"url": "c.example"}]}});
    world.expect(patch("custom").json(body), 200, json!({}));
    let three = ["*://a.example/*", "*://b.example/*", "*://c.example/*"];
    read(&world, custom(&three));
    let run = world.run(
        "applications update --add-url c.example --output json",
        &[&id("AP", 1)],
    );
    assert_eq!(data(&run)["urls"], json!(three));

    // One that is there already in another spelling stays.
    read(&world, custom(&three));
    let body = json!({"type": "custom", "urls": {"remove": [{"url": "*://b.example/*"}, {"url": "*://c.example/*"}]}});
    world.expect(patch("custom").json(body), 200, json!({}));
    read(&world, custom(&["*://a.example/*"]));
    data(&world.run(
        "applications update --url a.example --output json",
        &[&id("AP", 1)],
    ));
    world.done();
}

#[test]
fn a_tag_is_added_by_name_and_the_last_one_removed() {
    let world = World::new(2);
    let tags =
        json!([{"id": id("TG", 1), "name": "cargo"}, {"id": id("TG", 2), "name": "ballast"}]);
    let list = whole_page("/applications/tags");
    let list = || {
        list.clone()
            .header("x-prisma-browser-preview", "application-tags")
    };
    let all: Vec<Value> = tags.as_array().cloned().unwrap_or_default();
    read(&world, application("catalog", json!({})));
    world.expect(list(), 200, listed(&all));
    let body = json!({"type": "catalog", "classification": "Sanctioned", "tagIDs": [id("TG", 1), id("TG", 2)]});
    world.expect(patch("catalog").json(body), 200, json!({}));
    read(
        &world,
        application(
            "catalog",
            json!({"classification": "Sanctioned", "tags": tags}),
        ),
    );
    let run = world.run(
        "applications update --classification Sanctioned --add-tag ballast",
        &[&id("AP", 1)],
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

    read(&world, application("catalog", json!({})));
    world.expect(list(), 200, listed(&all));
    let body = json!({"type": "catalog", "tagIDs": []});
    world.expect(patch("catalog").json(body), 200, json!({}));
    let mut without = application("catalog", json!({}));
    if let Some(fields) = without.as_object_mut() {
        fields.remove("tags");
    }
    read(&world, without);
    let run = world.run("applications update --remove-tag cargo", &[&id("AP", 1)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn an_application_of_the_catalog_stays_what_it_is() {
    let world = World::new(4);
    for (words, code, why) in [
        (
            "applications update --description x",
            1,
            "`description` cannot be changed",
        ),
        ("applications delete --force", 1, "cannot be deleted"),
        ("applications delete --dry-run", 1, "cannot be deleted"),
        ("applications export", 1, "nothing was exported"),
    ] {
        read(&world, application("catalog", json!({})));
        let error = failure(&world.run(words, &[&id("AP", 1)]), code);
        assert!(error.contains(why), "{words}: {error}");
    }
    world.done();
}

/// No request is without a type, or it would read the whole catalog.
#[test]
fn an_export_reads_only_the_own_types() {
    let world = World::new(2);
    let types = || {
        let page = |kind: &str| whole_page("/applications").query("type", kind);
        let own = custom(&["*://a.example/*"]);
        let more = json!({"data": [own], "pageInfo": {"hasNextPage": true, "cursor": "c1:x"}});
        world.expect(page("custom"), 200, more);
        world.expect(page("custom").query("cursor", "c1:x"), 200, listed(&[]));
        world.expect(page("private"), 200, listed(&[]));
        let of_address = json!({"id": id("AP", 2), "name": "bridge", "urls": ["ssh://bridge:22"],
            "address": "bridge", "protocol": "ssh", "port": "22"});
        world.expect(
            page("non-web"),
            200,
            listed(&[application("non-web", of_address)]),
        );
        world.expect(page("localdesktopcustom"), 200, listed(&[]));
    };
    types();
    let run = world.run("applications export --output json", &[]);
    let exported = data(&run);
    let names: Vec<&Value> = exported
        .as_array()
        .into_iter()
        .flatten()
        .map(|it| &it["name"])
        .collect();
    assert_eq!(names, ["manifest", "bridge"]);
    assert_eq!(exported[1]["urls"], Value::Null);

    types();
    let mut file_of = exported.clone();
    file_of[1]["port"] = "23".into();
    let file = file(&world, &file_of);
    let bridge = |port: &str| {
        application(
            "non-web",
            json!({"id": id("AP", 2), "name": "bridge", "urls": [format!("ssh://bridge:{port}")],
            "address": "bridge", "protocol": "ssh", "port": port}),
        )
    };
    let path = format!("/applications/{}", id("AP", 2));
    world.expect(one(&path), 200, bridge("22"));
    let request = Expect::patch(format!("{OF_TYPE}/non-web/{}", id("AP", 2)));
    world.expect(
        request.json(json!({"type": "non-web", "port": "23"})),
        200,
        json!({}),
    );
    world.expect(one(&path), 200, bridge("23"));
    let run = world.run("applications import --output json --file", &[&file]);
    let report = data(&run);
    assert_eq!(report[0]["result"], "unchanged");
    assert_eq!(report[1]["result"], "updated");
    world.done();
}

#[test]
fn an_import_takes_no_application_of_the_catalog() {
    let world = World::new(0);
    let file = file(&world, &json!([application("catalog", json!({}))]));
    let error = failure(&world.run("applications import --file", &[&file]), 1);
    assert!(
        error.contains("nothing was imported") && error.contains("`type`"),
        "{error}"
    );
    world.done();
}

const SHOP: &str = "*://shop.cargo.example/*";
const WWW_SHOP: &str = "*://www.shop.cargo.example/*";

/// Changes the URLs of a custom application that has `before`, and returns the exit code and the messages.
fn change_urls(
    words: &str,
    before: &[&str],
    sent: Option<Value>,
    now: &[&str],
) -> (Option<i32>, String) {
    let world = World::new(1);
    read(&world, custom(before));
    if let Some(urls) = sent {
        let body = json!({"type": "custom", "urls": urls});
        world.expect(patch("custom").json(body), 200, json!({}));
        read(&world, custom(now));
    }
    let args: Vec<&str> = words.split('|').collect();
    let application = id("AP", 1);
    let more: Vec<&str> = [&*application].into_iter().chain(args).collect();
    let run = world.run("applications update", &more);
    world.done();
    (run.code(), run.stderr_text().into_owned())
}

/// Only a `www.` that is the whole subdomain goes, so these are two URLs.
#[test]
fn a_url_with_www_in_front_of_a_subdomain_is_another_one() {
    let new = "*://new.example/*";
    let both = [SHOP, WWW_SHOP];
    let add = |url: &str| Some(json!({"add": [{"url": url}]}));
    let remove = |url: &str| Some(json!({"remove": [{"url": url}]}));
    for (words, before, sent, now, code) in [
        (
            "--add-url|*://new.example/*",
            &both[..],
            add(new),
            &[SHOP, WWW_SHOP, new][..],
            0,
        ),
        // Nobody asked for the removal of the second one.
        (
            "--add-url|*://new.example/*",
            &both,
            add(new),
            &[SHOP, new],
            1,
        ),
        (
            "--remove-url|*://www.shop.cargo.example/*",
            &both,
            remove(WWW_SHOP),
            &[SHOP],
            0,
        ),
        // It is still there.
        (
            "--remove-url|*://www.shop.cargo.example/*",
            &both,
            remove(WWW_SHOP),
            &both,
            1,
        ),
        (
            "--add-url|*://www.shop.cargo.example/*",
            &[SHOP],
            add(WWW_SHOP),
            &both,
            0,
        ),
        (
            "--add-url|www.cargo.example",
            &["*://cargo.example/*"],
            None,
            &[],
            0,
        ),
        // Only a strict URL has no `*` there.
        (
            "--add-url|https://a.example/*",
            &["https://a.example/"],
            add("https://a.example/*"),
            &["https://a.example/", "https://a.example/*"],
            0,
        ),
    ] {
        let (was, error) = change_urls(words, before, sent, now);
        assert_eq!(was, Some(code), "{words}: {error}");
    }
}

#[test]
fn a_url_that_the_service_encodes_is_the_same() {
    for (typed, saved) in [
        ("https://cargo.example/a b", "https://cargo.example/a%20b"),
        ("https://cargo.example/é", "https://cargo.example/%C3%A9"),
        (
            "cargo.example/*#/a é?",
            r"*://cargo.example/*#/a%20%C3%A9\?",
        ),
    ] {
        let sent = json!({"add": [{"url": typed}]});
        let words = format!("--add-url|{typed}");
        let other = "*://a.example/*";
        let (code, error) = change_urls(&words, &[other], Some(sent), &[other, saved]);
        assert_eq!(code, Some(0), "{typed}: {error}");
        let (code, error) = change_urls(&format!("--url|{typed}"), &[saved], None, &[]);
        assert_eq!(code, Some(0), "{typed}: {error}");
        assert!(error.contains("no change needed"), "{typed}: {error}");
    }
}

#[test]
fn a_url_is_never_added_and_removed_at_once() {
    let words = "--url|*://www.shop.cargo.example/*";
    let (code, error) = change_urls(words, &[SHOP], None, &[]);
    assert_eq!(code, Some(1), "{error}");
    assert!(error.contains("nothing was changed"), "{error}");
    assert!(!error.contains("shop"), "{error}");
}

/// The vendor says that the bypass goes with the gateway, and takes no null for it.
#[test]
fn a_gateway_takes_its_bypass_along() {
    let rdp = |more: Value| {
        let mut item = application(
            "non-web",
            json!({"address": "bridge", "protocol": "rdp", "port": "3389"}),
        );
        for (field, value) in more.as_object().into_iter().flatten() {
            item[field.as_str()] = value.clone();
        }
        item
    };
    let bypass = "bypassRdsGatewayForLocalAddresses";
    let before = rdp(json!({"rdsGatewayHostname": "quay.example", bypass: true}));
    let import = |more: Value, now: Option<Value>| {
        let world = World::new(1);
        let mut given = json!({"name": "manifest", "type": "non-web", "rdsGatewayHostname": null});
        for (field, value) in more.as_object().into_iter().flatten() {
            given[field.as_str()] = value.clone();
        }
        for kind in ["custom", "private", "non-web", "localdesktopcustom"] {
            let own = (kind == "non-web").then(|| before.clone());
            let page = whole_page("/applications").query("type", kind);
            world.expect(page, 200, listed(own.as_slice()));
        }
        if let Some(now) = now {
            read(&world, before.clone());
            // The service refuses the bypass beside it, whatever it says.
            let body = json!({"type": "non-web", "rdsGatewayHostname": null});
            world.expect(patch("non-web").json(body), 200, json!({}));
            read(&world, rdp(now));
        }
        let file = file(&world, &json!([given]));
        let run = world.run("applications import --file", &[&file]);
        world.done();
        (run.code(), run.stdout_text().into_owned())
    };
    for given in [json!({}), json!({bypass: false})] {
        for now in [json!({}), json!({bypass: false})] {
            let (code, report) = import(given.clone(), Some(now));
            assert_eq!(code, Some(0), "{report}");
        }
        let (code, report) = import(given, Some(json!({bypass: true})));
        assert_eq!(code, Some(1), "{report}");
    }
    let (code, report) = import(json!({bypass: true}), None);
    assert_eq!(code, Some(1), "{report}");
    assert!(report.contains("cannot be true without"), "{report}");
}
