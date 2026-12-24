//! Writes that answer with a receipt and not with the item, and a body that needs what only the client knows.
//! `lockers` has both. `safes` also has a workspace in the body, and a secret in the receipt.

use super::*;

const CREATE: &str = "airs lockers create --name north --note oak --output json";
const UPDATE: &str = "airs lockers update north --note elm --output json";
const REPLACE: &str = "airs lockers replace north --file - --output json";
const IMPORT: &str = "airs lockers import --file - --output json";

/// As `get` returns it.
fn locker(number: u32, name: &str, note: Value) -> Value {
    json!({
        "id": uuid(number), "name": name, "note": note, "size": 4, "changed_at": "monday", "tsg_id": "7",
        "hinges": {"left": 2, "right": null}, "code": "s3cret-code",
    })
}

fn north() -> Value {
    locker(1, "north", "oak".into())
}

fn path(number: u32) -> String {
    format!("/lockers/{}", uuid(number))
}

/// The list, and then the whole item.
fn found(world: &World) {
    listed(world, &[north()]);
    world.expect(Expect::get(path(1)), 200, north());
}

fn listed(world: &World, items: &[Value]) {
    let list = Expect::get("/lockers")
        .query("page", "0")
        .query("size", "2");
    world.expect(list, 200, json!({"data": items, "total": items.len()}));
}

/// What is sent of `north` when only its note changes: all but what the service sets. The code is a secret that
/// the service gives back.
fn sent(world: &World, note: &str) -> Value {
    json!({
        "name": "north", "note": note, "size": 4, "hinges": {"left": 2, "right": null},
        "code": "s3cret-code", "tsg_id": world.tenant.tsg_id,
    })
}

/// As the service has it after a change of the note, when it also notes the time.
fn changed(note: &str) -> Value {
    let mut locker = locker(1, "north", note.into());
    locker["changed_at"] = "tuesday".into();
    locker
}

/// As `scm` shows it.
fn shown(mut locker: Value) -> Value {
    locker["code"] = "[redacted]".into();
    locker
}

#[test]
fn a_new_item_is_read_again_by_the_id_in_the_receipt() {
    let world = World::new(1);
    let body = json!({"name": "north", "note": "oak", "tsg_id": world.tenant.tsg_id});
    let receipt = json!({"id": uuid(1), "version_id": uuid(9)});
    world.expect(Expect::post("/lockers").json(body), 200, receipt);
    world.expect(Expect::get(path(1)), 200, north());
    let run = world.run(&args(CREATE, &[]));
    assert_eq!(data(&run), shown(north()));
    assert!(
        run.stderr_text().starts_with("created the locker north\n"),
        "{}",
        run.stderr_text()
    );
    world.done();
}

#[test]
fn a_decimal_number_is_sent_as_typed_and_has_one_form() {
    let world = World::new(3);
    let body =
        json!({"name": "north", "note": "oak", "depth": 0.75, "tsg_id": world.tenant.tsg_id});
    let mut deep = north();
    deep["depth"] = 0.75.into();
    let receipt = json!({"id": uuid(1)});
    world.expect(Expect::post("/lockers").json(body), 200, receipt);
    world.expect(Expect::get(path(1)), 200, deep.clone());
    let run = world.run(&args(CREATE, &["--depth", "0.750"]));
    assert_eq!(data(&run)["depth"], 0.75);
    // The service can have either form too.
    for (has, typed) in [(json!(3), "3.0"), (json!(3.0), "3")] {
        deep["depth"] = has;
        listed(&world, &[deep.clone()]);
        world.expect(Expect::get(path(1)), 200, deep.clone());
        let words = "airs lockers update north --output json --depth";
        let run = world.run(&args(words, &[typed]));
        data(&run);
        let text = run.stderr_text();
        assert!(text.contains("nothing"), "{text}");
    }
    world.done();
}

#[test]
fn a_number_that_would_change_on_its_way_is_a_usage_error() {
    let world = World::new(0);
    for typed in ["1e3", "NaN", "0.1234567890123456", "s3cret-7"] {
        let error = failure(&world.run(&args(CREATE, &["--depth", typed])), 2);
        assert!(error.contains("`--depth <NUMBER>`"), "{error}");
        assert!(error.contains("such as 12.5"), "{error}");
        assert!(!error.contains(typed), "{error}");
    }
    let run = world.run_with(
        &args("airs lockers create --file -", &[]),
        "name: a\ndepth: deep\n",
    );
    let error = failure(&run, 1);
    assert!(error.contains("must be a number"), "{error}");
    world.done();
}

