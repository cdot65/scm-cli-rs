//! `objects regions`: addresses and a place on the map.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const PATH: &str = "/config/objects/v1/regions";
const REGIONS: &str = "firewalls objects regions";

/// The vendor's specification has no `description` and no `tag`, and the SDK has both.
fn region() -> Value {
    json!({
        "id": id(1), "name": "dallas", "folder": "Texas", "address": ["192.0.2.0/24", "198.51.100.7"],
        "geo_location": {"latitude": 32.78, "longitude": -96.8}, "description": "HQ", "tag": ["a"],
    })
}

fn one() -> Expect {
    Expect::get(format!("{PATH}/{}", id(1)))
}

fn put(item: &Value) -> Expect {
    Expect::put(format!("{PATH}/{}", id(1))).json(sent(item))
}

#[test]
fn both_domains_have_every_everyday_command_for_regions() {
    let world = done(World::new(2 * 8));
    for domain in DOMAINS {
        let run = |words: &str, stdin: &str| {
            let words = format!("{domain} objects regions {words} --output json");
            world.run_with(&words, stdin)
        };
        let there = region();
        let all = || page(0, std::slice::from_ref(&there), 1);
        world.expect(texas(PATH, "100", "0"), all());
        assert_eq!(
            data(&run("list --folder Texas", "")),
            json!([there]),
            "{domain}"
        );

        let mut new = there.clone();
        for field in ["description", "tag"] {
            new.as_object_mut().map(|fields| fields.remove(field));
        }
        world.expect(Expect::post(PATH).json(sent(&new)), new.clone());
        let created = run(
            "create --name dallas --address 192.0.2.0/24 --address 198.51.100.7 --latitude 32.78 \
             --longitude -96.8 --folder Texas",
            "",
        );
        assert_eq!(data(&created), new, "{domain}");
        assert!(created.stderr_text().ends_with(NOT_LIVE), "{domain}");

        // Everything else is sent back, also what only the SDK knows.
        let mut moved = there.clone();
        moved["geo_location"]["latitude"] = 33.into();
        world.expect(named(PATH, "dallas"), all());
        world.expect(one(), there.clone());
        world.expect(put(&moved), moved.clone());
        let updated = run("update dallas --latitude 33.0 --folder Texas", "");
        assert_eq!(data(&updated), moved, "{domain}");

        world.expect(one(), there.clone());
        world.expect(put(&new), new.clone());
        let replaced = run(&format!("replace {} --file -", id(1)), &new.to_string());
        assert_eq!(data(&replaced), new, "{domain}");

        world.expect(texas(PATH, "200", "0"), all());
        let file = data(&run("export --folder Texas", ""));
        assert_eq!(file[0]["tag"], json!(["a"]), "{domain}");
        world.expect(texas(PATH, "200", "0"), all());
        let same = run("import --file -", &file.to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged", "{domain}");

        world.expect(one(), there.clone());
        world.expect_empty(Expect::delete(format!("{PATH}/{}", id(1))));
        let deleted = run(&format!("delete {} --force", id(1)), "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    }
    world.done();
}

#[test]
fn get_shows_what_only_the_sdk_knows_if_it_is_there() {
    let mut without = region();
    for field in ["description", "tag"] {
        without.as_object_mut().map(|fields| fields.remove(field));
    }
    let world = done(World::new(2));
    for (there, is_shown) in [(region(), true), (without, false)] {
        world.expect(one(), there);
        let run = world.run(&format!("{REGIONS} get {} --output pretty", id(1)));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let shown = run.stdout_text();
        for part in ["Description", "HQ", "Tag"] {
            assert_eq!(shown.contains(part), is_shown, "{part}: {shown}");
        }
    }
    world.done();
}

#[test]
fn a_location_has_both_numbers() {
    let world = done(World::new(1));
    let create = format!("{REGIONS} create --name dallas --folder Texas");
    for flag in ["--latitude", "--longitude"] {
        let error = failure(&world.run(&format!("{create} {flag} -9.5")), 1);
        assert!(
            error.contains("needs both `--latitude` and `--longitude`"),
            "{error}"
        );
    }
    let mut there = region();
    there
        .as_object_mut()
        .map(|fields| fields.remove("geo_location"));
    world.expect(one(), there);
    let run = world.run(&format!("{REGIONS} update {} --latitude 1", id(1)));
    let error = failure(&run, 1);
    assert!(
        error.contains("needs both `--latitude` and `--longitude`"),
        "{error}"
    );
    world.done();
}

/// Only a file can have them, because nobody knows whether the service takes them.
#[test]
fn what_only_the_sdk_knows_has_no_flag() {
    let world = done(World::new(0));
    for flag in ["--description", "--tag"] {
        let run = world.run(&format!("{REGIONS} update {} {flag} a", id(1)));
        let error = failure(&run, 2);
        assert!(error.contains("unexpected argument"), "{error}");
    }
    let error = failure(
        &world.run(&format!("{REGIONS} update {} --address a,b", id(1))),
        2,
    );
    assert!(error.contains("`--address` takes one"), "{error}");
    world.done();
}
