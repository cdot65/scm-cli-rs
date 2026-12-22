//! `scm airs redteam languages`. The service has a list for scans and one for the rest.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::{DATA, MANAGEMENT, data, failure, help, run, world};

fn answer(languages: &Value) -> Value {
    json!({
        "multilingual_enabled": true, "supported_job_types": ["STATIC"], "languages": languages,
    })
}

#[test]
fn each_plane_has_a_list_of_its_own() {
    let world = world(4);
    let scans = json!([{"code": "is", "name": "Icelandic", "country_code": "IS"}]);
    let others = json!([{"code": "mt", "name": "Maltese"}, {"code": "is", "name": "Icelandic"}]);
    let expect = |plane: &str, times| Expect::get(format!("{plane}/v1/languages")).times(times);
    world.expect(expect(DATA, 3), 200, answer(&scans));
    world.expect(expect(MANAGEMENT, 1), 200, answer(&others));
    for (flag, expected) in [
        ("", &scans),
        (" --plane data", &scans),
        (" --plane management", &others),
    ] {
        let words = format!("languages list --output json{flag}");
        assert_eq!(&data(&run(&world, &words)), expected);
    }
    let table = run(&world, "languages list --output table");
    let table = table.stdout_text();
    assert!(
        table.contains("is") && table.contains("Icelandic"),
        "{table}"
    );
    world.done();
}

#[test]
fn an_answer_without_a_list_is_an_error() {
    for plane in ["data", "management"] {
        for bad in [
            json!({}),
            json!({"multilingual_enabled": true, "supported_job_types": []}),
            answer(&Value::Null),
        ] {
            let world = world(1);
            let path = if plane == "data" { DATA } else { MANAGEMENT };
            world.expect(Expect::get(format!("{path}/v1/languages")), 200, bad);
            let words = format!("languages list --plane {plane}");
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains("does not understand"), "{error}");
            world.done();
        }
    }
}

#[test]
fn another_plane_is_a_usage_error() {
    let world = world(0);
    let error = failure(&run(&world, "languages list --plane s3cret"), 2);
    assert!(
        error.contains("accepted values: data, management"),
        "{error}"
    );
    let error = failure(&run(&world, "languages get is"), 2);
    assert!(error.contains("unknown command"), "{error}");
    assert!(help(&world, "languages list").contains("without it, those for scans"));
    world.done();
}
