//! `scm incidents`. A list has the form that the vendor documents, and one incident that of a real tenant.

use scm_cli_test_harness::{Expect, Reply};
use serde_json::{Value, json};

use crate::insights::world;
use crate::{World, data, done, failure};

const SEARCH: &str = "/incidents/v1/search";

/// Every request says in which region it asks, and for which tenant.
fn from(world: &World, region: &str, expect: Expect) -> Expect {
    expect
        .header("x-panw-region", region)
        .header("prisma-tenant", &world.tenant.tsg_id)
}

fn search(world: &World, region: &str, body: Value) -> Expect {
    from(world, region, Expect::post(SEARCH)).json(body)
}

/// What a search without a flag asks for.
fn page(size: u32, number: u32) -> Value {
    let last_changed = json!([{"property": "updated_time", "order": "desc"}]);
    json!({"pagination": {"page_size": size, "page_number": number, "order_by": last_changed}})
}

/// The incidents with these numbers, of `total`.
fn answer(numbers: std::ops::RangeInclusive<usize>, total: usize) -> Value {
    let incidents: Vec<Value> = numbers.map(incident).collect();
    json!({
        "header": {"dataCount": incidents.len(), "pagination": {"total_count": total}},
        "data": incidents,
    })
}

fn incident(number: usize) -> Value {
    json!({
        "incident_id": format!("incident-{number}"), "title": "Tunnel down", "severity": "Critical", "severity_id": 4,
        "status": "Raised", "priority": "Not Set", "product": "Prisma Access", "category": "Network",
        "raised_time": 1_765_468_859_684_u64, "updated_time": 1_765_468_859_999_u64, "acknowledged": false,
        "primary_impacted_objects": {"site_names": ["Harbour"]},
    })
}

/// A page without an incident, of a list that has this many.
fn empty(total: usize) -> Value {
    json!({"header": {"dataCount": 0, "pagination": {"total_count": total}}, "data": []})
}

/// The answer for one ID. The vendor documents the incident alone.
fn found(incident: &Value) -> Value {
    json!({"header": {"dataCount": 1, "status": {"subCode": 200}}, "data": [incident]})
}

fn numbers(list: &Value) -> usize {
    list.as_array().map_or(0, Vec::len)
}

#[test]
fn without_a_region_nothing_is_sent_and_the_error_names_the_setting() {
    let world = done(World::new(0));
    for words in ["incidents list", "incidents get incident-1"] {
        let stderr = failure(&world.run(words), 1);
        assert!(stderr.contains("--region <REGION>"), "{words}: {stderr}");
        let stderr = failure(&world.run(&format!("{words} --region typed/x")), 2);
        assert!(!stderr.contains("typed"), "{stderr}");
    }
    world.done();
}

#[test]
fn list_and_get_show_incidents_of_the_region_of_the_tenant_or_the_one_typed() {
    let world = world(7);
    world.expect(search(&world, "americas", page(100, 1)), answer(1..=2, 2));
    let list = world.run("incidents list --output json");
    assert_eq!(data(&list), json!([incident(1), incident(2)]));
    assert_eq!(list.stderr_text(), "");

    world.expect(search(&world, "europe", page(100, 1)), answer(1..=1, 1));
    let table = world.run("incidents ls --region europe --output table");
    for text in [
        "Tunnel down",
        "Critical",
        "Raised",
        "Prisma Access",
        "Network",
        "incident-1",
        "Updated time",
        "2025-12-11T16:00:59Z",
    ] {
        assert!(table.stdout_text().contains(text), "{text}: {table:?}");
    }

    world.expect(search(&world, "americas", page(100, 1)), empty(0));
    let list = world.run("incidents list --output json");
    assert_eq!(data(&list), json!([]));
    assert_eq!(
        list.stderr_text(),
        "the service sent no incidents for the region americas; a wrong region can look like this\n"
    );

    let details = |id: &str| Expect::get(format!("/incidents/v1/details/{id}"));
    let one = || from(&world, "europe", details("incident-1"));
    world.expect(one(), found(&incident(1)));
    let get = world.run("incidents get incident-1 --region europe --output json");
    assert_eq!(data(&get), incident(1));
    world.expect_status(
        from(&world, "americas", details("gone-1")),
        404,
        json!({"errorCode": "REST1", "message": "gull"}),
    );
    let stderr = failure(&world.run("incidents get gone-1"), 1);
    assert!(
        stderr.contains("there is no incident with that ID in the region americas"),
        "{stderr}"
    );
    assert!(!stderr.contains("gone-1"), "{stderr}");
    world.expect(
        from(&world, "americas", details("gone-1")),
        json!({"header": {"dataCount": 0, "status": {"subCode": 204}}, "data": []}),
    );
    let stderr = failure(&world.run("incidents get gone-1"), 1);
    assert!(
        stderr.contains("there is no incident with that ID"),
        "{stderr}"
    );
    // Another incident than the one that was asked for is not shown.
    world.expect(
        from(&world, "americas", details("gone-1")),
        found(&incident(1)),
    );
    let stderr = failure(&world.run("incidents get gone-1"), 1);
    assert!(
        stderr.contains("another item than the one asked for"),
        "{stderr}"
    );
    world.done();
}

