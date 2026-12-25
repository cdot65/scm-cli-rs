//! The server profiles of `identity` that have a secret: LDAP, RADIUS and TACACS+. Nobody has seen an answer of the
//! service, so these have the fields of the vendor's specification.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const RESOURCES: [&str; 3] = ["ldap-profiles", "radius-profiles", "tacacs-profiles"];
/// The two whose servers each have a secret.
const WITH_SECRETS_IN_LIST: [&str; 2] = ["radius-profiles", "tacacs-profiles"];

const FIRST: &str = "invented-first-1";
const SECOND: &str = "invented-second-2";

fn path(resource: &str) -> &'static str {
    match resource {
        "ldap-profiles" => "/config/identity/v1/ldap-server-profiles",
        "radius-profiles" => "/config/identity/v1/radius-server-profiles",
        _ => "/config/identity/v1/tacacs-server-profiles",
    }
}

fn one(resource: &str) -> Expect {
    Expect::get(format!("{}/{}", path(resource), id(1)))
}

fn put(resource: &str, item: &Value) -> Expect {
    Expect::put(format!("{}/{}", path(resource), id(1))).json(sent(item))
}

fn servers(resource: &str) -> Value {
    match resource {
        "ldap-profiles" => json!([
            {"name": "one", "address": "192.0.2.1", "port": 636}, {"name": "two", "address": "192.0.2.2"},
        ]),
        "radius-profiles" => json!([
            {"name": "one", "ip_address": "192.0.2.1", "port": 1812, "secret": FIRST},
            {"name": "two", "ip_address": "192.0.2.2", "secret": SECOND},
        ]),
        _ => json!([
            {"name": "one", "address": "192.0.2.1", "port": 49, "secret": FIRST},
            {"name": "two", "address": "192.0.2.2", "secret": SECOND},
        ]),
    }
}

/// A profile as the vendor documents it, with one field that `scm` does not know.
fn profile(resource: &str) -> Value {
    let mut item =
        json!({"id": id(1), "name": "staff", "folder": "Texas", "not_known_to_scm": [1]});
    let fields = match resource {
        "ldap-profiles" => json!({
            "base": "dc=example", "bind_dn": "cn=reader,dc=example", "bind_password": FIRST, "bind_timelimit": "20",
            "ldap_type": "active-directory", "retry_interval": 60, "ssl": true, "timelimit": 10,
            "verify_server_certificate": false,
        }),
        "radius-profiles" => json!({"protocol": {"PAP": {}}, "retries": 3, "timeout": 5}),
        _ => json!({"protocol": "CHAP", "timeout": 5, "use_single_connection": true}),
    };
    for (name, value) in fields.as_object().into_iter().flatten() {
        item[name] = value.clone();
    }
    item["server"] = servers(resource);
    item
}

/// The profile as `scm` shows it.
fn hidden(item: &Value) -> Value {
    let mut item = item.clone();
    if item["bind_password"].is_string() {
        item["bind_password"] = "[redacted]".into();
    }
    for server in item["server"].as_array_mut().into_iter().flatten() {
        if server["secret"].is_string() {
            server["secret"] = "[redacted]".into();
        }
    }
    item
}

fn all(item: &Value) -> Value {
    page(0, std::slice::from_ref(item), 1)
}

#[track_caller]
fn shows_none(run: &Run, secrets: &[&str]) {
    let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
    for secret in secrets {
        assert!(!shown.contains(secret), "{shown}");
    }
}

/// Imports `file` where the service has `there`, which must be refused before anything is sent.
#[track_caller]
fn refused_import(world: &World, resource: &str, there: &Value, file: &Value) -> String {
    world.expect(texas(path(resource), "200", "0"), all(there));
    let import = format!("firewalls identity {resource} import --file - --output json");
    let run = world.run_with(&import, &file.to_string());
    assert_eq!(run.code(), Some(1), "{}", run.stdout_text());
    shows_none(&run, &[FIRST, SECOND, "****"]);
    format!("{}{}", run.stdout_text(), run.stderr_text())
}

