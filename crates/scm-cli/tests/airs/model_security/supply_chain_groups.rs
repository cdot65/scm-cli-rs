//! `scm airs model-security supply-chain-groups`: which rules a skill or a model has to pass. A change must not
//! lose one of their members.

use std::fs;

use scm_cli_test_harness::Reply;

use super::*;

pub(super) const PATH: &str = "/aims/mgmt/v1/supply-chain-security-groups";

/// The number of the group in most tests.
pub(super) const GROUP: usize = 1;

/// A member as the service sums it up. `rope` is a field that neither `scm` nor the SDK knows.
pub(super) fn member(number: usize, kind: &str, source: &str) -> Value {
    json!({
        "artifact_sg_uuid": uuid(number), "artifact_type": kind, "source_type": source,
        "enabled_rule_count": 4, "state": "ACTIVE", "version": 2, "rope": "hemp",
    })
}

/// A group as only `get` shows it.
pub(super) fn group(number: usize, name: &str, models: &[Value], skills: &[Value]) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1029384756", "name": name, "description": "Bound for the north",
        "state": "ACTIVE", "version": 6, "is_tombstone": false, "created_at": "2026-12-01T08:00:00Z",
        "updated_at": "2026-12-02T08:00:00Z", "model_security_groups": models,
        "skill_security_groups": skills, "flag": {"colour": "blue"},
    })
}

/// The group `convoy` with a member for models and one for skills.
pub(super) fn convoy() -> Value {
    group(
        GROUP,
        "convoy",
        &[member(11, "MODEL", "S3")],
        &[member(12, "SKILL", "LOCAL")],
    )
}

/// The same as the list has it: with counts in the place of the members.
fn in_list(group: &Value) -> Value {
    let mut item = group.clone();
    if let Some(fields) = item.as_object_mut() {
        fields.remove("model_security_groups");
        fields.remove("skill_security_groups");
    }
    item["artifact_sg_count"] = 2.into();
    item["model_source_types"] = json!(["S3"]);
    item["enabled_model_rule_count"] = 31.into();
    item["enabled_skill_rule_count"] = 47.into();
    item
}

