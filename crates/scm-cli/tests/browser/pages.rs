//! How a list goes on, which is the same for every resource.

use super::*;

fn answer(number: usize, info: Value) -> Value {
    json!({"data": [{"id": id("TG", number), "name": format!("tag {number}")}], "pageInfo": info})
}

#[test]
fn only_the_service_says_whether_there_is_another_page() {
    let world = World::new(1);
    let path = "/seb-api/v1/applications/tags";
    let first = json!({"hasNextPage": true, "cursor": "c1", "totalCount": 2});
    world.expect(
        Expect::get(path).query("limit", "1000"),
        200,
        answer(1, first),
    );
    // The last page has a cursor too.
    let next = Expect::get(path)
        .query("limit", "1000")
        .query("cursor", "c1");
    world.expect(
        next,
        200,
        answer(2, json!({"hasNextPage": false, "cursor": "c2"})),
    );
    let run = world.run("application-tags list --all --output json", &[]);
    assert_eq!(data(&run).as_array().map(Vec::len), Some(2));
    world.done();
}

#[test]
fn a_list_goes_on_from_a_cursor() {
    let world = World::new(2);
    let path = "/seb-api/v1/applications/tags";
    let info = json!({"hasNextPage": true, "cursor": "c1"});
    world.expect(Expect::get(path).query("limit", "1"), 200, answer(1, info));
    let run = world.run("application-tags list --limit 1", &[]);
    assert_eq!(run.code(), Some(0));
    assert!(
        run.stderr_text().contains("--cursor c1"),
        "{}",
        run.stderr_text()
    );
    let next = Expect::get(path)
        .query("limit", "100")
        .query("cursor", "c1");
    world.expect(
        next,
        200,
        answer(2, json!({"hasNextPage": false, "cursor": null})),
    );
    let run = world.run("application-tags list --cursor c1 --output json", &[]);
    assert_eq!(data(&run)[0]["name"], "tag 2");
    world.done();
}

#[test]
fn a_page_that_is_not_whole_is_no_end_of_a_list() {
    for (answer, why) in [
        (json!([]), "without its items"),
        (json!("x"), "without its items"),
        (
            json!({"pageInfo": {"hasNextPage": false}}),
            "without its items",
        ),
        (
            json!({"data": null, "pageInfo": {"hasNextPage": false}}),
            "without its items",
        ),
        (json!({"data": []}), "whether there are more"),
        (
            json!({"data": [], "pageInfo": {"cursor": "c1"}}),
            "whether there are more",
        ),
        (
            json!({"data": [], "pageInfo": {"hasNextPage": true}}),
            "how to get",
        ),
        (
            json!({"data": [], "pageInfo": {"hasNextPage": true, "cursor": ""}}),
            "how to get",
        ),
        (
            json!({"data": [], "pageInfo": {"hasNextPage": true, "cursor": null}}),
            "how to get",
        ),
    ] {
        let world = World::new(1);
        world.expect(page("/applications/tags"), 200, answer.clone());
        let error = failure(&world.run("application-tags list", &[]), 1);
        assert!(error.contains(why), "{answer}: {error}");
        world.done();
    }
}

/// The service answers with HTTP 400 for an ID that it does not know.
#[test]
fn an_unknown_id_is_said_to_be_one() {
    let world = World::new(1);
    let unknown = id("TG", 9);
    world.expect(
        one(&format!("/applications/tags/{unknown}")),
        400,
        json!({}),
    );
    world.expect(
        one("/applications/tags").query("limit", "1000"),
        200,
        listed(&[json!({"id": id("TG", 1), "name": "tug"})]),
    );
    let error = failure(&world.run("application-tags get", &[&unknown]), 1);
    assert!(error.contains("there is no application tag"), "{error}");
    assert!(!error.contains("400"), "{error}");
    world.done();
}

/// Any other bad request says what it is.
#[test]
fn a_list_that_is_refused_is_an_error() {
    let world = World::new(1);
    world.expect(page("/applications/tags"), 400, json!({}));
    let error = failure(&world.run("application-tags list", &[]), 1);
    assert!(error.contains("HTTP 400"), "{error}");
    world.done();
}

#[test]
fn an_answer_that_is_no_item_is_an_error() {
    let world = World::new(3);
    let (rule, group) = (id("RL", 1), id("UG", 1));
    world.expect(one("/applications/categories"), 200, json!([]));
    world.expect(
        one(&format!("/policy/security/rules/{rule}")),
        200,
        json!([]),
    );
    world.expect(one(&format!("/user-groups/{group}")), 200, json!("x"));
    let categories = failure(&world.run("application-categories list", &[]), 1);
    assert!(categories.contains("without its items"), "{categories}");
    for (words, id) in [
        ("policy security-rules get", &rule),
        ("user-groups get", &group),
    ] {
        let error = failure(&world.run(words, &[id]), 1);
        assert!(error.contains("something else than an item"), "{error}");
    }
    world.done();
}

/// Nobody knows whether a cursor carries the filters of its list.
#[test]
fn a_cursor_goes_with_the_filters() {
    let world = World::new(2);
    let first = one("/applications")
        .query("limit", "1")
        .query("type", "custom");
    let item = json!({"id": id("AP", 1), "name": "manifest", "type": "custom"});
    let info = json!({"hasNextPage": true, "cursor": "c1"});
    world.expect(first, 200, json!({"data": [item], "pageInfo": info}));
    let run = world.run("applications list --type custom --limit 1", &[]);
    let status = run.stderr_text();
    assert!(
        status.contains("`--cursor c1` with the same filters"),
        "{status}"
    );
    let next = page("/applications")
        .query("type", "custom")
        .query("cursor", "c1");
    world.expect(next, 200, listed(&[]));
    let words = "applications list --type custom --cursor c1 --output json";
    assert_eq!(data(&world.run(words, &[])), json!([]));
    world.done();
}
