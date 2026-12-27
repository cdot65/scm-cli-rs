//! `network`: what a VPN tunnel is made of, and how bandwidth is shared out.

use scm_cli_test_harness::{Expect, Runner};
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, SCM, World, data, done, failure, id, named, page, sent, texas};

const IKE: &str = "ike-crypto-profiles";
const IPSEC: &str = "ipsec-crypto-profiles";
const TUNNELS: &str = "ipsec-tunnels";
const QOS: &str = "qos-profiles";
const ALL: [&str; 4] = [IKE, IPSEC, TUNNELS, QOS];

const ONLY_LISTED: &str = "With a real tenant, only lists were read so far, and many of them were empty. Nobody has tried anything else \
     yet, such as a change.";

fn path(resource: &str) -> String {
    format!("/config/network/v1/{resource}")
}

fn one(resource: &str) -> Expect {
    Expect::get(format!("{}/{}", path(resource), id(1)))
}

fn put(resource: &str, item: &Value) -> Expect {
    Expect::put(format!("{}/{}", path(resource), id(1))).json(sent(item))
}

/// An item of each with everything that the vendor's specification has, also what the SDK does not name, and
/// something that nobody knows.
fn item(resource: &str) -> Value {
    let mut item = match resource {
        IKE => json!({
            "hash": ["sha256", "sha1"], "encryption": ["aes-256-gcm", "aes-128-cbc"],
            "dh_group": ["group20", "group14"], "lifetime": {"hours": 8}, "authentication_multiple": 3,
            "ake": {"enabled": true, "ake_1": ["ml-kem-768", "group14"]},
        }),
        IPSEC => json!({
            "esp": {"encryption": ["aes-256-gcm"], "authentication": ["sha256"], "later": 1},
            "dh_group": "group20", "lifetime": {"hours": 1}, "lifesize": {"gb": 20},
            "ake": {"ake_1": "ml-kem-768"},
        }),
        TUNNELS => json!({
            "auto_key": {
                "ike_gateway": [{"name": "branch-a"}, {"name": "branch-b"}],
                "ipsec_crypto_profile": "strong",
                "proxy_id": [
                    {
                        "name": "web", "local": "192.0.2.0/24", "remote": "198.51.100.0/24",
                        "protocol": {"tcp": {"local_port": 0, "remote_port": 443}},
                    },
                    {"name": "any", "protocol": {"number": 1}},
                ],
                "proxy_id_v6": [{"name": "six", "local": "2001:db8::/64"}],
            },
            "anti_replay": true, "copy_tos": false, "enable_gre_encapsulation": false,
            "tunnel_monitor": {"enable": true, "destination_ip": "192.0.2.1", "proxy_id": "web"},
            "ipv6": true, "tunnel_interface": "$tunnel",
        }),
        _ => json!({
            "aggregate_bandwidth": {"egress_max": 100, "egress_guaranteed": 10},
            "class_bandwidth_type": {"mbps": {"class": [
                {
                    "name": "class1", "priority": "real-time",
                    "class_bandwidth": {"egress_max": 50, "egress_guaranteed": 5},
                },
                {"name": "class2", "priority": "low"},
            ]}},
        }),
    };
    item["id"] = id(1).into();
    item["name"] = "branch".into();
    item["folder"] = "Texas".into();
    item["not_known_to_scm"] = json!({"deep": [1]});
    item
}

