//! `network bgp-auth-profiles` and `ospf-auth-profiles`, which only `firewalls` has. They are nothing but secrets.
//! Nobody has seen an answer of the service, so these have the fields of the vendor's specification.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::{NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const BGP: &str = "bgp-auth-profiles";
const OSPF: &str = "ospf-auth-profiles";
const ALL: [&str; 2] = [BGP, OSPF];

const FIRST: &str = "invented-first-1";
const SECOND: &str = "invented-second-2";
const SECRETS: [&str; 2] = [FIRST, SECOND];

fn path(resource: &str) -> String {
    format!("/config/network/v1/{resource}")
}

fn one(resource: &str) -> Expect {
    Expect::get(format!("{}/{}", path(resource), id(1)))
}

fn put(resource: &str, item: &Value) -> Expect {
    Expect::put(format!("{}/{}", path(resource), id(1))).json(sent(item))
}

fn all(item: &Value) -> Value {
    page(0, std::slice::from_ref(item), 1)
}

fn item(fields: &Value) -> Value {
    let mut item = json!({"id": id(1), "name": "core", "folder": "Texas", "not_known_to_scm": [1]});
    for (name, value) in fields.as_object().into_iter().flatten() {
        item[name] = value.clone();
    }
    item
}

/// With one secret at the top, which a flag sets.
fn plain(resource: &str) -> Value {
    item(&json!({ flag(resource): FIRST }))
}

fn flag(resource: &str) -> &'static str {
    if resource == BGP {
        "secret"
    } else {
        "password"
    }
}

fn md5() -> Value {
    item(&json!({"md5": [
        {"name": 1, "key": FIRST, "preferred": true}, {"name": 2, "key": SECOND, "preferred": false},
    ]}))
}

fn hidden(item: &Value) -> Value {
    let mut item = item.clone();
    for pointer in ["/secret", "/password", "/md5/0/key", "/md5/1/key"] {
        if let Some(key @ Value::String(_)) = item.pointer_mut(pointer) {
            *key = "[redacted]".into();
        }
    }
    item
}

fn without(item: &Value, holder: &str, name: &str) -> Value {
    let mut item = item.clone();
    if let Some(fields) = item.pointer_mut(holder).and_then(Value::as_object_mut) {
        fields.remove(name);
    }
    item
}

#[track_caller]
fn shows_none(run: &Run, secrets: &[&str]) {
    let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
    for secret in secrets {
        assert!(!shown.contains(secret), "{shown}");
    }
}

#[track_caller]
fn refused_import(world: &World, resource: &str, there: &Value, file: &Value) -> String {
    world.expect(texas(&path(resource), "200", "0"), all(there));
    let import = format!("firewalls network {resource} import --file - --output json");
    let run = world.run_with(&import, &file.to_string());
    assert_eq!(run.code(), Some(1), "{}", run.stdout_text());
    shows_none(&run, &[FIRST, SECOND, "****"]);
    format!("{}{}", run.stdout_text(), run.stderr_text())
}

#[track_caller]
fn imported(world: &World, resource: &str, there: &Value, file: &Value, changed: &Value) {
    world.expect(texas(&path(resource), "200", "0"), all(there));
    world.expect(one(resource), there.clone());
    world.expect(put(resource, changed), changed.clone());
    let import = format!("firewalls network {resource} import --file - --output json");
    let run = world.run_with(&import, &file.to_string());
    assert_eq!(data(&run)[0]["result"], "updated", "{file}");
    shows_none(&run, &SECRETS);
}

