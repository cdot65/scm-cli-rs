//! The settings that are for all mobile users of a tenant: global and infrastructure settings, locations and whether there
//! are mobile users at all. The last two are on the endpoint `sase`.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{LAST_FOR_ALL, path, sends};
use crate::{World, data, done, failure, id};

const LOCATIONS: &str = "/sse/config/v1/mobile-agent/locations";
const ENABLE: &str = "/sse/config/v1/mobile-agent/enable";

/// The tenant has only the endpoint `sase`. A request to another would leave this machine.
fn on_sase(sign_ins: usize) -> World {
    let world = done(World::new(sign_ins));
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
         [endpoints]\ntoken = \"{}\"\nsase = \"{}\"\n",
        world.tenant.tsg_id,
        world.tenant.client_id,
        world.tenant.client_secret,
        world.fixture.token_url(),
        world.fixture.url(),
    );
    done(world.sandbox.write_config("tenants/lab.toml", file));
    world
}

#[track_caller]
fn run(world: &World, words: &str, stdin: &str) -> Run {
    world.run_with(&format!("sase mobile-agent {words} --output json"), stdin)
}

#[track_caller]
fn ends_with_last(run: &Run) {
    let said = run.stderr_text();
    assert!(said.ends_with(LAST_FOR_ALL), "{said}");
}

// Global settings.

fn global() -> Value {
    json!({
        "agent_version": "6.2.4", "not_known_to_scm": 1,
        "manual_gateway": {"region": [{"name": "americas", "locations": ["us-east", "us-west"]}]},
    })
}

