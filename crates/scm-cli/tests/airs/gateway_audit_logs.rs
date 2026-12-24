//! `scm airs gateway audit-logs list`.

use std::time::Duration;

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use crate::{World, data, done, failure, traced};

const START: &str = "2026-04-01T01:30:00+01:30";
const END: &str = "2026-04-02T18:00:00Z";

const WHO: &str = "otter@harbour.example";
const FROM: &str = "192.0.2.77";
const CONFIG: &str = "00000000-0000-4000-8000-0000000000c4";

/// Each has a word of its own, so that a test sees which one got out.
const BODY: &str = r#"{"key":"kelp-body-4417","name":"kelp-name"}"#;
const HEADERS: &str = r#"{"authorization":"Bearer kelp-header-9921"}"#;
const QUERY: &str = r#"{"signature":"kelp-query-3308"}"#;

const PARTS: [&str; 3] = ["request_body", "request_headers", "query_params"];

fn entry(number: usize) -> Value {
    json!({
        "timestamp": format!("2026-04-01T10:00:{:02}.000Z", number % 60), "method": "PUT",
        "uri": format!("/v2/configs/{CONFIG}"), "request_id": format!("ebb-{number}"),
        "request_body": BODY, "request_headers": HEADERS, "query_params": QUERY,
        "user_id": WHO, "user_type": "user", "organisation_id": "1234567890", "workspace_id": "ws-pier",
        "response_status_code": 207, "resource_type": "config", "action": "update",
        "client_ip": FROM, "country": "NZ",
    })
}

/// What `scm` shows of it.
fn hidden(number: usize) -> Value {
    let mut entry = entry(number);
    for part in PARTS {
        entry[part] = "[redacted]".into();
    }
    entry
}

fn entries(count: usize) -> Vec<Value> {
    (0..count).map(entry).collect()
}

fn answer(entries: Vec<Value>) -> Value {
    json!({"total": entries.len(), "records": entries, "object": "analytics-graph"})
}

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn request(world: &World, start: &str, end: &str) -> Expect {
    page(world, start, end, 0, 100)
}

fn page(world: &World, start: &str, end: &str, number: usize, size: usize) -> Expect {
    Expect::get("/ai_gw/admin/v2/audit-logs")
        .header("x-tsg-id", &*world.tenant.tsg_id)
        .query("start_time", start)
        .query("end_time", end)
        .query("current_page", number.to_string())
        .query("page_size", size.to_string())
        .bearer(&world.tenant.access_token)
}

fn run(world: &World, more: &[&str]) -> Run {
    let args = [&["airs", "gateway", "audit-logs", "list"], more].concat();
    done(world.runner(&args).timeout(Duration::from_secs(120)).run())
}

/// One answer for each page, all of `size` entries at most.
fn shown_by_page(answers: &[Value], size: usize, more: &[&str]) -> Run {
    let world = world(1);
    for (number, answer) in answers.iter().enumerate() {
        let (start, end) = ("2026-04-01T00:00:00.000Z", "2026-04-02T18:00:00.000Z");
        let request = page(&world, start, end, number, size);
        world
            .fixture
            .expect(request, Reply::json(200, answer.clone()));
    }
    let run = run(&world, &[&["--start", START, "--end", END], more].concat());
    world.done();
    run
}

fn pages(count: usize) -> Vec<Value> {
    let entries = entries(count);
    let pages = entries.chunks(100);
    let pages = pages.map(|page| json!({"total": count, "records": page}));
    pages.collect()
}

#[track_caller]
fn answered(status: u16, answer: &Value, more: &[&str]) -> (Run, World) {
    let world = world(1);
    let request = request(
        &world,
        "2026-04-01T00:00:00.000Z",
        "2026-04-02T18:00:00.000Z",
    );
    // The header says that it is no use to sign in again.
    let reply = Reply::json(status, answer.clone()).header("x-opa-decision", "false");
    world.fixture.expect(request, reply);
    let run = run(&world, &[&["--start", START, "--end", END], more].concat());
    (run, world)
}

#[track_caller]
fn shown(answer: &Value, more: &[&str]) -> Run {
    let (run, world) = answered(200, answer, more);
    world.done();
    run
}