#[test]
fn firewalls_have_every_everyday_command() {
    let profiles = [(BGP, plain(BGP)), (OSPF, plain(OSPF)), (OSPF, md5())];
    // A deletion signs in twice.
    let world = done(World::new(3 * 7));
    for (resource, there) in &profiles {
        let run = |words: &str, stdin: &str| {
            let words = format!("firewalls network {resource} {words} --output json");
            world.run_with(&words, stdin)
        };
        let path = path(resource);
        world.expect(texas(&path, "100", "0"), all(there));
        assert_eq!(
            data(&run("list --folder Texas", "")),
            json!([hidden(there)])
        );
        world.expect(named(&path, "core"), all(there));
        world.expect(one(resource), there.clone());
        assert_eq!(data(&run("get core --folder Texas", "")), hidden(there));

        world.expect(Expect::post(&path).json(sent(there)), there.clone());
        let created = run("create --file -", &there.to_string());
        assert_eq!(data(&created), hidden(there));
        assert!(created.stderr_text().ends_with(NOT_LIVE));

        let mut renamed = there.clone();
        renamed["name"] = "edge".into();
        world.expect(one(resource), there.clone());
        world.expect(put(resource, &renamed), renamed.clone());
        let replace = format!("replace {} --file -", id(1));
        let replaced = run(&replace, &renamed.to_string());
        assert_eq!(data(&replaced), hidden(&renamed));

        // An export has the marks, and `import` says what it needs.
        world.expect(texas(&path, "200", "0"), all(there));
        let file = data(&run("export --folder Texas", ""));
        let error = failure(&run("import --file -", &file.to_string()), 1);
        assert!(error.contains("put in the secret"), "{error}");

        world.expect(one(resource), there.clone());
        world.expect_empty(Expect::delete(format!("{path}/{}", id(1))));
        let deleted = run(&format!("delete {} --force", id(1)), "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    }
    world.done();
}

#[test]
fn sase_says_where_they_are() {
    let world = done(World::new(0));
    for resource in ALL {
        let error = failure(&world.run(&format!("sase network {resource} list")), 2);
        let says = format!("`scm firewalls network {resource}");
        assert!(error.contains(&says), "{error}");
        let old = world.run(&format!("strata network {resource} backup"));
        let error = failure(&old, 2);
        let new = format!("is now `scm firewalls network {resource} export`");
        assert!(error.contains(&new), "{error}");
        assert!(!error.contains("still to come"), "{error}");
        let help = world.run(&format!("firewalls network {resource} --help"));
        let help = help.stdout_text().replace('\n', " ");
        assert!(
            help.contains("every command here worked with one real tenant"),
            "{help}"
        );
    }
    world.done();
}

/// Also under a name that nobody has told `scm` of.
#[test]
fn no_secret_ever_comes_out() {
    const UNKNOWN: [&str; 2] = ["invented-top-3", "invented-deep-4"];
    let world = done(World::new(3 * 6));
    for (resource, there) in [(BGP, plain(BGP)), (OSPF, plain(OSPF)), (OSPF, md5())] {
        let mut there = there;
        there["fallback"] = UNKNOWN[0].into();
        there["more"] = json!({"entries": [{"seed": UNKNOWN[1]}]});
        let path = path(resource);
        for _ in 0..2 {
            world.expect(texas(&path, "100", "0"), all(&there));
        }
        world.expect(one(resource), there.clone());
        world.expect(texas(&path, "200", "0"), all(&there));
        world.expect(Expect::post(&path).json(sent(&there)), there.clone());
        let echo = json!({"_errors": [{"code": "E1", "message": format!("bad value {FIRST}")}]});
        world.expect_status(Expect::post(&path).json(sent(&there)), 400, echo);
        let file = there.to_string();
        for (words, stdin, code) in [
            ("list --folder Texas --output json", "", 0),
            ("list --folder Texas --debug", "", 0),
            (&format!("get {} --output pretty", id(1)), "", 0),
            ("export --folder Texas", "", 0),
            ("create --file - --output json --debug", &file, 0),
            ("create --file - --output json --dry-run", &file, 0),
            ("create --file - --debug", &file, 1),
        ] {
            let run = world.run_with(&format!("firewalls network {resource} {words}"), stdin);
            assert_eq!(run.code(), Some(code), "{words}: {}", run.stderr_text());
            shows_none(&run, &[FIRST, SECOND, UNKNOWN[0], UNKNOWN[1]]);
        }
        let typed = format!(
            "firewalls network {resource} update core --{} {FIRST}",
            flag(resource)
        );
        let typed = world.run(&typed);
        failure(&typed, 2);
        shows_none(&typed, &SECRETS);
    }
    world.done();
}

#[test]
fn a_flag_gives_the_secret_and_each_change_needs_it_again() {
    let world = done(World::new(2 * 4));
    for resource in ALL {
        let (there, name) = (plain(resource), flag(resource));
        let words = format!("firewalls network {resource}");
        let new = without(&there, "", "not_known_to_scm");
        let create = format!("{words} create --name core --folder Texas --output json");
        world.expect(Expect::post(path(resource)).json(sent(&new)), new.clone());
        let run = world.run_with(&format!("{create} --{name}-stdin"), FIRST);
        assert_eq!(data(&run), hidden(&new));
        let error = failure(&world.run(&create), 1);
        assert!(error.contains(&format!("needs `{name}`")), "{error}");

        let update = format!("{words} update {} --name edge --output json", id(1));
        // Whatever the service shows in place of it, also nothing.
        for stand_in in [json!("********"), json!("")] {
            let mut masked = there.clone();
            masked[name] = stand_in;
            world.expect(one(resource), masked);
            let error = failure(&world.run(&update), 1);
            assert!(error.contains(&format!("would lose `{name}`")), "{error}");
            assert!(error.contains(&format!("--{name}-stdin")), "{error}");
        }
        let mut changed = there.clone();
        changed["name"] = "edge".into();
        changed[name] = SECOND.into();
        let file = done(world.sandbox.write_config("secret", SECOND));
        world.expect(one(resource), there);
        world.expect(put(resource, &changed), changed.clone());
        let run = world.run(&format!("{update} --{name}-file {}", file.display()));
        assert_eq!(data(&run), hidden(&changed));
    }
    world.done();
}

/// The service may leave the secrets out, so that an export has none, and a copy would have none either.
#[test]
fn what_an_export_lacks_is_asked_for_and_null_says_that_there_is_none() {
    let world = done(World::new(3 * 7));
    for (resource, there, holder, name) in [
        (BGP, plain(BGP), "", "secret"),
        (OSPF, plain(OSPF), "", "password"),
        (OSPF, md5(), "/md5/1", "key"),
    ] {
        let words = format!("firewalls network {resource}");
        let bare = without(&there, holder, name);
        let told = |value: Value| {
            let mut file = bare.clone();
            file.pointer_mut(holder).unwrap()[name] = value;
            file
        };
        let path = path(resource);
        let create = format!("{words} create --file - --output json");
        for file in [&bare, &told("".into())] {
            let run = world.run_with(&format!("{create} --dry-run"), &file.to_string());
            let error = failure(&run, 1);
            assert!(error.contains("what is new here needs"), "{error}");
            assert!(error.contains(name), "{error}");
        }
        let none = told(Value::Null);
        world.expect(Expect::post(&path).json(sent(&none)), none.clone());
        let run = world.run_with(&create, &none.to_string());
        assert_eq!(data(&run), hidden(&none));

        // A copy in another folder.
        let ohio = Expect::get(&path);
        let ohio = ohio.query("folder", "Ohio").query("limit", "200");
        world.expect(ohio.query("offset", "0"), page(0, &[], 0));
        let import = format!("{words} import --file - --output json");
        let copy = world.run_with(
            &format!("{import} --retarget --folder Ohio"),
            &bare.to_string(),
        );
        assert_eq!(copy.code(), Some(1), "{}", copy.stdout_text());
        assert!(copy.stdout_text().contains(name), "{}", copy.stdout_text());

        // An unchanged file says nothing new. With a change it needs the secret.
        for there in [&bare, &told("".into())] {
            world.expect(texas(&path, "200", "0"), all(there));
            let same = world.run_with(&import, &there.to_string());
            assert_eq!(data(&same)[0]["result"], "unchanged");
            let mut changed = there.clone();
            changed["not_known_to_scm"] = json!([2]);
            let error = refused_import(&world, resource, there, &changed);
            assert!(error.contains(name), "{error}");
        }
        let mut changed = none.clone();
        changed["not_known_to_scm"] = json!([2]);
        imported(&world, resource, &there, &changed, &changed);
    }
    world.done();
}

#[test]
fn an_ospf_profile_has_a_password_or_md5_keys() {
    let world = done(World::new(8));
    let (with_password, with_keys) = (plain(OSPF), md5());
    let words = format!("firewalls network {OSPF}");
    // The one takes the place of the other, and the old one is not missed.
    let file = json!({"name": "core", "folder": "Texas", "md5": with_keys["md5"]});
    imported(&world, OSPF, &with_password, &file, &with_keys);
    world.expect(one(OSPF), with_keys.clone());
    world.expect(put(OSPF, &with_password), with_password.clone());
    let update = format!("{words} update {} --output json", id(1));
    let run = world.run_with(&format!("{update} --password-stdin"), FIRST);
    assert_eq!(data(&run), hidden(&with_password));

    world.expect(one(OSPF), with_password.clone());
    world.expect(put(OSPF, &with_keys), with_keys.clone());
    let replace = format!("{words} replace {} --file - --output json", id(1));
    let run = world.run_with(&replace, &with_keys.to_string());
    assert_eq!(data(&run), hidden(&with_keys));

    // The keys that stay are needed again, and only they: no password is missed.
    world.expect(one(OSPF), with_keys.clone());
    let error = failure(&world.run(&format!("{update} --name edge")), 1);
    assert!(error.contains("would lose `md5.*.key`"), "{error}");
    let mut file = with_keys.clone();
    file["md5"].as_array_mut().unwrap().push(json!({"name": 3}));
    let error = refused_import(&world, OSPF, &with_keys, &file);
    assert!(error.contains("md5.*.key"), "{error}");

    // An empty list is no sign that there are keys and no password.
    let mut empty = without(&with_password, "", "password");
    empty["md5"] = json!([]);
    world.expect(one(OSPF), empty.clone());
    let error = failure(&world.run(&format!("{update} --name edge")), 1);
    assert!(error.contains("would lose `password`"), "{error}");
    let create = format!("{words} create --file - --dry-run");
    let error = failure(&world.run_with(&create, &empty.to_string()), 1);
    assert!(error.contains("needs `password`"), "{error}");

    let mut both = with_keys;
    both["password"] = SECOND.into();
    let run = world.run_with(&create, &both.to_string());
    let error = failure(&run, 1);
    assert!(error.contains("one of `password`, `md5`"), "{error}");
    shows_none(&run, &SECRETS);

    // Null for both says that there is neither.
    let none = item(&json!({"password": null, "md5": null}));
    world.expect(one(OSPF), empty);
    world.expect(put(OSPF, &none), none.clone());
    assert_eq!(data(&world.run_with(&replace, &none.to_string())), none);
    world.expect(Expect::post(path(OSPF)).json(sent(&none)), none.clone());
    let create = format!("{words} create --file - --output json");
    assert_eq!(data(&world.run_with(&create, &none.to_string())), none);
    world.done();
}

/// The SDK reads no profile without an ID, and does not say which one it was.
#[test]
fn a_profile_without_an_id_makes_the_list_fail_with_the_cause() {
    let world = done(World::new(2));
    for resource in ALL {
        world.expect(
            texas(&path(resource), "100", "0"),
            all(&sent(&plain(resource))),
        );
        let list = world.run(&format!("firewalls network {resource} list --folder Texas"));
        let error = failure(&list, 1);
        assert!(error.contains("an item without an ID"), "{error}");
        shows_none(&list, &SECRETS);
    }
    world.done();
}
