//! `move` of rules and sections.

use super::*;

fn entry(kind: &str, number: usize, section: Option<usize>) -> Value {
    let word = if kind == "SC" { "section" } else { "rule" };
    let mut entry =
        json!({"id": id(kind, number), "name": format!("{word} {number}"), "type": word});
    if let Some(section) = section {
        entry["section"] = json!({"id": id("SC", section), "name": format!("section {section}")});
    }
    entry
}

fn default_rule() -> Value {
    let mut rule = entry("RL", 9, None);
    rule["isBaseline"] = true.into();
    rule
}

fn at(kind: &str, number: usize) -> Expect {
    let kinds = if kind == "SC" { "sections" } else { "rules" };
    one(&format!("/policy/security/{kinds}/{}", id(kind, number)))
}

fn moves(kind: &str, number: usize, target: Value) -> Expect {
    let subject = json!({"type": kind, "id": id(if kind == "Rule" { "RL" } else { "SC" }, number)});
    Expect::patch("/seb-api/v1/policy/security/positions")
        .json(json!({"moves": [{"subject": subject, "target": target}]}))
}

fn moved() -> Value {
    json!({"message": "done", "itemsUpdated": 1})
}

fn list(world: &World, entries: &[Value]) {
    world.expect(whole_page("/policy/security"), 200, listed(entries));
}

/// The other rule says which section it is.
#[test]
fn a_rule_goes_before_another_one() {
    let world = World::new(1);
    let (before, after) = (entry("RL", 1, None), entry("RL", 1, Some(5)));
    world.expect(at("RL", 1), 200, before);
    world.expect(at("RL", 2).times(2), 200, entry("RL", 2, Some(5)));
    let anchor = json!({"type": "Rule", "id": id("RL", 2)});
    let target = json!({"position": "before", "anchor": anchor, "sectionId": id("SC", 5)});
    world.expect(moves("Rule", 1, target), 200, moved());
    world.expect(at("RL", 1), 200, after.clone());
    let section = entry("SC", 5, None);
    list(
        &world,
        &[section, after, entry("RL", 2, Some(5)), default_rule()],
    );
    let run = world.run(
        "policy security-rules move",
        &[&id("RL", 1), "--before", &id("RL", 2)],
    );
    let said = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{said}");
    assert!(said.contains("to the place before"), "{said}");
    assert!(said.contains("scm browser publish"), "{said}");
    world.done();
}

