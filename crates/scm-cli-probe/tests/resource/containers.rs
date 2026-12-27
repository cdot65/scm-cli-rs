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
            // The list does not say more. The ID could be a name too.
            world.expect(one(1), 200, item.clone());
            let list = page([item.clone()], 1);
            world.expect(page_of_texas(0, 3).times(2), 200, list);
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

/// Some services say it only in the list (a real tenant, 2026-12-26). The entry with the same ID is the same item.
#[test]
fn an_item_that_names_a_container_only_in_the_list_lives_there() {
    let mut commands = changes("web");
    commands.retain(|(words, _)| words[3] != "delete" && words.contains(&"--dry-run".to_owned()));
    let export = format!("{WORDS} export web");
    commands.push((export.split(' ').map(str::to_owned).collect(), ""));
    let world = World::new(commands.len());
    for (words, stdin) in &commands {
        let listed = web(Some(("folder", "Texas")));
        world.expect(page_of_texas(0, 3), 200, page([listed], 1));
        world.expect(one(1), 200, web(None));
        let more = [&TEXAS[..], &["--output", "json"]].concat();
        let run = run(&world, words, &more, stdin);
        assert_eq!(data(&run)["folder"], "Texas", "{words:?}");
    }
    world.done();
}

/// The address `web` of a snippet, as a list has it: with the folder that the snippet is attached to.
fn attached() -> Value {
    let mut item = address(1, "web");
    item["snippet"] = "Shared".into();
    item
}

fn page_of_shared() -> Expect {
    Expect::get("/addresses")
        .query("snippet", "Shared")
        .query("offset", "0")
        .query("limit", "3")
}

const SHARED: [&str; 2] = ["--snippet", "Shared"];

/// What the program sends for an address with only a name, a domain name and these fields. Its type sends null for
/// what is not there.
fn body(name: &str, more: Value) -> Value {
    let mut body = json!({
        "name": name, "folder": null, "fqdn": "a.example", "ip_netmask": null, "owner": null, "tag": null,
    });
    for (field, value) in more.as_object().into_iter().flatten() {
        body[field] = value.clone();
    }
    body
}

#[test]
fn an_item_of_a_snippet_does_not_live_in_the_folder_that_comes_with_it() {
    let mut commands = changes("web");
    for verb in ["get", "export"] {
        let words = format!("{WORDS} {verb} web");
        commands.push((words.split(' ').map(str::to_owned).collect(), ""));
    }
    let world = World::new(2 * commands.len() + 1);
    for (words, stdin) in &commands {
        let refused = |run: &Run| {
            let error = failure(run, 1);
            let place = "there is one in the snippet Shared, so name";
            assert!(error.contains(place), "{words:?}: {error}");
        };
        world.expect(page_of_texas(0, 3), 200, page([attached()], 1));
        refused(&run(&world, words, &TEXAS, stdin));

        world.expect(one(1), 200, attached());
        world.expect(page_of_texas(0, 3), 200, page([], 0));
        let mut words = words.clone();
        words[4] = uuid(1);
        refused(&run(&world, &words, &TEXAS, stdin));
    }

    // Shown as it came.
    world.expect(page_of_texas(0, 3), 200, page([attached()], 1));
    let list = args(WORDS, &["list", "--folder", "Texas", "--output", "json"]);
    assert_eq!(data(&world.run(&list)), json!([attached()]));
    world.done();
}

#[test]
fn a_change_of_an_item_of_a_snippet_names_only_the_snippet() {
    let sent = body("web", json!({"snippet": "Shared", "revision": 1}));
    // The file has the folder too, as the output of `list` does.
    let file = json!({
        "name": "web", "folder": "Texas", "snippet": "Shared", "fqdn": "a.example",
    });
    let file = file.to_string();
    let id = uuid(1);
    let path = format!("/addresses/{id}");
    let mut answer = attached();
    answer["folder"].take();
    for by_id in [true, false] {
        let item = if by_id { id.as_str() } else { "web" };
        for (verb, more, stdin) in [
            ("update", &["--fqdn", "a.example"][..], ""),
            ("replace", &["--file", "-"], file.as_str()),
        ] {
            let world = World::new(1);
            if !by_id {
                world.expect(page_of_shared(), 200, page([attached()], 1));
            }
            world.expect(one(1), 200, attached());
            world.expect(Expect::put(&path).json(sent.clone()), 200, answer.clone());
            let words = [&args(WORDS, &[verb, item])[..], more].concat();
            let words = [&words[..], if by_id { &[] } else { &SHARED }].concat();
            let run = world.run_with(&words, stdin);
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            let said = run.stderr_text();
            assert!(said.contains(") in the snippet Shared\n"), "{said}");
            world.done();
        }
    }

    // A preview does not show the folder either, because it is not sent.
    let world = World::new(1);
    world.expect(one(1), 200, attached());
    let preview = [
        "replace",
        &id,
        "--file",
        "-",
        "--dry-run",
        "--output",
        "json",
    ];
    let shown = data(&world.run_with(&args(WORDS, &preview), &file));
    assert_eq!(shown["snippet"], "Shared");
    assert!(shown.get("folder").is_none(), "{shown}");
    world.done();

    let world = World::new(3);
    world.expect(page_of_shared().times(2), 200, page([attached()], 1));
    world.expect(one(1), 200, attached());
    let get = args(WORDS, &["get", "web", "--output", "json"]);
    let shown = data(&world.run(&[&get[..], &SHARED].concat()));
    assert_eq!(shown, attached());
    world.expect_empty(Expect::delete(&path));
    let delete = args(WORDS, &["delete", "web", "--force"]);
    let deleted = world.run(&[&delete[..], &SHARED].concat());
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    world.done();
}