#[test]
fn global_settings_can_be_read_changed_and_copied() {
    let world = done(World::new(6));
    let settings = path("global-settings");
    let there = global();
    world.expect(Expect::get(&settings), there.clone());
    assert_eq!(data(&run(&world, "global-settings get", "")), there);

    let mut other = there.clone();
    other["agent_version"] = "6.3.0".into();
    // In another order, which is no other content.
    let mut now = other.clone();
    now["manual_gateway"]["region"][0]["locations"] = json!(["us-west", "us-east"]);
    world.expect(Expect::get(&settings), there.clone());
    world.expect_empty(Expect::put(&settings).json(other.clone()));
    world.expect(Expect::get(&settings), now.clone());
    let updated = run(&world, "global-settings update --agent-version 6.3.0", "");
    assert_eq!(data(&updated), now);
    ends_with_last(&updated);

    let bare = json!({"agent_version": "6.3.0"});
    world.expect(Expect::get(&settings), there.clone());
    world.expect_empty(Expect::put(&settings).json(bare.clone()));
    world.expect(Expect::get(&settings), bare.clone());
    let replaced = run(
        &world,
        "global-settings replace --file -",
        &bare.to_string(),
    );
    assert_eq!(data(&replaced), bare);
    ends_with_last(&replaced);

    world.expect(Expect::get(&settings), there.clone());
    let file = data(&run(&world, "global-settings export", ""));
    world.expect(Expect::get(&settings), there.clone());
    let same = run(&world, "global-settings import --file -", &file.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");

    world.expect(Expect::get(&settings), there);
    let error = failure(&run(&world, "global-settings replace --file -", "{}"), 1);
    assert!(error.contains("no field that a change can set"), "{error}");
    world.done();
}

// Infrastructure settings.

fn infrastructure() -> Value {
    json!({
        "id": id(1), "name": "main", "ipv6": false,
        "portal_hostname": {"default_domain": {"hostname": "lab"}},
        "ip_pools": [{"name": "worldwide", "ip_pool": ["192.0.2.0/24"]}],
        "static_ip_pools": [{"name": "fixed", "ip_pool": ["198.51.100.0/24"], "lease_period": 60}],
        "dns_servers": [{"name": "worldwide", "dns_suffix": ["lab.example"],
            "primary_public_dns": {"dns_server": "203.0.113.1"}}],
        "enable_wins": {"no": {}}, "udp_queries": {"retries": {"attempts": 5, "interval": 2}},
        "not_known_to_scm": 1,
    })
}

fn sent() -> Value {
    let mut body = infrastructure();
    body.as_object_mut().map(|fields| fields.remove("id"));
    body
}

/// The service has no list without a name.
fn named(name: &str) -> Expect {
    Expect::get(path("infrastructure-settings"))
        .query("name", name)
        .query("folder", "Mobile Users")
}

#[test]
fn infrastructure_settings_are_found_only_by_their_name() {
    let world = done(World::new(8));
    let settings = path("infrastructure-settings");
    let there = infrastructure();
    // As the vendor documents it, and as the SDK also reads it.
    for answer in [json!([there]), json!({"data": [there]}), json!([[there]])] {
        world.expect(named("main"), answer);
        let shown = run(&world, "infrastructure-settings get main", "");
        assert_eq!(data(&shown), there);
    }

    let mut other = there.clone();
    other["udp_queries"]["retries"]["attempts"] = 7.into();
    other["portal_hostname"]["custom_domain"] = json!({"hostname": "vpn.example"});
    let mut body = other.clone();
    body.as_object_mut().map(|fields| fields.remove("id"));
    world.expect(named("main"), json!([there]));
    world.expect_empty(sends(Expect::put(&settings), &body));
    world.expect(named("main"), json!([other]));
    let updated = run(
        &world,
        "infrastructure-settings update main --udp-attempts 7 --portal-custom-domain vpn.example",
        "",
    );
    assert_eq!(data(&updated), other);
    ends_with_last(&updated);

    // What `get` writes is what `create` and `replace` take. The answer to `create` can be empty.
    world.expect_empty(sends(Expect::post(&settings), &sent()));
    world.expect(named("main"), json!([there]));
    let created = run(
        &world,
        "infrastructure-settings create --file -",
        &there.to_string(),
    );
    assert_eq!(data(&created), there);
    ends_with_last(&created);

    world.expect(named("main"), json!([other]));
    world.expect_empty(sends(Expect::put(&settings), &sent()));
    world.expect(named("main"), json!([there]));
    let replaced = run(
        &world,
        "infrastructure-settings replace main --file -",
        &there.to_string(),
    );
    assert_eq!(data(&replaced), there);

    world.expect(named("main"), json!([there]));
    world.expect_empty(
        Expect::delete(&settings)
            .query("name", "main")
            .query("folder", "Mobile Users"),
    );
    let deleted = run(&world, "infrastructure-settings delete main --force", "");
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    ends_with_last(&deleted);
    world.done();
}

#[test]
fn a_name_that_is_missing_or_shared_is_an_error() {
    let world = done(World::new(5));
    let mut longer = infrastructure();
    longer["name"] = "main-2".into();
    for answer in [json!([]), json!([longer])] {
        world.expect(named("main"), answer);
        let error = failure(&run(&world, "infrastructure-settings get main", ""), 1);
        assert!(error.contains("there is no set of"), "{error}");
    }
    world.expect_status(named("main"), 404, super::not_there());
    let error = failure(&run(&world, "infrastructure-settings get main", ""), 1);
    assert!(error.contains("there is no set of"), "{error}");
    world.expect(named("main"), json!([infrastructure(), infrastructure()]));
    let error = failure(
        &run(&world, "infrastructure-settings delete main --force", ""),
        1,
    );
    assert!(error.contains("several"), "{error}");
    let mut without_id = infrastructure();
    without_id.as_object_mut().map(|fields| fields.remove("id"));
    world.expect(named("main"), json!([without_id]));
    let error = failure(&run(&world, "infrastructure-settings get main", ""), 1);
    assert!(error.contains("an item without an ID"), "{error}");
    world.done();
}

#[test]
fn there_is_no_list_export_or_import_of_infrastructure_settings() {
    let world = done(World::new(0));
    for command in ["list", "export", "import --file -"] {
        failure(
            &run(&world, &format!("infrastructure-settings {command}"), ""),
            2,
        );
    }
    let help = world.run("sase mobile-agent infrastructure-settings --help");
    let help = help.stdout_text().into_owned();
    assert!(help.contains("only by its exact name"), "{help}");

    let mut without_portal = sent();
    without_portal["portal_hostname"] = json!({});
    let mut too_many = sent();
    too_many["udp_queries"]["retries"]["interval"] = 31.into();
    let mut both = sent();
    both["enable_wins"] = json!({"no": {}, "yes": {"wins_servers": []}});
    let mut no_pools = sent();
    no_pools
        .as_object_mut()
        .map(|fields| fields.remove("ip_pools"));
    for (file, says) in [
        (without_portal, "needs `portal_hostname`"),
        (
            too_many,
            "`udp_queries.retries.interval` must be from 1 to 30",
        ),
        (both, "enable_wins.yes"),
        (no_pools, "ip_pools"),
    ] {
        let words = "infrastructure-settings create --dry-run --file -";
        let error = failure(&run(&world, words, &file.to_string()), 1);
        assert!(error.contains(says), "{says}: {error}");
    }
    world.done();
}

// Locations.

fn chosen(regions: &[(&str, &[&str])]) -> Value {
    let regions = regions.iter();
    let regions = regions.map(|(name, locations)| json!({"name": name, "locations": locations}));
    json!({"region": regions.collect::<Vec<_>>()})
}

fn there(world: &World, answer: Value) {
    let get = Expect::get(LOCATIONS).query("folder", "Mobile Users");
    world.expect(get, answer);
}

fn put(body: &Value) -> Expect {
    sends(Expect::put(LOCATIONS), body)
}

#[test]
fn locations_come_in_each_form_and_an_export_is_unchanged() {
    let world = on_sase(5);
    let both = chosen(&[
        ("americas", &["us-east", "us-west"]),
        ("europe", &["germany"]),
    ]);
    for answer in [
        both.clone(),
        json!([both]),
        json!({"data": [both], "offset": 0, "total": 1, "limit": 200}),
    ] {
        there(&world, answer);
        assert_eq!(data(&run(&world, "locations get", "")), both);
    }
    there(&world, both.clone());
    let file = data(&run(&world, "locations export", ""));
    there(&world, both);
    let same = run(&world, "locations import --file -", &file.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");
    // All of it comes from a file.
    failure(&run(&world, "locations update", ""), 2);
    world.done();
}

/// A change of a part would look like one of all.
#[test]
fn locations_that_are_not_one_entry_are_an_error() {
    let world = on_sase(22);
    let one = chosen(&[("americas", &["us-east"])]);
    for answer in [
        json!([one, one]),
        json!({"data": [one], "offset": 0, "total": 2, "limit": 1}),
        json!({"data": []}),
        // Without `region`, an entry does not say that there are no locations.
        json!({}),
        json!([{}]),
        json!({"data": [{}], "total": 1}),
        json!({"message": "not ready"}),
    ] {
        // Not even with `--force`, because nobody could say what goes away.
        for words in ["replace --file -", "replace --force --file -"] {
            there(&world, answer.clone());
            let error = failure(&run(&world, &format!("locations {words}"), "region: []"), 1);
            assert!(error.contains("as one entry"), "{error}");
        }
        there(&world, answer);
        let error = failure(&run(&world, "locations get", ""), 1);
        assert!(error.contains("as one entry"), "{error}");
    }
    there(&world, json!([]));
    assert_eq!(
        data(&run(&world, "locations get", "")),
        json!({"region": []})
    );
    world.done();
}

#[test]
fn a_location_that_goes_away_needs_a_word_and_nothing_else_does() {
    let before = chosen(&[
        ("americas", &["us-east", "us-west"]),
        ("europe", &["germany"]),
    ]);
    let less = chosen(&[("americas", &["us-west"])]);
    let more = chosen(&[
        ("americas", &["us-east", "us-west", "canada"]),
        ("europe", &["germany"]),
    ]);
    for command in ["replace", "import"] {
        let world = on_sase(4);
        let words = format!("locations {command} --file -");
        there(&world, before.clone());
        let error = failure(&run(&world, &words, &less.to_string()), 1);
        assert!(error.contains("--force"), "{error}");

        there(&world, before.clone());
        let dry = run(&world, &format!("{words} --dry-run"), &less.to_string());
        let said = format!("{}{}", dry.stdout_text(), dry.stderr_text());
        assert_eq!(dry.code(), Some(0), "{said}");
        assert!(
            said.contains("without `us-east` in `americas`, `germany` in `europe`"),
            "{said}"
        );

        there(&world, before.clone());
        world.expect_empty(put(&less));
        there(&world, less.clone());
        let forced = run(&world, &format!("{words} --force"), &less.to_string());
        data(&forced);
        ends_with_last(&forced);

        there(&world, before.clone());
        world.expect_empty(put(&more));
        // In another order, which is no other content.
        there(
            &world,
            chosen(&[
                ("europe", &["germany"]),
                ("americas", &["canada", "us-west", "us-east"]),
            ]),
        );
        data(&run(&world, &words, &more.to_string()));
        world.done();
    }
}

#[test]
fn an_empty_list_leaves_no_location_and_an_odd_name_is_refused() {
    let world = on_sase(3);
    let before = chosen(&[("americas", &["us-east"]), ("empty", &[])]);
    there(&world, before.clone());
    let dry = run(&world, "locations replace --dry-run --file -", "region: []");
    let said = dry.stderr_text().into_owned();
    assert!(
        said.contains("without `us-east` in `americas`, the region `empty`"),
        "{said}"
    );
    there(&world, before);
    let odd = chosen(&[("americas", &["us-east", " "]), ("empty", &[])]);
    let error = failure(
        &run(&world, "locations replace --file -", &odd.to_string()),
        1,
    );
    assert!(error.contains("is blank"), "{error}");
    failure(&run(&world, "locations replace --file -", "{}"), 1);
    // A change that did not come is an error.
    there(&world, chosen(&[("americas", &["us-east"])]));
    let more = chosen(&[("americas", &["us-east", "canada"])]);
    world.expect_empty(put(&more));
    there(&world, chosen(&[("americas", &["us-east"])]));
    let error = failure(
        &run(&world, "locations replace --file -", &more.to_string()),
        1,
    );
    assert!(
        error.contains("`region` is not what was asked for"),
        "{error}"
    );
    world.done();
}

// Whether there are mobile users.

fn enabled(world: &World, is_on: bool) {
    world.expect(Expect::get(ENABLE), json!({"enabled": is_on}));
}

#[test]
fn mobile_users_that_are_on_are_not_turned_on_again() {
    let world = on_sase(2);
    enabled(&world, true);
    let shown = run(&world, "enablement get", "");
    assert_eq!(data(&shown), json!({"enabled": true}));
    enabled(&world, true);
    let same = run(&world, "enablement enable", "");
    assert_eq!(data(&same), json!({"enabled": true}));
    assert!(same.stderr_text().contains("on already; nothing changed"));
    world.done();
}

#[test]
fn turning_mobile_users_on_asks_and_says_that_nothing_undoes_it() {
    let world = on_sase(2);
    enabled(&world, false);
    let dry = run(&world, "enablement enable --dry-run", "");
    assert_eq!(data(&dry), json!({"enabled": false}));
    let said = dry.stderr_text().into_owned();
    assert!(
        said.contains("for the whole tenant, which neither scm nor the API can undo"),
        "{said}"
    );
    enabled(&world, false);
    let error = failure(&run(&world, "enablement enable", ""), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();
}

#[test]
fn it_says_whether_mobile_users_are_on_now() {
    // The answer to the request, what a look then has, and what the command says.
    for (answer, now, says) in [
        (Some(true), None, "turned on mobile users"),
        (Some(false), None, "requested to turn on"),
        (None, Some(true), "turned on mobile users"),
        (None, Some(false), "requested to turn on"),
    ] {
        let world = on_sase(2);
        enabled(&world, false);
        enabled(&world, false);
        match answer {
            Some(is_on) => {
                world.expect_status(Expect::post(ENABLE), 201, json!({"enabled": is_on}));
            }
            None => world.expect_empty(Expect::post(ENABLE)),
        }
        if let Some(is_on) = now {
            enabled(&world, is_on);
        }
        let run = run(&world, "enablement enable --force", "");
        let is_on = answer.or(now);
        assert_eq!(data(&run), json!({"enabled": is_on}));
        assert!(run.stderr_text().contains(says), "{}", run.stderr_text());
        world.done();
    }

    // The request is not repeated.
    let world = on_sase(2);
    enabled(&world, false);
    enabled(&world, false);
    world.expect_status(Expect::post(ENABLE), 503, json!({}));
    let error = failure(&run(&world, "enablement enable --force", ""), 1);
    assert!(
        error.contains("may already have acted") && error.contains("enablement get"),
        "{error}"
    );
    world.done();
}

#[test]
fn help_says_for_whom_it_is_and_that_nobody_tried_a_change() {
    let world = done(World::new(0));
    let help = |words: &str| {
        let run = world.run(&format!("sase mobile-agent {words} --help"));
        let text = run.stdout_text().into_owned();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    for resource in ["global-settings", "infrastructure-settings", "locations"] {
        let help = help(&format!("{resource} replace"));
        assert!(help.contains("all mobile users of the tenant"), "{help}");
    }
    assert!(help("enablement enable").contains("whole tenant"));
    let help = help("infrastructure-settings");
    assert!(
        help.contains("nobody has tried to create or change one"),
        "{help}"
    );

    world.done();
}
