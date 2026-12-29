//! `firewalls network`: what only Ethernet, aggregate and DHCP interfaces do, and the interface management profiles and
//! DNS proxies, which `scm` only shows and deletes.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::zones_and_interfaces::{AGGREGATE, DHCP, ETHERNET, TRIED, all, item, one, path, put};
use crate::{NOT_LIVE, World, data, done, failure, id, named, sent, texas};

const MANAGEMENT: &str = "interface-management-profiles";
const DNS: &str = "dns-proxies";
const PASSWORD: &str = "invented-pppoe-1";
const TOKEN: &str = "invented-ddns-1";

fn words(resource: &str, verb: &str) -> String {
    format!("firewalls network {resource} {verb}")
}

/// An interface with `fields` and nothing else but what tells which it is.
fn bare(fields: Value) -> Value {
    let mut item = json!({"id": id(1), "name": "$office", "folder": "Texas"});
    let fields = fields.as_object().cloned().unwrap_or_default();
    if let Some(item) = item.as_object_mut() {
        item.extend(fields);
    }
    item
}

/// Everything about PPPoE that the vendor's specification has.
fn pppoe() -> Value {
    bare(json!({"layer3": {"mtu": 1492, "pppoe": {
        "enable": true, "username": "office@example.com", "password": PASSWORD, "authentication": "CHAP",
        "static_address": {"ip": "192.0.2.7"}, "default_route_metric": 10, "access_concentrator": "ac",
        "service": "dsl", "passive": {"enable": false},
    }}}))
}

fn with_ddns(resource: &str) -> Value {
    let mut item = item(resource);
    item["layer3"]["ddns_config"] = json!({
        "ddns_enabled": true, "ddns_vendor": "example", "ddns_cert_profile": "ca",
        "ddns_hostname": "office.example.com", "ddns_vendor_config": TOKEN,
    });
    item
}

#[track_caller]
fn hides(run: &Run, secrets: &[&str]) {
    let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
    for secret in secrets {
        assert!(!shown.contains(secret), "{shown}");
    }
}

/// Imports `file` where the service has `there`, first as a dry run, and expects that `changed` is sent.
#[track_caller]
fn imports(resource: &str, there: &Value, file: &Value, changed: &Value, detail: &str) {
    let world = done(World::new(2));
    for (flag, result) in [(" --dry-run", "would update"), ("", "updated")] {
        world.expect(texas(&path(resource), "200", "0"), all(there));
        world.expect(one(resource), there.clone());
        if flag.is_empty() {
            world.expect(put(resource, changed), changed.clone());
        }
        let import = words(resource, "import --file - --output json");
        let run = world.run_with(&format!("{import}{flag}"), &json!([file]).to_string());
        let report = data(&run);
        assert_eq!(report[0]["result"], result, "{report}");
        assert_eq!(report[0]["detail"], detail, "{report}");
        hides(&run, &[PASSWORD, TOKEN]);
    }
    world.done();
}

#[test]
fn flags_make_each_kind() {
    let layer3 = json!({"mtu": 1500, "interface_management_profile": "ping"});
    let cases = [
        (
            ETHERNET,
            "--default-value ethernet1/1 --comment Office --link-speed 1000 --link-duplex full --link-state up \
             --mtu 1500 --management-profile ping",
            json!({
                "default_value": "ethernet1/1", "comment": "Office", "link_speed": "1000", "link_duplex": "full",
                "link_state": "up", "layer3": layer3,
            }),
        ),
        (
            ETHERNET,
            "--vlan-tag 100 --lldp-enable true",
            json!({"layer2": {"vlan_tag": "100", "lldp": {"enable": true}}}),
        ),
        (
            AGGREGATE,
            "--default-value ae1 --comment Office --mtu 1500 --management-profile ping",
            json!({"default_value": "ae1", "comment": "Office", "layer3": layer3}),
        ),
        (
            AGGREGATE,
            "--vlan-tag 100",
            json!({"layer2": {"vlan_tag": "100"}}),
        ),
        (
            DHCP,
            "--server-mode auto --ip-pool 192.0.2.0/25 --ip-pool 192.0.2.200 --probe-ip true",
            json!({"server": {"mode": "auto", "ip_pool": ["192.0.2.0/25", "192.0.2.200"], "probe_ip": true}}),
        ),
        (
            DHCP,
            "--relay-server 192.0.2.3 --relay-server 192.0.2.4 --relay-enabled true",
            json!({"relay": {"ip": {"server": ["192.0.2.3", "192.0.2.4"], "enabled": true}}}),
        ),
    ];
    let world = done(World::new(cases.len()));
    for (resource, flags, fields) in cases {
        let there = bare(fields);
        world.expect(
            Expect::post(path(resource)).json(sent(&there)),
            there.clone(),
        );
        let create = words(resource, "create --name $office --folder Texas");
        let created = world.run(&format!("{create} {flags} --output json"));
        assert_eq!(data(&created), there, "{resource}");
    }
    world.done();
}

