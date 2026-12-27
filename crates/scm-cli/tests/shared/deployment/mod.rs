//! `sase deployment`: how Prisma Access is set up. Only `sase` has it, and only its lists were read with a real tenant.

mod bandwidth_allocations;
mod bgp_routing;
mod connections;
mod shared_infrastructure_settings;

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{World, data, done, failure, id, page, sent, whole};

const LOCATIONS: &str = "/config/deployment/v1/locations";
const SERVERS: &str = "/config/deployment/v1/internal-dns-servers";
/// Each change ends with it. It names only the domain that has these commands.
const NOT_LIVE: &str = "a change is not live before it is pushed, with `scm sase commit`\n";

#[test]
fn only_sase_has_the_area_and_its_help_says_what_was_tried() {
    let world = done(World::new(0));
    let help = world
        .run("sase deployment --help")
        .stdout_text()
        .into_owned();
    let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
    for text in [
        "only lists were read so far",
        "bandwidth-allocations",
        "bgp-routing",
        "internal-dns-servers",
        "locations",
        "remote-networks",
        "service-connections",
        "shared-infrastructure-settings",
    ] {
        assert!(help.contains(text), "{text}: {help}");
    }
    assert!(!help.contains("firewalls"), "{help}");
    let error = failure(&world.run("firewalls deployment locations list"), 2);
    assert!(
        error.contains("only `scm sase` has this: use `scm sase deployment`"),
        "{error}"
    );
    world.done();
}

#[test]
fn locations_are_found_by_their_value_and_by_their_name() {
    let world = done(World::new(4));
    let west = json!({
        "value": "us-west-1", "display": "US West", "continent": "North America", "latitude": 37.38314,
        "longitude": -121.98306, "region": "us-west-1", "aggregate_region": "us-southwest", "not_known_to_scm": [1],
    });
    let all = || json!([west, {"value": "chile", "display": "Chile", "region": "sa-west"}]);

    world.expect(Expect::get(LOCATIONS), all());
    let list = world.run("sase deployment locations list --all --output json");
    assert_eq!(data(&list), all());

    world.expect(Expect::get(LOCATIONS), all());
    let table = world.run("sase deployment locations list --search southwest --output table");
    let table = table.stdout_text().into_owned();
    for text in ["US West", "us-west-1", "us-southwest", "North America"] {
        assert!(table.contains(text), "{text}: {table}");
    }
    assert!(!table.contains("Chile"), "{table}");

    for item in ["us-west-1", "US West"] {
        world.expect(Expect::get(LOCATIONS), all());
        let words = [
            "sase",
            "deployment",
            "locations",
            "get",
            item,
            "--output",
            "json",
        ];
        assert_eq!(data(&world.run_words(&words)), west, "{item}");
    }
    world.done();
}

fn server() -> Value {
    json!({
        "id": id(1), "name": "branch", "domain_name": ["corp.example", "lab.example"], "primary": "192.0.2.1",
        "secondary": "192.0.2.2", "not_known_to_scm": {"deep": [1]},
    })
}