#[test]
fn both_domains_manage_each_kind() {
    // A deletion signs in twice.
    let world = done(World::new(2 * 4 * 8));
    for domain in DOMAINS {
        for resource in ALL {
            let words = format!("{domain} network {resource}");
            let there = item(resource);
            let mut renamed = there.clone();
            renamed["name"] = "other".into();
            let mut less = there.clone();
            less.as_object_mut().unwrap().remove("not_known_to_scm");

            world.expect(
                Expect::post(path(resource)).json(sent(&there)),
                there.clone(),
            );
            let create = format!("{words} create --file - --output json");
            let created = world.run_with(&create, &sent(&there).to_string());
            assert_eq!(data(&created), there, "{words}");
            assert!(created.stderr_text().ends_with(NOT_LIVE), "{words}");

            let list = page(0, std::slice::from_ref(&there), 1);
            world.expect(texas(&path(resource), "100", "0"), list);
            let list = world.run(&format!("{words} list --folder Texas --output json"));
            assert_eq!(data(&list), json!([there]), "{words}");

            world.expect(one(resource), there.clone());
            let get = world.run(&format!("{words} get {} --output json", id(1)));
            assert_eq!(data(&get), there, "{words}");

            world.expect(named(&path(resource), "branch"), there.clone());
            world.expect(one(resource), there.clone());
            world.expect(put(resource, &renamed), renamed.clone());
            let update = "update branch --folder Texas --name other --output json";
            let updated = world.run(&format!("{words} {update}"));
            assert_eq!(data(&updated), renamed, "{words}");

            world.expect(one(resource), there.clone());
            world.expect(put(resource, &less), less.clone());
            let replace = format!("{words} replace {} --file - --output json", id(1));
            let replaced = world.run_with(&replace, &less.to_string());
            assert_eq!(data(&replaced), less, "{words}");

            world.expect(one(resource), there.clone());
            world.expect_empty(Expect::delete(format!("{}/{}", path(resource), id(1))));
            let deleted = world.run(&format!("{words} delete {} --force", id(1)));
            assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());

            // Nothing to change, so nothing is sent.
            world.expect(one(resource), there);
            let same = world.run(&format!("{words} update {} --name branch", id(1)));
            assert_eq!(same.code(), Some(0), "{}", same.stderr_text());
        }
    }
    world.done();
}

#[test]
fn an_export_that_is_imported_changes_nothing() {
    let world = done(World::new(2 * 4));
    for resource in ALL {
        let words = format!("firewalls network {resource}");
        let list = || page(0, &[item(resource)], 1);
        world.expect(texas(&path(resource), "200", "0"), list());
        let export = world.run(&format!("{words} export --folder Texas"));
        assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
        assert!(!export.stdout_text().contains("[redacted]"), "{resource}");
        world.expect(texas(&path(resource), "200", "0"), list());
        let import = format!("{words} import --file - --output json");
        let report = data(&world.run_with(&import, &export.stdout_text()));
        assert_eq!(report[0]["result"], "unchanged", "{report}");
    }
    world.done();
}

/// What a real tenant showed for objects: the item names a folder too, but the snippet is where it lives.
#[test]
fn an_item_of_a_snippet_is_changed_in_the_snippet() {
    let world = done(World::new(4));
    for resource in ALL {
        let mut there = item(resource);
        there["snippet"] = "branches".into();
        let mut renamed = there.clone();
        renamed["name"] = "other".into();
        let mut body = renamed.clone();
        body.as_object_mut().unwrap().remove("folder");
        world.expect(one(resource), there);
        world.expect(put(resource, &body), renamed);
        let words = format!("sase network {resource} update {} --name other", id(1));
        let update = world.run(&words);
        assert_eq!(update.code(), Some(0), "{}", update.stderr_text());
    }
    world.done();
}

#[test]
fn flags_make_the_crypto_profiles() {
    let world = done(World::new(2));
    for (resource, flags, fields) in [
        (
            IKE,
            "--hash sha256 --hash sha512 --encryption aes-256-gcm --dh-group group20 --dh-group group19 \
             --lifetime-hours 8 --authentication-multiple 3",
            json!({
                "hash": ["sha256", "sha512"], "encryption": ["aes-256-gcm"], "dh_group": ["group20", "group19"],
                "lifetime": {"hours": 8}, "authentication_multiple": 3,
            }),
        ),
        (
            IPSEC,
            "--esp-encryption aes-256-cbc --esp-encryption aes-128-cbc --esp-authentication sha256 \
             --dh-group no-pfs --lifetime-minutes 30 --lifesize-mb 500",
            json!({
                "esp": {"encryption": ["aes-256-cbc", "aes-128-cbc"], "authentication": ["sha256"]},
                "dh_group": "no-pfs", "lifetime": {"minutes": 30}, "lifesize": {"mb": 500},
            }),
        ),
    ] {
        let mut body = fields;
        body["name"] = "strong".into();
        body["folder"] = "Texas".into();
        let mut there = body.clone();
        there["id"] = id(1).into();
        world.expect(Expect::post(path(resource)).json(body), there.clone());
        let create =
            format!("firewalls net {resource} create --name strong --folder Texas {flags}");
        let created = world.run(&format!("{create} --output json"));
        assert_eq!(data(&created), there);
    }
    world.done();
}

