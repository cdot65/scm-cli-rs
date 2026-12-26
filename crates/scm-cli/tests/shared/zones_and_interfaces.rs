//! `network`: zones, which both domains have, and what only `firewalls` has: zone protection profiles and
//! interfaces. What only Ethernet, aggregate and DHCP interfaces do is in `ethernet_interfaces.rs`.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const ZONES: &str = "zones";
const PROTECTION: &str = "zone-protection-profiles";
const LAYER2: &str = "layer2-subinterfaces";
const LAYER3: &str = "layer3-subinterfaces";
const LOOPBACK: &str = "loopback-interfaces";
const TUNNEL: &str = "tunnel-interfaces";
const VLAN: &str = "vlan-interfaces";
pub(crate) const ETHERNET: &str = "ethernet-interfaces";
pub(crate) const AGGREGATE: &str = "aggregate-interfaces";
pub(crate) const DHCP: &str = "dhcp-interfaces";
const INTERFACES: [&str; 8] = [
    LAYER2, LAYER3, LOOPBACK, TUNNEL, VLAN, ETHERNET, AGGREGATE, DHCP,
];
const ALL: [&str; 10] = [
    ZONES, PROTECTION, LAYER2, LAYER3, LOOPBACK, TUNNEL, VLAN, ETHERNET, AGGREGATE, DHCP,
];

pub(crate) const ONLY_LISTED: &str = "With a real tenant, only lists were read so far, and many of them were empty. Nobody has tried anything else \
     yet, such as a change.";
const SECRET: &str = "invented-ddns-1";

pub(crate) fn path(resource: &str) -> String {
    format!("/config/network/v1/{resource}")
}

pub(crate) fn one(resource: &str) -> Expect {
    Expect::get(format!("{}/{}", path(resource), id(1)))
}

pub(crate) fn put(resource: &str, item: &Value) -> Expect {
    Expect::put(format!("{}/{}", path(resource), id(1))).json(sent(item))
}

pub(crate) fn all(item: &Value) -> Value {
    page(0, std::slice::from_ref(item), 1)
}

/// An item of each with everything that the vendor's specification or the SDK has, but for dynamic DNS and one of two
/// forms, and something that nobody knows.
pub(crate) fn item(resource: &str) -> Value {
    let mut item = match resource {
        ZONES => json!({
            "enable_user_identification": true, "enable_device_identification": false,
            "network": {
                "layer3": ["ethernet1/1", "$wan"], "zone_protection_profile": "strict",
                "enable_packet_buffer_protection": true, "log_setting": "to-siem", "later": 1,
            },
            "user_acl": {"include_list": ["192.0.2.0/24"], "exclude_list": ["guests"]},
            "device_acl": {"include_list": ["printers"], "exclude_list": []},
            "dos_profile": "dos", "dos_log_setting": "dos-log",
        }),
        PROTECTION => protection(),
        LAYER2 => json!({
            "vlan_tag": "100", "parent_interface": "$lan", "comment": "Office", "vlan_object": "office",
        }),
        LAYER3 => json!({
            "tag": 100, "parent_interface": "$lan", "comment": "Office", "mtu": 1500,
            "ip": [{"name": "192.0.2.1/24"}, {"name": "$office"}],
            "arp": [{"name": "192.0.2.9", "hw_address": "00:00:5e:00:53:01"}],
            "interface_management_profile": "ping", "netflow_profile": "flows",
        }),
        VLAN => json!({
            "vlan_tag": "100", "default_value": "vlan.100", "comment": "Office", "mtu": 1500,
            "ip": [{"name": "192.0.2.1/24"}],
            "arp": [{"name": "192.0.2.9", "hw_address": "00:00:5e:00:53:01", "interface": "ethernet1/2"}],
            "interface_management_profile": "ping", "netflow_profile": "flows",
        }),
        ETHERNET => json!({
            "default_value": "ethernet1/1", "comment": "Office", "link_speed": "1000", "link_duplex": "full",
            "link_state": "auto", "slot": 1, "poe": {"poe_enabled": true, "poe_rsvd_pwr": 30},
            "layer3": {
                "ip": [{"name": "192.0.2.1/24"}, {"name": "$office"}], "mtu": 1500,
                "arp": [{"name": "192.0.2.9", "hw_address": "00:00:5e:00:53:01"}],
                "interface_management_profile": "ping", "netflow_profile": "flows",
                "adjust_tcp_mss": {"enable": true, "ipv4_mss_adjustment": 40}, "bonjour": {"enable": true},
                "ipv6": {"enabled": true, "address": [{"name": "2001:db8::1/64"}]}, "lldp": {"enable": true},
                "ndp_proxy": {"enabled": false}, "untagged_sub_interface": true, "later": {"deep": [1]},
            },
        }),
        AGGREGATE => json!({
            "default_value": "ae1", "comment": "Office",
            "layer3": {
                "ip": [{"name": "192.0.2.1/24"}, {"name": "$office"}], "mtu": 1500,
                "arp": [{"name": "192.0.2.9", "hw_address": "00:00:5e:00:53:01"}],
                "interface_management_profile": "ping", "netflow_profile": "flows", "later": {"deep": [1]},
                "lacp": {
                    "enable": true, "fast_failover": false, "mode": "active", "transmission_rate": "fast",
                    "system_priority": 32768, "max_ports": 8,
                },
            },
        }),
        DHCP => json!({
            "server": {
                "mode": "auto", "probe_ip": true, "ip_pool": ["192.0.2.10-192.0.2.20", "192.0.2.128/25"],
                "reserved": [{"name": "192.0.2.30", "mac": "00:00:5e:00:53:01", "description": "Printer"}],
                "option": {
                    "lease": {"timeout": 60}, "inheritance": {"source": "ethernet1/1"}, "gateway": "192.0.2.1",
                    "subnet_mask": "255.255.255.0", "dns": {"primary": "inherited", "secondary": "192.0.2.3"},
                    "wins": {"primary": "192.0.2.3"}, "nis": {"primary": "192.0.2.3"}, "ntp": {"primary": "192.0.2.3"},
                    "pop3_server": "192.0.2.3", "smtp_server": "inherited", "dns_suffix": "example.com",
                    "user_defined": [{"name": "phones", "code": 150, "inherited": false, "ip": ["192.0.2.4"]}],
                },
            },
        }),
        _ => json!({
            "default_value": format!("{}.123", resource.split('-').next().unwrap_or_default()),
            "comment": "Monitoring", "mtu": 1400, "ip": [{"name": "192.0.2.1/32"}],
            "interface_management_profile": "ping", "netflow_profile": "flows",
            "ipv6": {
                "enabled": true, "interface_id": "EUI-64",
                "address": [{"name": "2001:db8::1/128", "enable_on_interface": true, "anycast": {}, "prefix": {}}],
            },
        }),
    };
    item["id"] = id(1).into();
    item["name"] = name(resource).into();
    item["folder"] = "Texas".into();
    item["not_known_to_scm"] = json!({"deep": [1]});
    item
}

