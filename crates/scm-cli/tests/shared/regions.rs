//! `objects regions`: addresses and a place on the map.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, page, sent, texas};

const PATH: &str = "/config/objects/v1/regions";
const REGIONS: &str = "firewalls objects regions";

/// The vendor's specification has no `description` and no `tag`, and the SDK has both.
fn region() -> Value {
    json!({
        "id": id(1), "name": "dallas", "folder": "Texas", "address": ["192.0.2.0/24", "198.51.100.7"],
        "geo_location": {"latitude": 32.78, "longitude": -96.8}, "description": "HQ", "tag": ["a"],
    })
}

/// Whatever is wanted of the list, one request asks for all of it.
fn whole_list() -> Expect {
    texas(PATH, "1000", "0")
}

fn numbered(number: usize) -> Value {
    json!({"id": id(number), "name": format!("region-{number}"), "folder": "Texas", "address": ["192.0.2.0/24"]})
}

/// The answer of a real tenant in small: the service counts exact repeats, which are not next to each other.
fn with_repeats() -> (Vec<Value>, Vec<Value>) {
    let mut different: Vec<Value> = (1..=250).map(numbered).collect();
    // The vendor's own has no ID.
    different.push(json!({"name": "theirs", "folder": "All", "snippet": "predefined-snippet"}));
    let mut sent = different.clone();
    sent.extend_from_slice(&different[50..]);
    (sent, different)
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
        world.expect(whole_list(), all());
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
        world.expect(whole_list().query("name", "dallas"), all());
        world.expect(one(), there.clone());
        world.expect(put(&moved), moved.clone());
        let updated = run("update dallas --latitude 33.0 --folder Texas", "");
        assert_eq!(data(&updated), moved, "{domain}");

        world.expect(one(), there.clone());
        world.expect(put(&new), new.clone());
        let replaced = run(&format!("replace {} --file -", id(1)), &new.to_string());
        assert_eq!(data(&replaced), new, "{domain}");

        world.expect(whole_list(), all());
        let file = data(&run("export --folder Texas", ""));
        assert_eq!(file[0]["tag"], json!(["a"]), "{domain}");
        world.expect(whole_list(), all());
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

#[test]
fn a_region_that_the_service_repeats_is_listed_once() {
    let (all, different) = with_repeats();
    let world = done(World::new(8));
    for domain in DOMAINS {
        for (flags, expected) in [
            ("--all", &different[..]),
            ("--limit 210", &different[..210]),
            ("--offset 240 --all", &different[240..]),
            ("--offset 300", &[]),
        ] {
            world.expect(whole_list(), page(0, &all, all.len()));
            let list =
                format!("{domain} objects regions list --folder Texas {flags} --output json");
            assert_eq!(data(&world.run(&list)), json!(expected), "{flags}");
        }
    }
    world.done();
}

#[test]
fn a_command_finds_a_region_by_its_name_among_repeats() {
    let world = done(World::new(4));
    let twice = || page(0, &[region(), region()], 2);
    let find = || world.expect(whole_list().query("name", "dallas"), twice());
    find();
    world.expect(one(), region());
    let get = world.run(&format!(
        "{REGIONS} get dallas --folder Texas --output json"
    ));
    assert_eq!(data(&get), region());

    let mut moved = region();
    moved["address"] = json!(["192.0.2.1"]);
    find();
    world.expect(one(), region());
    world.expect(put(&moved), moved.clone());
    let update = "update dallas --address 192.0.2.1 --folder Texas --output json";
    assert_eq!(data(&world.run(&format!("{REGIONS} {update}"))), moved);

    find();
    let deleted = world.run(&format!("{REGIONS} delete dallas --folder Texas --dry-run"));
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());

    world.expect_status(
        whole_list().query("name", "austin"),
        404,
        json!({"_errors": []}),
    );
    let get = world.run(&format!("{REGIONS} get austin --folder Texas"));
    assert!(failure(&get, 1).contains("there is no region"));
    world.done();
}

