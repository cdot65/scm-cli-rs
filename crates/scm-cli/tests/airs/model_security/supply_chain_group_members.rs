//! `scm airs model-security supply-chain-group-members`: the members are changed with a call for the whole
//! group, so each test looks at what happens to the others.

use super::supply_chain_groups::{
    GROUP, convoy, expect_got, expect_listed, file, group, member, one,
};
use super::*;

const LIST: &str = "supply-chain-group-members list --supply-chain-group convoy --output json";
const CREATE: &str = "supply-chain-group-members create --supply-chain-group convoy --output json";

/// The words that delete the member with this number.
fn delete(number: usize, more: &str) -> String {
    format!(
        "supply-chain-group-members delete {} --supply-chain-group convoy {more}",
        uuid(number)
    )
}

/// The group `convoy` with these members.
fn with(models: &[Value], skills: &[Value]) -> Value {
    group(GROUP, "convoy", models, skills)
}

fn change(operation: Value) -> Expect {
    Expect::patch(one(GROUP)).json(json!({"operations": [operation]}))
}

/// Expects a look for the group by its name, and that many for its members.
fn expect_members(world: &World, group: &Value, times: usize) {
    expect_listed(world, group);
    for _ in 0..times {
        expect_got(world, group);
    }
}

#[test]
fn both_kinds_are_listed() {
    let world = world(2);
    expect_members(&world, &convoy(), 1);
    let both = json!([member(11, "MODEL", "S3"), member(12, "SKILL", "LOCAL")]);
    assert_eq!(data(&run(&world, LIST)), both);
    expect_members(&world, &convoy(), 1);
    let words = "supply-chain-group-members list --supply-chain-group convoy --output table";
    let table = run(&world, words);
    let table = table.stdout_text();
    for text in [&uuid(11), &uuid(12), "MODEL", "SKILL", "S3", "ACTIVE", "4"] {
        assert!(table.contains(text), "{table}");
    }
    world.done();
}

/// A list without one kind would look as if there were none of it.
#[test]
fn members_that_the_service_does_not_name_are_not_taken_for_none() {
    for kind in ["model_security_groups", "skill_security_groups"] {
        let mut unknown = convoy();
        if let Some(fields) = unknown.as_object_mut() {
            fields.remove(kind);
        }
        for (words, times) in [
            (LIST.to_owned(), 1),
            (format!("{CREATE} --artifact-type SKILL"), 1),
            (format!("{CREATE} --artifact-type SKILL --dry-run"), 1),
            (delete(11, "--force"), 1),
        ] {
            let world = world(1);
            expect_members(&world, &unknown, times);
            failure(&run(&world, &words), 1);
            world.done();
        }
    }
}

#[test]
fn a_new_member_leaves_the_others_alone() {
    let world = world(3);
    let sent = json!({
        "operation": "CREATE", "artifact_type": "MODEL", "payload": {"source_type": "GCS"},
    });
    let new = member(13, "MODEL", "GCS");
    // The versions of the others may count with the change.
    let mut first = member(11, "MODEL", "S3");
    first["version"] = 3.into();
    let after = with(&[new.clone(), first], &[member(12, "SKILL", "LOCAL")]);
    let words = format!("{CREATE} --artifact-type MODEL --source-type GCS");

    expect_members(&world, &convoy(), 1);
    let dry = run(&world, &format!("{words} --dry-run"));
    assert_eq!(
        data(&dry),
        json!({"artifact_type": "MODEL", "source_type": "GCS"})
    );
    let what =
        "a supply chain group member for models from GCS, with the default settings of every rule";
    let status = dry.stderr_text();
    assert!(status.contains(&format!("would create {what}")), "{status}");

    expect_members(&world, &convoy(), 1);
    world.expect(change(sent), 200, after);
    let created = run(&world, &words);
    assert_eq!(data(&created), new);
    let status = created.stderr_text();
    assert!(status.contains(&format!("created {what}")), "{status}");

    // By a file, with settings of its own.
    let rules = json!({uuid(71): {"state": "BLOCKING"}, uuid(72): {"state": "DISABLED"}});
    let definition = file(
        &world,
        &json!({"artifact_type": "SKILL", "rule_configurations": rules}),
    );
    let before = with(&[member(11, "MODEL", "S3")], &[]);
    // The service may say that skills have no source.
    let mut new = member(12, "SKILL", "LOCAL");
    new["source_type"] = Value::Null;
    let after = with(&[member(11, "MODEL", "S3")], std::slice::from_ref(&new));
    expect_members(&world, &before, 1);
    let sent = json!({
        "operation": "CREATE", "artifact_type": "SKILL",
        "payload": {"source_type": "LOCAL", "rule_configurations": rules},
    });
    world.expect(change(sent), 200, after);
    let created = run(&world, &format!("{CREATE} --file {definition}"));
    assert_eq!(data(&created), new);
    let status = created.stderr_text();
    let what = "for skills, with its own settings of 2 rules and the default ones of the others";
    assert!(status.contains(what), "{status}");
    world.done();
}

