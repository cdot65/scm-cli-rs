//! `setup folders`: a tree by the names of the parents, in whose list a firewall is an entry too.

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, page, sent, whole};

pub(crate) const PATH: &str = "/config/setup/v1/folders";

fn folder(number: usize, name: &str, parent: &str) -> Value {
    json!({"id": id(number), "name": name, "parent": parent, "type": "container"})
}

/// All > Texas > Austin, and All > Ohio. In Texas is a firewall too.
pub(crate) fn tree() -> Vec<Value> {
    let mut firewall = folder(5, "fw-1", "Texas");
    firewall["type"] = "on-prem".into();
    firewall["serial_number"] = "000000000001".into();
    vec![
        folder(1, "All", ""),
        folder(2, "Texas", "All"),
        folder(3, "Austin", "Texas"),
        folder(4, "Ohio", "All"),
        firewall,
    ]
}

fn one(number: usize) -> Expect {
    Expect::get(format!("{PATH}/{}", id(number)))
}

fn put(number: usize, body: Value) -> Expect {
    Expect::put(format!("{PATH}/{}", id(number))).json(body)
}

fn delete(number: usize) -> Expect {
    Expect::delete(format!("{PATH}/{}", id(number)))
}

impl World {
    /// Expects the search for the folder with this number.
    fn find(&self, number: usize) {
        let there = &tree()[number - 1];
        let name = there["name"].as_str().unwrap_or_default();
        self.expect(whole(PATH, "200").query("name", name), there.clone());
    }

    /// The same, and that it is read again for a change.
    fn read(&self, number: usize) {
        self.find(number);
        self.expect(one(number), tree()[number - 1].clone());
    }

    /// Expects that all folders are read.
    fn read_all(&self) {
        self.expect(whole(PATH, "200"), page(0, &tree(), 5));
    }
}

/// The report of an import, whatever came of it.
fn report(run: &Run) -> Vec<(String, String)> {
    let rows: Vec<Value> =
        serde_json::from_slice(run.stdout()).unwrap_or_else(|_| panic!("{}", run.stderr_text()));
    let text = |row: &Value, key: &str| row[key].as_str().unwrap_or_default().to_owned();
    rows.iter()
        .map(|row| (text(row, "item"), text(row, "result")))
        .collect()
}

#[test]
fn both_domains_list_create_move_and_delete_a_folder() {
    let world = done(World::new(2 * 6));
    for domain in DOMAINS {
        let run = |words: &str| world.run(&format!("{domain} setup folders {words} --output json"));

        world.expect(whole(PATH, "100"), page(0, &tree(), 5));
        assert_eq!(data(&run("list")), Value::from(tree()), "{domain}");

        let new = json!({
            "id": id(9), "name": "Dallas", "parent": "Texas", "display_name": "DFW",
            "description": "North", "labels": ["branch", "big"],
        });
        world.read_all();
        world.expect(Expect::post(PATH).json(sent(&new)), new.clone());
        let created = run(
            "create --name Dallas --parent Texas --display-name DFW --description North \
             --label branch --label big",
        );
        assert_eq!(data(&created), new, "{domain}");

        let mut moved = tree()[2].clone();
        moved["parent"] = "Ohio".into();
        world.read(3);
        world.read_all();
        world.expect(put(3, sent(&moved)), moved.clone());
        let updated = run("update Austin --parent Ohio");
        assert_eq!(data(&updated), moved, "{domain}");
        let said = updated.stderr_text();
        assert!(said.contains("moves the folder"), "{said}");

        // Another field needs no look at the other folders.
        let mut other = tree()[0].clone();
        other["description"] = "Everything".into();
        world.read(1);
        world.expect(put(1, sent(&other)), other.clone());
        let described = run("update All --description Everything");
        assert_eq!(data(&described), other, "{domain}");
        let said = described.stderr_text();
        assert!(!said.contains("moves the folder"), "{said}");

        world.find(3);
        world.expect(delete(3), json!({}));
        world.expect_status(one(3), 404, json!({}));
        let deleted = run("delete Austin --force");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());

        for run in [created, updated, described, deleted] {
            let said = run.stderr_text();
            assert!(said.ends_with(NOT_LIVE), "{domain}: {said}");
        }
    }
    world.done();
}

