//! `sase adem`, which `firewalls` does not have. A real tenant had no data in any report, so the answers here have the
//! form that the vendor documents.

use std::sync::mpsc;

use scm_cli_test_harness::{Expect, Reply};
use serde_json::{Value, json};
use time::OffsetDateTime;

use crate::{World, data, done, failure};

/// The window that most tests ask about, and what is sent for it.
const WINDOW: &str = "--start 2026-03-01T00:00:00Z --end 2026-03-02T00:00:00Z";
const START: &str = "1772323200";
const END: &str = "1772409600";

/// A tenant below the registered one.
const BELOW: &str = "1000000002";

fn world(sign_ins: usize) -> World {
    let world = done(World::new(sign_ins));
    let (tenant, fixture) = (&world.tenant, &world.fixture);
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
         [endpoints]\ntoken = \"{}\"\nsase = \"{}\"\n",
        tenant.tsg_id,
        tenant.client_id,
        tenant.client_secret,
        fixture.token_url(),
        fixture.url(),
    );
    done(world.sandbox.write_config("tenants/lab.toml", file));
    world
}

/// Every request says which tenant it is about.
fn asks(world: &World, path: &str) -> Expect {
    Expect::get(format!("/adem/telemetry/v2/{path}")).header("prisma-tenant", &world.tenant.tsg_id)
}

fn in_window(expect: Expect) -> Expect {
    expect.query("start", START).query("end", END)
}

/// The report on the scores of agents, for each type of answer.
fn scores(world: &World, response: &str) -> Expect {
    in_window(asks(world, "measure/agent/score"))
        .query("endpoint-type", "muAgent")
        .query("response-type", response)
}

fn get_scores(response: &str) -> String {
    format!("sase adem agent-score get --endpoint-type muAgent --response-type {response} {WINDOW}")
}

/// Each report, its path, all flags that it has beside those of every report, and what these send.
const REPORTS: [(&str, &str, &str, &str); 13] = [
    (
        "agent-properties",
        "agent/properties",
        "--endpoint-type rnAgent --response-type timeseries --include A.disks --include A.wlans",
        "endpoint-type=rnAgent response-type=timeseries include=A.disks,A.wlans",
    ),
    (
        "agent-metric",
        "measure/agent/metric",
        "--endpoint-type muAgent --response-type grouped-summary --group-by Entity.user",
        "endpoint-type=muAgent response-type=grouped-summary group=Entity.user",
    ),
    (
        "agent-score",
        "measure/agent/score",
        "--endpoint-type muAgent --response-type distribution --include E.user --group-by Entity.user --result-filter \
         S.lan==poor,fair --page 2 --page-limit 10 --sort-by lan --descending --distribution-by Entity.endpoint",
        "endpoint-type=muAgent response-type=distribution include=E.user group=Entity.user \
         result-filter=S.lan==poor,fair pagination=page==2;limit==10;sortBy==lan;sortOrder==desc \
         distribution-by=Entity.endpoint",
    ),
    (
        "application-metric",
        "measure/application/metric",
        "--endpoint-type muProbe --response-type grouped-timeseries --group-by Entity.user --group-by Entity.endpoint \
         --page-limit 5",
        "endpoint-type=muProbe response-type=grouped-timeseries group=Entity.user,Entity.endpoint \
         pagination=page==0;limit==5",
    ),
    (
        "application-score",
        "measure/application/score",
        "--endpoint-type rnProbe --response-type grouped-distribution --include E.user --group-by Entity.user \
         --result-filter S.lan==poor --sort-by lan",
        "endpoint-type=rnProbe response-type=grouped-distribution include=E.user group=Entity.user \
         result-filter=S.lan==poor pagination=sortBy==lan;sortOrder==asc",
    ),
    (
        "internet-metric",
        "measure/internet/metric",
        "--endpoint-type rnProbe --response-type summary --group-by Entity.user --page-limit 5",
        "endpoint-type=rnProbe response-type=summary group=Entity.user pagination=page==0;limit==5",
    ),
    (
        "nav-traffic",
        "measure/nav/traffic",
        "--response-type grouped-summary --group-by Entity.user",
        "response-type=grouped-summary group=Entity.user",
    ),
    (
        "route-hops",
        "measure/route/hops",
        "--endpoint-type muProbe",
        "endpoint-type=muProbe",
    ),
    (
        "rum-metric",
        "measure/rum/metric",
        "--response-type grouped-distribution --include E.user --group-by Entity.user --result-filter S.lan==poor \
         --page-limit 5",
        "response-type=grouped-distribution include=E.user group=Entity.user result-filter=S.lan==poor \
         pagination=page==0;limit==5",
    ),
    (
        "rum-score",
        "measure/rum/score",
        "--response-type distribution --include E.user --group-by Entity.user --result-filter S.lan==poor \
         --page-limit 5 --distribution-by Entity.user --distribution-score endpointScore",
        "response-type=distribution include=E.user group=Entity.user result-filter=S.lan==poor \
         pagination=page==0;limit==5 distribution-by=Entity.user distribution-score=endpointScore",
    ),
    (
        "zoom-participant",
        "measure/zoom/participant",
        "--truncate-timerange false",
        "truncate-timerange=false",
    ),
    (
        "zoom-participant-score",
        "measure/zoom/participant-score",
        "--response-type grouped-timeseries --include E.user --group-by Entity.user",
        "response-type=grouped-timeseries include=E.user group=Entity.user",
    ),
    (
        "zoom-qos",
        "measure/zoom/qos",
        "--response-type grouped-distribution --include E.user --group-by Entity.user --result-filter S.lan==poor \
         --page-limit 5",
        "response-type=grouped-distribution include=E.user group=Entity.user result-filter=S.lan==poor \
         pagination=page==0;limit==5",
    ),
];

