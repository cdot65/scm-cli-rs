//! `objects hip-objects` and `hip-profiles`. Nobody has seen a real one, so the items come from the vendor's
//! specification, and the SDK has other types for some of their fields.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const OBJECTS: &str = "/config/objects/v1/hip-objects";
const PROFILES: &str = "/config/objects/v1/hip-profiles";
const ONLY_LISTED: &str = "With a real tenant, only lists were read so far, and many of them were empty. Nobody has tried anything else \
     yet, such as a change.";
const MATCH: &str = r#""is-encrypted" and not ("is-jailbroken" or "no-firewall")"#;

fn one(path: &str) -> Expect {
    Expect::get(format!("{path}/{}", id(1)))
}

fn put(item: &Value) -> Expect {
    Expect::put(format!("{PROFILES}/{}", id(1))).json(sent(item))
}

/// Every category of the vendor's specification. The SDK does not know four of them, nor `imei` and `tag`.
fn object() -> Value {
    let vendor = json!([{"name": "Example", "product": ["Guard"]}]);
    json!({
        "id": id(1), "name": "is-encrypted", "folder": "Texas", "description": "Laptops",
        "host_info": {"criteria": {
            "domain": {"contains": "example.com"}, "os": {"contains": {"Microsoft": "All"}},
            "client_version": {"is": "6.2"}, "host_name": {"is_not": "kiosk"}, "host_id": {"is": "a-1"},
            "managed": true, "serial_number": {"contains": "C0"},
        }},
        "network_info": {"criteria": {"network": {"is_not": {"wifi": {"ssid": "guests"}}}}},
        "patch_management": {
            "criteria": {
                "is_installed": true, "is_enabled": "yes",
                "missing_patches": {"check": "has-none", "patches": ["KB1"]},
            },
            "vendor": vendor, "exclude_vendor": false,
        },
        "data_loss_prevention": {"criteria": {"is_enabled": "not-available"}, "vendor": vendor},
        "firewall": {"criteria": {"is_installed": true, "is_enabled": "yes"}, "vendor": vendor},
        "anti_malware": {"criteria": {
            "virdef_version": {"within": {"days": 1}}, "product_version": {"greater_equal": "7"},
            "real_time_protection": "yes", "last_scan_time": {"not_within": {"hours": 24}},
        }},
        "disk_backup": {"criteria": {"last_backup_time": {"not_available": {}}}},
        "disk_encryption": {"criteria": {
            "is_installed": true,
            "encrypted_locations": [{"name": "C:\\", "encryption_state": {"is": "encrypted"}}],
        }},
        "custom_checks": {"criteria": {
            "process_list": [{"name": "guard.exe", "running": true}],
            "registry_key": [{
                "name": "HKLM\\Guard", "default_value_data": "on", "negate": false,
                "registry_value": [{"name": "Mode", "value_data": "strict", "negate": false}],
            }],
            "plist": [{"name": "com.example.guard", "key": [{"name": "Mode", "value": "strict"}]}],
        }},
        "mobile_device": {"criteria": {
            "jailbroken": false, "disk_encrypted": true, "passcode_set": true,
            "last_checkin_time": {"within": {"days": 30}},
            "imei": {"contains": "35"}, "tag": {"is": "staff"},
            "applications": {
                "has_unmanaged_app": false,
                "includes": [{"name": "mail", "package": "com.example.mail", "hash": "0a1b"}],
            },
        }},
        "certificate": {"criteria": {
            "certificate_profile": "staff",
            "certificate_attributes": [{"name": "subject", "value": "staff"}],
        }},
        "not_known_to_scm": {"deep": [1]},
    })
}

fn profile() -> Value {
    json!({
        "id": id(1), "name": "staff", "folder": "Texas", "description": "Laptops", "match": MATCH,
        "not_known_to_scm": {"deep": [1]},
    })
}

