//! `network ike-gateways`, whose keys never come out. Nobody has seen an answer of the service, so these have the fields
//! of the vendor's specification.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const PATH: &str = "/config/network/v1/ike-gateways";
const COMMAND: &str = "firewalls network ike-gateways";

const KEY: &str = "invented-shared-1";
const FIRST: &str = "696e76656e7465642d31";
const SECOND: &str = "696e76656e7465642d32";
const KEYS: [&str; 3] = [KEY, FIRST, SECOND];

fn one() -> Expect {
    Expect::get(format!("{PATH}/{}", id(1)))
}

fn put(item: &Value) -> Expect {
    Expect::put(format!("{PATH}/{}", id(1))).json(sent(item))
}

fn all(item: &Value) -> Value {
    page(0, std::slice::from_ref(item), 1)
}

/// Everything that the vendor's specification has, also what the SDK does not name, and one field that nobody knows.
fn gateway() -> Value {
    json!({
        "id": id(1), "name": "branch", "folder": "Texas", "not_known_to_scm": [1],
        "authentication": {"pre_shared_key": {"key": KEY}},
        "peer_address": {"ip": "192.0.2.1"},
        "peer_id": {"type": "ufqdn", "id": "peer@example.com"},
        "local_id": {"type": "keyid", "id": "a1b2"},
        "local_address": {"interface": "vlan", "ip": "198.51.100.1/24"},
        "ipv6": false,
        "protocol": {
            "version": "ikev2-preferred",
            "ikev1": {"ike_crypto_profile": "old", "dpd": {"enable": true}},
            "ikev2": {
                "ike_crypto_profile": "strong", "dpd": {"enable": false},
                "pq_ppk": {"enabled": true, "negotiation_mode": "mandatory", "keys": [
                    {"name": "one", "key": FIRST, "enabled": true}, {"name": "two", "key": SECOND, "enabled": false},
                ]},
                "pq_kem": {"enable": true, "block_vulnerable_cipher": false},
                "ikev2_fragment": {"enable": true},
            },
        },
        "protocol_common": {
            "nat_traversal": {"enable": true}, "passive_mode": false, "fragmentation": {"enable": false},
        },
    })
}

/// Without post-quantum keys, so flags are enough to change it.
fn simple() -> Value {
    let mut item = gateway();
    if let Some(ikev2) = item["protocol"]["ikev2"].as_object_mut() {
        ikev2.remove("pq_ppk");
    }
    item
}

fn certificate() -> Value {
    json!({"certificate": {
        "allow_id_payload_mismatch": true, "certificate_profile": "ca",
        "local_certificate": {"local_certificate_name": "own"}, "strict_validation_revocation": false,
        "use_management_as_source": false,
    }})
}

fn signed() -> Value {
    let mut item = simple();
    item["authentication"] = certificate();
    item
}

/// The gateway as `scm` shows it.
fn hidden(item: &Value) -> Value {
    let mut item = item.clone();
    let mut hide = |pointer: &str| {
        if let Some(key @ Value::String(_)) = item.pointer_mut(pointer) {
            *key = "[redacted]".into();
        }
    };
    hide("/authentication/pre_shared_key/key");
    hide("/protocol/ikev2/pq_ppk/keys/0/key");
    hide("/protocol/ikev2/pq_ppk/keys/1/key");
    item
}

#[track_caller]
fn shows_none(run: &Run, secrets: &[&str]) {
    let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
    for secret in secrets {
        assert!(!shown.contains(secret), "{shown}");
    }
}

fn file_of(fields: Value) -> Value {
    let mut file = fields;
    file["name"] = "branch".into();
    file["folder"] = "Texas".into();
    file
}

/// Imports `file` where the service has `there`, which must be refused before anything is sent.
#[track_caller]
fn refused_import(world: &World, there: &Value, file: &Value) -> String {
    world.expect(texas(PATH, "200", "0"), all(there));
    let import = format!("{COMMAND} import --file - --output json");
    let run = world.run_with(&import, &file.to_string());
    assert_eq!(run.code(), Some(1), "{}", run.stdout_text());
    shows_none(&run, &[KEY, FIRST, SECOND, "****"]);
    format!("{}{}", run.stdout_text(), run.stderr_text())
}

