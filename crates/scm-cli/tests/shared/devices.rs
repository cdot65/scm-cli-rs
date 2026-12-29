//! `firewalls setup devices`: the only part of `setup` that `sase` does not have. One real firewall was read, and its fields
//! have the names of the vendor's specification.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{World, data, done, failure, id, page, whole};

const PATH: &str = "/config/setup/v1/devices";

fn one(device: &Value) -> Expect {
    Expect::get(format!("{PATH}/{}", device["id"].as_str().unwrap_or("")))
}

/// With the misspelled name of the service.
fn firewall() -> Value {
    json!({
        "id": "007951000012345", "name": "fw-1", "display_name": "Harbour", "serial_number": "007951000012345", "folder": "Texas", "model": "PA-440",
        "hostname": "harbour-1", "is_connected": true, "connected_since": "2026-03-01T10:00:00Z",
        "software_version": "11.2.4", "labels": ["branch"], "snippets": [],
        "available_licensess": [
            {"feature": "Threat Prevention", "issued": "2026-01-02", "expires": "2027-01-02", "authcode": "gull-code-1"},
        ],
        "installed_licenses": [
            {"feature": "Support", "issued": "2026-01-02", "expires": "Never", "expired": "no", "authcode": "gull-code-2"},
        ],
    })
}

/// `device` without its auth codes, as `scm` shows it.
fn without_codes(mut device: Value) -> Value {
    for name in ["available_licensess", "installed_licenses"] {
        if let Some(licence) = device.pointer_mut(&format!("/{name}/0")) {
            licence["authcode"] = "[redacted]".into();
        }
    }
    device
}

#[test]
fn list_and_get_show_a_device() {
    let world = done(World::new(4));
    let device = firewall();
    let all = || page(0, std::slice::from_ref(&device), 1);
    world.expect(whole(PATH, "100"), all());
    let list = world.run("firewalls setup devices list --output json");
    assert_eq!(data(&list), json!([without_codes(device.clone())]));

    world.expect(whole(PATH, "100"), all());
    let table = world.run("ngfw setup devices ls --output table");
    for text in ["Harbour", "Texas", "PA-440", "true"] {
        assert!(table.stdout_text().contains(text), "{text}: {table:?}");
    }

    // By its name and by its ID, which was a serial number.
    for item in ["name", "id"] {
        world.expect(whole(PATH, "200"), all());
        world.expect(one(&device), device.clone());
        let item = device[item].as_str().unwrap();
        let get = world.run(&format!("firewalls setup devices get {item} --output json"));
        assert_eq!(data(&get), without_codes(device.clone()));
    }
    world.done();
}

#[test]
fn headings_are_words_and_not_names_of_fields() {
    let world = done(World::new(2));
    let device = firewall();
    world.expect(
        whole(PATH, "100"),
        page(0, std::slice::from_ref(&device), 1),
    );
    let list = world.run("firewalls setup devices list --output table");
    world.expect(
        whole(PATH, "200"),
        page(0, std::slice::from_ref(&device), 1),
    );
    world.expect(one(&device), device);
    let get = world.run("firewalls setup devices get fw-1 --output pretty");
    for (run, headings) in [
        (&list, &["Display name", "Serial number"][..]),
        (
            &get,
            &[
                "Display name:",
                "Serial number:",
                "Connected since:",
                "Software version:",
            ],
        ),
    ] {
        for heading in headings {
            assert!(run.stdout_text().contains(heading), "{heading}: {run:?}");
        }
    }
    world.done();
}

/// The service may know the name in another way than `scm`, so the names are compared here.
#[test]
fn list_by_name_reads_every_device() {
    let device = |number: usize| json!({"id": id(number), "name": format!("fw-{number}"), "folder": "Texas"});
    let first: Vec<_> = (1..=200).map(device).collect();
    let world = done(World::new(1));
    world.expect(whole(PATH, "200"), page(0, &first, 201));
    let second = Expect::get(PATH).query("limit", "200");
    world.expect(
        second.query("offset", "200"),
        page(200, &[device(201)], 201),
    );
    let list = world.run("firewalls setup devices list --name fw-201 --output json");
    assert_eq!(data(&list), json!([device(201)]));
    world.done();
}

/// By the vendor's specification, the service may send no pages at all.
#[test]
fn a_service_that_ignores_the_limit_gives_the_whole_list_or_an_error() {
    let device = |number: usize| json!({"id": id(number), "name": format!("fw-{number}"), "folder": "Texas"});
    let devices: Vec<_> = (1..=201).map(device).collect();
    let world = done(World::new(2));
    world.expect(whole(PATH, "200"), page(0, &devices, 201));
    let list = world.run("firewalls setup devices list --all --output json");
    assert_eq!(data(&list), json!(devices));

    // The same page once more, with a total that says that there is more.
    let first = &devices[..200];
    world.expect(whole(PATH, "200"), page(0, first, 400));
    let second = Expect::get(PATH).query("limit", "200");
    world.expect(second.query("offset", "200"), page(0, first, 400));
    let error = failure(&world.run("firewalls setup devices list --all"), 1);
    assert!(error.contains("same"), "{error}");
    world.done();
}

