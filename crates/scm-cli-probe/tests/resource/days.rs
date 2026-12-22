//! A list whose API takes a window in days, items that only their ID and their name together tell apart, and
//! commands with code of their own on the items of a resource.

use super::*;

/// The service has these visits, and sends them in pages of 2.
fn visits(world: &World, days: &str, times: usize, items: &[(&str, &str)]) {
    for start in (0..items.len().max(1)).step_by(2) {
        let some = items.iter().skip(start).take(2);
        let some = some.map(|(id, name)| json!({"id": id, "name": name}));
        let request = Expect::get("/visits")
            .query("days", days)
            .query("offset", start.to_string())
            .query("limit", "2");
        world.expect(request.times(times), 200, page(some, items.len()));
    }
}

const THREE: [(&str, &str); 3] = [("v1", "north"), ("v2", "south"), ("v3", "north gate")];

/// The filters of `scm` and the pages all belong to the same window.
#[test]
fn a_list_asks_for_its_window_on_every_page() {
    for (typed, sent) in [("", "7"), (" --days 30", "30"), (" --days=1", "1")] {
        let world = World::new(4);
        visits(&world, sent, 4, &THREE);
        for (flags, found) in [
            ("--all", &["north", "south", "north gate"][..]),
            ("--name south --all", &["south"]),
            ("--search north", &["north", "north gate"]),
            ("--search north --offset 1", &["north gate"]),
        ] {
            let words = format!("airs visits list --output json {flags}{typed}");
            assert_eq!(names(&data(&world.run(&args(&words, &[])))), found);
        }
        world.done();
    }
}

/// `tally` has no `--gate`, and its tests below ask for the list without one.
#[test]
fn a_filter_of_the_api_goes_with_the_window() {
    let world = World::new(1);
    let request = Expect::get("/visits")
        .query("days", "1")
        .query("offset", "0")
        .query("limit", "2")
        .query("gate", "west");
    world.expect(
        request,
        200,
        page([json!({"id": "v1", "name": "north"})], 1),
    );
    let words = "airs visits list --gate west --days 1 --all --output json";
    assert_eq!(names(&data(&world.run(&args(words, &[])))), ["north"]);
    world.done();
}

#[test]
fn a_limit_and_an_offset_count_inside_the_window() {
    let world = World::new(1);
    let request = Expect::get("/visits")
        .query("days", "30")
        .query("offset", "1")
        .query("limit", "1");
    world.expect(
        request,
        200,
        page([json!({"id": "v2", "name": "south"})], 3),
    );
    let words = "airs visits list --days 30 --offset 1 --limit 1 --output json";
    let run = world.run(&args(words, &[]));
    assert_eq!(names(&data(&run)), ["south"]);
    assert!(run.stderr_text().contains("there may be more"));
    world.done();
}

#[test]
fn another_number_of_days_is_refused_and_the_error_lists_the_right_ones() {
    let world = World::new(0);
    for days in ["0", "2", "07", "7.0", "", "s3cret"] {
        for verb in ["list", "tally"] {
            let run = world.run(&["airs", "visits", verb, "--days", days]);
            let error = failure(&run, 2);
            assert!(error.contains("`--days <N>`"), "{days}: {error}");
            assert!(!error.contains("s3cret"), "{error}");
            assert!(error.contains("accepted values: 1, 7, 30\n"), "{error}");
        }
    }
    for verb in ["list", "tally"] {
        let help = world.run(&["airs", "visits", verb, "--help"]);
        let help = help.stdout_text();
        assert!(
            help.contains("[default: 7] [possible values: 1, 7, 30]"),
            "{help}"
        );
    }
    world.done();
}

/// A shorter window could make a name look unique or missing.
#[test]
fn an_item_is_looked_for_in_the_longest_window() {
    let world = World::new(2);
    visits(&world, "30", 2, &THREE);
    let run = world.run(&args("airs visits tally south --days 1 --output json", &[]));
    assert_eq!(data(&run), json!({"days": 1, "names": ["south"]}));
    let error = failure(&world.run(&args("airs visits tally west", &[])), 1);
    assert!(
        error.contains("there is no visit with that name or ID"),
        "{error}"
    );
    world.done();
}

#[test]
fn without_an_item_a_command_gets_all_of_the_window() {
    let world = World::new(1);
    visits(&world, "1", 1, &THREE);
    let run = world.run(&args("airs visits tally --days 1 --output json", &[]));
    let all = json!({"days": 1, "names": ["north", "south", "north gate"]});
    assert_eq!(data(&run), all);
    world.done();
}

/// The same ID on another page is not the same item if the name differs.
#[test]
fn an_id_with_two_names_is_two_items() {
    let world = World::new(5);
    let items = [
        ("v1", "north"),
        ("v2", "south"),
        ("v1", "east"),
        ("v3", "south"),
    ];
    visits(&world, "7", 1, &items);
    let run = world.run(&args("airs visits list --all --output json", &[]));
    assert_eq!(names(&data(&run)), ["north", "south", "east", "south"]);
    visits(&world, "30", 4, &items);
    for word in ["v1", "south"] {
        let error = failure(&world.run(&["airs", "visits", "tally", word]), 1);
        assert!(
            error.contains("2 items match, so give a name or an ID"),
            "{error}"
        );
    }
    for (word, name) in [("east", "east"), ("v3", "south")] {
        let run = world.run(&["airs", "visits", "tally", word, "--output", "json"]);
        assert_eq!(data(&run)["names"], json!([name]));
    }
    world.done();
}

/// Items move to the next page when somebody adds one, and may have changed by then.
#[test]
fn the_same_id_and_name_twice_is_one_item() {
    let world = World::new(1);
    let list = |offset: &str| {
        Expect::get("/visits")
            .query("days", "7")
            .query("offset", offset)
            .query("limit", "2")
    };
    let visit = |id: &str, count: u32| json!({"id": id, "name": "north", "count": count});
    world.expect(list("0"), 200, page([visit("v1", 1), visit("v2", 1)], 3));
    world.expect(list("2"), 200, page([visit("v2", 2), visit("v3", 1)], 3));
    let run = world.run(&args("airs visits list --all --output json", &[]));
    assert_eq!(data(&run).as_array().unwrap().len(), 3);
    world.done();
}
