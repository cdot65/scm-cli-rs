//! An address that can have a secret in it, and a `create` that must not be done twice, on `tours`.

use std::time::Duration;

use scm_cli_test_harness::Signal;

use super::*;

/// One in each part that can have one. The last ones are too short to be hidden everywhere.
const SECRET: [&str; 6] = [
    "merle77",
    "p%40rrot-9",
    "p@rrot-9",
    "gull-sig-31",
    "Zq",
    "W~",
];
const MAP: &str = "https://merle77:p%40rrot-9@maps.example/north/7.png?sig=gull-sig-31&k=Zq#W~";
const SHOWN: &str =
    "https://[redacted]@maps.example/north/7.png?sig=[redacted]&k=[redacted]#[redacted]";

/// What the service has. It repeats some of the address elsewhere.
fn tour() -> Value {
    json!({
        "id": "t1", "map": MAP, "note": "no access for merle77 with p@rrot-9 and gull-sig-31",
        "stops": [{"map": "s3://kea-bird:s@pier/a"}, {"map": null}],
    })
}

#[track_caller]
fn hides(text: &str) {
    for secret in SECRET.into_iter().chain(["kea-bird"]) {
        assert!(!text.contains(secret), "{secret}: {text}");
    }
}

fn traced(world: &World) -> String {
    let folder = world.path(".local/state/scm-cli/traces");
    let files = fs::read_dir(folder).unwrap_or_else(|error| panic!("{error}"));
    let texts = files.map(|file| {
        let path = file.unwrap_or_else(|error| panic!("{error}")).path();
        fs::read_to_string(path).unwrap_or_else(|error| panic!("{error}"))
    });
    texts.collect()
}

#[test]
fn only_the_secret_parts_of_an_address_are_hidden() {
    let world = World::new(6);
    for format in ["json", "pretty", "table"] {
        world.expect(Expect::get("/tours/t1"), 200, tour());
        world.expect(
            Expect::get("/tours")
                .query("offset", "0")
                .query("limit", "2"),
            200,
            page([tour()], 1),
        );
        for words in ["airs tours get t1", "airs tours list"] {
            let run = world.run(&args(words, &["--output", format, "--debug"]));
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            hides(&run.stdout_text());
            hides(&run.stderr_text());
            assert!(run.stdout_text().contains(SHOWN), "{}", run.stdout_text());
        }
    }
    hides(&traced(&world));
    world.done();
}

#[test]
fn nobody_finds_an_address_by_its_secret() {
    for (text, count) in [("Zq", 0), ("merle77", 0), ("north/7", 1)] {
        let world = World::new(1);
        let request = Expect::get("/tours")
            .query("offset", "0")
            .query("limit", "2");
        world.expect(request, 200, page([tour()], 1));
        let run = world.run(&args("airs tours list --output json --search", &[text]));
        assert_eq!(data(&run).as_array().map(Vec::len), Some(count), "{text}");
        world.done();
    }
}

#[test]
fn a_text_that_can_be_a_name_is_hidden_only_if_it_is_an_address() {
    for (source, shown, note) in [
        ("buoy@2", "buoy@2", "from the buoy"),
        (
            "https://buoy@maps.example/a",
            "https://[redacted]@maps.example/a",
            "from the [redacted]",
        ),
    ] {
        let world = World::new(1);
        let tour = json!({"id": "t1", "source": source, "note": "from the buoy"});
        world.expect(Expect::get("/tours/t1"), 200, tour);
        let run = world.run(&args("airs tours get t1 --output json", &[]));
        assert_eq!(data(&run)["source"], shown);
        assert_eq!(data(&run)["note"], note);
        world.done();
    }
}

