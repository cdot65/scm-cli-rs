use super::*;

const DRAFT: &str = "/configuration-management/draft";
const TIME: &str = "2026-02-01T00:00:00Z";

fn change(number: usize, by: &str) -> Value {
    json!({
        "entityId": id("AG", number), "entityType": "applicationGroup", "name": format!("night watch {number}"),
        "operation": "updated", "lastUpdatedBy": by,
    })
}

fn draft(time: &str, changes: &[Value]) -> Value {
    let mut answer = listed(changes);
    answer["draftUpdateTime"] = time.into();
    answer
}

fn pending() -> Expect {
    whole_page(&format!("{DRAFT}/pending-changes"))
}

fn post(what: &str) -> Expect {
    Expect::post(format!("/seb-api/v1{DRAFT}/{what}"))
}

/// The request that publishes the whole draft.
fn whole() -> Expect {
    post("publish").json(json!({"draftUpdateTime": TIME}))
}

fn two() -> Vec<Value> {
    vec![change(1, "anna@harbour.example"), change(2, "")]
}

#[test]
fn publishing_sends_the_time_of_the_draft_that_was_read() {
    let world = World::new(2);
    let more = json!({
        "data": [change(1, "anna@harbour.example")], "draftUpdateTime": TIME,
        "pageInfo": {"hasNextPage": true, "cursor": "c1"},
    });
    world.expect(pending(), 200, more);
    world.expect(
        pending().query("cursor", "c1"),
        200,
        draft(TIME, &[change(2, &world.tenant.client_id)]),
    );
    let body = json!({"draftUpdateTime": TIME, "description": "Winter"});
    world.reply(post("publish").json(body), Reply::empty(201));
    let run = world.run("publish --force --description Winter", &[]);
    let shown = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{shown}");
    for text in [
        "0 created, 2 updated, 0 deleted",
        "`night watch 2`",
        "1 of these do not name",
        "all users",
        "published the draft",
    ] {
        assert!(shown.contains(text), "{text}: {shown}");
    }
    assert!(!shown.contains("anna"), "{shown}");
    world.done();
}

#[test]
fn an_empty_draft_is_no_failure() {
    let world = World::new(2);
    let empty = || draft(TIME, &[]);
    world.expect(pending(), 200, empty());
    world.expect(pending(), 200, empty());
    for (words, nothing) in [
        ("publish --force", "nothing was published"),
        ("discard --force", "nothing was discarded"),
    ] {
        let run = world.run(words, &[]);
        assert_eq!(run.code(), Some(0));
        assert!(run.stderr_text().contains(nothing));
    }
    world.done();
}

/// Without a terminal nobody can say yes, and a dry run sends nothing.
#[test]
fn nothing_is_sent_without_a_yes() {
    let world = World::new(5);
    world.expect(pending().times(5), 200, draft(TIME, &two()));
    let part = id("AG", 1);
    let part = format!("publish --change {part}");
    for words in ["publish", "discard", &part] {
        let run = world.run(words, &[]);
        assert!(failure(&run, 1).contains("--force"));
    }
    for words in ["publish --dry-run", "discard --dry-run"] {
        let run = world.run(words, &[]);
        let shown = run.stderr_text();
        assert_eq!(run.code(), Some(0), "{shown}");
        assert!(
            shown.contains(TIME) && shown.contains("nothing was sent"),
            "{shown}"
        );
        // The way back from a publish is another one. A discard has none.
        assert_eq!(
            shown.contains("change the items back and publish again"),
            words.starts_with("publish"),
            "{shown}"
        );
    }
    world.done();
}

