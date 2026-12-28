//! A service that archives what is deleted: the item keeps its ID and name, and a field with a text says it.
//! `charts` are deleted like that. Their IDs have 24 hex digits, and one answer can be large.

use super::*;

const OLD: &str = "0123456789abcdef01234567";
const NEW: &str = "89abcdef0123456789abcdef";

fn chart(id: &str, state: &str) -> Value {
    json!({"id": id, "name": "coast", "state": state})
}

fn path(id: &str) -> String {
    format!("/charts/{id}")
}

fn expect_list(world: &World, charts: &[Value]) {
    world.expect(
        Expect::get("/charts"),
        200,
        json!({"data": charts, "total": charts.len()}),
    );
}

#[test]
fn an_id_of_24_hex_digits_needs_no_list() {
    let world = World::new(1);
    world.expect(Expect::get(path(OLD)), 200, chart(OLD, "active"));
    let run = world.run(&["airs", "charts", "get", OLD, "--output", "json"]);
    assert_eq!(data(&run), chart(OLD, "active"));
    world.done();
}

#[test]
fn a_deletion_is_said_to_archive_the_item() {
    let world = World::new(3);
    expect_list(&world, &[chart(NEW, "active")]);
    let run = world.run(&args("airs charts delete coast --dry-run", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let status = run.stderr_text();
    assert!(
        status.contains("dry run: would archive the chart"),
        "{status}"
    );

    expect_list(&world, &[chart(NEW, "active")]);
    world.expect_empty(Expect::delete(path(NEW)));
    let run = world.run(&args("airs charts delete coast --force", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let status = run.stderr_text();
    assert!(status.contains("archived the chart"), "{status}");
    assert!(
        status.contains("the service still shows it by its ID"),
        "{status}"
    );
    let help = world.run(&["airs", "charts", "delete", "--help"]);
    let help = help.stdout_text();
    assert!(help.contains("archives the chart"), "{help}");
    world.done();
}

#[test]
fn an_archived_item_is_shown_with_a_word_and_not_changed_or_deleted_again() {
    let world = World::new(1);
    world.expect(Expect::get(path(OLD)), 200, chart(OLD, "deleted"));
    let run = world.run(&["airs", "charts", "get", OLD, "--output", "json"]);
    assert_eq!(data(&run), chart(OLD, "deleted"));
    assert!(run.stderr_text().contains("is marked as deleted"));
    world.done();

    // By its ID, and by its name if the list still has it.
    for by_name in [false, true] {
        for (verb, more) in [
            ("update", &["--name", "shore"][..]),
            ("delete", &["--force"]),
        ] {
            let world = World::new(1);
            if by_name {
                expect_list(&world, &[chart(OLD, "deleted")]);
            }
            // A change reads the whole item, and a deletion does not.
            if !by_name || verb == "update" {
                world.expect(Expect::get(path(OLD)), 200, chart(OLD, "deleted"));
            }
            let typed = if by_name { "coast" } else { OLD };
            let run = world.run(&[&["airs", "charts", verb, typed], more].concat());
            let error = failure(&run, 1);
            assert!(error.contains("nothing changed"), "{verb}: {error}");
            assert!(error.contains("is marked as deleted"), "{verb}: {error}");
            world.done();
        }
    }
}

#[test]
fn a_name_means_the_item_that_is_not_archived() {
    let world = World::new(2);
    expect_list(&world, &[chart(OLD, "deleted"), chart(NEW, "active")]);
    world.expect_empty(Expect::delete(path(NEW)));
    let run = world.run(&args("airs charts delete coast --force", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn an_export_leaves_out_what_is_archived() {
    let world = World::new(1);
    expect_list(&world, &[chart(OLD, "deleted"), chart(NEW, "active")]);
    let run = world.run(&args("airs charts export --output json", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let text = run.stdout_text();
    assert!(text.contains(NEW) && !text.contains(OLD), "{text}");
    let status = run.stderr_text();
    assert!(
        status.contains("left out 1 chart that is marked as deleted"),
        "{status}"
    );
    world.done();
}

#[test]
fn an_import_makes_a_new_item_in_the_place_of_an_archived_one() {
    let world = World::new(1);
    expect_list(&world, &[chart(OLD, "deleted")]);
    let body = json!({"name": "coast"});
    world.expect(
        Expect::post("/charts").json(body),
        200,
        chart(NEW, "active"),
    );
    let file = world.file("charts.yaml", "- name: coast\n");
    let run = world.run(&args("airs charts import --output json --file", &[&file]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(
        run.stdout_text().contains("created"),
        "{}",
        run.stdout_text()
    );
    world.done();
}

/// The SDK stops at 8 MiB unless the resource says that an answer can have more.
#[test]
fn an_answer_can_be_larger_than_usual_where_the_resource_says_so() {
    let world = World::new(1);
    let mut large = chart(NEW, "active");
    large["note"] = "x".repeat(9 << 20).into();
    world.expect(Expect::get(path(NEW)), 200, large);
    let run = world.run(&["airs", "charts", "get", NEW]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}