/// The answer for one incident has the code in another field than a list.
#[test]
fn get_shows_the_code_as_the_vendor_documents_it() {
    let world = world(1);
    let details = json!({
        "incident_id": "incident-1", "title": "Tenant has 14 raised alerts",
        "description": "A dataplane ethernet interface is down.",
        "description_locale_key": "alert.sig_1.description",
        "raised_time": 1_765_468_859_684_u64, "updated_time": 1_765_468_859_684_u64,
        "resource_keys": json!({"tenant_id": "24072002"}).to_string(), "status": "Raised",
        "remediations": json!({"remediations": []}).to_string(),
        "detail": json!({"severity": "SEVERITY_S20"}).to_string(),
        "alerts": [{"alert_id": "alert-1", "severity": "Critical", "state": "Raised", "code": "AL_TENANT"}],
        "incident_type": "SOURCE_AGGREGATION_INCIDENT", "incident_code": "INC_TENANT",
        "incident_settings_id": "settings-1", "severity_id": 200, "severity": "Informational",
        "priority": "Not Set", "release_state": "Released", "product": "Prisma Access",
        "resource_context": json!({"site_name": "Harbour"}).to_string(),
        "category": "Network and Traffic", "sub_category": "Interface", "designation": "root",
        "acknowledged": false, "acknowledged_by": "",
        "primary_impacted_objects": {"site_names": ["Harbour"]}, "related_impacted_objects": {},
    });
    let one = Expect::get("/incidents/v1/details/incident-1");
    world.expect(from(&world, "americas", one), details);
    let get = world.run("incidents get incident-1 --output pretty");
    let shown = get.stdout_text().into_owned();
    let code = shown.lines().find(|line| line.starts_with("Code:"));
    assert!(
        code.is_some_and(|line| line.ends_with(" INC_TENANT")),
        "{get:?}"
    );
    world.done();
}

