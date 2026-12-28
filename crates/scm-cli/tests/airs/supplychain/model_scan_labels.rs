//! The labels of a scan: `label`, `unlabel` and `replace-labels` of `scm airs supplychain model-scans`, and the lists
//! `model-scan-label-keys` and `model-scan-label-values`. The question is tested in
//! `crates/scm-cli-probe/tests/model_scan_labels.rs`.

use scm_cli_test_harness::Reply;

use super::*;

const KEYS: &str = "/aims/data/v1/scans/label-keys";
/// The labels of a scan that has a key twice.
const TWICE: [(&str, &str); 2] = [("deck", "lower"), ("deck", "upper")];
/// What `scm` says of such a scan, and of one that comes without its labels.
const NOT_KNOWN: &str = "the service does not show its labels, or shows a key twice";

fn path() -> String {
    format!("/aims/data/v1/scans/{}", uuid(1))
}

fn labels(pairs: &[(&str, &str)]) -> Value {
    let label = |(key, value): &(&str, &str)| json!({"key": key, "value": value});
    pairs.iter().map(label).collect()
}

/// The scan as the service shows it. Null leaves its labels out.
fn scan(labels: Value) -> Value {
    let mut scan = json!({
        "uuid": uuid(1), "tsg_id": "1", "created_at": "2026-04-02T05:06:07Z",
        "updated_at": "2026-04-02T05:09:00Z", "model_uri": "s3://quay/kestrel.onnx", "owner": "pilot",
        "scan_origin": "MODEL_SECURITY_API", "security_group_uuid": uuid(900),
        "security_group_name": "lighthouse", "eval_outcome": "ALLOWED", "source_type": "S3",
        "channel": "API",
    });
    if !labels.is_null() {
        scan["labels"] = labels;
    }
    scan
}

/// Expects a look at the scan, which then has these labels.
fn expect_scan(world: &World, pairs: &[(&str, &str)]) {
    world.expect(Expect::get(path()), 200, scan(labels(pairs)));
}

fn post() -> Expect {
    Expect::post(format!("{}/labels", path()))
}

fn put() -> Expect {
    Expect::put(format!("{}/labels", path()))
}

/// The request for the labels, with the keys in this order.
fn delete(keys: &[&str]) -> Expect {
    let request = Expect::delete(format!("{}/labels", path()));
    keys.iter()
        .fold(request, |request, key| request.query("keys", *key))
}

fn body(pairs: &[(&str, &str)]) -> Value {
    json!({"labels": labels(pairs)})
}

fn act(action: &str, flags: &str) -> String {
    format!("model-scans {action} {} --output json {flags}", uuid(1))
}

fn row(key: &str, value: Option<&str>, before: Option<&str>, change: &str) -> Value {
    json!({"key": key, "value": value, "before": before, "change": change})
}

#[test]
fn label_adds_labels_and_says_which_value_it_overwrote() {
    let world = world(3);
    let old = [("berth", "nine"), ("deck", "lower")];
    let new = [("berth", "nine"), ("crew", "7"), ("deck", "upper")];
    let words = act("label", "--label deck=upper --label crew=7");
    expect_scan(&world, &old);
    let dry = run(&world, &format!("{words} --dry-run"));
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    let expected = format!(
        "dry run: would label the model scan {} with crew=7, deck=upper; it loses deck=lower; nothing changed",
        uuid(1)
    );
    assert!(
        dry.stderr_text().contains(&expected),
        "{}",
        dry.stderr_text()
    );
    assert_eq!(dry.stdout_text(), "");

    expect_scan(&world, &old);
    let sent = body(&[("crew", "7"), ("deck", "upper")]);
    world.expect(post().json(sent), 200, json!({}));
    expect_scan(&world, &new);
    let rows = json!([
        row("berth", Some("nine"), Some("nine"), "kept"),
        row("crew", Some("7"), None, "added"),
        row("deck", Some("upper"), Some("lower"), "changed"),
    ]);
    assert_eq!(data(&run(&world, &words)), rows);

    expect_scan(&world, &[]);
    world.expect(post().json(body(&new[1..])), 200, json!({}));
    expect_scan(&world, &new[1..]);
    let table = run(&world, &words.replace("json", "table"));
    let done = format!("`label` is done for the model scan {}", uuid(1));
    assert!(
        table.stderr_text().contains(&done),
        "{}",
        table.stderr_text()
    );
    let table = table.stdout_text();
    let line = table.lines().find(|line| line.contains("deck"));
    let cells: Vec<&str> = line.into_iter().flat_map(str::split_whitespace).collect();
    assert_eq!(cells, ["deck", "upper", "-", "added"], "{table}");
    world.done();
}

