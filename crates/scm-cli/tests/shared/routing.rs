//! What only `firewalls network` has for routing: BGP profiles, lists and maps, and logical routers. Nobody has seen
//! a real one, so the items here come from the vendor's specification and from the types of the SDK.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::{NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const FAMILIES: &str = "bgp-address-family-profiles";
const FILTERING: &str = "bgp-filtering-profiles";
const REDISTRIBUTION: &str = "bgp-redistribution-profiles";
const ACCESS: &str = "route-access-lists";
/// Those on which the vendor and the SDK agree.
const WHOLE: [&str; 4] = [FAMILIES, FILTERING, REDISTRIBUTION, ACCESS];

const MAPS: &str = "bgp-route-maps";
const MAP_REDISTRIBUTIONS: &str = "bgp-route-map-redistributions";
const PREFIXES: &str = "route-prefix-lists";
const ROUTERS: &str = "logical-routers";
/// Those of decision C8, which nothing creates or changes yet.
const HELD_BACK: [&str; 4] = [MAPS, MAP_REDISTRIBUTIONS, PREFIXES, ROUTERS];

const ONLY_LISTED: &str = "With a real tenant, only lists were read so far with scm, and many of them were empty. Nobody has tried \
     anything else with scm yet, such as a deletion.";

const TRIED: &str = "On 2026-12-26, every command here worked with one real tenant in a snippet, though not with every flag.";

fn path(resource: &str) -> String {
    format!("/config/network/v1/{resource}")
}

/// The request for a list in the folder Texas. That of these two has no `limit` and no `offset`, with which a real
/// tenant answered HTTP 500.
fn listed(resource: &str, limit: &str) -> Expect {
    match resource {
        ACCESS | PREFIXES => Expect::get(path(resource)).query("folder", "Texas"),
        _ => texas(&path(resource), limit, "0"),
    }
}

/// The answer to it. Those two are a bare list.
fn answer(resource: &str, items: &[Value]) -> Value {
    match resource {
        ACCESS | PREFIXES => json!(items),
        _ => page(0, items, items.len()),
    }
}

fn one(resource: &str) -> Expect {
    Expect::get(format!("{}/{}", path(resource), id(1)))
}

fn put(resource: &str, item: &Value) -> Expect {
    Expect::put(format!("{}/{}", path(resource), id(1))).json(sent(item))
}

