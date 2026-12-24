//! `scm airs gateway configs`: how the AI Gateway routes, retries and caches, in one workspace.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, traced};

const PATH: &str = "/ai_gw/v2/configs";
const WEB: &str = "5e000000-0000-4000-8000-00000000000b";
const LAB: &str = "5e000000-0000-4000-8000-00000000000a";

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn path(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

/// Every request says in which workspace it acts.
fn in_web(expect: Expect) -> Expect {
    expect.query("workspace_id", WEB)
}

/// As the list has it, which leaves `config` out.
fn listed(number: usize, name: &str, slug: &str) -> Value {
    json!({
        "id": uuid(number), "name": name, "slug": slug, "organisation_id": uuid(900), "is_default": 0,
        "status": "active", "owner_id": uuid(901), "updated_by": uuid(901), "workspace_id": WEB,
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-02T10:00:00Z", "object": "config",
    })
}

/// What `scm` shows for a config that has this one.
fn shown(config: Value) -> Value {
    let mut item = listed(1, "Tideway", "tideway-1c");
    item["config"] = config;
    item["format"] = "json".into();
    item["type"] = "config".into();
    item["version_id"] = uuid(501).into();
    item
}

/// The same as the service has it, with `config` in a text.
fn sent(mut item: Value) -> Value {
    item["config"] = item["config"].to_string().into();
    item
}

fn plain() -> Value {
    json!({"strategy": {"mode": "fallback"}, "retry": {"attempts": 3, "on_status_codes": [429, 503]},
           "targets": [{"provider": "lumen"}, {"provider": "basalt", "weight": 0.25}]})
}

/// Secrets under names that the vendor uses, that look like one, and that say nothing.
fn secret() -> Value {
    json!({
        "api_key": "s3cret-top-1", "strategy": {"mode": "loadbalance"},
        "targets": [
            {"provider": "lumen", "api_key": "s3cret-lumen-2", "custom_headers": {"X-Quay": "s3cret-quay-3"}},
            {"provider": "basalt", "virtual_key": "s3cret-virtual-4",
             "vertex_service_account_json": {"type": "s3cret-type-5", "private_key": "s3cret-pem-6"}},
            {"targets": [{"provider": "slate", "berth": ["s3cret-berth-7"]}]},
        ],
    })
}

/// [`secret`] as `scm` shows it.
fn hidden() -> Value {
    const NOT_SHOWN: &str = "[redacted]";
    json!({
        "api_key": NOT_SHOWN, "strategy": {"mode": "loadbalance"},
        "targets": [
            {"provider": "lumen", "api_key": NOT_SHOWN, "custom_headers": {"X-Quay": NOT_SHOWN}},
            {"provider": "basalt", "virtual_key": NOT_SHOWN,
             "vertex_service_account_json": {"type": NOT_SHOWN, "private_key": NOT_SHOWN}},
            {"targets": [{"provider": "slate", "berth": [NOT_SHOWN]}]},
        ],
    })
}

/// Without them nobody can read how a config routes.
#[test]
fn names_of_targets_are_shown_unless_they_look_like_a_key() {
    let config = |name: &str, tier: &str| {
        json!({
            "strategy": {
                "mode": "conditional", "default": name,
                "conditions": [{"query": {"metadata.tier": {"$eq": tier}}, "then": name}],
            },
            "targets": [{"name": name, "provider": "lumen"}],
        })
    };
    for (name, expected) in [
        ("quick", "quick"),
        ("sk-1234567890abcdefghij0", "[redacted]"),
    ] {
        let world = world(1);
        found(&world, &shown(config(name, "s3cret-tier-8")));
        let run = run_with(&world, &["get", "Tideway"], "");
        assert_eq!(data(&run)["config"], config(expected, "[redacted]"));
        world.done();
    }
}

fn with(mut item: Value, field: &str, value: Value) -> Value {
    item[field] = value;
    item
}

/// Only `apps`: a request to another endpoint would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn list(world: &World, items: &[Value]) {
    let answer = json!({"object": "list", "total": items.len(), "has_more": false, "data": items});
    world.expect(in_web(Expect::get(PATH)), 200, answer);
}

fn get(world: &World, item: &Value) {
    let expect = in_web(Expect::get(path(1)));
    world.expect(expect, 200, sent(item.clone()));
}

/// The list and the config, as every command on one of them reads it by its name.
fn found(world: &World, item: &Value) {
    list(world, &[listed(1, "Tideway", "tideway-1c")]);
    get(world, item);
}