/// The service has an empty `parent` for the folder at the top, and so does its export.
#[test]
fn replace_takes_an_empty_parent_only_if_the_folder_has_it_already() {
    let world = done(World::new(4));
    world.read(1);
    let export = world.run("firewalls setup folders export All");
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    let file = format!("{}\ndescription: Everything\n", export.stdout_text());

    let replace = "firewalls setup folders replace All --file - --output json";
    let mut changed = tree()[0].clone();
    changed["description"] = "Everything".into();
    world.read(1);
    assert_eq!(
        data(&world.run_with(&format!("{replace} --dry-run"), &file)),
        changed
    );
    world.read(1);
    world.expect(put(1, sent(&changed)), changed.clone());
    assert_eq!(data(&world.run_with(replace, &file)), changed);

    world.read(3);
    let replace = "firewalls setup folders replace Austin --file -";
    let error = failure(&world.run_with(replace, "{name: Austin, parent: ''}"), 1);
    assert!(error.contains("`parent` must not be empty"), "{error}");
    world.done();
}

#[test]
fn replace_and_import_say_that_a_new_parent_moves_the_folder() {
    let world = done(World::new(4));
    let mut moved = tree()[2].clone();
    moved["parent"] = "Ohio".into();
    let file = moved.to_string();
    for more in ["", " --dry-run"] {
        world.read(3);
        world.read_all();
        if more.is_empty() {
            world.expect(put(3, sent(&moved)), moved.clone());
        }
        let words = format!("sase setup folders replace Austin --file -{more}");
        let run = world.run_with(&words, &file);
        let said = run.stderr_text();
        assert_eq!(run.code(), Some(0), "{said}");
        assert!(said.contains("moves the folder"), "{more}: {said}");

        world.read_all();
        world.expect(one(3), tree()[2].clone());
        if more.is_empty() {
            world.expect(put(3, sent(&moved)), moved.clone());
        }
        let words = format!("sase setup folders import --file - --output json{more}");
        let rows = data(&world.run_with(&words, &file));
        let detail = rows[0]["detail"].as_str().unwrap_or_default();
        assert!(detail.contains("moves the folder"), "{more}: {rows}");
    }
    world.done();
}

/// `children` is what the service finds below. To send an old copy back could move something.
#[test]
fn a_change_keeps_what_scm_does_not_know_and_sends_no_children() {
    let mut there = tree()[1].clone();
    there["snippets"] = json!(["dns", "web"]);
    there["cluster_folder"] = false.into();
    there["not_known_to_scm"] = json!([1, {"deep": true}]);
    let mut changed = there.clone();
    changed["description"] = "South".into();
    there["children"] = json!([folder(3, "Austin", "Texas")]);

    let world = done(World::new(1));
    world.expect(one(2), there.clone());
    world.expect(whole(PATH, "200").query("name", id(2)), page(0, &[], 0));
    world.expect(put(2, sent(&changed)), changed.clone());
    let words = format!(
        "firewalls setup folders update {} --description South --output json",
        id(2)
    );
    assert_eq!(data(&world.run(&words)), changed);
    world.done();
}