/// The same as a file for `create` has it: a new zone has nothing in `network` that `scm` does not know.
fn new(resource: &str) -> Value {
    let mut item = sent(&item(resource));
    let network = item.get_mut("network").and_then(Value::as_object_mut);
    network.map(|network| network.remove("later"));
    item
}

fn name(resource: &str) -> &'static str {
    if INTERFACES.contains(&resource) {
        "$office"
    } else {
        "office"
    }
}

fn protection() -> Value {
    let rates = json!({"alarm_rate": 10, "activate_rate": 20, "maximal_rate": 30});
    let flood = json!({"enable": true, "red": rates});
    let mut item = json!({
        "description": "For the office",
        "flood": {
            "tcp_syn": {"enable": true, "syn_cookies": rates}, "udp": flood, "sctp_init": flood, "icmp": flood,
            "icmpv6": flood, "other_ip": flood,
        },
        "scan": [
            {"name": "8001", "action": {"alert": {}}, "interval": 2, "threshold": 100},
            {"name": "8002", "action": {"block_ip": {"track_by": "source", "duration": 60}}},
        ],
        "scan_white_list": [{"name": "probe", "ipv4": "192.0.2.5"}, {"name": "six", "ipv6": "2001:db8::5"}],
        // A reader of YAML could take two of these for something else than a text.
        "reject_non_syn_tcp": "yes", "asymmetric_path": "bypass", "mptcp_option_strip": "no",
        "ipv6": {"routing_header_0": true, "filter_ext_hdr": {"routing_hdr": true}, "later": 1},
        "non_ip_protocol": {
            "list_type": "include", "protocol": [{"name": "lldp", "ether_type": "0x88cc", "enable": true}],
        },
        "l2_sec_group_tag_protection": {"tags": [{"name": "one", "tag": "100", "enable": true}]},
    });
    for (index, (field, _)) in SWITCHES.iter().enumerate() {
        item[*field] = (index % 2 == 0).into();
    }
    item
}

/// The switches of a zone protection profile, and the heading of each.
const SWITCHES: [(&str, &str); 23] = [
    ("spoofed_ip_discard", "Spoofed IP discard"),
    ("strict_ip_check", "Strict IP check"),
    ("fragmented_traffic_discard", "Fragmented traffic discard"),
    (
        "strict_source_routing_discard",
        "Strict source routing discard",
    ),
    (
        "loose_source_routing_discard",
        "Loose source routing discard",
    ),
    ("timestamp_discard", "Timestamp discard"),
    ("record_route_discard", "Record route discard"),
    ("security_discard", "Security discard"),
    ("stream_id_discard", "Stream ID discard"),
    ("unknown_option_discard", "Unknown option discard"),
    ("malformed_option_discard", "Malformed option discard"),
    (
        "mismatched_overlapping_tcp_segment_discard",
        "Mismatched overlapping TCP segment discard",
    ),
    ("tcp_handshake_discard", "TCP handshake discard"),
    ("tcp_syn_with_data_discard", "TCP SYN with data discard"),
    (
        "tcp_synack_with_data_discard",
        "TCP SYN-ACK with data discard",
    ),
    ("tcp_timestamp_strip", "TCP timestamp strip"),
    (
        "tcp_fast_open_and_data_strip",
        "TCP Fast Open and data strip",
    ),
    ("icmp_ping_zero_id_discard", "ICMP ping zero ID discard"),
    ("icmp_frag_discard", "ICMP fragment discard"),
    ("icmp_large_packet_discard", "ICMP large packet discard"),
    ("discard_icmp_embedded_error", "Discard ICMP embedded error"),
    ("suppress_icmp_timeexceeded", "Suppress ICMP time exceeded"),
    (
        "suppress_icmp_needfrag",
        "Suppress ICMP fragmentation needed",
    ),
];

