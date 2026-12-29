//! `objects http-profiles`: servers that may sign in, and what is sent to them, in which anything can be a secret.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, page, sent, texas};

const PATH: &str = "/config/objects/v1/http-server-profiles";
const PROFILES: &str = "firewalls objects http-profiles";
/// Each place of a secret, with what is there and the part that nobody may see.
const SECRETS: [(&str, &str, &str); 7] = [
    (
        "/server/0/password",
        "tern-harbour-pass-1",
        "tern-harbour-pass-1",
    ),
    (
        "/server/0/address",
        "ann:tern-word-2@logs.example",
        "tern-word-2",
    ),
    (
        "/format/traffic/headers/1/value",
        "Bearer tern-word-3",
        "tern-word-3",
    ),
    (
        "/format/traffic/params/0/value",
        "tern-word-4",
        "tern-word-4",
    ),
    (
        "/format/traffic/payload",
        "{\"key\": \"tern-word-5\"}",
        "tern-word-5",
    ),
    (
        "/format/traffic/url_format",
        "/hook/tern-word-6",
        "tern-word-6",
    ),
    (
        "/format/traffic/not_known_to_scm",
        "tern-word-7",
        "tern-word-7",
    ),
];

fn one() -> Expect {
    Expect::get(format!("{PATH}/{}", id(1)))
}

fn put(item: &Value) -> Expect {
    Expect::put(format!("{PATH}/{}", id(1))).json(sent(item))
}

fn put_at(profile: &mut Value, place: &str, value: Value) {
    if let Some(there) = profile.pointer_mut(place) {
        *there = value;
    }
}

fn plain() -> Value {
    json!({
        "id": id(1), "name": "logs", "folder": "Texas", "tag_registration": false,
        "server": [{
            "name": "one", "address": "logs.example", "protocol": "HTTPS", "port": 443, "tls_version": "1.2",
            "certificate_profile": "None", "http_method": "POST",
        }],
    })
}

fn with_format() -> Value {
    let mut profile = plain();
    profile["server"][0]["username"] = "reader".into();
    profile["format"] = json!({"traffic": {
        "name": "Default",
        "headers": [
            {"name": "Content-Type", "value": "application/json"}, {"name": "Authorization", "value": ""},
        ],
        "params": [{"name": "key", "value": ""}],
    }});
    let traffic = &mut profile["format"]["traffic"];
    for name in ["payload", "url_format", "not_known_to_scm"] {
        traffic[name] = "".into();
    }
    profile["server"][0]["password"] = "".into();
    for (place, value, _) in SECRETS {
        put_at(&mut profile, place, value.into());
    }
    profile
}

fn hidden() -> Value {
    let mut profile = with_format();
    for (place, ..) in SECRETS {
        put_at(&mut profile, place, "[redacted]".into());
    }
    profile["server"][0]["address"] = "[redacted]@logs.example".into();
    profile
}

#[track_caller]
fn hides_all(run: &Run) {
    for text in [run.stdout_text(), run.stderr_text()] {
        for (place, _, secret) in SECRETS {
            assert!(!text.contains(secret), "{place}: {text}");
        }
    }
}

