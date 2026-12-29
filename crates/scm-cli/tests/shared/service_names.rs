//! `firewalls network interface-management-profiles`, `dns-proxies` and `route-prefix-lists`: the
//! service drops a field that it does not know without an error or refuses it (a real tenant, 2026-12-28), and
//! prisma-airs-cli has such names. So `scm` sends only those of the service.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{NOT_LIVE, World, data, done, failure, id, page, sent, texas};

const MANAGEMENT: &str = "interface-management-profiles";
const DNS: &str = "dns-proxies";
const PREFIXES: &str = "route-prefix-lists";
const ALL: [&str; 3] = [MANAGEMENT, DNS, PREFIXES];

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

/// Expects the request for a list. That of prefix lists has no pages.
fn lists(world: &World, resource: &str, limit: &str, there: &Value) {
    let there = std::slice::from_ref(there);
    if resource == PREFIXES {
        let list = Expect::get(path(resource)).query("folder", "Texas");
        world.expect(list, json!(there));
    } else {
        world.expect(texas(&path(resource), limit, "0"), page(0, there, 1));
    }
}

/// An item with every field that the vendor's specification has.
fn item(resource: &str) -> Value {
    let mut item = match resource {
        MANAGEMENT => json!({
            "http": false, "https": true, "telnet": false, "ssh": true, "ping": true, "snmp": true, "http_ocsp": true,
            "response_pages": true, "userid_service": true, "userid_syslog_listener_ssl": true,
            "userid_syslog_listener_udp": false, "permitted_ip": [{"name": "192.0.2.0/24"}],
        }),
        DNS => json!({
            "enabled": true, "interface": ["$lan", "$guests"],
            "default": {"primary": "inherited", "secondary": "192.0.2.3", "inheritance": {"source": "ethernet1/1"}},
            "domain_servers": [{
                "name": "own", "cacheable": true, "domain_name": ["example.com"], "primary": "192.0.2.4",
                "secondary": "192.0.2.5",
            }],
            "static_entries": [{"name": "www", "domain": "www.example.com", "address": ["192.0.2.6"]}],
            "tcp_queries": {"enabled": true, "max_pending_requests": 64},
            "udp_queries": {"retries": {"interval": 2, "attempts": 5}},
            "cache": {"enabled": true, "cache_edns": true, "max_ttl": {"enabled": true, "time_to_live": 60}},
        }),
        _ => json!({"description": "Ours", "type": {"ipv4": {"ipv4_entry": [
            {"name": 10, "action": "permit", "prefix": {"entry": {
                "network": "192.0.2.0/24", "greater_than_or_equal": 25, "less_than_or_equal": 28,
            }}},
            {"name": 20, "action": "deny", "prefix": {"network": "any"}},
        ]}}}),
    };
    item["id"] = id(1).into();
    item["name"] = "office".into();
    item["folder"] = "Texas".into();
    item
}

/// What only a file can say.
fn only_in_file(resource: &str) -> &'static [&'static str] {
    match resource {
        MANAGEMENT => &["permitted_ip"],
        DNS => &["domain_servers", "static_entries"],
        _ => &["type"],
    }
}

/// The flags that make [`item`], without what only a file can say. A prefix list needs a file.
fn flags(resource: &str) -> Option<&'static str> {
    let flags = match resource {
        MANAGEMENT => {
            "--http false --https true --telnet false --ssh true --ping true --snmp true --http-ocsp true --response-pages true \
             --userid-service true --userid-syslog-listener-ssl true --userid-syslog-listener-udp false"
        }
        DNS => {
            "--enabled true --interface $lan --interface $guests --default-primary inherited \
             --default-secondary 192.0.2.3 --default-inheritance ethernet1/1 --tcp-queries-enabled true \
             --tcp-max-pending-requests 64 --udp-interval 2 --udp-attempts 5 --cache-enabled true --cache-edns true \
             --cache-max-ttl-enabled true --cache-max-ttl 60"
        }
        _ => return None,
    };
    Some(flags)
}

/// A change with a flag, and where it is in the item.
fn change(resource: &str) -> (&'static str, &'static str, Value) {
    match resource {
        MANAGEMENT => ("--response-pages false", "/response_pages", json!(false)),
        DNS => (
            "--cache-max-ttl 90",
            "/cache/max_ttl/time_to_live",
            json!(90),
        ),
        _ => ("--description Mine", "/description", json!("Mine")),
    }
}

fn changed(resource: &str) -> Value {
    let (_, at, value) = change(resource);
    with(resource, at, value)
}