/// An item of each, with something that nobody knows. The names and types are those that the SDK can read.
fn item(resource: &str) -> Value {
    let mut item = match resource {
        FAMILIES => json!({"ipv4": {
            "unicast": {
                "enable": true, "soft_reconfig_with_stored_info": false,
                "add_path": {"tx_all_paths": true, "tx_bestpath_per_AS": false},
                "as_override": false, "route_reflector_client": true,
                "default_originate": true, "default_originate_map": "defaults",
                "allowas_in": {"occurrence": 3},
                "maximum_prefix": {"num_prefixes": 1000, "threshold": 80, "action": {"restart": {"interval": 5}}},
                "next_hop": {"self": {}}, "remove_private_AS": {"all": {}}, "send_community": {"both": {}},
                "orf": {"orf_prefix_list": "both"}, "later": 1,
            },
            "multicast": {
                "allowas_in": {"origin": {}}, "maximum_prefix": {"action": {"warning_only": {}}},
                "next_hop": {"self_force": {}}, "remove_private_AS": {"replace_AS": {}},
                "send_community": {"large": {}},
            },
        }}),
        FILTERING => json!({"description": "at the edge", "ipv4": {
            "unicast": {
                "filter_list": {"inbound": "paths-in", "outbound": "paths-out"},
                "inbound_network_filters": {"prefix_list": "nets-in"},
                "outbound_network_filters": {"distribute_list": "nets-out"},
                "route_maps": {"inbound": "map-in", "outbound": "map-out"},
                "conditional_advertisement": {
                    "exist": {"advertise_map": "a", "exist_map": "b"},
                    "non_exist": {"advertise_map": "c", "non_exist_map": "d"},
                },
                "unsuppress_map": "map-more", "later": 1,
            },
            "multicast": {"inherit": true},
        }}),
        REDISTRIBUTION => json!({"ipv4": {"unicast": {
            "static": {"enable": true, "metric": 10, "route_map": "statics"},
            "ospf": {"enable": false}, "connected": {"enable": true, "later": 1},
        }}}),
        ACCESS => json!({"description": "at the edge", "type": {"ipv4": {"ipv4_entry": [
            {
                "name": 10, "action": "permit",
                "source_address": {"address": "192.0.2.0", "wildcard": "0.0.0.255"},
                "destination_address": {"address": "198.51.100.1"},
            },
            {"name": 20, "action": "deny", "source_address": {"entry": {"address": "192.0.2.0"}}, "later": 1},
        ]}}}),
        MAPS => json!({"description": "at the edge", "route_map": [{
            "name": 10, "action": "permit", "description": "first",
            "match": {"origin": "igp", "tag": 7, "ipv4": {"address": "nets"}},
            "set": {"aspath_prepend": "65001", "metric": {"action": "add", "value": 5}},
        }]}),
        MAP_REDISTRIBUTIONS => json!({
            "description": "at the edge",
            "bgp": {"ospf": {"route_map": [{"name": 10, "action": "permit", "match": {"metric": 3}}]}},
            "ospf": {"rib": {"route_map": [{"name": 20, "action": "deny"}]}},
        }),
        // The SDK has the first, and the vendor's specification the second.
        PREFIXES => json!({
            "description": "at the edge",
            "ipv4": {"ipv4_entry": [{"name": 10, "action": "permit", "prefix": {"network": "any"}}]},
            "type": {"ipv4": {"ipv4_entry": [{
                "name": 20, "action": "deny",
                "prefix": {"entry": {"network": "192.0.2.0/24", "less_than_or_equal": 28}},
            }]}},
        }),
        _ => json!({
            "description": "at the edge", "routing_stack": "advanced", "override": false,
            "vrf": [{
                "name": "default", "interface": ["$inside"], "failure_condition": "any",
                "bgp": {
                    "enable": true, "local_as": "65001",
                    "peer_group": [{
                        "name": "edge", "connection_options": {"authentication": "bgp-sign-in"},
                        "peer": [{"name": "one", "connection_options": {"authentication": "peer-sign-in"}}],
                    }],
                },
                "rip": {"auth_profile": "rip-sign-in", "interface": [{"name": "a", "authentication": "rip-other"}]},
                "ospf": {"area": [{"name": "0.0.0.0", "authentication": "area-sign-in"}]},
                "routing_table": {"ip": {"static_route": [
                    {"name": "out", "destination": "0.0.0.0/0", "nexthop": {"ip_address": "192.0.2.1"}},
                ]}},
            }],
        }),
    };
    item["id"] = id(1).into();
    item["name"] = "edge".into();
    item["folder"] = "Texas".into();
    item["not_known_to_scm"] = json!({"deep": [1]});
    item
}

#[test]
fn firewalls_manages_what_nobody_disputes() {
    // A deletion signs in twice.
    let world = done(World::new(4 * 8));
    for resource in WHOLE {
        let words = format!("firewalls network {resource}");
        let there = item(resource);
        let mut renamed = there.clone();
        renamed["name"] = "other".into();
        let mut less = there.clone();
        less.as_object_mut().unwrap().remove("not_known_to_scm");

        let new = Expect::post(path(resource)).json(sent(&there));
        world.expect(new, there.clone());
        let create = format!("{words} create --file - --output json");
        let created = world.run_with(&create, &sent(&there).to_string());
        assert_eq!(data(&created), there, "{words}");
        assert!(created.stderr_text().ends_with(NOT_LIVE), "{words}");

        let list = answer(resource, std::slice::from_ref(&there));
        world.expect(listed(resource, "100"), list);
        let list = world.run(&format!("{words} list --folder Texas --output json"));
        assert_eq!(data(&list), json!([there]), "{words}");

        world.expect(one(resource), there.clone());
        let get = world.run(&format!("{words} get {} --output json", id(1)));
        assert_eq!(data(&get), there, "{words}");

        world.expect(listed(resource, "200").query("name", "edge"), there.clone());
        world.expect(one(resource), there.clone());
        world.expect(put(resource, &renamed), renamed.clone());
        let update = "update edge --folder Texas --name other --output json";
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
        let same = world.run(&format!("{words} update {} --name edge", id(1)));
        assert_eq!(same.code(), Some(0), "{}", same.stderr_text());
    }
    world.done();
}

