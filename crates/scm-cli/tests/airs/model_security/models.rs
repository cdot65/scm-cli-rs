//! `scm airs model-security models`: a name that need not be unique, and an outcome that is only the latest one.

use super::*;

const PATH: &str = "/aims/data/v1/models";
const LIST: &str = "models list --output json";

/// A model with a field that neither `scm` nor the SDK knows.
pub(super) fn model(number: usize, name: &str) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1", "created_at": "2026-05-03T04:05:06Z",
        "updated_at": "2026-05-04T04:05:06Z", "name": name, "latest_version_uuid": uuid(500),
        "latest_version_fingerprint": "c0ffee", "latest_version_revision": "spring-tide",
        "latest_version_hf_commit_sha": null, "latest_version_outcome": "BLOCKED",
        "latest_version_formats": ["onnx"], "latest_version_source_types": ["GCS"],
        "latest_version_scan_time": "2026-05-05T06:07:08Z", "ballast": {"tons": 9},
    })
}

fn answer(models: &[Value], total: impl Into<Value>) -> Value {
    listed("models", models, total)
}

/// Expects the look for a model by its name, which reads the whole list.
pub(super) fn expect_models(world: &World, models: &[Value]) {
    world.expect(page(PATH, 0), 200, answer(models, models.len()));
}

#[test]
fn a_model_is_found_by_its_name_and_by_its_id() {
    let world = world(3);
    let (one, other) = (model(1, "cutter"), model(2, "cutter-2"));
    expect_models(&world, &[other, one.clone()]);
    let path = format!("{PATH}/{}", uuid(1));
    world.expect(Expect::get(&*path), 200, one.clone());
    let shown = data(&run(&world, "models get cutter --output json"));
    assert_eq!(shown, one);
    let get = format!("models get {}", uuid(1));
    // No other model may have that ID for a name.
    let expect = || {
        world.expect(Expect::get(&*path), 200, one.clone());
        expect_models(&world, std::slice::from_ref(&one));
    };
    expect();
    assert_eq!(data(&run(&world, &format!("{get} --output json"))), one);
    expect();
    let pretty = run(&world, &get);
    let pretty = pretty.stdout_text();
    for (heading, value) in [
        ("Latest outcome", "BLOCKED"),
        ("Latest version ID", &*uuid(500)),
        ("Latest scan", "2026-05-05T06:07:08Z"),
        ("Latest revision", "spring-tide"),
    ] {
        let mut lines = pretty.lines();
        let line = lines.find(|line| line.starts_with(heading));
        assert!(line.is_some_and(|line| line.contains(value)), "{pretty}");
    }
    world.done();
}

#[test]
fn a_name_that_two_models_have_is_an_error() {
    let world = world(1);
    // The second one is on another page.
    let mut models: Vec<Value> = (1..=101)
        .map(|number| model(number, &format!("skiff-{number}")))
        .collect();
    models[0]["name"] = "cutter".into();
    models[100]["name"] = "cutter".into();
    world.expect(page(PATH, 0), 200, answer(&models[..100], 101));
    world.expect(page(PATH, 100), 200, answer(&models[100..], 101));
    let error = failure(&run(&world, "models get cutter"), 1);
    for text in ["2 items match", &*uuid(1), &*uuid(101)] {
        assert!(error.contains(text), "{error}");
    }
    assert!(!error.contains(&uuid(2)), "{error}");
    world.done();
}

#[test]
fn a_list_without_a_total_is_read_until_a_page_is_empty() {
    let world = world(1);
    let models: Vec<Value> = (0..101).map(|number| model(number, "skiff")).collect();
    world.expect(page(PATH, 0), 200, answer(&models[..100], Value::Null));
    let mut second = answer(&models[100..], Value::Null);
    second["pagination"] = json!({});
    world.expect(page(PATH, 100), 200, second);
    world.expect(page(PATH, 101), 200, answer(&[], Value::Null));
    let shown = data(&run(&world, &format!("{LIST} --all")));
    assert_eq!(shown, Value::from(models));
    world.done();
}

#[test]
fn a_part_of_the_models_is_never_shown_as_the_whole() {
    let one = [model(1, "cutter")];
    for pages in [
        vec![answer(&one, 2), answer(&[], 2)],
        // It has no models, which is not the same as none.
        vec![json!({"pagination": {"total_items": 0}})],
    ] {
        let world = world(1);
        for (skip, answer) in pages.into_iter().enumerate() {
            world.expect(page(PATH, skip), 200, answer);
        }
        failure(&run(&world, &format!("{LIST} --all")), 1);
        world.done();
    }
}

#[test]
fn the_table_says_whose_outcome_it_is() {
    let world = world(1);
    let mut never = model(2, "dory");
    never["latest_version_outcome"] = Value::Null;
    never["latest_version_scan_time"] = Value::Null;
    expect_models(&world, &[model(1, "cutter"), never]);
    let table = run(&world, "models list --output table");
    let table = table.stdout_text().to_lowercase();
    for text in [
        "latest outcome",
        "latest scan",
        "cutter",
        "blocked",
        "gcs",
        "2026-05-05t06:07:08z",
    ] {
        assert!(table.contains(text), "{table}");
    }
    let dory = table.lines().find(|line| line.contains("dory"));
    let dory = dory.unwrap();
    assert!(
        dory.contains(" - ") && !dory.contains("allowed") && !dory.contains("blocked"),
        "{table}"
    );
    world.done();
}

