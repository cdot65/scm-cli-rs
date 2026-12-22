//! `scm airs runtime profiles`: a policy that nothing may weaken, and an ID that changes with every change.

use std::fs;

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::super::{World, data, done, failure};

const ONE: &str = "/aisec/v1/mgmt/profile";
const FIRST: &str = "a1000000-0000-4000-8000-000000000001";
const SECOND: &str = "a1000000-0000-4000-8000-000000000002";
const THIRD: &str = "a1000000-0000-4000-8000-000000000003";

/// Only `apps`: a request to the endpoint `sase` would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

/// Runs `scm airs runtime profiles <words>`.
#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    let args = [&["airs", "runtime", "profiles"], words].concat();
    done(world.runner(&args).run())
}

/// The request for a page of the profiles, of the latest revisions only or of all.
fn page(world: &World, latest: bool, offset: u32) -> Expect {
    let tenant = &world.tenant.tsg_id;
    Expect::get(format!("/aisec/v1/mgmt/profiles/tsg/{tenant}"))
        .header("x-workspace-id", "workspace_default")
        .query("offset", offset.to_string())
        .query("limit", "100")
        .query("latest", latest.to_string())
}

fn listed(world: &World, latest: bool, items: &[Value]) {
    world.expect(page(world, latest, 0), 200, json!({"ai_profiles": items}));
}

/// One layout of a policy, with a field that the SDK does not know at each level.
fn by_model() -> Value {
    json!({
        "ai-security-profiles": [{
            "model-type": "default",
            "future-entry": {"kept": null},
            "model-configuration": {
                "mask-data-in-storage": true,
                "future-setting": [1, 2.5, "x"],
                "latency": {"inline-timeout-action": "block", "max-inline-latency": 7},
                "data-protection": {
                    "database-security": null,
                    "data-leak-detection": {
                        "action": "block", "member": [{"text": "Payslips", "future-member": 1}],
                    },
                },
                "model-protection": [{
                    "name": "topic-guardrails", "action": "block", "future-rule": true,
                    "topic-list": [{"action": "block", "topic": [{
                        "topic_name": "Mergers", "topic_id": SECOND, "revision": 4, "future-topic": "y",
                    }]}],
                }],
            },
        }],
        "dlp-data-profiles": [],
        "future-policy": "kept",
    })
}

/// The other layout.
fn by_direction() -> Value {
    json!({
        "ai-security-profiles": [{
            "model-type": "default",
            "content-type-mode": "future-mode",
            "content-type-configurations": {
                "prompt": {
                    "model-protection": [{"name": "prompt-injection", "action": "block"}],
                    "future-protection": {"action": "block"},
                },
                "response": {},
                "tool-call": {"agent-protection": [{"name": "agent-security", "action": "block"}]},
                "tool-response": {},
                "future-direction": {},
            },
        }],
    })
}

/// A profile as the service shows it.
fn profile(id: &str, name: &str, revision: u32, policy: Value) -> Value {
    json!({
        "profile_id": id, "profile_name": name, "revision": revision, "active": true, "policy": policy,
        "csp_id": "7", "tsg_id": "1234567890", "created_by": "ada", "updated_by": "grace",
        "last_modified_ts": "2026-12-01T10:00:00Z", "future_field": {"kept": [null]},
    })
}

/// What a change sends of it: everything but what the service sets itself.
fn sent(profile: &Value) -> Value {
    let mut sent = profile.clone();
    if let Some(fields) = sent.as_object_mut() {
        for key in [
            "profile_id",
            "revision",
            "csp_id",
            "tsg_id",
            "created_by",
            "updated_by",
            "last_modified_ts",
        ] {
            fields.remove(key);
        }
    }
    sent
}

fn file(world: &World, name: &str, contents: &Value) -> String {
    let path = world.sandbox.home().join(name);
    fs::write(&path, contents.to_string()).unwrap_or_else(|error| panic!("{error}"));
    path.display().to_string()
}

