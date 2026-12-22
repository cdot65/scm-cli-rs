//! `scm airs model-security rule-instances`: the settings of each rule in a security group.

use std::fs;

use super::rules::rule;
use super::*;

const GROUPS: &str = "/aims/mgmt/v1/security-groups";
const GROUP: usize = 1;

fn group(number: usize, name: &str) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1029384756", "name": name, "description": "Arrivals by sea",
        "source_type": "S3", "state": "ACTIVE", "is_tombstone": false,
        "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-02T08:00:00Z",
    })
}

/// Expects the lookup of a group by a name, in a service with these.
fn expect_groups(world: &World, groups: &[Value]) {
    let answer = listed("security_groups", groups, groups.len());
    world.expect(page(GROUPS, 0), 200, answer);
}

fn path() -> String {
    format!("{GROUPS}/{}/rule-instances", uuid(GROUP))
}

/// What the instance of a rule has, whoever made the rule. `anchor` is a field that neither `scm` nor the SDK
/// knows.
fn instance(number: usize) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1029384756", "security_group_uuid": uuid(GROUP),
        "state": "ALLOWING", "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-02T08:00:00Z",
        "field_values": {"approved_locations": ["quay", "pier"], "deny_orgs": ["reef"]},
        "anchor": {"kg": 900},
    })
}

/// One of a rule that the vendor made.
fn of_vendor(number: usize) -> Value {
    let mut instance = instance(number);
    instance["security_rule_uuid"] = uuid(70).into();
    instance["rule"] = rule(70, "hull", "MODEL");
    instance["custom_rule"] = Value::Null;
    instance
}

/// One of a rule that somebody in the tenant made.
fn of_custom(number: usize) -> Value {
    let mut instance = instance(number);
    instance["custom_rule_uuid"] = uuid(80).into();
    instance["custom_rule"] =
        json!({"uuid": uuid(80), "name": "ballast", "description": "Weighs the hold"});
    instance
}

/// Expects what it takes to read an instance in the group `quay`.
fn expect_found(world: &World, instance: &Value) {
    expect_groups(world, &[group(GROUP, "quay"), group(2, "pier")]);
    let id = instance["uuid"].as_str().unwrap_or_default();
    world.expect(
        Expect::get(format!("{}/{id}", path())),
        200,
        instance.clone(),
    );
}

fn put(number: usize, state: &str, values: Value) -> Expect {
    let body = json!({"security_group_uuid": uuid(GROUP), "state": state, "field_values": values});
    Expect::put(format!("{}/{}", path(), uuid(number))).json(body)
}

/// A definition file for `--file`.
#[track_caller]
fn file(world: &World, content: &Value) -> String {
    let path = world.sandbox.home().join("change.json");
    fs::write(&path, content.to_string()).unwrap_or_else(|error| panic!("{error}"));
    path.display().to_string()
}

/// The words that change the instance 5 of the group `quay`.
fn update(more: &str) -> String {
    format!(
        "rule-instances update {} --group quay --output json {more}",
        uuid(5)
    )
}

#[test]
fn every_page_is_read() {
    let world = world(1);
    let all: Vec<Value> = (10..111).map(of_vendor).collect();
    expect_groups(&world, &[group(GROUP, "quay")]);
    let answer = |items: &[Value]| listed("rule_instances", items, 101);
    world.expect(page(&path(), 0), 200, answer(&all[..100]));
    world.expect(page(&path(), 100), 200, answer(&all[100..]));
    let words = "rule-instances list --group quay --all --output json";
    assert_eq!(data(&run(&world, words)), json!(all));
    world.done();
}

/// The name of the rule comes from whichever of the two is there.
#[test]
fn people_see_the_name_of_a_custom_rule_too() {
    let world = world(3);
    let both = [of_vendor(5), of_custom(6)];
    let expect_both = || {
        expect_groups(&world, &[group(GROUP, "quay")]);
        world.expect(page(&path(), 0), 200, listed("rule_instances", &both, 2));
    };
    expect_both();
    let table = run(&world, "rule-instances list --group quay --output table");
    let table = table.stdout_text();
    let rows: Vec<&str> = table.lines().collect();
    assert_eq!(rows.len(), 3, "{table}");
    for (row, name, id) in [(rows[1], "hull", 5), (rows[2], "ballast", 6)] {
        for text in [name, &uuid(id), "ALLOWING"] {
            assert!(row.contains(text), "{table}");
        }
    }
    expect_both();
    let words = "rule-instances list --group quay --search ballast --output json";
    assert_eq!(data(&run(&world, words)), json!(both[1..]));

    expect_found(&world, &both[1]);
    let words = format!("rule-instances get {} --group quay", uuid(6));
    let shown = run(&world, &words);
    let shown = shown.stdout_text();
    for text in ["ballast", &uuid(80), "approved_locations", "reef"] {
        assert!(shown.contains(text), "{shown}");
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
        ("--state BLOCKING".into(), ("state", "BLOCKING".into())),
        ("--custom true".into(), ("is_custom", "true".into())),
        ("--custom false".into(), ("is_custom", "false".into())),
    ] {
        expect_groups(&world, &[group(GROUP, "quay")]);
        let request = page(&path(), 0).query(query.0, query.1);
        world.expect(request, 200, listed("rule_instances", &[], 0));
        let words = format!("rule-instances list --group quay --output json {flags}");
        assert_eq!(data(&run(&world, &words)), json!([]));
    }
    for wrong in ["--rule-id s3cret", "--state s3cret", "--custom s3cret"] {
        let words = format!("rule-instances list --group quay {wrong}");
        let error = failure(&run(&world, &words), 2);
        assert!(!error.contains("s3cret"), "{error}");
    }
    world.done();
}