#[test]
fn a_draft_that_changes_while_it_is_read_is_read_once_more() {
    let world = World::new(1);
    let more = || json!({"data": [change(1, "")], "draftUpdateTime": TIME, "pageInfo": {"hasNextPage": true, "cursor": "c1"}});
    let next = || pending().query("cursor", "c1");
    let other = || draft("2026-02-01T00:00:09Z", &[change(2, "")]);
    world.expect(pending().times(2), 200, more());
    world.expect(next().times(2), 200, other());
    let error = failure(&world.run("publish --force", &[]), 1);
    assert!(
        error.contains("is changing the draft") && error.contains("nothing was published"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_draft_without_its_time_is_not_published() {
    let world = World::new(1);
    world.expect(pending(), 200, listed(&two()));
    let error = failure(&world.run("publish --force", &[]), 1);
    assert!(error.contains("when the draft last changed"), "{error}");
    world.done();
}

#[test]
fn another_draft_than_the_one_that_was_seen_is_not_published() {
    let world = World::new(1);
    world.expect(pending(), 200, draft(TIME, &two()));
    let run = world.run(
        "publish --force --draft-update-time 2026-01-01T00:00:00Z",
        &[],
    );
    let error = failure(&run, 1);
    assert!(
        error.contains("another time") && error.contains(TIME),
        "{error}"
    );
    world.done();
}

#[test]
fn a_part_is_published_by_its_ids() {
    let world = World::new(3);
    let ids = json!([id("AG", 2)]);
    world.expect(pending().times(2), 200, draft(TIME, &two()));
    let request = || post("partial-publish").header("x-prisma-browser-preview", "partial-publish");
    world.expect(
        request().json(json!({"entities": [{"entityId": id("AG", 2)}]})),
        201,
        json!({"publishedEntityIds": ids}),
    );
    let run = world.run("publish --force --change", &[&id("AG", 2)]);
    let shown = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{shown}");
    assert!(shown.contains("published 1 change"), "{shown}");
    assert!(shown.contains("stay in the draft: 1"), "{shown}");
    assert!(!shown.contains("night watch 1"), "{shown}");

    world.expect(pending(), 200, draft(TIME, &two()));
    let error = failure(&world.run("publish --force --change", &[&id("AG", 7)]), 1);
    assert!(error.contains("number 1 is not the ID"), "{error}");
    let both = world.run("publish --change a --draft-update-time b", &[]);
    assert_eq!(both.code(), Some(2));
    world.done();
}

#[test]
fn a_draft_that_changed_in_the_meantime_is_not_discarded() {
    let world = World::new(2);
    world.expect(pending(), 200, draft(TIME, &two()));
    // The service counts in whole seconds.
    world.expect(pending(), 200, draft(TIME, &[change(1, "")]));
    let error = failure(&world.run("discard --force", &[]), 1);
    assert!(error.contains("nothing was discarded"), "{error}");
    world.done();
}

#[test]
fn discarding_sends_no_body() {
    let world = World::new(2);
    world.expect(pending().times(2), 200, draft(TIME, &two()));
    let request = post("discard").header("x-prisma-browser-preview", "discard-draft");
    let answer =
        json!({"discardedCount": 2, "configurationVersion": {"id": id("CV", 1), "number": 4}});
    world.expect(request, 200, answer);
    let run = world.run("discard --force", &[]);
    let shown = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{shown}");
    assert!(shown.contains("discarded 2 changes"), "{shown}");
    world.done();
}

#[test]
fn a_refusal_says_what_was_not_done() {
    for (status, code, why) in [
        (409, "DRAFT_CHANGED", "somebody changed the draft"),
        (409, "PUBLISH_IN_PROGRESS", "somebody else is publishing"),
        (409, "CONFLICT", "no changes any more"),
        (501, "UNSUPPORTED_OPERATION", "does not offer this"),
        (400, "VALIDATION_ERROR", "limit of the tenant"),
    ] {
        let world = World::new(2);
        world.expect(pending(), 200, draft(TIME, &two()));
        let answer = json!({"error": {"code": code, "message": "anna@harbour.example did it"}});
        world.expect(whole(), status, answer);
        let error = failure(&world.run("publish --force", &[]), 1);
        assert!(
            error.contains("nothing was published") && error.contains(why),
            "{code}: {error}"
        );
        assert!(!error.contains("anna"), "{error}");
        world.done();
    }
}

/// Nobody knows whether it happened, so the user has to look before another try.
#[test]
fn an_answer_that_is_lost_says_how_to_look() {
    let world = World::new(2);
    world.expect(pending(), 200, draft(TIME, &two()));
    world.expect(whole(), 502, json!({}));
    let error = failure(&world.run("publish --force", &[]), 1);
    assert!(error.contains("may already have acted"), "{error}");
    assert!(
        error.contains("scm browser pending-changes list"),
        "{error}"
    );
    world.done();
}