#[test]
fn the_pppoe_password_comes_from_standard_input_or_a_file_and_never_shows() {
    let there = bare(json!({"layer3": {"pppoe": {"username": "office", "password": PASSWORD}}}));
    let mut hidden = there.clone();
    hidden["layer3"]["pppoe"]["password"] = "[redacted]".into();
    let world = done(World::new(2 + 4));
    let file = done(world.sandbox.write_config("password", PASSWORD));
    let from_file = format!("--pppoe-password-file {}", file.display());
    let create = words(
        ETHERNET,
        "create --name $office --folder Texas --pppoe-username office",
    );
    for (flag, stdin) in [("--pppoe-password-stdin", PASSWORD), (&from_file, "")] {
        world.expect(
            Expect::post(path(ETHERNET)).json(sent(&there)),
            there.clone(),
        );
        let run = world.run_with(&format!("{create} {flag} --output json --debug"), stdin);
        assert_eq!(data(&run), hidden);
        hides(&run, &[PASSWORD]);
    }
    failure(
        &world.run(&format!("{create} --pppoe-password {PASSWORD}")),
        2,
    );

    // Also under a name that nobody has told `scm` of, as a text and inside something else.
    let mut there = pppoe();
    there["layer3"]["pppoe"]["older"] = "invented-older-2".into();
    there["layer3"]["pppoe"]["more"] = json!({"entries": ["invented-deep-3"]});
    let secrets = [PASSWORD, "invented-older-2", "invented-deep-3"];
    world.expect(texas(&path(ETHERNET), "100", "0"), all(&there));
    world.expect(one(ETHERNET), there.clone());
    world.expect(one(ETHERNET), there.clone());
    world.expect(texas(&path(ETHERNET), "200", "0"), all(&there));
    let get = format!("get {}", id(1));
    for verb in [
        "list --folder Texas --output json --debug",
        &format!("{get} --output json --debug"),
        &format!("{get} --output pretty"),
        "export --folder Texas",
    ] {
        let run = world.run(&words(ETHERNET, verb));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        hides(&run, &secrets);
        if verb != "list --folder Texas --output json --debug" {
            assert!(run.stdout_text().contains("office@example.com"), "{run:?}");
        }
    }
    // In the wrong place of a file it is one too.
    for wrong in [
        json!(PASSWORD),
        json!([PASSWORD]),
        json!({"password": [PASSWORD]}),
    ] {
        let file = bare(json!({"layer3": {"pppoe": wrong}}));
        let run = world.run_with(
            &words(ETHERNET, "create --file -"),
            &sent(&file).to_string(),
        );
        failure(&run, 1);
        hides(&run, &[PASSWORD]);
    }
    world.done();
}

