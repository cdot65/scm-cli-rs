//! `list` and `get` with `--published`: what is published in the place of the draft.

use super::*;

/// Each resource that lives in the draft: its command, the path of its list, that of one item, and the kind in its ID.
fn versioned() -> Vec<(String, String, String, &'static str)> {
    let mut all = Vec::new();
    for (command, path, kind) in [
        ("application-groups", "/application-groups", "AG"),
        ("application-tags", "/applications/tags", "TG"),
        ("applications", "/applications", "AP"),
        ("device-groups", "/device-groups", "DG"),
    ] {
        all.push((command.to_owned(), path.to_owned(), path.to_owned(), kind));
    }
    for plane in ["access-and-data", "customization", "security", "sign-in"] {
        let both = format!("/policy/{plane}");
        for (part, kind) in [("rules", "RL"), ("sections", "SC")] {
            let command = format!("policy {plane}-{part}");
            all.push((command, both.clone(), format!("{both}/{part}"), kind));
        }
    }
    all
}

fn active(request: Expect) -> Expect {
    request.query("configurationVersion", "active")
}

/// What the service says of the version of an answer.
fn of_version(mut answer: Value, status: &str) -> Value {
    answer["metadata"] = json!({"configurationVersion": {"status": status}});
    answer
}

fn item(kind: &str, name: &str) -> Value {
    let word = if kind == "SC" { "section" } else { "rule" };
    json!({"id": id(kind, 1), "name": name, "type": word, "mode": "active"})
}

fn published_list(items: &[Value]) -> Value {
    of_version(listed(items), "active")
}

const SHOWN: &str = "this is what is published, and not the draft";

#[test]
fn each_list_and_get_asks_for_what_is_published_and_says_so() {
    for (command, list, one_of, kind) in versioned() {
        let world = World::new(3);
        let entry = item(kind, "night watch");
        let answer = || published_list(std::slice::from_ref(&entry));
        let size = if command.starts_with("policy") {
            "1000"
        } else {
            "100"
        };
        world.expect(active(one(&list).query("limit", size)), 200, answer());
        let run = world.run(&format!("{command} list --published --output json"), &[]);
        assert_eq!(data(&run)[0]["name"], "night watch", "{command}");
        assert_eq!(data(&run)[0]["published"], true, "{command}");
        assert!(run.stderr_text().contains(SHOWN), "{}", run.stderr_text());

        let path = format!("{one_of}/{}", id(kind, 1));
        world.expect(active(one(&path)), 200, of_version(entry.clone(), "active"));
        let run = world.run(
            &format!("{command} get --published --output json"),
            &[&id(kind, 1)],
        );
        assert_eq!(data(&run)["name"], "night watch", "{command}");
        assert_eq!(data(&run)["published"], true, "{command}");
        assert_eq!(
            data(&run)["metadata"]["configurationVersion"]["status"],
            "active",
            "{command}"
        );
        assert!(run.stderr_text().contains(SHOWN), "{}", run.stderr_text());

        // The list that finds a name, and what `get` then reads, are of the same version.
        let by_name = whole_page(&list);
        let by_name = if command == "applications" {
            by_name.query("name", "night watch")
        } else {
            by_name
        };
        world.expect(active(by_name), 200, answer());
        world.expect(active(one(&path)), 200, entry.clone());
        let run = world.run(
            &format!("{command} get --published --output json"),
            &["night watch"],
        );
        assert_eq!(data(&run)["id"], id(kind, 1), "{command}");
        world.done();
    }
}

