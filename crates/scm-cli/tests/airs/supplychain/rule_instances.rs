//! `scm airs supplychain rule-instances`: the settings of each rule for the members of a supply
//! chain group. The service takes a map of them, and `scm` sends one.

use super::groups::{GROUP, convoy, expect_listed, file, one};
use super::*;
use crate::model_security::rules::rule;

fn path() -> String {
    format!("{}/rule-instances", one(GROUP))
}

/// `anchor` is a field that neither `scm` nor the SDK knows.
pub(super) fn instance(number: usize, kind: &str) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1029384756", "security_group_uuid": uuid(12),
        "artifact_type": kind, "state": "BLOCKING", "security_rule_uuid": uuid(70),
        "rule": rule(70, "hull", kind), "custom_rule": null, "created_at": "2026-12-01T08:00:00Z",
        "updated_at": "2026-12-02T08:00:00Z", "anchor": {"kg": 750},
        "field_values": {"approved_locations": ["fjord", "sound"], "deny_orgs": ["reef"]},
    })
}

fn expect_found(world: &World, instance: &Value) {
    expect_listed(world, &convoy());
    let id = instance["uuid"].as_str().unwrap_or_default();
    world.expect(
        Expect::get(format!("{}/{id}", path())),
        200,
        instance.clone(),
    );
}

/// The change of the instance 5, and of no other.
fn patch(change: Value) -> Expect {
    Expect::patch(path()).json(json!({"rule_instances": {uuid(5): change}}))
}

fn answer(instances: &[Value]) -> Value {
    json!({"rule_instances": instances})
}

fn update(more: &str) -> String {
    format!(
        "rule-instances update {} --group convoy --output json {more}",
        uuid(5)
    )
}

#[test]
fn every_page_is_read() {
    let world = world(2);
    let mut all: Vec<Value> = (10..111).map(|number| instance(number, "SKILL")).collect();
    all[0] = instance(10, "MODEL");
    let page_of = |items: &[Value]| listed("rule_instances", items, 101);
    expect_listed(&world, &convoy());
    world.expect(page(&path(), 0), 200, page_of(&all[..100]));
    world.expect(page(&path(), 100), 200, page_of(&all[100..]));
    let words = "rule-instances list --group convoy --all --output json";
    assert_eq!(data(&run(&world, words)), json!(all));

    expect_listed(&world, &convoy());
    let one = listed("rule_instances", &all[..1], 1);
    world.expect(page(&path(), 0), 200, one);
    let words = "rule-instances list --group convoy --output table";
    let table = run(&world, words);
    let table = table.stdout_text();
    // Two rows for one rule differ in whose they are.
    for text in ["hull", &uuid(10), &uuid(12), "MODEL", "BLOCKING"] {
        assert!(table.contains(text), "{table}");
    }
    world.done();
}

#[test]
fn the_service_applies_the_filters() {
    let world = world(4);
    for (flags, query) in [
        (
            format!("--rule-id {}", uuid(70)),
            ("security_rule_uuid", uuid(70)),
        ),
        ("--state DISABLED".into(), ("state", "DISABLED".into())),
        ("--custom false".into(), ("is_custom", "false".into())),
        (
            "--artifact-type SKILL".into(),
            ("artifact_type", "SKILL".into()),
        ),
    ] {
        expect_listed(&world, &convoy());
        let request = page(&path(), 0).query(query.0, query.1);
        world.expect(request, 200, listed("rule_instances", &[], 0));
        let words = format!("rule-instances list --group convoy --output json {flags}");
        assert_eq!(data(&run(&world, &words)), json!([]));
    }
    world.done();
}

/// The vendor's documents say that a state that is left out stays, and nothing about the values.
#[test]
fn a_change_sends_one_instance_and_loses_nothing() {
    let there = instance(5, "SKILL");
    for (change, sent) in [
        (
            json!({"state": "ALLOWING"}),
            json!({"state": "ALLOWING", "field_values": there["field_values"]}),
        ),
        (
            json!({"field_values": {"deny_orgs": ["reef", "kelp"]}}),
            json!({"field_values": {
                "approved_locations": ["fjord", "sound"], "deny_orgs": ["reef", "kelp"],
            }}),
        ),
    ] {
        let world = world(2);
        let mut result = there.clone();
        for (field, value) in sent.as_object().into_iter().flatten() {
            result[field] = value.clone();
        }
        let words = update(&format!("--file {}", file(&world, &change)));
        expect_found(&world, &there);
        assert_eq!(data(&run(&world, &format!("{words} --dry-run"))), result);
        expect_found(&world, &there);
        // The service may keep the values in another order, and answer with others too.
        let mut shuffled = result.clone();
        if let Some(texts) = shuffled["field_values"]["deny_orgs"].as_array_mut() {
            texts.reverse();
        }
        let all = answer(&[instance(6, "MODEL"), shuffled.clone()]);
        world.expect(patch(sent), 200, all);
        assert_eq!(data(&run(&world, &words)), shuffled);
        world.done();
    }
}

