//! `scm subscription` against the fixture. No real tenant was asked, so the answers have the form of the vendor's
//! document, and some differ from it on purpose.

use scm_cli_test_harness::{Expect, Fixture, HarnessError, Reply, Run, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_scm");
const INSTANCES: &str = "/subscription/v1/instances";
const LICENSES: &str = "/subscription/v1/licenses";
const AUTH_CODE: &str = "invented-auth-1";
const WILDFIRE: &str = "invented-wildfire-1";

#[track_caller]
fn done<T>(result: Result<T, HarnessError>) -> T {
    result.unwrap_or_else(|error| panic!("{error}"))
}

/// Runs `scm subscription <words>`, which signs in once and then makes the one request `expect`.
#[track_caller]
fn run(words: &str, expect: Expect, status: u16, answer: Value) -> Run {
    let (sandbox, fixture) = (done(Sandbox::new()), done(Fixture::start()));
    let tenant = fixture.tenant();
    // Only the endpoints that these commands use. A request to another would leave this machine.
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
         [endpoints]\ntoken = \"{}\"\nsase = \"{}\"\n",
        tenant.tsg_id,
        tenant.client_id,
        tenant.client_secret,
        fixture.token_url(),
        fixture.url(),
    );
    done(sandbox.write_config("tenants/lab.toml", file));
    done(sandbox.write_config("selected-tenant", "lab\n"));
    fixture.expect_token(&tenant);
    fixture.expect(
        expect.bearer(&tenant.access_token),
        Reply::json(status, answer),
    );
    let args = format!("subscription {words}");
    let run = done(
        Runner::new(&sandbox, SCM)
            .args(args.split_whitespace())
            .run(),
    );
    done(fixture.verify());
    run
}

/// Runs a command that has to stop before any request.
#[track_caller]
fn refused(args: &[&str]) -> String {
    let run = done(Runner::new(&done(Sandbox::new()), SCM).args(args).run());
    let stderr = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(2), "{args:?}: {stderr}");
    assert_eq!(run.stdout_text(), "", "{args:?}");
    stderr
}

/// Standard output as JSON, after a success.
#[track_caller]
fn data(run: &Run) -> Value {
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    serde_json::from_slice(run.stdout()).unwrap_or_else(|error| panic!("{error}"))
}

fn instance() -> Value {
    json!({
        "app_id": "logging_service", "instance_id": "i-1", "tenant_instance_name": "Harbour logs", "tsg_id": "1",
        "region": "americas", "status": "running", "serial_number": "55667788", "auth_code": AUTH_CODE,
        "support_account_name": "Harbour Inc", "url": "https://harbour.example/logs",
        "associations": [{"app_id": "prisma_access", "serial_number": "5566778899"}],
        "developer_defined_fields": {"berth": "north", "client_secret": "invented-developer-1"},
        "extra": {"license_status": "ACTIVE", "wildfire_api_key": WILDFIRE, "purchased_size": 1},
        "runtime_attributes": {"nodes": [{"password": "invented-runtime-1", "name": "a"}]},
    })
}

fn license(app: &str) -> Value {
    json!({
        "app_id": app, "claim_at": "2026-11-03 21:08:03", "claim_by": "mate@example.test", "license_id": "l-1",
        "licenses": [{
            "app_id": app, "license_expiration": "2027-01-03 02:06:10", "license_type": "BUOY-SKU",
            "purchased_size": 1000, "remaining_size": 400,
        }],
    })
}

#[test]
fn instances_are_shown_without_any_secret() {
    let mut item = instance();
    item["message"] = format!("activated with {AUTH_CODE}").into();
    let shown = run(
        "instances list --output json",
        Expect::get(INSTANCES),
        200,
        json!([item]),
    );
    let hidden = "[redacted]";
    let mut expected = item;
    expected["auth_code"] = hidden.into();
    expected["message"] = format!("activated with {hidden}").into();
    expected["developer_defined_fields"]["client_secret"] = hidden.into();
    expected["extra"]["wildfire_api_key"] = hidden.into();
    expected["runtime_attributes"]["nodes"][0]["password"] = hidden.into();
    assert_eq!(data(&shown), json!([expected]));
    assert_eq!(shown.stderr_text(), "");
}

