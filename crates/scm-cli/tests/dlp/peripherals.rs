use super::*;

const PATH: &str = "/v2/api/peripherals";
const ID: &str = "000000000000000000000007";

fn path() -> String {
    format!("{PATH}/{ID}")
}

/// As the service would send it, with null for what a USB device does not have.
fn stick() -> Value {
    json!({
        "id": ID, "name": "blue stick", "description": null, "type": "usb", "version": 1, "groups": ["guests"],
        "vendor_id": "0a1b", "product_id": "2c3d", "serial_number": "S-1", "model_name": null,
        "manufacturer_name": null, "printer_type": null, "printer_name": null, "ip_address": null,
        "server_address": null, "directory_path": null, "audit_metadata": {"created_at": 1, "updated_at": 2},
    })
}

#[test]
fn a_list_sends_the_types_in_one_text() {
    let world = World::new(1);
    let request = page(PATH, 0)
        .query("peripheral-type", "usb,printer")
        .query("with-groups", "true");
    world.expect(request, 200, listed(&[stick()]));
    let words = "peripherals list --type usb --type printer --with-groups --output json";
    assert_eq!(data(&world.run(words, &[]))[0]["groups"], json!(["guests"]));
    world.done();
}

#[test]
fn each_type_can_be_made_with_flags() {
    for (flags, body) in [
        (
            "--type usb --vendor-id 0a1b --product-id 2c3d --serial-number S-1",
            json!({"type": "usb", "vendor_id": "0a1b", "product_id": "2c3d", "serial_number": "S-1"}),
        ),
        (
            "--type printer --printer-type network --ip-address 192.0.2.7",
            json!({"type": "printer", "printer_type": "network", "ip_address": "192.0.2.7"}),
        ),
        (
            "--type network_share --server-address files.example.com --directory-path /plans",
            json!({"type": "network_share", "server_address": "files.example.com", "directory_path": "/plans"}),
        ),
    ] {
        let world = World::new(1);
        let mut body = body;
        body["name"] = "thing".into();
        let mut made = body.clone();
        made["id"] = ID.into();
        world.expect(Expect::post(PATH).json(body), 200, made.clone());
        world.expect(Expect::get(path()), 200, made);
        let words = format!("peripherals create --name thing --output json {flags}");
        assert_eq!(data(&world.run(&words, &[]))["id"], ID);
        world.done();
    }
}

#[test]
fn what_does_not_fit_the_type_is_never_sent() {
    let long = "x".repeat(129);
    for (words, name, said) in [
        ("--type printer", "x", "`printer_type`"),
        ("--type network_share", "x", "`server_address`"),
        ("--type usb --server-address a", "x", "`server_address`"),
        (
            "--type network_share --server-address a --serial-number b",
            "x",
            "`serial_number`",
        ),
        ("--type usb", &*long, "`name`"),
    ] {
        let world = World::new(0);
        let words = format!("peripherals create --dry-run {words} --name");
        let error = failure(&world.run(&words, &[name]), 1);
        assert!(error.contains(said), "{error}");
        // There is nothing to replace.
        assert!(!error.contains("`replace`"), "{error}");
        world.done();
    }
}

#[test]
fn an_update_sends_the_whole_peripheral() {
    let world = World::new(1);
    let mut after = stick();
    after["description"] = "Of the guests".into();
    let body = json!({
        "type": "usb", "name": "blue stick", "description": "Of the guests", "vendor_id": "0a1b",
        "product_id": "2c3d", "serial_number": "S-1",
    });
    world.expect(page(PATH, 0), 200, listed(&[stick()]));
    world.expect(Expect::get(path()), 200, stick());
    world.expect(Expect::put(path()).json(body), 200, after.clone());
    world.expect(Expect::get(path()), 200, after);
    let words = "peripherals update --output json --description";
    let run = world.run(words, &["Of the guests", "blue stick"]);
    assert_eq!(data(&run)["description"], "Of the guests");
    world.done();
}

/// The service writes an empty text for some fields that are not set.
#[test]
fn an_empty_field_of_another_type_stops_no_change() {
    let world = World::new(1);
    let mut before = stick();
    before["server_address"] = "".into();
    let mut after = before.clone();
    after["description"] = "Of the guests".into();
    let body = json!({
        "type": "usb", "name": "blue stick", "description": "Of the guests", "vendor_id": "0a1b",
        "product_id": "2c3d", "serial_number": "S-1",
    });
    world.expect(page(PATH, 0), 200, listed(&[before.clone()]));
    world.expect(Expect::get(path()), 200, before);
    world.expect(Expect::put(path()).json(body), 200, after.clone());
    world.expect(Expect::get(path()), 200, after);
    let words = "peripherals update --description";
    let run = world.run(words, &["Of the guests", "blue stick"]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// A change cannot send the groups, so nobody knows whether it clears them.
#[test]
fn groups_that_a_change_loses_are_a_failure() {
    let world = World::new(1);
    // The list has the groups only if it is asked for them.
    let mut listed_stick = stick();
    listed_stick["groups"] = Value::Null;
    let mut after = stick();
    after["description"] = "x".into();
    after["groups"] = json!([]);
    world.expect(page(PATH, 0), 200, listed(&[listed_stick]));
    world.expect(Expect::get(path()), 200, stick());
    world.expect(Expect::put(path()).any_body(), 200, after.clone());
    world.expect(Expect::get(path()), 200, after);
    let words = "peripherals update --description x";
    let error = failure(&world.run(words, &["blue stick"]), 1);
    assert!(error.contains("`groups`"), "{error}");
    world.done();
}

#[test]
fn a_deletion_asks_and_says_what_scm_cannot_know() {
    let world = World::new(1);
    world.expect(Expect::get(path()), 200, stick());
    let error = failure(&world.run("peripherals delete", &[ID]), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();
    let world = World::new(1);
    world.expect(Expect::get(path()), 200, stick());
    let run = world.run("peripherals delete --dry-run", &[ID]);
    let status = run.stderr_text();
    let said = "which an endpoint policy may still use";
    assert!(status.contains(said), "{status}");
    world.done();
}

#[test]
fn an_export_can_be_imported() {
    let world = World::new(2);
    let file = world.sandbox.home().join("devices.yaml");
    let file = file.to_string_lossy();
    world.expect(page(PATH, 0).times(2), 200, listed(&[stick()]));
    world.expect(Expect::get(path()).times(2), 200, stick());
    let run = world.run("peripherals export --to-file", &[&file]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let run = world.run("peripherals import --file", &[&file]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stdout_text().contains("unchanged"));
    world.done();
}