/// Imports `file` where the service has `there`, and expects that `changed` is sent.
#[track_caller]
fn imported(world: &World, there: &Value, file: &Value, changed: &Value) {
    world.expect(texas(PATH, "200", "0"), all(there));
    world.expect(one(), there.clone());
    world.expect(put(changed), changed.clone());
    let import = format!("{COMMAND} import --file - --output json");
    let run = world.run_with(&import, &file.to_string());
    assert_eq!(data(&run)[0]["result"], "updated", "{file}");
    shows_none(&run, &KEYS);
}

#[test]
fn both_domains_have_every_everyday_command() {
    // A deletion signs in twice.
    let world = done(World::new(2 * 8));
    let there = gateway();
    for domain in DOMAINS {
        let run = |words: &str, stdin: &str| {
            let words = format!("{domain} network ike-gateways {words} --output json");
            world.run_with(&words, stdin)
        };
        world.expect(texas(PATH, "100", "0"), all(&there));
        let list = data(&run("list --folder Texas", ""));
        assert_eq!(list, json!([hidden(&there)]));
        world.expect(named(PATH, "branch"), all(&there));
        world.expect(one(), there.clone());
        assert_eq!(data(&run("get branch --folder Texas", "")), hidden(&there));

        world.expect(Expect::post(PATH).json(sent(&there)), there.clone());
        let created = run("create --file -", &there.to_string());
        assert_eq!(data(&created), hidden(&there));
        assert!(created.stderr_text().ends_with(NOT_LIVE));

        let mut renamed = there.clone();
        renamed["name"] = "other".into();
        world.expect(one(), there.clone());
        world.expect(put(&renamed), renamed.clone());
        let replace = format!("replace {} --file -", id(1));
        let replaced = run(&replace, &renamed.to_string());
        assert_eq!(data(&replaced), hidden(&renamed));

        let mut simple_renamed = simple();
        simple_renamed["name"] = "other".into();
        world.expect(one(), simple());
        world.expect(put(&simple_renamed), simple_renamed.clone());
        let update = format!("update {} --name other --pre-shared-key-stdin", id(1));
        assert_eq!(data(&run(&update, KEY)), hidden(&simple_renamed));

        world.expect(texas(PATH, "200", "0"), all(&there));
        let file = data(&run("export --folder Texas", ""));
        assert_eq!(file[0]["protocol"], hidden(&there)["protocol"]);

        world.expect(one(), there.clone());
        world.expect_empty(Expect::delete(format!("{PATH}/{}", id(1))));
        let deleted = run(&format!("delete {} --force", id(1)), "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    }
    world.done();
}

/// Also under a name that nobody has told `scm` of, as a text and inside something else.
#[test]
fn no_key_ever_comes_out() {
    const UNKNOWN: [&str; 5] = [
        "invented-top-3",
        "invented-list-4",
        "invented-deep-5",
        "invented-cert-6",
        "invented-peer-7",
    ];
    let mut there = gateway();
    there["fallback"] = UNKNOWN[0].into();
    there["protocol"]["ikev2"]["pq_ppk"]["keys"][1]["seed"] = UNKNOWN[1].into();
    there["protocol"]["ikev1"]["more"] = json!({"entries": [UNKNOWN[2]]});
    there["authentication"]["pre_shared_key"]["older"] = UNKNOWN[3].into();
    there["peer_address"] = json!({"dynamic": {"proof": UNKNOWN[4]}});
    let secrets = [&KEYS[..], &UNKNOWN].concat();
    let world = done(World::new(7));
    for _ in 0..2 {
        world.expect(texas(PATH, "100", "0"), all(&there));
    }
    for _ in 0..2 {
        world.expect(one(), there.clone());
    }
    world.expect(texas(PATH, "200", "0"), all(&there));
    world.expect(Expect::post(PATH).json(sent(&there)), there.clone());
    let echo = json!({"_errors": [{"code": "E1", "message": format!("bad {KEY} and {FIRST}")}]});
    world.expect_status(Expect::post(PATH).json(sent(&there)), 400, echo);
    let (file, get) = (there.to_string(), format!("get {}", id(1)));
    for (words, stdin, code) in [
        ("list --folder Texas --output json", "", 0),
        ("list --folder Texas --debug", "", 0),
        (&format!("{get} --output json --debug"), "", 0),
        (&format!("{get} --output pretty"), "", 0),
        ("export --folder Texas", "", 0),
        ("create --file - --output json --debug", &file, 0),
        ("create --file - --output json --dry-run", &file, 0),
        ("create --file - --debug", &file, 1),
    ] {
        let run = world.run_with(&format!("sase network ike-gateways {words}"), stdin);
        assert_eq!(run.code(), Some(code), "{words}: {}", run.stderr_text());
        shows_none(&run, &secrets);
    }
    // A key in the wrong place of a file is one too.
    for authentication in [
        json!({"pre_shared_key": KEY}),
        json!({"psk": {"key": KEY}}),
        json!([KEY]),
    ] {
        let mut wrong = simple();
        wrong["authentication"] = authentication;
        let run = world.run_with(&format!("{COMMAND} create --file -"), &wrong.to_string());
        failure(&run, 1);
        shows_none(&run, &KEYS);
    }
    // A command line is no place for it.
    let typed = world.run(&format!("{COMMAND} update branch --pre-shared-key {KEY}"));
    failure(&typed, 2);
    shows_none(&typed, &KEYS);
    world.done();
}

#[test]
fn a_change_needs_the_shared_key_again() {
    let there = simple();
    let world = done(World::new(3));
    let update = format!(
        "{COMMAND} update {} --passive-mode true --output json",
        id(1)
    );
    world.expect(one(), there.clone());
    let run = world.run(&update);
    let error = failure(&run, 1);
    let lost = "would lose `authentication.pre_shared_key.key`";
    assert!(error.contains(lost), "{error}");
    assert!(error.contains("--pre-shared-key-stdin"), "{error}");
    shows_none(&run, &KEYS);

    let mut changed = there.clone();
    changed["protocol_common"]["passive_mode"] = true.into();
    changed["authentication"]["pre_shared_key"]["key"] = "invented-new-9".into();
    let file = done(world.sandbox.write_config("key", "invented-new-9"));
    let from_file = format!("--pre-shared-key-file {}", file.display());
    for (flag, stdin) in [
        ("--pre-shared-key-stdin", "invented-new-9"),
        (&from_file, ""),
    ] {
        world.expect(one(), there.clone());
        world.expect(put(&changed), changed.clone());
        let run = world.run_with(&format!("{update} {flag}"), stdin);
        assert_eq!(data(&run), hidden(&changed));
        shows_none(&run, &["invented-new-9"]);
    }
    world.done();
}

/// A list has no names that tell which key is which, so each entry in a file needs its key.
#[test]
fn a_change_needs_every_post_quantum_key_again() {
    let there = gateway();
    let world = done(World::new(1 + 3 + 2));
    let place = "protocol.ikev2.pq_ppk.keys.*.key";
    world.expect(one(), there.clone());
    let update = format!(
        "{COMMAND} update {} --name other --pre-shared-key-stdin",
        id(1)
    );
    let error = failure(&world.run_with(&update, KEY), 1);
    assert!(error.contains(&format!("would lose `{place}`")), "{error}");
    assert!(error.contains("`import` or `replace`"), "{error}");

    let with_keys = |keys: Value| {
        file_of(json!({
            "authentication": {"pre_shared_key": {"key": KEY}},
            "protocol": {"ikev2": {"pq_ppk": {"keys": keys}}},
        }))
    };
    for keys in [
        json!([{"name": "one", "enabled": true}, {"name": "two", "key": SECOND}]),
        json!([{"name": "one", "key": FIRST}, {"name": "two", "key": SECOND}, {"name": "three"}]),
        json!([{"name": "one", "key": ""}]),
    ] {
        let error = refused_import(&world, &there, &with_keys(keys));
        assert!(error.contains(place), "{error}");
    }
    // Null says that there is none.
    for keys in [
        json!([{"name": "two", "key": SECOND}]),
        json!([{"name": "one", "key": null}]),
    ] {
        let mut changed = there.clone();
        changed["protocol"]["ikev2"]["pq_ppk"]["keys"] = keys.clone();
        imported(&world, &there, &with_keys(keys), &changed);
    }
    world.done();
}

/// A key and a certificate exclude each other, and nothing of the old one stays.
#[test]
fn a_gateway_signs_in_with_a_key_or_a_certificate() {
    let world = done(World::new(4));
    let (with_key, with_certificate) = (simple(), signed());
    let file = file_of(json!({"authentication": certificate()}));
    imported(&world, &with_key, &file, &with_certificate);

    let update = format!("{COMMAND} update {} --output json", id(1));
    world.expect(one(), with_certificate.clone());
    world.expect(put(&with_key), with_key.clone());
    let run = world.run_with(&format!("{update} --pre-shared-key-stdin"), KEY);
    assert_eq!(data(&run), hidden(&with_key));

    // With a certificate there is no secret to miss.
    let mut renamed = with_certificate.clone();
    renamed["name"] = "other".into();
    world.expect(one(), with_certificate.clone());
    world.expect(put(&renamed), renamed.clone());
    assert_eq!(data(&world.run(&format!("{update} --name other"))), renamed);

    let list = || all(&with_certificate);
    world.expect(texas(PATH, "200", "0"), list());
    let export = world.run(&format!("{COMMAND} export --folder Texas --output json"));
    assert_eq!(data(&export), json!([with_certificate]));
    world.done();
}

#[test]
fn an_export_without_secrets_is_imported_as_unchanged() {
    let world = done(World::new(4));
    // What the service may send in place of a key: nothing in it.
    let mut empty = gateway();
    empty["authentication"]["pre_shared_key"]["key"] = "".into();
    let keys = empty.pointer_mut("/protocol/ikev2/pq_ppk/keys").unwrap();
    for key in keys.as_array_mut().unwrap() {
        key.as_object_mut().unwrap().remove("key");
    }
    for there in [signed(), empty.clone()] {
        world.expect(texas(PATH, "200", "0"), all(&there));
        let export = world.run(&format!("{COMMAND} export --folder Texas"));
        let file = export.stdout_text().into_owned();
        assert!(!file.contains("[redacted]"), "{file}");
        world.expect(texas(PATH, "200", "0"), all(&there));
        let import = format!("{COMMAND} import --file - --output json");
        let report = data(&world.run_with(&import, &file));
        assert_eq!(report[0]["result"], "unchanged", "{report}");
    }
    world.done();
}

/// Neither the mark of `scm`, nor the mask of a service, nor an empty key is ever sent.
#[test]
fn what_stands_for_a_key_is_never_sent() {
    let world = done(World::new(1 + 2 * 2));
    let import = format!("{COMMAND} import --file - --output json");
    world.expect(texas(PATH, "200", "0"), all(&gateway()));
    let export = world.run(&format!("{COMMAND} export --folder Texas --output json"));
    let error = failure(&world.run_with(&import, &export.stdout_text()), 1);
    assert!(
        error.contains("authentication.pre_shared_key.key"),
        "{error}"
    );
    assert!(error.contains("put in the secret"), "{error}");

    for stand_in in ["********", ""] {
        let mut there = simple();
        there["authentication"]["pre_shared_key"]["key"] = stand_in.into();
        world.expect(one(), there.clone());
        let run = world.run(&format!("{COMMAND} update {} --name other", id(1)));
        let error = failure(&run, 1);
        assert!(error.contains("would lose"), "{error}");
        shows_none(&run, &["****"]);

        // The same gateway in a file, with a change beside it.
        let mut file = there.clone();
        file["ipv6"] = true.into();
        if stand_in.is_empty() {
            let error = refused_import(&world, &there, &file);
            assert!(error.contains("pre_shared_key.key"), "{error}");
            world.expect(one(), there);
            let replace = format!("{COMMAND} replace {} --file -", id(1));
            let error = failure(&world.run_with(&replace, &file.to_string()), 1);
            assert!(error.contains("pre_shared_key.key"), "{error}");
        } else {
            let error = failure(&world.run_with(&import, &file.to_string()), 1);
            assert!(error.contains("has a mask"), "{error}");
        }
    }
    world.done();
}

/// The service may leave keys out, so that an export has none. A copy in another folder would have none either.
#[test]
fn a_new_gateway_needs_a_word_on_each_key() {
    let world = done(World::new(2));
    let create = format!("{COMMAND} create --file - --output json");
    let shared = "/authentication/pre_shared_key";
    let quantum = "/protocol/ikev2/pq_ppk/keys/1";
    let with = |holder: &str, key: Option<Value>| {
        let mut file = gateway();
        let fields = file.pointer_mut(holder).and_then(Value::as_object_mut);
        let fields = fields.unwrap();
        fields.remove("key");
        fields.extend(key.map(|key| ("key".to_owned(), key)));
        file
    };
    for (holder, name) in [
        (shared, "`authentication.pre_shared_key.key`"),
        (quantum, "`protocol.ikev2.pq_ppk.keys.*.key`"),
    ] {
        for key in [None, Some("".into())] {
            let file = with(holder, key).to_string();
            let error = failure(&world.run_with(&format!("{create} --dry-run"), &file), 1);
            assert!(error.contains(name), "{error}");
        }
    }
    // A shared key is what the gateway signs in with, so there is always one.
    let nothing = with(shared, Some(Value::Null)).to_string();
    let error = failure(&world.run_with(&create, &nothing), 1);
    assert!(error.contains("key` is required"), "{error}");
    world.expect(one(), gateway());
    let replace = format!("{COMMAND} replace {} --file -", id(1));
    let error = failure(&world.run_with(&replace, &nothing), 1);
    assert!(error.contains("key` is required"), "{error}");

    let none = with(quantum, Some(Value::Null));
    world.expect(Expect::post(PATH).json(sent(&none)), none.clone());
    let created = data(&world.run_with(&create, &none.to_string()));
    assert_eq!(created, hidden(&none));
    world.done();
}

/// YAML reads such a key as a number, which would be another key: 12e4 is 120000.0.
#[test]
fn a_post_quantum_key_without_quotes_is_refused() {
    let world = done(World::new(2 * 3));
    let there = gateway();
    for key in ["69766572", "12e4", "0x4f"] {
        let file = format!(
            "name: branch\nfolder: Texas\nauthentication: {{pre_shared_key: {{key: {KEY}}}}}\n\
             peer_address: {{ip: 192.0.2.1}}\n\
             protocol: {{version: ikev2, ikev2: {{pq_ppk: {{keys: [{{name: one, key: {key}}}]}}}}}}\n"
        );
        let mut runs = vec![world.run_with(&format!("{COMMAND} create --file -"), &file)];
        // Both a new gateway and one that is there.
        for items in [&[][..], std::slice::from_ref(&there)] {
            world.expect(texas(PATH, "200", "0"), page(0, items, items.len()));
            runs.push(world.run_with(&format!("{COMMAND} import --file -"), &file));
        }
        for run in runs {
            assert_eq!(run.code(), Some(1), "{key}: {}", run.stdout_text());
            let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
            let says = "`protocol.ikev2.pq_ppk.keys.*.key` must be text; put it in quotes";
            assert!(shown.contains(says), "{key}: {shown}");
            shows_none(&run, &[KEY, key, "120000"]);
        }
    }
    world.done();
}

/// The SDK reads such an answer, and the stored key would be lost without a word.
#[test]
fn a_gateway_that_does_not_show_how_it_signs_in_needs_that_again() {
    let world = done(World::new(2 * 3));
    let update = format!("{COMMAND} update {} --passive-mode true", id(1));
    let mut changed = simple();
    changed["protocol_common"]["passive_mode"] = true.into();
    for shown in [json!({}), json!({"pre_shared_key": null})] {
        let mut there = simple();
        there["authentication"] = shown.clone();
        world.expect(one(), there.clone());
        let error = failure(&world.run(&update), 1);
        let says = "does not show how the gateway signs in";
        assert!(error.contains(says), "{shown}: {error}");
        assert!(error.contains("--pre-shared-key-stdin"), "{error}");

        let file = file_of(json!({"authentication": shown, "ipv6": true}));
        let error = refused_import(&world, &there, &file);
        assert!(error.contains(says), "{shown}: {error}");

        world.expect(one(), there);
        world.expect(put(&changed), changed.clone());
        let words = format!("{update} --pre-shared-key-stdin --output json");
        assert_eq!(data(&world.run_with(&words, KEY)), hidden(&changed));

        // A new one has no service that could have left something out.
        let mut new = simple();
        new["authentication"] = shown;
        let create = format!("{COMMAND} create --file -");
        let error = failure(&world.run_with(&create, &new.to_string()), 1);
        assert!(error.contains("needs exactly one of"), "{error}");
    }
    world.done();
}

#[test]
fn flags_make_a_gateway() {
    let world = done(World::new(1));
    let mut new = simple();
    for pointer in ["", "/protocol/ikev1", "/protocol/ikev2"] {
        let fields = new.pointer_mut(pointer).and_then(Value::as_object_mut);
        let fields = fields.unwrap();
        for name in [
            "not_known_to_scm",
            "local_address",
            "ipv6",
            "dpd",
            "pq_kem",
            "ikev2_fragment",
        ] {
            fields.remove(name);
        }
    }
    world.expect(Expect::post(PATH).json(sent(&new)), new.clone());
    let create = format!("{COMMAND} create --name branch --folder Texas --output json");
    let run = world.run_with(
        &format!(
            "{create} --pre-shared-key-stdin --peer-ip 192.0.2.1 --peer-id-type ufqdn --peer-id peer@example.com \
             --local-id-type keyid --local-id a1b2 --ike-version ikev2-preferred --ikev1-crypto-profile old \
             --ikev2-crypto-profile strong --nat-traversal true --passive-mode false --fragmentation false"
        ),
        KEY,
    );
    assert_eq!(data(&run), hidden(&new));

    let key = "--pre-shared-key-stdin";
    let peer = "--peer-ip 192.0.2.1";
    let version = "--ike-version ikev2";
    for (flags, says) in [
        (format!("{key} {peer}"), "`protocol` is required"),
        (
            format!("{key} {peer} {version} --peer-id a"),
            "`peer_id` needs both `type` and `id`",
        ),
        (
            format!("{key} {peer} {version} --local-id-type fqdn"),
            "`local_id` needs both `type` and `id`",
        ),
    ] {
        let run = world.run_with(&format!("{create} {flags} --dry-run"), KEY);
        let error = failure(&run, 1);
        assert!(error.contains(says), "{flags}: {error}");
        shows_none(&run, &KEYS);
    }
    for (flags, says) in [
        (peer, "--pre-shared-key-file"),
        (key, "--peer-ip <TEXT>|--peer-fqdn"),
    ] {
        let error = failure(&world.run(&format!("{create} {flags}")), 2);
        assert!(error.contains(says), "{flags}: {error}");
    }
    world.done();
}

#[test]
fn another_kind_of_address_takes_the_place_of_the_old_one() {
    let world = done(World::new(4));
    let there = signed();
    let with = |address: Value| {
        let mut item = there.clone();
        item["peer_address"] = address;
        item
    };
    let update = format!("{COMMAND} update {} --output json", id(1));
    let (named, open) = (
        with(json!({"fqdn": "peer.example"})),
        with(json!({"dynamic": {}})),
    );
    for (flag, before, after) in [
        ("--peer-fqdn peer.example", &there, &named),
        ("--peer-ip 192.0.2.1", &open, &there),
    ] {
        world.expect(one(), before.clone());
        world.expect(put(after), after.clone());
        assert_eq!(data(&world.run(&format!("{update} {flag}"))), *after);
    }
    let file = file_of(json!({"peer_address": {"dynamic": {}}}));
    imported(&world, &there, &file, &open);
    let file = file_of(json!({"peer_address": {"dyn": {}}}));
    let error = refused_import(&world, &there, &file);
    assert!(error.contains("`peer_address.dyn` is not known"), "{error}");
    world.done();
}

#[test]
fn a_word_that_scm_does_not_know_is_refused_unless_the_service_has_it() {
    let world = done(World::new(4));
    let there = signed();
    let later = |name: &str| {
        let mut item = there.clone();
        item["protocol"]["version"] = name.into();
        item["peer_id"]["type"] = name.into();
        item
    };
    for (fields, says) in [
        (
            json!({"protocol": {"version": "ikev3"}}),
            "`protocol.version` is `ikev3`",
        ),
        (
            json!({"peer_id": {"type": "mail"}}),
            "`peer_id.type` is `mail`",
        ),
        (
            json!({"authentication": {"psk": {"key": KEY}}}),
            "`authentication.psk` is not known",
        ),
    ] {
        let error = refused_import(&world, &there, &file_of(fields));
        assert!(error.contains(says), "{error}");
    }
    let mut changed = later("novel");
    changed["ipv6"] = true.into();
    imported(&world, &later("novel"), &changed, &changed);
    world.done();
}

/// The SDK reads neither, and does not say which gateway it was.
#[test]
fn an_answer_that_scm_cannot_read_names_the_known_causes() {
    let world = done(World::new(4));
    let mut bare = simple();
    let holder = bare["authentication"]["pre_shared_key"].as_object_mut();
    holder.unwrap().remove("key");
    for item in [sent(&simple()), bare.clone()] {
        world.expect(texas(PATH, "100", "0"), all(&item));
        let run = world.run(&format!("{COMMAND} list --folder Texas"));
        let error = failure(&run, 1);
        assert!(error.contains("a gateway without an ID"), "{error}");
        assert!(error.contains("without its pre-shared key"), "{error}");
        shows_none(&run, &KEYS);
    }
    world.expect(one(), bare.clone());
    let error = failure(&world.run(&format!("{COMMAND} get {}", id(1))), 1);
    assert!(error.contains("without its pre-shared key"), "{error}");

    // The gateway is made all the same.
    world.expect(Expect::post(PATH).json(sent(&simple())), bare);
    let create = format!("{COMMAND} create --file -");
    let run = world.run_with(&create, &simple().to_string());
    let error = failure(&run, 1);
    assert!(error.contains("may be saved all the same"), "{error}");
    shows_none(&run, &KEYS);
    world.done();
}

#[test]
fn help_says_what_nobody_tried_and_what_a_change_needs() {
    let world = done(World::new(0));
    let help = |words: &str| {
        let help = world.run(&format!("sase network ike-gateways {words} --help"));
        let words = help.stdout_text();
        words.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    assert!(help("").contains("Nobody has tried this with a real tenant yet"));
    assert!(help("update").contains("needs the pre-shared key again"));
    for verb in ["create", "update", "replace", "import"] {
        let help = help(verb);
        let says = "scm does not check whether they are there";
        assert_eq!(help.matches(says).count(), 1, "{verb}: {help}");
    }
    let old = world.run("strata net ike-gateway update x --add-y");
    let error = failure(&old, 2);
    let new = "is now `scm firewalls network ike-gateways update` or `scm sase network ike-gateways update`";
    assert!(error.contains(new), "{error}");
    assert!(!error.contains("still to come"), "{error}");
    world.done();
}
