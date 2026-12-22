//! `scm airs runtime profiles revisions`: every revision that has the name of one profile.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::super::{World, data, done, failure};

/// Only `apps`: a request to the endpoint `sase` would leave this machine.
pub(super) fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

/// Runs `scm airs runtime profiles <words>`.
#[track_caller]
pub(super) fn run(world: &World, words: &[&str]) -> Run {
    let args = [&["airs", "runtime", "profiles"], words].concat();
    done(world.runner(&args).run())
}

pub(super) fn id(number: u32) -> String {
    format!("c4000000-0000-4000-8000-{number:012}")
}

/// A revision with the ID of that number.
pub(super) fn revision(number: u32, name: &str, revision: impl Into<Value>) -> Value {
    json!({
        "profile_id": id(number), "profile_name": name, "revision": revision.into(), "active": true,
        "updated_by": "lin", "last_modified_ts": "2026-11-05T08:30:00Z",
    })
}

/// The request for a page of the profiles, of the latest revisions only or of all.
pub(super) fn page(world: &World, latest: bool, offset: u32) -> Expect {
    let tenant = &world.tenant.tsg_id;
    Expect::get(format!("/aisec/v1/mgmt/profiles/tsg/{tenant}"))
        .header("x-workspace-id", "workspace_default")
        .query("offset", offset.to_string())
        .query("limit", "100")
        .query("latest", latest.to_string())
}

pub(super) fn listed(world: &World, latest: bool, items: &[Value]) {
    world.expect(page(world, latest, 0), 200, json!({"ai_profiles": items}));
}

#[test]
fn every_revision_is_listed_with_the_latest_first() {
    let world = world(2);
    let mut hidden = revision(2, "kiosk", 2);
    hidden["callback_token"] = "made-up-token-41".into();
    let (first, latest) = (revision(1, "kiosk", 1), revision(3, "kiosk", 10));
    let other = revision(4, "intranet", 5);
    for _ in 0..2 {
        listed(&world, true, &[other.clone(), latest.clone()]);
        world.expect(
            page(&world, false, 0),
            200,
            json!({"ai_profiles": [hidden, latest, other], "next_offset": 100}),
        );
        // One moved to the next page while the list was read.
        world.expect(
            page(&world, false, 100),
            200,
            json!({"ai_profiles": [latest, first], "next_offset": 0}),
        );
    }
    let shown = data(&run(&world, &["revisions", "kiosk", "--output", "json"]));
    hidden["callback_token"] = "[redacted]".into();
    assert_eq!(shown, json!([latest, hidden, first]));
    let table = run(&world, &["revisions", &id(3), "--output", "table"]);
    let table = table.stdout_text();
    assert_eq!(table.lines().count(), 4, "{table}");
    for text in ["Revision", "Last modified", "Updated by", &id(1), "lin"] {
        assert!(table.contains(text), "{table}");
    }
    world.done();
}

/// Whoever has to find out why `prune` refuses a profile looks here.
#[test]
fn revisions_that_prune_would_refuse_are_shown() {
    let world = world(1);
    let latest = [revision(1, "kiosk", 3), revision(2, "kiosk", 3)];
    let mut unnumbered = revision(3, "kiosk", 0);
    unnumbered.as_object_mut().unwrap().remove("revision");
    listed(&world, true, &latest);
    listed(
        &world,
        false,
        &[unnumbered.clone(), latest[0].clone(), latest[1].clone()],
    );
    let shown = data(&run(&world, &["revisions", &id(2), "--output", "json"]));
    assert_eq!(shown, json!([latest[0], latest[1], unnumbered]));
    world.done();
}

#[test]
fn a_part_of_the_revisions_is_never_shown_as_all() {
    let one = revision(1, "kiosk", 2);
    for pages in [
        // Without the revision that the service has just called the latest.
        vec![json!({"ai_profiles": [revision(2, "kiosk", 1)]})],
        vec![json!({"next_offset": 0})],
        vec![
            json!({"ai_profiles": [one], "next_offset": 100}),
            json!({"ai_profiles": [], "next_offset": 100}),
        ],
        // The same page twice.
        vec![
            json!({"ai_profiles": [one], "next_offset": 100}),
            json!({"ai_profiles": [one]}),
        ],
    ] {
        let world = world(1);
        listed(&world, true, std::slice::from_ref(&one));
        for (offset, answer) in [0, 100].into_iter().zip(pages) {
            world.expect(page(&world, false, offset), 200, answer);
        }
        failure(&run(&world, &["revisions", "kiosk"]), 1);
        world.done();
    }
}

#[test]
fn a_list_that_never_ends_is_given_up() {
    let world = world(1);
    let one = revision(1, "kiosk", 2);
    listed(&world, true, std::slice::from_ref(&one));
    let mut answer = json!({"ai_profiles": [one], "next_offset": 1});
    for offset in 0..=101 {
        world.expect(page(&world, false, offset), 200, answer);
        answer = json!({"ai_profiles": [], "next_offset": offset + 2});
    }
    failure(&run(&world, &["revisions", "kiosk"]), 1);
    world.done();
}

#[test]
fn help_says_what_belongs_together() {
    let world = world(0);
    let help = run(&world, &["revisions", "--help"]);
    let help = help.stdout_text();
    assert!(help.contains("name"), "{help}");
    for flag in ["--limit", "--all", "--offset", "--workspace"] {
        assert!(!help.contains(flag), "{help}");
    }
    world.done();
}
