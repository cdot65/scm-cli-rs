use super::*;

const HEADER: &str = "Bearer hush-11cc22dd33ee";

fn plugin(header: &str) -> Value {
    json!({
        "events": [{
            "eventType": "loginFail", "requestUrl": "https://quay.example/login",
            "headers": [{"name": "X-Quay", "content": header}],
        }],
        "links": [], "elements": [],
    })
}

fn record(header: &str) -> Value {
    json!({
        "id": "plugin-1", "applicationId": id("AP", 1), "createTime": "2026-02-01T00:00:00Z",
        "updateTime": "2026-02-01T00:00:00Z", "plugin": plugin(header),
    })
}

fn path() -> String {
    format!("/applications/{}/plugins", id("AP", 1))
}

fn file(world: &World, item: &Value) -> String {
    let path = world.sandbox.home().join("plugin.json");
    assert!(fs::write(&path, item.to_string()).is_ok());
    path.to_string_lossy().into_owned()
}

#[test]
fn a_header_is_hidden_wherever_a_plugin_shows() {
    let world = World::new(2);
    let mut item = record(HEADER);
    let address = "https://quay.example/login?access_token=hush99aa77bb55";
    item["plugin"]["events"][0]["triggerUrl"] = address.into();
    let list = json!({"data": [item]});
    world.expect(one("/applications/plugins"), 200, list);
    world.expect(one(&path()), 200, item);
    let list = world.run("application-plugins list --output json", &[]);
    assert_eq!(data(&list)[0]["applicationId"], id("AP", 1));
    let get = world.run("application-plugins get --output json", &[&id("AP", 1)]);
    assert_eq!(
        data(&get)["plugin"]["events"][0]["headers"][0]["content"],
        "[redacted]"
    );
    for run in [list, get] {
        assert!(!run.stdout_text().contains("hush"), "{}", run.stdout_text());
    }
    world.done();
}

#[test]
fn the_file_of_a_new_one_names_the_application() {
    let world = World::new(1);
    let given = json!({"applicationId": id("AP", 1), "plugin": plugin(HEADER)});
    let request = Expect::post(format!("/seb-api/v1{}", path()));
    let request = request.json(json!({"plugin": plugin(HEADER)}));
    world.expect(request, 201, json!({"pluginId": "plugin-1"}));
    // What the service adds is no fault.
    let mut now = record(HEADER);
    now["plugin"]["events"][0]["triggerOnFail"] = false.into();
    world.expect(one(&path()), 200, now);
    let file = file(&world, &given);
    let run = world.run(
        "application-plugins create --debug --output json --file",
        &[&file],
    );
    assert_eq!(data(&run)["id"], "plugin-1");
    assert!(
        run.stderr_text().contains("no part of the draft"),
        "{}",
        run.stderr_text()
    );
    for text in [&*run.stdout_text(), &run.stderr_text(), &world.traced()] {
        assert!(!text.contains("hush"), "{text}");
    }
    world.done();

    let world = World::new(1);
    let request = Expect::post(format!("/seb-api/v1{}", path())).any_body();
    world.expect(request, 409, json!({}));
    let file = self::file(&world, &given);
    let error = failure(&world.run("application-plugins create --file", &[&file]), 1);
    assert!(error.contains("application-plugins replace"), "{error}");
    world.done();

    let world = World::new(0);
    let file = self::file(&world, &json!({"plugin": plugin(HEADER)}));
    let error = failure(
        &world.run("application-plugins create --dry-run --file", &[&file]),
        1,
    );
    assert!(error.contains("applicationId"), "{error}");
    world.done();
}

#[test]
fn a_plugin_is_replaced_as_a_whole() {
    let other = "Bearer hush-55ff66aa77bb";
    let world = World::new(1);
    world.expect(one(&path()), 200, record(HEADER));
    let request = Expect::put(format!("/seb-api/v1{}", path()));
    let request = request.json(json!({"plugin": plugin(other)}));
    world.expect(request, 200, json!({"pluginId": "plugin-1"}));
    world.expect(one(&path()), 200, record(other));
    let file = file(&world, &json!({"plugin": plugin(other)}));
    let run = world.run(
        "application-plugins replace",
        &[&id("AP", 1), "--file", &file],
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();

    // The service kept the old one without a word.
    let world = World::new(1);
    let mut old = record(HEADER);
    old["plugin"]["events"] = json!([]);
    world.expect(one(&path()), 200, old.clone());
    world.expect(
        Expect::put(format!("/seb-api/v1{}", path())).any_body(),
        200,
        json!({}),
    );
    world.expect(one(&path()), 200, old);
    let file = self::file(&world, &json!({"plugin": plugin(other)}));
    let run = world.run(
        "application-plugins replace",
        &[&id("AP", 1), "--file", &file],
    );
    let error = failure(&run, 1);
    assert!(error.contains("not what was asked for"), "{error}");
    world.done();
}

#[test]
fn a_file_with_a_hidden_header_or_without_a_list_is_refused() {
    let world = World::new(0);
    let file = file(&world, &json!({"plugin": plugin("[redacted]")}));
    let run = world.run(
        "application-plugins replace",
        &[&id("AP", 1), "--file", &file],
    );
    failure(&run, 1);
    let file = self::file(
        &world,
        &json!({"applicationId": id("AP", 1), "plugin": {"enabled": true}}),
    );
    let error = failure(
        &world.run("application-plugins create --dry-run --file", &[&file]),
        1,
    );
    assert!(
        error.contains("events") && error.contains("elements"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_plugin_is_deleted_with_the_id_of_its_application() {
    let world = World::new(3);
    world.expect(one(&path()).times(2), 200, record(HEADER));
    let error = failure(&world.run("application-plugins delete", &[&id("AP", 1)]), 1);
    assert!(error.contains("--force"), "{error}");
    let request = Expect::delete(format!("/seb-api/v1{}", path()));
    world.expect(request, 200, json!({"pluginId": "plugin-1"}));
    let run = world.run("application-plugins delete --force", &[&id("AP", 1)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn there_is_no_update_that_could_change_nothing() {
    let world = World::new(0);
    failure(&world.run("application-plugins update", &[&id("AP", 1)]), 2);
    world.done();
}
