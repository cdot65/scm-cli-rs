//! `scm airs supplychain model-groups`: the security groups for models.

use std::fs;

use scm_cli_test_harness::Reply;

use super::*;

const PATH: &str = "/aims/mgmt/v1/security-groups";

/// A group with a field that neither `scm` nor the SDK knows.
fn group(number: usize, name: &str) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1029384756", "name": name, "description": "Arrivals by sea",
        "source_type": "S3", "state": "ACTIVE", "is_tombstone": false, "artifact_type": "MODEL",
        "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-02T08:00:00Z", "crane": {"tons": 40},
    })
}

fn one(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

fn answer(groups: &[Value], total: impl Into<Value>) -> Value {
    listed("security_groups", groups, total)
}

/// Expects what it takes to find a group by its name.
fn expect_found(world: &World, group: &Value) {
    world.expect(page(PATH, 0), 200, answer(std::slice::from_ref(group), 1));
    let id = group["uuid"].as_str().unwrap_or_default();
    world.expect(Expect::get(format!("{PATH}/{id}")), 200, group.clone());
}

/// A definition file for `--file`.
#[track_caller]
fn file(world: &World, content: &Value) -> String {
    let path = world.sandbox.home().join("group.json");
    fs::write(&path, content.to_string()).unwrap_or_else(|error| panic!("{error}"));
    path.display().to_string()
}

#[test]
fn every_page_is_read() {
    let world = world(2);
    let all: Vec<Value> = (0..101)
        .map(|number| group(number, &format!("berth-{number}")))
        .collect();
    world.expect(page(PATH, 0), 200, answer(&all[..100], 101));
    world.expect(page(PATH, 100), 200, answer(&all[100..], 101));
    let shown = data(&run(&world, "model-groups list --all --output json"));
    assert_eq!(shown, json!(all));
    // Without a total, only an empty page ends the list.
    world.expect(page(PATH, 0), 200, answer(&all[..2], Value::Null));
    let rest = json!({"pagination": {}, "security_groups": []});
    world.expect(page(PATH, 2), 200, rest);
    let shown = data(&run(&world, "model-groups list --all --output json"));
    assert_eq!(shown, json!(all[..2]));
    // The SDK sets the header for other products, and this one does not take it.
    for request in world.fixture.requests() {
        let headers = request.header_names();
        assert!(!headers.iter().any(|name| name == "x-tsg-id"));
    }
    world.done();
}

#[test]
fn a_list_that_does_not_add_up_is_an_error() {
    let two = [group(1, "quay"), group(2, "pier")];
    for wrong in [
        json!({}),
        json!({"pagination": {"total_items": 0}}),
        answer(&two, 1),
        answer(&[], 1),
    ] {
        let world = world(1);
        world.expect(page(PATH, 0), 200, wrong);
        failure(&run(&world, "model-groups list"), 1);
        world.done();
    }
}

/// The last page has no total, but an earlier one had.
#[test]
fn a_list_that_ends_before_an_earlier_total_is_an_error() {
    let world = world(2);
    let all: Vec<Value> = (0..100)
        .map(|number| group(number, &format!("berth-{number}")))
        .collect();
    for words in [
        "model-groups list --all --output json",
        "model-groups get quay",
    ] {
        world.expect(page(PATH, 0), 200, answer(&all, 101));
        world.expect(page(PATH, 100), 200, answer(&[], Value::Null));
        let error = failure(&run(&world, words), 1);
        assert!(error.contains("than it announced"), "{error}");
    }
    world.done();
}

#[test]
fn a_filter_of_the_service_takes_several_values() {
    let world = world(2);
    let request = page(PATH, 0)
        .query("source_types", "S3")
        .query("source_types", "HUGGING_FACE")
        .query("enabled_rules", uuid(7))
        .query("enabled_rules", uuid(8));
    world.expect(request, 200, answer(&[], 0));
    let words = format!(
        "model-groups list --output json --source-type S3 --source-type HUGGING_FACE --enabled-rule {} \
         --enabled-rule {}",
        uuid(7),
        uuid(8)
    );
    assert_eq!(data(&run(&world, &words)), json!([]));
    let request = page(PATH, 0).query("source_types", "GCS");
    world.expect(request, 200, answer(&[], 0));
    let words = "model-groups list --output json --source-type GCS";
    assert_eq!(data(&run(&world, words)), json!([]));
    for wrong in [
        "--source-type s3cret",
        "--source-type S3,GCS",
        "--enabled-rule s3cret",
    ] {
        let error = failure(&run(&world, &format!("model-groups list {wrong}")), 2);
        assert!(!error.contains("s3cret"), "{error}");
        let flag = wrong.split(' ').next().unwrap();
        assert!(
            error.contains(&format!("invalid or missing value for `{flag}")),
            "{error}"
        );
    }
    let help = help(&world, "model-groups list");
    assert_eq!(help.matches("can be repeated").count(), 2, "{help}");
    world.done();
}

#[test]
fn people_see_where_the_models_come_from_and_the_state() {
    let world = world(2);
    world.expect(page(PATH, 0), 200, answer(&[group(1, "quay")], 1));
    let table = run(&world, "model-groups list --output table");
    let table = table.stdout_text();
    for text in ["quay", &uuid(1), "Arrivals by sea", "S3", "ACTIVE"] {
        assert!(table.contains(text), "{table}");
    }
    expect_found(&world, &group(1, "quay"));
    let shown = run(&world, "model-groups get quay");
    let shown = shown.stdout_text();
    for text in ["Artifact type", "2026-12-01"] {
        assert!(shown.contains(text), "{shown}");
    }
    // The service never says them, so a row for them would look as if there were none.
    assert!(!shown.contains("Rule configurations"), "{shown}");
    world.done();
}

#[test]
fn create_sends_the_rule_settings_of_a_file() {
    let world = world(1);
    let definition = json!({
        "name": "quay", "source_type": "S3", "description": "Arrivals by sea",
        "rule_configurations": {
            uuid(7): {"state": "BLOCKING", "field_values": {
                "approved_formats": ["safetensors"], "approved_locations": ["quay"],
                "approved_licenses": ["mit"], "deny_orgs": [], "denied_org_models": ["reef/wreck"],
                "approved_org_models": ["reef/pilot"],
            }},
            uuid(8): {"state": "DISABLED"},
        },
    });
    let content = file(&world, &definition);
    let words = format!("model-groups create --file {content} --output json");
    let dry = run(&world, &format!("{words} --dry-run"));
    assert_eq!(data(&dry), definition);
    world.expect(Expect::post(PATH).json(definition), 201, group(1, "quay"));
    assert_eq!(data(&run(&world, &words)), group(1, "quay"));
    world.done();
}

#[test]
fn create_takes_flags() {
    let world = world(2);
    let sent = json!({"name": "quay", "source_type": "ALL", "description": "Arrivals"});
    world.expect(Expect::post(PATH).json(sent), 201, group(1, "quay"));
    let words =
        "model-groups create --name quay --source-type ALL --description Arrivals --output json";
    assert_eq!(data(&run(&world, words)), group(1, "quay"));
    // A dry run shows what is sent, also without a description.
    let words = "model-groups create --name quay --source-type ALL --output json";
    let sent = data(&run(&world, &format!("{words} --dry-run")));
    assert_eq!(
        sent,
        json!({"name": "quay", "source_type": "ALL", "description": ""})
    );
    world.expect(Expect::post(PATH).json(sent), 201, group(1, "quay"));
    assert_eq!(data(&run(&world, words)), group(1, "quay"));
    let error = failure(&run(&world, "model-groups create --name quay"), 2);
    assert!(error.contains("--source-type"), "{error}");
    world.done();
}

/// A rule that a typing error leaves at its default would let something through.
#[test]
fn a_definition_that_the_service_would_not_take_as_meant_is_refused() {
    let world = world(0);
    let new = |more: Value| {
        let mut new = json!({"name": "quay", "source_type": "S3"});
        for (key, value) in more.as_object().into_iter().flatten() {
            new[key] = value.clone();
        }
        new
    };
    let rule = |settings: Value| new(json!({"rule_configurations": {uuid(7): settings}}));
    for (definition, named) in [
        (new(json!({"descripton": "s3cret"})), "`descripton`"),
        (new(json!({"source_type": "s3cret"})), "`source_type`"),
        (new(json!({"name": "s".repeat(256)})), "`name`"),
        (
            new(json!({"description": "s".repeat(1001)})),
            "`description`",
        ),
        (rule(json!({"status": "s3cret"})), "`rule_configurations`"),
        (rule(json!({"state": "s3cret"})), "`rule_configurations"),
        (
            rule(json!({"field_values": {"aproved_formats": ["s3cret"]}})),
            "`approved_formats`",
        ),
        (
            rule(json!({"field_values": {"approved_formats": "s3cret"}})),
            "`approved_formats`",
        ),
        (
            rule(json!({"field_values": {"deny_orgs": ["s3cret", 1]}})),
            "`deny_orgs`",
        ),
        (
            rule(json!({"field_values": {"deny_orgs": null}})),
            "`deny_orgs`",
        ),
        (rule(json!({"field_values": ["s3cret"]})), "`field_values`"),
        (
            new(json!({"rule_configurations": {"hull": {"state": "BLOCKING"}}})),
            "`rule_configurations`",
        ),
    ] {
        let content = file(&world, &definition);
        for more in ["", " --dry-run"] {
            let words = format!("model-groups create --file {content}{more}");
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains(named), "{named}: {error}");
            assert!(!error.contains("s3cret"), "{error}");
        }
    }
    world.done();
}

