//! `model-scan-evaluations`, `model-scan-violations` and `model-scan-files` of `scm airs supplychain`, which belong
//! to a scan.

use super::*;

const SCANS: &str = "/aims/data/v1/scans";
const URI: &str = "https://heron-key@depot.example/a.onnx?sig=low-water-8";

fn scan(outcome: &str) -> Value {
    json!({
        "uuid": uuid(1), "tsg_id": "1", "created_at": "2026-04-02T05:06:07Z",
        "updated_at": "2026-04-02T05:09:00Z", "model_uri": URI, "owner": "pilot",
        "scan_origin": "MODEL_SECURITY_API", "security_group_uuid": uuid(900),
        "security_group_name": "lighthouse", "eval_outcome": outcome, "source_type": "ARTIFACTORY",
        "channel": "API",
    })
}

fn evaluation(number: usize) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1", "created_at": "2026-04-02T05:08:00Z",
        "updated_at": "2026-04-02T05:08:00Z", "result": "FAILED", "violation_count": 3,
        "rule_instance_uuid": uuid(700), "scan_uuid": uuid(1), "rule_name": "watertight",
        "rule_description": "No holes", "rule_instance_state": "BLOCKING",
    })
}

fn violation(number: usize) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1", "created_at": "2026-04-02T05:08:00Z",
        "updated_at": "2026-04-02T05:08:00Z", "description": "A hole under the bow",
        "rule_instance_uuid": uuid(700), "rule_name": "watertight", "rule_description": "No holes",
        "rule_instance_state": "BLOCKING", "file": "bow/plate.pkl", "threat": "LEAK-4",
        "module": "bilge", "operator": "pump",
        "remediation": {"steps": ["Patch it"], "url": "https://dock.example/patch"},
    })
}

fn file(number: usize, path: &str, kind: &str) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1", "created_at": "2026-04-02T05:08:00Z",
        "updated_at": "2026-04-02T05:08:00Z", "path": path, "parent_path": "/", "type": kind,
        "result": "SUCCESS", "model_version_uuid": uuid(903), "formats": ["onnx"],
    })
}

/// Expects the look at the scan that comes before each list.
fn expect_scan(world: &World, outcome: &str) {
    world.expect(
        Expect::get(format!("{SCANS}/{}", uuid(1))),
        200,
        scan(outcome),
    );
}

/// A request for a page of the files. The default limit is less than what a page can have.
fn files(skip: usize, limit: usize) -> Expect {
    Expect::get(format!("{SCANS}/{}/files", uuid(1)))
        .query("skip", skip.to_string())
        .query("limit", limit.to_string())
}

fn list(items: &str) -> String {
    format!("{items} list --output json --model-scan-id {}", uuid(1))
}

#[test]
fn the_evaluations_of_a_scan_are_listed_and_one_is_found_by_its_id() {
    let world = world(4);
    let path = format!("{SCANS}/{}/evaluations", uuid(1));
    let one = evaluation(11);
    let words = list("model-scan-evaluations");
    expect_scan(&world, "BLOCKED");
    world.expect(
        page(&path, 0),
        200,
        listed("evaluations", std::slice::from_ref(&one), 1),
    );
    let shown = run(&world, &words);
    assert_eq!(data(&shown), json!([one]));
    assert_eq!(shown.stderr_text(), "");
    expect_scan(&world, "BLOCKED");
    let request = page(&path, 0)
        .query("result", "FAILED")
        .query("rule_instance_uuid", uuid(700));
    world.expect(
        request,
        200,
        listed("evaluations", std::slice::from_ref(&one), 1),
    );
    let filters = format!("--result FAILED --rule-instance-id {}", uuid(700));
    assert_eq!(
        data(&run(&world, &format!("{words} {filters}"))),
        json!([one])
    );
    expect_scan(&world, "BLOCKED");
    world.expect(
        page(&path, 0),
        200,
        listed("evaluations", std::slice::from_ref(&one), 1),
    );
    let table = run(&world, &words.replace("json", "table"));
    for text in ["watertight", "FAILED", "BLOCKING", "3"] {
        assert!(
            table.stdout_text().contains(text),
            "{}",
            table.stdout_text()
        );
    }
    // It needs no scan.
    world.expect(
        Expect::get(format!("/aims/data/v1/evaluations/{}", uuid(11))),
        200,
        one.clone(),
    );
    let get = format!("model-scan-evaluations get {} --output json", uuid(11));
    assert_eq!(data(&run(&world, &get)), one);
    for filter in ["--result FINE", "--rule-instance-id watertight"] {
        let error = failure(&run(&world, &format!("{words} {filter}")), 2);
        assert!(error.contains("invalid or missing value"), "{error}");
    }
    world.done();
}

