//! `network qos-rules`, `nat-rules` and `pbf-rules`. The answers here are made up, with the fields of the vendor's
//! specification. What every kind of rule does with `--rulebase` is tested in `security_rules.rs`.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, page, sent, texas};

const QOS: &str = "/config/network/v1/qos-policy-rules";
const NAT: &str = "/config/network/v1/nat-rules";
const PBF: &str = "/config/network/v1/pbf-rules";

const QOS_ORDER: &str = "the order decides which class the traffic gets, and `move` changes it\n";
const NAT_ORDER: &str =
    "the order decides which rule translates the traffic, and only the web interface changes it\n";
const PBF_ORDER: &str =
    "the order decides which rule forwards the traffic, and only the web interface changes it\n";
const NOT_IN_POST: &str =
    "a QoS rule cannot be created in the rulebase post yet, because the SDK cannot tell";

/// Each kind has at each level a field that `scm` does not know, if the service can have one there.
fn qos() -> Value {
    json!({
        "id": id(1), "name": "voice", "folder": "Texas", "action": {"class": "1", "not_known_to_scm": 1},
        "description": "Calls", "disabled": false, "schedule": "work",
        "dscp_tos": {"codepoints": [
            {"name": "a", "type": {"ef": {}}},
            {"name": "b", "type": {"custom": {"codepoint": {"binary_value": "101110", "codepoint_name": "x"}}}},
        ]},
        "enabled_devices": [{"name": "PA-1"}], "not_known_to_scm": {"deep": [1]},
    })
}

fn nat() -> Value {
    json!({
        "id": id(1), "name": "out", "folder": "Texas", "description": "To the internet", "tag": ["shop"],
        "disabled": false, "enabled_devices": [{"name": "PA-1"}], "nat_type": "ipv4", "from": ["trust"],
        "source": ["any"], "to": ["untrust"], "to_interface": "any", "destination": ["any"], "service": "any",
        "active_active_device_binding": "0",
        "source_translation": {"dynamic_ip_and_port": {"translated_address": ["192.0.2.1"]}},
        "destination_translation": {
            "translated_address": "web-01", "translated_port": 8443, "dns_rewrite": {"direction": "reverse"},
            "not_known_to_scm": 1,
        },
        "not_known_to_scm": {"deep": [1]},
    })
}

fn pbf() -> Value {
    json!({
        "id": id(1), "name": "backup", "folder": "Texas", "description": "The second line", "tag": ["shop"],
        "schedule": "work", "from": {"zone": ["trust"]}, "source": ["any"],
        "source_user": ["cn=staff,dc=shop,dc=example"], "destination": ["any"], "service": ["any"],
        "application": ["any"], "disabled": false, "enabled_devices": [{"name": "PA-1"}],
        "action": {"forward": {
            "egress_interface": "$wan2", "nexthop": {"ip_address": "192.0.2.1"},
            "monitor": {"profile": "fast", "disable_if_unreachable": true, "ip_address": "192.0.2.9"},
            "not_known_to_scm": 1,
        }},
        "enforce_symmetric_return": {"enabled": true, "nexthop_address_list": [{"name": "192.0.2.2"}]},
        "not_known_to_scm": {"deep": [1]},
    })
}

/// What the kinds do not share: which requests say the rulebase, and what `scm` says of the order.
struct Kind {
    name: &'static str,
    path: &'static str,
    rulebase: Option<&'static str>,
    writes_rulebase: bool,
    order: &'static str,
}

impl Kind {
    const fn qos(rulebase: &'static str) -> Self {
        Self {
            name: "qos-rules",
            path: QOS,
            rulebase: Some(rulebase),
            writes_rulebase: false,
            order: QOS_ORDER,
        }
    }

    const fn nat(rulebase: &'static str) -> Self {
        Self {
            name: "nat-rules",
            path: NAT,
            rulebase: Some(rulebase),
            writes_rulebase: true,
            order: NAT_ORDER,
        }
    }

    const fn pbf() -> Self {
        Self {
            name: "pbf-rules",
            path: PBF,
            rulebase: None,
            writes_rulebase: false,
            order: PBF_ORDER,
        }
    }

    fn list(&self, limit: &str) -> Expect {
        let list = texas(self.path, limit, "0");
        match self.rulebase {
            Some(rulebase) => list.query("position", rulebase),
            None => list,
        }
    }

    fn all(&self) -> Expect {
        self.list("200")
    }

    fn one(&self) -> Expect {
        Expect::get(format!("{}/{}", self.path, id(1)))
    }

