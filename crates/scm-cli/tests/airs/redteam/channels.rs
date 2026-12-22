//! `scm airs redteam channels`: the channels of the network broker.

use std::fs;

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::super::World;
use super::{BROKER, data, failure, help, run, world};

fn uuid(number: usize) -> String {
    format!("5a1e0000-0000-4000-8000-{number:012}")
}

fn path() -> String {
    format!("{BROKER}/v1/channels")
}

fn one(number: usize) -> String {
    format!("{}/{}", path(), uuid(number))
}

/// A channel with a field that neither `scm` nor the SDK knows.
fn channel(number: usize, name: &str) -> Value {
    json!({
        "uuid": uuid(number), "name": name, "description": "To the harbour", "status": "ONLINE",
        "added_by": uuid(900), "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-02T08:00:00Z",
        "last_online_at": "2026-12-03T08:00:00Z", "connected_clients_count": 2, "outdated_clients_count": 0,
        "features": {"tide_tables": true}, "berth": {"near": ["pier"]},
    })
}

/// A request for a page.
fn page(skip: usize, limit: usize) -> Expect {
    Expect::get(path())
        .query("skip", skip.to_string())
        .query("limit", limit.to_string())
}

fn listed(items: &[Value], total: usize) -> Value {
    json!({"pagination": {"total_items": total}, "data": items})
}

/// Expects what it takes to find a channel by its name.
fn expect_found(world: &World, item: &Value) {
    world.expect(page(0, 100), 200, listed(std::slice::from_ref(item), 1));
    let id = item["uuid"].as_str().unwrap_or_default();
    world.expect(Expect::get(format!("{}/{id}", path())), 200, item.clone());
}

/// A definition file for `--file`.
#[track_caller]
fn file(world: &World, content: &Value) -> String {
    let path = world.sandbox.home().join("channels.json");
    fs::write(&path, content.to_string()).unwrap_or_else(|error| panic!("{error}"));
    path.display().to_string()
}

#[test]
fn every_page_is_read() {
    let world = world(1);
    let all: Vec<Value> = (0..101)
        .map(|number| channel(number, &format!("pier-{number}")))
        .collect();
    world.expect(page(0, 100), 200, listed(&all[..100], 101));
    world.expect(page(100, 100), 200, listed(&all[100..], 101));
    let shown = data(&run(&world, "channels list --all --output json"));
    assert_eq!(shown, Value::from(all));
    world.done();
}

#[test]
fn people_see_whether_a_channel_is_online() {
    let world = world(2);
    world.expect(page(0, 100), 200, listed(&[channel(1, "pier")], 1));
    let table = run(&world, "channels list --output table");
    let table = table.stdout_text();
    for text in ["pier", &uuid(1), "To the harbour", "ONLINE", "2026-12-03"] {
        assert!(table.contains(text), "{table}");
    }
    expect_found(&world, &channel(1, "pier"));
    let shown = run(&world, "channels get pier");
    let shown = shown.stdout_text();
    for text in [
        "Connected clients",
        "Outdated clients",
        "Added by",
        "2026-12-01",
    ] {
        assert!(shown.contains(text), "{shown}");
    }
    world.done();
}

/// Without a total, only an empty page ends the list.
#[test]
fn a_list_without_a_total_is_read_to_its_end() {
    for pagination in [json!({}), json!({"total_items": null})] {
        let world = world(1);
        let (first, second) = (channel(1, "pier"), channel(2, "quay"));
        let answer = |items: &[Value]| json!({"pagination": pagination, "data": items});
        world.expect(page(0, 100), 200, answer(std::slice::from_ref(&first)));
        world.expect(page(1, 100), 200, json!({"data": [second]}));
        world.expect(page(2, 100), 200, answer(&[]));
        let shown = data(&run(&world, "channels list --all --output json"));
        assert_eq!(shown, json!([first, second]));
        world.done();
    }
}

/// The SDK would make an empty list of it, and `import` would then create every channel again.
#[test]
fn an_answer_without_a_list_is_an_error() {
    for answer in [
        json!({}),
        json!({"pagination": {"total_items": 0}}),
        json!({"pagination": {"total_items": 1}, "data": null}),
    ] {
        let world = world(3);
        let content = file(&world, &json!([{"name": "pier"}]));
        world.expect(page(0, 100).times(3), 200, answer);
        for words in ["list", "get pier", &format!("import --file {content}")] {
            let error = failure(&run(&world, &format!("channels {words}")), 1);
            assert!(error.contains("does not understand"), "{error}");
        }
        world.done();
    }
}

