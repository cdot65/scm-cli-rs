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