/// A saved answer has to say it too, also if no message was shown.
#[test]
fn only_json_of_what_is_published_says_so() {
    for (command, list, one_of, kind) in versioned() {
        let world = World::new(4);
        let entry = item(kind, "night watch");
        let path = format!("{one_of}/{}", id(kind, 1));
        world.expect(active(one(&path)), 200, entry.clone());
        let words = format!("{command} get --published --quiet --output json");
        let published = world.run(&words, &[&id(kind, 1)]);
        assert_eq!(data(&published)["published"], true, "{command}");
        assert_eq!(published.stderr_text(), "", "{command}");

        world.expect(one(&path), 200, entry.clone());
        let draft = world.run(&format!("{command} get --output json"), &[&id(kind, 1)]);
        assert_eq!(data(&draft).get("published"), None, "{command}");
        let size = if command.starts_with("policy") {
            "1000"
        } else {
            "100"
        };
        world.expect(
            one(&list).query("limit", size),
            200,
            listed(std::slice::from_ref(&entry)),
        );
        let draft = world.run(&format!("{command} list --output json"), &[]);
        assert_eq!(data(&draft)[0].get("published"), None, "{command}");

        world.expect(active(one(&path)), 200, entry.clone());
        let pretty = world.run(&format!("{command} get --published"), &[&id(kind, 1)]);
        assert_eq!(pretty.code(), Some(0), "{}", pretty.stderr_text());
        let shown = pretty.stdout_text().to_lowercase();
        assert!(!shown.contains("published"), "{command}: {shown}");
        world.done();
    }
}