/// The service may send one in another form than the vendor documents.
#[test]
fn a_secret_in_another_form_is_hidden_too() {
    let inner = json!({"wildfire_api_key": WILDFIRE, "licensed": true}).to_string();
    let item = json!({
        "tenant_instance_name": "a", "auth_code": 12_345_678, "extra": inner, "runtime_attributes": inner,
        "developer_defined_fields": inner, "session_token": "invented-new-1",
        "url": "https://mate:invented-login-1@harbour.example/logs?sig=invented-query-1",
    });
    for format in ["json", "pretty", "table"] {
        let words = format!("instances list --output {format}");
        let shown = run(&words, Expect::get(INSTANCES), 200, json!([item]));
        assert_eq!(shown.code(), Some(0), "{}", shown.stderr_text());
        let text = shown.stdout_text();
        assert!(
            !text.contains("invented") && !text.contains("12345678"),
            "{text}"
        );
        if format == "json" {
            assert!(text.contains("harbour.example/logs"), "{text}");
        }
    }
}

/// These fields have room for anything, so a secret can be there without a name of its own.
#[test]
fn a_secret_that_no_field_names_is_hidden_in_the_open_fields() {
    let json = json!({"password": WILDFIRE}).to_string();
    let twice = Value::from(json.as_str()).to_string();
    let pair = |name: &str, value: &str| json!({"name": name, "value": value});
    let login = "https://mate:invented-login-1@harbour.example/logs";
    let texts = [
        json.clone(),
        twice,
        format!("\u{feff}{json}"),
        format!("wildfire_api_key={WILDFIRE}"),
        login.into(),
        "see https://harbour.example/logs?invented-query-1".into(),
    ];
    for field in ["developer_defined_fields", "extra", "runtime_attributes"] {
        for text in &texts {
            for value in [
                json!(text),
                json!([text]),
                json!({"berth": "north", "a": {"b": [text]}}),
            ] {
                let mut item = json!({"instance_id": "i-1", "status": "north"});
                item[field] = value;
                let words = "instances list --output json";
                let shown = run(words, Expect::get(INSTANCES), 200, json!([item]));
                let output = shown.stdout_text();
                assert!(!output.contains("invented"), "{field}: {output}");
                assert_eq!(data(&shown)[0]["status"], "north");
            }
        }
        let mut item = json!({"instance_id": "i-1"});
        item[field] = json!([pair("api_key", "lantern"), pair("berth", "north")]);
        let words = "instances list --output json";
        let shown = data(&run(words, Expect::get(INSTANCES), 200, json!([item])));
        let expected = json!([pair("api_key", "[redacted]"), pair("berth", "north")]);
        assert_eq!(shown[0][field], expected);
    }
    for (name, value) in [
        ("Key", "Value"),
        ("attributeName", "value"),
        ("KEY", "text"),
    ] {
        let item = json!({"extra": {"pairs": [{name: "api_key", value: "lantern"}]}});
        let words = "instances list --output json";
        let shown = data(&run(words, Expect::get(INSTANCES), 200, json!([item])));
        let expected = json!({"pairs": [{name: "api_key", value: "[redacted]"}]});
        assert_eq!(shown[0]["extra"], expected);
    }
    // A word beside it that only looks like such a name hides nothing.
    let item =
        json!({"extra": {"attributes": [{"unit_of_measure": "billion_tokens", "quantity": "10"}]}});
    let words = "instances list --output json";
    let shown = data(&run(words, Expect::get(INSTANCES), 200, json!([item])));
    assert_eq!(shown, json!([item]));
    // Any text in the place of the whole field is hidden, but only there.
    let item = json!({"extra": "running", "status": "running", "message": login, "provisioning_message": login});
    let words = "instances list --output json";
    let shown = data(&run(words, Expect::get(INSTANCES), 200, json!([item])));
    let hidden = "[redacted]";
    let expected = json!([{
        "extra": hidden, "status": "running", "message": hidden, "provisioning_message": hidden,
    }]);
    assert_eq!(shown, expected);
}

