//! `list`: pages, limits, filters and services that misbehave.

use super::*;

/// Five addresses in Texas, `a1` to `a5`.
fn five(world: &World, requests: &[(u32, u32)]) {
    for (offset, limit) in requests {
        let numbers = offset + 1..=5.min(offset + limit);
        let items = numbers.map(|number| address(number, &format!("a{number}")));
        world.expect(page_of_texas(*offset, *limit), 200, page(items, 5));
    }
}

#[test]
fn the_limit_is_a_total_across_pages_and_asks_for_no_more() {
    for (limit, requests, count) in [
        ("1", &[(0, 1)][..], 1),
        ("3", &[(0, 3)], 3),
        ("4", &[(0, 3), (3, 1)], 4),
        ("5", &[(0, 3), (3, 2)], 5),
        ("9", &[(0, 3), (3, 3)], 5),
    ] {
        let world = World::new(1);
        five(&world, requests);
        let more = ["--folder", "Texas", "--limit", limit, "--output", "json"];
        let run = world.run(&args("firewalls objects addresses list", &more));
        assert_eq!(names(&data(&run)), &["a1", "a2", "a3", "a4", "a5"][..count]);
        let is_cut_off = run.stderr_text().contains("--all");
        assert_eq!(is_cut_off, count < 5, "{limit}: {}", run.stderr_text());
        world.done();
    }
}

#[test]
fn all_reads_every_page_and_the_default_limit_is_100() {
    for all in [true, false] {
        let world = World::new(1);
        let last = if all { 121 } else { 100 };
        for offset in (0..last).step_by(3) {
            let limit = if all { 3 } else { 3.min(last - offset) };
            let numbers = offset..121.min(offset + limit);
            let items = numbers.map(|number| address(number, &format!("a{number}")));
            world.expect(page_of_texas(offset, limit), 200, page(items, 121));
        }
        let mut words = args("sase obj addresses ls --output json", &TEXAS);
        if all {
            words.push("--all");
        }
        assert_eq!(
            data(&world.run(&words)).as_array().unwrap().len(),
            last as usize
        );
        world.done();
    }
}

#[test]
fn an_offset_starts_later() {
    let world = World::new(1);
    five(&world, &[(3, 3)]);
    let more = ["--folder", "Texas", "--offset", "3", "--output", "json"];
    let run = world.run(&args("firewalls objects addresses list", &more));
    assert_eq!(names(&data(&run)), ["a4", "a5"]);
    world.done();
}