#[test]
fn each_change_needs_the_pppoe_password_again() {
    let there = pppoe();
    let mut changed = there.clone();
    changed["comment"] = "New".into();
    changed["layer3"]["pppoe"]["password"] = "invented-new-9".into();
    let world = done(World::new(6));
    let update = words(
        ETHERNET,
        &format!("update {} --comment New --output json", id(1)),
    );
    // Neither what the service sends, nor its mask, nor an empty text is ever sent back.
    for password in [PASSWORD, "********", ""] {
        let mut now = there.clone();
        now["layer3"]["pppoe"]["password"] = password.into();
        world.expect(one(ETHERNET), now);
        let run = world.run(&update);
        let error = failure(&run, 1);
        assert!(error.contains("`layer3.pppoe.password`"), "{error}");
        assert!(error.contains("--pppoe-password-stdin"), "{error}");
        hides(&run, &[PASSWORD, "****"]);
    }
    world.expect(one(ETHERNET), there.clone());
    world.expect(put(ETHERNET, &changed), changed.clone());
    let run = world.run_with(
        &format!("{update} --pppoe-password-stdin"),
        "invented-new-9",
    );
    assert_eq!(data(&run)["comment"], "New");
    hides(&run, &["invented-new-9", PASSWORD]);

    // A field that nobody knows can be a secret too.
    let mut older = there.clone();
    older["layer3"]["pppoe"]["older"] = "invented-older-2".into();
    world.expect(one(ETHERNET), older);
    let run = world.run_with(&format!("{update} --pppoe-password-stdin"), PASSWORD);
    let error = failure(&run, 1);
    assert!(error.contains("layer3.pppoe.older"), "{error}");

    // A file for `replace` without it.
    let mut file = there.clone();
    file["layer3"]["pppoe"]
        .as_object_mut()
        .unwrap()
        .remove("password");
    world.expect(one(ETHERNET), there);
    let replace = words(ETHERNET, &format!("replace {} --file -", id(1)));
    let error = failure(&world.run_with(&replace, &file.to_string()), 1);
    assert!(error.contains("`layer3.pppoe.password`"), "{error}");
    world.done();
}

#[test]
fn a_new_interface_with_pppoe_needs_a_user_and_a_password() {
    let world = done(World::new(0));
    for (field, value) in [
        ("password", None),
        ("password", Some(Value::Null)),
        ("password", Some("".into())),
        ("username", None),
        ("username", Some("".into())),
    ] {
        let mut file = sent(&pppoe());
        let fields = file["layer3"]["pppoe"].as_object_mut().unwrap();
        fields.remove(field);
        fields.extend(value.map(|value| (field.to_owned(), value)));
        let create = words(ETHERNET, "create --file - --dry-run");
        let run = world.run_with(&create, &file.to_string());
        let error = failure(&run, 1);
        let says = format!("`layer3.pppoe.{field}` is required");
        assert!(error.contains(&says), "{error}");
        hides(&run, &[PASSWORD]);
    }
    world.done();
}

/// The SDK cannot read an answer without the password, and its own error does not say why.
#[test]
fn an_answer_without_the_pppoe_password_names_the_cause() {
    let world = done(World::new(4));
    let mut lacks = pppoe();
    lacks["layer3"]["pppoe"]
        .as_object_mut()
        .unwrap()
        .remove("password");
    let says = "without its PPPoE password";
    world.expect(texas(&path(ETHERNET), "100", "0"), all(&lacks));
    world.expect(one(ETHERNET), lacks.clone());
    for verb in ["list --folder Texas", &format!("get {}", id(1))] {
        let error = failure(&world.run(&words(ETHERNET, verb)), 1);
        assert!(error.contains(says), "{error}");
    }
    let there = pppoe();
    world.expect(
        Expect::post(path(ETHERNET)).json(sent(&there)),
        lacks.clone(),
    );
    world.expect(one(ETHERNET), there.clone());
    world.expect(put(ETHERNET, &there), lacks);
    for verb in ["create --file -", &format!("replace {} --file -", id(1))] {
        let run = world.run_with(&words(ETHERNET, verb), &there.to_string());
        let error = failure(&run, 1);
        assert!(error.contains("may be saved all the same"), "{error}");
        assert!(error.contains("PPPoE password"), "{error}");
        hides(&run, &[PASSWORD]);
    }
    world.done();
}

