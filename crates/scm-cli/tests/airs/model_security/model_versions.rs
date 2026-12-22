//! `scm airs model-security model-versions` and `model-version-files`: what belongs to a model, and to a version
//! of it.

use super::models::{expect_models, model};
use super::*;

const VERSIONS: &str = "/aims/data/v1/model-versions";

fn versions_of(model: usize) -> String {
    format!("/aims/data/v1/models/{}/model-versions", uuid(model))
}

fn files_of(version: usize) -> String {
    format!("{VERSIONS}/{}/files", uuid(version))
}

fn version(number: usize, outcome: impl Into<Value>) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1", "created_at": "2026-05-03T04:05:06Z",
        "updated_at": "2026-05-04T04:05:06Z", "revision": "neap-tide", "model_uuid": uuid(1),
        "fingerprint": "c0ffee", "file_count": 12, "license": "bsd-3-clause",
        "latest_scan_time": "2026-05-05T06:07:08Z", "model_formats": ["onnx"], "source_types": ["GCS"],
        "last_eval_outcome": outcome.into(), "last_eval_summary": {"rules_failed": 4, "rules_passed": 3, "total_rules": 7},
        "ballast": 9,
    })
}

fn file(number: usize) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1", "created_at": "2026-05-03T04:05:06Z",
        "updated_at": "2026-05-03T04:05:06Z", "path": "/aft/rudder.onnx", "parent_path": "/aft",
        "type": "FILE", "result": "SKIPPED", "model_version_uuid": uuid(500), "formats": ["onnx"],
        "scan_uuid": uuid(70),
    })
}

fn expect_version(world: &World, version: &Value) {
    let path = format!("{VERSIONS}/{}", uuid(500));
    world.expect(Expect::get(path), 200, version.clone());
}

fn list_files() -> String {
    format!(
        "model-version-files list --output json --model-version-id {}",
        uuid(500)
    )
}

#[test]
fn the_versions_of_a_model_are_listed_and_one_is_found_by_its_id() {
    let world = world(4);
    let one = version(500, "BLOCKED");
    let answer = || listed("model_versions", std::slice::from_ref(&one), 1);
    let list = "model-versions list --model cutter --output";
    let models = [model(1, "cutter"), model(2, "dory")];
    expect_models(&world, &models);
    world.expect(page(&versions_of(1), 0), 200, answer());
    assert_eq!(data(&run(&world, &format!("{list} json"))), json!([one]));
    expect_models(&world, &models);
    world.expect(page(&versions_of(1), 0), 200, answer());
    let table = run(&world, &format!("{list} table"));
    let table = table.stdout_text().to_lowercase();
    for text in [
        "neap-tide",
        "latest outcome",
        "blocked",
        "latest scan",
        "2026-05-05t06:07:08z",
    ] {
        assert!(table.contains(text), "{table}");
    }
    // A model can also be named by its ID.
    let path = format!("/aims/data/v1/models/{}", uuid(1));
    world.expect(Expect::get(path), 200, models[0].clone());
    expect_models(&world, &models);
    world.expect(page(&versions_of(1), 0), 200, answer());
    let words = format!("model-versions list --output json --model {}", uuid(1));
    assert_eq!(data(&run(&world, &words)), json!([one]));
    // It needs no model.
    expect_version(&world, &one);
    let get = format!("model-versions get {} --output json", uuid(500));
    assert_eq!(data(&run(&world, &get)), one);
    world.done();
}

#[test]
fn versions_need_one_model() {
    let world = world(1);
    let error = failure(&run(&world, "model-versions list"), 2);
    assert!(error.contains("`--model <NAME_OR_ID>`"), "{error}");
    expect_models(&world, &[model(1, "cutter"), model(2, "cutter")]);
    let error = failure(&run(&world, "model-versions list --model cutter"), 1);
    for text in ["`--model`: 2 items match", &*uuid(1), &*uuid(2)] {
        assert!(error.contains(text), "{error}");
    }
    world.done();
}

#[test]
fn a_count_that_the_service_did_not_send_is_not_shown_as_0() {
    for summary in [json!({}), json!({"rules_passed": 3}), Value::Null] {
        let world = world(3);
        let mut one = version(500, "ALLOWED");
        one["last_eval_summary"] = summary;
        one["file_count"] = Value::Null;
        let get = format!("model-versions get {}", uuid(500));
        expect_version(&world, &one);
        assert_eq!(data(&run(&world, &format!("{get} --output json"))), one);
        expect_version(&world, &one);
        let pretty = run(&world, &get);
        let pretty = pretty.stdout_text();
        for heading in ["Rules failed", "File count"] {
            let mut lines = pretty.lines();
            let line = lines.find(|line| line.starts_with(heading));
            assert!(
                line.is_some_and(|line| line.trim_end().ends_with('-')),
                "{pretty}"
            );
        }
        expect_models(&world, &[model(1, "cutter")]);
        let answer = listed("model_versions", std::slice::from_ref(&one), 1);
        world.expect(page(&versions_of(1), 0), 200, answer);
        let words = "model-versions list --model cutter --output json";
        assert_eq!(data(&run(&world, words)), json!([one]));
        world.done();
    }
}

