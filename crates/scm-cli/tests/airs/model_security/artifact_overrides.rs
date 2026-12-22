//! `scm airs model-security artifact-overrides`: what passes although its scan may say otherwise. Each test of
//! `create` is about what it could let through.

use std::fs;

use scm_cli_test_harness::Reply;

use super::*;

const PATH: &str = "/aims/mgmt/v1/artifact-overrides";

/// The override with this number, for the content with the fingerprint of the other number.
fn trust(number: usize, name: &str, content: usize) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1029384756", "artifact_type": "SKILL",
        "artifact_name": name, "fingerprint": print(content), "decision": "ALLOW",
        "trusted_by": "pilot@harbour.example", "reason": "Read line by line",
        "original_scan_uuid": uuid(900), "created_by": uuid(901), "version": 0,
        "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-01T08:00:00Z",
        "gull": {"count": 2},
    })
}

fn one(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

fn answer(overrides: &[Value], total: impl Into<Value>) -> Value {
    listed("artifact_overrides", overrides, total)
}

/// What `create` needs, as flags.
fn needed() -> String {
    format!(
        "artifact-overrides create --artifact-name tide-table --fingerprint {} --trusted-by \
         pilot@harbour.example",
        print(7)
    )
}

/// The same as a definition.
fn definition() -> Value {
    json!({
        "artifact_name": "tide-table", "fingerprint": print(7), "trusted_by": "pilot@harbour.example",
    })
}

/// What is sent for it.
fn sent() -> Value {
    let mut sent = definition();
    sent["artifact_type"] = "SKILL".into();
    sent["decision"] = "ALLOW".into();
    sent
}

/// A definition file for `--file`.
#[track_caller]
fn file(world: &World, content: &Value) -> String {
    let path = world.sandbox.home().join("override.json");
    fs::write(&path, content.to_string()).unwrap_or_else(|error| panic!("{error}"));
    path.display().to_string()
}

/// Expects a deletion, and the look for others with the fingerprint of `gone`.
fn expect_deleted(world: &World, gone: &Value, status: u16, left: Value) {
    let id = gone["uuid"].as_str().unwrap_or_default();
    let delete = Expect::delete(format!("{PATH}/{id}")).bearer(&world.tenant.access_token);
    world.fixture.expect(delete, Reply::empty(204));
    let print = gone["fingerprint"].as_str().unwrap_or_default();
    world.expect(page(PATH, 0).query("fingerprint", print), status, left);
}

#[test]
fn create_says_what_it_allows() {
    let world = world(2);
    let allowed = format!(
        "an artifact override that allows the skill tide-table with the fingerprint {}, whatever its \
         scans find, in every supply chain group and until the override is deleted",
        print(7)
    );
    let dry = run(&world, &format!("{} --dry-run --output json", needed()));
    // Also what no flag says.
    assert_eq!(data(&dry), sent());
    let status = dry.stderr_text();
    let expected = format!("dry run: would create {allowed}; nothing changed");
    assert!(status.contains(&expected), "{status}");

    world.expect(
        Expect::post(PATH).json(sent()),
        201,
        trust(1, "tide-table", 7),
    );
    let created = run(&world, &format!("{} --output json", needed()));
    assert_eq!(data(&created), trust(1, "tide-table", 7));
    let status = created.stderr_text();
    assert!(status.contains(&format!("created {allowed}")), "{status}");

    let mut more = sent();
    more["reason"] = "Harmless".into();
    more["original_scan_uuid"] = uuid(900).into();
    let mut made = trust(1, "tide-table", 7);
    made["reason"] = "Harmless".into();
    world.expect(Expect::post(PATH).json(more), 201, made);
    let words = format!(
        "{} --reason Harmless --original-scan-id {}",
        needed(),
        uuid(900)
    );
    let created = run(&world, &words);
    assert_eq!(created.code(), Some(0), "{}", created.stderr_text());
    world.done();
}

/// What `get` shows makes the same override again, without what only the service sets.
#[test]
fn create_takes_a_file() {
    let world = world(2);
    let mut again = trust(1, "tide-table", 7);
    for field in [
        "uuid",
        "tsg_id",
        "created_by",
        "version",
        "created_at",
        "updated_at",
        "gull",
    ] {
        again.as_object_mut().unwrap().remove(field);
    }
    let mut copied = trust(1, "tide-table", 7);
    copied.as_object_mut().unwrap().remove("gull");
    for (content, sent) in [(definition(), sent()), (copied, again)] {
        world.expect(
            Expect::post(PATH).json(sent),
            201,
            trust(2, "tide-table", 7),
        );
        let words = format!(
            "artifact-overrides create --file {} --output json",
            file(&world, &content)
        );
        assert_eq!(data(&run(&world, &words)), trust(2, "tide-table", 7));
    }
    world.done();
}

#[test]
fn what_would_not_be_the_override_that_was_meant_is_refused() {
    let world = world(0);
    let with = |field: &str, value: Value| {
        let mut with = definition();
        with[field] = value;
        with
    };
    let without = |field: &str| {
        let mut without = definition();
        without.as_object_mut().unwrap().remove(field);
        without
    };
    for (definition, named) in [
        (without("fingerprint"), "`fingerprint`"),
        (with("fingerprint", Value::Null), "`fingerprint`"),
        (with("fingerprint", "".into()), "`fingerprint`"),
        (with("fingerprint", "*".into()), "`fingerprint`"),
        (with("fingerprint", print(7)[1..].into()), "`fingerprint`"),
        (
            with("fingerprint", format!("{}0", print(7)).into()),
            "`fingerprint`",
        ),
        (with("fingerprint", "A".repeat(64).into()), "`fingerprint`"),
        (
            with("fingerprint", json!([print(7), print(8)])),
            "`fingerprint`",
        ),
        (without("artifact_name"), "`artifact_name`"),
        (with("artifact_name", " ".into()), "`artifact_name`"),
        (
            with("artifact_name", "s".repeat(257).into()),
            "`artifact_name`",
        ),
        (without("trusted_by"), "`trusted_by`"),
        (with("trusted_by", "s".repeat(257).into()), "`trusted_by`"),
        (with("reason", "s".repeat(1025).into()), "`reason`"),
        (
            with("original_scan_uuid", "s3cret".into()),
            "`original_scan_uuid`",
        ),
        // Not what the user wants, but `scm` would send the only thing that the service takes.
        (with("decision", "BLOCK".into()), "`decision`"),
        (with("decision", Value::Null), "`decision`"),
        (with("artifact_type", "MODEL".into()), "`artifact_type`"),
        // It would look as if the override had such a limit.
        (
            with("expires_at", "s3cret".into()),
            "`expires_at` in the artifact override",
        ),
        (with("scsg_uuid", uuid(3).into()), "`scsg_uuid`"),
    ] {
        let content = file(&world, &definition);
        for more in ["", " --dry-run"] {
            let words = format!("artifact-overrides create --file {content}{more}");
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains(named), "{named}: {error}");
            assert!(!error.contains("s3cret"), "{error}");
        }
    }
    let error = failure(
        &run(
            &world,
            "artifact-overrides create --artifact-name tide-table --trusted-by pilot",
        ),
        2,
    );
    assert!(error.contains("--fingerprint"), "{error}");
    world.done();
}

