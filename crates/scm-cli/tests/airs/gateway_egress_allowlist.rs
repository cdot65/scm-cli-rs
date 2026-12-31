//! `scm airs gateway egress-allowlist`: the domains that the AI Gateway may call.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure};

const PATH: &str = "/ai_gw/admin/v2/egress-allowlist";

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn path(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

fn entry(number: usize, domain: &str, description: Value) -> Value {
    json!({
        "id": uuid(number), "organisation_id": uuid(900), "domain": domain, "description": description,
        "status": "active", "created_by": uuid(901), "created_at": "2026-12-01T10:00:00Z",
        "last_updated_at": "2026-12-01T10:00:00Z", "object": "egress-allowlist",
    })
}

fn models() -> Value {
    entry(1, "models.example", "Own models".into())
}

/// After a change, with the time of that.
fn changed(domain: &str, description: Value) -> Value {
    let mut entry = entry(1, domain, description);
    entry["last_updated_at"] = "2026-12-02T10:00:00Z".into();
    entry
}

/// Only `apps`: a request to another endpoint would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn page(world: &World, number: usize, items: &[Value], total: Value) {
    let list = Expect::get(PATH)
        .query("current_page", number.to_string())
        .query("page_size", "100")
        .header("x-tsg-id", &*world.tenant.tsg_id);
    let answer = json!({"object": "list", "total": total, "data": items});
    world.expect(list, 200, answer);
}

/// The list and the entry, as every command on one of them reads it.
fn found(world: &World) {
    page(world, 0, &[models()], 1.into());
    world.expect(Expect::get(path(1)), 200, models());
}

/// Runs `scm airs gateway egress-allowlist <words>`.
#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    let args = ["airs", "gateway", "egress-allowlist", "--output", "json"];
    done(world.runner(&[&args, words].concat()).stdin(stdin).run())
}

#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, words, "")
}

fn many(numbers: std::ops::RangeInclusive<usize>) -> Vec<Value> {
    let entries = numbers.map(|number| entry(number, &format!("m{number}.example"), Value::Null));
    entries.collect()
}

#[test]
fn a_list_is_read_from_page_zero_to_its_total() {
    let world = world(1);
    let all = many(1..=130);
    page(&world, 0, &all[..100], 130.into());
    page(&world, 1, &all[100..], 130.into());
    let listed = data(&run(&world, &["list", "--all"]));
    assert_eq!(listed, Value::from(all));
    world.done();
}

/// Then only an empty page is the end, also if the service sends less than it was asked for.
#[test]
fn a_list_without_a_total_is_read_until_a_page_is_empty() {
    let world = world(1);
    let all = many(1..=30);
    page(&world, 0, &all[..20], Value::Null);
    page(&world, 1, &all[20..], Value::Null);
    page(&world, 2, &[], Value::Null);
    let listed = data(&run(&world, &["list", "--all"]));
    assert_eq!(listed, Value::from(all));
    world.done();
}

#[test]
fn a_list_that_is_not_whole_is_an_error() {
    let all = many(1..=40);
    let cases: [&[(&[Value], Value)]; 5] = [
        // It stops before its total.
        &[(&all[..20], 30.into()), (&[], 30.into())],
        // It has more than its total.
        &[(&all[..20], 10.into())],
        // The total got smaller, so an entry may have moved to a page that was read.
        &[(&all[..20], 40.into()), (&all[20..39], 39.into())],
        // The same page again.
        &[(&all[..20], Value::Null), (&all[..20], Value::Null)],
        &[(&all[..1], json!(1.5))],
    ];
    for pages in cases {
        let world = world(1);
        for (number, (items, total)) in pages.iter().enumerate() {
            page(&world, number, items, total.clone());
        }
        failure(&run(&world, &["list", "--all"]), 1);
        world.done();
    }
}

/// The SDK would make an empty list of an answer without one.
#[test]
fn an_answer_without_the_list_is_no_empty_list() {
    let world = world(1);
    let list = Expect::get(PATH)
        .query("current_page", "0")
        .query("page_size", "100");
    world.expect(list, 200, json!({"object": "list", "total": 0}));
    let error = failure(&run(&world, &["list"]), 1);
    assert!(error.contains("does not understand"), "{error}");
    world.done();
}

