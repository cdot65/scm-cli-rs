//! An ID that is another one after every change, and what is said with a change and after a deletion.

use super::*;

fn guard(id: &str, name: &str, note: &str) -> Value {
    json!({"id": id, "name": name, "rules": [{"deny": "all"}], "note": note})
}

/// What a change or `create` sends of it.
fn body(name: &str, note: &str) -> Value {
    json!({"name": name, "rules": [{"deny": "all"}], "note": note})
}

fn there(world: &World, guards: &[Value]) {
    world.expect(Expect::get("/guards"), 200, json!(guards));
}

const REPLACE: &str = "airs guards replace gate --output json --file -";
const IMPORT: &str = "airs guards import --output json --file -";
const NOTE: &str = "a change forgets who was let in";

#[test]
fn a_file_with_an_older_id_is_for_the_same_item() {
    let world = World::new(1);
    there(&world, &[guard("8", "gate", "now")]);
    let put = Expect::put("/guards/8").json(body("gate", "before"));
    world.expect(put, 200, guard("9", "gate", "before"));
    let file = guard("7", "gate", "before").to_string();
    let run = world.run_with(&args(REPLACE, &[]), &file);
    assert_eq!(data(&run)["id"], "9");
    let status = run.stderr_text();
    assert!(
        status.contains("replaced the guard gate (ID 8); its ID is now 9"),
        "{status}"
    );
    assert!(status.contains(NOTE), "{status}");
    world.done();
}

/// The item is there under an ID that nobody was told, so the old one is not shown as if it were good.
#[test]
fn an_answer_without_the_new_id_shows_none() {
    let world = World::new(2);
    let gate = [guard("8", "gate", "now")];
    there(&world, &gate);
    let put = || Expect::put("/guards/8").json(body("gate", "then"));
    world.expect(put(), 200, json!({}));
    let update = args("airs guards update gate --note then --output json", &[]);
    let run = world.run(&update);
    assert_eq!(data(&run), body("gate", "then"));
    let expected = "the service did not say its new ID";
    assert!(
        run.stderr_text().contains(expected),
        "{}",
        run.stderr_text()
    );

    there(&world, &gate);
    world.expect(put(), 200, json!({}));
    let file = body("gate", "then").to_string();
    let report = data(&world.run_with(&args(IMPORT, &[]), &file));
    assert_eq!(report[0]["detail"], expected);
    world.done();
}

#[test]
fn an_import_goes_by_the_name_whatever_the_id_is() {
    let world = World::new(1);
    there(&world, &[guard("1", "gate", "a"), guard("2", "door", "a")]);
    world.expect(
        Expect::put("/guards/1").json(body("gate", "b")),
        200,
        guard("3", "gate", "b"),
    );
    // It has the ID of another guard now, or had it once: nobody can tell.
    world.expect(
        Expect::post("/guards").json(body("window", "b")),
        200,
        guard("4", "window", "b"),
    );
    let file = json!([
        guard("2", "gate", "b"),
        guard("9", "door", "a"),
        guard("1", "window", "b"),
    ]);
    let run = world.run_with(&args(IMPORT, &[]), &file.to_string());
    let expected = json!([
        {"item": "gate", "result": "updated", "detail": "its ID is now 3"},
        {"item": "door", "result": "unchanged", "detail": null},
        {"item": "window", "result": "created", "detail": null},
    ]);
    assert_eq!(data(&run), expected);
    world.done();
}

#[test]
fn an_id_in_a_file_does_not_tell_two_of_one_name_apart() {
    let world = World::new(1);
    there(&world, &[guard("1", "gate", "a"), guard("2", "gate", "b")]);
    let file = guard("2", "gate", "c").to_string();
    let run = world.run_with(&args(IMPORT, &[]), &file);
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    let shown = run.stdout_text();
    assert!(
        shown.contains("its ID in a file does not say which"),
        "{shown}"
    );
    world.done();

    let world = World::new(0);
    let file = json!([guard("1", "gate", "a"), guard("2", "gate", "b")]);
    let run = world.run_with(&args(IMPORT, &[]), &file.to_string());
    let error = failure(&run, 1);
    assert!(
        error.contains(
            "another item in the file has the same name, and an ID in a file does not tell them apart, \
             because it changes"
        ),
        "{error}"
    );
    world.done();
}