/// Whatever happens after the receipt, the item is there: nobody may take the error for a failed `create`.
#[test]
fn a_new_item_that_cannot_be_read_is_still_said_to_be_there() {
    let label = format!("the service created the locker north (ID {})", uuid(1));
    let answers = [
        (400, json!({}), "HTTP 400"),
        (404, json!({}), "does not find it"),
        (200, locker(2, "south", Value::Null), "another item"),
        (200, json!({"name": "north"}), "which item it is"),
    ];
    for (status, answer, why) in answers {
        let world = World::new(1);
        let receipt = json!({"id": uuid(1)});
        world.expect(Expect::post("/lockers").any_body(), 200, receipt);
        world.expect(Expect::get(path(1)), status, answer);
        let error = failure(&world.run(&args(CREATE, &[])), 1);
        assert!(error.contains(&label), "{error}");
        assert!(error.contains(why), "{error}");
        assert!(!error.contains("may already have acted"), "{error}");
        assert!(!error.contains("south"), "{error}");
        world.done();
    }
}

#[test]
fn a_receipt_without_the_id_says_that_the_item_is_there() {
    // A version is not the item, and what is in the place of an ID may be anything.
    for receipt in [
        json!({}),
        json!({"version_id": uuid(9)}),
        json!({"id": "s3cret-7"}),
        json!({"id": null}),
    ] {
        let world = World::new(1);
        world.expect(Expect::post("/lockers").any_body(), 200, receipt);
        let error = failure(&world.run(&args(CREATE, &[])), 1);
        assert_eq!(
            error,
            "error: the service created the locker north, but sent no ID for it, so what it has now is not \
             known; look at it with `get` before you try again\n"
        );
        world.done();
    }
}