#[test]
fn both_domains_show_create_and_delete_a_hip_object() {
    let world = done(World::new(2 * 6));
    let there = object();
    for domain in DOMAINS {
        let objects = format!("{domain} objects hip-objects");
        world.expect(Expect::post(OBJECTS).json(sent(&there)), there.clone());
        let create = format!("{objects} create --file - --output json");
        let created = world.run_with(&create, &sent(&there).to_string());
        assert_eq!(data(&created), there, "{domain}");
        assert!(created.stderr_text().ends_with(NOT_LIVE), "{domain}");

        world.expect(
            texas(OBJECTS, "100", "0"),
            page(0, std::slice::from_ref(&there), 1),
        );
        let list = world.run(&format!("{objects} list --folder Texas --output json"));
        assert_eq!(data(&list), json!([there]), "{domain}");

        world.expect(named(OBJECTS, "is-encrypted"), there.clone());
        world.expect(one(OBJECTS), there.clone());
        let get = "get is-encrypted --folder Texas --output json";
        assert_eq!(data(&world.run(&format!("{objects} {get}"))), there);
        world.expect(one(OBJECTS), there.clone());
        let get = world.run(&format!("{objects} get {} --output pretty", id(1)));
        for part in ["Host info", "Anti-malware", "Disk encryption", "guard.exe"] {
            assert!(
                get.stdout_text().contains(part),
                "{part}: {}",
                get.stdout_text()
            );
        }

        world.expect(one(OBJECTS), there.clone());
        world.expect_empty(Expect::delete(format!("{OBJECTS}/{}", id(1))));
        let deleted = world.run(&format!("{objects} delete {} --force", id(1)));
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
        assert!(deleted.stderr_text().ends_with(NOT_LIVE), "{domain}");
    }
    world.done();
}

/// The way to change one for now, so what `get` shows has to be a file for `create`.
#[test]
fn what_get_shows_makes_the_hip_object_again() {
    let world = done(World::new(2));
    let there = object();
    world.expect(one(OBJECTS), there.clone());
    let objects = "firewalls objects hip-objects";
    let get = world.run(&format!("{objects} get {} --output json", id(1)));
    world.expect(Expect::post(OBJECTS).json(sent(&there)), there.clone());
    let create = format!("{objects} create --file - --output json");
    let created = world.run_with(&create, &get.stdout_text());
    assert_eq!(data(&created), there);
    world.done();
}

/// `get` can read the SDK's form of these, and `create` refuses it. The deletion would come in between.
#[test]
fn the_deletion_of_a_hip_object_that_create_refuses_warns() {
    let world = done(World::new(4));
    let objects = "firewalls objects hip-objects";
    let warning = "which scm cannot make again from what `get` shows";
    for (at, value) in [
        (
            "/patch_management/criteria/missing_patches/severity",
            json!(3),
        ),
        (
            "/mobile_device/criteria/applications/has_malware",
            json!(true),
        ),
        (
            "/mobile_device/criteria/last_checkin_time",
            json!({"days": 30}),
        ),
    ] {
        let mut there = object();
        let (parent, field) = at.rsplit_once('/').unwrap();
        there.pointer_mut(parent).unwrap()[field] = value;
        world.expect(one(OBJECTS), there);
        let delete = world.run(&format!("{objects} delete {} --dry-run", id(1)));
        assert_eq!(delete.code(), Some(0), "{}", delete.stderr_text());
        assert!(delete.stderr_text().contains(warning), "{at}");
    }
    world.expect(one(OBJECTS), object());
    let delete = world.run(&format!("{objects} delete {} --dry-run", id(1)));
    assert_eq!(delete.code(), Some(0), "{}", delete.stderr_text());
    assert!(!delete.stderr_text().contains(warning));
    world.done();
}

/// The site says to look for a typo with `--output json`.
#[test]
fn only_json_shows_a_misspelled_category() {
    let world = done(World::new(0));
    let file = r#"{"name": "x", "folder": "Texas", "patch_managment": {"criteria": {}}}"#;
    let create = "firewalls objects hip-objects create --file - --dry-run --output";
    for (output, shown) in [("json", true), ("pretty", false)] {
        let run = world.run_with(&format!("{create} {output}"), file);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let text = run.stdout_text();
        assert_eq!(text.contains("patch_managment"), shown, "{output}: {text}");
    }
    world.done();
}

#[test]
fn what_would_change_a_hip_object_is_held_back_and_help_says_why() {
    let world = done(World::new(0));
    let objects = "firewalls objects hip-objects";
    for verb in ["update", "replace", "export", "import"] {
        failure(&world.run(&format!("{objects} {verb} --folder Texas")), 2);
    }
    for (verb, says) in [
        (
            "",
            "`update`, `replace`, `export` and `import` are held back",
        ),
        (" list", "in the address of the request or in its body"),
        (
            " create",
            "check it with `create --file <file> --dry-run`. Only if that works, delete",
        ),
        (" delete", "`--force` leaves out the warning"),
        (" delete", "does not check which HIP profiles still name it"),
    ] {
        let help = world.run(&format!("{objects}{verb} --help"));
        let help = help.stdout_text().replace('\n', " ");
        assert!(help.contains(says), "{verb}: {help}");
    }
    let error = failure(
        &world.run(&format!("{objects} create --name x --folder Texas")),
        2,
    );
    assert!(error.contains("--file"), "{error}");
    world.done();
}