/// Imports `file` where the service has `there`, and expects that `changed` is sent.
#[track_caller]
fn imported(world: &World, resource: &str, there: &Value, file: &Value, changed: &Value) {
    world.expect(texas(path(resource), "200", "0"), all(there));
    world.expect(one(resource), there.clone());
    world.expect(put(resource, changed), changed.clone());
    let import = format!("firewalls identity {resource} import --file - --output json");
    let run = world.run_with(&import, &file.to_string());
    assert_eq!(data(&run)[0]["result"], "updated", "{file}");
    shows_none(&run, &[FIRST, SECOND]);
}

#[test]
fn both_domains_have_every_everyday_command_for_each_server_profile() {
    // A deletion signs in twice.
    let world = done(World::new(2 * 3 * 7));
    for domain in DOMAINS {
        for resource in RESOURCES {
            let there = profile(resource);
            let run = |words: &str, stdin: &str| {
                let words = format!("{domain} identity {resource} {words} --output json");
                world.run_with(&words, stdin)
            };
            let (path, about) = (path(resource), format!("{domain} {resource}"));

            world.expect(texas(path, "100", "0"), all(&there));
            let list = run("list --folder Texas", "");
            assert_eq!(data(&list), json!([hidden(&there)]), "{about}");
            world.expect(named(path, "staff"), all(&there));
            world.expect(one(resource), there.clone());
            let got = run("get staff --folder Texas", "");
            assert_eq!(data(&got), hidden(&there), "{about}");

            world.expect(Expect::post(path).json(sent(&there)), there.clone());
            let created = run("create --file -", &there.to_string());
            assert_eq!(data(&created), hidden(&there), "{about}");
            assert!(created.stderr_text().ends_with(NOT_LIVE), "{about}");

            let mut renamed = there.clone();
            renamed["name"] = "all".into();
            world.expect(one(resource), there.clone());
            world.expect(put(resource, &renamed), renamed.clone());
            let words = format!("replace {} --file -", id(1));
            let replaced = run(&words, &renamed.to_string());
            assert_eq!(data(&replaced), hidden(&renamed), "{about}");

            world.expect(texas(path, "200", "0"), all(&there));
            let file = data(&run("export --folder Texas", ""));
            assert_eq!(file[0]["server"], hidden(&there)["server"], "{about}");

            world.expect(one(resource), there);
            world.expect_empty(Expect::delete(format!("{path}/{}", id(1))));
            let deleted = run(&format!("delete {} --force", id(1)), "");
            assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
        }
    }
    world.done();
}

/// Also under a name that nobody has told `scm` of, as a text and inside something else.
#[test]
fn no_secret_ever_comes_out() {
    const UNKNOWN: [&str; 4] = [
        "invented-key-3",
        "invented-pin-4",
        "invented-deep-5",
        "invented-kind-6",
    ];
    let world = done(World::new(3 * 7));
    for resource in RESOURCES {
        let mut there = profile(resource);
        there["bind_key"] = UNKNOWN[0].into();
        there["server"][1]["pin"] = UNKNOWN[1].into();
        there["server"][0]["more"] = json!({"entries": [UNKNOWN[2]]});
        if resource == "radius-profiles" {
            there["protocol"] =
                json!({"PEAP_MSCHAPv2": {"radius_cert_profile": "ca", "inner": UNKNOWN[3]}});
        }
        let secrets = [&[FIRST, SECOND][..], &UNKNOWN].concat();
        let path = path(resource);
        world.expect(texas(path, "100", "0"), all(&there));
        world.expect(texas(path, "100", "0"), all(&there));
        world.expect(one(resource), there.clone());
        world.expect(one(resource), there.clone());
        world.expect(texas(path, "200", "0"), all(&there));
        world.expect(Expect::post(path).json(sent(&there)), there.clone());
        let echo = json!({"_errors": [{"code": "E1", "message": format!("bad value {FIRST}")}]});
        world.expect_status(Expect::post(path).json(sent(&there)), 400, echo);
        let (file, get) = (there.to_string(), format!("get {}", id(1)));
        for (words, stdin, code) in [
            ("list --folder Texas --output json", "", 0),
            ("list --folder Texas --debug", "", 0),
            (&format!("{get} --output json"), "", 0),
            (&format!("{get} --output pretty"), "", 0),
            ("export --folder Texas", "", 0),
            ("create --file - --output json --debug", &file, 0),
            ("create --file - --output json --dry-run", &file, 0),
            ("create --file - --debug", &file, 1),
        ] {
            let run = world.run_with(&format!("sase identity {resource} {words}"), stdin);
            assert_eq!(run.code(), Some(code), "{words}: {}", run.stderr_text());
            shows_none(&run, &secrets);
        }
    }
    world.done();
}

