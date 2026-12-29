//! `firewalls network bgp-route-maps`, `bgp-route-map-redistributions` and `logical-routers`. The names and types are
//! those of the vendor's specification, which a real tenant took in raw requests (2026-12-29). The service drops a field
//! that it does not know without an error.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::{NOT_LIVE, World, data, done, failure, id, page, sent, texas};

const MAPS: &str = "bgp-route-maps";
const REDISTRIBUTIONS: &str = "bgp-route-map-redistributions";
const ROUTERS: &str = "logical-routers";
const ALL: [&str; 3] = [MAPS, REDISTRIBUTIONS, ROUTERS];

fn path(resource: &str) -> String {
    format!("/config/network/v1/{resource}")
}

fn words(resource: &str, verb: &str) -> String {
    format!("firewalls network {resource} {verb}")
}

fn one(resource: &str) -> Expect {
    Expect::get(format!("{}/{}", path(resource), id(1)))
}

fn put(resource: &str, item: &Value) -> Expect {
    Expect::put(format!("{}/{}", path(resource), id(1))).json(sent(item))
}

fn lists(world: &World, resource: &str, limit: &str, there: &Value) {
    let all = page(0, std::slice::from_ref(there), 1);
    world.expect(texas(&path(resource), limit, "0"), all);
}

fn named(mut item: Value) -> Value {
    item["id"] = id(1).into();
    item["name"] = "edge".into();
    item["folder"] = "Texas".into();
    item["description"] = "Ours".into();
    item
}

/// What `set` can have for a target that is BGP.
fn to_bgp() -> Value {
    json!({
        "atomic_aggregate": true, "local_preference": 100, "tag": 7, "metric": {"action": "add", "value": 5}, "weight": 9,
        "origin": "igp", "originator_id": "192.0.2.9", "aggregator": {"as": 65001, "router_id": "192.0.2.9"},
        "ipv4": {"source_address": "192.0.2.1/32", "next_hop": "192.0.2.2"}, "aspath_prepend": [65001, 65002],
        "regular_community": ["no-export"], "large_community": ["1:2:3"],
    })
}

/// One of the seven kinds of redistribution, with all that the specification has for it.
fn redistribution(source: &str, target: &str) -> Value {
    let list = json!({"prefix_list": "branches"});
    let matches = match source {
        "bgp" => json!({
            "as_path_access_list": "paths", "regular_community": "a", "large_community": "b", "extended_community": "c",
            "interface": "$lan", "origin": "igp", "metric": 3, "tag": 7, "local_preference": 100, "peer": "local",
            "ipv4": {"address": list, "next_hop": {"access_list": "hops"}, "route_source": list},
        }),
        "ospf" => {
            json!({"interface": "$lan", "metric": 3, "tag": 7, "address": list, "next_hop": list})
        }
        _ => json!({"interface": "$lan", "metric": 3, "ipv4": {"address": list, "next_hop": list}}),
    };
    let set = match target {
        "bgp" => to_bgp(),
        "ospf" => {
            json!({"metric": {"action": "set", "value": 5}, "metric_type": "type-1", "tag": 7})
        }
        _ => json!({"source_address": "192.0.2.1/32"}),
    };
    let entry = json!({"name": 10, "action": "permit", "description": "first", "match": matches, "set": set});
    named(json!({source: {target: {"route_map": [entry]}}}))
}

/// It never has a description: the service drops that.
fn router(vrf: Value) -> Value {
    without(
        &named(json!({"routing_stack": "advanced", "vrf": vrf})),
        "description",
    )
}