/// In YAML, which `export` writes unless told otherwise.
#[test]
fn an_export_of_each_form_is_imported_as_unchanged() {
    let mut no_password = pppoe();
    no_password["layer3"]["pppoe"]["password"] = "".into();
    let dhcp = json!({"enable": true, "create_default_route": false, "send_hostname": {"enable": true, "hostname": "h"}});
    let vlan =
        json!({"vlan_object": "office", "netflow_profile": "flows", "lacp": {"enable": true}});
    let cases = [
        (ETHERNET, no_password),
        (ETHERNET, bare(json!({"tap": {}}))),
        (ETHERNET, bare(json!({"tap": {"netflow_profile": "flows"}}))),
        (
            ETHERNET,
            bare(json!({"aggregate_group": "$ae1", "link_speed": "10"})),
        ),
        (
            ETHERNET,
            bare(json!({"layer2": {"vlan_tag": "100", "lldp": {"enable": true}}})),
        ),
        (ETHERNET, bare(json!({"layer3": {"dhcp_client": dhcp}}))),
        (ETHERNET, bare(json!({}))),
        (AGGREGATE, bare(json!({"layer2": vlan}))),
        (AGGREGATE, bare(json!({"layer3": {"dhcp_client": dhcp}}))),
        (
            DHCP,
            bare(json!({"relay": {"ip": {"enabled": true, "server": ["192.0.2.3"]}}})),
        ),
        (
            DHCP,
            bare(json!({"server": {"option": {"lease": {"unlimited": {}}}}})),
        ),
        (DHCP, bare(json!({}))),
    ];
    let world = done(World::new(2 * cases.len()));
    for (resource, there) in cases {
        world.expect(texas(&path(resource), "200", "0"), all(&there));
        let export = world.run(&words(resource, "export --folder Texas"));
        assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
        world.expect(texas(&path(resource), "200", "0"), all(&there));
        let import = words(resource, "import --file - --output json");
        let report = data(&world.run_with(&import, &export.stdout_text()));
        assert_eq!(report[0]["result"], "unchanged", "{report}");
    }
    world.done();
}

/// An export has a mark in the place of the password, and the import works once the password is there.
#[test]
fn an_export_with_pppoe_needs_its_password() {
    let there = pppoe();
    let world = done(World::new(2));
    world.expect(texas(&path(ETHERNET), "200", "0"), all(&there));
    let export = world.run(&words(ETHERNET, "export --folder Texas"));
    let export = export.stdout_text().into_owned();
    let import = words(ETHERNET, "import --file - --output json");
    let error = failure(&world.run_with(&import, &export), 1);
    assert!(error.contains("put in the secret"), "{error}");
    world.expect(texas(&path(ETHERNET), "200", "0"), all(&there));
    let file = export
        .replace("'[redacted]'", PASSWORD)
        .replace("[redacted]", PASSWORD);
    let report = data(&world.run_with(&import, &file));
    assert_eq!(report[0]["result"], "unchanged", "{report}");
    world.done();
}

#[test]
fn a_change_says_which_address_dhcp_pppoe_or_layer_it_takes_out() {
    let had = "which had `192.0.2.1/24`, `$office`";
    for resource in [ETHERNET, AGGREGATE] {
        let there = item(resource);
        let mut changed = there.clone();
        let layer3 = changed["layer3"].as_object_mut().unwrap();
        layer3.remove("ip");
        layer3.insert("dhcp_client".into(), json!({"enable": true}));
        let file = bare(json!({"layer3": {"dhcp_client": {"enable": true}}}));
        let detail = format!("`layer3.dhcp_client` takes the place of `layer3.ip`, {had}");
        imports(resource, &there, &file, &changed, &detail);

        let mut changed = there.clone();
        changed["layer3"]["ip"] = json!([{"name": "192.0.2.1/24"}]);
        let file = bare(json!({"layer3": {"ip": [{"name": "192.0.2.1/24"}]}}));
        let detail = "this takes `$office` out of `layer3.ip`";
        imports(resource, &there, &file, &changed, detail);

        let mut changed = there.clone();
        changed["layer3"].as_object_mut().unwrap().remove("ip");
        changed["layer3"]["ip"] = Value::Null;
        let file = bare(json!({"layer3": {"ip": null}}));
        let detail = format!("this takes out `layer3.ip`, {had}");
        imports(resource, &there, &file, &changed, &detail);

        let mut changed = there.clone();
        changed.as_object_mut().unwrap().remove("layer3");
        changed["layer2"] = json!({"vlan_tag": "7"});
        let file = bare(json!({"layer2": {"vlan_tag": "7"}}));
        let world = done(World::new(1));
        world.expect(texas(&path(resource), "200", "0"), all(&there));
        world.expect(one(resource), there.clone());
        let import = words(resource, "import --file - --dry-run --output json");
        let report = data(&world.run_with(&import, &json!([file]).to_string()));
        let detail = report[0]["detail"].as_str().unwrap_or_default();
        let says = "`layer2` takes the place of `layer3`, which had ";
        assert!(detail.contains(says), "{report}");
        assert!(
            detail.contains("`ip` (`192.0.2.1/24`, `$office`)"),
            "{report}"
        );
        world.done();
    }

    let mut there = pppoe();
    let mut changed = bare(json!({"layer3": {"mtu": 1492, "ip": [{"name": "192.0.2.1/24"}]}}));
    let file = bare(json!({"layer3": {"ip": [{"name": "192.0.2.1/24"}]}}));
    let detail = "`layer3.ip` takes the place of `layer3.pppoe`";
    imports(ETHERNET, &there, &file, &changed, detail);
    there["layer3"]["ddns_config"] = with_ddns(ETHERNET)["layer3"]["ddns_config"].clone();
    changed = bare(json!({"aggregate_group": "$ae1"}));
    let detail =
        "`aggregate_group` takes the place of `layer3`, which had `ddns_config`, `mtu`, `pppoe`";
    imports(ETHERNET, &there, &changed, &changed, detail);
    let detail = "`tap` takes the place of `aggregate_group`, which was `$ae1`";
    let tap = bare(json!({"tap": {}}));
    imports(ETHERNET, &changed, &tap, &tap, detail);

    let there = bare(json!({"layer2": {"vlan_object": "office"}}));
    let changed = bare(json!({"layer2": {"vlan_tag": "7"}}));
    let detail = "`layer2.vlan_tag` takes the place of `layer2.vlan_object`, which was `office`";
    imports(AGGREGATE, &there, &changed, &changed, detail);
}