#[track_caller]
fn everyday(world: &World, domain: &str, resource: &str) {
    let words = format!("{domain} network {resource}");
    let there = item(resource);
    let name = name(resource);
    let mut renamed = there.clone();
    renamed["name"] = "$other".into();
    let mut less = there.clone();
    less.as_object_mut()
        .map(|item| item.remove("not_known_to_scm"));

    let body = new(resource);
    world.expect(
        Expect::post(path(resource)).json(body.clone()),
        there.clone(),
    );
    let create = format!("{words} create --file - --output json");
    let created = world.run_with(&create, &body.to_string());
    assert_eq!(data(&created), there, "{words}");
    assert!(created.stderr_text().ends_with(NOT_LIVE), "{words}");

    world.expect(texas(&path(resource), "100", "0"), all(&there));
    let list = world.run(&format!("{words} list --folder Texas --output json"));
    assert_eq!(data(&list), json!([there]), "{words}");

    world.expect(one(resource), there.clone());
    let get = world.run(&format!("{words} get {} --output json", id(1)));
    assert_eq!(data(&get), there, "{words}");

    world.expect(named(&path(resource), name), there.clone());
    world.expect(one(resource), there.clone());
    world.expect(put(resource, &renamed), renamed.clone());
    let update = format!("{words} update {name} --folder Texas --name $other --output json");
    assert_eq!(data(&world.run(&update)), renamed, "{words}");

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
    let same = world.run(&format!("{words} update {} --name {name}", id(1)));
    assert_eq!(same.code(), Some(0), "{}", same.stderr_text());
}

#[test]
fn both_domains_manage_zones() {
    // A deletion signs in twice.
    let world = done(World::new(2 * 8));
    for domain in DOMAINS {
        everyday(&world, domain, ZONES);
    }
    world.done();
}

#[test]
fn firewalls_manage_zone_protection_profiles_and_interfaces() {
    let world = done(World::new((ALL.len() - 1) * 8));
    for resource in &ALL[1..] {
        everyday(&world, "firewalls", resource);
    }
    world.done();
}

#[test]
fn sase_names_the_command_of_firewalls() {
    let world = done(World::new(0));
    for resource in &ALL[1..] {
        for verb in ["list --folder Texas", "delete s3cret"] {
            let error = failure(&world.run(&format!("sase net {resource} {verb}")), 2);
            let says = format!("use `scm firewalls network {resource}`");
            assert!(error.contains(&says), "{error}");
        }
        for verb in ["", "list", "delete"] {
            let help = world.run(&format!("firewalls network {resource} {verb} --help"));
            assert!(!help.stdout_text().contains("scm sase"), "{help:?}");
        }
    }
    let error = failure(&world.run("sase network ethernet s3cret"), 2);
    assert!(!error.contains("scm firewalls network"), "{error}");
    for domain in DOMAINS {
        let help = world.run(&format!("{domain} network --help"));
        let help = help.stdout_text();
        let line = help.lines().find(|line| line.starts_with("Only `scm"));
        let line = line.unwrap_or_else(|| panic!("{help}"));
        assert!(line.contains("Only `scm firewalls network` has"), "{line}");
        for resource in &ALL[1..] {
            assert!(line.contains(&format!("`{resource}`")), "{line}");
        }
        assert!(!line.contains("`zones`"), "{line}");
    }
    world.done();
}

/// In YAML, which `export` writes unless told otherwise.
#[test]
fn an_export_that_is_imported_changes_nothing() {
    let world = done(World::new(2 * (ALL.len() + 4)));
    let mut others = vec![item(ZONES), item(LAYER3), item(VLAN), item(PROTECTION)];
    others[0]["network"] = json!({"tunnel": {}});
    for interface in &mut others[1..3] {
        interface["dhcp_client"] = json!({
            "enable": true, "create_default_route": false, "default_route_metric": 10,
            "send_hostname": {"enable": true, "hostname": "system-hostname"},
        });
        interface.as_object_mut().unwrap().remove("ip");
    }
    others[2].as_object_mut().unwrap().remove("vlan_tag");
    others[2]["vlan_object"] = "office".into();
    let red = json!({"alarm_rate": 1, "activate_rate": 2, "maximal_rate": 3});
    others[3]["flood"]["tcp_syn"] = json!({"enable": false, "red": red});
    let others = [ZONES, LAYER3, VLAN, PROTECTION].into_iter().zip(others);
    let items = ALL.into_iter().map(|resource| (resource, item(resource)));
    for (resource, there) in items.chain(others) {
        let words = format!("firewalls network {resource}");
        world.expect(texas(&path(resource), "200", "0"), all(&there));
        let export = world.run(&format!("{words} export --folder Texas"));
        assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
        assert!(!export.stdout_text().contains("[redacted]"), "{resource}");
        world.expect(texas(&path(resource), "200", "0"), all(&there));
        let import = format!("{words} import --file - --output json");
        let report = data(&world.run_with(&import, &export.stdout_text()));
        assert_eq!(report[0]["result"], "unchanged", "{report}");
    }
    world.done();
}