#[test]
fn each_report_sends_what_its_flags_say() {
    let world = world(REPORTS.len());
    // A field that nobody documents is still there in JSON.
    let answer = json!({"id": "a", "average": {"lan": 71}, "novel": [1]});
    for (name, path, flags, sent) in REPORTS {
        let mut expect = in_window(asks(&world, path)).query("filter", "application==zoom");
        for pair in sent.split_whitespace() {
            let (name, value) = pair.split_once('=').unwrap();
            expect = expect.query(name, value);
        }
        world.expect(expect, answer.clone());
        let run = world.run(&format!(
            "sase adem {name} get {flags} --filter application==zoom {WINDOW} --output json"
        ));
        assert_eq!(data(&run), answer, "{name}");
    }
    let has_other_tenant = |names: &[String]| names.iter().any(|name| name == "prisma-subtenant");
    let requests = world.fixture.requests();
    assert!(!requests.iter().any(|r| has_other_tenant(r.header_names())));
    world.done();
}

/// What the vendor requires is required, and a report has only the flags and values that the vendor documents for it.
#[test]
fn a_request_that_the_vendor_says_is_wrong_is_never_sent() {
    let world = world(0);
    let agent = "--endpoint-type muAgent";
    for (words, says) in [
        (
            format!("agent-properties get {agent} --response-type summary"),
            "--filter <FILTER>",
        ),
        (format!("agent-score get {agent}"), "--response-type <TYPE>"),
        (
            "agent-score get --response-type summary".into(),
            "--endpoint-type <TYPE>",
        ),
        (
            "agent-score get --endpoint-type muProbe --response-type summary".into(),
            "accepted values: muAgent, rnAgent",
        ),
        (
            format!("agent-score get {agent} --response-type grouped-distribution"),
            "accepted values: ",
        ),
        (
            format!("route-hops get {agent} --response-type summary"),
            "unexpected argument",
        ),
        (
            format!("nav-traffic get {agent} --response-type summary"),
            "unexpected argument",
        ),
        (
            "nav-traffic get --response-type summary --page 1".into(),
            "unexpected argument",
        ),
        (
            "rum-score get --response-type summary --page 1".into(),
            "--page-limit <N>",
        ),
        (
            "rum-score get --response-type summary --page-limit 0".into(),
            "--page-limit <N>",
        ),
        (
            "rum-score get --response-type summary --descending".into(),
            "--sort-by <FIELD>",
        ),
        (
            "rum-score get --response-type summary --sort-by gull;limit==1".into(),
            "`--sort-by` must be the name of one field",
        ),
        // The service would leave it out of what it counts without a word.
        (
            "rum-score get --response-type summary --distribution-by gull".into(),
            "`--distribution-by` needs `--response-type distribution` or `grouped-distribution`",
        ),
        (
            "rum-score get --response-type timeseries --distribution-score gull".into(),
            "`--distribution-score` needs `--response-type distribution` or `grouped-distribution`",
        ),
        (
            format!("agent-score get {agent} --response-type summary --distribution-by gull"),
            "`--distribution-by` needs `--response-type distribution`",
        ),
        (
            "zoom-participant get --filter=".into(),
            "`--filter` must not be empty",
        ),
        (
            "nav-traffic get --response-type summary --group-by Entity.user --group-by=".into(),
            "`--group-by` must not be empty",
        ),
        (
            "zoom-participant get --sub-tenant gull".into(),
            "`--sub-tenant` must be 1 to 32 digits",
        ),
    ] {
        let stderr = failure(&world.run(&format!("sase adem {words}")), 2);
        assert!(stderr.contains(says), "{words}: {stderr}");
        assert!(!stderr.contains("gull"), "{stderr}");
    }
    let blank = [
        "sase",
        "adem",
        "zoom-participant",
        "get",
        "--filter",
        " gull",
    ];
    let stderr = failure(&world.run_words(&blank), 2);
    assert!(stderr.contains("`--filter` must not be empty"), "{stderr}");
    assert!(!stderr.contains("gull"), "{stderr}");
    world.done();
}