/// The example in the vendor's document, with other values in the same forms.
#[test]
fn ordinary_values_in_the_open_fields_are_shown() {
    let item = json!({
        "developer_defined_fields": {"name1": "value1"},
        "extra": {
            "any_extra_field": "any extra value", "app_display_name": "Harbour Data Lake", "is_trial": true,
            "entitlement_group_id": "0b5e3c1a-7d42-4f0e-9a61-2c8d5e7f9b13", "sales_account_id": "0022000000aBCddEEE",
            "home": "https://harbour.example/logs", "seen": "2026-11-03 21:08:03", "mate": "mate@example.test",
        },
    });
    let words = "instances list --output json";
    let shown = run(words, Expect::get(INSTANCES), 200, json!([item]));
    assert_eq!(data(&shown), json!([item]));
}

#[test]
fn instances_that_look_alike_are_all_shown() {
    let nameless = json!({"app_id": "directory_sync", "region": "europe"});
    let mut twin = instance();
    twin["app_id"] = "directory_sync".into();
    let items = json!([
        {"tenant_instance_name": "a", "instance_id": ""}, {"tenant_instance_name": "a", "instance_id": ""},
        nameless, nameless, twin, {"tenant_instance_name": "b", "instance_id": "i-1"}, {},
    ]);
    let words = "instances list --all --output json";
    let shown = data(&run(words, Expect::get(INSTANCES), 200, items));
    assert_eq!(shown.as_array().map(Vec::len), Some(7), "{shown}");
}

#[test]
fn fields_that_scm_does_not_know_or_expect_are_shown() {
    let instances = json!([{
        "instance_id": 7, "status": {"phase": "running"}, "iam_controlled": "yes", "associations": "none",
        "extra": 3, "message": "Is it up? See #4", "tide": {"level": 3}, "region": null,
    }]);
    let words = "instances list --output json";
    let shown = run(words, Expect::get(INSTANCES), 200, instances.clone());
    assert_eq!(data(&shown), instances);

    let licenses = json!([
        {"license_id": 7, "app_id": true, "licenses": {"a": 1}, "tide": "high"},
        {"license_id": "l-1", "licenses": [{"license_expiration": 5, "depth": "7"}]},
    ]);
    let words = "licenses list --output json";
    let shown = run(words, Expect::get(LICENSES), 200, licenses.clone());
    assert_eq!(data(&shown), licenses);
}

#[test]
fn the_tenants_below_are_asked_for_only_with_the_flag() {
    // By the vendor's document, any value of the parameter asks for them, also `false`. The fixture refuses a
    // query that it does not expect.
    run("instances list", Expect::get(INSTANCES), 200, json!([]));
    let expect = Expect::get(INSTANCES).query("with_children", "true");
    let words = "instances list --with-children --output json";
    let shown = data(&run(words, expect, 200, json!([instance()])));
    assert_eq!(shown[0]["tsg_id"], "1");
}

/// The vendor's own example has one ID for the licenses of two applications.
#[test]
fn licenses_with_the_same_id_are_all_shown() {
    let mut other = license("prisma_access");
    // A field that scm does not know.
    other["serial_number"] = "9".into();
    let items = json!([
        license("prisma_access"), license("prisma_access"), other, license("logging_service"), {"app_id": "a"},
        {"app_id": "a"},
    ]);
    for words in ["", " --all", " --license-id l-1"] {
        let expect = match words {
            " --license-id l-1" => Expect::get(LICENSES).query("license_id", "l-1"),
            _ => Expect::get(LICENSES),
        };
        let words = format!("licenses list{words} --output json");
        let shown = run(&words, expect, 200, items.clone());
        assert_eq!(data(&shown), items, "{words}");
    }
}

