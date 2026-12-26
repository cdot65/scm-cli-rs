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
        // One answer has to have all regions.
        let (short, long) = if resource == "regions" {
            ("1000", "1000")
        } else {
            ("100", "200")
        };
        world.expect(texas(path, short, "0"), page(0, &both, 2));
        let list = world.run(&format!("{words} list --folder Texas --output json"));
        assert_eq!(data(&list), json!(both), "{resource}");

        world.expect(texas(path, long, "0"), page(0, &both, 2));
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
            let request = request.query("limit", long).query("offset", "0");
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

/// It never goes beside the protocol that the service has.
#[test]
fn a_protocol_that_scm_does_not_know_is_refused_unless_the_service_has_it() {
    let udp = service(json!({"udp": {"port": "53"}}));
    let world = done(World::new(2 * 5 + 2));
    let refused =
        "`protocol.sctp` is not known; it needs exactly one of `protocol.tcp`, `protocol.udp`";
    let all = |item: &Value| {
        world.expect(
            texas(PATH, "200", "0"),
            page(0, std::slice::from_ref(item), 1),
        );
    };
    for protocol in [
        json!({"sctp": {"port": "1"}}),
        json!({"udp": {"port": "53"}, "sctp": {"port": "1"}}),
    ] {
        let mut file = service(protocol.clone());
        for more in ["", " --dry-run"] {
            let run = |words: &str| {
                let words = format!("{SERVICES} {words} --file - --output json{more}");
                world.run_with(&words, &file.to_string())
            };
            let error = failure(&run("create"), 1);
            assert!(error.contains(refused), "{protocol}{more}: {error}");
            world.expect(one(), udp.clone());
            let error = failure(&run(&format!("replace {}", id(1))), 1);
            assert!(error.contains(refused), "{protocol}{more}: {error}");
            all(&udp);
            let import = run("import");
            assert_eq!(import.code(), Some(1), "{protocol}{more}");
            let detail = report(&import)[0]["detail"].to_string();
            assert!(detail.contains(refused), "{protocol}{more}: {detail}");
        }
        file["name"] = "new".into();
        file.as_object_mut().unwrap().remove("id");
        all(&udp);
        let words = format!("{SERVICES} import --file - --output json --dry-run");
        let import = world.run_with(&words, &file.to_string());
        let detail = report(&import)[0]["detail"].to_string();
        assert!(detail.contains(refused), "{protocol}: {detail}");
    }

    // The only one goes neither with a null nor with a null for the whole object.
    let sctp = service(json!({"sctp": {"port": "1"}}));
    for protocol in [json!({"sctp": null}), Value::Null] {
        all(&sctp);
        let import = format!("{SERVICES} import --file - --output json");
        let run = world.run_with(&import, &service(protocol.clone()).to_string());
        let detail = report(&run)[0]["detail"].to_string();
        assert!(detail.contains("exactly one of"), "{protocol}: {detail}");
    }
    world.done();
}

