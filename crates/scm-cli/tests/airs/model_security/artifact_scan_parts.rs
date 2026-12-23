//! `artifact-scan-evaluations` and `artifact-scan-violations` of `scm airs model-security`, which belong to the
//! scan of a skill.

use super::*;

const SCANS: &str = "/aims/data/v1/artifact-scans";

fn scan(status: &str) -> Value {
    json!({
        "uuid": uuid(1), "tsg_id": "1", "created_at": "2026-04-02T05:06:07Z",
        "updated_at": "2026-04-02T05:09:00Z", "name": "knots", "source_type": "LOCAL",
        "channel": "API", "status": status, "uri": "https://heron-key@depot.example/a?sig=low-water-8",
    })
}

fn evaluation() -> Value {
    json!({
        "uuid": uuid(11), "tsg_id": "1", "created_at": "2026-04-02T05:08:00Z",
        "updated_at": "2026-04-02T05:08:00Z", "result": "FAILED", "violation_count": 3,
        "rule_instance_uuid": uuid(700), "scan_uuid": uuid(1), "rule_name": "no loose ends",
        "rule_description": "Every rope is coiled", "rule_instance_state": "BLOCKING",
        "rule_origin": "CUSTOM", "analysis_type": "llm",
    })
}

fn violation() -> Value {
    json!({
        "uuid": uuid(21), "tsg_id": "1", "created_at": "2026-04-02T05:08:00Z",
        "updated_at": "2026-04-02T05:08:00Z", "description": "Told by heron-key",
        "rule_instance_uuid": uuid(700), "rule_name": "no loose ends",
        "rule_description": "Every rope is coiled", "rule_instance_state": "BLOCKING",
        "file": "SKILL.md", "threat": "LOOSE-2", "rule_origin": "CUSTOM", "analysis_type": "llm",
    })
}

fn expect_scan(world: &World, scan: Value) {
    world.expect(Expect::get(format!("{SCANS}/{}", uuid(1))), 200, scan);
}

/// Of each resource: its name, the list in the answer, where it is, and an item.
fn parts() -> [(&'static str, &'static str, String, Value); 2] {
    let path = |part: &str| format!("{SCANS}/{}/{part}", uuid(1));
    [
        (
            "artifact-scan-evaluations",
            "evaluations",
            path("evaluations"),
            evaluation(),
        ),
        (
            "artifact-scan-violations",
            "violations",
            path("rule-violations"),
            violation(),
        ),
    ]
}

#[test]
fn what_belongs_to_a_scan_is_listed_with_its_id() {
    for (resource, name, path, one) in parts() {
        let world = world(2);
        let words = format!("{resource} list --artifact-scan-id {}", uuid(1));
        for format in ["json", "table"] {
            expect_scan(&world, scan("COMPLETED"));
            let answer = listed(name, std::slice::from_ref(&one), 1);
            world.expect(page(&path, 0), 200, answer);
            let run = run(&world, &format!("{words} --output {format}"));
            let shown = run.stdout_text();
            for text in ["no loose ends", "BLOCKING"] {
                assert!(shown.contains(text), "{shown}");
            }
            assert!(!shown.contains("heron-key"), "{shown}");
            assert_eq!(run.stderr_text(), "");
        }
        let error = failure(&run(&world, &format!("{resource} list")), 2);
        assert!(error.contains("--artifact-scan-id"), "{error}");
        // Nobody knows whether the service finds one by its ID.
        failure(&run(&world, &format!("{resource} get {}", uuid(11))), 2);
        world.done();
    }
}

/// A list without an end is no whole list, and a count that did not come is not 0.
#[test]
fn a_part_is_never_shown_as_the_whole() {
    for (resource, name, path, one) in parts() {
        let world = world(1);
        expect_scan(&world, scan("COMPLETED"));
        world.expect(page(&path, 0), 200, listed(name, &[one], 2));
        world.expect(page(&path, 1), 200, listed(name, &[], 2));
        let words = format!("{resource} list --all --artifact-scan-id {}", uuid(1));
        failure(&run(&world, &words), 1);
        world.done();
    }
}

#[test]
fn the_service_applies_the_filters_of_evaluations() {
    let world = world(1);
    expect_scan(&world, scan("COMPLETED"));
    let (_, name, path, one) = &parts()[0];
    let request = page(path, 0)
        .query("result", "FAILED")
        .query("rule_instance_uuid", uuid(700));
    world.expect(request, 200, listed(name, std::slice::from_ref(one), 1));
    let words = format!(
        "artifact-scan-evaluations list --output json --artifact-scan-id {} --result FAILED \
         --rule-instance-id {}",
        uuid(1),
        uuid(700)
    );
    assert_eq!(data(&run(&world, &words)), json!([one]));
    world.done();
}

#[test]
fn an_empty_list_is_no_good_news_before_the_scan_is_done() {
    let batch = json!({"total": 2, "completed": 2, "failed": 0, "blocked": 1, "allowed": 1});
    for (status, summary, says) in [
        ("CLASSIFYING", Value::Null, "has not finished"),
        ("ANALYZING", Value::Null, "has not finished"),
        (
            "PARTIALLY_COMPLETED",
            Value::Null,
            "one of the scanners has not reported",
        ),
        ("FAILED", Value::Null, "failed"),
        ("ADRIFT", Value::Null, "no status that scm knows"),
        ("COMPLETED", batch, "`artifact-scans list --parent-id`"),
    ] {
        for (resource, name, path, _) in parts() {
            let world = world(1);
            let mut scan = scan(status);
            scan["batch_summary"] = summary.clone();
            expect_scan(&world, scan);
            world.expect(page(&path, 0), 200, listed(name, &[], 0));
            let words = format!(
                "{resource} list --output json --artifact-scan-id {}",
                uuid(1)
            );
            let run = run(&world, &words);
            assert_eq!(data(&run), json!([]));
            assert!(
                run.stderr_text().contains(says),
                "{status}: {}",
                run.stderr_text()
            );
            world.done();
        }
    }
}
