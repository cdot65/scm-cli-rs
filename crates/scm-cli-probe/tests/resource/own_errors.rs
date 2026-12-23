//! Calls that say themselves what is wrong, because they look at more than the answer. `crews` is a resource
//! whose list has room for two, and never gets empty.

use super::*;

fn crew(id: &str, name: &str) -> Value {
    json!({"id": id, "name": name})
}

fn list(world: &World, times: usize, crews: &[Value]) {
    world.expect(Expect::get("/crews").times(times), 200, json!(crews));
}

#[test]
fn a_new_item_is_looked_at_before_it_is_sent() {
    let world = World::new(3);
    let words = args("airs crews create --name deck --output json", &[]);
    let both = [crew("1", "engine"), crew("2", "galley")];
    // A dry run refuses it too.
    for more in [&[][..], &["--dry-run"]] {
        list(&world, 1, &both);
        let error = failure(&world.run(&[&words[..], more].concat()), 1);
        assert!(
            error.contains("nothing changed: there are 2 crews"),
            "{error}"
        );
        assert!(!error.contains("would create"), "{error}");
    }
    list(&world, 1, &both[..1]);
    let dry = world.run(&[&words[..], &["--dry-run"]].concat());
    assert_eq!(data(&dry), json!({"name": "deck"}));
    world.done();
}

#[test]
fn a_call_can_say_that_the_answer_is_wrong() {
    let world = World::new(3);
    let one = [crew("1", "engine")];
    list(&world, 1, &one);
    world.expect(Expect::post("/crews").any_body(), 200, crew("2", "raft"));
    let words = args("airs crews create --name deck", &[]);
    let error = failure(&world.run(&words), 1);
    assert!(error.contains("another name"), "{error}");
    assert!(!error.contains("created"), "{error}");

    list(&world, 1, &one);
    world.expect(Expect::put("/crews/1").any_body(), 200, crew("1", "raft"));
    let words = args("airs crews update engine --name deck", &[]);
    let error = failure(&world.run(&words), 1);
    assert!(error.contains("another name"), "{error}");
    assert!(!error.contains("updated"), "{error}");

    // An error of the service is still shown as one.
    list(&world, 1, &one);
    world.expect(Expect::put("/crews/1").any_body(), 403, json!({}));
    let error = failure(&world.run(&words), 1);
    assert!(error.contains("HTTP 403"), "{error}");
    world.done();
}

#[test]
fn a_deletion_can_be_refused_with_and_without_a_question() {
    // A deletion signs in again after the question.
    let world = World::new(3);
    for flag in ["--dry-run", "--force"] {
        list(&world, 2, &[crew("1", "engine")]);
        let words = args("airs crews delete engine", &[flag]);
        let error = failure(&world.run(&words), 1);
        assert!(
            error.contains("nothing changed: it is the last crew"),
            "{error}"
        );
        assert!(!error.contains("would delete"), "{error}");
    }
    world.done();
}

fn job(kind: &str, state: &str) -> Value {
    json!({"id": uuid(1), "name": "night", "kind": kind, "state": state})
}

fn found_job(world: &World, job: &Value) {
    world.expect(Expect::get("/jobs"), 200, json!([job]));
}

/// Which list it is, what its entries look like and whether there is one at all depends on the item.
#[test]
fn a_list_of_one_item_goes_by_what_the_item_is() {
    let world = World::new(6);
    let path = format!("/jobs/{}/steps", uuid(1));
    let page = |skip: u32| {
        let page = Expect::get(&path).query("offset", skip.to_string());
        page.query("limit", "2")
    };
    let words = args("airs jobs steps night", &["--output", "table"]);
    let step = |number: u32| json!({"number": number, "tool": "saw"});
    found_job(&world, &job("shop", "done"));
    world.expect(
        page(0),
        200,
        json!({"data": [step(1), step(2)], "total": 3}),
    );
    world.expect(page(2), 200, json!({"data": [step(3)], "total": 3}));
    let run = world.run(&words);
    assert_eq!(
        run.stdout_text(),
        "Step  Tool\n1     saw\n2     saw\n3     saw\n"
    );
    assert_eq!(run.stderr_text(), "");

    found_job(&world, &job("lab", "running"));
    let tests = json!([{"test": "a", "number": 1, "result": "ok"}, {"test": "b", "number": 1}]);
    world.expect(page(0), 200, json!({"data": tests, "total": 2}));
    let run = world.run(&words);
    assert_eq!(run.stdout_text(), "Test  Result\na     ok\nb     -\n");
    assert_eq!(
        run.stderr_text(),
        "the job is still running, so there may be more\n"
    );

    // Also if nothing would be asked for.
    let nothing = args("airs jobs steps night --limit 0", &[]);
    for words in [&words, &nothing] {
        found_job(&world, &job("office", "done"));
        let error = failure(&world.run(words), 1);
        assert_eq!(error, "error: such a job has no steps\n");
    }

    found_job(&world, &job("lab", "done"));
    // The SDK signs in again and tries once more.
    world.expect(page(0).times(2), 403, json!({}));
    let error = failure(&world.run(&words), 1);
    assert_eq!(error, "error: somebody locked the lab\n");
    world.done();
}

/// The answer does not say that anything has happened, so `scm` does not either.
#[test]
fn an_action_that_is_only_requested_is_not_said_to_be_done() {
    let world = World::new(2);
    found_job(&world, &job("lab", "running"));
    let stop = Expect::post(format!("/jobs/{}/stop", uuid(1)));
    world.expect(stop, 200, json!({"note": "will do"}));
    let run = world.run(&args("airs jobs stop night --force", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(run.stdout_text(), "Note: will do\n");
    assert_eq!(
        run.stderr_text(),
        format!(
            "asked the service to stop the job night (ID {}); `get` shows whether it did\n",
            uuid(1)
        )
    );
    world.done();
}
