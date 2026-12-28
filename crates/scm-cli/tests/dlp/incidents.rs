use std::os::unix::fs::PermissionsExt;

use super::*;

const PATH: &str = "/v4/api/incidents";
const ID: &str = "7b1e0f52-3c44-4a0e-9d5e-2f6f0c1a9b01";
const SNIPPET: &str = "tide table of the grey heron";

fn numbered(number: usize) -> Value {
    json!({
        "incident_id": format!("7b1e0f52-3c44-4a0e-9d5e-{number:012}"), "status": "New", "severity": "4", "priority": 2,
        "action": "block", "control_point": "NGFW", "data_profile_id": "11000001", "report_id": "77",
        "created_date": 1_790_000_000_000_000_i64, "source": "10.0.0.9", "assignee_email": null,
    })
}

fn found(rows: &[Value], total: usize) -> Value {
    json!({"status": "READY", "rows": rows, "total_rows": total, "query_token": "tok/en+1="})
}

fn pending() -> Value {
    json!({"status": "PENDING", "rows": [], "total_rows": 0, "query_token": "tok/en+1="})
}

fn next(offset: usize, size: usize) -> Expect {
    Expect::get(PATH)
        .query("token", "tok/en+1=")
        .query("offset", offset.to_string())
        .query("pageSize", size.to_string())
}

fn detail() -> Value {
    json!({
        "id": ID, "tsg_id": "1", "status": "New", "severity": "4", "priority": 2, "notes": "ask the harbour",
        "report_id": "77", "user_name": "ines", "assignee_email": "a@example.com", "resolved_by": null,
        "data_patterns": [{"id": "p1", "name": "badge number", "detection_frequency": 3}],
        "exposure_details": {"public_url": "https://files.example.com/a?signature=heron77"},
    })
}

fn with_snippets() -> Value {
    let mut item = detail();
    item["matches"] = json!([{"left": SNIPPET}]);
    item["data_patterns"][0]["snippets"] = json!([SNIPPET]);
    // A field of the documents with something else in it.
    item["direction"] = json!({"text": SNIPPET});
    item
}

fn read(snippets: bool) -> Expect {
    Expect::get(format!("{PATH}/{ID}")).query("includeSnippets", snippets.to_string())
}

fn answer(item: Value) -> Value {
    json!({
        "status": "READY", "status_description": "ready", "rows": [item], "total_rows": 1, "query_token": "t",
    })
}

#[test]
fn a_list_goes_on_until_it_has_all_incidents() {
    let world = World::new(1);
    let rows: Vec<Value> = (0..5).map(numbered).collect();
    let body = json!({"time_range": "DAY_7", "page_size": 1000});
    world.expect(Expect::post(PATH).json(body), 200, found(&rows[..2], 5));
    world.expect(next(2, 1000), 200, found(&rows[2..4], 5));
    world.expect(next(4, 1000), 200, found(&rows[4..], 5));
    let run = world.run("incidents list --all --output json", &[]);
    assert_eq!(data(&run), json!(rows));
    world.done();
}

#[test]
fn an_empty_list_is_one_request() {
    let world = World::new(1);
    let body = json!({"time_range": "DAY_30", "page_size": 100});
    world.expect(Expect::post(PATH).json(body), 200, found(&[], 0));
    let run = world.run("incidents list --days 30 --output json", &[]);
    assert_eq!(data(&run), json!([]));
    world.done();
}

#[test]
fn a_search_that_is_not_ready_is_no_empty_list() {
    let world = World::new(1);
    world.expect(Expect::post(PATH).any_body(), 200, pending());
    world.expect(next(0, 100), 200, pending());
    world.expect(next(0, 100), 200, found(&[numbered(1)], 1));
    let run = world.run("incidents list --output json", &[]);
    assert_eq!(data(&run), json!([numbered(1)]));
    world.done();
}

