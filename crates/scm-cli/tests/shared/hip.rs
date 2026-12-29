//! `objects hip-objects` and `hip-profiles`. The items come from the vendor's specification, which a real tenant
//! followed (2026-12-28).

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const OBJECTS: &str = "/config/objects/v1/hip-objects";
const PROFILES: &str = "/config/objects/v1/hip-profiles";
const TRIED: &str = "On 2026-12-26, every command here worked with one real tenant in a snippet, though not with every flag.";
const MATCH: &str = r#""is-encrypted" and not ("is-jailbroken" or "no-firewall")"#;

fn one(path: &str) -> Expect {
    Expect::get(format!("{path}/{}", id(1)))
}

/// The SDK names the folder in the address, and the service takes that. The item stays where it is.
fn put_object(item: &Value) -> Expect {
    let mut body = sent(item);
    body.as_object_mut().map(|fields| fields.remove("folder"));
    Expect::put(format!("{OBJECTS}/{}", id(1)))
        .query("folder", "Texas")
        .json(body)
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
                "missing_patches": {"check": "has-none", "severity": {"greater_equal": 3}, "patches": ["KB1"]},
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
            "encrypted_locations": [{"name": "C:\\", "encryption_state": {"is": "encrypted"}}, {"name": "D:\\"}],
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
                "has_malware": {"yes": {"excludes": [{"name": "games", "package": "com.example.games"}]}},
                "includes": [{"name": "mail", "package": "com.example.mail", "hash": "0a1b"}],
            },
        }},
        "certificate": {"criteria": {
            "certificate_profile": "staff",
            "certificate_attributes": [{"name": "subject", "value": "staff"}],
        }},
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

#[test]
fn both_domains_change_export_and_import_a_hip_object() {
    let world = done(World::new(2 * 5));
    let mut there = object();
    // From the service, so it goes back.
    there["not_known_to_scm"] = json!({"deep": [1]});
    let mut other = there.clone();
    other["description"] = "All laptops".into();
    let mut less = there.clone();
    for field in ["description", "anti_malware", "not_known_to_scm"] {
        less.as_object_mut().unwrap().remove(field);
    }
    let all = || page(0, std::slice::from_ref(&there), 1);
    for domain in DOMAINS {
        let objects = format!("{domain} objects hip-objects");
        world.expect(named(OBJECTS, "is-encrypted"), there.clone());
        world.expect(one(OBJECTS), there.clone());
        world.expect(put_object(&other), other.clone());
        let update = ["update", "is-encrypted", "--folder", "Texas"];
        let mut words = vec![domain, "objects", "hip-objects"];
        words.extend(update);
        words.extend(["--description", "All laptops", "--output", "json"]);
        let updated = world.run_words(&words);
        assert_eq!(data(&updated), other, "{domain}");
        assert!(updated.stderr_text().ends_with(NOT_LIVE), "{domain}");

        world.expect(one(OBJECTS), there.clone());
        world.expect(put_object(&less), less.clone());
        let replace = format!("{objects} replace {} --file - --output json", id(1));
        assert_eq!(data(&world.run_with(&replace, &less.to_string())), less);

        world.expect(texas(OBJECTS, "200", "0"), all());
        let export = world.run(&format!("{objects} export --folder Texas"));
        assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
        let import = format!("{objects} import --file - --output json");
        world.expect(texas(OBJECTS, "200", "0"), all());
        let report = data(&world.run_with(&import, &export.stdout_text()));
        assert_eq!(report[0]["result"], "unchanged", "{report}");

        world.expect(texas(OBJECTS, "200", "0"), all());
        world.expect(one(OBJECTS), there.clone());
        world.expect(put_object(&other), other.clone());
        let report = data(&world.run_with(&import, &json!([other]).to_string()));
        assert_eq!(report[0]["result"], "updated", "{report}");
    }
    world.done();
}