/// Each says how long or how much in one unit, so another one takes its place.
#[test]
fn a_flag_with_another_unit_takes_the_place_of_the_old_one() {
    let world = done(World::new(9));
    for (resource, field, units) in [
        (IKE, "lifetime", &["seconds", "minutes", "days"][..]),
        (IPSEC, "lifetime", &["seconds", "minutes", "days"]),
        (IPSEC, "lifesize", &["kb", "mb", "tb"]),
    ] {
        for unit in units {
            let there = item(resource);
            let mut changed = there.clone();
            changed[field] = json!({*unit: 200});
            world.expect(one(resource), there);
            world.expect(put(resource, &changed), changed.clone());
            let update = format!(
                "firewalls network {resource} update {} --{field}-{unit} 200",
                id(1)
            );
            let updated = data(&world.run(&format!("{update} --output json")));
            assert_eq!(updated, changed, "{field} {unit}");
        }
    }
    world.done();
}

#[test]
fn a_profile_has_esp_or_ah() {
    let world = done(World::new(5));
    let import = format!("firewalls network {IPSEC} import --file - --output json");
    let there = item(IPSEC);
    let mut with_ah = there.clone();
    with_ah.as_object_mut().unwrap().remove("esp");
    with_ah["ah"] = json!({"authentication": ["sha256"]});
    let file = json!([{"name": "branch", "folder": "Texas", "ah": with_ah["ah"]}]);
    world.expect(
        texas(&path(IPSEC), "200", "0"),
        page(0, std::slice::from_ref(&there), 1),
    );
    world.expect(one(IPSEC), there.clone());
    world.expect(put(IPSEC, &with_ah), with_ah.clone());
    let report = data(&world.run_with(&import, &file.to_string()));
    assert_eq!(report[0]["result"], "updated", "{report}");
    let says = "changing the kind removes `esp` with `authentication` and `later` in it";
    assert!(report.to_string().contains(says), "{report}");

    let mut with_esp = there;
    with_esp["esp"] = json!({"encryption": ["aes-128-gcm"], "authentication": ["none"]});
    let update = format!("firewalls network {IPSEC} update {}", id(1));
    let mut with_more = with_ah.clone();
    with_more["ah"]["later"] = 1.into();
    world.expect(one(IPSEC).times(2), with_more);
    world.expect(put(IPSEC, &with_esp), with_esp.clone());
    let flags = "--esp-encryption aes-128-gcm --esp-authentication none --output json";
    for run in [
        world.run(&format!("{update} {flags} --dry-run")),
        world.run(&format!("{update} {flags}")),
    ] {
        assert_eq!(data(&run), with_esp);
        let says = "changing the kind removes `ah` with `later` in it";
        assert!(run.stderr_text().contains(says), "{}", run.stderr_text());
    }

    for (flag, missing) in [
        ("--esp-encryption aes-128-gcm", "authentication"),
        ("--esp-authentication sha256", "encryption"),
    ] {
        world.expect(one(IPSEC), with_ah.clone());
        let error = failure(&world.run(&format!("{update} {flag}")), 1);
        let says = format!("`esp.{missing}` is required");
        assert!(error.contains(&says), "{error}");
    }
    world.done();
}