#[test]
fn a_cursor_goes_on_with_the_same_search() {
    let world = World::new(2);
    let body = json!({"time_range": "DAY_7", "page_size": 2});
    let first = found(&[numbered(1), numbered(2)], 3);
    world.expect(Expect::post(PATH).json(body), 200, first);
    world.expect(next(2, 100), 200, found(&[numbered(3)], 3));
    let run = world.run("incidents list --limit 2 --output json", &[]);
    let status = run.stderr_text();
    assert!(status.contains("--cursor 2:tok/en+1="), "{status}");
    let run = world.run("incidents list --output json --cursor", &["2:tok/en+1="]);
    assert_eq!(data(&run), json!([numbered(3)]));
    world.done();
}

/// The cursor decides what is listed, so these would change nothing.
#[test]
fn nothing_that_chooses_incidents_goes_with_a_cursor() {
    let world = World::new(0);
    for flag in [
        "--status New",
        "--severity high",
        "--channel NGFW",
        "--data-profile-id 1",
        "--days 7",
        "--start 2026-03-01T00:00:00Z",
        "--end 2026-03-01T00:00:00Z",
    ] {
        let words = format!("incidents list --cursor 2:t {flag}");
        let error = failure(&world.run(&words, &[]), 2);
        assert!(error.contains("cannot be used with"), "{flag}: {error}");
    }
    world.done();
}

#[test]
fn a_cursor_of_something_else_is_refused_and_not_repeated() {
    for cursor in ["heron", "x:heron", "2:"] {
        let world = World::new(0);
        let run = world.run("incidents list --cursor", &[cursor]);
        let error = failure(&run, 2);
        assert!(error.contains("`--cursor`") && !error.contains("heron"));
        world.done();
    }
}

#[test]
fn a_list_that_is_not_whole_is_an_error() {
    let one = numbered(1);
    let mut without_total = found(std::slice::from_ref(&one), 1);
    without_total["total_rows"] = Value::Null;
    let mut without_token = found(std::slice::from_ref(&one), 2);
    without_token["query_token"] = Value::Null;
    let mut failed = found(&[], 0);
    failed["status"] = "FAILED-heron".into();
    for (pages, problem) in [
        (
            vec![found(std::slice::from_ref(&one), 3), found(&[], 3)],
            "fewer",
        ),
        (vec![without_total], "how many"),
        (vec![without_token], "`query_token`"),
        (vec![found(&[one.clone(), numbered(2)], 1)], "more"),
        (
            vec![found(&[one.clone(), one.clone()], 2)],
            "fewer different",
        ),
        (vec![failed], "did not finish"),
        (vec![json!({"status": "READY", "total_rows": 0})], "`rows`"),
    ] {
        let world = World::new(1);
        for (number, page) in pages.into_iter().enumerate() {
            let request = match number {
                0 => Expect::post(PATH).any_body(),
                _ => next(number, 100),
            };
            world.expect(request, 200, page);
        }
        let error = failure(&world.run("incidents list", &[]), 1);
        assert!(
            error.contains(problem) && !error.contains("heron"),
            "{problem}: {error}"
        );
        world.done();
    }
}

#[test]
fn filters_and_times_are_sent_as_the_service_wants_them() {
    let world = World::new(1);
    let body = json!({
        "time_range": "CUSTOM", "start_time": 1_772_323_200_000_i64, "end_time": 1_772_326_800_500_i64,
        "page_size": 100,
        "filter": "Status in ('New','under_investigation') AND Severity in ('5','1') AND \
                   Channel = 'PRISMA_ACCESS' AND DataProfile = '11000001'",
    });
    world.expect(Expect::post(PATH).json(body), 200, found(&[], 0));
    let words = "incidents list --status New --status under_investigation --severity critical \
                 --severity informational --channel PRISMA_ACCESS --data-profile-id 11000001 \
                 --start 2026-03-01T00:00:00Z --end 2026-03-01T02:00:00.5+01:00 --output json";
    let run = world.run(&words.split_whitespace().collect::<Vec<_>>().join(" "), &[]);
    assert_eq!(data(&run), json!([]));
    world.done();
}

#[test]
fn what_the_service_could_read_in_another_way_is_not_sent() {
    let world = World::new(0);
    let run = world.run("incidents list --status", &["New' AND Tag = 'x"]);
    let error = failure(&run, 2);
    assert!(
        error.contains("`--status`") && !error.contains("Tag"),
        "{error}"
    );
    let run = world.run("incidents list --start 2026-03-01T00:00:00Z", &[]);
    assert!(failure(&run, 2).contains("`--end`"));
    let run = world.run("incidents list --days 7 --start 2026-03-01T00:00:00Z", &[]);
    failure(&run, 2);
    world.done();
}