/// What a change of `config` alone sends: all that the service takes.
fn body(config: Value) -> Value {
    json!({"name": "Tideway", "config": config, "status": "active", "workspace_id": WEB})
}

fn put(world: &World, body: Value) {
    let answer = json!({"success": true, "data": {"version_id": uuid(502)}});
    world.expect(in_web(Expect::put(path(1)).json(body)), 200, answer);
}

fn receipt() -> Value {
    json!({"id": uuid(1), "version_id": uuid(501), "slug": "tideway-1c", "object": "config"})
}

/// Runs `scm airs gateway configs <words> --workspace <web>`, with a trace, which must not have a secret either.
#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    let args = ["airs", "gateway", "configs", "--debug", "--output", "json"];
    let args = [&args, words, &["--workspace", WEB]].concat();
    done(world.runner(&args).stdin(stdin).run())
}

#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, words, "")
}

#[track_caller]
fn import(world: &World, file: &Value) -> Run {
    run_with(world, &["import", "--file", "-"], &file.to_string())
}

/// The report of an import of one config that was refused, and what was said about it.
#[track_caller]
fn refused(run: &Run) -> String {
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    format!("{}{}", run.stdout_text(), run.stderr_text())
}

#[track_caller]
fn has_no_secret(world: &World, runs: &[&Run]) {
    for run in runs {
        assert!(
            !run.stdout_text().contains("s3cret"),
            "{}",
            run.stdout_text()
        );
        assert!(
            !run.stderr_text().contains("s3cret"),
            "{}",
            run.stderr_text()
        );
    }
    assert!(!traced(world).contains("s3cret"));
}

// The workspace and the list.

#[test]
fn a_workspace_is_required() {
    let world = world(0);
    let run = done(world.runner(&["airs", "gateway", "configs", "list"]).run());
    let error = failure(&run, 2);
    assert!(error.contains("--workspace"), "{error}");
    world.done();
}

/// The service takes only the UUID.
#[test]
fn a_workspace_is_named_by_its_name_slug_or_uuid() {
    let in_service = json!({
        "id": WEB, "name": "web", "description": null, "scope_name": "shop", "is_default": false,
        "status": "active", "tsg_id": "1", "created_at": "2026-12-01T10:00:00Z", "updated_at": null,
        "created_by": "ops@example.test",
    });
    let in_gateway = json!({
        "id": WEB, "slug": "ws-web-3", "name": "web", "icon": null, "description": null,
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z", "is_default": 0,
        "status": "active", "scope_name": "shop", "object": "workspace",
    });
    for (typed, items) in [("web", vec![in_service]), ("ws-web-3", vec![])] {
        let world = done(World::new(&["apps", "sase"], 1));
        let named = Expect::get("/airs/workspace/v1/workspaces").query("exact_name", typed);
        let named = named.query("limit", "100").query("offset", "0");
        let count = items.len();
        let answer = json!({"workspaces": items, "total_count": count, "limit": 100, "offset": 0});
        world.expect(named, 200, answer);
        let answer = json!({"object": "list", "total": 1, "has_more": false, "data": [in_gateway]});
        world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, answer);
        list(&world, &[listed(1, "Tideway", "tideway-1c")]);
        let args = ["airs", "gateway", "configs", "list", "--output", "json"];
        let run = world.runner(&[&args[..], &["--workspace", typed]].concat());
        assert_eq!(data(&done(run.run()))[0]["name"], "Tideway");
        world.done();
    }
}

#[test]
fn a_list_that_is_cut_is_an_error() {
    let one = [listed(1, "Tideway", "tideway-1c")];
    for (answer, words) in [
        (
            json!({"object": "list", "total": 7, "data": one}),
            &["1", "7"][..],
        ),
        (
            json!({"object": "list", "total": 7, "has_more": true, "data": one}),
            &["1", "7"],
        ),
        (
            json!({"object": "list", "total": 1, "has_more": true, "data": one}),
            &["more"],
        ),
        (
            json!({"object": "list", "total": 0, "data": one}),
            &["1", "0"],
        ),
    ] {
        let world = world(1);
        world.expect(in_web(Expect::get(PATH)), 200, answer.clone());
        let error = failure(&run(&world, &["list"]), 1);
        assert!(
            words.iter().all(|word| error.contains(word)),
            "{answer}: {error}"
        );
        world.done();
    }
}

/// The vendor's documents have none there.
#[test]
fn a_config_in_the_list_is_read_like_any_other() {
    let world = world(1);
    let item = with(listed(1, "Tideway", "tideway-1c"), "config", secret());
    list(&world, &[sent(item.clone())]);
    let run = run(&world, &["list"]);
    assert_eq!(data(&run)[0]["config"], hidden());
    has_no_secret(&world, &[&run]);
    world.done();
}