#[test]
fn each_filter_and_the_order_are_sent() {
    let world = world(2);
    let rule = |property: &str, values: Value| json!({"property": property, "operator": "in", "values": values});
    let mut body = page(3, 1);
    body["filter"] = json!({"rules": [
        rule("status", json!(["Raised", "Cleared"])),
        rule("severity", json!(["Critical"])),
        rule("product", json!(["Prisma Access", "NGFW"])),
    ]});
    body["pagination"]["order_by"] = json!([{"property": "raised_time", "order": "asc"}]);
    world.expect(search(&world, "americas", body), answer(1..=1, 1));
    let list = world.run_words(&[
        "incidents",
        "list",
        "--status",
        "Raised",
        "--status",
        "cleared",
        "--severity",
        "CRITICAL",
        "--product",
        "Prisma Access",
        "--product",
        "NGFW",
        "--sort-by",
        "raised_time",
        "--limit",
        "3",
        "--output",
        "json",
    ]);
    assert_eq!(numbers(&data(&list)), 1);

    let mut body = page(100, 1);
    body["pagination"]["order_by"] = json!([{"property": "severity_id", "order": "desc"}]);
    world.expect(search(&world, "americas", body), answer(1..=1, 1));
    let list = world.run("incidents list --sort-by severity_id --descending --output json");
    assert_eq!(numbers(&data(&list)), 1);

    for (wrong, says) in [
        ("--severity=", "`--severity` needs a value"),
        ("--sort-by=", "`--sort-by` needs a value"),
        ("--descending", "--sort-by"),
        ("--dry-run", "unexpected argument"),
    ] {
        let stderr = failure(&world.run(&format!("incidents list {wrong}")), 2);
        assert!(stderr.contains(says), "{stderr}");
    }
    world.done();
}

/// The number of all incidents comes with each page.
#[test]
fn every_page_is_read_and_a_part_is_never_the_whole() {
    let world = world(10);
    let ask = |size, number, reply: Value| {
        world.expect(search(&world, "americas", page(size, number)), reply);
    };
    let list = |flags: &str| world.run(&format!("incidents list {flags} --output json"));

    ask(1000, 1, answer(1..=1000, 1002));
    ask(1000, 2, answer(1001..=1002, 1002));
    let all = list("--all");
    assert_eq!(numbers(&data(&all)), 1002);
    assert_eq!(all.stderr_text(), "");

    ask(2, 1, answer(1..=2, 3));
    let two = list("--limit 2");
    assert_eq!(numbers(&data(&two)), 2);
    assert!(
        two.stderr_text()
            .contains("showing 2 items; there may be more")
    );

    // What is searched for can be on any page.
    ask(1000, 1, answer(1..=1000, 1001));
    ask(1000, 2, answer(1001..=1001, 1001));
    let found = list("--search incident-1001");
    assert_eq!(data(&found), json!([incident(1001)]));

    // Without the number, it goes on until a page is empty.
    let without_total = |mut page: Value| {
        page["header"]["pagination"] = Value::Null;
        page
    };
    ask(1000, 1, without_total(answer(1..=2, 2)));
    ask(1000, 2, without_total(empty(2)));
    assert_eq!(numbers(&data(&list("--all"))), 2);

    // The number says that this is the end, and the next page that it is not.
    let small = |mut page: Value, next: Value| {
        page["header"]["pagination"]["page_size"] = json!(2);
        page["header"]["pagination"]["next_page"] = next;
        page
    };
    ask(1000, 1, small(answer(1..=2, 2), json!(2)));
    ask(1000, 2, small(answer(3..=3, 3), Value::Null));
    assert_eq!(numbers(&data(&list("--all"))), 3);

    // Too few, too many, and fewer than the page itself should have.
    ask(1000, 1, answer(1..=2, 3));
    ask(1000, 2, empty(3));
    let mut short = answer(1..=2, 2);
    short["header"]["dataCount"] = json!(3);
    let mut nothing = answer(1..=1, 1);
    nothing.as_object_mut().unwrap().remove("data");
    let mut no_total = answer(1..=1, 1);
    no_total["header"]["pagination"]["total_count"] = json!("many");
    for (reply, says) in [
        (None, "before its own count"),
        (Some(answer(1..=3, 2)), "more items than it announced"),
        (Some(short), "counted more incidents on a page than it sent"),
        (Some(nothing), "`data`"),
        (Some(no_total), "`total_count`"),
    ] {
        if let Some(reply) = reply {
            ask(1000, 1, reply);
        }
        let stderr = failure(&list("--all"), 1);
        assert!(stderr.contains(says), "{says}: {stderr}");
    }
    world.done();
}

