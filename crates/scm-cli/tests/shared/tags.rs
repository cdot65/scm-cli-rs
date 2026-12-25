//! `objects tags`, the first resource of shared configuration. It also tests how `shared/calls.rs` reads a list.

use scm_cli_test_harness::{Expect, Runner};
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, SCM, World, data, done, failure, id, named, page, texas};

const PATH: &str = "/config/objects/v1/tags";

fn tag(number: usize, name: &str) -> Value {
    json!({"id": id(number), "name": name, "folder": "Texas", "color": "Red"})
}

fn one() -> Expect {
    Expect::get(format!("{PATH}/{}", id(1)))
}

#[test]
fn both_domains_give_the_same_answers() {
    let world = done(World::new(4));
    let items: Vec<Value> = (0..201).map(|n| tag(n, &format!("tag-{n}"))).collect();
    for domain in DOMAINS {
        world.expect(texas(PATH, "200", "0"), page(0, &items[..200], 201));
        world.expect(texas(PATH, "200", "200"), page(200, &items[200..], 201));
        let list = format!("{domain} objects tags list --folder Texas --all --output json");
        assert_eq!(data(&world.run(&list)), json!(items), "{domain}");

        world.expect(named(PATH, "tag-7"), page(0, &items[7..8], 1));
        world.expect(Expect::get(format!("{PATH}/{}", id(7))), items[7].clone());
        let get = format!("{domain} objects tags get tag-7 --folder Texas --output json");
        assert_eq!(data(&world.run(&get)), items[7], "{domain}");
    }
    world.done();
}

#[test]
fn the_short_names_and_the_other_containers_work() {
    let world = done(World::new(3));
    for (flag, field) in [("--snippet", "snippet"), ("--device", "device")] {
        let mut item = tag(1, "web");
        item["folder"].take();
        item[field] = "Shared".into();
        let request = Expect::get(PATH)
            .query(field, "Shared")
            .query("limit", "100")
            .query("offset", "0");
        world.expect(request, page(0, &[item], 1));
        let run = world.run(&format!("ngfw obj tags ls {flag} Shared --output json"));
        assert_eq!(data(&run)[0][field], "Shared");
    }
    // An ID is enough by itself.
    world.expect(Expect::get(format!("{PATH}/{}", id(1))), tag(1, "web"));
    let run = world.run(&format!(
        "firewalls objects tags get {} --output json",
        id(1)
    ));
    assert_eq!(data(&run)["name"], "web");
    world.done();
}

#[test]
fn a_container_is_never_assumed() {
    let world = done(World::new(0));
    for words in ["list", "get web"] {
        let error = failure(&world.run(&format!("firewalls objects tags {words}")), 2);
        for part in ["--folder", "--snippet", "--device", "is required"] {
            assert!(error.contains(part), "{words}: {error}");
        }
    }
    world.done();
}

/// Such as from a script whose variable is not set.
#[test]
fn a_blank_container_is_a_usage_error_that_names_the_flag() {
    let world = done(World::new(0));
    for flag in ["--folder", "--snippet", "--device"] {
        for blank in ["", "  "] {
            let runner = Runner::new(&world.sandbox, SCM);
            let words = ["firewalls", "objects", "tags", "list", flag, blank];
            let error = failure(&done(runner.args(words).run()), 2);
            let expected = format!("invalid or missing value for `{flag} <");
            assert!(error.contains(&expected), "{flag} {blank:?}: {error}");
        }
    }
    world.done();
}

/// An answer without `data` looks like an empty list in the SDK.
#[test]
fn a_list_that_does_not_say_how_many_items_it_has_is_an_error() {
    let answers = [
        json!({}),
        json!({"data": []}),
        json!({"data": [tag(1, "web")], "offset": 0, "limit": 200}),
        json!({"data": [tag(1, "web")], "total": null}),
    ];
    let world = done(World::new(2 * answers.len()));
    for answer in answers {
        world.expect(texas(PATH, "100", "0"), answer.clone());
        world.expect(named(PATH, "web"), answer.clone());
        for words in ["list", "get web"] {
            let words = format!("firewalls objects tags {words} --folder Texas");
            let error = failure(&world.run(&words), 1);
            assert!(
                error.contains("did not say how many items the list has"),
                "{answer}: {error}"
            );
        }
    }
    world.done();
}