#[test]
fn the_violations_of_a_scan_are_listed_and_one_is_found_by_its_id() {
    let world = world(3);
    let path = format!("{SCANS}/{}/rule-violations", uuid(1));
    let one = violation(21);
    let words = list("model-scan-violations");
    expect_scan(&world, "BLOCKED");
    world.expect(
        page(&path, 0),
        200,
        listed("violations", std::slice::from_ref(&one), 1),
    );
    assert_eq!(data(&run(&world, &words)), json!([one]));
    expect_scan(&world, "BLOCKED");
    world.expect(
        page(&path, 0),
        200,
        listed("violations", std::slice::from_ref(&one), 1),
    );
    let table = run(&world, &words.replace("json", "table"));
    for text in [
        "watertight",
        "bow/plate.pkl",
        "LEAK-4",
        "A hole under the bow",
    ] {
        assert!(
            table.stdout_text().contains(text),
            "{}",
            table.stdout_text()
        );
    }
    world.expect(
        Expect::get(format!("/aims/data/v1/violations/{}", uuid(21))),
        200,
        one.clone(),
    );
    let get = format!("model-scan-violations get {} --output json", uuid(21));
    assert_eq!(data(&run(&world, &get)), one);
    world.done();
}

#[test]
fn a_list_of_files_has_the_children_of_one_directory_or_all_below_it() {
    let world = world(3);
    let found = [
        file(31, "/bow", "DIRECTORY"),
        file(32, "/keel.onnx", "FILE"),
    ];
    expect_scan(&world, "ALLOWED");
    let request = files(0, 100).query("recursive", "false");
    world.expect(request, 200, listed("files", &found, 2));
    let words = list("model-scan-files");
    assert_eq!(data(&run(&world, &words)), json!(found));
    expect_scan(&world, "ALLOWED");
    let request = files(0, 100)
        .query("recursive", "true")
        .query("type", "FILE")
        .query("query_path", "/bow");
    world.expect(request, 200, listed("files", &found[1..], 1));
    let words = format!("{words} --recursive --type FILE --path /bow");
    assert_eq!(data(&run(&world, &words)), json!(found[1..]));
    expect_scan(&world, "ALLOWED");
    world.expect(
        files(0, 100).query("recursive", "false"),
        200,
        listed("files", &found, 2),
    );
    let table = run(&world, &list("model-scan-files").replace("json", "table"));
    for text in ["/bow", "DIRECTORY", "SUCCESS"] {
        assert!(
            table.stdout_text().contains(text),
            "{}",
            table.stdout_text()
        );
    }
    let error = failure(
        &run(&world, &format!("model-scan-files get {}", uuid(31))),
        2,
    );
    assert!(error.contains("unknown command"), "{error}");
    let help = help(&world, "model-scan-files list");
    assert!(
        help.contains("without it, only what is directly in the path"),
        "{help}"
    );
    world.done();
}

#[test]
fn a_page_of_files_can_have_1000() {
    let world = world(1);
    let found: Vec<Value> = (0..1001).map(|number| file(number, "/a", "FILE")).collect();
    expect_scan(&world, "ALLOWED");
    let request = |skip| files(skip, 1000).query("recursive", "true");
    world.expect(request(0), 200, listed("files", &found[..1000], 1001));
    world.expect(request(1000), 200, listed("files", &found[1000..], 1001));
    let shown = data(&run(
        &world,
        &format!("{} --recursive --all", list("model-scan-files")),
    ));
    assert_eq!(shown.as_array().map(Vec::len), Some(1001));
    world.done();
}