#[test]
fn the_latest_revision_of_each_is_listed_page_by_page() {
    let world = world(2);
    let (one, two) = (
        profile(FIRST, "chat", 3, by_model()),
        profile(SECOND, "agents", 1, by_direction()),
    );
    world.expect(
        page(&world, true, 0).times(2),
        200,
        json!({"ai_profiles": [one], "next_offset": 40}),
    );
    world.expect(
        page(&world, true, 40).times(2),
        200,
        json!({"ai_profiles": [two], "next_offset": 0}),
    );
    let shown = data(&run(&world, &["list", "--all", "--output", "json"]));
    assert_eq!(shown, json!([one, two]));
    let table = run(&world, &["list", "--all", "--output", "table"]);
    let table = table.stdout_text();
    for text in ["chat", "agents", FIRST, "Revision"] {
        assert!(table.contains(text), "{table}");
    }
    world.done();
}

#[test]
fn an_answer_without_the_list_is_an_error() {
    let world = world(1);
    world.expect(page(&world, true, 0), 200, json!({"next_offset": 0}));
    failure(&run(&world, &["list"]), 1);
    world.done();
}

#[test]
fn one_is_found_by_its_name_and_not_by_an_id_it_no_longer_has() {
    let world = world(3);
    let one = profile(SECOND, "chat", 2, by_model());
    for word in ["chat", SECOND] {
        listed(&world, true, std::slice::from_ref(&one));
        let shown = run(&world, &["get", word, "--output", "json"]);
        assert_eq!(data(&shown), one);
    }
    listed(&world, true, &[one]);
    let error = failure(&run(&world, &["get", FIRST]), 1);
    assert!(
        error.contains("ID changes with every change to the item"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_policy_is_created_as_it_is_in_the_file() {
    for policy in [by_model(), by_direction()] {
        let world = world(1);
        // As it was exported, with what the service set.
        let given = profile(FIRST, "chat", 9, policy.clone());
        let path = file(&world, "profile.json", &given);
        let made = profile(SECOND, "chat", 1, policy);
        let request = Expect::post(ONE)
            .header("x-workspace-id", "workspace_default")
            .json(sent(&given));
        world.expect(request, 200, made.clone());
        let words = ["create", "--file", &path, "--output", "json"];
        assert_eq!(data(&run(&world, &words)), made);
        let dry = run(&world, &[&words[..], &["--dry-run"]].concat());
        assert_eq!(data(&dry), sent(&given));
        world.done();
    }
}

/// No flag can say what a policy is, so a profile without one is never tried.
#[test]
fn a_profile_can_only_be_created_from_a_file() {
    let world = world(0);
    failure(&run(&world, &["create"]), 2);
    failure(&run(&world, &["create", "--name", "chat"]), 2);
    let path = file(&world, "none.json", &json!({"profile_name": "chat"}));
    let error = failure(&run(&world, &["create", "--file", &path, "--dry-run"]), 1);
    assert!(error.contains("`policy` is required"), "{error}");
    world.done();
}

#[test]
fn a_dry_run_finds_a_wrong_policy_and_says_where() {
    let world = world(0);
    let old = "/ai-security-profiles/0/model-configuration";
    let new = "/ai-security-profiles/0/content-type-configurations";
    for (policy, at, value, named) in [
        (
            by_model(),
            format!("{old}/model-protection/0/action"),
            json!(5),
            "policy.ai-security-profiles.0.model-configuration.model-protection.0.action",
        ),
        (
            by_model(),
            format!("{old}/mask-data-in-storage"),
            json!(null),
            "policy.ai-security-profiles.0.model-configuration.mask-data-in-storage",
        ),
        (
            by_direction(),
            format!("{new}/tool-call/agent-protection/0"),
            json!({"name": "agent-security"}),
            "policy.ai-security-profiles.0.content-type-configurations.tool-call.agent-protection.0.action",
        ),
        (
            by_direction(),
            new.to_owned(),
            json!("s3cret-value"),
            "policy.ai-security-profiles.0.content-type-configurations",
        ),
    ] {
        let mut policy = policy;
        *policy.pointer_mut(&at).unwrap() = value;
        let given = json!({"profile_name": "chat", "policy": policy});
        let path = file(&world, "wrong.json", &given);
        let error = failure(&run(&world, &["create", "--file", &path, "--dry-run"]), 1);
        assert!(error.contains(&format!("`{named}`")), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
    world.done();
}

#[test]
fn an_update_sends_the_whole_profile_and_shows_its_new_id() {
    for policy in [by_model(), by_direction()] {
        let world = world(2);
        let now = profile(FIRST, "chat", 3, policy.clone());
        let mut body = sent(&now);
        body["active"] = false.into();
        let mut then = profile(SECOND, "chat", 4, policy);
        then["active"] = false.into();
        then["dlp_tenant_id"] = "none".into();
        listed(&world, true, std::slice::from_ref(&now));
        listed(&world, true, &[now]);
        let put = Expect::put(format!("{ONE}/uuid/{FIRST}")).json(body.clone());
        world.expect(put, 200, then.clone());
        let words = ["update", "chat", "--active", "false"];
        let dry = run(&world, &[&words[..], &["--dry-run"]].concat());
        assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
        let done = run(&world, &[&words[..], &["--output", "json"]].concat());
        assert_eq!(data(&done), then);
        let status = done.stderr_text();
        assert!(
            status.contains(&format!("its ID is now {SECOND}")),
            "{status}"
        );
        // Nobody knows what happens to it, so it is said before and with the change.
        for run in [&dry, &done] {
            let status = run.stderr_text();
            assert!(status.contains("`dlp_tenant_id`"), "{status}");
        }
        world.done();
    }
}

#[test]
fn an_export_can_be_imported_after_the_profile_was_changed() {
    let world = world(3);
    let exported = profile(FIRST, "chat", 3, by_direction());
    listed(&world, true, std::slice::from_ref(&exported));
    let path = world.sandbox.home().join("chat.yaml");
    let path = path.to_str().unwrap();
    let export = run(&world, &["export", "chat", "--to-file", path]);
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());

    // Meanwhile somebody let more through, which gave the profile another ID.
    let mut weaker = by_direction();
    let action =
        "/ai-security-profiles/0/content-type-configurations/prompt/model-protection/0/action";
    *weaker.pointer_mut(action).unwrap() = "allow".into();
    listed(&world, true, &[profile(SECOND, "chat", 4, weaker)]);
    let put = Expect::put(format!("{ONE}/uuid/{SECOND}")).json(sent(&exported));
    let restored = profile(THIRD, "chat", 5, by_direction());
    world.expect(put, 200, restored.clone());
    let import = ["import", "--file", path, "--output", "json"];
    let done = run(&world, &import);
    let detail = format!("its ID is now {THIRD}");
    assert_eq!(
        data(&done),
        json!([{"item": "chat", "result": "updated", "detail": detail}])
    );
    assert!(done.stderr_text().contains("`dlp_tenant_id`"));

    // Only the ID, the revision and other things that the service sets are different now.
    listed(&world, true, &[restored]);
    let again = data(&run(&world, &import));
    assert_eq!(again[0]["result"], "unchanged");
    world.done();
}

/// What a policy has in one layout would be gone, and the other may protect less.
#[test]
fn an_import_never_turns_one_layout_into_the_other() {
    let directions = "content-type-configurations";
    let empty = json!({"ai-security-profiles": []});
    for (now, given, lost) in [
        (by_model(), by_direction(), "model-configuration"),
        (by_direction(), by_model(), directions),
        (by_direction(), empty, directions),
    ] {
        let world = world(1);
        listed(&world, true, &[profile(FIRST, "chat", 1, now)]);
        let given = json!({"profile_name": "chat", "policy": given});
        let path = file(&world, "other.json", &given);
        let words = ["import", "--file", &path, "--dry-run", "--output", "json"];
        let run = run(&world, &words);
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let report: Value = serde_json::from_slice(run.stdout()).unwrap();
        let detail = report[0]["detail"].as_str().unwrap();
        assert!(detail.contains(&format!("`{lost}`")), "{detail}");
        world.done();
    }
}

/// Each entry of a policy has a layout of its own, and an empty one protects nothing.
#[test]
fn an_import_keeps_the_layout_of_each_entry() {
    let entry = |policy: Value, model: Option<&str>| {
        let mut entry = policy["ai-security-profiles"][0].clone();
        match model {
            Some(model) => entry["model-type"] = model.into(),
            None => drop(entry.as_object_mut().unwrap().remove("model-type")),
        }
        entry
    };
    let old = |model| entry(by_model(), model);
    let new = |model| entry(by_direction(), model);
    let (first, second) = (Some("default"), Some("advanced"));
    let mut old_emptied = new(first);
    old_emptied["model-configuration"] = json!({});
    let mut new_emptied = old(first);
    new_emptied["content-type-configurations"] =
        json!({"prompt": {}, "response": {}, "tool-call": {}, "tool-response": {}});
    let mut weaker = old(first);
    weaker["model-configuration"]["model-protection"] = json!([]);
    let (by_model, by_direction) = ("model-configuration", "content-type-configurations");
    for (now, given, lost) in [
        (
            vec![old(first), old(second)],
            vec![new(first), old(second)],
            Some((0, by_model)),
        ),
        // In another order, so that only the model says which is which.
        (
            vec![old(first), new(second)],
            vec![old(second), new(first)],
            Some((0, by_model)),
        ),
        (
            vec![old(first), new(second)],
            vec![new(second), old(first)],
            None,
        ),
        // Without a model, or with the same one twice, the position does.
        (
            vec![old(None), new(None)],
            vec![old(None), old(None)],
            Some((1, by_direction)),
        ),
        (
            vec![old(first), old(first)],
            vec![old(first), new(first)],
            Some((1, by_model)),
        ),
        (
            vec![old(first), old(second)],
            vec![old(first)],
            Some((1, by_model)),
        ),
        (vec![old(first)], vec![old_emptied], Some((0, by_model))),
        (vec![new(first)], vec![new_emptied], Some((0, by_direction))),
        // A protection that a file leaves out is gone, but the layout stays.
        (vec![old(first)], vec![weaker], None),
    ] {
        let world = world(1);
        let policy = |entries: Vec<Value>| json!({"ai-security-profiles": entries});
        listed(&world, true, &[profile(FIRST, "chat", 1, policy(now))]);
        let given = json!({"profile_name": "chat", "policy": policy(given)});
        let path = file(&world, "entries.json", &given);
        let words = ["import", "--file", &path, "--dry-run", "--output", "json"];
        let run = run(&world, &words);
        let report: Value = serde_json::from_slice(run.stdout()).unwrap();
        match lost {
            Some((index, layout)) => {
                assert_eq!(report[0]["result"], "failed", "{report}");
                let detail = report[0]["detail"].as_str().unwrap();
                let at = format!("`policy.ai-security-profiles.{index}`");
                assert!(detail.contains(&at), "{detail}");
                assert!(detail.contains(&format!("`{layout}`")), "{detail}");
            }
            None => assert_eq!(report[0]["result"], "would update", "{report}"),
        }
        world.done();
    }
}

/// The whole profile goes back, so also a field that nobody asked to change and that has only a mask.
#[test]
fn a_mask_in_the_rest_of_a_profile_is_not_sent_back() {
    for (at, mask, named) in [
        ("/webhook_token", "****", "webhook_token"),
        ("/api_key", "sk-****12", "api_key"),
        ("/policy/callback", "****", "policy.callback.auth_token"),
    ] {
        let mut now = profile(FIRST, "chat", 1, by_model());
        let (parent, key) = at.rsplit_once('/').unwrap();
        now.pointer_mut(parent).unwrap()[key] = match key {
            "callback" => json!({"auth_token": mask}),
            _ => mask.into(),
        };
        for more in [&[][..], &["--dry-run"]] {
            let world = world(1);
            listed(&world, true, std::slice::from_ref(&now));
            let words = [&["update", "chat", "--active", "false"], more].concat();
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains(&format!("would lose `{named}`")), "{error}");
            world.done();
        }
    }
}

/// Whether a policy is complete can depend on the profile, so each is checked before its own request.
#[test]
fn a_wrong_policy_fails_alone_and_a_dry_run_finds_it_first() {
    let world = world(2);
    let (chat, agents) = (
        profile(FIRST, "chat", 1, by_model()),
        profile(SECOND, "agents", 1, by_model()),
    );
    let mut wrong = agents.clone();
    let action = "/policy/ai-security-profiles/0/model-configuration/model-protection/0/action";
    *wrong.pointer_mut(action).unwrap() = 5.into();
    let mut body = sent(&chat);
    body["active"] = false.into();
    let given = json!([{"profile_name": "chat", "active": false}, wrong]);
    let path = file(&world, "two.json", &given);
    for (more, first) in [(&["--dry-run"][..], "would update"), (&[], "updated")] {
        listed(&world, true, &[chat.clone(), agents.clone()]);
        if more.is_empty() {
            let put = Expect::put(format!("{ONE}/uuid/{FIRST}")).json(body.clone());
            world.expect(put, 200, profile(THIRD, "chat", 2, by_model()));
        }
        let words = [&["import", "--file", &path, "--output", "json"], more].concat();
        let run = run(&world, &words);
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let report: Value = serde_json::from_slice(run.stdout()).unwrap();
        assert_eq!(report[0]["result"], first);
        assert_eq!(report[1]["result"], "failed");
        let detail = report[1]["detail"].as_str().unwrap();
        assert!(detail.contains("model-protection.0.action"), "{detail}");
    }
    world.done();
}

/// No answer has it, so a row without a value would look as if the profile had none.
#[test]
fn the_dlp_tenant_is_not_shown_as_missing() {
    let world = world(1);
    listed(&world, true, &[profile(FIRST, "chat", 1, by_model())]);
    let shown = run(&world, &["get", "chat"]);
    assert_eq!(shown.code(), Some(0), "{}", shown.stderr_text());
    let shown = shown.stdout_text();
    assert!(shown.contains("Revision"), "{shown}");
    assert!(!shown.contains("DLP"), "{shown}");
    world.done();
}

#[test]
fn a_file_can_give_the_dlp_tenant() {
    let world = world(1);
    let now = profile(FIRST, "chat", 1, by_model());
    listed(&world, true, std::slice::from_ref(&now));
    let mut body = sent(&now);
    body["dlp_tenant_id"] = "55".into();
    let put = Expect::put(format!("{ONE}/uuid/{FIRST}")).json(body.clone());
    world.expect(put, 200, profile(SECOND, "chat", 2, by_model()));
    let path = file(&world, "dlp.json", &body);
    let run = run(&world, &["import", "--file", &path]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn delete_says_that_nothing_is_left_of_a_profile_with_one_revision() {
    let world = world(3);
    let one = profile(FIRST, "chat", 1, by_model());
    let other = profile(THIRD, "agents", 9, by_model());
    let all = [one, other.clone()];
    listed(&world, true, &all);
    listed(&world, false, &all);
    let dry = run(&world, &["delete", "chat", "--dry-run"]);
    let expected = format!(
        "would delete the security profile chat (ID {FIRST}), which has no other revision with that \
         name; nothing changed"
    );
    assert!(
        dry.stderr_text().contains(&expected),
        "{}",
        dry.stderr_text()
    );

    listed(&world, true, &all);
    let request = Expect::delete(format!("{ONE}/{FIRST}"));
    world.expect(request, 200, json!({"message": "gone"}));
    listed(&world, true, &[other]);
    let done = run(&world, &["delete", "chat", "--force"]);
    assert_eq!(done.code(), Some(0), "{}", done.stderr_text());
    let status = done.stderr_text();
    assert!(
        status.contains("no security profile has that name any more"),
        "{status}"
    );
    world.done();
}

#[test]
fn delete_says_which_revision_comes_back() {
    let world = world(3);
    let latest = profile(THIRD, "chat", 10, by_model());
    let before = profile(SECOND, "chat", 9, by_direction());
    let oldest = profile(FIRST, "chat", 2, by_model());
    listed(&world, true, std::slice::from_ref(&latest));
    // On two pages, and not in their order.
    world.expect(
        page(&world, false, 0),
        200,
        json!({"ai_profiles": [oldest, latest], "next_offset": 100}),
    );
    world.expect(
        page(&world, false, 100),
        200,
        json!({"ai_profiles": [before]}),
    );
    let dry = run(&world, &["delete", "chat", "--dry-run"]);
    let expected = format!(
        "would delete the security profile chat (ID {THIRD}), but only its revision 10: revision 9 stays \
         and then becomes the latest; nothing changed"
    );
    assert!(
        dry.stderr_text().contains(&expected),
        "{}",
        dry.stderr_text()
    );

    listed(&world, true, std::slice::from_ref(&latest));
    let request = Expect::delete(format!("{ONE}/{THIRD}"));
    world.expect(request, 200, json!({}));
    listed(&world, true, &[before]);
    let done = run(&world, &["delete", "chat", "--force"]);
    assert_eq!(done.code(), Some(0), "{}", done.stderr_text());
    let status = done.stderr_text();
    let expected = format!(
        "a security profile with that name is still there: its latest revision is now 9 (ID {SECOND})"
    );
    assert!(status.contains(&expected), "{status}");
    world.done();
}

/// The profile is deleted all the same, so this is no failure, but nothing is made up.
#[test]
fn delete_does_not_guess_what_is_left() {
    let one = profile(FIRST, "chat", 1, by_model());
    let old = json!({"ai_profiles": [one]});
    for (status, answer, expected) in [
        (400, json!({}), "what is there now is not known"),
        (200, json!({}), "what is there now is not known"),
        (
            200,
            json!({"ai_profiles": [], "next_offset": -1}),
            "what is there now is not known",
        ),
        (200, old, "the service still lists the one that was deleted"),
    ] {
        let world = world(2);
        listed(&world, true, std::slice::from_ref(&one));
        let request = Expect::delete(format!("{ONE}/{FIRST}"));
        world.expect(request, 200, json!({}));
        world.expect(page(&world, true, 0), status, answer);
        let run = run(&world, &["delete", "chat", "--force"]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let shown = run.stderr_text();
        assert!(shown.contains("deleted the security profile"), "{shown}");
        assert!(shown.contains(expected), "{shown}");
        assert!(!shown.contains("any more"), "{shown}");
        world.done();
    }

    // Before the deletion nothing is done without knowing.
    let world = world(1);
    listed(&world, true, std::slice::from_ref(&one));
    world.expect(page(&world, false, 0), 200, json!({}));
    failure(&run(&world, &["delete", "chat", "--dry-run"]), 1);
    world.done();
}

#[test]
fn help_says_what_a_user_has_to_know_first() {
    let world = world(0);
    let help = |words: &[&str]| run(&world, words).stdout_text().into_owned();
    for verb in ["update", "import"] {
        let text = help(&[verb, "--help"]);
        assert!(text.contains("`dlp_tenant_id`"), "{text}");
    }
    for verb in ["get", "update", "delete", "export"] {
        let text = help(&[verb, "--help"]);
        assert!(text.contains("ID changes with every change"), "{text}");
        assert!(!text.contains("--workspace"), "{text}");
    }
    let text = help(&["delete", "--help"]);
    assert!(text.contains("only the latest revision"), "{text}");
    let text = help(&["--help"]);
    for verb in ["replace", "revisions", "prune"] {
        assert!(!text.contains(verb), "{text}");
    }
    world.done();
}