#[test]
fn a_dhcp_interface_is_a_server_or_a_relay() {
    let there =
        bare(json!({"server": {"mode": "auto", "ip_pool": ["192.0.2.0/25", "192.0.2.200"]}}));
    let relay = bare(json!({"relay": {"ip": {"enabled": true, "server": ["192.0.2.3"]}}}));
    let detail = "`relay` takes the place of `server`, which had `ip_pool`, `mode`";
    imports(DHCP, &there, &relay, &relay, detail);
    let less = bare(json!({"server": {"mode": "auto", "ip_pool": ["192.0.2.200"]}}));
    let detail = "this takes `192.0.2.0/25` out of `server.ip_pool`";
    imports(DHCP, &there, &less, &less, detail);

    let timeout =
        bare(json!({"server": {"option": {"gateway": "192.0.2.1", "lease": {"timeout": 60}}}}));
    let unlimited =
        bare(json!({"server": {"option": {"gateway": "192.0.2.1", "lease": {"unlimited": {}}}}}));
    let detail = "`server.option.lease.unlimited` takes the place of `server.option.lease.timeout`";
    let file = bare(json!({"server": {"option": {"lease": {"unlimited": {}}}}}));
    imports(DHCP, &timeout, &file, &unlimited, detail);
}

#[test]
fn a_dhcp_server_that_loses_a_whole_list_says_so() {
    let there = item(DHCP);
    let detail = "this takes out `server.ip_pool`, which had `192.0.2.10-192.0.2.20`, `192.0.2.128/25`; \
                  this takes out `server.reserved`, which had `192.0.2.30`";
    let mut nulls = there.clone();
    nulls["server"]["ip_pool"] = Value::Null;
    nulls["server"]["reserved"] = Value::Null;
    let file = bare(json!({"server": {"ip_pool": null, "reserved": null}}));
    imports(DHCP, &there, &file, &nulls, detail);

    let mut left_out = there.clone();
    let server = left_out["server"].as_object_mut().unwrap();
    server.remove("ip_pool");
    server.remove("reserved");
    let world = done(World::new(4));
    for file in [&left_out, &nulls] {
        for flag in [" --dry-run", ""] {
            world.expect(one(DHCP), there.clone());
            if flag.is_empty() {
                world.expect(put(DHCP, file), file.clone());
            }
            let replace = format!("replace {} --file -{flag}", id(1));
            let run = world.run_with(&words(DHCP, &replace), &file.to_string());
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            assert!(run.stderr_text().contains(detail), "{}", run.stderr_text());
        }
    }
    world.done();
}