/// What a real tenant showed for objects: the item names a folder too, but the snippet is where it lives.
#[test]
fn an_item_of_a_snippet_is_changed_in_the_snippet() {
    let world = done(World::new(ALL.len()));
    for resource in ALL {
        let mut there = item(resource);
        there["snippet"] = "branches".into();
        let mut renamed = there.clone();
        renamed["name"] = "$other".into();
        let mut body = renamed.clone();
        body.as_object_mut().unwrap().remove("folder");
        world.expect(one(resource), there);
        world.expect(put(resource, &body), renamed);
        let words = format!(
            "firewalls network {resource} update {} --name $other",
            id(1)
        );
        let update = world.run(&words);
        assert_eq!(update.code(), Some(0), "{}", update.stderr_text());
    }
    world.done();
}

#[test]
fn an_item_of_the_vendor_is_not_changed_and_nothing_with_a_name_is_404() {
    let world = done(World::new(2 * ALL.len()));
    for resource in ALL {
        let mut there = item(resource);
        there.as_object_mut().unwrap().remove("folder");
        world.expect(one(resource), there);
        let words = format!("firewalls network {resource}");
        let update = world.run(&format!("{words} update {} --name $other", id(1)));
        failure(&update, 1);

        let answer = json!({"_errors": [{"code": "E1", "message": "not found"}]});
        world.expect_status(named(&path(resource), "$gone"), 404, answer);
        let get = world.run(&format!("{words} get $gone --folder Texas"));
        let error = failure(&get, 1);
        assert!(error.contains("there is no"), "{error}");
    }
    world.done();
}

#[test]
fn flags_make_each_kind() {
    let cases = [
        (
            ZONES,
            "--layer3 ethernet1/1 --layer3 $wan --zone-protection-profile strict --packet-buffer-protection true \
             --log-setting to-siem --enable-user-identification true --enable-device-identification false \
             --user-acl-include 192.0.2.0/24 --user-acl-exclude guests --device-acl-include printers \
             --device-acl-exclude phones",
            json!({
                "enable_user_identification": true, "enable_device_identification": false,
                "network": {
                    "layer3": ["ethernet1/1", "$wan"], "zone_protection_profile": "strict",
                    "enable_packet_buffer_protection": true, "log_setting": "to-siem",
                },
                "user_acl": {"include_list": ["192.0.2.0/24"], "exclude_list": ["guests"]},
                "device_acl": {"include_list": ["printers"], "exclude_list": ["phones"]},
            }),
        ),
        (ZONES, "", json!({})),
        (
            LAYER2,
            "--vlan-tag 100 --parent-interface $lan --comment Office",
            json!({"vlan_tag": "100", "parent_interface": "$lan", "comment": "Office"}),
        ),
        (
            LAYER3,
            "--tag 100 --parent-interface $lan --comment Office --mtu 1500 --management-profile ping",
            json!({
                "tag": 100, "parent_interface": "$lan", "comment": "Office", "mtu": 1500,
                "interface_management_profile": "ping",
            }),
        ),
        (
            LOOPBACK,
            "--default-value loopback.1 --comment Office --mtu 1500 --management-profile ping --ipv6-enabled true",
            json!({
                "default_value": "loopback.1", "comment": "Office", "mtu": 1500,
                "interface_management_profile": "ping", "ipv6": {"enabled": true},
            }),
        ),
        (
            TUNNEL,
            "--default-value tunnel.1 --comment Office --mtu 1500 --management-profile ping",
            json!({
                "default_value": "tunnel.1", "comment": "Office", "mtu": 1500,
                "interface_management_profile": "ping",
            }),
        ),
        (
            VLAN,
            "--default-value vlan.1 --vlan-tag 1 --comment Office --mtu 1500 --management-profile ping",
            json!({
                "default_value": "vlan.1", "vlan_tag": "1", "comment": "Office", "mtu": 1500,
                "interface_management_profile": "ping",
            }),
        ),
    ];
    let world = done(World::new(cases.len()));
    for (resource, flags, mut body) in cases {
        body["name"] = "$new".into();
        body["folder"] = "Texas".into();
        let mut there = body.clone();
        there["id"] = id(1).into();
        world.expect(Expect::post(path(resource)).json(body), there.clone());
        let create = format!("firewalls net {resource} create --name $new --folder Texas {flags}");
        assert_eq!(
            data(&world.run(&format!("{create} --output json"))),
            there,
            "{resource}"
        );
    }
    world.done();
}

