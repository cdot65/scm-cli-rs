//! Items that live in a container: one that lives elsewhere, one that names none, and what every change ends with.

use super::*;

const WORDS: &str = "firewalls objects addresses";
const NOTE: &str = "A change waits for the next delivery.";
const FILE: &str = "{name: web, fqdn: a.example}";

fn one(number: u32) -> Expect {
    Expect::get(format!("/addresses/{}", uuid(number)))
}

/// The address `web`, which lives in `container`, such as `("snippet", "Shared")`, or names none.
fn web(container: Option<(&str, &str)>) -> Value {
    let mut item = address(1, "web");
    item["folder"].take();
    if let Some((kind, name)) = container {
        item[kind] = name.into();
    }
    item
}

/// Every way to change or take away the item, and what goes to standard input.
fn changes(item: &str) -> Vec<(Vec<String>, &'static str)> {
    let mut changes = Vec::new();
    for (verb, more, stdin) in [
        ("update", "--fqdn a.example", ""),
        ("replace", "--file -", FILE),
        ("delete", "--force", ""),
    ] {
        for dry_run in ["", " --dry-run"] {
            let words = format!("{WORDS} {verb} {item} {more}{dry_run}");
            changes.push((words.split(' ').map(str::to_owned).collect(), stdin));
        }
    }
    changes
}

fn run(world: &World, words: &[String], more: &[&str], stdin: &str) -> Run {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    world.run_with(&[&words, more].concat(), stdin)
}

#[test]
fn the_error_for_an_item_that_lives_elsewhere_says_where() {
    for (container, place) in [
        (("folder", "All"), "the folder All"),
        (("snippet", "Shared"), "the snippet Shared"),
        (("device", "fw-1"), "the device fw-1"),
    ] {
        let mut commands = changes("web");
        let get = format!("{WORDS} get web");
        commands.push((get.split(' ').map(str::to_owned).collect(), ""));
        let world = World::new(2 * commands.len());
        for (words, stdin) in &commands {
            // By its name, and then by its ID.
            world.expect(page_of_texas(0, 3), 200, page([web(Some(container))], 1));
            let error = failure(&run(&world, words, &TEXAS, stdin), 1);
            assert!(
                error.contains(&format!("there is one in {place}")),
                "{error}"
            );

            world.expect(one(1), 200, web(Some(container)));
            world.expect(page_of_texas(0, 3), 200, page([], 0));
            let mut words = words.clone();
            words[4] = uuid(1);
            let error = failure(&run(&world, &words, &TEXAS, stdin), 1);
            assert!(
                error.contains(&format!("there is one in {place}")),
                "{error}"
            );
        }
        world.done();
    }
}

#[test]
fn every_container_that_has_the_name_is_in_the_error() {
    let world = World::new(1);
    let items = [
        web(Some(("folder", "All"))),
        web(Some(("snippet", "Shared"))),
        web(Some(("folder", "All"))),
    ];
    // Without an ID they are not the same item.
    let items = items.into_iter().enumerate().map(|(index, mut item)| {
        item["id"] = uuid(index as u32 + 1).into();
        item
    });
    world.expect(page_of_texas(0, 3), 200, page(items, 3));
    let error = failure(
        &world.run(&args(WORDS, &["get", "web", "--folder", "Texas"])),
        1,
    );
    let expected = "there is one in the folder All and the snippet Shared";
    assert!(error.contains(expected), "{error}");
    world.done();
}

