//! `list-models`, `set-models` and `delete-models` of `scm airs gateway integrations`.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, traced};

const INTEGRATIONS: &str = "/ai_gw/admin/v2/integrations";
const PIER: &str = "00000000-0000-4000-8000-000000000001";
const PATH: &str = "/ai_gw/admin/v2/integrations/00000000-0000-4000-8000-000000000001/models";

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn found(world: &World) {
    let pier = json!({
        "id": PIER, "organisation_id": PIER, "name": "Pier", "slug": "pier", "owner_id": PIER,
        "status": "active", "created_at": "2026-12-01T10:00:00Z", "last_updated_at": null,
        "description": null, "type": "organisation", "workspace_id": null, "tags": null,
        "ai_provider_id": PIER, "object": "integration",
    });
    let page = Expect::get(INTEGRATIONS)
        .query("current_page", "0")
        .query("page_size", "100");
    let answer = json!({"object": "list", "total": 1, "data": [pier]});
    world.expect(page, 200, answer);
}

/// Of the catalog.
fn model(slug: &str, enabled: bool) -> Value {
    json!({
        "slug": slug, "name": format!("Model {slug}"), "enabled": enabled, "is_custom": false,
        "is_finetune": null, "base_model_slug": null, "pricing_config": null,
    })
}

fn price(per_token: f64) -> Value {
    json!({
        "type": "static",
        "pay_as_you_go": {"request_token": {"price": per_token}, "response_token": {"price": 0.5}},
    })
}

fn custom(slug: &str, enabled: bool) -> Value {
    json!({
        "slug": slug, "enabled": enabled, "is_custom": true, "is_finetune": false,
        "base_model_slug": "gull-1", "pricing_config": price(0.25),
    })
}

/// A real tenant sent no total, although the vendor documents one.
fn answer(models: &[Value], allow_all: bool) -> Value {
    json!({
        "object": "list", "models": models, "allow_all_models": allow_all,
    })
}

fn shown(world: &World, answer: &Value) {
    world.expect(Expect::get(PATH), 200, answer.clone());
}

fn changed(world: &World, before: &Value, body: Value, after: &Value) {
    shown(world, before);
    world.expect(Expect::put(PATH).json(body), 200, json!({"success": true}));
    shown(world, after);
}

#[track_caller]
fn run_with(world: &World, command: &str, words: &[&str], stdin: &str) -> Run {
    let start = [
        "airs",
        "gateway",
        "integrations",
        "--debug",
        command,
        "Pier",
    ];
    let args = [&start[..], words, &["--output", "json"]].concat();
    done(world.runner(&args).stdin(stdin).run())
}

#[track_caller]
fn set_from(world: &World, file: &Value, words: &[&str]) -> Run {
    let words = [&["--file", "-"], words].concat();
    run_with(world, "set-models", &words, &file.to_string())
}

fn only(models: &[Value]) -> Value {
    json!({ "models": models })
}

// The list.

#[test]
fn the_list_is_what_the_service_says() {
    // It has 0 and 1 for some.
    let mut numbered = custom("quay-9", true);
    numbered["is_custom"] = 1.into();
    numbered["is_finetune"] = 0.into();
    let world = world(2);
    let there = answer(&[model("gull-1", true), numbered], true);
    found(&world);
    shown(&world, &there);
    let listed = data(&run_with(&world, "list-models", &[], ""));
    let expected = answer(&[model("gull-1", true), custom("quay-9", true)], true);
    assert_eq!(listed, expected);
    found(&world);
    shown(&world, &there);
    let args = ["airs", "gateway", "integrations", "list-models", "Pier"];
    let run = done(world.runner(&args).run());
    let text = run.stdout_text().into_owned();
    assert!(text.contains("Allow all models:"), "{text}");
    assert!(text.contains("quay-9"), "{text}");
    world.done();
}

#[test]
fn a_list_that_is_cut_is_an_error_with_both_numbers() {
    let mut there = answer(&[model("gull-1", true)], true);
    there["total"] = 7.into();
    for (command, words) in [
        ("list-models", &[][..]),
        ("set-models", &["--allow-all-models", "false"]),
        ("delete-models", &["--model", "gull-1"]),
    ] {
        let world = world(1);
        found(&world);
        shown(&world, &there);
        let error = failure(&run_with(&world, command, words, ""), 1);
        assert!(error.contains("(1 of 7)"), "{error}");
        world.done();
    }
}