/// Without the size of a page, nobody knows how many incidents came before it.
#[test]
fn smaller_pages_that_do_not_say_their_size_are_read_to_the_end() {
    let world = world(3);
    let ask = |number, reply: Value| {
        world.expect(search(&world, "americas", page(1000, number)), reply);
    };
    let list = |flags: &str| world.run(&format!("incidents list {flags} --output json"));

    for flags in ["--all", "--search incident-250"] {
        ask(1, answer(1..=100, 250));
        ask(2, answer(101..=200, 250));
        ask(3, answer(201..=250, 250));
        ask(4, empty(250));
        let list = list(flags);
        let wanted = if flags == "--all" { 250 } else { 1 };
        assert_eq!(numbers(&data(&list)), wanted, "{flags}");
        assert_eq!(list.stderr_text(), "", "{flags}");
    }

    ask(1, answer(1..=100, 250));
    ask(2, answer(101..=200, 250));
    ask(3, empty(250));
    let stderr = failure(&list("--all"), 1);
    assert!(stderr.contains("(200 of 250)"), "{stderr}");
    world.done();
}

/// The SDK insists on five fields and their types. An incident that differs is shown as it came.
#[test]
fn an_incident_with_other_fields_than_the_sdk_knows_does_not_break_the_list() {
    let world = world(3);
    let odd = json!({"incident_id": "odd-1", "title": null, "severity": 5, "colour": "blue", "alerts": "none"});
    let mut page_with_odd = answer(1..=2, 2);
    page_with_odd["data"][1] = odd.clone();
    // The second request does without the types of the SDK.
    for _ in 0..2 {
        world.expect(
            search(&world, "americas", page(100, 1)),
            page_with_odd.clone(),
        );
    }
    let list = world.run("incidents list --output json");
    assert_eq!(data(&list), json!([incident(1), odd]));

    let details = || {
        from(
            &world,
            "americas",
            Expect::get("/incidents/v1/details/odd-1"),
        )
    };
    world.expect(details(), found(&odd));
    assert_eq!(data(&world.run("incidents get odd-1 --output json")), odd);

    let mut none = empty(0);
    none["data"] = Value::Null;
    for _ in 0..2 {
        world.expect(search(&world, "americas", page(100, 1)), none.clone());
    }
    assert_eq!(data(&world.run("incidents list --output json")), json!([]));
    world.done();
}

/// The service sends some objects as texts of JSON.
#[test]
fn what_looks_like_a_secret_is_hidden_also_inside_a_text_of_json() {
    let world = world(4);
    let mut one = incident(1);
    one["api_key"] = json!("gull-key-1");
    one["resource_context"] =
        json!(json!({"site": "Harbour", "password": "gull-key-2"}).to_string());
    one["alerts"] =
        json!([{"alert_id": "a", "resource_keys": json!({"token": "gull-key-3"}).to_string()}]);
    one["credentials"] = json!(json!({"user": "mate", "pin": "gull-key-4"}).to_string());
    let once = json!({"password": "gull-key-5"}).to_string();
    one["detail"] = json!(json!(once).to_string());
    let mut hidden = one.clone();
    hidden["api_key"] = json!("[redacted]");
    hidden["credentials"] = json!("[redacted]");
    let once = json!({"password": "[redacted]"}).to_string();
    hidden["detail"] = json!(json!(once).to_string());
    hidden["resource_context"] = json!({"site": "Harbour", "password": "[redacted]"});
    hidden["alerts"][0]["resource_keys"] = json!(json!({"token": "[redacted]"}).to_string());
    for format in ["json", "pretty"] {
        let mut listed = answer(1..=1, 1);
        listed["data"][0] = one.clone();
        world.expect(search(&world, "americas", page(100, 1)), listed);
        let details = Expect::get("/incidents/v1/details/incident-1");
        world.expect(from(&world, "americas", details), found(&one));
        let list = world.run(&format!("incidents list --output {format}"));
        let get = world.run(&format!("incidents get incident-1 --output {format}"));
        assert!(!list.stdout_text().contains("gull-key"), "{list:?}");
        assert!(!get.stdout_text().contains("gull-key"), "{get:?}");
        if format == "json" {
            assert_eq!(data(&list), json!([hidden]));
            assert_eq!(data(&get), hidden);
        } else {
            assert!(get.stdout_text().contains("Resource context:"), "{get:?}");
        }
    }
    world.done();
}