#[test]
fn an_import_does_not_send_that_an_item_is_published() {
    let world = World::new(2);
    let group = |least: u32| {
        let attributes = json!({"osPassword": {"enabled": true, "minLength": least}});
        json!({"id": id("DG", 1), "name": "wharf", "platform": "Desktop Browser", "attributes": attributes})
    };
    let (published, draft) = (group(9), group(8));
    let listed_now = published_list(std::slice::from_ref(&published));
    world.expect(active(page("/device-groups")), 200, listed_now);
    let run = world.run("device-groups list --published --output json", &[]);
    assert_eq!(data(&run)[0]["published"], true);
    let file = world.sandbox.home().join("groups.json");
    assert!(fs::write(&file, run.stdout()).is_ok());

    let path = format!("/device-groups/{}", id("DG", 1));
    let list = listed(std::slice::from_ref(&draft));
    world.expect(whole_page("/device-groups"), 200, list);
    world.expect(one(&path), 200, draft);
    let body = json!({"attributes": published["attributes"]});
    let change = Expect::patch(format!("/seb-api/v1{path}")).json(body);
    world.expect(change, 200, json!({}));
    world.expect(one(&path), 200, published);
    let run = world.run(
        "device-groups import --output json --file",
        &[&file.display().to_string()],
    );
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

#[test]
fn the_filters_and_the_next_page_are_of_the_same_version() {
    let world = World::new(2);
    let mut first = published_list(&[item("AP", "manifest")]);
    first["pageInfo"] = json!({"hasNextPage": true, "cursor": "c1"});
    let request = active(
        one("/applications")
            .query("limit", "1")
            .query("type", "custom"),
    );
    world.expect(request, 200, first);
    let run = world.run("applications list --published --type custom --limit 1", &[]);
    let said = run.stderr_text();
    assert!(
        said.contains("`--cursor c1` with the same filters and `--published`"),
        "{said}"
    );
    let request = active(page("/applications/tags").query("cursor", "c1"));
    world.expect(request, 200, published_list(&[]));
    let run = world.run(
        "application-tags list --published --cursor c1 --output json",
        &[],
    );
    assert_eq!(data(&run), json!([]));
    assert!(run.stderr_text().contains(SHOWN), "{}", run.stderr_text());
    world.done();
}

/// What each application is called comes with the group, so no other request can show the name of the draft.
#[test]
fn names_come_from_the_same_answer() {
    let world = World::new(1);
    let mut group = item("AG", "loading");
    group["applications"] = json!([{"id": id("AP", 1), "name": "manifest"}]);
    let path = format!("/application-groups/{}", id("AG", 1));
    world.expect(active(one(&path)), 200, group);
    let run = world.run(
        "application-groups get --published --output json",
        &[&id("AG", 1)],
    );
    assert_eq!(data(&run)["names"], json!({id("AP", 1): "manifest"}));
    world.done();
}

const TAGS: &str = "/applications/tags";

fn tag_path() -> String {
    format!("{TAGS}/{}", id("TG", 1))
}

#[test]
fn an_item_that_is_only_in_the_draft_is_an_error_that_says_so() {
    let world = World::new(1);
    world.expect(active(one(&tag_path())), 404, json!({}));
    world.expect(active(whole_page(TAGS)), 200, published_list(&[]));
    world.expect(one(&tag_path()), 200, item("TG", "cargo"));
    let run = world.run("application-tags get --published", &[&id("TG", 1)]);
    let error = failure(&run, 1);
    assert!(error.contains("is only in the draft"), "{error}");
    assert!(!error.contains(SHOWN), "{error}");
    world.done();
}

/// It can have had another name when it was published.
#[test]
fn a_name_that_only_the_draft_has_may_be_a_new_one() {
    let world = World::new(1);
    world.expect(active(whole_page(TAGS)), 200, published_list(&[]));
    world.expect(whole_page(TAGS), 200, listed(&[item("TG", "cargo")]));
    let error = failure(
        &world.run("application-tags get --published", &["cargo"]),
        1,
    );
    assert!(error.contains("only the draft has"), "{error}");
    assert!(error.contains("another name"), "{error}");
    assert!(!error.contains("is only in the draft"), "{error}");
    world.done();
}

#[test]
fn nothing_is_said_of_the_draft_if_it_does_not_tell() {
    for (status, answer) in [(200, listed(&[])), (500, json!({}))] {
        let world = World::new(1);
        world.expect(active(whole_page(TAGS)), 200, published_list(&[]));
        world.expect(whole_page(TAGS), status, answer);
        let error = failure(
            &world.run("application-tags get --published", &["cargo"]),
            1,
        );
        assert!(
            error.contains("there is no application tag with that name or ID in what is published"),
            "{error}"
        );
        assert!(!error.contains("draft"), "{error}");
        world.done();
    }
}

/// HTTP 400 can mean that this `get` does not take the version, which nobody tried for each.
#[test]
fn a_refused_version_is_no_missing_item() {
    let world = World::new(1);
    let path = format!("/policy/security/rules/{}", id("RL", 1));
    world.expect(active(one(&path)), 400, json!({}));
    let run = world.run("policy security-rules get --published", &[&id("RL", 1)]);
    let error = failure(&run, 1);
    assert!(error.contains("400"), "{error}");
    assert!(!error.contains("there is no"), "{error}");
    world.done();
}

#[test]
fn an_answer_that_calls_itself_the_draft_is_not_shown() {
    let world = World::new(2);
    let entry = item("TG", "cargo");
    let answer = of_version(entry.clone(), "draft");
    world.expect(active(one(&tag_path())), 200, answer);
    let run = world.run("application-tags get --published", &[&id("TG", 1)]);
    let error = failure(&run, 1);
    assert!(error.contains("sent the draft"), "{error}");
    world.expect(active(page(TAGS)), 200, listed(&[entry]));
    let error = failure(&world.run("application-tags list --published", &[]), 1);
    assert!(error.contains("sent the draft"), "{error}");
    world.done();
}

/// The fixture fails on any request.
#[test]
fn nothing_but_list_and_get_of_the_draft_takes_it() {
    let world = World::new(0);
    for (command, _, _, kind) in versioned() {
        for verb in ["update", "delete"] {
            let words = format!("{command} {verb} --published");
            let error = failure(&world.run(&words, &[&id(kind, 1)]), 2);
            assert!(error.contains("unexpected argument"), "{words}: {error}");
        }
    }
    for words in [
        "application-tags export --published",
        "application-tags create --name cargo --published",
        "policy security-rules move --top --published",
        "users list --published",
        "user-groups list --published",
        "devices list --published",
        "application-plugins list --published",
        "pending-changes list --published",
    ] {
        let error = failure(&world.run(words, &[]), 2);
        assert!(error.contains("unexpected argument"), "{words}: {error}");
    }
    world.done();
}
