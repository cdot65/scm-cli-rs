use super::*;

const PATH: &str = "/configuration-management/export-to-terraform";
const TEXT: &str = "import {\n  to = pb_user_group.crew\n  id = \"0UG1\"\n}\n";

fn text() -> Reply {
    Reply::empty(200)
        .header("content-type", "text/plain")
        .body(TEXT)
}

#[test]
fn the_text_is_shown_as_it_is() {
    let world = World::new(2);
    world.reply(one(PATH), text());
    let run = world.run("export-terraform", &[]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(run.stdout_text(), TEXT);
    world.reply(one(PATH), text());
    let run = world.run("export-terraform --output json", &[]);
    assert_eq!(data(&run), json!({"terraform": TEXT}));
    world.done();
}

#[test]
fn a_part_goes_to_a_file_that_only_the_user_can_read() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new(1);
    let request = one(PATH)
        .query("resourceType", "pb_user_group")
        .query("includeBaselineRules", "false");
    world.reply(request, text());
    let file = world.sandbox.home().join("import.tf");
    let words = "export-terraform --resource-type pb_user_group --without-baseline-rules --to-file";
    let run = world.run(words, &[&file.to_string_lossy()]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(run.stdout_text(), "");
    assert_eq!(fs::read_to_string(&file).unwrap(), TEXT);
    let mode = fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    // It is there now, so another run asks, before it sends anything.
    let error = failure(&world.run(words, &[&file.to_string_lossy()]), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();
}

#[test]
fn an_answer_that_cannot_be_an_export_is_a_failure() {
    let world = World::new(1);
    let answer = json!({"error": {"code": "RESPONSE_TOO_LARGE", "message": "x"}});
    world.expect(one(PATH), 500, answer);
    let error = failure(&world.run("export-terraform", &[]), 1);
    assert!(error.contains("--resource-type"), "{error}");
    world.done();

    let world = World::new(1);
    world.reply(one(PATH), Reply::empty(200));
    let file = world.sandbox.home().join("import.tf");
    let run = world.run("export-terraform --to-file", &[&file.to_string_lossy()]);
    let error = failure(&run, 1);
    assert!(error.contains("empty"), "{error}");
    assert!(!file.exists());
    world.done();
}