pub(super) fn one(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

/// Expects a look for a group by its name.
pub(super) fn expect_listed(world: &World, group: &Value) {
    let answer = listed("supply_chain_security_groups", &[in_list(group)], 1);
    world.expect(page(PATH, 0), 200, answer);
}

pub(super) fn expect_got(world: &World, group: &Value) {
    let id = group["uuid"].as_str().unwrap_or_default();
    world.expect(Expect::get(format!("{PATH}/{id}")), 200, group.clone());
}

/// A definition file for `--file`.
#[track_caller]
pub(super) fn file(world: &World, content: &Value) -> String {
    let path = world.sandbox.home().join("definition.json");
    fs::write(&path, content.to_string()).unwrap_or_else(|error| panic!("{error}"));
    path.display().to_string()
}

#[test]
fn every_page_is_read() {
    let world = world(1);
    let all: Vec<Value> = (0..101)
        .map(|number| in_list(&group(number, &format!("convoy-{number}"), &[], &[])))
        .collect();
    let answer = |items: &[Value]| listed("supply_chain_security_groups", items, 101);
    world.expect(page(PATH, 0), 200, answer(&all[..100]));
    world.expect(page(PATH, 100), 200, answer(&all[100..]));
    let shown = data(&run(&world, "supply-chain-groups list --all --output json"));
    assert_eq!(shown, json!(all));
    world.done();
}

#[test]
fn people_see_how_many_members_and_rules_there_are() {
    let world = world(3);
    expect_listed(&world, &convoy());
    let table = run(&world, "supply-chain-groups list --output table");
    let table = table.stdout_text();
    for text in [
        "convoy",
        &uuid(GROUP),
        "Bound for the north",
        "S3",
        "31",
        "47",
    ] {
        assert!(table.contains(text), "{table}");
    }
    // A number that the service did not send is no 0.
    let mut without = in_list(&convoy());
    if let Some(fields) = without.as_object_mut() {
        fields.remove("enabled_skill_rule_count");
    }
    let answer = listed("supply_chain_security_groups", &[without.clone()], 1);
    world.expect(page(PATH, 0), 200, answer);
    let shown = data(&run(&world, "supply-chain-groups list --output json"));
    assert_eq!(shown, json!([without]));

    expect_listed(&world, &convoy());
    expect_got(&world, &convoy());
    let shown = data(&run(&world, "supply-chain-groups get convoy --output json"));
    assert_eq!(shown, convoy());
    world.done();
}

#[test]
fn the_service_filters_by_the_sources_of_models() {
    let world = world(1);
    let request = page(PATH, 0)
        .query("source_types", "GCS")
        .query("source_types", "AZURE");
    let answer = listed("supply_chain_security_groups", &[], 0);
    world.expect(request, 200, answer);
    let words = "supply-chain-groups list --source-type GCS --source-type AZURE --output json";
    assert_eq!(data(&run(&world, words)), json!([]));
    let error = failure(
        &run(&world, "supply-chain-groups list --source-type s3cret"),
        2,
    );
    assert!(!error.contains("s3cret"), "{error}");
    world.done();
}

#[test]
fn create_sends_the_members_of_a_file() {
    let world = world(1);
    let rules = json!({
        uuid(71): {"state": "BLOCKING", "field_values": {"approved_licenses": ["mit"]}},
        uuid(72): {"state": "DISABLED"},
    });
    let definition = json!({
        "name": "convoy", "description": "Bound for the north",
        "model_security_groups": [{"source_type": "S3", "rule_configurations": rules}],
        "skill_security_groups": [{}],
    });
    // The service wants a source for skills too, and ignores it.
    let mut sent = definition.clone();
    sent["skill_security_groups"][0]["source_type"] = "LOCAL".into();
    let words = format!(
        "supply-chain-groups create --file {} --output json",
        file(&world, &definition)
    );
    assert_eq!(data(&run(&world, &format!("{words} --dry-run"))), sent);
    world.expect(Expect::post(PATH).json(sent), 201, convoy());
    assert_eq!(data(&run(&world, &words)), convoy());
    world.done();
}

/// A rule that a typing error leaves at its default would let something through, and so would a member that is
/// not there.
#[test]
fn a_definition_that_would_not_become_what_it_says_is_refused() {
    let world = world(0);
    let models = |member: Value| json!({"name": "convoy", "model_security_groups": [member]});
    let skills = |members: Value| json!({"name": "convoy", "skill_security_groups": members});
    let rule = |id: &str, rule: Value| {
        models(json!({"source_type": "S3", "rule_configurations": {id: rule}}))
    };
    for (definition, named) in [
        (json!({"name": "convoy"}), "at least one member"),
        (
            json!({"name": "convoy", "model_security_groups": [], "skill_security_groups": null}),
            "at least one member",
        ),
        (skills(json!([{}, {}])), "only one member for skills"),
        (skills(json!([{"source_type": "S3"}])), "`source_type`"),
        (
            skills(json!({"source_type": "LOCAL"})),
            "`skill_security_groups`",
        ),
        (skills(json!(["s3cret"])), "`skill_security_groups`"),
        (models(json!({})), "`source_type`"),
        (models(json!({"source_type": "s3cret"})), "source_type"),
        (
            models(json!({"source_type": "S3", "rules": "s3cret"})),
            "`rules`",
        ),
        (
            json!({"name": "convoy", "skills": "s3cret", "model_security_groups": [{"source_type": "S3"}]}),
            "`skills`",
        ),
        (
            rule("hull", json!({"state": "BLOCKING"})),
            "`rule_configurations`",
        ),
        (rule(&uuid(71), json!({"state": "s3cret"})), "`state`"),
        (
            rule(&uuid(71), json!({"field_values": {"deny_org": ["s3cret"]}})),
            "`deny_orgs`",
        ),
    ] {
        let content = file(&world, &definition);
        for more in ["", " --dry-run"] {
            let words = format!("supply-chain-groups create --file {content}{more}");
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains(named), "{named}: {error}");
            assert!(!error.contains("s3cret"), "{error}");
        }
    }
    // No flag can say who its members are.
    let error = failure(&run(&world, "supply-chain-groups create"), 2);
    assert!(error.contains("--file"), "{error}");
    failure(&run(&world, "supply-chain-groups create --name convoy"), 2);
    world.done();
}