#[test]
fn the_service_filters_licenses_by_id() {
    let expect = Expect::get(LICENSES).query("license_id", "l-1");
    let words = "licenses list --license-id l-1 --output json";
    let shown = data(&run(words, expect, 200, json!([license("a")])));
    assert_eq!(shown, json!([license("a")]));
    for value in ["", " ", " l-1", "l\n1"] {
        let args = ["subscription", "licenses", "list", "--license-id", value];
        assert!(refused(&args).contains("--license-id"), "{value:?}");
    }
}

#[test]
fn a_table_has_what_tells_items_apart() {
    let words = "instances list --output table";
    let shown = run(words, Expect::get(INSTANCES), 200, json!([instance()]));
    let text = shown.stdout_text();
    for part in [
        "Harbour logs",
        "i-1",
        "logging_service",
        "running",
        "americas",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    for part in ["Harbour Inc", "55667788", "[redacted]"] {
        assert!(!text.contains(part), "{part}: {text}");
    }
    let words = "licenses list --output table";
    let shown = run(words, Expect::get(LICENSES), 200, json!([license("a")]));
    let text = shown.stdout_text();
    for part in ["l-1", "BUOY-SKU", "400", "2027-01-03"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("mate@example.test"), "{text}");
}

#[test]
fn a_limit_says_that_there_may_be_more() {
    let items =
        || json!([instance(), {"tenant_instance_name": "b"}, {"tenant_instance_name": "c"}]);
    let words = "instances list --limit 2 --output json";
    let shown = run(words, Expect::get(INSTANCES), 200, items());
    assert_eq!(data(&shown).as_array().map(Vec::len), Some(2));
    assert!(
        shown.stderr_text().contains("there may be more"),
        "{}",
        shown.stderr_text()
    );
    for words in ["--search HARBOUR", "--name b", "--limit 1 --name c"] {
        let words = format!("instances list {words} --output json");
        let shown = run(&words, Expect::get(INSTANCES), 200, items());
        assert_eq!(data(&shown).as_array().map(Vec::len), Some(1), "{words}");
    }
}

#[test]
fn an_answer_that_is_no_list_is_an_error() {
    for (resource, path) in [("instances", INSTANCES), ("licenses", LICENSES)] {
        for answer in [json!({"items": [], "auth_code": AUTH_CODE}), json!(null)] {
            let words = format!("{resource} list --output json");
            let shown = run(&words, Expect::get(path), 200, answer);
            assert_eq!(shown.code(), Some(1));
            assert_eq!(shown.stdout_text(), "");
            assert!(!shown.stderr_text().contains(AUTH_CODE));
        }
        let shown = run(
            &format!("{resource} list"),
            Expect::get(path),
            404,
            json!({}),
        );
        assert_eq!(shown.code(), Some(1));
        assert!(
            shown.stderr_text().contains("404"),
            "{}",
            shown.stderr_text()
        );
    }
}

#[test]
fn nothing_can_be_changed_and_help_says_what_was_tried() {
    for resource in ["instances", "licenses"] {
        for verb in ["get", "create", "update", "delete", "export", "import"] {
            refused(&["subscription", resource, verb]);
        }
        for words in [vec![resource], vec![resource, "list"]] {
            let args = [vec!["subscription"], words, vec!["--help"]].concat();
            let help = done(Runner::new(&done(Sandbox::new()), SCM).args(&args).run());
            let help = help.stdout_text().into_owned();
            let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
            for part in [
                "scm cannot notice if some are missing",
                "take care who gets the output",
            ] {
                assert!(help.contains(part), "{args:?}: {help}");
            }
        }
    }
}

#[test]
fn the_old_requests_that_nothing_can_undo_say_why_they_are_gone() {
    for verb in ["create-free", "onboard"] {
        for before in [&["airs", "subscription"][..], &["subscription"]] {
            let args = [
                before,
                &["instances", verb, "--app-id=s3cret", "--accept-eula"],
            ]
            .concat();
            let error = refused(&args);
            for part in [
                "was dropped, because scm does not manage tenants in the cloud",
                "nothing can undo",
                "`scm subscription instances list`",
            ] {
                assert!(error.contains(part), "{args:?}: {error}");
            }
            assert!(!error.contains("s3cret"), "{error}");
        }
    }
}