/// The SDK could not send some of these, and others only in a form that the vendor's documents do not have.
#[test]
fn a_criterion_in_a_disputed_form_is_refused_before_anything_is_sent() {
    let world = done(World::new(0));
    let severity = "`patch_management.criteria.missing_patches.severity` cannot be sent";
    let malware = "`mobile_device.criteria.applications.has_malware` cannot be sent";
    let checkin =
        "`mobile_device.criteria.last_checkin_time` needs exactly one of `within` or `not_within`";
    let patches = "/patch_management/criteria/missing_patches";
    let mobile = "/mobile_device/criteria";
    let apps = "/mobile_device/criteria/applications";
    for (at, field, value, says) in [
        (patches, "severity", json!({"greater_equal": 3}), severity),
        (patches, "severity", json!(3), severity),
        (apps, "has_malware", json!({"yes": {}}), malware),
        (apps, "has_malware", json!(true), malware),
        (mobile, "last_checkin_time", json!({"days": 3}), checkin),
        (
            "/disk_encryption",
            "criteria",
            Value::Null,
            "`disk_encryption` needs `criteria`",
        ),
        (
            "/certificate/criteria/certificate_attributes/0",
            "value",
            Value::Null,
            "each entry in `certificate.criteria.certificate_attributes` needs `name` and `value`",
        ),
        (
            "/disk_encryption/criteria/encrypted_locations/0",
            "encryption_state",
            Value::Null,
            "each entry in `disk_encryption.criteria.encrypted_locations` needs `name` and `encryption_state`",
        ),
        (
            "/custom_checks/criteria/process_list/0",
            "name",
            Value::Null,
            "does not have the fields and types that the service takes",
        ),
    ] {
        let mut file = sent(&object());
        file.pointer_mut(at).unwrap()[field] = value;
        let create = "firewalls objects hip-objects create --file - --dry-run";
        let error = failure(&world.run_with(create, &file.to_string()), 1);
        assert!(error.contains(says), "{at}: {error}");
    }
    world.done();
}

#[test]
fn a_list_that_the_sdk_cannot_read_is_an_error_that_names_the_causes() {
    let world = done(World::new(4));
    let mut severe = object();
    severe["patch_management"]["criteria"]["missing_patches"]["severity"] = json!({"is": 3});
    for (path, item, cause) in [
        (OBJECTS, severe, "`severity`"),
        (OBJECTS, sent(&object()), "without an ID"),
        (PROFILES, sent(&profile()), "without an ID"),
    ] {
        let resource = path.rsplit('/').next().unwrap();
        world.expect(texas(path, "100", "0"), page(0, &[item], 1));
        let list = world.run(&format!("firewalls objects {resource} list --folder Texas"));
        let error = failure(&list, 1);
        assert!(error.contains(cause), "{resource}: {error}");
    }
    let mut malware = object();
    malware["mobile_device"]["criteria"]["applications"]["has_malware"] = json!({"no": {}});
    world.expect(one(OBJECTS), malware);
    let get = world.run(&format!("firewalls objects hip-objects get {}", id(1)));
    assert!(failure(&get, 1).contains("`has_malware`"));
    world.done();
}

#[test]
fn both_domains_manage_a_hip_profile_and_keep_every_field() {
    let world = done(World::new(2 * 7));
    let there = profile();
    let mut other = there.clone();
    other["match"] = r#""is-encrypted""#.into();
    let mut less = there.clone();
    less.as_object_mut().unwrap().remove("not_known_to_scm");
    let new = json!({"name": "staff", "folder": "Texas", "description": "Laptops", "match": MATCH});
    for domain in DOMAINS {
        let words = |more: &[&'static str]| {
            let mut words = vec![domain, "objects", "hip-profiles"];
            words.extend(more);
            words
        };
        // What the shell makes of the single quotes in help.
        let mut create = words(&["create", "--name", "staff", "--folder", "Texas"]);
        create.extend(["--description", "Laptops", "--match", MATCH]);
        create.extend(["--output", "json"]);
        world.expect(Expect::post(PROFILES).json(new.clone()), there.clone());
        let created = world.run_words(&create);
        assert_eq!(data(&created), there, "{domain}");
        assert!(created.stderr_text().ends_with(NOT_LIVE), "{domain}");

        world.expect(
            texas(PROFILES, "100", "0"),
            page(0, std::slice::from_ref(&there), 1),
        );
        let list = world.run_words(&words(&["list", "--folder", "Texas", "--output", "table"]));
        assert!(list.stdout_text().contains(MATCH), "{}", list.stdout_text());

        world.expect(one(PROFILES), there.clone());
        let profiles = format!("{domain} objects hip-profiles");
        let get = world.run(&format!("{profiles} get {} --output json", id(1)));
        assert_eq!(data(&get), there, "{domain}");

        world.expect(named(PROFILES, "staff"), there.clone());
        world.expect(one(PROFILES), there.clone());
        world.expect(put(&other), other.clone());
        let update = "update staff --folder Texas --match \"is-encrypted\" --output json";
        assert_eq!(data(&world.run(&format!("{profiles} {update}"))), other);

        world.expect(one(PROFILES), there.clone());
        world.expect(put(&less), less.clone());
        let replace = format!("{profiles} replace {} --file - --output json", id(1));
        assert_eq!(data(&world.run_with(&replace, &less.to_string())), less);

        world.expect(one(PROFILES), there.clone());
        world.expect_empty(Expect::delete(format!("{PROFILES}/{}", id(1))));
        let deleted = world.run(&format!("{profiles} delete {} --force", id(1)));
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    }
    world.done();
}

