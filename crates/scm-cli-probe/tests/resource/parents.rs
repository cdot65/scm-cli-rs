//! Items that belong to an item of another resource, a list that belongs to one item, and verbs that are
//! switched off. `books` are on a shelf, `findings` need their job only to be listed, and `lines` have
//! nothing but a list.

use super::*;

const LIST: &str = "airs books list --output json";

fn shelf(number: u32, name: &str) -> Value {
    json!({"id": uuid(number), "name": name})
}

fn page_of_shelves(offset: u32) -> Expect {
    Expect::get("/shelves")
        .query("offset", offset.to_string())
        .query("limit", "2")
}

/// Expects the lookup of a shelf by a name, in a service with these.
fn expect_shelves(world: &World, shelves: &[Value]) {
    let total = shelves.len();
    let pages = shelves.chunks(2).enumerate();
    for (index, items) in pages {
        let offset = u32::try_from(index * 2).unwrap_or_default();
        world.expect(page_of_shelves(offset), 200, page(items.to_vec(), total));
    }
    if shelves.is_empty() {
        world.expect(page_of_shelves(0), 200, page([], 0));
    }
}

/// Expects the lookup of the shelf 1 by its ID, which could also be the name of another.
fn expect_shelf(world: &World) {
    let path = format!("/shelves/{}", uuid(1));
    world.expect(Expect::get(path), 200, shelf(1, "maps"));
    expect_shelves(world, &[shelf(1, "maps")]);
}

fn three() -> [Value; 3] {
    [shelf(1, "maps"), shelf(2, "art"), shelf(3, "novels")]
}

/// The path of the books on a shelf.
fn books(number: u32) -> String {
    format!("/shelves/{}/books", uuid(number))
}

fn job(number: u32) -> Value {
    json!({"id": uuid(number), "name": "nightly"})
}

#[test]
fn a_parent_is_found_by_its_name_on_any_page() {
    let world = World::new(1);
    expect_shelves(&world, &three());
    let atlas = json!({"id": "7", "title": "atlas"});
    world.expect(Expect::get(books(3)), 200, json!([atlas]));
    let run = world.run(&args(LIST, &["--shelf", "novels"]));
    assert_eq!(data(&run), json!([atlas]));
    world.done();
}

#[test]
fn a_parent_is_found_by_its_id() {
    let world = World::new(1);
    expect_shelf(&world);
    world.expect(Expect::get(books(1)), 200, json!([]));
    assert_eq!(
        data(&world.run(&args(LIST, &["--shelf", &uuid(1)]))),
        json!([])
    );
    world.done();
}

#[test]
fn an_ambiguous_parent_lists_the_matches_with_their_ids() {
    let world = World::new(1);
    expect_shelves(
        &world,
        &[shelf(1, "maps"), shelf(2, "art"), shelf(3, "maps")],
    );
    let error = failure(&world.run(&args(LIST, &["--shelf", "maps"])), 1);
    let expected = format!(
        "`--shelf`: 2 items match, so give an ID that only one of them has: \
         the shelf maps (ID {}); the shelf maps (ID {})",
        uuid(1),
        uuid(3)
    );
    assert!(error.contains(&expected), "{error}");
    world.done();
}

#[test]
fn an_unknown_parent_is_named_by_its_kind_and_not_repeated() {
    let expected = "`--shelf`: there is no shelf with that name or ID";
    for command in [
        LIST,
        "airs books get 7",
        "airs books create --name atlas",
        "airs books create --name atlas --dry-run",
        "airs books update 7 --name atlas",
        "airs books delete 7 --force",
    ] {
        let world = World::new(1);
        expect_shelves(&world, &three());
        let error = failure(&world.run(&args(command, &["--shelf", "s3cret"])), 1);
        assert!(error.contains(expected), "{command}: {error}");
        assert!(!error.contains("s3cret"), "{command}: {error}");
        world.done();
    }
    // An ID that no shelf has could still be a name.
    let world = World::new(1);
    let path = format!("/shelves/{}", uuid(9));
    world.expect(Expect::get(path), 404, json!({}));
    expect_shelves(&world, &three());
    let error = failure(&world.run(&args(LIST, &["--shelf", &uuid(9)])), 1);
    assert!(error.contains(expected), "{error}");
    assert!(!error.contains(&uuid(9)), "{error}");
    world.done();
}