#[test]
fn a_lost_answer_to_create_is_not_followed_by_another_request() {
    let world = World::new(1);
    let create = Expect::post("/lockers").any_body();
    world.expect(create, 500, json!({}));
    let error = failure(&world.run(&args(CREATE, &[])), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

/// The receipt of a change may have no more than a version, or nothing.
#[test]
fn a_changed_item_is_read_again_by_its_own_id() {
    for receipt in [json!({}), json!({"id": uuid(9), "version_id": uuid(8)})] {
        let world = World::new(2);
        found(&world);
        let put = Expect::put(path(1)).json(sent(&world, "elm"));
        world.expect(put, 200, receipt.clone());
        world.expect(Expect::get(path(1)), 200, changed("elm"));
        let run = world.run(&args(UPDATE, &[]));
        assert_eq!(data(&run), shown(changed("elm")));
        assert!(run.stderr_text().starts_with("updated the locker north"));

        found(&world);
        let body = json!({"name": "north", "note": "ash", "code": "s3cret-new", "tsg_id": world.tenant.tsg_id});
        world.expect(Expect::put(path(1)).json(body), 200, receipt);
        let mut after = changed("ash");
        for gone in ["size", "hinges"] {
            after.as_object_mut().unwrap().remove(gone);
        }
        world.expect(Expect::get(path(1)), 200, after.clone());
        let definition = "{name: north, note: ash, code: s3cret-new, tsg_id: '1'}";
        let run = world.run_with(&args(REPLACE, &[]), definition);
        assert_eq!(data(&run), shown(after));
        assert!(run.stderr_text().starts_with("replaced the locker north"));
        world.done();
    }
}

#[test]
fn a_change_that_cannot_be_looked_at_is_still_said_to_be_made() {
    let label = format!("the service changed the locker north (ID {})", uuid(1));
    let answers = [
        (400, json!({}), "HTTP 400"),
        (404, json!({}), "does not find it"),
        (200, locker(2, "south", "elm".into()), "another item"),
    ];
    for (status, answer, why) in answers {
        for (words, stdin) in [(UPDATE, ""), (REPLACE, "{name: north, code: s3cret-new}")] {
            let world = World::new(1);
            found(&world);
            world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
            world.expect(Expect::get(path(1)), status, answer.clone());
            let error = failure(&world.run_with(&args(words, &[]), stdin), 1);
            assert!(error.contains(&label), "{error}");
            assert!(error.contains(why), "{error}");
            assert!(!error.contains("may already have acted"), "{error}");
            world.done();
        }
    }
}

/// Nobody knows whether the service keeps what a request leaves out, or takes what it has.
#[test]
fn a_field_that_was_not_named_and_changed_is_an_error() {
    let lost = |edit: fn(&mut Value)| {
        let mut after = changed("elm");
        edit(&mut after);
        after
    };
    let not_named = "although nothing was to change it";
    let named = "not what was asked for";
    for (after, field, why) in [
        (lost(|after| after["size"] = 5.into()), "`size`", not_named),
        (
            lost(|after| after["size"] = Value::Null),
            "`size`",
            not_named,
        ),
        (
            lost(|after| after["hinges"]["left"] = 1.into()),
            "`hinges`",
            not_named,
        ),
        // The value of a secret is not compared, but whether there is one.
        (
            lost(|after| after["code"] = Value::Null),
            "`code`",
            not_named,
        ),
        (lost(|after| after["note"] = "oak".into()), "`note`", named),
    ] {
        let world = World::new(1);
        found(&world);
        world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
        world.expect(Expect::get(path(1)), 200, after);
        let error = failure(&world.run(&args(UPDATE, &[])), 1);
        for text in ["the service changed the locker north", field, why] {
            assert!(error.contains(text), "{text}: {error}");
        }
        assert!(!error.contains("s3cret"), "{error}");
        world.done();
    }
}

/// Whatever a service adds takes nothing away, also inside what was sent. A declared field is one that a user can set.
#[test]
fn what_the_service_adds_by_itself_is_no_fault() {
    let change = "{name: north, hinges: {right: 3}}";
    for (field, value, code) in [
        ("/polish", json!("wax"), 0),
        ("/hinges/screws", json!(4), 0),
        ("/hinges/right", json!(4), 1),
        ("/hinges/left", json!(9), 1),
        ("/depth", json!(2), 1),
    ] {
        let world = World::new(1);
        found(&world);
        world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
        let mut after = north();
        after["hinges"]["right"] = 3.into();
        let (parent, name) = field.rsplit_once('/').unwrap();
        after.pointer_mut(parent).unwrap()[name] = value;
        world.expect(Expect::get(path(1)), 200, after);
        let run = world.run_with(&args(IMPORT, &[]), change);
        let said = format!("{}{}", run.stdout_text(), run.stderr_text());
        assert_eq!(run.code(), Some(code), "{field}: {said}");
        world.done();
    }
}

/// It was there before and should have gone, so it is nothing that the service has added.
#[test]
fn what_should_have_gone_and_is_still_there_is_an_error() {
    let world = World::new(1);
    found(&world);
    world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
    world.expect(Expect::get(path(1)), 200, north());
    let definition = "{name: north, note: oak, size: 4, hinges: {right: 1}, code: s3cret-new}";
    let mut run = world.run_with(&args(REPLACE, &[]), definition);
    let error = failure(&run, 1);
    assert!(error.contains("`hinges` is not"), "{error}");

    world.fixture.expect_token(&world.tenant);
    found(&world);
    world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
    let mut after = north();
    after["hinges"]["right"] = 1.into();
    world.expect(Expect::get(path(1)), 200, after);
    run = world.run_with(&args(REPLACE, &[]), definition);
    let error = failure(&run, 1);
    assert!(error.contains("`hinges` is not"), "{error}");
    world.done();
}

/// The service ignored it, and an answer without the field says no more about it than null does.
#[test]
fn a_named_field_that_the_item_never_gets_is_an_error() {
    let mut absent = north();
    absent.as_object_mut().unwrap().remove("note");
    for before in [absent, locker(1, "north", Value::Null)] {
        let world = World::new(1);
        listed(&world, std::slice::from_ref(&before));
        world.expect(Expect::get(path(1)), 200, before.clone());
        world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
        world.expect(Expect::get(path(1)), 200, before);
        let error = failure(&world.run(&args(UPDATE, &[])), 1);
        assert!(
            error.contains("but `note` is not what was asked for"),
            "{error}"
        );
        world.done();
    }
}

/// What the service adds is its own business, but not what it makes of a field that was sent.
#[test]
fn a_new_item_that_is_not_what_was_asked_for_is_an_error() {
    let mut absent = north();
    absent.as_object_mut().unwrap().remove("note");
    for (after, field) in [
        (absent, "`note`"),
        (locker(1, "north", "elm".into()), "`note`"),
        (locker(1, "south", "oak".into()), "`name`"),
    ] {
        let world = World::new(1);
        let receipt = json!({"id": uuid(1)});
        world.expect(Expect::post("/lockers").any_body(), 200, receipt);
        world.expect(Expect::get(path(1)), 200, after);
        let error = failure(&world.run(&args(CREATE, &[])), 1);
        let start = format!(
            "error: the service created the locker north (ID {}), but {field} is not what was asked for",
            uuid(1)
        );
        assert!(error.starts_with(&start), "{error}");
        world.done();
    }
}

/// A service may never return a secret, so nobody can say that a new item lacks it.
#[test]
fn a_new_item_without_its_secret_is_no_error() {
    let world = World::new(1);
    world.expect(
        Expect::post("/lockers").any_body(),
        200,
        json!({"id": uuid(1)}),
    );
    let mut after = north();
    after["code"] = Value::Null;
    world.expect(Expect::get(path(1)), 200, after);
    let words = args("airs lockers create --file -", &[]);
    let run = world.run_with(&words, "{name: north, code: s3cret-code}");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// A time, a mask, a field that is null or not there, and a number in another form are no change.
#[test]
fn what_means_the_same_is_no_change() {
    let world = World::new(1);
    found(&world);
    world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
    let mut after = changed("elm");
    after["code"] = "*****".into();
    after["size"] = json!(4.0);
    after["hinges"] = json!({"left": 2});
    world.expect(Expect::get(path(1)), 200, after);
    let run = world.run(&args(UPDATE, &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn a_dry_run_has_the_whole_body_and_reads_nothing_again() {
    // `create` does not even sign in: the login itself says which tenant it is.
    let world = World::new(2);
    let run = world.run(&args(CREATE, &["--dry-run"]));
    let tsg = &world.tenant.tsg_id;
    let body = json!({"name": "north", "note": "oak", "tsg_id": tsg});
    assert_eq!(data(&run), body);
    for (words, stdin) in [(UPDATE, ""), (REPLACE, "{name: north, code: s3cret-new}")] {
        found(&world);
        let run = world.run_with(&args(words, &["--dry-run"]), stdin);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(run.stderr_text().contains("nothing changed"));
    }
    world.done();
}

/// The service, not `scm`, says which tenant a file is for, and a file may be from another one.
#[test]
fn the_tenant_of_a_file_is_not_sent() {
    let world = World::new(1);
    let body = json!({"name": "north", "tsg_id": world.tenant.tsg_id});
    world.expect(
        Expect::post("/lockers").json(body),
        200,
        json!({"id": uuid(1)}),
    );
    world.expect(Expect::get(path(1)), 200, north());
    let words = args("airs lockers create --file -", &[]);
    let run = world.run_with(&words, "{name: north, tsg_id: '1'}");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

const TWO: &str = "
- {name: south, note: fir}
- {name: north, note: elm}
";

fn rows(run: &Run) -> Vec<(String, String)> {
    let report: Value = serde_json::from_slice(run.stdout()).unwrap_or_else(|e| panic!("{e}"));
    let rows = report.as_array().cloned().unwrap_or_default();
    let text = |row: &Value, at: &str| row[at].as_str().unwrap_or_default().to_owned();
    rows.iter()
        .map(|row| (text(row, "result"), text(row, "detail")))
        .collect()
}

#[test]
fn an_import_looks_at_what_it_did() {
    let world = World::new(2);
    let found = |world: &World| {
        listed(world, &[north()]);
        world.expect(Expect::get(path(1)), 200, north());
    };
    found(&world);
    let run = world.run_with(&args(IMPORT, &["--dry-run"]), TWO);
    let results: Vec<_> = rows(&run).into_iter().map(|(result, _)| result).collect();
    assert_eq!(results, ["would create", "would update"]);

    listed(&world, &[north()]);
    let body = json!({"name": "south", "note": "fir", "tsg_id": world.tenant.tsg_id});
    world.expect(
        Expect::post("/lockers").json(body),
        200,
        json!({"id": uuid(2)}),
    );
    world.expect(Expect::get(path(2)), 200, locker(2, "south", "fir".into()));
    world.expect(Expect::get(path(1)), 200, north());
    let put = Expect::put(path(1)).json(sent(&world, "elm"));
    world.expect(put, 200, json!({}));
    world.expect(Expect::get(path(1)), 200, changed("elm"));
    let run = world.run_with(&args(IMPORT, &[]), TWO);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let results: Vec<_> = rows(&run).into_iter().map(|(result, _)| result).collect();
    assert_eq!(results, ["created", "updated"]);
    world.done();
}

#[test]
fn an_import_says_what_was_made_and_could_not_be_read() {
    let world = World::new(1);
    listed(&world, &[north()]);
    world.expect(
        Expect::post("/lockers").any_body(),
        200,
        json!({"id": uuid(2)}),
    );
    world.expect(Expect::get(path(2)), 404, json!({}));
    world.expect(Expect::get(path(1)), 200, north());
    world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
    world.expect(Expect::get(path(1)), 200, changed("elm"));
    let run = world.run_with(&args(IMPORT, &[]), TWO);
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    let rows = rows(&run);
    assert_eq!(rows[0].0, "failed");
    assert!(rows[0].1.contains("the service created the locker south"));
    assert_eq!(rows[1].0, "updated");
    world.done();
}

/// The next item would lose the same.
#[test]
fn an_import_stops_after_a_change_that_lost_something() {
    let world = World::new(1);
    listed(&world, &[north()]);
    world.expect(Expect::get(path(1)), 200, north());
    world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
    let mut after = changed("elm");
    after["size"] = Value::Null;
    world.expect(Expect::get(path(1)), 200, after);
    let file = "[{name: north, note: elm}, {name: south}]";
    let run = world.run_with(&args(IMPORT, &[]), file);
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    let rows = rows(&run);
    assert!(rows[0].1.contains("`size`"), "{}", rows[0].1);
    assert_eq!((&*rows[0].0, &*rows[1].0), ("failed", "not tried"));
    world.done();
}

#[test]
fn an_import_stops_after_a_new_item_that_is_not_what_was_asked_for() {
    let world = World::new(1);
    listed(&world, &[]);
    world.expect(
        Expect::post("/lockers").any_body(),
        200,
        json!({"id": uuid(2)}),
    );
    world.expect(Expect::get(path(2)), 200, locker(2, "south", Value::Null));
    let run = world.run_with(&args(IMPORT, &[]), TWO);
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    let rows = rows(&run);
    assert!(rows[0].1.contains("`note`"), "{}", rows[0].1);
    assert_eq!((&*rows[0].0, &*rows[1].0), ("failed", "not tried"));
    world.done();
}

/// Numbered from zero. The total can be missing, and then only an empty page is the end.
#[test]
fn pages_from_zero_with_and_without_a_total() {
    let all = [
        north(),
        locker(2, "south", Value::Null),
        locker(3, "west", Value::Null),
    ];
    for total in [Some(3), None] {
        let world = World::new(1);
        let page = |number: u32, items: &[Value]| {
            let list = Expect::get("/lockers").query("size", "2");
            let answer = json!({"data": items, "total": total});
            world.expect(list.query("page", number.to_string()), 200, answer);
        };
        page(0, &all[..2]);
        page(1, &all[2..]);
        if total.is_none() {
            page(2, &[]);
        }
        let run = world.run(&args("airs lockers list --output json", &[]));
        assert_eq!(data(&run).as_array().map(Vec::len), Some(3));
        world.done();
    }
}

fn safe(pin: &str) -> Value {
    json!({"id": uuid(5), "name": "deep", "workspace_id": uuid(3), "pin": pin})
}

/// The secret is in its file before the item is read again, so a failure there loses nothing.
#[test]
fn a_secret_in_a_receipt_is_saved_before_the_item_is_read() {
    for status in [200, 404] {
        let world = World::new(1);
        let workspace = uuid(3);
        let body = json!({"name": "deep", "workspace_id": workspace});
        let receipt = json!({"id": uuid(5), "pin": "s3cret-pin-1"});
        world.expect(Expect::post("/safes").json(body), 200, receipt);
        world.expect(
            Expect::get(format!("/safes/{}", uuid(5))),
            status,
            safe("****"),
        );
        let path = world.path("pin").to_string_lossy().into_owned();
        let words = "airs safes create --name deep --output json --workspace";
        let run = world.run(&args(words, &[&workspace, "--secret-output", &path]));
        assert_eq!(
            fs::read_to_string(&path).ok().as_deref(),
            Some("s3cret-pin-1")
        );
        assert!(!run.stderr_text().contains("s3cret"));
        if status == 200 {
            assert_eq!(data(&run)["pin"], "[redacted]");
        } else {
            let error = failure(&run, 1);
            assert!(error.contains("created the safe deep"), "{error}");
        }
        world.done();
    }
}

#[test]
fn a_dry_run_has_the_workspace_in_its_body() {
    let world = World::new(0);
    let workspace = uuid(3);
    let words = "airs safes create --name deep --dry-run --output json --workspace";
    let run = world.run(&args(words, &[&workspace]));
    assert_eq!(
        data(&run),
        json!({"name": "deep", "workspace_id": workspace})
    );
    world.done();
}