#[test]
fn a_zone_protection_profile_has_a_flag_for_each_simple_field() {
    let world = done(World::new(2));
    let mut flags = String::from(
        "--description Strict --reject-non-syn-tcp no --asymmetric-path drop --mptcp-option-strip global",
    );
    let mut body = json!({
        "name": "strict", "folder": "Texas", "description": "Strict", "reject_non_syn_tcp": "no",
        "asymmetric_path": "drop", "mptcp_option_strip": "global",
    });
    for (index, (field, _)) in SWITCHES.iter().enumerate() {
        let value = index % 2 == 0;
        body[*field] = value.into();
        flags = format!("{flags} --{} {value}", field.replace('_', "-"));
    }
    let mut there = body.clone();
    there["id"] = id(1).into();
    world.expect(Expect::post(path(PROTECTION)).json(body), there.clone());
    let create =
        format!("firewalls network {PROTECTION} create --name strict --folder Texas {flags}");
    let created = data(&world.run(&format!("{create} --output json")));
    assert_eq!(created, there);

    world.expect(one(PROTECTION), there);
    let get = world.run(&format!(
        "firewalls network {PROTECTION} get {} --output pretty",
        id(1)
    ));
    for (_, heading) in SWITCHES {
        assert!(get.stdout_text().contains(heading), "{heading}: {get:?}");
    }
    world.done();
}

/// In a file, `no` is a text and not `false`, because the vendor has these words.
#[test]
fn a_yaml_file_can_say_yes_and_no() {
    let world = done(World::new(1));
    let file = "name: strict\nfolder: Texas\nreject_non_syn_tcp: yes\nmptcp_option_strip: no\n";
    let body = json!({
        "name": "strict", "folder": "Texas", "reject_non_syn_tcp": "yes", "mptcp_option_strip": "no",
    });
    let mut there = body.clone();
    there["id"] = id(1).into();
    world.expect(Expect::post(path(PROTECTION)).json(body), there.clone());
    let create = format!("firewalls network {PROTECTION} create --file - --output json");
    assert_eq!(data(&world.run_with(&create, file)), there);
    world.done();
}

/// What the zone loses can have no zone then, and so no rule that lets its traffic pass.
#[test]
fn a_zone_has_one_kind_and_says_which_interfaces_leave_it() {
    let world = done(World::new(9));
    let there = item(ZONES);
    let with = |kind: &str, value: Value| {
        let mut zone = there.clone();
        let network = zone["network"].as_object_mut().unwrap();
        network.remove("layer3");
        network.insert(kind.into(), value);
        zone
    };
    let update = format!("firewalls network {ZONES} update {} --output json", id(1));
    let gone = "this takes `ethernet1/1` and `$wan` out of `network.layer3`, which can cut off their traffic once it is \
                pushed";
    for (flag, kind) in [
        ("--layer2", "layer2"),
        ("--virtual-wire", "virtual_wire"),
        ("--tap", "tap"),
        ("--external", "external"),
    ] {
        let changed = with(kind, json!(["ethernet1/1"]));
        world.expect(one(ZONES), there.clone());
        world.expect(put(ZONES, &changed), changed.clone());
        let run = world.run(&format!("{update} {flag} ethernet1/1"));
        assert_eq!(data(&run), changed);
        assert!(run.stderr_text().contains(gone), "{}", run.stderr_text());
    }

    // A flag has the whole list.
    let changed = with("layer3", json!(["ethernet1/1", "ethernet1/2"]));
    world.expect(one(ZONES), there.clone());
    let less = world.run(&format!(
        "{update} --layer3 ethernet1/1 --layer3 ethernet1/2 --dry-run"
    ));
    assert_eq!(data(&less), changed);
    let says = "this takes `$wan` out of `network.layer3`, which can cut off its traffic once it is pushed";
    assert!(less.stderr_text().contains(says), "{}", less.stderr_text());

    let tunnel = with("tunnel", json!({}));
    let file = json!([{"name": "office", "folder": "Texas", "network": {"tunnel": {}}}]);
    world.expect(texas(&path(ZONES), "200", "0"), all(&there));
    world.expect(one(ZONES), there.clone());
    world.expect(put(ZONES, &tunnel), tunnel.clone());
    let import = format!("firewalls network {ZONES} import --file - --output json");
    let report = data(&world.run_with(&import, &file.to_string()));
    assert_eq!(report[0]["result"], "updated", "{report}");
    assert!(report.to_string().contains(gone), "{report}");

    world.expect(one(ZONES), tunnel);
    world.expect(put(ZONES, &there), there.clone());
    let back = world.run(&format!("{update} --layer3 ethernet1/1 --layer3 $wan"));
    assert_eq!(data(&back), there);
    assert!(
        !back.stderr_text().contains("cut off"),
        "{}",
        back.stderr_text()
    );

    // Another field takes nothing out.
    let mut other = there.clone();
    other["network"]["log_setting"] = "other".into();
    world.expect(one(ZONES), there);
    world.expect(put(ZONES, &other), other.clone());
    let run = world.run(&format!("{update} --log-setting other"));
    assert_eq!(data(&run), other);
    assert!(
        !run.stderr_text().contains("cut off"),
        "{}",
        run.stderr_text()
    );
    // What only the service knows can stay in a file, and nothing else is new there.
    let mut wrong = item(ZONES);
    wrong["network"]["layer_3"] = json!(["ethernet1/1"]);
    world.expect(one(ZONES), item(ZONES));
    let replace = format!("firewalls network {ZONES} replace {} --file -", id(1));
    let error = failure(&world.run_with(&replace, &wrong.to_string()), 1);
    assert!(error.contains("`network.layer_3` is not known"), "{error}");
    world.done();
}

