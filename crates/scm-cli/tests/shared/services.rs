//! `objects services`: a service is of TCP or of UDP, and everything about its kind is in one object.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const PATH: &str = "/config/objects/v1/services";
const SERVICES: &str = "firewalls objects services";

fn one() -> Expect {
    Expect::get(format!("{PATH}/{}", id(1)))
}

fn put(item: &Value) -> Expect {
    Expect::put(format!("{PATH}/{}", id(1))).json(sent(item))
}

fn service(protocol: Value) -> Value {
    json!({"id": id(1), "name": "web", "folder": "Texas", "protocol": protocol})
}

/// The rows of a report of `import`.
fn report(run: &Run) -> Value {
    serde_json::from_slice(run.stdout()).unwrap_or_default()
}

#[test]
fn both_domains_list_and_create_a_service() {
    let world = done(World::new(2 * 3));
    let mut web = service(json!({"tcp": {"port": "443,8000-8080"}}));
    (web["description"], web["tag"]) = ("Web".into(), json!(["prod", "web"]));
    let mut dns = service(json!({"udp": {"port": "53", "source_port": "1024-65535"}}));
    (dns["id"], dns["name"]) = (id(2).into(), "dns".into());
    for domain in DOMAINS {
        let services = format!("{domain} objects services");
        let both = [web.clone(), dns.clone()];
        world.expect(texas(PATH, "100", "0"), page(0, &both, 2));
        let list = world.run(&format!("{services} list --folder Texas --output json"));
        assert_eq!(data(&list), json!(both), "{domain}");

        world.expect(Expect::post(PATH).json(sent(&web)), web.clone());
        let created = world.run(&format!(
            "{services} create --name web --tcp-port 443,8000-8080 --description Web --tag prod --tag web \
             --folder Texas --output json"
        ));
        assert_eq!(data(&created), web, "{domain}");
        assert!(created.stderr_text().ends_with(NOT_LIVE), "{domain}");

        world.expect(Expect::get(format!("{PATH}/{}", id(2))), dns.clone());
        let get = world.run(&format!("{services} get {} --output pretty", id(2)));
        let shown = get.stdout_text();
        for part in ["UDP port", "53", "UDP source port", "1024-65535"] {
            assert!(shown.contains(part), "{part}: {shown}");
        }
        assert!(!shown.contains("TCP source port"), "{shown}");
    }
    world.done();
}

/// `udp` would otherwise stay beside `tcp`, empty or with what belongs to UDP.
#[test]
fn a_change_of_the_protocol_leaves_nothing_of_the_old_one() {
    let more = json!({
        "port": "53", "source_port": "1024", "override": {"timeout": 30}, "not_known_to_scm": {"deep": [1]},
    });
    let lost = "`not_known_to_scm`, `override` and `source_port`";
    let world = done(World::new(2 * 2 * 3));
    for (old, new) in [("udp", "tcp"), ("tcp", "udp")] {
        for (of_old, lost) in [(json!({"port": "53"}), None), (more.clone(), Some(lost))] {
            let mut there = service(json!({old: of_old}));
            there["description"] = "Names".into();
            let mut changed = there.clone();
            changed["protocol"] = json!({new: {"port": "853"}});
            let expected = format!("changing the kind removes `protocol.{old}` with ");
            let check = |said: &str| match lost {
                Some(lost) => assert!(said.contains(&format!("{expected}{lost} in it")), "{said}"),
                None => assert!(!said.contains("changing the kind"), "{said}"),
            };

            world.expect(one().times(2), there.clone());
            world.expect(put(&changed), changed.clone());
            let words = format!("{SERVICES} update {} --{new}-port 853 --output json", id(1));
            for run in [world.run(&format!("{words} --dry-run")), world.run(&words)] {
                assert_eq!(data(&run), changed, "{old} to {new}");
                check(&run.stderr_text());
            }

            world.expect(
                texas(PATH, "200", "0"),
                page(0, std::slice::from_ref(&there), 1),
            );
            world.expect(one(), there);
            world.expect(put(&changed), changed.clone());
            let file = json!({"name": "web", "folder": "Texas", "protocol": changed["protocol"]});
            let import = format!("{SERVICES} import --file - --output json");
            let run = world.run_with(&import, &file.to_string());
            assert_eq!(data(&run)[0]["result"], "updated", "{old} to {new}");
            check(&data(&run)[0]["detail"].to_string());
        }
    }
    world.done();
}

/// The port alone changes, and what else is known of the same protocol stays.
#[test]
fn another_port_of_the_same_protocol_keeps_the_rest() {
    let there = service(json!({
        "tcp": {"port": "80", "source_port": "1024", "override": {"timeout": 60}, "not_known_to_scm": 1},
    }));
    let mut changed = there.clone();
    changed["protocol"]["tcp"]["port"] = "8080".into();
    let world = done(World::new(1));
    world.expect(one(), there);
    world.expect(put(&changed), changed.clone());
    let run = world.run(&format!(
        "{SERVICES} update {} --tcp-port 8080 --output json",
        id(1)
    ));
    assert_eq!(data(&run), changed);
    assert!(!run.stderr_text().contains("changing the kind"));
    world.done();
}

