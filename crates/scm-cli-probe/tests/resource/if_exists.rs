//! `import --if-exists`: what becomes of an item that is there already.

use super::*;

const IMPORT: &str = "firewalls objects addresses import --output json --file -";
const STAMPS: &str = "airs stamps import --output json --file -";
const SKIP: [&str; 2] = ["--if-exists", "skip"];
const FAIL: [&str; 2] = ["--if-exists", "fail"];
const DRY: [&[&str]; 2] = [&[], &["--dry-run"]];

const FILE: &str = "
- {name: new, fqdn: a.example}
- {name: old, fqdn: b.example}
- {name: same, ip_netmask: 192.0.2.1/32}
";

fn there(world: &World, items: &[Value]) {
    world.expect(page_of_texas(0, 3), 200, page(items.to_vec(), items.len()));
}

fn creates(world: &World, name: &str) {
    let body = json!({
        "name": name, "folder": "Texas", "fqdn": "a.example", "ip_netmask": null, "tag": null, "owner": null,
    });
    let post = Expect::post("/addresses").json(body);
    world.expect(post, 201, address(9, name));
}

fn results(run: &Run) -> Vec<[String; 2]> {
    let report: Vec<Value> = serde_json::from_slice(run.stdout())
        .unwrap_or_else(|error| panic!("{error}: {}", run.stderr_text()));
    let text = |row: &Value, key: &str| row[key].as_str().unwrap_or("-").to_owned();
    let row = |row: &Value| ["item", "result"].map(|key| text(row, key));
    report.iter().map(row).collect()
}

/// Neither is read again nor changed.
#[test]
fn skip_leaves_what_is_there_and_creates_the_rest() {
    for dry_run in DRY {
        let world = World::new(1);
        there(&world, &[address(1, "old"), address(2, "same")]);
        if dry_run.is_empty() {
            creates(&world, "new");
        }
        let words = [&args(IMPORT, &TEXAS)[..], &SKIP, dry_run].concat();
        let run = world.run_with(&words, FILE);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let new = if dry_run.is_empty() {
            "created"
        } else {
            "would create"
        };
        assert_eq!(
            results(&run),
            [["new", new], ["old", "skipped"], ["same", "skipped"]]
        );
        world.done();
    }
}

#[test]
fn update_is_what_happens_without_the_flag() {
    let mut told = Vec::new();
    for more in [&[][..], &["--if-exists", "update"]] {
        let world = World::new(1);
        there(&world, &[address(1, "old")]);
        let get = Expect::get(format!("/addresses/{}", uuid(1)));
        world.expect(get, 200, address(1, "old"));
        let put = Expect::put(format!("/addresses/{}", uuid(1))).any_body();
        world.expect(put, 200, address(1, "old"));
        let words = [&args(IMPORT, &TEXAS)[..], more].concat();
        let run = world.run_with(&words, "{name: old, fqdn: b.example}");
        assert_eq!(results(&run), [["old", "updated"]]);
        told.push((run.stdout().to_vec(), run.stderr_text().into_owned()));
        world.done();
    }
    assert_eq!(told[0], told[1]);
}

/// Nothing is sent for the new one either.
#[test]
fn fail_imports_nothing_if_one_is_there_and_names_each() {
    for dry_run in DRY {
        let world = World::new(1);
        there(&world, &[address(1, "old"), address(2, "same")]);
        let words = [&args(IMPORT, &TEXAS)[..], &FAIL, dry_run].concat();
        let error = failure(&world.run_with(&words, FILE), 1);
        for part in [
            "nothing was imported",
            "`--if-exists fail`",
            "item 2: the address old",
            "item 3: the address same",
            "in the folder Texas",
        ] {
            assert!(error.contains(part), "{part}: {error}");
        }
        assert!(!error.contains("item 1"), "{error}");
        world.done();
    }
}

#[test]
fn fail_creates_all_if_none_is_there() {
    let world = World::new(1);
    there(&world, &[address(1, "old")]);
    creates(&world, "new");
    let words = [&args(IMPORT, &TEXAS)[..], &FAIL].concat();
    let run = world.run_with(&words, "{name: new, fqdn: a.example}");
    assert_eq!(results(&run), [["new", "created"]]);
    world.done();
}

/// Only what lives in the container counts: the one that the file names, or the one of `--retarget`.
#[test]
fn an_item_counts_as_there_only_in_its_own_container() {
    let mut inherited = address(1, "old");
    inherited["folder"] = "All".into();
    for how in [SKIP, FAIL] {
        // The file names Ohio, where the item is, and the command puts it into Texas, which only inherits one.
        let world = World::new(1);
        there(&world, std::slice::from_ref(&inherited));
        creates(&world, "old");
        let words = [&args(IMPORT, &TEXAS)[..], &["--retarget"], &how].concat();
        let run = world.run_with(&words, "{name: old, folder: Ohio, fqdn: a.example}");
        assert_eq!(results(&run), [["old", "created"]]);
        world.done();
    }

    // Two containers in one file.
    let file =
        "[{name: old, folder: Texas, fqdn: a.example}, {name: old, folder: Ohio, fqdn: a.example}]";
    let world = World::new(2);
    let ohio = || {
        let request = Expect::get("/addresses").query("folder", "Ohio");
        let mut old = address(2, "old");
        old["folder"] = "Ohio".into();
        world.expect(
            request.query("offset", "0").query("limit", "3"),
            200,
            page([old], 1),
        );
    };
    there(&world, &[]);
    ohio();
    creates(&world, "old");
    let run = world.run_with(&args(IMPORT, &SKIP), file);
    assert_eq!(results(&run), [["old", "created"], ["old", "skipped"]]);
    there(&world, &[]);
    ohio();
    let error = failure(&world.run_with(&args(IMPORT, &FAIL), file), 1);
    assert!(error.contains("item 2: the address old"), "{error}");
    assert!(error.contains("in the folder Ohio"), "{error}");
    world.done();
}