#[test]
fn a_file_can_have_a_secret_in_an_address_and_only_the_service_gets_it() {
    let world = World::new(1);
    let body = json!({"map": MAP, "note": "for merle77"});
    let file = world.file("tour.json", &body.to_string());
    world.expect(Expect::post("/tours").json(body), 200, tour());
    for more in [&["--dry-run"][..], &["--debug"]] {
        let mut words = args("airs tours create --output json --file", &[&file]);
        words.extend(more);
        let run = world.run(&words);
        assert_eq!(data(&run)["map"], SHOWN);
        hides(&run.stdout_text());
        hides(&run.stderr_text());
    }
    hides(&traced(&world));
    world.done();
}

#[test]
fn a_flag_takes_no_address_with_a_secret_in_it() {
    let world = World::new(1);
    for map in [
        MAP,
        "s3://Zq@pier/a",
        "https://maps.example/a?Zq",
        "a%3Fk=Zq",
    ] {
        let run = world.run(&args("airs tours create --dry-run --map", &[map]));
        let error = failure(&run, 2);
        assert!(
            error.contains("`--map`") && error.contains("in a file"),
            "{error}"
        );
        hides(&error);
    }
    let body = json!({"map": "s3://pier/a"});
    world.expect(
        Expect::post("/tours").json(body),
        200,
        json!({"id": "t2", "map": "s3://pier/a"}),
    );
    let run = world.run(&args(
        "airs tours create --output json --map s3://pier/a",
        &[],
    ));
    assert_eq!(data(&run)["map"], "s3://pier/a");
    world.done();
}

#[test]
fn a_hidden_address_is_never_sent() {
    let world = World::new(0);
    for (map, why) in [
        (SHOWN, "`[redacted]`"),
        ("https://%5Bredacted%5D@maps.example/a", "`[redacted]`"),
        ("https://merle77:***@maps.example/a", "a mask"),
        ("https://maps.example/a?sig=%2A%2A%2A", "a mask"),
    ] {
        for (pointer, body) in [
            ("`map`", json!({"map": map})),
            (
                "`stops.*.map`",
                json!({"map": "s3://pier/a", "stops": [{"map": map}]}),
            ),
        ] {
            let file = world.file("tour.json", &body.to_string());
            let error = failure(&world.run(&["airs", "tours", "create", "--file", &file]), 1);
            assert!(
                error.contains(why) && error.contains(pointer),
                "{map}: {error}"
            );
            hides(&error);
        }
    }
    world.done();
}

#[test]
fn a_create_that_may_have_worked_says_how_to_look_for_it() {
    for (status, is_unknown) in [
        (500, true),
        (503, true),
        (200, true),
        (400, false),
        (429, false),
    ] {
        let world = World::new(1);
        // Not repeated, or the service would get a request too many.
        let request = Expect::post("/tours").json(json!({"map": "s3://pier/a"}));
        let request = request.bearer(&world.tenant.access_token);
        let answer = Reply::empty(status)
            .body("no JSON")
            .header("retry-after", "0");
        world.fixture.expect(request, answer);
        let error = failure(
            &world.run(&args("airs tours create --map s3://pier/a", &[])),
            1,
        );
        let says = error.contains(
            "the service may already have acted on it; look for the tour with `tours list` first",
        );
        assert_eq!(says, is_unknown, "{status}: {error}");
        world.done();
    }
}

#[test]
fn an_interrupted_create_says_it_too() {
    let world = World::new(1);
    let request = Expect::post("/tours").json(json!({"map": "s3://pier/a"}));
    let request = request.bearer(&world.tenant.access_token);
    world.fixture.expect(request, Reply::stall());
    let runner = Runner::new(&world.sandbox, PROBE);
    let running = runner
        .args(["airs", "tours", "create", "--map", "s3://pier/a"])
        .start();
    let running = running.unwrap();
    // The first one was for the token.
    world
        .fixture
        .wait_for_requests(2, Duration::from_secs(20))
        .unwrap();
    running.signal(Signal::Interrupt).unwrap();
    let error = failure(&running.finish().unwrap(), 130);
    assert!(error.contains("with `tours list` first"), "{error}");
    world.done();
}