/// Each list with its path, its name in the answer, and an item.
fn parts() -> [(&'static str, &'static str, &'static str, Value); 3] {
    [
        (
            "model-scan-evaluations",
            "evaluations",
            "evaluations",
            evaluation(11),
        ),
        (
            "model-scan-violations",
            "rule-violations",
            "violations",
            violation(21),
        ),
        ("model-scan-files", "files", "files", file(31, "/a", "FILE")),
    ]
}

fn first_page(items: &str, path: &str) -> Expect {
    page_of(items, path, 0, 100)
}

fn page_of(items: &str, path: &str, skip: usize, limit: usize) -> Expect {
    if items == "model-scan-files" {
        return files(skip, limit).query("recursive", "false");
    }
    page(&format!("{SCANS}/{}/{path}", uuid(1)), skip)
}

#[test]
fn a_part_of_what_a_scan_found_is_never_shown_as_the_whole() {
    for (items, path, name, one) in parts() {
        let world = world(3);
        expect_scan(&world, "BLOCKED");
        world.expect(
            page_of(items, path, 0, 1000),
            200,
            listed(name, std::slice::from_ref(&one), 2),
        );
        world.expect(page_of(items, path, 1, 1000), 200, listed(name, &[], 2));
        let words = format!("{} --all", list(items));
        failure(&run(&world, &words), 1);
        // Without a total, only an empty page ends the list.
        expect_scan(&world, "BLOCKED");
        world.expect(
            page_of(items, path, 0, 1000),
            200,
            listed(name, std::slice::from_ref(&one), Value::Null),
        );
        world.expect(
            page_of(items, path, 1, 1000),
            200,
            listed(name, &[], Value::Null),
        );
        assert_eq!(data(&run(&world, &words)), json!([one]));
        expect_scan(&world, "BLOCKED");
        world.expect(
            page_of(items, path, 0, 1000),
            200,
            json!({"pagination": {"total_items": 0}}),
        );
        failure(&run(&world, &words), 1);
        world.done();
    }
}

#[test]
fn an_empty_list_of_a_scan_without_an_outcome_is_no_good_news() {
    for (outcome, says) in [
        ("PENDING", Some("the scan has not finished")),
        ("ERROR", Some("the scan failed")),
        ("ADRIFT", Some("has no outcome that scm knows")),
        ("ALLOWED", None),
        ("BLOCKED", None),
    ] {
        for (items, path, name, _) in parts() {
            let world = world(1);
            expect_scan(&world, outcome);
            world.expect(first_page(items, path), 200, listed(name, &[], 0));
            let run = run(&world, &list(items));
            assert_eq!(data(&run), json!([]));
            match says {
                Some(text) => assert!(run.stderr_text().contains(text), "{}", run.stderr_text()),
                None => assert_eq!(run.stderr_text(), ""),
            }
            world.done();
        }
    }
}

#[test]
fn each_list_needs_a_scan_and_hides_what_the_uri_of_the_scan_has() {
    for (items, path, name, one) in parts() {
        let world = world(2);
        let error = failure(&run(&world, &format!("{items} list")), 2);
        assert!(error.contains("`--model-scan-id <ID>`"), "{error}");
        let error = failure(
            &run(&world, &format!("{items} list --model-scan-id kestrel")),
            1,
        );
        assert!(
            error.contains("`--model-scan-id`: there is no model scan with that ID"),
            "{error}"
        );
        world.expect(Expect::get(format!("{SCANS}/{}", uuid(1))), 404, json!({}));
        let error = failure(&run(&world, &list(items)), 1);
        assert!(
            error.contains("`--model-scan-id`: there is no model scan with that ID"),
            "{error}"
        );

        let mut one = one;
        one["note"] = format!("from {URI} by heron-key with low-water-8").into();
        expect_scan(&world, "BLOCKED");
        world.expect(first_page(items, path), 200, listed(name, &[one], 1));
        let shown = run(&world, &list(items));
        assert_eq!(shown.code(), Some(0), "{}", shown.stderr_text());
        let shown = shown.stdout_text();
        assert!(
            shown.contains("from https://[redacted]@depot.example"),
            "{shown}"
        );
        assert!(
            !shown.contains("heron-key") && !shown.contains("low-water-8"),
            "{shown}"
        );
        world.done();
    }
}