/// No document says how the service answers, or whether it makes a second one.
#[test]
fn an_override_that_is_there_already_is_not_reported_as_created() {
    let world = world(2);
    for status in [409, 422] {
        world.expect(
            Expect::post(PATH).json(sent()),
            status,
            json!({"detail": "s3cret"}),
        );
        let error = failure(&run(&world, &needed()), 1);
        assert!(error.contains(&status.to_string()), "{error}");
        assert!(!error.contains("created"), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
    world.done();
}

/// The service could answer with one that is there already, which is not what the user asked for.
#[test]
fn an_answer_with_another_override_is_not_reported_as_created() {
    let world = world(5);
    let with = |field: &str, value: Value| {
        let mut with = trust(1, "tide-table", 7);
        with[field] = value;
        with
    };
    for (field, value) in [
        ("artifact_name", json!("ebb-table")),
        ("fingerprint", json!(print(8))),
        ("trusted_by", json!("someone.else")),
        ("decision", json!("BLOCK")),
        ("reason", Value::Null),
    ] {
        let mut asked = sent();
        asked["reason"] = "Read line by line".into();
        let path = file(&world, &asked);
        world.expect(Expect::post(PATH).json(asked), 200, with(field, value));
        let words = format!("artifact-overrides create --file {path} --output json");
        let error = failure(&run(&world, &words), 1);
        assert!(!error.contains("created"), "{field}: {error}");
        assert!(error.contains("may already have acted"), "{field}: {error}");
        // The SDK itself refuses another decision.
        if field != "decision" {
            let expected = format!("{}, whose `{field}` is not what was sent", uuid(1));
            assert!(error.contains(&expected), "{field}: {error}");
        }
    }
    world.done();
}

/// The name is that of the skill, and each version of it can have an override of its own.
#[test]
fn a_name_that_two_overrides_share_finds_neither() {
    let world = world(3);
    let both = [trust(1, "tide-table", 7), trust(2, "tide-table", 8)];
    let request = page(PATH, 0).query("artifact_name", "tide-table");
    world.expect(request, 200, answer(&both, 2));
    let words = "artifact-overrides list --artifact-name tide-table --output json";
    assert_eq!(data(&run(&world, words)), json!(both));
    for words in ["get tide-table", "delete tide-table --force"] {
        let error = failure(&run(&world, &format!("artifact-overrides {words}")), 1);
        let expected = "there is no artifact override with that ID";
        assert!(error.contains(expected), "{error}");
    }
    world.expect(Expect::get(one(2)), 200, both[1].clone());
    let shown = run(&world, &format!("artifact-overrides get {}", uuid(2)));
    let shown = shown.stdout_text();
    for text in ["tide-table", &print(8), "ALLOW", "pilot@harbour.example"] {
        assert!(shown.contains(text), "{shown}");
    }
    world.expect(page(PATH, 0), 200, answer(&both, 2));
    let table = run(&world, "artifact-overrides list --output table");
    let table = table.stdout_text();
    for text in [&uuid(1), &uuid(2), &print(7), &print(8)] {
        assert!(table.contains(text.as_str()), "{table}");
    }
    world.done();
}

#[test]
fn delete_says_what_no_longer_passes_and_what_still_does() {
    let world = world(9);
    let gone = trust(1, "tide-table", 7);
    let get = || Expect::get(one(1));
    let delete = format!("artifact-overrides delete {}", uuid(1));
    world.expect(get(), 200, gone.clone());
    let dry = run(&world, &format!("{delete} --dry-run"));
    let status = dry.stderr_text();
    let expected = format!(
        "which allows the skill tide-table with the fingerprint {}",
        print(7)
    );
    assert!(status.contains(&expected), "{status}");

    // The first is the deleted one itself, which the list may still have.
    for (status, left, said) in [
        (200, answer(std::slice::from_ref(&gone), 1), None),
        (
            200,
            answer(&[gone.clone(), trust(2, "ebb-table", 7)], 2),
            Some(format!(
                "the artifact override {} still allows the same version",
                uuid(2)
            )),
        ),
        // One for another version, which the filter should have left out.
        (200, answer(&[trust(2, "tide-table", 8)], 1), None),
        (404, json!({}), Some("is not known".into())),
    ] {
        world.expect(get(), 200, gone.clone());
        expect_deleted(&world, &gone, status, left);
        let deleted = run(&world, &format!("{delete} --force"));
        let status = deleted.stderr_text();
        assert_eq!(deleted.code(), Some(0), "{status}");
        assert!(status.contains("deleted the artifact override"), "{status}");
        match said {
            Some(said) => assert!(status.contains(&said), "{status}"),
            None => assert!(!status.contains("still"), "{status}"),
        }
    }
    world.done();
}

#[test]
fn the_filters_go_to_the_service() {
    let world = world(1);
    let request = page(PATH, 0)
        .query("fingerprint", print(7))
        .query("trusted_by", "pilot")
        .query("artifact_name", "tide");
    world.expect(request, 200, answer(&[], 0));
    let words = format!(
        "artifact-overrides list --output json --fingerprint {} --trusted-by pilot --artifact-name tide",
        print(7)
    );
    assert_eq!(data(&run(&world, &words)), json!([]));
    let error = failure(
        &run(&world, "artifact-overrides list --fingerprint s3cret"),
        2,
    );
    assert!(
        error.contains("invalid or missing value for `--fingerprint"),
        "{error}"
    );
    world.done();
}

#[test]
fn help_says_what_an_override_allows() {
    let world = world(0);
    let create = help(&world, "artifact-overrides create");
    for text in [
        "whatever its scans find",
        "only this version",
        "every supply chain group",
        "until you delete the override",
        "does not check",
    ] {
        assert!(create.contains(text), "{text}: {create}");
    }
    for verb in ["update", "replace", "export", "import"] {
        let error = failure(&run(&world, &format!("artifact-overrides {verb}")), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}

#[test]
fn the_old_flags_name_the_new_ones() {
    let world = world(0);
    for (words, said) in [
        (
            "list --artifact-type s3cret",
            "--artifact-type` was dropped",
        ),
        ("list --query s3cret", "artifact-overrides list --search`"),
        (
            "create --artifact-type s3cret",
            "--artifact-type` was dropped",
        ),
        ("create --decision s3cret", "--decision` was dropped"),
        (
            "create --config s3cret",
            "artifact-overrides create --file`",
        ),
        (
            "create --original-scan-uuid s3cret",
            "artifact-overrides create --original-scan-id`",
        ),
    ] {
        let error = failure(&run(&world, &format!("artifact-overrides {words}")), 2);
        assert!(error.contains(said), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
    world.done();
}