/// `configurations` of a model are not in the vendor's description of the list.
#[test]
fn a_secret_of_a_custom_model_is_never_shown() {
    let mut secret = custom("quay-9", true);
    secret["configurations"] = json!({
        "custom_host": "https://ada:s3cret-host-1@models.example/v1",
        "custom_headers": {"X-Harbour": "s3cret-header-2"}, "door": "s3cret-door-3",
    });
    let there = answer(&[secret.clone()], true);
    let mut after = there.clone();
    after["models"][0]["enabled"] = false.into();
    let world = world(3);
    found(&world);
    shown(&world, &there);
    let list = run_with(&world, "list-models", &[], "");
    let shown_model = &data(&list)["models"][0];
    assert_eq!(
        shown_model["configurations"]["custom_headers"]["X-Harbour"],
        "[redacted]"
    );
    // It goes back with a change, because nobody says that the service keeps it.
    found(&world);
    shown(&world, &there);
    let mut sent = after["models"][0].clone();
    sent.as_object_mut().unwrap().remove("name");
    let body = json!({"models": [sent], "allow_all_models": true});
    changed(&world, &there, body, &after);
    let file = only(&[json!({"slug": "quay-9", "enabled": false})]);
    let set = set_from(&world, &file, &["--force"]);
    data(&set);
    for text in [
        list.stdout_text(),
        list.stderr_text(),
        set.stdout_text(),
        set.stderr_text(),
        traced(&world).into(),
    ] {
        assert!(!text.contains("s3cret"), "{text}");
    }
    world.done();
}

/// The service may add a field, and its name is all that says what it is.
#[test]
fn a_secret_beside_the_models_is_never_shown() {
    let mut there = answer(&[model("gull-1", true)], true);
    there["provider_api_key"] = "s3cret-top-1".into();
    let world = world(1);
    found(&world);
    shown(&world, &there);
    let listed = data(&run_with(&world, "list-models", &[], ""));
    assert_eq!(listed["provider_api_key"], "[redacted]");
    world.done();
}

#[test]
fn a_mask_is_never_sent() {
    for settings in [
        json!({"custom_headers": {"X-Harbour": "ab****yz"}}),
        json!({"custom_host": "https://ada:%2A%2A%2A%2A%2A%2A@models.example/v1"}),
        json!({"custom_host": "https://ada:%5Bredacted%5D@models.example/v1"}),
        json!({"custom_host": "https://ada:**@models.example/v1"}),
        json!({"custom_host": "https://models.example/v1?sig=**"}),
    ] {
        let mut masked = custom("quay-9", true);
        masked["configurations"] = settings;
        let world = world(1);
        found(&world);
        shown(&world, &answer(&[masked], true));
        let file = only(&[json!({"slug": "quay-9", "enabled": false})]);
        let error = failure(&set_from(&world, &file, &["--force"]), 1);
        assert!(error.contains("mask"), "{error}");
        assert!(error.contains("quay-9"), "{error}");
        world.done();
    }
    let file = only(&[
        json!({"slug": "quay-9", "configurations": {"custom_headers": {"X-Harbour": "[redacted]"}}}),
    ]);
    let world = super::done(World::new(&["apps"], 0));
    let error = failure(&set_from(&world, &file, &["--force"]), 1);
    assert!(error.contains("[redacted]"), "{error}");
    world.done();
}

// Changes.

#[test]
fn set_models_needs_one_thing_to_set() {
    for words in [
        &[][..],
        &["--file", "x", "--allow-all-models", "true"],
        &["--allow-all-models", "perhaps"],
    ] {
        let world = world(0);
        let error = failure(&run_with(&world, "set-models", words, ""), 2);
        assert!(!error.contains("unknown command"), "{error}");
        world.done();
    }
}

