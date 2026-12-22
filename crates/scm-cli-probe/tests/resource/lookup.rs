//! A secret of a new item that comes from an item of another resource, and what a lost secret leaves.

use super::*;

const CREATE: &str = "airs badges create --name north --output json";
const TOKEN: &str = "scope-s3cret-1";

fn scope(world: &World, times: usize, token: &str) {
    let scope = json!({"name": "lab", "token": token});
    world.expect(Expect::get("/scopes/lab").times(times), 200, scope);
}

fn body() -> Value {
    json!({"label": "north", "scope": "lab", "token": TOKEN})
}

#[test]
fn the_secret_is_found_by_the_name_that_the_new_item_has() {
    let world = World::new(5);
    scope(&world, 3, TOKEN);
    let shown = json!({"label": "north", "scope": "lab", "token": "[redacted]"});
    let dry = world.run(&args(CREATE, &["--scope", "lab", "--dry-run"]));
    assert_eq!(data(&dry), shown);
    let made = json!({"id": "7", "made": "made-s3cret-1"});
    world.expect(Expect::post("/badges").json(body()).times(2), 200, made);
    let file = world.file("badge.yaml", "label: north\nscope: lab\n");
    let from_file = args("airs badges create --file", &[&file]);
    for (index, words) in [args(CREATE, &["--scope", "lab"]), from_file]
        .iter()
        .enumerate()
    {
        let path = world.path(&format!("secret-{index}"));
        let path = path.to_string_lossy();
        let run = world.run(&[&words[..], &["--secret-output", &path]].concat());
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(!run.stderr_text().contains(TOKEN));
        assert!(!run.stdout_text().contains(TOKEN));
    }
    world.done();
}

/// One that is given needs no look at the other resource.
#[test]
fn the_secret_can_be_given_instead_but_not_as_well() {
    let world = World::new(0);
    let words = args(CREATE, &["--token-stdin", "--dry-run"]);
    let shown = json!({"label": "north", "token": "[redacted]"});
    assert_eq!(data(&world.run_with(&words, TOKEN)), shown);
    let both = [&words[..], &["--scope", "lab"]].concat();
    failure(&world.run_with(&both, TOKEN), 2);
    failure(&world.run(&args(CREATE, &["--dry-run"])), 2);
    let text = format!("label: north\nscope: lab\ntoken: {TOKEN}\n");
    for text in [&*text, "label: north\n"] {
        let file = world.file("badge.yaml", text);
        let words = args("airs badges create --dry-run --file", &[&file]);
        let error = failure(&world.run(&words), 1);
        assert!(error.contains("exactly one of `token`, `scope`"), "{error}");
        assert!(!error.contains(TOKEN), "{error}");
    }
    let file = world.file("badge.yaml", "label: north\ntoken: ''\n");
    let words = args("airs badges create --dry-run --file", &[&file]);
    let error = failure(&world.run(&words), 1);
    assert!(error.contains("`token` must not be empty"), "{error}");
    world.done();
}

#[test]
fn help_says_which_items_the_name_finds() {
    let world = World::new(0);
    let help = world.run(&args("airs badges create --help", &[]));
    let help = help.stdout_text();
    let expected = "Take the token of this scope; a name finds only scopes in use";
    assert!(help.contains(expected), "{help}");
    world.done();
}

#[test]
fn without_the_other_item_or_its_secret_nothing_is_created() {
    let world = World::new(7);
    world.expect(Expect::get("/scopes/lost").times(2), 404, json!({}));
    let file = world.file("badge.yaml", "label: north\nscope: lost\n");
    let path = world.path("secret");
    let path = path.to_string_lossy();
    let output = ["--secret-output", &*path];
    let error = failure(
        &world.run(&args(CREATE, &[&["--scope", "lost"][..], &output].concat())),
        1,
    );
    assert!(error.contains("`--scope`: there is no scope"), "{error}");
    let words = args(
        "airs badges create --file",
        &[&[&*file][..], &output].concat(),
    );
    let error = failure(&world.run(&words), 1);
    assert!(error.contains("`scope`: there is no scope"), "{error}");
    for (token, why) in [
        (json!(""), "did not send its `token`"),
        (json!("****"), "did not send its `token`"),
        (json!("sk-****12"), "did not send its `token`"),
        (Value::Null, "did not send its `token`"),
        (json!("q7z"), "fewer than 4"),
    ] {
        let there = json!({"name": "lab", "token": token});
        world.expect(Expect::get("/scopes/lab"), 200, there);
        let words = args(CREATE, &[&["--scope", "lab"][..], &output].concat());
        let error = failure(&world.run(&words), 1);
        assert!(error.contains(why), "{error}");
        assert!(!error.contains("q7z"), "{error}");
    }
    assert!(!world.path("secret").exists());
    world.done();
}

#[test]
fn a_lost_secret_is_reported_with_the_state_that_it_leaves() {
    let world = World::new(3);
    let path = world.path("secret");
    let path = path.to_string_lossy();
    let words = args(CREATE, &["--token-stdin", "--secret-output", &path]);
    for (status, answer, expected) in [
        (
            500,
            json!({}),
            Some("the secret that it made is lost and the badge is there without it"),
        ),
        (
            200,
            json!({"id": "7"}),
            Some("did not send `made`; the badge is there without it"),
        ),
        (400, json!({}), None),
    ] {
        world.expect(Expect::post("/badges").any_body(), status, answer);
        let error = failure(&world.run_with(&words, TOKEN), 1);
        match expected {
            Some(state) => assert!(error.contains(state), "{error}"),
            None => assert!(!error.contains("badge is there"), "{error}"),
        }
    }
    world.done();
}