#[test]
fn a_list_hides_what_it_does_not_know() {
    let mut row = numbered(1);
    row["matches"] = SNIPPET.into();
    for output in ["pretty", "table", "json"] {
        let world = World::new(1);
        let page = found(std::slice::from_ref(&row), 1);
        world.expect(Expect::post(PATH).any_body(), 200, page);
        let run = world.run("incidents list --debug --output", &[output]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let all = format!(
            "{}{}{}",
            run.stdout_text(),
            run.stderr_text(),
            world.traced()
        );
        assert!(!all.contains("heron"), "{all}");
        world.done();
    }
}

#[test]
fn an_incident_is_shown_without_what_was_matched() {
    for output in ["pretty", "table", "json"] {
        let world = World::new(1);
        world.expect(read(false), 200, answer(with_snippets()));
        let run = world.run("incidents get --debug --output", &[output, ID]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let all = format!(
            "{}{}{}",
            run.stdout_text(),
            run.stderr_text(),
            world.traced()
        );
        assert!(!all.contains("heron"), "{all}");
        assert!(run.stdout_text().contains("ask the harbour"));
        if output == "json" {
            let shown = data(&run);
            assert_eq!(shown["incident_id"], ID);
            assert_eq!(shown["matches"], "[hidden]");
            assert_eq!(shown["data_patterns"][0]["snippets"], "[hidden]");
            assert_eq!(shown["data_patterns"][0]["name"], "badge number");
        }
        world.done();
    }
}

#[test]
fn an_incident_that_is_not_there_or_not_the_one_is_an_error() {
    let mut other = detail();
    other["id"] = "7b1e0f52-3c44-4a0e-9d5e-2f6f0c1a9b02".into();
    let none = json!({"status": "READY", "rows": []});
    let two = json!({"status": "READY", "rows": [detail(), detail()]});
    for (page, problem) in [
        (none, "no DLP incident"),
        (two, "`rows`"),
        (answer(other), "another"),
    ] {
        let world = World::new(1);
        world.expect(read(false), 200, page);
        let error = failure(&world.run("incidents get", &[ID]), 1);
        assert!(error.contains(problem), "{error}");
        world.done();
    }
}

#[test]
fn content_is_only_shown_when_asked_for() {
    for output in ["pretty", "table", "json"] {
        let world = World::new(1);
        world.expect(read(false), 200, answer(detail()));
        world.expect(read(true), 200, answer(with_snippets()));
        let run = world.run("incidents content --debug --output", &[output, ID]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let all = format!(
            "{}{}{}",
            run.stdout_text(),
            run.stderr_text(),
            world.traced()
        );
        assert!(!all.contains("heron") && !all.contains("matches"), "{all}");
        assert!(all.contains("`--show-content`"), "{all}");
        if output == "json" {
            assert_eq!(data(&run), json!({"incident_id": ID, "has_content": true}));
        }
        world.done();
    }
}

#[test]
fn content_can_be_shown_or_written_to_a_new_file() {
    let world = World::new(2);
    for _ in 0..2 {
        world.expect(read(false), 200, answer(detail()));
        world.expect(read(true), 200, answer(with_snippets()));
    }
    let whole = json!({
        "incident_id": ID,
        "has_content": true,
        "content": {
            "/matches": [{"left": SNIPPET}],
            "/data_patterns/0/snippets": [SNIPPET],
            "/direction": {"text": SNIPPET},
        },
    });
    let words = "incidents content --show-content --output json";
    assert_eq!(data(&world.run(words, &[ID])), whole);
    let path = world.sandbox.home().join("content.json");
    let path = path.to_string_lossy();
    let run = world.run("incidents content --to-file", &[&path, ID]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(run.stdout_text(), "");
    assert!(!run.stderr_text().contains("heron"));
    let written: Value = serde_json::from_slice(&fs::read(&*path).unwrap()).unwrap();
    assert_eq!(written, whole);
    let mode = fs::metadata(&*path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    // Never over a file that is there, and that is found before any request.
    failure(&world.run("incidents content --to-file", &[&path, ID]), 1);
    let both = "incidents content --show-content --to-file x";
    failure(&world.run(both, &[ID]), 2);
    world.done();
}

#[test]
fn no_content_is_said_and_leaves_no_file() {
    let world = World::new(2);
    for _ in 0..2 {
        world.expect(read(false), 200, answer(detail()));
        world.expect(read(true), 200, answer(detail()));
    }
    let run = world.run("incidents content --output json", &[ID]);
    assert_eq!(data(&run)["has_content"], false);
    assert!(run.stderr_text().contains("sent no matched content"));
    let path = world.sandbox.home().join("none.json");
    let run = world.run(
        "incidents content --to-file",
        &[&path.to_string_lossy(), ID],
    );
    failure(&run, 1);
    assert!(!path.exists());
    world.done();
}

#[test]
fn a_change_is_for_one_incident_and_says_what_cannot_be_checked() {
    let world = World::new(1);
    let mut after = detail();
    after["priority"] = 1.into();
    after["notes"] = "called".into();
    // The service sets these two by itself.
    after["status"] = "closed".into();
    after["resolved_by"] = "ines".into();
    after["assignee_email"] = "b@example.com".into();
    let body = json!({
        "incident_ids": [ID],
        "update_details": {
            "notes": "called", "priority": 1, "resolution_status": "closed", "assignee_id": "u7",
        },
    });
    world.expect(read(false), 200, answer(detail()));
    let request = Expect::post(format!("{PATH}/management")).json(body);
    world.expect(request, 200, json!({"success": 1}));
    world.expect(read(false), 200, answer(after));
    let words = "incidents update --notes called --priority 1 --resolution-status closed --assignee-id u7 \
                 --output json";
    let run = world.run(
        &words.split_whitespace().collect::<Vec<_>>().join(" "),
        &[ID],
    );
    assert_eq!(data(&run)["status"], "closed");
    let status = run.stderr_text();
    assert!(
        status.contains("`resolution_status`") && status.contains("`assignee_id`"),
        "{status}"
    );
    world.done();
}

#[test]
fn a_change_that_did_not_happen_is_a_failure() {
    // HTTP 200 can have an error in it.
    let world = World::new(1);
    world.expect(read(false), 200, answer(detail()));
    let refused =
        json!({"success": 1, "error": {"id": ID, "error_code": "X", "error_message": SNIPPET}});
    let request = Expect::post(format!("{PATH}/management")).any_body();
    world.expect(request, 200, refused);
    let error = failure(&world.run("incidents update --priority 1", &[ID]), 1);
    assert!(
        error.contains("refused") && !error.contains("heron"),
        "{error}"
    );
    world.done();

    let world = World::new(1);
    world.expect(read(false).times(2), 200, answer(detail()));
    let request = Expect::post(format!("{PATH}/management")).any_body();
    world.expect(request, 200, json!({"success": 1}));
    let error = failure(&world.run("incidents update --priority 1", &[ID]), 1);
    assert!(error.contains("`priority`"), "{error}");
    world.done();

    // The number is all that tells it for a field that the service never returns.
    let world = World::new(1);
    world.expect(read(false), 200, answer(detail()));
    let request = Expect::post(format!("{PATH}/management")).any_body();
    world.expect(request, 200, json!({"success": 0}));
    let words = "incidents update --resolution-status closed";
    let error = failure(&world.run(words, &[ID]), 1);
    assert!(error.contains("changed no incident"), "{error}");
    world.done();
}

#[test]
fn a_dry_run_changes_no_incident() {
    let world = World::new(1);
    world.expect(read(false), 200, answer(detail()));
    let run = world.run("incidents update --tag tide --dry-run", &[ID]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stderr_text().contains("dry run"));
    world.done();
}

#[test]
fn a_missing_license_is_a_possible_cause() {
    let world = World::new(1);
    let refusal = json!({"statusCode": 403, "message": SNIPPET});
    world.expect(Expect::post(PATH).any_body(), 403, refusal);
    let error = failure(&world.run("incidents list", &[]), 1);
    assert!(
        error.contains("may not be licensed") && !error.contains("heron"),
        "{error}"
    );
    world.done();
}