#[track_caller]
fn refused(answer: &Value, more: &[&str]) -> String {
    failure(&shown(answer, more), 1)
}

#[test]
fn a_whole_list_is_shown_without_what_was_sent() {
    let run = shown(&answer(entries(2)), &["--output", "json"]);
    assert_eq!(data(&run), json!([hidden(0), hidden(1)]));
    let messages = run.stderr_text();
    assert!(messages.contains("`request_body`"), "{messages}");
    for word in ["complete", "outside", "does not know", "--all", "address"] {
        assert!(!messages.contains(word), "{word}: {messages}");
    }
}

/// In no format, no message and no trace.
#[test]
fn bodies_headers_and_queries_are_in_no_output() {
    let mut odd = entry(1);
    odd["request_body"] = json!({"key": "kelp-body-4417"});
    odd["request_headers"] = json!([["authorization", "kelp-header-9921"]]);
    odd["query_params"] = 330_811_770_099_u64.into();
    for format in ["json", "pretty", "table"] {
        let (run, world) = answered(
            200,
            &answer(vec![entry(0), odd.clone()]),
            &["--output", format, "--debug"],
        );
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let (text, messages, trace) = (run.stdout_text(), run.stderr_text(), traced(&world));
        world.done();
        for private in ["kelp", "330811770099"] {
            for place in [&*text, &*messages, &*trace] {
                assert!(!place.contains(private), "{private}: {place}");
            }
        }
        assert_eq!(text.matches("[redacted]").count(), 6, "{text}");
        assert!(trace.contains("/ai_gw/admin/v2/audit-logs"), "{trace}");
        for person in [WHO, FROM] {
            assert!(text.contains(person), "{text}");
            assert!(!messages.contains(person), "{messages}");
            assert!(!trace.contains(person), "{trace}");
        }
    }
}

/// The mark says that there was something, so it is not there if there was nothing.
#[test]
fn nothing_is_marked_where_nothing_was_sent() {
    let mut entry = entry(0);
    entry["request_body"] = "".into();
    entry["request_headers"] = Value::Null;
    entry.as_object_mut().unwrap().remove("query_params");
    let expected = entry.clone();
    let run = shown(&answer(vec![entry]), &["--output", "json"]);
    assert_eq!(data(&run), json!([expected]));
    assert_eq!(run.stderr_text(), "");
}

/// The vendor describes the three fields as JSON in a text, so nothing can also come as an empty object.
#[test]
fn an_empty_object_or_list_is_nothing_too() {
    let nothing = [
        json!({}),
        json!([]),
        "{}".into(),
        " []\n".into(),
        "null".into(),
    ];
    let mut numbers = 0..;
    let list = nothing.map(|nothing| {
        let mut entry = entry(numbers.next().unwrap());
        for part in PARTS {
            entry[part] = nothing.clone();
        }
        entry
    });
    let run = shown(&answer(list.to_vec()), &["--output", "json"]);
    assert_eq!(data(&run), json!(list));
    assert_eq!(run.stderr_text(), "");

    // It says that there is something, and an unknown field stays hidden whatever is in it.
    let mut entry = entry(0);
    entry["request_body"] = "{\"\":0}".into();
    entry["request_headers"] = json!([null]);
    entry["query_params"] = "{}{}".into();
    entry["pin"] = json!({});
    let mut expected = hidden(0);
    expected["pin"] = "[redacted]".into();
    let run = shown(&answer(vec![entry]), &["--output", "json"]);
    assert_eq!(data(&run), json!([expected]));
}

