//! `create`, `update` and `replace`.

use super::*;

const CREATE: &str = "firewalls objects addresses create --output json";
const UPDATE: &str = "firewalls objects addresses update --output json";
const REPLACE: &str = "firewalls objects addresses replace --output json";

fn one(number: u32) -> Expect {
    Expect::get(format!("/addresses/{}", uuid(number)))
}

fn put(number: u32) -> Expect {
    Expect::put(format!("/addresses/{}", uuid(number)))
}

#[test]
fn create_sends_what_the_flags_say() {
    let world = World::new(1);
    let body = json!({
        "name": "web", "folder": "Texas", "fqdn": "a.example", "tag": ["x", "y"],
        "owner": {"team": "net"}, "ip_netmask": null,
    });
    world.expect(
        Expect::post("/addresses").json(body),
        201,
        address(1, "web"),
    );
    let more = [
        "--folder",
        "Texas",
        "--name",
        "web",
        "--fqdn",
        "a.example",
        "--tag",
        "x",
        "--tag",
        "y",
        "--team",
        "net",
    ];
    let run = world.run(&args(CREATE, &more));
    assert_eq!(data(&run)["id"], uuid(1));
    assert!(run.stderr_text().contains("created the address web"));
    world.done();
}

#[test]
fn create_takes_a_file_or_standard_input() {
    let world = World::new(2);
    // An exported item: its ID and version are not for a new one, and an unknown field stays.
    let text = format!(
        "id: {}\nname: web\nfolder: Texas\nfqdn: a.example\nrevision: 3\nnew: [1]\n",
        uuid(1)
    );
    let body = json!({
        "name": "web", "folder": "Texas", "fqdn": "a.example", "new": [1], "tag": null,
        "ip_netmask": null, "owner": null,
    });
    world.expect(
        Expect::post("/addresses").json(body).times(2),
        201,
        address(2, "web"),
    );
    let path = world.file("web.yaml", &text);
    data(&world.run(&args(CREATE, &["--file", &path])));
    data(&world.run_with(&args(CREATE, &["--file", "-", "--folder", "Texas"]), &text));
    world.done();
}

#[test]
fn create_says_what_is_missing_or_wrong() {
    let world = World::new(0);
    for (more, code, named) in [
        (&["--name", "a", "--fqdn", "b"][..], 2, "--folder"),
        (&["--folder", "a", "--fqdn", "b"], 2, "--name"),
        (&["--folder", "a", "--name", "b"], 2, "--fqdn"),
        (
            &[
                "--folder",
                "a",
                "--name",
                "b",
                "--fqdn",
                "c",
                "--ip-netmask",
                "d",
            ],
            2,
            "--ip-netmask",
        ),
        (&["--file", "-", "--name", "a"], 2, "--file"),
    ] {
        let error = failure(&world.run(&args(CREATE, more)), code);
        assert!(error.contains(named), "{more:?}: {error}");
    }
    for (text, problem) in [
        ("name: a\nfqdn: b\n", "where it lives"),
        ("name: a\nfqdn: b\nfolder: Other\n", "another container"),
        ("folder: Texas\nfqdn: b\n", "`name` is required"),
        (
            "folder: Texas\nname: a\n",
            "exactly one of `ip_netmask`, `fqdn`",
        ),
        (
            "folder: Texas\nname: a\nfqdn: b\nip_netmask: c\n",
            "exactly one of",
        ),
        ("folder: Texas\nname: a\nfqdn: 5\n", "`fqdn` must be text"),
        (
            "folder: Texas\nname: a\nfqdn: b\ntag: x\n",
            "`tag` must be a list of texts",
        ),
        ("- name: a\n- name: b\n", "exactly one item"),
        ("name: a\n---\nname: b\n", "exactly one item"),
        ("", "exactly one item"),
        ("name: a\nname: b\n", "same field twice at line 2"),
    ] {
        let mut more = vec!["--file", "-"];
        if problem != "where it lives" {
            more.extend(TEXAS);
        }
        let error = failure(&world.run_with(&args(CREATE, &more), text), 1);
        assert!(error.contains(problem), "{text}: {error}");
    }
    world.done();
}