#[test]
fn an_entry_is_created_and_read_again() {
    let world = world(1);
    let body = json!({"domain": "models.example", "description": "Own models"});
    let receipt = json!({"id": uuid(1), "domain": "models.example", "object": "egress-allowlist"});
    world.expect(Expect::post(PATH).json(body), 200, receipt);
    world.expect(Expect::get(path(1)), 200, models());
    let words = [
        "create",
        "--name",
        "models.example",
        "--description",
        "Own models",
    ];
    let run = run(&world, &words);
    assert_eq!(data(&run), models());
    assert_eq!(
        run.stderr_text(),
        "created the egress allowlist entry models.example\n"
    );
    world.done();
}

/// Nobody says whether the service keeps what a change leaves out, so it gets both.
#[test]
fn a_change_sends_what_it_does_not_name() {
    let cases: [(&[&str], Value, Value); 4] = [
        (
            &["--description", "Models"],
            json!({"domain": "models.example", "description": "Models"}),
            changed("models.example", "Models".into()),
        ),
        (
            &["--name", "llm.example"],
            json!({"domain": "llm.example", "description": "Own models"}),
            changed("llm.example", "Own models".into()),
        ),
        // The vendor's way to remove one is null.
        (
            &["--description", ""],
            json!({"domain": "models.example", "description": null}),
            changed("models.example", Value::Null),
        ),
        (
            &["--name", "llm.example", "--description", "Models"],
            json!({"domain": "llm.example", "description": "Models"}),
            changed("llm.example", "Models".into()),
        ),
    ];
    for (flags, body, after) in cases {
        let world = world(1);
        found(&world);
        // The vendor's documents promise nothing but an object.
        world.expect(Expect::put(path(1)).json(body), 200, json!({}));
        world.expect(Expect::get(path(1)), 200, after.clone());
        let words = [&["update", "models.example"], flags].concat();
        assert_eq!(data(&run(&world, &words)), after);
        world.done();
    }
}

#[test]
fn a_replacement_without_a_description_removes_it() {
    let world = world(1);
    found(&world);
    let body = json!({"domain": "models.example", "description": null});
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = changed("models.example", Value::Null);
    world.expect(Expect::get(path(1)), 200, after.clone());
    let words = ["replace", "models.example", "--file", "-"];
    assert_eq!(
        data(&run_with(&world, &words, "domain: models.example")),
        after
    );
    world.done();
}

#[test]
fn a_change_that_loses_the_description_is_an_error() {
    let world = world(1);
    found(&world);
    world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
    let after = changed("llm.example", Value::Null);
    world.expect(Expect::get(path(1)), 200, after);
    let error = failure(
        &run(
            &world,
            &["update", "models.example", "--name", "llm.example"],
        ),
        1,
    );
    assert!(
        error.contains("`description` is not what it was"),
        "{error}"
    );
    world.done();
}

/// The vendor's documents have the name of a host or an IP address, and a port if it needs one.
#[test]
fn a_host_is_sent_with_the_port_that_was_typed() {
    for name in [
        "models.example",
        "models.example:443",
        "10.0.0.5:8080",
        "10.0.0.5:1",
        "10.0.0.5:65535",
        "203.0.113.7",
    ] {
        let body = json!({"domain": name, "description": "Own models"});
        let world = world(2);
        world.expect(
            Expect::post(PATH).json(body.clone()),
            200,
            json!({"id": uuid(1)}),
        );
        let made = entry(1, name, "Own models".into());
        world.expect(Expect::get(path(1)), 200, made.clone());
        let create = ["create", "--name", name, "--description", "Own models"];
        let created = run(&world, &create);
        assert_eq!(data(&created), made);
        let done = format!("created the egress allowlist entry {name}\n");
        assert_eq!(created.stderr_text(), done);

        found(&world);
        // `models.example` has it already.
        if name != "models.example" {
            world.expect(Expect::put(path(1)).json(body), 200, json!({}));
            let after = changed(name, "Own models".into());
            world.expect(Expect::get(path(1)), 200, after);
        }
        let update = run(&world, &["update", "models.example", "--name", name]);
        assert_eq!(data(&update)["domain"], name);
        assert_eq!(data(&update)["description"], "Own models");
        world.done();

        let world = self::world(0);
        let dry = run(&world, &["create", "--name", name, "--dry-run"]);
        assert_eq!(data(&dry), json!({"domain": name}));
        world.done();
    }
}

