use super::*;

const PATH: &str = "/v1/public/report/77";
const SNIPPET: &str = "tide table of the grey heron";

fn report(raw: Value) -> Value {
    json!({
        "report_id": "77", "tenant_id": "1", "file_name": "tides.txt", "data_profile_name": "harbour",
        "data_pattern_rule_1_verdict": "MATCHED", "data_pattern_rule_2_verdict": "NOT_EVALUATED",
        "action": "block", "scanContentRawReport": raw,
    })
}

fn read(snippets: bool) -> Expect {
    Expect::get(PATH).query("fetchSnippets", snippets.to_string())
}

/// The raw report as in the examples of the vendor, with these detections.
fn counted(detections: Value) -> Value {
    json!({"data_pattern_rule_1_results": [{
        "data_pattern_id": "p1", "version": 1, "name": "badge number", "detection_frequency": 3,
        "matched_confidence_level": "high", "state": "EVALUATED", "detections": detections,
        "high_confidence_detections": {}, "edm_columns": [],
    }]})
}

/// The vendor documents a text and shows an object. Each with the place of the content, and the content.
fn forms() -> [(Value, &'static str, Value); 3] {
    let detections = json!([{"left": SNIPPET}]);
    [
        (SNIPPET.into(), "/scanContentRawReport", SNIPPET.into()),
        (
            counted(detections.clone()),
            "/scanContentRawReport/data_pattern_rule_1_results/0/detections",
            detections.clone(),
        ),
        (
            json!({"other": detections}),
            "/scanContentRawReport/other",
            detections,
        ),
    ]
}

#[test]
fn a_report_never_shows_its_content() {
    for (raw, at, _) in forms() {
        for output in ["pretty", "table", "json"] {
            let world = World::new(1);
            let mut answer = report(raw.clone());
            answer["other"] = SNIPPET.into();
            world.expect(read(false), 200, answer);
            let run = world.run("reports get 77 --debug --output", &[output]);
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            assert!(run.stdout_text().contains("MATCHED"));
            let all = format!(
                "{}{}{}",
                run.stdout_text(),
                run.stderr_text(),
                world.traced()
            );
            assert!(!all.contains("heron"), "{all}");
            if output == "json" {
                assert_eq!(data(&run).pointer(at), Some(&json!("[hidden]")));
                assert_eq!(data(&run)["other"], "[hidden]");
            }
            world.done();
        }
    }
}

#[test]
fn the_content_of_a_report_is_only_shown_when_asked_for() {
    for (raw, at, content) in forms() {
        let world = World::new(2);
        for _ in 0..2 {
            world.expect(read(false), 200, report(Value::Null));
            world.expect(read(true), 200, report(raw.clone()));
        }
        let run = world.run("reports content 77 --output json", &[]);
        assert_eq!(data(&run), json!({"report_id": "77", "has_content": true}));
        assert!(!run.stderr_text().contains("heron"));
        let run = world.run("reports content 77 --show-content --output json", &[]);
        assert_eq!(data(&run)["content"], json!({at: content}));
        world.done();
    }
}

/// The examples of the vendor have such a report, with only the names and the counts of the patterns.
#[test]
fn a_report_with_only_counts_has_no_content() {
    let world = World::new(2);
    let mut answer = report(counted(json!([])));
    answer["extracted_file_size_in_bytes"] = 937.into();
    answer["data_profile_version"] = 1.into();
    world.expect(read(false), 200, answer.clone());
    let run = world.run("reports get 77 --output json", &[]);
    assert_eq!(data(&run), answer);
    world.expect(read(false), 200, answer.clone());
    world.expect(read(true), 200, answer);
    let run = world.run("reports content 77 --show-content --output json", &[]);
    assert_eq!(data(&run), json!({"report_id": "77", "has_content": false}));
    assert!(run.stderr_text().contains("sent no matched content"));
    world.done();
}

#[test]
fn another_report_is_an_error() {
    let world = World::new(2);
    let mut other = report(Value::Null);
    other["report_id"] = "78".into();
    world.expect(read(false), 200, other.clone());
    failure(&world.run("reports get 77", &[]), 1);
    world.expect(read(false), 200, report(Value::Null));
    world.expect(read(true), 200, other);
    let error = failure(&world.run("reports content 77", &[]), 1);
    assert!(error.contains("another"), "{error}");
    world.done();
}

#[test]
fn a_report_that_is_not_there_is_an_error() {
    let world = World::new(1);
    world.expect(read(false), 404, json!({"message": SNIPPET}));
    let error = failure(&world.run("reports get 77", &[]), 1);
    assert!(!error.contains("heron"), "{error}");
    world.done();
}