#[test]
fn a_list_that_is_cut_off_is_an_error() {
    let two = [tag(1, "web"), tag(2, "db")];
    let world = done(World::new(3));
    world.expect(texas(PATH, "200", "0"), page(0, &two, 5));
    world.expect(texas(PATH, "200", "2"), page(2, &[], 5));
    let list = "firewalls objects tags list --folder Texas --all --output json";
    let error = failure(&world.run(list), 1);
    assert!(error.contains("(2 of 5)"), "{error}");

    // The items are missing altogether.
    world.expect(texas(PATH, "200", "0"), json!({"total": 5}));
    let error = failure(&world.run(list), 1);
    assert!(error.contains("(0 of 5)"), "{error}");

    // The total of a later page is missing.
    world.expect(texas(PATH, "200", "0"), page(0, &two, 3));
    world.expect(texas(PATH, "200", "2"), json!({"data": [tag(3, "app")]}));
    let error = failure(&world.run(list), 1);
    assert!(
        error.contains("did not say how many items the list has"),
        "{error}"
    );
    world.done();
}

/// Otherwise the items after the first page would be missing without a word, and `get` would not find them.
#[test]
fn a_total_lower_than_what_came_is_an_error() {
    let world = done(World::new(5));
    let two = [tag(1, "web"), tag(2, "web")];
    let list = "firewalls objects tags list --folder Texas --output json";
    let all = format!("{list} --all");
    let get = "firewalls objects tags get web --folder Texas";
    for (words, request) in [
        (list, texas(PATH, "100", "0")),
        (&all, texas(PATH, "200", "0")),
        (get, named(PATH, "web")),
    ] {
        world.expect(request, page(0, &two, 1));
        let error = failure(&world.run(words), 1);
        assert!(
            error.contains("more items than it announced"),
            "{words}: {error}"
        );
    }

    // Only the second page shows it.
    world.expect(texas(PATH, "200", "0"), page(0, &two, 3));
    world.expect(
        texas(PATH, "200", "2"),
        page(2, &[tag(3, "db"), tag(4, "app")], 3),
    );
    let error = failure(&world.run(&all), 1);
    assert!(error.contains("more items than it announced"), "{error}");

    // An offset past the end is no such case.
    world.expect(texas(PATH, "100", "50"), page(50, &[], 2));
    assert_eq!(data(&world.run(&format!("{list} --offset 50"))), json!([]));
    world.done();
}

#[test]
fn a_list_that_the_limit_ended_says_so() {
    let world = done(World::new(1));
    world.expect(texas(PATH, "1", "0"), page(0, &[tag(1, "web")], 2));
    let run = world.run("firewalls objects tags list --folder Texas --limit 1 --output json");
    assert_eq!(data(&run), json!([tag(1, "web")]));
    assert!(run.stderr_text().contains("--all"), "{}", run.stderr_text());
    world.done();
}

/// The SDK takes the length of a bare list for its total, so `scm` cannot notice one, or that a part of it is
/// missing. If this test fails, the SDK tells them apart: refuse such a list then, and correct DESIGN.
#[test]
fn a_bare_list_cannot_be_told_from_a_whole_one() {
    let world = done(World::new(1));
    world.expect(texas(PATH, "100", "0"), json!([tag(1, "web")]));
    let run = world.run("firewalls objects tags list --folder Texas --output json");
    assert_eq!(data(&run), json!([tag(1, "web")]));
    world.done();
}