#[test]
fn every_change_refuses_an_entry_that_is_a_firewall() {
    let world = done(World::new(1 + 2 * 5));
    world.read(5);
    let get = world.run("sase setup folders get fw-1 --output json");
    assert_eq!(data(&get), tree()[4]);

    for more in ["", " --dry-run"] {
        for (words, stdin) in [
            ("update fw-1 --parent Ohio", ""),
            ("update fw-1 --description x", ""),
            ("replace fw-1 --file -", "{name: fw-1, parent: Texas}"),
            ("delete fw-1 --force", ""),
        ] {
            if words.starts_with("delete") {
                world.find(5);
            } else {
                world.read(5);
            }
            let run = world.run_with(&format!("sase setup folders {words}{more}"), stdin);
            let error = failure(&run, 1);
            assert!(error.contains("is a firewall"), "{words}{more}: {error}");
            assert!(!error.contains("made itself"), "{words}{more}: {error}");
        }
        world.read_all();
        let import = format!("sase setup folders import --file - --output json{more}");
        // The first differs, and the second would be a new one.
        let file = "[{name: fw-1, parent: Ohio}, {name: fw-2, parent: Ohio, type: on-prem}]";
        let run = world.run_with(&import, file);
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let failed = ["fw-1", "fw-2"].map(|name| (name.to_owned(), "failed".to_owned()));
        assert_eq!(report(&run), failed);
        assert_eq!(run.stdout_text().matches("is a firewall").count(), 2);
    }
    world.done();
}

#[test]
fn no_file_makes_a_firewall_or_turns_a_folder_into_one() {
    let world = done(World::new(3));
    let signs = [
        "type: on-prem",
        "serial_number: '000000000001'",
        "model: PA-VM",
    ];
    for firewall in signs {
        let create = "firewalls setup folders create --file -";
        let file = format!("{{name: fw-2, parent: Texas, {firewall}}}");
        let error = failure(&world.run_with(create, &file), 1);
        assert!(error.contains("a firewall"), "{error}");

        world.read(3);
        let replace = "firewalls setup folders replace Austin --file -";
        let file = format!("{{name: Austin, parent: Texas, {firewall}}}");
        let error = failure(&world.run_with(replace, &file), 1);
        assert!(error.contains("a firewall"), "{error}");
    }
    world.done();
}

/// `type` is optional in the vendor's specification, which gives a model only to a firewall.
#[test]
fn an_entry_with_only_a_model_is_a_firewall() {
    let mut there = tree()[2].clone();
    there["model"] = "PA-VM".into();
    there.as_object_mut().map(|fields| fields.remove("type"));
    let world = done(World::new(1));
    world.expect(whole(PATH, "200").query("name", "Austin"), there.clone());
    world.expect(one(3), there);
    let error = failure(
        &world.run("sase setup folders update Austin --parent Ohio"),
        1,
    );
    assert!(error.contains("is a firewall"), "{error}");
    world.done();
}

/// A name in other capitals is another name.
#[test]
fn a_parent_that_is_no_folder_there_is_refused_before_anything_is_sent() {
    let cases = [
        ("Utah", "there is no folder with the name in `parent`"),
        ("texas", "there is no folder with the name in `parent`"),
        ("fw-1", "`parent` names a firewall"),
    ];
    let world = done(World::new(2 * 4 * cases.len()));
    for (parent, why) in cases {
        for more in ["", " --dry-run"] {
            let file = format!("{{name: Austin, parent: {parent}}}");
            for (words, reads) in [
                (format!("create --name Dallas --parent {parent}"), false),
                (format!("update Austin --parent {parent}"), true),
                ("replace Austin --file -".to_owned(), true),
                ("import --file -".to_owned(), false),
            ] {
                if reads {
                    world.read(3);
                }
                world.read_all();
                let run = world.run_with(&format!("firewalls setup folders {words}{more}"), &file);
                let error = failure(&run, 1);
                assert!(error.contains(why), "{words}{more}: {error}");
            }
        }
    }
    world.done();
}

#[test]
fn a_folder_needs_a_parent() {
    let world = done(World::new(1));
    let folders = "firewalls setup folders";
    let error = failure(&world.run(&format!("{folders} create --name Dallas")), 2);
    assert!(error.contains("--parent"), "{error}");
    let update = ["firewalls", "setup", "folders", "update", "Austin"];
    for parent in ["", " "] {
        let words = [&update[..], &["--parent", parent]].concat();
        let error = failure(&world.run_words(&words), 1);
        assert!(error.contains("`parent` must not be empty"), "{error}");
    }
    world.read_all();
    let import = format!("{folders} import --file -");
    let error = failure(&world.run_with(&import, "{name: Austin, parent: null}"), 1);
    assert!(error.contains("`parent`"), "{error}");
    world.done();
}