#[test]
fn two_configs_with_one_name_are_told_apart_by_slug_or_id() {
    let world = world(2);
    let both = [
        listed(1, "Tideway", "tideway-1c"),
        listed(2, "Tideway", "tideway-9f"),
    ];
    list(&world, &both);
    let error = failure(&run(&world, &["get", "Tideway"]), 1);
    assert!(
        error.contains(&uuid(1)) && error.contains(&uuid(2)),
        "{error}"
    );
    list(&world, &both);
    get(&world, &shown(plain()));
    assert_eq!(data(&run(&world, &["get", "tideway-1c"]))["id"], uuid(1));
    world.done();
}

/// The service gets the workspace with the request. If it does not look at it, this is the only sign.
#[test]
fn a_config_of_another_workspace_is_refused() {
    let world = world(1);
    get(&world, &with(shown(plain()), "workspace_id", LAB.into()));
    let error = failure(&run(&world, &["delete", &uuid(1), "--force"]), 1);
    assert!(error.contains("another workspace"), "{error}");
    world.done();
}

// The config.

#[test]
fn a_config_is_shown_as_an_object() {
    let world = world(1);
    found(&world, &shown(plain()));
    assert_eq!(data(&run(&world, &["get", "Tideway"])), shown(plain()));
    world.done();
}

#[test]
fn a_config_that_is_no_json_object_fails_and_is_not_shown() {
    for text in [
        "s3cret-text-1",
        r#"{"api_key": "s3cret-text-1""#,
        r#"["s3cret-text-1"]"#,
        r#""s3cret-text-1""#,
        // The first of the two would be lost.
        r#"{"api_key": "s3cret-text-1", "api_key": "s3cret-text-2"}"#,
        r#"{"targets": [{"a": 1, "a": 2}]}"#,
        "null",
        "",
    ] {
        let world = world(1);
        list(&world, &[listed(1, "Tideway", "tideway-1c")]);
        let item = with(shown(json!({})), "config", text.into());
        world.expect(in_web(Expect::get(path(1))), 200, item);
        let run = run(&world, &["get", "Tideway"]);
        let error = failure(&run, 1);
        assert!(error.contains("`config`"), "{text}: {error}");
        has_no_secret(&world, &[&run]);
        world.done();
    }
}

/// The SDK takes only the text. If the service ever sends the object, nothing of it may get out.
#[test]
fn an_answer_with_an_object_fails_and_is_not_shown() {
    let world = world(1);
    list(&world, &[listed(1, "Tideway", "tideway-1c")]);
    world.expect(in_web(Expect::get(path(1))), 200, shown(secret()));
    let run = run(&world, &["get", "Tideway"]);
    failure(&run, 1);
    has_no_secret(&world, &[&run]);
    world.done();
}

#[test]
fn a_secret_in_a_config_is_in_no_output() {
    let world = world(3);
    // The vendor's documents have the config in a second place too.
    let item = with(sent(shown(secret())), "data", json!({"config": secret()}));
    let item = with(item, "success", true.into());
    for _ in 0..3 {
        list(&world, &[listed(1, "Tideway", "tideway-1c")]);
        world.expect(in_web(Expect::get(path(1))), 200, item.clone());
    }
    let json = run(&world, &["get", "Tideway"]);
    assert_eq!(data(&json), shown(hidden()));
    let pretty = run(&world, &["get", "Tideway", "--output", "pretty"]);
    assert!(
        pretty.stdout_text().contains("loadbalance"),
        "{}",
        pretty.stdout_text()
    );
    let export = run(&world, &["export"]);
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    assert!(export.stdout_text().contains("[redacted]"));
    has_no_secret(&world, &[&json, &pretty, &export]);
    world.done();
}

/// An ordinary word is hidden in its place, and not wherever else it turns up.
#[test]
fn a_word_that_scm_does_not_know_is_hidden_only_in_its_place() {
    let world = world(1);
    let config = json!({"strategy": {"mode": "fallback", "berth": "Tideway"}});
    found(&world, &shown(config));
    let item = data(&run(&world, &["get", "Tideway"]));
    assert_eq!(item["config"]["strategy"]["berth"], "[redacted]");
    assert_eq!(item["name"], "Tideway");
    world.done();
}

