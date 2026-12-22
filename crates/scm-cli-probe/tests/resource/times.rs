//! A list between two times whose total can be a cap, on `tours`.

use super::*;

fn tours(offset: usize) -> Expect {
    Expect::get("/tours")
        .query("offset", offset.to_string())
        .query("limit", "2")
}

/// A page with the tours of these numbers.
fn numbered(numbers: &[usize], total: impl Into<Value>, capped: impl Into<Value>) -> Value {
    let items = numbers
        .iter()
        .map(|number| json!({"id": number.to_string()}));
    let items: Vec<Value> = items.collect();
    let mut page = json!({"data": items, "total": total.into()});
    let capped = capped.into();
    if !capped.is_null() {
        page["capped"] = capped;
    }
    page
}

fn ids(list: &Value) -> Vec<&str> {
    let items = list.as_array().into_iter().flatten();
    items.filter_map(|item| item["id"].as_str()).collect()
}

#[test]
fn a_total_that_is_a_cap_does_not_end_the_list() {
    // The second page does not say again that the total is one, or has another.
    for second in [
        numbered(&[3, 4], 2, true),
        numbered(&[3, 4], 4, Value::Null),
        numbered(&[3, 4], Value::Null, Value::Null),
    ] {
        let world = World::new(1);
        world.expect(tours(0), 200, numbered(&[1, 2], 2, true));
        world.expect(tours(2), 200, second);
        world.expect(tours(4), 200, numbered(&[5], 4, true));
        world.expect(tours(5), 200, numbered(&[], 4, true));
        let run = world.run(&args("airs tours list --all --output json", &[]));
        assert_eq!(ids(&data(&run)), ["1", "2", "3", "4", "5"]);
        world.done();
    }
}

#[test]
fn a_limit_at_a_cap_says_that_there_may_be_more() {
    let world = World::new(1);
    world.expect(tours(0), 200, numbered(&[1, 2], 2, true));
    let run = world.run(&args("airs tours list --limit 2 --output json", &[]));
    assert_eq!(ids(&data(&run)), ["1", "2"]);
    assert!(
        run.stderr_text().contains("there may be more"),
        "{}",
        run.stderr_text()
    );
    world.done();
}

#[test]
fn a_list_that_ends_before_its_cap_is_no_whole_list() {
    let world = World::new(1);
    world.expect(tours(0), 200, numbered(&[1, 2], 9, true));
    world.expect(tours(2), 200, numbered(&[], 9, true));
    let run = world.run(&args("airs tours list --all --output json", &[]));
    assert!(failure(&run, 1).contains("an item may be missing"));
    world.done();
}

#[test]
fn a_list_can_be_limited_to_what_is_between_two_times() {
    let world = World::new(2);
    let page = || numbered(&[1], 1, Value::Null);
    let request = tours(0)
        .query("start", "2026-05-01T06:30:00Z")
        .query("end", "2026-05-02T00:00:00.5Z");
    world.expect(request, 200, page());
    let list = "airs tours list --output json";
    let run = world.run(&args(
        list,
        &[
            "--start",
            "2026-05-01T08:30:00+02:00",
            "--end",
            "2026-05-02T00:00:00.5Z",
        ],
    ));
    assert_eq!(ids(&data(&run)), ["1"]);
    world.expect(tours(0).query("end", "2026-05-02T00:00:00Z"), 200, page());
    data(&world.run(&args(list, &["--end", "2026-05-02T00:00:00Z"])));

    for wrong in [
        "2026-05-01",
        "2026-05-01T08:30:00",
        "yesterday",
        "",
        "2026-02-30T00:00:00Z",
    ] {
        for flag in ["--start", "--end"] {
            let error = failure(&world.run(&args(list, &[flag, wrong])), 2);
            assert!(error.contains(&format!("`{flag} <TIME>`")), "{error}");
            assert!(error.contains("2026-03-01T00:00:00Z"), "{error}");
        }
    }
    let times = [
        "--start",
        "2026-05-01T01:00:00Z",
        "--end",
        "2026-05-01T02:00:00+02:00",
    ];
    let error = failure(&world.run(&args(list, &times)), 2);
    assert!(error.contains("`--start` is later than `--end`"), "{error}");
    world.done();
}
