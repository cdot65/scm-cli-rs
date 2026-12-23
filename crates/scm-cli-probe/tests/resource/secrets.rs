//! What a change does to the secrets that it was not given.

use super::*;

/// Runs a change of the settings with this file, which the service gets as `sent`, or which fails.
fn settings(verb: &str, there: &Value, file: &Value, sent: Option<Value>) -> String {
    let world = World::new(1);
    world.expect(Expect::get("/settings"), 200, there.clone());
    let is_sent = sent.is_some();
    if let Some(sent) = sent {
        world.expect_empty(Expect::put("/settings").json(sent));
    }
    let words = format!("sase deployment settings {verb} --file -");
    let run = world.run_with(&args(&words, &[]), &file.to_string());
    let error = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(i32::from(!is_sent)), "{file}: {error}");
    world.done();
    error
}

#[test]
fn a_secret_in_a_list_is_not_lost_without_a_word() {
    let key = "s3cret-one";
    let there = json!({"timeout": 5, "servers": [{"host": "a", "key": key}, {"host": "b"}]});
    for verb in ["import", "replace"] {
        // The export with the field removed, also at another position.
        for servers in [
            json!([{"host": "a"}, {"host": "b"}]),
            json!([{"host": "b"}, {"host": "a"}]),
            json!([{"host": "b"}, {"host": "b"}]),
        ] {
            let file = json!({"timeout": 6, "servers": servers});
            let error = settings(verb, &there, &file, None);
            assert!(error.contains("`servers.*.key`"), "{error}");
        }
        // What has a secret, what never had one, what is null and what is gone.
        for servers in [
            json!([{"host": "b"}, {"host": "a", "key": key}]),
            json!([{"host": "a", "key": null}]),
            json!([]),
        ] {
            let file = json!({"timeout": 6, "servers": servers});
            settings(verb, &there, &file, Some(file.clone()));
        }
    }
    let sent = json!({"timeout": 6, "servers": there["servers"]});
    settings("import", &there, &json!({"timeout": 6}), Some(sent));
}

#[test]
fn every_secret_that_the_api_would_lose_has_to_be_given() {
    let there = json!({
        "timeout": 5, "headers": {"a": {"value": "****"}, "b": {"x": 1, "value": "****"}},
    });
    for file in [
        json!({"timeout": 6}),
        json!({"headers": {"a": {"value": "new-s3cret"}}}),
    ] {
        let error = settings("import", &there, &file, None);
        assert!(error.contains("`headers.*.value`"), "{error}");
    }
    let file = json!({"headers": {"a": {"value": "new-s3cret"}, "b": {"value": null}}});
    let sent = json!({
        "timeout": 5, "headers": {"a": {"value": "new-s3cret"}, "b": {"x": 1, "value": null}},
    });
    settings("import", &there, &file, Some(sent));

    // The service says nothing about the secret.
    let there = json!({"timeout": 5, "headers": {"a": {"name": "x"}}});
    let file = json!({"headers": {"a": {"name": "y"}}});
    let error = settings("replace", &there, &file, None);
    assert!(error.contains("`headers.*.value`"), "{error}");
    let file = json!({"headers": {"a": {"name": "y", "value": "new-s3cret"}}});
    settings("replace", &there, &file, Some(file.clone()));

    // No headers, so no secret.
    let file = json!({"timeout": 6});
    settings("import", &json!({"timeout": 5}), &file, Some(file.clone()));
}