/// The service refuses this form, so an answer with it is most unlikely, but the SDK could read it.
#[test]
fn a_change_never_takes_out_what_scm_cannot_send_back() {
    let world = done(World::new(4));
    let mut there = object();
    there["patch_management"]["criteria"]["missing_patches"]["severity"] =
        json!({"is": 3, "greater_equal": 3});
    let mut without = object();
    without["description"] = "Other".into();
    let objects = "firewalls objects hip-objects";
    let says =
        "`patch_management.criteria.missing_patches.severity` needs an object with exactly one of";
    for (words, file) in [
        (format!("update {} --description Other", id(1)), ""),
        (format!("replace {} --file -", id(1)), &*without.to_string()),
    ] {
        world.expect(one(OBJECTS), there.clone());
        let error = failure(&world.run_with(&format!("{objects} {words}"), file), 1);
        assert!(error.contains(says), "{words}: {error}");
        assert!(error.contains("could lose something"), "{words}: {error}");
    }
    let import = format!("{objects} import --file - --output json");
    for (file, code, part) in [(&there, 0, "unchanged"), (&without, 1, says)] {
        world.expect(
            texas(OBJECTS, "200", "0"),
            page(0, std::slice::from_ref(&there), 1),
        );
        let run = world.run_with(&import, &json!([file]).to_string());
        assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
        assert!(run.stdout_text().contains(part), "{}", run.stdout_text());
    }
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
            json!({}),
        ),
        (
            "/mobile_device/criteria/applications/has_malware",
            json!({"no": {}, "yes": {}}),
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

/// The service could ignore it, and a `replace` would then lose the category.
#[test]
fn a_misspelled_category_is_an_error() {
    let world = done(World::new(1));
    let mut file = object();
    let category = file.as_object_mut().unwrap().remove("patch_management");
    file["patch_managment"] = category.unwrap();
    let objects = "firewalls objects hip-objects";
    world.expect(one(OBJECTS), object());
    for words in [
        "create --file - --dry-run".to_owned(),
        format!("replace {} --file -", id(1)),
    ] {
        let run = world.run_with(&format!("{objects} {words}"), &file.to_string());
        let error = failure(&run, 1);
        assert!(
            error.contains("does not know the field `patch_managment`"),
            "{words}: {error}"
        );
    }
    world.done();
}

#[test]
fn help_of_hip_objects_says_what_needs_a_file_and_the_form_of_a_criterion() {
    let world = done(World::new(0));
    let objects = "firewalls objects hip-objects";
    for (verb, says) in [
        (
            "",
            "every command here worked with one real tenant in a snippet, though not with every criterion",
        ),
        (
            " list",
            "Of `severity`, `greater_equal` and `is` were tried",
        ),
        (" create", "`{\"greater_equal\": 3}`"),
        (" replace", "`{\"yes\": {}}`"),
        (" update", "The criteria come from a file"),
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

/// The SDK could not send some of these, and the service refuses the others.
#[test]
fn a_criterion_in_a_wrong_form_is_refused_before_anything_is_sent() {
    let world = done(World::new(0));
    let severity = "`patch_management.criteria.missing_patches.severity` needs an object with exactly one of \
                    `greater_equal`, ";
    let malware = "`mobile_device.criteria.applications.has_malware` needs an object with exactly one of `no` or `yes`";
    let checkin =
        "`mobile_device.criteria.last_checkin_time` needs exactly one of `within` or `not_within`";
    let patches = "/patch_management/criteria/missing_patches";
    let mobile = "/mobile_device/criteria";
    let apps = "/mobile_device/criteria/applications";
    for (at, field, value, says) in [
        (patches, "severity", json!({"at_least": 3}), severity),
        (patches, "severity", json!({"is": 3, "is_not": 4}), severity),
        (patches, "severity", json!(3), severity),
        (apps, "has_malware", json!({}), malware),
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
            "name",
            Value::Null,
            "each entry in `disk_encryption.criteria.encrypted_locations` needs `name`",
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
    let mut bare = object();
    bare["firewall"] = json!({"vendor": []});
    bare["certificate"]["criteria"]["certificate_attributes"][0] = json!({"name": "subject"});
    for (path, item, cause) in [
        (OBJECTS, bare.clone(), "without a `value`"),
        (OBJECTS, sent(&object()), "without an ID"),
        (PROFILES, sent(&profile()), "without an ID"),
    ] {
        let resource = path.rsplit('/').next().unwrap();
        world.expect(texas(path, "100", "0"), page(0, &[item], 1));
        let list = world.run(&format!("firewalls objects {resource} list --folder Texas"));
        let error = failure(&list, 1);
        assert!(error.contains(cause), "{resource}: {error}");
    }
    world.expect(one(OBJECTS), bare);
    let get = world.run(&format!("firewalls objects hip-objects get {}", id(1)));
    assert!(failure(&get, 1).contains("without a `value`"));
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
    for verb in ["", " list"] {
        let help = world.run(&format!("sase objects hip-profiles{verb} --help"));
        let help = help.stdout_text().replace('\n', " ");
        assert!(help.contains(TRIED), "{verb}: {help}");
    }
    world.done();
}