/// Whoever types `--mtu` does not mean that the whole other layer goes.
#[test]
fn a_flag_does_not_change_the_layer_or_the_kind() {
    let layer2 = || bare(json!({"layer2": {"vlan_tag": "7"}}));
    let layer3 = || bare(json!({"layer3": {"mtu": 1500}}));
    let cases = [
        (ETHERNET, layer2(), "--mtu 1400", "layer2"),
        (ETHERNET, layer3(), "--vlan-tag 7", "layer3"),
        (ETHERNET, bare(json!({"tap": {}})), "--mtu 1400", "tap"),
        (
            ETHERNET,
            bare(json!({"aggregate_group": "$ae1"})),
            "--mtu 1400 --name $other",
            "aggregate_group",
        ),
        (ETHERNET, layer2(), "--mtu 1400 --name $office", "layer2"),
        (AGGREGATE, layer2(), "--management-profile ping", "layer2"),
        (DHCP, item(DHCP), "--relay-server 192.0.2.3", "server"),
        (
            DHCP,
            item(DHCP),
            "--relay-server 192.0.2.3 --name $office",
            "server",
        ),
    ];
    let world = done(World::new(cases.len()));
    for (resource, there, flags, has) in cases {
        world.expect(one(resource), there);
        let update = words(resource, &format!("update {} {flags}", id(1)));
        let error = failure(&world.run(&update), 1);
        assert!(error.contains(&format!("it has `{has}`")), "{error}");
        assert!(error.contains("`import`"), "{error}");
    }
    world.done();
}

#[test]
fn a_file_can_change_the_layer_and_the_name_at_once() {
    let world = done(World::new(1));
    let there = bare(json!({"layer2": {"vlan_tag": "7"}}));
    let mut changed = bare(json!({"layer3": {"mtu": 1400}}));
    changed["name"] = "$other".into();
    world.expect(one(ETHERNET), there);
    world.expect(put(ETHERNET, &changed), changed.clone());
    let replace = words(ETHERNET, &format!("replace {} --file -", id(1)));
    let run = world.run_with(&replace, &changed.to_string());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let says = "`layer3` takes the place of `layer2`, which had `vlan_tag`";
    assert!(run.stderr_text().contains(says), "{}", run.stderr_text());
    world.done();
}

#[test]
fn a_flag_for_pppoe_takes_the_place_of_the_addresses() {
    let world = done(World::new(1));
    let there = bare(json!({"layer3": {"mtu": 1400, "ip": [{"name": "192.0.2.1/24"}]}}));
    let changed = bare(json!({
        "layer3": {"mtu": 1400, "pppoe": {"username": "office", "password": PASSWORD}},
    }));
    world.expect(one(ETHERNET), there);
    world.expect(put(ETHERNET, &changed), changed);
    let update = format!(
        "update {} --pppoe-username office --pppoe-password-stdin",
        id(1)
    );
    let run = world.run_with(&words(ETHERNET, &update), PASSWORD);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let says = "`layer3.pppoe` takes the place of `layer3.ip`, which had `192.0.2.1/24`";
    assert!(run.stderr_text().contains(says), "{}", run.stderr_text());
    hides(&run, &[PASSWORD]);
    world.done();
}

#[test]
fn the_settings_of_a_ddns_vendor_are_hidden_and_given_again() {
    let world = done(World::new(2 * 5));
    for resource in [ETHERNET, AGGREGATE] {
        let there = with_ddns(resource);
        world.expect(one(resource), there.clone());
        let get = world.run(&words(resource, &format!("get {} --output json", id(1))));
        assert_eq!(
            data(&get)["layer3"]["ddns_config"]["ddns_vendor_config"],
            "[redacted]"
        );
        hides(&get, &[TOKEN]);

        world.expect(one(resource), there.clone());
        let update = world.run(&words(resource, &format!("update {} --mtu 1300", id(1))));
        let error = failure(&update, 1);
        assert!(
            error.contains("`layer3.ddns_config.ddns_vendor_config`"),
            "{error}"
        );
        hides(&update, &[TOKEN]);

        // Dynamic DNS goes only if the file says so.
        let replace = words(
            resource,
            &format!("replace {} --file - --output json", id(1)),
        );
        let mut without = item(resource);
        world.expect(one(resource), there.clone());
        let error = failure(&world.run_with(&replace, &without.to_string()), 1);
        assert!(error.contains("would lose `layer3.ddns_config`"), "{error}");
        without["layer3"]["ddns_config"] = Value::Null;
        world.expect(one(resource), there.clone());
        world.expect(put(resource, &without), item(resource));
        assert_eq!(
            data(&world.run_with(&replace, &without.to_string())),
            item(resource)
        );

        let mut changed = there.clone();
        changed["comment"] = "New".into();
        world.expect(one(resource), there);
        world.expect(put(resource, &changed), changed.clone());
        let run = world.run_with(&replace, &changed.to_string());
        assert_eq!(data(&run)["comment"], "New");
        hides(&run, &[TOKEN]);
    }
    world.done();
}