#[test]
fn masks_are_not_sent_back_with_a_part_that_changes() {
    let world = World::new(1);
    let there = json!({
        "app_id": "x", "title": "web", "headers": {"a": {"value": "****", "note": "n"}},
    });
    let list = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
    world.expect(list("1"), 200, json!({"data": [there]}));
    world.expect(list("2"), 200, json!({"data": []}));
    world.expect(Expect::get("/apps/x"), 200, there.clone());
    let sent = json!({"headers": {"a": {"note": "new"}, "b": {"value": "new-s3cret"}}});
    world.expect(Expect::patch("/apps/x").json(sent), 200, there);
    let file = json!({
        "title": "web", "headers": {"a": {"note": "new"}, "b": {"value": "new-s3cret"}},
    });
    let run = world.run_with(
        &args("airs apps import --output json --file -", &[]),
        &file.to_string(),
    );
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

#[test]
fn a_secret_that_the_service_makes_is_hidden_and_mentioned() {
    let world = World::new(2);
    let made = json!({"app_id": "x", "title": "web", "api_key": "made-s3cret"});
    world.expect(Expect::post("/apps").any_body().times(2), 201, made);
    let run = world.run(&args("airs apps create --name web --output json", &[]));
    assert_eq!(data(&run)["api_key"], "[redacted]");
    let status = run.stderr_text();
    assert!(status.contains("made `api_key` itself"), "{status}");
    let path = world.file("key", "made-s3cret");
    let more = ["--api-key-file", &*path];
    let run = world.run(&args("airs apps create --name web", &more));
    assert_eq!(run.code(), Some(0));
    assert!(!run.stderr_text().contains("itself"));
    world.done();
}

/// An account with secrets that the description does not name, one that it says is none, and names
/// that only have such a word in them.
fn undeclared() -> Value {
    json!({
        "id": "7", "name": "ci", "sample_token": "abc-shown", "token_url": "https://a.example",
        "secret_name": "vault-shown", "public_key": "pub-shown", "key_id": "id-shown",
        "apiKey": "new-s3cret-1", "auth": [{"pre_shared_key": {"key": "new-s3cret-2"}}],
        "note": "it is new-s3cret-1",
    })
}

fn there(world: &World, item: &Value, times: usize) {
    world.expect(Expect::get("/accounts").times(times), 200, json!([item]));
    world.expect(Expect::get("/accounts/7").times(times), 200, item.clone());
}

#[test]
fn a_secret_that_nobody_declared_is_hidden_by_its_name() {
    let world = World::new(3);
    world.expect(
        Expect::get("/accounts").times(3),
        200,
        json!([undeclared()]),
    );
    world.expect(Expect::get("/accounts/7"), 200, undeclared());
    for words in ["get 7", "list", "export"] {
        let run = world.run(&args(&format!("iam accounts {words} --output json"), &[]));
        let shown = data(&run);
        let item = shown.get(0).unwrap_or(&shown);
        assert_eq!(item["apiKey"], "[redacted]", "{words}");
        assert_eq!(item["auth"][0]["pre_shared_key"]["key"], "[redacted]");
        assert_eq!(item["note"], "it is [redacted]");
        for field in [
            "sample_token",
            "token_url",
            "secret_name",
            "public_key",
            "key_id",
        ] {
            assert_eq!(item[field], undeclared()[field], "{words}");
        }
        let status = run.stderr_text();
        assert!(!status.contains("new-s3cret"), "{status}");
    }
    world.done();
}

#[test]
fn a_secret_that_nobody_declared_is_not_in_a_trace() {
    let world = World::new(1);
    // The action has the name in its path.
    let app = json!({"app_id": "x", "title": "new-s3cret-1", "access_token": "new-s3cret-1"});
    let list = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
    world.expect(list("1"), 200, json!({"data": [app]}));
    world.expect(list("2"), 200, json!({"data": []}));
    world.expect(
        Expect::post("/apps/new-s3cret-1").any_body(),
        200,
        json!({}),
    );
    // Without a question, so that it is one run of the network.
    let run = world.run(&args("airs apps ping x --debug", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let status = run.stderr_text();
    assert!(!status.contains("new-s3cret"), "{status}");
    let path = status
        .lines()
        .find_map(|line| line.strip_prefix("debug trace: "))
        .unwrap();
    let trace = fs::read_to_string(path).unwrap();
    assert!(trace.contains("/apps/[redacted]"), "{trace}");
    assert!(!trace.contains("new-s3cret"), "{trace}");
    world.done();
}

#[test]
fn a_hidden_value_is_refused_in_a_file_and_never_sent_back() {
    let world = World::new(1);
    let mut file = undeclared();
    file["apiKey"] = "[redacted]".into();
    for verb in ["import", "replace 7", "create --secret-output /nowhere/x"] {
        let words = format!("iam accounts {verb} --file -");
        let error = failure(&world.run_with(&args(&words, &[]), &file.to_string()), 1);
        assert!(error.contains("`apiKey` is `[redacted]`"), "{error}");
    }

    // What the service gives goes back as it is.
    there(&world, &undeclared(), 1);
    let mut sent = undeclared();
    sent["note"] = "changed".into();
    sent.as_object_mut().unwrap().remove("id");
    sent.as_object_mut().unwrap().remove("name");
    world.expect(Expect::put("/accounts/7").json(sent), 200, json!({}));
    let update = "iam accounts update 7 --note changed --output json";
    let shown = data(&world.run(&args(update, &[])));
    assert_eq!(shown["apiKey"], "[redacted]");
    world.done();
}

#[test]
fn a_masked_value_that_nobody_declared_is_not_sent_back() {
    for mask in ["****", "sk-****12", "[REDACTED]", "•••"] {
        let world = World::new(4);
        let item = json!({"id": "7", "name": "ci", "note": "a", "api_key": mask});
        there(&world, &item, 4);
        let update = "iam accounts update 7 --note b";
        let error = failure(&world.run(&args(update, &[])), 1);
        assert!(error.contains("would lose `api_key`"), "{error}");
        let error = failure(
            &world.run_with(
                &args("iam accounts replace 7 --file -", &[]),
                &json!({"name": "ci", "note": "b"}).to_string(),
            ),
            1,
        );
        assert!(error.contains("no `api_key`"), "{error}");

        // The user can give it again, or say that there is none.
        for key in [json!("new-s3cret-3"), Value::Null] {
            let file = json!({"name": "ci", "note": "b", "api_key": key});
            let sent = json!({"note": "b", "api_key": key});
            world.expect(Expect::put("/accounts/7").json(sent), 200, json!({}));
            let words = args("iam accounts replace 7 --file -", &[]);
            let run = world.run_with(&words, &file.to_string());
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            assert!(!run.stdout_text().contains("new-s3cret"));
        }
        world.done();
    }
}

#[test]
fn a_new_secret_that_nobody_declared_is_mentioned() {
    let world = World::new(1);
    let made = json!({"app_id": "x", "title": "web", "webhook_token": "made-s3cret"});
    world.expect(Expect::post("/apps").any_body(), 201, made);
    let run = world.run(&args("airs apps create --name web --output json", &[]));
    assert_eq!(data(&run)["webhook_token"], "[redacted]");
    let status = run.stderr_text();
    assert!(status.contains("made `webhook_token` itself"), "{status}");
    world.done();
}

#[test]
fn a_mask_in_a_file_is_not_taken_for_the_secret() {
    let world = World::new(0);
    for (words, file, field) in [
        (
            "sase deployment settings replace",
            json!({"psk": "********", "timeout": 5}),
            "psk",
        ),
        (
            "sase deployment settings import",
            json!({"psk": "********"}),
            "psk",
        ),
        (
            "sase deployment settings import",
            json!({"api_token": "sk-****12"}),
            "api_token",
        ),
        (
            "sase deployment settings import",
            json!({"headers": {"a": {"value": "****"}}}),
            "headers.a.value",
        ),
        (
            "iam scopes replace web",
            json!({"name": "web", "token": "********"}),
            "token",
        ),
        (
            "iam scopes create",
            json!({"name": "web", "token": "********"}),
            "token",
        ),
        (
            "iam scopes import",
            json!([{"name": "web", "token": "[REDACTED]"}]),
            "token",
        ),
    ] {
        let words = args(words, &["--file", "-"]);
        let error = failure(&world.run_with(&words, &file.to_string()), 1);
        assert!(
            error.contains(&format!("`{field}` has a mask")),
            "{file}: {error}"
        );
    }
    world.done();

    // A mask that is not a secret, or that is never sent, does no harm.
    let there = json!({"timeout": 5});
    let file = json!({"timeout": 5, "note": "****"});
    settings("replace", &there, &file, Some(file.clone()));
}

#[test]
fn a_secret_that_is_a_number_or_very_long_is_hidden_everywhere() {
    let long = "s3cret-".repeat(3000);
    for (secret, text) in [(json!(1_234_567_890), "1234567890"), (json!(long), &*long)] {
        let world = World::new(1);
        let made = json!({
            "id": "7", "name": "ci", "login": {"client_secret": secret},
            "note": format!("your secret is {text}"),
        });
        world.expect(Expect::post("/accounts").any_body(), 201, made);
        let path = world.path("secret");
        let create = "iam accounts create --name ci --kind a --output json";
        let more = ["--secret-output", path.to_str().unwrap()];
        let run = world.run(&args(create, &more));
        assert_eq!(data(&run)["note"], "your secret is [redacted]");
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        world.done();
    }
}

/// Settings with a value that is a secret only if what is beside it does not say that it is plain, and with
/// a drawer in which only one name is known.
fn conditional() -> Value {
    json!({
        "timeout": 5,
        "variables": [
            {"key": "a", "kind": "PLAIN", "value": "north-quay"},
            {"key": "b", "kind": "SECRET", "value": "s3cret-kind"},
            {"key": "c", "kind": "NEWER", "value": "unkn0wn-kind"},
            {"key": "d", "value": "with0ut-kind"},
            {"key": "e", "kind": "PLAIN", "value": "nor***"},
            {"key": "f", "kind": "SECRET", "value": null},
        ],
        "drawer": {"label": "spoons", "lining": {"deep": ["felt", "ab***"]}, "other": "0ther-thing"},
        "note": "s3cret-kind, unkn0wn-kind, with0ut-kind, 0ther-thing, north-quay",
    })
}

#[test]
fn a_secret_can_depend_on_what_is_beside_it() {
    let world = World::new(1);
    world.expect(Expect::get("/settings"), 200, conditional());
    let words = args("sase deployment settings get --output json", &[]);
    let hidden = "[redacted]";
    let mut shown = conditional();
    for index in 1..5 {
        shown["variables"][index]["value"] = hidden.into();
    }
    shown["drawer"]["other"] = hidden.into();
    // Only the text with the mask, however deep it is.
    shown["drawer"]["lining"]["deep"][1] = hidden.into();
    shown["note"] = json!("[redacted], [redacted], [redacted], [redacted], north-quay");
    assert_eq!(data(&world.run(&words)), shown);
    world.done();
}

#[test]
fn a_change_loses_no_secret_that_depends_on_its_neighbour() {
    let mut there = json!({"timeout": 5, "drawer": {"label": "spoons"}});
    there["variables"] = json!([
        {"key": "a", "kind": "PLAIN", "value": "north-quay"},
        {"key": "b", "kind": "SECRET", "value": "s3cret-kind"},
    ]);
    // Without its value, a plain variable loses no secret, and the other one does.
    let mut file = there.clone();
    file["variables"][0] = json!({"key": "a", "kind": "PLAIN"});
    settings("import", &there, &file, Some(file.clone()));
    file["variables"][1] = json!({"key": "b", "kind": "SECRET"});
    let error = settings("import", &there, &file, None);
    assert!(error.contains("`variables.*.value`"), "{error}");

    // The service gives a mask, which never goes back.
    there["variables"][1]["value"] = "****".into();
    let error = settings("import", &there, &json!({"timeout": 6}), None);
    assert!(error.contains("`variables.*.value`"), "{error}");
    there["variables"][1]["value"] = "s3cret-kind".into();
    there["drawer"]["lining"] = json!({"deep": ["ab***"]});
    let error = settings("import", &there, &json!({"timeout": 6}), None);
    assert!(error.contains("`drawer.lining.deep.*`"), "{error}");
}

#[test]
fn neither_kind_of_mark_is_taken_from_a_file() {
    let world = World::new(0);
    for (file, field) in [
        (
            json!({"variables": [{"kind": "PLAIN", "value": "no***"}]}),
            "variables.*.value",
        ),
        (
            json!({"variables": [{"kind": "SECRET", "value": "****"}]}),
            "variables.*.value",
        ),
        (
            json!({"drawer": {"lining": {"deep": "ab***"}}}),
            "drawer.lining.deep",
        ),
        (
            json!({"drawer": {"lining": {"deep": "[redacted]"}}}),
            "drawer.lining.deep",
        ),
    ] {
        let words = args("sase deployment settings import --file -", &[]);
        let error = failure(&world.run_with(&words, &file.to_string()), 1);
        assert!(error.contains(&format!("`{field}`")), "{file}: {error}");
    }
    world.done();
}

/// Names that the service or the user makes up can have ordinary words under them.
#[test]
fn an_ordinary_word_under_a_free_name_is_hidden_only_there() {
    let world = World::new(1);
    let there = json!({
        "drawer": {
            "Content-Type": "application/json", "grant_type": "password", "stage": "prod",
            "Authorization": "Bearer t0ken-of-the-drawer", "x-token": "short",
        },
        "note": "application/json, password, prod, t0ken-of-the-drawer, short",
    });
    world.expect(Expect::get("/settings"), 200, there);
    let words = args("sase deployment settings get --output json", &[]);
    let shown = data(&world.run(&words));
    assert_eq!(
        shown["note"],
        "application/json, password, prod, [redacted], [redacted]"
    );
    let drawer = shown["drawer"].as_object().unwrap();
    assert!(
        drawer.values().all(|value| value == "[redacted]"),
        "{shown}"
    );
    world.done();
}