/// A list has no names that tell which server is which, so each server in a file needs its secret.
#[test]
fn a_change_of_the_servers_needs_every_secret_again() {
    let world = done(World::new(2 * (5 * 2 + 1)));
    for resource in WITH_SECRETS_IN_LIST {
        let there = profile(resource);
        let address = if resource == "radius-profiles" {
            "ip_address"
        } else {
            "address"
        };
        let list = servers(resource);
        let (first, second) = (list[0].clone(), list[1].clone());
        let with = |server: &Value, field: &str, value: &str| {
            let mut server = server.clone();
            server[field] = value.into();
            server
        };
        let changes = [
            json!([second, first]),
            json!([with(&first, "name", "other"), second]),
            json!([with(&first, address, "198.51.100.9"), second]),
            json!([second]),
            json!([first, second, {"name": "three", address: "192.0.2.3", "secret": "invented-third-3"}]),
        ];
        for servers in changes {
            let mut without = servers.clone();
            for server in without.as_array_mut().unwrap() {
                server.as_object_mut().unwrap().remove("secret");
            }
            let file =
                |servers: &Value| json!({"name": "staff", "folder": "Texas", "server": servers});
            let error = refused_import(&world, resource, &there, &file(&without));
            assert!(error.contains("server.*.secret"), "{servers}: {error}");

            let mut changed = there.clone();
            changed["server"] = servers.clone();
            imported(&world, resource, &there, &file(&servers), &changed);
        }

        // Another field is a change too, and nobody knows whether what the service sent is the secret.
        world.expect(one(resource), there);
        let update = format!(
            "firewalls identity {resource} update {} --server-timeout 9",
            id(1)
        );
        let error = failure(&world.run(&update), 1);
        assert!(error.contains("would lose `server.*.secret`"), "{error}");
        assert!(error.contains("`import` or `replace`"), "{error}");
    }
    world.done();
}

/// One server without its secret is enough, and null says that there is none.
#[test]
fn a_replacement_without_a_secret_is_refused_and_null_says_that_there_is_none() {
    let world = done(World::new(3 * 2));
    for resource in RESOURCES {
        let there = profile(resource);
        let (holder, name) = if resource == "ldap-profiles" {
            ("", "bind_password")
        } else {
            ("/server/1", "secret")
        };
        let mut file = there.clone();
        let fields = file.pointer_mut(holder).and_then(Value::as_object_mut);
        fields.unwrap().remove(name);
        let replace = format!(
            "firewalls identity {resource} replace {} --file - --output json",
            id(1)
        );
        world.expect(one(resource), there.clone());
        let run = world.run_with(&replace, &file.to_string());
        let error = failure(&run, 1);
        assert!(error.contains(name), "{error}");
        shows_none(&run, &[FIRST, SECOND]);

        file.pointer_mut(holder).unwrap()[name] = Value::Null;
        world.expect(one(resource), there);
        world.expect(put(resource, &file), file.clone());
        let run = world.run_with(&replace, &file.to_string());
        assert_eq!(data(&run), hidden(&file));
    }
    world.done();
}