/// Nobody says whether the service keeps the values that a change leaves out.
#[test]
fn a_change_of_the_state_keeps_every_value() {
    let world = world(4);
    for there in [of_vendor(5), of_custom(5)] {
        let mut result = there.clone();
        result["state"] = "BLOCKING".into();
        let words = update("--state BLOCKING");
        expect_found(&world, &there);
        let dry = run(&world, &format!("{words} --dry-run"));
        assert_eq!(data(&dry), result);
        expect_found(&world, &there);
        let sent = put(5, "BLOCKING", there["field_values"].clone());
        world.expect(sent, 200, result.clone());
        assert_eq!(data(&run(&world, &words)), result);
    }
    world.done();
}

/// A list that the file does not name stays, and an empty one is how to empty it.
#[test]
fn a_file_changes_the_values_that_it_names() {
    let there = of_vendor(5);
    for (change, state, values) in [
        (
            json!({"field_values": {"approved_locations": ["buoy"]}}),
            "ALLOWING",
            json!({"approved_locations": ["buoy"], "deny_orgs": ["reef"]}),
        ),
        (
            json!({"state": "DISABLED", "field_values": {"deny_orgs": [], "approved_licenses": ["mit"]}}),
            "DISABLED",
            json!({
                "approved_locations": ["quay", "pier"], "deny_orgs": [], "approved_licenses": ["mit"],
            }),
        ),
    ] {
        let world = world(2);
        let words = update(&format!("--file {}", file(&world, &change)));
        let mut result = there.clone();
        result["state"] = state.into();
        result["field_values"] = values.clone();
        expect_found(&world, &there);
        assert_eq!(data(&run(&world, &format!("{words} --dry-run"))), result);
        expect_found(&world, &there);
        world.expect(put(5, state, values), 200, result.clone());
        assert_eq!(data(&run(&world, &words)), result);
        world.done();
    }
}

/// What `get` shows can be edited and given back.
#[test]
fn the_file_can_be_what_get_shows() {
    let world = world(3);
    let there = of_custom(5);
    let mut edited = there.clone();
    // What the service sets is not sent.
    edited["custom_rule"]["name"] = "cargo".into();
    edited["custom_rule_uuid"] = uuid(81).into();
    let words = update(&format!("--file {}", file(&world, &edited)));
    expect_found(&world, &there);
    let same = run(&world, &words);
    assert_eq!(data(&same), there);
    assert!(same.stderr_text().contains("nothing changed"));

    edited["state"] = "DISABLED".into();
    file(&world, &edited);
    expect_found(&world, &there);
    let sent = put(5, "DISABLED", there["field_values"].clone());
    world.expect(sent, 200, there.clone());
    data(&run(&world, &words));

    edited["uuid"] = uuid(6).into();
    file(&world, &edited);
    expect_found(&world, &there);
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("it is for another item"), "{error}");
    world.done();
}

/// A rule that a typing error leaves as it is would let something through.
#[test]
fn a_change_that_the_service_would_not_take_as_meant_is_refused() {
    for (change, named) in [
        (json!({"stat": "s3cret"}), "`stat`"),
        (json!({"state": "s3cret"}), "`state`"),
        (json!({"state": null}), "`state`"),
        (json!({"field_values": null}), "`field_values`"),
        (json!({"field_values": ["s3cret"]}), "`field_values`"),
        (
            json!({"field_values": {"deny_org": ["s3cret"]}}),
            "`deny_orgs`",
        ),
        (
            json!({"field_values": {"deny_orgs": "s3cret"}}),
            "`deny_orgs`",
        ),
        (json!({"field_values": {"deny_orgs": null}}), "`deny_orgs`"),
        (
            json!({"field_values": {"deny_orgs": ["s3cret", 1]}}),
            "`deny_orgs`",
        ),
    ] {
        for more in ["", " --dry-run"] {
            // An unknown state is refused before the instance is read.
            let is_known_early = change["state"] == "s3cret";
            let world = world(usize::from(!is_known_early));
            if !is_known_early {
                expect_found(&world, &of_vendor(5));
            }
            let words = update(&format!("--file {}{more}", file(&world, &change)));
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains(named), "{named}: {error}");
            assert!(!error.contains("s3cret"), "{error}");
            world.done();
        }
    }
}