#[test]
fn internal_dns_servers_have_every_everyday_command() {
    const COMMAND: &str = "sase deployment internal-dns-servers";
    // A deletion signs in again after the question.
    let world = done(World::new(11));
    let there = server();
    let one = || Expect::get(format!("{SERVERS}/{}", id(1)));
    let put = |body: &Value| Expect::put(format!("{SERVERS}/{}", id(1))).json(sent(body));
    let all = || page(0, std::slice::from_ref(&there), 1);
    // Asked for a name, the service answers with the item alone.
    let by_name = || world.expect(whole(SERVERS, "200").query("name", "branch"), there.clone());
    let find = || {
        by_name();
        world.expect(one(), there.clone());
    };
    let run = |words: &str, stdin: &str| {
        world.run_with(&format!("{COMMAND} {words} --output json"), stdin)
    };

    world.expect(whole(SERVERS, "100"), all());
    assert_eq!(data(&run("list", "")), json!([there]));

    let new = json!({"id": id(2), "name": "hub", "domain_name": ["a.example", "b.example"], "primary": "192.0.2.3"});
    world.expect(Expect::post(SERVERS).json(sent(&new)), new.clone());
    let created = run(
        "create --name hub --domain-name a.example --domain-name b.example --primary 192.0.2.3",
        "",
    );
    assert_eq!(data(&created), new);

    // A change sends the whole server, also what scm does not know.
    let mut other = there.clone();
    other["secondary"] = "192.0.2.9".into();
    find();
    world.expect(put(&other), other.clone());
    let updated = run("update branch --secondary 192.0.2.9", "");
    assert_eq!(data(&updated), other);

    let bare = json!({"id": id(1), "name": "branch", "domain_name": ["corp.example"], "primary": "192.0.2.1"});
    find();
    world.expect(put(&bare), bare.clone());
    let replaced = run("replace branch --file -", &bare.to_string());
    assert_eq!(data(&replaced), bare);

    world.expect(whole(SERVERS, "200"), all());
    let file = data(&run("export", ""));
    world.expect(whole(SERVERS, "200"), all());
    let same = run("import --file -", &file.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");
    find();
    assert_eq!(data(&run("export branch", "")), there);

    by_name();
    world.expect_empty(Expect::delete(format!("{SERVERS}/{}", id(1))));
    let deleted = run("delete branch --force", "");
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    for run in [created, updated, replaced, deleted] {
        let said = run.stderr_text();
        assert!(said.ends_with(NOT_LIVE), "{said}");
    }

    // As a real tenant answers for other configuration.
    world.expect_status(
        whole(SERVERS, "200").query("name", "nowhere"),
        404,
        json!({"_errors": [{"code": "API_I00013", "message": "Your configuration is not valid"}]}),
    );
    let error = failure(&run("get nowhere", ""), 1);
    assert!(error.contains("there is no internal DNS server"), "{error}");

    // The question says what goes with it.
    by_name();
    let dry = run("delete branch --dry-run", "");
    let said = dry.stderr_text().into_owned();
    for text in [
        "internal DNS server branch",
        "`corp.example`, `lab.example`",
        "may no longer be resolved",
    ] {
        assert!(said.contains(text), "{text}: {said}");
    }
    world.done();
}

/// Only an item that was asked for by its name comes alone. Anything else without a total could be a part of a list.
#[test]
fn a_list_of_dns_servers_without_a_total_stays_an_error() {
    let world = done(World::new(4));
    let by_name = || whole(SERVERS, "200").query("name", "branch");
    let part = json!({"data": [server()]});
    for (words, request, answer) in [
        ("list", whole(SERVERS, "100"), part.clone()),
        ("list", whole(SERVERS, "100"), server()),
        ("get branch", by_name(), part),
        ("get branch", by_name(), json!({})),
    ] {
        world.expect(request, answer);
        let run = world.run(&format!("sase deployment internal-dns-servers {words}"));
        let error = failure(&run, 1);
        assert!(error.contains("how many items"), "{words}: {error}");
    }
    world.done();
}

/// The SDK cannot read one, and its own error does not say why.
#[test]
fn a_dns_server_without_an_id_makes_the_list_fail_with_the_known_cause() {
    let world = done(World::new(1));
    world.expect(whole(SERVERS, "100"), page(0, &[sent(&server())], 1));
    let error = failure(&world.run("sase deployment internal-dns-servers list"), 1);
    assert!(error.contains("an item without an ID"), "{error}");
    world.done();
}

/// prisma-airs-cli divided there, so such a text would otherwise become one odd entry.
#[test]
fn a_comma_in_a_repeated_flag_is_refused() {
    let world = done(World::new(0));
    for words in [
        "internal-dns-servers update branch --domain-name a.example,b.example",
        "bandwidth-allocations update us-southwest --spn-name one,two",
        "bgp-routing update --outbound-route 192.0.2.0/24,198.51.100.0/24",
        "shared-infrastructure-settings update --connector-block 192.0.2.0/24,198.51.100.0/24",
        "shared-infrastructure-settings update --application-block 192.0.2.0/24,198.51.100.0/24",
    ] {
        let error = failure(&world.run(&format!("sase deployment {words}")), 2);
        assert!(error.contains("comma"), "{words}: {error}");
    }
    world.done();
}