#[test]
fn a_change_that_fails_is_sent_once() {
    let world = World::new(1);
    world.expect(Expect::post("/addresses").any_body(), 503, json!({}));
    let more = ["--folder", "Texas", "--name", "web", "--fqdn", "a.example"];
    failure(&world.run(&args(CREATE, &more)), 1);
    world.done();
}

#[test]
fn a_dry_run_shows_the_result_and_sends_nothing() {
    let world = World::new(2);
    let more = [
        "--folder",
        "Texas",
        "--name",
        "web",
        "--fqdn",
        "a.example",
        "--dry-run",
    ];
    // Creating asks the service nothing, so there is no sign-in either.
    let run = world.run(&args(CREATE, &more));
    assert_eq!(data(&run)["fqdn"], "a.example");
    assert!(
        run.stderr_text()
            .contains("dry run: would create the address web")
    );

    world.expect(one(1).times(2), 200, address(1, "web"));
    let run = world.run(&args(
        UPDATE,
        &[&uuid(1), "--fqdn", "b.example", "--dry-run"],
    ));
    let shown = data(&run);
    assert_eq!(
        (&shown["fqdn"], &shown["ip_netmask"]),
        (&json!("b.example"), &Value::Null)
    );
    assert!(run.stderr_text().contains("would update the address web"));

    let path = world.file("web.yaml", "name: new\nfqdn: c.example\n");
    let run = world.run(&args(REPLACE, &[&uuid(1), "--file", &path, "--dry-run"]));
    assert_eq!(data(&run)["name"], "new");
    assert!(run.stderr_text().contains("would replace the address web"));
    world.done();
}

#[test]
fn update_keeps_every_field_it_was_not_given() {
    let world = World::new(1);
    let mut there = address(1, "web");
    there["owner"] = json!({"team": "net", "since": 2020});
    there["unknown"] = json!({"deep": [1, {"x": null}]});
    world.expect(one(1), 200, there);
    let sent = json!({
        "name": "web", "folder": "Texas", "ip_netmask": "192.0.2.1/32", "fqdn": null, "tag": null,
        "owner": {"team": "ops", "since": 2020}, "unknown": {"deep": [1, {"x": null}]},
        "revision": 1,
    });
    world.expect(put(1).json(sent), 200, address(2, "web"));
    let run = world.run(&args(UPDATE, &[&uuid(1), "--team", "ops"]));
    assert_eq!(data(&run)["revision"], 2);
    world.done();
}

#[test]
fn one_field_of_a_group_takes_the_place_of_the_other() {
    let world = World::new(1);
    world.expect(one(1), 200, address(1, "web"));
    let sent = json!({
        "name": "new", "folder": "Texas", "ip_netmask": null, "fqdn": "a.example", "tag": null,
        "owner": null, "revision": 1,
    });
    world.expect(put(1).json(sent), 200, address(2, "new"));
    let more = [&uuid(1), "--fqdn", "a.example", "--name", "new"];
    data(&world.run(&args(UPDATE, &more)));
    world.done();
}