/// Whole seconds inside the window that was typed. Both are always sent, because nobody knows what the service takes
/// for one that is missing.
#[test]
fn the_window_is_sent_in_whole_seconds() {
    let world = world(4);
    for (flags, start, end) in [
        (
            "--start 2026-03-01T02:00:00.5+02:00 --end 2026-03-01T00:00:09.9Z",
            1_772_323_201,
            1_772_323_209,
        ),
        // `--days` counts back from the end.
        ("--end 2026-03-02T00:00:00Z", 1_772_323_200, 1_772_409_600),
        (
            "--days 7 --end 2026-03-08T00:00:00Z",
            1_772_323_200,
            1_772_928_000,
        ),
        (
            "--days 4000000000 --end 2026-03-08T00:00:00Z",
            0,
            1_772_928_000,
        ),
    ] {
        let expect = asks(&world, "measure/zoom/participant")
            .query("start", start.to_string())
            .query("end", end.to_string());
        world.expect(expect, json!([]));
        let run = world.run(&format!(
            "sase adem zoom-participant get {flags} --output json"
        ));
        assert_eq!(data(&run), json!([]), "{flags}");
    }
    for (flags, says) in [
        ("--days 7 --start 2026-03-01T00:00:00Z", "--days"),
        (
            "--start 2026-03-02T00:00:00Z --end 2026-03-01T00:00:00Z",
            "the window must start before it ends",
        ),
        // Without `--end` it ends now.
        (
            "--start 2037-01-01T00:00:00Z",
            "the window must start before it ends",
        ),
        (
            "--end 2039-01-01T00:00:00Z",
            "the service takes no time after 2038-01-19",
        ),
    ] {
        let stderr = failure(
            &world.run(&format!("sase adem zoom-participant get {flags}")),
            2,
        );
        assert!(stderr.contains(says), "{flags}: {stderr}");
    }
    world.done();
}

#[test]
fn without_a_window_it_is_the_last_day() {
    let world = world(1);
    let (starts, ends) = (mpsc::channel(), mpsc::channel());
    let expect = asks(&world, "measure/zoom/participant")
        .query_where("start", move |time| starts.0.send(time.to_owned()).is_ok())
        .query_where("end", move |time| ends.0.send(time.to_owned()).is_ok());
    world.expect(expect, json!([]));
    let before = OffsetDateTime::now_utc().unix_timestamp();
    data(&world.run("sase adem zoom-participant get --output json"));
    let after = OffsetDateTime::now_utc().unix_timestamp();
    let start: i64 = starts.1.try_recv().unwrap().parse().unwrap();
    let end: i64 = ends.1.try_recv().unwrap().parse().unwrap();
    assert!((before..=after).contains(&end), "{end}");
    assert_eq!(end - start, 86_400);
    world.done();
}

