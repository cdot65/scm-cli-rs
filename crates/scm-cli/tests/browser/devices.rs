use super::*;

fn device() -> Value {
    json!({
        "id": id("DV", 1), "hostname": "tug-7", "status": "active", "osType": "macOS", "osVersion": "15.1",
        "lastSeen": "2026-02-01T00:00:00Z", "serialNumber": "SER1AL", "macAddresses": ["00:00:5e:00:53:01"],
        "ip": "192.0.2.7", "devicePassword": {"enabled": true, "passwordPolicy": {"minPasswordLength": 8}},
        "user": {"id": id("US", 1), "email": "anna@harbour.example"},
    })
}

#[test]
fn a_list_passes_its_filters_on() {
    let world = World::new(1);
    let request = page("/devices")
        .query("device.os_type", "macOS")
        .query("user.name", "Anna Boat");
    world.expect(request, 200, listed(&[device()]));
    let words = "devices list --os-type macOS --output table --user-name";
    let run = world.run(words, &["Anna Boat"]);
    let table = run.stdout_text();
    assert!(table.contains("tug-7") && table.contains("15.1"), "{table}");
    world.done();
}

/// The numbers of a device are private, so only JSON has them.
#[test]
fn only_json_has_the_numbers_of_a_device() {
    let world = World::new(2);
    let path = format!("/devices/{}", id("DV", 1));
    world.expect(one(&path).times(2), 200, device());
    let run = world.run("devices get", &[&id("DV", 1)]);
    let shown = run.stdout_text();
    assert!(
        shown.contains("tug-7") && shown.contains("anna@harbour.example"),
        "{shown}"
    );
    for private in ["SER1AL", "00:00:5e", "192.0.2.7"] {
        assert!(!shown.contains(private), "{shown}");
    }
    let shown = data(&world.run("devices get --output json", &[&id("DV", 1)]));
    assert_eq!(shown, device());
    world.done();
}