/// What the service has and `scm` does not know goes back as it is, also from a file.
#[test]
fn a_newer_group_or_unit_of_the_service_can_stay() {
    let world = done(World::new(4));
    let mut there = item(IPSEC);
    there["dh_group"] = "group31".into();
    there["lifesize"] = json!({"pb": 1});
    let mut renamed = there.clone();
    renamed["name"] = "other".into();
    let words = format!("firewalls network {IPSEC}");
    for (command, input) in [
        (format!("{words} update {} --name other", id(1)), None),
        (
            format!("{words} replace {} --file -", id(1)),
            Some(&renamed),
        ),
    ] {
        world.expect(one(IPSEC), there.clone());
        world.expect(put(IPSEC, &renamed), renamed.clone());
        let input = input.map(Value::to_string).unwrap_or_default();
        let run = world.run_with(&format!("{command} --output json"), &input);
        assert_eq!(data(&run), renamed, "{command}");
    }
    let mut there = item(TUNNELS);
    there["auto_key"]["proxy_id"][0]["protocol"]["number"] = 6.into();
    let mut renamed = there.clone();
    renamed["name"] = "other".into();
    world.expect(one(TUNNELS), there);
    world.expect(put(TUNNELS, &renamed), renamed.clone());
    let replace = format!("firewalls network {TUNNELS} replace {} --file -", id(1));
    let run = world.run_with(&format!("{replace} --output json"), &renamed.to_string());
    assert_eq!(data(&run), renamed);

    let mut new = sent(&item(IPSEC));
    new["dh_group"] = "group31".into();
    let mut created = new.clone();
    created["id"] = id(1).into();
    world.expect(Expect::post(path(IPSEC)).json(new.clone()), created.clone());
    let create = format!("{words} create --file - --output json");
    assert_eq!(data(&world.run_with(&create, &new.to_string())), created);
    world.done();
}

#[test]
fn an_import_with_shares_in_percent_takes_the_place_of_those_in_mbps() {
    let world = done(World::new(1));
    let there = item(QOS);
    let mut changed = there.clone();
    changed["class_bandwidth_type"] = json!({"percentage": {"class": [
        {"name": "class1", "priority": "high", "class_bandwidth": {"egress_max": 50}},
    ]}});
    let file = json!([{
        "name": "branch", "folder": "Texas", "class_bandwidth_type": changed["class_bandwidth_type"],
    }]);
    world.expect(
        texas(&path(QOS), "200", "0"),
        page(0, std::slice::from_ref(&there), 1),
    );
    world.expect(one(QOS), there);
    world.expect(put(QOS, &changed), changed);
    let import = format!("firewalls network {QOS} import --file - --output json");
    let report = data(&world.run_with(&import, &file.to_string()));
    assert_eq!(report[0]["result"], "updated", "{report}");
    world.done();
}

#[test]
fn flags_change_the_simple_fields_of_a_tunnel() {
    let world = done(World::new(2));
    let there = item(TUNNELS);
    let mut changed = there.clone();
    changed["auto_key"]["ipsec_crypto_profile"] = "stronger".into();
    changed["anti_replay"] = false.into();
    changed["copy_tos"] = true.into();
    changed["enable_gre_encapsulation"] = true.into();
    changed["tunnel_monitor"] =
        json!({"enable": false, "destination_ip": "192.0.2.9", "proxy_id": "any"});
    let update = format!("firewalls network {TUNNELS} update {}", id(1));
    world.expect(one(TUNNELS), there.clone());
    world.expect(put(TUNNELS, &changed), changed.clone());
    let updated = world.run(&format!(
        "{update} --ipsec-crypto-profile stronger --anti-replay false --copy-tos true --enable-gre-encapsulation true \
         --monitor-enable false --monitor-destination-ip 192.0.2.9 --monitor-proxy-id any --output json"
    ));
    assert_eq!(data(&updated), changed);

    let mut unwatched = there;
    unwatched.as_object_mut().unwrap().remove("tunnel_monitor");
    world.expect(one(TUNNELS), unwatched);
    let error = failure(&world.run(&format!("{update} --monitor-enable true")), 1);
    assert!(
        error.contains("`tunnel_monitor.destination_ip` is required"),
        "{error}"
    );
    world.done();
}