/// Messages, errors and the trace say whose report it is.
#[test]
fn a_tenant_below_is_named_wherever_the_report_is() {
    let world = world(4);
    let tsg_id = world.tenant.tsg_id.clone();
    let below = format!("the tenant {BELOW}, asked as one below {tsg_id} (registered as `lab`)");
    let own = format!("the tenant {tsg_id} (registered as `lab`)");
    let words = get_scores("summary");
    let trace = |world: &World| {
        let traces = world.sandbox.home().join(".local/state/scm-cli/traces");
        let mut events = Vec::new();
        for file in std::fs::read_dir(&traces).unwrap() {
            let path = file.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(!text.contains("gull"), "{text}");
            let lines = text.lines().map(serde_json::from_str::<Value>);
            events.extend(lines.map(Result::unwrap));
            std::fs::remove_file(path).unwrap();
        }
        events.retain(|event| event["event"] == "tenant");
        assert_eq!(events.len(), 1);
        events.remove(0)
    };
    let summary = json!({"id": "gull", "average": {"lan": 71}});

    let ask = || scores(&world, "summary").header("prisma-subtenant", BELOW);
    world.expect(ask(), summary.clone());
    let run = world.run(&format!(
        "{words} --sub-tenant {BELOW} --output json --debug"
    ));
    assert_eq!(data(&run), summary);
    assert!(
        run.stderr_text()
            .contains(&format!("this report is about {below}")),
        "{run:?}"
    );
    let event = trace(&world);
    assert_eq!(event["tsg_id"], json!(tsg_id));
    assert_eq!(event["sub_tenant"], json!(BELOW));

    world.expect_status(ask(), 400, json!({"message": "gull"}));
    let run = world.run(&format!("{words} --sub-tenant {BELOW} --quiet"));
    let stderr = failure(&run, 1);
    assert!(
        stderr.contains(&format!("(HTTP 400); this was about {below}")),
        "{stderr}"
    );
    assert!(!stderr.contains("gull"), "{stderr}");

    // Without the flag it is the registered tenant. What was typed is in no trace.
    let ask = scores(&world, "summary").query("filter", "user==gull");
    world.expect(ask, summary);
    let run = world.run(&format!(
        "{words} --output json --debug --filter user==gull"
    ));
    assert_eq!(run.code(), Some(0), "{run:?}");
    assert!(!run.stderr_text().contains("this report is about"));
    let event = trace(&world);
    assert_eq!(
        (&event["tsg_id"], &event["sub_tenant"]),
        (&json!(tsg_id), &Value::Null)
    );

    world.expect(scores(&world, "summary"), json!({"id": "gull"}));
    let run = world.run(&words);
    assert!(
        run.stderr_text().contains(&format!(
            "the service sent no data in this window for {own}"
        )),
        "{run:?}"
    );
    world.done();
}