/// `a/b` is one name, and not the `b` in `a`.
#[test]
fn a_text_under_a_name_with_a_slash_is_hidden() {
    let world = world(1);
    found(
        &world,
        &shown(json!({"cache": {"a/b": "s3cret-pier-9", "a": {"b": "*"}}})),
    );
    let run = run(&world, &["get", "Tideway"]);
    let hidden = json!({"cache": {"a/b": "[redacted]", "a": {"b": "*"}}});
    assert_eq!(data(&run)["config"], hidden);
    has_no_secret(&world, &[&run]);
    world.done();
}

// Changes.

#[test]
fn a_new_config_gets_the_workspace_and_comes_back_whole() {
    let world = world(1);
    let new = json!({"name": "Tideway", "config": secret(), "workspace_id": WEB});
    world.expect(in_web(Expect::post(PATH).json(new)), 200, receipt());
    get(&world, &shown(secret()));
    let file = json!({"name": "Tideway", "config": secret()}).to_string();
    let dry = run_with(&world, &["create", "--file", "-", "--dry-run"], &file);
    let run = run_with(&world, &["create", "--file", "-"], &file);
    assert_eq!(data(&dry)["config"], hidden());
    assert_eq!(data(&run), shown(hidden()));
    has_no_secret(&world, &[&dry, &run]);
    world.done();
}

#[test]
fn a_new_config_that_the_service_would_not_take_is_refused_before_it_is_sent() {
    for (file, field) in [
        (json!({"name": "Tideway"}), "config"),
        (
            json!({"name": "Tideway", "config": "s3cret-text-1"}),
            "config",
        ),
        (
            json!({"name": "Tideway", "config": {"retry": {"attempts": -1}}}),
            "attempts",
        ),
        // Only a change takes one.
        (
            json!({"name": "Tideway", "config": {}, "status": "moored"}),
            "status",
        ),
    ] {
        let world = world(0);
        let words = ["create", "--file", "-", "--dry-run"];
        let run = run_with(&world, &words, &file.to_string());
        let error = failure(&run, 1);
        assert!(error.contains(field), "{file}: {error}");
        assert!(!error.contains("s3cret"), "{error}");
        world.done();
    }
}