#[test]
fn the_service_applies_the_filters() {
    let world = world(1);
    let request = page(PATH, 0)
        .query("latest_version_outcomes", "BLOCKED")
        .query("latest_version_outcomes", "ERROR")
        .query("latest_version_formats", "onnx")
        .query("latest_version_formats", "gguf")
        .query("latest_version_source_types", "GCS")
        .query("latest_version_source_types", "AZURE")
        .query("latest_version_scan_time_before", "2026-05-01T22:00:00Z")
        .query("start_time", "2026-04-30T23:00:00Z")
        .query("end_time", "2026-05-31T00:00:00Z");
    world.expect(request, 200, answer(&[], 0));
    let words = format!(
        "{LIST} --outcome BLOCKED --outcome ERROR --format onnx --format gguf --source-type GCS \
         --source-type AZURE --scanned-before 2026-05-02T00:00:00+02:00 --start 2026-05-01T00:00:00+01:00 \
         --end 2026-05-31T00:00:00Z"
    );
    assert_eq!(data(&run(&world, &words)), json!([]));
    for (flag, value) in [
        ("--outcome", "FINE"),
        ("--source-type", "FTP"),
        ("--scanned-before", "2026-05-02"),
        ("--start", "2026-05-02"),
    ] {
        let error = failure(&run(&world, &format!("{LIST} {flag} {value}")), 2);
        assert!(error.contains(flag), "{error}");
    }
    let empty = ["airs", "model-security", "models", "list", "--format", ""];
    let error = failure(&done(world.runner(&empty).run()), 2);
    assert!(error.contains("--format"), "{error}");
    world.done();
}

/// Nobody says where the service gets the name and the revision of a model from, if the scan did not have them.
#[test]
fn a_name_or_a_revision_that_is_a_uri_does_not_show_its_secrets() {
    let uri = "https://gannet-9:sprit%2Fsail@wharf.example/cutter.onnx?sig=low-ebb-44&k=Vx";
    let shown = "https://[redacted]@wharf.example/cutter.onnx?sig=[redacted]&k=[redacted]";
    let hides = |text: &str| {
        for secret in ["gannet-9", "sprit%2Fsail", "sprit/sail", "low-ebb-44", "Vx"] {
            assert!(!text.contains(secret), "{text}");
        }
    };
    for field in ["name", "latest_version_revision"] {
        let world = world(4);
        let mut one = model(1, "cutter");
        one[field] = uri.into();
        one["note"] = "from gannet-9".into();
        for format in ["json", "pretty"] {
            expect_models(&world, std::slice::from_ref(&one));
            let list = run(&world, &format!("models list --output {format}"));
            assert_eq!(list.code(), Some(0), "{}", list.stderr_text());
            hides(&list.stdout_text());
        }
        world.expect(Expect::get(format!("{PATH}/{}", uuid(1))), 200, one.clone());
        expect_models(&world, std::slice::from_ref(&one));
        let get = run(&world, &format!("models get {} --output json", uuid(1)));
        assert_eq!(data(&get)[field], shown);
        hides(&get.stdout_text());
        // The error for an ambiguous name lists the matches.
        let mut other = one.clone();
        other["uuid"] = uuid(2).into();
        let name = one["name"].as_str().unwrap().to_owned();
        expect_models(&world, &[one, other]);
        let error = failure(&run(&world, &format!("models get {name}")), 1);
        assert!(error.contains("2 items match"), "{error}");
        hides(&error);
        world.done();
    }
}

/// `name@revision` is a usual form, and has nothing to hide.
#[test]
fn a_name_with_an_at_sign_changes_no_model() {
    for (field, text) in [
        ("name", "cutter@2"),
        ("name", "version@2"),
        ("name", "harbour/cutter@refs/pr/7"),
        ("latest_version_revision", "BLOCKED@x"),
    ] {
        let world = world(4);
        let mut one = model(1, "cutter-1");
        one[field] = text.into();
        let models = [one, model(2, "cutter")];
        expect_models(&world, &models);
        assert_eq!(data(&run(&world, LIST)), json!(models), "{text}");
        expect_models(&world, &models);
        let table = run(&world, "models list --output table");
        let table = table.stdout_text();
        assert!(!table.contains("[redacted]"), "{table}");
        let name = models[0]["name"].as_str().unwrap();
        for (search, found) in [("cutter", &models[..]), (name, &models[..1])] {
            // `version@2` is no `cutter`.
            let found: Vec<&Value> = found
                .iter()
                .filter(|model| model["name"].as_str().unwrap().contains(search))
                .collect();
            expect_models(&world, &models);
            let shown = data(&run(&world, &format!("{LIST} --search {search}")));
            assert_eq!(shown, json!(found), "{text}: {search}");
        }
        world.done();
    }
}

#[test]
fn help_does_not_make_more_of_an_outcome_than_it_is() {
    let world = world(0);
    for (words, says) in [
        (
            "models",
            "each with the latest outcome of its latest version",
        ),
        (
            "models list",
            "each with the latest outcome of its latest version",
        ),
        (
            "models list",
            "has this latest outcome; an earlier scan can have ended in another way",
        ),
        ("model-versions list", "each with its latest outcome"),
    ] {
        let help = help(&world, words);
        assert!(help.contains(says), "{words}: {help}");
    }
    world.done();
}
