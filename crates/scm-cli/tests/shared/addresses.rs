//! `objects addresses`: an address is of exactly one of four kinds.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const PATH: &str = "/config/objects/v1/addresses";
const KINDS: [(&str, &str, &str); 4] = [
    ("--ip-netmask", "ip_netmask", "192.0.2.0/24"),
    ("--ip-range", "ip_range", "192.0.2.1-192.0.2.9"),
    ("--ip-wildcard", "ip_wildcard", "192.0.2.0/0.0.0.248"),
    ("--fqdn", "fqdn", "web.example"),
];

fn one() -> Expect {
    Expect::get(format!("{PATH}/{}", id(1)))
}

fn put(body: Value) -> Expect {
    Expect::put(format!("{PATH}/{}", id(1))).json(body)
}

#[test]
fn both_domains_list_create_change_and_delete_an_address() {
    let web = json!({
        "id": id(1), "name": "web", "folder": "Texas", "ip_netmask": "192.0.2.1",
        "description": "Web server", "tag": ["prod", "web"],
    });
    // One for each command, and one more after the place for the question of `delete`.
    let world = done(World::new(2 * 6));
    for domain in DOMAINS {
        let run = |words: &str, stdin: &str| {
            let words = format!("{domain} objects addresses {words} --folder Texas --output json");
            world.run_with(&words, stdin)
        };
        let find = || world.expect(named(PATH, "web"), page(0, std::slice::from_ref(&web), 1));

        find();
        world.expect(one(), web.clone());
        assert_eq!(data(&run("get web", "")), web, "{domain}");

        world.expect(Expect::post(PATH).json(sent(&web)), web.clone());
        let create = "create --name web --ip-netmask 192.0.2.1 --tag prod --tag web --description";
        let created = world.run_words(
            &[
                &[domain, "objects", "addresses"][..],
                &create.split(' ').collect::<Vec<_>>(),
                &["Web server", "--folder", "Texas", "--output", "json"],
            ]
            .concat(),
        );
        assert_eq!(data(&created), web, "{domain}");

        let mut other = web.clone();
        other["description"] = "None".into();
        find();
        world.expect(one(), web.clone());
        world.expect(put(sent(&other)), other.clone());
        let updated = run("update web --description None", "");
        assert_eq!(data(&updated), other, "{domain}");

        // The file does not have the tags, so they are not sent.
        let new = json!({
            "id": id(1), "name": "web", "folder": "Texas", "ip_netmask": "192.0.2.2",
        });
        find();
        world.expect(one(), web.clone());
        world.expect(put(sent(&new)), new.clone());
        let replaced = run("replace web --file -", "{name: web, ip_netmask: 192.0.2.2}");
        assert_eq!(data(&replaced), new, "{domain}");

        find();
        world.expect_empty(Expect::delete(format!("{PATH}/{}", id(1))));
        let deleted = run("delete web --force", "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());

        for run in [created, updated, replaced, deleted] {
            let said = run.stderr_text();
            assert!(said.ends_with(NOT_LIVE), "{domain}: {said}");
        }
    }
    world.done();
}

#[test]
fn a_change_of_the_kind_leaves_nothing_of_the_old_one() {
    let changes = KINDS.len() * (KINDS.len() - 1);
    let world = done(World::new(2 * changes));
    for (_, old, old_value) in KINDS {
        for (flag, new, new_value) in KINDS.into_iter().filter(|kind| kind.1 != old) {
            let mut there = json!({
                "id": id(1), "name": "web", "folder": "Texas", "description": "Web server",
                "not_known_to_scm": [1, {"deep": true}],
            });
            let mut changed = there.clone();
            there[old] = old_value.into();
            changed[new] = new_value.into();
            world.expect(one().times(2), there);
            world.expect(put(sent(&changed)), changed.clone());
            let words = format!(
                "firewalls objects addresses update {} {flag} {new_value} --output json",
                id(1)
            );
            let planned = world.run(&format!("{words} --dry-run"));
            assert_eq!(data(&planned), changed, "{old} to {new}");
            assert_eq!(data(&world.run(&words)), changed, "{old} to {new}");
            assert!(planned.stderr_text().ends_with(NOT_LIVE));
        }
    }
    world.done();
}

#[test]
fn an_address_has_exactly_one_kind() {
    let world = done(World::new(0));
    let create = "firewalls objects addresses create --folder Texas";
    let error = failure(&world.run(&format!("{create} --name web")), 2);
    for (flag, _, _) in KINDS {
        assert!(error.contains(flag), "{error}");
    }
    let two = "--name web --fqdn a.example --ip-netmask 192.0.2.1";
    failure(&world.run(&format!("{create} {two}")), 2);
    for file in [
        "{name: web}",
        "{name: web, fqdn: a.example, ip_range: 192.0.2.1-192.0.2.9}",
    ] {
        let error = failure(&world.run_with(&format!("{create} --file -"), file), 1);
        assert!(error.contains("exactly one of"), "{error}");
    }
    world.done();
}

#[test]
fn an_import_cannot_take_the_only_kind_out() {
    let there = json!({"id": id(1), "name": "web", "folder": "Texas", "fqdn": "web.example"});
    let world = done(World::new(1));
    world.expect(texas(PATH, "200", "0"), page(0, &[there], 1));
    let run = world.run_with(
        "firewalls objects addresses import --file - --output json",
        "{name: web, folder: Texas, fqdn: null}",
    );
    assert_eq!(run.code(), Some(1));
    let report = run.stdout_text();
    assert!(report.contains("exactly one of `ip_netmask`"), "{report}");
    world.done();
}

/// prisma-airs-cli split there, so `prod,web` would become one tag that nobody meant.
#[test]
fn a_comma_in_a_tag_is_refused_for_the_flag_only() {
    let world = done(World::new(1));
    let words = "firewalls objects addresses";
    for command in [
        "create --name web --fqdn a.example --folder Texas".to_owned(),
        format!("update {}", id(1)),
    ] {
        let error = failure(&world.run(&format!("{words} {command} --tag prod,web")), 2);
        assert!(error.contains("`--tag` takes one"), "{error}");
        assert!(!error.contains("prod"), "{error}");
    }
    let odd = json!({
        "id": id(1), "name": "web", "fqdn": "a.example", "folder": "Texas", "tag": ["a,b"],
    });
    world.expect(Expect::post(PATH).json(sent(&odd)), odd.clone());
    let create = format!("{words} create --output json --file -");
    assert_eq!(data(&world.run_with(&create, &odd.to_string())), odd);
    world.done();
}

/// Such as `--tag "$TAG"` in a script that did not set it: the change would replace every tag.
#[test]
fn a_blank_tag_is_refused() {
    let world = done(World::new(0));
    let id = id(1);
    for command in [
        &[
            "create",
            "--name",
            "web",
            "--fqdn",
            "a.example",
            "--folder",
            "Texas",
        ][..],
        &["update", &id],
    ] {
        for tag in ["", " ", " prod", "prod ", "a\nb"] {
            let words = [
                &["firewalls", "objects", "addresses"],
                command,
                &["--tag", "web", "--tag", tag],
            ];
            let error = failure(&world.run_words(&words.concat()), 2);
            assert!(
                error.contains("`--tag` must not be empty"),
                "{tag:?}: {error}"
            );
        }
    }
    world.done();
}