/// An empty list is how to empty one, and the service may then leave it out.
#[test]
fn a_list_can_be_emptied() {
    let world = world(1);
    let change = file(&world, &json!({"field_values": {"deny_orgs": []}}));
    expect_found(&world, &instance(5, "SKILL"));
    let sent = json!({"field_values": {"approved_locations": ["fjord", "sound"], "deny_orgs": []}});
    let mut result = instance(5, "SKILL");
    result["field_values"] = json!({"approved_locations": ["fjord", "sound"]});
    world.expect(patch(sent), 200, answer(std::slice::from_ref(&result)));
    let words = update(&format!("--file {change}"));
    assert_eq!(data(&run(&world, &words)), result);
    world.done();
}

#[test]
fn an_answer_without_the_change_is_an_error() {
    let with = |field: &str, value: Value| {
        let mut other = instance(5, "SKILL");
        other["state"] = "DISABLED".into();
        other[field] = value;
        other
    };
    let mut without = with("state", "DISABLED".into());
    if let Some(fields) = without.as_object_mut() {
        fields.remove("field_values");
    }
    for (instances, named) in [
        (vec![], "without the rule instance"),
        (vec![instance(6, "SKILL")], "without the rule instance"),
        (vec![with("state", "BLOCKING".into())], "`state`"),
        (
            vec![with("field_values", json!({"deny_orgs": ["reef"]}))],
            "`field_values`",
        ),
        (
            vec![with(
                "field_values",
                json!({
                    "approved_locations": ["fjord", "sound"], "deny_orgs": ["reef"],
                    "approved_formats": ["any"],
                }),
            )],
            "`field_values`",
        ),
        (vec![without], "`field_values`"),
    ] {
        let world = world(1);
        expect_found(&world, &instance(5, "SKILL"));
        world.expect(Expect::patch(path()).any_body(), 200, answer(&instances));
        let error = failure(&run(&world, &update("--state DISABLED")), 1);
        assert!(error.contains(named), "{named}: {error}");
        assert!(error.contains("may already have acted"), "{error}");
        assert!(!error.contains("updated "), "{error}");
        world.done();
    }
}

/// A state that is not sent should stay. A rule that no longer blocks is no success.
#[test]
fn an_answer_with_another_state_is_an_error_if_none_was_sent() {
    let values = json!({"approved_locations": ["fjord", "sound"], "deny_orgs": ["kelp"]});
    for change in [
        json!({"field_values": {"deny_orgs": ["kelp"]}}),
        json!({"state": "BLOCKING", "field_values": {"deny_orgs": ["kelp"]}}),
    ] {
        let world = world(1);
        expect_found(&world, &instance(5, "SKILL"));
        let mut other = instance(5, "SKILL");
        other["state"] = "DISABLED".into();
        other["field_values"] = values.clone();
        let sent = json!({"field_values": values});
        world.expect(patch(sent), 200, answer(&[other]));
        let words = update(&format!("--file {}", file(&world, &change)));
        let error = failure(&run(&world, &words), 1);
        assert!(error.contains("`state`"), "{error}");
        assert!(error.contains("may already have acted"), "{error}");
        assert!(!error.contains("updated "), "{error}");
        world.done();
    }
}

#[test]
fn what_scm_does_not_know_is_neither_sent_nor_lost() {
    let with = |field: &str, value: Value| {
        let mut there = instance(5, "SKILL");
        there[field] = value;
        there
    };
    let known = || instance(5, "SKILL");
    let values = json!({"field_values": {"deny_orgs": ["kelp"]}});
    for (there, change, named) in [
        (with("state", "ADRIFT".into()), values.clone(), "in `state`"),
        (
            with("field_values", json!({"tides": ["ebb"]})),
            json!({"state": "DISABLED"}),
            "in `field_values`",
        ),
        (
            with("field_values", Value::Null),
            json!({"state": "DISABLED"}),
            "`field_values`",
        ),
        (known(), json!({"stat": "s3cret"}), "`stat`"),
        (
            known(),
            json!({"field_values": {"deny_org": ["s3cret"]}}),
            "`deny_orgs`",
        ),
        (known(), json!({"state": null}), "`state`"),
        (known(), json!({"field_values": null}), "`field_values`"),
    ] {
        for more in ["", " --dry-run"] {
            let world = world(1);
            expect_found(&world, &there);
            let words = update(&format!("--file {}{more}", file(&world, &change)));
            let run = run(&world, &words);
            // The SDK may refuse the answer itself.
            let error = failure(&run, 1);
            let is_ours = error.contains(named) || there["field_values"].is_null();
            assert!(is_ours, "{named}: {error}");
            assert!(!error.contains("s3cret"), "{error}");
            world.done();
        }
    }
}

#[test]
fn the_service_makes_and_deletes_them_with_the_members() {
    let world = world(0);
    for verb in ["create", "delete", "replace", "export", "import"] {
        let words = format!("rule-instances {verb}");
        let error = failure(&run(&world, &words), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    let error = failure(&run(&world, "rule-instances list"), 2);
    assert!(error.contains("--group"), "{error}");
    world.done();
}

/// The rules of the vendor are in another area. The `agentguard-rules` of this one are not those.
#[test]
fn help_names_the_area_of_the_rules() {
    let help = help(&world(0), "rule-instances update");
    assert!(
        help.contains("`model-security rules get` shows which lists"),
        "{help}"
    );
}