#[test]
fn two_forms_at_once_are_refused_before_anything_is_sent() {
    let world = done(World::new(0));
    let ways = "at most one of `layer3.ip`, `layer3.dhcp_client`";
    let vlan = "at most one of `layer2.vlan_tag`, `layer2.vlan_object`";
    for (resource, fields, says) in [
        (
            ETHERNET,
            json!({"layer2": {}, "layer3": {}}),
            "at most one of `layer2`, `layer3`",
        ),
        (
            ETHERNET,
            json!({"tap": {}, "aggregate_group": "$ae1"}),
            "at most one of",
        ),
        (ETHERNET, json!({"layer3": {"ip": [], "pppoe": {}}}), ways),
        (
            ETHERNET,
            json!({"layer2": {"vlan_tag": "1", "vlan_object": "x"}}),
            vlan,
        ),
        (
            ETHERNET,
            json!({"layer2": {"vlan_tag": 100}}),
            "`layer2.vlan_tag` must be text",
        ),
        (
            AGGREGATE,
            json!({"layer2": {}, "layer3": {}}),
            "at most one of `layer2`, `layer3`",
        ),
        (
            AGGREGATE,
            json!({"layer3": {"ip": [], "dhcp_client": {}}}),
            ways,
        ),
        (
            DHCP,
            json!({"server": {}, "relay": {}}),
            "at most one of `server`, `relay`",
        ),
        (
            DHCP,
            json!({"relay": {"ip": {"enabled": true}}}),
            "`relay.ip.server` is required",
        ),
        (
            DHCP,
            json!({"server": {"option": {"lease": {"timeout": 1, "unlimited": {}}}}}),
            "at most one of `server.option.lease.unlimited`, `server.option.lease.timeout`",
        ),
    ] {
        let create = words(resource, "create --file - --dry-run");
        let error = failure(
            &world.run_with(&create, &sent(&bare(fields)).to_string()),
            1,
        );
        assert!(error.contains(says), "{error}");
    }
    world.done();
}

