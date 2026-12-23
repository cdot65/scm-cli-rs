//! `scm airs redteam instances`: what the shared commands do not do. The service has no list of instances, says
//! with a good HTTP status that something failed, and does not return all that an update has to send.

use std::fs;

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::super::{World, done, traced};
use super::{MANAGEMENT, data, failure, help, run, world};

pub(super) const ID: &str = "harbour-7";
const AUTH_CODE: &str = "D7kelp41";
const OTHER_CODE: &str = "anemones";
const LOST: &str = "may already have acted on it";

/// What `update` has to be told, because the service does not return it.
const NOT_RETURNED: [&str; 7] = [
    "extra.deployment_profiles",
    "extra.airs_shared_by_tsg",
    "extra.airs_unshared_dps",
    "iam_controlled",
    "platform_region",
    "csp_tenant_id",
    "tsg_instances",
];

pub(super) fn path() -> String {
    format!("{MANAGEMENT}/v1/instances/{ID}")
}

/// An instance as the service returns it, with a field that nobody knows.
pub(super) fn instance(world: &World) -> Value {
    json!({
        "tsg_id": world.tenant.tsg_id, "tenant_id": ID, "app_id": "tidewatch", "region": "north-quay",
        "support_account_name": "Harbour Office", "internal": false, "tide_table": {"high": 4},
        "deployment_profiles": [
            {"profileName": "pier", "dAuthCode": AUTH_CODE, "moorings": "bollard-n1ne"}
        ],
    })
}

fn answer(world: &World) -> Value {
    json!({"tsg_id": world.tenant.tsg_id, "tenant_id": ID, "app_id": "tidewatch", "is_success": true})
}

fn new(world: &World) -> Value {
    json!({
        "tsg_id": world.tenant.tsg_id, "tenant_id": ID, "app_id": "tidewatch", "region": "north-quay",
        "extra": {"deployment_profiles": [{"profileName": "pier", "dAuthCode": AUTH_CODE, "aveTextRecord": 3}]},
    })
}

/// All that the service does not return.
fn rest() -> Value {
    json!({
        "extra": {
            "deployment_profiles": [{"profileName": "jetty", "dAuthCode": OTHER_CODE, "aveTextRecord": 7}],
            "airs_shared_by_tsg": "77", "airs_unshared_dps": null,
        },
        "iam_controlled": true, "platform_region": "south-quay", "csp_tenant_id": null,
        "tsg_instances": [{"berth": "cl0sed-berth"}],
    })
}

/// Runs the command with a file that has `definition`.
#[track_caller]
pub(super) fn with_file(world: &World, words: &str, definition: &Value) -> Run {
    let path = world.sandbox.home().join("definition.json");
    fs::write(&path, definition.to_string()).unwrap_or_else(|error| panic!("{error}"));
    run(world, &format!("{words} --file {}", path.display()))
}

#[track_caller]
pub(super) fn hides(run: &Run, secrets: &[&str]) {
    for text in [run.stdout_text(), run.stderr_text()] {
        for secret in secrets {
            assert!(!text.contains(secret), "{secret}: {text}");
        }
    }
}

#[test]
fn an_instance_is_shown_without_its_secrets() {
    let world = world(3);
    for format in ["json", "pretty", "table"] {
        world.expect(Expect::get(path()), 200, instance(&world));
        let run = run(
            &world,
            &format!("instances get {ID} --debug --output {format}"),
        );
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(run.stdout_text().contains("north-quay"));
        hides(&run, &[AUTH_CODE, "bollard-n1ne"]);
        if format == "json" {
            let mut expected = instance(&world);
            expected["deployment_profiles"][0]["dAuthCode"] = "[redacted]".into();
            expected["deployment_profiles"][0]["moorings"] = "[redacted]".into();
            assert_eq!(data(&run), expected);
        }
    }
    assert!(!traced(&world).contains(AUTH_CODE));
    world.done();
}