#[test]
fn a_lookup_that_is_refused_names_the_flag() {
    let world = World::new(1);
    world.expect(page_of_shelves(0), 404, json!({}));
    let error = failure(&world.run(&args(LIST, &["--shelf", "maps"])), 1);
    assert!(
        error.contains("`--shelf`: ") && error.contains("(HTTP 404)"),
        "{error}"
    );
    world.done();
}

#[test]
fn every_command_needs_the_parent() {
    let world = World::new(0);
    for command in [
        "list",
        "get 7",
        "create --name a",
        "update 7 --name a",
        "delete 7",
    ] {
        let run = world.run(&args(&format!("airs books {command}"), &[]));
        let error = failure(&run, 2);
        assert!(error.contains("`--shelf <NAME_OR_ID>`"), "{error}");
        let run = world.run(&args(&format!("airs books {command}"), &["--shelf", ""]));
        assert!(failure(&run, 2).contains("`--shelf <NAME_OR_ID>`"));
    }
    // A name finds only what the list of the parents has.
    for command in ["list", "create", "update"] {
        let help = world.run(&args(&format!("airs books {command} --help"), &[]));
        let expected = "Name or ID of the shelf; a name finds only shelves in use";
        assert!(help.stdout_text().contains(expected), "{command}");
    }
    // An ID finds every job.
    let help = world.run(&args("airs findings list --help", &[]));
    let shown = help.stdout_text().into_owned();
    assert!(shown.contains("ID of the job\n"), "{shown}");
    world.done();
}

