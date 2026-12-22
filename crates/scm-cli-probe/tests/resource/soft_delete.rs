//! A service that takes a deletion only as a request, and marks the item as deleted. `shelves` are deleted
//! like that, and `gone` is their mark.

use super::*;

fn shelf(is_gone: bool) -> Value {
    json!({"id": uuid(1), "name": "maps", "gone": is_gone})
}

fn path() -> String {
    format!("/shelves/{}", uuid(1))
}

fn expect_list(world: &World, shelves: &[Value]) {
    let request = Expect::get("/shelves")
        .query("offset", "0")
        .query("limit", "2");
    world.expect(request, 200, page(shelves.to_vec(), shelves.len()));
}

/// Expects the lookup of the shelf by its ID, after the list has lost it.
fn expect_gone(world: &World) {
    world.expect(Expect::get(path()), 200, shelf(true));
    expect_list(world, &[]);
}

#[test]
fn a_deletion_is_only_said_to_be_requested() {
    let world = World::new(3);
    expect_list(&world, &[shelf(false)]);
    world.expect_empty(Expect::delete(path()));
    let run = world.run(&args("airs shelves delete maps --force", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(run.stdout_text(), "");
    let status = run.stderr_text();
    assert!(
        status.contains("requested the deletion of the shelf"),
        "{status}"
    );
    assert!(status.contains("may still show it by its ID"), "{status}");
    assert!(!status.contains("deleted"), "{status}");

    expect_list(&world, &[shelf(false)]);
    let run = world.run(&args("airs shelves delete maps --dry-run", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let status = run.stderr_text();
    let would = "dry run: would request the deletion of the shelf";
    assert!(status.contains(would), "{status}");
    assert!(status.contains("nothing changed"), "{status}");
    world.done();
}

#[test]
fn a_deletion_that_the_service_refuses_is_not_requested() {
    let world = World::new(2);
    expect_list(&world, &[shelf(false)]);
    world.expect(Expect::delete(path()), 409, json!({}));
    let error = failure(
        &world.run(&args("airs shelves delete maps --force", &[])),
        1,
    );
    assert!(!error.contains("requested"), "{error}");
    world.done();
}

#[test]
fn get_points_out_an_item_that_is_marked_as_deleted() {
    let world = World::new(2);
    let get = ["airs", "shelves", "get", &uuid(1), "--output", "json"];
    expect_gone(&world);
    let run = world.run(&get);
    assert_eq!(data(&run), shelf(true));
    let status = run.stderr_text();
    assert!(status.contains("is marked as deleted"), "{status}");
    assert!(status.contains("maps"), "{status}");

    world.expect(Expect::get(path()), 200, shelf(false));
    expect_list(&world, &[shelf(false)]);
    let run = world.run(&get);
    assert_eq!(data(&run), shelf(false));
    assert_eq!(run.stderr_text(), "");
    world.done();
}

/// The name finds it as it was in the list, and it is deleted before it is read by its ID.
#[test]
fn get_goes_by_the_last_answer() {
    let world = World::new(1);
    expect_list(&world, &[shelf(false)]);
    world.expect(Expect::get(path()), 200, shelf(true));
    let run = world.run(&args("airs shelves get maps", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stderr_text().contains("is marked as deleted"));
    world.done();
}

#[test]
fn an_item_that_is_marked_as_deleted_is_not_changed_or_deleted_again() {
    let id = uuid(1);
    for (verb, more) in [
        ("update", &["--name", "atlases"][..]),
        ("replace", &["--file", "-"]),
        ("delete", &["--force"]),
    ] {
        for dry in [&[][..], &["--dry-run"]] {
            let world = World::new(1);
            expect_gone(&world);
            let words = [&["airs", "shelves", verb, &id], more, dry].concat();
            let run = world.run_with(&words, "name: atlases");
            let error = failure(&run, 1);
            assert!(error.contains("is marked as deleted"), "{verb}: {error}");
            assert!(error.contains("nothing changed"), "{verb}: {error}");
            world.done();
        }
    }
}

#[test]
fn only_the_help_of_a_deletion_that_is_requested_says_so() {
    let world = World::new(0);
    for (resource, is_soft) in [("shelves", true), ("books", false)] {
        let help = world.run(&["airs", resource, "delete", "--help"]);
        let help = help.stdout_text();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        let note = "only marks the shelf as deleted";
        assert_eq!(help.contains(note), is_soft, "{help}");
    }
    world.done();
}