fn item(resource: &str) -> Value {
    match resource {
        MAPS => {
            let mut set = to_bgp();
            set["aspath_exclude"] = json!([65009]);
            set["overwrite_regular_community"] = true.into();
            let mut map = redistribution("bgp", "bgp")["bgp"]["bgp"].clone();
            map["route_map"][0]["set"] = set;
            named(map)
        }
        REDISTRIBUTIONS => redistribution("connected_static", "bgp"),
        _ => router(json!([{
            "name": "default", "interface": ["$inside", "$outside"],
            "routing_table": {"ip": {"static_route": [
                {
                    "name": "out", "destination": "0.0.0.0/0", "nexthop": {"ip_address": "192.0.2.1"}, "metric": 10,
                    "path_monitor": {"enable": true, "monitor_destinations": [{"name": "a", "destination": "192.0.2.1"}]},
                },
                {"name": "lab", "destination": "198.51.100.0/24", "nexthop": {"discard": {}}},
            ]}},
            "bgp": {
                "enable": true, "router_id": "192.0.2.9", "local_as": "65001",
                "peer_group": [{
                    "name": "edge", "type": {"ebgp": {"import_nexthop": "original"}},
                    "connection_options": {"authentication": "ours", "multihop": 2},
                    "peer": [{
                        "name": "one", "peer_as": "65002", "peer_address": {"ip": "192.0.2.2"}, "inherit": {"yes": {}},
                        "connection_options": {"hold_time": 90, "keep_alive_interval": 30, "authentication": "ours"},
                    }],
                }],
            },
            "ospf": {"enable": true, "area": [{
                "name": "0.0.0.0", "authentication": "ours", "type": {"normal": {}},
                "interface": [{"name": "$inside", "enable": true, "link_type": {"p2p": {}}}],
            }]},
            "ospfv3": {"enable": false, "area": [{"name": "0.0.0.0", "authentication": "ours", "type": {"stub": {}}}]},
            "ecmp": {"enable": true, "algorithm": {"ip_hash": {"src_only": true}}},
            "multicast": {"enable": true, "pim": {"interface": [{"name": "$inside", "send_bsm": true}]}},
        }])),
    }
}

/// [`item`] with another value at a place, whose object has to be there.
fn with(item: &Value, at: &str, value: Value) -> Value {
    let mut item = item.clone();
    let place = at.rsplit_once('/').and_then(|(object, field)| {
        let object = item.pointer_mut(object)?.as_object_mut()?;
        object.insert(field.to_owned(), value);
        Some(())
    });
    assert!(place.is_some(), "no object for {at}");
    item
}

fn without(item: &Value, field: &str) -> Value {
    let mut item = item.clone();
    let gone = item.as_object_mut().and_then(|item| item.remove(field));
    assert!(gone.is_some(), "no {field}");
    item
}

/// What the service gives back for a redistribution.
fn with_texts(item: &Value) -> Value {
    with(
        item,
        "/connected_static/bgp/route_map/0/set/aspath_prepend",
        json!(["65001", "65002"]),
    )
}

/// The same change for a file of each.
fn changed(resource: &str) -> Value {
    let at = match resource {
        MAPS => "/route_map/0/set/weight",
        REDISTRIBUTIONS => "/connected_static/bgp/route_map/0/set/weight",
        _ => "/vrf/0/bgp/peer_group/0/peer/0/connection_options/hold_time",
    };
    with(&item(resource), at, json!(45))
}

fn dry_create(world: &World, resource: &str, file: &Value) -> Run {
    let create = words(resource, "create --file - --dry-run");
    world.run_with(&create, &sent(file).to_string())
}