#[test]
fn a_total_that_does_not_add_up_is_an_error() {
    let two = [channel(1, "pier"), channel(2, "quay")];
    let world_with = |total: Value| {
        let world = world(1);
        let answer = json!({"pagination": {"total_items": total}, "data": two});
        world.expect(page(0, 100), 200, answer);
        world
    };
    // More than there are.
    let world = world_with(json!(3));
    world.expect(page(2, 100), 200, listed(&[], 3));
    let error = failure(&run(&world, "channels list --all"), 1);
    assert!(error.contains("before its own count"), "{error}");
    world.done();
    // Fewer than it sent, or no number of things.
    for (total, why) in [
        (json!(1), "more items than it announced"),
        (json!(0), "more items than it announced"),
        (json!(-1), "does not understand"),
        (json!(2.5), "does not understand"),
    ] {
        let world = world_with(total);
        let error = failure(&run(&world, "channels list --all"), 1);
        assert!(error.contains(why), "{error}");
        world.done();
    }
}

#[test]
fn two_channels_of_one_name_are_told_apart_by_their_ids() {
    let world = world(3);
    let two = [channel(1, "pier"), channel(2, "pier")];
    world.expect(page(0, 100).times(3), 200, listed(&two, 2));
    let shown = data(&run(&world, "channels list --name pier --output json"));
    assert_eq!(shown, json!(two));
    let error = failure(&run(&world, "channels update pier --description x"), 1);
    for number in [1, 2] {
        assert!(error.contains(&uuid(number)), "{error}");
    }
    world.expect(Expect::get(one(2)), 200, two[1].clone());
    let shown = data(&run(
        &world,
        &format!("channels get {} --output json", uuid(2)),
    ));
    assert_eq!(shown, two[1]);
    world.done();
}

#[test]
fn the_service_applies_the_filter() {
    let world = world(1);
    world.expect(page(0, 100).query("status", "DRAFT"), 200, listed(&[], 0));
    let shown = data(&run(&world, "channels list --status DRAFT --output json"));
    assert_eq!(shown, json!([]));
    let error = failure(&run(&world, "channels list --status s3cret"), 2);
    assert!(
        error.contains("accepted values: ONLINE, OFFLINE, DRAFT"),
        "{error}"
    );
    world.done();
}

#[test]
fn create_sends_only_what_is_given() {
    let world = world(2);
    let made = channel(1, "pier");
    for (more, sent) in [
        ("", json!({"name": "pier"})),
        (
            " --description Harbour",
            json!({"name": "pier", "description": "Harbour"}),
        ),
    ] {
        let words = format!("channels create --name pier{more} --output json");
        let dry = run(&world, &format!("{words} --dry-run"));
        assert_eq!(data(&dry), sent);
        world.expect(Expect::post(path()).json(sent), 200, made.clone());
        assert_eq!(data(&run(&world, &words)), made);
    }
    world.done();
}