#[test]
fn a_table_has_a_row_for_each_point_group_and_hop() {
    let world = world(11);
    let header = json!({
        "startTime": 1, "endTime": 2, "endpointType": "muAgent", "tenantServiceGroup": "1", "rowCount": 2,
    });
    let with = |more: Value| {
        let mut all = header.clone();
        let fields = more.as_object().unwrap().clone();
        all.as_object_mut().unwrap().extend(fields);
        all
    };
    for (response, more, table) in [
        (
            "summary",
            json!({"id": "a", "average": {"wlan": 3, "lan": 71}, "entityCounts": {"user": 2}}),
            "id  entityCounts  lan  wlan\na   {\"user\":2}    71   3\n",
        ),
        (
            "timeseries",
            json!({"id": "a", "samplePeriod": 300, "series": [{"sample": 1, "lan": 71}, {"sample": 2, "lan": 72}]}),
            "id  sample  lan\na   1       71\na   2       72\n",
        ),
        (
            "distribution",
            json!({"id": "a", "classifier": "poor:[0 - 30]", "distribution": {"poor": 1, "good": 5}}),
            "id  good  poor\na   5     1\n",
        ),
        (
            "grouped-summary",
            json!({"collection": [{"id": "a", "average": {"lan": 71}}, {"id": "b", "average": {"wlan": 9}}]}),
            "id  lan  wlan\na   71   -\nb   -    9\n",
        ),
        (
            "grouped-timeseries",
            json!({"collection": [{"id": "a", "series": [{"sample": 1, "lan": 7}]}, {"id": "b", "series": []}]}),
            "id  sample  lan\na   1       7\n",
        ),
        // What was asked for with `--include` is data too.
        (
            "summary",
            json!({"id": "a", "average": {}, "entityCounts": {"user": 9}}),
            "id  entityCounts\na   {\"user\":9}\n",
        ),
        // Nothing but what every answer has.
        (
            "summary",
            json!({"id": "a", "average": {}, "entityCounts": {}}),
            "",
        ),
        ("grouped-summary", json!({"collection": []}), ""),
        ("summary", json!({"id": "a", "average": null}), ""),
    ] {
        world.expect(scores(&world, response), with(more));
        let run = world.run(&format!("{} --output table", get_scores(response)));
        assert_eq!(run.code(), Some(0), "{run:?}");
        assert_eq!(run.stdout_text(), table, "{response}");
    }

    let hops = json!({
        "vpnUnderlayPaths": [
            {"id": {}, "endpoint": "laptop-1", "target": "gw", "targetAddress": "192.0.2.7", "tunnelIpv4": "192.0.2.8",
             "hops": [{"hop": 1, "address": "192.0.2.1"}]},
            {"id": {}, "endpoint": "laptop-2", "target": "gw", "hops": [{"hop": 1, "address": "192.0.2.2"}]},
        ],
        "vpnOverlayPaths": [{"id": {}, "target": "app", "hops": [{"hop": 1, "address": "192.0.2.9"}]}, {"target": "x"}],
    });
    let expect = in_window(asks(&world, "measure/route/hops")).query("endpoint-type", "muAgent");
    world.expect(expect, with(hops));
    let run = world.run(&format!(
        "sase adem route-hops get --endpoint-type muAgent {WINDOW} --output table"
    ));
    assert_eq!(
        run.stdout_text(),
        "path      endpoint  target  targetAddress  tunnelIpv4  hop  address\n\
         underlay  laptop-1  gw      192.0.2.7      192.0.2.8   1    192.0.2.1\n\
         underlay  laptop-2  gw      -              -           1    192.0.2.2\n\
         overlay   -         app     -              -           1    192.0.2.9\n\
         overlay   -         x       -              -           -    -\n"
    );

    // The vendor documents one participant and calls it a list.
    let one = json!({"meetingUuid": "m-1", "startTime": "2026-03-01"});
    world.expect(
        in_window(asks(&world, "measure/zoom/participant")),
        json!([one]),
    );
    let run = world.run(&format!(
        "sase adem zoom-participant get {WINDOW} --output table"
    ));
    assert_eq!(
        run.stdout_text(),
        "meetingUuid  startTime\nm-1          2026-03-01\n"
    );
    world.done();
}

/// Nobody knows whether an answer says that there is more.
#[test]
fn a_report_that_may_be_cut_says_so() {
    let world = world(7);
    let two = json!([{"id": "a", "average": {"lan": 1}}, {"id": "b", "average": {"lan": 2}}]);
    for (flags, pagination, more, says) in [
        ("", None, json!({}), false),
        ("", None, json!({"rowCount": 2}), false),
        ("", None, json!({"rowCount": 3}), true),
        // The service chose a page by itself.
        (
            "",
            None,
            json!({"pagination": {"page": 0, "limit": 2}}),
            true,
        ),
        (
            "",
            None,
            json!({"pagination": {"page": 0, "limit": 9}}),
            false,
        ),
        ("--page-limit 9", Some("page==0;limit==9"), json!({}), true),
        // An order is not a page.
        (
            "--sort-by lan",
            Some("sortBy==lan;sortOrder==asc"),
            json!({"rowCount": 2}),
            false,
        ),
    ] {
        let mut expect = scores(&world, "grouped-summary");
        if let Some(pagination) = pagination {
            expect = expect.query("pagination", pagination);
        }
        let mut answer = more.clone();
        answer["collection"] = two.clone();
        world.expect(expect, answer);
        let run = world.run(&format!("{} {flags}", get_scores("grouped-summary")));
        assert_eq!(run.code(), Some(0), "{run:?}");
        assert_eq!(
            run.stderr_text().contains("there may be more"),
            says,
            "{flags} {more}: {run:?}"
        );
    }
    world.done();
}

