//! `sase insights`, which `firewalls` does not have. No real tenant was ever asked by `scm`, so the answers here have the
//! form that the SDK reads.

use scm_cli_test_harness::{Expect, Reply};
use serde_json::{Value, json};

use crate::{World, data, done, failure};

const ALERTS: &str = "prisma_sase_external_alerts_current";
const NOT_SENT: &str = "this command needs a region, and the registered tenant has none; set it with `scm tenant update \
                        lab --region <REGION>`, or give `--region` for this command alone";

/// The tenant has the region `americas`.
fn world(sign_ins: usize) -> World {
    let world = done(World::new(sign_ins));
    let (tenant, fixture) = (&world.tenant, &world.fixture);
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\nregion = \"americas\"\n\
         [endpoints]\ntoken = \"{}\"\nstrata = \"{}\"\n",
        tenant.tsg_id,
        tenant.client_id,
        tenant.client_secret,
        fixture.token_url(),
        fixture.url(),
    );
    done(world.sandbox.write_config("tenants/lab.toml", file));
    world
}

/// Every request says in which region it asks, and for which tenant.
fn asks(world: &World, resource: &str, region: &str, body: Value) -> Expect {
    Expect::post(format!("/insights/v3.0/resource/query/{resource}"))
        .header("x-panw-region", region)
        .header("prisma-tenant", &world.tenant.tsg_id)
        .json(body)
}

fn answer(rows: &[Value]) -> Value {
    json!({
        "header": {
            "createdAt": "2026-03-01T00:00:00Z", "dataCount": rows.len(), "fieldList": [],
            "isResourceDataOverridden": false, "name": "made-up", "requestId": "made-up",
            "status": {"subCode": 200},
        },
        "data": rows,
    })
}

fn alert(number: usize) -> Value {
    json!({
        "alert_id": format!("alert-{number}"), "message": "Tunnel down", "severity": "Critical", "severity_id": 4,
        "state": "Raised", "category": "Network", "code": "TUNNEL_DOWN", "age": 100, "clear_reason": null,
        "raised_time": "2026-03-01T00:00:00Z", "updated_time": "2026-03-01T00:01:40Z",
        // The query asks for these two as texts of JSON.
        "primary_impacted_objects": "[\"site-1\"]", "resource_context": "{\"site\":\"Harbour\",\"api_key\":\"gull-key-1\"}",
    })
}

/// The same as `scm` shows it.
fn shown(number: usize) -> Value {
    let mut alert = alert(number);
    alert["primary_impacted_objects"] = json!(["site-1"]);
    alert["resource_context"] = json!({"site": "Harbour", "api_key": "[redacted]"});
    alert
}

fn alerts(count: usize) -> Vec<Value> {
    (1..=count).map(alert).collect()
}

fn rule(property: &str, operator: &str, values: Value) -> Value {
    json!({"property": property, "operator": operator, "values": values})
}

fn last_days(days: u32) -> Value {
    rule("updated_time", "last_n_days", json!([days]))
}

fn wanted(count: u32, rules: &[Value]) -> Value {
    let plain = |name: &str| json!({"property": name});
    let as_text = |name: &str| json!({"property": name, "function": "to_json_string"});
    json!({
        "properties": [
            plain("alert_id"), plain("message"), plain("severity"), plain("severity_id"), plain("state"),
            plain("category"), plain("code"), plain("raised_time"), plain("updated_time"), plain("clear_reason"),
            plain("age"), as_text("primary_impacted_objects"), as_text("resource_context"),
        ],
        "filter": {"rules": rules},
        "count": count,
    })
}

#[test]
fn without_a_region_nothing_is_sent_and_the_error_names_the_setting() {
    let world = done(World::new(0));
    let query = "sase insights query --resource sites/site_count --file -";
    let commands = [
        "sase insights alerts list",
        "sase insights alerts get alert-1",
        "sase insights alerts show-stats",
        "sase insights alerts trend",
        query,
    ];
    for words in commands {
        let stderr = failure(&world.run_with(words, "{}"), 1);
        assert!(stderr.contains(NOT_SENT), "{words}: {stderr}");
        let stderr = failure(
            &world.run_with(&format!("{words} --region typed/x"), "{}"),
            2,
        );
        assert!(
            stderr.contains("`--region` must be 1 to 64 letters"),
            "{stderr}"
        );
        assert!(!stderr.contains("typed"), "{stderr}");
    }
    world.done();
}

