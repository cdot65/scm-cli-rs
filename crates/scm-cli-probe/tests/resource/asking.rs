//! A change that asks first, which only a resource with one item can have. `door` has it.

use super::*;

const UPDATE: &str = "sase deployment door update --guest ada --output json";
const IMPORT: &str = "sase deployment door import --output json --file";
const QUESTION: &str = "Change the door, which can lock everybody out: other guests? [y/N]:";
const ADVICE: &str = "if nobody can enter now, call the janitor";

fn door(guest: &str) -> Value {
    json!({"color": "red", "guests": [guest]})
}

fn there(world: &World, door: Value) {
    world.expect(Expect::get("/door"), 200, door);
}

fn sent() -> Expect {
    Expect::put("/door").json(json!({"guests": ["ada"]}))
}

/// Both commands that change it, with the same change.
fn changes(world: &World) -> [Vec<String>; 2] {
    let file = world.file("door.json", r#"{"guests": ["ada"]}"#);
    let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
    [words(UPDATE), [words(IMPORT), vec![file]].concat()]
}

fn words<'a>(change: &'a [String], more: &[&'a str]) -> Vec<&'a str> {
    let change = change.iter().map(String::as_str);
    change.chain(more.iter().copied()).collect()
}

#[test]
fn it_asks_before_a_change_and_says_what_changes() {
    for index in 0..2 {
        for typed in ["n\n", "\n", "maybe\n"] {
            let world = World::new(1);
            there(&world, door("bob"));
            let run = world.answer(&words(&changes(&world)[index], &[]), typed);
            let shown = run.stdout_text();
            assert_eq!(run.code(), Some(1), "{shown}");
            assert!(shown.contains(QUESTION), "{shown}");
            assert!(shown.contains("not confirmed; nothing changed"), "{shown}");
            world.done();
        }
        let world = World::new(2);
        there(&world, door("bob"));
        there(&world, door("bob"));
        world.expect_empty(sent());
        there(&world, door("ada"));
        let run = world.answer(&words(&changes(&world)[index], &[]), "y\n");
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(0), "{shown}");
        // Before the question, and only once.
        let note = shown.find("The key stays the same.");
        assert!(note.is_some() && note < shown.find(QUESTION), "{shown}");
        assert_eq!(shown.matches("The key stays").count(), 1, "{shown}");
        world.done();
    }
}

#[test]
fn without_a_terminal_it_changes_nothing_unless_it_is_forced() {
    for index in 0..2 {
        let world = World::new(2);
        there(&world, door("bob"));
        let change = &changes(&world)[index];
        let error = failure(&world.run(&words(change, &[])), 1);
        assert!(error.contains("use `--force`"), "{error}");

        there(&world, door("bob"));
        world.expect_empty(sent());
        there(&world, door("ada"));
        data(&world.run(&words(change, &["--force"])));
        world.done();
    }
}

#[test]
fn what_changes_nothing_is_not_asked() {
    for index in 0..2 {
        let world = World::new(2);
        there(&world, door("bob"));
        let change = &changes(&world)[index];
        let run = world.run(&words(change, &["--dry-run"]));
        data(&run);
        there(&world, door("ada"));
        data(&world.run(&words(change, &[])));
        world.done();
    }
}

#[test]
fn a_change_of_somebody_else_during_the_question_is_not_overwritten() {
    // The second one would now remove a guest that the question did not have.
    for (color, guests) in [("blue", json!([])), ("red", json!(["ada", "eve"]))] {
        let world = World::new(2);
        there(&world, json!({"color": "red", "guests": ["ada"]}));
        there(&world, json!({"color": color, "guests": guests}));
        let update = "sase deployment door update --guest bob --color blue";
        let run = world.answer(&args(update, &[]), "y\n");
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(1), "{shown}");
        assert!(shown.contains("nothing changed: somebody else"), "{shown}");
        world.done();
    }
}

#[test]
fn an_unknown_end_says_what_may_have_happened() {
    let update = args(UPDATE, &["--force"]);
    let world = World::new(3);
    there(&world, door("bob"));
    world.expect(sent(), 503, json!({}));
    let error = failure(&world.run(&update), 1);
    let ends = |error: &str, part: &str| {
        assert!(
            error.contains(part) && error.ends_with(&format!("; {ADVICE}\n")),
            "{error}"
        );
    };
    ends(&error, "the service may already have acted on it");

    there(&world, door("bob"));
    world.expect_empty(sent());
    // As if the change had locked out the account too: the client signs in once more and tries again.
    world.expect(Expect::get("/door").times(2), 403, json!({}));
    let error = failure(&world.run(&update), 1);
    ends(
        &error,
        "the service changed the door, but what it has now is not known",
    );

    // A refusal changes nothing.
    let world_two = World::new(1);
    there(&world_two, door("bob"));
    world_two.expect(sent(), 400, json!({}));
    let error = failure(&world_two.run(&update), 1);
    assert!(!error.contains("janitor"), "{error}");
    world_two.done();
    world.done();
}