/// It is about a change, so it is not said when there is none, and once for the whole file.
#[test]
fn what_to_know_about_a_change_is_said_with_each_and_in_help() {
    let world = World::new(3);
    let guards = [guard("1", "gate", "a"), guard("2", "door", "a")];
    let file = |note| json!([guard("1", "gate", note), guard("2", "door", note)]).to_string();
    let import = args(IMPORT, &["--dry-run"]);
    there(&world, &guards);
    let run = world.run_with(&import, &file("b"));
    assert_eq!(run.stderr_text().matches(NOTE).count(), 1);
    there(&world, &guards);
    let run = world.run_with(&import, &file("a"));
    assert_eq!(run.stderr_text().matches(NOTE).count(), 0);
    there(&world, &guards);
    let update = args("airs guards update gate --note b --dry-run", &[]);
    assert!(world.run(&update).stderr_text().contains(NOTE));
    for verb in ["update", "replace", "import"] {
        let help = world.run(&["airs", "guards", verb, "--help"]);
        assert!(help.stdout_text().contains(NOTE), "{verb}");
    }
    let help = world.run(&["airs", "guards", "delete", "--help"]);
    let note = "Another guard may take its place.";
    assert!(help.stdout_text().contains(note), "{}", help.stdout_text());
    world.done();
}

#[test]
fn a_name_is_recommended_for_an_item_whose_id_changes() {
    let world = World::new(1);
    let help = world.run(&args("airs guards get --help", &[]));
    let expected =
        "The ID changes with every change to the item, so its name is the better choice.";
    assert!(
        help.stdout_text().contains(expected),
        "{}",
        help.stdout_text()
    );
    there(&world, &[guard("8", "gate", "a")]);
    let error = failure(&world.run(&args("airs guards get 7", &[])), 1);
    let expected = "there is no guard with that name or ID; the ID changes with every change to the item, \
                    so its name is the better choice";
    assert!(error.contains(expected), "{error}");
    world.done();
}

#[test]
fn what_is_left_after_a_deletion_is_looked_up_and_said() {
    let delete = |left: &dyn Fn(&World)| {
        let world = World::new(2);
        there(&world, &[guard("8", "gate", "a")]);
        world.expect_empty(Expect::delete("/guards/8"));
        left(&world);
        let run = world.run(&args("airs guards delete gate --force", &[]));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let status = run.stderr_text().into_owned();
        assert!(status.contains("deleted the guard gate (ID 8)"), "{status}");
        world.done();
        status
    };
    let status = delete(&|world| there(world, &[guard("5", "gate", "a")]));
    assert!(status.contains("the guard 5 takes its place"), "{status}");
    let status = delete(&|world| there(world, &[]));
    assert!(!status.contains("place"), "{status}");
    let status = delete(&|world| world.expect(Expect::get("/guards"), 400, json!({})));
    let expected = "what is there now is not known: the service returned an error (HTTP 400)";
    assert!(status.contains(expected), "{status}");
}

/// Its flags could never give what it needs, so there are none.
#[test]
fn what_only_a_file_can_give_makes_the_file_required() {
    let world = World::new(0);
    let help = world.run(&args("airs guards create --help", &[]));
    let help = help.stdout_text();
    assert!(help.contains("--file <PATH>"), "{help}");
    assert!(
        !help.contains("--name") && !help.contains("--note"),
        "{help}"
    );
    let error = failure(&world.run(&args("airs guards create", &[])), 2);
    assert!(error.contains("--file"), "{error}");
    world.done();
}