#[test]
fn list_and_get_show_alerts_of_the_region_of_the_tenant_or_the_one_typed() {
    let world = world(7);
    let count = |region, count| asks(&world, ALERTS, region, wanted(count, &[last_days(30)]));
    world.expect(count("americas", 101), answer(&alerts(2)));
    let list = world.run("sase insights alerts list --output json");
    assert_eq!(data(&list), json!([shown(1), shown(2)]));

    world.expect(count("europe", 101), answer(&alerts(1)));
    let table = world.run("sase insights alerts ls --region europe --output table");
    for text in [
        "Tunnel down",
        "Critical",
        "Raised",
        "Network",
        "alert-1",
        "Raised time",
        "Updated time",
    ] {
        assert!(table.stdout_text().contains(text), "{text}: {table:?}");
    }

    world.expect(count("americas", 101), answer(&[]));
    let none = world.run("sase insights alerts list --output json");
    assert_eq!(data(&none), json!([]));
    assert_eq!(
        none.stderr_text(),
        "the service sent no alerts of Prisma Access for the region americas; a wrong region can look like this\n"
    );

    // No window: an old alert is found by its ID too.
    let one = |id: &str| wanted(1, &[rule("alert_id", "equals", json!([id]))]);
    world.expect(
        asks(&world, ALERTS, "europe", one("alert-1")),
        answer(&alerts(1)),
    );
    let get = world.run("sase insights alerts get alert-1 --region europe --output json");
    assert_eq!(data(&get), shown(1));
    world.expect(
        asks(&world, ALERTS, "americas", one("alert-1")),
        answer(&alerts(1)),
    );
    let get = world.run("sase insights alerts get alert-1 --output pretty");
    for heading in [
        "Severity ID:",
        "Clear reason:",
        "Primary impacted objects:",
        "Resource context:",
    ] {
        assert!(get.stdout_text().contains(heading), "{heading}: {get:?}");
    }
    world.expect(asks(&world, ALERTS, "americas", one("gone-1")), answer(&[]));
    let stderr = failure(&world.run("sase insights alerts get gone-1"), 1);
    assert!(
        stderr.contains("there is no alert with that ID in this region"),
        "{stderr}"
    );
    assert!(!stderr.contains("gone-1"), "{stderr}");
    // Another alert than the one that was asked for is not shown.
    world.expect(
        asks(&world, ALERTS, "americas", one("gone-1")),
        answer(&alerts(1)),
    );
    let stderr = failure(&world.run("sase insights alerts get gone-1"), 1);
    assert!(
        stderr.contains("another item than the one asked for"),
        "{stderr}"
    );
    world.done();
}

#[test]
fn each_filter_is_sent() {
    let world = world(4);
    let rules = [
        last_days(7),
        rule("folder", "equals", json!(["Texas"])),
        rule("severity", "in", json!(["Critical", "High"])),
        rule("state", "in", json!(["Raised", "Cleared"])),
        rule("category", "equals", json!(["Network"])),
    ];
    world.expect(
        asks(&world, ALERTS, "americas", wanted(4, &rules)),
        answer(&[]),
    );
    let list = world.run(
        "sase insights alerts list --days 7 --in-folder Texas --severity Critical --severity High --status Raised \
         --status Cleared --category Network --limit 3 --output json",
    );
    assert_eq!(data(&list), json!([]));

    // Whole seconds, and never more than what was asked for. A time before 1970 is no number of days.
    let after = |seconds: i64| rule("updated_time", "greater_or_equal", json!([seconds]));
    let before = |seconds: i64| rule("updated_time", "less_or_equal", json!([seconds]));
    for (flags, rules) in [
        (
            "--start 2026-03-01T02:00:00.5+02:00 --end 2026-03-01T00:00:09.9Z",
            vec![after(1_772_323_201), before(1_772_323_209)],
        ),
        ("--start 2026-03-01T00:00:00Z", vec![after(1_772_323_200)]),
        ("--end 1960-01-01T00:00:00Z", vec![before(0)]),
    ] {
        world.expect(
            asks(&world, ALERTS, "americas", wanted(101, &rules)),
            answer(&[]),
        );
        let list = world.run(&format!("sase insights alerts list {flags} --output json"));
        assert_eq!(data(&list), json!([]));
    }

    for (wrong, says) in [
        ("--days 7 --start 2026-03-01T00:00:00Z", "--days"),
        (
            "--start 2026-03-02T00:00:00Z --end 2026-03-01T00:00:00Z",
            "`--start` is later than `--end`",
        ),
        ("--severity=", "`--severity` needs a value"),
    ] {
        let stderr = failure(&world.run(&format!("sase insights alerts list {wrong}")), 2);
        assert!(stderr.contains(says), "{stderr}");
    }
    world.done();
}