#[test]
fn pretty_and_table_show_who_did_what_and_that_there_was_a_body() {
    let mut entry = entry(0);
    entry["query_params"] = Value::Null;
    let cells = [
        ("Time", "2026-04-01T10:00:00.000Z"),
        ("User", WHO),
        ("User type", "user"),
        ("Action", "update"),
        ("Resource type", "config"),
        ("Method", "PUT"),
        (
            "Address",
            "/v2/configs/00000000-0000-4000-8000-0000000000c4",
        ),
        ("Status code", "207"),
        ("Client IP", FROM),
        ("Country", "NZ"),
        ("Body", "[redacted]"),
        ("Headers", "[redacted]"),
        ("Query", "-"),
    ];
    let answer = answer(vec![entry]);
    let run = shown(&answer, &["--output", "pretty"]);
    let text = run.stdout_text();
    let lines = text.lines().filter_map(|line| line.split_once(':'));
    let lines: Vec<_> = lines.map(|(name, text)| (name, text.trim())).collect();
    assert_eq!(lines, cells);

    let run = shown(&answer, &["--output", "table"]);
    let text = run.stdout_text();
    let row = |line: &str| -> Vec<String> {
        let cells = line.split("  ").map(str::trim);
        let cells = cells.filter(|cell| !cell.is_empty());
        cells.map(str::to_owned).collect()
    };
    let rows: Vec<_> = text.lines().map(row).collect();
    assert_eq!(
        rows,
        [cells.map(|(name, _)| name), cells.map(|(_, text)| text)]
    );
}

/// It could be another body, or a secret in the clear.
#[test]
fn what_scm_does_not_know_is_hidden() {
    let mut odd = entry(0);
    odd["response_body"] = "kelp-answer".into();
    odd["change"] = json!({"after": {"value": "kelp-after"}});
    odd["pin"] = 77120934.into();
    odd["nothing"] = Value::Null;
    // Documented as texts.
    odd["action"] = json!({"name": "kelp-action"});
    odd["workspace_id"] = Value::Null;
    let mut expected = hidden(0);
    for name in ["response_body", "change", "pin", "action"] {
        expected[name] = "[redacted]".into();
    }
    expected["nothing"] = Value::Null;
    expected["workspace_id"] = Value::Null;
    let run = shown(&answer(vec![odd]), &["--output", "json"]);
    assert_eq!(data(&run), json!([expected]));
    let messages = run.stderr_text();
    assert!(
        messages.contains("fields that scm does not know"),
        "{messages}"
    );
    assert!(!messages.contains("kelp"), "{messages}");
}

/// The vendor documents every field as always there, and a real tenant need not have it so.
#[test]
fn an_entry_can_lack_fields() {
    let entry =
        json!({"timestamp": "2026-04-01T10:00:00Z", "uri": null, "response_status_code": "207"});
    let run = shown(&answer(vec![entry.clone()]), &["--output", "json"]);
    assert_eq!(data(&run), json!([entry]));
}

#[test]
fn an_address_shows_no_query_and_no_key() {
    let cases = [
        ("/v2/configs?token=kelp1", "/v2/configs?[redacted]"),
        ("/v2/configs#kelp", "/v2/configs#[redacted]"),
        ("/v2/configs?", "/v2/configs?"),
        ("/v2/configs%3Ftoken=kelp", "/v2/[redacted]"),
        ("/v2/scim/kelp0123456789abcdef", "/v2/scim/[redacted]"),
        ("/v2/scim/kelpkelpkelpkelpkelpkelp", "/v2/scim/[redacted]"),
        ("/v2/scim/a.kelp0123456789abcd.b", "/v2/scim/[redacted]"),
        (
            "https://kelp:kelp@gw.example/v2/configs",
            "https://[redacted]/v2/configs",
        ),
        (
            "https://api.apps.paloaltonetworks.com/v2/configs",
            "https://api.apps.paloaltonetworks.com/v2/configs",
        ),
        (
            "http://gw.example/kelp0123456789abcdef?a=kelp",
            "http://gw.example/[redacted]?[redacted]",
        ),
        (
            "https://kelp0123456789abcdef.example/v2",
            "https://[redacted]/v2",
        ),
        ("https:kelp", "[redacted]"),
        // Without a digit, without a letter, and split by dots.
        ("/v2/x/sk-abcdefghijklmnop", "/v2/x/[redacted]"),
        ("/v2/x/abcdefghijklmnopqrs", "/v2/x/[redacted]"),
        ("/v2/x/1234567890123456789", "/v2/x/[redacted]"),
        ("/v2/x/abcdefgh12.abcdefgh34.zz", "/v2/x/[redacted]"),
        ("/v2/x/abcdefgh.ijklmnop", "/v2/x/[redacted]"),
        // The slugs that the service makes, and what only resembles them.
        (
            "/v2/configs/pc-harbou-4f2a9c/versions",
            "/v2/configs/pc-harbou-4f2a9c/versions",
        ),
        (
            "/v2/workspaces/ws-tide-a-985697",
            "/v2/workspaces/ws-tide-a-985697",
        ),
        ("/v2/x/kelp-harbou-4f2a9c", "/v2/x/[redacted]"),
        ("/v2/x/pc-harbou-4f2a9cd", "/v2/x/[redacted]"),
        ("/v2/x/pc-harbou-4f2a9z", "/v2/x/[redacted]"),
        ("/v2/x/pc-harbourwall-4f2a9c", "/v2/x/[redacted]"),
        ("/v2/x/pc-Harbou-4f2a9c", "/v2/x/[redacted]"),
        (
            "/v2/mcp-integrations/ws-pier-7f/service_accounts_of_all",
            "/v2/mcp-integrations/ws-pier-7f/service_accounts_of_all",
        ),
    ];
    for (address, expected) in cases {
        let mut entry = entry(0);
        entry["uri"] = address.into();
        let run = shown(&answer(vec![entry]), &["--output", "json"]);
        assert_eq!(data(&run)[0]["uri"], expected);
        let says_so = run.stderr_text().contains("a part of an address");
        assert_eq!(says_so, address != expected, "{address}");
    }
}