/// Each secret is in a place of its own: a licence in another form, a field that nobody has described, a text with
/// JSON in it, and an address.
#[test]
fn no_secret_of_a_device_is_shown() {
    let mut device = firewall();
    device["installed_licenses"] = json!([
        {"feature": "Support", "authcode": "gull-code-5", "code": 7_700_700_701_u64, "activation": "gull-code-3", "by": {"by": "gull-code-4"}},
    ]);
    device["availableLicenses"] = "gull-code-6".into();
    device["available_licenses"] = json!([{"feature": "Support", "authcode": "gull-code-7"}]);
    device["registration"] = "gull-code-8".into();
    device["dev_cert_detail"] =
        json!("{\"issuer\": \"Harbour CA\", \"private_key\": \"gull-code-9\"}");
    device["description"] = "see https://ann:gull-code-10@example.com/x".into();
    let world = done(World::new(9));
    let mut runs = Vec::new();
    for output in ["pretty", "table", "json"] {
        world.expect(
            whole(PATH, "100"),
            page(0, std::slice::from_ref(&device), 1),
        );
        runs.push(world.run(&format!(
            "firewalls setup devices list --debug --output {output}"
        )));
        world.expect(
            whole(PATH, "200"),
            page(0, std::slice::from_ref(&device), 1),
        );
        world.expect(one(&device), device.clone());
        runs.push(world.run(&format!(
            "firewalls setup devices get fw-1 --debug --output {output}"
        )));
        // An error that names two devices.
        let mut other = device.clone();
        other["id"] = id(2).into();
        world.expect(whole(PATH, "200"), page(0, &[device.clone(), other], 2));
        let several = world.run(&format!(
            "firewalls setup devices get fw-1 --debug --output {output}"
        ));
        failure(&several, 1);
        runs.push(several);
    }
    for run in &runs {
        let stderr = run.stderr_text();
        let trace = stderr
            .lines()
            .find_map(|line| line.split_once("debug trace: "))
            .map(|(_, path)| std::fs::read_to_string(path).unwrap());
        for shown in [run.stdout_text(), stderr.clone(), trace.unwrap().into()] {
            assert!(!shown.contains("gull-code"), "{shown}");
            assert!(!shown.contains("7700700701"), "{shown}");
        }
    }
    let shown = data(&runs[7]);
    assert_eq!(shown["registration"], "[redacted]");
    assert_eq!(shown["available_licenses"], "[redacted]");
    assert_eq!(shown["installed_licenses"][0]["feature"], "Support");
    assert_eq!(shown["dev_cert_detail"]["issuer"], "Harbour CA");
    world.done();
}

/// The vendor's specification insists on no field of a licence.
#[test]
fn a_licence_can_lack_its_dates() {
    let mut device = firewall();
    device["installed_licenses"] = json!([{"feature": "Support", "authcode": "gull-code-1"}]);
    let world = done(World::new(1));
    world.expect(whole(PATH, "100"), page(0, &[device], 1));
    let list = data(&world.run("firewalls setup devices list --output json"));
    let licence = &list[0]["installed_licenses"][0];
    assert_eq!(
        *licence,
        json!({"feature": "Support", "authcode": "[redacted]"})
    );
    world.done();
}

#[test]
fn a_device_that_the_sdk_cannot_read_is_an_error_that_names_a_cause() {
    let mut device = firewall();
    device["installed_licenses"] = json!([{"feature": 5, "authcode": "gull-code-1"}]);
    let world = done(World::new(2));
    world.expect(
        whole(PATH, "100"),
        page(0, &[firewall(), device.clone()], 2),
    );
    let list = failure(&world.run("firewalls setup devices list"), 1);
    world.expect(whole(PATH, "200"), page(0, &[firewall()], 1));
    world.expect(one(&device), device);
    let get = failure(&world.run("firewalls setup devices get fw-1"), 1);
    for error in [list, get] {
        assert!(
            error.contains("a setting of another type than scm knows"),
            "{error}"
        );
        assert!(!error.contains("gull-code"), "{error}");
    }
    world.done();
}