/// The service gives no sign that there are more.
#[test]
fn a_list_that_may_be_cut_says_so_or_is_an_error() {
    let world = world(12);
    let ask = |count, rows: &[Value]| {
        let expect = asks(&world, ALERTS, "americas", wanted(count, &[last_days(30)]));
        world.expect(expect, answer(rows));
    };
    let list = |flags: &str| world.run(&format!("sase insights alerts list {flags} --output json"));
    ask(3, &alerts(3));
    let two = list("--limit 2");
    assert_eq!(data(&two), json!([shown(1), shown(2)]));
    assert!(
        two.stderr_text()
            .contains("showing 2 items; there may be more")
    );
    ask(3, &alerts(2));
    let two = list("--limit 2");
    assert_eq!(data(&two), json!([shown(1), shown(2)]));
    assert_eq!(two.stderr_text(), "");

    // The third row is the first alert again, so there may be a third alert.
    ask(3, &[alert(1), alert(2), alert(1)]);
    let two = list("--limit 2");
    assert_eq!(data(&two), json!([shown(1), shown(2)]));
    assert!(two.stderr_text().contains("there may be more"));

    // Too few different ones for the limit, so it asks for as many as it can.
    ask(3, &[alert(1), alert(1), alert(1)]);
    ask(5000, &alerts(2));
    let two = list("--limit 2");
    assert_eq!(data(&two), json!([shown(1), shown(2)]));
    assert_eq!(two.stderr_text(), "");

    // All that were asked for came, though the service may have stopped there.
    for (limit, count) in [(1000, 1001), (5000, 5000)] {
        ask(count, &alerts(limit));
        let run = list(&format!("--limit {limit}"));
        assert_eq!(data(&run).as_array().map(Vec::len), Some(limit));
        let says = format!("showing {limit} items; there may be more");
        assert!(run.stderr_text().contains(&says), "{limit}");
    }
    // Fewer than were asked for, and the service may have more.
    ask(1501, &alerts(1000));
    ask(5000, &alerts(1000));
    let stderr = failure(&list("--limit 1500"), 1);
    assert!(stderr.contains("so some may be missing"), "{stderr}");

    ask(5000, &alerts(1200));
    let all = list("--all");
    assert_eq!(data(&all).as_array().map(Vec::len), Some(1200));

    // The most that the SDK takes, the most that the vendor's Python SDK takes, and a count that says it.
    let mut counted = answer(&alerts(2));
    counted["header"]["dataCount"] = json!(3);
    for whole in [answer(&alerts(5000)), answer(&alerts(1000)), counted] {
        let expect = asks(&world, ALERTS, "americas", wanted(5000, &[last_days(30)]));
        world.expect(expect, whole);
        let stderr = failure(&list("--all"), 1);
        assert!(stderr.contains("so some may be missing"), "{stderr}");
        assert!(stderr.contains("`--days`"), "{stderr}");
    }

    // What is searched for could be in the part that is missing.
    ask(5000, &alerts(5000));
    let stderr = failure(&list("--search tunnel --limit 2"), 1);
    assert!(stderr.contains("so some may be missing"), "{stderr}");
    world.done();
}