#[test]
fn an_export_that_is_imported_changes_nothing() {
    let world = done(World::new(2 * 4));
    for resource in WHOLE {
        let words = format!("firewalls network {resource}");
        let list = || answer(resource, &[item(resource)]);
        world.expect(listed(resource, "200"), list());
        let export = world.run(&format!("{words} export --folder Texas"));
        assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
        assert!(!export.stdout_text().contains("[redacted]"), "{resource}");
        world.expect(listed(resource, "200"), list());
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
    for resource in WHOLE {
        let mut there = item(resource);
        there["snippet"] = "branches".into();
        let mut renamed = there.clone();
        renamed["name"] = "other".into();
        let mut body = renamed.clone();
        body.as_object_mut().unwrap().remove("folder");
        world.expect(one(resource), there);
        world.expect(put(resource, &body), renamed);
        let update = format!("firewalls net {resource} update {} --name other", id(1));
        let update = world.run(&update);
        assert_eq!(update.code(), Some(0), "{}", update.stderr_text());
    }
    world.done();
}

/// Imports a file with only `ipv4` over `there`, and expects `changed`.
fn import(world: &World, resource: &str, there: &Value, ipv4: &Value, changed: &Value) -> Value {
    let all = answer(resource, std::slice::from_ref(there));
    world.expect(listed(resource, "200"), all);
    world.expect(one(resource), there.clone());
    world.expect(put(resource, changed), changed.clone());
    let file = json!([{"name": "edge", "folder": "Texas", "ipv4": ipv4}]);
    let import = format!("firewalls network {resource} import --file - --output json");
    let report = data(&world.run_with(&import, &file.to_string()));
    assert_eq!(report[0]["result"], "updated", "{report}");
    report
}

/// An empty object stands for each of these, so the old one would stay beside the new one.
#[test]
fn an_import_with_another_kind_leaves_nothing_of_the_old_one() {
    let world = done(World::new(2));
    for (family, other) in [("unicast", "multicast"), ("multicast", "unicast")] {
        let there = item(FAMILIES);
        let mut changed = there.clone();
        let mut given = json!({});
        for kind in [
            "allowas_in",
            "next_hop",
            "remove_private_AS",
            "send_community",
        ] {
            let new = there["ipv4"][other][kind].clone();
            given[kind] = new.clone();
            changed["ipv4"][family][kind] = new;
        }
        let action = there["ipv4"][other]["maximum_prefix"]["action"].clone();
        given["maximum_prefix"] = json!({"action": action});
        changed["ipv4"][family]["maximum_prefix"]["action"] = action;
        import(&world, FAMILIES, &there, &json!({family: given}), &changed);
    }
    world.done();
}

#[test]
fn filters_for_multicast_are_inherited_or_its_own() {
    let world = done(World::new(4));
    let inherits = item(FILTERING);
    let mut own = inherits.clone();
    own["ipv4"]["multicast"] = json!({"route_maps": {"inbound": "map-in"}, "later": 1});
    let mut without_later = own.clone();
    without_later["ipv4"]["multicast"]
        .as_object_mut()
        .unwrap()
        .remove("later");
    let maps = json!({"multicast": {"route_maps": {"inbound": "map-in"}}});
    import(&world, FILTERING, &inherits, &maps, &without_later);
    let inherit = json!({"multicast": {"inherit": true}});
    let report = import(&world, FILTERING, &own, &inherit, &inherits);
    let says = "multicast now inherits the filters of unicast, and its own are gone";
    assert!(report.to_string().contains(says), "{report}");

    // A part that the file does not name stays, as everywhere.
    let mut more = own.clone();
    more["ipv4"]["multicast"]["unsuppress_map"] = "map-more".into();
    let given = json!({"multicast": {"unsuppress_map": "map-more"}});
    import(&world, FILTERING, &own, &given, &more);

    let mut both = item(FILTERING);
    both["ipv4"]["multicast"]["unsuppress_map"] = "map-more".into();
    let create = format!("firewalls network {FILTERING} create --file - --dry-run");
    let error = failure(&world.run_with(&create, &sent(&both).to_string()), 1);
    let says = "`ipv4.multicast` needs `inherit` or filters of its own, not both";
    assert!(error.contains(says), "{error}");
    // Unless the service has it already.
    let mut renamed = both.clone();
    renamed["name"] = "other".into();
    world.expect(one(FILTERING), both);
    world.expect(put(FILTERING, &renamed), renamed.clone());
    let replace = format!("firewalls network {FILTERING} replace {} --file -", id(1));
    let run = world.run_with(&format!("{replace} --output json"), &renamed.to_string());
    assert_eq!(data(&run), renamed);
    world.done();
}

#[test]
fn flags_set_the_filters_for_unicast_and_the_description() {
    let world = done(World::new(3));
    let body = json!({"name": "edge", "folder": "Texas", "ipv4": {"unicast": {
        "route_maps": {"inbound": "a", "outbound": "b"}, "filter_list": {"inbound": "e", "outbound": "f"},
        "inbound_network_filters": {"prefix_list": "c"}, "outbound_network_filters": {"prefix_list": "d"},
        "unsuppress_map": "g",
    }}});
    let mut there = body.clone();
    there["id"] = id(1).into();
    world.expect(
        Expect::post(path(FILTERING)).json(body.clone()),
        there.clone(),
    );
    let created = world.run(&format!(
        "firewalls network {FILTERING} create --name edge --folder Texas --inbound-route-map a --outbound-route-map b \
         --inbound-prefix-list c --outbound-prefix-list d --inbound-filter-list e --outbound-filter-list f \
         --unsuppress-map g --output json"
    ));
    assert_eq!(data(&created), there);

    let there = item(FILTERING);
    let mut changed = there.clone();
    changed["ipv4"]["unicast"]["route_maps"]["inbound"] = "other".into();
    world.expect(one(FILTERING), there);
    world.expect(put(FILTERING, &changed), changed.clone());
    let update = format!("firewalls network {FILTERING} update {}", id(1));
    let updated = world.run(&format!("{update} --inbound-route-map other --output json"));
    assert_eq!(data(&updated), changed);
    let help = world.run(&format!("firewalls network {FILTERING} update --help"));
    let help = help.stdout_text();
    assert!(help.contains("only for IPv4 unicast"), "{help}");

    let there = item(ACCESS);
    let mut changed = there.clone();
    changed["description"] = "inside".into();
    world.expect(one(ACCESS), there);
    world.expect(put(ACCESS, &changed), changed.clone());
    let update = format!("firewalls network {ACCESS} update {}", id(1));
    let updated = world.run(&format!("{update} --description inside --output json"));
    assert_eq!(data(&updated), changed);
    world.done();
}

#[test]
fn what_is_missing_twice_or_not_known_is_refused_before_anything_is_sent() {
    let world = done(World::new(0));
    let with = |at: &str, value: Value| {
        let mut other = item(FAMILIES);
        *other.pointer_mut(at).unwrap() = value;
        other
    };
    let mut bare = item(REDISTRIBUTION);
    bare.as_object_mut().unwrap().remove("ipv4");
    for (resource, file, says) in [
        (
            FAMILIES,
            with(
                "/ipv4/unicast/next_hop",
                json!({"self": {}, "self_force": {}}),
            ),
            "at most one of `ipv4.unicast.next_hop.self`, `ipv4.unicast.next_hop.self_force`",
        ),
        (
            FAMILIES,
            with("/ipv4/multicast/send_community", json!({"some": {}})),
            "`ipv4.multicast.send_community.some` is not known",
        ),
        (REDISTRIBUTION, bare, "`ipv4` is required"),
    ] {
        let create = format!("firewalls network {resource} create --file - --dry-run");
        let error = failure(&world.run_with(&create, &sent(&file).to_string()), 1);
        assert!(error.contains(says), "{error}");
    }
    let create = format!("firewalls network {REDISTRIBUTION} create --name x --folder Texas");
    assert!(failure(&world.run(&create), 2).contains("--file"));
    world.done();
}

#[test]
fn what_the_vendor_and_the_sdk_dispute_is_only_shown_and_deleted() {
    let world = done(World::new(4 * 5));
    for resource in HELD_BACK {
        let words = format!("firewalls network {resource}");
        let there = item(resource);
        let all = answer(resource, std::slice::from_ref(&there));
        world.expect(listed(resource, "100"), all);
        let list = world.run(&format!("{words} list --folder Texas --output json"));
        assert_eq!(data(&list), json!([there]), "{words}");
        for output in ["json", "pretty"] {
            world.expect(listed(resource, "200").query("name", "edge"), there.clone());
            world.expect(one(resource), there.clone());
            let get = format!("{words} get edge --folder Texas --output {output}");
            let get = world.run(&get);
            assert_eq!(get.code(), Some(0), "{}", get.stderr_text());
            if output == "json" {
                assert_eq!(data(&get), there, "{words}");
            } else {
                assert!(get.stdout_text().contains("at the edge"), "{words}");
            }
        }
        world.expect(one(resource), there.clone());
        world.expect_empty(Expect::delete(format!("{}/{}", path(resource), id(1))));
        let deleted = world.run(&format!("{words} delete {} --force", id(1)));
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
        assert!(deleted.stderr_text().ends_with(NOT_LIVE), "{words}");

        for verb in ["create", "update", "replace", "export", "import"] {
            failure(&world.run(&format!("{words} {verb} --folder Texas")), 2);
        }
        for verb in ["", " list", " delete"] {
            let help = world.run(&format!("{words}{verb} --help"));
            let help = help.stdout_text().replace('\n', " ");
            let says = if verb == " delete" {
                "scm cannot make it again"
            } else {
                "describe it in different ways, so `create`, `update`, `replace`, `export` and `import` are held back"
            };
            assert!(help.contains(says), "{words}{verb}: {help}");
            let data =
                "`list --folder <folder> --all --output json` has the data, with secrets hidden";
            assert_eq!(
                help.contains(data),
                verb != " delete",
                "{words}{verb}: {help}"
            );
        }
    }
    world.done();
}

/// In these, a field has the form of the vendor's specification.
#[test]
fn an_item_that_the_sdk_cannot_read_is_an_error_that_names_the_cause() {
    let world = done(World::new(4 * 2));
    let with = |resource, at: &str, value: Value| {
        let mut item = item(resource);
        *item.pointer_mut(at).unwrap() = value;
        item
    };
    let peer = "/vrf/0/bgp/peer_group/0/peer/0/connection_options";
    let map = "/bgp/ospf/route_map/0/match";
    for (resource, there) in [
        (
            MAPS,
            with(
                MAPS,
                "/route_map/0/match/ipv4/address",
                json!({"access_list": "a"}),
            ),
        ),
        (
            MAPS,
            with(MAPS, "/route_map/0/set/aspath_prepend", json!([65001])),
        ),
        (
            MAP_REDISTRIBUTIONS,
            with(
                MAP_REDISTRIBUTIONS,
                map,
                json!({"ipv4": {"address": {"prefix_list": "a"}}}),
            ),
        ),
        (
            ROUTERS,
            with(
                ROUTERS,
                peer,
                json!({"hold_time": 90, "authentication": "a"}),
            ),
        ),
    ] {
        world.expect(
            listed(resource, "100"),
            answer(resource, std::slice::from_ref(&there)),
        );
        world.expect(one(resource), there);
        for words in ["list --folder Texas", &format!("get {}", id(1))] {
            let error = failure(
                &world.run(&format!("firewalls network {resource} {words}")),
                1,
            );
            let says = "a field in the form of the vendor's documents";
            assert!(error.contains(says), "{resource} {words}: {error}");
        }
    }
    world.done();
}

/// Every place of section 4 of the area file, and others that can only be guessed. Each secret has a number.
fn router_with_secrets() -> Value {
    let mut router = item(ROUTERS);
    let vrf = &mut router["vrf"][0];
    vrf["ospf"]["auth_profile"] = json!([
        {"name": "plain", "password": "gull-01"},
        {"name": "signed", "md5": [
            {"name": "1", "key": "gull-02", "preferred": true}, {"name": "2", "key": "gull-03", "later": "gull-04"},
        ]},
    ]);
    vrf["ospfv3"] = json!({
        "enable": true, "router_id": "192.0.2.1",
        "auth_profile": [
            {"name": "esp", "spi": "00000100", "esp": {
                "authentication": {"sha1": {"key": "gull-05"}, "sha512": {"key": "gull-06"}, "md5": {"key": "gull-07"}},
                "encryption": {"algorithm": "aes-256-cbc", "key": "gull-08"},
            }},
            {"name": "ah", "ah": {"sha256": {"key": "gull-09"}, "later": "gull-10", "deep": [{"value": "gull-11"}]}},
            {"name": "number", "ah": {"md5": {"key": 7_700_700_701_u64}}, "esp": {
                "authentication": {"sha384": {"key": 7_700_700_702_u64}},
                "encryption": {"key": 7_700_700_703_u64},
            }},
            {"name": "text", "ah": "gull-12"},
        ],
        "area": [{
            "name": "0.0.0.0", "authentication": {"esp": {"authentication": {"sha256": {"key": "gull-13"}}}},
            "interface": [{"name": "a", "authentication": {"md5": [{"name": "1", "key": "gull-14"}]}}],
        }],
    });
    vrf["bgp"]["auth_profile"] = json!([{"name": "later", "secret": "gull-15"}]);
    vrf["bgp"]["peer_group"][0]["peer"][0]["md5"] = json!({"key": "gull-16"});
    vrf["multicast"] =
        json!({"msdp": {"peer": [{"name": "m", "password": "gull-17", "key": "gull-18"}]}});
    router["auth"] = json!({"key": "gull-19"});
    router
}

/// Every run with `--debug` names its trace.
#[track_caller]
fn shows_none(run: &Run) {
    let stderr = run.stderr_text();
    let mut lines = stderr.lines();
    let path = lines.find_map(|line| line.split_once("debug trace: "));
    let (_, path) = path.unwrap_or_else(|| panic!("no trace: {stderr}"));
    let trace = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{error}"));
    for shown in [run.stdout_text(), stderr.clone(), trace.into()] {
        for secret in ["gull-", "7700700"] {
            assert!(!shown.contains(secret), "{shown}");
        }
    }
}

#[test]
fn no_secret_of_a_logical_router_comes_out() {
    let world = done(World::new(3 * 3 + 2));
    let router = router_with_secrets();
    let all = |routers: &[Value]| page(0, routers, routers.len());
    let words = format!("firewalls network {ROUTERS}");
    for output in ["pretty", "table", "json"] {
        world.expect(
            texas(&path(ROUTERS), "100", "0"),
            all(std::slice::from_ref(&router)),
        );
        let list = format!("{words} list --folder Texas --debug --output {output}");
        let list = world.run(&list);
        world.expect(one(ROUTERS), router.clone());
        let get = world.run(&format!("{words} get {} --debug --output {output}", id(1)));
        for run in [&list, &get] {
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            shows_none(run);
        }
        // An error that names two routers.
        let mut other = router.clone();
        other["id"] = id(2).into();
        world.expect(named(&path(ROUTERS), "edge"), all(&[router.clone(), other]));
        let several = world.run(&format!(
            "{words} get edge --folder Texas --debug --output {output}"
        ));
        failure(&several, 1);
        shows_none(&several);
        if output == "json" {
            let shown = data(&get);
            // What is no secret stays.
            for at in [
                "/vrf/0/ospf/auth_profile/1/md5/0/name",
                "/vrf/0/ospf/auth_profile/1/md5/0/preferred",
                "/vrf/0/ospfv3/auth_profile/0/name",
                "/vrf/0/ospfv3/auth_profile/0/spi",
                "/vrf/0/ospfv3/auth_profile/0/esp/encryption/algorithm",
                "/vrf/0/ospf/area",
                "/vrf/0/bgp/peer_group/0/connection_options",
                "/vrf/0/bgp/peer_group/0/peer/0/connection_options",
                "/vrf/0/rip",
                "/vrf/0/routing_table",
            ] {
                assert_eq!(shown.pointer(at), router.pointer(at), "{at}");
            }
            assert_eq!(
                shown["vrf"][0]["ospf"]["auth_profile"][0]["password"],
                "[redacted]"
            );
        }
    }

    // One that the SDK cannot read, and an answer that repeats a secret.
    let mut unreadable = router;
    unreadable["vrf"][0]["ospf"]["auth_profile"][1]["md5"][0]["name"] = 1.into();
    world.expect(texas(&path(ROUTERS), "100", "0"), all(&[unreadable]));
    let list = world.run(&format!("{words} list --folder Texas --debug"));
    failure(&list, 1);
    shows_none(&list);
    let echo = json!({"_errors": [{"code": "E1", "message": "bad password gull-01"}]});
    world.expect_status(one(ROUTERS), 400, echo);
    let get = world.run(&format!("{words} get {} --debug", id(1)));
    failure(&get, 1);
    shows_none(&get);
    world.done();
}

/// The vendor's specification has no secret in these, so only the name of an unknown field tells.
#[test]
fn a_secret_that_a_newer_service_adds_to_a_bgp_item_is_hidden() {
    let world = done(World::new(7 * 2));
    for resource in WHOLE
        .into_iter()
        .chain([MAPS, MAP_REDISTRIBUTIONS, PREFIXES])
    {
        let mut there = item(resource);
        there["later"] =
            json!({"password": "gull-01", "auth_key": "gull-02", "list": [{"secret": "gull-03"}]});
        let all = answer(resource, std::slice::from_ref(&there));
        world.expect(listed(resource, "100"), all);
        world.expect(one(resource), there);
        for words in ["list --folder Texas", &format!("get {}", id(1))] {
            let run = format!("firewalls network {resource} {words} --debug --output json");
            let run = world.run(&run);
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            shows_none(&run);
        }
    }
    world.done();
}

#[test]
fn sase_names_the_command_of_firewalls() {
    let world = done(World::new(0));
    for resource in WHOLE.into_iter().chain(HELD_BACK) {
        for words in ["", " list", " list --folder Texas", " --help"] {
            let error = failure(&world.run(&format!("sase net {resource}{words}")), 2);
            let says =
                format!("only `scm firewalls` has this: use `scm firewalls network {resource}`");
            assert!(error.contains(&says), "{error}");
        }
        for words in ["", " list"] {
            let help = world.run(&format!("firewalls network {resource}{words} --help"));
            let help = help.stdout_text().replace('\n', " ");
            let says = match resource {
                PREFIXES => "With a real tenant, scm has seen only an empty list",
                _ if HELD_BACK.contains(&resource) => ONLY_LISTED,
                _ => TRIED,
            };
            assert!(help.contains(says), "{help}");
            assert!(!help.contains("scm sase"), "{help}");
        }
    }
    for domain in ["firewalls", "sase"] {
        let help = world.run(&format!("{domain} network --help"));
        let help = help.stdout_text();
        for resource in WHOLE.into_iter().chain(HELD_BACK) {
            assert!(help.contains(&format!("`{resource}`")), "{help}");
        }
        assert!(help.contains("Only `scm firewalls network` has"), "{help}");
    }
    world.done();
}

/// With `limit` and `offset` the service fails, so there is one request, and `scm` counts by itself.
#[test]
fn the_lists_of_routes_come_in_one_answer() {
    let world = done(World::new(2 * 7));
    for resource in [ACCESS, PREFIXES] {
        let all: Vec<Value> = (1..=250)
            .map(|number| json!({"id": id(number), "name": format!("edge-{number}"), "folder": "Texas"}))
            .collect();
        let words = format!("firewalls network {resource}");
        for (flags, expected) in [
            ("", &all[..100]),
            ("--all", &all[..]),
            ("--limit 1 --offset 240", &all[240..241]),
            ("--offset 300", &[]),
        ] {
            world.expect(listed(resource, ""), json!(all));
            let list = world.run(&format!(
                "{words} list --folder Texas {flags} --output json"
            ));
            assert_eq!(data(&list), json!(expected), "{flags}");
        }
        world.expect(listed(resource, ""), json!([]));
        let list = world.run(&format!("{words} list --folder Texas --output json"));
        assert_eq!(data(&list), json!([]));

        // A service that ignores the name sends every item.
        world.expect(listed(resource, "").query("name", "edge-7"), json!(all));
        world.expect_empty(Expect::delete(format!("{}/{}", path(resource), id(7))));
        let deleted = format!("{words} delete edge-7 --folder Texas --force");
        let deleted = world.run(&deleted);
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    }
    world.done();
}

/// If the service does say how many there are, a part is never taken for the whole.
#[test]
fn a_part_of_a_list_of_routes_is_an_error() {
    let world = done(World::new(2 * 3));
    for resource in [ACCESS, PREFIXES] {
        let there = [item(resource)];
        for (answer, why) in [
            (page(0, &there, 2), "1 of 2"),
            (json!({"data": there}), "did not say how many"),
            (json!([there[0], there[0]]), "fewer different items"),
        ] {
            world.expect(listed(resource, ""), answer);
            let list = world.run(&format!("firewalls network {resource} list --folder Texas"));
            let error = failure(&list, 1);
            assert!(error.contains(why), "{error}");
        }
        let help = world.run(&format!("firewalls network {resource} list --help"));
        let help = help.stdout_text().replace('\n', " ");
        assert!(
            help.contains("does not say whether it is complete"),
            "{help}"
        );
    }
    world.done();
}