    /// `position` only if the call has it: the fixture refuses a query that was not expected.
    fn write(&self, expect: Expect) -> Expect {
        match self.rulebase.filter(|_| self.writes_rulebase) {
            Some(rulebase) => expect.query("position", rulebase),
            None => expect,
        }
    }

    fn post(&self, item: &Value) -> Expect {
        self.write(Expect::post(self.path)).json(sent(item))
    }

    fn put(&self, item: &Value) -> Expect {
        let path = format!("{}/{}", self.path, id(1));
        self.write(Expect::put(path)).json(sent(item))
    }

    fn delete(&self) -> Expect {
        Expect::delete(format!("{}/{}", self.path, id(1)))
    }

    /// The words of a command, with JSON as its output.
    fn words(&self, domain: &str, rest: &str) -> String {
        let rulebase = self.rulebase.map(|name| format!(" --rulebase {name}"));
        let rulebase = rulebase.unwrap_or_default();
        format!(
            "{domain} network {} {rest}{rulebase} --output json",
            self.name
        )
    }

    fn exported(&self, item: &Value) -> Value {
        let mut item = item.clone();
        if let Some(rulebase) = self.rulebase {
            item["rulebase"] = rulebase.into();
        }
        item
    }

    /// Answers an import that changes `there` into `after`, and its dry run before it. Returns what both say of it.
    #[track_caller]
    fn import(&self, there: &Value, file: &Value, after: &Value) -> [Value; 2] {
        let world = done(World::new(2));
        let details = [" --dry-run", ""].map(|flag| {
            world.expect(self.all(), all(std::slice::from_ref(there)));
            world.expect(self.one(), there.clone());
            if flag.is_empty() {
                world.expect(self.put(after), after.clone());
            }
            let words = self.words("firewalls", &format!("import --file -{flag}"));
            let run = world.run_with(&words, &file.to_string());
            let report = data(&run);
            let result = if flag.is_empty() {
                "updated"
            } else {
                "would update"
            };
            assert_eq!(report[0]["result"], result, "{report}");
            report[0]["detail"].clone()
        });
        world.done();
        details
    }

    /// The error for a file that is refused before anything is changed, for a new rule and for one that is there. If it
    /// `is_seen_at_once`, `scm` asks the service for nothing.
    #[track_caller]
    fn refused(&self, there: &Value, file: &Value, is_seen_at_once: bool) -> [String; 2] {
        let world = done(World::new(usize::from(!is_seen_at_once)));
        let words = self.words("firewalls", "create --file - --dry-run");
        let new = failure(&world.run_with(&words, &file.to_string()), 1);
        if !is_seen_at_once {
            world.expect(self.all(), all(std::slice::from_ref(there)));
        }
        let words = self.words("firewalls", "import --file -");
        let run = world.run_with(&words, &file.to_string());
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let known = format!("{}{}", run.stdout_text(), run.stderr_text());
        world.done();
        [new, known]
    }
}

fn all(items: &[Value]) -> Value {
    page(0, items, items.len())
}

#[track_caller]
fn without(mut item: Value, names: &[&str]) -> Value {
    for name in names {
        item.as_object_mut().map(|fields| fields.remove(*name));
    }
    item
}