#[test]
fn nothing_deletes_a_channel_and_help_says_so() {
    let world = world(0);
    for verb in ["create", "import"] {
        let help = help(&world, &format!("channels {verb}"));
        assert_eq!(
            help.contains("cannot be deleted"),
            verb == "create",
            "{help}"
        );
    }
    for verb in ["delete", "replace"] {
        let error = failure(&run(&world, &format!("channels {verb} pier")), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}

/// The SDK would pass it on, and nobody knows what the service does with it.
#[test]
fn a_field_that_the_service_does_not_take_is_refused() {
    let world = world(2);
    let content = file(&world, &json!({"name": "pier", "descripton": "s3cret"}));
    for more in ["", " --dry-run"] {
        let words = format!("channels create --file {content}{more}");
        let error = failure(&run(&world, &words), 1);
        assert!(error.contains("`descripton`"), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
    let mut changed = channel(1, "pier");
    changed["berth"]["near"] = json!(["s3cret"]);
    let content = file(
        &world,
        &json!([changed, {"name": "quay", "colour": "s3cret"}]),
    );
    world.expect(page(0, 100).times(2), 200, listed(&[channel(1, "pier")], 1));
    for more in ["", " --dry-run"] {
        let words = format!("channels import --file {content} --output json{more}");
        let run = run(&world, &words);
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
        for text in ["`berth`", "`colour`"] {
            assert!(shown.contains(text), "{shown}");
        }
        assert!(!shown.contains("s3cret"), "{shown}");
    }
    world.done();
}

/// The SDK counts as JavaScript does, so an emoji counts twice.
#[test]
fn a_name_that_is_too_long_is_refused_before_anything_is_sent() {
    let world = world(2);
    for (name, fits) in [
        ("p".repeat(64), true),
        ("p".repeat(65), false),
        ("\u{e9}".repeat(64), true),
        ("\u{26f5}\u{1f6a2}".repeat(21) + "p", true),
        ("\u{1f6a2}".repeat(33), false),
    ] {
        let words = format!("channels create --name {name}");
        let dry = run(&world, &format!("{words} --dry-run"));
        if fits {
            assert_eq!(dry.code(), Some(0), "{name}: {}", dry.stderr_text());
            continue;
        }
        for run in [dry, run(&world, &words)] {
            let error = failure(&run, 1);
            assert!(
                error.contains("`name` must have at most 64 characters"),
                "{error}"
            );
        }
    }
    // What passes the check here also passes that of the SDK.
    let longest = "\u{1f6a2}".repeat(32);
    let sent = json!({"name": longest});
    world.expect(Expect::post(path()).json(sent), 200, channel(1, &longest));
    let made = run(&world, &format!("channels create --name {longest}"));
    assert_eq!(made.code(), Some(0), "{}", made.stderr_text());
    // A name that the service has already is not checked again.
    let long = channel(1, &"p".repeat(70));
    expect_found(&world, &long);
    let sent = json!({"description": "x"});
    world.expect(Expect::patch(one(1)).json(sent), 200, long.clone());
    let changed = run(
        &world,
        &format!("channels update {} --description x", "p".repeat(70)),
    );
    assert_eq!(changed.code(), Some(0), "{}", changed.stderr_text());
    world.done();
}

/// The body is the whole of what is sent, also when the service refuses it.
#[test]
fn a_change_sends_only_what_is_different() {
    for (status, code) in [(200, 0), (400, 1), (500, 1)] {
        for (words, sent) in [
            (
                "--description Lighthouse",
                json!({"description": "Lighthouse"}),
            ),
            ("--name quay", json!({"name": "quay"})),
            // The channel has this name already.
            ("--name pier --description x", json!({"description": "x"})),
        ] {
            let world = world(1);
            expect_found(&world, &channel(1, "pier"));
            world.expect(Expect::patch(one(1)).json(sent), status, channel(1, "pier"));
            let run = run(&world, &format!("channels update pier {words}"));
            assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
            world.done();
        }
    }
}

/// A channel with few fields: what the SDK or `scm` could fill in is neither shown nor sent.
#[test]
fn nothing_is_made_up_for_a_channel_that_has_little() {
    let world = world(3);
    let little = json!({"uuid": uuid(1), "name": "pier"});
    expect_found(&world, &little);
    assert_eq!(
        data(&run(&world, "channels get pier --output json")),
        little
    );
    expect_found(&world, &little);
    let dry = run(
        &world,
        "channels update pier --name quay --dry-run --output json",
    );
    assert_eq!(data(&dry), json!({"uuid": uuid(1), "name": "quay"}));
    expect_found(&world, &little);
    let same = run(&world, "channels update pier --name pier");
    assert!(same.stderr_text().contains("nothing changed"));
    world.done();
}

#[test]
fn an_import_sends_only_what_the_file_changes() {
    let world = world(2);
    // Everything that the service sets is out of date in the file.
    let mut old = channel(1, "pier");
    for field in [
        "status",
        "added_by",
        "created_at",
        "updated_at",
        "last_online_at",
    ] {
        old[field] = "old".into();
    }
    (old["connected_clients_count"], old["features"]) = (json!(9), json!({}));
    let mut changed = channel(2, "quay");
    changed["description"] = "Lighthouse".into();
    let mut new = channel(3, "slip");
    if let Some(new) = new.as_object_mut() {
        new.remove("uuid");
        new.remove("berth");
    }
    let content = file(&world, &json!([old, changed, new]));
    let there = [channel(1, "pier"), channel(2, "quay")];
    world.expect(page(0, 100).times(2), 200, listed(&there, 2));
    world.expect(Expect::get(one(2)).times(2), 200, there[1].clone());
    let words = format!("channels import --file {content} --output json");
    let dry = run(&world, &format!("{words} --dry-run"));
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    // The one that fails does not keep the next from being created.
    let sent = json!({"description": "Lighthouse"});
    world.expect(
        Expect::patch(one(2)).json(sent),
        400,
        json!({"code": "x", "message": "no"}),
    );
    let sent = json!({"name": "slip", "description": "To the harbour"});
    world.expect(Expect::post(path()).json(sent), 200, channel(3, "slip"));
    let done = run(&world, &words);
    assert_eq!(done.code(), Some(1), "{}", done.stderr_text());
    let report = done.stdout_text();
    for text in ["unchanged", "failed", "created"] {
        assert!(report.contains(text), "{report}");
    }
    world.done();
}

#[test]
fn an_export_can_be_imported_again() {
    let world = world(2);
    let there = [channel(1, "pier"), channel(2, "quay")];
    world.expect(page(0, 100).times(2), 200, listed(&there, 2));
    let exported = data(&run(&world, "channels export --output json"));
    assert_eq!(exported, json!(there));
    let content = file(&world, &exported);
    let again = run(&world, &format!("channels import --file {content}"));
    assert_eq!(again.code(), Some(0), "{}", again.stderr_text());
    world.done();
}

/// The SDK allows null for the description in an answer, but not for a new channel.
#[test]
fn an_export_without_a_description_can_be_imported_where_the_channel_is_new() {
    let world = world(3);
    let mut there = channel(1, "pier");
    there["description"] = Value::Null;
    if let Some(there) = there.as_object_mut() {
        there.remove("berth");
    }
    world.expect(page(0, 100), 200, listed(std::slice::from_ref(&there), 1));
    let exported = data(&run(&world, "channels export --output json"));
    assert_eq!(exported, json!([there]));
    let content = file(&world, &exported);
    world.expect(page(0, 100).times(2), 200, listed(&[], 0));
    let words = format!("channels import --file {content}");
    let dry = run(&world, &format!("{words} --dry-run"));
    assert_eq!(dry.code(), Some(0), "{}", dry.stdout_text());
    let sent = json!({"name": "pier"});
    world.expect(Expect::post(path()).json(sent), 200, there);
    let made = run(&world, &words);
    assert_eq!(made.code(), Some(0), "{}", made.stdout_text());
    world.done();
}

#[test]
fn a_description_can_be_emptied_but_not_changed_to_null() {
    let world = world(3);
    let words = |description: Value| {
        let content = file(&world, &json!({"name": "pier", "description": description}));
        format!("channels import --file {content}")
    };
    let null = words(Value::Null);
    for more in ["", " --dry-run"] {
        // The list is enough to see it.
        world.expect(page(0, 100), 200, listed(&[channel(1, "pier")], 1));
        let refused = run(&world, &format!("{null}{more} --output json"));
        assert_eq!(refused.code(), Some(1), "{}", refused.stderr_text());
        let report = refused.stdout_text();
        assert!(
            report.contains("`description` of a channel cannot be changed to null"),
            "{report}"
        );
    }
    let empty = words("".into());
    expect_found(&world, &channel(1, "pier"));
    let sent = json!({"description": ""});
    world.expect(Expect::patch(one(1)).json(sent), 200, channel(1, "pier"));
    let emptied = run(&world, &empty);
    assert_eq!(emptied.code(), Some(0), "{}", emptied.stdout_text());
    world.done();
}

#[test]
fn the_summary_is_about_all_channels() {
    let world = world(3);
    let stats = format!("{}/stats", path());
    let answer = json!({
        "online_channels": 1, "total_channels": 4, "client_version": "7.7", "docker_image": "images/ferry",
        "docker_registry": "registry.example", "helm_chart": "charts/ferry",
        "network_channels_server_domain": "tunnel.example", "berths": 3, "ferry_token": "s3cret-9",
    });
    world.expect(Expect::get(stats.clone()).times(2), 200, answer.clone());
    let mut hidden = answer;
    hidden["ferry_token"] = "[redacted]".into();
    let shown = data(&run(&world, "channels show-stats --output json"));
    assert_eq!(shown, hidden);
    let shown = run(&world, "channels show-stats");
    let shown = shown.stdout_text();
    for text in [
        "Online channels",
        "tunnel.example",
        "charts/ferry",
        "images/ferry",
        "7.7",
    ] {
        assert!(shown.contains(text), "{shown}");
    }
    // A number that is not there is not 0.
    world.expect(Expect::get(stats), 200, json!({"online_channels": 0}));
    let table = run(&world, "channels show-stats --output table");
    let row = table.stdout_text();
    let row: Vec<_> = row.lines().last().unwrap().split_whitespace().collect();
    assert_eq!(row[..2], ["0", "-"], "{row:?}");
    let error = failure(&run(&world, "channels show-stats pier"), 2);
    assert!(error.contains("unexpected argument"), "{error}");
    world.done();
}