/// The way of a server that got another address: the entry is found by its old one, and by its ID.
#[test]
fn an_address_with_a_port_can_be_changed_to_another_one() {
    let old = entry(1, "10.0.0.5:8080", "Router".into());
    let after = changed("10.0.0.6:8080", "Router".into());
    let id = uuid(1);
    let file = "{domain: '10.0.0.6:8080', description: Router}";
    let cases: [&[&str]; 4] = [
        &["update", "10.0.0.5:8080", "--name", "10.0.0.6:8080"],
        &["update", &id, "--name", "10.0.0.6:8080"],
        &["replace", "10.0.0.5:8080", "--file", "-"],
        &["replace", &id, "--file", "-"],
    ];
    for words in cases {
        let world = world(1);
        page(&world, 0, std::slice::from_ref(&old), 1.into());
        world.expect(Expect::get(path(1)), 200, old.clone());
        let body = json!({"domain": "10.0.0.6:8080", "description": "Router"});
        world.expect(Expect::put(path(1)).json(body), 200, json!({}));
        world.expect(Expect::get(path(1)), 200, after.clone());
        assert_eq!(data(&run_with(&world, words, file)), after);
        world.done();
    }
}

#[test]
fn a_file_can_have_an_address_with_a_port() {
    let world = world(2);
    page(&world, 0, &[models()], 1.into());
    let body = json!({"domain": "10.0.0.5:8080", "description": "Router"});
    world.expect(
        Expect::post(PATH).json(body.clone()),
        200,
        json!({"id": uuid(2)}),
    );
    let made = entry(2, "10.0.0.5:8080", "Router".into());
    world.expect(Expect::get(path(2)), 200, made.clone());
    let file = body.to_string();
    let report = data(&run_with(&world, &["import", "--file", "-"], &file));
    assert_eq!(report[0]["result"], "created");
    page(&world, 0, &[made], 1.into());
    let report = data(&run_with(&world, &["import", "--file", "-"], &file));
    assert_eq!(report[0]["result"], "unchanged");
    world.done();
}

/// The vendor's documents say that the service refuses one, and that an old one matches nothing.
#[test]
fn a_private_address_without_a_port_gets_a_message() {
    for (name, is_told) in [
        ("10.0.0.5", true),
        ("172.31.2.45", true),
        ("192.168.1.9", true),
        ("10.0.0.5:8080", false),
        ("203.0.113.7", false),
        ("models.example", false),
    ] {
        let world = world(0);
        let dry = run(&world, &["create", "--name", name, "--dry-run"]);
        assert_eq!(data(&dry), json!({"domain": name}));
        let told = dry.stderr_text().into_owned();
        assert_eq!(
            told.contains("private IP address"),
            is_told,
            "{name}: {told}"
        );
        world.done();
    }
    // The service gives no reason that `scm` could show.
    let world = world(1);
    world.expect(Expect::post(PATH).any_body(), 400, json!({}));
    let error = failure(&run(&world, &["create", "--name", "10.0.0.5"]), 1);
    for text in ["HTTP 400", "private IP address", "port", "there already"] {
        assert!(error.contains(text), "{text}: {error}");
    }
    world.done();
}

#[test]
fn a_name_that_is_no_domain_is_refused_before_anything_is_sent() {
    let long = "a".repeat(256);
    for name in [
        "https://models.example",
        "models.example/v1",
        "http://10.0.0.5:8080",
        "10.0.0.5:8080/mcp",
        "10.0.0.5:8080?query=value",
        "10.0.0.5:8080#part",
        "10.0.0.5:0",
        "10.0.0.5:65536",
        "10.0.0.5:abc",
        "10.0.0.5:+80",
        "10.0.0.5:080",
        "10.0.0.5:",
        ":8080",
        "10.0.0.5:80:80",
        "10.0.0.555",
        "10.0.5:8080",
        "10.0.0.0/8",
        "*.models.example:443",
        "*.10.0.0.5",
        "fd00::7",
        "[fd00::7]",
        "[fd00::7]:8080",
        "user@models.example",
        "user@10.0.0.5:8080",
        "models.example?a=b",
        "models.example, llm.example",
        "models example",
        &long,
    ] {
        for more in [&[][..], &["--dry-run"]] {
            let world = world(0);
            let words = [&["create", "--name", name], more].concat();
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains("`domain`"), "{name}: {error}");
            world.done();
        }
        let world = world(1);
        found(&world);
        let error = failure(
            &run(&world, &["update", "models.example", "--name", name]),
            1,
        );
        assert!(error.contains("`domain`"), "{name}: {error}");
        world.done();
    }
    let world = world(0);
    let description = "a".repeat(501);
    let words = [
        "create",
        "--name",
        "models.example",
        "--description",
        &description,
    ];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("`description`"), "{error}");
    world.done();
}