#[test]
fn label_works_if_the_service_does_not_say_what_was_there() {
    let world = world(3);
    let words = act("label", "--label deck=upper");
    for now in [Value::Null, labels(&TWICE)] {
        world.expect(Expect::get(path()), 200, scan(now));
        let dry = run(&world, &format!("{words} --dry-run"));
        let shown = dry.stderr_text();
        let expected = format!("{NOT_KNOWN}, so a value may be overwritten");
        assert!(shown.contains(&expected), "{shown}");
    }
    world.expect(Expect::get(path()), 200, scan(Value::Null));
    world.expect(post().json(body(&[("deck", "upper")])), 200, json!({}));
    expect_scan(&world, &[("deck", "upper")]);
    let rows = json!([{"key": "deck", "value": "upper", "before": null, "change": null}]);
    assert_eq!(data(&run(&world, &words)), rows);
    world.done();
}

#[test]
fn replace_labels_says_what_goes_and_needs_force() {
    let world = world(4);
    let old = [("berth", "nine"), ("crew", "7"), ("deck", "lower")];
    let new = [("crew", "7"), ("deck", "upper")];
    let words = act("replace-labels", "--label deck=upper --label crew=7");
    expect_scan(&world, &old);
    let dry = run(&world, &format!("{words} --dry-run"));
    let expected = format!(
        "would replace labels of the model scan {} with only crew=7, deck=upper; it loses berth=nine, deck=lower; \
         nothing changed",
        uuid(1)
    );
    assert!(
        dry.stderr_text().contains(&expected),
        "{}",
        dry.stderr_text()
    );
    expect_scan(&world, &old);
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("`--force`"), "{error}");

    expect_scan(&world, &old);
    expect_scan(&world, &old);
    world.expect(put().json(body(&new)), 200, json!({}));
    expect_scan(&world, &new);
    let rows = json!([
        row("berth", None, Some("nine"), "removed"),
        row("crew", Some("7"), Some("7"), "kept"),
        row("deck", Some("upper"), Some("lower"), "changed"),
    ]);
    assert_eq!(data(&run(&world, &format!("{words} --force"))), rows);
    world.done();
}

#[test]
fn unlabel_says_which_keys_were_not_there() {
    let world = world(3);
    let old = [("berth", "nine"), ("deck", "lower")];
    let words = act("unlabel", "--key deck --key crew");
    expect_scan(&world, &old);
    let dry = run(&world, &format!("{words} --dry-run"));
    let expected = format!(
        "would unlabel the model scan {}; it loses deck=lower; it has no label crew; nothing changed",
        uuid(1)
    );
    assert!(
        dry.stderr_text().contains(&expected),
        "{}",
        dry.stderr_text()
    );
    expect_scan(&world, &old);
    expect_scan(&world, &old);
    // Somebody could add the other one in the meantime.
    let request = delete(&["deck"]).bearer(&world.tenant.access_token);
    world.fixture.expect(request, Reply::empty(204));
    expect_scan(&world, &[("berth", "nine")]);
    let rows = json!([
        row("berth", Some("nine"), Some("nine"), "kept"),
        row("crew", None, None, "not there"),
        row("deck", None, Some("lower"), "removed"),
    ]);
    assert_eq!(data(&run(&world, &format!("{words} --force"))), rows);
    world.done();
}

