//! `export`.

use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;

const EXPORT: &str = "firewalls objects addresses export";

fn export<'a>(more: &[&'a str]) -> Vec<&'a str> {
    let mut words = args(EXPORT, more);
    words.extend(TEXAS);
    words
}

fn two(world: &World) {
    let mut inherited = address(3, "from-above");
    inherited["folder"] = "All".into();
    let items = [address(1, "a"), address(2, "no"), inherited];
    world.expect(page_of_texas(0, 3), 200, page(items, 3));
}

#[test]
fn everything_in_the_container_is_exported_as_yaml_or_json() {
    let world = World::new(2);
    two(&world);
    let run = world.run(&export(&[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let yaml = run.stdout_text();
    assert!(
        yaml.contains("name: a\n") && yaml.contains("name: \"no\"\n"),
        "{yaml}"
    );
    assert!(!yaml.contains("from-above"), "{yaml}");
    assert!(
        run.stderr_text().contains("left out 1 address"),
        "{}",
        run.stderr_text()
    );

    two(&world);
    let run = world.run(&export(&["--output", "json"]));
    assert_eq!(names(&data(&run)), ["a", "no"]);
    world.done();
}

#[test]
fn a_new_file_is_private_and_an_old_one_is_not_lost() {
    let world = World::new(3);
    let path = world.path("out.yaml");
    let typed = path.to_str().unwrap();
    two(&world);
    let run = world.run(&export(&["--to-file", typed]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(run.stdout_text(), "");
    assert!(run.stderr_text().contains("exported 2 addresses"));
    let mode = fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

    // Nothing is asked of the service before the question about the file.
    fs::write(&path, "mine").unwrap();
    let error = failure(&world.run(&export(&["--to-file", typed])), 1);
    assert!(error.contains("--force"), "{error}");
    assert_eq!(
        world.answer(&export(&["--to-file", typed]), "n\n").code(),
        Some(1)
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine");

    // A failed export leaves the old file.
    world.expect(page_of_texas(0, 3), 400, json!({}));
    failure(&world.run(&export(&["--to-file", typed, "--force"])), 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine");

    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    two(&world);
    let run = world.run(&export(&["--to-file", typed, "--force"]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(fs::read_to_string(&path).unwrap().contains("name: a"));
    let mode = fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    world.done();
}

#[test]
fn an_export_needs_a_container_or_an_id() {
    let world = World::new(0);
    for more in [&[][..], &["web"]] {
        let error = failure(&world.run(&args(EXPORT, more)), 2);
        assert!(error.contains("`--folder`, `--snippet`"), "{error}");
    }
    world.done();
}

#[test]
fn only_an_ordinary_file_is_replaced() {
    let world = World::new(1);
    let kept = world.file("kept", "mine");
    symlink(&kept, world.path("link")).unwrap();
    for name in ["link", "."] {
        let path = world.path(name);
        let more = ["--to-file", path.to_str().unwrap(), "--force"];
        let error = failure(&world.run(&export(&more)), 1);
        assert!(error.contains("ordinary file"), "{error}");
    }
    assert_eq!(fs::read_to_string(&kept).unwrap(), "mine");
    two(&world);
    let path = world.path("missing/out.yaml");
    let error = failure(
        &world.run(&export(&["--to-file", path.to_str().unwrap()])),
        1,
    );
    assert!(error.contains("folder does not exist"), "{error}");
    world.done();
}

#[test]
fn an_empty_export_is_an_empty_list_that_can_be_imported() {
    let world = World::new(1);
    world.expect(page_of_texas(0, 3), 200, page([], 0));
    let run = world.run(&export(&[]));
    assert_eq!(run.stdout_text().trim(), "[]");
    let import = args(
        "firewalls objects addresses import --output json --file -",
        &[],
    );
    assert_eq!(
        data(&world.run_with(&import, &run.stdout_text())),
        json!([])
    );
    world.done();
}

#[test]
fn secrets_are_left_out_and_cannot_be_imported() {
    let world = World::new(1);
    let list = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
    world.expect(
        list("1"),
        200,
        json!({"data": [{"app_id": "x", "title": "web"}]}),
    );
    world.expect(list("2"), 200, json!({"data": []}));
    // The list leaves out fields.
    let whole = json!({
        "app_id": "x", "title": "web", "api_key": "hunter2-s3cret", "mode": "alert",
        "headers": {"a": {"value": "other-s3cret"}, "b": {"value": "abc"}},
    });
    world.expect(Expect::get("/apps/x"), 200, whole);
    let run = world.run(&args("airs apps export", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let yaml = run.stdout_text();
    assert_eq!(yaml.matches("[redacted]").count(), 3, "{yaml}");
    assert!(yaml.contains("mode: alert"), "{yaml}");
    for secret in ["hunter2", "other-s3cret", "abc"] {
        assert!(!yaml.contains(secret), "{yaml}");
    }
    assert!(run.stderr_text().contains("had a secret"));

    let run = world.run_with(&args("airs apps import --file -", &[]), &yaml);
    let error = failure(&run, 1);
    assert!(error.contains("`api_key` is `[redacted]`"), "{error}");
    world.done();
}

#[test]
fn one_item_and_a_singleton_are_exported_without_a_list() {
    let world = World::new(2);
    let request = Expect::get(format!("/addresses/{}", uuid(1)));
    world.expect(request, 200, address(1, "web"));
    let run = world.run(&args(EXPORT, &[&uuid(1), "--output", "json"]));
    assert_eq!(data(&run)["name"], "web");
    world.expect(Expect::get("/settings"), 200, json!({"timeout": 5}));
    let run = world.run(&args("sase deployment settings export", &[]));
    assert_eq!(run.stdout_text(), "timeout: 5\n");
    world.done();
}

/// Without a word, the file would look complete.
#[test]
fn an_item_that_is_gone_before_it_is_read_fails_the_export() {
    let world = World::new(1);
    let list = |page: &str| Expect::get("/apps").query("page", page).query("size", "2");
    let both = json!([{"app_id": "x", "title": "web"}, {"app_id": "y", "title": "mail"}]);
    world.expect(list("1"), 200, json!({"data": both}));
    world.expect(list("2"), 200, json!({"data": []}));
    world.expect(Expect::get("/apps/x"), 200, both[0].clone());
    world.expect(Expect::get("/apps/y"), 404, json!({}));
    let error = failure(&world.run(&args("airs apps export", &[])), 1);
    for text in ["the app mail (ID y)", "nothing was exported"] {
        assert!(error.contains(text), "{error}");
    }
    world.done();
}