#[test]
fn a_group_has_only_one_member_for_skills() {
    let world = world(2);
    for more in ["", " --dry-run"] {
        expect_members(&world, &convoy(), 1);
        let words = format!("{CREATE} --artifact-type SKILL{more}");
        let error = failure(&run(&world, &words), 1);
        assert!(error.contains("already has a member for skills"), "{error}");
        assert!(error.contains(&uuid(12)), "{error}");
        assert!(error.contains("nothing changed"), "{error}");
    }
    world.done();
}

#[test]
fn a_member_that_would_not_become_what_was_said_is_refused() {
    let world = world(0);
    for (definition, named) in [
        (json!({"source_type": "S3"}), "`artifact_type`"),
        (json!({"artifact_type": "s3cret"}), "`artifact_type`"),
        (json!({"artifact_type": "MODEL"}), "`source_type`"),
        (
            json!({"artifact_type": "MODEL", "source_type": "s3cret"}),
            "`source_type`",
        ),
        (
            json!({"artifact_type": "SKILL", "source_type": "S3"}),
            "`source_type`",
        ),
        (
            json!({"artifact_type": "SKILL", "rules": "s3cret"}),
            "`rules`",
        ),
        (
            json!({"artifact_type": "SKILL", "rule_configurations": {uuid(71): {"state": "s3cret"}}}),
            "`state`",
        ),
        (
            json!({"artifact_type": "SKILL", "rule_configurations": {"hull": {}}}),
            "`rule_configurations`",
        ),
        (
            json!({"artifact_type": "SKILL", "rule_configurations": ["s3cret"]}),
            "`rule_configurations`",
        ),
    ] {
        let content = file(&world, &definition);
        let error = failure(&run(&world, &format!("{CREATE} --file {content}")), 1);
        assert!(error.contains(named), "{named}: {error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
    world.done();
}

#[test]
fn an_answer_that_does_not_fit_the_new_member_is_an_error() {
    let old = || member(11, "MODEL", "S3");
    let skill = || member(12, "SKILL", "LOCAL");
    let new = || member(13, "MODEL", "GCS");
    let mut weaker = skill();
    weaker["enabled_rule_count"] = 0.into();
    let mut renamed = with(&[old(), new()], &[skill()]);
    renamed["name"] = "raft".into();
    let mut unknown = with(&[old(), new()], &[]);
    if let Some(fields) = unknown.as_object_mut() {
        fields.remove("skill_security_groups");
    }
    for (after, named) in [
        (convoy(), "new member".to_owned()),
        (
            with(&[old(), member(13, "MODEL", "AZURE")], &[skill()]),
            "new member".into(),
        ),
        (
            with(&[old(), new(), member(14, "MODEL", "GCS")], &[skill()]),
            "new member".into(),
        ),
        (with(&[new()], &[skill()]), uuid(11)),
        (with(&[old(), new()], &[]), uuid(12)),
        (with(&[old(), new()], &[weaker]), uuid(12)),
        (
            with(&[member(11, "MODEL", "AZURE"), new()], &[skill()]),
            uuid(11),
        ),
        (renamed, "`name`".into()),
        (unknown, "members".into()),
    ] {
        let world = world(1);
        expect_members(&world, &convoy(), 1);
        world.expect(Expect::patch(one(GROUP)).any_body(), 200, after);
        let words = format!("{CREATE} --artifact-type MODEL --source-type GCS");
        let error = failure(&run(&world, &words), 1);
        assert!(error.contains(&named), "{named}: {error}");
        assert!(error.contains("may already have acted"), "{error}");
        assert!(!error.contains("created "), "{error}");
        world.done();
    }
}

/// The service may allow it, and the one that is there already is not the new one.
#[test]
fn a_second_member_for_a_source_is_told_from_the_first() {
    let world = world(2);
    let words = format!("{CREATE} --artifact-type MODEL --source-type S3");
    let new = member(13, "MODEL", "S3");
    let models = [member(11, "MODEL", "S3"), new.clone()];
    let after = with(&models, &[member(12, "SKILL", "LOCAL")]);
    expect_members(&world, &convoy(), 1);
    world.expect(Expect::patch(one(GROUP)).any_body(), 200, after);
    assert_eq!(data(&run(&world, &words)), new);

    expect_members(&world, &convoy(), 1);
    world.expect(Expect::patch(one(GROUP)).any_body(), 200, convoy());
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("new member"), "{error}");
    assert!(error.contains("may already have acted"), "{error}");
    assert!(!error.contains("created "), "{error}");
    world.done();
}

#[test]
fn only_the_member_that_was_named_is_deleted() {
    let world = world(4);
    expect_members(&world, &convoy(), 2);
    let dry = run(&world, &delete(12, "--dry-run"));
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    let status = dry.stderr_text();
    for text in [
        &uuid(12),
        "is for skills",
        "4 rules",
        "no other member for skills",
        "nothing changed",
    ] {
        assert!(status.contains(text), "{status}");
    }

    expect_members(&world, &convoy(), 2);
    let sent = json!({
        "operation": "DELETE", "artifact_type": "SKILL", "artifact_sg_uuid": uuid(12),
    });
    let after = with(&[member(11, "MODEL", "S3")], &[]);
    world.expect(change(sent), 200, after);
    let deleted = run(&world, &delete(12, "--force"));
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    assert!(
        deleted
            .stderr_text()
            .contains("deleted the supply chain group member")
    );

    // Another one is left for models, so the warning is a shorter one.
    let models = [member(11, "MODEL", "S3"), member(13, "MODEL", "GCS")];
    expect_members(&world, &with(&models, &[]), 2);
    let dry = run(&world, &delete(13, "--dry-run"));
    let status = dry.stderr_text();
    assert!(status.contains("is for models from GCS"), "{status}");
    assert!(!status.contains("no other member"), "{status}");
    world.done();
}

#[test]
fn the_last_member_is_not_deleted() {
    let world = world(3);
    let last = with(&[], &[member(12, "SKILL", "LOCAL")]);
    for more in ["--dry-run", "--force"] {
        expect_members(&world, &last, 2);
        let error = failure(&run(&world, &delete(12, more)), 1);
        assert!(error.contains("the last member"), "{error}");
        assert!(error.contains("nothing changed"), "{error}");
        assert!(error.contains("supply-chain-groups delete"), "{error}");
    }
    world.done();
}

#[test]
fn an_answer_that_does_not_fit_the_deletion_is_an_error() {
    let old = || member(11, "MODEL", "S3");
    let other = || member(13, "MODEL", "GCS");
    let before = with(&[old(), other()], &[member(12, "SKILL", "LOCAL")]);
    for (after, named) in [
        (before.clone(), uuid(12)),
        (with(&[old()], &[]), uuid(13)),
        (with(&[], &[]), uuid(11)),
    ] {
        let world = world(2);
        expect_members(&world, &before, 2);
        world.expect(Expect::patch(one(GROUP)).any_body(), 200, after);
        let error = failure(&run(&world, &delete(12, "--force")), 1);
        assert!(error.contains(&named), "{named}: {error}");
        assert!(error.contains("may already have acted"), "{error}");
        assert!(!error.contains("deleted the"), "{error}");
        world.done();
    }
}

/// Somebody else can change the group while the question is open.
#[test]
fn a_member_that_is_gone_by_then_is_not_deleted() {
    let world = world(2);
    expect_members(&world, &convoy(), 1);
    expect_got(&world, &with(&[member(11, "MODEL", "S3")], &[]));
    let error = failure(&run(&world, &delete(12, "--force")), 1);
    assert!(error.contains("no longer"), "{error}");
    world.done();
}

/// `scm` cannot tell the service what kind it is.
#[test]
fn a_member_of_a_kind_that_scm_does_not_know_is_not_deleted() {
    // A deletion signs in again after the question.
    for (more, sign_ins) in [("--dry-run", 1), ("--force", 2)] {
        let world = world(sign_ins);
        let odd = with(&[member(11, "RAFT", "S3")], &[member(12, "SKILL", "LOCAL")]);
        expect_members(&world, &odd, 2);
        let error = failure(&run(&world, &delete(11, more)), 1);
        assert!(error.contains("does not know"), "{error}");
        world.done();
    }
}

#[test]
fn nothing_is_changed_in_a_group_that_is_marked_as_deleted() {
    let world = world(2);
    let mut gone = convoy();
    gone["is_tombstone"] = true.into();
    let id = uuid(GROUP);
    let member = uuid(12);
    for words in [
        format!("create --supply-chain-group {id} --artifact-type MODEL --source-type S3"),
        format!("delete {member} --supply-chain-group {id} --force"),
    ] {
        expect_got(&world, &gone);
        let nothing = listed("supply_chain_security_groups", &[], 0);
        world.expect(page(super::supply_chain_groups::PATH, 0), 200, nothing);
        let words = format!("supply-chain-group-members {words}");
        let error = failure(&run(&world, &words), 1);
        let expected = "`--supply-chain-group`: nothing changed";
        assert!(error.contains(expected), "{error}");
    }
    world.done();
}

#[test]
fn a_member_is_changed_through_its_rule_instances() {
    let world = world(0);
    for verb in ["get", "update", "replace", "export", "import"] {
        let words = format!("supply-chain-group-members {verb}");
        let error = failure(&run(&world, &words), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    let help = help(&world, "supply-chain-group-members create");
    for text in [
        "`rule_configurations`",
        "`supply-chain-rule-instances`",
        "default",
    ] {
        assert!(help.contains(text), "{help}");
    }
    world.done();
}