#[test]
fn show_stats_counts_the_alerts_of_a_window() {
    let world = world(4);
    let stats = |by: &str, rules: &[Value]| {
        json!({
            "properties": [
                {"property": by}, {"property": "alert_id", "function": "distinct_count", "alias": "count"},
            ],
            "filter": {"rules": rules},
            "count": 5000,
        })
    };
    let no_notifications = rule("severity", "not_in", json!(["Notification"]));
    let rows = [json!({"severity": "Critical", "count": 7})];
    let expect = stats("severity", &[last_days(30), no_notifications]);
    for format in ["json", "table"] {
        world.expect(
            asks(&world, ALERTS, "americas", expect.clone()),
            answer(&rows),
        );
        let run = world.run(&format!(
            "sase insights alerts show-stats --output {format}"
        ));
        if format == "json" {
            assert_eq!(data(&run), json!(rows));
        } else {
            assert_eq!(run.stdout_text(), "Severity  Count\nCritical  7\n");
        }
    }
    world.expect(
        asks(&world, ALERTS, "europe", stats("state", &[last_days(7)])),
        answer(&[]),
    );
    let none = world.run(
        "sase insights alerts show-stats --group-by state --days 7 --with-notifications --region europe --output json",
    );
    assert_eq!(data(&none), json!([]));
    assert!(
        none.stderr_text()
            .contains("the service sent no rows for the region europe"),
        "{none:?}"
    );

    // The header counts more rows than came.
    let mut counted = answer(&rows);
    counted["header"]["dataCount"] = json!(2);
    world.expect(asks(&world, ALERTS, "americas", expect), counted);
    let stderr = failure(&world.run("sase insights alerts show-stats"), 1);
    assert!(stderr.contains("so some may be missing"), "{stderr}");
    assert!(stderr.contains("`--days`"), "{stderr}");
    world.done();
}

#[test]
fn trend_counts_by_the_time_that_fits_the_state() {
    let world = world(5);
    let trend = |time: &str, days: u32, range: &str, more: &[Value]| {
        let window = rule(time, "last_n_days", json!([days]));
        let rules = [&[window], more].concat();
        json!({
            "properties": [{"property": "alert_id", "function": "distinct_count", "alias": "count"}],
            "histogram": {"property": time, "enableEmptyInterval": true, "range": range, "value": "1"},
            "filter": {"rules": rules},
            "count": 5000,
        })
    };
    let no_notifications = || rule("severity", "not_in", json!(["Notification"]));
    let state = |state: &str| rule("state", "equals", json!([state]));
    let rows = [json!({"raised_time": 1_772_323_200, "count": 3})];
    world.expect(
        asks(
            &world,
            ALERTS,
            "americas",
            trend(
                "raised_time",
                7,
                "hour",
                &[state("Raised"), no_notifications()],
            ),
        ),
        answer(&rows),
    );
    // Nobody knows what the service calls the time, so the heading is its word.
    let table = world.run("sase insights alerts trend --output table");
    assert_eq!(table.code(), Some(0), "{table:?}");
    assert_eq!(table.stdout_text(), "raised_time  count\n1772323200   3\n");

    world.expect(
        asks(
            &world,
            ALERTS,
            "americas",
            trend(
                "updated_time",
                2,
                "day",
                &[state("Cleared"), no_notifications()],
            ),
        ),
        answer(&rows),
    );
    let run = world
        .run("sase insights alerts trend --state Cleared --days 2 --interval day --output json");
    assert_eq!(data(&run), json!(rows));
    world.expect(
        asks(
            &world,
            ALERTS,
            "americas",
            trend("updated_time", 7, "hour", &[]),
        ),
        answer(&rows),
    );
    let run =
        world.run("sase insights alerts trend --state all --with-notifications --output json");
    assert_eq!(data(&run), json!(rows));

    // As many as could be all that the service sends at once, and fewer than the header counts.
    let many: Vec<Value> = (0..1000)
        .map(|hour| json!({"raised_time": hour, "count": 1}))
        .collect();
    let mut counted = answer(&many[..100]);
    counted["header"]["dataCount"] = json!(168);
    for cut in [answer(&many), counted] {
        let body = trend("updated_time", 60, "hour", &[]);
        world.expect(asks(&world, ALERTS, "americas", body), cut);
        let run =
            world.run("sase insights alerts trend --state all --with-notifications --days 60");
        let stderr = failure(&run, 1);
        assert!(stderr.contains("so some may be missing"), "{stderr}");
        assert!(stderr.contains("`--interval day`"), "{stderr}");
    }
    world.done();
}