/// An empty page does not mean that the whole window has no data.
#[test]
fn an_answer_without_rows_says_whether_there_may_be_more() {
    let world = world(6);
    let no_points = json!([{"id": "a", "series": []}, {"id": "b", "series": []}]);
    for (flags, answer, says_more) in [
        ("--page 9 --page-limit 5", json!({"collection": []}), true),
        ("", json!({"rowCount": 3, "collection": []}), true),
        ("", json!({"rowCount": 900, "collection": no_points}), true),
        ("", json!({"rowCount": 2, "collection": no_points}), false),
        ("", json!({"rowCount": 0, "collection": []}), false),
        (
            "",
            json!({"pagination": {"page": 0, "limit": 0}, "collection": []}),
            false,
        ),
    ] {
        let mut expect = scores(&world, "grouped-timeseries");
        if !flags.is_empty() {
            expect = expect.query("pagination", "page==9;limit==5");
        }
        world.expect(expect, answer.clone());
        let run = world.run(&format!("{} {flags}", get_scores("grouped-timeseries")));
        assert_eq!(run.code(), Some(0), "{run:?}");
        assert_eq!(run.stdout_text(), "", "{answer}");
        let stderr = run.stderr_text();
        let more = "the service sent no rows, but there may be more";
        assert_eq!(stderr.contains(more), says_more, "{answer}: {stderr}");
        let none = "no data in this window";
        assert_eq!(stderr.contains(none), !says_more, "{answer}: {stderr}");
    }
    world.done();
}

/// The vendor's document has these counts beside the points or the groups, and not all of them with their time.
#[test]
fn counts_that_have_no_row_are_named_in_a_message() {
    let world = world(8);
    let points = json!([{"sample": 1, "lan": 71}]);
    let counts = json!([{"sample": 1, "user": 5}]);
    let series = json!({"id": "a", "series": points, "seriesEntityCount": counts});
    let without_points = json!({"id": "a", "series": [], "seriesEntityCount": counts});
    let group = json!({"id": "a", "distribution": {"poor": 1}});
    for (response, answer, format, says) in [
        ("timeseries", series.clone(), "table", true),
        ("timeseries", series.clone(), "json", false),
        ("timeseries", without_points.clone(), "table", true),
        ("timeseries", without_points, "json", false),
        (
            "timeseries",
            json!({"id": "a", "series": points, "seriesEntityCount": []}),
            "table",
            false,
        ),
        (
            "grouped-timeseries",
            json!({"collection": [series]}),
            "pretty",
            true,
        ),
        (
            "distribution",
            json!({"classifier": "poor:[0 - 30]", "entityCounts": {"user": 9}, "collection": [group]}),
            "table",
            true,
        ),
        // Here they are in the row.
        (
            "distribution",
            json!({"collection": [{"id": "a", "distribution": {"poor": 1}, "entityCounts": {"user": 9}}]}),
            "table",
            false,
        ),
    ] {
        let expect = scores(&world, response).query("include", "EntityCounts.user");
        world.expect(expect, answer.clone());
        let run = world.run(&format!(
            "{} --include EntityCounts.user --output {format}",
            get_scores(response)
        ));
        assert_eq!(run.code(), Some(0), "{run:?}");
        let stderr = run.stderr_text();
        let message = "`--output json` has all of it";
        assert_eq!(
            stderr.contains(message),
            says,
            "{format} {answer}: {stderr}"
        );
        assert!(!stderr.contains("no data"), "{answer}: {stderr}");
    }
    world.done();
}