/// The workspace is looked up once too, and before the parent, which is looked for in it.
#[test]
fn the_parent_is_looked_up_once_and_in_the_same_workspace() {
    let world = World::new(2);
    let workspace = json!({
        "id": uuid(5), "name": "web", "description": null, "scope_name": "billing",
        "is_default": false, "status": "active", "tsg_id": "1",
        "created_at": "2026-12-01T10:00:00Z", "updated_at": null, "created_by": "ops@example.test",
    });
    let by_name = Expect::get("/airs/workspace/v1/workspaces")
        .query("limit", "100")
        .query("offset", "0")
        .query("exact_name", "web");
    let answer = json!({"workspaces": [workspace], "total_count": 1, "limit": 100, "offset": 0});
    world.expect(by_name, 200, answer);
    let none = json!({"object": "list", "total": 0, "has_more": false, "data": []});
    world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, none);
    let in_web = |expect: Expect| expect.header("x-workspace", uuid(5));
    let answer = page([shelf(1, "maps")], 1);
    world.expect(in_web(page_of_shelves(0)), 200, answer);
    let atlas = json!({"id": "7", "title": "atlas"});
    world.expect(in_web(Expect::get(books(1))), 200, json!([atlas]));
    // The deletion after the question signs in again, but looks nothing up.
    world.expect_empty(in_web(Expect::delete(format!("{}/7", books(1)))));

    let delete = "airs books delete atlas --force --shelf maps --workspace web";
    let run = world.run(&args(delete, &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let requests = world.fixture.requests();
    let paths: Vec<&str> = requests.iter().map(|request| request.path()).collect();
    let lookups = ["/airs/workspace/v1/workspaces", "/ai_gw/v2/workspaces"];
    let expected = [&lookups[..], &["/shelves"]].concat();
    let found: Vec<&str> = paths
        .into_iter()
        .filter(|path| expected.contains(path))
        .collect();
    assert_eq!(found, expected);
    world.done();
}

#[test]
fn a_dry_run_finds_the_parent_and_changes_nothing() {
    for command in [
        "create --name atlas",
        "update 7 --name atlas",
        "delete 7 --force",
    ] {
        let world = World::new(1);
        expect_shelves(&world, &[shelf(1, "maps")]);
        if !command.starts_with("create") {
            let book = json!([{"id": "7", "title": "old"}]);
            world.expect(Expect::get(books(1)), 200, book);
        }
        let command = format!("airs books {command} --dry-run --shelf maps");
        let run = world.run(&args(&command, &[]));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(run.stderr_text().contains("nothing changed"), "{command}");
        world.done();
    }
}

/// The flag says where a new item goes, whatever the file says.
#[test]
fn a_file_from_another_parent_does_not_choose_it() {
    let world = World::new(1);
    expect_shelves(&world, &[shelf(1, "maps")]);
    let sent = json!({"title": "atlas", "shelf_id": uuid(1)});
    let answer = json!({"id": "7", "title": "atlas", "shelf_id": uuid(1)});
    world.expect(Expect::post(books(1)).json(sent), 201, answer.clone());
    let file = format!("title: atlas\nshelf_id: {}\n", uuid(2));
    let create = "airs books create --output json --shelf maps --file -";
    let run = world.run_with(&args(create, &[]), &file);
    assert_eq!(data(&run), answer);
    world.done();
}

const DOES_NOT_FIT: &str = "does not have the fields and types that the service takes";

/// Runs a command on the book 7 on the shelf 1 with this standard input.
fn on_book(world: &World, command: &str, file: &str) -> Run {
    expect_shelves(world, &[shelf(1, "maps")]);
    if !command.starts_with("create") {
        let book = json!([{"id": "7", "title": "old", "shelf_id": uuid(1)}]);
        world.expect(Expect::get(books(1)), 200, book);
    }
    let command = format!("airs books {command} --shelf maps --output json");
    world.run_with(&args(&command, &[]), file)
}

/// Only the types of `create` and `update` insist on it.
#[test]
fn a_body_gets_the_id_of_the_parent_where_its_type_needs_it() {
    let one = format!("{}/7", books(1));
    let file = format!("title: atlas\nshelf_id: {}\n", uuid(1));
    for (command, request, sent) in [
        (
            "create --name atlas",
            Expect::post(books(1)),
            json!({"title": "atlas", "shelf_id": uuid(1)}),
        ),
        (
            "update 7 --name atlas",
            Expect::patch(&*one),
            json!({"title": "atlas", "shelf_id": uuid(1)}),
        ),
        (
            "replace 7 --file -",
            Expect::put(&*one),
            json!({"title": "atlas", "pages": null}),
        ),
    ] {
        let world = World::new(1);
        let answer = json!({"id": "7", "title": "atlas", "shelf_id": uuid(1)});
        world.expect(request.json(sent), 200, answer.clone());
        assert_eq!(data(&on_book(&world, command, &file)), answer, "{command}");
        world.done();
    }
}

#[test]
fn a_dry_run_shows_the_parent_of_a_new_item() {
    let world = World::new(1);
    let run = on_book(&world, "create --name atlas --dry-run", "");
    assert_eq!(data(&run), json!({"title": "atlas", "shelf_id": uuid(1)}));
    world.done();
}

#[test]
fn a_dry_run_refuses_what_the_run_would() {
    for (command, file) in [
        ("create --file -", "title: atlas\npages: -1\n"),
        ("update 7 --pages=-1", ""),
        ("replace 7 --file -", "title: atlas\npages: -1\n"),
    ] {
        for more in ["", " --dry-run"] {
            let world = World::new(1);
            let run = on_book(&world, &format!("{command}{more}"), file);
            let error = failure(&run, 1);
            assert!(error.contains(DOES_NOT_FIT), "{command}{more}: {error}");
            world.done();
        }
    }
}

#[test]
fn items_with_a_parent_have_no_export_and_no_import() {
    let world = World::new(0);
    for verb in ["export", "import --file -"] {
        let run = world.run(&args(&format!("airs books {verb} --shelf maps"), &[]));
        assert!(failure(&run, 2).contains("unknown command"), "{verb}");
    }
    world.done();
}

#[test]
fn a_flag_that_ends_in_id_takes_no_name() {
    let world = World::new(1);
    let list = "airs findings list --output json --job-id";
    // Without a request, because it cannot be an ID. The job has this name.
    let error = failure(&world.run(&args(list, &["nightly"])), 1);
    let expected = "`--job-id`: there is no job with that ID";
    assert!(error.contains(expected), "{error}");
    assert!(!error.contains("nightly"), "{error}");

    world.expect(Expect::get(format!("/jobs/{}", uuid(9))), 404, json!({}));
    let error = failure(&world.run(&args(list, &[&uuid(9)])), 1);
    assert!(error.contains(expected), "{error}");
    assert!(!error.contains(&uuid(9)), "{error}");
    world.done();
}

#[test]
fn a_parent_can_say_that_a_list_may_not_have_everything() {
    let note = "the job is still running, so there may be more";
    for (state, says) in [("running", true), ("done", false)] {
        for (items, path) in [("findings", "findings"), ("lines", "lines")] {
            let world = World::new(1);
            let own = format!("/jobs/{}", uuid(1));
            let job = json!({"id": uuid(1), "state": state});
            world.expect(Expect::get(&*own), 200, job);
            world.expect(Expect::get(format!("{own}/{path}")), 200, json!([]));
            let words = format!("airs {items} list --output json --job-id");
            let run = world.run(&args(&words, &[&uuid(1)]));
            assert_eq!(data(&run), json!([]));
            assert_eq!(
                run.stderr_text().contains(note),
                says,
                "{}",
                run.stderr_text()
            );
            world.done();
        }
    }
}

#[test]
fn some_items_need_the_parent_only_to_be_listed() {
    let world = World::new(2);
    let finding = json!({"id": uuid(4), "text": "old"});
    let path = format!("/jobs/{}", uuid(1));
    world.expect(Expect::get(&*path), 200, job(1));
    let list = Expect::get(format!("{path}/findings"));
    world.expect(list, 200, json!([finding]));
    let list = "airs findings list --output json";
    let run = world.run(&args(list, &["--job-id", &uuid(1)]));
    assert_eq!(data(&run), json!([finding]));
    let error = failure(&world.run(&args(list, &[])), 2);
    assert!(error.contains("`--job-id <ID>`"), "{error}");

    let one = Expect::get(format!("/findings/{}", uuid(4)));
    world.expect(one, 200, finding.clone());
    let get = "airs findings get --output json";
    assert_eq!(data(&world.run(&args(get, &[&uuid(4)]))), finding);
    let run = world.run(&args(get, &[&uuid(4), "--job-id", &uuid(1)]));
    assert!(failure(&run, 2).contains("unexpected argument"));
    world.done();
}

// A list that belongs to one item.

fn loans(numbers: std::ops::RangeInclusive<u32>) -> Vec<Value> {
    let loan = |number| json!({"loan": number, "reader": format!("r{number}")});
    numbers.map(loan).collect()
}

fn page_of_loans(offset: u32, limit: u32) -> Expect {
    Expect::get(format!("/shelves/{}/loans", uuid(1)))
        .query("offset", offset.to_string())
        .query("limit", limit.to_string())
}

/// Runs `loans` for the shelf 1, which is read first.
fn list_loans(world: &World, more: &[&str]) -> Run {
    expect_shelf(world);
    let id = uuid(1);
    let words = [&["airs", "shelves", "loans", &id, "--output", "json"], more];
    world.run(&words.concat())
}

#[test]
fn a_list_of_one_item_is_read_page_by_page() {
    let world = World::new(1);
    expect_shelves(&world, &three());
    world.expect(page_of_loans(0, 2), 200, page(loans(1..=2), 3));
    world.expect(page_of_loans(2, 2), 200, page(loans(3..=3), 3));
    let run = world.run(&args("airs shelves loans maps", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let shown = run.stdout_text();
    // With columns of its own, and not those of a shelf.
    assert!(shown.contains("Reader") && shown.contains("r3"), "{shown}");
    assert!(!shown.contains("Name"), "{shown}");
    assert_eq!(run.stderr_text(), "");
    world.done();
}

#[test]
fn a_limit_ends_a_list_of_one_item_and_says_so() {
    let world = World::new(1);
    world.expect(page_of_loans(0, 1), 200, page(loans(1..=1), 3));
    let run = list_loans(&world, &["--limit", "1"]);
    assert_eq!(data(&run), json!(loans(1..=1)));
    let status = run.stderr_text().into_owned();
    assert!(status.contains("showing 1 items; there may be more"));
    world.done();

    let world = World::new(1);
    world.expect(page_of_loans(1, 2), 200, page(loans(2..=3), 3));
    let run = list_loans(&world, &["--offset", "1", "--all"]);
    assert_eq!(data(&run), json!(loans(2..=3)));
    world.done();

    let world = World::new(0);
    let words = "airs shelves loans maps --all --limit 3";
    failure(&world.run(&args(words, &[])), 2);
    world.done();
}

#[test]
fn a_part_of_a_list_of_one_item_is_an_error() {
    // It is the same loan, although it changed in the meantime.
    let mut again = loans(2..=3);
    again[0]["reader"] = "r9".into();
    // The list ends too early, an item came twice, and the total became smaller.
    for (second, total, expected) in [
        (vec![], 4, "before its own count of the items"),
        (again, 4, "fewer different items than it announced"),
        (loans(3..=3), 3, "became shorter while it was read"),
    ] {
        let world = World::new(1);
        world.expect(page_of_loans(0, 2), 200, page(loans(1..=2), 4));
        world.expect(page_of_loans(2, 2), 200, page(second, total));
        let error = failure(&list_loans(&world, &[]), 1);
        assert!(error.contains(expected), "{error}");
        world.done();
    }
}

#[test]
fn a_list_of_one_item_can_have_filters() {
    let world = World::new(1);
    for (offset, items) in [(0, loans(1..=2)), (2, loans(3..=3))] {
        let request = page_of_loans(offset, 2).query("state", "late");
        world.expect(request, 200, page(items, 3));
    }
    let run = list_loans(&world, &["--state", "late"]);
    assert_eq!(data(&run), json!(loans(1..=3)));
    world.done();

    let world = World::new(0);
    let run = world.run(&args("airs shelves loans maps --state", &[""]));
    assert!(failure(&run, 2).contains("`--state` needs a value"));
    world.done();
}

#[test]
fn a_secret_in_a_list_of_one_item_is_hidden() {
    let world = World::new(1);
    let loan = json!({"loan": 1, "reader": "r1 s3cret-key", "api_key": "s3cret-key"});
    world.expect(page_of_loans(0, 2), 200, page([loan], 1));
    let shown = data(&list_loans(&world, &[]));
    let hidden = json!([{"loan": 1, "reader": "r1 [redacted]", "api_key": "[redacted]"}]);
    assert_eq!(shown, hidden);
    world.done();
}

#[test]
fn a_list_of_an_unknown_item_is_an_error() {
    let world = World::new(1);
    expect_shelves(&world, &three());
    let run = world.run(&args("airs shelves loans s3cret", &[]));
    let error = failure(&run, 1);
    assert!(error.contains("there is no shelf with that name or ID"));
    assert!(!error.contains("s3cret"), "{error}");
    world.done();
}

// Verbs that are switched off.

#[test]
fn a_verb_that_is_switched_off_is_no_command() {
    let world = World::new(0);
    let id = uuid(1);
    for words in [
        "airs lines get 1 --job-id",
        "airs shelves export",
        "airs shelves import --file",
    ] {
        let run = world.run(&args(words, &[&id]));
        assert!(failure(&run, 2).contains("unknown command"), "{words}");
    }
    let help = |resource: &str| {
        let run = world.run(&["airs", resource, "--help"]);
        assert_eq!(run.code(), Some(0));
        run.stdout_text().into_owned()
    };
    let lines = help("lines");
    assert!(lines.contains("  list "), "{lines}");
    assert!(!lines.contains("  get "), "{lines}");
    let shelves = help("shelves");
    assert!(shelves.contains("  create "), "{shelves}");
    assert!(!shelves.contains("port"), "{shelves}");
    world.done();
}

#[test]
fn what_has_only_a_list_can_be_listed() {
    let world = World::new(1);
    let path = format!("/jobs/{}", uuid(1));
    world.expect(Expect::get(&*path), 200, job(1));
    let line = json!({"path": "a.bin"});
    world.expect(Expect::get(format!("{path}/lines")), 200, json!([line]));
    let list = "airs lines list --output json --job-id";
    assert_eq!(data(&world.run(&args(list, &[&uuid(1)]))), json!([line]));
    world.done();
}

/// Expects the lookup of the shelf 1 by its ID, after it was marked as deleted.
fn expect_gone(world: &World) {
    let mut gone = shelf(1, "maps");
    gone["gone"] = true.into();
    world.expect(Expect::get(format!("/shelves/{}", uuid(1))), 200, gone);
    expect_shelves(world, &[]);
}

/// Its items may still be there.
#[test]
fn a_parent_that_is_marked_as_deleted_is_pointed_out() {
    let atlas = json!({"id": "7", "title": "atlas"});
    for (words, answer) in [
        (LIST, json!([atlas])),
        ("airs books get 7 --output json", atlas.clone()),
    ] {
        let world = World::new(1);
        expect_gone(&world);
        world.expect(Expect::get(books(1)), 200, json!([atlas]));
        let run = world.run(&args(words, &["--shelf", &uuid(1)]));
        assert_eq!(data(&run), answer, "{words}");
        let status = run.stderr_text();
        assert!(
            status.contains("the shelf maps") && status.contains("is marked as deleted"),
            "{words}: {status}"
        );
        world.done();
    }
}

/// A change to what belongs to it may do nothing.
#[test]
fn nothing_is_changed_in_a_parent_that_is_marked_as_deleted() {
    let id = uuid(1);
    for words in [
        "airs books create --name atlas",
        "airs books update 7 --name atlas",
        "airs books delete 7 --force",
    ] {
        for more in [&["--quiet"][..], &["--dry-run"]] {
            let world = World::new(1);
            expect_gone(&world);
            let words = args(words, &[&["--shelf", id.as_str()], more].concat());
            let error = failure(&world.run(&words), 1);
            let expected = "`--shelf`: nothing changed: the shelf maps";
            assert!(error.contains(expected), "{words:?}: {error}");
            assert!(error.contains("is marked as deleted"), "{words:?}: {error}");
            world.done();
        }
    }
}

/// A book has an author or an editor.
#[test]
fn a_column_shows_the_field_that_an_item_has() {
    let world = World::new(3);
    let all = json!([
        {"id": "7", "title": "atlas", "author": {"name": "Imhof"}, "editor": null},
        {"id": "8", "title": "charts", "editor": {"name": "Tharp"}},
        {"id": "9", "title": "globes"},
    ]);
    let run = |words: &str| {
        expect_shelves(&world, &three());
        world.expect(Expect::get(books(1)), 200, all.clone());
        world.run(&args(words, &["--shelf", "maps"]))
    };
    let table = run("airs books list --output table");
    let table = table.stdout_text();
    let rows: Vec<Vec<&str>> = table
        .lines()
        .map(|row| row.split_whitespace().collect())
        .collect();
    assert_eq!(rows[0], ["Name", "ID", "By"]);
    assert_eq!(
        rows[1..],
        [
            ["atlas", "7", "Imhof"],
            ["charts", "8", "Tharp"],
            ["globes", "9", "-"]
        ]
    );
    assert_eq!(
        data(&run("airs books list --search tharp --output json")),
        json!([all[1]])
    );
    assert_eq!(data(&run(LIST)), all);
    world.done();
}