#[test]
fn a_new_group_without_what_was_sent_is_not_reported_as_created() {
    let definition = json!({
        "name": "convoy", "description": "Bound for the north",
        "model_security_groups": [{"source_type": "S3"}], "skill_security_groups": [{}],
    });
    let with = |field: &str, value: Value| {
        let mut other = convoy();
        other[field] = value;
        other
    };
    for (answer, named) in [
        (with("skill_security_groups", json!([])), "skill"),
        (with("model_security_groups", json!([])), "model"),
        (
            with("model_security_groups", json!([member(11, "MODEL", "GCS")])),
            "model",
        ),
        (with("name", "raft".into()), "`name`"),
        (with("description", "Adrift".into()), "`description`"),
    ] {
        let world = world(1);
        world.expect(Expect::post(PATH).any_body(), 201, answer);
        let words = format!(
            "supply-chain-groups create --file {}",
            file(&world, &definition)
        );
        let error = failure(&run(&world, &words), 1);
        assert!(error.contains(named), "{named}: {error}");
        assert!(error.contains("may already have acted"), "{error}");
        assert!(!error.contains("created "), "{error}");
        world.done();
    }
}

/// The list leaves the members out, and the service takes changes alone.
#[test]
fn an_update_sends_only_what_is_different() {
    let world = world(3);
    let mut result = convoy();
    result["description"] = "Bound for the south".into();
    let words = "supply-chain-groups update convoy --name convoy --output json --description";
    let args: Vec<&str> = "airs model-security"
        .split(' ')
        .chain(words.split(' '))
        .chain(["Bound for the south"])
        .collect();
    let find = || {
        expect_listed(&world, &convoy());
        expect_got(&world, &convoy());
    };
    find();
    let dry = done(world.runner(&[&args[..], &["--dry-run"]].concat()).run());
    assert_eq!(data(&dry), result);
    find();
    let sent = json!({"description": "Bound for the south"});
    world.expect(Expect::patch(one(GROUP)).json(sent), 200, result.clone());
    assert_eq!(data(&done(world.runner(&args).run())), result);

    find();
    let same = run(
        &world,
        "supply-chain-groups update convoy --name convoy --output json",
    );
    assert_eq!(data(&same), convoy());
    assert!(same.stderr_text().contains("nothing changed"));
    world.done();
}

#[test]
fn an_update_that_lost_a_member_or_the_change_is_an_error() {
    let with = |field: &str, value: Value| {
        let mut other = convoy();
        other["name"] = "raft".into();
        other[field] = value;
        other
    };
    let mut fewer = member(12, "SKILL", "LOCAL");
    fewer["enabled_rule_count"] = 1.into();
    for (answer, named) in [
        (with("name", "convoy".into()), "`name`".to_owned()),
        (with("skill_security_groups", json!([])), uuid(12)),
        (with("skill_security_groups", json!([fewer])), uuid(12)),
        // This one was not to change.
        (with("description", "Adrift".into()), "`description`".into()),
    ] {
        let world = world(1);
        expect_listed(&world, &convoy());
        expect_got(&world, &convoy());
        let sent = json!({"name": "raft"});
        world.expect(Expect::patch(one(GROUP)).json(sent), 200, answer);
        let words = "supply-chain-groups update convoy --name raft";
        let error = failure(&run(&world, words), 1);
        assert!(error.contains(&named), "{named}: {error}");
        assert!(error.contains("may already have acted"), "{error}");
        world.done();
    }
}