#[test]
fn a_folder_cannot_go_into_itself_or_below_itself() {
    let world = done(World::new(2 * 3 * 2));
    for parent in ["Texas", "Austin"] {
        for more in ["", " --dry-run"] {
            let file = format!("{{name: Texas, parent: {parent}}}");
            for (words, reads) in [
                (format!("update Texas --parent {parent}"), true),
                ("replace Texas --file -".to_owned(), true),
                ("import --file -".to_owned(), false),
            ] {
                if reads {
                    world.read(2);
                }
                world.read_all();
                let run = world.run_with(&format!("sase setup folders {words}{more}"), &file);
                let error = failure(&run, 1);
                let why = "cannot be below itself";
                assert!(error.contains(why), "{words}{more}: {error}");
            }
        }
    }
    world.done();
}

/// The second goes into the first, which is not there before the import.
#[test]
fn an_import_makes_a_folder_and_then_one_in_it() {
    let world = done(World::new(4));
    let import = "firewalls setup folders import --file - --output json";
    let file = "[{name: Utah, parent: All}, {name: Provo, parent: Utah}]";
    let result = |of: &str| ["Utah", "Provo"].map(|name| (name.to_owned(), of.to_owned()));

    world.read_all();
    let planned = world.run_with(&format!("{import} --dry-run"), file);
    assert_eq!(report(&planned), result("would create"));

    let utah = json!({"name": "Utah", "parent": "All"});
    let provo = json!({"name": "Provo", "parent": "Utah"});
    world.read_all();
    for (number, new) in [(6, &utah), (7, &provo)] {
        let mut made = new.clone();
        made["id"] = id(number).into();
        world.expect(Expect::post(PATH).json(new.clone()), made);
    }
    let run = world.run_with(import, file);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(report(&run), result("created"));

    // If the first cannot be made, the second is not sent.
    world.read_all();
    world.expect_status(Expect::post(PATH).json(utah), 409, json!({}));
    let run = world.run_with(import, file);
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    assert_eq!(report(&run), result("failed"));

    // The other way round, nothing at all is sent.
    world.read_all();
    let turned =
        "[{name: Dallas, parent: Texas}, {name: Provo, parent: Utah}, {name: Utah, parent: All}]";
    let error = failure(&world.run_with(import, turned), 1);
    for part in ["nothing was imported", "item 2", "before"] {
        assert!(error.contains(part), "{part}: {error}");
    }
    world.done();
}

/// A real tenant answered so for each new folder directly below `All`, and made one below `ngfw-shared`.
#[test]
fn the_error_for_a_new_folder_right_below_all_names_that_as_a_cause() {
    let world = done(World::new(3));
    let create = |parent: &str, status| {
        let new = json!({"name": "Utah", "parent": parent});
        world.read_all();
        world.expect_status(Expect::post(PATH).json(new), status, json!({}));
        let words = format!("sase setup folders create --name Utah --parent {parent}");
        failure(&world.run(&words), 1)
    };
    let error = create("All", 500);
    assert!(error.contains("may already have acted on it"), "{error}");
    assert!(
        error.contains("cause is a folder directly below `All`"),
        "{error}"
    );
    for (parent, status) in [("Texas", 500), ("All", 409)] {
        let error = create(parent, status);
        assert!(!error.contains("directly below"), "{error}");
    }
    world.done();
}

/// Its status is 500 too, but it was the connection that broke, so the next item would fail as well.
#[test]
fn an_import_stops_after_an_answer_that_breaks_off_also_below_all() {
    let world = done(World::new(1));
    world.read_all();
    let new = Expect::post(PATH).json(json!({"name": "Utah", "parent": "All"}));
    let broken = Reply::json(500, json!({}));
    let broken = broken
        .header("transfer-encoding", "chunked")
        .body("no chunk");
    world
        .fixture
        .expect(new.bearer(&world.tenant.access_token), broken);
    let run = world.run_with(
        "sase setup folders import --file - --output json",
        "[{name: Utah, parent: All}, {name: Dallas, parent: Texas}]",
    );
    let row = |name: &str, result: &str| (name.to_owned(), result.to_owned());
    assert_eq!(
        report(&run),
        [row("Utah", "failed"), row("Dallas", "not tried")]
    );
    assert!(!run.stdout_text().contains("directly below"));
    world.done();
}