#[test]
fn a_name_that_lives_in_another_folder_is_not_found_but_listed() {
    let world = done(World::new(2));
    let mut above = tag(1, "web");
    above["folder"] = "All".into();
    world.expect(named(PATH, "web"), page(0, std::slice::from_ref(&above), 1));
    let error = failure(
        &world.run("firewalls objects tags get web --folder Texas"),
        1,
    );
    assert!(error.contains("there is one in the folder All"), "{error}");

    world.expect(
        texas(PATH, "100", "0"),
        page(0, std::slice::from_ref(&above), 1),
    );
    let run = world.run("firewalls objects tags list --folder Texas --output table");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stdout_text().contains("All"), "{}", run.stdout_text());
    world.done();
}

#[test]
fn a_name_that_two_tags_have_is_an_error_with_both() {
    let world = done(World::new(1));
    world.expect(
        named(PATH, "web"),
        page(0, &[tag(1, "web"), tag(2, "web")], 2),
    );
    let error = failure(
        &world.run("firewalls objects tags get web --folder Texas"),
        1,
    );
    assert!(error.contains("2 items match"), "{error}");
    assert!(error.contains(&id(1)) && error.contains(&id(2)), "{error}");
    world.done();
}

#[test]
fn what_scm_does_not_know_is_shown_as_it_is() {
    let world = done(World::new(2));
    let odd = json!({
        "id": id(1), "name": "web", "folder": "Texas", "snippet": "default", "color": "Ultraviolet",
        "comments": {"text": "Web servers"}, "new_field": [1, {"deep": true}],
    });
    // The SDK allows a tag without an ID and without a container.
    let bare = json!({"name": "made-by-the-service"});
    world.expect(
        texas(PATH, "100", "0").times(2),
        page(0, &[odd.clone(), bare.clone()], 2),
    );
    let list = "firewalls objects tags list --folder Texas";
    let run = world.run(&format!("{list} --output json"));
    assert_eq!(data(&run), json!([odd, bare]));
    let run = world.run(&format!("{list} --output table"));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    for text in ["Ultraviolet", "made-by-the-service"] {
        assert!(run.stdout_text().contains(text), "{}", run.stdout_text());
    }
    world.done();
}

/// As the vendor's own items come. `get` cannot read it by its ID, so it shows what the list has.
#[test]
fn a_tag_without_an_id_is_shown_and_not_changed() {
    let world = done(World::new(2));
    let own = json!({"name": "web", "folder": "All", "snippet": "predefined-snippet"});
    let request = Expect::get(PATH)
        .query("snippet", "predefined-snippet")
        .query("limit", "200")
        .query("offset", "0")
        .query("name", "web");
    world.expect(request.times(2), own.clone());
    let words = "web --snippet predefined-snippet";
    let get = format!("firewalls objects tags get {words} --output json");
    assert_eq!(data(&world.run(&get)), own);
    let delete = format!("firewalls objects tags delete {words} --force");
    let error = failure(&world.run(&delete), 1);
    assert!(error.contains("has no ID"), "{error}");
    world.done();
}

/// A list has it with the folder that the snippet is attached to.
#[test]
fn a_change_of_a_tag_of_a_snippet_does_not_send_the_folder() {
    let world = done(World::new(1));
    let mut there = tag(1, "web");
    there["snippet"] = "default".into();
    world.expect(one(), there.clone());
    let sent = json!({"name": "web", "snippet": "default", "color": "Blue"});
    let put = Expect::put(format!("{PATH}/{}", id(1)));
    world.expect(put.json(sent), there);
    let words = format!("firewalls objects tags update {} --color Blue", id(1));
    let run = world.run(&words);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let said = run.stderr_text();
    assert!(said.contains(") in the snippet default\n"), "{said}");
    world.done();
}