#[test]
fn query_sends_the_file_and_shows_the_rows_without_what_looks_like_a_secret() {
    let world = world(3);
    let body = json!({"filter": {"rules": [last_days(1)]}, "count": 2});
    let rows = [
        json!({"site": "Harbour", "a/b": 1, "api_key": "gull-key-2"}),
        json!({"site": "Dallas", "mbps": 2.5}),
    ];
    let ask = || {
        let expect = asks(&world, "sites/site_count", "americas", body.clone());
        world.expect(expect, answer(&rows));
    };
    let words = "sase insights query --resource sites/site_count --file -";
    ask();
    let run = world.run_with(&format!("{words} --output json"), &body.to_string());
    let mut hidden = answer(&rows);
    hidden["data"][0]["api_key"] = json!("[redacted]");
    assert_eq!(data(&run), hidden);
    // As many as the file asks for.
    assert!(run.stderr_text().contains("there may be more"), "{run:?}");

    ask();
    let run = world.run_with(&format!("{words} --output table"), &body.to_string());
    assert_eq!(
        run.stdout_text(),
        "a/b  api_key     mbps  site\n1    [redacted]  -     Harbour\n-    -           2.5   Dallas\n"
    );
    world.expect(
        asks(&world, "sites/site_count", "americas", json!({})),
        answer(&[]),
    );
    let run = world.run_with(&format!("{words} --output table"), "{}");
    assert_eq!((run.code(), &*run.stdout_text()), (Some(0), ""), "{run:?}");
    assert!(run.stderr_text().contains("sent no rows"), "{run:?}");
    world.done();
}

/// A service can send JSON as a text, as it does for the context of an alert, and JSON in that again.
#[test]
fn a_secret_inside_a_text_of_json_is_hidden() {
    let world = world(4);
    let deep = json!({"api_key": "gull-key-4"}).to_string();
    // The last one is too short to be hidden wherever it turns up.
    let context =
        json!({"site": "Harbour", "api_key": "gull-key-3", "inner": deep, "password": "ab"});
    let hidden_deep = json!({"api_key": "[redacted]"}).to_string();
    let hidden = json!({
        "site": "Harbour", "api_key": "[redacted]", "inner": hidden_deep, "password": "[redacted]",
    });
    let rows = [json!({"resource_context": context.to_string(), "note": "[1, 2]"})];
    for format in ["json", "table"] {
        world.expect(
            asks(&world, "sites/site_count", "americas", json!({})),
            answer(&rows),
        );
        let words = "sase insights query --resource sites/site_count --file - --output";
        let run = world.run_with(&format!("{words} {format}"), "{}");
        assert!(!run.stdout_text().contains("gull-key"), "{run:?}");
        if format == "json" {
            // The rest stays as it came.
            let row = json!({"resource_context": hidden.to_string(), "note": "[1, 2]"});
            assert_eq!(data(&run)["data"], json!([row]));
        }
    }

    let mut one = alert(1);
    one["primary_impacted_objects"] = json!([context.to_string()]).to_string().into();
    for command in ["list", "get alert-1"] {
        world.fixture.expect(
            Expect::post(format!("/insights/v3.0/resource/query/{ALERTS}"))
                .any_body()
                .bearer(&world.tenant.access_token),
            Reply::json(200, answer(std::slice::from_ref(&one))),
        );
        let run = world.run(&format!("sase insights alerts {command} --output json"));
        let shown = data(&run);
        let shown = shown.get(0).unwrap_or(&shown);
        assert_eq!(
            shown["primary_impacted_objects"],
            json!([hidden.to_string()])
        );
    }
    world.done();
}

