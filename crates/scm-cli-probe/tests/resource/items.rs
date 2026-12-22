//! How one item is found, and `get` and `delete`.

use std::time::Duration;

use super::*;

const GET: &str = "firewalls objects addresses get --output json";
const DELETE: &str = "firewalls objects addresses delete";

fn texas<'a>(words: &'a str, more: &[&'a str]) -> Vec<&'a str> {
    let mut words = args(words, more);
    words.extend(TEXAS);
    words
}

fn one(number: u32) -> Expect {
    Expect::get(format!("/addresses/{}", uuid(number)))
}

#[test]
fn a_name_is_looked_for_on_every_page() {
    let world = World::new(1);
    let first = [address(1, "web"), address(2, "b"), address(3, "c")];
    world.expect(page_of_texas(0, 3), 200, page(first, 5));
    world.expect(
        page_of_texas(3, 3),
        200,
        page([address(4, "d"), address(5, "e")], 5),
    );
    world.expect(one(1), 200, address(1, "web"));
    let run = world.run(&texas(GET, &["web"]));
    assert_eq!(data(&run)["id"], uuid(1));
    world.done();
}

#[test]
fn a_name_that_two_items_have_is_an_error_that_lists_them() {
    let world = World::new(1);
    let first = [address(1, "web"), address(2, "b"), address(3, "c")];
    world.expect(page_of_texas(0, 3), 200, page(first, 4));
    world.expect(page_of_texas(3, 3), 200, page([address(4, "web")], 4));
    let error = failure(&world.run(&texas(GET, &["web"])), 1);
    assert!(error.contains("2 items match"), "{error}");
    assert!(
        error.contains(&uuid(1)) && error.contains(&uuid(4)),
        "{error}"
    );
    assert!(!error.contains(&uuid(2)), "{error}");
    world.done();
}

#[test]
fn a_name_that_two_items_without_an_id_have_is_ambiguous() {
    let world = World::new(1);
    let page = Expect::get("/reports")
        .query("offset", "0")
        .query("limit", "3");
    let reports = json!([{"name": "web", "size": 1}, {"name": "web", "size": 2}, {"name": "b"}]);
    world.expect(page, 200, json!({"data": reports, "next_offset": 0}));
    let error = failure(&world.run(&args("airs reports get web", &[])), 1);
    let expected = "2 reports have that name, and they have no ID to tell them apart; \
                    `list --name` shows them";
    assert!(error.contains(expected), "{error}");
    world.done();
}

#[test]
fn a_missing_item_is_an_error_that_does_not_repeat_what_was_typed() {
    let world = World::new(1);
    world.expect(page_of_texas(0, 3), 200, page([address(1, "a")], 1));
    let error = failure(&world.run(&texas(GET, &["pasted-s3cret"])), 1);
    assert!(error.contains("no address with that name or ID"), "{error}");
    assert!(!error.contains("s3cret"), "{error}");
    world.done();
}

#[test]
fn an_id_needs_no_container() {
    let world = World::new(2);
    world.expect(one(1), 200, address(1, "web"));
    let run = world.run(&args(GET, &[&uuid(1)]));
    assert_eq!(data(&run)["name"], "web");
    world.expect(one(2), 404, json!({}));
    let error = failure(&world.run(&args(GET, &[&uuid(2)])), 1);
    assert!(error.contains("no address with that ID"), "{error}");
    let error = failure(&world.run(&args(GET, &["web"])), 2);
    assert!(
        error.contains("`--folder`, `--snippet` or `--device`"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_name_that_looks_like_an_id_is_still_found() {
    let world = World::new(2);
    let odd = uuid(9);
    // No item has this ID, but one has it as its name.
    world.expect(one(9), 404, json!({}));
    world.expect(
        page_of_texas(0, 3).times(2),
        200,
        page([address(1, &odd)], 1),
    );
    world.expect(one(1), 200, address(1, &odd));
    assert_eq!(data(&world.run(&texas(GET, &[&odd])))["id"], uuid(1));

    // One item has it as its ID, and another as its name.
    world.expect(one(9), 200, address(9, "web"));
    let error = failure(&world.run(&texas(GET, &[&odd])), 1);
    assert!(error.contains("2 items match"), "{error}");
    world.done();
}

#[test]
fn an_id_of_any_form_is_compared_with_ids_and_names() {
    let world = World::new(2);
    let apps = json!({"data": [{"app_id": 7, "title": "web"}, {"app_id": "x", "title": "7"}]});
    let list = |number: &str| {
        Expect::get("/apps")
            .query("page", number)
            .query("size", "2")
    };
    world.expect(list("1").times(2), 200, apps);
    world.expect(list("2").times(2), 200, json!({"data": []}));
    world.expect(
        Expect::get("/apps/7"),
        200,
        json!({"app_id": 7, "title": "web", "more": 1}),
    );
    let run = world.run(&args("airs apps get web --output json", &[]));
    assert_eq!(data(&run)["more"], 1);
    let error = failure(&world.run(&args("airs apps get 7", &[])), 1);
    assert!(error.contains("2 items match"), "{error}");
    world.done();
}

#[test]
fn an_inherited_item_does_not_count_but_is_mentioned() {
    let world = World::new(1);
    let mut inherited = address(1, "web");
    inherited["folder"] = "All".into();
    world.expect(page_of_texas(0, 3), 200, page([inherited], 1));
    let error = failure(&world.run(&texas(GET, &["web"])), 1);
    assert!(error.contains("another container"), "{error}");
    world.done();
}

#[test]
fn an_item_without_a_name_or_without_an_id_is_found_by_what_it_has() {
    let world = World::new(3);
    let request = Expect::get("/events")
        .query("region", "eu")
        .query("limit", "2");
    world.expect(
        request,
        200,
        json!({"data": [{"key": "e1", "note": "n"}], "next": null}),
    );
    let run = world.run(&args(
        "browser events get e1 --region eu --output json",
        &[],
    ));
    assert_eq!(data(&run)["note"], "n");

    world.expect(Expect::get("/scopes/a%20b"), 200, json!({"name": "a b"}));
    let run = world.run(&args("iam scopes get --output json", &["a b"]));
    assert_eq!(data(&run)["name"], "a b");

    world.expect(
        Expect::get("/settings"),
        200,
        json!({"timeout": 5, "psk": "hunter2-s3cret"}),
    );
    let run = world.run(&args("sase deployment settings get", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let shown = run.stdout_text();
    assert!(
        shown.contains("Timeout: 5") && shown.contains("[redacted]"),
        "{shown}"
    );
    world.done();
}

#[test]
fn delete_asks_and_names_the_item() {
    for (typed, deletes) in [("y\n", true), ("n\n", false)] {
        let world = World::new(if deletes { 2 } else { 1 });
        world.expect(page_of_texas(0, 3), 200, page([address(1, "web")], 1));
        if deletes {
            world.expect_empty(Expect::delete(format!("/addresses/{}", uuid(1))));
        }
        let run = world.answer(&texas(DELETE, &["web"]), typed);
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(if deletes { 0 } else { 1 }), "{shown}");
        let question = format!(
            "Delete the address web (ID {}) in the folder Texas?",
            uuid(1)
        );
        assert!(shown.contains(&question), "{shown}");
        world.done();
    }
}

/// The apps say how many users an app has, which the user should know before it is gone.
#[test]
fn delete_says_what_else_the_user_should_know() {
    let find = |world: &World| {
        let list = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
        let app = json!({"app_id": 7, "title": "web"});
        world.expect(list("1"), 200, json!({"data": [app]}));
        world.expect(list("2"), 200, json!({"data": []}));
    };
    let users = || Expect::get("/apps/7/users");
    let words = |more| args("airs apps delete 7", more);

    let world = World::new(1);
    find(&world);
    world.expect(users(), 200, json!(["a", "b"]));
    let run = world.answer(&words(&[]), "n\n");
    assert_eq!(run.code(), Some(1));
    let shown = run.stdout_text();
    let question = "Delete the app web (ID 7), which has 2 users?";
    assert!(shown.contains(question), "{shown}");
    world.done();

    let world = World::new(2);
    find(&world);
    world.expect(users(), 200, json!(["a", "b"]));
    world.expect_empty(Expect::delete("/apps/7"));
    let run = world.answer(&words(&[]), "y\n");
    let shown = run.stdout_text();
    assert_eq!(run.code(), Some(0), "{shown}");
    assert!(shown.contains(question), "{shown}");
    world.done();

    let world = World::new(1);
    find(&world);
    world.expect(users(), 200, json!(["a", "b"]));
    let run = world.run(&words(&["--dry-run", "--force"]));
    let status = run.stderr_text();
    let expected = "would delete the app web (ID 7), which has 2 users; nothing changed";
    assert!(status.contains(expected), "{status}");
    world.done();

    // Nothing to say.
    let world = World::new(1);
    find(&world);
    world.expect(users(), 200, json!([]));
    let run = world.answer(&words(&[]), "n\n");
    let shown = run.stdout_text();
    assert!(shown.contains("Delete the app web (ID 7)?"), "{shown}");
    world.done();

    // What cannot be told is not left out: nothing is asked, although somebody could answer.
    let world = World::new(1);
    find(&world);
    world.expect(users(), 400, json!({}));
    let run = world.answer(&words(&[]), "y\n");
    let shown = run.stdout_text();
    assert_eq!(run.code(), Some(1), "{shown}");
    assert!(shown.contains("HTTP 400"), "{shown}");
    assert!(!shown.contains("[y/N]"), "{shown}");
    world.done();

    // Nor does a dry run hide it.
    let world = World::new(1);
    find(&world);
    world.expect(users(), 400, json!({}));
    let error = failure(&world.run(&words(&["--dry-run"])), 1);
    assert!(error.contains("HTTP 400"), "{error}");
    world.done();

    // Without a question there is nothing to say it in.
    let world = World::new(2);
    find(&world);
    world.expect_empty(Expect::delete("/apps/7"));
    let run = world.run(&words(&["--force"]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// `synced_by` is what the service sets, and only JSON output has it.
#[test]
fn a_field_can_be_only_in_json() {
    let get = |output: &str| {
        let world = World::new(1);
        let list = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
        let app = json!({"app_id": 7, "title": "web", "synced_by": "robot"});
        world.expect(list("1"), 200, json!({"data": [app.clone()]}));
        world.expect(list("2"), 200, json!({"data": []}));
        world.expect(Expect::get("/apps/7"), 200, app);
        let run = world.run(&args("airs apps get 7 --output", &[output]));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        world.done();
        run
    };
    assert_eq!(data(&get("json"))["synced_by"], "robot");
    let run = get("pretty");
    let shown = run.stdout_text();
    assert!(
        !shown.contains("robot") && !shown.contains("ynced"),
        "{shown}"
    );

    let world = World::new(1);
    let sent = Expect::post("/apps").json(json!({"title": "web"}));
    world.expect(sent, 200, json!({"app_id": 7, "title": "web"}));
    let create = args("airs apps create --file -", &[]);
    let run = world.run_with(&create, "{title: web, synced_by: robot}");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn delete_without_a_terminal_needs_force() {
    let world = World::new(1);
    world.expect(one(1), 200, address(1, "web"));
    let error = failure(&world.run(&args(DELETE, &[&uuid(1)])), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();

    let world = World::new(2);
    world.expect(one(1), 200, address(1, "web"));
    world.expect_empty(Expect::delete(format!("/addresses/{}", uuid(1))));
    let run = world.run(&args(DELETE, &[&uuid(1), "--force"]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(run.stdout_text(), "");
    assert!(run.stderr_text().contains("deleted the address web"));
    world.done();
}

#[test]
fn nothing_is_done_to_an_item_that_was_not_asked_for() {
    let world = World::new(2);
    world.expect(one(1).times(2), 200, address(2, "victim"));
    let error = failure(&world.run(&args(DELETE, &[&uuid(1), "--force"])), 1);
    assert!(error.contains("another item"), "{error}");
    let update = "firewalls objects addresses update --team ops";
    let error = failure(&world.run(&args(update, &[&uuid(1)])), 1);
    assert!(error.contains("another item"), "{error}");
    world.done();

    // The case of a UUID says nothing.
    let world = World::new(1);
    let typed = "ABCDEF00-0000-4000-8000-000000000001";
    let mut item = address(1, "web");
    item["id"] = typed.to_lowercase().into();
    world.expect(Expect::get(format!("/addresses/{typed}")), 200, item);
    data(&world.run(&args(GET, &[typed])));
    world.done();
}

#[test]
fn a_dry_run_deletes_nothing_and_does_not_ask() {
    let world = World::new(1);
    world.expect(one(1), 200, address(1, "web"));
    let run = world.run(&args(DELETE, &[&uuid(1), "--dry-run"]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let status = run.stderr_text();
    assert!(status.contains("would delete the address web"), "{status}");
    world.done();
}

#[test]
fn an_action_finds_its_item_and_asks_first() {
    let lists = |world: &World, times| {
        let list = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
        let app = json!({"app_id": 7, "title": "web"});
        world.expect(list("1").times(times), 200, json!({"data": [app]}));
        world.expect(list("2").times(times), 200, json!({"data": []}));
    };
    let words = |more| args("airs apps rotate-key 7", more);

    let world = World::new(4);
    lists(&world, 3);
    let error = failure(&world.run(&words(&[])), 1);
    assert!(error.contains("--force"), "{error}");
    let run = world.run(&words(&["--dry-run"]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stderr_text().contains("would rotate key the app web"));

    let answer = json!({"app_id": 7, "title": "web", "api_key": "made-s3cret"});
    world.expect(Expect::post("/apps/web").any_body(), 200, answer);
    let run = world.run(&words(&["--force", "--output", "json"]));
    assert_eq!(data(&run)["api_key"], "[redacted]");
    let status = run.stderr_text();
    assert!(status.contains("is done for the app web"), "{status}");
    assert!(status.contains("made `api_key` itself"), "{status}");
    world.done();

    let world = World::new(1);
    lists(&world, 1);
    let run = world.answer(&words(&[]), "n\n");
    assert_eq!(run.code(), Some(1));
    let shown = run.stdout_text();
    assert!(shown.contains("Rotate key the app web (ID 7)?"), "{shown}");
    world.done();
}

#[test]
fn a_failed_delete_is_not_sent_again() {
    let world = World::new(2);
    world.expect(one(1), 200, address(1, "web"));
    let request = Expect::delete(format!("/addresses/{}", uuid(1)));
    world.expect(request, 503, json!({}));
    failure(&world.run(&args(DELETE, &[&uuid(1), "--force"])), 1);
    world.done();
}

/// Registers another tenant, which gets no request.
fn other_tenant(world: &World) -> Fixture {
    let other = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
    let file = tenant_file("prod", &other, &other.tenant());
    assert!(
        world
            .sandbox
            .write_config("tenants/prod.toml", file)
            .is_ok()
    );
    other
}

/// Somebody selects another tenant while the question is open.
#[test]
fn a_question_does_not_move_a_command_to_another_tenant() {
    let web = json!({"name": "web"});
    let run = |words: &str, question: &str, typed: &str, sign_ins, requests: &[(Expect, Value)]| {
        let world = World::new(sign_ins);
        let other = other_tenant(&world);
        let next = world.sandbox.write_config("next", "prod\n").unwrap();
        let file = world.file("out.yaml", "old");
        for (request, answer) in requests {
            world.expect(request.clone(), 200, answer.clone());
        }
        let words = words.replace("FILE", &file);
        let run = Runner::new(&world.sandbox, IN_TERMINAL)
            .args(["--renaming".as_ref(), next.as_os_str()])
            .args([next.with_file_name("selected-tenant")])
            .args([PROBE])
            .args(words.split(' '))
            .stdin(typed)
            .run()
            .unwrap();
        assert_eq!(run.code(), Some(0), "{}", run.stdout_text());
        assert!(run.stdout_text().contains(question));
        assert!(!next.exists(), "{}", run.stderr_text());
        other.verify().unwrap();
        world.done();
    };
    let get = (Expect::get("/scopes/web"), web.clone());
    let delete = (Expect::delete("/scopes/web"), json!({}));
    let words = "iam scopes delete web";
    run(words, "Delete the scope web?", "y\n", 2, &[get, delete]);

    let body = json!({"name": "web", "token": "typed-s3cret"});
    let create = (Expect::post("/scopes").json(body), web.clone());
    let words = "iam scopes create --name web";
    run(words, "Token: ", "typed-s3cret\n", 1, &[create]);

    let list = (Expect::get("/scopes"), json!([web]));
    let words = "iam scopes export --to-file FILE";
    run(words, "Replace the file", "y\n", 1, &[list]);
}

/// The other tenant is selected between the two times that the command signs in.
#[test]
fn a_command_stays_with_the_tenant_it_started_with() {
    let world = World::new(2);
    let other = other_tenant(&world);
    let account = json!({"id": "7", "name": "web"});
    let reply = Reply::json(200, json!([account])).after(Duration::from_millis(700));
    let request = Expect::get("/accounts").bearer(&world.tenant.access_token);
    world.fixture.expect(request, reply);
    let request = Expect::post("/accounts/7/reset").any_body();
    world.expect(request, 200, json!({"id": "7", "made": "made-s3cret-1"}));
    let secret = world.path("secret");
    let words = "iam accounts reset 7 --force --secret-output";
    let running = Runner::new(&world.sandbox, PROBE)
        .args(args(words, &[secret.to_str().unwrap()]))
        .start()
        .unwrap();
    // It has signed in and asked for the item.
    world
        .fixture
        .wait_for_requests(2, Duration::from_secs(20))
        .unwrap();
    world
        .sandbox
        .write_config("selected-tenant", "prod\n")
        .unwrap();
    let run = running.finish().unwrap();
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    other.verify().unwrap();
    world.done();
}

#[test]
fn nothing_is_done_to_an_item_that_does_not_say_which_it_is() {
    for answer in [json!({}), json!({"data": {"id": "7", "name": "web"}})] {
        let world = World::new(3);
        let there = json!({"id": "7", "name": "web", "note": "a"});
        world.expect(Expect::get("/accounts").times(3), 200, json!([there]));
        world.expect(Expect::get("/accounts/7").times(3), 200, answer);
        for verb in ["update web --note b", "replace web --file -"] {
            let words = format!("iam accounts {verb}");
            let run = world.run_with(&args(&words, &[]), "{name: web, note: b}");
            let error = failure(&run, 1);
            assert!(error.contains("which item it is"), "{error}");
        }
        let import = args("iam accounts import --output json --file -", &[]);
        let run = world.run_with(&import, "{name: web, note: b}");
        assert_eq!(run.code(), Some(1));
        assert!(run.stdout_text().contains("which item it is"));
        world.done();
    }
}

#[test]
fn an_action_shows_what_it_answers_with() {
    let act = |action: &str, output: &str, answer: Value| {
        let world = World::new(1);
        world.expect(Expect::get("/scopes/a"), 200, json!({"name": "a"}));
        let request = match action {
            "assign" => Expect::post("/scopes/a").any_body(),
            _ => Expect::get("/scopes/a/children"),
        };
        world.expect(request, 200, answer);
        let run = world.run(&args("iam scopes", &[action, "a", "--output", output]));
        world.done();
        run
    };
    let grant = json!({"grant": "g1", "role": "viewer", "token": "made-s3cret"});
    let run = act("assign", "pretty", grant.clone());
    assert_eq!(run.stdout_text(), "Grant: g1\nRole:  viewer\n");
    assert!(!run.stderr_text().contains("made-s3cret"));
    let shown = data(&act("assign", "json", json!([grant])));
    assert_eq!(shown[0]["token"], "[redacted]");
    assert_eq!(act("assign", "json", json!({})).stdout_text(), "");

    let children = json!([{"name": "b", "token": "made-s3cret", "note": "is made-s3cret"}]);
    let run = act("children", "table", children.clone());
    assert!(run.stdout_text().contains("Name"), "{}", run.stdout_text());
    let run = act("children", "json", children);
    let hidden = json!([{"name": "b", "token": "[redacted]", "note": "is [redacted]"}]);
    assert_eq!(data(&run), hidden);
    assert!(!run.stderr_text().contains("itself"));
    assert_eq!(data(&act("children", "json", json!([]))), json!([]));

    // Never a line of dashes, and never nothing.
    for answer in [json!({"items": [], "count": 0}), json!({}), json!("text")] {
        let error = failure(&act("children", "json", answer), 1);
        let problem = "`children` is done for the scope a, but the service answered with something";
        assert!(error.contains(problem), "{error}");
    }
}

#[test]
fn an_action_that_answers_with_a_list_instead_of_its_item_fails() {
    let world = World::new(1);
    let list = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
    let app = json!({"app_id": "x", "title": "web"});
    world.expect(list("1"), 200, json!({"data": [app]}));
    world.expect(list("2"), 200, json!({"data": []}));
    world.expect(Expect::post("/apps/web").any_body(), 200, json!([app]));
    let error = failure(&world.run(&args("airs apps ping x", &[])), 1);
    assert!(error.contains("`ping` is done"), "{error}");
    world.done();
}

#[test]
fn an_action_can_say_what_it_will_do() {
    let world = World::new(5);
    let app = json!({"app_id": 7, "title": "web", "queue": "jobs"});
    let list = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
    world.expect(list("1").times(4), 200, json!({"data": [app]}));
    world.expect(list("2").times(4), 200, json!({"data": []}));
    let words = |more| args("airs apps detach 7", more);

    // It fails before it asks, and for a dry run too.
    for more in [&["--from", "other"][..], &["--from", "other", "--dry-run"]] {
        let error = failure(&world.run(&words(more)), 1);
        assert!(error.contains("no such queue"), "{error}");
    }
    let run = world.run(&words(&["--from", "jobs", "--dry-run"]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let status = run.stderr_text();
    assert!(
        status.contains("would detach the queue jobs from the app"),
        "{status}"
    );
    world.expect(Expect::post("/apps/web").any_body(), 200, json!({}));
    let run = world.answer(&words(&["--from", "jobs"]), "y\n");
    assert_eq!(run.code(), Some(0));
    let shown = run.stdout_text();
    assert!(
        shown.contains("Detach the queue jobs from the app"),
        "{shown}"
    );
    world.done();
}