#[test]
fn no_list_means_no_list_and_no_files_of_all() {
    let world = world(0);
    for verb in ["list", "replace", "export", "import"] {
        let error = failure(&run(&world, &format!("instances {verb}")), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}

/// Every command acts on one tenant.
#[test]
fn an_instance_of_another_tenant_is_left_alone() {
    let world = world(4);
    let mut other = instance(&world);
    other["tsg_id"] = "4400000044".into();
    for words in ["get", "delete --force", "delete --dry-run"] {
        world.expect(Expect::get(path()), 200, other.clone());
        let (verb, flags) = words.split_once(' ').unwrap_or((words, "--quiet"));
        let error = failure(&run(&world, &format!("instances {verb} {ID} {flags}")), 1);
        assert!(error.contains("another tenant"), "{error}");
    }
    world.expect(Expect::get(path()), 200, other);
    let error = failure(
        &with_file(&world, &format!("instances update {ID}"), &rest()),
        1,
    );
    assert!(error.contains("another tenant"), "{error}");
    world.done();
}

#[test]
fn a_new_instance_is_sent_as_the_file_has_it() {
    let world = world(1);
    let sent = Expect::post(format!("{MANAGEMENT}/v1/instances")).json(new(&world));
    world.expect(sent, 200, answer(&world));
    let run = with_file(
        &world,
        "instances create --debug --output json",
        &new(&world),
    );
    let mut expected = new(&world);
    expected["extra"]["deployment_profiles"][0]["dAuthCode"] = "[redacted]".into();
    assert_eq!(data(&run), expected);
    assert!(run.stderr_text().contains("created the instance harbour-7"));
    hides(&run, &[AUTH_CODE]);
    assert!(!traced(&world).contains(AUTH_CODE));
    world.done();
}

#[test]
fn a_wrong_definition_is_refused_before_anything_is_sent() {
    let world = world(0);
    let cases: &[(&str, Value, &str)] = &[
        ("/tenant_id", Value::Null, "`tenant_id`"),
        ("/tenant_id", json!(1234), "`tenant_id`"),
        ("/tenant_id", json!(" "), "`tenant_id`"),
        ("/tsg_id", json!(1_000_000_001), "`tsg_id`"),
        ("/tsg_id", json!("4400000044"), "another tenant"),
        ("/app_id", json!(""), "`app_id`"),
        ("/region", Value::Null, "`region`"),
        ("/internal", json!("no"), "`internal`"),
        ("/regoin", json!("x"), "`regoin`"),
        // The SDK would send 0.
        (
            "/extra/deployment_profiles/0",
            json!({"profileName": "pier"}),
            "`extra.deployment_profiles.aveTextRecord`",
        ),
        ("/extra/airs_shared", json!("x"), "`extra.airs_shared`"),
        (
            "/extra/deployment_profiles/0/dAuthcode",
            json!("s3cret-code"),
            "`extra.deployment_profiles.dAuthcode`",
        ),
        (
            "/extra/deployment_profiles/0/attributes",
            json!([{"quantitty": 3, "x": "s3cret-code"}]),
            "`extra.deployment_profiles.attributes.quantitty`",
        ),
        (
            "/extra/deployment_profiles/0/dAuthCode",
            json!("[redacted]"),
            "put in the secret",
        ),
        (
            "/extra/deployment_profiles/0/dAuthCode",
            json!("****"),
            "put in the secret",
        ),
    ];
    for (pointer, value, expected) in cases {
        let mut definition = new(&world);
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        let place = definition.pointer_mut(parent).unwrap();
        match place.as_array_mut() {
            Some(list) => list[0] = value.clone(),
            None => place[key] = value.clone(),
        }
        for more in ["", " --dry-run"] {
            let run = with_file(&world, &format!("instances create{more}"), &definition);
            let error = failure(&run, 1);
            assert!(error.contains(expected), "{pointer}: {error}");
            assert!(!error.contains("s3cret-code"), "{error}");
        }
    }
    let run = with_file(&world, "instances create --dry-run", &new(&world));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(
        run.stderr_text()
            .contains("would create the instance harbour-7")
    );
    hides(&run, &[AUTH_CODE]);
    world.done();
}

/// A good HTTP status says only that the service took the request.
#[test]
fn an_answer_that_does_not_say_success_is_an_error() {
    let world = world(20);
    let with = |field: &str, value: Value| {
        let mut answer = answer(&world);
        answer[field] = value;
        answer
    };
    let mut silent = answer(&world);
    silent.as_object_mut().unwrap().remove("is_success");
    let answers = [
        with("is_success", json!(false)),
        silent,
        with("tenant_id", json!("harbour-8")),
        with("tsg_id", json!("4400000044")),
    ];
    let mut replies: Vec<Reply> = answers
        .into_iter()
        .map(|answer| Reply::json(200, answer))
        .collect();
    // The answer is lost.
    replies.push(Reply::empty(502));
    for reply in replies {
        let send = |expect: Expect| {
            world
                .fixture
                .expect(expect.bearer(&world.tenant.access_token), reply.clone());
        };
        let look = || world.expect(Expect::get(path()), 200, instance(&world));
        send(Expect::post(format!("{MANAGEMENT}/v1/instances")).any_body());
        let created = with_file(&world, "instances create", &new(&world));
        look();
        send(Expect::put(path()).any_body());
        let updated = with_file(&world, &format!("instances update {ID}"), &rest());
        look();
        send(Expect::delete(path()));
        let deleted = run(&world, &format!("instances delete {ID} --force"));
        for run in [created, updated, deleted] {
            let error = failure(&run, 1);
            assert!(error.contains(LOST), "{error}");
            assert!(error.contains("`instances get`"), "{error}");
            assert!(!error.contains("created the"), "{error}");
        }
    }
    world.done();
}

#[test]
fn an_update_names_each_field_that_it_would_lose() {
    let world = world(9);
    let update = format!("instances update {ID} --dry-run");
    let refused = |definition: &Value| {
        world.expect(Expect::get(path()), 200, instance(&world));
        failure(&with_file(&world, &update, definition), 1)
    };
    let error = refused(&json!({"region": "west-quay"}));
    for field in NOT_RETURNED {
        assert!(error.contains(&format!("`{field}`")), "{field}: {error}");
    }
    for field in NOT_RETURNED {
        let mut definition = rest();
        let (parent, key) = field
            .split_once('.')
            .map_or(("", field), |(parent, key)| (parent, key));
        let place = match parent {
            "" => &mut definition,
            parent => &mut definition[parent],
        };
        place.as_object_mut().unwrap().remove(key);
        let error = refused(&definition);
        for other in NOT_RETURNED {
            let is_named = error.contains(&format!("`{other}`"));
            assert_eq!(is_named, other == field, "{field}, {other}: {error}");
        }
    }
    // An object that is null has none of its fields.
    let mut definition = rest();
    definition["extra"] = Value::Null;
    let mut without = instance(&world);
    without["deployment_profiles"] = json!([]);
    world.expect(Expect::get(path()), 200, without);
    let run = with_file(&world, &update, &definition);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let help = help(&world, "instances update");
    for field in NOT_RETURNED {
        assert!(help.contains(&format!("`{field}`")), "{field}: {help}");
    }
    world.done();
}

#[test]
fn an_update_sends_the_whole_instance() {
    let world = world(1);
    let mut definition = rest();
    definition["region"] = "west-quay".into();
    world.expect(Expect::get(path()), 200, instance(&world));
    let sent = json!({
        "tsg_id": world.tenant.tsg_id, "tenant_id": ID, "app_id": "tidewatch", "region": "west-quay",
        "support_account_name": "Harbour Office", "internal": false, "tide_table": {"high": 4},
        "extra": {
            "deployment_profiles": [{"profileName": "jetty", "dAuthCode": OTHER_CODE, "aveTextRecord": 7}],
            "airs_shared_by_tsg": "77",
        },
        "iam_controlled": true, "platform_region": "south-quay",
        "tsg_instances": [{"berth": "cl0sed-berth"}],
    });
    world.expect(Expect::put(path()).json(sent), 200, answer(&world));
    let words = format!("instances update {ID} --debug --output json");
    let run = with_file(&world, &words, &definition);
    // The profiles that the instance had are not shown beside the new ones.
    let shown = json!({
        "tsg_id": world.tenant.tsg_id, "tenant_id": ID, "app_id": "tidewatch", "region": "west-quay",
        "support_account_name": "Harbour Office", "internal": false, "tide_table": {"high": 4},
        "extra": {
            "deployment_profiles": [{"profileName": "jetty", "dAuthCode": "[redacted]", "aveTextRecord": 7}],
            "airs_shared_by_tsg": "77", "airs_unshared_dps": null,
        },
        "iam_controlled": true, "platform_region": "south-quay", "csp_tenant_id": null,
        "tsg_instances": [{"berth": "[redacted]"}],
    });
    assert_eq!(data(&run), shown);
    hides(&run, &[AUTH_CODE, OTHER_CODE, "cl0sed-berth"]);
    for secret in [AUTH_CODE, OTHER_CODE, "cl0sed-berth"] {
        assert!(!traced(&world).contains(secret));
    }
    world.done();
}

/// The service returns the profiles in another place than it takes them.
#[test]
fn an_update_loses_no_part_of_a_deployment_profile() {
    let mut returned = json!([
        {
            "deploymentProfileId": "dp-1", "profileName": "pier", "dAuthCode": AUTH_CODE, "aveTextRecord": 3,
            "moorings": "bollard-n1ne", "attributes": [{"quantity": 1, "winch": "w1nch-code"}],
        },
        {"profileName": "slip", "aveTextRecord": 1},
    ]);
    let whole = returned.clone();
    let with = |change: &dyn Fn(&mut Value)| {
        let mut profiles = whole.clone();
        change(&mut profiles);
        profiles
    };
    let without = |field: &'static str| {
        with(&move |profiles| {
            profiles[0].as_object_mut().unwrap().remove(field);
        })
    };
    let refused = [
        (Value::Null, "deployment profiles that the instance has"),
        (without("dAuthCode"), "deployment_profiles.dAuthCode`"),
        (without("moorings"), "deployment_profiles.moorings`"),
        (without("attributes"), "deployment_profiles.attributes`"),
        (
            without("deploymentProfileId"),
            "deployment_profiles.deploymentProfileId`",
        ),
        (
            with(&|profiles| profiles[0]["attributes"] = json!([{"quantity": 2}])),
            "deployment_profiles.attributes.winch`",
        ),
        // It may be the first one with another name.
        (
            json!([{"profileName": "jetty", "aveTextRecord": 3}, whole[1]]),
            "deployment_profiles.dAuthCode`",
        ),
    ];
    let taken = [
        whole.clone(),
        json!([]),
        // A new one, beside those that are there.
        with(&|profiles| {
            let new = json!({"profileName": "jetty", "aveTextRecord": 3});
            profiles.as_array_mut().unwrap().push(new);
        }),
        with(&|profiles| {
            profiles[0]["profileName"] = "quay".into();
            profiles[0]["attributes"] = json!([]);
        }),
    ];
    let world = world(refused.len() + taken.len());
    let mut now = instance(&world);
    now["deployment_profiles"] = returned.take();
    let dry_run = |profiles: &Value| {
        let mut definition = rest();
        definition["extra"]["deployment_profiles"] = profiles.clone();
        world.expect(Expect::get(path()), 200, now.clone());
        let run = with_file(
            &world,
            &format!("instances update {ID} --dry-run"),
            &definition,
        );
        hides(&run, &[AUTH_CODE, "bollard-n1ne", "w1nch-code"]);
        run
    };
    for (profiles, expected) in &refused {
        let error = failure(&dry_run(profiles), 1);
        assert!(error.contains(expected), "{expected}: {error}");
        assert!(error.contains("`instances get`"), "{error}");
    }
    for profiles in &taken {
        let run = dry_run(profiles);
        assert_eq!(run.code(), Some(0), "{profiles}: {}", run.stderr_text());
    }
    world.done();
}

/// Of the fields that the SDK knows, only this one can be null in a request.
#[test]
fn null_empties_the_one_field_that_can_be_null() {
    let world = world(1);
    let mut now = instance(&world);
    now["tsg_instances"] = json!(["old-one-here"]);
    now.as_object_mut().unwrap().remove("deployment_profiles");
    now["lamp"] = Value::Null;
    world.expect(Expect::get(path()), 200, now);
    let sent = json!({
        "tsg_id": world.tenant.tsg_id, "tenant_id": ID, "app_id": "tidewatch", "region": "north-quay",
        "support_account_name": "Harbour Office", "internal": false, "tide_table": {"high": 4}, "lamp": null,
        "tsg_instances": null,
    });
    world.expect(Expect::put(path()).json(sent), 200, answer(&world));
    let definition = json!({
        "extra": null, "iam_controlled": null, "platform_region": null, "csp_tenant_id": null,
        "tsg_instances": null,
    });
    let run = with_file(&world, &format!("instances update {ID}"), &definition);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn the_normal_output_shows_what_is_sent() {
    let row = |run: &Run, heading: &str| {
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let text = run.stdout_text();
        let line = text.lines().find_map(|line| line.strip_prefix(heading));
        line.map(|line| line.trim_start_matches(':').trim().to_owned())
    };
    let world = world(2);
    let run = with_file(&world, "instances create --dry-run", &new(&world));
    let profiles = row(&run, "Deployment profiles").unwrap();
    assert!(profiles.contains("pier"), "{profiles}");
    assert_eq!(row(&run, "Platform region"), None);

    world.expect(Expect::get(path()), 200, instance(&world));
    let run = with_file(&world, &format!("instances update {ID} --dry-run"), &rest());
    let profiles = row(&run, "Deployment profiles").unwrap();
    assert!(
        profiles.contains("jetty") && !profiles.contains("pier"),
        "{profiles}"
    );
    for (heading, expected) in [
        ("AIRS shared by TSG", "77"),
        ("AIRS unshared profiles", "-"),
        ("IAM controlled", "true"),
        ("Platform region", "south-quay"),
        ("CSP tenant ID", "-"),
        ("TSG instances", r#"[{"berth":"[redacted]"}]"#),
    ] {
        assert_eq!(
            row(&run, heading).as_deref(),
            Some(expected),
            "{}",
            run.stdout_text()
        );
    }

    // The service does not return these, so nothing says that there are none.
    world.expect(Expect::get(path()), 200, instance(&world));
    let run = super::run(&world, &format!("instances get {ID}"));
    assert!(row(&run, "Deployment profiles").unwrap().contains("pier"));
    assert_eq!(row(&run, "Platform region"), None);
    assert_eq!(row(&run, "TSG instances"), None);
    world.done();
}

#[test]
fn a_secret_in_an_unexpected_place_is_hidden() {
    const CODE: &str = "Zq9kelp77X";
    let world = world(4);
    let mut definition = new(&world);
    definition["tsg_instances"] = CODE.into();
    let sent = Expect::post(format!("{MANAGEMENT}/v1/instances")).json(definition.clone());
    world.expect(sent, 200, answer(&world));
    for more in ["", " --dry-run"] {
        let words = format!("instances create --output json{more}");
        let run = with_file(&world, &words, &definition);
        assert_eq!(data(&run)["tsg_instances"], "[redacted]");
        hides(&run, &[CODE]);
    }
    for (field, value) in [
        ("tsg_instances", json!(CODE)),
        (
            "deployment_profiles",
            json!([{"attributes": [{"quantity": 1, "dAuthCode": CODE}]}]),
        ),
        (
            "deployment_profiles",
            json!([{"attributes": [{"name": "dAuthCode", "value": CODE}]}]),
        ),
    ] {
        let mut now = instance(&world);
        now[field] = value;
        world.expect(Expect::get(path()), 200, now);
        let run = run(&world, &format!("instances get {ID} --output json"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(run.stdout_text().contains("[redacted]"));
        hides(&run, &[CODE]);
    }
    world.done();
}

#[test]
fn an_update_moves_no_instance_and_sends_nothing_unknown() {
    let world = world(4);
    for (field, value) in [
        ("tsg_id", json!("4400000044")),
        ("tenant_id", json!("harbour-8")),
        ("regoin", json!("x")),
        ("app_id", Value::Null),
    ] {
        let mut definition = rest();
        definition[field] = value;
        world.expect(Expect::get(path()), 200, instance(&world));
        let run = with_file(&world, &format!("instances update {ID}"), &definition);
        let error = failure(&run, 1);
        assert!(error.contains(&format!("`{field}`")), "{error}");
    }
    world.done();
}

#[test]
fn a_deletion_says_what_nobody_can_see() {
    let world = world(3);
    world.expect(Expect::get(path()), 200, instance(&world));
    let run = run(&world, &format!("instances delete {ID} --dry-run"));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let said = run.stderr_text();
    for part in [
        "harbour-7",
        "tidewatch",
        "north-quay",
        "devices",
        "nothing changed",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    world.expect(Expect::get(path()), 200, instance(&world));
    world.expect(Expect::delete(path()), 200, answer(&world));
    let run = super::run(&world, &format!("instances delete {ID} --force"));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stderr_text().contains("deleted the instance harbour-7"));
    assert_eq!(run.stdout_text(), "");
    assert!(help(&world, "instances delete").contains("devices"));
    world.done();
}

#[test]
fn an_unknown_id_is_not_repeated() {
    let world = world(1);
    let missing = Expect::get(format!("{MANAGEMENT}/v1/instances/s3cret-id"));
    world.expect(missing, 404, json!({}));
    let error = failure(&run(&world, "instances get s3cret-id"), 1);
    assert!(error.contains("no instance with that ID"), "{error}");
    assert!(!error.contains("s3cret-id"), "{error}");
    done(world.fixture.verify());
}
