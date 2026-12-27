//! Settings that exist once, with an API key that only the service sets.

use std::fs;

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::NOT_LIVE;
use crate::{World, data, done, failure};

const PATH: &str = "/config/deployment/v1/shared-infrastructure-settings";
const COMMAND: &str = "sase deployment shared-infrastructure-settings";

/// The form of a real tenant, which is not that of the vendor's document. Nothing that only a change could lose is set.
fn settings() -> Value {
    json!({
        "api_key": "tern-word-1", "captive_portal_redirect_ip_address": "192.0.2.2",
        "connector_application_blocks": [], "connector_application_blocks_v6": [], "connector_connector_blocks": [],
        "connector_connector_blocks_v6": [],
        "egress_ip_notification_url": {"msg": "success", "@status": "success", "result": {"total-count": 0, "url": ""}},
        "folder": "Shared", "infra_bgp_as": "65534", "infrastructure_subnet": "192.0.2.0/24",
        "loopback_ips": ["192.0.2.3"], "tunnel_monitor_ip_address": "",
    })
}

/// With everything that a change could lose, and secrets in it.
fn full() -> Value {
    let mut settings = settings();
    settings["egress_ip_notification_url"] = json!({
        "msg": "invented-account tern-word-2 has one", "@status": "success",
        "result": {"total-count": 1, "url": "https://tern:tern-word-3@hooks.example/egress?token=tern-word-4"},
    });
    for (name, block) in [
        ("connector_application_blocks", "198.51.100.128/25"),
        ("connector_application_blocks_v6", "2001:db8:1::/64"),
        ("connector_connector_blocks", "198.51.100.0/25"),
        ("connector_connector_blocks_v6", "2001:db8:2::/64"),
    ] {
        settings[name] = json!([block]);
    }
    settings
}

fn hidden(mut settings: Value) -> Value {
    settings["api_key"] = "[redacted]".into();
    let answer = &mut settings["egress_ip_notification_url"];
    if answer["msg"] != "success" {
        answer["msg"] = "[redacted]".into();
        answer["result"]["url"] = "https://[redacted]@hooks.example/egress?token=[redacted]".into();
    }
    settings
}

#[track_caller]
fn run(world: &World, words: &str, stdin: &str) -> Run {
    let run = world.run_with(&format!("{COMMAND} {words} --debug"), stdin);
    let mut texts = vec![
        run.stdout_text().into_owned(),
        run.stderr_text().into_owned(),
    ];
    let traces = world.sandbox.home().join(".local/state/scm-cli/traces");
    for trace in fs::read_dir(traces).into_iter().flatten().flatten() {
        texts.extend(fs::read_to_string(trace.path()));
    }
    assert!(texts.len() > 2, "no trace");
    for text in texts {
        assert!(
            !text.contains("tern-word") && !text.contains("invented-account"),
            "{text}"
        );
    }
    run
}

#[test]
fn get_and_export_show_what_the_service_sends_without_its_secrets() {
    let world = done(World::new(6));
    for there in [settings(), full()] {
        world.expect(Expect::get(PATH), there.clone());
        let get = run(&world, "get --output json", "");
        assert_eq!(data(&get), hidden(there.clone()));

        // Only the service sets the key, so a file has none.
        world.expect(Expect::get(PATH), there.clone());
        let mut file = hidden(there.clone());
        file.as_object_mut().unwrap().remove("api_key");
        assert_eq!(data(&run(&world, "export --output json", "")), file);

        world.expect(Expect::get(PATH), there.clone());
        let table = run(&world, "get --output table", "")
            .stdout_text()
            .into_owned();
        assert!(
            table.contains("65534") && table.contains("Application blocks IPv6"),
            "{table}"
        );
    }
    world.done();
}

#[test]
fn the_subnets_and_the_bgp_number_can_be_changed() {
    let world = done(World::new(4));
    let there = settings();
    let mut other = there.clone();
    other["infra_bgp_as"] = "65000".into();
    // Only this is sent.
    let body =
        |number: &str| json!({"infrastructure_subnet": "192.0.2.0/24", "infra_bgp_as": number});
    world.expect(Expect::get(PATH), there.clone());
    world.expect(Expect::put(PATH).json(body("65000")), other.clone());
    let updated = run(&world, "update --infra-bgp-as 65000 --output json", "");
    assert_eq!(data(&updated), hidden(other));
    assert!(updated.stderr_text().ends_with(NOT_LIVE), "{updated:?}");
    assert!(!updated.stderr_text().contains("subnet"), "{updated:?}");

    world.expect(Expect::get(PATH), there.clone());
    world.expect(Expect::put(PATH).json(body("65001")), there.clone());
    let replaced = run(&world, "replace --file -", &body("65001").to_string());
    assert_eq!(replaced.code(), Some(0), "{}", replaced.stderr_text());

    world.expect(Expect::get(PATH), there.clone());
    let file = run(&world, "export", "").stdout_text().into_owned();
    world.expect(Expect::get(PATH), there);
    let same = run(&world, "import --file -", &file);
    assert!(same.stdout_text().contains("unchanged"), "{same:?}");
    world.done();
}