#[test]
fn every_page_is_read() {
    for more in [&["--all"][..], &["--limit", "230"]] {
        let run = shown_by_page(&pages(230), 100, &[more, &["--output", "json"]].concat());
        let expected: Vec<_> = (0..230).map(hidden).collect();
        assert_eq!(data(&run), json!(expected));
        let messages = run.stderr_text();
        assert!(!messages.contains("there may be more"), "{messages}");
    }
    // Exactly one full page. Its total could be that of the page, so only the next one shows that it is all.
    let one = [answer(entries(100)), json!({"total": 100, "records": []})];
    let run = shown_by_page(&one, 100, &["--all", "--output", "json"]);
    assert_eq!(data(&run).as_array().unwrap().len(), 100);
}

/// As the vendor's documents describe it: `total` is the number of entries in the answer.
#[test]
fn a_total_of_the_page_is_not_taken_for_the_whole() {
    let list = entries(230);
    let of = |more: Option<bool>, entries: &[Value]| {
        let mut answer = answer(entries.to_vec());
        if let Some(more) = more {
            answer["has_more"] = more.into();
        }
        answer
    };
    for [more, last] in [[None, None], [Some(true), Some(false)]] {
        let pages = [
            of(more, &list[..100]),
            of(more, &list[100..200]),
            of(last, &list[200..]),
        ];
        let run = shown_by_page(&pages, 100, &["--all", "--output", "json"]);
        assert_eq!(data(&run).as_array().unwrap().len(), 230);
    }
    // Pages that are shorter than was asked for.
    let pages = [of(Some(true), &list[..50]), of(Some(false), &list[50..80])];
    let run = shown_by_page(&pages, 100, &["--all", "--output", "json"]);
    assert_eq!(data(&run).as_array().unwrap().len(), 80);

    let run = shown_by_page(&[answer(entries(2))], 2, &["--limit", "2"]);
    assert!(run.stderr_text().contains("there may be more"));
}

#[test]
fn an_empty_page_after_one_that_promised_more_is_an_error() {
    let first = json!({"total": null, "has_more": true, "records": entries(100)});
    let next = json!({"total": null, "has_more": true, "records": []});
    let error = failure(&shown_by_page(&[first, next], 100, &["--all"]), 1);
    assert!(error.contains("ended the list"), "{error}");
}

/// It may have taken the place of an entry that never came.
#[test]
fn an_entry_that_came_twice_is_told() {
    let mut list = entries(30);
    list[29] = entry(0);
    list[28]["request_id"] = "ebb-1".into();
    let run = shown(&answer(list), &["--output", "json"]);
    assert_eq!(data(&run).as_array().unwrap().len(), 30);
    let messages = run.stderr_text();
    assert!(
        messages.contains("2 of the entries have the `request_id` of another one"),
        "{messages}"
    );
    // Without one, nobody can tell.
    let mut list = entries(2);
    for (entry, id) in list.iter_mut().zip([json!(""), Value::Null]) {
        entry["request_id"] = id;
    }
    let run = shown(&answer(list), &[]);
    assert!(!run.stderr_text().contains("request_id"));
}