#[test]
fn one_form_of_an_interface_takes_the_place_of_the_other() {
    let world = done(World::new(11));
    let mut there = item(VLAN);
    there.as_object_mut().unwrap().remove("vlan_tag");
    there["vlan_object"] = "office".into();
    let mut changed = item(VLAN);
    changed["vlan_tag"] = "7".into();
    world.expect(one(VLAN), there);
    world.expect(put(VLAN, &changed), changed.clone());
    let update = format!(
        "firewalls network {VLAN} update {} --vlan-tag 7 --output json",
        id(1)
    );
    let updated = world.run(&update);
    assert_eq!(data(&updated), changed);
    let says = "`vlan_tag` takes the place of `vlan_object`";
    assert!(updated.stderr_text().contains(says), "{updated:?}");

    let import = |resource: &str, there: Value, changed: Value, file: Value, detail: &str| {
        let import = format!("firewalls network {resource} import --file - --output json");
        for (flag, result) in [(" --dry-run", "would update"), ("", "updated")] {
            world.expect(texas(&path(resource), "200", "0"), all(&there));
            world.expect(one(resource), there.clone());
            if flag.is_empty() {
                world.expect(put(resource, &changed), changed.clone());
            }
            let run = world.run_with(&format!("{import}{flag}"), &file.to_string());
            let report = data(&run);
            assert_eq!(report[0]["result"], result, "{report}");
            assert_eq!(report[0]["detail"], detail, "{report}");
        }
    };
    for (resource, detail) in [
        (
            LAYER3,
            "`dhcp_client` takes the place of `ip`, which had `192.0.2.1/24`, `$office`",
        ),
        (
            VLAN,
            "`dhcp_client` takes the place of `ip`, which had `192.0.2.1/24`",
        ),
    ] {
        let there = item(resource);
        let mut changed = there.clone();
        changed.as_object_mut().unwrap().remove("ip");
        changed["dhcp_client"] = json!({"enable": true});
        let file = json!([{"name": "$office", "folder": "Texas", "dhcp_client": {"enable": true}}]);
        import(resource, there, changed, file, detail);
    }
    for (resource, detail) in [
        (LAYER3, "this takes `192.0.2.1/24`, `$office` out of `ip`"),
        (VLAN, "this takes `192.0.2.1/24` out of `ip`"),
    ] {
        let there = item(resource);
        let mut changed = there.clone();
        changed["ip"] = json!([{"name": "192.0.2.2/24"}]);
        let file = json!([{"name": "$office", "folder": "Texas", "ip": changed["ip"]}]);
        import(resource, there, changed, file, detail);
    }

    let there = item(PROTECTION);
    let red = json!({"alarm_rate": 1, "activate_rate": 2, "maximal_rate": 3});
    let mut changed = there.clone();
    changed["flood"]["tcp_syn"] = json!({"enable": true, "red": red});
    let file = json!([{"name": "office", "folder": "Texas", "flood": {"tcp_syn": {"red": red}}}]);
    let detail = "`flood.tcp_syn.red` takes the place of `flood.tcp_syn.syn_cookies`";
    import(PROTECTION, there, changed, file, detail);
    world.done();
}

#[test]
fn an_action_of_a_scan_that_only_the_service_knows_can_stay() {
    let world = done(World::new(2));
    let mut there = item(PROTECTION);
    there["scan"][0]["action"] = json!({"later": {}});
    let mut changed = there.clone();
    changed["scan"][0]["threshold"] = 7.into();
    world.expect(one(PROTECTION), there.clone());
    world.expect(put(PROTECTION, &changed), changed.clone());
    let replace = format!(
        "firewalls network {PROTECTION} replace {} --file - --output json",
        id(1)
    );
    assert_eq!(
        data(&world.run_with(&replace, &changed.to_string())),
        changed
    );

    // Not in another entry.
    changed["scan"][1]["action"] = json!({"later": {}});
    world.expect(one(PROTECTION), there);
    let error = failure(&world.run_with(&replace, &changed.to_string()), 1);
    assert!(
        error.contains("`scan.*.action.later` is not known"),
        "{error}"
    );
    world.done();
}

