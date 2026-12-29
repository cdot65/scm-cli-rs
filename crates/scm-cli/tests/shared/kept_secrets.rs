//! The secrets that Strata Cloud Manager shows as an encrypted text beginning with `-AQ==`, which a real tenant took back
//! for the same secret (issue 309). `scm` sends back only the one that the item has at that moment, and only if nothing
//! is said of it. What the service shows in another form is in the tests of each resource.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::{World, data, done, failure, id, page, sent, texas};

/// How the texts begin that no output may have.
const ENCRYPTED: &str = "-AQ==";
const FIRST: &str = "-AQ==petrel/Harbour+first1==";
const SECOND: &str = "-AQ==petrel/Harbour+second2==";
const CLEAR: &str = "petrel-harbour-clear-3";

struct Case {
    command: &'static str,
    path: &'static str,
    item: Value,
    /// The object with the secret, and the name of the secret there.
    secret: (&'static str, &'static str),
    /// Flags that change something else, and what they change.
    flags: Option<(&'static str, &'static str, Value)>,
    /// Where the secret goes: a file that has another one needs the secret.
    address: Option<(&'static str, Value)>,
}

impl Case {
    fn pointer(&self) -> String {
        format!("{}/{}", self.secret.0, self.secret.1)
    }

    /// As an error spells it.
    fn field(&self) -> String {
        let field = self.pointer()[1..].replace("/0/", ".*.");
        field.replace("type/url/", "type/*/").replace('/', ".")
    }

    /// Changes something else, which `scm` sends as it is.
    fn touch(&self, item: &mut Value) {
        match self.command {
            // Unknown fields are refused there.
            ROUTERS => put_at(item, "/routing_stack", "legacy".into()),
            _ => put_at(item, "/not_known_to_scm", json!([1])),
        }
    }

    fn one(&self) -> Expect {
        Expect::get(format!("{}/{}", self.path, id(1)))
    }

    fn put(&self, item: &Value) -> Expect {
        Expect::put(format!("{}/{}", self.path, id(1))).json(sent(item))
    }

    /// Runs a command on the item, which the service has as `there`, and expects that `changed` is sent.
    #[track_caller]
    fn run(&self, there: &Value, words: &str, stdin: &Value, changed: Option<&Value>) -> Run {
        let world = done(World::new(1));
        if words.starts_with("import") {
            let all = page(0, std::slice::from_ref(there), 1);
            world.expect(texas(self.path, "200", "0"), all);
        }
        if !words.starts_with("import") || changed.is_some() {
            world.expect(self.one(), there.clone());
        }
        if let Some(changed) = changed {
            world.expect(self.put(changed), changed.clone());
        }
        let words = format!("firewalls {} {words} --output json --debug", self.command);
        let run = world.run_with(&words, &stdin.to_string());
        hides(&run);
        world.done();
        run
    }

    /// Replaces and imports `file`, and expects that `changed` is sent.
    #[track_caller]
    fn takes(&self, there: &Value, file: &Value, changed: &Value) {
        let about = self.command;
        let replaced = self.run(there, &replace(), file, Some(changed));
        assert_eq!(replaced.code(), Some(0), "{}", replaced.stderr_text());
        let imported = self.run(there, IMPORT, file, Some(changed));
        assert_eq!(imported.code(), Some(0), "{}", imported.stdout_text());
        assert_eq!(data(&imported)[0]["result"], "updated", "{about}");
    }

