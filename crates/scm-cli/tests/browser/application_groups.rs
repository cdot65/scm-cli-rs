use super::*;

fn group() -> Value {
    json!({
        "id": id("AG", 1), "name": "loading", "description": "All of the quay",
        "applications": [{"id": id("AP", 1), "name": "manifest", "type": "custom"}],
    })
}

#[test]
fn a_group_is_shown_in_the_form_that_a_change_takes() {
    let world = World::new(2);
    world.expect(page("/application-groups"), 200, listed(&[group()]));
    let run = world.run("application-groups list --output table", &[]);
    assert!(
        run.stdout_text().contains("All of the quay"),
        "{}",
        run.stderr_text()
    );
    world.expect(
        one(&format!("/application-groups/{}", id("AG", 1))),
        200,
        group(),
    );
    let shown = data(&world.run("application-groups get --output json", &[&id("AG", 1)]));
    assert_eq!(shown["applications"], json!([id("AP", 1)]));
    assert_eq!(shown["names"], json!({id("AP", 1): "manifest"}));
    world.done();
}

const PATH: &str = "/seb-api/v1/application-groups";

fn with(applications: &[usize]) -> Value {
    let mut group = group();
    let applications = applications.iter();
    group["applications"] = applications
        .map(|number| json!({"id": id("AP", *number), "name": format!("app {number}")}))
        .collect();
    group
}

fn search(name: &str, found: &[Value]) -> (Expect, Value) {
    let request = one("/applications").query("limit", "1000");
    (request.query("name", name), listed(found))
}

/// The list of applications has the catalog in it, so each name is one request.
#[test]
fn an_application_is_added_and_removed_by_name() {
    let world = World::new(1);
    let path = format!("{PATH}/{}", id("AG", 1));
    world.expect(Expect::get(&path), 200, with(&[1, 2]));
    let catalog = json!({"id": id("AP", 3), "name": "GitHub", "type": "catalog"});
    let other = json!({"id": id("AP", 4), "name": "GitHub Pages", "type": "catalog"});
    let (request, answer) = search("GitHub", &[other, catalog]);
    world.expect(request, 200, answer);
    let own = json!({"id": id("AP", 1), "name": "app 1", "type": "custom"});
    let (request, answer) = search("app 1", &[own]);
    world.expect(request, 200, answer);
    let body = json!({"applications": [id("AP", 2), id("AP", 3)]});
    world.expect(Expect::patch(&path).json(body), 200, json!({}));
    // In another order, which means the same.
    world.expect(Expect::get(&path), 200, with(&[3, 2]));
    let run = world.run(
        "application-groups update --output json --add-application GitHub --remove-application",
        &["app 1", &id("AG", 1)],
    );
    assert_eq!(
        data(&run)["applications"],
        json!([id("AP", 3), id("AP", 2)])
    );
    world.done();
}

#[test]
fn an_application_that_is_not_there_afterwards_is_an_error() {
    let world = World::new(1);
    let body = json!({"name": "loading", "applications": [id("AP", 1), id("AP", 2)]});
    for number in [1, 2] {
        let path = format!("/applications/{}", id("AP", number));
        let application =
            json!({"id": id("AP", number), "name": format!("app {number}"), "type": "custom"});
        world.expect(one(&path), 200, application);
    }
    world.expect(
        Expect::post(PATH).json(body),
        201,
        json!({"id": id("AG", 1)}),
    );
    world.expect(
        Expect::get(format!("{PATH}/{}", id("AG", 1))),
        200,
        with(&[1]),
    );
    let run = world.run(
        "application-groups create --name loading --application",
        &[&id("AP", 1), "--application", &id("AP", 2)],
    );
    let error = failure(&run, 1);
    assert!(
        error.contains("`applications` is not what was asked for"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_group_is_deleted() {
    let world = World::new(3);
    let path = format!("{PATH}/{}", id("AG", 1));
    world.expect(Expect::get(&path).times(2), 200, group());
    let run = world.run("application-groups delete", &[&id("AG", 1)]);
    assert!(failure(&run, 1).contains("--force"));
    world.expect(Expect::delete(&path), 200, json!({}));
    let run = world.run("application-groups delete --force", &[&id("AG", 1)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// `import` finds the applications before it changes anything.
#[test]
fn an_import_takes_names_of_applications() {
    let world = World::new(1);
    let file = world.sandbox.home().join("groups.json");
    let new = json!([{"name": "loading", "applications": ["GitHub"]}]);
    assert!(fs::write(&file, new.to_string()).is_ok());
    world.expect(whole_page("/application-groups"), 200, listed(&[]));
    let catalog = json!({"id": id("AP", 3), "name": "GitHub", "type": "catalog"});
    let (request, answer) = search("GitHub", &[catalog]);
    world.expect(request, 200, answer);
    // Once more for the body of the new one, now by the ID.
    let path = format!("/applications/{}", id("AP", 3));
    let catalog = json!({"id": id("AP", 3), "name": "GitHub", "type": "catalog"});
    world.expect(one(&path), 200, catalog);
    let body = json!({"name": "loading", "applications": [id("AP", 3)]});
    world.expect(
        Expect::post(PATH).json(body),
        201,
        json!({"id": id("AG", 1)}),
    );
    world.expect(
        Expect::get(format!("{PATH}/{}", id("AG", 1))),
        200,
        with(&[3]),
    );
    let run = world.run(
        "application-groups import --output json --file",
        &[&file.display().to_string()],
    );
    assert_eq!(data(&run)[0]["result"], "created");
    world.done();
}

/// `NoSuchApp` is not looked for, because the group that names it stays as it is.
#[test]
fn an_import_that_skips_a_group_does_not_look_for_its_applications() {
    let world = World::new(1);
    let file = world.sandbox.home().join("groups.json");
    let groups = json!([
        {"name": "loading", "applications": ["NoSuchApp"]},
        {"name": "unloading", "applications": ["GitHub"]},
    ]);
    assert!(fs::write(&file, groups.to_string()).is_ok());
    world.expect(whole_page("/application-groups"), 200, listed(&[group()]));
    let catalog = json!({"id": id("AP", 3), "name": "GitHub", "type": "catalog"});
    let (request, answer) = search("GitHub", std::slice::from_ref(&catalog));
    world.expect(request, 200, answer);
    world.expect(one(&format!("/applications/{}", id("AP", 3))), 200, catalog);
    let body = json!({"name": "unloading", "applications": [id("AP", 3)]});
    world.expect(
        Expect::post(PATH).json(body),
        201,
        json!({"id": id("AG", 2)}),
    );
    let mut created = with(&[3]);
    created["id"] = id("AG", 2).into();
    created["name"] = "unloading".into();
    world.expect(Expect::get(format!("{PATH}/{}", id("AG", 2))), 200, created);
    let run = world.run(
        "application-groups import --if-exists skip --output json --file",
        &[&file.display().to_string()],
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let report = data(&run);
    assert_eq!(report[0]["result"], "skipped", "{report}");
    assert_eq!(report[1]["result"], "created", "{report}");
    world.done();
}