/// The service changes only what is in the request, and nobody says what it does with a field that is not.
#[test]
fn only_the_models_that_change_are_sent_and_with_all_that_they_have() {
    let before = answer(
        &[
            model("gull-1", true),
            custom("quay-9", false),
            model("tern-2", false),
        ],
        true,
    );
    let mut now = custom("quay-9", true);
    now["pricing_config"]["pay_as_you_go"]["request_token"]["price"] = 0.125.into();
    let after = answer(
        &[model("gull-1", true), now.clone(), model("tern-2", false)],
        true,
    );
    let world = world(2);
    found(&world);
    shown(&world, &before);
    let body = json!({"models": [now], "allow_all_models": true});
    changed(&world, &before, body, &after);
    let file = only(&[
        json!({"slug": "gull-1", "enabled": true}),
        json!({"slug": "quay-9", "enabled": true, "pricing_config": {
            "pay_as_you_go": {"request_token": {"price": 0.125}},
        }}),
    ]);
    let run = set_from(&world, &file, &[]);
    assert_eq!(data(&run), after);
    let status = run.stderr_text();
    assert!(status.contains("enable the model quay-9"), "{status}");
    assert!(
        status.contains("change `pricing_config` of the model quay-9"),
        "{status}"
    );
    assert!(!status.contains("gull-1"), "{status}");
    // Nobody can see whether it had some.
    assert!(status.contains("`configurations`"), "{status}");
    world.done();
}

#[test]
fn the_list_can_be_edited_and_sent() {
    let there = answer(&[model("gull-1", true), custom("quay-9", true)], true);
    let world = world(3);
    found(&world);
    shown(&world, &there);
    let mut file = data(&run_with(&world, "list-models", &[], ""));
    found(&world);
    shown(&world, &there);
    let run = set_from(&world, &file, &[]);
    assert_eq!(data(&run), there);
    assert!(run.stderr_text().contains("nothing changed"));
    file["models"][0]["enabled"] = false.into();
    file["allow_all_models"] = false.into();
    found(&world);
    shown(&world, &there);
    let run = set_from(&world, &file, &["--dry-run"]);
    assert_eq!(data(&run), file);
    let status = run.stderr_text();
    assert!(status.contains("disable the model gull-1"), "{status}");
    assert!(status.contains("allow all models"), "{status}");
    world.done();
}

#[test]
fn a_new_custom_model_has_to_say_that_it_is_one() {
    let before = answer(&[model("gull-1", true)], false);
    let new = json!({"slug": "skiff-3", "enabled": true, "is_custom": true});
    let after = answer(&[model("gull-1", true), custom("skiff-3", true)], false);
    let world = world(3);
    found(&world);
    shown(&world, &before);
    let body = json!({"models": [new], "allow_all_models": false});
    changed(&world, &before, body, &after);
    // The service may add to a new one.
    let run = set_from(&world, &only(std::slice::from_ref(&new)), &[]);
    assert_eq!(data(&run), after);
    let status = run.stderr_text();
    assert!(status.contains("add the custom model skiff-3"), "{status}");
    found(&world);
    shown(&world, &before);
    // The name of a model is not its slug.
    let file = only(&[json!({"slug": "Model gull-1", "enabled": true})]);
    let error = failure(&set_from(&world, &file, &[]), 1);
    assert!(error.contains("no model Model gull-1"), "{error}");
    assert!(error.contains("is_custom"), "{error}");
    assert!(error.contains("slug"), "{error}");
    world.done();
}

#[test]
fn to_take_a_model_away_needs_a_yes() {
    let before = answer(&[model("gull-1", true)], true);
    for file in [
        json!({"models": [{"slug": "gull-1", "enabled": false}]}),
        json!({"allow_all_models": false}),
    ] {
        let world = world(1);
        found(&world);
        shown(&world, &before);
        let error = failure(&set_from(&world, &file, &[]), 1);
        assert!(error.contains("--force"), "{error}");
        world.done();
    }
}

/// A request needs a model, so one goes along as it is. It is none of the custom ones, which may have more than
/// the service shows.
#[test]
fn allow_all_models_can_be_changed_alone() {
    let there = |allow_all| answer(&[custom("quay-9", true), model("gull-1", false)], allow_all);
    let world = world(2);
    found(&world);
    shown(&world, &there(true));
    let body = json!({
        "models": [{"slug": "gull-1", "enabled": false, "is_custom": false}], "allow_all_models": false,
    });
    changed(&world, &there(true), body, &there(false));
    let words = ["--allow-all-models", "false", "--force"];
    let run = run_with(&world, "set-models", &words, "");
    assert_eq!(data(&run), there(false));
    world.done();

    let only_custom = answer(&[custom("quay-9", true)], true);
    let world = super::done(World::new(&["apps"], 1));
    found(&world);
    shown(&world, &only_custom);
    let error = failure(&run_with(&world, "set-models", &words, ""), 1);
    assert!(error.contains("--file"), "{error}");
    world.done();
}