/// Every everyday command but `create`, and an export that is imported again.
#[track_caller]
fn keeps_every_field(domain: &str, kind: &Kind, there: &Value) {
    let world = done(World::new(8));
    let run = |rest: &str, stdin: &str| world.run_with(&kind.words(domain, rest), stdin);
    let about = format!("{domain} {} {:?}", kind.name, kind.rulebase);
    let name = there["name"].as_str().unwrap_or_default();
    let list = std::slice::from_ref(there);
    // With an ID, the list tells whether the rule is in the rulebase.
    let look = || {
        world.expect(kind.one(), there.clone());
        if kind.rulebase.is_some() {
            world.expect(kind.all(), all(list));
        }
    };

    world.expect(kind.list("100"), all(list));
    assert_eq!(
        data(&run("list --folder Texas", "")),
        json!([there]),
        "{about}"
    );
    look();
    assert_eq!(data(&run(&format!("get {}", id(1)), "")), *there, "{about}");

    let mut changed = there.clone();
    changed["description"] = "All".into();
    world.expect(kind.all().query("name", name), all(list));
    world.expect(kind.one(), there.clone());
    world.expect(kind.put(&changed), changed.clone());
    let update = format!("update {name} --description All --folder Texas");
    assert_eq!(data(&run(&update, "")), changed, "{about}");

    // What the file leaves out is not sent.
    let short = json!({"id": id(1), "name": name, "folder": "Texas"});
    look();
    world.expect(kind.put(&short), short.clone());
    let replaced = run(&format!("replace {} --file -", id(1)), &short.to_string());
    assert_eq!(data(&replaced), short, "{about}");

    world.expect(kind.all(), all(list));
    let file = data(&run("export --folder Texas", ""));
    assert_eq!(file, json!([kind.exported(there)]), "{about}");
    world.expect(kind.all(), all(list));
    let same = run("import --file -", &file.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged", "{about}");
    assert!(same.stderr_text().contains(kind.order), "{about}");

    look();
    world.expect_empty(kind.delete());
    let deleted = run(&format!("delete {} --force", id(1)), "");
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    assert!(deleted.stderr_text().ends_with(NOT_LIVE), "{about}");
    world.done();
}

#[track_caller]
fn creates(domain: &str, kind: &Kind, item: &Value) {
    let world = done(World::new(1));
    world.expect(kind.post(item), item.clone());
    let words = kind.words(domain, "create --file -");
    let created = world.run_with(&words, &kind.exported(item).to_string());
    assert_eq!(data(&created), *item);
    let says = created.stderr_text();
    assert!(
        says.ends_with(&format!("{}{NOT_LIVE}", kind.order)),
        "{says}"
    );
    world.done();
}

#[test]
fn every_kind_has_the_everyday_commands_and_keeps_every_field() {
    for domain in DOMAINS {
        creates(domain, &Kind::qos("pre"), &qos());
        for rulebase in ["pre", "post"] {
            keeps_every_field(domain, &Kind::qos(rulebase), &qos());
        }
    }
    for rulebase in ["pre", "post"] {
        creates("firewalls", &Kind::nat(rulebase), &nat_as_sent());
        keeps_every_field("firewalls", &Kind::nat(rulebase), &nat());
    }
    let mut new = pbf();
    without_unknown(&mut new["action"]["forward"]);
    creates("firewalls", &Kind::pbf(), &new);
    keeps_every_field("firewalls", &Kind::pbf(), &pbf());
}

fn without_unknown(item: &mut Value) {
    *item = without(item.take(), &["not_known_to_scm"]);
}

/// Without what a new translation cannot have.
fn nat_as_sent() -> Value {
    let mut rule = nat();
    without_unknown(&mut rule["destination_translation"]);
    rule
}

#[test]
fn the_flags_set_every_field_that_is_no_object() {
    let base = ["--folder", "Texas", "--output", "json"];
    let cases: [(Kind, Value, &[&str]); 3] = [
        (
            Kind::qos("pre"),
            {
                let mut rule = without(qos(), &["dscp_tos", "enabled_devices", "not_known_to_scm"]);
                without_unknown(&mut rule["action"]);
                rule
            },
            &[
                "--name",
                "voice",
                "--class",
                "1",
                "--description",
                "Calls",
                "--disabled",
                "false",
                "--schedule",
                "work",
                "--rulebase",
                "pre",
            ],
        ),
        (
            Kind::nat("post"),
            without(
                nat(),
                &[
                    "source_translation",
                    "destination_translation",
                    "enabled_devices",
                    "not_known_to_scm",
                ],
            ),
            &[
                "--name",
                "out",
                "--description",
                "To the internet",
                "--tag",
                "shop",
                "--disabled",
                "false",
                "--nat-type",
                "ipv4",
                "--from",
                "trust",
                "--source",
                "any",
                "--to",
                "untrust",
                "--to-interface",
                "any",
                "--destination",
                "any",
                "--service",
                "any",
                "--active-active-device-binding",
                "0",
                "--rulebase",
                "post",
            ],
        ),
        (
            Kind::pbf(),
            without(
                pbf(),
                &[
                    "from",
                    "action",
                    "enforce_symmetric_return",
                    "enabled_devices",
                    "not_known_to_scm",
                ],
            ),
            &[
                "--name",
                "backup",
                "--description",
                "The second line",
                "--tag",
                "shop",
                "--schedule",
                "work",
                "--source",
                "any",
                "--source-user",
                "cn=staff,dc=shop,dc=example",
                "--destination",
                "any",
                "--service",
                "any",
                "--application",
                "any",
                "--disabled",
                "false",
            ],
        ),
    ];
    for (kind, made, flags) in cases {
        let world = done(World::new(1));
        world.expect(kind.post(&made), made.clone());
        let words = [&["firewalls", "network", kind.name, "create"], flags, &base].concat();
        assert_eq!(data(&world.run_words(&words)), made, "{}", kind.name);
        world.done();
    }

    let world = done(World::new(0));
    for words in [
        "nat-rules update out --rulebase pre --source a,b",
        "nat-rules update out --rulebase pre --from a,b",
        "pbf-rules update backup --service a,b",
    ] {
        let error = failure(
            &world.run(&format!("firewalls network {words} --folder Texas")),
            2,
        );
        assert!(error.contains("without a comma"), "{words}: {error}");
    }
    world.done();
}

/// The SDK would make it in `pre` without a word.
#[test]
fn no_qos_rule_is_created_in_post() {
    let world = done(World::new(2));
    let kind = Kind::qos("post");
    let file = kind.exported(&qos()).to_string();
    for domain in DOMAINS {
        for words in [
            "create --name voice --class 1 --folder Texas",
            "create --name voice --class 1 --folder Texas --dry-run",
            "create --file -",
        ] {
            let error = failure(&world.run_with(&kind.words(domain, words), &file), 2);
            assert!(error.contains(NOT_IN_POST), "{words}: {error}");
        }
    }

    // One that is there would change, but nothing is sent if another one is new.
    let mut changed = qos();
    changed["description"] = "All".into();
    let mut new = qos();
    new["name"] = "video".into();
    new["id"] = id(2).into();
    let file = json!([changed, new]).to_string();
    for flag in ["", " --dry-run"] {
        world.expect(kind.all(), all(&[qos()]));
        let words = kind.words("sase", &format!("import --file -{flag}"));
        let error = failure(&world.run_with(&words, &file), 1);
        assert!(error.contains("item 2: it is new, and"), "{error}");
        assert!(error.contains(NOT_IN_POST), "{error}");
        assert!(error.contains("nothing was imported"), "{error}");
    }
    world.done();
}

#[test]
fn a_qos_rule_moves_in_its_rulebase() {
    for (domain, rulebase) in DOMAINS.into_iter().zip(["pre", "post"]) {
        let world = done(World::new(2));
        let kind = Kind::qos(rulebase);
        let mut other = qos();
        other["name"] = "video".into();
        other["id"] = id(2).into();
        let moved = |body: Value| Expect::post(format!("{QOS}/{}:move", id(1))).json(body);

        world.expect(kind.all().query("name", "voice"), all(&[qos()]));
        world.expect(
            moved(json!({"destination": "top", "rulebase": rulebase})),
            json!({}),
        );
        let run = world.run(&kind.words(domain, "move voice --top --folder Texas"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

        world.expect(kind.all().query("name", "voice"), all(&[qos()]));
        world.expect(kind.all().query("name", "video"), all(&[other]));
        let body =
            json!({"destination": "before", "destination_rule": id(2), "rulebase": rulebase});
        world.expect(moved(body), json!({}));
        let run = world.run(&kind.words(domain, "move voice --before video --folder Texas"));
        let says = run.stderr_text();
        assert!(
            says.contains("`move` is done for the QoS rule voice"),
            "{says}"
        );
        world.done();
    }
}

/// Neither the SDK nor the vendor's documents have a call for it.
#[test]
fn nat_and_pbf_rules_have_no_move() {
    let world = done(World::new(0));
    for name in ["nat-rules", "pbf-rules"] {
        failure(
            &world.run(&format!("firewalls network {name} move out --top")),
            2,
        );
        let help = world.run(&format!("firewalls network {name} create --help"));
        let help = help.stdout_text().replace('\n', " ");
        assert!(help.contains("only the web interface changes it"), "{help}");
    }
    let error = failure(
        &world.run("firewalls network pbf-rules list --folder Texas --rulebase pre"),
        2,
    );
    assert!(error.contains("unexpected argument"), "{error}");
    world.done();
}

#[test]
fn a_code_point_has_one_known_type() {
    for (kinds, says) in [
        (
            json!({"ef": {}, "af": {"codepoint": "af11"}}),
            "at most one of",
        ),
        (
            json!({"eff": {}}),
            "`dscp_tos.codepoints.*.type.eff` is not known",
        ),
    ] {
        let mut file = qos();
        file["dscp_tos"] = json!({"codepoints": [{"name": "a", "type": kinds}]});
        for error in Kind::qos("pre").refused(&qos(), &file, false) {
            assert!(error.contains(says), "{error}");
        }
    }
}

/// The SDK would send anything there.
#[test]
fn a_wrong_shape_for_the_code_points_is_refused() {
    let known = json!({"name": "a", "type": {"ef": {}}});
    for (value, says) in [
        (
            json!({"codepoint": [known]}),
            "`dscp_tos.codepoint` is not known",
        ),
        (
            json!({"codepoints": known}),
            "`dscp_tos.codepoints` must be a list",
        ),
        (
            json!({"codepoints": ["ef"]}),
            "`dscp_tos.codepoints.*` must be an object",
        ),
        (
            json!({"codepoints": [{"name": "a", "type": "ef"}]}),
            "`dscp_tos.codepoints.*.type` must be an object",
        ),
    ] {
        let file = with(qos(), "dscp_tos", value);
        for error in Kind::qos("pre").refused(&qos(), &file, false) {
            assert!(error.contains(says), "{says}: {error}");
        }
    }
}

fn with(mut item: Value, at: &str, value: Value) -> Value {
    item[at] = value;
    item
}

/// Every kind of translation, each of which has to come back as it is.
fn translations() -> [(&'static str, Value); 7] {
    let port = |value: Value| json!({"dynamic_ip_and_port": value});
    let interface =
        |name: &str| port(json!({"interface_address": {"interface": "$wan", name: "192.0.2.1"}}));
    [
        (
            "source_translation",
            port(json!({"translated_address": ["a"]})),
        ),
        ("source_translation", interface("ip")),
        ("source_translation", interface("floating_ip")),
        (
            "source_translation",
            json!({"dynamic_ip": {"translated_address": ["b"]}}),
        ),
        (
            "source_translation",
            json!({"static_ip": {"translated_address": "c", "bi_directional": "yes"}}),
        ),
        (
            "destination_translation",
            json!({"translated_address": "d", "translated_port": 80}),
        ),
        (
            "dynamic_destination_translation",
            json!({"translated_address": "e", "translated_port": 80, "distribution": "ip-hash"}),
        ),
    ]
}

#[test]
fn an_unchanged_export_of_each_form_is_unchanged() {
    let nat = without(nat(), &["source_translation", "destination_translation"]);
    let mut rules: Vec<(Kind, Value)> = translations()
        .into_iter()
        .map(|(at, value)| (Kind::nat("pre"), with(nat.clone(), at, value)))
        .collect();
    // What the SDK and the vendor's documents call by different names stays as it came.
    for odd in [
        json!({"dynamic_ip": {"translated_address": ["b"], "fallback": {"translated_address": ["f"]}}}),
        json!({"dynamic_ip": {"translated_address": ["b"], "fallback_type": "x", "fallback_address": ["f"]}}),
        json!({"dynamic_ip_and_port": {"translated_address": ["b"], "type": "translated_address"}}),
    ] {
        rules.push((
            Kind::nat("pre"),
            with(nat.clone(), "source_translation", odd),
        ));
    }
    for (at, value) in [
        ("from", json!({"interface": ["$lan"]})),
        ("action", json!({"discard": {}})),
        ("action", json!({"no_pbf": {}})),
        (
            "action",
            json!({"forward": {"nexthop": {"fqdn": "gw.example.com"}}}),
        ),
        ("destination_application", json!({"x": 1})),
    ] {
        rules.push((Kind::pbf(), with(pbf(), at, value)));
    }
    for (kind, there) in rules {
        let world = done(World::new(3));
        let list = std::slice::from_ref(&there);
        world.expect(kind.all(), all(list));
        let file = data(&world.run(&kind.words("firewalls", "export --folder Texas")));
        assert_eq!(file, json!([kind.exported(&there)]));
        world.expect(kind.all(), all(list));
        let same = world.run_with(
            &kind.words("firewalls", "import --file -"),
            &file.to_string(),
        );
        assert_eq!(data(&same)[0]["result"], "unchanged", "{file}");

        // Another field changes, and this one goes back as it came.
        let after = with(there.clone(), "description", "All".into());
        world.expect(
            kind.all()
                .query("name", there["name"].as_str().unwrap_or_default()),
            all(list),
        );
        world.expect(kind.one(), there.clone());
        world.expect(kind.put(&after), after.clone());
        let name = there["name"].as_str().unwrap_or_default();
        let update = format!("update {name} --description All --folder Texas");
        assert_eq!(data(&world.run(&kind.words("firewalls", &update))), after);
        world.done();
    }
}

/// A file that has only the new kind, and the kinds before and after with what the report says.
#[test]
fn another_kind_takes_the_place_of_the_one_that_is_there() {
    let bare = without(nat(), &["source_translation", "destination_translation"]);
    let [port, ip, floating, dynamic, fixed, destination, spread] =
        translations().map(|(at, value)| with(bare.clone(), at, value));
    let port_at = "source_translation.dynamic_ip_and_port";
    let mut cases = Vec::new();
    for (before, after, new, old) in [
        (&port, &dynamic, "source_translation.dynamic_ip", port_at),
        (&port, &fixed, "source_translation.static_ip", port_at),
        (&fixed, &port, port_at, "source_translation.static_ip"),
        (
            &dynamic,
            &fixed,
            "source_translation.static_ip",
            "source_translation.dynamic_ip",
        ),
        (
            &port,
            &ip,
            "source_translation.dynamic_ip_and_port.interface_address",
            "source_translation.dynamic_ip_and_port.translated_address",
        ),
        (
            &ip,
            &floating,
            "source_translation.dynamic_ip_and_port.interface_address.floating_ip",
            "source_translation.dynamic_ip_and_port.interface_address.ip",
        ),
        (
            &destination,
            &spread,
            "dynamic_destination_translation",
            "destination_translation",
        ),
        (
            &spread,
            &destination,
            "destination_translation",
            "dynamic_destination_translation",
        ),
    ] {
        cases.push((Kind::nat("post"), before.clone(), after.clone(), new, old));
    }
    let next = |value: Value| with(pbf(), "action", json!({"forward": {"nexthop": value}}));
    let forward = next(json!({"ip_address": "192.0.2.1"}));
    for (before, after, new, old) in [
        (
            pbf(),
            with(pbf(), "from", json!({"interface": ["$lan"]})),
            "from.interface",
            "from.zone",
        ),
        (
            forward.clone(),
            with(pbf(), "action", json!({"discard": {}})),
            "action.discard",
            "action.forward",
        ),
        (
            with(pbf(), "action", json!({"no_pbf": {}})),
            forward.clone(),
            "action.forward",
            "action.no_pbf",
        ),
        (
            forward,
            next(json!({"fqdn": "gw.example.com"})),
            "action.forward.nexthop.fqdn",
            "action.forward.nexthop.ip_address",
        ),
    ] {
        cases.push((Kind::pbf(), before, after, new, old));
    }
    for (kind, before, after, new, old) in cases {
        let file = kind.exported(&after);
        for detail in kind.import(&before, &file, &after) {
            assert_eq!(detail, format!("`{new}` takes the place of `{old}`"));
        }
    }
}

/// `scm` could not put it back.
#[test]
fn a_change_that_removes_what_scm_cannot_set_says_so() {
    let dynamic = |mut translation: Value| {
        translation["translated_address"] = json!(["b"]);
        let source = json!({"dynamic_ip": translation});
        with(nat_as_sent(), "source_translation", source)
    };
    let fallback = dynamic(json!({"fallback": {"translated_address": ["f"]}}));
    let flat = dynamic(json!({"fallback_type": "x", "fallback_address": ["f"]}));
    let odd = with(pbf(), "destination_application", json!({"x": 1}));
    let lost = |names: &str| format!("the change removes {names}, which scm cannot set again yet");
    let at = "source_translation.dynamic_ip";
    let one = lost(&format!("`{at}.fallback`"));
    let two = lost(&format!("`{at}.fallback_address` and `{at}.fallback_type`"));
    let application = lost("`destination_application`");

    // Null in a file for `import`, and another kind.
    let fixed = with(
        nat_as_sent(),
        "source_translation",
        json!({"static_ip": {"translated_address": "c"}}),
    );
    let replaced = format!("`source_translation.static_ip` takes the place of `{at}`; {one}");
    for (kind, before, after, says) in [
        (
            Kind::nat("pre"),
            &fallback,
            dynamic(json!({"fallback": null})),
            &one,
        ),
        (
            Kind::nat("pre"),
            &flat,
            dynamic(json!({"fallback_type": null, "fallback_address": null})),
            &two,
        ),
        (Kind::nat("pre"), &fallback, fixed, &replaced),
        (
            Kind::pbf(),
            &odd,
            with(pbf(), "destination_application", Value::Null),
            &application,
        ),
    ] {
        for detail in kind.import(before, &kind.exported(&after), &after) {
            assert_eq!(detail, **says);
        }
    }

    // A file for `replace` that leaves it out, or the whole translation.
    for (kind, before, after, says) in [
        (Kind::nat("pre"), &fallback, dynamic(json!({})), &one),
        (
            Kind::nat("pre"),
            &flat,
            without(nat_as_sent(), &["source_translation"]),
            &two,
        ),
        (Kind::pbf(), &odd, pbf(), &application),
    ] {
        let world = done(World::new(2));
        for flag in [" --dry-run", ""] {
            world.expect(kind.one(), before.clone());
            if kind.rulebase.is_some() {
                world.expect(kind.all(), all(std::slice::from_ref(before)));
            }
            if flag.is_empty() {
                world.expect(kind.put(&after), after.clone());
            }
            let words = kind.words("firewalls", &format!("replace {} --file -{flag}", id(1)));
            let run = world.run_with(&words, &after.to_string());
            assert_eq!(data(&run), after);
            assert!(run.stderr_text().contains(says), "{}", run.stderr_text());
        }
        world.done();
    }

    // A file for `import` that leaves it out keeps it.
    let mut file = dynamic(json!({}));
    file["description"] = "All".into();
    let after = with(fallback.clone(), "description", "All".into());
    let kind = Kind::nat("pre");
    for detail in kind.import(&fallback, &kind.exported(&file), &after) {
        assert_eq!(detail, Value::Null);
    }
}

#[test]
fn two_kinds_at_once_or_an_unknown_one_are_refused() {
    let source = |value: Value| (Kind::nat("pre"), nat_as_sent(), "source_translation", value);
    let spread = |value: Value| {
        let there = without(nat(), &["destination_translation"]);
        (
            Kind::nat("pre"),
            there,
            "dynamic_destination_translation",
            value,
        )
    };
    let destination = |value: Value| {
        let there = nat_as_sent();
        (Kind::nat("pre"), there, "destination_translation", value)
    };
    let action = |value: Value| (Kind::pbf(), pbf(), "action", value);
    let port = |value: Value| source(json!({"dynamic_ip_and_port": value}));
    let cases = [
        (
            source(
                json!({"dynamic_ip": {"translated_address": ["b"]}, "static_ip": {"translated_address": "c"}}),
            ),
            "at most one of",
        ),
        (
            source(json!({"static": {"translated_address": "c"}})),
            "`source_translation.static` is not known",
        ),
        (
            port(json!({"translated_address": ["a"], "interface_address": {"interface": "$wan"}})),
            "at most one of",
        ),
        (
            port(
                json!({"interface_address": {"interface": "$wan", "ip": "a", "floating_ip": "b"}}),
            ),
            "at most one of",
        ),
        (
            port(json!({"interface_address": {"interface": "$wan", "ipv4": "a"}})),
            "interface_address.ipv4` is not known",
        ),
        (
            port(json!({"interface_address": {"ip": "a"}})),
            "interface_address.interface` is required",
        ),
        // Only the SDK has it.
        (
            port(json!({"translated_address": ["b"], "type": "x"})),
            "dynamic_ip_and_port.type` is not known",
        ),
        (
            source(json!({"static_ip": {"translated_address": "c", "bidirectional": "yes"}})),
            "`source_translation.static_ip.bidirectional` is not known",
        ),
        (
            source(
                json!({"dynamic_ip": {"translated_address": ["b"], "fallback": {"translated_address": ["f"]}}}),
            ),
            "cannot set or change `source_translation.dynamic_ip.fallback` yet",
        ),
        (
            source(json!({"dynamic_ip": {"translated_address": ["b"], "fallback_address": ["f"]}})),
            "cannot set or change `source_translation.dynamic_ip.fallback_address` yet",
        ),
        (
            spread(json!({"distribution": "random"})),
            "`dynamic_destination_translation.distribution` is `random`",
        ),
        (
            spread(json!({"translated_port": "80"})),
            "`dynamic_destination_translation.translated_port` must be",
        ),
        (
            spread(json!({"translated_port": 65536})),
            "`dynamic_destination_translation.translated_port` must be",
        ),
        (
            spread(json!("web")),
            "`dynamic_destination_translation` must be an object",
        ),
        (
            spread(json!(["web"])),
            "`dynamic_destination_translation` must be an object",
        ),
        (
            destination(json!({"translated_address": "d", "translated_port": 65536})),
            "`destination_translation.translated_port` must be a whole number from 1 to 65535",
        ),
        (
            destination(json!({"translated_address": "d", "translated_port": 0})),
            "`destination_translation.translated_port` must be a whole number from 1 to 65535",
        ),
        (
            spread(json!({"port": 80})),
            "`dynamic_destination_translation.port` is not known",
        ),
        (
            action(json!({"forward": {}, "discard": {}})),
            "at most one of",
        ),
        (action(json!({"drop": {}})), "`action.drop` is not known"),
        (
            action(json!({"forward": {"next_hop": {}}})),
            "`action.forward.next_hop` is not known",
        ),
        (
            action(json!({"forward": {"nexthop": {"ip_address": "a", "fqdn": "b"}}})),
            "at most one of",
        ),
        (
            (
                Kind::pbf(),
                pbf(),
                "from",
                json!({"zone": ["a"], "interface": ["b"]}),
            ),
            "at most one of",
        ),
        (
            (
                Kind::pbf(),
                pbf(),
                "destination_application",
                json!({"x": 1}),
            ),
            "cannot set or change `destination_application` yet",
        ),
    ];
    for ((kind, there, at, value), says) in cases {
        let mut file = with(there.clone(), at, value);
        if at != "destination_translation" {
            without_unknown(&mut file);
        }
        // A new one has nothing that only the service knows.
        if kind.name == "pbf-rules" && at != "action" {
            without_unknown(&mut file["action"]["forward"]);
        }
        for error in kind.refused(&there, &file, says == "at most one of") {
            assert!(error.contains(says), "{says}: {error}");
        }
    }
    // Both kinds of destination translation, which are beside other fields.
    let both = with(
        nat_as_sent(),
        "dynamic_destination_translation",
        json!({"translated_address": "e"}),
    );
    for error in Kind::nat("pre").refused(&nat_as_sent(), &both, true) {
        assert!(error.contains("at most one of"), "{error}");
    }
}

#[test]
fn help_says_what_a_rule_can_do_to_traffic_and_what_was_tried() {
    let world = done(World::new(2));
    let help = |words: &str| {
        let run = world.run(&format!("firewalls network {words} --help"));
        run.stdout_text().replace('\n', " ")
    };
    for name in ["qos-rules", "nat-rules", "pbf-rules"] {
        assert!(help(name).contains("every command here worked with one real tenant"));
        assert!(!help(name).contains("that a firewall uses were not tried"));
        let import = help(&format!("{name} import"));
        assert!(
            import.contains("neither `create` nor `import` moves one"),
            "{import}"
        );
    }
    for verb in ["", "create"] {
        let help = help(&format!("nat-rules {verb}"));
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            help.contains("refused a rule with `any` in both `--from` and `--to`"),
            "{help}"
        );
        assert!(help.contains("a zone that has a kind"), "{help}");
        assert!(help.contains("the push was delivered"), "{help}");
        assert!(help.contains("Correcting that rule was enough"), "{help}");
    }
    for name in ["nat-rules", "pbf-rules"] {
        for verb in ["create", "update", "replace", "import", "delete"] {
            let help = help(&format!("{name} {verb}"));
            assert!(
                help.contains("cut off or misdirect traffic"),
                "{name} {verb}: {help}"
            );
        }
    }
    for verb in ["create", "import"] {
        let help = help(&format!("qos-rules {verb}"));
        assert!(
            help.contains("A QoS rule cannot be created in the rulebase post yet"),
            "{help}"
        );
    }

    for kind in [Kind::nat("pre"), Kind::pbf()] {
        let there = if kind.name == "nat-rules" {
            nat()
        } else {
            pbf()
        };
        world.expect(kind.one(), there.clone());
        if kind.rulebase.is_some() {
            world.expect(kind.all(), all(&[there]));
        }
        let run = world.run(&kind.words("firewalls", &format!("delete {} --dry-run", id(1))));
        let says = run.stderr_text();
        assert!(
            says.contains("which can cut off or misdirect traffic"),
            "{says}"
        );
    }
    world.done();
}

/// The types of the SDK insist on more than the vendor promises.
#[test]
fn a_nat_rule_that_cannot_be_read_says_what_may_be_the_cause() {
    let world = done(World::new(2));
    let there = with(nat(), "source_translation", json!({"static_ip": {}}));
    world.expect(
        Kind::nat("pre").list("100"),
        all(std::slice::from_ref(&there)),
    );
    let list = Kind::nat("pre").words("firewalls", "list --folder Texas");
    let error = failure(&world.run(&list), 1);
    assert!(
        error.contains("a translation without its `translated_address`"),
        "{error}"
    );
    world.expect(Kind::nat("pre").one(), there);
    let get = Kind::nat("pre").words("firewalls", &format!("get {}", id(1)));
    let error = failure(&world.run(&get), 1);
    assert!(
        error.contains("a translation without its `translated_address`"),
        "{error}"
    );
    world.done();
}