#[test]
fn a_tag_is_created_changed_and_deleted() {
    let world = done(World::new(5));
    let tags = "firewalls objects tags";
    let there = json!({
        "id": id(1), "name": "web", "folder": "Texas", "color": "Ultraviolet",
        "comments": "Web servers", "new_field": [1, {"deep": true}],
    });
    let new = json!({"name": "web", "folder": "Texas", "color": "Red", "comments": "Web"});
    world.expect(Expect::post(PATH).json(new), there.clone());
    let words = "create --name web --color Red --comments Web --folder Texas --output json";
    let created = world.run(&format!("{tags} {words}"));
    assert_eq!(data(&created), there);

    // A colour that is not in the vendor's list stays, and so does what scm does not know.
    let sent = json!({
        "name": "web", "folder": "Texas", "color": "Ultraviolet", "comments": "Other",
        "new_field": [1, {"deep": true}],
    });
    world.expect(one(), there.clone());
    let put = || Expect::put(format!("{PATH}/{}", id(1)));
    world.expect(put().json(sent), there.clone());
    let updated = world.run(&format!("{tags} update {} --comments Other", id(1)));

    // A file can also have such a colour.
    world.expect(one(), there.clone());
    world.expect(
        put().json(json!({"name": "web", "folder": "Texas", "color": "Infrared"})),
        there.clone(),
    );
    let replace = format!("{tags} replace {} --file -", id(1));
    let replaced = world.run_with(&replace, "{name: web, color: Infrared}");

    world.expect(one(), there);
    world.expect_empty(Expect::delete(format!("{PATH}/{}", id(1))));
    let deleted = world.run(&format!("{tags} delete {} --force", id(1)));
    for run in [created, updated, replaced, deleted] {
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let said = run.stderr_text();
        assert!(said.ends_with(NOT_LIVE), "{said}");
    }
    world.done();
}

#[test]
fn the_flag_for_the_colour_takes_the_names_of_the_vendor() {
    let world = done(World::new(0));
    let help = world.run("firewalls objects tags create --help");
    for colour in ["Red", "Light Green", "Yellow-Orange", "Chestnut"] {
        assert!(
            help.stdout_text().contains(colour),
            "{}",
            help.stdout_text()
        );
    }
    let words = "firewalls objects tags create --name web --folder Texas --color red";
    let error = failure(&world.run(words), 2);
    assert!(
        error.contains("`--color") && error.contains("Red"),
        "{error}"
    );
    world.done();
}

/// The SDK says that `comments` can be an object in an answer, and a change takes only text.
#[test]
fn comments_that_are_no_text_are_never_sent_back() {
    let world = done(World::new(4));
    let mut odd = tag(1, "web");
    odd["comments"] = json!({"text": "Web servers"});
    let update = format!("firewalls objects tags update {}", id(1));
    world.expect(one().times(2), odd.clone());
    for dry_run in ["", " --dry-run"] {
        let run = world.run(&format!("{update} --color Blue{dry_run}"));
        let error = failure(&run, 1);
        for part in ["`comments`", "--comments"] {
            assert!(error.contains(part), "{error}");
        }
    }

    // What the user puts in their place is sent.
    let changed = json!({"name": "web", "folder": "Texas", "color": "Blue", "comments": "Web"});
    let put = Expect::put(format!("{PATH}/{}", id(1)));
    world.expect(one(), odd.clone());
    world.expect(put.json(changed.clone()), changed);
    let run = world.run(&format!("{update} --color Blue --comments Web"));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

    // And a file cannot have them either.
    let replace = format!("firewalls objects tags replace {} --file -", id(1));
    let error = failure(&world.run_with(&replace, &odd.to_string()), 1);
    assert!(error.contains("`comments` must be text"), "{error}");

    // The question of a deletion does not depend on them.
    world.expect(one(), odd);
    let run = world.run(&format!(
        "firewalls objects tags delete {} --dry-run",
        id(1)
    ));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// What is still to come in an area that works in part is not in the tree (DESIGN section 2).
#[test]
fn only_what_works_is_there() {
    let world = done(World::new(0));
    for domain in DOMAINS {
        for words in [
            "security profile-groups list",
            "objects auto-tag-actions list",
            "objects tags move",
        ] {
            let error = failure(&world.run(&format!("{domain} {words}")), 2);
            assert!(
                error.contains("unknown command"),
                "{domain} {words}: {error}"
            );
        }
        let help = world.run(&format!("{domain} --help"));
        assert!(
            !help.stdout_text().contains("not available yet"),
            "{domain}"
        );
    }
    world.done();
}
