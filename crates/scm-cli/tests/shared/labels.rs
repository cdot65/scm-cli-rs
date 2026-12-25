//! `setup labels`: the smallest resource, whose items belong to the tenant and live in no container.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, page, sent, whole};

const PATH: &str = "/config/setup/v1/labels";

#[test]
fn both_domains_have_every_everyday_command_for_labels() {
    let there = json!({
        "id": id(1), "name": "branch", "description": "Branches", "not_known_to_scm": [1, {"deep": true}],
    });
    let one = || Expect::get(format!("{PATH}/{}", id(1)));
    let put = |body: Value| Expect::put(format!("{PATH}/{}", id(1))).json(body);
    let world = done(World::new(2 * 10));
    for domain in DOMAINS {
        let run = |words: &str, stdin: &str| {
            world.run_with(
                &format!("{domain} setup labels {words} --output json"),
                stdin,
            )
        };
        let all = || page(0, std::slice::from_ref(&there), 1);
        let find = || world.expect(whole(PATH, "200"), all());

        world.expect(whole(PATH, "100"), all());
        assert_eq!(data(&run("list", "")), json!([there]), "{domain}");

        find();
        world.expect(one(), there.clone());
        assert_eq!(data(&run("get branch", "")), there, "{domain}");

        let new = json!({"id": id(2), "name": "hub", "description": "Hubs"});
        world.expect(Expect::post(PATH).json(sent(&new)), new.clone());
        let created = run("create --name hub --description Hubs", "");
        assert_eq!(data(&created), new, "{domain}");

        let mut other = there.clone();
        other["description"] = "Offices".into();
        find();
        world.expect(one(), there.clone());
        world.expect(put(sent(&other)), other.clone());
        let updated = run("update branch --description Offices", "");
        assert_eq!(data(&updated), other, "{domain}");

        let bare = json!({"id": id(1), "name": "branch"});
        find();
        world.expect(one(), there.clone());
        world.expect(put(sent(&bare)), bare.clone());
        let replaced = run("replace branch --file -", "{name: branch}");
        assert_eq!(data(&replaced), bare, "{domain}");

        world.expect(whole(PATH, "200"), all());
        let file = data(&run("export", ""));
        assert_eq!(file[0]["name"], "branch", "{domain}");

        world.expect(whole(PATH, "200"), all());
        let same = run("import --file -", &file.to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged", "{domain}");

        world.expect(whole(PATH, "200"), all());
        world.expect(Expect::post(PATH).json(sent(&new)), new.clone());
        let imported = run("import --file -", "{name: hub, description: Hubs}");
        assert_eq!(data(&imported)[0]["result"], "created", "{domain}");

        find();
        world.expect_empty(Expect::delete(format!("{PATH}/{}", id(1))));
        let deleted = run("delete branch --force", "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());

        for run in [created, updated, replaced, imported, deleted] {
            let said = run.stderr_text();
            assert!(said.ends_with(NOT_LIVE), "{domain}: {said}");
        }
    }
    world.done();
}

/// Asked for a name, the service answers HTTP 200 with something that is no list, also if no label has the name. So
/// `scm` reads all labels and compares the names itself.
#[test]
fn a_label_is_found_in_the_whole_list() {
    let label = |number: usize, name: &str| json!({"id": id(number), "name": name});
    let first: Vec<_> = (1..=200)
        .map(|number| label(number, &format!("branch-{number}")))
        .collect();
    let world = done(World::new(4));
    let read_all = || {
        world.expect(whole(PATH, "200"), page(0, &first, 201));
        let second = Expect::get(PATH).query("limit", "200");
        world.expect(
            second.query("offset", "200"),
            page(200, &[label(201, "branch")], 201),
        );
    };

    read_all();
    world.expect(
        Expect::get(format!("{PATH}/{}", id(201))),
        label(201, "branch"),
    );
    let found = world.run("sase setup labels get branch --output json");
    assert_eq!(data(&found), label(201, "branch"));

    for name in ["branc", "Branch"] {
        read_all();
        let run = world.run(&format!("sase setup labels delete {name} --force"));
        let error = failure(&run, 1);
        assert!(
            error.contains("there is no label with that name or ID"),
            "{name}: {error}"
        );
    }

    world.expect(
        whole(PATH, "200"),
        page(0, &[label(1, "branch-1"), label(2, "branch")], 2),
    );
    let listed = world.run("sase setup labels list --name branch --output json");
    assert_eq!(data(&listed), json!([label(2, "branch")]));
    world.done();
}

#[test]
fn a_label_takes_no_container() {
    let world = done(World::new(0));
    for flag in ["--folder", "--snippet", "--device"] {
        let run = world.run(&format!("firewalls setup labels list {flag} Texas"));
        let error = failure(&run, 2);
        assert!(error.contains("unexpected argument"), "{flag}: {error}");
    }
    world.done();
}