/// The same with an edited list, whatever comes first in it.
#[test]
fn a_custom_model_goes_along_only_if_there_is_no_other() {
    let there = |allow_all| answer(&[custom("quay-9", true), model("gull-1", true)], allow_all);
    let world = world(2);
    found(&world);
    shown(&world, &there(false));
    let sent = json!({"slug": "gull-1", "enabled": true, "is_custom": false});
    let body = json!({"models": [sent], "allow_all_models": true});
    changed(&world, &there(false), body, &there(true));
    let run = set_from(&world, &there(true), &[]);
    assert_eq!(data(&run), there(true));
    let status = run.stderr_text();
    assert!(!status.contains("quay-9"), "{status}");
    world.done();

    let there = |allow_all| answer(&[custom("quay-9", true)], allow_all);
    let world = super::done(World::new(&["apps"], 2));
    found(&world);
    shown(&world, &there(false));
    let body = json!({"models": [custom("quay-9", true)], "allow_all_models": true});
    changed(&world, &there(false), body, &there(true));
    let run = set_from(&world, &there(true), &[]);
    let status = run.stderr_text();
    assert!(status.contains("may be lost"), "{status}");
    data(&run);
    world.done();
}

/// The vendor's description of the list has none, so nobody can check them.
#[test]
fn configurations_that_the_service_does_not_show_are_not_called_checked() {
    let settings = json!({"custom_host": "https://new.example/v1"});
    let there = answer(&[custom("quay-9", true)], true);
    let mut sent = custom("quay-9", true);
    sent["configurations"] = settings.clone();
    let seen = answer(std::slice::from_ref(&sent), true);
    let file = only(&[json!({"slug": "quay-9", "configurations": settings})]);
    let mut other = seen.clone();
    other["models"][0]["configurations"]["custom_host"] = "https://old.example/v1".into();
    for (after, says_so, code) in [(&there, true, 0), (&seen, false, 0), (&other, false, 1)] {
        let world = world(2);
        found(&world);
        shown(&world, &there);
        let body = json!({"models": [sent.clone()], "allow_all_models": true});
        changed(&world, &there, body, after);
        let run = set_from(&world, &file, &[]);
        let status = run.stderr_text();
        assert_eq!(run.code(), Some(code), "{status}");
        assert_eq!(status.contains("could not check"), says_so, "{status}");
        world.done();
    }
}

#[test]
fn a_file_that_scm_does_not_understand_is_refused() {
    let there = answer(&[custom("quay-9", true)], true);
    for (file, sees_it, why) in [
        (json!([custom("quay-9", true)]), false, "one item"),
        (json!({}), false, "`models`"),
        (
            json!({"models": [], "workspaces": []}),
            false,
            "`workspaces`",
        ),
        (only(&[json!({"enabled": true})]), false, "`slug`"),
        (
            only(&[json!({"slug": "a"}), json!({"slug": "a"})]),
            false,
            "more than once",
        ),
        (
            only(&[json!({"slug": "quay-9", "colour": "red"})]),
            true,
            "`colour`",
        ),
        (
            only(&[json!({"slug": "new-1", "is_custom": true})]),
            true,
            "`enabled`",
        ),
        (
            only(&[json!({"slug": "quay-9", "pricing_config": null})]),
            true,
            "`pricing_config`",
        ),
        (
            json!({"allow_all_models": "no"}),
            true,
            "`allow_all_models`",
        ),
    ] {
        let world = world(usize::from(sees_it));
        if sees_it {
            found(&world);
            shown(&world, &there);
        }
        let error = failure(&set_from(&world, &file, &["--force"]), 1);
        assert!(error.contains(why), "{file}: {error}");
        world.done();
    }
}

/// The SDK's type for a price takes no other field, so a change would lose this one.
#[test]
fn a_price_that_cannot_go_back_stops_the_change() {
    let mut there = custom("quay-9", false);
    there["pricing_config"]["pay_as_you_go"]["cached_token"] = json!({"price": 0.1});
    let world = world(1);
    found(&world);
    shown(&world, &answer(&[there], true));
    let file = only(&[json!({"slug": "quay-9", "enabled": true})]);
    let error = failure(&set_from(&world, &file, &[]), 1);
    assert!(error.contains("`pricing_config"), "{error}");
    assert!(error.contains("quay-9"), "{error}");
    world.done();
}