#[test]
fn they_have_every_everyday_command_with_the_names_of_the_service() {
    // A deletion signs in twice.
    let world = done(World::new(3 * 11));
    for resource in ALL {
        let run = |verb: &str, stdin: &str| {
            world.run_with(&format!("{} --output json", words(resource, verb)), stdin)
        };
        let new = item(resource);
        let there = if resource == REDISTRIBUTIONS {
            with_texts(&new)
        } else {
            new.clone()
        };
        lists(&world, resource, "100", &there);
        assert_eq!(data(&run("list --folder Texas", "")), json!([there]));

        world.expect(one(resource), there.clone());
        assert_eq!(data(&run(&format!("get {}", id(1)), "")), there);

        world.expect(Expect::post(path(resource)).json(sent(&new)), there.clone());
        let created = run("create --file -", &sent(&new).to_string());
        assert_eq!(data(&created), there);
        assert!(created.stderr_text().ends_with(NOT_LIVE), "{resource}");

        // The whole item goes back, also what no flag can say, and the path as numbers.
        let (place, value, flag) = match resource {
            ROUTERS => ("/routing_stack", "legacy", "--routing-stack legacy"),
            _ => ("/description", "Mine", "--description Mine"),
        };
        let mine = with(&new, place, value.into());
        world.expect(one(resource), there.clone());
        world.expect(put(resource, &mine), mine.clone());
        let updated = run(&format!("update {} {flag}", id(1)), "");
        assert_eq!(data(&updated), mine);

        let changed = changed(resource);
        world.expect(one(resource), there.clone());
        world.expect(put(resource, &changed), changed.clone());
        let replaced = run(&format!("replace {} --file -", id(1)), &changed.to_string());
        assert_eq!(data(&replaced), changed);

        lists(&world, resource, "200", &there);
        let export = data(&run("export --folder Texas", ""));
        for file in [export, json!([new])] {
            lists(&world, resource, "200", &there);
            let same = run("import --file -", &file.to_string());
            assert_eq!(data(&same)[0]["result"], "unchanged", "{resource}");
        }

        lists(&world, resource, "200", &there);
        world.expect(one(resource), there.clone());
        world.expect(put(resource, &changed), changed.clone());
        let imported = run("import --file -", &json!([changed]).to_string());
        assert_eq!(data(&imported)[0]["result"], "updated", "{resource}");

        world.expect(one(resource), there.clone());
        world.expect_empty(Expect::delete(format!("{}/{}", path(resource), id(1))));
        let deleted = run(&format!("delete {} --force", id(1)), "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    }
    world.done();
}

#[test]
fn every_way_of_a_redistribution_is_sent_as_it_is() {
    let ways = [
        ("bgp", "ospf"),
        ("bgp", "rib"),
        ("ospf", "bgp"),
        ("ospf", "rib"),
        ("connected_static", "bgp"),
        ("connected_static", "ospf"),
        ("connected_static", "rib"),
    ];
    let world = done(World::new(2 * ways.len()));
    for (source, target) in ways {
        let new = redistribution(source, target);
        world.expect(
            Expect::post(path(REDISTRIBUTIONS)).json(sent(&new)),
            new.clone(),
        );
        let create = words(REDISTRIBUTIONS, "create --file - --output json");
        assert_eq!(data(&world.run_with(&create, &sent(&new).to_string())), new);

        world.expect(one(REDISTRIBUTIONS), new);
        let get = world.run(&words(
            REDISTRIBUTIONS,
            &format!("get {} --output pretty", id(1)),
        ));
        let says = if source == "connected_static" {
            "Connected and static"
        } else {
            &source.to_uppercase()
        };
        let says = format!("{says} to {}", target.to_uppercase());
        assert!(
            get.stdout_text().contains(&says),
            "{says}: {}",
            get.stdout_text()
        );
        assert!(get.stdout_text().contains("branches"), "{get:?}");
    }
    world.done();
}

#[test]
fn a_redistribution_has_one_source_and_one_target() {
    let world = done(World::new(1));
    let mut two = redistribution("bgp", "ospf");
    two["ospf"] = redistribution("ospf", "rib")["ospf"].clone();
    let mut both = redistribution("bgp", "ospf");
    both["bgp"]["rib"] = redistribution("bgp", "rib")["bgp"]["rib"].clone();
    let none = without(&redistribution("bgp", "ospf"), "bgp");
    for file in [two, both, none] {
        let error = failure(&dry_create(&world, REDISTRIBUTIONS, &file), 1);
        assert!(error.contains("one of `bgp"), "{error}");
    }
    let flags = words(REDISTRIBUTIONS, "create --name edge --folder Texas");
    assert!(failure(&world.run(&flags), 2).contains("--file"));

    // Another source takes the old one out, and a message says so.
    world.expect(one(REDISTRIBUTIONS), item(REDISTRIBUTIONS));
    let replace = words(
        REDISTRIBUTIONS,
        &format!("replace {} --file - --dry-run", id(1)),
    );
    let run = world.run_with(&replace, &redistribution("ospf", "rib").to_string());
    let says = "`ospf` takes the place of `connected_static`, which had `bgp`";
    assert!(run.stderr_text().contains(says), "{run:?}");
    world.done();
}

/// The service drops most of these without an error, and refuses the others.
#[test]
fn a_file_with_a_wrong_name_is_an_error() {
    let world = done(World::new(0));
    let list = || json!({"address": {"prefix_list": "branches"}});
    let from_ospf = redistribution("ospf", "bgp");
    let to_rib = redistribution("bgp", "rib");
    for (resource, item, at, value, field, says) in [
        (
            REDISTRIBUTIONS,
            &from_ospf,
            "/ospf/bgp/route_map/0/match/ipv4",
            list(),
            "ospf.bgp.route_map.match.ipv4",
            "use `match.address` and `match.next_hop` in the place of `ospf.bgp.route_map.match.ipv4`",
        ),
        (
            REDISTRIBUTIONS,
            &to_rib,
            "/bgp/rib/route_map/0/match/address",
            list()["address"].clone(),
            "bgp.rib.route_map.match.address",
            "ignores it",
        ),
        (
            REDISTRIBUTIONS,
            &to_rib,
            "/bgp/rib/route_map/0/set/ipv4",
            json!({"source_address": "192.0.2.1/32"}),
            "bgp.rib.route_map.set.ipv4",
            "use `set.source_address` in",
        ),
        (
            REDISTRIBUTIONS,
            &to_rib,
            "/bgp/rib/route_map/0/set/weight",
            json!(9),
            "bgp.rib.route_map.set.weight",
            "ignores it",
        ),
        (
            MAPS,
            &item(MAPS),
            "/route_map/0/match/ipv4/adress",
            json!({}),
            "route_map.match.ipv4.adress",
            "ignores it",
        ),
        (
            MAPS,
            &item(MAPS),
            "/route_map/0/set/as_path_prepend",
            json!([65001]),
            "route_map.set.as_path_prepend",
            "ignores it",
        ),
        (
            ROUTERS,
            &item(ROUTERS),
            "/vrf/0/bgp/peer_group/0/peer/0/connection_options/hold-time",
            json!(90),
            "vrf.bgp.peer_group.peer.connection_options.hold-time",
            "ignores it",
        ),
        (
            ROUTERS,
            &item(ROUTERS),
            "/vrf/0/routing_table/ip/static_route/0/next_hop",
            json!({}),
            "vrf.routing_table.ip.static_route.next_hop",
            "ignores it",
        ),
        // These names are right in another place of a router.
        (
            ROUTERS,
            &item(ROUTERS),
            "/vrf/0/ospf/graceful_restart",
            json!({"max_peer_restart_time": 9}),
            "vrf.ospf.graceful_restart.max_peer_restart_time",
            "ignores it",
        ),
        (
            ROUTERS,
            &item(ROUTERS),
            "/vrf/0/bgp/graceful_restart",
            json!({"grace_period": 9}),
            "vrf.bgp.graceful_restart.grace_period",
            "ignores it",
        ),
        (
            ROUTERS,
            &item(ROUTERS),
            "/vrf/0/ospf/area/0/interface/0/split_horizon",
            json!("no-split-horizon"),
            "vrf.ospf.area.interface.split_horizon",
            "ignores it",
        ),
        (
            ROUTERS,
            &item(ROUTERS),
            "/vrf/0/bgp/policy",
            json!({"import": {"rules": [{"name": "a", "action": {"deny": {"update": {}}}}]}}),
            "vrf.bgp.policy.import.rules.action.deny.update",
            "ignores it",
        ),
        (
            ROUTERS,
            &item(ROUTERS),
            "/vrf/0/ospfv3/auth_profile",
            json!([{"name": "a", "ah": {"sha-1": {"key": "invented-ah-key"}}}]),
            "vrf.ospfv3.auth_profile.ah.sha-1",
            "ignores it",
        ),
        // Nobody knows such an object there, and it could have a key in it.
        (
            ROUTERS,
            &item(ROUTERS),
            "/vrf/0/ospfv3/area/0/authentication",
            json!({"esp": {}}),
            "vrf.ospfv3.area.authentication.esp",
            "ignores it",
        ),
    ] {
        let file = with(item, at, value);
        let error = failure(&dry_create(&world, resource, &file), 1);
        assert!(
            error.contains(&format!("does not send `{field}`")) && error.contains(says),
            "{error}"
        );
    }
    world.done();
}

#[test]
fn what_the_service_refuses_is_refused_in_a_dry_run() {
    let world = done(World::new(0));
    let timer = "/vrf/0/bgp/peer_group/0/peer/0/connection_options/hold_time";
    for (resource, at, value) in [
        (MAPS, "/route_map", json!("a")),
        (MAPS, "/route_map/0/match/ipv4/address", json!("branches")),
        (MAPS, "/route_map/0/set/aspath_prepend", json!("65001")),
        (ROUTERS, "/vrf", json!(["default"])),
        (ROUTERS, timer, json!("90")),
    ] {
        let file = with(&item(resource), at, value);
        failure(&dry_create(&world, resource, &file), 1);
    }
    world.done();
}

/// The service takes the numbers of a path in both forms.
#[test]
fn the_form_of_a_number_in_a_path_is_no_change() {
    let world = done(World::new(4));
    for (resource, at) in [
        (MAPS, "/route_map/0/set/aspath_prepend"),
        (
            REDISTRIBUTIONS,
            "/connected_static/bgp/route_map/0/set/aspath_prepend",
        ),
    ] {
        let there = with(&item(resource), at, json!([65001, "65002"]));
        let file = with(&there, at, json!(["65001", 65002]));
        lists(&world, resource, "200", &there);
        let import = words(resource, "import --file - --output json");
        let same = world.run_with(&import, &json!([file]).to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged", "{same:?}");

        // What is no such number stays a text, and another number is a change.
        let file = with(&there, at, json!([65001, 65003, "1.10", "007"]));
        world.expect(one(resource), there);
        let replace = words(
            resource,
            &format!("replace {} --file - --output json", id(1)),
        );
        world.expect(put(resource, &file), file.clone());
        assert_eq!(data(&world.run_with(&replace, &file.to_string())), file);
    }
    world.done();
}

/// The service could lose the field without an error.
#[test]
fn an_item_with_a_field_that_scm_does_not_send_is_shown_and_not_changed() {
    let world = done(World::new(3 * 3));
    for resource in ALL {
        let there = with(&item(resource), "/later", json!({"new": 1}));
        for _ in 0..3 {
            world.expect(one(resource), there.clone());
        }
        let get = words(resource, &format!("get {} --output json", id(1)));
        assert_eq!(data(&world.run(&get)), there);
        let flag = if resource == ROUTERS {
            "--routing-stack legacy"
        } else {
            "--description Mine"
        };
        let update = words(resource, &format!("update {} {flag}", id(1)));
        let error = failure(&world.run(&update), 1);
        assert!(error.contains("has `later`"), "{error}");
        let dry = world.run(&words(resource, &format!("delete {} --dry-run", id(1))));
        let said = dry.stderr_text();
        assert!(
            said.contains("cannot make again with its `later`"),
            "{said}"
        );
    }
    world.done();
}

#[test]
fn a_router_keeps_the_engine_that_the_service_put_in() {
    let world = done(World::new(2));
    let there = item(ROUTERS);
    let file = without(&there, "routing_stack");
    world.expect(one(ROUTERS), there.clone());
    world.expect(put(ROUTERS, &there), there.clone());
    let replace = words(
        ROUTERS,
        &format!("replace {} --file - --output json", id(1)),
    );
    assert_eq!(data(&world.run_with(&replace, &file.to_string())), there);

    lists(&world, ROUTERS, "200", &there);
    let import = words(ROUTERS, "import --file - --output json");
    let same = world.run_with(&import, &json!([file]).to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");
    world.done();
}

#[test]
fn a_flag_sets_the_engine_of_a_router() {
    let world = done(World::new(1));
    let new = json!({"name": "edge", "folder": "Texas", "routing_stack": "advanced"});
    let mut there = new.clone();
    there["id"] = id(1).into();
    world.expect(Expect::post(path(ROUTERS)).json(new), there.clone());
    let create = "create --name edge --folder Texas --routing-stack advanced --output json";
    assert_eq!(data(&world.run(&words(ROUTERS, create))), there);
    world.done();
}

/// A real tenant dropped it on 2026-12-29 without an error.
#[test]
fn a_router_has_no_description() {
    let world = done(World::new(3));
    let there = item(ROUTERS);
    for verb in [
        "create --name edge --folder Texas".to_owned(),
        format!("update {}", id(1)),
    ] {
        let run = world.run(&words(ROUTERS, &format!("{verb} --description Mine")));
        let error = failure(&run, 2);
        assert!(error.contains("unexpected argument"), "{error}");
    }
    let mut file = there.clone();
    file["description"] = "Mine".into();
    let says = "`description` cannot be set: the service drops it";
    let error = failure(&dry_create(&world, ROUTERS, &file), 1);
    assert!(error.contains(says), "{error}");
    let replace = words(ROUTERS, &format!("replace {} --file -", id(1)));
    world.expect(one(ROUTERS), there.clone());
    let error = failure(&world.run_with(&replace, &file.to_string()), 1);
    assert!(error.contains(says), "{error}");
    lists(&world, ROUTERS, "200", &there);
    let import = words(ROUTERS, "import --file - --output json");
    let run = world.run_with(&import, &json!([file]).to_string());
    assert_eq!(run.code(), Some(1));
    assert!(run.stdout_text().contains(says), "{run:?}");
    // Null asks for nothing, so it is not sent.
    file["description"] = Value::Null;
    world.expect(one(ROUTERS), there.clone());
    world.expect(put(ROUTERS, &there), there.clone());
    let run = world.run_with(&replace, &file.to_string());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    for verb in ["create", "replace", "import"] {
        let help = world.run(&words(ROUTERS, &format!("{verb} --help")));
        let help = help
            .stdout_text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(help.contains("keeps no `description`"), "{verb}: {help}");
    }
    world.done();
}

/// A list in a file takes the place of the whole old one, so a route that somebody forgot is gone.
#[test]
fn a_change_of_a_router_says_what_it_takes_out_and_a_deletion_what_it_can_do() {
    let world = done(World::new(3));
    let there = item(ROUTERS);
    let mut less = there.clone();
    let vrf = &mut less["vrf"][0];
    vrf["interface"] = json!(["$inside"]);
    vrf["routing_table"]["ip"]["static_route"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    vrf.as_object_mut().unwrap().remove("bgp");
    let other = with(&there, "/vrf/0/name", "other".into());
    let replace = words(ROUTERS, &format!("replace {} --file - --dry-run", id(1)));
    for (file, says) in [
        (
            &less,
            &[
                "in the VRF `default`, ",
                "takes out `bgp`",
                "takes `$outside` out of `interface`",
                "takes `out` out of `routing_table.ip.static_route`",
            ][..],
        ),
        (&other, &["takes `default` out of `vrf`"]),
    ] {
        world.expect(one(ROUTERS), there.clone());
        let run = world.run_with(&replace, &file.to_string());
        for says in says {
            assert!(run.stderr_text().contains(says), "{says}: {run:?}");
        }
    }
    world.expect(one(ROUTERS), there);
    let delete = world.run(&words(ROUTERS, &format!("delete {} --dry-run", id(1))));
    let says = "which can take the firewall off the network once it is pushed, and with it the firewall's own way to the";
    assert!(delete.stderr_text().contains(says), "{delete:?}");
    world.done();
}

/// Everything that a file leaves out is named, at any depth.
#[test]
fn a_change_of_a_router_names_what_goes_from_deep_inside() {
    let world = done(World::new(16));
    let mut there = item(ROUTERS);
    let vrf = &mut there["vrf"][0];
    vrf["bgp"]["policy"] = json!({"aggregation": {"address": [{"name": "all"}]}});
    vrf["bgp"]["advertise_network"] = json!({"ipv4": {"network": [{"name": "192.0.2.0/24"}]}});
    vrf["bgp"]["peer_group"][0]["peer"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "two", "peer_as": "65003"}));
    vrf["rib_filter"] = json!({"ipv4": {"static": {"route_map": "ours"}}});
    vrf["routing_table"]["ipv6"] = json!({"static_route": [{"name": "six"}]});
    vrf["ospfv3"]["area"][0]["interface"] = json!([{"name": "$inside"}]);
    vrf["multicast"]["static_route"] = json!([{"name": "many"}]);
    let replace = words(ROUTERS, &format!("replace {} --file - --dry-run", id(1)));
    for (at, value, says) in [
        (
            "ecmp",
            Value::Null,
            "this takes out `ecmp`, which had `algorithm`, `enable`",
        ),
        ("multicast", Value::Null, "this takes out `multicast`"),
        (
            "multicast/static_route",
            json!([]),
            "takes out `multicast.static_route`, which had `many`",
        ),
        ("rib_filter", Value::Null, "this takes out `rib_filter`"),
        ("ospf", json!({}), "this takes out `ospf`"),
        ("ospfv3", Value::Null, "this takes out `ospfv3`"),
        ("bgp/policy", Value::Null, "this takes out `bgp.policy`"),
        (
            "bgp/advertise_network",
            Value::Null,
            "this takes out `bgp.advertise_network`",
        ),
        (
            "bgp/peer_group",
            json!([{"name": "new"}]),
            "this takes `edge` out of `bgp.peer_group`",
        ),
        (
            "bgp/peer_group/0/peer",
            json!([{"name": "one", "peer_as": "65002"}]),
            "in `edge` of `bgp.peer_group`, this takes `two` out of `peer`",
        ),
        (
            "ospf/area",
            json!([{"name": "0.0.0.1"}]),
            "this takes `0.0.0.0` out of `ospf.area`",
        ),
        (
            "ospfv3/area",
            json!([{"name": "0.0.0.1"}]),
            "this takes `0.0.0.0` out of `ospfv3.area`",
        ),
        (
            "ospf/area/0/interface",
            json!([{"name": "$outside"}]),
            "in `0.0.0.0` of `ospf.area`, this takes `$inside` out of `interface`",
        ),
        (
            "ospfv3/area/0/interface",
            Value::Null,
            "in `0.0.0.0` of `ospfv3.area`, this takes out `interface`, which had `$inside`",
        ),
        (
            "routing_table/ipv6/static_route",
            json!([{"name": "other"}]),
            "this takes `six` out of `routing_table.ipv6.static_route`",
        ),
    ] {
        world.expect(one(ROUTERS), there.clone());
        let file = with(&there, &format!("/vrf/0/{at}"), value);
        let run = world.run_with(&replace, &file.to_string());
        let error = run.stderr_text();
        assert!(
            error.contains("in the VRF `default`, ") && error.contains(says),
            "{says}: {run:?}"
        );
    }
    // A setting that changes takes nothing out.
    world.expect(one(ROUTERS), there.clone());
    let file = with(&there, "/vrf/0/ecmp/enable", false.into());
    let run = world.run_with(&replace, &file.to_string());
    assert!(!run.stderr_text().contains("in the VRF"), "{run:?}");
    world.done();
}

/// Of these, nobody has tried whether the service takes the encrypted text back.
#[test]
fn a_password_and_the_keys_of_ospfv3_are_needed_again() {
    let hash = |key: &str| json!({"sha256": {"key": key}});
    let secrets = |key: Option<&str>| {
        let mut vrf = json!({
            "name": "default",
            "ospf": {"auth_profile": [{"name": "plain", "password": key}, {"name": "keys", "md5": [{"name": 1, "key": key}]}]},
            "ospfv3": {"auth_profile": [
                {"name": "esp", "spi": "00000100", "esp": {
                    "authentication": hash(key.unwrap_or_default()),
                    "encryption": {"algorithm": "aes-256-cbc", "key": key},
                }},
                {"name": "ah", "ah": hash(key.unwrap_or_default())},
                {"name": "open", "esp": {"authentication": {"none": {}}}},
            ]},
        });
        if key.is_none() {
            let ospf = &mut vrf["ospf"]["auth_profile"];
            ospf[0].as_object_mut().unwrap().remove("password");
            ospf[1]["md5"][0].as_object_mut().unwrap().remove("key");
            let ospfv3 = &mut vrf["ospfv3"]["auth_profile"];
            ospfv3[0]["esp"]["authentication"] = json!({"sha256": {}});
            ospfv3[0]["esp"]["encryption"]
                .as_object_mut()
                .unwrap()
                .remove("key");
            ospfv3[1]["ah"] = json!({"sha256": {}});
        }
        router(json!([vrf]))
    };
    let there = secrets(Some("-AQ==petrel/one=="));
    let bare = secrets(None);
    let clear = with(
        &secrets(Some("petrel-two")),
        "/routing_stack",
        "legacy".into(),
    );
    let world = done(World::new(6));
    let hides = |run: &Run| {
        let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
        assert!(!shown.contains("petrel"), "{shown}");
    };

    // No other change without them.
    let update = words(ROUTERS, &format!("update {} --routing-stack legacy", id(1)));
    let replace = words(ROUTERS, &format!("replace {} --file -", id(1)));
    for (words, stdin) in [(&update, String::new()), (&replace, bare.to_string())] {
        world.expect(one(ROUTERS), there.clone());
        let run = world.run_with(words, &stdin);
        let error = failure(&run, 1);
        assert!(
            error.contains("`vrf.*.ospf.auth_profile.*.password`"),
            "{error}"
        );
        hides(&run);
    }
    // One after the other is asked for, also if only that one is missing.
    for (at, field) in [
        (
            "/vrf/0/ospfv3/auth_profile/0/esp/encryption",
            "vrf.*.ospfv3.auth_profile.*.esp.encryption.key",
        ),
        (
            "/vrf/0/ospfv3/auth_profile/1/ah/sha256",
            "vrf.*.ospfv3.auth_profile.*.ah.sha256.key",
        ),
    ] {
        let mut file = clear.clone();
        file.pointer_mut(at)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove("key");
        world.expect(one(ROUTERS), there.clone());
        let error = failure(&world.run_with(&replace, &file.to_string()), 1);
        assert!(error.contains(field), "{error}");
    }

    // An export has none of them, so the file needs them too.
    lists(&world, ROUTERS, "200", &there);
    let same = world.run_with(
        &words(ROUTERS, "import --file - --output json"),
        &json!([bare]).to_string(),
    );
    assert_eq!(same.code(), Some(1));
    let says = "would lose `vrf.*.ospf.auth_profile.*.password`";
    assert!(same.stdout_text().contains(says), "{same:?}");
    hides(&same);

    world.expect(one(ROUTERS), there);
    world.expect(put(ROUTERS, &clear), clear.clone());
    let replaced = world.run_with(&replace, &clear.to_string());
    assert_eq!(replaced.code(), Some(0), "{}", replaced.stderr_text());
    hides(&replaced);

    // A new router cannot take them from anywhere, so the first one without is named.
    let mut file = clear;
    for (at, field) in [
        ("/vrf/0/ospfv3/auth_profile/1/ah/sha256", "ah.*.key"),
        (
            "/vrf/0/ospfv3/auth_profile/0/esp/encryption",
            "esp.encryption.key",
        ),
        (
            "/vrf/0/ospfv3/auth_profile/0/esp/authentication/sha256",
            "esp.authentication.*.key",
        ),
        (
            "/vrf/0/ospf/auth_profile/1/md5/0",
            "ospf.auth_profile.*.md5.*.key",
        ),
        ("/vrf/0/ospf/auth_profile/0", "ospf.auth_profile.*.password"),
    ] {
        assert_eq!(dry_create(&world, ROUTERS, &file).code(), Some(0));
        let mut less = file.clone();
        let secret = if at.ends_with("profile/0") {
            "password"
        } else {
            "key"
        };
        less.pointer_mut(at)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(secret);
        let error = failure(&dry_create(&world, ROUTERS, &less), 1);
        assert!(error.contains("what is new here needs `vrf.*."), "{error}");
        assert!(error.contains(field), "{error}");
        // Null says that there is none.
        file.pointer_mut(at).unwrap()[secret] = Value::Null;
    }
    world.done();
}

#[test]
fn an_item_that_the_sdk_cannot_read_is_an_error_that_names_the_cause() {
    let world = done(World::new(3));
    for resource in ALL {
        lists(&world, resource, "100", &without(&item(resource), "id"));
        let list = world.run(&words(resource, "list --folder Texas"));
        assert!(failure(&list, 1).contains("without an ID"), "{list:?}");
    }
    world.done();
}

#[test]
fn help_says_what_was_not_tried_and_what_a_change_can_do() {
    let world = done(World::new(0));
    let help = |resource: &str, verb: &str| {
        let help = world.run(&words(resource, &format!("{verb} --help")));
        let help = help.stdout_text();
        help.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    for resource in ALL {
        for verb in ["", "list"] {
            let help = help(resource, verb);
            assert!(
                help.contains("were not tried against the real service yet"),
                "{help}"
            );
        }
        for verb in ["create", "replace", "import"] {
            let help = help(resource, verb);
            assert!(help.contains("does not know"), "{resource} {verb}");
            assert!(help.contains("were not tried against"), "{resource} {verb}");
        }
    }
    for verb in ["create", "update", "replace", "import", "delete"] {
        let help = help(ROUTERS, verb);
        assert!(
            help.contains("off the network once it is pushed"),
            "{verb}: {help}"
        );
    }
    world.done();
}