#[test]
fn what_is_missing_twice_or_misspelled_is_refused_before_anything_is_sent() {
    let world = done(World::new(0));
    let with = |resource, at: &str, value: Value| {
        let mut item = new(resource);
        let (object, key) = at.rsplit_once('/').unwrap();
        item.pointer_mut(object).unwrap()[key] = value;
        item
    };
    let mut untagged = item(LAYER2);
    untagged.as_object_mut().unwrap().remove("vlan_tag");
    let rates = json!({"alarm_rate": 1, "activate_rate": 2, "maximal_rate": 3});
    let two_actions = json!([{"name": "8001", "action": {"allow": {}, "alert": {}}}]);
    let misspelled = json!([{"name": "8001", "action": {"blok": {}}}]);
    let misspelled_too = json!([{"name": "8001", "action": {"alert": {}, "block-ip": {}}}]);
    let two_addresses =
        json!([{"name": "one"}, {"name": "both", "ipv4": "192.0.2.1", "ipv6": "::1"}]);
    for (resource, file, says) in [
        (
            ZONES,
            with(ZONES, "/network/tap", json!([])),
            "at most one of `network.layer3`",
        ),
        (
            ZONES,
            with(ZONES, "/network/layer_3", json!([])),
            "`network.layer_3` is not known",
        ),
        (LAYER2, untagged, "`vlan_tag` is required"),
        (
            LAYER2,
            with(LAYER2, "/vlan_tag", json!(100)),
            "`vlan_tag` must be text",
        ),
        (
            LAYER3,
            with(LAYER3, "/tag", json!("100")),
            "`tag` must be a whole number",
        ),
        (
            LAYER3,
            with(LAYER3, "/dhcp_client", json!({})),
            "at most one of `ip`, `dhcp_client`",
        ),
        (
            VLAN,
            with(VLAN, "/dhcp_client", json!({})),
            "at most one of `ip`, `dhcp_client`",
        ),
        (
            VLAN,
            with(VLAN, "/vlan_object", json!("x")),
            "at most one of `vlan_tag`, `vlan_object`",
        ),
        (
            PROTECTION,
            with(PROTECTION, "/flood/tcp_syn/red", rates),
            "at most one of `flood.tcp_syn.red`, `flood.tcp_syn.syn_cookies`",
        ),
        (
            PROTECTION,
            with(PROTECTION, "/scan", two_actions),
            "`scan.*.action` needs at most one of `allow`, `alert`, `block`, `block_ip`",
        ),
        (
            PROTECTION,
            with(PROTECTION, "/scan", misspelled),
            "`scan.*.action.blok` is not known",
        ),
        (
            PROTECTION,
            with(PROTECTION, "/scan", misspelled_too),
            "`scan.*.action.block-ip` is not known",
        ),
        (
            PROTECTION,
            with(PROTECTION, "/scan_white_list", two_addresses),
            "`scan_white_list.*` needs at most one of `ipv4`, `ipv6`",
        ),
    ] {
        let create = format!("firewalls network {resource} create --file - --dry-run");
        let error = failure(&world.run_with(&create, &sent(&file).to_string()), 1);
        assert!(error.contains(says), "{error}");
    }
    for (words, says) in [
        (
            "zones update x --folder Texas --layer3 a --layer2 b",
            "--layer3",
        ),
        ("zones update x --folder Texas --layer3 a,b", "comma"),
        (
            "zones update x --folder Texas --user-acl-include a,b",
            "comma",
        ),
        (
            "layer2-subinterfaces create --name $x --folder Texas",
            "--vlan-tag",
        ),
        (
            "zone-protection-profiles create --name x --folder Texas --asymmetric-path maybe",
            "--asymmetric-path",
        ),
    ] {
        let error = failure(&world.run(&format!("firewalls network {words}")), 2);
        assert!(error.contains(says), "{words}: {error}");
    }
    world.done();
}

/// Without single quotes, a shell makes `-one` of `$lo-one`, and that would be the name.
#[test]
fn a_new_name_of_a_loopback_interface_needs_the_dollar_sign() {
    let world = done(World::new(2));
    let says = "the name of a loopback interface begins with `$`; in a shell, put it in single quotes, as in `'$lan'`";
    let words = format!("firewalls network {LOOPBACK}");
    let create = world.run(&format!("{words} create --name one --folder Texas"));
    assert!(failure(&create, 1).contains(says), "{create:?}");
    world.expect(one(LOOPBACK), item(LOOPBACK));
    let rename = world.run(&format!("{words} update {} --name one", id(1)));
    assert!(failure(&rename, 1).contains(says), "{rename:?}");

    // One that the service has can stay.
    let mut there = item(LOOPBACK);
    there["name"] = "loopback.1".into();
    let mut changed = there.clone();
    changed["mtu"] = 1300.into();
    world.expect(one(LOOPBACK), there);
    world.expect(put(LOOPBACK, &changed), changed.clone());
    let update = world.run(&format!(
        "{words} update {} --mtu 1300 --output json",
        id(1)
    ));
    assert_eq!(data(&update), changed);
    world.done();
}

fn with_ddns(resource: &str) -> Value {
    let mut item = item(resource);
    item["ddns_config"] = json!({
        "ddns_enabled": true, "ddns_vendor": "example", "ddns_update_interval": 1, "ddns_cert_profile": "ca",
        "ddns_hostname": "office.example.com", "ddns_ip": "192.0.2.1", "ddns_vendor_config": SECRET,
    });
    item
}

#[track_caller]
fn hides(run: &Run) {
    let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
    assert!(!shown.contains(SECRET), "{shown}");
}