#[test]
fn a_service_has_exactly_one_protocol_with_a_port() {
    let create = format!("{SERVICES} create --folder Texas");
    let world = done(World::new(3));
    let error = failure(&world.run(&format!("{create} --name web")), 2);
    assert!(
        error.contains("--tcp-port") && error.contains("--udp-port"),
        "{error}"
    );
    let two = format!("{create} --name web --tcp-port 1 --udp-port 1");
    failure(&world.run(&two), 2);
    let kinds = "exactly one of `protocol.tcp`, `protocol.udp`";
    for (protocol, expected) in [
        ("{}", kinds),
        ("{tcp: {port: '1'}, udp: {port: '1'}}", kinds),
        // One of them has no port, and is there all the same.
        ("{tcp: {port: '1'}, udp: {override: {timeout: 5}}}", kinds),
        (
            "{tcp: {override: {timeout: 5}}}",
            "`protocol.tcp.port` is required",
        ),
        ("{tcp: {port: 443}}", "`protocol.tcp.port` must be text"),
        ("{tcp: {port: ''}}", "`protocol.tcp.port` must not be empty"),
    ] {
        let file = format!("{{name: web, protocol: {protocol}}}");
        let error = failure(&world.run_with(&format!("{create} --file -"), &file), 1);
        assert!(error.contains(expected), "{protocol}: {error}");
    }

    // An import may leave the port out only if the service has it already.
    let there = service(json!({"udp": {"port": "53"}}));
    let import = format!("{SERVICES} import --file - --output json");
    let file = |protocol: &str| format!("{{name: web, folder: Texas, protocol: {protocol}}}");
    for protocol in ["{tcp: {override: {timeout: 5}}}", "{udp: {port: null}}"] {
        world.expect(
            texas(PATH, "200", "0"),
            page(0, std::slice::from_ref(&there), 1),
        );
        let run = world.run_with(&import, &file(protocol));
        assert_eq!(run.code(), Some(1), "{protocol}");
        let detail = report(&run)[0]["detail"].to_string();
        assert!(
            detail.contains(".port` is required"),
            "{protocol}: {detail}"
        );
    }
    let changed = service(json!({"udp": {"port": "53", "override": {"timeout": 5}}}));
    world.expect(
        texas(PATH, "200", "0"),
        page(0, std::slice::from_ref(&there), 1),
    );
    world.expect(one(), there);
    world.expect(put(&changed), changed);
    let run = world.run_with(&import, &file("{udp: {override: {timeout: 5}}}"));
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

#[test]
fn a_null_that_the_service_itself_shows_is_no_change() {
    let there = service(json!({"tcp": {"port": "1"}, "udp": null}));
    let world = done(World::new(3));
    for file in [there.clone(), service(json!({"tcp": {"port": "1"}}))] {
        world.expect(
            texas(PATH, "200", "0"),
            page(0, std::slice::from_ref(&there), 1),
        );
        let import = format!("{SERVICES} import --file - --output json");
        let run = world.run_with(&import, &file.to_string());
        assert_eq!(data(&run)[0]["result"], "unchanged", "{file}");
    }

    // It is not sent back if something else changes.
    let after = service(json!({"tcp": {"port": "2"}}));
    world.expect(one(), there);
    world.expect(put(&after), after.clone());
    let update = format!("{SERVICES} update {} --tcp-port 2 --output json", id(1));
    assert_eq!(data(&world.run(&update)), after);
    world.done();
}

/// Null takes a field out, and the service would be left without a protocol.
#[test]
fn an_import_cannot_take_the_only_protocol_out() {
    let there = service(json!({"udp": {"port": "53", "source_port": "1024"}}));
    let world = done(World::new(2 * 2));
    for protocol in ["{udp: null}", "null"] {
        for more in ["", " --dry-run"] {
            world.expect(
                texas(PATH, "200", "0"),
                page(0, std::slice::from_ref(&there), 1),
            );
            let run = world.run_with(
                &format!("{SERVICES} import --file - --output json{more}"),
                &format!("{{name: web, folder: Texas, protocol: {protocol}}}"),
            );
            assert_eq!(run.code(), Some(1), "{protocol}{more}");
            let detail = report(&run)[0]["detail"].to_string();
            assert!(
                detail.contains("exactly one of `protocol.tcp`, `protocol.udp`"),
                "{protocol}{more}: {detail}"
            );
        }
    }
    world.done();
}

/// The service gets only the protocol that is set.
#[test]
fn a_protocol_that_is_null_in_a_file_is_not_sent() {
    let there = service(json!({"udp": {"port": "53"}}));
    let new = service(json!({"tcp": {"port": "1"}}));
    let file = "{name: web, folder: Texas, protocol: {tcp: {port: '1'}, udp: null}}";
    let world = done(World::new(4));
    let run = |words: &str| {
        let run = world.run_with(&format!("{SERVICES} {words} --file - --output json"), file);
        data(&run)
    };
    world.expect(Expect::post(PATH).json(sent(&new)), new.clone());
    assert_eq!(run("create"), new);

    world.expect(one(), there.clone());
    world.expect(put(&new), new.clone());
    assert_eq!(run(&format!("replace {}", id(1))), new);

    world.expect(
        texas(PATH, "200", "0"),
        page(0, std::slice::from_ref(&there), 1),
    );
    world.expect(one(), there);
    world.expect(put(&new), new.clone());
    assert_eq!(run("import")[0]["result"], "updated");

    world.expect(texas(PATH, "200", "0"), page(0, &[], 0));
    world.expect(Expect::post(PATH).json(sent(&new)), new);
    assert_eq!(run("import")[0]["result"], "created");
    world.done();
}

/// They have no ID and name two containers in a list. It is the same for regions.
#[test]
fn the_services_and_regions_of_the_vendor_are_only_shown() {
    let regions = "/config/objects/v1/regions";
    let world = done(World::new(2 * 6));
    for (resource, path, one, field, value, flag) in [
        (
            "services",
            PATH,
            "service",
            "protocol",
            json!({"tcp": {"port": "80"}}),
            "--tcp-port 1",
        ),
        (
            "regions",
            regions,
            "region",
            "address",
            json!(["192.0.2.0/24"]),
            "--address 192.0.2.1",
        ),
    ] {
        let words = format!("sase objects {resource}");
        let own = json!({"id": id(1), "name": "own", "folder": "Texas", field: value.clone()});
        let theirs = json!({
            "name": "theirs", "folder": "All", "snippet": "predefined-snippet", field: value,
        });
        let both = [own.clone(), theirs.clone()];
        world.expect(texas(path, "100", "0"), page(0, &both, 2));
        let list = world.run(&format!("{words} list --folder Texas --output json"));
        assert_eq!(data(&list), json!(both), "{resource}");

        world.expect(texas(path, "200", "0"), page(0, &both, 2));
        let export = world.run(&format!("{words} export --folder Texas --output json"));
        assert_eq!(
            data(&export).as_array().map(Vec::len),
            Some(1),
            "{resource}"
        );
        assert!(!export.stdout_text().contains("theirs"), "{resource}");
        assert!(export.stderr_text().contains("1 "), "{resource}");

        let find = || {
            let request = Expect::get(path).query("snippet", "predefined-snippet");
            let request = request.query("limit", "200").query("offset", "0");
            world.expect(request.query("name", "theirs"), theirs.clone());
        };
        let there = "--snippet predefined-snippet";
        find();
        let get = world.run(&format!("{words} get theirs {there} --output json"));
        assert_eq!(data(&get), theirs, "{resource}");
        for (verb, stdin) in [
            (format!("update theirs {flag}"), String::new()),
            ("replace theirs --file -".into(), theirs.to_string()),
            ("delete theirs --force".into(), String::new()),
        ] {
            find();
            let stdin = stdin.replace("\"folder\":\"All\",", "");
            let run = world.run_with(&format!("{words} {verb} {there}"), &stdin);
            let error = failure(&run, 1);
            assert!(
                error.contains(&format!("the {one}")) && error.contains("no ID"),
                "{verb}: {error}"
            );
        }
    }
    world.done();
}

#[test]
fn a_service_can_be_replaced_exported_and_deleted() {
    let there = service(json!({"udp": {"port": "53", "source_port": "1024"}}));
    let new = service(json!({"tcp": {"port": "53"}}));
    let world = done(World::new(5));
    let find =
        |item: &Value| world.expect(named(PATH, "web"), page(0, std::slice::from_ref(item), 1));
    find(&there);
    world.expect(one(), there.clone());
    world.expect(put(&new), new.clone());
    let replace = format!("{SERVICES} replace web --file - --folder Texas --output json");
    let run = world.run_with(&replace, "{name: web, protocol: {tcp: {port: '53'}}}");
    assert_eq!(data(&run), new);
    assert!(
        run.stderr_text()
            .contains("removes `protocol.udp` with `source_port` in it")
    );

    let all = || {
        world.expect(
            texas(PATH, "200", "0"),
            page(0, std::slice::from_ref(&there), 1),
        )
    };
    all();
    let export = world.run(&format!("{SERVICES} export --folder Texas"));
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    all();
    let import = format!("{SERVICES} import --file - --output json");
    let run = world.run_with(&import, &export.stdout_text());
    assert_eq!(data(&run)[0]["result"], "unchanged");

    find(&new);
    world.expect_empty(Expect::delete(format!("{PATH}/{}", id(1))));
    let run = world.run(&format!("{SERVICES} delete web --folder Texas --force"));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}
