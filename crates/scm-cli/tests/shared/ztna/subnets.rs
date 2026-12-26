use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::{API, LAST, asks, in_region, page};
use crate::{World, data, failure};

const SUBNETS: &str = "subnets";

/// The vendor's document has one text in `ip_subnets`, and the SDK a list.
fn subnet(id: &str, ip_subnets: Value) -> Value {
    json!({
        "oid": id, "name": "pier", "description": "The pier", "group": "g1,g2", "ip_subnets": ip_subnets,
        "app_enabled": true, "icmp_allowed": false, "created_time": "2026-03-01T00:00:00Z",
        "updated_time": "2026-03-01T00:00:00Z",
    })
}

fn one(method: fn(String) -> Expect, id: &str) -> Expect {
    in_region(method(format!("{API}/{SUBNETS}/{id}")))
}

#[test]
fn either_form_of_the_subnets_is_shown_as_it_came() {
    for ip_subnets in [
        json!("192.0.2.0/24"),
        json!(["192.0.2.0/24", "198.51.100.0/24"]),
    ] {
        let world = World::ztna(3);
        let item = subnet("s1", ip_subnets.clone());
        let mut shown = item.clone();
        shown["group"] = json!(["g1", "g2"]);
        let filter = r#"{"field":"name","filter":"pier"}"#;
        world.expect(
            asks(SUBNETS, "100", "0").query("filters", filter),
            page(std::slice::from_ref(&item), 1),
        );
        let list = world.run("sase ztna subnets list --filter name=pier --output json");
        assert_eq!(data(&list), json!([shown]));
        world.expect(
            asks(SUBNETS, "100", "0"),
            page(std::slice::from_ref(&item), 1),
        );
        let table = world.run("sase ztna subnets list --output table");
        for text in ["Subnets", "192.0.2.0/24", "pier", "s1"] {
            assert!(table.stdout_text().contains(text), "{text}: {table:?}");
        }
        world.expect(
            asks(SUBNETS, "100", "0"),
            page(std::slice::from_ref(&item), 1),
        );
        world.expect(one(Expect::get, "s1"), item);
        let get = world.run("sase ztna subnets get pier --output json");
        assert_eq!(data(&get)["ip_subnets"], ip_subnets);
        world.done();
    }
}

/// `ip_subnets` would be in each of these requests (decision C8).
#[test]
fn what_would_send_the_field_in_dispute_is_held_back() {
    let world = World::ztna(0);
    let help = world.run("sase ztna subnets --help");
    let help = help
        .stdout_text()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for text in [
        "Nobody has seen this work with a real tenant yet: the only one that was asked refused every list",
        "`create`, `update`, `replace` and `import` are held back, because each of them would",
        "`export` is held back too, because no command would take its file",
        "`subnets list --all --output json` has the data",
    ] {
        assert!(help.contains(text), "{text}: {help}");
    }
    for words in [
        "create --name x",
        "update x --name y",
        "replace x",
        "export",
        "import",
    ] {
        failure(&world.run(&format!("sase ztna subnets {words}")), 2);
    }
    world.done();
}

#[test]
fn a_deletion_is_only_requested_and_never_touches_a_shared_name() {
    let world = World::ztna(4);
    let item = |id| subnet(id, json!("192.0.2.0/24"));
    world.expect(
        asks(SUBNETS, "100", "0"),
        page(&[item("s1"), item("s2")], 2),
    );
    let error = failure(&world.run("sase ztna subnets delete pier --force"), 1);
    assert!(error.contains("2 items match"), "{error}");
    world.expect(asks(SUBNETS, "100", "0"), page(&[item("s1")], 1));
    let dry = world.run("sase ztna subnets delete pier --dry-run");
    assert!(
        dry.stderr_text().contains("which scm cannot make again"),
        "{dry:?}"
    );
    world.expect(asks(SUBNETS, "100", "0"), page(&[item("s1")], 1));
    world.expect_nothing(one(Expect::delete, "s1"), 202);
    let run = world.run("sase ztna subnets delete pier --force");
    assert_eq!(
        run.stderr_text(),
        format!(
            "requested the deletion of the subnet pier (ID s1); `subnets list` shows whether it is still there\n{LAST}"
        )
    );
    world.done();
}

/// Read without the SDK's types, so the error has to get what is known of the service in another way.
#[test]
fn an_error_says_that_the_license_can_be_missing_and_a_strange_list_is_one() {
    let world = World::ztna(1);
    world.expect_status(asks(SUBNETS, "100", "0"), 424, json!({}));
    let error = failure(&world.run("sase ztna subnets list"), 1);
    let license = "a tenant without the license for ZTNA Connector gets this answer too";
    assert!(error.contains(license), "{error}");
    assert!(!error.contains("may already have acted"), "{error}");
    world.done();

    let world = World::ztna(1);
    world.expect(asks(SUBNETS, "100", "0"), json!({"data": []}));
    let error = failure(&world.run("sase ztna subnets list"), 1);
    assert!(error.contains("did not say how many items"), "{error}");
    world.done();
}
