//! `scm airs gateway telemetry groups list --by <dimension>`.

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::telemetry::{END, KEY, OTHER_KEY, SLUG, START, UUID, blocks, days_ago, listed, world};
use crate::{World, data, done, failure, traced};

const WHO: &str = "wren@harbour.example";
const UNKNOWN: &str = "texts in fields that scm does not know are hidden";

/// Each dimension, its place in the path, the field that names a group, its heading and a value.
fn dimensions() -> [(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Value,
); 6] {
    [
        (
            "ai-service",
            "ai_service",
            "ai_service",
            "AI service",
            "lighthouse".into(),
        ),
        ("model", "model", "ai_model", "Model", "pilot-large".into()),
        ("api-key", "api_key", "api_key", "API key ID", KEY.into()),
        (
            "provider",
            "provider",
            "provider",
            "Provider",
            "beacon".into(),
        ),
        (
            "status-code",
            "status_code",
            "status_code",
            "Status code",
            446.into(),
        ),
        ("user", "users", "_user", "User", WHO.into()),
    ]
}

fn row(field: &str, name: &Value) -> Value {
    if field == "_user" {
        return json!({"_user": name, "count": 31, "cost": 41.25});
    }
    let mut row = json!({
        "requests": 31, "cost": 41.25, "avg_latency": 812.5, "avg_tokens": 165.5, "total_tokens": 5120,
        "success_rate": 0.875, "last_seen": "2126-03-01T04:05:06Z", "object": "analytics-group",
    });
    row[field] = name.clone();
    row
}

fn answer(by: &str, rows: Vec<Value>, total: u64) -> Value {
    if by == "user" {
        return json!({"success": true, "data": {
            "records": rows, "total": total, "isQuotaExceeded": false,
        }});
    }
    json!({"object": "list", "is_quota_exceeded": false, "total": total, "data": rows})
}

fn asked(world: &World, by: &str) -> Expect {
    let path = dimensions().into_iter().find(|found| found.0 == by);
    Expect::get(format!(
        "/ai_gw/v2/logs/groups/{}",
        path.map_or("", |found| found.1)
    ))
    .header("x-tsg-id", &*world.tenant.tsg_id)
    .query("organisationId", &*world.tenant.tsg_id)
    .query("workspaceSlug", SLUG)
    .query("timeOfGenerationMin", "2126-03-01T00:00:00+00:00")
    .query("timeOfGenerationMax", "2126-03-04T12:00:00+00:00")
}

#[track_caller]
fn list(world: &World, by: &str, more: &[&str]) -> Run {
    let mut args = vec!["airs", "gateway", "telemetry", "groups", "list"];
    args.extend(["--workspace", UUID, "--by", by]);
    args.extend(more);
    done(world.runner(&args).run())
}

/// Runs the command for the window of `START` and `END`. `expect` adds to the request.
#[track_caller]
fn sent(
    by: &str,
    expect: impl Fn(Expect) -> Expect,
    status: u16,
    answer: &Value,
    more: &[&str],
) -> Run {
    let world = world(1);
    world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, listed());
    let request = expect(asked(&world, by)).bearer(&world.tenant.access_token);
    // The header says that it is no use to sign in again.
    let reply = Reply::json(status, answer.clone()).header("x-opa-decision", "false");
    world.fixture.expect(request, reply);
    let run = list(
        &world,
        by,
        &[&["--start", START, "--end", END], more].concat(),
    );
    let messages = run.stderr_text();
    assert!(!messages.contains("wren"), "{messages}");
    world.done();
    run
}

#[track_caller]
fn shown(by: &str, answer: &Value, more: &[&str]) -> Run {
    sent(by, |expect| expect, 200, answer, more)
}

#[test]
fn each_dimension_has_its_own_path_and_json_is_the_rows() {
    for (by, _, field, _, name) in dimensions() {
        let rows = vec![row(field, &name)];
        let run = shown(by, &answer(by, rows, 1), &["--output", "json"]);
        // Nothing else is hidden, such as a number of tokens or the ID of a key.
        let expected = if by == "user" {
            "[hidden]".into()
        } else {
            name
        };
        assert_eq!(data(&run), json!([row(field, &expected)]), "{by}");
        assert_eq!(
            run.stderr_text().contains("`--show-user` shows it"),
            by == "user",
            "{by}"
        );
    }
}

