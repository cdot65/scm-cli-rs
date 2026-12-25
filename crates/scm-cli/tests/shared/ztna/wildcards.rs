use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::{API, LAST, asks, in_region, page};
use crate::{World, data, failure};

const WILDCARDS: &str = "wildcards";
const GROUPS: &[(&str, &str)] = &[("g1", "Harbour"), ("g2", "Quay")];

/// Only a wildcard has its ID at `id`. The SDK does not name the ports and the probe.
fn wildcard(id: &str, name: &str) -> Value {
    json!({
        "id": id, "name": name, "description": "All cranes", "group": "g1,g2", "fqdn": "*.example.com",
        "tcp_port": "443", "udp_port": "53", "probe_type": "tcp_ping", "probe_port": "443", "app_enabled": true,
        "icmp_allowed": true, "enable_policy": false, "use_dc_ip": false, "applications": {"a1": "crane"},
        "created_time": "2026-03-01T00:00:00Z", "updated_time": "2026-03-01T00:00:00Z",
    })
}

fn sent(name: &str) -> Value {
    let mut body = wildcard("w1", name);
    for field in ["id", "applications", "created_time", "updated_time"] {
        body.as_object_mut().map(|fields| fields.remove(field));
    }
    body
}

fn one(method: fn(String) -> Expect, id: &str) -> Expect {
    in_region(method(format!("{API}/{WILDCARDS}/{id}")))
}

fn posts(body: Value) -> Expect {
    in_region(Expect::post(format!("{API}/{WILDCARDS}"))).json(body)
}

impl World {
    fn lists_wildcards(&self, items: &[Value]) {
        self.expect(asks(WILDCARDS, "100", "0"), page(items, items.len()));
    }
}

#[test]
fn create_sends_every_field_and_finds_the_new_wildcard() {
    let world = World::ztna(2);
    world.lists_groups(GROUPS);
    world.lists_wildcards(&[wildcard("w1", "cranes")]);
    world.expect_nothing(posts(sent("cranes")), 201);
    world.lists_wildcards(&[wildcard("w1", "cranes"), wildcard("w2", "cranes")]);
    world.expect(one(Expect::get, "w2"), wildcard("w2", "cranes"));
    let run = world.run_words(&[
        "sase",
        "ztna",
        WILDCARDS,
        "create",
        "--name",
        "cranes",
        "--description",
        "All cranes",
        "--group",
        "Harbour",
        "--group",
        "Quay",
        "--fqdn",
        "*.example.com",
        "--tcp-port",
        "443",
        "--udp-port",
        "53",
        "--probe-type",
        "tcp_ping",
        "--probe-port",
        "443",
        "--app-enabled",
        "true",
        "--icmp-allowed",
        "true",
        "--enable-policy",
        "false",
        "--use-dc-ip",
        "false",
        "--output",
        "json",
    ]);
    let mut shown = wildcard("w2", "cranes");
    shown["group"] = json!(["g1", "g2"]);
    assert_eq!(data(&run), shown);
    assert_eq!(
        run.stderr_text(),
        format!("created the wildcard cranes\n{LAST}")
    );

    world.lists_groups(GROUPS);
    let run = world.run(
        "sase ztna wildcards create --name cranes --group g1 --fqdn *.example.com --dry-run --output json",
    );
    assert_eq!(
        data(&run),
        json!({"name": "cranes", "group": ["g1"], "fqdn": "*.example.com"})
    );
    assert!(
        run.stderr_text().contains(
            "`app_enabled` is not true, so the wildcard is off: `update` with `--app-enabled true` turns it on; \
             `icmp_allowed` is not given, so the service allows ICMP; *.example.com has no port, so the service takes \
             TCP 443"
        ),
        "{run:?}"
    );
    world.done();
}