#[test]
fn a_lost_answer_to_create_is_not_followed_by_another_request() {
    let world = world(1);
    world.expect(in_web(Expect::post(PATH).any_body()), 502, json!({}));
    let file = json!({"name": "Tideway", "config": plain()}).to_string();
    let error = failure(&run_with(&world, &["create", "--file", "-"], &file), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

/// Nobody says whether the service keeps what a change leaves out.
#[test]
fn a_change_of_the_name_sends_the_config_with_its_secrets_back() {
    let world = world(1);
    found(&world, &shown(secret()));
    put(&world, with(body(secret()), "name", "Ebb".into()));
    get(&world, &with(shown(secret()), "name", "Ebb".into()));
    let run = run(&world, &["update", "Tideway", "--name", "Ebb"]);
    assert_eq!(data(&run)["name"], "Ebb");
    has_no_secret(&world, &[&run]);
    world.done();
}

#[test]
fn a_mask_from_the_service_stops_every_change() {
    let world = world(1);
    let config = json!({"targets": [{"provider": "lumen", "api_key": "zq****7f"}]});
    found(&world, &shown(config));
    let error = failure(&run(&world, &["update", "Tideway", "--name", "Ebb"]), 1);
    assert!(error.contains("api_key"), "{error}");
    assert!(error.contains("import"), "{error}");
    world.done();
}

/// A star alone is an ordinary value.
#[test]
fn a_star_is_no_mask() {
    let world = world(1);
    let config = json!({"cache": {"mode": "simple"}, "paths": ["*"]});
    found(&world, &shown(config.clone()));
    put(&world, with(body(config.clone()), "name", "Ebb".into()));
    get(&world, &with(shown(config), "name", "Ebb".into()));
    data(&run(&world, &["update", "Tideway", "--name", "Ebb"]));
    world.done();
}

#[test]
fn a_change_that_the_service_did_not_make_as_asked_is_an_error() {
    let after = with(shown(plain()), "name", "Ebb".into());
    for (after, field) in [
        (shown(plain()), "name"),
        (with(after.clone(), "config", json!({})), "config"),
        (with(after, "status", "archived".into()), "status"),
    ] {
        let world = world(1);
        found(&world, &shown(plain()));
        put(&world, with(body(plain()), "name", "Ebb".into()));
        get(&world, &after);
        let error = failure(&run(&world, &["update", "Tideway", "--name", "Ebb"]), 1);
        assert!(error.contains(&format!("`{field}`")), "{error}");
        world.done();
    }
}

#[test]
fn a_change_that_changes_nothing_is_not_sent() {
    let world = world(1);
    found(&world, &shown(plain()));
    let run = run(&world, &["update", "Tideway", "--name", "Tideway"]);
    assert_eq!(data(&run), shown(plain()));
    assert!(
        run.stderr_text().contains("nothing changed"),
        "{}",
        run.stderr_text()
    );
    world.done();
}

/// The numbers would be others afterwards.
#[test]
fn a_number_that_scm_cannot_keep_stops_a_change() {
    for number in [
        "123456789012345678901234567890",
        "18446744073709551616",
        "-9223372036854775809",
        "-12345678901234567891",
    ] {
        let world = world(1);
        let text = format!(r#"{{"cache": {{"mode": "simple"}}, "seed": {number}}}"#);
        list(&world, &[listed(1, "Tideway", "tideway-1c")]);
        let item = with(shown(json!({})), "config", text.into());
        world.expect(in_web(Expect::get(path(1))), 200, item);
        let error = failure(&run(&world, &["update", "Tideway", "--name", "Ebb"]), 1);
        assert!(error.contains("number"), "{number}: {error}");
        world.done();
    }
}

#[test]
fn a_large_number_and_a_fraction_come_back_as_they_were() {
    let world = world(1);
    let config = json!({"seed": 18_446_744_073_709_551_615_u64, "low": i64::MIN, "weight": 0.1});
    found(&world, &shown(config.clone()));
    put(&world, with(body(config.clone()), "name", "Ebb".into()));
    get(&world, &with(shown(config), "name", "Ebb".into()));
    data(&run(&world, &["update", "Tideway", "--name", "Ebb"]));
    world.done();
}

// Export and import.

#[test]
fn an_export_comes_back_unchanged_or_asks_for_its_secrets() {
    let world = world(5);
    found(&world, &shown(plain()));
    let file = run(&world, &["export"]).stdout_text().into_owned();
    found(&world, &shown(plain()));
    let words = ["import", "--file", "-"];
    let report = data(&run_with(&world, &words, &file));
    assert_eq!(report[0]["result"], "unchanged");

    // The same file makes a new config where there is none.
    list(&world, &[]);
    let new = json!({"name": "Tideway", "config": plain(), "workspace_id": WEB});
    world.expect(in_web(Expect::post(PATH).json(new)), 200, receipt());
    get(&world, &shown(plain()));
    let report = data(&run_with(&world, &words, &file));
    assert_eq!(report[0]["result"], "created");

    let one_secret = json!({"targets": [{"provider": "lumen", "api_key": "s3cret-lumen-2"}]});
    found(&world, &shown(one_secret.clone()));
    let export = run(&world, &["export"]);
    let file = export.stdout_text().into_owned();
    let error = refused(&run_with(&world, &words, &file));
    assert!(error.contains("api_key"), "{error}");
    found(&world, &shown(one_secret));
    let file = file.replace("[redacted]", "s3cret-lumen-2");
    let import = run_with(&world, &words, &file);
    assert_eq!(data(&import)[0]["result"], "unchanged");
    has_no_secret(&world, &[&export, &import]);
    world.done();
}

/// What a file leaves out stays, except in a list, which it replaces.
#[test]
fn an_import_changes_what_the_file_has() {
    let world = world(1);
    found(&world, &shown(plain()));
    let mut config = plain();
    config["targets"] = json!([{"provider": "slate"}]);
    put(&world, body(config.clone()));
    get(&world, &shown(config));
    let file = json!([{"name": "Tideway", "config": {"targets": [{"provider": "slate"}]}}]);
    let run = import(&world, &file);
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

#[test]
fn null_takes_a_setting_away() {
    let world = world(2);
    found(&world, &shown(plain()));
    let mut config = plain();
    config.as_object_mut().unwrap().remove("retry");
    put(&world, body(config.clone()));
    get(&world, &shown(config.clone()));
    let file = json!([{"name": "Tideway", "config": {"retry": null}}]);
    assert_eq!(data(&import(&world, &file))[0]["result"], "updated");
    // What is not there cannot go.
    found(&world, &shown(config));
    assert_eq!(data(&import(&world, &file))[0]["result"], "unchanged");
    world.done();
}

/// A list in the file replaces the whole list, so a target in it can lose its secret.
#[test]
fn a_target_that_loses_its_secret_is_refused_until_the_file_has_it_or_null() {
    let before = json!({"targets": [
        {"provider": "lumen", "custom_headers": {"X-Quay": "s3cret-quay-3"}}, {"provider": "basalt"},
    ]});
    let file = |targets: Value| json!([{"name": "Tideway", "config": {"targets": targets}}]);

    for targets in [
        json!([{"provider": "lumen", "custom_headers": {}}, {"provider": "basalt"}]),
        // Also at another place in the list.
        json!([{"provider": "basalt"}, {"provider": "lumen", "custom_headers": {}}]),
        json!([{"provider": "lumen"}, {"provider": "basalt"}]),
        json!([{"provider": "lumen", "custom_headers": {"X-Quay": "[redacted]"}}]),
        json!([{"provider": "lumen", "custom_headers": {"X-Quay": "s3****-3"}}]),
    ] {
        // A file with a mask is refused before anything is read.
        let is_mask = targets.to_string().contains("X-Quay");
        let world = world(usize::from(!is_mask));
        if !is_mask {
            found(&world, &shown(before.clone()));
        }
        let run = import(&world, &file(targets));
        assert!(
            refused(&run).contains("custom_headers"),
            "{}",
            refused(&run)
        );
        has_no_secret(&world, &[&run]);
        world.done();
    }

    let quay = json!({"provider": "lumen", "custom_headers": {"X-Quay": "s3cret-quay-8"}});
    let none = json!({"provider": "lumen", "custom_headers": {"X-Quay": null}});
    let gone = json!({"provider": "lumen", "custom_headers": {}});
    for (targets, taken) in [
        // Another place in the list is no loss.
        (
            json!([{"provider": "basalt"}, quay]),
            json!([{"provider": "basalt"}, quay]),
        ),
        (
            json!([none, {"provider": "basalt"}]),
            json!([gone, {"provider": "basalt"}]),
        ),
        (
            json!([{"provider": "basalt"}]),
            json!([{"provider": "basalt"}]),
        ),
    ] {
        let world = world(1);
        found(&world, &shown(before.clone()));
        put(&world, body(json!({"targets": taken})));
        get(&world, &shown(json!({"targets": taken})));
        let run = import(&world, &file(targets));
        assert_eq!(data(&run)[0]["result"], "updated");
        has_no_secret(&world, &[&run]);
        world.done();
    }
}

/// Another target that never had the secret says nothing about this one.
#[test]
fn a_target_that_loses_its_secret_is_noticed_beside_one_that_looks_alike() {
    for (before, after, field) in [
        (
            json!([{"provider": "lumen", "custom_headers": {"X-Quay": "s3cret-quay-3"}},
                   {"provider": "basalt", "custom_headers": {}}]),
            json!([{"provider": "lumen", "custom_headers": {}}]),
            "custom_headers.X-Quay",
        ),
        // The list that has the secret can itself be deeper in a target.
        (
            json!([{"provider": "lumen", "berths": [{"pin": "s3cret-pin-3"}]},
                   {"provider": "basalt", "berths": [{}]}]),
            json!([{"provider": "lumen", "berths": [{}]}]),
            "berths.*.pin",
        ),
        // Only a text is harmless by its name.
        (
            json!([{"provider": {"api_key": "s3cret-lumen-2"}, "weight": 1}]),
            json!([{"weight": 1}]),
            "provider",
        ),
    ] {
        let world = world(1);
        found(&world, &shown(json!({"targets": before})));
        let file = json!([{"name": "Tideway", "config": {"targets": after}}]);
        let run = import(&world, &file);
        let error = refused(&run);
        assert!(error.contains(field), "{field}: {error}");
        has_no_secret(&world, &[&run]);
        world.done();
    }
}

/// A place in a list is no name, and the file has the whole list.
#[test]
fn a_list_of_texts_can_be_shortened() {
    let condition = |plans: Value| {
        json!({"strategy": {"mode": "conditional", "conditions": [
            {"query": {"metadata.plan": {"$in": plans}}, "then": "lumen"},
        ]}})
    };
    let lumen = json!({"provider": "lumen", "forward_headers": ["X-Quay", "X-Pier"]});
    let basalt = json!({"provider": "basalt", "forward_headers": ["X-Mole"]});
    for (before, after) in [
        (
            json!({"input_guardrails": ["pg-a", "pg-b"]}),
            json!({"input_guardrails": ["pg-a"]}),
        ),
        (
            json!({"input_guardrails": ["pg-a", "pg-b"]}),
            json!({"input_guardrails": []}),
        ),
        (
            condition(json!(["paid", "trial"])),
            condition(json!(["paid"])),
        ),
        (
            json!({"targets": [lumen, basalt]}),
            json!({"targets": [basalt]}),
        ),
    ] {
        let world = world(1);
        found(&world, &shown(before));
        put(&world, body(after.clone()));
        get(&world, &shown(after.clone()));
        let run = import(&world, &json!([{"name": "Tideway", "config": after}]));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert_eq!(data(&run)[0]["result"], "updated");
        world.done();
    }
}

/// It would be sent as an entry, or an entry would be gone that somebody meant.
#[test]
fn a_null_in_a_list_is_refused_unless_the_list_has_one() {
    let file = |paths: Value| json!({"name": "Tideway", "config": {"paths": paths}});
    let is_refused = |run: &Run| {
        let error = refused(run);
        assert!(error.contains("null in a list"), "{error}");
    };
    let world = world(3);
    found(&world, &shown(json!({"paths": ["a", "b"]})));
    is_refused(&import(&world, &json!([file(json!(["a", null]))])));
    let new = file(json!(["a", null])).to_string();
    is_refused(&run_with(
        &world,
        &["create", "--file", "-", "--dry-run"],
        &new,
    ));

    // The error about a mask there does not advise one either.
    found(&world, &shown(json!({"paths": ["a", "zq****7f"]})));
    let error = failure(&run(&world, &["update", "Tideway", "--name", "Ebb"]), 1);
    assert!(
        error.contains("paths.*") && !error.contains("null"),
        "{error}"
    );

    found(&world, &shown(json!({"paths": ["a", null]})));
    let after = json!({"paths": [null, "b"]});
    put(&world, body(after.clone()));
    get(&world, &shown(after.clone()));
    let run = import(&world, &json!([file(after["paths"].clone())]));
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

#[test]
fn null_in_a_new_config_is_left_out() {
    let world = world(1);
    list(&world, &[]);
    let config = json!({"targets": [{"provider": "lumen", "custom_headers": {}}]});
    let new = json!({"name": "Tideway", "config": config, "workspace_id": WEB});
    world.expect(in_web(Expect::post(PATH).json(new)), 200, receipt());
    get(&world, &shown(config));
    let file = json!([{"name": "Tideway", "config": {
        "retry": null, "targets": [{"provider": "lumen", "custom_headers": {"X-Quay": null}}],
    }}]);
    let run = import(&world, &file);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(data(&run)[0]["result"], "created");
    world.done();
}

/// The IDs and the workspace in the file are those that it came from.
#[test]
fn an_import_can_set_the_status_and_never_the_workspace() {
    let world = world(1);
    found(&world, &shown(plain()));
    put(&world, with(body(plain()), "status", "moored".into()));
    get(&world, &with(shown(plain()), "status", "moored".into()));
    let file = json!([{"name": "Tideway", "status": "moored", "workspace_id": LAB}]);
    assert_eq!(data(&import(&world, &file))[0]["result"], "updated");
    world.done();
}

// Delete.

#[test]
fn a_deletion_says_what_may_still_use_the_config() {
    for is_default in [0, 1] {
        let world = world(3);
        let item = with(
            listed(1, "Tideway", "tideway-1c"),
            "is_default",
            is_default.into(),
        );
        list(&world, std::slice::from_ref(&item));
        let dry = run(&world, &["delete", "Tideway", "--dry-run"]);
        assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
        let said = dry.stderr_text();
        assert!(said.contains("API key") && said.contains(WEB), "{said}");
        assert_eq!(
            said.contains("default config of the workspace, which API"),
            is_default == 1,
            "{said}"
        );
        list(&world, &[item]);
        world.expect(in_web(Expect::delete(path(1))), 200, json!({}));
        let run = run(&world, &["delete", "Tideway", "--force"]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        world.done();
    }
}

// Versions.

fn version(number: usize, config: Value) -> Value {
    let mut item = shown(config);
    item["version_id"] = uuid(500 + number).into();
    item["version_created_at"] = format!("2026-12-0{number}T10:00:00Z").into();
    item["version_owner_id"] = uuid(901).into();
    item
}

fn versions(world: &World, items: &[Value], total: usize, has_more: bool) {
    list(world, &[listed(1, "Tideway", "tideway-1c")]);
    let answer = json!({"object": "list", "total": total, "has_more": has_more, "data": items});
    let expect = in_web(Expect::get(format!("{}/versions", path(1))));
    world.expect(expect, 200, answer);
}

/// An old version can still have the secrets of then.
#[test]
fn versions_come_in_the_order_of_the_service_and_without_their_secrets() {
    let world = world(2);
    let both = [version(2, plain()), version(1, secret())].map(sent);
    versions(&world, &both, 2, false);
    let json = run(&world, &["list-versions", "Tideway"]);
    let expected = json!([version(2, plain()), version(1, hidden())]);
    assert_eq!(data(&json), expected);
    versions(&world, &both, 2, false);
    let table = run(&world, &["list-versions", "Tideway", "--output", "table"]);
    assert!(
        table.stdout_text().contains(&uuid(502)),
        "{}",
        table.stdout_text()
    );
    has_no_secret(&world, &[&json, &table]);
    world.done();
}

#[test]
fn versions_that_are_cut_are_an_error_with_both_numbers() {
    let one = sent(version(1, plain()));
    for (items, total, has_more, words) in [
        (vec![one.clone()], 3, false, ["1", "3"]),
        (vec![one.clone()], 1, true, ["1", "more"]),
        (vec![one.clone(), one.clone()], 2, false, ["1", "2"]),
        (vec![one.clone()], 0, false, ["1", "0"]),
    ] {
        let world = world(1);
        versions(&world, &items, total, has_more);
        let error = failure(&run(&world, &["list-versions", "Tideway"]), 1);
        assert!(words.iter().all(|word| error.contains(word)), "{error}");
        world.done();
    }
}

#[test]
fn a_version_that_is_no_json_object_fails_and_is_not_shown() {
    let world = world(1);
    let broken = with(version(1, json!({})), "config", "s3cret-text-1".into());
    versions(&world, &[sent(version(2, plain())), broken], 2, false);
    let run = run(&world, &["list-versions", "Tideway"]);
    assert!(failure(&run, 1).contains("`config`"));
    has_no_secret(&world, &[&run]);
    world.done();
}

/// The SDK gives the code of an error and not its text. The cause was seen with a real service.
#[test]
fn a_refused_config_names_the_code_and_the_likely_cause() {
    let world = world(2);
    let answer = |code: &str| json!({"success": false, "data": {"message": "s3cret-text", "errorCode": code}});
    world.expect(in_web(Expect::post(PATH).any_body()), 400, answer("AB01"));
    let file = json!({"name": "Tideway", "config": plain()}).to_string();
    let new = run_with(&world, &["create", "--file", "-"], &file);
    found(&world, &shown(json!({"provider": "lumen"})));
    world.expect(in_web(Expect::put(path(1)).any_body()), 400, answer("AB01"));
    let change = json!([{"name": "Tideway", "config": plain()}]);
    let changed = import(&world, &change);
    for text in [failure(&new, 1), refused(&changed)] {
        for part in ["HTTP 400", "AB01", "a target", "providers list"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(!text.contains("s3cret"), "{text}");
    }
    world.done();
}

/// Standard error without the path of the debug trace, which has numbers of its own.
fn without_trace_path(error: &str) -> String {
    let lines = error
        .lines()
        .filter(|line| !line.starts_with("debug trace: "));
    lines.collect::<Vec<_>>().join("\n")
}

/// The debug traces without the numbers that differ in each run.
fn traced_without_chance(world: &World) -> String {
    let events = traced(world)
        .lines()
        .map(|line| {
            let mut event: Value =
                serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}"));
            if let Some(fields) = event.as_object_mut() {
                fields.retain(|name, _| !["time", "port", "milliseconds"].contains(&name.as_str()));
            }
            event.to_string()
        })
        .collect::<Vec<_>>();
    assert!(!events.is_empty());
    events.join("\n")
}

/// Any other code is shown alone, and only if it cannot be anything else than a code.
#[test]
fn only_a_short_code_of_the_service_is_shown() {
    for (code, is_shown) in [
        ("AB07", true),
        ("QUAY1234", true),
        ("QUAYS1", false),
        ("AB12345", false),
        ("AB", false),
        ("1234", false),
        ("ab07", false),
        ("AB-07", false),
        ("S3CRET77", false),
    ] {
        let world = world(1);
        let answer = json!({"success": false, "data": {"message": "no", "errorCode": code}});
        world.expect(in_web(Expect::post(PATH).any_body()), 400, answer);
        let file = json!({"name": "Tideway", "config": plain()}).to_string();
        let error = failure(&run_with(&world, &["create", "--file", "-"], &file), 1);
        let error = without_trace_path(&error);
        assert!(error.contains("HTTP 400"), "{error}");
        assert_eq!(error.contains(code), is_shown, "{code}: {error}");
        assert!(!error.contains("a target"), "{error}");
        assert!(!traced_without_chance(&world).contains(code), "{code}");
        world.done();
    }
}