/// [`item`] with another value at a place, whose object has to be there.
fn with(resource: &str, at: &str, value: Value) -> Value {
    let mut item = item(resource);
    let place = at.rsplit_once('/').and_then(|(object, field)| {
        let object = item.pointer_mut(object)?.as_object_mut()?;
        object.insert(field.to_owned(), value);
        Some(())
    });
    assert!(place.is_some(), "no object for {at}");
    item
}

/// A field that the service drops without an error or refuses, where it is, and what the error says.
fn wrong(resource: &str) -> Vec<(&'static str, Value, &'static str, &'static str)> {
    match resource {
        MANAGEMENT => vec![
            (
                "/permitted-ip",
                json!(["192.0.2.0/24"]),
                "permitted-ip",
                "use `permitted_ip` in the place of `permitted-ip`",
            ),
            ("/http-ocsp", json!(true), "http-ocsp", "use `http_ocsp` in"),
            (
                "/response-pages",
                json!(true),
                "response-pages",
                "use `response_pages` in",
            ),
            (
                "/userid-service",
                json!(true),
                "userid-service",
                "use `userid_service` in",
            ),
            (
                "/userid-syslog-listener-ssl",
                json!(true),
                "userid-syslog-listener-ssl",
                "use `userid_syslog_listener_ssl` in",
            ),
            (
                "/userid-syslog-listener-udp",
                json!(true),
                "userid-syslog-listener-udp",
                "use `userid_syslog_listener_udp` in",
            ),
            (
                "/permitted_ip/0/nam",
                json!("192.0.2.0/24"),
                "permitted_ip.nam",
                "ignores it without an error",
            ),
        ],
        DNS => vec![
            (
                "/domain-servers",
                json!([]),
                "domain-servers",
                "use `domain_servers` in",
            ),
            (
                "/static-entries",
                json!([]),
                "static-entries",
                "use `static_entries` in",
            ),
            (
                "/tcp-queries",
                json!({"enabled": true}),
                "tcp-queries",
                "use `tcp_queries` in",
            ),
            (
                "/udp-queries",
                json!({}),
                "udp-queries",
                "use `udp_queries` in",
            ),
            (
                "/cache/cache-edns",
                json!(true),
                "cache.cache-edns",
                "use `cache.cache_edns` in",
            ),
            (
                "/cache/max-ttl",
                json!({"enabled": true}),
                "cache.max-ttl",
                "use `cache.max_ttl` in",
            ),
            (
                "/cache/max_ttl/time-to-live",
                json!(60),
                "cache.max_ttl.time-to-live",
                "use `cache.max_ttl.time_to_live` in",
            ),
            (
                "/tcp_queries/max-pending-requests",
                json!(64),
                "tcp_queries.max-pending-requests",
                "use `tcp_queries.max_pending_requests` in",
            ),
            (
                "/domain_servers/0/domain-name",
                json!(["example.com"]),
                "domain_servers.domain-name",
                "use `domain_servers.domain_name` in",
            ),
            (
                "/static_entries/0/adress",
                json!(["192.0.2.6"]),
                "static_entries.adress",
                "ignores it",
            ),
            (
                "/udp_queries/retries/atempts",
                json!(3),
                "udp_queries.retries.atempts",
                "ignores it",
            ),
            (
                "/default/inheritance/sorce",
                json!("a"),
                "default.inheritance.sorce",
                "ignores it",
            ),
        ],
        _ => vec![
            (
                "/ipv4",
                json!({"ipv4_entry": []}),
                "ipv4",
                "use `type.ipv4` in the place of `ipv4`",
            ),
            ("/type/ipv6", json!({}), "type.ipv6", "ignores it"),
            (
                "/type/ipv4/ipv4_entry/0/acton",
                json!("deny"),
                "type.ipv4.ipv4_entry.acton",
                "ignores it",
            ),
            (
                "/type/ipv4/ipv4_entry/0/prefix/entry/less-than-or-equal",
                json!(28),
                "type.ipv4.ipv4_entry.prefix.entry.less-than-or-equal",
                "ignores it",
            ),
        ],
    }
}