/// A search changes nothing, so an error never says that it may have, and it is not sent again.
#[test]
fn a_search_that_failed_is_not_repeated_and_changed_nothing() {
    let world = world(3);
    let fails = |status, reply| {
        let expect = search(&world, "americas", page(100, 1));
        world.expect_status(expect, status, reply);
    };
    let check = || {
        let stderr = failure(&world.run("incidents list"), 1);
        assert!(!stderr.contains("already have acted"), "{stderr}");
        assert!(!stderr.contains("gull"), "{stderr}");
        stderr
    };
    fails(503, json!({"message": "gull"}));
    assert!(check().contains("HTTP 503"));
    // An answer that the types of the SDK do not fit is asked for once more without them.
    fails(200, json!({"data": "gull"}));
    fails(200, json!({"data": "gull"}));
    assert!(check().contains("`data`"));
    fails(200, json!({"data": [7]}));
    fails(503, json!({"message": "gull"}));
    check();
    world.done();
}

#[test]
fn help_says_how_far_back_the_service_looks_and_the_trace_has_no_filter() {
    let world = world(1);
    for words in ["", "list"] {
        let help = world.run(&format!("incidents {words} --help"));
        let help = help.stdout_text().into_owned();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(help.contains("about 180 days"), "{words}: {help}");
        assert!(help.contains("Any other word is sent"), "{words}: {help}");
        assert!(
            help.contains("`scm sase insights alerts`"),
            "{words}: {help}"
        );
    }
    world.fixture.expect(
        Expect::post(SEARCH)
            .any_body()
            .bearer(&world.tenant.access_token),
        Reply::json(200, answer(1..=1, 1)),
    );
    let run = world.run("incidents list --product gull-street --debug");
    assert_eq!(run.code(), Some(0), "{run:?}");
    let traces = world.sandbox.home().join(".local/state/scm-cli/traces");
    for trace in std::fs::read_dir(traces).unwrap() {
        let trace = std::fs::read_to_string(trace.unwrap().path()).unwrap();
        assert!(!trace.contains("gull-street"), "{trace}");
    }
    world.done();
}

/// `--search` looks at what the table shows, and that is not the milliseconds.
#[test]
fn times_are_found_as_they_are_shown() {
    let world = world(5);
    for (text, count) in [("2025-12-11t16", 1), ("1765468859", 0)] {
        world.expect(search(&world, "americas", page(1000, 1)), answer(1..=1, 1));
        let list = world.run(&format!("incidents list --search {text} --output json"));
        assert_eq!(numbers(&data(&list)), count, "{text}: {list:?}");
    }
    // No time, one that is too large, and one that is a text.
    for (time, shown) in [
        (json!(0), "-"),
        (json!(u64::MAX), "18446744073709551615"),
        (json!("soon"), "soon"),
    ] {
        let mut one = incident(1);
        one["updated_time"] = time;
        let details = Expect::get("/incidents/v1/details/incident-1");
        world.expect(from(&world, "americas", details), found(&one));
        let get = world.run("incidents get incident-1");
        let text = get.stdout_text().into_owned();
        let line = text.lines().find(|line| line.starts_with("Updated time:"));
        assert!(
            line.is_some_and(|line| line.trim_end().ends_with(&format!(" {shown}"))),
            "{shown}: {text}"
        );
    }
    world.done();
}

#[test]
fn an_answer_with_more_than_one_incident_or_none_at_all_is_an_error() {
    let world = world(2);
    for data in [json!([incident(1), incident(2)]), Value::Null] {
        let details = Expect::get("/incidents/v1/details/incident-1");
        let answer = json!({"header": {}, "data": data});
        world.expect(from(&world, "americas", details), answer);
        failure(&world.run("incidents get incident-1"), 1);
    }
    world.done();
}