#[test]
fn a_rule_goes_into_a_section_and_out_of_it() {
    let world = World::new(3);
    let (out, within) = (entry("RL", 1, None), entry("RL", 1, Some(5)));
    world.expect(at("RL", 1), 200, out.clone());
    let target = json!({"position": "bottom", "sectionId": id("SC", 5)});
    world.expect(moves("Rule", 1, target), 200, moved());
    world.expect(at("RL", 1).times(3), 200, within.clone());
    let other = entry("RL", 2, Some(5));
    list(
        &world,
        &[entry("SC", 5, None), other, within, entry("RL", 3, None)],
    );
    let (rule, section) = (id("RL", 1), id("SC", 5));
    let words = "policy security-rules move";
    let run = world.run(words, &[&rule, "--bottom", "--section-id", &section]);
    let said = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{said}");
    assert!(
        said.contains(&format!("into the section {section}")),
        "{said}"
    );

    let run = world.run(words, &[&rule, "--top", "--dry-run"]);
    let said = run.stderr_text();
    assert!(said.contains("out of the section `section 5`"), "{said}");
    let target = json!({"position": "top", "sectionId": null});
    world.expect(moves("Rule", 1, target), 200, moved());
    world.expect(at("RL", 1), 200, out.clone());
    list(
        &world,
        &[out, entry("SC", 5, None), entry("RL", 2, Some(5))],
    );
    let run = world.run(words, &[&rule, "--top"]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// The default rule is always the last one, so what goes to the end is before it.
#[test]
fn a_section_goes_to_the_end() {
    let world = World::new(1);
    world.expect(at("SC", 5).times(2), 200, entry("SC", 5, None));
    let target = json!({"position": "bottom"});
    world.expect(moves("Section", 5, target), 200, moved());
    let within = entry("RL", 2, Some(5));
    list(
        &world,
        &[
            entry("RL", 1, None),
            entry("SC", 5, None),
            within,
            default_rule(),
        ],
    );
    let run = world.run("policy security-sections move --bottom", &[&id("SC", 5)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn a_move_that_did_not_happen_is_an_error() {
    let world = World::new(2);
    let rule = entry("RL", 1, None);
    world.expect(at("RL", 1).times(4), 200, rule.clone());
    world.expect(at("RL", 2).times(2), 200, entry("RL", 2, None));
    let anchor = json!({"type": "Rule", "id": id("RL", 2)});
    let target = json!({"position": "after", "anchor": anchor, "sectionId": null});
    world.expect(moves("Rule", 1, target), 200, moved());
    list(&world, &[rule, entry("RL", 2, None)]);
    let words = "policy security-rules move";
    let run = world.run(words, &[&id("RL", 1), "--after", &id("RL", 2)]);
    let error = failure(&run, 1);
    assert!(error.contains("not at that place"), "{error}");

    let target = json!({"position": "top", "sectionId": id("SC", 5)});
    world.expect(moves("Rule", 1, target), 200, moved());
    let run = world.run(
        words,
        &[&id("RL", 1), "--top", "--section-id", &id("SC", 5)],
    );
    let error = failure(&run, 1);
    assert!(error.contains("not in the section"), "{error}");
    world.done();
}

/// Next to another one is not somewhere on that side of it. What is inside a section is not between two others.
#[test]
fn a_move_ends_directly_next_to_the_other_one() {
    let first = |number| entry("RL", number, None);
    let section = || [entry("SC", 5, None), entry("RL", 6, Some(5))];
    for (side, policy, is_right) in [
        ("before", vec![first(1), first(2), first(3)], false),
        ("after", vec![first(3), first(2), first(1)], false),
        ("before", vec![first(2), first(1), first(3)], true),
        ("after", vec![first(3), first(1), first(2)], true),
    ] {
        let world = World::new(1);
        world.expect(at("RL", 1).times(2), 200, first(1));
        world.expect(at("RL", 3).times(2), 200, first(3));
        let anchor = json!({"type": "Rule", "id": id("RL", 3)});
        let target = json!({"position": side, "anchor": anchor, "sectionId": null});
        world.expect(moves("Rule", 1, target), 200, moved());
        let policy: Vec<Value> = section().into_iter().chain(policy).collect();
        list(&world, &[&policy[..], &[default_rule()]].concat());
        let run = world.run(
            "policy security-rules move",
            &[&id("RL", 1), &format!("--{side}"), &id("RL", 3)],
        );
        match is_right {
            true => assert_eq!(run.code(), Some(0), "{}", run.stderr_text()),
            false => assert!(failure(&run, 1).contains("not at that place")),
        }
        world.done();
    }

    let world = World::new(1);
    world.expect(at("SC", 5).times(2), 200, entry("SC", 5, None));
    world.expect(at("SC", 7), 200, entry("SC", 7, None));
    let anchor = json!({"type": "Section", "id": id("SC", 7)});
    let target = json!({"position": "before", "anchor": anchor});
    world.expect(moves("Section", 5, target), 200, moved());
    let policy = [&section()[..], &[entry("SC", 7, None), default_rule()]].concat();
    list(&world, &policy);
    let run = world.run(
        "policy security-sections move",
        &[&id("SC", 5), "--before", &id("SC", 7)],
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn nothing_moves_a_default_rule_or_goes_next_to_it() {
    let world = World::new(3);
    world.expect(at("RL", 9).times(3), 200, default_rule());
    world.expect(at("RL", 1).times(2), 200, entry("RL", 1, None));
    let words = "policy security-rules move";
    let run = world.run(words, &[&id("RL", 9), "--top"]);
    let error = failure(&run, 1);
    assert!(error.contains("default rule"), "{error}");
    for side in ["--before", "--after"] {
        let run = world.run(words, &[&id("RL", 1), side, &id("RL", 9), "--dry-run"]);
        let error = failure(&run, 1);
        assert!(
            error.contains("default rule") && error.contains("--bottom"),
            "{error}"
        );
    }
    world.done();
}

#[test]
fn a_section_is_named_by_its_id_and_only_with_top_or_bottom() {
    let world = World::new(0);
    let words = "policy security-rules move";
    let (rule, section) = (id("RL", 1), id("SC", 5));
    for more in [
        &["--top", "--section-id", "watches"][..],
        &["--before", "x", "--section-id", &section],
        &["--section-id", &section],
    ] {
        let more: Vec<&str> = [&*rule].into_iter().chain(more.iter().copied()).collect();
        failure(&world.run(words, &more), 2);
    }
    let run = world.run(
        "policy security-sections move --top --section-id",
        &[&section, &section],
    );
    failure(&run, 2);
    world.done();
}
