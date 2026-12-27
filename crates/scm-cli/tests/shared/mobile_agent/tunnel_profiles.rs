//! Tunnel profiles have no ID: `delete` names them, and a change has the name only in its body.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::{LAST, alone, list_of, path, users};
use crate::{World, data, done, failure};

const COMMAND: &str = "sase mobile-agent tunnel-profiles";

fn profile() -> Value {
    json!({
        "name": "staff", "folder": "Mobile Users", "os": ["Windows", "iOS"], "source_user": ["any"],
        "source_address": {"ip_address": ["192.0.2.0/24"], "region": ["US"]},
        "no_direct_access_to_local_network": true, "retrieve_framed_ip_address": false,
        "authentication_override": {"accept_cookie": {
            "cookie_encrypt_decrypt_cert": "cookies", "generate_cookie": true,
            "cookie_lifetime": {"lifetime_in_hours": 24},
        }},
        "split_tunneling": {
            "access_route": ["198.51.100.0/24"], "exclude_access_route": ["203.0.113.0/24"],
            "include_applications": ["one.exe"], "exclude_applications": ["two.exe"],
            "include_domains": {"list": [{"name": "*.example", "ports": [443]}]},
            "exclude_domains": {"list": [{"name": "lab.example"}]}, "not_known": 1,
        },
        "not_known_to_scm": {"deep": [1]},
    })
}

/// The service takes the folder beside the body.
fn body(profile: &Value) -> Value {
    let mut body = profile.clone();
    body.as_object_mut().map(|fields| fields.remove("folder"));
    body
}

fn run(world: &World, words: &str, stdin: &str) -> scm_cli_test_harness::Run {
    world.run_with(&format!("{COMMAND} {words} --output json"), stdin)
}

/// Expects `scm` to look for one. No call reads one by itself, so `scm` reads all.
fn find(world: &World, there: &Value) {
    let path = path("tunnel-profiles");
    world.expect(users(&path, "200"), list_of(there));
}

fn put(body: Value) -> Expect {
    Expect::put(path("tunnel-profiles"))
        .query("folder", "Mobile Users")
        .json(body)
}