/// Nobody knows in which form the service takes them.
#[test]
fn a_change_that_could_lose_the_blocks_or_the_address_is_refused() {
    let world = done(World::new(7));
    let mut vendors = settings();
    vendors["egress_ip_notification_url"] = "https://hooks.example/egress".into();
    let mut blocks = settings();
    blocks["connector_connector_blocks_v6"] = json!(["2001:db8:2::/64"]);
    let mut same = blocks.clone();
    same.as_object_mut().unwrap().remove("api_key");
    for (there, words, file, name) in [
        (
            full(),
            "update --infra-bgp-as 65000",
            String::new(),
            "`egress_ip_notification_url`",
        ),
        (
            vendors,
            "update --infra-bgp-as 65000 --dry-run",
            String::new(),
            "`egress_ip_notification_url`",
        ),
        (
            blocks.clone(),
            "update --infra-bgp-as 65000",
            String::new(),
            "`connector_connector_blocks_v6`",
        ),
        // This sends also what does not change.
        (
            blocks,
            "replace --file -",
            same.to_string(),
            "`connector_connector_blocks_v6`",
        ),
        (
            full(),
            "replace --file -",
            "infra_bgp_as: '65000'".into(),
            "`connector_application_blocks`",
        ),
    ] {
        world.expect(Expect::get(PATH), there);
        let error = failure(&run(&world, words, &file), 1);
        assert!(
            error.contains(name) && error.contains("which a change could lose"),
            "{error}"
        );
    }
    for name in ["connector_connector_blocks", "connector-connector-blocks"] {
        world.expect(Expect::get(PATH), settings());
        let file = json!({name: ["203.0.113.0/24"]}).to_string();
        let import = run(&world, "import --dry-run --file -", &file);
        let said = format!("{}{}", import.stdout_text(), import.stderr_text());
        assert_eq!(import.code(), Some(1), "{said}");
        assert!(
            said.contains(name) && said.contains("in which form"),
            "{said}"
        );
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

/// The vendor documents a text in the place of the object.
#[test]
fn an_address_without_an_object_around_it_has_its_secrets_hidden() {
    const KEY: &str = "https://hooks.example/services/T0A1B2C3D/B4E5F6G7H/q8R2sT5uV9wX3yZ6aB1cD4eF";
    let world = done(World::new(12));
    for (address, shown) in [
        (
            "https://u:tern-word-5@hooks.example/x?token=tern-word-6",
            "[redacted]",
        ),
        ("https://hooks.example/x?token=tern-word-6", "[redacted]"),
        (KEY, "[redacted]"),
        (
            "https://hooks.example/egress",
            "https://hooks.example/egress",
        ),
    ] {
        let mut there = settings();
        there["egress_ip_notification_url"] = address.into();
        for words in ["get --output json", "export --output json"] {
            world.expect(Expect::get(PATH), there.clone());
            let run = run(&world, words, "");
            assert_eq!(data(&run)["egress_ip_notification_url"], shown, "{words}");
        }
        world.expect(Expect::get(PATH), there);
        let pretty = run(&world, "get", "").stdout_text().into_owned();
        let mut lines = pretty.lines();
        let line = lines.find(|line| line.contains("Egress IP notification URL"));
        assert!(line.is_some_and(|line| line.contains(shown)), "{pretty}");
    }
    world.done();
}

#[test]
fn what_nobody_knows_beside_the_address_is_hidden() {
    let world = done(World::new(1));
    let mut there = settings();
    there["egress_ip_notification_url"] = json!({
        "msg": {"text": "tern-word-7"}, "@status": "success",
        "result": {"total-count": 0, "url": "", "account": "tern-word-8"},
    });
    world.expect(Expect::get(PATH), there);
    let get = run(&world, "get --output json", "");
    let shown = json!({
        "msg": {"text": "[redacted]"}, "@status": "success",
        "result": {"total-count": 0, "url": "", "account": "[redacted]"},
    });
    assert_eq!(data(&get)["egress_ip_notification_url"], shown);
    world.done();
}

/// Whether or not the answer has the one field that no file has.
#[test]
fn an_unchanged_file_is_no_change_beside_blocks() {
    let world = done(World::new(6));
    let mut there = settings();
    there["connector_connector_blocks"] = json!(["198.51.100.0/25"]);
    let mut without_key = there.clone();
    without_key.as_object_mut().unwrap().remove("api_key");
    let file = without_key.to_string();
    for there in [there, without_key] {
        world.expect(Expect::get(PATH), there.clone());
        let import = run(&world, "import --output json --file -", &file);
        assert_eq!(data(&import)[0]["result"], "unchanged");
        for words in ["replace --file -", "replace --dry-run --file -"] {
            world.expect(Expect::get(PATH), there.clone());
            let error = failure(&run(&world, words, &file), 1);
            assert!(
                error.contains("`connector_connector_blocks`, which a change could lose"),
                "{error}"
            );
        }
    }
    world.done();
}

/// A key in the path makes the whole address a secret.
#[test]
fn a_key_in_the_path_of_the_address_is_hidden() {
    const KEY: &str = "https://hooks.example/services/T0A1B2C3D/B4E5F6G7H/q8R2sT5uV9wX3yZ6aB1cD4eF";
    let world = done(World::new(1));
    let mut there = settings();
    there["egress_ip_notification_url"]["result"]["url"] = KEY.into();
    world.expect(Expect::get(PATH), there);
    let get = run(&world, "get --output json", "");
    let shown = &data(&get)["egress_ip_notification_url"]["result"]["url"];
    assert_eq!(*shown, "[redacted]");
    world.done();
}
