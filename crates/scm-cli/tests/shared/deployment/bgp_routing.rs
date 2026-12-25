//! Settings that exist once, and their `reset`.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::NOT_LIVE;
use crate::{World, data, done, failure};

const PATH: &str = "/config/deployment/v1/bgp-routing";
const COMMAND: &str = "sase deployment bgp-routing";

fn settings() -> Value {
    json!({
        "routing_preference": {"default": {}}, "backbone_routing": "asymmetric-routing-only",
        "accept_route_over_SC": true, "outbound_routes_for_services": ["192.0.2.0/24", "198.51.100.0/24"],
        "add_host_route_to_ike_peer": false, "withdraw_static_route": true, "not_known_to_scm": [1],
    })
}

fn defaults() -> Value {
    json!({
        "routing_preference": {"default": {}}, "backbone_routing": "no-asymmetric-routing",
        "accept_route_over_SC": false, "outbound_routes_for_services": [], "add_host_route_to_ike_peer": false,
        "withdraw_static_route": false,
    })
}

#[test]
fn the_settings_can_be_shown_and_changed() {
    let world = done(World::new(7));
    let there = settings();
    let run = |words: &str, stdin: &str| {
        world.run_with(&format!("{COMMAND} {words} --output json"), stdin)
    };
    world.expect(Expect::get(PATH), there.clone());
    assert_eq!(data(&run("get", "")), there);
    world.expect(Expect::get(PATH), there.clone());
    let pretty = world.run(&format!("{COMMAND} get --output pretty"));
    let pretty = pretty.stdout_text().into_owned();
    assert!(pretty.contains("Default routing"), "{pretty}");
    assert!(!pretty.contains("Hot potato"), "{pretty}");

    let mut other = there.clone();
    other["backbone_routing"] = "asymmetric-routing-with-load-share".into();
    other["accept_route_over_SC"] = false.into();
    other["outbound_routes_for_services"] = json!(["203.0.113.0/24"]);
    other["add_host_route_to_ike_peer"] = true.into();
    other["withdraw_static_route"] = false.into();
    world.expect(Expect::get(PATH), there.clone());
    world.expect(Expect::put(PATH).json(other.clone()), other.clone());
    let updated = run(
        "update --backbone-routing asymmetric-routing-with-load-share --accept-route-over-sc false \
         --outbound-route 203.0.113.0/24 --add-host-route-to-ike-peer true --withdraw-static-route false",
        "",
    );
    assert_eq!(data(&updated), other);

    world.expect(Expect::get(PATH), there.clone());
    world.expect(Expect::put(PATH).json(defaults()), defaults());
    let replaced = run("replace --file -", &defaults().to_string());
    assert_eq!(data(&replaced), defaults());

    world.expect(Expect::get(PATH), there.clone());
    let file = data(&run("export", ""));
    world.expect(Expect::get(PATH), there.clone());
    let same = run("import --file -", &file.to_string());
    assert!(same.stdout_text().contains("unchanged"), "{same:?}");

    // One preference takes the place of the other.
    let mut potato = there.clone();
    potato["routing_preference"] = json!({"hot_potato_routing": {}});
    world.expect(Expect::get(PATH), there.clone());
    world.expect(Expect::put(PATH).json(potato.clone()), potato.clone());
    let imported = run(
        "import --file -",
        "routing_preference: {hot_potato_routing: {}}",
    );
    assert_eq!(imported.code(), Some(0), "{}", imported.stderr_text());

    let both = "routing_preference: {default: {}, hot_potato_routing: {}}";
    let error = failure(&run("replace --file -", both), 1);
    assert!(error.contains("one of"), "{error}");
    for run in [updated, replaced, imported] {
        let said = run.stderr_text();
        assert!(said.ends_with(NOT_LIVE), "{said}");
    }
    world.done();
}

/// The SDK refuses it only with the request, and does not say why.
#[test]
fn a_file_without_a_field_is_refused_before_a_request() {
    let world = done(World::new(4));
    let other = "shared-infrastructure-settings";
    for (command, path) in [
        ("bgp-routing", PATH.to_owned()),
        (other, PATH.replace("bgp-routing", other)),
    ] {
        for flag in ["", "--dry-run"] {
            world.expect(Expect::get(path.clone()), settings());
            let words = format!("sase deployment {command} replace --file - {flag}");
            let error = failure(&world.run_with(&words, "{}"), 1);
            assert!(error.contains("has no field"), "{words}: {error}");
        }
    }
    world.done();
}

#[test]
fn a_reset_asks_sends_the_defaults_and_shows_what_is_there() {
    let world = done(World::new(4));
    world.expect(Expect::get(PATH), settings());
    let dry = world.run(&format!("{COMMAND} reset --dry-run"));
    let said = dry.stderr_text().into_owned();
    assert_eq!(dry.code(), Some(0), "{said}");
    for text in [
        "`192.0.2.0/24`, `198.51.100.0/24`",
        "no-asymmetric-routing",
        "lose their connection",
    ] {
        assert!(said.contains(text), "{text}: {said}");
    }
    world.expect(Expect::get(PATH), settings());
    let error = failure(&world.run(&format!("{COMMAND} reset")), 1);
    assert!(error.contains("--force"), "{error}");

    world.expect(Expect::get(PATH), settings());
    world.expect(Expect::put(PATH).json(defaults()), defaults());
    world.expect(Expect::get(PATH), defaults());
    let reset = world.run(&format!("{COMMAND} reset --force --output json"));
    assert_eq!(data(&reset), defaults());
    assert!(reset.stderr_text().ends_with(NOT_LIVE), "{reset:?}");
    world.done();
}

#[test]
fn a_reset_that_cannot_be_looked_at_says_that_it_was_sent() {
    let world = done(World::new(2));
    world.expect(Expect::get(PATH), settings());
    world.expect(Expect::put(PATH).json(defaults()), defaults());
    world.expect_status(Expect::get(PATH), 400, json!({}));
    let error = failure(&world.run(&format!("{COMMAND} reset --force")), 1);
    assert!(error.contains("the service took the reset"), "{error}");
    world.done();
}