/// The service takes both fields whole, so what `scm` does not see or know could be lost.
#[test]
fn an_instance_that_cannot_be_sent_back_whole_is_not_changed() {
    let without = |field: &str| {
        let mut there = of_vendor(5);
        there.as_object_mut().map(|there| there.remove(field));
        there
    };
    let with = |field: &str, value: Value| {
        let mut there = of_vendor(5);
        there[field] = value;
        there
    };
    for (there, change, named) in [
        (
            without("field_values"),
            json!({"state": "BLOCKING"}),
            "`field_values`",
        ),
        (
            without("field_values"),
            json!({"field_values": {"deny_orgs": ["kelp"]}}),
            "`field_values`",
        ),
        (
            with("field_values", json!({"tides": ["ebb"]})),
            json!({"state": "BLOCKING"}),
            "`field_values`",
        ),
        (
            with("state", json!("ADRIFT")),
            json!({"field_values": {"deny_orgs": ["kelp"]}}),
            "`state`",
        ),
        (
            with("state", json!("ADRIFT")),
            json!({"state": "BLOCKING"}),
            "`state`",
        ),
    ] {
        let world = world(1);
        expect_found(&world, &there);
        let words = update(&format!("--file {}", file(&world, &change)));
        let error = failure(&run(&world, &words), 1);
        assert!(error.contains(named), "{named}: {error}");
        // The change itself is right.
        assert!(error.contains("the service"), "{named}: {error}");
        assert!(!error.contains("with this change"), "{named}: {error}");
        world.done();
    }
}

#[test]
fn an_unknown_or_ambiguous_group_is_an_error() {
    let get = format!("rule-instances get {}", uuid(5));
    let change = format!("rule-instances update {} --state DISABLED", uuid(5));
    for words in ["rule-instances list", &get, &change] {
        let world = world(2);
        expect_groups(&world, &[group(1, "quay"), group(2, "pier")]);
        let error = failure(&run(&world, &format!("{words} --group s3cret")), 1);
        let expected = "`--group`: there is no security group with that name or ID";
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("s3cret"), "{error}");

        expect_groups(&world, &[group(1, "quay"), group(2, "quay")]);
        let error = failure(&run(&world, &format!("{words} --group quay")), 1);
        assert!(error.contains("`--group`: 2 items match"), "{error}");
        for id in [uuid(1), uuid(2)] {
            assert!(error.contains(&id), "{error}");
        }

        let error = failure(&run(&world, words), 2);
        assert!(error.contains("--group"), "{error}");
        world.done();
    }
}

#[test]
fn nothing_is_changed_in_a_group_that_is_marked_as_deleted() {
    let world = world(1);
    let mut gone = group(GROUP, "quay");
    gone["is_tombstone"] = true.into();
    let id = uuid(GROUP);
    world.expect(Expect::get(format!("{GROUPS}/{id}")), 200, gone);
    expect_groups(&world, &[]);
    let words = format!(
        "rule-instances update {} --group {id} --state BLOCKING --quiet",
        uuid(5)
    );
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("`--group`: nothing changed"), "{error}");
    assert!(error.contains("is marked as deleted"), "{error}");
    world.done();
}

#[test]
fn the_service_makes_and_deletes_them_with_the_group() {
    let world = world(0);
    for verb in ["create", "delete", "replace", "export", "import"] {
        let error = failure(&run(&world, &format!("rule-instances {verb}")), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    let help = help(&world, "rule-instances update");
    for text in ["`field_values`", "`deny_orgs`", "`[]`"] {
        assert!(help.contains(text), "{help}");
    }
    world.done();
}

/// A rule can be custom or not, so its name is not one of the instance.
#[test]
fn an_instance_is_found_by_its_id_only() {
    let world = world(1);
    expect_groups(&world, &[group(GROUP, "quay")]);
    let error = failure(&run(&world, "rule-instances get s3cret --group quay"), 1);
    let expected = "there is no rule instance with that ID";
    assert!(error.contains(expected), "{error}");
    assert!(!error.contains("s3cret"), "{error}");
    world.done();
}

#[test]
fn the_old_flags_name_the_new_ones() {
    let world = world(0);
    let (group, id) = (uuid(GROUP), uuid(5));
    for (words, new) in [
        (
            format!("list {group} --security-rule-uuid {id}"),
            "rule-instances list --rule-id`",
        ),
        (
            format!("update {group} {id} --config s3cret"),
            "rule-instances update --file`",
        ),
    ] {
        let error = failure(&run(&world, &format!("rule-instances {words}")), 2);
        assert!(error.contains(new), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
    // The group was an argument.
    let error = failure(&run(&world, &format!("rule-instances list {group}")), 2);
    assert!(error.contains("--group <NAME_OR_ID>"), "{error}");
    world.done();
}
