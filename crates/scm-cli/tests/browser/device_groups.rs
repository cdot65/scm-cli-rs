use super::*;

fn group() -> Value {
    json!({
        "id": id("DG", 1), "name": "wharf", "platform": "Desktop Browser", "updatedAt": "2026-02-01T00:00:00Z",
        "attributes": {"osPassword": {"enabled": true, "minLength": 8}, "serialNumber": {"enabled": true, "serials": ["SER1AL"]}},
    })
}

#[test]
fn a_list_passes_the_platform_on() {
    let world = World::new(1);
    let request = page("/device-groups").query("deviceGroup.platform", "Desktop Browser");
    world.expect(request, 200, listed(&[group()]));
    let run = world.run(
        "device-groups list --output table --platform",
        &["Desktop Browser"],
    );
    assert!(run.stdout_text().contains("wharf"), "{}", run.stderr_text());
    world.done();
}

#[test]
fn a_group_is_found_by_name_and_has_its_attributes_in_json() {
    let world = World::new(1);
    let list = one("/device-groups").query("limit", "1000");
    world.expect(list, 200, listed(&[group()]));
    world.expect(
        one(&format!("/device-groups/{}", id("DG", 1))),
        200,
        group(),
    );
    assert_eq!(
        data(&world.run("device-groups get wharf --output json", &[])),
        group()
    );
    world.done();
}

/// The vendor names no greatest number of devices, and the SDK reads 8 MiB by itself.
#[test]
fn a_group_can_have_very_many_devices() {
    let world = World::new(1);
    let mut group = group();
    group["devices"] = (0..280_000).map(|number| id("DV", number)).collect();
    assert!(group.to_string().len() > 8 << 20);
    world.expect(page("/device-groups"), 200, listed(&[group]));
    let run = world.run("device-groups list --output table", &[]);
    assert!(run.stdout_text().contains("wharf"), "{}", run.stderr_text());
    world.done();
}

const PATH: &str = "/seb-api/v1/device-groups";

fn file(world: &World, item: &Value) -> String {
    let file = world.sandbox.home().join("group.json");
    assert!(fs::write(&file, item.to_string()).is_ok());
    file.display().to_string()
}

#[test]
fn a_change_of_the_name_sends_only_that() {
    let world = World::new(1);
    let path = format!("{PATH}/{}", id("DG", 1));
    world.expect(Expect::get(&path), 200, group());
    world.expect(
        Expect::patch(&path).json(json!({"name": "pier"})),
        200,
        json!({}),
    );
    let mut now = group();
    now["name"] = "pier".into();
    now["updatedAt"] = "2026-03-01T00:00:00Z".into();
    world.expect(Expect::get(&path), 200, now);
    data(&world.run(
        "device-groups update --name pier --output json",
        &[&id("DG", 1)],
    ));
    world.done();
}

#[test]
fn a_replacement_has_the_platform_and_turns_the_rest_off() {
    let path = format!("{PATH}/{}", id("DG", 1));
    let attributes = json!({"osPassword": {"enabled": true, "minLength": 9}});
    let given = json!({"name": "wharf", "attributes": attributes});
    // The service adds a word of its own, and shows what is off or leaves it out.
    let off = json!({"osPassword": {"enabled": true, "minLength": 9, "negate": false}, "serialNumber": {"enabled": false}});
    let kept = json!({"osPassword": {"enabled": true, "minLength": 9}, "serialNumber": {"enabled": true, "serials": ["SER1AL"]}});
    for (after, code) in [(off, 0), (kept, 1)] {
        let world = World::new(1);
        world.expect(Expect::get(&path), 200, group());
        let mut body = given.clone();
        body["platform"] = "Desktop Browser".into();
        world.expect(Expect::put(&path).json(body), 200, json!({}));
        let mut now = group();
        now["attributes"] = after;
        world.expect(Expect::get(&path), 200, now);
        let file = file(&world, &given);
        let run = world.run("device-groups replace", &[&id("DG", 1), "--file", &file]);
        let error = run.stderr_text();
        assert_eq!(run.code(), Some(code), "{error}");
        assert!(!error.contains("SER1AL"), "{error}");
        world.done();
    }
}