/// One that came later stays, can be sent back, and goes if another one takes its place.
#[test]
fn a_protocol_that_only_the_service_knows_stays_until_another_takes_its_place() {
    let there = service(json!({"sctp": {"port": "1"}, "quic": null}));
    let world = done(World::new(8));
    let run = |words: &str, file: &Value| {
        world.run_with(
            &format!("{SERVICES} {words} --output json"),
            &file.to_string(),
        )
    };
    let all = || {
        world.expect(
            texas(PATH, "200", "0"),
            page(0, std::slice::from_ref(&there), 1),
        );
    };
    let import = "import --file -";
    all();
    let same = run(import, &there);
    assert_eq!(data(&same)[0]["result"], "unchanged");

    // The null is not sent back.
    let mut described = service(json!({"sctp": {"port": "1"}}));
    described["description"] = "Signals".into();
    world.expect(one(), there.clone());
    world.expect(put(&described), described.clone());
    let update = format!("update {} --description Signals", id(1));
    assert_eq!(data(&run(&update, &Value::Null)), described);

    let moved = service(json!({"sctp": {"port": "2"}}));
    world.expect(one(), there.clone());
    world.expect(put(&moved), moved.clone());
    let replace = format!("replace {} --file -", id(1));
    assert_eq!(data(&run(&replace, &moved)), moved);
    all();
    world.expect(one(), there.clone());
    world.expect(put(&moved), moved.clone());
    assert_eq!(data(&run(import, &moved))[0]["result"], "updated");

    let udp = service(json!({"udp": {"port": "53"}}));
    let lost = "removes `protocol.sctp`, which scm does not know";
    for dry in ["", " --dry-run"] {
        world.expect(one(), there.clone());
        if dry.is_empty() {
            world.expect(put(&udp), udp.clone());
        }
        let update = format!("update {} --udp-port 53{dry}", id(1));
        let updated = run(&update, &Value::Null);
        assert_eq!(data(&updated)["protocol"]["udp"], udp["protocol"]["udp"]);
        assert!(data(&updated)["protocol"].get("sctp").is_none(), "{dry}");
        assert!(updated.stderr_text().contains(lost), "{dry}");

        all();
        world.expect(one(), there.clone());
        if dry.is_empty() {
            world.expect(put(&udp), udp.clone());
        }
        let row = data(&run(&format!("{import}{dry}"), &udp));
        assert!(row[0]["detail"].to_string().contains(lost), "{dry}: {row}");
    }
    world.done();
}

/// The error names what is wrong in the file, not the protocol that the service has.
#[test]
fn an_error_about_a_protocol_does_not_blame_the_one_that_the_service_has() {
    let there = service(json!({"aaa": {"port": "1"}}));
    let world = done(World::new(2 * 2));
    let unknown = "`protocol.bbb` is not known; it needs exactly one of `protocol.tcp`";
    let two = "it has `protocol.aaa` and `protocol.udp`, but can have only one of them";
    for (other, refused) in [("bbb", unknown), ("udp", two)] {
        let file = service(json!({"aaa": {"port": "1"}, other: {"port": "2"}}));
        world.expect(one(), there.clone());
        let replaced = failure(&dry_run(&world, &format!("replace {}", id(1)), &file), 1);
        assert!(replaced.contains(refused), "{other}: {replaced}");
        let imported = refused_import(&world, &there, &file);
        assert!(imported.contains(refused), "{other}: {imported}");
    }
    world.done();
}

/// Such as `protocol: tcp`: the field is known, and only its form is wrong.
#[test]
fn a_protocol_that_is_no_object_is_refused_for_its_form() {
    let refused = "it needs exactly one of `protocol.tcp`, `protocol.udp`";
    let values = [json!("tcp"), json!(5), json!(["tcp"]), json!([])];
    let world = done(World::new(values.len()));
    let there = service(json!({"udp": {"port": "53"}}));
    for value in values {
        let file = service(value);
        // Neither has to ask the service for it.
        let created = failure(&dry_run(&world, "create", &file), 1);
        let replaced = failure(&dry_run(&world, &format!("replace {}", id(1)), &file), 1);
        let imported = refused_import(&world, &there, &file);
        for text in [created, replaced, imported] {
            assert!(text.contains(refused), "{file}: {text}");
            assert!(!text.contains("not known"), "{file}: {text}");
        }
    }
    world.done();
}

fn dry_run(world: &World, words: &str, file: &Value) -> Run {
    let words = format!("{SERVICES} {words} --file - --output json --dry-run");
    world.run_with(&words, &file.to_string())
}

/// What the report says about `file`, which cannot be imported over `there`.
fn refused_import(world: &World, there: &Value, file: &Value) -> String {
    let all = page(0, std::slice::from_ref(there), 1);
    world.expect(texas(PATH, "200", "0"), all);
    let import = dry_run(world, "import", file);
    assert_eq!(import.code(), Some(1), "{file}");
    report(&import)[0]["detail"].to_string()
}