#[test]
fn an_item_that_names_no_container_is_shown_and_never_changed() {
    let mut blank = web(None);
    blank["folder"] = "".into();
    for item in [web(None), blank] {
        let commands = changes("web");
        let world = World::new(3 * commands.len() + 3);
        for (words, stdin) in &commands {
            let refused = |run: &Run| {
                let error = failure(run, 1);
                for part in [
                    "the address web",
                    "names no folder, snippet or device",
                    "itself",
                ] {
                    assert!(error.contains(part), "{words:?}: {error}");
                }
                assert!(!error.contains(NOTE), "{words:?}: {error}");
            };
            let is_whole = words[3] != "delete";
            world.expect(page_of_texas(0, 3), 200, page([item.clone()], 1));
            if is_whole {
                world.expect(one(1), 200, item.clone());
            }
            refused(&run(&world, words, &TEXAS, stdin));

            // By its ID, without a container and with one.
            let mut words = words.clone();
            words[4] = uuid(1);
            world.expect(one(1), 200, item.clone());
            refused(&run(&world, &words, &[], stdin));
            world.expect(one(1), 200, item.clone());
            world.expect(page_of_texas(0, 3), 200, page([], 0));
            refused(&run(&world, &words, &TEXAS, stdin));
        }

        world.expect(page_of_texas(0, 3), 200, page([item.clone()], 1));
        world.expect(one(1), 200, item.clone());
        let more = ["get", "web", "--folder", "Texas", "--output", "json"];
        assert_eq!(data(&world.run(&args(WORDS, &more))), item);
        world.expect(one(1), 200, item.clone());
        let id = uuid(1);
        assert_eq!(
            data(&world.run(&args(WORDS, &["get", &id, "--output", "json"]))),
            item
        );
        world.expect(page_of_texas(0, 3), 200, page([item.clone()], 1));
        let more = ["list", "--folder", "Texas", "--output", "json"];
        assert_eq!(data(&world.run(&args(WORDS, &more))), json!([item]));
        world.done();
    }
}

/// So the look at the list is not enough for a command that reads the item again.
#[test]
fn an_item_that_names_a_container_only_in_the_list_is_refused() {
    let mut commands = changes("web");
    commands.retain(|(words, _)| words[3] != "delete");
    let export = format!("{WORDS} export web");
    commands.push((export.split(' ').map(str::to_owned).collect(), ""));
    let world = World::new(commands.len());
    for (words, stdin) in &commands {
        let listed = web(Some(("folder", "Texas")));
        world.expect(page_of_texas(0, 3), 200, page([listed], 1));
        world.expect(one(1), 200, web(None));
        let error = failure(&run(&world, words, &TEXAS, stdin), 1);
        assert!(error.contains("names no folder"), "{words:?}: {error}");
    }
    world.done();
}

/// Without this, the error would only say that the ID is missing.
#[test]
fn an_item_with_neither_a_container_nor_an_id_is_refused_for_the_container() {
    let mut item = web(None);
    item["id"].take();
    let commands = changes("web");
    let world = World::new(commands.len());
    world.expect(
        page_of_texas(0, 3).times(commands.len()),
        200,
        page([item], 1),
    );
    for (words, stdin) in &commands {
        let error = failure(&run(&world, words, &TEXAS, stdin), 1);
        assert!(error.contains("names no folder"), "{words:?}: {error}");
    }
    world.done();
}

#[test]
fn an_item_that_names_no_container_is_neither_exported_nor_imported() {
    let world = World::new(4);
    let mut own = address(2, "own");
    own["fqdn"] = Value::Null;
    let mut inherited = address(3, "from-above");
    inherited["folder"] = "All".into();
    let items = || page([web(None), own.clone(), inherited.clone()], 3);
    let export = args(WORDS, &["export", "--folder", "Texas", "--output", "json"]);
    world.expect(page_of_texas(0, 3), 200, items());
    let exported = world.run(&export);
    assert_eq!(names(&data(&exported)), ["own"]);
    let said = exported.stderr_text();
    for part in [
        "left out 1 address that the container inherits",
        "left out 1 address that names no folder, snippet or device",
    ] {
        assert!(said.contains(part), "{said}");
    }

    // By itself.
    world.expect(one(1), 200, web(None));
    let id = uuid(1);
    let error = failure(&world.run(&args(WORDS, &["export", &id])), 1);
    assert!(error.contains("names no folder"), "{error}");

    // A file for it changes nothing, and neither does one for the item of the folder above.
    let import = args(
        WORDS,
        &[
            "import", "--folder", "Texas", "--output", "json", "--file", "-",
        ],
    );
    let dry_run = [&import[..], &["--dry-run"]].concat();
    for words in [import, dry_run] {
        world.expect(page_of_texas(0, 3), 200, items());
        let run = world.run_with(&words, "[{name: web, ip_netmask: 192.0.2.1/32}]");
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let report: Value = serde_json::from_slice(run.stdout()).unwrap();
        assert_eq!(report[0]["result"], "failed");
        let detail = report[0]["detail"].as_str().unwrap();
        assert!(detail.contains("names no folder"), "{detail}");
        assert!(!run.stderr_text().contains(NOTE), "{}", run.stderr_text());
    }
    world.done();
}

