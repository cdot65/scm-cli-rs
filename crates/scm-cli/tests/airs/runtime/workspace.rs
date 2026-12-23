//! `--workspace` of `scm airs runtime`. The service answers to the UUID of a workspace, to `workspace_default` for
//! the default one and to a wrong word with an empty list, so nothing may be sent with a word that was not found.

use std::fs;

use scm_cli_test_harness::{Expect, Fixture, Reply, Run, Runner, TestTenant};
use serde_json::{Value, json};

use super::super::{SCM, World, data, done, failure};
use super::scan::{BOTH, Hosts};

const SERVICE: &str = "/airs/workspace/v1/workspaces";
const GATEWAY: &str = "/ai_gw/v2/workspaces";
const MGMT: &str = "/aisec/v1/mgmt";

const LAB: &str = "5e000000-0000-4000-8000-00000000000a";
const MAIN: &str = "5e000000-0000-4000-8000-00000000000b";
const PROFILE: &str = "5e000000-0000-4000-8000-000000000021";
const OLD: &str = "5e000000-0000-4000-8000-000000000022";
const TOPIC: &str = "5e000000-0000-4000-8000-000000000031";

const IN_LAB: &str = "in the workspace orchard (ID 5e000000-0000-4000-8000-00000000000a)";

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps", "sase"], sign_ins))
}

/// A workspace as the Workspace Service has it.
fn in_service(id: &str, name: &str, is_default: bool, status: &str) -> Value {
    json!({
        "id": id, "name": name, "description": null, "scope_name": "fruit", "is_default": is_default,
        "status": status, "tsg_id": "1", "created_at": "2026-12-01T10:00:00Z", "updated_at": null,
        "created_by": "ops@example.test",
    })
}

fn orchard() -> Value {
    in_service(LAB, "orchard", false, "active")
}

fn meadow() -> Value {
    in_service(MAIN, "meadow", true, "active")
}

/// The answer of the AI Gateway, which has both. Its word on which one is the default is not what counts.
fn gateway() -> Value {
    let of = |id: &str, name: &str, slug: &str| {
        json!({
            "id": id, "slug": slug, "name": name, "icon": null, "description": null,
            "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
            "is_default": 0, "status": "active", "scope_name": "fruit", "object": "workspace",
        })
    };
    let both = [of(LAB, "orchard", "ws-orch"), of(MAIN, "meadow", "ws-mead")];
    json!({"object": "list", "total": 2, "has_more": false, "data": both})
}

fn named(name: &str) -> Expect {
    let page = Expect::get(SERVICE)
        .query("limit", "100")
        .query("offset", "0");
    page.query("exact_name", name)
}

fn services(items: &[Value]) -> Value {
    json!({"workspaces": items, "total_count": items.len(), "limit": 100, "offset": 0})
}

/// Expects both requests for a word that is no UUID. The Workspace Service has `items` of that name.
fn looks_up(fixture: &Fixture, tenant: &TestTenant, typed: &str, items: &[Value]) {
    for (request, answer) in [
        (named(typed), services(items)),
        (Expect::get(GATEWAY), gateway()),
    ] {
        fixture.expect(
            request.bearer(&tenant.access_token),
            Reply::json(200, answer),
        );
    }
}

/// Expects the request for one workspace by its UUID.
fn reads(world: &World, id: &str, status: u16, answer: Value) {
    world.expect(Expect::get(format!("{SERVICE}/{id}")), status, answer);
}

/// The service account may not do this.
fn refuses(world: &World, request: Expect) {
    let reply = Reply::json(403, json!({})).header("x-opa-decision", "false");
    let request = request.bearer(&world.tenant.access_token);
    world.fixture.expect(request, reply);
}

/// Runs `scm airs runtime <words> <more>`.
#[track_caller]
fn run(world: &World, words: &str, more: &[&str]) -> Run {
    let words = format!("airs runtime {words}");
    let args: Vec<&str> = words.split(' ').chain(more.iter().copied()).collect();
    done(world.runner(&args).run())
}