#[test]
fn a_profile_has_every_everyday_command() {
    let world = done(World::new(10));
    let there = profile();
    let all = path("tunnel-profiles");

    world.expect(users(&all, "100"), list_of(&there));
    assert_eq!(data(&run(&world, "list", "")), json!([there]));
    find(&world, &there);
    assert_eq!(data(&run(&world, "get staff", "")), there);

    let new = json!({
        "name": "guests", "os": ["Mac"], "source_user": ["guest"], "no_direct_access_to_local_network": false,
        "retrieve_framed_ip_address": true, "source_address": {"ip_address": ["192.0.2.1"], "region": ["DE"]},
        "split_tunneling": {
            "access_route": ["198.51.100.0/24"], "exclude_access_route": ["203.0.113.0/24"],
            "include_applications": ["one.exe"], "exclude_applications": ["two.exe"],
        },
    });
    let post = Expect::post(&all).query("folder", "Mobile Users");
    world.expect(post.json(new.clone()), alone(&new));
    let created = run(
        &world,
        "create --name guests --os Mac --source-user guest --no-direct-access-to-local-network false \
         --retrieve-framed-ip-address true --source-ip 192.0.2.1 --source-region DE --access-route 198.51.100.0/24 \
         --exclude-access-route 203.0.113.0/24 --include-application one.exe --exclude-application two.exe",
        "",
    );
    assert_eq!(data(&created), new);

    let mut other = there.clone();
    other["split_tunneling"]["access_route"] = json!(["198.51.100.0/25", "192.0.2.0/24"]);
    find(&world, &there);
    world.expect(put(body(&other)), alone(&other));
    let updated = run(
        &world,
        "update staff --access-route 198.51.100.0/25 --access-route 192.0.2.0/24",
        "",
    );
    assert_eq!(data(&updated), other);

    let bare = json!({"name": "staff", "os": ["Linux"]});
    find(&world, &there);
    world.expect(put(bare.clone()), alone(&bare));
    let replaced = run(&world, "replace staff --file -", "os: [Linux]");
    assert_eq!(data(&replaced), bare);

    world.expect(users(&all, "200"), list_of(&there));
    let file = data(&run(&world, "export", ""));
    world.expect(users(&all, "200"), list_of(&there));
    let same = run(&world, "import --file -", &file.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");

    find(&world, &there);
    world.expect_empty(
        Expect::delete(&all)
            .query("name", "staff")
            .query("folder", "Mobile Users"),
    );
    let deleted = run(&world, "delete staff --force", "");
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    for run in [created, updated, replaced, deleted] {
        let said = run.stderr_text();
        assert!(said.ends_with(LAST), "{said}");
    }

    find(&world, &there);
    let error = failure(&run(&world, "get nowhere", ""), 1);
    assert!(error.contains("there is no tunnel profile"), "{error}");
    world.done();
}

/// The service answers with a list of one. The vendor's document has the profile alone, which stays good, as the other
/// tests here show.
#[test]
fn an_answer_without_exactly_one_profile_says_that_the_service_may_have_acted() {
    let bare = json!({"name": "staff", "os": ["Linux"]});
    for answer in [json!([]), json!([bare, bare]), json!({}), json!(["staff"])] {
        let world = done(World::new(2));
        let post = Expect::post(path("tunnel-profiles")).query("folder", "Mobile Users");
        world.expect(post.json(bare.clone()), answer.clone());
        let created = run(&world, "create --name staff --os Linux", "");
        find(&world, &profile());
        world.expect(put(bare.clone()), answer.clone());
        let replaced = run(&world, "replace staff --file -", "os: [Linux]");
        for run in [created, replaced] {
            let error = failure(&run, 1);
            assert!(
                error.contains("exactly one tunnel profile")
                    && error.contains("may already have acted"),
                "{answer}: {error}"
            );
        }
        world.done();
    }
}

/// What the service says of a refusal still comes out, and nothing claims that it may have acted.
#[test]
fn a_refused_profile_says_why() {
    let world = done(World::new(1));
    let post = Expect::post(path("tunnel-profiles")).query("folder", "Mobile Users");
    let refusal = json!({"_errors": [{
        "code": "E005", "message": "Name Not Unique", "details": {"errorType": "Name Not Unique"},
    }]});
    world.expect_status(post.json(json!({"name": "staff"})), 409, refusal);
    let error = failure(&run(&world, "create --name staff", ""), 1);
    assert!(error.contains("HTTP 409"), "{error}");
    assert!(!error.contains("may already have acted"), "{error}");
    world.done();
}

#[test]
fn a_deletion_asks_and_a_name_stays() {
    let world = done(World::new(2));
    find(&world, &profile());
    let dry = run(&world, "delete staff --dry-run", "");
    let said = dry.stderr_text().into_owned();
    assert!(
        said.contains("after which its users may get no tunnel"),
        "{said}"
    );
    find(&world, &profile());
    let error = failure(&run(&world, "delete staff", ""), 1);
    assert!(error.contains("--force"), "{error}");
    let error = failure(&run(&world, "update staff --name other", ""), 2);
    assert!(error.contains("unexpected argument"), "{error}");
    world.done();
}

/// The vendor's own could come from there. A change would make one of the same name for the mobile users.
#[test]
fn a_profile_from_another_folder_is_only_shown() {
    let world = done(World::new(1));
    let mut there = profile();
    there["folder"] = "All".into();
    find(&world, &there);
    let error = failure(&run(&world, "update staff --os Mac", ""), 1);
    assert!(
        error.contains("outside the folder `Mobile Users`"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_cookie_has_one_lifetime() {
    let world = done(World::new(2));
    let there = profile();
    let days = json!({"name": "staff", "authentication_override": {"accept_cookie": {
        "cookie_lifetime": {"lifetime_in_days": 2},
    }}});
    let mut changed = there.clone();
    changed["authentication_override"]["accept_cookie"]["cookie_lifetime"] =
        json!({"lifetime_in_days": 2});
    world.expect(users(&path("tunnel-profiles"), "200"), list_of(&there));
    world.expect(put(body(&changed)), changed);
    let import = run(&world, "import --file -", &days.to_string());
    assert_eq!(data(&import)[0]["result"], "updated");

    let mut both = days;
    both["authentication_override"]["accept_cookie"]["cookie_lifetime"]["lifetime_in_hours"] =
        3.into();
    let error = failure(
        &run(&world, "create --dry-run --file -", &both.to_string()),
        1,
    );
    assert!(
        error.contains("cookie_lifetime.lifetime_in_days"),
        "{error}"
    );

    // A dry run finds what the SDK would refuse.
    find(&world, &there);
    let error = failure(
        &run(
            &world,
            "replace staff --dry-run --file -",
            "source_address: 7",
        ),
        1,
    );
    assert!(error.contains("does not have the fields"), "{error}");
    world.done();
}

/// The vendor has a closed list, and the SDK would send anything.
#[test]
fn a_system_that_the_vendor_does_not_name_is_refused_unless_the_profile_has_it() {
    let world = done(World::new(2));
    for (words, file) in [
        ("create --name staff --os windows --dry-run", ""),
        (
            "create --dry-run --file -",
            "{name: staff, os: [Mac, windows]}",
        ),
    ] {
        let error = failure(&run(&world, words, file), 1);
        assert!(
            error.contains("each `os` must be one of Android, Chrome,"),
            "{error}"
        );
        assert!(!error.contains("windows"), "{error}");
    }

    let mut there = profile();
    there["os"] = json!(["Windows", "New"]);
    let mut other = there.clone();
    other["os"] = json!(["New", "Mac"]);
    find(&world, &there);
    world.expect(put(body(&other)), other.clone());
    let updated = run(&world, "update staff --os New --os Mac", "");
    assert_eq!(data(&updated), other);
    find(&world, &there);
    let error = failure(&run(&world, "update staff --os New --os Newer", ""), 1);
    assert!(error.contains("each `os` must be one of"), "{error}");
    world.done();
}

/// prisma-airs-cli divided there.
#[test]
fn a_comma_in_a_repeated_flag_is_refused() {
    let world = done(World::new(0));
    for flag in [
        "os",
        "source-user",
        "source-ip",
        "source-region",
        "access-route",
        "exclude-access-route",
        "include-application",
        "exclude-application",
    ] {
        let error = failure(&run(&world, &format!("update staff --{flag} a,b"), ""), 2);
        assert!(error.contains("a comma"), "{flag}: {error}");
    }
    world.done();
}