#[test]
fn a_deletion_says_how_many_members_go_with_the_group() {
    let world = world(4);
    expect_listed(&world, &convoy());
    expect_got(&world, &convoy());
    let dry = run(&world, "supply-chain-groups delete convoy --dry-run");
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    let status = dry.stderr_text();
    let expected = "would request the deletion of the supply chain group convoy";
    assert!(status.contains(expected), "{status}");
    assert!(status.contains("with its 2 members"), "{status}");

    // The service may not say who they are.
    let mut unknown = convoy();
    if let Some(fields) = unknown.as_object_mut() {
        fields.remove("skill_security_groups");
    }
    expect_listed(&world, &unknown);
    expect_got(&world, &unknown);
    let dry = run(&world, "supply-chain-groups delete convoy --dry-run");
    let status = dry.stderr_text();
    assert!(status.contains("did not say how many"), "{status}");

    expect_listed(&world, &convoy());
    let delete = Expect::delete(one(GROUP)).bearer(&world.tenant.access_token);
    world.fixture.expect(delete, Reply::empty(204));
    let deleted = run(&world, "supply-chain-groups delete convoy --force");
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    let status = deleted.stderr_text();
    assert!(status.contains("requested the deletion"), "{status}");
    world.done();
}

#[test]
fn a_deleted_group_is_shown_but_not_changed() {
    let world = world(2);
    let mut gone = convoy();
    gone["is_tombstone"] = true.into();
    let id = uuid(GROUP);
    let expect_gone = || {
        expect_got(&world, &gone);
        let nothing = listed("supply_chain_security_groups", &[], 0);
        world.expect(page(PATH, 0), 200, nothing);
    };
    expect_gone();
    let read = run(
        &world,
        &format!("supply-chain-groups get {id} --output json"),
    );
    assert_eq!(data(&read), gone);
    assert!(read.stderr_text().contains("is marked as deleted"));
    expect_gone();
    let words = format!("supply-chain-groups update {id} --name raft");
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("nothing changed"), "{error}");
    world.done();
}

/// The service sums the members up, without the settings of their rules.
#[test]
fn a_group_cannot_be_exported() {
    let world = world(0);
    for verb in ["export", "import", "replace"] {
        let words = format!("supply-chain-groups {verb}");
        let error = failure(&run(&world, &words), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    for flag in ["--file x.json", "--source-type S3"] {
        let words = format!("supply-chain-groups update convoy {flag}");
        let error = failure(&run(&world, &words), 2);
        assert!(error.contains("unexpected argument"), "{error}");
    }
    let create = help(&world, "supply-chain-groups create");
    for text in [
        "no `export` and no `import`",
        "`model_security_groups`",
        "`skill_security_groups`",
        "default",
    ] {
        assert!(create.contains(text), "{create}");
    }
    let update = help(&world, "supply-chain-groups update");
    assert!(update.contains("`supply-chain-group-members`"), "{update}");
    world.done();
}

#[test]
fn the_old_wordings_name_the_new_ones() {
    let world = world(0);
    let (group, id) = (uuid(GROUP), uuid(5));
    for (words, new) in [
        (
            "create --config s3cret".to_owned(),
            "`scm airs model-security supply-chain-groups create --file`",
        ),
        (
            format!("update {group} --config s3cret"),
            "`scm airs model-security supply-chain-group-members`",
        ),
        (
            format!("rule-instances list {group}"),
            "`scm airs model-security supply-chain-rule-instances list --supply-chain-group`",
        ),
        (
            format!("rule-instances get {group} {id}"),
            "`scm airs model-security supply-chain-rule-instances get --supply-chain-group`",
        ),
        (
            format!("rule-instances update {group} --config s3cret"),
            "`scm airs model-security supply-chain-rule-instances update --supply-chain-group`",
        ),
    ] {
        let error = failure(&run(&world, &format!("supply-chain-groups {words}")), 2);
        assert!(error.contains(new), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
    world.done();
}