#[test]
fn both_domains_manage_a_profile_and_hide_every_secret() {
    let world = done(World::new(2 * 9));
    let profile = with_format();
    let mut moved = profile.clone();
    moved["server"][0]["address"] = "new.example".into();
    for domain in DOMAINS {
        let run = |words: &str, stdin: &str| {
            let words = format!("{domain} objects http-profiles {words} --debug");
            let run = world.run_with(&words, stdin);
            hides_all(&run);
            run
        };
        world.expect(Expect::post(PATH).json(sent(&profile)), profile.clone());
        let created = run("create --file - --output json", &profile.to_string());
        assert_eq!(data(&created), hidden(), "{domain}");
        assert!(created.stderr_text().contains(NOT_LIVE), "{domain}");

        world.expect(
            texas(PATH, "100", "0"),
            page(0, std::slice::from_ref(&profile), 1),
        );
        let all = run("list --folder Texas --output json", "");
        assert_eq!(data(&all), json!([hidden()]), "{domain}");

        world.expect(one(), profile.clone());
        let shown = run(&format!("get {} --output pretty", id(1)), "");
        assert!(shown.stdout_text().contains("Tag registration"), "{domain}");

        world.expect(
            texas(PATH, "200", "0"),
            page(0, std::slice::from_ref(&profile), 1),
        );
        run("export --folder Texas", "");

        let secrets = SECRETS.map(|(_, _, secret)| secret).join(" ");
        let answer = json!({"_errors": [{"code": "E003", "message": secrets}]});
        world.expect_status(Expect::post(PATH).json(sent(&profile)), 400, answer);
        assert_eq!(run("create --file -", &profile.to_string()).code(), Some(1));

        // Every secret is in the file again, so they can go to another server.
        world.expect(one(), profile.clone());
        world.expect(put(&moved), moved.clone());
        let replaced = run(&format!("replace {} --file -", id(1)), &moved.to_string());
        assert_eq!(replaced.code(), Some(0), "{}", replaced.stderr_text());

        let mut changed = plain();
        changed["tag_registration"] = true.into();
        world.expect(one(), plain());
        world.expect(put(&changed), changed.clone());
        let update = format!("update {} --tag-registration true --output json", id(1));
        assert_eq!(data(&run(&update, "")), changed, "{domain}");

        world.expect_empty(Expect::delete(format!("{PATH}/{}", id(1))));
        world.expect(one(), plain());
        let deleted = run(&format!("delete {} --force", id(1)), "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    }
    world.done();
}

/// Each secret alone, as the service has it, masked, and where it can be left out, not shown at all.
#[test]
fn a_change_without_a_secret_that_is_there_is_refused() {
    let parts = [
        ("/server/0/password", "server.*.password"),
        (
            "/format/traffic/headers/0/value",
            "format.traffic.headers.*.value",
        ),
        (
            "/format/traffic/params/0/value",
            "format.traffic.params.*.value",
        ),
        ("/format/traffic/payload", "format.traffic.payload"),
        ("/format/traffic/url_format", "format.traffic.url_format"),
    ];
    let world = done(World::new((2 * 5 + 3) * 2));
    for (place, spelled) in parts {
        for shown in [Some("tern-word-8"), Some("********"), None] {
            let mut there = plain();
            match place.split('/').nth(3) {
                Some("password") => there["server"][0]["username"] = "reader".into(),
                Some(list @ ("headers" | "params")) => {
                    there["format"] = json!({"traffic": {list: [{"name": "X-Tern"}]}});
                }
                _ => there["format"] = json!({"traffic": {}}),
            }
            let (holder, key) = place.rsplit_once('/').unwrap();
            match shown {
                Some(shown) => there.pointer_mut(holder).unwrap()[key] = shown.into(),
                // Nothing says that there is one.
                None if key == "payload" || key == "url_format" => continue,
                None => {}
            }
            world.expect(one(), there.clone());
            let update = format!("{PROFILES} update {} --tag-registration true", id(1));
            let run = world.run(&update);
            let error = failure(&run, 1);
            assert!(error.contains(&format!("`{spelled}`")), "{place}: {error}");
            assert!(!error.contains("tern-word-8"), "{error}");

            // Another server, and nothing about the secret.
            let mut file = plain();
            file["server"][0]["address"] = "other.example".into();
            world.expect(texas(PATH, "200", "0"), page(0, &[there], 1));
            let import = format!("{PROFILES} import --file - --output json");
            let run = world.run_with(&import, &file.to_string());
            let report = run.stdout_text();
            assert_eq!(run.code(), Some(1), "{place}: {report}");
            assert!(
                report.contains(&format!("`{spelled}`")),
                "{place}: {report}"
            );
        }
    }
    world.done();
}

/// `replace` sends only what the file has, and a list of headers in a file is the whole list.
#[test]
fn a_format_without_a_secret_that_is_there_is_refused() {
    let headers = "format.traffic.headers.*.value";
    let whole = with_format();
    let without = |place: &str| {
        let mut file = whole.clone();
        let (holder, key) = place.rsplit_once('/').unwrap();
        let holder = file.pointer_mut(holder).unwrap();
        holder.as_object_mut().unwrap().remove(key);
        file
    };
    let mut other_log = whole.clone();
    other_log["format"] = json!({"threat": {"name": "Default"}});
    let mut other_header = whole.clone();
    other_header["format"]["traffic"]["headers"] = json!([{"name": "Accept", "value": "a/b"}]);
    let mut no_header = whole.clone();
    no_header["format"]["traffic"]["headers"] = json!([]);
    // Each file, and the secret that it says nothing about.
    let files = [
        (without("/format"), "format.traffic."),
        (without("/format/traffic"), "format.traffic."),
        (other_log, "format.traffic."),
        (without("/format/traffic/payload"), "format.traffic.payload"),
        (
            without("/format/traffic/url_format"),
            "format.traffic.url_format",
        ),
        (
            without("/format/traffic/not_known_to_scm"),
            "format.traffic.not_known_to_scm",
        ),
        (without("/format/traffic/headers"), headers),
        (
            without("/format/traffic/params"),
            "format.traffic.params.*.value",
        ),
        (other_header, headers),
        (no_header, headers),
    ];
    let world = done(World::new(files.len() * 2));
    for (mut file, spelled) in files {
        file["tag_registration"] = true.into();
        world.expect(one(), whole.clone());
        let replace = format!("{PROFILES} replace {} --file - --dry-run", id(1));
        let run = world.run_with(&replace, &file.to_string());
        hides_all(&run);
        let error = failure(&run, 1);
        assert!(error.contains(&format!("`{spelled}")), "{error}");

        world.expect(
            texas(PATH, "200", "0"),
            page(0, std::slice::from_ref(&whole), 1),
        );
        let import = format!("{PROFILES} import --file - --output json --dry-run");
        let run = world.run_with(&import, &sent(&file).to_string());
        hides_all(&run);
        assert_eq!(run.code(), Some(1), "{spelled}");
        assert!(
            run.stdout_text().contains(&format!("`{spelled}")),
            "{spelled}"
        );
    }
    world.done();
}

/// A header without a value is not one that is to go, so the error says how to write both.
#[test]
fn null_takes_out_a_part_of_a_format() {
    let there = with_format();
    let world = done(World::new(1 + 6));
    let update = format!("{PROFILES} update {} --name other", id(1));
    let mut only_header = plain();
    only_header["format"] =
        json!({"traffic": {"headers": [{"name": "X-Tern", "value": "tern-word-8"}]}});
    world.expect(one(), only_header);
    let error = failure(&world.run(&update), 1);
    assert!(
        error.contains("an empty text") && error.contains("null"),
        "{error}"
    );

    let content_type = there["format"]["traffic"]["headers"][0].clone();
    let empty = json!([content_type, {"name": "Authorization", "value": ""}]);
    let gone = json!([content_type, {"name": "Authorization", "value": null}]);
    for (place, value, sent_value) in [
        ("/format", json!(null), Some(json!(null))),
        ("/format/traffic", json!(null), None),
        ("/format/traffic/payload", json!(null), Some(json!(null))),
        ("/format/traffic/headers", json!(null), Some(json!(null))),
        ("/format/traffic/headers", empty.clone(), Some(empty)),
        ("/format/traffic/headers", gone, Some(json!([content_type]))),
    ] {
        let mut file = there.clone();
        put_at(&mut file, place, value);
        let mut body = there.clone();
        match sent_value {
            Some(value) => put_at(&mut body, place, value),
            None => body["format"] = json!({}),
        }
        world.expect(one(), there.clone());
        world.expect(put(&body), body);
        let replace = format!("{PROFILES} replace {} --file -", id(1));
        let run = world.run_with(&replace, &file.to_string());
        hides_all(&run);
        assert_eq!(run.code(), Some(0), "{place}: {}", run.stderr_text());
    }
    world.done();
}

/// A webhook typed into the place of a host.
#[test]
fn a_key_in_the_path_of_an_address_is_hidden_and_goes_back() {
    let world = done(World::new(2));
    let mut there = plain();
    there["server"][0]["address"] = "hooks.example/services/T0AbCd9EfGh1JkLm".into();
    let mut changed = there.clone();
    changed["tag_registration"] = true.into();
    world.expect(one(), there.clone());
    let get = world.run(&format!("{PROFILES} get {} --output json --debug", id(1)));
    assert_eq!(data(&get)["server"][0]["address"], "[redacted]");
    world.expect(one(), there);
    world.expect(put(&changed), changed);
    let update = world.run(&format!(
        "{PROFILES} update {} --tag-registration true",
        id(1)
    ));
    assert_eq!(update.code(), Some(0), "{}", update.stderr_text());
    for run in [get, update] {
        assert!(!run.stdout_text().contains("T0AbCd9EfGh1JkLm"));
        assert!(!run.stderr_text().contains("T0AbCd9EfGh1JkLm"));
    }
    world.done();
}

/// An export has one where the service shows it in place of the password.
#[test]
fn a_new_profile_with_an_empty_password_is_refused() {
    let world = done(World::new(1));
    let mut new = plain();
    new["server"][0]["username"] = "reader".into();
    new["server"][0]["password"] = "".into();
    let create = format!("{PROFILES} create --file - --dry-run");
    let error = failure(&world.run_with(&create, &new.to_string()), 1);
    assert!(error.contains("`server.*.password`"), "{error}");

    world.expect(texas(PATH, "200", "0"), page(0, &[], 0));
    let import = format!("{PROFILES} import --file - --output json");
    let run = world.run_with(&import, &new.to_string());
    assert_eq!(run.code(), Some(1), "{}", run.stdout_text());
    assert!(run.stdout_text().contains("`server.*.password`"));

    new["server"][0]["password"] = Value::Null;
    let none = world.run_with(&create, &new.to_string());
    assert_eq!(none.code(), Some(0), "{}", none.stderr_text());
    world.done();
}

#[test]
fn null_says_that_a_server_has_no_password() {
    let world = done(World::new(1));
    let mut there = plain();
    there["server"][0]["username"] = "reader".into();
    let mut changed = plain();
    changed["server"][0]["password"] = Value::Null;
    world.expect(one(), there);
    world.expect(put(&changed), changed.clone());
    let replace = format!("{PROFILES} replace {} --file - --output json", id(1));
    assert_eq!(
        data(&world.run_with(&replace, &changed.to_string())),
        changed
    );
    world.done();
}

#[test]
fn a_header_that_says_only_the_type_needs_no_file() {
    let world = done(World::new(2));
    let mut there = plain();
    there["format"] = json!({"traffic": {
        "name": "Default", "headers": [{"name": "content-type", "value": "application/json"}],
    }});
    let mut changed = there.clone();
    changed["tag_registration"] = true.into();
    world.expect(one(), there.clone());
    world.expect(put(&changed), changed.clone());
    let update = format!(
        "{PROFILES} update {} --tag-registration true --output json",
        id(1)
    );
    assert_eq!(data(&world.run(&update)), changed);

    world.expect(
        texas(PATH, "200", "0"),
        page(0, std::slice::from_ref(&there), 1),
    );
    let import = format!("{PROFILES} import --file - --output json");
    let run = world.run_with(&import, &there.to_string());
    assert_eq!(data(&run)[0]["result"], "unchanged");
    world.done();
}

#[test]
fn a_mark_or_a_mask_is_never_sent() {
    let world = done(World::new(0));
    for (place, ..) in SECRETS {
        for mark in ["[redacted]", "********"] {
            let mut new = with_format();
            let is_address = place.ends_with("address");
            let mark = if is_address {
                format!("ann:{mark}@logs.example")
            } else {
                mark.into()
            };
            put_at(&mut new, place, mark.into());
            let run = world.run_with(&format!("{PROFILES} create --file -"), &new.to_string());
            hides_all(&run);
            let error = failure(&run, 1);
            let name = place.rsplit('/').next().unwrap();
            assert!(error.contains(&format!("{name}`")), "{place}: {error}");
        }
    }
    world.done();
}

#[test]
fn a_profile_needs_a_file_with_servers() {
    let world = done(World::new(0));
    let create = format!("{PROFILES} create --folder Texas");
    let error = failure(&world.run(&create), 2);
    assert!(error.contains("--file"), "{error}");
    let error = failure(
        &world.run_with(&format!("{create} --file -"), "{name: logs}"),
        1,
    );
    assert!(error.contains("`server` is required"), "{error}");
    world.done();
}

/// The SDK cannot read it, and its own error does not say why.
#[test]
fn a_profile_without_an_id_makes_the_list_fail_with_the_cause() {
    let world = done(World::new(1));
    world.expect(texas(PATH, "100", "0"), page(0, &[sent(&plain())], 1));
    let error = failure(&world.run(&format!("{PROFILES} list --folder Texas")), 1);
    assert!(error.contains("an item without an ID"), "{error}");
    world.done();
}

/// A real tenant dropped it without an error (issue 350).
#[test]
fn a_description_is_refused_unless_the_service_has_the_same() {
    let says = "`description` cannot be set: the service drops it";
    let mut described = plain();
    described["description"] = "For the logs".into();
    let world = done(World::new(4));
    let create = format!("{PROFILES} create --file - --dry-run");
    let error = failure(&world.run_with(&create, &described.to_string()), 1);
    assert!(error.contains(says), "{error}");
    let replace = format!("{PROFILES} replace {} --file -", id(1));
    let import = format!("{PROFILES} import --file - --output json");
    let list = |there: &Value| {
        world.expect(
            texas(PATH, "200", "0"),
            page(0, std::slice::from_ref(there), 1),
        );
    };
    world.expect(one(), plain());
    let error = failure(&world.run_with(&replace, &described.to_string()), 1);
    assert!(error.contains(says), "{error}");
    list(&plain());
    let run = world.run_with(&import, &described.to_string());
    assert_eq!(run.code(), Some(1), "{}", run.stdout_text());
    assert!(run.stdout_text().contains(says), "{}", run.stdout_text());

    list(&described);
    let same = world.run_with(&import, &described.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");
    let mut other = described.clone();
    other["tag_registration"] = Value::Null;
    world.expect(one(), described);
    world.expect(put(&other), other.clone());
    let replaced = world.run_with(&replace, &other.to_string());
    assert_eq!(replaced.code(), Some(0), "{}", replaced.stderr_text());
    world.done();

    // Null asks for nothing, so it is not sent.
    let world = done(World::new(1));
    let mut file = plain();
    file["description"] = Value::Null;
    world.expect(Expect::post(PATH).json(sent(&plain())), plain());
    let create = format!("{PROFILES} create --file -");
    let created = world.run_with(&create, &file.to_string());
    assert_eq!(created.code(), Some(0), "{}", created.stderr_text());
    world.done();
}