#[test]
fn every_change_and_its_dry_run_end_with_the_note() {
    let path = format!("/addresses/{}", uuid(1));
    let there = || address(1, "web");
    let commands = [
        (
            "create --name web --fqdn a.example",
            "",
            Some(Expect::post("/addresses")),
        ),
        ("update web --fqdn a.example", "", Some(Expect::put(&path))),
        ("replace web --file -", FILE, Some(Expect::put(&path))),
        ("delete web --force", "", None),
        (
            "import --file -",
            "[{name: new, fqdn: a.example}]",
            Some(Expect::post("/addresses")),
        ),
        (
            "import --file -",
            "[{name: web, fqdn: a.example}]",
            Some(Expect::put(&path)),
        ),
    ];
    for (words, stdin, change) in commands {
        let (is_create, is_delete) = (words.starts_with("create"), words.starts_with("delete"));
        // A dry run of `create` asks nothing, and a deletion signs in again after the place for the question.
        let world = World::new(match (is_create, is_delete) {
            (true, _) => 1,
            (_, true) => 3,
            _ => 2,
        });
        for dry_run in [true, false] {
            if !is_create {
                world.expect(page_of_texas(0, 3), 200, page([there()], 1));
            }
            if words.contains(" web ") && !is_delete && !is_create
                || stdin.starts_with("[{name: web")
            {
                world.expect(one(1), 200, there());
            }
            if !dry_run {
                match &change {
                    Some(change) => world.expect(change.clone().any_body(), 200, there()),
                    None => world.expect_empty(Expect::delete(&path)),
                }
            }
            let mut words: Vec<&str> = WORDS.split(' ').chain(words.split(' ')).collect();
            words.extend(TEXAS);
            words.extend(dry_run.then_some("--dry-run"));
            let run = world.run_with(&words, stdin);
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            let said = run.stderr_text();
            assert!(said.ends_with(&format!("{NOTE}\n")), "{words:?}: {said}");
            assert_eq!(said.matches(NOTE).count(), 1, "{words:?}: {said}");
        }
        world.done();
    }
}

#[test]
fn a_command_that_changes_nothing_does_not_have_the_note() {
    let world = World::new(4);
    let there = address(1, "web");
    let list = || world.expect(page_of_texas(0, 3), 200, page([there.clone()], 1));
    let get = || world.expect(one(1), 200, there.clone());
    list();
    get();
    let same = args(WORDS, &["update", "web", "--ip-netmask", "192.0.2.1/32"]);
    let same = [&same[..], &TEXAS].concat();
    list();
    let import = args(WORDS, &["import", "--file", "-", "--folder", "Texas"]);
    list();
    let show = args(WORDS, &["list", "--folder", "Texas"]);
    for (words, stdin) in [
        (same, ""),
        (import, "[{name: web, ip_netmask: 192.0.2.1/32}]"),
        (show, ""),
    ] {
        let run = world.run_with(&words, stdin);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(!run.stderr_text().contains(NOTE), "{}", run.stderr_text());
    }

    // The service refused it.
    world.expect(Expect::post("/addresses").any_body(), 409, json!({}));
    let create = args(
        WORDS,
        &[
            "create", "--name", "web", "--fqdn", "a", "--folder", "Texas",
        ],
    );
    assert!(!failure(&world.run(&create), 1).contains(NOTE));
    world.done();
}

/// What was changed before the failure waits all the same.
#[test]
fn an_import_that_failed_in_part_has_the_note() {
    let world = World::new(1);
    world.expect(page_of_texas(0, 3), 200, page([], 0));
    world.expect(Expect::post("/addresses").any_body(), 200, address(1, "a"));
    world.expect(Expect::post("/addresses").any_body(), 400, json!({}));
    let import = args(WORDS, &["import", "--file", "-", "--folder", "Texas"]);
    let run = world.run_with(&import, "[{name: a, fqdn: a}, {name: b, fqdn: b}]");
    assert_eq!(run.code(), Some(1));
    assert!(run.stderr_text().contains(NOTE), "{}", run.stderr_text());
    world.done();
}
