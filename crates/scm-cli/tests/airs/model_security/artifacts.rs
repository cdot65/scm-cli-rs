//! `scm airs model-security artifacts`: the skills that were scanned.

use super::*;

const PATH: &str = "/aims/data/v1/artifacts";

/// A skill with a field that neither `scm` nor the SDK knows.
fn skill(number: usize, name: &str) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1029384756", "name": name,
        "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-02T08:00:00Z",
        "latest_version_uuid": uuid(number + 500), "latest_version_revision": "ebb-3",
        "latest_version_fingerprint": print(number), "latest_version_outcome": "BLOCKED",
        "latest_version_scan_time": "2026-12-03T08:00:00Z", "latest_version_channels": ["CI_CD"],
        "latest_version_source_types": ["GITLAB"], "tide": {"height": 4},
    })
}

/// The service insists on the type, and knows only this one.
fn skills(skip: usize) -> Expect {
    page(PATH, skip).query("artifact_type", "SKILL")
}

fn answer(skills: &[Value], total: impl Into<Value>) -> Value {
    listed("artifacts", skills, total)
}

fn capped(skills: &[Value], total: usize) -> Value {
    let mut answer = answer(skills, total);
    answer["count_capped"] = true.into();
    answer
}

#[test]
fn a_capped_total_does_not_end_the_list() {
    let world = world(3);
    let all: Vec<Value> = (0..101)
        .map(|number| skill(number, &format!("buoy-{number}")))
        .collect();
    world.expect(skills(0), 200, capped(&all[..100], 100));
    world.expect(skills(100), 200, capped(&all[100..], 100));
    world.expect(skills(101), 200, capped(&[], 100));
    let shown = data(&run(&world, "artifacts list --all --output json"));
    assert_eq!(shown, json!(all));
    // A part that ends where the service stopped counting is not all there is.
    world.expect(skills(0), 200, capped(&all[..100], 100));
    let part = run(&world, "artifacts list --limit 100 --output json");
    assert_eq!(data(&part), json!(all[..100]));
    let status = part.stderr_text();
    assert!(status.contains("there may be more"), "{status}");
    // A total that is no cap ends it.
    world.expect(skills(0), 200, answer(&all[..2], 2));
    let shown = data(&run(&world, "artifacts list --all --output json"));
    assert_eq!(shown, json!(all[..2]));
    world.done();
}

/// The service may mark only the first page. The totals of the others are then still no totals.
#[test]
fn a_cap_counts_for_the_whole_list() {
    let world = world(2);
    let all: Vec<Value> = (0..250)
        .map(|number| skill(number, &format!("buoy-{number}")))
        .collect();
    let expect_all = || {
        world.expect(skills(0), 200, capped(&all[..100], 200));
        world.expect(skills(100), 200, answer(&all[100..200], 200));
        world.expect(skills(200), 200, answer(&all[200..], 200));
        world.expect(skills(250), 200, answer(&[], 200));
    };
    expect_all();
    let shown = data(&run(&world, "artifacts list --all --output json"));
    assert_eq!(shown, json!(all));
    // Without a cap, a total that is too small stays an error.
    world.expect(skills(0), 200, answer(&all[..100], 200));
    world.expect(skills(100), 200, answer(&all[100..200], 150));
    let error = failure(&run(&world, "artifacts list --all --output json"), 1);
    assert!(error.contains("more items than it announced"), "{error}");
    world.done();
}

#[test]
fn the_filters_go_to_the_service() {
    let world = world(1);
    let request = skills(0)
        .query("fingerprint", print(7))
        .query("latest_version_outcomes", "BLOCKED")
        .query("latest_version_outcomes", "ERROR")
        .query("latest_version_source_types", "GITLAB")
        .query("latest_version_source_types", "S3")
        .query("latest_version_channels", "CI_CD")
        .query("latest_version_channels", "UI")
        .query("start_time", "2026-04-01T22:00:00Z")
        .query("end_time", "2026-04-03T00:00:00Z");
    world.expect(request, 200, answer(&[], 0));
    let words = format!(
        "artifacts list --output json --fingerprint {} --outcome BLOCKED --outcome ERROR \
         --source-type GITLAB --source-type S3 --channel CI_CD --channel UI \
         --start 2026-04-02T00:00:00+02:00 --end 2026-04-03T00:00:00Z",
        print(7)
    );
    assert_eq!(data(&run(&world, &words)), json!([]));
    for flag in ["fingerprint", "outcome", "source-type", "channel"] {
        let error = failure(&run(&world, &format!("artifacts list --{flag} s3cret")), 2);
        let expected = format!("invalid or missing value for `--{flag}");
        assert!(error.contains(&expected), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
    let help = help(&world, "artifacts list");
    assert_eq!(help.matches("can be repeated").count(), 3, "{help}");
    world.done();
}

/// An override needs the fingerprint.
#[test]
fn people_see_the_outcome_and_the_fingerprint() {
    let world = world(3);
    let one = skill(1, "tide-table");
    world.expect(skills(0), 200, answer(std::slice::from_ref(&one), 1));
    let table = run(&world, "artifacts list --output table");
    let table = table.stdout_text();
    for text in ["tide-table", &uuid(1), "BLOCKED", "GITLAB"] {
        assert!(table.contains(text), "{table}");
    }
    world.expect(skills(0), 200, answer(std::slice::from_ref(&one), 1));
    let direct = || Expect::get(format!("{PATH}/{}", uuid(1)));
    world.expect(direct(), 200, one.clone());
    let shown = run(&world, "artifacts get tide-table");
    let shown = shown.stdout_text();
    for text in ["Latest version fingerprint", &print(1), "ebb-3"] {
        assert!(shown.contains(text), "{shown}");
    }
    world.expect(skills(0), 200, answer(&[one, skill(2, "tide-table")], 2));
    let error = failure(&run(&world, "artifacts get tide-table"), 1);
    assert!(error.contains("2 items match"), "{error}");
    world.done();
}

#[test]
fn nothing_changes_an_artifact() {
    let world = world(0);
    for verb in ["create", "update", "delete", "export", "import"] {
        let error = failure(&run(&world, &format!("artifacts {verb}")), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    let error = failure(&run(&world, "artifacts list --artifact-type s3cret"), 2);
    assert!(error.contains("--artifact-type` was dropped"), "{error}");
    assert!(!error.contains("s3cret"), "{error}");
    world.done();
}
