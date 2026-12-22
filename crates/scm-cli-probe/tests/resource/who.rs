//! Telling the service who makes a change, with `--updated-by`, and a deletion by name.

use super::*;

const PASS: &str = "airs passes";

fn pass(id: &str, label: &str) -> Value {
    json!({"id": id, "label": label})
}

fn list(world: &World, times: usize, passes: &[Value]) {
    world.expect(Expect::get("/passes").times(times), 200, json!(passes));
}

/// Without the flag it is the client ID of the tenant.
fn both(world: &World) -> [(Vec<&'static str>, String); 2] {
    let typed = vec!["--updated-by", "mara@example.com"];
    [
        (vec![], world.tenant.client_id.clone()),
        (typed, "mara@example.com".into()),
    ]
}

#[test]
fn a_new_item_says_who_made_it() {
    let world = World::new(2);
    for (flags, who) in both(&world) {
        let body = json!({"label": "north", "made_by": who});
        let words = format!("{PASS} create --name north --output json");
        let run = |more: &[&str]| world.run(&args(&words, &[&flags[..], more].concat()));
        assert_eq!(data(&run(&["--dry-run"])), body);
        let mut made = body.clone();
        made["id"] = "7".into();
        world.expect(Expect::post("/passes").json(body), 200, made.clone());
        assert_eq!(data(&run(&[])), made);
    }
    world.done();
}

/// What a file says about it may be somebody else, from the item that it was copied from.
#[test]
fn a_file_does_not_say_who_makes_the_change() {
    let world = World::new(0);
    let file = world.file("pass.yaml", "label: north\nmade_by: ravi@example.com\n");
    let words = args(PASS, &["create", "--dry-run", "--output", "json", "--file"]);
    let shown = data(&world.run(&[&words[..], &[&file]].concat()));
    assert_eq!(shown["made_by"], world.tenant.client_id.as_str());
    world.done();
}

#[test]
fn an_action_and_a_deletion_say_who_makes_the_change() {
    let world = World::new(12);
    for (flags, who) in both(&world) {
        for verb in ["renew", "delete"] {
            list(&world, 2, &[pass("7", "north"), pass("8", "south")]);
            let words = format!("{PASS} {verb} north");
            let run = |more: &[&str]| world.run(&args(&words, &[&flags[..], more].concat()));
            let dry = run(&["--dry-run"]);
            assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
            let text = dry.stderr_text();
            let would = format!("would {verb} the pass north (ID 7), in the name of {who};");
            assert!(text.contains(&would), "{text}");
            let request = match verb {
                "renew" => Expect::post("/passes/7").json(json!({"updated_by": who})),
                _ => Expect::delete("/passes/north").query("updated_by", &*who),
            };
            world.expect(request, 200, json!({}));
            let done = run(&["--force"]);
            assert_eq!(done.code(), Some(0), "{}", done.stderr_text());
        }
    }
    world.done();
}

#[test]
fn the_question_says_who_makes_the_change() {
    let world = World::new(1);
    list(&world, 2, &[pass("7", "north")]);
    let words = format!("{PASS} delete 7 --updated-by mara@example.com");
    let run = world.answer(&args(&words, &[]), "n\n");
    assert_eq!(run.code(), Some(1));
    let shown = run.stdout_text();
    let question = "Delete the pass north (ID 7), in the name of mara@example.com?";
    assert!(shown.contains(question), "{shown}");
    world.done();
}

#[test]
fn a_blank_name_for_who_makes_the_change_sends_nothing() {
    let world = World::new(0);
    for words in ["create --name north", "renew 7", "delete 7 --force"] {
        for who in ["", " ", "mara ", "ma\nra"] {
            let words = format!("{PASS} {words}");
            let error = failure(&world.run(&args(&words, &["--updated-by", who])), 2);
            assert!(
                error.contains("`--updated-by` must not be empty"),
                "{error}"
            );
        }
    }
    world.done();
}

/// The call takes the name, so the service could take the other one.
#[test]
fn an_item_with_a_shared_name_is_not_deleted_by_name() {
    let world = World::new(3);
    list(&world, 5, &[pass("7", "north"), pass("8", "north")]);
    for more in [["7", "--force"], ["7", "--dry-run"]] {
        let error = failure(&world.run(&args(PASS, &["delete", more[0], more[1]])), 1);
        assert!(error.contains("2 passes have that name"), "{error}");
        assert!(error.contains("nothing was deleted"), "{error}");
    }
    let error = failure(&world.run(&args(PASS, &["delete", "north", "--force"])), 1);
    assert!(error.contains("2 items match"), "{error}");
    world.done();
}

/// A service may take an empty name for any name.
#[test]
fn an_item_without_a_name_is_not_deleted_by_name() {
    for nameless in [pass("7", ""), json!({"id": "7"})] {
        let world = World::new(1);
        list(&world, 1, &[nameless]);
        let error = failure(&world.run(&args(PASS, &["delete", "7", "--force"])), 1);
        assert!(error.contains("the pass has no name"), "{error}");
        world.done();
    }
}

/// What a new item does is more than its name, so a plan says it before and after.
#[test]
fn a_new_item_says_what_it_will_do() {
    let world = World::new(1);
    let words = args(PASS, &["create", "--name", "north"]);
    let dry = world.run(&[&words[..], &["--dry-run"]].concat());
    let expected = "dry run: would create the pass north, which opens every door; nothing changed";
    assert!(
        dry.stderr_text().contains(expected),
        "{}",
        dry.stderr_text()
    );
    world.expect(Expect::post("/passes").any_body(), 200, pass("7", "north"));
    let made = world.run(&words).stderr_text().into_owned();
    let expected = "created the pass north, which opens every door";
    assert!(made.contains(expected), "{made}");
    world.done();
}