#[test]
fn an_import_with_a_new_folder_without_a_parent_sends_nothing() {
    let world = done(World::new(2));
    let file = "[{name: Utah, parent: All}, {name: New}, {name: Sub, parent: New}]";
    for more in ["", " --dry-run"] {
        world.read_all();
        let words = format!("firewalls setup folders import --file -{more}");
        let error = failure(&world.run_with(&words, file), 1);
        for part in ["nothing was imported", "item 2: a folder needs a `parent`"] {
            assert!(error.contains(part), "{part}: {error}");
        }
    }
    world.done();
}

#[test]
fn an_export_leaves_out_the_firewalls_and_can_be_imported() {
    let world = done(World::new(3));
    let mut there = tree();
    there[1]["children"] = json!([tree()[2], tree()[4]]);
    world.expect(whole(PATH, "200"), page(0, &there, 5));
    let export = world.run("firewalls setup folders export");
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    let said = export.stderr_text();
    assert!(
        said.contains("left out 1 folder that is a firewall"),
        "{said}"
    );
    // The folder at the top has an empty `parent`, and its file can have that.
    assert!(!said.contains("does not take this file"), "{said}");
    let file = export.stdout_text();
    assert!(!file.contains("fw-1"), "{file}");
    assert!(!file.contains("children"), "{file}");

    world.expect(whole(PATH, "200"), page(0, &there, 5));
    let run = world.run_with(
        "firewalls setup folders import --file - --output json",
        &file,
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(
        report(&run).iter().all(|(_, result)| result == "unchanged"),
        "{}",
        run.stdout_text()
    );

    world.read(5);
    let error = failure(&world.run("firewalls setup folders export fw-1"), 1);
    assert!(error.contains("is a firewall"), "{error}");
    world.done();
}

/// A real tenant answered HTTP 200 for a folder with another one below it, and deleted nothing (2026-12-28).
#[test]
fn a_folder_that_is_still_there_was_not_deleted() {
    let world = done(World::new(2 * 4));
    for domain in DOMAINS {
        let words = format!("{domain} setup folders delete Texas --force");
        world.find(2);
        world.expect(delete(2), json!({}));
        world.expect(one(2), tree()[1].clone());
        let error = failure(&world.run(&words), 1);
        for part in ["nothing was deleted", "still there", "a folder below it"] {
            assert!(error.contains(part), "{domain}, {part}: {error}");
        }
        assert!(!error.contains("deleted the folder"), "{domain}: {error}");

        world.find(2);
        world.expect(delete(2), json!({}));
        world.expect_status(one(2), 400, json!({}));
        let error = failure(&world.run(&words), 1);
        for part in ["not known whether the folder is gone", "HTTP 400"] {
            assert!(error.contains(part), "{domain}, {part}: {error}");
        }
        assert!(!error.contains("nothing was deleted"), "{domain}: {error}");
    }
    world.done();
}

/// The service does not delete it then, so the question says that something is there.
#[test]
fn a_deletion_says_what_is_right_below() {
    let world = done(World::new(6));
    world.find(2);
    world.read_all();
    let run = world.run("firewalls setup folders delete Texas --dry-run");
    let said = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{said}");
    assert!(
        said.contains(
            "with 1 folder and 1 firewall right below it, and the service does not delete a folder"
        ),
        "{said}"
    );

    // Nobody has seen what the service does with only a firewall below it.
    let mut without_austin = tree();
    without_austin.remove(2);
    world.find(2);
    world.expect(whole(PATH, "200"), page(0, &without_austin, 4));
    let run = world.run("firewalls setup folders delete Texas --dry-run");
    let said = run.stderr_text();
    assert!(said.contains("with 1 firewall right below it"), "{said}");
    assert!(!said.contains("does not delete a folder"), "{said}");

    world.find(4);
    world.read_all();
    let run = world.run("firewalls setup folders delete Ohio --dry-run");
    assert!(
        !run.stderr_text().contains("below it"),
        "{}",
        run.stderr_text()
    );

    // The service can also say it in the folder itself, and names what is in the list too only once.
    let mut there = tree()[1].clone();
    there["children"] = json!([folder(3, "Austin", "Texas"), folder(8, "Waco", "Texas")]);
    world.expect(whole(PATH, "200").query("name", "Texas"), there);
    world.read_all();
    let run = world.run("firewalls setup folders delete Texas --dry-run");
    let said = run.stderr_text();
    assert!(said.contains("with 2 folders and 1 firewall"), "{said}");

    // An entry there need not say what it is.
    let mut there = tree()[1].clone();
    there["children"] = json!([{"id": id(5), "name": "fw-1"}, {"id": id(3), "name": "Austin"}]);
    world.expect(whole(PATH, "200").query("name", "Texas"), there);
    world.read_all();
    let run = world.run("firewalls setup folders delete Texas --dry-run");
    let said = run.stderr_text();
    assert!(said.contains("with 1 folder and 1 firewall"), "{said}");

    // Without a terminal the question is an error, and nothing is deleted.
    world.find(2);
    world.read_all();
    failure(&world.run("firewalls setup folders delete Texas"), 1);
    world.done();
}

#[test]
fn a_part_of_prisma_access_is_never_deleted() {
    let mut there = tree()[3].clone();
    there["type"] = "cloud".into();
    let world = done(World::new(2));
    for more in ["--force", "--dry-run"] {
        world.expect(whole(PATH, "200").query("name", "Ohio"), there.clone());
        if more == "--dry-run" {
            world.read_all();
        }
        let run = world.run(&format!("sase setup folders delete Ohio {more}"));
        let error = failure(&run, 1);
        assert!(error.contains("a part of Prisma Access"), "{more}: {error}");
    }
    world.done();
}

#[test]
fn help_says_what_a_move_and_a_deletion_reach() {
    let world = done(World::new(0));
    for (verb, part) in [
        ("update", "inherit from the new place"),
        ("replace", "inherit from the new place"),
        ("import", "inherit from the new place"),
        (
            "delete",
            "does not delete a folder that has another one below it",
        ),
        ("create", "--parent"),
        ("create", "`ngfw-shared`"),
    ] {
        let help = world.run(&format!("sase setup folders {verb} --help"));
        let help = help.stdout_text().replace('\n', " ");
        assert!(help.contains(part), "{verb}: {help}");
        for flag in [
            "--type",
            "--model",
            "--serial-number",
            "--device-only",
            "--snippet",
        ] {
            assert!(!help.contains(flag), "{verb}: {help}");
        }
    }
    world.done();
}

/// A folder that is skipped stays where it is, so it is no reason to refuse the file.
#[test]
fn an_import_that_skips_what_is_there_takes_the_tree_as_it_is() {
    let world = done(World::new(2));
    let import = "firewalls setup folders import --file - --output json";
    // As a change, this would put Texas below a folder that comes only after it.
    let file = "[{name: Texas, parent: Utah}, {name: Utah, parent: Texas}]";
    world.read_all();
    let error = failure(&world.run_with(import, file), 1);
    assert!(error.contains("nothing was imported"), "{error}");

    world.read_all();
    let utah = json!({"name": "Utah", "parent": "Texas"});
    let mut made = utah.clone();
    made["id"] = id(6).into();
    world.expect(Expect::post(PATH).json(utah), made);
    let run = world.run_with(&format!("{import} --if-exists skip"), file);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let expected = [("Texas", "skipped"), ("Utah", "created")];
    assert_eq!(
        report(&run),
        expected.map(|(name, result)| (name.to_owned(), result.to_owned()))
    );
    world.done();
}