#[test]
fn an_export_has_an_item_of_a_snippet_only_for_the_snippet_and_without_the_folder() {
    let world = World::new(3);
    let mut own = address(2, "own");
    own["snippet"] = Value::Null;
    world.expect(page_of_texas(0, 3), 200, page([attached(), own.clone()], 2));
    let export = args(WORDS, &["export", "--output", "json"]);
    let of_texas = world.run(&[&export[..], &TEXAS].concat());
    assert_eq!(names(&data(&of_texas)), ["own"]);
    let said = of_texas.stderr_text();
    let left = "left out 1 address that the container inherits";
    assert!(said.contains(left), "{said}");

    let mut expected = attached();
    expected.as_object_mut().unwrap().remove("folder");
    world.expect(page_of_shared(), 200, page([attached()], 1));
    let of_shared = world.run(&[&export[..], &SHARED].concat());
    assert_eq!(data(&of_shared), json!([expected]));

    world.expect(one(1), 200, attached());
    let id = uuid(1);
    let by_itself = args(WORDS, &["export", &id, "--output", "json"]);
    assert_eq!(data(&world.run(&by_itself)), expected);
    world.done();
}

/// It would change the snippet, and so every other folder that uses it.
#[test]
fn an_import_into_a_folder_does_not_change_the_snippet_that_it_uses() {
    let world = World::new(1);
    world.expect(page_of_texas(0, 3), 200, page([attached()], 1));
    let new = body("web", json!({"folder": "Texas"}));
    world.expect(Expect::post("/addresses").json(new), 200, address(2, "web"));
    let import = args(WORDS, &["import", "--output", "json", "--file", "-"]);
    let into_texas = [&import[..], &TEXAS].concat();
    let run = world.run_with(&into_texas, FILE);
    assert_eq!(data(&run)[0]["result"], "created");

    world.done();
}

/// A change to a snippet reaches every folder that uses it, so the file alone does not decide that.
#[test]
fn a_new_item_that_names_a_snippet_and_a_folder_needs_the_flag_for_the_snippet() {
    let both = "{name: new, folder: Texas, snippet: Shared, fqdn: a.example}";
    let world = World::new(2);
    for verb in ["create", "import"] {
        for dry_run in [&[][..], &["--dry-run"]] {
            let words = [&args(WORDS, &[verb, "--file", "-"])[..], dry_run].concat();
            let error = failure(&world.run_with(&words, both), 1);
            assert!(error.contains("names a snippet and a folder"), "{error}");
            assert!(error.contains("`--snippet`"), "{error}");
            let error = failure(&world.run_with(&[&words[..], &TEXAS].concat(), both), 1);
            assert!(error.contains("names another container"), "{error}");
        }
    }

    let new = body("new", json!({"snippet": "Shared"}));
    world.expect(page_of_shared(), 200, page([attached()], 1));
    let post = Expect::post("/addresses").json(new);
    world.expect(post.times(2), 200, address(2, "new"));
    for verb in ["create", "import"] {
        let words = [&args(WORDS, &[verb, "--file", "-"])[..], &SHARED].concat();
        let run = world.run_with(&words, both);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    }
    world.done();
}

/// Nothing was seen of any other pair, so such an item still lives in both.
#[test]
fn an_item_that_names_a_folder_and_a_device_lives_in_both() {
    let mut item = web(Some(("device", "fw-1")));
    item["folder"] = "Texas".into();
    let world = World::new(2);
    let of_device = Expect::get("/addresses")
        .query("device", "fw-1")
        .query("offset", "0")
        .query("limit", "3");
    for (request, flags) in [
        (page_of_texas(0, 3), TEXAS),
        (of_device, ["--device", "fw-1"]),
    ] {
        world.expect(request, 200, page([item.clone()], 1));
        let export = args(WORDS, &["export", "--output", "json"]);
        assert_eq!(
            data(&world.run(&[&export[..], &flags].concat())),
            json!([item])
        );
    }
    world.done();
}

