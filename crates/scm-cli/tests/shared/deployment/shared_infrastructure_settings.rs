//! Settings that exist once, with an API key that only the service sets.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::NOT_LIVE;
use crate::{World, data, done, failure};

const PATH: &str = "/config/deployment/v1/shared-infrastructure-settings";
const COMMAND: &str = "sase deployment shared-infrastructure-settings";

fn settings() -> Value {
    json!({
        "folder": "Shared", "infra_bgp_as": "65534", "infrastructure_subnet": "192.0.2.0/24", "ipv6": false,
        "infrastructure_subnet_ipv6": "2001:db8::/56", "tunnel_monitor_ip_address": "192.0.2.1",
        "captive_portal_redirect_ip_address": "192.0.2.2", "loopback_ips": ["192.0.2.3"],
        "egress_ip_notification_url": "https://hooks.example/egress?token=tern-word-1", "api_key": "tern-word-2",
        "connector-connector-blocks": ["198.51.100.0/25"], "connector-application-blocks": ["198.51.100.128/25"],
    })
}

/// What a change sends of it: the six fields that the vendor documents for that.
fn changeable(settings: &Value) -> Value {
    let mut body = settings.clone();
    for name in [
        "folder",
        "ipv6",
        "tunnel_monitor_ip_address",
        "captive_portal_redirect_ip_address",
        "loopback_ips",
        "api_key",
    ] {
        body.as_object_mut().map(|fields| fields.remove(name));
    }
    body
}

fn hidden(mut settings: Value) -> Value {
    settings["egress_ip_notification_url"] = "https://hooks.example/egress?token=[redacted]".into();
    settings["api_key"] = "[redacted]".into();
    settings
}

#[test]
fn the_settings_can_be_shown_and_changed_without_their_secrets() {
    let world = done(World::new(7));
    let there = settings();
    let run = |words: &str, stdin: &str| {
        world.run_with(&format!("{COMMAND} {words} --output json --debug"), stdin)
    };
    world.expect(Expect::get(PATH), there.clone());
    let get = run("get", "");
    assert_eq!(data(&get), hidden(there.clone()));

    let mut other = there.clone();
    other["infra_bgp_as"] = "65000".into();
    other["connector-connector-blocks"] = json!(["203.0.113.0/26", "203.0.113.64/26"]);
    other["connector-application-blocks"] = json!(["203.0.113.128/26"]);
    world.expect(Expect::get(PATH), there.clone());
    world.expect(Expect::put(PATH).json(changeable(&other)), other.clone());
    let updated = run(
        "update --infra-bgp-as 65000 --connector-block 203.0.113.0/26 --connector-block 203.0.113.64/26 \
         --application-block 203.0.113.128/26",
        "",
    );
    assert_eq!(data(&updated), hidden(other));
    assert!(updated.stderr_text().ends_with(NOT_LIVE), "{updated:?}");
    assert!(!updated.stderr_text().contains("subnet"), "{updated:?}");

    let new = json!({"infrastructure_subnet": "192.0.2.0/24", "egress_ip_notification_url": "https://hooks.example/new"});
    world.expect(Expect::get(PATH), there.clone());
    world.expect(Expect::put(PATH).json(new.clone()), new.clone());
    let replaced = run("replace --file -", &new.to_string());
    assert_eq!(data(&replaced), new);

    // Only the service sets the key, so a file has none.
    world.expect(Expect::get(PATH), there.clone());
    let export = run("export", "");
    let mut file = data(&export);
    assert_eq!(file.get("api_key"), None);
    assert_eq!(
        file["egress_ip_notification_url"],
        hidden(there.clone())["egress_ip_notification_url"]
    );
    let marked = run("import --file -", &file.to_string());
    assert!(failure(&marked, 1).contains("[redacted]"));
    file.as_object_mut()
        .unwrap()
        .remove("egress_ip_notification_url");
    world.expect(Expect::get(PATH), there.clone());
    let same = run("import --file -", &file.to_string());
    assert!(same.stdout_text().contains("unchanged"), "{same:?}");

    // Without a secret in the address, the file is imported as it is.
    let mut plain = there.clone();
    plain["egress_ip_notification_url"] = "https://hooks.example/egress".into();
    world.expect(Expect::get(PATH), plain.clone());
    let file = run("export", "").stdout_text().into_owned();
    world.expect(Expect::get(PATH), plain);
    let imported = run("import --file -", &file);
    assert!(imported.stdout_text().contains("unchanged"), "{imported:?}");

    for run in [get, updated, replaced, export, marked, same] {
        for text in [run.stdout_text(), run.stderr_text()] {
            assert!(!text.contains("tern-word"), "{text}");
        }
    }
    world.done();
}