#[test]
fn a_change_that_did_something_else_is_an_error_that_names_it() {
    let before = answer(&[model("gull-1", false), custom("quay-9", true)], true);
    let mut free = custom("quay-9", true);
    free["pricing_config"] = Value::Null;
    for (after, why) in [
        (before.clone(), "`enabled` of the model gull-1"),
        (
            answer(&[model("gull-1", true), free], true),
            "`pricing_config` of the model quay-9",
        ),
        (
            answer(&[model("gull-1", true)], true),
            "quay-9 is not there",
        ),
        (
            answer(&[model("gull-1", true), custom("quay-9", true)], false),
            "`allow_all_models`",
        ),
    ] {
        let world = world(2);
        found(&world);
        shown(&world, &before);
        let sent = json!({"slug": "gull-1", "enabled": true, "is_custom": false});
        let body = json!({"models": [sent], "allow_all_models": true});
        changed(&world, &before, body, &after);
        let file = only(&[json!({"slug": "gull-1", "enabled": true})]);
        let error = failure(&set_from(&world, &file, &[]), 1);
        assert!(error.contains(why), "{why}: {error}");
        assert!(error.contains("the service took the change"), "{error}");
        world.done();
    }
}

// Deletions.

#[test]
fn a_custom_model_can_be_deleted_and_the_others_stay() {
    let before = answer(
        &[
            model("gull-1", true),
            custom("quay-9", true),
            custom("skiff-3", false),
            custom("tern-8", true),
        ],
        true,
    );
    let after = answer(&[model("gull-1", true), custom("tern-8", true)], true);
    let words = ["--model", "quay-9", "--model", "skiff-3"];
    let world = world(4);
    for more in ["--dry-run", ""] {
        found(&world);
        shown(&world, &before);
        let words = [&words[..], &[more][..usize::from(!more.is_empty())]].concat();
        let run = run_with(&world, "delete-models", &words, "");
        if more.is_empty() {
            let error = failure(&run, 1);
            assert!(error.contains("--force"), "{error}");
        } else {
            assert_eq!(data(&run), after);
            let status = run.stderr_text();
            for part in ["quay-9", "skiff-3", "configs", "nothing changed"] {
                assert!(status.contains(part), "{status}");
            }
        }
    }
    found(&world);
    shown(&world, &before);
    shown(&world, &before);
    let delete = Expect::delete(PATH).query("slugs", "quay-9,skiff-3");
    world.expect(delete, 200, json!({"success": true}));
    shown(&world, &after);
    let words = [&words[..], &["--force"]].concat();
    let run = run_with(&world, "delete-models", &words, "");
    assert_eq!(data(&run), after);
    world.done();
}

#[test]
fn only_a_custom_model_that_is_there_can_be_deleted() {
    let before = answer(&[model("gull-1", true), custom("quay-9", true)], true);
    for (slug, why) in [
        ("gull-1", "set-models"),
        ("attic", "no model attic"),
        ("Model gull-1", "slug"),
    ] {
        let world = world(1);
        found(&world);
        shown(&world, &before);
        // Nothing is deleted, not even the one that could be.
        let words = ["--model", "quay-9", "--model", slug, "--force"];
        let error = failure(&run_with(&world, "delete-models", &words, ""), 1);
        assert!(error.contains(why), "{error}");
        assert!(error.contains("nothing changed"), "{error}");
        world.done();
    }
    for words in [
        &["--model", "quay-9", "--model", "quay-9"][..],
        &["--model", "a,b"],
        &["--model", ""],
        &[],
    ] {
        let world = world(0);
        let error = failure(&run_with(&world, "delete-models", words, ""), 2);
        assert!(!error.contains("unknown command"), "{error}");
        world.done();
    }
}

#[test]
fn a_model_that_is_still_there_is_not_deleted() {
    let before = answer(&[custom("quay-9", true)], true);
    let world = world(2);
    found(&world);
    shown(&world, &before);
    shown(&world, &before);
    let delete = Expect::delete(PATH).query("slugs", "quay-9");
    world.expect(delete, 200, json!({}));
    shown(&world, &before);
    let words = ["--model", "quay-9", "--force"];
    let error = failure(&run_with(&world, "delete-models", &words, ""), 1);
    assert!(error.contains("quay-9 is there too"), "{error}");
    world.done();
}