#[test]
fn what_is_missing_or_twice_is_refused_before_anything_is_sent() {
    let world = done(World::new(0));
    let mut two_units = item(IKE);
    two_units["lifetime"] = json!({"hours": 8, "days": 1});
    let without = |resource, field: &str| {
        let mut less = item(resource);
        less.as_object_mut().unwrap().remove(field);
        less
    };
    let with = |resource, field: &str, value: Value| {
        let mut other = item(resource);
        other[field] = value;
        other
    };
    let two_protocols = |list: &str| {
        let mut tunnel = item(TUNNELS);
        let protocol = json!({"number": 6, "udp": {"local_port": 1}});
        tunnel["auto_key"][list] = json!([{"name": "any"}, {"name": "p", "protocol": protocol}]);
        tunnel
    };
    let mut unsigned = without(IPSEC, "esp");
    unsigned["ah"] = json!({"later": 1});
    let mut both = item(IPSEC);
    both["ah"] = json!({"authentication": ["sha256"]});
    let mut neither = item(IPSEC);
    neither.as_object_mut().unwrap().remove("esp");
    let mut endless = item(IPSEC);
    endless.as_object_mut().unwrap().remove("lifetime");
    let mut open = item(TUNNELS);
    open["auto_key"]
        .as_object_mut()
        .unwrap()
        .remove("ike_gateway");
    let mut two_kinds = item(QOS);
    two_kinds["class_bandwidth_type"]["percentage"] = json!({"class": []});
    for (resource, file, says) in [
        (IKE, two_units, "at most one of `lifetime.seconds`"),
        (IKE, without(IKE, "hash"), "`hash` is required"),
        (IKE, without(IKE, "encryption"), "`encryption` is required"),
        (IKE, without(IKE, "dh_group"), "`dh_group` is required"),
        (
            IKE,
            with(IKE, "lifetime", json!({"hour": 1})),
            "`lifetime.hour` is not known; it needs exactly one of `lifetime.seconds`",
        ),
        (
            IPSEC,
            with(IPSEC, "lifesize", json!({"pb": 1})),
            "`lifesize.pb` is not known; it needs exactly one of `lifesize.kb`",
        ),
        (IPSEC, unsigned, "`ah.authentication` is required"),
        (IPSEC, both, "exactly one of `esp`, `ah`"),
        (IPSEC, neither, "exactly one of `esp`, `ah`"),
        (IPSEC, endless, "exactly one of `lifetime.seconds`"),
        (TUNNELS, open, "`auto_key.ike_gateway` is required"),
        (
            TUNNELS,
            two_protocols("proxy_id"),
            "`auto_key.proxy_id.*.protocol` needs at most one of `number`, `tcp`, `udp`",
        ),
        (
            TUNNELS,
            two_protocols("proxy_id_v6"),
            "`auto_key.proxy_id_v6.*.protocol` needs at most one of `number`, `tcp`, `udp`",
        ),
        (
            QOS,
            two_kinds,
            "at most one of `class_bandwidth_type.mbps`, `class_bandwidth_type.percentage`",
        ),
    ] {
        let create = format!("firewalls network {resource} create --file - --dry-run");
        let error = failure(&world.run_with(&create, &sent(&file).to_string()), 1);
        assert!(error.contains(says), "{error}");
    }
    for (words, says) in [
        (
            format!("{IKE} update x --folder Texas --lifetime-hours 1 --lifetime-days 1"),
            "--lifetime-hours",
        ),
        (
            format!("{IKE} update x --folder Texas --dh-group group14,group19"),
            "comma",
        ),
        (
            format!("{IPSEC} create --name x --folder Texas --lifetime-hours 1"),
            "--esp-encryption",
        ),
        (
            format!("{IPSEC} create --name x --folder Texas --lifetime-hours 1"),
            "--esp-authentication",
        ),
        (
            format!(
                "{IPSEC} create --name x --folder Texas --lifetime-hours 1 --esp-encryption null"
            ),
            "--esp-authentication",
        ),
        (
            format!(
                "{IPSEC} create --name x --folder Texas --lifetime-hours 1 --esp-authentication md5"
            ),
            "--esp-encryption",
        ),
        (
            format!("{TUNNELS} create --name x --folder Texas"),
            "--file",
        ),
    ] {
        let error = failure(&world.run(&format!("firewalls network {words}")), 2);
        assert!(error.contains(says), "{words}: {error}");
    }
    world.done();
}

/// The SDK cannot read one, and its own error does not say why.
#[test]
fn an_item_without_an_id_makes_the_list_fail_with_the_cause() {
    let world = done(World::new(4));
    for resource in ALL {
        let items = [item(resource), sent(&item(resource))];
        world.expect(texas(&path(resource), "100", "0"), page(0, &items, 2));
        let list = world.run(&format!("firewalls network {resource} list --folder Texas"));
        let error = failure(&list, 1);
        assert!(error.contains("an item without an ID"), "{error}");
    }
    world.done();
}