#[test]
fn pretty_and_table_name_the_units() {
    for (by, _, field, heading, name) in dimensions() {
        let text = name
            .as_str()
            .map_or_else(|| name.to_string(), str::to_owned);
        let mut expected = vec![
            format!("{heading}: {text}"),
            "Requests: 31".into(),
            "Cost (cents): 41.25".into(),
        ];
        let mut more = vec!["--show-user"];
        if by != "user" {
            more.clear();
            expected.extend(
                [
                    "Average latency (ms): 812.5",
                    "Average tokens: 165.5",
                    "Total tokens: 5120",
                    "Success rate: 0.875",
                    "Last seen: 2126-03-01T04:05:06Z",
                ]
                .map(str::to_owned),
            );
        }
        for format in ["pretty", "table"] {
            let more = [&["--output", format], &more[..]].concat();
            let answer = answer(by, vec![row(field, &name)], 1);
            let run = shown(by, &answer, &more);
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            assert_eq!(blocks(format, &run.stdout_text()), [&expected[..]], "{by}");
            assert_eq!(run.stderr_text(), "");
        }
    }
}

/// The service then leaves out the others, which is not the same as zero.
#[test]
fn the_columns_are_those_that_were_asked_for() {
    let rows = vec![
        json!({"ai_model": "pilot-large", "requests": 31, "cost": 0, "object": "analytics-group"}),
        json!({"ai_model": "pilot-small", "requests": 4, "object": "analytics-group"}),
    ];
    let given = answer("model", rows.clone(), 2);
    let expect = |expect: Expect| expect.query("columns", "last_seen,cost");
    let columns = ["--column", "last-seen", "--column", "cost"];
    for format in ["pretty", "table"] {
        let more = [&columns[..], &["--output", format]].concat();
        let run = sent("model", expect, 200, &given, &more);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let text = run.stdout_text();
        let cells = |line: &str| -> Vec<String> {
            line.split_whitespace()
                .skip_while(|word| word.ends_with(':'))
                .map(str::to_owned)
                .collect()
        };
        if format == "table" {
            let lines: Vec<_> = text.lines().map(cells).collect();
            assert_eq!(
                lines[0].join(" "),
                "Model Requests Last seen Cost (cents)",
                "{text}"
            );
            assert_eq!(lines[1], ["pilot-large", "31", "-", "0"]);
            assert_eq!(lines[2], ["pilot-small", "4", "-", "-"]);
        } else {
            assert!(text.contains("Last seen:    -"), "{text}");
        }
    }
    let more = [&columns[..], &["--output", "json"]].concat();
    assert_eq!(
        data(&sent("model", expect, 200, &given, &more)),
        json!(rows)
    );
    // Without the flag, the service chooses, and there is a column for each that it sent.
    let run = shown("model", &given, &["--output", "table"]);
    let text = run.stdout_text();
    assert!(
        text.contains("Cost (cents)") && !text.contains("Last seen"),
        "{text}"
    );
}

#[test]
fn every_column_is_passed_on() {
    let names = [
        "cost",
        "avg-latency",
        "avg-tokens",
        "total-tokens",
        "success-rate",
        "last-seen",
    ];
    let more: Vec<&str> = names.iter().flat_map(|name| ["--column", name]).collect();
    for (by, _, field, _, name) in dimensions().into_iter().take(5) {
        let expect = |expect: Expect| {
            expect.query(
                "columns",
                "cost,avg_latency,avg_tokens,total_tokens,success_rate,last_seen",
            )
        };
        let given = answer(by, vec![row(field, &name)], 1);
        let run = sent(
            by,
            expect,
            200,
            &given,
            &[&more[..], &["--output", "json"]].concat(),
        );
        assert_eq!(data(&run), json!([row(field, &name)]));
    }
}