#[test]
fn an_export_that_is_imported_unchanged_never_sends_a_mark() {
    let world = done(World::new(3 * 4));
    for resource in RESOURCES {
        let there = profile(resource);
        let secret = if resource == "ldap-profiles" {
            "bind_password"
        } else {
            "secret"
        };
        let export = format!("firewalls identity {resource} export --folder Texas --output json");
        let import = format!("firewalls identity {resource} import --file - --output json");
        world.expect(texas(path(resource), "200", "0"), all(&there));
        let file = data(&world.run(&export));
        // The whole file is refused before anything is asked of the service.
        let error = failure(&world.run_with(&import, &file.to_string()), 1);
        assert!(error.contains(secret), "{error}");

        // The service may leave the secrets out. Then the file has none, and says nothing new.
        let mut bare = there.clone();
        bare.as_object_mut().unwrap().remove("bind_password");
        for server in bare["server"].as_array_mut().unwrap() {
            server.as_object_mut().unwrap().remove("secret");
        }
        world.expect(texas(path(resource), "200", "0"), all(&bare));
        let mut file = data(&world.run(&export));
        assert_eq!(file[0].get("bind_password"), None);
        world.expect(texas(path(resource), "200", "0"), all(&bare));
        let same = world.run_with(&import, &file.to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged", "{resource}");
        // A change would lose them.
        file[0]["name"] = "staff".into();
        file[0]["server"][0]["port"] = 99.into();
        let error = refused_import(&world, resource, &bare, &file[0]);
        assert!(error.contains(secret), "{error}");
    }
    world.done();
}

/// The service may leave the secrets out, so that an export has none. A copy in another folder would have none either.
#[test]
fn a_new_profile_without_its_secrets_is_refused_unless_null_says_that_there_are_none() {
    let world = done(World::new(3 * 4));
    for resource in RESOURCES {
        let (holder, name) = if resource == "ldap-profiles" {
            ("", "bind_password")
        } else {
            ("/server/1", "secret")
        };
        let mut bare = profile(resource);
        if resource != "ldap-profiles" {
            // One server without a word on its secret is enough.
            bare["server"][0]["secret"] = Value::Null;
        }
        let fields = bare.pointer_mut(holder).and_then(Value::as_object_mut);
        fields.unwrap().remove(name);
        let ohio = || {
            Expect::get(path(resource))
                .query("folder", "Ohio")
                .query("limit", "200")
                .query("offset", "0")
        };
        let sase = format!("sase identity {resource}");
        let import = format!("{sase} import --file - --retarget --folder Ohio --output json");
        let create = format!("{sase} create --file - --output json");

        world.expect(texas(path(resource), "200", "0"), all(&bare));
        let export = world.run(&format!("{sase} export --folder Texas --output json"));
        let file = data(&export);
        for import in [format!("{import} --dry-run"), import.clone()] {
            world.expect(ohio(), page(0, &[], 0));
            let run = world.run_with(&import, &file.to_string());
            assert_eq!(run.code(), Some(1), "{}", run.stdout_text());
            assert!(run.stdout_text().contains(name), "{}", run.stdout_text());
        }
        let mut empty = bare.clone();
        empty.pointer_mut(holder).unwrap()[name] = "".into();
        for file in [&bare, &empty] {
            let run = world.run_with(&format!("{create} --dry-run"), &file.to_string());
            let error = failure(&run, 1);
            assert!(error.contains("what is new here needs"), "{error}");
            assert!(error.contains(name), "{error}");
        }

        let mut none = bare.clone();
        none.pointer_mut(holder).unwrap()[name] = Value::Null;
        world.expect(Expect::post(path(resource)).json(sent(&none)), none.clone());
        assert_eq!(data(&world.run_with(&create, &none.to_string())), none);
    }

    // An LDAP profile that signs in as nobody has no password to miss.
    let mut nobody = profile("ldap-profiles");
    for name in ["bind_dn", "bind_password"] {
        nobody.as_object_mut().unwrap().remove(name);
    }
    let create = "sase identity ldap-profiles create --file - --output json --dry-run";
    data(&world.run_with(create, &nobody.to_string()));
    world.done();
}

/// `import` agrees with `replace`: null takes out no field that a profile needs.
#[test]
fn an_import_with_null_for_a_required_field_is_refused() {
    let world = done(World::new(4));
    for (resource, field) in [
        ("ldap-profiles", "server"),
        ("radius-profiles", "server"),
        ("tacacs-profiles", "server"),
        ("tacacs-profiles", "protocol"),
    ] {
        let there = profile(resource);
        let mut file = there.clone();
        file[field] = Value::Null;
        let error = refused_import(&world, resource, &there, &file);
        let required = format!("`{field}` is required");
        assert!(error.contains(&required), "{resource}: {error}");
    }
    world.done();
}

/// These names are no secrets, so they are shown, and a change does not need them again.
#[test]
fn a_certificate_profile_and_a_device_are_shown_and_stay() {
    let world = done(World::new(3));
    let mut there = profile("radius-profiles");
    there["protocol"] = protocols()[3].clone();
    there.as_object_mut().unwrap().remove("folder");
    there["device"] = "007951000000001".into();
    let radius = "firewalls identity radius-profiles";
    let on_device = || {
        Expect::get(path("radius-profiles"))
            .query("device", "007951000000001")
            .query("limit", "200")
            .query("offset", "0")
    };

    world.expect(one("radius-profiles"), there.clone());
    let got = world.run(&format!("{radius} get {} --output json", id(1)));
    assert_eq!(data(&got), hidden(&there));
    world.expect(on_device(), all(&there));
    let export = format!("{radius} export --device 007951000000001 --output json");
    let exported = data(&world.run(&export));
    for field in ["protocol", "device"] {
        assert_eq!(exported[0][field], there[field]);
    }

    let mut changed = there.clone();
    changed["timeout"] = 9.into();
    let file = json!({
        "name": "staff", "device": there["device"], "timeout": 9, "server": there["server"],
    });
    world.expect(on_device(), all(&there));
    world.expect(one("radius-profiles"), there.clone());
    world.expect(put("radius-profiles", &changed), changed.clone());
    let import = format!("{radius} import --file - --output json");
    let run = world.run_with(&import, &file.to_string());
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

#[test]
fn an_ldap_type_that_scm_does_not_know_is_refused_unless_the_service_has_it() {
    let world = done(World::new(4));
    let ldap = "firewalls identity ldap-profiles";
    let there = profile("ldap-profiles");
    let mut later = there.clone();
    later["ldap_type"] = "novel".into();
    let unknown = "`ldap_type` is `novel`, which is not known; it needs one of `active-directory`";

    let create = format!("{ldap} create --file - --dry-run");
    let error = failure(&world.run_with(&create, &later.to_string()), 1);
    assert!(error.contains(unknown), "{error}");
    let error = refused_import(&world, "ldap-profiles", &there, &later);
    assert!(error.contains(unknown), "{error}");
    let update = format!("{ldap} update {} --ldap-type novel", id(1));
    failure(&world.run(&update), 2);

    let mut changed = later.clone();
    changed["timelimit"] = 11.into();
    imported(&world, "ldap-profiles", &later, &changed, &changed);
    world.expect(one("ldap-profiles"), later.clone());
    world.expect(put("ldap-profiles", &changed), changed.clone());
    let replace = format!("{ldap} replace {} --file - --output json", id(1));
    let run = world.run_with(&replace, &changed.to_string());
    assert_eq!(data(&run), hidden(&changed));
    // Another one that scm does not know is no better for that.
    let mut other = later.clone();
    other["ldap_type"] = "newer".into();
    let error = refused_import(&world, "ldap-profiles", &later, &other);
    assert!(error.contains("`ldap_type` is `newer`"), "{error}");
    world.done();
}

/// Whatever the service shows in place of a secret, it is never sent.
#[test]
fn a_mask_of_the_service_is_never_sent_back() {
    let world = done(World::new(3 * 2));
    for resource in RESOURCES {
        let mut there = profile(resource);
        there["bind_key"] = "********".into();
        if resource == "ldap-profiles" {
            there["bind_password"] = "********".into();
        } else {
            for index in 0..2 {
                there["server"][index]["secret"] = "ab****yz".into();
            }
        }
        // As the service sent it, and with a mask only under a name that scm does not know.
        let mut only_unknown =
            json!({"name": "staff", "folder": "Texas", "server": servers(resource)});
        only_unknown["server"][0]["port"] = 99.into();
        if resource == "ldap-profiles" {
            only_unknown["bind_password"] = FIRST.into();
        }
        let error = refused_import(&world, resource, &there, &only_unknown);
        assert!(error.contains("bind_key"), "{error}");

        world.expect(one(resource), there.clone());
        let update = format!("firewalls identity {resource} update {} --name all", id(1));
        let run = world.run(&update);
        let error = failure(&run, 1);
        assert!(error.contains("would lose"), "{error}");
        shows_none(&run, &["****"]);

        let import = format!("firewalls identity {resource} import --file -");
        let error = failure(&world.run_with(&import, &there.to_string()), 1);
        assert!(!error.contains("****"), "{error}");
    }
    world.done();
}

/// An export then has the empty text too, and a change with that file must not empty the secret.
#[test]
fn an_empty_text_in_the_place_of_a_secret_is_never_sent_back() {
    let world = done(World::new(3 * 2));
    for resource in RESOURCES {
        let mut there = profile(resource);
        if resource == "ldap-profiles" {
            there["bind_password"] = "".into();
        } else {
            there["server"][1]["secret"] = "".into();
        }
        world.expect(texas(path(resource), "200", "0"), all(&there));
        let import = format!("firewalls identity {resource} import --file - --output json");
        let same = world.run_with(&import, &there.to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged", "{resource}");
        let mut file = there.clone();
        file["not_known_to_scm"] = json!([2]);
        let error = refused_import(&world, resource, &there, &file);
        assert!(error.contains("would lose"), "{error}");
    }
    world.done();
}

/// A secret under a name that `scm` does not know is not sent to a server that was changed either.
#[test]
fn a_secret_under_an_unknown_name_is_needed_again_too() {
    let world = done(World::new(2));
    let mut there = profile("ldap-profiles");
    there["bind_key"] = SECOND.into();
    let mut changed = there.clone();
    changed["server"] = json!([{"name": "one", "address": "198.51.100.9"}]);
    let mut file = json!({
        "name": "staff", "folder": "Texas", "server": changed["server"], "bind_password": FIRST,
    });
    let error = refused_import(&world, "ldap-profiles", &there, &file);
    assert!(error.contains("would lose `bind_key`"), "{error}");
    file["bind_key"] = SECOND.into();
    imported(&world, "ldap-profiles", &there, &file, &changed);
    world.done();
}

#[test]
fn the_flags_of_an_ldap_profile_change_what_they_name_and_need_the_password() {
    let world = done(World::new(4));
    let there = profile("ldap-profiles");
    let ldap = "firewalls identity ldap-profiles";
    let mut changed = there.clone();
    for (name, value) in [
        ("base", json!("dc=other")),
        ("bind_dn", json!("cn=other")),
        ("bind_password", json!("invented-new-7")),
        ("bind_timelimit", json!("30")),
        ("ldap_type", json!("other")),
        ("retry_interval", json!(120)),
        ("ssl", json!(false)),
        ("timelimit", json!(30)),
        ("verify_server_certificate", json!(true)),
    ] {
        changed[name] = value;
    }
    let flags = "--base dc=other --bind-dn cn=other --bind-timelimit 30 --ldap-type other --retry-interval 120 \
                 --ssl false --timelimit 30 --verify-server-certificate true";
    let update = format!("{ldap} update {} {flags} --output json", id(1));

    world.expect(one("ldap-profiles"), there.clone());
    let run = world.run(&update);
    let error = failure(&run, 1);
    assert!(error.contains("would lose `bind_password`"), "{error}");
    assert!(error.contains("--bind-password-stdin"), "{error}");
    shows_none(&run, &[FIRST]);

    let file = done(world.sandbox.write_config("password", "invented-new-7"));
    let from_file = format!("--bind-password-file {}", file.display());
    for (flag, stdin) in [
        ("--bind-password-stdin", "invented-new-7"),
        (&from_file, ""),
    ] {
        world.expect(one("ldap-profiles"), there.clone());
        world.expect(put("ldap-profiles", &changed), changed.clone());
        let run = world.run_with(&format!("{update} {flag}"), stdin);
        assert_eq!(data(&run), hidden(&changed));
        shows_none(&run, &["invented-new-7"]);
    }

    // A command line is no place for it.
    let run = world.run(&format!("{ldap} update {} --bind-password {FIRST}", id(1)));
    failure(&run, 2);
    shows_none(&run, &[FIRST]);

    // Null in a file says that there is none.
    let mut none = there.clone();
    none.as_object_mut().unwrap().remove("bind_password");
    let mut now = none.clone();
    now["bind_password"] = Value::Null;
    now["timelimit"] = 30.into();
    let file = json!({"name": "staff", "folder": "Texas", "bind_password": null, "timelimit": 30});
    imported(&world, "ldap-profiles", &none, &file, &now);
    world.done();
}

fn protocols() -> [Value; 5] {
    [
        json!({"CHAP": {}}),
        json!({"EAP_TTLS_with_PAP": {"anon_outer_id": true, "radius_cert_profile": "ca"}}),
        json!({"PAP": {}}),
        json!({"PEAP_MSCHAPv2": {"anon_outer_id": false, "radius_cert_profile": "ca", "allow_pwd_change": true}}),
        json!({"PEAP_with_GTC": {"anon_outer_id": true, "radius_cert_profile": "ca"}}),
    ]
}

#[test]
fn an_import_of_another_radius_protocol_leaves_nothing_of_the_old_one() {
    let protocols = protocols();
    let world = done(World::new(protocols.len()));
    for (index, old) in protocols.iter().enumerate() {
        let new = &protocols[(index + 1) % protocols.len()];
        let mut there = profile("radius-profiles");
        there["protocol"] = old.clone();
        let mut changed = there.clone();
        changed["protocol"] = new.clone();
        let file = json!({
            "name": "staff", "folder": "Texas", "protocol": new, "server": servers("radius-profiles"),
        });
        imported(&world, "radius-profiles", &there, &file, &changed);
    }
    world.done();
}

#[test]
fn a_radius_profile_has_one_protocol_that_scm_knows() {
    let world = done(World::new(4));
    let radius = "firewalls identity radius-profiles";
    let create = format!("{radius} create --folder Texas --dry-run --file -");
    let file = |protocol: Value| {
        let mut file = json!({"name": "staff", "server": servers("radius-profiles")});
        if !protocol.is_null() {
            file["protocol"] = protocol;
        }
        file.to_string()
    };
    let needs = "it needs exactly one of `protocol.CHAP`, `protocol.EAP_TTLS_with_PAP`, `protocol.PAP`, \
                 `protocol.PEAP_MSCHAPv2`, `protocol.PEAP_with_GTC`";
    for (protocol, why) in [
        (Value::Null, needs),
        (json!({}), needs),
        (json!({"PAP": null}), needs),
        (json!({"pap": {}}), "`protocol.pap` is not known"),
        (json!({"PAP": {}, "pap": {}}), "`protocol.pap` is not known"),
        (json!({"PAP": {}, "CHAP": {}}), "one of `protocol.CHAP`"),
    ] {
        let run = world.run_with(&create, &file(protocol.clone()));
        let error = failure(&run, 1);
        assert!(error.contains(why), "{protocol}: {error}");
        shows_none(&run, &[FIRST, SECOND]);
    }

    let there = profile("radius-profiles");
    let slip = json!({
        "name": "staff", "folder": "Texas", "protocol": {"chap": {}}, "server": servers("radius-profiles"),
    });
    let error = refused_import(&world, "radius-profiles", &there, &slip);
    assert!(error.contains("`protocol.chap` is not known"), "{error}");
    world.expect(one("radius-profiles"), there);
    let replace = format!("{radius} replace {} --file -", id(1));
    let error = failure(&world.run_with(&replace, &slip.to_string()), 1);
    assert!(error.contains("`protocol.chap` is not known"), "{error}");

    // The service may have one that came later. It stays, and another one takes its place.
    let mut later = profile("radius-profiles");
    later["protocol"] = json!({"EAP_TLS": {}});
    for protocol in [json!({"EAP_TLS": {}}), json!({"PAP": {}})] {
        let mut changed = later.clone();
        changed["protocol"] = protocol.clone();
        changed["retries"] = 5.into();
        let file = json!({
            "name": "staff", "folder": "Texas", "protocol": protocol, "retries": 5,
            "server": servers("radius-profiles"),
        });
        imported(&world, "radius-profiles", &later, &file, &changed);
    }
    world.done();
}

#[test]
fn a_tacacs_profile_has_one_protocol_that_scm_knows() {
    let world = done(World::new(3));
    let tacacs = "firewalls identity tacacs-profiles";
    let create = format!("{tacacs} create --folder Texas --dry-run --file -");
    let mut file = json!({"name": "staff", "server": servers("tacacs-profiles")});
    let error = failure(&world.run_with(&create, &file.to_string()), 1);
    assert!(error.contains("`protocol` is required"), "{error}");
    file["protocol"] = "chap".into();
    let error = failure(&world.run_with(&create, &file.to_string()), 1);
    let unknown = "`protocol` is `chap`, which is not known; it needs one of `CHAP`, `PAP`";
    assert!(error.contains(unknown), "{error}");

    let there = profile("tacacs-profiles");
    file["folder"] = "Texas".into();
    let error = refused_import(&world, "tacacs-profiles", &there, &file);
    assert!(error.contains(unknown), "{error}");
    file["protocol"] = "PAP".into();
    let mut changed = there.clone();
    changed["protocol"] = "PAP".into();
    imported(&world, "tacacs-profiles", &there, &file, &changed);

    // The service may have one that came later, which then stays.
    let mut later = there;
    later["protocol"] = "SCRAM".into();
    file["protocol"] = "SCRAM".into();
    file["timeout"] = 9.into();
    let mut changed = later.clone();
    changed["timeout"] = 9.into();
    imported(&world, "tacacs-profiles", &later, &file, &changed);
    world.done();
}

#[test]
fn the_servers_come_from_a_file() {
    let world = done(World::new(0));
    for resource in RESOURCES {
        let create = format!("firewalls identity {resource} create --folder Texas");
        let error = failure(&world.run(&format!("{create} --name staff")), 2);
        assert!(error.contains("--file"), "{error}");
        let error = failure(
            &world.run_with(&format!("{create} --file -"), "{name: staff}"),
            1,
        );
        assert!(error.contains("is required"), "{error}");
    }
    world.done();
}

/// The SDK reads no profile without an ID, and does not say which one it was.
#[test]
fn a_server_profile_without_an_id_fails_the_list_and_the_error_says_what_it_may_be() {
    let world = done(World::new(3));
    for resource in RESOURCES {
        let vendors = sent(&profile(resource));
        world.expect(texas(path(resource), "100", "0"), all(&vendors));
        let run = world.run(&format!(
            "firewalls identity {resource} list --folder Texas"
        ));
        let error = failure(&run, 1);
        assert!(error.contains("without an ID"), "{resource}: {error}");
        shows_none(&run, &[FIRST, SECOND]);
    }
    world.done();
}