#[test]
fn query_refuses_what_cannot_be_right_before_it_asks() {
    let world = world(0);
    for path in [
        "/sites/site_count",
        "sitez/",
        "../x",
        "a//b",
        "a\\b",
        "a/b/c/d/e/f/g/h/i",
    ] {
        let words = format!("sase insights query --file - --resource {path}");
        let stderr = failure(&world.run_with(&words, "{}"), 2);
        assert!(stderr.contains("such as `sites/site_count`"), "{stderr}");
        assert!(!stderr.contains(path), "{stderr}");
    }
    for (body, says) in [
        // Without this, the service would answer as if there were no filter.
        (
            "{\"filters\": {\"s3cret\": 1}}",
            "`properties`, `filter`, `count` and `histogram`",
        ),
        (
            "{\"count\": 0}",
            "`count` must be a whole number from 1 to 5000",
        ),
        (
            "{\"count\": 5001}",
            "`count` must be a whole number from 1 to 5000",
        ),
        (
            "{\"count\": \"9\"}",
            "`count` must be a whole number from 1 to 5000",
        ),
        (
            "{\"properties\": \"s3cret\"}",
            "`properties` must be a list",
        ),
        ("{\"filter\": [\"s3cret\"]}", "`filter` must be an object"),
        (
            "{\"histogram\": \"s3cret\"}",
            "`histogram` must be an object",
        ),
        ("[{}, {}]", "needs exactly one item"),
    ] {
        let stderr = failure(
            &world.run_with(
                "sase insights query --file - --resource sites/site_count",
                body,
            ),
            1,
        );
        assert!(stderr.contains(says), "{body}: {stderr}");
        assert!(!stderr.contains("s3cret"), "{stderr}");
    }
    world.done();
}

/// A query changes nothing, so an error never says that it may have, and it is not sent again.
#[test]
fn a_query_that_failed_is_not_repeated_and_changed_nothing() {
    let world = world(8);
    for words in [
        "sase insights alerts list",
        "sase insights alerts show-stats",
        "sase insights alerts trend",
        "sase insights query --resource sites/site_count --file -",
    ] {
        for reply in [
            Reply::json(503, json!({"error": "gull"})),
            Reply::json(200, json!({"header": {}})),
        ] {
            let resource = if words.contains("query") {
                "sites/site_count"
            } else {
                ALERTS
            };
            let expect = Expect::post(format!("/insights/v3.0/resource/query/{resource}"));
            world
                .fixture
                .expect(expect.any_body().bearer(&world.tenant.access_token), reply);
            let stderr = failure(&world.run_with(words, "{}"), 1);
            assert!(!stderr.contains("already have acted"), "{words}: {stderr}");
            assert!(!stderr.contains("gull"), "{stderr}");
        }
    }
    world.done();
}

#[test]
fn help_says_what_nobody_has_tried_and_the_trace_has_no_filter() {
    let world = world(1);
    for words in ["alerts list", "alerts show-stats", "alerts trend", "query"] {
        let help = world.run(&format!("sase insights {words} --help"));
        let help = help
            .stdout_text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            help.contains("Nobody has tried this with a real tenant yet"),
            "{help}"
        );
        assert!(
            help.contains("A wrong region can look like one without"),
            "{help}"
        );
    }
    world.fixture.expect(
        Expect::post(format!("/insights/v3.0/resource/query/{ALERTS}"))
            .any_body()
            .bearer(&world.tenant.access_token),
        Reply::json(200, answer(&[])),
    );
    let run = world.run("sase insights alerts list --category gull-street --debug");
    assert_eq!(run.code(), Some(0), "{run:?}");
    let traces = world.sandbox.home().join(".local/state/scm-cli/traces");
    for trace in std::fs::read_dir(traces).unwrap() {
        let trace = std::fs::read_to_string(trace.unwrap().path()).unwrap();
        assert!(!trace.contains("gull-street"), "{trace}");
    }
    world.done();
}