    /// The same for a file that is refused before anything is sent, with an error that names `field`.
    #[track_caller]
    fn refuses(&self, there: &Value, file: &Value, field: &str) {
        for words in [&replace(), IMPORT] {
            let run = self.run(there, words, file, None);
            let said = format!("{}{}", run.stdout_text(), run.stderr_text());
            assert_eq!(run.code(), Some(1), "{} {words}: {said}", self.command);
            assert!(said.contains(field), "{} {words}: {said}", self.command);
        }
    }
}

const IMPORT: &str = "import --file -";

fn replace() -> String {
    format!("replace {} --file -", id(1))
}

/// A router with one OSPFv3 profile, which has the `key` at `at`.
fn router_v3(at: &'static str, mut profile: Value) -> Case {
    profile["name"] = "a".into();
    profile["spi"] = "00000100".into();
    let holders = [
        ("/ah/sha1", "/vrf/0/ospfv3/auth_profile/0/ah/sha1"),
        ("/ah/sha512", "/vrf/0/ospfv3/auth_profile/0/ah/sha512"),
        (
            "/esp/authentication/sha1",
            "/vrf/0/ospfv3/auth_profile/0/esp/authentication/sha1",
        ),
        (
            "/esp/authentication/md5",
            "/vrf/0/ospfv3/auth_profile/0/esp/authentication/md5",
        ),
        (
            "/esp/encryption",
            "/vrf/0/ospfv3/auth_profile/0/esp/encryption",
        ),
    ];
    let holder = holders.into_iter().find(|(place, _)| *place == at);
    let (_, holder) = holder.unwrap_or_else(|| panic!("no place {at}"));
    Case {
        command: ROUTERS,
        path: "/config/network/v1/logical-routers",
        item: json!({"id": id(1), "name": "one", "folder": "Texas", "vrf": [
            {"name": "default", "ospfv3": {"auth_profile": [profile]}},
        ]}),
        secret: (holder, "key"),
        flags: None,
        address: Some(("/vrf/0/ospfv3/auth_profile/0/spi", "00000200".into())),
    }
}

fn cases() -> Vec<Case> {
    let case = |command, path, fields: Value, secret| {
        let mut item = json!({"id": id(1), "name": "one", "folder": "Texas"});
        if let (Some(item), Value::Object(fields)) = (item.as_object_mut(), fields) {
            item.extend(fields);
        }
        Case {
            command,
            path,
            item,
            secret,
            flags: None,
            address: None,
        }
    };
    let new_address = || json!("198.51.100.9");
    vec![
        Case {
            flags: Some(("--timelimit 20", "/timelimit", json!(20))),
            address: Some(("/server/1/address", new_address())),
            ..case(
                "identity ldap-profiles",
                "/config/identity/v1/ldap-server-profiles",
                json!({"base": "dc=example", "bind_dn": "cn=reader", "bind_password": FIRST, "timelimit": 10, "server": [
                    {"name": "a", "address": "192.0.2.1", "port": 636}, {"name": "b", "address": "192.0.2.2"},
                ]}),
                ("", "bind_password"),
            )
        },
        Case {
            flags: Some(("--retries 4", "/retries", json!(4))),
            address: Some(("/server/0/ip_address", new_address())),
            ..case(
                "identity radius-profiles",
                "/config/identity/v1/radius-server-profiles",
                json!({"protocol": {"PAP": {}}, "retries": 3, "server": [
                    {"name": "a", "ip_address": "192.0.2.1", "port": 1812, "secret": FIRST},
                    {"name": "b", "ip_address": "192.0.2.2", "secret": SECOND},
                ]}),
                ("/server/0", "secret"),
            )
        },
        Case {
            flags: Some(("--server-timeout 9", "/timeout", json!(9))),
            address: Some(("/server/0/address", new_address())),
            ..case(
                "identity tacacs-profiles",
                "/config/identity/v1/tacacs-server-profiles",
                json!({"protocol": "CHAP", "timeout": 5, "server": [
                    {"name": "a", "address": "192.0.2.1", "port": 49, "secret": FIRST},
                    {"name": "b", "address": "192.0.2.2", "secret": SECOND},
                ]}),
                ("/server/0", "secret"),
            )
        },
        case(
            "network bgp-auth-profiles",
            "/config/network/v1/bgp-auth-profiles",
            json!({"secret": FIRST}),
            ("", "secret"),
        ),
        case(
            "network ospf-auth-profiles",
            "/config/network/v1/ospf-auth-profiles",
            json!({"password": FIRST}),
            ("", "password"),
        ),
        case(
            "network ospf-auth-profiles",
            "/config/network/v1/ospf-auth-profiles",
            json!({"md5": [
                {"name": 1, "key": FIRST, "preferred": true}, {"name": 2, "key": SECOND, "preferred": false},
            ]}),
            ("/md5/0", "key"),
        ),
        case(
            ROUTERS,
            "/config/network/v1/logical-routers",
            json!({"vrf": [{"name": "default", "ospf": {"auth_profile": [{"name": "a", "md5": [
                {"name": 1, "key": FIRST, "preferred": true}, {"name": 2, "key": SECOND, "preferred": false},
            ]}]}}]}),
            ("/vrf/0/ospf/auth_profile/0/md5/0", "key"),
        ),
        Case {
            flags: Some(("--routing-stack legacy", "/routing_stack", "legacy".into())),
            ..case(
                ROUTERS,
                "/config/network/v1/logical-routers",
                json!({"vrf": [{"name": "default", "ospf": {"auth_profile": [{"name": "a", "password": FIRST}]}}]}),
                ("/vrf/0/ospf/auth_profile/0", "password"),
            )
        },
        router_v3("/ah/sha1", json!({"ah": {"sha1": {"key": FIRST}}})),
        router_v3("/ah/sha512", json!({"ah": {"sha512": {"key": FIRST}}})),
        router_v3(
            "/esp/authentication/sha1",
            json!({"esp": {"authentication": {"sha1": {"key": FIRST}}}}),
        ),
        router_v3(
            "/esp/authentication/md5",
            json!({"esp": {"authentication": {"md5": {"key": FIRST}}}}),
        ),
        router_v3(
            "/esp/encryption",
            json!({"esp": {"authentication": {"none": {}}, "encryption": {"algorithm": "aes-256-cbc", "key": FIRST}}}),
        ),
        Case {
            flags: Some((
                "--passive-mode true",
                "/protocol_common/passive_mode",
                json!(true),
            )),
            address: Some(("/peer_address/ip", new_address())),
            ..case(
                "network ike-gateways",
                "/config/network/v1/ike-gateways",
                json!({
                    "authentication": {"pre_shared_key": {"key": FIRST}}, "peer_address": {"ip": "192.0.2.1"},
                    "protocol": {"version": "ikev2"}, "protocol_common": {"passive_mode": false},
                }),
                ("/authentication/pre_shared_key", "key"),
            )
        },
        Case {
            address: Some(("/server/0/address", "other.example".into())),
            ..case(
                "objects http-profiles",
                "/config/objects/v1/http-server-profiles",
                json!({"server": [
                    {
                        "name": "a", "address": "logs.example", "protocol": "HTTPS", "port": 443,
                        "http_method": "POST", "username": "ann", "password": FIRST,
                    },
                    {
                        "name": "b", "address": "more.example", "protocol": "HTTPS", "port": 443,
                        "http_method": "POST", "username": "ben", "password": SECOND,
                    },
                ]}),
                ("/server/0", "password"),
            )
        },
        Case {
            address: Some(("/type/url/url", "https://other.example/bad.txt".into())),
            ..case(
                "objects external-dynamic-lists",
                "/config/objects/v1/external-dynamic-lists",
                json!({"type": {"url": {
                    "url": "https://feeds.example/bad.txt", "recurring": {"hourly": {}}, "certificate_profile": "ca",
                    "auth": {"username": "reader", "password": FIRST},
                }}}),
                ("/type/url/auth", "password"),
            )
        },
        Case {
            flags: Some(("--comment Office", "/comment", "Office".into())),
            ..case(
                "network ethernet-interfaces",
                "/config/network/v1/ethernet-interfaces",
                json!({"comment": "", "layer3": {
                    "mtu": 1492, "pppoe": {"enable": true, "username": "office", "password": FIRST},
                }}),
                ("/layer3/pppoe", "password"),
            )
        },
    ]
}

#[track_caller]
fn case_of(command: &str) -> Case {
    let mut cases = cases().into_iter();
    let Some(case) = cases.find(|case| case.command == command) else {
        panic!("there is no case for {command}");
    };
    case
}

#[track_caller]
fn hides(run: &Run) {
    let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
    // An error may say how such a text begins.
    let shown = shown.replace("begins with `-AQ==`", "");
    for secret in [ENCRYPTED, "petrel", CLEAR] {
        assert!(!shown.contains(secret), "{shown}");
    }
}

fn put_at(item: &mut Value, pointer: &str, value: Value) {
    let (holder, key) = pointer.rsplit_once('/').unwrap_or_default();
    if let Some(Value::Object(fields)) = item.pointer_mut(holder) {
        fields.insert(key.into(), value);
    }
}

fn without(item: &Value, holder: &str, key: &str) -> Value {
    let mut item = item.clone();
    if let Some(Value::Object(fields)) = item.pointer_mut(holder) {
        fields.remove(key);
    }
    item
}

/// `item` as an export has it after the marks are taken out.
fn bare(item: &Value) -> Value {
    match item {
        Value::Object(fields) => {
            let fields = fields.iter();
            let is_secret = |value: &Value| {
                value
                    .as_str()
                    .is_some_and(|text| text.starts_with(ENCRYPTED))
            };
            let kept = fields.filter(|(_, value)| !is_secret(value));
            kept.map(|(name, value)| (name.clone(), bare(value)))
                .collect()
        }
        Value::Array(list) => list.iter().map(bare).collect(),
        other => other.clone(),
    }
}

#[test]
fn an_update_of_something_else_sends_the_encrypted_text_back() {
    for case in cases() {
        let mut changed = case.item.clone();
        let (flags, place, value) =
            case.flags
                .clone()
                .unwrap_or(("--name other", "/name", "other".into()));
        put_at(&mut changed, place, value);
        let update = format!("update {} {flags}", id(1));
        let dry = case.run(
            &case.item,
            &format!("{update} --dry-run"),
            &Value::Null,
            None,
        );
        assert_eq!(
            dry.code(),
            Some(0),
            "{}: {}",
            case.command,
            dry.stderr_text()
        );
        let run = case.run(&case.item, &update, &Value::Null, Some(&changed));
        let shown = data(&run);
        assert_eq!(shown.pointer(place), changed.pointer(place));
        assert_eq!(
            shown.pointer(&case.pointer()),
            Some(&json!("[redacted]")),
            "{}",
            case.command
        );
    }
}

/// A file without the secrets is what an export is without its marks.
#[test]
fn a_file_without_the_secret_keeps_the_one_that_the_item_has() {
    for case in cases() {
        let file = bare(&case.item);
        let same = case.run(&case.item, IMPORT, &file, None);
        assert_eq!(data(&same)[0]["result"], "unchanged", "{}", case.command);
        let replaced = case.run(&case.item, &replace(), &file, Some(&case.item));
        assert_eq!(
            replaced.code(),
            Some(0),
            "{}: {}",
            case.command,
            replaced.stderr_text()
        );
        let (mut file, mut changed) = (file, case.item.clone());
        for item in [&mut file, &mut changed] {
            case.touch(item);
        }
        case.takes(&case.item, &file, &changed);
    }
}

#[test]
fn an_export_still_leaves_the_secret_out() {
    for case in cases() {
        let world = done(World::new(1));
        world.expect(case.one(), case.item.clone());
        let run = world.run(&format!("firewalls {} export {}", case.command, id(1)));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(run.stdout_text().contains("[redacted]"));
        hides(&run);
        world.done();
    }
}

#[test]
fn a_new_secret_and_null_are_taken_at_their_word() {
    for case in cases() {
        for word in [json!(CLEAR), Value::Null] {
            let mut file = bare(&case.item);
            put_at(&mut file, &case.pointer(), word.clone());
            if word.is_null() && ["network ike-gateways", ETHERNET].contains(&case.command) {
                case.refuses(&case.item, &file, "is required");
                continue;
            }
            // The SDK takes no `auth` without a password, so null for that is how a list signs in no more.
            if word.is_null() && case.command == "objects external-dynamic-lists" {
                continue;
            }
            let mut changed = case.item.clone();
            put_at(&mut changed, &case.pointer(), word);
            case.takes(&case.item, &file, &changed);
        }
    }
}

const ROUTERS: &str = "network logical-routers";
const ETHERNET: &str = "network ethernet-interfaces";

#[test]
fn only_the_encrypted_form_goes_back() {
    for case in cases() {
        for shown in [
            json!(CLEAR),
            json!("********"),
            json!("-AQ==********"),
            json!("-BQ==petrel"),
            json!(""),
            Value::Null,
        ] {
            let mut there = case.item.clone();
            put_at(&mut there, &case.pointer(), shown.clone());
            // The SDK reads none of these two without a text there.
            let needs_text = [
                ETHERNET,
                "network ike-gateways",
                "objects external-dynamic-lists",
            ];
            if shown.is_null() && needs_text.contains(&case.command) {
                continue;
            }
            let mut file = bare(&case.item);
            case.touch(&mut file);
            let run = case.run(&there, &replace(), &file, None);
            let error = failure(&run, 1);
            assert!(
                error.contains(case.secret.1),
                "{} {shown}: {error}",
                case.command
            );
        }
    }
}

#[test]
fn nobody_can_give_an_encrypted_text() {
    for case in cases() {
        // Also the very text that the item has, and also for a new item.
        for words in [&replace(), IMPORT, "create --file -"] {
            let world = done(World::new(0));
            let words = format!("firewalls {} {words}", case.command);
            let run = world.run_with(&words, &case.item.to_string());
            let error = failure(&run, 1);
            let field = case.field().replace("type.*", "type.url");
            let expected = format!("`{field}` begins with `-AQ==`");
            assert!(error.contains(&expected), "{words}: {error}");
            hides(&run);
            world.done();
        }
    }
    let new = "--name one --folder Texas";
    for words in [
        "identity ldap-profiles update a --bind-password-stdin".to_owned(),
        "network ike-gateways update a --pre-shared-key-stdin".to_owned(),
        format!("network bgp-auth-profiles create {new} --secret-stdin"),
        format!("network ospf-auth-profiles create {new} --password-stdin"),
        format!("network ethernet-interfaces create {new} --pppoe-password-stdin"),
    ] {
        let world = done(World::new(0));
        let run = world.run_with(&format!("firewalls {words}"), FIRST);
        let error = failure(&run, 1);
        assert!(error.contains("begins with `-AQ==`"), "{words}: {error}");
        hides(&run);
        world.done();
    }
}

/// A stored secret could reach somebody else's server there.
#[test]
fn a_new_address_needs_the_secret_again() {
    for case in cases() {
        let Some((place, address)) = &case.address else {
            continue;
        };
        let mut file = bare(&case.item);
        put_at(&mut file, place, address.clone());
        let field = format!("`{}`", case.field());
        case.refuses(&case.item, &file, &field);
        // With another port or protocol, it is another server as well.
        if place.starts_with("/server") {
            let mut other = bare(&case.item);
            put_at(&mut other, "/server/0/port", json!(4433));
            case.refuses(&case.item, &other, &field);
        }
        let mut changed = case.item.clone();
        for item in [&mut file, &mut changed] {
            put_at(item, place, address.clone());
            put_at(item, &case.pointer(), CLEAR.into());
        }
        case.takes(&case.item, &file, &changed);
    }
    let mut plain = bare(&case_of("objects http-profiles").item);
    put_at(&mut plain, "/server/0/protocol", "HTTP".into());
    let http = case_of("objects http-profiles");
    http.refuses(&http.item, &plain, "`server.*.password`");
    let ike = case_of("network ike-gateways");
    let update = format!("update {} --peer-ip 198.51.100.9", id(1));
    let error = failure(&ike.run(&ike.item, &update, &Value::Null, None), 1);
    assert!(error.contains("another address"), "{error}");
    assert!(error.contains("--pre-shared-key-stdin"), "{error}");
}

/// Without TLS or the check of the certificate, somebody else could read the secret on its way.
#[test]
fn another_protection_of_the_connection_needs_the_secret_again() {
    let ldap = case_of("identity ldap-profiles");
    let mut there = ldap.item.clone();
    for (flag, field) in [
        ("--ssl", "ssl"),
        ("--verify-server-certificate", "verify_server_certificate"),
    ] {
        there[field] = true.into();
        let mut without = there.clone();
        without[field] = false.into();
        ldap.refuses(&there, &bare(&without), "`bind_password`");
        let update = format!("update {} {flag} false", id(1));
        let error = failure(&ldap.run(&there, &update, &Value::Null, None), 1);
        assert!(error.contains(&format!("`{field}`")), "{error}");
        assert!(error.contains("--bind-password-stdin"), "{error}");
        // What the command reads is JSON here, with its quotation marks.
        without["bind_password"] = json!(CLEAR).to_string().into();
        let update = format!("{update} --bind-password-stdin");
        let run = ldap.run(&there, &update, &CLEAR.into(), Some(&without));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    }

    for (command, place, other) in [
        (
            "objects http-profiles",
            "/server/0/certificate_profile",
            "other",
        ),
        ("objects http-profiles", "/server/0/tls_version", "1.0"),
        (
            "objects external-dynamic-lists",
            "/type/url/certificate_profile",
            "other",
        ),
    ] {
        let case = case_of(command);
        let mut there = case.item.clone();
        let before = if place.ends_with("tls_version") {
            "1.2"
        } else {
            "ca"
        };
        put_at(&mut there, place, before.into());
        let mut changed = bare(&there);
        put_at(&mut changed, place, other.into());
        let field = format!("`{}`", case.field());
        case.refuses(&there, &changed, &field);
        // A file for `replace` can also forget it.
        let (holder, key) = place.rsplit_once('/').unwrap_or_default();
        let silent = without(&bare(&there), holder, key);
        let error = failure(&case.run(&there, &replace(), &silent, None), 1);
        assert!(error.contains(&field), "{error}");
        put_at(&mut changed, &case.pointer(), CLEAR.into());
        let mut sent = there.clone();
        put_at(&mut sent, place, other.into());
        put_at(&mut sent, &case.pointer(), CLEAR.into());
        case.takes(&there, &changed, &sent);
    }
}

/// The three whose servers each have a secret, and the list of MD5 keys.
fn lists() -> Vec<(Case, &'static str)> {
    // Those of a router have a test of their own.
    let has_two = |case: &Case| case.command != ROUTERS && case.item.to_string().contains(SECOND);
    let cases = cases().into_iter().filter(has_two);
    cases
        .map(|case| {
            let is_md5 = case.item["md5"].is_array();
            (case, if is_md5 { "md5" } else { "server" })
        })
        .collect()
}

#[test]
fn an_entry_of_a_list_goes_by_its_name_and_never_by_its_place() {
    let lists = lists();
    assert_eq!(lists.len(), 4);
    for (case, list) in lists {
        let (first, second) = (&case.item[list][0], &case.item[list][1]);
        let (_, secret) = case.secret;
        let with = |entries: Value| {
            let mut item = case.item.clone();
            item[list] = entries;
            item
        };
        let new = |entry: &Value, name: &str, value: Value| {
            let mut entry = entry.clone();
            entry[name] = value;
            entry
        };
        let name = |number: i32, text: &str| {
            if list == "md5" {
                json!(number)
            } else {
                json!(text)
            }
        };
        // In another order, or with one less, each keeps its own.
        for entries in [json!([second, first]), json!([second]), json!([first])] {
            let changed = with(entries);
            case.takes(&case.item, &bare(&changed), &changed);
        }
        // A new one needs its own secret, wherever it is.
        let other = new(first, "name", name(3, "c"));
        let other = new(&other, secret, CLEAR.into());
        let changed = with(json!([other, second, first]));
        case.takes(&case.item, &bare(&changed), &changed);
        let mut file = bare(&changed);
        file = without(&file, &format!("/{list}/0"), secret);
        case.refuses(&case.item, &file, secret);
        // One that is renamed is a new one, also if everything else is the same.
        let renamed = with(json!([new(first, "name", name(3, "c")), second]));
        case.refuses(&case.item, &bare(&renamed), secret);
        // A new one for the first leaves that of the second.
        let changed = with(json!([new(first, secret, CLEAR.into()), second]));
        case.takes(&case.item, &bare(&changed), &changed);
        // Two of the same name could each be the one, in the file and in the item.
        let twice = with(json!([first, new(second, "name", first["name"].clone())]));
        case.refuses(&case.item, &bare(&twice), secret);
        let mut file = bare(&twice);
        case.touch(&mut file);
        case.refuses(&twice, &file, secret);
        // As long as nobody touches the list, each stays where it is.
        let mut renamed = twice.clone();
        renamed["name"] = "other".into();
        let update = format!("update {} --name other", id(1));
        let run = case.run(&twice, &update, &Value::Null, Some(&renamed));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        // One without a name is none that scm knows.
        let nameless = with(json!([first, without(second, "", "name")]));
        case.refuses(&case.item, &bare(&nameless), secret);
        // Two that swap their names swap their addresses.
        if list == "server" {
            let swapped = with(json!([
                new(first, "name", second["name"].clone()),
                new(second, "name", first["name"].clone())
            ]));
            case.refuses(&case.item, &bare(&swapped), secret);
        }
    }
}

/// The bind password goes to every server of the profile.
#[test]
fn a_new_ldap_server_needs_the_bind_password_and_one_less_does_not() {
    let case = case_of("identity ldap-profiles");
    let servers = &case.item["server"];
    let mut changed = case.item.clone();
    changed["server"] = json!([servers[1], servers[0]]);
    case.takes(&case.item, &bare(&changed), &changed);
    changed["server"] = json!([servers[1]]);
    case.takes(&case.item, &bare(&changed), &changed);
    changed["server"] = json!([servers[0], servers[1], {"name": "c", "address": "192.0.2.3"}]);
    case.refuses(&case.item, &bare(&changed), "`bind_password`");
}

/// Port 389 is known, but not at the address of the first server.
#[test]
fn an_address_and_a_port_of_two_ldap_servers_are_no_known_server() {
    let case = case_of("identity ldap-profiles");
    let mut there = case.item.clone();
    there["server"][1]["port"] = 389.into();
    let mut changed = there.clone();
    changed["server"][0]["port"] = 389.into();
    case.refuses(&there, &bare(&changed), "`bind_password`");
    // Another name for the same server sends the password nowhere else.
    let mut changed = there.clone();
    changed["server"][0]["name"] = "c".into();
    case.takes(&there, &bare(&changed), &changed);
}

#[test]
fn another_kind_leaves_nothing_of_the_old_secret() {
    let all = cases();
    let mut ospf = all.iter().filter(|case| case.command.contains("ospf"));
    let (Some(password), Some(md5)) = (ospf.next(), ospf.next()) else {
        panic!("there are two kinds of OSPF profile");
    };
    let mut keys = md5.item.clone();
    for (index, clear) in [CLEAR, "petrel-harbour-clear-4"].into_iter().enumerate() {
        keys["md5"][index]["key"] = clear.into();
    }
    password.takes(&password.item, &keys, &keys);
    password.refuses(&password.item, &bare(&md5.item), "`md5.*.key`");
    let mut clear = password.item.clone();
    clear["password"] = CLEAR.into();
    md5.takes(&md5.item, &clear, &clear);

    let ike = case_of("network ike-gateways");
    let mut signed = ike.item.clone();
    signed["authentication"] = json!({"certificate": {"certificate_profile": "ca"}});
    ike.takes(&ike.item, &signed, &signed);
    ike.refuses(
        &signed,
        &bare(&ike.item),
        "`authentication.pre_shared_key.key` is required",
    );

    // The same address does not make another kind of list the same one.
    let list = case_of("objects external-dynamic-lists");
    let mut other = list.item.clone();
    other["type"] = json!({"domain": list.item["type"]["url"]});
    list.refuses(&list.item, &bare(&other), "`type.*.auth.password`");

    let interface = case_of(ETHERNET);
    let mut fixed = interface.item.clone();
    fixed["layer3"] = json!({"mtu": 1492, "ip": [{"name": "192.0.2.7/24"}]});
    interface.takes(&interface.item, &fixed, &fixed);
    interface.refuses(
        &fixed,
        &bare(&interface.item),
        "`layer3.pppoe.password` is required",
    );
}

/// The help says so, because everywhere else a secret stays if nothing is said of it.
#[test]
fn a_replacement_without_pppoe_takes_the_password_out_and_says_so() {
    let interface = case_of(ETHERNET);
    let changed = without(&interface.item, "/layer3", "pppoe");
    let run = interface.run(&interface.item, &replace(), &changed, Some(&changed));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let said = run.stderr_text();
    assert!(said.contains("this takes out `layer3.pppoe`"), "{said}");
    // An import only changes what is in the file.
    let same = interface.run(&interface.item, IMPORT, &changed, None);
    assert_eq!(data(&same)[0]["result"], "unchanged");
}

/// Leaving out what holds the password is no word on it, and null for that is one.
#[test]
fn a_list_signs_in_no_more_only_if_the_file_says_so() {
    let list = case_of("objects external-dynamic-lists");
    let silent = without(&list.item, "/type/url", "auth");
    let run = list.run(&list.item, &replace(), &silent, None);
    let error = failure(&run, 1);
    assert!(
        error.contains("would lose `type.*.auth.password`"),
        "{error}"
    );
    // An import only changes what is in the file.
    let same = list.run(&list.item, IMPORT, &silent, None);
    assert_eq!(data(&same)[0]["result"], "unchanged");
    let mut none = silent.clone();
    none["type"]["url"]["auth"] = Value::Null;
    // Also together with another address, because then no password goes there.
    none["type"]["url"]["url"] = "https://other.example/bad.txt".into();
    list.takes(&list.item, &none, &none);
}

/// Another secret in the same item is still asked for, also if it has the same form.
#[test]
fn every_other_secret_is_needed_again() {
    let ldap = case_of("identity ldap-profiles");
    let mut there = ldap.item.clone();
    there["bind_key"] = SECOND.into();
    let mut file = bare(&ldap.item);
    file["timelimit"] = 20.into();
    ldap.refuses(&there, &file, "`bind_key`");

    let ike = case_of("network ike-gateways");
    let mut there = ike.item.clone();
    there["protocol"]["ikev2"] = json!({"pq_ppk": {"keys": [{"name": "one", "key": SECOND}]}});
    let mut file = bare(&there);
    file["protocol_common"]["passive_mode"] = true.into();
    ike.refuses(&there, &file, "`protocol.ikev2.pq_ppk.keys.*.key`");

    let http = case_of("objects http-profiles");
    let mut there = http.item.clone();
    there["format"] =
        json!({"traffic": {"payload": SECOND, "headers": [{"name": "X-Key", "value": SECOND}]}});
    let mut file = bare(&there);
    file["tag_registration"] = false.into();
    let run = http.run(&there, &replace(), &file, None);
    let error = failure(&run, 1);
    assert!(error.contains("`format.traffic."), "{error}");
}

/// Every list on the way goes by the names in it, not only the outermost one.
#[test]
fn a_key_of_a_router_stays_with_its_name_if_the_lists_have_another_order() {
    let case = case_of(ROUTERS);
    let key = |name: u32, key: &str| json!({"name": name, "key": key});
    let profile = |name: &str, keys: &[Value]| json!({"name": name, "md5": keys});
    let router = |profiles: &[Value]| {
        json!({"id": id(1), "name": "one", "folder": "Texas", "vrf": [
            {"name": "default", "ospf": {"auth_profile": profiles}},
        ]})
    };
    let other = format!("{SECOND}other");
    let there = router(&[
        profile("a", &[key(1, FIRST), key(2, SECOND)]),
        profile("b", &[key(1, &other)]),
    ]);
    let turned = router(&[
        profile("b", &[key(1, &other)]),
        profile("a", &[key(2, SECOND), key(1, FIRST)]),
    ]);
    case.takes(&there, &bare(&turned), &turned);

    // A key or a profile with another name has none to go back.
    for unknown in [
        router(&[profile("a", &[key(3, FIRST)])]),
        router(&[profile("c", &[key(1, FIRST)])]),
    ] {
        case.refuses(&there, &bare(&unknown), &case.field());
    }
}

/// A router with these OSPFv3 profiles in its one VRF.
fn router_with(profiles: &[Value]) -> Value {
    json!({"id": id(1), "name": "one", "folder": "Texas", "vrf": [
        {"name": "default", "ospfv3": {"auth_profile": profiles}},
    ]})
}

/// The SPI and the algorithm say what a key is for. Another profile that had them before does not count.
#[test]
fn a_key_of_ospfv3_goes_back_only_for_the_same_spi_and_algorithm() {
    let case = case_of(ROUTERS);
    let esp = |name: &str, spi: &str, algorithm: &str, first: &str, second: &str| {
        json!({"name": name, "spi": spi, "esp": {
            "authentication": {"sha1": {"key": first}}, "encryption": {"algorithm": algorithm, "key": second},
        }})
    };
    let ah = |name: &str, spi: &str, hash: &str, key: &str| json!({"name": name, "spi": spi, "ah": {hash: {"key": key}}});
    let (third, fourth) = (format!("{FIRST}third"), format!("{FIRST}fourth"));
    let one = esp("a", "00000100", "aes-128-cbc", FIRST, SECOND);
    let two = esp("b", "00000200", "aes-256-cbc", &third, &fourth);
    let there = router_with(&[one.clone(), two.clone()]);
    // By the name of the profile, in any order, and without the other one.
    for profiles in [&[two.clone(), one.clone()][..], std::slice::from_ref(&two)] {
        let changed = router_with(profiles);
        case.takes(&there, &bare(&changed), &changed);
    }
    let authentication = "`vrf.*.ospfv3.auth_profile.*.esp.authentication.sha1.key`";
    let encryption = "`vrf.*.ospfv3.auth_profile.*.esp.encryption.key`";
    // The two swap their SPIs.
    let swapped = router_with(&[
        esp("a", "00000200", "aes-128-cbc", FIRST, SECOND),
        esp("b", "00000100", "aes-256-cbc", &third, &fourth),
    ]);
    case.refuses(&there, &bare(&swapped), authentication);
    // The two swap their algorithms, and then only the keys of the encryption are needed.
    let swapped = |first: &str, second: &str| {
        router_with(&[
            esp("a", "00000100", "aes-256-cbc", FIRST, first),
            esp("b", "00000200", "aes-128-cbc", &third, second),
        ])
    };
    case.refuses(&there, &bare(&swapped(SECOND, &fourth)), encryption);
    let clear = swapped(CLEAR, "petrel-harbour-clear-5");
    case.takes(&there, &bare(&clear), &clear);
    // A file without them says nothing of what the key is for.
    for (holder, field) in [
        ("/vrf/0/ospfv3/auth_profile/0", "spi"),
        ("/vrf/0/ospfv3/auth_profile/0/esp/encryption", "algorithm"),
    ] {
        let file = without(&bare(&there), holder, field);
        case.refuses(&there, &file, "another address, connection or protection");
    }

    // Another hash, or the other header, has a key of its own.
    let there = router_with(&[ah("a", "00000100", "sha1", FIRST)]);
    for (other, field) in [
        (ah("a", "00000100", "sha256", FIRST), "ah.sha256.key`"),
        (
            json!({"name": "a", "spi": "00000100", "esp": {"authentication": {"sha1": {"key": FIRST}}}}),
            "esp.authentication.sha1.key`",
        ),
    ] {
        case.refuses(&there, &bare(&router_with(&[other])), field);
    }
}

/// The old password does not go along with the keys that take its place.
#[test]
fn md5_keys_of_a_router_take_the_place_of_its_password() {
    let case = case_of(ROUTERS);
    let router = |profile: Value| {
        json!({"id": id(1), "name": "one", "folder": "Texas", "vrf": [
            {"name": "default", "ospf": {"auth_profile": [profile]}},
        ]})
    };
    let password = |password: &str| router(json!({"name": "a", "password": password}));
    let md5 = |key: &str| router(json!({"name": "a", "md5": [{"name": 1, "key": key}]}));
    case.takes(&password(FIRST), &md5(CLEAR), &md5(CLEAR));
    case.takes(&md5(FIRST), &password(CLEAR), &password(CLEAR));
    case.refuses(&password(FIRST), &bare(&md5(FIRST)), "md5.*.key`");
    case.refuses(&md5(FIRST), &bare(&password(FIRST)), "password`");
    // A renamed profile is a new one.
    let mut renamed = password(FIRST);
    put_at(&mut renamed, "/vrf/0/ospf/auth_profile/0/name", "b".into());
    case.refuses(&password(FIRST), &bare(&renamed), "password`");
}