/// Nobody says what they mean to the service, so it decides.
#[test]
fn a_wildcard_and_capitals_are_sent_as_typed() {
    for name in ["*.models.example", "Models.Example", "münchen.example"] {
        let world = world(0);
        let run = run(&world, &["create", "--name", name, "--dry-run"]);
        assert_eq!(data(&run), json!({"domain": name}));
        world.done();
    }
}

/// Another client may have made it. The rest of it can still be changed.
#[test]
fn an_entry_that_scm_would_not_create_can_be_changed() {
    let world = world(1);
    let old = entry(1, "models.example/v1", Value::Null);
    page(&world, 0, std::slice::from_ref(&old), 1.into());
    world.expect(Expect::get(path(1)), 200, old);
    let body = json!({"domain": "models.example/v1", "description": "Own"});
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = changed("models.example/v1", "Own".into());
    world.expect(Expect::get(path(1)), 200, after.clone());
    let run = run(
        &world,
        &["update", "models.example/v1", "--description", "Own"],
    );
    assert_eq!(data(&run), after);
    world.done();
}

/// A replacement is a whole new definition, so it follows the rule for one.
#[test]
fn a_replacement_needs_a_domain_that_scm_would_create() {
    let world = world(2);
    let old = entry(1, "models.example/v1", Value::Null);
    let file = "{domain: 'models.example/v1', description: Own}";
    let found = || {
        page(&world, 0, std::slice::from_ref(&old), 1.into());
        world.expect(Expect::get(path(1)), 200, old.clone());
    };
    found();
    let words = ["replace", "models.example/v1", "--file", "-"];
    let error = failure(&run_with(&world, &words, file), 1);
    assert!(error.contains("`domain`"), "{error}");
    // An import changes only the description.
    found();
    let words = ["import", "--dry-run", "--file", "-"];
    let report = data(&run_with(&world, &words, file));
    assert_eq!(report[0]["result"], "would update");
    world.done();
}

/// The service has null for it, or leaves it out.
#[test]
fn an_empty_description_is_none() {
    let none = entry(1, "models.example", Value::Null);
    let mut absent = none.clone();
    absent.as_object_mut().unwrap().remove("description");
    for old in [none, absent] {
        let world = world(2);
        page(&world, 0, std::slice::from_ref(&old), 1.into());
        world.expect(Expect::get(path(1)), 200, old.clone());
        let words = ["update", "models.example", "--description", ""];
        let same = run(&world, &words);
        assert_eq!(data(&same), old);
        assert!(same.stderr_text().contains("no change needed for"));
        page(&world, 0, &[old], 1.into());
        let file = "{domain: models.example, description: ''}";
        let report = data(&run_with(&world, &["import", "--file", "-"], file));
        assert_eq!(report[0]["result"], "unchanged");
        world.done();
    }
}

#[test]
fn a_dry_run_shows_that_a_description_goes() {
    let world = world(2);
    let update = ["update", "models.example", "--description", ""];
    let replace = ["replace", "models.example", "--file", "-"];
    let file = "{domain: models.example, description: ''}";
    for words in [update, replace] {
        found(&world);
        let words = [&words[..], &["--dry-run"]].concat();
        let shown = data(&run_with(&world, &words, file));
        assert_eq!(shown["description"], Value::Null);
    }
    world.done();
}