#[test]
fn a_value_that_scm_does_not_know_stays_when_another_field_changes() {
    let world = World::new(1);
    let there = json!({
        "app_id": "x", "title": "web", "mode": "monitor", "note": "it says [redacted]",
    });
    let list = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
    world.expect(list("1"), 200, json!({"data": [there]}));
    world.expect(list("2"), 200, json!({"data": []}));
    world.expect(Expect::get("/apps/x"), 200, there.clone());
    let request = Expect::patch("/apps/x").json(json!({"title": "new"}));
    world.expect(request, 200, there);
    let run = world.run(&args("airs apps update web --name new", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn a_hidden_secret_is_not_saved_as_text() {
    let world = World::new(0);
    let more = [&*uuid(1), "--team", "[redacted]"];
    let error = failure(&world.run(&args(UPDATE, &more)), 1);
    assert!(error.contains("put in the secret"), "{error}");
    world.done();
}

#[test]
fn a_name_cannot_be_empty() {
    let world = World::new(0);
    for command in [
        args(UPDATE, &[&uuid(1), "--name", ""]),
        args(CREATE, &["--folder", "Texas", "--fqdn", "a", "--name", ""]),
    ] {
        let error = failure(&world.run(&command), 2);
        assert!(error.contains("value for `--name <NAME>`"), "{error}");
    }
    world.done();
}

#[test]
fn an_update_without_a_change_sends_nothing() {
    let world = World::new(1);
    world.expect(one(1), 200, address(1, "web"));
    let run = world.run(&args(UPDATE, &[&uuid(1), "--name", "web"]));
    data(&run);
    assert!(run.stderr_text().contains("nothing changed"));
    let error = failure(&world.run(&args(UPDATE, &[&uuid(1)])), 2);
    assert!(error.contains("nothing to change"), "{error}");
    world.done();
}

#[test]
fn a_change_by_somebody_else_is_not_overwritten() {
    for status in [409, 412] {
        let world = World::new(1);
        world.expect(one(1), 200, address(1, "web"));
        world.expect(put(1).any_body(), status, json!({}));
        let error = failure(&world.run(&args(UPDATE, &[&uuid(1), "--team", "ops"])), 1);
        assert!(error.contains("somebody else changed"), "{error}");
        world.done();
    }
    // The file was exported before the item changed.
    let world = World::new(1);
    world.expect(one(5), 200, address(5, "web"));
    let path = world.file("web.yaml", "name: web\nfqdn: a.example\nrevision: 4\n");
    let error = failure(&world.run(&args(REPLACE, &[&uuid(5), "--file", &path])), 1);
    assert!(error.contains("somebody else changed"), "{error}");
    world.done();
}

#[test]
fn replace_forgets_what_the_file_leaves_out() {
    let world = World::new(4);
    let mut there = address(1, "web");
    there["unknown"] = json!(1);
    world.expect(one(1).times(4), 200, there);
    let sent = json!({
        "name": "web", "folder": "Texas", "fqdn": "a.example", "ip_netmask": null, "tag": null,
        "owner": null, "revision": 1,
    });
    world.expect(put(1).json(sent), 200, address(2, "web"));
    let run = world.run_with(
        &args(REPLACE, &[&uuid(1), "--file", "-"]),
        "{\"name\": \"web\", \"fqdn\": \"a.example\"}",
    );
    data(&run);
    for (text, problem) in [
        ("name: a\nfqdn: b\nfolder: Other\n", "another `folder`"),
        ("name: a\nfqdn: b\nsnippet: Texas\n", "another `snippet`"),
        (
            &*format!("name: a\nfqdn: b\nid: {}\n", uuid(2)),
            "another item",
        ),
    ] {
        let run = world.run_with(&args(REPLACE, &[&uuid(1), "--file", "-"]), text);
        let error = failure(&run, 1);
        assert!(error.contains(problem), "{error}");
    }
    world.done();
}

#[test]
fn an_api_that_takes_changes_gets_only_those() {
    let world = World::new(2);
    let there = json!({
        "app_id": "x", "title": "web", "mode": "alert", "created_at": "2020",
        "headers": {"a": {"value": "****"}}, "api_key": "****",
    });
    let lists = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
    world.expect(
        lists("1").times(2),
        200,
        json!({"data": [{"app_id": "x", "title": "web"}]}),
    );
    world.expect(lists("2").times(2), 200, json!({"data": []}));
    world.expect(Expect::get("/apps/x").times(2), 200, there.clone());
    world.expect(
        Expect::patch("/apps/x").json(json!({"mode": "block"})),
        200,
        there.clone(),
    );
    let run = world.run(&args(
        "airs apps update web --mode block --output json",
        &[],
    ));
    assert_eq!(data(&run)["api_key"], "[redacted]");

    let sent = json!({"api_key": "typed-s3cret"});
    world.expect(Expect::patch("/apps/x").json(sent), 200, there);
    let run = world.run_with(
        &args("airs apps update web --api-key-stdin --output json", &[]),
        "typed-s3cret\n",
    );
    data(&run);
    assert!(!run.stderr_text().contains("typed-s3cret"));
    world.done();
}

#[test]
fn changes_have_the_version_and_empty_the_field_that_was_replaced() {
    let world = World::new(1);
    let there =
        json!({"app_id": "x", "title": "web", "meta": {"etag": "v1"}, "url": "a", "note": "n"});
    let list = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
    world.expect(list("1"), 200, json!({"data": [there]}));
    world.expect(list("2"), 200, json!({"data": []}));
    world.expect(Expect::get("/apps/x"), 200, there.clone());
    let sent = json!({"meta": {"etag": "v1"}, "url": null, "queue": "q"});
    world.expect(Expect::patch("/apps/x").json(sent), 200, there);
    let run = world.run(&args("airs apps update web --queue q", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn a_secret_that_the_api_would_lose_has_to_be_given_again() {
    let world = World::new(3);
    let there = json!({"name": "s", "description": "old"});
    world.expect(Expect::get("/scopes/s").times(3), 200, there.clone());
    let more = ["s", "--description", "new"];
    let update = args("iam scopes update --output json", &more);
    let error = failure(&world.run(&update), 1);
    assert!(error.contains("--token-stdin"), "{error}");

    let path = world.file("token", "typed-s3cret\n");
    let sent = json!({"name": "s", "description": "new", "token": "typed-s3cret"});
    world.expect(Expect::put("/scopes/s").json(sent), 200, there);
    let mut with_token = update.clone();
    with_token.extend(["--token-file", &path]);
    let run = world.run(&with_token);
    data(&run);

    let run = world.run_with(&args("iam scopes replace s --file -", &[]), "name: s\n");
    let error = failure(&run, 1);
    assert!(error.contains("would lose"), "{error}");
    world.done();
}

#[test]
fn a_secret_that_the_api_returns_is_sent_back() {
    let world = World::new(4);
    let there = json!({"timeout": 5, "logging": true, "psk": "hunter2-s3cret"});
    world.expect(Expect::get("/settings").times(2), 200, there);
    let sent = json!({"timeout": 6, "logging": false, "psk": "hunter2-s3cret"});
    world.expect_empty(Expect::put("/settings").json(sent));
    let update = "sase deployment settings update --timeout 6 --logging false --output json";
    let run = world.run(&args(update, &[]));
    // The API answers with nothing, so this is what was sent.
    assert_eq!(
        data(&run),
        json!({"timeout": 6, "logging": false, "psk": "[redacted]"})
    );

    let replace = args("sase deployment settings replace --file -", &[]);
    let error = failure(&world.run_with(&replace, "timeout: 6\n"), 1);
    assert!(
        error.contains("`psk`, a secret that the item would lose"),
        "{error}"
    );

    // It does not give the secret back after all.
    world.expect(
        Expect::get("/settings"),
        200,
        json!({"timeout": 5, "psk": "********"}),
    );
    failure(&world.run(&args(update, &[])), 1);

    world.expect(Expect::get("/settings"), 200, json!({"timeout": 5}));
    world.expect_empty(Expect::put("/settings").json(json!({"timeout": 6, "logging": false})));
    data(&world.run(&args(update, &[])));
    world.done();
}

#[test]
fn a_missing_secret_is_asked_for_last() {
    let world = World::new(1);
    let sent = json!({"name": "s", "token": "typed-s3cret"});
    world.expect(
        Expect::post("/scopes").json(sent),
        201,
        json!({"name": "s"}),
    );
    let run = world.answer(&args("iam scopes create --name s", &[]), "typed-s3cret\n");
    let shown = run.stdout_text();
    assert_eq!(run.code(), Some(0), "{shown}");
    assert!(
        shown.contains("Token: ") && !shown.contains("typed-s3cret"),
        "{shown}"
    );
    world.done();
}

#[test]
fn a_definition_is_not_read_from_a_terminal() {
    let world = World::new(0);
    let run = world.answer(&args(CREATE, &["--file", "-", "--folder", "Texas"]), "");
    assert_eq!(run.code(), Some(1));
    assert!(
        run.stdout_text().contains("terminal"),
        "{}",
        run.stdout_text()
    );
    world.done();
}

/// YAML reads `1.10` as the number 1.1, which is the name of another item.
#[test]
fn a_name_in_a_file_has_to_be_text() {
    let world = World::new(0);
    for (words, file, field) in [
        ("iam accounts import", "{name: 1.10, note: a}", "name"),
        (
            "iam accounts create --dry-run",
            "{name: 007, kind: a}",
            "name",
        ),
        ("iam accounts replace 7", "{name: 12}", "name"),
        (
            "firewalls objects addresses create",
            "{name: a, folder: 1.10, fqdn: b}",
            "folder",
        ),
        ("iam accounts import", "{name: a, id: 1.10}", "id"),
    ] {
        let error = failure(&world.run_with(&args(words, &["--file", "-"]), file), 1);
        let problem = format!("`{field}` must be text");
        assert!(error.contains(&problem), "{file}: {error}");
    }
    world.done();

    let world = World::new(1);
    let there = json!([{"id": 7, "name": "1.10", "note": "a"}]);
    world.expect(Expect::get("/accounts"), 200, there);
    let file = "{id: 7, name: '1.10', note: a}";
    let import = args("iam accounts import --output json --file -", &[]);
    assert_eq!(
        data(&world.run_with(&import, file))[0]["result"],
        "unchanged"
    );
    world.done();
}

/// The name and the kind of an account are set when it is created.
#[test]
fn what_only_create_sets_is_never_changed() {
    let there = json!({"id": "7", "name": "ci", "kind": "a", "note": "a"});
    let run = |words: &str, file: Value, sent: Option<Value>| {
        let world = World::new(1);
        if words == "import" {
            world.expect(Expect::get("/accounts"), 200, json!([there]));
            world.expect(Expect::get("/accounts/7"), 200, there.clone());
        } else {
            world.expect(Expect::get("/accounts/7"), 200, there.clone());
            world.expect(Expect::get("/accounts"), 200, json!([there]));
        }
        if let Some(sent) = sent {
            world.expect(Expect::put("/accounts/7").json(sent), 200, json!({}));
        }
        let words = format!("iam accounts {words} --file - --output json");
        let run = world.run_with(&args(&words, &[]), &file.to_string());
        world.done();
        run
    };
    for (words, file, field) in [
        ("import", json!({"name": "ci", "kind": "b"}), "kind"),
        ("import", json!({"name": "ci", "kind": null}), "kind"),
        ("replace 7", json!({"name": "ci", "kind": "b"}), "kind"),
        ("replace 7", json!({"name": "new", "note": "b"}), "name"),
    ] {
        let run = run(words, file, None);
        assert_eq!(run.code(), Some(1));
        let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
        let problem = format!("`{field}` is not what the item has, and only `create`");
        assert!(shown.contains(&problem), "{shown}");
    }
    for words in ["import", "replace 7"] {
        // Given or left out, the item keeps it.
        for file in [
            json!({"name": "ci", "note": "b"}),
            json!({"name": "ci", "kind": "a", "note": "b"}),
        ] {
            data(&run(words, file, Some(json!({"note": "b"}))));
        }
    }
    let sent = json!({"note": "b"});
    let shown = data(&run("replace 7", sent.clone(), Some(sent)));
    let whole = json!({"id": "7", "name": "ci", "kind": "a", "note": "b"});
    assert_eq!(shown, whole);

    let world = World::new(0);
    for flag in ["--name", "--kind"] {
        let update = args("iam accounts update 7", &[flag, "new"]);
        let error = failure(&world.run(&update), 2);
        assert!(error.contains("unexpected argument"), "{error}");
    }
    world.done();
}

/// The origin is not sent, so what looks like a secret in it is not lost, and a mask does no harm. A
/// field that is a secret is sent back, or the change is refused.
#[test]
fn what_only_create_sets_can_be_a_secret_or_have_one() {
    let run = |words: &str, there: Value, file: &str, sent: Option<Value>| {
        let world = World::new(1);
        world.expect(Expect::get("/accounts/7"), 200, there.clone());
        world.expect(Expect::get("/accounts"), 200, json!([there]));
        if let Some(sent) = sent {
            world.expect(Expect::put("/accounts/7").json(sent), 200, json!({}));
        }
        let run = world.run_with(&args(&format!("iam accounts {words}"), &[]), file);
        world.done();
        run
    };
    for origin in ["from-s3cret-1", "****"] {
        let there = json!({
            "id": "7", "name": "ci", "kind": "a", "note": "a", "origin": {"token": origin},
        });
        for words in ["replace 7 --file -", "update 7 --note b"] {
            let sent = json!({"note": "b"});
            let run = run(words, there.clone(), "{note: b}", Some(sent));
            assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
        }
    }

    let there = json!({"id": "7", "name": "ci", "kind": "a", "note": "a", "seed": "s3cret-seed"});
    let sent = json!({"note": "b", "seed": "s3cret-seed"});
    for (words, file) in [
        ("update 7 --note b", ""),
        ("replace 7 --file -", "{note: b, seed: s3cret-seed}"),
    ] {
        let run = run(words, there.clone(), file, Some(sent.clone()));
        assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
    }
    let error = failure(&run("replace 7 --file -", there, "{note: b}", None), 1);
    assert!(
        error.contains("no `seed`, a secret that the item would lose"),
        "{error}"
    );
}

#[test]
fn a_field_without_a_flag_is_shown_and_kept() {
    let world = World::new(2);
    let there = json!({"id": "7", "name": "ci", "kind": "a", "note": "x", "keys": [{"a": 1}]});
    world.expect(Expect::get("/accounts/7").times(2), 200, there.clone());
    world.expect(Expect::get("/accounts").times(2), 200, json!([there]));
    let run = world.run(&args("iam accounts get 7", &[]));
    assert!(
        run.stdout_text().contains(r#"[{"a":1}]"#),
        "{}",
        run.stdout_text()
    );
    let sent = json!({"note": "y", "keys": [{"a": 1}]});
    world.expect(Expect::put("/accounts/7").json(sent), 200, json!({}));
    let run = world.run(&args("iam accounts update 7 --note y", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// `kind` is required and `note` is not.
#[test]
fn a_required_text_and_a_new_name_are_not_blank() {
    let blank = ["", " ", " a", "a ", "a\tb"];
    let world = World::new(0);
    for dry_run in [&[][..], &["--dry-run"]] {
        for text in blank {
            let words = args("iam accounts create --secret-output secret", dry_run);
            for (given, field) in [
                (["--name", "new", "--kind", text], "kind"),
                (["--name", text, "--kind", "a"], "name"),
            ] {
                let run = world.run(&[&words[..], &given].concat());
                let error = run.stderr_text();
                // Clap refuses an empty name.
                let code = if field == "name" && text.is_empty() {
                    2
                } else {
                    1
                };
                assert_eq!(run.code(), Some(code), "{error}");
                assert!(error.contains(field), "{error}");
                let file = json!({"name": "new", "kind": "a", field: text}).to_string();
                let run = world.run_with(&[&words[..], &["--file", "-"]].concat(), &file);
                assert!(failure(&run, 1).contains(&format!("`{field}` ")));
            }
        }
    }
    // It can also be blank where it is changed.
    let run = world.run(&args(
        "firewalls objects addresses update 7 --folder Texas --ip-netmask",
        &[" "],
    ));
    assert!(failure(&run, 1).contains("`ip_netmask` must not be empty"));
    world.done();

    let world = World::new(1);
    let sent = json!({"name": "new", "kind": "a", "note": ""});
    let there = json!({"id": "7", "login": {"client_secret": "made-s3cret-1"}});
    world.expect(Expect::post("/accounts").json(sent), 200, there);
    let words = "iam accounts create --name new --kind a --secret-output secret --note";
    let run = world.run(&args(words, &[""]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// Nothing is sent, and a dry run says so too.
#[test]
fn a_body_that_the_description_refuses_is_not_sent() {
    let world = World::new(6);
    let there = json!({"id": "7", "name": "ci", "kind": "a", "note": "x", "lost": 1});
    world.expect(Expect::get("/accounts/7").times(4), 200, there.clone());
    world.expect(Expect::get("/accounts").times(6), 200, json!([there]));
    for dry_run in [&[][..], &["--dry-run"]] {
        let update = world.run(&args("iam accounts update 7 --note y", dry_run));
        let file = "{note: y, lost: 1}";
        let replace = args("iam accounts replace 7 --file -", dry_run);
        for run in [update, world.run_with(&replace, file)] {
            let error = failure(&run, 1);
            assert!(error.contains("`lost` would be lost"), "{error}");
        }
        let import = args("iam accounts import --file -", dry_run);
        let run = world.run_with(&import, "{name: ci, note: y}");
        assert_eq!(run.code(), Some(1));
        assert!(run.stdout_text().contains("would be lost"));
        let create = args(
            "iam accounts create --file - --secret-output secret",
            dry_run,
        );
        let run = world.run_with(&create, "{name: new, kind: a, lost: 1}");
        assert!(failure(&run, 1).contains("would be lost"));
    }
    world.done();
}

#[test]
fn only_the_help_of_create_and_of_update_ends_with_its_note() {
    let world = World::new(0);
    let help = |verb: &str| {
        let run = world.run(&["airs", "apps", verb, "--help"]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        run.stdout_text().into_owned()
    };
    let notes = [
        ("create", "A new app has no users yet."),
        ("update", "The users see a change on the next day."),
    ];
    for (verb, note) in notes {
        let own = help(verb);
        assert!(own.trim_end().ends_with(note), "{own}");
        for other in ["create", "update", "get", "delete", "import"] {
            assert!(other == verb || !help(other).contains(note), "{other}");
        }
    }
    world.done();
}

/// An app that the service shows with everything, and what it takes to find it by its ID.
fn expect_app(world: &World) -> Value {
    let there = json!({
        "app_id": "x", "title": "web", "mode": "alert", "created_at": "2020", "meta": {"etag": "v1"},
        "limits": {"calls": [1, 2], "users": [3]}, "url": "a",
    });
    let list = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
    world.expect(list("1"), 200, json!({"data": [there]}));
    world.expect(list("2"), 200, json!({"data": []}));
    world.expect(Expect::get("/apps/x"), 200, there.clone());
    there
}

/// What the file does not name stays, also inside an object.
#[test]
fn update_takes_the_changes_from_a_file() {
    let world = World::new(2);
    let words = "airs apps update web --file - --output json";
    let file = "mode: block\nlimits: {calls: []}\ncreated_at: '1999'\n";
    let mut result = expect_app(&world);
    result["mode"] = "block".into();
    result["limits"]["calls"] = json!([]);
    let dry = world.run_with(&args(words, &["--dry-run"]), file);
    assert_eq!(data(&dry), result);
    expect_app(&world);
    let sent = json!({
        "mode": "block", "limits": {"calls": [], "users": [3]}, "meta": {"etag": "v1"},
    });
    world.expect(Expect::patch("/apps/x").json(sent), 200, json!({}));
    assert_eq!(data(&world.run_with(&args(words, &[]), file)), result);
    world.done();
}

/// The file may have been made from the item as `get` showed it, or from another one.
#[test]
fn a_file_with_changes_is_for_this_item_and_this_version() {
    let words = args("airs apps update web --file -", &[]);
    for (file, problem) in [
        ("{app_id: y, mode: block}", "it is for another item"),
        ("{meta: {etag: v0}, mode: block}", "another `meta.etag`"),
    ] {
        let world = World::new(1);
        expect_app(&world);
        let error = failure(&world.run_with(&words, file), 1);
        assert!(error.contains(problem), "{error}");
        world.done();
    }
    let world = World::new(1);
    let whole = expect_app(&world).to_string();
    let same = world.run_with(&words, &whole);
    assert_eq!(same.code(), Some(0), "{}", same.stderr_text());
    assert!(same.stderr_text().contains("nothing changed"));
    world.done();
}

#[test]
fn a_file_with_changes_is_checked_before_anything_is_sent() {
    let world = World::new(0);
    let words = args("airs apps update web --file -", &[]);
    for (file, problem) in [
        ("{}", "nothing in the file can be changed"),
        (
            "{app_id: x, created_at: 1}",
            "nothing in the file can be changed",
        ),
        ("{mode: s3cret}", "`mode` must be one of alert, block"),
        ("[{mode: block}]", "exactly one item"),
        ("{api_key: '[redacted]'}", "`api_key`"),
    ] {
        let error = failure(&world.run_with(&words, file), 1);
        assert!(error.contains(problem), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
    for flag in ["--mode", "--name"] {
        let error = failure(
            &world.run_with(&args("airs apps update web --file -", &[flag, "block"]), ""),
            2,
        );
        assert!(error.contains("cannot be used"), "{error}");
    }
    let error = failure(&world.run(&args("airs apps update web", &[])), 2);
    assert!(error.contains("nothing to change"), "{error}");
    // Where `replace` takes a file, `update` has flags only.
    let error = failure(
        &world.run(&args("airs shelves update maps --file x", &[])),
        2,
    );
    assert!(error.contains("unexpected argument"), "{error}");
    world.done();
}