#[test]
fn a_limit_of_nothing_shows_nothing() {
    let world = world(0);
    let run = run(
        &world,
        &[
            "--start", START, "--end", END, "--limit", "0", "--output", "json",
        ],
    );
    assert_eq!(data(&run), json!([]));
    world.done();
    let run = shown(
        &answer(entries(3)),
        &["--method", "PUT", "--limit", "0", "--output", "json"],
    );
    assert_eq!(data(&run), json!([]));
    assert!(run.stderr_text().contains("showing the first 0 of 3"));
}

#[test]
fn a_list_that_was_cut_is_an_error() {
    let of = |total: usize, entries: &[Value]| json!({"total": total, "records": entries});
    let list = entries(300);
    for (pages, why) in [
        // The same page again, as from a service that has no pages.
        (
            vec![of(300, &list[..100]), of(300, &list[..100])],
            "the same page twice",
        ),
        (vec![of(230, &list[..100]), of(230, &[])], "ended the list"),
        (vec![of(3, &list[..5])], "more items than it announced"),
        // Somebody changed something, and an entry moved to the next page.
        (
            vec![of(130, &list[..100]), of(130, &list[99..129])],
            "try again",
        ),
        (
            vec![of(300, &list[..100]), of(150, &list[100..150])],
            "try again",
        ),
    ] {
        let error = failure(&shown_by_page(&pages, 100, &["--all"]), 1);
        assert!(error.contains(why), "{why}: {error}");
        for private in ["kelp", WHO, FROM] {
            assert!(!error.contains(private), "{error}");
        }
    }
}

/// Then only an empty page is the end.
#[test]
fn without_a_total_the_list_is_read_to_an_empty_page() {
    let list = entries(130);
    let untold = |entries: &[Value]| json!({"total": null, "records": entries});
    let without = |entries: &[Value]| json!({"records": entries});
    for pages in [
        vec![
            untold(&list[..100]),
            untold(&list[100..130]),
            json!({"total": 0, "records": []}),
        ],
        vec![
            without(&list[..100]),
            without(&list[100..130]),
            without(&[]),
        ],
    ] {
        let run = shown_by_page(&pages, 100, &["--all", "--output", "json"]);
        assert_eq!(data(&run).as_array().unwrap().len(), 130);
    }
}

#[test]
fn the_limit_ends_the_list_and_says_so() {
    let whole = pages(230);
    let run = shown_by_page(&whole[..1], 100, &["--output", "json"]);
    let expected: Vec<_> = (0..100).map(hidden).collect();
    assert_eq!(data(&run), json!(expected));
    let messages = run.stderr_text();
    assert!(
        messages.contains("showing 100 audit log entries"),
        "{messages}"
    );
    assert!(messages.contains("`--all`"), "{messages}");

    let two = json!({"total": 230, "records": entries(2)});
    let run = shown_by_page(&[two], 2, &["--limit", "2", "--output", "json"]);
    assert_eq!(data(&run), json!([hidden(0), hidden(1)]));
    assert!(run.stderr_text().contains("`--all`"));

    let run = shown_by_page(&whole[..2], 100, &["--limit", "130", "--output", "json"]);
    assert_eq!(data(&run).as_array().unwrap().len(), 130);
}