fn list_of(world: &World, what: &str, offset: &str) -> Expect {
    Expect::get(format!("{MGMT}/{what}/tsg/{}", world.tenant.tsg_id))
        .query("offset", offset)
        .query("limit", "100")
}

fn profile(id: &str, revision: u32) -> Value {
    let policy = json!({"ai-security-profiles": [], "dlp-data-profiles": []});
    json!({
        "profile_id": id, "profile_name": "till", "revision": revision, "active": true, "policy": policy,
    })
}

fn topic() -> Value {
    json!({
        "topic_id": TOPIC, "topic_name": "Grafting", "revision": 2, "active": true,
        "description": "Joining trees", "examples": ["Which knife?", "When?"],
    })
}

fn key() -> Value {
    json!({
        "api_key_id": "k-9", "api_key_name": "gate", "api_key_last8": "gate0001", "auth_code": "Z7712045", "cust_app": "stall",
        "rotation_time_interval": 3, "rotation_time_unit": "months", "revoked": false,
        "expiration": "2027-05-01T00:00:00Z", "status": "active", "created_by": "ida@example.com",
    })
}

fn app() -> Value {
    json!({
        "customer_appId": "a-9", "app_name": "stall", "tsg_id": "1234567890", "cloud_provider": "nimbus",
        "environment": "trial", "created_by": "ida@example.com", "updated_by": "ida@example.com",
        "status": "active", "api_keys_dp_info": [],
    })
}