#[test]
fn help_says_what_nobody_tried_and_what_scm_does_not_check() {
    let world = done(World::new(0));
    let help = |words: &str| {
        let help = world.run(&format!("sase network {words} --help"));
        // Lines end where the terminal does.
        help.stdout_text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert!(help("").contains("only rules were changed so far, and a zone was made and deleted"));
    // QoS profiles have a note of their own.
    for resource in ALL.into_iter().filter(|resource| *resource != QOS) {
        assert!(help(resource).contains(ONLY_LISTED), "{resource}");
    }
    for verb in ["create", "update", "replace", "import"] {
        let help = help(&format!("{TUNNELS} {verb}"));
        let says = "scm does not check whether they are there";
        assert_eq!(help.matches(says).count(), 1, "{verb}: {help}");
    }
    assert!(help(&format!("{IPSEC} create")).contains("or AH, which only a file gives"));
    assert!(help(&format!("{QOS} create")).contains("The bandwidths come only from a file"));
    // Not `qoS`.
    assert!(help(&format!("{QOS} list")).contains("List QoS profiles"));
    world.done();
}

/// A real tenant took only two folders for these.
#[test]
fn a_refused_folder_of_qos_profiles_is_explained() {
    const WHY: &str = "`Remote Networks` and `Service Connections`";
    let refused = || {
        json!({"_errors": [{
            "code": "API_I00035", "message": "Invalid Request Payload",
            "details": ["\"folder\" must be one of [Remote Networks, Service Connections]"],
        }], "_request_id": "r1"})
    };
    let world = done(World::new(2 * 8));
    let request = |kind: &str, name: &str, limit: &str| {
        let request = Expect::get(path(QOS)).query(kind, name);
        request.query("limit", limit).query("offset", "0")
    };
    for domain in DOMAINS {
        let run = |words: &[&str]| world.run_words(&[&[domain, "network", QOS], words].concat());
        world.expect_status(request("folder", "Texas", "100"), 400, refused());
        let error = failure(&run(&["list", "--folder", "Texas"]), 1);
        assert!(error.contains("HTTP 400") && error.contains(WHY), "{error}");
        let by_name = request("folder", "Texas", "200").query("name", "branch");
        world.expect_status(by_name, 400, refused());
        let error = failure(&run(&["get", "branch", "--folder", "Texas"]), 1);
        assert!(error.contains(WHY), "{error}");

        // Then it is something else.
        for (kind, name, status) in [
            ("folder", "Remote Networks", 400),
            ("folder", "Service Connections", 400),
            ("snippet", "branches", 400),
            ("folder", "Texas", 409),
        ] {
            world.expect_status(request(kind, name, "100"), status, refused());
            let error = failure(&run(&["list", &format!("--{kind}"), name]), 1);
            assert!(!error.contains("Remote Networks"), "{error}");
        }
        for (kind, name) in [("folder", "Remote Networks"), ("snippet", "branches")] {
            let there = [item(QOS)];
            world.expect(request(kind, name, "100"), page(0, &there, 1));
            let list = run(&["list", &format!("--{kind}"), name, "--output", "json"]);
            assert_eq!(data(&list), json!(there));
        }
        for words in ["", "list"] {
            let help = world.run(&format!("{domain} network {QOS} {words} --help"));
            let help = help.stdout_text().replace('\n', " ");
            assert!(help.contains(WHY), "{words}: {help}");
        }
    }
    world.done();
}

/// In the folders of Prisma Access, a real tenant (2026-12-26) answered for an ID without the folder, and only the list
/// had it.
#[test]
fn an_item_whose_folder_only_the_list_names_is_found_by_its_id() {
    const TUNNELS_OF_PRISMA: [&str; 4] = [IKE, IPSEC, TUNNELS, "ike-gateways"];
    let world = done(World::new(TUNNELS_OF_PRISMA.len() * 9));
    for resource in TUNNELS_OF_PRISMA {
        let mut there = match resource {
            // A gateway needs its key again with each change.
            "ike-gateways" => json!({
                "id": id(1), "name": "branch", "peer_address": {"ip": "192.0.2.1"},
                "authentication": {"certificate": {"certificate_profile": "ours"}},
                "protocol": {"version": "ikev2"},
            }),
            _ => item(resource),
        };
        there["folder"] = "Remote Networks".into();
        let mut by_id = there.clone();
        by_id.as_object_mut().unwrap().remove("folder");
        let mut renamed = there.clone();
        renamed["name"] = "other".into();

        let list = || {
            let list = Expect::get(path(resource)).query("folder", "Remote Networks");
            list.query("limit", "200").query("offset", "0")
        };
        let list_has = |item: &Value| {
            let answer = page(0, std::slice::from_ref(item), 1);
            world.expect(list().query("name", "branch"), answer);
        };
        let run = |words: &str, stdin: &str| {
            let words = format!("sase network {resource} {words}");
            let args = words
                .split(' ')
                .chain(["--folder", "Remote Networks", "--output", "json"]);
            let args: Vec<&str> = args.collect();
            done(
                Runner::new(&world.sandbox, SCM)
                    .stdin(stdin)
                    .args(args)
                    .run(),
            )
        };
        // The ID could be the name of another item as well.
        let expect_find = || {
            world.expect(one(resource), by_id.clone());
            list_has(&there);
            world.expect_status(list().query("name", id(1)), 404, json!({}));
        };

        expect_find();
        assert_eq!(
            data(&run(&format!("get {}", id(1)), "")),
            there,
            "{resource}"
        );
        expect_find();
        assert_eq!(
            data(&run(&format!("export {}", id(1)), "")),
            there,
            "{resource}"
        );
        expect_find();
        world.expect(put(resource, &renamed), renamed.clone());
        let updated = run(&format!("update {} --name other", id(1)), "");
        assert_eq!(data(&updated), renamed, "{resource}");
        expect_find();
        world.expect(put(resource, &renamed), renamed.clone());
        let replaced = run(&format!("replace {} --file -", id(1)), &renamed.to_string());
        assert_eq!(data(&replaced), renamed, "{resource}");
        expect_find();
        world.expect_empty(Expect::delete(format!("{}/{}", path(resource), id(1))));
        let deleted = run(&format!("delete {} --force", id(1)), "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());

        // By its name, the list has said it already, so nothing more is asked.
        list_has(&there);
        world.expect(one(resource), by_id.clone());
        world.expect(put(resource, &renamed), renamed.clone());
        assert_eq!(
            data(&run("update branch --name other", "")),
            renamed,
            "{resource}"
        );
        let mut changed = there.clone();
        changed["not_known_to_scm"] = 2.into();
        world.expect(list(), page(0, std::slice::from_ref(&there), 1));
        world.expect(one(resource), by_id.clone());
        world.expect(put(resource, &changed), changed.clone());
        let imported = data(&run("import --file -", &changed.to_string()));
        assert_eq!(imported[0]["result"], "updated", "{imported}");

        // An entry of the name with another ID says nothing.
        world.expect(one(resource), by_id.clone());
        let mut another = there.clone();
        another["id"] = id(2).into();
        list_has(&another);
        world.expect_status(list().query("name", id(1)), 404, json!({}));
        let error = failure(&run(&format!("delete {} --force", id(1)), ""), 1);
        assert!(
            error.contains("names no folder, snippet or device"),
            "{error}"
        );
    }
    world.done();
}

/// The list also has what the folder inherits, and that is not changed there.
#[test]
fn an_item_that_lives_above_the_folder_is_not_found_by_its_id() {
    let world = done(World::new(1));
    let mut there = item(TUNNELS);
    there["folder"] = "All".into();
    let mut by_id = there.clone();
    by_id.as_object_mut().unwrap().remove("folder");
    world.expect(one(TUNNELS), by_id);
    let list = page(0, std::slice::from_ref(&there), 1);
    world.expect(named(&path(TUNNELS), "branch"), list);
    world.expect_status(named(&path(TUNNELS), &id(1)), 404, json!({}));
    let words = format!(
        "sase network {TUNNELS} delete {} --folder Texas --force",
        id(1)
    );
    let error = failure(&world.run(&words), 1);
    assert!(error.contains("there is one in the folder All"), "{error}");
    world.done();
}