#[test]
fn a_revision_with_an_at_sign_changes_nothing_else() {
    let world = world(1);
    let mut one = version(500, "BLOCKED");
    one["revision"] = "version@2".into();
    expect_version(&world, &one);
    let get = format!("model-versions get {} --output json", uuid(500));
    assert_eq!(data(&run(&world, &get)), one);
    world.done();
}

#[test]
fn a_revision_that_is_a_uri_does_not_show_its_secrets() {
    let world = world(2);
    let mut one = version(500, "BLOCKED");
    one["revision"] = "https://gannet-9@wharf.example/a.onnx?sig=low-ebb-44".into();
    expect_version(&world, &one);
    let get = format!("model-versions get {} --output json", uuid(500));
    let shown = data(&run(&world, &get));
    assert_eq!(
        shown["revision"],
        "https://[redacted]@wharf.example/a.onnx?sig=[redacted]"
    );
    // A file may repeat what its version has.
    let mut found = file(31);
    found["path"] = "/gannet-9/low-ebb-44".into();
    expect_version(&world, &one);
    world.expect(page(&files_of(500), 0), 200, listed("files", &[found], 1));
    let shown = data(&run(&world, &list_files()));
    assert_eq!(shown[0]["path"], "/[redacted]/[redacted]");
    world.done();
}

#[test]
fn the_files_of_a_version_are_listed_with_the_scan_that_their_result_is_from() {
    let world = world(2);
    let one = file(31);
    let answer = || listed("files", std::slice::from_ref(&one), 1);
    expect_version(&world, &version(500, "ALLOWED"));
    world.expect(page(&files_of(500), 0), 200, answer());
    let shown = run(&world, &list_files());
    assert_eq!(data(&shown), json!([one]));
    assert_eq!(shown.stderr_text(), "");
    expect_version(&world, &version(500, "ALLOWED"));
    world.expect(page(&files_of(500), 0), 200, answer());
    let table = run(&world, &list_files().replace("json", "table"));
    let table = table.stdout_text();
    for text in ["/aft/rudder.onnx", "SKIPPED", &*uuid(70)] {
        assert!(table.contains(text), "{table}");
    }
    let get = format!("model-version-files get {}", uuid(31));
    let error = failure(&run(&world, &get), 2);
    assert!(error.contains("unknown command"), "{error}");
    let error = failure(&run(&world, "model-version-files list"), 2);
    assert!(error.contains("`--model-version-id <ID>`"), "{error}");
    let words = "model-version-files list --model-version-id neap-tide";
    let error = failure(&run(&world, words), 1);
    assert!(
        error.contains("`--model-version-id`: there is no model version with that ID"),
        "{error}"
    );
    world.done();
}

#[test]
fn files_without_a_finished_scan_are_no_good_news() {
    for (outcome, says) in [
        (json!("PENDING"), Some("has not finished")),
        (json!("ERROR"), Some("failed")),
        (json!("ADRIFT"), Some("no outcome that scm knows")),
        (Value::Null, Some("no outcome that scm knows")),
        (json!("ALLOWED"), None),
        (json!("BLOCKED"), None),
    ] {
        let world = world(1);
        expect_version(&world, &version(500, outcome));
        world.expect(page(&files_of(500), 0), 200, listed("files", &[], 0));
        let run = run(&world, &list_files());
        assert_eq!(data(&run), json!([]));
        match says {
            Some(text) => assert!(run.stderr_text().contains(text), "{}", run.stderr_text()),
            None => assert_eq!(run.stderr_text(), ""),
        }
        world.done();
    }
}

#[test]
fn a_part_of_a_list_is_never_shown_as_the_whole() {
    let version = version(500, "ALLOWED");
    let lists = [
        (
            "model-versions list --model cutter --output json".to_owned(),
            versions_of(1),
            "model_versions",
            version.clone(),
        ),
        (list_files(), files_of(500), "files", file(31)),
    ];
    for (words, path, name, one) in lists {
        let world = world(3);
        let expect_parent = || {
            if name == "files" {
                expect_version(&world, &version);
            } else {
                expect_models(&world, &[model(1, "cutter")]);
            }
        };
        let words = format!("{words} --all");
        let one = [one];
        expect_parent();
        world.expect(page(&path, 0), 200, listed(name, &one, 2));
        world.expect(page(&path, 1), 200, listed(name, &[], 2));
        failure(&run(&world, &words), 1);
        // Without a total, only an empty page ends the list.
        expect_parent();
        world.expect(page(&path, 0), 200, listed(name, &one, Value::Null));
        world.expect(page(&path, 1), 200, listed(name, &[], Value::Null));
        assert_eq!(data(&run(&world, &words)), json!(one));
        expect_parent();
        let nothing = json!({"pagination": {"total_items": 0}});
        world.expect(page(&path, 0), 200, nothing);
        failure(&run(&world, &words), 1);
        world.done();
    }
}