#[test]
fn a_column_that_is_repeated_is_asked_for_and_shown_once() {
    let given = answer("model", vec![row("ai_model", &"pilot".into())], 1);
    let expect = |expect: Expect| expect.query("columns", "cost,last_seen");
    let columns = ["cost", "last-seen", "cost"].map(|name| ["--column", name]);
    let more = [&columns.concat()[..], &["--output", "table"]].concat();
    let run = sent("model", expect, 200, &given, &more);
    let text = run.stdout_text();
    assert_eq!(text.matches("Cost (cents)").count(), 1, "{text}");
    assert_eq!(text.matches("41.25").count(), 1, "{text}");
}

#[test]
fn every_filter_is_passed_on_for_each_dimension() {
    let args = [
        "--trace-id",
        "tide & moon",
        "--metadata",
        "berth=7",
        "--status-code",
        "446",
        "--status-code",
        "200",
        "--api-key-id",
        KEY,
        "--api-key-id",
        OTHER_KEY,
        "--model",
        "lighthouse__pilot-large",
        "--min-tokens",
        "0",
        "--max-tokens",
        "9000",
        "--min-cost",
        "0.125",
        "--max-cost",
        "41.5",
        "--output",
        "json",
    ];
    for (by, ..) in dimensions() {
        let expect = |expect: Expect| {
            expect
                .query("traceId", "tide & moon")
                .query("metadata", r#"{"berth":"7"}"#)
                .query("statusCode", "446,200")
                .query("apiKeyIds", format!("{KEY},{OTHER_KEY}"))
                .query("aiOrgModel", "lighthouse__pilot-large")
                .query("totalUnitsMin", "0")
                .query("totalUnitsMax", "9000")
                .query("costMin", "0.125")
                .query("costMax", "41.5")
        };
        let run = sent(by, expect, 200, &answer(by, Vec::new(), 0), &args);
        assert_eq!(data(&run), json!([]));
        assert_eq!(run.stderr_text(), "");
    }
}

/// Nothing can ask for the others, so an error would make the command useless.
#[test]
fn fewer_rows_than_the_total_are_shown_with_a_message() {
    const MESSAGE: &str =
        "the service says that there are 40 groups, but sent 1, and no command can show the others";
    for (by, _, field, _, name) in dimensions() {
        let given = answer(by, vec![row(field, &name)], 40);
        let run = shown(by, &given, &["--output", "json"]);
        assert_eq!(data(&run).as_array().unwrap().len(), 1);
        assert!(run.stderr_text().contains(MESSAGE), "{}", run.stderr_text());
    }
    let given = answer("model", vec![row("ai_model", &"pilot-large".into())], 40);
    for format in ["pretty", "table"] {
        let run = shown("model", &given, &["--output", format]);
        assert_eq!(run.code(), Some(0));
        assert!(run.stderr_text().contains(MESSAGE), "{}", run.stderr_text());
    }
    // It is a status message.
    let run = shown("model", &given, &["--output", "json", "--quiet"]);
    assert_eq!(data(&run).as_array().unwrap().len(), 1);
    assert_eq!(run.stderr_text(), "");
}

#[test]
fn more_rows_than_the_total_are_an_error() {
    let rows = vec![row("provider", &"beacon".into()); 2];
    let error = failure(&shown("provider", &answer("provider", rows, 1), &[]), 1);
    assert!(error.contains("more groups than it announced"), "{error}");
}

/// Only an ID is shown there. What looks like a key is then hidden everywhere.
#[test]
fn an_api_key_that_is_no_id_is_hidden() {
    let mut rows = vec![
        row("api_key", &KEY.into()),
        row("api_key", &"s3cret-api-0001".into()),
        row("api_key_id", &"dinghy".into()),
    ];
    rows[0]["note"] = "s3cret-note-0002".into();
    rows[0]["other"] = "s3cret-api-0001".into();
    let given = answer("api-key", rows, 3);
    for format in ["json", "pretty", "table"] {
        let run = shown("api-key", &given, &["--output", format]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let text = run.stdout_text();
        assert!(
            !text.contains("s3cret") && !text.contains("dinghy"),
            "{text}"
        );
        assert!(text.contains(KEY) && text.contains("5120"), "{text}");
        for message in [
            "what is no ID is hidden, because it may be an API key",
            UNKNOWN,
        ] {
            assert!(run.stderr_text().contains(message), "{}", run.stderr_text());
        }
    }
}

/// Nobody says what a field that is new has, and it may be who it is.
#[test]
fn users_are_shown_only_if_asked_for() {
    let mut rows = vec![row("_user", &WHO.into()), row("_user", &"".into())];
    rows[0]["display_name"] = "wren".into();
    rows[0]["avg_latency"] = 12.into();
    let given = answer("user", rows.clone(), 2);
    let run = shown("user", &given, &["--output", "json", "--debug"]);
    rows[0]["display_name"] = "[redacted]".into();
    let mut hidden = rows.clone();
    hidden[0]["_user"] = "[hidden]".into();
    assert_eq!(data(&run), json!(hidden));
    assert!(run.stderr_text().contains(UNKNOWN), "{}", run.stderr_text());
    let run = shown("user", &given, &["--output", "json", "--show-user"]);
    assert_eq!(data(&run), json!(rows));
    assert!(run.stderr_text().contains(UNKNOWN), "{}", run.stderr_text());
}

/// These groups should have neither, but the SDK lets every field through.
#[test]
fn a_user_or_a_key_is_hidden_in_every_other_dimension_too() {
    const MESSAGE: &str = "a user or what may be a key is hidden in these groups";
    for (by, _, field, _, name) in dimensions() {
        if by == "user" || by == "api-key" {
            continue;
        }
        let mut given = row(field, &name);
        given["api_key_id"] = KEY.into();
        let run = shown(
            by,
            &answer(by, vec![given.clone()], 1),
            &["--output", "json"],
        );
        assert_eq!(data(&run), json!([given]), "{by}");
        assert_eq!(run.stderr_text(), "", "{by}");

        given["_user"] = WHO.into();
        given["virtual_key"] = "s3cret-virtual-0001".into();
        given["virtual_keys"] = json!([KEY, "s3cret-virtual-0003"]);
        given["api_key_id"] = "s3cret-api-0002".into();
        given["note"] = "for s3cret-virtual-0001".into();
        let run = shown(
            by,
            &answer(by, vec![given.clone()], 1),
            &["--output", "json"],
        );
        given["_user"] = "[hidden]".into();
        given["virtual_key"] = "[redacted]".into();
        given["virtual_keys"] = json!(["[redacted]", "[redacted]"]);
        given["api_key_id"] = "[redacted]".into();
        given["note"] = "for [redacted]".into();
        assert_eq!(data(&run), json!([given]), "{by}");
        assert!(run.stderr_text().contains(MESSAGE), "{}", run.stderr_text());

        let mut given = row(field, &name);
        given["api_key"] = "s3cret-api-0004".into();
        let run = shown(
            by,
            &answer(by, vec![given.clone()], 1),
            &["--output", "json"],
        );
        given["api_key"] = "[redacted]".into();
        assert_eq!(data(&run), json!([given]), "{by}");
        assert!(run.stderr_text().contains(MESSAGE), "{}", run.stderr_text());
    }
}

/// The vendor's documents do not name the field for each dimension.
#[test]
fn a_group_without_a_name_that_scm_knows_is_said() {
    let given = answer("provider", vec![row("supplier", &"beacon".into())], 1);
    let run = shown("provider", &given, &["--output", "table"]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let message = "in a field that scm does not know; `--output json` shows all fields";
    assert!(run.stderr_text().contains(message), "{}", run.stderr_text());
    let run = shown("provider", &given, &["--output", "json"]);
    assert_eq!(data(&run)[0]["supplier"], "beacon");
    // For keys, JSON hides it as well.
    let given = answer("api-key", vec![row("holder", &"beacon".into())], 1);
    let run = shown("api-key", &given, &["--output", "json"]);
    assert_eq!(data(&run)[0]["holder"], "[redacted]");
    assert!(
        !run.stderr_text().contains("shows all fields"),
        "{}",
        run.stderr_text()
    );
}

#[test]
fn what_does_not_go_together_is_refused_before_any_request() {
    let world = world(0);
    let long_ago = days_ago(730);
    for (by, more, why) in [
        (
            "user",
            &["--column", "cost"][..],
            "`--column` cannot be used with `--by user`",
        ),
        ("model", &["--show-user"], "`--show-user` needs `--by user`"),
        ("model", &["--column", "s3cret"], "avg-latency"),
        ("model", &["--limit", "3"], "unexpected argument"),
        ("model", &["--all"], "unexpected argument"),
        ("ai_service", &[], "ai-service"),
        ("users", &[], "accepted values"),
        ("model", &["--start", &long_ago], "nobody knows whether"),
        (
            "user",
            &["--start", END, "--end", START],
            "`--start` is later than `--end`",
        ),
        (
            "user",
            &["--min-cost", "2", "--max-cost", "1"],
            "`--min-cost` is higher than `--max-cost`",
        ),
    ] {
        let error = failure(&list(&world, by, more), 2);
        assert!(error.contains(why), "{by} {more:?}: {error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
    let args = [
        "airs",
        "gateway",
        "telemetry",
        "groups",
        "list",
        "--workspace",
        UUID,
    ];
    let error = failure(&done(world.runner(&args).run()), 2);
    assert!(error.contains("`--by <DIMENSION>` is required"), "{error}");
    world.done();
}

#[test]
fn an_exceeded_quota_is_a_message() {
    for (by, field) in [("model", "ai_model"), ("user", "_user")] {
        let mut given = answer(by, vec![row(field, &"tern".into())], 1);
        if by == "user" {
            given["data"]["isQuotaExceeded"] = true.into();
        } else {
            given["is_quota_exceeded"] = true.into();
        }
        let run = shown(by, &given, &["--output", "json"]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let message = "a quota was exceeded, so these numbers may be too low";
        assert!(run.stderr_text().contains(message), "{}", run.stderr_text());
    }
}

#[test]
fn an_answer_that_failed_or_lacks_something_shows_nothing() {
    for (by, field) in [("model", "ai_model"), ("user", "_user")] {
        let given = answer(by, vec![row(field, &"tern".into())], 1);
        let mut failed = given.clone();
        failed["success"] = false.into();
        failed["message"] = "s3cret".into();
        let error = failure(&shown(by, &failed, &["--output", "json"]), 1);
        assert!(
            error.contains("the service says that the request failed"),
            "{error}"
        );
        assert!(!error.contains("s3cret"), "{error}");
        let mut lacking = given;
        let holder = if by == "user" { "/data" } else { "" };
        let holder = lacking.pointer_mut(holder).unwrap();
        holder.as_object_mut().unwrap().remove("total");
        let error = failure(&shown(by, &lacking, &["--output", "json"]), 1);
        assert!(
            error.contains("a response scm does not understand"),
            "{error}"
        );
    }
}

#[test]
fn a_refusal_says_what_may_be_missing() {
    let refused = json!({"success": false, "message": "s3cret"});
    for by in ["model", "status-code", "user"] {
        let error = failure(&sent(by, |expect| expect, 403, &refused, &[]), 1);
        assert!(
            error.contains("may have no access to this workspace"),
            "{error}"
        );
        assert!(!error.contains("s3cret"), "{error}");
    }
}

#[test]
fn a_trace_has_nothing_of_the_groups() {
    let world = world(1);
    world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, listed());
    let given = answer("user", vec![row("_user", &WHO.into())], 1);
    world.expect(asked(&world, "user"), 200, given);
    let more = ["--start", START, "--end", END, "--show-user", "--debug"];
    let run = list(&world, "user", &more);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stdout_text().contains(WHO));
    let trace = traced(&world);
    assert!(!trace.contains("wren"), "{trace}");
    world.done();
}

#[test]
fn help_names_the_units() {
    let world = world(0);
    let args = ["airs", "gateway", "telemetry", "groups", "list", "--help"];
    let run = done(world.runner(&args).run());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let help = run.stdout_text();
    let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        "cents",
        "milliseconds",
        "last 365 days",
        "[default: 7]",
        "a shorter window or a filter may help",
    ] {
        assert!(help.contains(said), "{said}\n{help}");
    }
    world.done();
}