#[test]
fn a_new_subnet_comes_with_a_warning() {
    let world = done(World::new(1));
    world.expect(Expect::get(PATH), settings());
    let run = world.run(&format!(
        "{COMMAND} update --infrastructure-subnet 203.0.113.0/24 --dry-run"
    ));
    let said = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{said}");
    assert!(
        said.contains("infrastructure subnet") && said.contains("Palo Alto Networks"),
        "{said}"
    );
    world.done();
}

/// A key in the path makes the whole address a secret. It goes back as it came, and no flag takes one.
#[test]
fn a_key_in_the_path_of_the_address_is_hidden() {
    const KEY: &str = "https://hooks.example/services/T0A1B2C3D/B4E5F6G7H/q8R2sT5uV9wX3yZ6aB1cD4eF";
    let world = done(World::new(2));
    let mut there = settings();
    there["egress_ip_notification_url"] = KEY.into();
    world.expect(Expect::get(PATH), there.clone());
    let get = world.run(&format!("{COMMAND} get --output json"));
    assert_eq!(data(&get)["egress_ip_notification_url"], "[redacted]");

    let mut other = there.clone();
    other["infra_bgp_as"] = "65000".into();
    world.expect(Expect::get(PATH), there);
    world.expect(Expect::put(PATH).json(changeable(&other)), other);
    let update = world.run(&format!("{COMMAND} update --infra-bgp-as 65000"));
    assert_eq!(update.code(), Some(0), "{}", update.stderr_text());

    let typed = world.run(&format!(
        "{COMMAND} update --egress-ip-notification-url {KEY}"
    ));
    assert!(!failure(&typed, 2).contains("q8R2"));
    world.done();
}

/// The SDK refuses more only with the request, and does not say why.
#[test]
fn more_than_100_blocks_are_refused_before_a_request() {
    let world = done(World::new(1));
    world.expect(Expect::get(PATH), settings());
    let blocks: Vec<String> = (0..101).map(|n| format!("203.0.{n}.0/24")).collect();
    let file = json!({"connector-connector-blocks": blocks}).to_string();
    let run = world.run_with(&format!("{COMMAND} import --dry-run --file -"), &file);
    let said = format!("{}{}", run.stdout_text(), run.stderr_text());
    assert_eq!(run.code(), Some(1), "{said}");
    assert!(
        said.contains("connector-connector-blocks") && said.contains("100"),
        "{said}"
    );
    world.done();
}

/// The SDK does not say which field is wrong either.
#[test]
fn a_block_that_the_sdk_would_refuse_is_refused_before_a_request() {
    let world = done(World::new(4));
    for (field, block) in [
        ("connector-connector-blocks", String::new()),
        ("connector-connector-blocks", "  ".into()),
        ("connector-application-blocks", "192.0.2.0/24\n".into()),
        ("connector-application-blocks", "1".repeat(257)),
    ] {
        world.expect(Expect::get(PATH), settings());
        let file = json!({field: ["203.0.113.0/24", block]}).to_string();
        let run = world.run_with(&format!("{COMMAND} import --dry-run --file -"), &file);
        let said = format!("{}{}", run.stdout_text(), run.stderr_text());
        assert_eq!(run.code(), Some(1), "{said}");
        assert!(
            said.contains(&format!("`{field}` has a block that is blank")),
            "{said}"
        );
    }
    world.done();
}
