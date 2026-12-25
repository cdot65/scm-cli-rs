//! A forwarding profile is of one of three kinds, each with rules of its own.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::{LAST, list_of, path, users};
use crate::{World, data, done, failure, id, sent};

const COMMAND: &str = "sase mobile-agent forwarding-profiles";

fn types() -> [Value; 3] {
    let basic = json!({
        "pac_upload": true,
        "forwarding_rules": [{
            "name": "lab", "enabled": true, "user_locations": "Any", "destinations": "lab", "connectivity": "direct",
            "not_known": 1,
        }],
        "block_rule": {"enable": true, "allow_udp": {"enable_locations": true, "locations": ["lab"]}},
    });
    [
        json!({"pac_file": basic}),
        json!({"global_protect_proxy": basic}),
        json!({"ztna_agent": {
            "forwarding_rules": [
                {"name": "dns", "traffic_type": "dns", "source_applications": "Any", "connectivity": "tunnel"},
                {"name": "rest", "traffic_type": "dns-and-network-traffic"},
            ],
            "block_rule": {"block_outbound_lan_access_when_connected_to_tunnel": true, "not_known": [1]},
        }}),
    ]
}

fn profile(kind: &Value) -> Value {
    json!({
        "id": id(1), "name": "staff", "description": "For staff", "definition_method": "rules", "type": kind,
        "not_known_to_scm": {"deep": [1]},
    })
}

fn run(world: &World, words: &str, stdin: &str) -> scm_cli_test_harness::Run {
    world.run_with(&format!("{COMMAND} {words} --output json"), stdin)
}

#[test]
fn a_profile_of_each_kind_has_every_everyday_command() {
    let world = done(World::new(3 * 10));
    let (all, one) = (
        path("forwarding-profiles"),
        format!("{}/{}", path("forwarding-profiles"), id(1)),
    );
    for kind in types() {
        let there = profile(&kind);
        let find = || {
            world.expect(users(&all, "200").query("name", "staff"), list_of(&there));
            world.expect(Expect::get(&one), there.clone());
        };
        world.expect(users(&all, "100"), list_of(&there));
        assert_eq!(data(&run(&world, "list", "")), json!([there]));
        find();
        assert_eq!(data(&run(&world, "get staff", "")), there);

        let create = Expect::post(&all).query("folder", "Mobile Users");
        world.expect(create.json(sent(&there)), there.clone());
        let created = run(&world, "create --file -", &there.to_string());
        assert_eq!(data(&created), there);

        let mut other = there.clone();
        other["definition_method"] = "pac-file".into();
        find();
        world.expect(Expect::put(&one).json(sent(&other)), other.clone());
        let updated = run(&world, "update staff --definition-method pac-file", "");
        assert_eq!(data(&updated), other);

        let bare = json!({"id": id(1), "name": "staff", "type": kind});
        find();
        world.expect(Expect::put(&one).json(sent(&bare)), bare.clone());
        let replaced = run(&world, "replace staff --file -", &bare.to_string());
        assert_eq!(data(&replaced), bare);

        world.expect(users(&all, "200"), list_of(&there));
        let file = data(&run(&world, "export", ""));
        world.expect(users(&all, "200"), list_of(&there));
        let same = run(&world, "import --file -", &file.to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged");

        world.expect(users(&all, "200").query("name", "staff"), list_of(&there));
        let dry = run(&world, "delete staff --dry-run", "");
        let said = dry.stderr_text().into_owned();
        assert!(
            said.contains("after which the agents that use it may send"),
            "{said}"
        );
        world.expect(users(&all, "200").query("name", "staff"), list_of(&there));
        world.expect_empty(Expect::delete(&one));
        let deleted = run(&world, "delete staff --force", "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
        for run in [created, updated, replaced, deleted] {
            let said = run.stderr_text();
            assert!(said.ends_with(LAST), "{said}");
        }
    }
    world.done();
}

#[test]
fn an_import_of_another_kind_leaves_nothing_of_the_old_one() {
    let world = done(World::new(1));
    let (all, one) = (
        path("forwarding-profiles"),
        format!("{}/{}", path("forwarding-profiles"), id(1)),
    );
    let [old, _, new] = types();
    let (there, changed) = (profile(&old), profile(&new));
    world.expect(users(&all, "200"), list_of(&there));
    world.expect(Expect::get(&one), there);
    world.expect(Expect::put(&one).json(sent(&changed)), changed);
    let file = json!({"name": "staff", "type": new}).to_string();
    assert_eq!(
        data(&run(&world, "import --file -", &file))[0]["result"],
        "updated"
    );
    world.done();
}

/// The SDK takes anything for the type that is none of the three, and would send it.
#[test]
fn a_wrong_type_is_refused_before_a_request() {
    let world = done(World::new(0));
    let [pac, proxy, _] = types();
    let two =
        json!({"pac_file": pac["pac_file"], "global_protect_proxy": proxy["global_protect_proxy"]});
    for (kind, expected) in [
        (two, "one of `type.pac_file`"),
        (json!({"pac_files": {}}), "`type.pac_files` is not known"),
        (
            json!({"pac_file": {"forwarding_rules": 7}}),
            "`type.pac_file` does not have",
        ),
        (
            json!({"global_protect_proxy": {"forwarding_rules": [{}]}}),
            "`type.global_protect_proxy` does not have",
        ),
        (
            json!({"ztna_agent": {"block_rule": []}}),
            "`type.ztna_agent` does not have",
        ),
    ] {
        let file = json!({"name": "staff", "type": kind}).to_string();
        let error = failure(&run(&world, "create --dry-run --file -", &file), 1);
        assert!(error.contains(expected), "{kind}: {error}");
    }
    world.done();
}