#[test]
fn items_without_a_name_count_by_their_ids() {
    let file = "[{id: s1, color: blue}, {color: green}]";
    for dry_run in DRY {
        let world = World::new(2);
        let list = Expect::get("/stamps").times(2);
        world.expect(list, 200, json!([{"id": "s1", "color": "red"}]));
        if dry_run.is_empty() {
            let post = Expect::post("/stamps").json(json!({"color": "green"}));
            world.expect(post, 201, json!({"id": "s2", "color": "green"}));
        }
        let skip = [&args(STAMPS, &SKIP)[..], dry_run].concat();
        let rows = results(&world.run_with(&skip, file));
        let new = if dry_run.is_empty() {
            "created"
        } else {
            "would create"
        };
        assert_eq!(rows, [["s1", "skipped"], ["-", new]]);
        let fail = [&args(STAMPS, &FAIL)[..], dry_run].concat();
        let error = failure(&world.run_with(&fail, file), 1);
        assert!(error.contains("item 1: the stamp s1"), "{error}");
        assert!(!error.contains("item 2"), "{error}");
        world.done();
    }
}

/// `skipped` would say that it stays.
#[test]
fn skip_fails_for_an_item_that_is_marked_as_deleted() {
    for dry_run in DRY {
        let world = World::new(1);
        let there =
            json!([{"id": "s1", "color": "red", "gone": true}, {"id": "s2", "color": "red"}]);
        world.expect(Expect::get("/stamps"), 200, there);
        let words = [&args(STAMPS, &SKIP)[..], dry_run].concat();
        let run = world.run_with(&words, "[{id: s1, color: blue}, {id: s2, color: blue}]");
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        assert_eq!(results(&run), [["s1", "failed"], ["s2", "skipped"]]);
        let report = run.stdout_text();
        assert!(report.contains("is marked as deleted"), "{report}");
        world.done();
    }
}

/// As without the flag, `skip` does not guess which one the file means. `fail` need not know.
#[test]
fn a_name_that_several_have() {
    let world = World::new(3);
    let two = [address(1, "twice"), address(2, "twice")];
    there(&world, &two);
    let words = [&args(IMPORT, &TEXAS)[..], &SKIP].concat();
    let run = world.run_with(&words, "{name: twice, fqdn: b.example}");
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    assert_eq!(results(&run), [["twice", "failed"]]);

    there(&world, &two);
    let file = format!("{{name: twice, id: {}, fqdn: b.example}}", uuid(2));
    let run = world.run_with(&words, &file);
    assert_eq!(results(&run), [["twice", "skipped"]]);

    there(&world, &two);
    let words = [&args(IMPORT, &TEXAS)[..], &FAIL].concat();
    let error = failure(&world.run_with(&words, "{name: twice, fqdn: b.example}"), 1);
    assert!(error.contains("item 1: the address twice"), "{error}");
    world.done();
}

/// That item is there, although the file gives it another name.
#[test]
fn fail_also_counts_an_item_with_the_id_in_the_file() {
    let world = World::new(1);
    there(&world, &[address(1, "old")]);
    let words = [&args(IMPORT, &TEXAS)[..], &FAIL].concat();
    let file = format!(
        "[{{name: new, fqdn: a.example}}, {{name: other, id: {}, fqdn: a.example}}]",
        uuid(1)
    );
    let error = failure(&world.run_with(&words, &file), 1);
    assert!(error.contains("item 2: the address old"), "{error}");
    world.done();
}

/// The service refuses the name then. In no case is the item of somebody else read or changed.
#[test]
fn an_item_that_appears_after_the_look_is_not_overwritten() {
    for how in [SKIP, FAIL] {
        let world = World::new(1);
        there(&world, &[]);
        let post = Expect::post("/addresses").any_body();
        world.expect(post, 409, json!({"message": "the name is taken"}));
        let words = [&args(IMPORT, &TEXAS)[..], &how].concat();
        let run = world.run_with(&words, "{name: new, fqdn: a.example}");
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        assert_eq!(results(&run), [["new", "failed"]]);
        world.done();
    }
}

#[test]
fn only_an_import_that_can_create_has_it() {
    let world = World::new(0);
    for words in [
        "sase deployment settings import --file - --if-exists skip",
        "iam accounts import --file - --if-exists skip",
        "firewalls objects addresses create --folder Texas --file - --if-exists skip",
    ] {
        let error = failure(&world.run_with(&args(words, &[]), "{}"), 2);
        assert!(error.contains("unexpected argument"), "{words}: {error}");
    }
    let error = failure(
        &world.run_with(&args(IMPORT, &["--if-exists", "stop"]), ""),
        2,
    );
    for value in ["update", "skip", "fail"] {
        assert!(error.contains(value), "{error}");
    }
    world.done();
}