/// Where a wrong container cannot be told from a missing item, the error must not claim more than is known.
#[test]
fn the_error_for_a_missing_item_says_to_check_the_container() {
    let world = World::new(2);
    let get = args(WORDS, &["get", "web"]);
    for (request, flags) in [(page_of_texas(0, 3), TEXAS), (page_of_shared(), SHARED)] {
        world.expect(request, 200, page([], 0));
        let error = failure(&world.run(&[&get[..], &flags].concat()), 1);
        let advice = format!(
            "there is no address with that name or ID; check `{}` too",
            flags[0]
        );
        assert!(error.contains(&advice), "{error}");
    }
    world.done();
}

/// Only the vendor's own items have none, and they name a container.
#[test]
fn an_item_without_an_id_is_shown_and_never_changed() {
    let mut item = web(Some(("snippet", "Shared")));
    item["id"].take();
    let mut blank = item.clone();
    blank["id"] = "".into();
    for item in [item, blank] {
        let mut commands = changes("web");
        let export = format!("{WORDS} export web");
        commands.push((export.split(' ').map(str::to_owned).collect(), ""));
        let world = World::new(commands.len() + 5);
        let there = || world.expect(page_of_shared(), 200, page([item.clone()], 1));
        for (words, stdin) in &commands {
            there();
            let error = failure(&run(&world, words, &SHARED, stdin), 1);
            for part in ["the address web in the snippet Shared has no ID", "itself"] {
                assert!(error.contains(part), "{words:?}: {error}");
            }
            assert!(!error.contains(NOTE), "{words:?}: {error}");
        }

        for (verb, shown) in [
            (&["get", "web"][..], item.clone()),
            (&["list"], json!([item])),
        ] {
            there();
            let words = [&args(WORDS, verb)[..], &SHARED, &["--output", "json"]].concat();
            assert_eq!(data(&world.run(&words)), shown);
        }

        let mut own = web(Some(("snippet", "Shared")));
        (own["id"], own["name"]) = (uuid(2).into(), "own".into());
        world.expect(
            page_of_shared(),
            200,
            page([item.clone(), web(None), own], 3),
        );
        let words = args(WORDS, &["export", "--output", "json"]);
        let exported = world.run(&[&words[..], &SHARED].concat());
        assert_eq!(names(&data(&exported)), ["own"]);
        let said = exported.stderr_text();
        let left = "left out 2 addresses that have no ID or name no folder, snippet or device";
        assert!(said.contains(left), "{said}");

        let import = args(WORDS, &["import", "--output", "json", "--file", "-"]);
        for dry_run in [&[][..], &["--dry-run"]] {
            there();
            let words = [&import[..], &SHARED, dry_run].concat();
            let run = world.run_with(&words, FILE);
            assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
            let report: Value = serde_json::from_slice(run.stdout()).unwrap();
            let detail = report[0]["detail"].as_str().unwrap();
            assert!(detail.contains("has no ID"), "{detail}");
        }
        world.done();
    }
}

/// A list of the folder has it with the folder that its snippet is attached to. To name the snippet would not help.
#[test]
fn an_item_without_an_id_is_refused_with_the_reason_when_its_folder_is_named() {
    let mut item = attached();
    item["id"].take();
    let commands = changes("web");
    let world = World::new(commands.len() + 2);
    for (words, stdin) in &commands {
        world.expect(page_of_texas(0, 3), 200, page([item.clone()], 1));
        let error = failure(&run(&world, words, &TEXAS, stdin), 1);
        let expected = "the address web in the snippet Shared has no ID";
        assert!(error.contains(expected), "{words:?}: {error}");
        assert!(!error.contains("to act on it"), "{words:?}: {error}");
    }

    // `get` shows it there, so the advice is right.
    world.expect(page_of_texas(0, 3), 200, page([item.clone()], 1));
    let get = [&args(WORDS, &["get", "web"])[..], &TEXAS].concat();
    let error = failure(&world.run(&get), 1);
    assert!(error.contains("one in the snippet Shared"), "{error}");

    // Beside another one that can be changed, only that one is worth naming.
    let other = web(Some(("folder", "All")));
    world.expect(page_of_texas(0, 3), 200, page([item, other], 2));
    let delete = [&args(WORDS, &["delete", "web", "--force"])[..], &TEXAS].concat();
    let error = failure(&world.run(&delete), 1);
    let expected = "there is one in the folder All, so name";
    assert!(error.contains(expected), "{error}");
    world.done();
}

/// None of them may be taken for the only one.
#[test]
fn a_name_that_two_items_without_an_id_have_is_an_error() {
    let mut item = web(Some(("snippet", "Shared")));
    item["id"].take();
    let mut other = item.clone();
    other["fqdn"] = "b.example".into();
    let world = World::new(1);
    world.expect(page_of_shared(), 200, page([item, other], 2));
    let get = args(WORDS, &["get", "web"]);
    let error = failure(&world.run(&[&get[..], &SHARED].concat()), 1);
    assert!(error.contains("2 addresses have that name"), "{error}");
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
        "left out 1 address that has no ID or names no folder, snippet or device",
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