#[test]
fn a_change_keeps_what_the_sdk_does_not_name_and_the_fqdn_stays() {
    let world = World::ztna(2);
    let before = wildcard("w1", "cranes");
    world.lists_wildcards(std::slice::from_ref(&before));
    world.expect(one(Expect::get, "w1"), before.clone());
    let mut put = sent("cranes");
    put.as_object_mut().map(|fields| fields.remove("fqdn"));
    put["udp_port"] = json!("5353");
    world.expect_nothing(one(Expect::put, "w1").json(put), 200);
    let mut after = before.clone();
    after["udp_port"] = json!("5353");
    world.expect(one(Expect::get, "w1"), after);
    let run = world.run("sase ztna wildcards update cranes --udp-port 5353 --output json");
    assert_eq!(data(&run)["udp_port"], "5353");
    assert_eq!(
        run.stderr_text(),
        format!("updated the wildcard cranes (ID w1)\n{LAST}")
    );

    world.lists_wildcards(std::slice::from_ref(&before));
    world.expect(one(Expect::get, "w1"), before.clone());
    let file = json!({"name": "cranes", "group": ["g1", "g2"], "fqdn": "*.example.org"});
    let run = world.run_with(
        "sase ztna wildcards replace cranes --file -",
        &file.to_string(),
    );
    let error = failure(&run, 1);
    assert!(
        error.contains("`fqdn` is not what the item has, and only `create` can set it"),
        "{error}"
    );
    world.done();
}

#[test]
fn an_unchanged_export_is_imported_as_unchanged() {
    let world = World::ztna(2);
    world.lists_wildcards(&[wildcard("w1", "cranes")]);
    let export = world.run("sase ztna wildcards export");
    assert_eq!(export.code(), Some(0), "{export:?}");
    world.lists_wildcards(&[wildcard("w1", "cranes")]);
    let import = world.run_with(
        "sase ztna wildcards import --output json --file -",
        &export.stdout_text(),
    );
    assert_eq!(
        data(&import),
        json!([{"item": "cranes", "result": "unchanged", "detail": null}])
    );
    world.done();
}

#[test]
fn a_name_that_two_have_is_never_touched_and_a_deletion_is_only_requested() {
    let world = World::ztna(3);
    world.lists_wildcards(&[wildcard("w1", "cranes"), wildcard("w2", "cranes")]);
    let error = failure(&world.run("sase ztna wildcards delete cranes --force"), 1);
    assert!(error.contains("2 items match"), "{error}");
    world.lists_wildcards(&[wildcard("w1", "cranes")]);
    world.expect_nothing(one(Expect::delete, "w1"), 202);
    let run = world.run("sase ztna wildcards delete w1 --force");
    assert_eq!(
        run.stderr_text(),
        format!(
            "requested the deletion of the wildcard cranes (ID w1); `wildcards list` shows whether it is still \
             there\n{LAST}"
        )
    );
    world.done();
}

/// The service fills in what a file leaves out, as the vendor documents it.
#[test]
fn a_replace_takes_the_documented_defaults_and_no_other_value() {
    let before = wildcard("w1", "cranes");
    let after = |odd: Value| {
        let mut after = before.clone();
        let defaults = json!({
            "description": null, "tcp_port": "443", "udp_port": null, "probe_type": null, "probe_port": null,
            "app_enabled": false, "icmp_allowed": true, "enable_policy": false, "use_dc_ip": false,
        });
        for changes in [defaults, odd] {
            for (name, value) in changes.as_object().into_iter().flatten() {
                after[name] = value.clone();
            }
        }
        after
    };
    for (odd, wrong) in [
        (json!({}), None),
        (json!({"tcp_port": "8000"}), Some("tcp_port")),
        (json!({"icmp_allowed": false}), Some("icmp_allowed")),
        (json!({"enable_policy": true}), Some("enable_policy")),
    ] {
        let world = World::ztna(1);
        world.lists_wildcards(std::slice::from_ref(&before));
        world.expect(one(Expect::get, "w1"), before.clone());
        let put = json!({"name": "cranes", "group": "g1,g2"});
        world.expect_nothing(one(Expect::put, "w1").json(put), 200);
        world.expect(one(Expect::get, "w1"), after(odd));
        let run = world.run_with(
            "sase ztna wildcards replace cranes --file -",
            &json!({"name": "cranes", "group": ["g1", "g2"]}).to_string(),
        );
        match wrong {
            None => assert_eq!(run.code(), Some(0), "{run:?}"),
            Some(field) => {
                let error = failure(&run, 1);
                assert!(
                    error.contains(&format!("`{field}` is not what")),
                    "{field}: {error}"
                );
            }
        }
        world.done();
    }
}