#[test]
fn they_have_every_everyday_command_with_the_names_of_the_service() {
    // A deletion signs in twice, and a prefix list is not created with flags.
    let world = done(World::new(3 * 11 - 1));
    for resource in ALL {
        let run = |verb: &str, stdin: &str| {
            world.run_with(&format!("{} --output json", words(resource, verb)), stdin)
        };
        let there = item(resource);
        lists(&world, resource, "100", &there);
        assert_eq!(data(&run("list --folder Texas", "")), json!([there]));

        world.expect(one(resource), there.clone());
        assert_eq!(data(&run(&format!("get {}", id(1)), "")), there);

        if let Some(flags) = flags(resource) {
            let mut new = there.clone();
            if let Some(fields) = new.as_object_mut() {
                fields.retain(|name, _| !only_in_file(resource).contains(&name.as_str()));
            }
            world.expect(Expect::post(path(resource)).json(sent(&new)), new.clone());
            let create = format!("create --name office --folder Texas {flags}");
            let created = run(&create, "");
            assert_eq!(data(&created), new);
            assert!(created.stderr_text().ends_with(NOT_LIVE), "{resource}");
        }

        world.expect(
            Expect::post(path(resource)).json(sent(&there)),
            there.clone(),
        );
        let created = run("create --file -", &sent(&there).to_string());
        assert_eq!(data(&created), there);

        // The whole item goes back, also what no flag can say.
        let (flag, _, _) = change(resource);
        let changed = changed(resource);
        world.expect(one(resource), there.clone());
        world.expect(put(resource, &changed), changed.clone());
        let updated = run(&format!("update {} {flag}", id(1)), "");
        assert_eq!(data(&updated), changed);

        world.expect(one(resource), there.clone());
        world.expect(put(resource, &changed), changed.clone());
        let replaced = run(&format!("replace {} --file -", id(1)), &changed.to_string());
        assert_eq!(data(&replaced), changed);

        lists(&world, resource, "200", &there);
        let file = data(&run("export --folder Texas", ""));
        lists(&world, resource, "200", &there);
        let same = run("import --file -", &file.to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged", "{resource}");

        let (_, at, value) = change(resource);
        let mut file = file;
        *file[0].pointer_mut(at).unwrap() = value;
        lists(&world, resource, "200", &there);
        world.expect(one(resource), there.clone());
        world.expect(put(resource, &changed), changed.clone());
        let imported = run("import --file -", &file.to_string());
        assert_eq!(data(&imported)[0]["result"], "updated", "{resource}");

        world.expect(one(resource), there.clone());
        world.expect_empty(Expect::delete(format!("{}/{}", path(resource), id(1))));
        let deleted = run(&format!("delete {} --force", id(1)), "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
        assert!(!deleted.stderr_text().contains("cannot make again"));
    }
    world.done();
}

#[test]
fn get_shows_what_is_in_the_fields_of_the_service() {
    let world = done(World::new(3));
    for (resource, shown) in [
        (MANAGEMENT, ["HTTP OCSP", "User-ID service", "192.0.2.0/24"]),
        (DNS, ["192.0.2.3", "192.0.2.4", "www.example.com"]),
        (PREFIXES, ["Ours", "192.0.2.0/24", "permit"]),
    ] {
        world.expect(one(resource), item(resource));
        let get = world.run(&words(resource, &format!("get {}", id(1))));
        assert_eq!(get.code(), Some(0), "{}", get.stderr_text());
        for text in shown {
            assert!(get.stdout_text().contains(text), "{text}: {get:?}");
        }
    }
    world.done();
}

/// Most of them would be lost without an error, and the others refused.
#[test]
fn a_file_with_a_wrong_name_is_an_error_that_names_the_right_one() {
    let world = done(World::new(3 * 2));
    for resource in ALL {
        for (at, value, field, says) in wrong(resource) {
            let file = sent(&with(resource, at, value)).to_string();
            for dry in ["", " --dry-run"] {
                let create = words(resource, &format!("create --file -{dry}"));
                let error = failure(&world.run_with(&create, &file), 1);
                assert!(
                    error.contains(&format!("does not send `{field}`")) && error.contains(says),
                    "{error}"
                );
            }
        }
        let (at, value, field, _) = wrong(resource).swap_remove(0);
        let file = with(resource, at, value);
        world.expect(one(resource), item(resource));
        let replace = words(resource, &format!("replace {} --file -", id(1)));
        let error = failure(&world.run_with(&replace, &file.to_string()), 1);
        assert!(error.contains(&format!("`{field}`")), "{error}");

        lists(&world, resource, "200", &item(resource));
        let import = words(resource, "import --file - --output json");
        let run = world.run_with(&import, &json!([file]).to_string());
        assert_eq!(run.code(), Some(1), "{resource}");
        assert!(run.stdout_text().contains(field), "{run:?}");
    }
    world.done();
}

/// The service could lose the field without an error.
#[test]
fn an_item_with_a_field_that_scm_does_not_send_is_shown_and_not_changed() {
    let world = done(World::new(3 * 3));
    for resource in ALL {
        let there = with(resource, "/later", json!({"new": 1}));
        for _ in 0..3 {
            world.expect(one(resource), there.clone());
        }
        let get = words(resource, &format!("get {} --output json", id(1)));
        assert_eq!(data(&world.run(&get)), there);
        let (flag, _, _) = change(resource);
        let update = words(resource, &format!("update {} {flag}", id(1)));
        let error = failure(&world.run(&update), 1);
        assert!(error.contains("has `later`"), "{error}");
        let delete = words(resource, &format!("delete {} --dry-run", id(1)));
        let dry = world.run(&delete);
        let said = dry.stderr_text();
        assert!(
            said.contains("cannot make again with its `later`"),
            "{said}"
        );
    }
    world.done();
}

/// Items of a device, which applications do not have.
#[test]
fn an_item_of_a_device_or_a_snippet_goes_back_to_it() {
    let world = done(World::new(3 * 2));
    for resource in ALL {
        for container in ["device", "snippet"] {
            let mut there = item(resource);
            let mut new = changed(resource);
            for item in [&mut there, &mut new] {
                item.as_object_mut().unwrap().remove("folder");
                item[container] = "branch".into();
            }
            world.expect(one(resource), there);
            world.expect(put(resource, &new), new.clone());
            let (flag, _, _) = change(resource);
            let update = words(resource, &format!("update {} {flag} --output json", id(1)));
            assert_eq!(data(&world.run(&update)), new);
        }
    }
    world.done();
}

/// prisma-airs-cli has texts there, and the service answered with HTTP 400.
#[test]
fn permitted_addresses_are_objects() {
    let world = done(World::new(1));
    for wrong in [
        json!(["192.0.2.0/24"]),
        json!("192.0.2.0/24"),
        json!({"name": "192.0.2.0/24"}),
        json!([{}]),
        json!([{"name": " "}]),
        json!([{"name": 5}]),
        json!([{"name": "192.0.2.0/24"}, {"name": null}]),
    ] {
        let file = sent(&with(MANAGEMENT, "/permitted_ip", wrong.clone())).to_string();
        for dry in ["", " --dry-run"] {
            let create = words(MANAGEMENT, &format!("create --file -{dry}"));
            let error = failure(&world.run_with(&create, &file), 1);
            assert!(
                error.contains("`permitted_ip` needs a list of objects with a `name`"),
                "{wrong}: {error}"
            );
        }
    }

    // Whoever leaves them out opens the services to everybody.
    let mut file = item(MANAGEMENT);
    file.as_object_mut().unwrap().remove("permitted_ip");
    world.expect(one(MANAGEMENT), item(MANAGEMENT));
    let replace = words(MANAGEMENT, &format!("replace {} --file - --dry-run", id(1)));
    let run = world.run_with(&replace, &file.to_string());
    let said = run.stderr_text();
    assert!(
        said.contains("takes out `permitted_ip`, which had `192.0.2.0/24`"),
        "{said}"
    );
    world.done();
}

/// The error of the SDK would not name the field.
#[test]
fn what_comes_only_from_a_file_is_a_list_of_objects() {
    let world = done(World::new(0));
    for (resource, at, field) in [
        (DNS, "/domain_servers", "domain_servers"),
        (DNS, "/static_entries", "static_entries"),
        (PREFIXES, "/type/ipv4/ipv4_entry", "type.ipv4.ipv4_entry"),
        // What is around the list.
        (PREFIXES, "/type/ipv4", "type.ipv4.ipv4_entry"),
        (PREFIXES, "/type", "type.ipv4.ipv4_entry"),
    ] {
        for wrong in [json!("a"), json!({"name": 1}), json!(["a"])] {
            // An object around the list with another field has an error of its own.
            if wrong.is_object() && !at.ends_with(field.rsplit('.').next().unwrap()) {
                continue;
            }
            let file = sent(&with(resource, at, wrong.clone())).to_string();
            for dry in ["", " --dry-run"] {
                let create = words(resource, &format!("create --file -{dry}"));
                let error = failure(&world.run_with(&create, &file), 1);
                assert!(
                    error.contains(&format!("`{field}` needs a list of objects"))
                        || error.contains(&format!("`{field}` is required")),
                    "{at} {wrong}: {error}"
                );
            }
        }
    }
    world.done();
}

/// prisma-airs-cli took `source=ethernet1/1` or JSON there.
#[test]
fn default_inheritance_takes_only_the_name_of_an_interface() {
    let world = done(World::new(0));
    for old in ["source=ethernet1/1", r#"{"source":"ethernet1/1"}"#] {
        let create = format!(
            "create --name office --folder Texas --default-primary inherited --default-inheritance {old} --dry-run"
        );
        let error = failure(&world.run(&words(DNS, &create)), 1);
        assert!(
            error.contains("needs only the name of an interface, such as `ethernet1/1`"),
            "{error}"
        );
    }
    world.done();
}

/// The vendor's specification does not have it, and the service keeps it.
#[test]
fn a_management_profile_can_offer_snmp() {
    let world = done(World::new(0));
    let create = "create --name office --folder Texas --snmp true --dry-run";
    let run = world.run(&words(MANAGEMENT, create));
    assert_eq!(run.code(), Some(0), "{run:?}");
    world.done();
}

/// The service refuses it with HTTP 400.
#[test]
fn a_prefix_list_needs_an_entry() {
    let world = done(World::new(0));
    let create = "create --name office --folder Texas --dry-run";
    let run = world.run(&words(PREFIXES, create));
    assert!(failure(&run, 2).contains("--file <PATH>"), "{run:?}");
    for entries in [json!([]), json!(null)] {
        let file = json!({"name": "office", "type": {"ipv4": {"ipv4_entry": entries}}});
        let create = words(PREFIXES, "create --folder Texas --dry-run --file -");
        let error = failure(&world.run_with(&create, &file.to_string()), 1);
        assert!(error.contains("type.ipv4.ipv4_entry"), "{error}");
    }
    world.done();
}

/// The vendor's specification requires them, and the SDK cannot read a cache without its switch.
#[test]
fn a_dns_proxy_needs_its_first_server_and_each_switch() {
    let world = done(World::new(0));
    let create = |flags: &str| {
        let verb = format!("create --name office --folder Texas --dry-run {flags}");
        world.run(&words(DNS, &verb))
    };
    assert!(failure(&create(""), 2).contains("--default-primary"));
    for (flag, missing) in [
        ("--cache-edns true", "cache.enabled"),
        (
            "--cache-enabled true --cache-max-ttl 90",
            "cache.max_ttl.enabled",
        ),
        ("--tcp-max-pending-requests 64", "tcp_queries.enabled"),
    ] {
        let run = create(&format!("--default-primary 192.0.2.3 {flag}"));
        let error = failure(&run, 1);
        assert!(error.contains(&format!("needs `{missing}`")), "{error}");
    }
    world.done();
}

#[test]
fn an_item_that_the_sdk_cannot_read_is_an_error_that_names_the_cause() {
    let world = done(World::new(4));
    let without = |resource, field: &str| {
        let mut item = item(resource);
        item.as_object_mut().unwrap().remove(field);
        item
    };
    for (resource, there, says) in [
        (MANAGEMENT, without(MANAGEMENT, "id"), "without an ID"),
        (PREFIXES, without(PREFIXES, "id"), "without an ID"),
        (
            DNS,
            with(DNS, "/cache", json!({"cache_edns": true})),
            "a `cache` without `enabled`",
        ),
    ] {
        lists(&world, resource, "100", &there);
        let list = world.run(&words(resource, "list --folder Texas"));
        let error = failure(&list, 1);
        assert!(error.contains(says), "{error}");
    }
    world.expect(one(DNS), with(DNS, "/cache", json!({"cache_edns": true})));
    let get = world.run(&words(DNS, &format!("get {}", id(1))));
    assert!(failure(&get, 1).contains("a `cache` without `enabled`"));
    world.done();
}

#[test]
fn help_says_what_was_tried_and_what_comes_from_a_file() {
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
                help.contains("On 2026-12-29, every command here worked"),
                "{help}"
            );
            assert!(!help.contains("held back"), "{help}");
        }
        for verb in ["create", "replace", "import"] {
            let help = help(resource, verb);
            assert!(help.contains("does not know is an error"), "{help}");
        }
        let error = failure(
            &world.run(&format!("sase network {resource} list --folder Texas")),
            2,
        );
        assert!(
            error.contains(&format!("`scm firewalls network {resource}`")),
            "{error}"
        );
    }
    assert!(help(MANAGEMENT, "create").contains("limits nobody"));
    for verb in ["update", "delete"] {
        assert!(help(MANAGEMENT, verb).contains("the way to the firewall itself"));
    }
    world.done();
}
