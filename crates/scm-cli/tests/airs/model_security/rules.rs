//! `scm airs model-security rules`: the rules for models and those for skills, which the service lists apart.

use super::*;

const PATH: &str = "/aims/mgmt/v1/security-rules";
const LIST: &str = "rules list --output json";

/// A rule with a field that neither `scm` nor the SDK knows.
pub(crate) fn rule(number: usize, name: &str, artifact: &str) -> Value {
    json!({
        "uuid": uuid(number), "name": name, "description": "Looks below the waterline",
        "rule_type": "ARTIFACT", "compatible_sources": ["S3", "LOCAL"], "default_state": "BLOCKING",
        "remediation": {"description": "Dry dock", "steps": ["Lift it out"], "url": "https://dock.example"},
        "editable_fields": [], "constant_values": {}, "default_values": {}, "analysis_type": "static",
        "artifact_type": artifact, "enabled_security_group_count": 2, "keel": {"depth": 4},
    })
}

/// What comes on a page, and the total.
type Page<'a> = (&'a [&'a Value], Value);

fn of(artifact: &str, skip: usize) -> Expect {
    page(PATH, skip).query("artifact_type", artifact)
}

fn answer(rules: &[Value], total: impl Into<Value>) -> Value {
    listed("rules", rules, total)
}

/// Expects a list with one rule of each kind.
fn expect_both(world: &World) -> [Value; 2] {
    let both = [rule(1, "hull", "MODEL"), rule(2, "rudder", "SKILL")];
    world.expect(of("MODEL", 0), 200, answer(&both[..1], 1));
    world.expect(of("SKILL", 0), 200, answer(&both[1..], 1));
    both
}

#[test]
fn the_list_has_the_rules_for_models_and_those_for_skills() {
    let world = world(3);
    let both = expect_both(&world);
    assert_eq!(data(&run(&world, LIST)), json!(both));
    expect_both(&world);
    let table = run(&world, "rules list --output table");
    let table = table.stdout_text();
    for text in ["hull", "rudder", "MODEL", "SKILL", "BLOCKING", "waterline"] {
        assert!(table.contains(text), "{table}");
    }
    // The limit counts both kinds together.
    expect_both(&world);
    let one = run(&world, &format!("{LIST} --limit 1"));
    assert_eq!(data(&one), json!(both[..1]));
    assert!(one.stderr_text().contains("there may be more"));
    world.done();
}

#[test]
fn the_service_applies_the_filters() {
    let world = world(3);
    let skill = [rule(2, "rudder", "SKILL")];
    world.expect(of("SKILL", 0), 200, answer(&skill, 1));
    let shown = data(&run(&world, &format!("{LIST} --artifact-type SKILL")));
    assert_eq!(shown, json!(skill));
    world.expect(of("MODEL", 0), 200, answer(&[], 0));
    let shown = data(&run(&world, &format!("{LIST} --artifact-type MODEL")));
    assert_eq!(shown, json!([]));
    for artifact in ["MODEL", "SKILL"] {
        let request = of(artifact, 0).query("source_type", "GITLAB");
        world.expect(request, 200, answer(&[], 0));
    }
    let shown = data(&run(&world, &format!("{LIST} --source-type GITLAB")));
    assert_eq!(shown, json!([]));
    for flag in ["--artifact-type", "--source-type"] {
        let error = failure(&run(&world, &format!("{LIST} {flag} s3cret")), 2);
        assert!(error.contains("accepted values: "), "{error}");
    }
    world.done();
}

#[test]
fn every_page_of_each_kind_is_read() {
    let world = world(1);
    let rules = |from: usize, count: usize, artifact: &str| -> Vec<Value> {
        let numbers = from..from + count;
        numbers
            .map(|number| rule(number, &format!("plank-{number}"), artifact))
            .collect()
    };
    let (models, skills) = (rules(0, 101, "MODEL"), rules(200, 3, "SKILL"));
    world.expect(of("MODEL", 0), 200, answer(&models[..100], 101));
    world.expect(of("MODEL", 100), 200, answer(&models[100..], 101));
    // Without a total, only an empty page ends the list. A page can be shorter than what was asked for.
    world.expect(of("SKILL", 0), 200, answer(&skills[..2], Value::Null));
    world.expect(of("SKILL", 2), 200, answer(&skills[2..], Value::Null));
    world.expect(of("SKILL", 3), 200, answer(&[], Value::Null));
    let shown = data(&run(&world, &format!("{LIST} --all")));
    assert_eq!(shown, Value::from([models, skills].concat()));
    world.done();
}

#[test]
fn a_part_of_the_rules_is_never_shown_as_the_whole() {
    let (a, b, c) = (
        rule(1, "hull", "MODEL"),
        rule(2, "mast", "MODEL"),
        rule(3, "keel", "MODEL"),
    );
    let (a, b, c) = (&a, &b, &c);
    // The pages of the rules for models.
    let cases: [(&str, &[Page]); 8] = [
        (
            "ends before its total",
            &[(&[a], json!(2)), (&[], json!(2))],
        ),
        (
            "ends before the total of an earlier page",
            &[(&[a, b], json!(3)), (&[], Value::Null)],
        ),
        (
            "repeats one in the place of another",
            &[(&[a, b], json!(3)), (&[b], json!(3))],
        ),
        ("becomes shorter", &[(&[a, b], json!(4)), (&[c], json!(3))]),
        ("sends more than its total", &[(&[a, b], json!(1))]),
        ("has no number for a total", &[(&[a], json!(1.5))]),
        (
            "sends the same page again",
            &[(&[a], Value::Null), (&[a], Value::Null)],
        ),
        ("is empty but has a total", &[(&[], json!(1))]),
    ];
    for (what, pages) in cases {
        let world = world(1);
        let mut skip = 0;
        for (rules, total) in pages {
            let rules: Vec<Value> = rules.iter().map(|rule| (*rule).clone()).collect();
            world.expect(of("MODEL", skip), 200, answer(&rules, total.clone()));
            skip += rules.len();
        }
        let run = run(&world, LIST);
        assert_eq!(run.code(), Some(1), "{what}: {}", run.stdout_text());
        assert_eq!(run.stdout_text(), "", "{what}");
        world.done();
    }
}

/// People then know that it helps to try again.
#[test]
fn a_list_that_changes_while_it_is_read_says_so() {
    let world = world(1);
    let rules = [1, 2, 3].map(|number| rule(number, &format!("plank-{number}"), "SKILL"));
    world.expect(of("MODEL", 0), 200, answer(&[], 0));
    world.expect(of("SKILL", 0), 200, answer(&rules[..2], 4));
    world.expect(of("SKILL", 2), 200, answer(&rules[2..], 3));
    let error = failure(&run(&world, LIST), 1);
    assert!(error.contains("became shorter"), "{error}");
    assert!(error.contains("try again"), "{error}");
    world.done();
}

/// The SDK would make an empty list of it.
#[test]
fn an_answer_without_a_list_is_an_error() {
    let world = world(2);
    world.expect(of("MODEL", 0), 200, json!({}));
    failure(&run(&world, LIST), 1);
    world.expect(of("MODEL", 0), 200, answer(&[], 0));
    world.expect(
        of("SKILL", 0),
        200,
        json!({"pagination": {"total_items": 0}}),
    );
    failure(&run(&world, LIST), 1);
    world.done();
}

/// A service that does not know the types could answer with the same rules twice.
#[test]
fn a_rule_that_is_in_both_lists_is_shown_once() {
    let world = world(1);
    let same = [rule(1, "hull", "MODEL")];
    for artifact in ["MODEL", "SKILL"] {
        world.expect(of(artifact, 0), 200, answer(&same, 1));
    }
    assert_eq!(data(&run(&world, LIST)), json!(same));
    world.done();
}

#[test]
fn a_rule_for_skills_is_found_by_its_name_and_its_id() {
    let world = world(2);
    for word in ["rudder", &uuid(2)] {
        let both = expect_both(&world);
        let one = Expect::get(format!("{PATH}/{}", uuid(2)));
        world.expect(one, 200, both[1].clone());
        let shown = data(&run(&world, &format!("rules get {word} --output json")));
        assert_eq!(shown, both[1]);
    }
    world.done();
}

#[test]
fn people_see_what_a_rule_checks_and_what_to_do() {
    let world = world(1);
    let both = expect_both(&world);
    let one = Expect::get(format!("{PATH}/{}", uuid(1)));
    world.expect(one, 200, both[0].clone());
    let shown = run(&world, "rules get hull");
    let shown = shown.stdout_text();
    for text in ["Compatible sources", "LOCAL", "Lift it out", "static"] {
        assert!(shown.contains(text), "{shown}");
    }
    world.done();
}

/// The vendor makes the rules.
#[test]
fn nothing_changes_a_rule() {
    let world = world(0);
    for verb in ["create", "update", "replace", "delete", "export", "import"] {
        let error = failure(&run(&world, &format!("rules {verb}")), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}