/// Nobody knows what is in it, so it counts as a secret (D4 in docs/configuration/areas/network.md).
#[test]
fn the_settings_of_a_ddns_vendor_are_hidden_and_given_again() {
    let world = done(World::new(2 * 10));
    for resource in [LAYER3, VLAN] {
        let words = format!("firewalls network {resource}");
        let there = with_ddns(resource);
        let mut hidden = there.clone();
        hidden["ddns_config"]["ddns_vendor_config"] = "[redacted]".into();

        world.expect(
            Expect::post(path(resource)).json(sent(&there)),
            there.clone(),
        );
        let create = format!("{words} create --file - --output json");
        let created = world.run_with(&create, &sent(&there).to_string());
        assert_eq!(data(&created), hidden);
        hides(&created);
        for output in ["json", "pretty"] {
            world.expect(one(resource), there.clone());
            hides(&world.run(&format!("{words} get {} --output {output}", id(1))));
        }

        // Not without it, whether or not the service shows it.
        let mut bare = there.clone();
        let ddns = bare["ddns_config"].as_object_mut().unwrap();
        ddns.remove("ddns_vendor_config");
        for now in [&there, &bare] {
            world.expect(one(resource), now.clone());
            let update = world.run(&format!("{words} update {} --mtu 1300", id(1)));
            let error = failure(&update, 1);
            assert!(
                error.contains("would lose `ddns_config.ddns_vendor_config`"),
                "{error}"
            );
            hides(&update);
        }

        let mut changed = there.clone();
        changed["mtu"] = 1300.into();
        world.expect(one(resource), there.clone());
        world.expect(put(resource, &changed), changed.clone());
        let replace = format!("{words} replace {} --file - --output json", id(1));
        let replaced = world.run_with(&replace, &changed.to_string());
        assert_eq!(data(&replaced)["mtu"], 1300);
        hides(&replaced);

        // Dynamic DNS goes only if the file says so.
        let mut without = item(resource);
        for now in [&there, &bare] {
            world.expect(one(resource), now.clone());
            let lost = world.run_with(&replace, &without.to_string());
            let error = failure(&lost, 1);
            assert!(error.contains("would lose `ddns_config`"), "{error}");
            hides(&lost);
        }
        without["ddns_config"] = Value::Null;
        world.expect(one(resource), there.clone());
        world.expect(put(resource, &without), item(resource));
        let gone = world.run_with(&replace, &without.to_string());
        assert_eq!(data(&gone), item(resource));

        world.expect(texas(&path(resource), "200", "0"), all(&bare));
        let import = format!("{words} import --file - --output json");
        let same = world.run_with(&import, &json!([bare]).to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged");
        let new = world.run_with(&create, &sent(&bare).to_string());
        let error = failure(&new, 1);
        assert!(error.contains("ddns_config.ddns_vendor_config"), "{error}");
    }
    world.done();
}

/// The SDK cannot read one, and its own error does not say why.
#[test]
fn an_item_that_the_sdk_cannot_read_makes_the_list_fail_with_the_cause() {
    let world = done(World::new(ALL.len() + 1));
    let fails = |resource: &str, items: &[Value], says: &str| {
        let list = page(0, items, items.len());
        world.expect(texas(&path(resource), "100", "0"), list);
        let list = world.run(&format!("firewalls network {resource} list --folder Texas"));
        let error = failure(&list, 1);
        assert!(error.contains(says), "{error}");
    };
    for resource in ALL {
        let items = [item(resource), sent(&item(resource))];
        fails(resource, &items, "without an ID");
    }
    let mut untagged = item(LAYER2);
    untagged.as_object_mut().unwrap().remove("vlan_tag");
    fails(LAYER2, &[untagged], "without `vlan_tag`");
    world.done();
}

#[test]
fn a_deletion_says_that_traffic_can_be_cut_off() {
    let world = done(World::new(ALL.len() - 1));
    for resource in ALL.into_iter().filter(|resource| *resource != PROTECTION) {
        world.expect(one(resource), item(resource));
        let words = format!("firewalls network {resource} delete {} --dry-run", id(1));
        let run = world.run(&words);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let says = run.stderr_text().into_owned();
        assert!(says.contains("cut off"), "{says}");
    }
    world.done();
}

#[test]
fn help_says_what_nobody_tried_what_needs_quotes_and_what_can_be_cut_off() {
    let world = done(World::new(0));
    let help = |words: &str| {
        let help = world.run(&format!("firewalls network {words} --help"));
        // Lines end where the terminal does.
        let words = help.stdout_text();
        words.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    for resource in ALL {
        let tried = match resource {
            ZONES => "a zone with nothing but a name was made and deleted",
            _ => ONLY_LISTED,
        };
        assert!(help(resource).contains(tried), "{resource}");
        for verb in ["update", "replace", "import"] {
            let help = help(&format!("{resource} {verb}"));
            assert_eq!(help.matches("can cut off").count(), 1, "{verb}: {help}");
        }
    }
    for resource in INTERFACES {
        for verb in ["", "list", "create", "update", "delete"] {
            let help = help(&format!("{resource} {verb}"));
            assert!(
                help.contains("single quotes, as in"),
                "{resource} {verb}: {help}"
            );
        }
    }
    for resource in [LAYER3, VLAN] {
        let help = help(&format!("{resource} update"));
        let says = "`update` refuses an interface with dynamic DNS";
        assert!(help.contains(says), "{help}");
    }
    for verb in ["create", "update"] {
        let help = help(&format!("{ZONES} {verb}"));
        assert_eq!(
            help.contains("a NAT rule with such a zone"),
            verb == "create",
            "{help}"
        );
        assert!(help.contains("`--layer3 '$wan'`"), "{verb}: {help}");
    }
    world.done();
}