#[test]
fn a_list_without_a_total_is_an_error() {
    let world = done(World::new(2));
    for (words, limit) in [("list", "100"), ("get fw-1", "200")] {
        world.expect(
            whole(PATH, limit),
            json!({"data": [firewall()], "offset": 0, "limit": 200}),
        );
        let error = failure(&world.run(&format!("firewalls setup devices {words}")), 1);
        assert!(error.contains("did not say how many items"), "{error}");
    }
    world.done();
}

#[test]
fn nothing_makes_deletes_or_exports_a_device() {
    let world = done(World::new(0));
    for verb in ["create", "replace", "delete", "export", "import"] {
        let error = failure(&world.run(&format!("firewalls setup devices {verb}")), 2);
        assert!(error.contains("unknown command"), "{verb}: {error}");
    }
    let update = world.run("firewalls setup devices update --help");
    let update = update.stdout_text().replace('\n', " ");
    for says in [
        "On 2026-12-29, the description of one real firewall was changed and cleared",
        "another folder moves the firewall",
    ] {
        assert!(update.contains(says), "{update}");
    }
    // The service takes no other name.
    assert!(!update.contains("--name <NAME>"), "{update}");
    let help = world.run("firewalls setup devices --help");
    assert!(
        help.stdout_text()
            .contains("`list` and `get` were tried with one real firewall")
    );
    world.done();
}

/// Nobody knows what the service does with what is missing, so all that it takes goes back.
#[test]
fn update_sends_the_five_fields_that_the_service_takes() {
    let world = done(World::new(7));
    let there = |device: &Value| {
        world.expect(whole(PATH, "200"), page(0, std::slice::from_ref(device), 1));
        world.expect(one(device), device.clone());
    };
    let put = |body: Value| Expect::put(format!("{PATH}/007951000012345")).json(body);
    for (flags, name, description) in [
        ("--display-name Pier", "Pier", Value::Null),
        (
            "--description Dock --display-name Pier",
            "Pier",
            json!("Dock"),
        ),
    ] {
        let mut body =
            json!({"display_name": name, "folder": "Texas", "labels": ["branch"], "snippets": []});
        let mut changed = firewall();
        changed["display_name"] = name.into();
        if !description.is_null() {
            body["description"] = description.clone();
            changed["description"] = description;
        }
        there(&firewall());
        world.expect(put(body), changed.clone());
        let update =
            format!("firewalls setup devices update 007951000012345 {flags} --output json");
        let updated = world.run(&update);
        assert_eq!(data(&updated), without_codes(changed));
        assert!(
            updated
                .stderr_text()
                .contains("not live before it is pushed")
        );
    }

    // The service ignores an empty text and answers 200. It takes a space, and cuts it off.
    let mut described = firewall();
    described["description"] = json!("Dock");
    there(&described);
    let mut answer = firewall();
    answer["description"] = json!(" ");
    world.expect(
        put(
            json!({"display_name": "Harbour", "description": " ", "folder": "Texas", "labels": ["branch"],
            "snippets": []}),
        ),
        answer.clone(),
    );
    let cleared =
        world.run("firewalls setup devices update 007951000012345 --description= --output json");
    answer["description"] = json!("");
    assert_eq!(data(&cleared), without_codes(answer.clone()));

    there(&answer);
    let same = world.run("firewalls setup devices update 007951000012345 --description=");
    assert!(same.stderr_text().contains("no change needed"), "{same:?}");

    there(&firewall());
    let same = world.run("firewalls setup devices update 007951000012345 --display-name Harbour");
    assert!(same.stderr_text().contains("no change needed"), "{same:?}");

    there(&firewall());
    let dry =
        world.run("firewalls setup devices update 007951000012345 --display-name Pier --dry-run");
    assert!(
        dry.stderr_text().contains("dry run: would update"),
        "{dry:?}"
    );

    // It would perhaps move.
    let mut nowhere = firewall();
    nowhere.as_object_mut().unwrap().remove("folder");
    there(&nowhere);
    let update = world.run("firewalls setup devices update 007951000012345 --display-name Pier");
    assert!(failure(&update, 1).contains("does not show the folder"));
    let folder = world.run("firewalls setup devices update 007951000012345 --folder Dallas");
    failure(&folder, 2);
    world.done();
}

#[test]
fn sase_says_where_devices_are() {
    let world = done(World::new(0));
    for words in [
        "sase setup devices",
        "sase setup devices list --folder s3cret",
        "--output json sase --quiet setup devices get s3cret",
        "sase setup devices --help",
    ] {
        let error = failure(&world.run(words), 2);
        assert_eq!(
            error, "error: only `scm firewalls` has this: use `scm firewalls setup devices`\n",
            "{words}"
        );
    }
    // Nobody has this.
    let error = failure(&world.run("sase setup s3cret devices"), 2);
    assert!(error.contains("unknown command"), "{error}");
    assert!(!error.contains("s3cret"), "{error}");
    world.done();
}