/// Nobody says whether the service keeps what is left out.
#[test]
fn an_update_of_one_field_sends_the_other_one_unchanged() {
    let mut without = group(1, "quay");
    without["description"] = "".into();
    for (there, words, sent) in [
        (
            group(1, "quay"),
            "--name pier",
            json!({"name": "pier", "description": "Arrivals by sea"}),
        ),
        (
            group(1, "quay"),
            "--description Ferries",
            json!({"name": "quay", "description": "Ferries"}),
        ),
        (
            without,
            "--name pier",
            json!({"name": "pier", "description": ""}),
        ),
    ] {
        let world = world(2);
        let words = format!("model-groups update quay {words} --output json");
        expect_found(&world, &there);
        let dry = data(&run(&world, &format!("{words} --dry-run")));
        for field in ["name", "description"] {
            assert_eq!(dry[field], sent[field]);
        }
        expect_found(&world, &there);
        world.expect(Expect::put(one(1)).json(sent), 200, group(1, "pier"));
        assert_eq!(data(&run(&world, &words)), group(1, "pier"));
        world.done();
    }
}

#[test]
fn only_create_can_set_the_source_and_the_rules() {
    let world = world(0);
    for flag in ["--source-type S3", "--file x.json"] {
        let error = failure(&run(&world, &format!("model-groups update quay {flag}")), 2);
        assert!(error.contains("unexpected argument"), "{error}");
    }
    let create = help(&world, "model-groups create");
    assert!(create.contains("`rule_configurations`"), "{create}");
    assert!(create.contains("no `export` and no `import`"), "{create}");
    assert!(create.contains("`model-rule-instances`"), "{create}");
    let update = help(&world, "model-groups update");
    assert!(update.contains("Only `create`"), "{update}");
    assert!(update.contains("`model-rule-instances`"), "{update}");
    for verb in ["export", "import", "replace"] {
        let error = failure(&run(&world, &format!("model-groups {verb}")), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}

/// The service deletes a group softly: it leaves the list, and stays readable by its ID.
#[test]
fn a_deleted_group_can_still_be_read() {
    let world = world(3);
    world.expect(page(PATH, 0), 200, answer(&[group(1, "quay")], 1));
    let delete = Expect::delete(one(1)).bearer(&world.tenant.access_token);
    world.fixture.expect(delete, Reply::empty(204));
    let deleted = run(&world, "model-groups delete quay --force");
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    let status = deleted.stderr_text();
    assert!(
        status.contains("requested the deletion of the security group"),
        "{status}"
    );

    let mut gone = group(1, "quay");
    gone["is_tombstone"] = true.into();
    world.expect(Expect::get(one(1)), 200, gone.clone());
    world.expect(page(PATH, 0), 200, answer(&[], 0));
    let read = run(
        &world,
        &format!("model-groups get {} --output json", uuid(1)),
    );
    assert_eq!(data(&read), gone);
    assert!(read.stderr_text().contains("is marked as deleted"));
    world.done();
}