/// Repeats must not hide that one is missing.
#[test]
fn a_list_of_regions_that_is_not_proven_whole_is_an_error() {
    let mut other = numbered(1);
    other["address"] = json!(["198.51.100.7"]);
    let cases = [
        // More than fit in one answer, whatever part is wanted.
        (vec![numbered(1), numbered(2)], 3, "2 of 3"),
        (vec![numbered(1), numbered(1)], 3, "2 of 3"),
        (vec![], 3, "0 of 3"),
        (
            vec![numbered(1), numbered(2)],
            1,
            "more items than it announced",
        ),
        // The same ID, and not the same region.
        (vec![numbered(1), other], 2, "fewer different items"),
    ];
    let world = done(World::new(3 * cases.len()));
    for (items, total, why) in cases {
        for words in [
            "list --folder Texas --all",
            "list --folder Texas --limit 5",
            "export --folder Texas",
        ] {
            world.expect(whole_list(), page(0, &items, total));
            let error = failure(&world.run(&format!("{REGIONS} {words}")), 1);
            assert!(error.contains(why), "{words}: {error}");
        }
    }
    world.done();
}

/// A real tenant dropped the description without an error, and refused `tag` with HTTP 400 (issue 350).
#[test]
fn a_description_and_a_tag_are_refused_unless_the_service_has_the_same() {
    let there = region();
    let mut bare = there.clone();
    for field in ["description", "tag"] {
        bare.as_object_mut().map(|fields| fields.remove(field));
    }
    let new = |field: &str, value: Value| {
        let mut file = bare.clone();
        file[field] = value;
        file
    };
    let import = format!("{REGIONS} import --file - --output json");
    let replace = format!("{REGIONS} replace {} --file -", id(1));
    for (file, says) in [
        (
            new("description", "Other".into()),
            "`description` cannot be set: the service drops it",
        ),
        (
            new("tag", json!(["b"])),
            "`tag` cannot be set: the service refuses it",
        ),
    ] {
        for before in [&bare, &there] {
            let world = done(World::new(2));
            let create = format!("{REGIONS} create --file - --dry-run");
            let error = failure(&world.run_with(&create, &file.to_string()), 1);
            assert!(error.contains(says), "{error}");
            world.expect(one(), before.clone());
            let error = failure(&world.run_with(&replace, &file.to_string()), 1);
            assert!(error.contains(says), "{error}");
            world.expect(whole_list(), page(0, std::slice::from_ref(before), 1));
            let run = world.run_with(&import, &file.to_string());
            assert_eq!(run.code(), Some(1), "{}", run.stdout_text());
            assert!(run.stdout_text().contains(says), "{}", run.stdout_text());
            world.done();
        }
    }

    // What the service has is no change.
    let world = done(World::new(1));
    let mut moved = there.clone();
    moved["address"] = json!(["203.0.113.0/24"]);
    world.expect(one(), there);
    world.expect(put(&moved), moved.clone());
    let replaced = world.run_with(&replace, &moved.to_string());
    assert_eq!(replaced.code(), Some(0), "{}", replaced.stderr_text());
    world.done();
}

/// Whoever writes the file reads it before the error.
#[test]
fn the_help_of_each_command_with_a_file_says_what_is_not_kept() {
    for words in ["create", "update", "replace", "import"] {
        for (resource, says) in [
            ("regions", "keeps no `description` and takes no `tag`"),
            ("http-profiles", "keeps no `description`"),
        ] {
            let world = done(World::new(0));
            let help = world.run(&format!("sase objects {resource} {words} --help"));
            let help = help.stdout_text();
            let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(help.contains(says), "{resource} {words}: {help}");
        }
    }
}

/// Null asks for nothing, and the service could refuse it as it refuses a `tag`.
#[test]
fn null_for_a_description_or_a_tag_is_not_sent() {
    let mut bare = region();
    for field in ["description", "tag"] {
        bare.as_object_mut().map(|fields| fields.remove(field));
    }
    let mut file = bare.clone();
    file["description"] = Value::Null;
    file["tag"] = Value::Null;
    let world = done(World::new(4));
    world.expect(Expect::post(PATH).json(sent(&bare)), bare.clone());
    let created = world.run_with(
        &format!("{REGIONS} create --file - --output json"),
        &file.to_string(),
    );
    assert_eq!(data(&created), bare);

    let import = format!("{REGIONS} import --file - --output json");
    world.expect(whole_list(), page(0, std::slice::from_ref(&bare), 1));
    let same = world.run_with(&import, &file.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");

    // Also where there is something to take out.
    let replace = format!("{REGIONS} replace {} --file - --output json", id(1));
    let mut moved = bare.clone();
    moved["address"] = json!(["203.0.113.0/24"]);
    file["address"] = moved["address"].clone();
    for there in [&bare, &region()] {
        world.expect(one(), there.clone());
        world.expect(put(&moved), moved.clone());
        let replaced = world.run_with(&replace, &file.to_string());
        assert_eq!(data(&replaced), moved);
    }
    world.done();
}