/// Neither is a domain, but a file can have one by mistake, and the service may have one from another client.
#[test]
fn a_password_in_a_domain_is_not_shown() {
    let address = "https://ann:s3cret-pass-77@models.example/x";
    let world = world(3);
    for more in [&[][..], &["--dry-run"]] {
        page(&world, 0, &[], 0.into());
        let words = [&["import", "--file", "-"], more].concat();
        let file = json!([{"domain": address}]).to_string();
        let run = run_with(&world, &words, &file);
        assert_eq!(run.code(), Some(1));
        let output = run.stdout_text() + run.stderr_text();
        assert!(output.contains("`domain` must be"), "{output}");
        assert!(!output.contains("s3cret"), "{output}");
    }
    page(&world, 0, &[entry(1, address, Value::Null)], 1.into());
    let listed = data(&run(&world, &["list"]));
    assert_eq!(listed[0]["domain"], "https://[redacted]@models.example/x");
    world.done();
}

/// Nobody says that a domain is there only once.
#[test]
fn two_entries_with_one_domain_need_the_id() {
    let world = world(1);
    let both = [
        entry(1, "models.example", Value::Null),
        entry(2, "models.example", Value::Null),
    ];
    page(&world, 0, &both, 2.into());
    let error = failure(&run(&world, &["delete", "models.example", "--force"]), 1);
    assert!(
        error.contains(&uuid(1)) && error.contains(&uuid(2)),
        "{error}"
    );
    world.done();
}

#[test]
fn a_deletion_says_that_an_integration_may_need_the_domain() {
    let world = world(3);
    page(&world, 0, &[models()], 1.into());
    let dry = run(&world, &["delete", "models.example", "--dry-run"]);
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    let told = dry.stderr_text().into_owned();
    assert!(told.contains("an integration may still use"), "{told}");
    page(&world, 0, &[models()], 1.into());
    world.expect(Expect::delete(path(1)), 200, json!({}));
    let deleted = run(&world, &["delete", "models.example", "--force"]);
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    assert_eq!(deleted.stdout_text(), "");
    world.done();
}

#[test]
fn an_export_goes_in_again() {
    let world = world(2);
    page(&world, 0, &[models()], 1.into());
    let exported = run(&world, &["export"]);
    let file = data(&exported).to_string();
    page(&world, 0, &[models()], 1.into());
    let report = data(&run_with(&world, &["import", "--file", "-"], &file));
    assert_eq!(report[0]["result"], "unchanged");
    world.done();
}

/// The code has several causes, and any other refusal has none of them.
#[test]
fn a_missing_grant_is_named_only_for_its_code() {
    let world = world(3);
    let refusal = json!({"success": false, "data": {"message": "s3cret", "errorCode": "AB03"}});
    // The SDK signs in again and tries once more.
    world.expect(Expect::get(path(1)).times(2), 403, refusal.clone());
    let error = failure(&run(&world, &["get", &uuid(1)]), 1);
    for text in ["HTTP 403", "AB03", "can mean", "tenant's root", "workspace"] {
        assert!(error.contains(text), "{text}: {error}");
    }
    assert!(!error.contains("s3cret"), "{error}");

    world.expect(Expect::post(PATH).any_body(), 403, refusal);
    let error = failure(&run(&world, &["create", "--name", "models.example"]), 1);
    assert!(error.contains("AB03"), "{error}");
    world.done();

    for refusal in [json!({}), json!({"errorCode": "AB01"})] {
        let world = self::world(2);
        world.expect(Expect::get(path(1)).times(2), 403, refusal);
        let error = failure(&run(&world, &["get", &uuid(1)]), 1);
        assert!(
            error.contains("HTTP 403") && !error.contains("can mean"),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn a_lost_answer_to_a_change_is_not_read_as_done() {
    let world = world(1);
    world.expect(Expect::post(PATH).any_body(), 502, json!({}));
    let error = failure(&run(&world, &["create", "--name", "models.example"]), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

/// Only for shared configuration and Prisma Access does `scm` show the reason that a service gives.
#[test]
fn the_text_of_a_refusal_is_left_out() {
    for text in ["Validation failed", "Object Not Present"] {
        for refusal in [
            json!({"title": text, "detail": text}),
            json!({"detail": text}),
            json!({"_errors": [{"message": text}]}),
        ] {
            let world = world(1);
            world.expect(Expect::get(path(1)), 400, refusal);
            let error = failure(&run(&world, &["get", &uuid(1)]), 1);
            assert_eq!(error, "error: the service returned an error (HTTP 400)\n");
            world.done();
        }
    }
}