#[test]
fn filters_say_how_many_entries_were_looked_at() {
    let mut list = entries(4);
    list[1]["user_id"] = "00000000-0000-4000-8000-0000000000AB".into();
    list[2]["action"] = "delete".into();
    list[3]["method"] = Value::Null;
    let list = answer(list);
    for (more, expected) in [
        (
            &["--user-id", "00000000-0000-4000-8000-0000000000ab"][..],
            &["ebb-1"][..],
        ),
        (&["--action", "delete"], &["ebb-2"]),
        (&["--method", "put"], &["ebb-0", "ebb-1", "ebb-2"]),
        (
            &["--method", "PUT", "--action", "update"],
            &["ebb-0", "ebb-1"],
        ),
        (&["--action", "updat"], &[]),
    ] {
        let run = shown(&list, &[more, &["--output", "json"]].concat());
        let shown = data(&run);
        let ids: Vec<_> = shown
            .as_array()
            .unwrap()
            .iter()
            .map(|e| &e["request_id"])
            .collect();
        assert_eq!(ids, expected, "{more:?}");
        let said = format!("{} of the 4", expected.len());
        assert!(run.stderr_text().contains(&said), "{}", run.stderr_text());
    }
    // They look at every page, and the limit counts what is left.
    let mut whole = pages(230);
    whole[2]["records"][7]["action"] = "delete".into();
    let more = ["--action", "delete", "--limit", "1", "--output", "json"];
    let run = shown_by_page(&whole, 100, &more);
    assert_eq!(data(&run)[0]["request_id"], "ebb-207");
    let messages = run.stderr_text();
    assert!(messages.contains("1 of the 230"), "{messages}");
    let run = shown(&list, &["--action", "update", "--limit", "1"]);
    assert!(
        run.stderr_text().contains("the first 1 of 3"),
        "{}",
        run.stderr_text()
    );
}

#[test]
fn an_empty_list_is_no_error() {
    let run = shown(&answer(Vec::new()), &["--output", "json"]);
    assert_eq!(data(&run), json!([]));
    assert_eq!(run.stderr_text(), "");
}

#[test]
fn an_answer_without_a_list_is_no_empty_list() {
    for answer in [
        json!({}),
        json!([]),
        json!({"total": 0}),
        json!({"total": 0, "records": null}),
        json!({"total": 0, "data": []}),
        json!({"total": 1, "records": ["kelp"]}),
        json!({"total": "kelp", "records": []}),
        json!({"total": 1.5, "records": []}),
    ] {
        let error = refused(&answer, &["--output", "json"]);
        assert!(error.contains("does not understand"), "{answer}: {error}");
        assert!(!error.contains("kelp"), "{error}");
    }
}

/// The boundaries are in the window, and nobody knows what a time without a zone means.
#[test]
fn entries_from_outside_the_window_are_counted() {
    let mut list = entries(6);
    for (entry, time) in list.iter_mut().zip([
        "2026-04-01T00:00:00Z",
        "2026-04-02T20:00:00.000+02:00",
        "2026-03-31T23:59:59.999Z",
        "2026-04-02T18:00:00.001Z",
        "2026-05-01 10:00:00",
        "yesterday",
    ]) {
        entry["timestamp"] = time.into();
    }
    let two = json!({"total": 6, "records": list[..2]});
    let list = answer(list);
    let run = shown(&list, &["--output", "json"]);
    assert_eq!(data(&run).as_array().unwrap().len(), 6);
    let messages = run.stderr_text();
    assert!(
        messages.contains("2 of the entries shown are from outside"),
        "{messages}"
    );
    let run = shown_by_page(&[two], 2, &["--limit", "2"]);
    assert!(
        !run.stderr_text().contains("outside"),
        "{}",
        run.stderr_text()
    );
}

#[test]
fn the_window_needs_two_times_that_make_sense() {
    let world = world(0);
    for (more, why) in [
        (&["--start", START][..], "`--end"),
        (&["--end", END], "`--start"),
        (&[], "`--start"),
        (&["--start", END, "--end", START], "later than `--end`"),
        (&["--start", "2026-04-01", "--end", END], "`--start"),
        (
            &["--start", "2026-04-01T00:00:00", "--end", END],
            "`--start",
        ),
        (
            &["--start", START, "--end", END, "--limit", "1", "--all"],
            "`--limit",
        ),
        (
            &["--start", START, "--end", END, "--action", ""],
            "`--action",
        ),
    ] {
        let error = failure(&run(&world, more), 2);
        assert!(error.contains(why), "{more:?}: {error}");
    }
    world.done();
}