#[test]
fn an_export_of_hip_profiles_that_is_imported_changes_nothing() {
    let world = done(World::new(2));
    let list = || page(0, &[profile()], 1);
    world.expect(texas(PROFILES, "200", "0"), list());
    let export = world.run("firewalls objects hip-profiles export --folder Texas");
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    world.expect(texas(PROFILES, "200", "0"), list());
    let import = "firewalls objects hip-profiles import --file - --output json";
    let report = data(&world.run_with(import, &export.stdout_text()));
    assert_eq!(report[0]["result"], "unchanged", "{report}");
    world.done();
}

/// What a real tenant showed for other objects on 2026-12-24.
#[test]
fn a_missing_name_and_an_item_of_a_snippet_are_as_for_other_objects() {
    let world = done(World::new(4));
    for (path, resource) in [(OBJECTS, "hip-objects"), (PROFILES, "hip-profiles")] {
        let missing = json!({"_errors": [{"code": "API_I00013", "message": "Object Not Present"}]});
        world.expect_status(named(path, "none"), 404, missing);
        let get = format!("firewalls objects {resource} get none --folder Texas");
        let error = failure(&world.run(&get), 1);
        assert!(error.contains("there is no HIP"), "{error}");
    }

    // It names the folder too, but lives in the snippet.
    let mut there = profile();
    there["snippet"] = "branches".into();
    let mut renamed = there.clone();
    renamed["name"] = "other".into();
    let mut body = renamed.clone();
    body.as_object_mut().unwrap().remove("folder");
    world.expect(one(PROFILES), there);
    world.expect(put(&body), renamed);
    let update = format!(
        "firewalls objects hip-profiles update {} --name other",
        id(1)
    );
    let update = world.run(&update);
    assert_eq!(update.code(), Some(0), "{}", update.stderr_text());

    let mut there = object();
    there["snippet"] = "branches".into();
    world.expect(named(OBJECTS, "is-encrypted"), there);
    let delete = "firewalls objects hip-objects delete is-encrypted --folder Texas --force";
    let error = failure(&world.run(delete), 1);
    assert!(error.contains("branches"), "{error}");
    world.done();
}

#[test]
fn a_hip_profile_needs_a_match_and_help_shows_how_to_quote_it() {
    let world = done(World::new(0));
    let profiles = "firewalls objects hip-profiles";
    let create = format!("{profiles} create --name staff --folder Texas");
    assert!(failure(&world.run(&create), 2).contains("--match"));
    let create = format!("{profiles} create --folder Texas --file -");
    let error = failure(&world.run_with(&create, "{name: staff}"), 1);
    assert!(error.contains("`match` is required"), "{error}");
    for verb in ["create", "update", "replace", "import"] {
        let help = world.run(&format!("{profiles} {verb} --help"));
        let help = help.stdout_text().replace('\n', " ");
        for says in [
            r#"`--match '"is-encrypted" and not "is-jailbroken"'`"#,
            "does not check the text, or whether the HIP objects are there",
        ] {
            assert!(help.contains(says), "{verb}: {help}");
        }
    }
    for resource in ["hip-objects", "hip-profiles"] {
        for verb in ["", " list"] {
            let help = world.run(&format!("sase objects {resource}{verb} --help"));
            let help = help.stdout_text().replace('\n', " ");
            assert!(help.contains(ONLY_LISTED), "{resource}{verb}: {help}");
        }
    }
    world.done();
}