#[test]
fn unlabel_fails_if_no_key_is_there() {
    for more in ["--force", "--dry-run"] {
        let world = world(1);
        expect_scan(&world, &[("deck", "lower")]);
        let words = act("unlabel", &format!("--key Deck --key crew {more}"));
        let error = failure(&run(&world, &words), 1);
        assert!(
            error.contains("has no label Deck, crew") && error.contains("nothing changed"),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn nothing_is_removed_if_the_service_does_not_say_what_is_there() {
    for (action, flags) in [
        ("replace-labels", "--label deck=upper"),
        ("unlabel", "--key deck"),
    ] {
        for now in [Value::Null, labels(&TWICE)] {
            for more in ["--force", "--dry-run"] {
                let world = world(1);
                world.expect(Expect::get(path()), 200, scan(now.clone()));
                let words = act(action, &format!("{flags} {more}"));
                let error = failure(&run(&world, &words), 1);
                for text in [NOT_KNOWN, "nothing changed"] {
                    assert!(error.contains(text), "{error}");
                }
                world.done();
            }
        }
    }
}

#[test]
fn a_change_by_somebody_else_in_the_meantime_stops_what_would_remove_more() {
    for (action, flags) in [
        ("replace-labels", "--label crew=7"),
        ("unlabel", "--key deck"),
    ] {
        let world = world(2);
        expect_scan(&world, &[("deck", "lower")]);
        expect_scan(&world, &[("deck", "middle")]);
        let words = act(action, &format!("{flags} --force"));
        let error = failure(&run(&world, &words), 1);
        assert!(
            error.contains("somebody else") && error.contains("nothing changed"),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn a_change_that_the_scan_does_not_show_is_an_error() {
    let old = [("deck", "lower")];
    for (action, flags, request, after) in [
        (
            "label",
            "--label crew=7",
            post().json(body(&[("crew", "7")])),
            &old[..],
        ),
        (
            "replace-labels",
            "--label crew=7 --force",
            put().json(body(&[("crew", "7")])),
            // Somebody added one at the same moment.
            &[("crew", "7"), ("tide", "low")],
        ),
        ("unlabel", "--key deck --force", delete(&["deck"]), &old),
    ] {
        let removes = action != "label";
        let world = world(1 + usize::from(removes));
        expect_scan(&world, &old);
        if removes {
            expect_scan(&world, &old);
        }
        world.expect(request, 200, json!({}));
        expect_scan(&world, after);
        let error = failure(&run(&world, &act(action, flags)), 1);
        for text in ["may already have acted", "`model-scans get`"] {
            assert!(error.contains(text), "{action}: {error}");
        }
        world.done();
    }
}

#[test]
fn a_change_whose_result_is_not_known_is_an_error() {
    // The labels cannot be read afterwards, or the service does not show them, or shows a key twice.
    for (status, answer, reason) in [
        (404, json!({}), "could not be read after the change"),
        (200, scan(Value::Null), NOT_KNOWN),
        (200, scan(labels(&TWICE)), NOT_KNOWN),
    ] {
        let world = world(1);
        expect_scan(&world, &[]);
        world.expect(post().json(body(&[("crew", "7")])), 200, json!({}));
        world.expect(Expect::get(path()), status, answer);
        let error = failure(&run(&world, &act("label", "--label crew=7")), 1);
        for text in ["may already have acted", reason] {
            assert!(error.contains(text), "{error}");
        }
        world.done();
    }
}

#[test]
fn a_key_that_starts_with_a_hyphen_needs_an_equals_sign() {
    let world = world(3);
    let old = [("-tide", "low")];
    for (action, flags, plan) in [
        ("label", "--label=-tide=high", "with -tide=high"),
        ("replace-labels", "--label=-tide=high", "only -tide=high"),
        ("unlabel", "--key=-tide", "loses -tide=low"),
    ] {
        expect_scan(&world, &old);
        let dry = run(&world, &act(action, &format!("{flags} --dry-run")));
        assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
        assert!(dry.stderr_text().contains(plan), "{}", dry.stderr_text());

        // With a space it could be a flag, such as `--force`.
        let spaced = flags.replacen('=', " ", 1);
        failure(&run(&world, &act(action, &spaced)), 2);

        let form = if action == "unlabel" {
            "`--key=<key>`"
        } else {
            "`--label=<key>=<value>`"
        };
        let help = help(&world, &format!("model-scans {action}"));
        assert!(help.contains(form), "{help}");
    }
    world.done();
}

#[test]
fn a_label_that_the_service_would_not_take_is_refused_before_any_request() {
    let world = world(0);
    let long_key = format!("{}=a", "k".repeat(129));
    let long_value = format!("deck={}", "v".repeat(257));
    for action in ["label", "replace-labels"] {
        for label in [
            "deck",
            "deck=",
            "=upper",
            "deck=a=b",
            "deck=a.b",
            "de/ck=a",
            "déck=a",
            &long_key,
            &long_value,
        ] {
            let words = act(action, &format!("--label {label}"));
            let error = failure(&run(&world, &words), 2);
            for text in ["`--label <KEY=VALUE>`", "accepted values", "256"] {
                assert!(error.contains(text), "{label}: {error}");
            }
            assert!(!error.contains(&format!(" {label}")), "{error}");
        }
        let error = failure(&run(&world, &act(action, "")), 2);
        assert!(error.contains("--label"), "{error}");
    }
    for key in ["deck=upper", "a.b", &"k".repeat(129)] {
        let error = failure(&run(&world, &act("unlabel", &format!("--key {key}"))), 2);
        assert!(
            error.contains("`--key <KEY>`") && error.contains("accepted values"),
            "{error}"
        );
    }
    world.done();
}

#[test]
fn the_longest_label_is_sent() {
    let world = world(1);
    let (key, value) = ("k".repeat(128), "V_-9".repeat(64));
    let all = [(&*key, &*value)];
    expect_scan(&world, &[]);
    world.expect(post().json(body(&all)), 200, json!({}));
    expect_scan(&world, &all);
    let words = act("label", &format!("--label {key}={value}"));
    assert_eq!(data(&run(&world, &words))[0]["value"], *value);
    world.done();
}

#[test]
fn a_key_given_twice_or_too_many_change_nothing() {
    let many = |flag: &str, end: &str| {
        let all: Vec<String> = (0..51).map(|n| format!("{flag} k{n}{end}")).collect();
        all.join(" ")
    };
    for (action, flags, problem) in [
        ("label", "--label deck=a --label deck=b".to_owned(), "deck"),
        ("label", "--label deck=a --label deck=a".to_owned(), "deck"),
        (
            "replace-labels",
            "--label deck=a --label deck=b".to_owned(),
            "deck",
        ),
        ("unlabel", "--key deck --key deck".to_owned(), "deck"),
        ("label", many("--label", "=a"), "50"),
        ("replace-labels", many("--label", "=a"), "50"),
        ("unlabel", many("--key", ""), "50"),
    ] {
        let world = world(1);
        expect_scan(&world, &[("deck", "c")]);
        let error = failure(&run(&world, &act(action, &format!("{flags} --dry-run"))), 2);
        assert!(error.contains(problem), "{error}");
        world.done();
    }
}

#[test]
fn a_lost_answer_says_that_the_labels_may_be_changed() {
    let world = world(1);
    expect_scan(&world, &[]);
    let request = post().json(body(&[("crew", "7")]));
    world.fixture.expect(
        request.bearer(&world.tenant.access_token),
        Reply::json(502, json!({})),
    );
    let error = failure(&run(&world, &act("label", "--label crew=7")), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

#[test]
fn the_labels_are_shown_with_the_scan() {
    let world = world(1);
    expect_scan(&world, &[("deck", "upper")]);
    let shown = run(&world, &format!("model-scans get {}", uuid(1)));
    let shown = shown.stdout_text();
    let line = shown.lines().find(|line| line.starts_with("Labels"));
    assert!(line.is_some_and(|line| line.contains("upper")), "{shown}");
    world.done();
}

#[test]
fn the_keys_and_the_values_are_listed() {
    let world = world(3);
    let total = |name: &str, texts: &[&str], total: Value| json!({"pagination": {"total_items": total}, name: texts});
    world.expect(page(KEYS, 0), 200, total("keys", &["deck"], json!(2)));
    world.expect(page(KEYS, 1), 200, total("keys", &["crew"], json!(2)));
    let keys = data(&run(
        &world,
        "model-scan-label-keys list --all --output json",
    ));
    assert_eq!(keys, json!([{"key": "deck"}, {"key": "crew"}]));

    // Without a total, the list goes on until a page is empty.
    let values = format!("{KEYS}/deck/values");
    world.expect(
        page(KEYS, 0),
        200,
        total("keys", &["crew", "deck"], json!(2)),
    );
    world.expect(
        page(&values, 0),
        200,
        total("values", &["upper"], Value::Null),
    );
    world.expect(
        page(&values, 1),
        200,
        total("values", &["lower"], Value::Null),
    );
    world.expect(page(&values, 2), 200, total("values", &[], Value::Null));
    let words = "model-scan-label-values list --label-key deck --all --output json";
    let shown = data(&run(&world, words));
    assert_eq!(shown, json!([{"value": "upper"}, {"value": "lower"}]));

    // The service might answer with nothing for a key that no scan has.
    world.expect(page(KEYS, 0), 200, total("keys", &["crew"], json!(1)));
    let error = failure(&run(&world, words), 1);
    assert!(error.contains("--label-key"), "{error}");
    let error = failure(&run(&world, "model-scan-label-values list"), 2);
    assert!(error.contains("--label-key"), "{error}");
    world.done();
}

#[test]
fn a_part_of_the_keys_is_never_shown_as_the_whole() {
    for pages in [
        vec![
            json!({"pagination": {"total_items": 2}, "keys": ["deck"]}),
            json!({"pagination": {"total_items": 2}, "keys": []}),
        ],
        vec![json!({"pagination": {"total_items": 0}})],
    ] {
        let world = world(1);
        for (skip, answer) in pages.into_iter().enumerate() {
            world.expect(page(KEYS, skip), 200, answer);
        }
        failure(&run(&world, "model-scan-label-keys list --all"), 1);
        world.done();
    }
}

#[test]
fn help_says_what_a_label_can_be_and_what_goes() {
    let world = world(0);
    let label = help(&world, "model-scans label");
    for text in ["overwrites", "secret", "up to 50"] {
        assert!(label.contains(text), "{label}");
    }
    let replace = help(&world, "model-scans replace-labels");
    assert!(
        replace.contains("every label that is not given"),
        "{replace}"
    );
    world.done();
}