#[test]
fn filters_read_on_until_they_have_enough() {
    let list = |more: &[&str], requests: &[(u32, u32)]| {
        let world = World::new(1);
        five(&world, requests);
        let mut words = args("firewalls objects addresses list --output json", &TEXAS);
        words.extend(more);
        let found = data(&world.run(&words));
        world.done();
        names(&found)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(list(&["--name", "a4"], &[(0, 3), (3, 3)]), ["a4"]);
    assert_eq!(list(&["--name", "A4"], &[(0, 3), (3, 3)]), [""; 0]);
    // The page has `a3` on it, which shows that there is more.
    assert_eq!(
        list(&["--search", "A", "--limit", "2"], &[(0, 3)]),
        ["a1", "a2"]
    );
    // The offset counts the items that pass.
    let more = ["--search", "a", "--offset", "3"];
    assert_eq!(list(&more, &[(0, 3), (3, 3)]), ["a4", "a5"]);
    assert_eq!(list(&["--search", "192.0.2"], &[(0, 3), (3, 3)]).len(), 5);
}

#[test]
fn an_api_that_filters_by_name_is_asked_to() {
    let world = World::new(1);
    let list = |page: &str| {
        Expect::get("/apps")
            .query("page", page)
            .query("size", "2")
            .query("title", "web")
    };
    let app = json!({"app_id": "x", "title": "web"});
    world.expect(list("1"), 200, json!({"data": [app]}));
    world.expect(list("2"), 200, json!({"data": []}));
    let run = world.run(&args("airs apps list --name web --output json", &[]));
    assert_eq!(data(&run).as_array().unwrap().len(), 1);
    world.done();
}

#[test]
fn the_filters_of_an_api_are_asked_for_on_every_page() {
    let world = World::new(2);
    let web = |number: u32| address(number, "web");
    let first = |request: Expect| request.query("team", "blue").query("unused", "true");
    let items = [web(1), web(2), web(3)];
    world.expect(first(page_of_texas(0, 3)), 200, page(items, 4));
    world.expect(first(page_of_texas(3, 3)), 200, page([web(4)], 4));
    let words = "firewalls objects addresses list --folder Texas --team blue --output json --all";
    let run = world.run(&args(words, &["--unused"]));
    assert_eq!(data(&run).as_array().unwrap().len(), 4);

    // What was not typed is not sent, and `--name` still filters what comes back.
    let one = page_of_texas(0, 3).query("team", "blue");
    world.expect(one, 200, page([web(1), address(2, "b")], 2));
    let run = world.run(&args(words, &["--name", "web"]));
    assert_eq!(names(&data(&run)), ["web"]);
    world.done();
}

#[test]
fn a_filter_that_can_be_repeated_sends_each_value_on_every_page() {
    let world = World::new(2);
    let both = |request: Expect| request.query("kind", "host").query("kind", "range");
    let items = [address(1, "a"), address(2, "b"), address(3, "c")];
    world.expect(both(page_of_texas(0, 3)), 200, page(items, 4));
    world.expect(both(page_of_texas(3, 3)), 200, page([address(4, "d")], 4));
    let words = "firewalls objects addresses list --folder Texas --output json --all";
    let more = ["--kind", "host", "--kind", "range"];
    let run = world.run(&args(words, &more));
    assert_eq!(names(&data(&run)), ["a", "b", "c", "d"]);
    let one = page_of_texas(0, 3).query("kind", "host");
    world.expect(one, 200, page([], 0));
    let run = world.run(&args(words, &["--kind", "host"]));
    assert_eq!(data(&run), json!([]));
    // Each of them has to be there, and each takes one.
    let error = failure(
        &world.run(&args(words, &["--kind", "host", "--kind", ""])),
        2,
    );
    assert!(error.contains("`--kind` needs a value"), "{error}");
    let error = failure(&world.run(&args(words, &["--kind", "host", "range"])), 2);
    assert!(error.contains("unexpected argument"), "{error}");
    world.done();
}

/// Otherwise a filter could make a name look unique or missing. That nothing else sends one is seen in
/// every other test of the addresses, because the fixture refuses a request with more in it.
#[test]
fn only_list_has_the_filters_of_an_api_and_none_is_empty() {
    let world = World::new(0);
    for verb in ["get web", "delete web", "export", "import --file -"] {
        let words = format!("firewalls objects addresses {verb} --folder Texas --unused");
        let error = failure(&world.run(&args(&words, &[])), 2);
        assert!(error.contains("unexpected argument"), "{verb}: {error}");
    }
    let words = "firewalls objects addresses list --folder Texas --team";
    let error = failure(&world.run(&args(words, &[""])), 2);
    assert!(error.contains("`--team` needs a value"), "{error}");
    world.done();
}

#[test]
fn numbered_pages_keep_their_size() {
    let world = World::new(1);
    let app = |number: u32| json!({"app_id": number, "title": format!("t{number}")});
    let workspace = uuid(1);
    for (number, items) in [(1, vec![app(1), app(2)]), (2, vec![app(3), app(4)])] {
        let request = Expect::get("/apps")
            .query("page", number.to_string())
            .query("size", "2")
            .header("x-workspace", &*workspace);
        world.expect(request, 200, json!({"data": items}));
    }
    let run = world.run(&args(
        "airs apps list --limit 3 --output json --workspace",
        &[&workspace],
    ));
    assert_eq!(data(&run).as_array().unwrap().len(), 3);
    world.done();
}

fn events(world: &World, cursor: Option<&str>, limit: u32, answer: Value) {
    let mut request = Expect::get("/events")
        .query("region", "eu")
        .query("limit", limit.to_string());
    if let Some(cursor) = cursor {
        request = request.query("cursor", cursor);
    }
    world.expect(request, 200, answer);
}

#[test]
fn cursors_are_followed_and_the_next_one_is_told() {
    let world = World::new(3);
    let (first, second) = (
        json!([{"key": "e1"}, {"key": "e2"}]),
        json!([{"key": "e3"}]),
    );
    for _ in 0..2 {
        events(&world, None, 2, json!({"data": first, "next": "c2"}));
    }
    for _ in 0..2 {
        events(&world, Some("c2"), 2, json!({"data": second, "next": null}));
    }
    let list = |more: &[&str]| {
        let run = world.run(&args("browser events list --region eu --output json", more));
        (
            data(&run).as_array().unwrap().len(),
            run.stderr_text().into_owned(),
        )
    };
    assert_eq!(list(&[]), (3, String::new()));
    let (count, status) = list(&["--limit", "2"]);
    assert_eq!(count, 2);
    assert!(status.contains("--cursor c2"), "{status}");
    assert_eq!(list(&["--cursor", "c2"]), (1, String::new()));
    world.done();
}

#[test]
fn a_service_that_repeats_itself_does_not_keep_the_program_busy() {
    let e = |key: &str| json!([{"key": key}]);
    for (pages, problem) in [
        (
            vec![
                (None, json!({"data": e("e1"), "next": "c"})),
                (Some("c"), json!({"data": e("e2"), "next": "c"})),
            ],
            "the same cursor twice",
        ),
        (
            vec![
                (None, json!({"data": e("e1"), "next": "c"})),
                (Some("c"), json!({"data": e("e1"), "next": "d"})),
            ],
            "the same page twice",
        ),
    ] {
        let world = World::new(1);
        for (cursor, answer) in pages {
            events(&world, cursor, 2, answer);
        }
        let run = world.run(&args("browser events list --region eu --all", &[]));
        let error = failure(&run, 1);
        assert!(error.contains(problem), "{error}");
        world.done();
    }

    // An offset that the service ignores.
    let world = World::new(1);
    let same = [address(1, "a1"), address(2, "a2"), address(3, "a3")];
    for offset in [0, 3] {
        world.expect(page_of_texas(offset, 3), 200, page(same.clone(), 9));
    }
    let run = world.run(&args("firewalls objects addresses list --all", &TEXAS));
    assert!(failure(&run, 1).contains("the same page twice"));
    world.done();
}

#[test]
fn a_list_that_ends_too_early_is_an_error() {
    let world = World::new(1);
    world.expect(page_of_texas(0, 3), 200, page([address(1, "a1")], 2));
    world.expect(page_of_texas(1, 3), 200, page([], 2));
    let run = world.run(&args("firewalls objects addresses list --all", &TEXAS));
    let error = failure(&run, 1);
    assert!(error.contains("before its own count"), "{error}");
    world.done();
}

#[test]
fn a_list_that_becomes_shorter_while_it_is_read_is_an_error() {
    let world = World::new(1);
    let first = [address(1, "a"), address(2, "b"), address(3, "c")];
    world.expect(page_of_texas(0, 3), 200, page(first, 5));
    // One of the first was deleted, so `d` is where `c` was.
    world.expect(page_of_texas(3, 3), 200, page([address(5, "e")], 4));
    let run = world.run(&args("firewalls objects addresses list --all", &TEXAS));
    let error = failure(&run, 1);
    assert!(error.contains("became shorter"), "{error}");
    world.done();
}

#[test]
fn an_item_that_is_added_while_a_limited_list_is_read_does_no_harm() {
    let world = World::new(1);
    let first = [address(1, "a"), address(2, "b"), address(3, "c")];
    world.expect(page_of_texas(0, 3), 200, page(first, 5));
    world.expect(page_of_texas(3, 1), 200, page([address(3, "c")], 6));
    let rest = [address(4, "d"), address(5, "e")];
    world.expect(page_of_texas(4, 3), 200, page(rest, 6));
    let more = ["--folder", "Texas", "--limit", "4", "--output", "json"];
    let run = world.run(&args("firewalls objects addresses list", &more));
    assert_eq!(names(&data(&run)), ["a", "b", "c", "d"]);
    world.done();
}

#[test]
fn an_offset_that_the_service_ignores_ends_a_small_request_too() {
    let world = World::new(1);
    let same = [address(1, "a1"), address(2, "a2"), address(3, "a3")];
    world.expect(page_of_texas(0, 3), 200, page(same.clone(), 9));
    world.expect(page_of_texas(3, 1), 200, page([address(1, "a1")], 9));
    world.expect(page_of_texas(4, 3), 200, page(same, 9));
    let more = ["--folder", "Texas", "--limit", "4"];
    let run = world.run(&args("firewalls objects addresses list", &more));
    assert!(failure(&run, 1).contains("the same page twice"));
    world.done();
}

#[test]
fn the_largest_offset_is_not_a_crash() {
    let world = World::new(1);
    let largest = u64::MAX.to_string();
    let request = Expect::get("/addresses")
        .query("folder", "Texas")
        .query("offset", &*largest)
        .query("limit", "3");
    let answer = json!({"data": [address(1, "a")], "total": null});
    world.expect(request.times(2), 200, answer);
    let more = ["--folder", "Texas", "--all", "--offset", &largest];
    let run = world.run(&args("firewalls objects addresses list", &more));
    assert!(failure(&run, 1).contains("the same page twice"));
    world.done();
}

#[test]
fn a_service_that_sends_empty_pages_for_ever_is_given_up() {
    let world = World::new(1);
    events(&world, None, 2, json!({"data": [], "next": "c1"}));
    for number in 1..100 {
        let next = json!({"data": [], "next": format!("c{}", number + 1)});
        events(&world, Some(&format!("c{number}")), 2, next);
    }
    let run = world.run(&args("browser events list --region eu --all", &[]));
    let error = failure(&run, 1);
    assert!(error.contains("keeps sending empty pages"), "{error}");
    world.done();
}

#[test]
fn an_empty_list_is_empty_in_every_output() {
    let world = World::new(3);
    for (output, expected) in [
        ("json", "[]\n"),
        (
            "table",
            "Name  ID  Folder  Snippet  Device  IP netmask  FQDN\n",
        ),
        ("pretty", ""),
    ] {
        world.expect(page_of_texas(0, 3), 200, page([], 0));
        let mut words = args("firewalls objects addresses list --all --output", &[output]);
        words.extend(TEXAS);
        let run = world.run(&words);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert_eq!(run.stdout_text(), expected);
    }
    world.done();
}

#[test]
fn a_list_needs_its_scope_and_one_way_to_end() {
    let world = World::new(0);
    for (words, named) in [
        ("firewalls objects addresses list", "--folder"),
        (
            "firewalls objects addresses list --folder a --snippet b",
            "--snippet",
        ),
        (
            "firewalls objects addresses list --folder a --all --limit 1",
            "--all",
        ),
        ("browser events list", "--region"),
        (
            "browser events list --region eu --offset 1",
            "unexpected argument",
        ),
        ("airs apps list --cursor a", "unexpected argument"),
    ] {
        let error = failure(&world.run(&args(words, &[])), 2);
        assert!(error.contains(named), "{words}: {error}");
    }
    world.done();
}

#[test]
fn a_secret_is_hidden_and_not_found_by_a_search() {
    let world = World::new(2);
    let answer =
        json!([{"name": "s", "description": "about hunter2-s3cret", "token": "hunter2-s3cret"}]);
    world.expect(Expect::get("/scopes").times(2), 200, answer);
    let run = world.run(&args("iam scopes list --output json", &[]));
    assert_eq!(
        data(&run),
        json!([{"name": "s", "description": "about [redacted]", "token": "[redacted]"}])
    );
    let run = world.run(&args("iam scopes list --search hunter2 --output json", &[]));
    assert_eq!(data(&run).as_array().map(Vec::len), Some(0));
    world.done();
}

/// The service has no order of its own, so it repeats one item and leaves out another.
#[test]
fn a_repeated_item_does_not_stand_for_a_missing_one() {
    let read = |words: &[&str], file: &str| {
        let world = World::new(1);
        let first = [address(1, "web"), address(2, "b"), address(3, "c")];
        world.expect(page_of_texas(0, 3), 200, page(first, 5));
        let rest = [address(3, "c"), address(5, "e")];
        world.expect(page_of_texas(3, 3), 200, page(rest, 5));
        let run = world.run_with(&args("firewalls objects addresses", words), file);
        let error = failure(&run, 1);
        assert!(error.contains("an item may be missing"), "{error}");
        world.done();
    };
    let texas = ["--folder", "Texas"];
    read(&[&["list", "--all"][..], &texas].concat(), "");
    read(&[&["export"][..], &texas].concat(), "");
    read(&[&["delete", "web", "--force"][..], &texas].concat(), "");
    let import = [&["import", "--file", "-"][..], &texas].concat();
    read(&import, "{name: d, fqdn: a.example}");
}

#[test]
fn a_repeated_item_does_no_harm_to_a_list_that_is_cut_off() {
    let world = World::new(1);
    let first = [address(1, "a"), address(2, "b"), address(3, "c")];
    world.expect(page_of_texas(0, 3), 200, page(first, 5));
    world.expect(page_of_texas(3, 1), 200, page([address(3, "c")], 5));
    world.expect(page_of_texas(4, 3), 200, page([address(5, "e")], 5));
    let more = ["--folder", "Texas", "--limit", "4", "--output", "json"];
    let run = world.run(&args("firewalls objects addresses list", &more));
    assert_eq!(names(&data(&run)), ["a", "b", "c", "e"]);
    assert!(run.stderr_text().contains("there may be more"));
    world.done();
}

/// Lists the reports of a service that answers a request for (offset, limit) with these names and
/// this next offset.
fn reports(words: &[&str], pages: &[(u32, u32, &[&str], Option<u32>)]) -> Run {
    let world = World::new(1);
    for (offset, limit, names, next) in pages {
        let data: Vec<_> = names.iter().map(|name| json!({"name": name})).collect();
        let mut answer = json!({"data": data});
        if let Some(next) = next {
            answer["next_offset"] = json!(next);
        }
        let request = Expect::get("/reports")
            .query("offset", offset.to_string())
            .query("limit", limit.to_string());
        world.expect(request, 200, answer);
    }
    let run = world.run(&args("airs reports list --output json", words));
    world.done();
    run
}

#[test]
fn a_next_offset_of_0_or_none_ends_the_list() {
    for end in [Some(0), None] {
        let run = reports(
            &["--all"],
            &[(0, 3, &["a", "b", "c"], Some(3)), (3, 3, &["d"], end)],
        );
        assert_eq!(names(&data(&run)), ["a", "b", "c", "d"]);
        let run = reports(&["--all"], &[(0, 3, &[], end)]);
        assert_eq!(data(&run), json!([]));
    }
}

#[test]
fn a_list_goes_on_at_the_next_offset_of_the_service() {
    // Further than the items received, less far, and after a page without items.
    let run = reports(
        &["--all"],
        &[
            (0, 3, &["a", "b"], Some(3)),
            (3, 3, &["c", "d", "e"], Some(5)),
            (5, 3, &["e", "f"], Some(8)),
            (8, 3, &[], Some(11)),
            (11, 3, &["g"], Some(0)),
        ],
    );
    assert_eq!(names(&data(&run)), ["a", "b", "c", "d", "e", "f", "g"]);
}

#[test]
fn a_next_offset_that_does_not_advance_is_an_error() {
    for next in [3, 2] {
        let pages: [(_, _, &[&str], _); 2] = [
            (0, 3, &["a", "b", "c"], Some(3)),
            (3, 3, &["d", "e", "f"], Some(next)),
        ];
        let error = failure(&reports(&["--all"], &pages), 1);
        assert!(error.contains("does not advance"), "{next}: {error}");
    }
    // Compared with where the request started, not with the number of items.
    let page: (_, _, &[&str], _) = (5, 3, &["f"], Some(5));
    let error = failure(&reports(&["--all", "--offset", "5"], &[page]), 1);
    assert!(error.contains("does not advance"), "{error}");
}

#[test]
fn a_limit_and_an_offset_work_with_a_next_offset() {
    for (last, is_cut_off) in [(Some(9), true), (Some(0), false), (None, false)] {
        let run = reports(
            &["--offset", "2", "--limit", "4"],
            &[(2, 3, &["c", "d", "e"], Some(6)), (6, 1, &["f"], last)],
        );
        assert_eq!(names(&data(&run)), ["c", "d", "e", "f"]);
        let says_more = run.stderr_text().contains("there may be more");
        assert_eq!(says_more, is_cut_off, "{}", run.stderr_text());
    }
}

#[test]
fn empty_pages_with_a_next_offset_do_not_go_on_for_ever() {
    let pages: Vec<_> = (0..100)
        .map(|page| (page * 3, 3, &[][..], Some(page * 3 + 3)))
        .collect();
    let error = failure(&reports(&["--all"], &pages), 1);
    assert!(error.contains("keeps sending empty pages"), "{error}");
}

/// Where a name is all that an item has, two with the same name can still be two items.
#[test]
fn items_without_an_id_that_share_a_name_are_all_shown() {
    let job = uuid(1);
    let one = json!({"path": "a", "text": "one"});
    let other = json!({"path": "a", "text": "other"});
    // In one answer, even two that are the same are two.
    let lines = [one.clone(), other, one];
    let world = World::new(1);
    world.expect(
        Expect::get(format!("/jobs/{job}")),
        200,
        json!({"id": job, "state": "done"}),
    );
    world.expect(Expect::get(format!("/jobs/{job}/lines")), 200, json!(lines));
    let run = world.run(&args(
        "airs lines list --output json --job-id",
        &[job.as_str()],
    ));
    assert_eq!(data(&run), json!(lines));
    world.done();

    // On pages, one that is the same may have moved there from the page before.
    let world = World::new(1);
    let page = |offset: &str| {
        Expect::get("/reports")
            .query("offset", offset)
            .query("limit", "3")
    };
    let report = |name: &str, size: u32| json!({"name": name, "size": size});
    let first = [report("a", 1), report("a", 2), report("b", 1)];
    let second = [report("b", 1), report("b", 2)];
    world.expect(page("0"), 200, json!({"data": first, "next_offset": 3}));
    world.expect(page("3"), 200, json!({"data": second, "next_offset": 0}));
    let run = world.run(&args("airs reports list --all --output json", &[]));
    let expected = [
        report("a", 1),
        report("a", 2),
        report("b", 1),
        report("b", 2),
    ];
    assert_eq!(data(&run), json!(expected));
    world.done();
}

/// One that changed and moved to a later page looks like another item with its name, but then the one that
/// took its place on the page before never came.
#[test]
fn an_item_without_an_id_that_changed_while_the_list_was_read_does_not_hide_a_missing_one() {
    let report = |name: &str, size: u32| json!({"name": name, "size": size});
    let read = |second: [Value; 2]| {
        let world = World::new(1);
        let first = [report("a", 1), report("b", 1), report("b", 2)];
        for (offset, limit, items) in [("0", "3", &first[..]), ("3", "3", &second[..])] {
            let request = Expect::get("/reports")
                .query("offset", offset)
                .query("limit", limit);
            world.expect(request, 200, json!({"data": items, "total": 5}));
        }
        let run = world.run(&args("airs reports list --all --output json", &[]));
        world.done();
        run
    };
    // `c` moved to the first page when `a` left it.
    let error = failure(&read([report("d", 1), report("a", 2)]), 1);
    assert!(error.contains("an item may be missing"), "{error}");
    // Two with one name on the same page are two.
    let run = read([report("c", 1), report("d", 1)]);
    assert_eq!(names(&data(&run)), ["a", "b", "b", "c", "d"]);
}