/// A command, how often it signs in, and the requests about its items with their answers.
type Case = (&'static str, usize, Vec<(Expect, Value)>);

/// Every command that changes or shows something in a workspace, with a list in two pages for each resource.
fn cases(world: &World) -> Vec<Case> {
    let list = |what: &str, field: &str, item: Value| {
        let latest = |page: Expect| {
            if what == "profiles" {
                page.query("latest", "true")
            } else {
                page
            }
        };
        let mut other = item.clone();
        for name in [
            "profile_id",
            "profile_name",
            "topic_id",
            "topic_name",
            "api_key_id",
            "api_key_name",
            "customer_appId",
            "app_name",
        ] {
            if other.get(name).is_some() {
                other[name] = if name.starts_with("profile_id") || name == "topic_id" {
                    "5e000000-0000-4000-8000-0000000000ff".into()
                } else {
                    "other".into()
                };
            }
        }
        vec![
            (
                latest(list_of(world, what, "0")),
                json!({field: [other], "next_offset": 100}),
            ),
            (latest(list_of(world, what, "100")), json!({field: [item]})),
        ]
    };
    let profiles = || list("profiles", "ai_profiles", profile(PROFILE, 4));
    let latest = || {
        let page = list_of(world, "profiles", "0").query("latest", "true");
        (page, json!({"ai_profiles": [profile(PROFILE, 4)]}))
    };
    let all = || {
        let page = list_of(world, "profiles", "0").query("latest", "false");
        (
            page,
            json!({"ai_profiles": [profile(PROFILE, 4), profile(OLD, 3)]}),
        )
    };
    let topics = || list("topics", "custom_topics", topic());
    let with_topic = |id, revision, topics: Value| {
        let mut profile = profile(id, revision);
        profile["policy"] = json!({"ai-security-profiles": [{"model-configuration": {
            "model-protection": [{"name": "topic-guardrails", "action": "allow", "topic-list": [
                {"action": "block", "topic": topics},
            ]}],
        }}]});
        profile
    };
    let grafting = || json!([{"topic_id": TOPIC, "topic_name": "Grafting", "revision": 2}]);
    // The profile without the topic, or with it.
    let till = |topics: Value| {
        let page = list_of(world, "profiles", "0").query("latest", "true");
        (
            page,
            json!({"ai_profiles": [with_topic(PROFILE, 4, topics)]}),
        )
    };
    let becomes = |topics: Value| {
        let put = Expect::put(format!("{MGMT}/profile/uuid/{PROFILE}")).any_body();
        (put, with_topic(OLD, 5, topics))
    };
    let keys = || list("apikeys", "api_keys", key());
    let apps = || list("customerapp", "customer_apps", app());
    let with = |mut requests: Vec<(Expect, Value)>, more: Vec<(Expect, Value)>| {
        requests.extend(more);
        requests
    };
    let who = &world.tenant.client_id;
    let ok = || json!({"message": "ok"});
    let delete = |path: String| Expect::delete(format!("{MGMT}/{path}"));
    vec![
        ("profiles list --all", 1, profiles()),
        ("profiles get till", 1, profiles()),
        ("profiles export", 1, profiles()),
        (
            "profiles create --file profile.json",
            1,
            vec![(
                Expect::post(format!("{MGMT}/profile")).any_body(),
                profile(PROFILE, 1),
            )],
        ),
        (
            "profiles update till --active false",
            1,
            with(
                profiles(),
                vec![(
                    Expect::put(format!("{MGMT}/profile/uuid/{PROFILE}")).any_body(),
                    profile(OLD, 5),
                )],
            ),
        ),
        (
            "profiles import --file profile.json",
            1,
            vec![
                (
                    list_of(world, "profiles", "0").query("latest", "true"),
                    json!({"ai_profiles": []}),
                ),
                (
                    Expect::post(format!("{MGMT}/profile")).any_body(),
                    profile(PROFILE, 1),
                ),
            ],
        ),
        (
            "profiles delete till --force",
            2,
            vec![
                latest(),
                (delete(format!("profile/{PROFILE}")), ok()),
                latest(),
            ],
        ),
        ("profiles delete till --dry-run", 1, vec![latest(), all()]),
        ("profiles revisions till", 1, vec![latest(), all()]),
        (
            "profiles prune till --force",
            2,
            vec![
                latest(),
                all(),
                latest(),
                (delete(format!("profile/{OLD}")), ok()),
            ],
        ),
        ("topics list --all", 1, topics()),
        (
            "topics create --name Grafting --description d --example a --example b",
            1,
            vec![(Expect::post(format!("{MGMT}/topic")).any_body(), topic())],
        ),
        (
            "topics update Grafting --active false",
            1,
            with(
                topics(),
                vec![(
                    Expect::put(format!("{MGMT}/topic/uuid/{TOPIC}")).any_body(),
                    topic(),
                )],
            ),
        ),
        (
            "topics delete Grafting --force",
            2,
            with(topics(), vec![(delete(format!("topic/{TOPIC}")), ok())]),
        ),
        (
            "topics apply Grafting --profile till --intent block",
            1,
            with(topics(), vec![till(json!(null)), becomes(grafting())]),
        ),
        (
            "topics revert Grafting --profile till --force",
            2,
            with(
                topics(),
                vec![
                    till(grafting()),
                    till(grafting()),
                    all(),
                    till(grafting()),
                    becomes(json!(null)),
                    (delete(format!("topic/{TOPIC}")), ok()),
                ],
            ),
        ),
        ("api-keys list --all", 1, keys()),
        (
            "api-keys regenerate gate --force --secret-output new-value",
            2,
            with(
                keys(),
                vec![(
                    Expect::post(format!("{MGMT}/apikey/regenerate/k-9")).any_body(),
                    {
                        let mut made = key();
                        made["api_key"] = "made-up-orchard-value".into();
                        made
                    },
                )],
            ),
        ),
        (
            "api-keys delete gate --force",
            2,
            with(
                keys(),
                vec![(
                    delete("apikey/delete/gate".into()).query("updated_by", who),
                    ok(),
                )],
            ),
        ),
        ("customer-apps list --all", 1, apps()),
        (
            "customer-apps update stall --environment live",
            1,
            with(
                apps(),
                vec![(
                    Expect::put(format!("{MGMT}/customerapp"))
                        .query("customer_app_id", "a-9")
                        .any_body(),
                    app(),
                )],
            ),
        ),
        (
            "customer-apps delete stall --force",
            2,
            with(
                apps(),
                vec![(
                    delete("customerapp".into())
                        .query("app_name", "stall")
                        .query("updated_by", who),
                    ok(),
                )],
            ),
        ),
        (
            "exception-patterns create --label a --pattern b --match-type exact",
            1,
            vec![(
                Expect::post(format!("{MGMT}/exceptionpattern")).any_body(),
                json!({"pattern_id": "p-9", "label": "a", "pattern": "b", "match_type": "exact"}),
            )],
        ),
    ]
}

/// Runs the case with this number. What the flag needs is expected with `look`, and each request about an item
/// has to name `header`.
#[track_caller]
fn check(index: usize, flag: &[&str], header: &str, place: &str, look: impl Fn(&World)) {
    let world = world(0);
    let (words, sign_ins, requests) = cases(&world).swap_remove(index);
    for _ in 0..sign_ins {
        world.fixture.expect_token(&world.tenant);
    }
    look(&world);
    for (request, answer) in requests {
        world.expect(request.header("x-workspace-id", header), 200, answer);
    }
    let file = json!({"profile_name": "till", "policy": {"ai-security-profiles": []}});
    let home = world.sandbox.home().to_owned();
    let written = fs::write(home.join("profile.json"), file.to_string());
    assert!(written.is_ok(), "{written:?}");
    let run = run(&world, words, flag);
    assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
    let status = run.stderr_text();
    let is_shown = words.contains(" list") || words.contains(" get") || words.contains(" export");
    assert!(is_shown || status.contains(place), "{words}: {status}");
    // Neither the lookup nor anything else asks twice, and the services of the lookup get no header.
    for request in world.fixture.requests() {
        let has = request
            .header_names()
            .iter()
            .any(|name| name == "x-workspace-id");
        assert_eq!(has, request.path().starts_with(MGMT), "{}", request.path());
    }
    world.done();
}

fn count() -> usize {
    cases(&world(0)).len()
}

#[test]
fn every_request_of_a_command_has_the_uuid_that_was_found_once() {
    for index in 0..count() {
        let place = IN_LAB.trim_start_matches("in ");
        check(index, &["--workspace", "orchard"], LAB, place, |world| {
            looks_up(&world.fixture, &world.tenant, "orchard", &[orchard()]);
        });
    }
}

#[test]
fn without_the_flag_every_request_names_the_default_workspace_and_so_does_the_message() {
    for index in 0..count() {
        let place = "the default workspace";
        check(index, &[], "workspace_default", place, |_| {});
    }
}

/// Only the Workspace Service says which one is the default, so a slug or a UUID is looked for there too.
#[test]
fn a_name_a_uuid_and_a_slug_all_become_what_the_service_takes() {
    let upper = LAB.to_uppercase();
    for (typed, id, item, header) in [
        ("orchard", LAB, orchard(), LAB),
        ("ws-orch", LAB, orchard(), LAB),
        (LAB, LAB, orchard(), LAB),
        (&*upper, LAB, orchard(), LAB),
        ("meadow", MAIN, meadow(), "workspace_default"),
        ("ws-mead", MAIN, meadow(), "workspace_default"),
        (MAIN, MAIN, meadow(), "workspace_default"),
    ] {
        let world = world(1);
        if typed.eq_ignore_ascii_case(id) {
            reads(&world, typed, 200, item);
        } else if item["name"] == typed {
            looks_up(&world.fixture, &world.tenant, typed, &[item]);
        } else {
            looks_up(&world.fixture, &world.tenant, typed, &[]);
            reads(&world, id, 200, item);
        }
        let list = list_of(&world, "topics", "0").header("x-workspace-id", header);
        world.expect(list, 200, json!({"custom_topics": []}));
        let run = run(&world, "topics list --output json", &["--workspace", typed]);
        assert_eq!(data(&run), json!([]), "{typed}");
        world.done();
    }
}

/// An empty list would look as if there were nothing, and something new would go nowhere.
#[test]
fn a_workspace_that_was_not_found_is_never_passed_on() {
    let missing = "there is no workspace with that name, ID or slug";
    let commands: [(&str, &[&str]); 3] = [
        ("topics list", &[]),
        (
            "exception-patterns create --label a --pattern b --match-type exact",
            &["--dry-run"],
        ),
        ("profiles prune --dry-run", &[]),
    ];
    for (words, more) in commands {
        // The word that the header takes for the default workspace is no name of one.
        for typed in ["s3cret-word", "workspace_default"] {
            let world = world(1);
            looks_up(&world.fixture, &world.tenant, typed, &[]);
            let error = failure(
                &run(&world, words, &[more, &["--workspace", typed]].concat()),
                1,
            );
            assert!(error.contains(missing), "{error}");
            assert!(error.contains("without `--workspace`"), "{error}");
            assert!(!error.contains(typed), "{error}");
            world.done();
        }
        let refused = |answers: &dyn Fn(&World), typed: &str, why: &str| {
            let world = world(1);
            answers(&world);
            let error = failure(
                &run(&world, words, &[more, &["--workspace", typed]].concat()),
                1,
            );
            assert!(error.contains(why), "{error}");
            world.done();
        };
        let twins = [orchard(), in_service(MAIN, "orchard", false, "active")];
        refused(
            &|world| looks_up(&world.fixture, &world.tenant, "orchard", &twins),
            "orchard",
            "2 items match",
        );
        let by_id = "there is no workspace with that ID";
        refused(&|world| reads(world, LAB, 404, json!({})), LAB, by_id);
        // Another permission than that of the runtime service.
        let lookup = "the workspace could not be looked up: ";
        refused(
            &|world| refuses(world, Expect::get(format!("{SERVICE}/{LAB}"))),
            LAB,
            lookup,
        );
        refused(&|world| refuses(world, named("orchard")), "orchard", lookup);
        // The gateway has it, and the service that says whether it is the default one does not.
        refused(
            &|world| {
                looks_up(&world.fixture, &world.tenant, "ws-orch", &[]);
                reads(world, LAB, 404, json!({}));
            },
            "ws-orch",
            "the Workspace Service does not have the workspace orchard",
        );
    }
}

/// The runtime service has answered for a workspace that is `broken`. An empty list is also what it answers for
/// a wrong one, so the status is told.
#[test]
fn a_workspace_that_is_not_active_is_used_and_its_status_is_told() {
    for status in ["pending", "broken", "archived"] {
        let world = world(1);
        let item = in_service(LAB, "orchard", false, status);
        looks_up(&world.fixture, &world.tenant, "orchard", &[item]);
        let list = list_of(&world, "topics", "0").header("x-workspace-id", LAB);
        world.expect(list, 200, json!({"custom_topics": []}));
        let words = "topics list --output json";
        let run = run(&world, words, &["--workspace", "orchard"]);
        assert_eq!(data(&run), json!([]));
        let expected = format!("the workspace orchard (ID {LAB}) has the status `{status}`");
        let told = run.stderr_text();
        assert!(told.contains(&expected), "{told}");
        world.done();
    }
    let world = world(1);
    let item = in_service(MAIN, "meadow", true, "broken");
    looks_up(&world.fixture, &world.tenant, "meadow", &[item]);
    let list = list_of(&world, "topics", "0").header("x-workspace-id", "workspace_default");
    world.expect(list, 200, json!({"custom_topics": []}));
    let run = run(
        &world,
        "topics list --output json",
        &["--workspace", "meadow"],
    );
    assert_eq!(data(&run), json!([]));
    world.done();
}

/// The auth code comes from the tenant, and is not even looked for if the workspace is wrong.
#[test]
fn a_new_key_goes_into_the_workspace_and_its_deployment_profile_comes_from_the_tenant() {
    let create = "api-keys create --name gate --customer-app stall --rotation-interval 3 --rotation-unit months \
                  --deployment-profile gold --workspace orchard";
    let world = world(3);
    looks_up(&world.fixture, &world.tenant, "orchard", &[orchard()]);
    let profiles = json!({
        "status": "success", "deployment_profiles": [{"dp_name": "gold", "auth_code": "Z7712045"}],
    });
    world.expect(
        Expect::get(format!("{MGMT}/deploymentprofiles")),
        200,
        profiles,
    );
    let mut made = key();
    made["api_key"] = "made-up-orchard-value".into();
    let post = Expect::post(format!("{MGMT}/apikey"))
        .header("x-workspace-id", LAB)
        .any_body();
    world.expect(post, 200, made);
    let created = run(&world, create, &["--secret-output", "new-value"]);
    assert_eq!(created.code(), Some(0), "{}", created.stderr_text());
    let status = created.stderr_text();
    assert!(
        status.contains(&format!("created the API key gate {IN_LAB}")),
        "{status}"
    );
    let requests = world.fixture.requests();
    let inventory = requests
        .iter()
        .find(|request| request.path().ends_with("deploymentprofiles"))
        .unwrap();
    assert!(!inventory.header_names().contains(&"x-workspace-id".into()));

    looks_up(&world.fixture, &world.tenant, "barn", &[]);
    let create = create.replace("orchard", "barn");
    let error = failure(
        &run(&world, &create, &["--secret-output", "other-value"]),
        1,
    );
    assert!(error.contains("there is no workspace"), "{error}");
    assert!(!error.contains("--deployment-profile"), "{error}");
    assert!(!world.sandbox.home().join("other-value").exists());
    world.done();
}

/// What goes is said before it goes, so a wrong workspace can be seen.
#[test]
fn a_dry_run_and_a_file_say_which_workspace_it_is() {
    let world = world(4);
    let latest = |world: &World, times| {
        let page = list_of(world, "profiles", "0").query("latest", "true");
        let page = page.header("x-workspace-id", LAB).times(times);
        world.expect(page, 200, json!({"ai_profiles": [profile(PROFILE, 4)]}));
    };
    let all = |world: &World| {
        let page = list_of(world, "profiles", "0").query("latest", "false");
        let answer = json!({"ai_profiles": [profile(PROFILE, 4), profile(OLD, 3)]});
        world.expect(page.header("x-workspace-id", LAB), 200, answer);
    };
    let file = world.sandbox.home().join("till.yaml");
    for (words, expected) in [
        (
            "profiles delete till --dry-run",
            format!(
                "would delete the security profile till (ID {PROFILE}), but only its revision 4: revision 3 stays \
                 and then becomes the latest, {IN_LAB}"
            ),
        ),
        (
            "profiles prune till --dry-run",
            format!("(3) of the security profile till {IN_LAB} and keep only"),
        ),
        (
            "profiles export --to-file till.yaml",
            format!("exported 1 security profile from the workspace orchard (ID {LAB})"),
        ),
        (
            "profiles import --dry-run --file till.yaml",
            format!("dry run: nothing changed {IN_LAB}"),
        ),
    ] {
        looks_up(&world.fixture, &world.tenant, "orchard", &[orchard()]);
        latest(&world, 1);
        if words.contains("delete") || words.contains("prune") {
            all(&world);
        }
        let run = run(&world, words, &["--workspace", "orchard"]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let status = run.stderr_text();
        assert!(status.contains(&expected), "{words}: {status}");
    }
    // Only the message says it. The file can go into any workspace.
    let file = fs::read_to_string(file).unwrap();
    assert!(!file.contains(LAB) && !file.contains("orchard"), "{file}");
    world.done();
}

#[test]
fn eval_finds_the_topic_and_the_profile_in_the_same_workspace_with_one_lookup() {
    let hosts = done(Hosts::new(BOTH));
    let Hosts { others, tenant, .. } = &hosts;
    others.expect_token(tenant);
    looks_up(others, tenant, "orchard", &[orchard()]);
    let mut strict = profile(PROFILE, 4);
    strict["policy"] = json!({"ai-security-profiles": [{
        "model-type": "default",
        "model-configuration": {"model-protection": [{
            "name": "topic-guardrails", "action": "block",
            "topic-list": [{"action": "block", "topic": [
                {"topic_id": TOPIC, "topic_name": "Grafting", "revision": 2},
            ]}],
        }]},
    }]});
    for (what, answer) in [
        ("topics", json!({"custom_topics": [topic()]})),
        ("profiles", json!({"ai_profiles": [strict]})),
    ] {
        let list = Expect::get(format!("{MGMT}/{what}/tsg/{}", tenant.tsg_id))
            .query("offset", "0")
            .query("limit", "100")
            .header("x-workspace-id", LAB)
            .bearer(&tenant.access_token);
        let list = if what == "profiles" {
            list.query("latest", "true")
        } else {
            list
        };
        others.expect(list, Reply::json(200, answer));
    }
    let rows = hosts.sandbox.home().join("rows.csv");
    fs::write(rows, "prompt,expected\nlichen,block\n").unwrap();
    let words = "airs runtime topics eval Grafting --profile till --file rows.csv --workspace orchard \
                 --dry-run --output json";
    let run = hosts.run(Runner::new(&hosts.sandbox, SCM).args(words.split(' ')));
    assert_eq!(data(&run)["profile_id"], PROFILE);
    let status = run.stderr_text();
    let expected = format!("would scan 1 prompt with the security profile till {IN_LAB}");
    assert!(status.contains(&expected), "{status}");
    hosts.done();
}

#[test]
fn help_says_what_happens_without_it_and_what_belongs_to_the_tenant_has_no_flag() {
    let world = world(0);
    let help = |words: &str| {
        let text = run(&world, words, &["--help"]).stdout_text().into_owned();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let without = "Without `--workspace`, this acts in the default workspace";
    for words in [
        "profiles list",
        "profiles prune",
        "profiles revisions",
        "topics apply",
        "topics eval",
        "topics revert",
        "topics create",
        "api-keys regenerate",
        "customer-apps update",
        "exception-patterns create",
    ] {
        let help = help(words);
        assert!(help.contains("--workspace <WORKSPACE>"), "{words}: {help}");
        assert!(help.contains(without), "{words}: {help}");
    }
    let export = help("topics export");
    assert!(export.contains("does not say which workspace"), "{export}");
    for words in [
        "deployment-profiles list",
        "applications list",
        "sessions list",
        "customer-apps consumption",
        "scan",
        "scan-results search",
    ] {
        let help = help(words);
        assert!(!help.contains("--workspace"), "{words}: {help}");
    }
    world.done();
}

/// Whoever follows the advice of such an error in another workspace may break or delete another key.
#[test]
fn an_error_after_a_change_says_in_which_workspace_it_was_made() {
    let lost = "but its secret is lost";
    let maybe = "the service may already have acted on it";
    let post = |path: &str| Expect::post(format!("{MGMT}/{path}")).any_body();
    for (flag, header, place) in [
        (&["--workspace", "orchard"][..], LAB, IN_LAB),
        (&[], "workspace_default", "in the default workspace"),
    ] {
        for (words, is_found, request, status, expected, advice) in [
            (
                "api-keys create --file key.json --secret-output value",
                false,
                post("apikey"),
                200,
                format!("the service created the API key gate (ID k-9) {place}, {lost}"),
                "in the same workspace, `regenerate` gives it another value",
            ),
            (
                "api-keys create --file key.json --secret-output value",
                false,
                post("apikey"),
                500,
                format!("{maybe} {place}, and then the secret that it made is lost"),
                "in the same workspace, `regenerate` gives it another value",
            ),
            (
                "api-keys regenerate gate --force --secret-output value",
                true,
                post("apikey/regenerate/k-9"),
                200,
                format!("`regenerate` is done for the API key gate (ID k-9) {place}, {lost}"),
                "run `regenerate` again in the same workspace",
            ),
            (
                "api-keys regenerate gate --force --secret-output value",
                true,
                post("apikey/regenerate/k-9"),
                500,
                format!("{maybe} {place}, and then the secret that it made is lost"),
                "run `regenerate` again in the same workspace",
            ),
            (
                "api-keys delete gate --force",
                true,
                Expect::delete(format!("{MGMT}/apikey/delete/gate")),
                500,
                format!("{maybe} {place}"),
                "",
            ),
        ] {
            let world = world(if is_found { 2 } else { 1 });
            let request = if words.contains("delete") {
                request.query("updated_by", &world.tenant.client_id)
            } else {
                request
            };
            if !flag.is_empty() {
                looks_up(&world.fixture, &world.tenant, "orchard", &[orchard()]);
            }
            if is_found {
                let list = list_of(&world, "apikeys", "0").header("x-workspace-id", header);
                world.expect(list, 200, json!({"api_keys": [key()]}));
            }
            world.expect(request.header("x-workspace-id", header), status, key());
            let new = json!({
                "api_key_name": "gate", "auth_code": "Z7712045", "cust_app": "stall",
                "rotation_time_interval": 3, "rotation_time_unit": "months",
            });
            fs::write(world.sandbox.home().join("key.json"), new.to_string()).unwrap();
            let error = failure(&run(&world, words, flag), 1);
            assert!(error.contains(&expected), "{words}: {error}");
            assert!(error.contains(advice), "{words}: {error}");
            world.done();
        }
    }
}

/// `revisions` shows another profile, or none, in another workspace.
#[test]
fn a_prune_that_fails_says_in_which_workspace() {
    let latest = |id, revision| json!({"ai_profiles": [profile(id, revision)]});
    for (now, status, expected) in [
        (
            latest(PROFILE, 4),
            Some(500),
            format!("`prune` stopped {IN_LAB}: it is not known whether revision 3"),
        ),
        (
            latest(PROFILE, 4),
            Some(409),
            format!("1 of 1 old revision {IN_LAB} could not be deleted"),
        ),
        (
            latest(MAIN, 5),
            None,
            format!("`prune` stopped {IN_LAB}: nothing was deleted: "),
        ),
    ] {
        let world = world(2);
        looks_up(&world.fixture, &world.tenant, "orchard", &[orchard()]);
        let all = json!({"ai_profiles": [profile(PROFILE, 4), profile(OLD, 3)]});
        for (is_latest, answer) in [("true", latest(PROFILE, 4)), ("false", all), ("true", now)] {
            let list = list_of(&world, "profiles", "0").query("latest", is_latest);
            world.expect(list.header("x-workspace-id", LAB), 200, answer);
        }
        if let Some(status) = status {
            let delete = Expect::delete(format!("{MGMT}/profile/{OLD}"));
            world.expect(delete.header("x-workspace-id", LAB), status, json!({}));
        }
        let words = "profiles prune till --force --workspace orchard";
        let run = run(&world, words, &[]);
        assert_eq!(run.code(), Some(1));
        let error = run.stderr_text();
        assert!(error.contains(&expected), "{error}");
        if status != Some(409) {
            assert!(
                error.contains("`revisions` in the same workspace"),
                "{error}"
            );
        }
        world.done();
    }
}

#[test]
fn an_import_that_changed_nothing_does_not_say_that_something_went_in() {
    for (known, status, result) in [
        (json!([]), Some(400), "failed"),
        (json!([topic()]), None, "unchanged"),
    ] {
        let world = world(1);
        looks_up(&world.fixture, &world.tenant, "orchard", &[orchard()]);
        let list = list_of(&world, "topics", "0").header("x-workspace-id", LAB);
        world.expect(list, 200, json!({"custom_topics": known}));
        if let Some(status) = status {
            let post = Expect::post(format!("{MGMT}/topic")).any_body();
            world.expect(post.header("x-workspace-id", LAB), status, json!({}));
        }
        let file = json!({
            "topic_name": "Grafting", "description": "Joining trees", "examples": ["Which knife?", "When?"],
        });
        fs::write(world.sandbox.home().join("topic.json"), file.to_string()).unwrap();
        let words = "topics import --file topic.json --workspace orchard --output json";
        let run = run(&world, words, &[]);
        assert_eq!(run.code(), Some(i32::from(status.is_some())));
        let report: Value = serde_json::from_str(&run.stdout_text()).unwrap();
        assert_eq!(report[0]["result"], result);
        let text = run.stderr_text();
        let place = format!("this import was for the workspace orchard (ID {LAB})");
        assert!(text.contains(&place), "{text}");
        assert!(!text.contains("went"), "{text}");
        world.done();
    }
}
