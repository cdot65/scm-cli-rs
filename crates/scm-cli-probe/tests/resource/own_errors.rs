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