#[test]
fn what_looks_like_a_secret_is_hidden_also_in_a_text_of_json() {
    let world = world(2);
    let inner = |key: &str| json!({"site": "Harbour", "api_key": key}).to_string();
    let answer = |key: &str, text: String| json!({"id": "a", "average": {"access_token": key, "note": text}});
    for format in ["json", "table"] {
        world.expect(
            scores(&world, "summary"),
            answer("gull-key-1", inner("gull-key-2")),
        );
        let run = world.run(&format!("{} --output {format}", get_scores("summary")));
        assert_eq!(run.code(), Some(0), "{run:?}");
        assert!(!run.stdout_text().contains("gull-key"), "{run:?}");
        assert!(run.stdout_text().contains("Harbour"), "{run:?}");
        if format == "json" {
            assert_eq!(data(&run), answer("[redacted]", inner("[redacted]")));
        }
    }
    world.done();
}

/// A report changes nothing, so an error never says that it may have, and nothing of an answer is in it.
#[test]
fn an_error_has_nothing_of_the_answer() {
    let world = world(REPORTS.len() + 5);
    let is_calm = |stderr: &str| {
        assert!(!stderr.contains("already have acted"), "{stderr}");
        assert!(!stderr.contains("gull"), "{stderr}");
    };
    // It breaks off, so nobody knows what the service did with the request.
    let broken = || Reply::json(200, json!({})).body("{\"email\": \"gull@example.com\", ");
    for (name, path, flags, sent) in REPORTS {
        let mut expect = in_window(asks(&world, path)).query("filter", "x==1");
        for pair in sent.split_whitespace() {
            let (name, value) = pair.split_once('=').unwrap();
            expect = expect.query(name, value);
        }
        let expect = expect.bearer(&world.tenant.access_token);
        world.fixture.expect(expect, broken());
        let run = world.run(&format!(
            "sase adem {name} get {flags} --filter x==1 {WINDOW}"
        ));
        is_calm(&failure(&run, 1));
    }

    // A tenant without the license.
    world.expect_status(scores(&world, "summary"), 424, json!({"message": "gull"}));
    let stderr = failure(&world.run(&get_scores("summary")), 1);
    is_calm(&stderr);
    assert!(
        stderr.contains("the tenant may have no license for ADEM"),
        "{stderr}"
    );
    // After the first 401 it signs in again.
    for _ in 0..2 {
        world.expect_status(scores(&world, "summary"), 401, json!({"message": "gull"}));
    }
    let stderr = failure(&world.run(&get_scores("summary")), 1);
    is_calm(&stderr);
    assert!(
        stderr.contains("(HTTP 401); the tenant may have no license for ADEM"),
        "{stderr}"
    );
    world.expect_status(scores(&world, "summary"), 404, json!({"message": "gull"}));
    let stderr = failure(&world.run(&get_scores("summary")), 1);
    is_calm(&stderr);
    assert!(!stderr.contains("license"), "{stderr}");

    // No report at all.
    world.expect(scores(&world, "summary"), json!("gull"));
    let stderr = failure(&world.run(&get_scores("summary")), 1);
    is_calm(&stderr);
    assert!(stderr.contains("does not understand"), "{stderr}");
    world.done();
}

#[test]
fn help_says_what_was_tried_and_what_names_people() {
    let world = world(0);
    let help = |words: &str| {
        let help = world
            .run(&format!("sase adem {words} --help"))
            .stdout_text()
            .into_owned();
        help.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    for (name, ..) in REPORTS {
        let help = help(&format!("{name} get"));
        for says in [
            "every report but `route-hops` gave an answer",
            "A text in a filter needs double quotes",
            "A tenant below the registered one",
            "can name people",
        ] {
            assert!(help.contains(says), "{name}: {says}: {help}");
        }
    }
    assert!(help("agent-properties get").contains("its public address"));
    assert!(help("agent-properties get").contains("AgentProperties.disks"));
    assert!(help("zoom-participant get").contains("email addresses"));
    world.done();
}