/// As JavaScript writes a time, which is what the SDK sends: in UTC, with milliseconds.
#[test]
fn the_window_is_sent_in_utc() {
    for (start, end, sent_start, sent_end) in [
        (
            "2126-12-31T23:30:00.5-01:00",
            "2127-01-01T02:00:00.123999+01:00",
            "2127-01-01T00:30:00.500Z",
            "2127-01-01T01:00:00.123Z",
        ),
        (
            "2026-04-01T00:00:00Z",
            "2026-04-01T02:00:00+02:00",
            "2026-04-01T00:00:00.000Z",
            "2026-04-01T00:00:00.000Z",
        ),
        // Nobody knows how far back the audit logs go.
        (
            "2001-04-01T00:00:00Z",
            "2001-04-02T00:00:00Z",
            "2001-04-01T00:00:00.000Z",
            "2001-04-02T00:00:00.000Z",
        ),
    ] {
        let world = world(1);
        let request = request(&world, sent_start, sent_end);
        world
            .fixture
            .expect(request, Reply::json(200, answer(Vec::new())));
        let run = run(&world, &["--start", start, "--end", end]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        world.done();
    }
}

#[test]
fn a_refusal_says_what_may_be_missing_and_nothing_of_the_answer() {
    for (status, code, why) in [
        (403, Some("AB03"), "at the tenant's root"),
        (403, None, "not allowed to do this (HTTP 403)"),
        (418, None, "HTTP 418"),
    ] {
        let refusal = json!({"success": false, "data": {"message": "kelp", "errorCode": code}});
        let (run, world) = answered(status, &refusal, &[]);
        world.done();
        let error = failure(&run, 1);
        assert!(error.contains(why), "{error}");
        assert_eq!(error.contains("AB03"), code.is_some(), "{error}");
        assert!(!error.contains("kelp"), "{error}");
    }
}

/// The bodies can be long.
#[test]
fn an_answer_that_is_too_large_asks_for_a_shorter_window() {
    let mut entry = entry(0);
    entry["request_body"] = "kelp ".repeat(2 * 1024 * 1024).into();
    let error = refused(&answer(vec![entry]), &[]);
    assert!(error.contains("size limit"), "{error}");
    // It only read.
    assert!(!error.contains("acted"), "{error}");
    assert!(error.contains("shorter window"), "{error}");
}

/// Then it is not about the window.
#[test]
fn a_refusal_with_a_long_body_asks_for_no_shorter_window() {
    for status in [403, 500] {
        let refusal = json!({"message": "kelp ".repeat(1024 * 1024)});
        let (run, world) = answered(status, &refusal, &[]);
        world.done();
        let error = failure(&run, 1);
        assert!(error.contains(&format!("HTTP {status}")), "{error}");
        assert!(!error.contains("window"), "{error}");
    }
}

/// Takes as long as `scm` waits for the token.
#[test]
fn a_sign_in_that_takes_too_long_asks_for_no_shorter_window() {
    let world = world(0);
    let (tenant, sign_in) = (&world.tenant, Expect::post("/oauth2/access_token"));
    let sign_in = sign_in
        .oauth_client(&tenant.client_id, &tenant.client_secret)
        .form([
            ("grant_type", "client_credentials".to_owned()),
            ("scope", format!("tsg_id:{}", tenant.tsg_id)),
        ]);
    world.fixture.expect(sign_in, Reply::stall());
    let run = run(&world, &["--start", START, "--end", END]);
    world.done();
    let error = failure(&run, 1);
    assert!(error.contains("took too long"), "{error}");
    assert!(!error.contains("window"), "{error}");
}

/// Takes as long as `scm` waits for an answer.
#[test]
fn an_answer_that_takes_too_long_asks_for_a_shorter_window() {
    let world = world(1);
    let request = request(
        &world,
        "2026-04-01T00:00:00.000Z",
        "2026-04-02T18:00:00.000Z",
    );
    world.fixture.expect(request, Reply::stall());
    let run = run(&world, &["--start", START, "--end", END]);
    world.done();
    let error = failure(&run, 1);
    assert!(error.contains("took too long"), "{error}");
    assert!(!error.contains("may already have acted"), "{error}");
    assert!(error.contains("shorter window"), "{error}");
}

#[test]
fn help_says_what_is_hidden_and_that_people_are_shown() {
    let world = world(0);
    let run = run(&world, &["--help"]);
    assert_eq!(run.code(), Some(0));
    let help = run
        .stdout_text()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for part in [
        "email addresses",
        "no flag shows them",
        "order of the service",
        "leaves the action of most entries empty",
        "only read something",
    ] {
        assert!(help.contains(part), "{part}: {help}");
    }
    world.done();
}