#[test]
fn an_import_sends_each_attribute_that_differs_as_a_whole() {
    let world = World::new(1);
    let path = format!("{PATH}/{}", id("DG", 1));
    let given = json!([{"name": "wharf", "attributes": {"osPassword": {"minLength": 9}}}]);
    world.expect(whole_page("/device-groups"), 200, listed(&[group()]));
    world.expect(Expect::get(&path), 200, group());
    let body = json!({"attributes": {"osPassword": {"enabled": true, "minLength": 9}}});
    world.expect(Expect::patch(&path).json(body), 200, json!({}));
    let mut now = group();
    now["attributes"]["osPassword"]["minLength"] = 9.into();
    world.expect(Expect::get(&path), 200, now);
    let file = file(&world, &given);
    let run = world.run("device-groups import --output json --file", &[&file]);
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

#[test]
fn a_new_group_needs_a_platform() {
    let world = World::new(1);
    let run = world.run("device-groups create --name wharf", &[]);
    assert!(failure(&run, 2).contains("--platform"));
    let body = json!({"name": "wharf", "platform": "Desktop Browser"});
    world.expect(
        Expect::post(PATH).json(body),
        201,
        json!({"id": id("DG", 1)}),
    );
    let path = format!("{PATH}/{}", id("DG", 1));
    world.expect(Expect::get(&path), 200, group());
    let run = world.run(
        "device-groups create --name wharf --output json --platform",
        &["Desktop Browser"],
    );
    data(&run);
    world.done();
}

/// As a real tenant answered: each attribute gets `negate`, and `devices` has nobody.
#[test]
fn what_the_service_adds_to_a_group_is_no_failure() {
    let world = World::new(1);
    let path = format!("{PATH}/{}", id("DG", 1));
    let on = json!({"enabled": true, "negate": false});
    let with = |attributes: Value| {
        let mut group = group();
        group["attributes"] = attributes;
        group["devices"] = json!([]);
        group
    };
    let before = with(json!({"screenLock": on, "serialNumber": on}));
    world.expect(Expect::get(&path), 200, before);
    world.expect(Expect::put(&path).any_body(), 200, json!({}));
    let now = with(json!({"screenLock": on, "systemIntegrity": on}));
    world.expect(Expect::get(&path), 200, now);
    let on = json!({"enabled": true});
    let given = json!({"name": "wharf", "attributes": {"screenLock": on, "systemIntegrity": on}});
    let file = file(&world, &given);
    let run = world.run("device-groups replace", &[&id("DG", 1), "--file", &file]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// What the file says to be off must not come back as on.
#[test]
fn an_attribute_that_the_service_negates_is_a_failure() {
    for (negate, code) in [(false, 0), (true, 1)] {
        let world = World::new(1);
        let lock = |negate: bool| json!({"screenLock": {"enabled": true, "negate": negate}});
        let given =
            json!({"name": "wharf", "platform": "Desktop Browser", "attributes": lock(false)});
        world.expect(
            Expect::post(PATH).any_body(),
            201,
            json!({"id": id("DG", 1)}),
        );
        let mut now = group();
        now["attributes"] = lock(negate);
        world.expect(Expect::get(format!("{PATH}/{}", id("DG", 1))), 200, now);
        let file = file(&world, &given);
        let run = world.run("device-groups create --file", &[&file]);
        assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
        world.done();
    }
}

#[test]
fn a_group_with_everything_off_can_come_back_without_attributes() {
    let world = World::new(1);
    let path = format!("{PATH}/{}", id("DG", 1));
    world.expect(Expect::get(&path), 200, group());
    world.expect(Expect::put(&path).any_body(), 200, json!({}));
    let mut now = group();
    now["attributes"] = Value::Null;
    world.expect(Expect::get(&path), 200, now);
    let given = json!({"name": "wharf", "attributes": {"screenLock": {"enabled": false}}});
    let file = file(&world, &given);
    let run = world.run("device-groups replace", &[&id("DG", 1), "--file", &file]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}