/// A profile in the vendor's words and one in those of the SDK, and the same for a DNS proxy.
fn held_back() -> [(&'static str, Value, &'static [&'static str]); 4] {
    [
        (
            MANAGEMENT,
            json!({
                "http": false, "https": true, "telnet": false, "ssh": true, "ping": true, "http_ocsp": true,
                "response_pages": true, "userid_service": true, "userid_syslog_listener_ssl": true,
                "userid_syslog_listener_udp": true, "permitted_ip": [{"name": "192.0.2.0/24"}],
            }),
            &["HTTP OCSP", "User-ID service", "192.0.2.0/24"],
        ),
        (
            MANAGEMENT,
            json!({
                "http-ocsp": true, "response-pages": true, "userid-service": true, "userid-syslog-listener-ssl": true,
                "userid-syslog-listener-udp": true, "permitted-ip": ["192.0.2.0/24"], "snmp": true,
            }),
            &["SNMP", "192.0.2.0/24"],
        ),
        (
            DNS,
            json!({
                "enabled": true, "default": {"primary": "192.0.2.3", "inheritance": {"source": "ethernet1/1"}},
                "interface": ["$lan"],
                "domain_servers": [{"name": "own", "domain_name": ["example.com"], "primary": "192.0.2.4"}],
                "static_entries": [{"name": "www", "domain": "www.example.com", "address": ["192.0.2.5"]}],
                "tcp_queries": {"enabled": true, "max_pending_requests": 64},
                "udp_queries": {"retries": {"interval": 2, "attempts": 5}},
                "cache": {"enabled": true, "cache_edns": true, "max_ttl": {"enabled": true, "time_to_live": 60}},
            }),
            &["192.0.2.3", "192.0.2.4", "www.example.com"],
        ),
        (
            DNS,
            json!({
                "default": {"primary": "192.0.2.3"},
                "domain-servers": [{"name": "own", "domain-name": ["example.com"], "primary": "192.0.2.4"}],
                "static-entries": [{"name": "www", "domain": "www.example.com", "address": ["192.0.2.5"]}],
                "tcp-queries": {"enabled": true, "max-pending-requests": 64},
                "udp-queries": {"retries": {"interval": 2}}, "cache": {"enabled": true, "cache-edns": true},
            }),
            &["192.0.2.4", "www.example.com"],
        ),
    ]
}

#[test]
fn management_profiles_and_dns_proxies_are_shown_in_either_form_and_deleted() {
    let world = done(World::new(4 * 5));
    for (resource, fields, shown) in held_back() {
        let there = bare(fields);
        world.expect(texas(&path(resource), "100", "0"), all(&there));
        let list = world.run(&words(resource, "list --folder Texas --output json"));
        assert_eq!(data(&list), json!([there]));
        world.expect(named(&path(resource), "$office"), there.clone());
        world.expect(one(resource), there.clone());
        let get = "get $office --folder Texas --output pretty";
        let get = world.run(&words(resource, get));
        assert_eq!(get.code(), Some(0), "{}", get.stderr_text());
        for text in shown {
            assert!(
                get.stdout_text().contains(text),
                "{text}: {}",
                get.stdout_text()
            );
        }
        let delete = words(resource, &format!("delete {}", id(1)));
        world.expect(one(resource), there.clone());
        let dry = world.run(&format!("{delete} --dry-run"));
        assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
        assert!(dry.stderr_text().contains("cannot make again"), "{dry:?}");
        world.expect(one(resource), there);
        world.expect_empty(Expect::delete(format!("{}/{}", path(resource), id(1))));
        let deleted = world.run(&format!("{delete} --force"));
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
        assert!(deleted.stderr_text().ends_with(NOT_LIVE), "{deleted:?}");
    }
    world.done();
}

#[test]
fn management_profiles_and_dns_proxies_have_nothing_that_writes_a_field() {
    let world = done(World::new(2));
    for resource in [MANAGEMENT, DNS] {
        let help = world.run(&words(resource, "--help"));
        let help = help
            .stdout_text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        for says in [
            "are held back until the SDK has the forms that the service takes",
            "in different ways",
            "only lists were read so far",
        ] {
            assert!(help.contains(says), "{help}");
        }
        let help = world.run(&words(resource, "delete --help"));
        assert!(
            help.stdout_text().contains("cannot make it again"),
            "{help:?}"
        );
        for verb in ["create", "update", "replace", "export", "import"] {
            failure(&world.run(&words(resource, verb)), 2);
        }
        let error = failure(
            &world.run(&format!("sase network {resource} list --folder Texas")),
            2,
        );
        assert!(
            error.contains(&format!("`scm firewalls network {resource}`")),
            "{error}"
        );

        // One that the SDK cannot read.
        world.expect(
            texas(&path(resource), "100", "0"),
            all(&sent(&bare(json!({})))),
        );
        let error = failure(&world.run(&words(resource, "list --folder Texas")), 1);
        assert!(error.contains("an item without an ID"), "{error}");
    }
    world.done();
}

#[test]
fn help_says_what_a_change_can_cut_off_and_what_comes_from_a_file() {
    let world = done(World::new(0));
    let help = |resource: &str, verb: &str| {
        let help = world.run(&words(resource, &format!("{verb} --help")));
        let help = help.stdout_text();
        help.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    for resource in [ETHERNET, AGGREGATE] {
        for verb in ["update", "replace", "import", "delete"] {
            let help = help(resource, verb);
            let says = "the firewall's own way to the management service";
            assert!(help.contains(says), "{verb}: {help}");
        }
        assert!(help(resource, "create").contains("come only from a file"));
    }
    let update = help(ETHERNET, "update");
    assert!(
        update.contains("needs the PPPoE password again"),
        "{update}"
    );
    for resource in [ETHERNET, AGGREGATE, DHCP] {
        assert!(help(resource, "").contains(TRIED), "{resource}");
    }
    assert!(help(DHCP, "update").contains("`--relay-enabled false`"));
    world.done();
}
