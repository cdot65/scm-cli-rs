use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{ACTIVE, API, LAST, TOKEN, asks, in_region, page};
use crate::{World, data, failure};

const CONNECTORS: &str = "connectors";

/// A connector as `get` has it.
fn connector(id: &str, name: &str) -> Value {
    json!({"oid": id, "name": name, "description": "The east pier", "group": "g1"})
}

/// The same as a list has it, with its status.
fn listed(id: &str, name: &str) -> Value {
    let mut connector = connector(id, name);
    let status = json!({
        "token_active": ACTIVE, "token_secret": TOKEN, "cgnx_sw_version": "6.1.0", "state_bits": 7,
        "flags": {"tunnel_up": true, "control_plane_up": false, "token_state": "fresh"},
        "created_time": "2026-03-01T00:00:00Z", "updated_time": "2026-03-01T00:00:00Z",
    });
    for (name, value) in status.as_object().into_iter().flatten() {
        connector[name] = value.clone();
    }
    connector
}

fn one(method: fn(String) -> Expect, path: &str) -> Expect {
    in_region(method(format!("{API}/{CONNECTORS}/{path}")))
}

fn posts() -> Expect {
    let body = json!({"name": "pier", "description": "The east pier", "group": "g1"});
    in_region(Expect::post(format!("{API}/{CONNECTORS}"))).json(body)
}

impl World {
    /// Expects a request for the whole list, as for finding a connector.
    pub(super) fn lists_connectors(&self, connectors: &[Value]) {
        let page = page(connectors, connectors.len());
        self.expect(asks(CONNECTORS, "100", "0"), page);
    }

    fn lists_group(&self) {
        let groups = [json!({"oid": "g1", "name": "Harbour"})];
        self.expect(asks("connector-groups", "100", "0"), page(&groups, 1));
    }

    #[track_caller]
    fn connectors(&self, words: &str, stdin: &str) -> Run {
        let run = self.run_with(&format!("sase ztna {CONNECTORS} {words}"), stdin);
        for text in [run.stdout_text(), run.stderr_text()] {
            assert!(!text.contains(TOKEN) && !text.contains(ACTIVE), "{text}");
        }
        run
    }
}

#[test]
fn list_and_get_hide_the_tokens() {
    let world = World::ztna(4);
    world.lists_connectors(&[listed("c1", "pier")]);
    let list = data(&world.connectors("list --output json --debug", ""));
    assert_eq!(list[0]["token_secret"], "[redacted]");
    assert_eq!(list[0]["token_active"], "[redacted]");
    assert_eq!(list[0]["flags"]["token_state"], "fresh");

    let filter = r#"{"field":"group","filter":"g1"}"#;
    world.expect(
        asks(CONNECTORS, "100", "0").query("filters", filter),
        page(&[listed("c1", "pier")], 1),
    );
    let table = world.connectors("list --filter group=g1 --output table", "");
    for text in ["pier", "The east pier", "g1", "Tunnel up", "6.1.0", "c1"] {
        assert!(table.stdout_text().contains(text), "{text}: {table:?}");
    }

    world.lists_connectors(&[listed("c1", "pier")]);
    world.expect(one(Expect::get, "c1"), listed("c1", "pier"));
    let get = data(&world.connectors("get pier --output json", ""));
    assert_eq!(get["token_active"], "[redacted]");

    let values = in_region(Expect::get(format!("{API}/{CONNECTORS}/filters")));
    world.expect(values.query("field", "name"), json!(["pier"]));
    let values = world.connectors("filter-values --field name --output json", "");
    assert_eq!(data(&values), json!([{"value": "pier"}]));
    world.done();

    let world = World::ztna(0);
    for words in [
        "list --filter token_active=a",
        "filter-values --field tokenSecret",
    ] {
        failure(&world.connectors(words, ""), 2);
    }
    world.done();
}

/// The vendor's document has them only at the top, but describes neither the flags nor the error.
#[test]
fn a_token_inside_another_field_is_hidden_too() {
    let mut odd = connector("c1", "pier");
    // A text of the user is no token, whatever is in it.
    odd["description"] = json!("**** east ****");
    odd["flags"] = json!({"token_active": ACTIVE, "tunnel_up": true, "token_state": "fresh"});
    odd["error"] =
        json!([{"more": {"tokenActive": [ACTIVE], "token_secret": TOKEN}, "text": "no route"}]);
    let mut hidden = odd.clone();
    hidden["flags"]["token_active"] = json!("[redacted]");
    hidden["error"][0]["more"] =
        json!({"tokenActive": ["[redacted]"], "token_secret": "[redacted]"});

    for kind in [CONNECTORS, "connector-groups"] {
        let world = World::ztna(2);
        let list = || world.expect(asks(kind, "100", "0"), page(std::slice::from_ref(&odd), 1));
        list();
        let run = world.run(&format!("sase ztna {kind} list --output json"));
        assert_eq!(data(&run), json!([hidden]), "{kind}");
        list();
        let get = in_region(Expect::get(format!("{API}/{kind}/c1")));
        world.expect(get, odd.clone());
        let run = world.run(&format!("sase ztna {kind} get pier --output json"));
        assert_eq!(data(&run), hidden, "{kind}");
        world.done();
    }
}

/// The answer has nothing, not even an ID, and another connector can have the same name.
#[test]
fn create_takes_the_name_of_the_group_and_finds_the_new_connector() {
    let words = ["sase", "ztna", CONNECTORS, "create", "--name", "pier"];
    let words = words.into_iter().chain([
        "--description",
        "The east pier",
        "--connector-group",
        "Harbour",
    ]);
    let words: Vec<&str> = words.chain(["--output", "json"]).collect();
    let world = World::ztna(1);
    world.lists_group();
    world.lists_connectors(&[listed("c1", "pier")]);
    world.expect_nothing(posts(), 201);
    world.lists_connectors(&[listed("c1", "pier"), listed("c2", "pier")]);
    world.expect(one(Expect::get, "c2"), connector("c2", "pier"));
    let run = world.run_words(&words);
    assert_eq!(data(&run), connector("c2", "pier"));
    assert_eq!(
        run.stderr_text(),
        format!("created the connector pier\n{LAST}")
    );
    world.done();

    // Null is what leaves a field out.
    let world = World::ztna(1);
    world.lists_group();
    let file = r#"{"name": "pier", "description": null, "group": "g1"}"#;
    let dry = world.connectors("create --dry-run --output json --file -", file);
    assert_eq!(data(&dry), json!({"name": "pier", "group": "g1"}));
    world.done();

    // Nobody knows whether this one was made.
    let world = World::ztna(1);
    world.lists_group();
    world.lists_connectors(&[]);
    world.expect_status(posts(), 503, json!({}));
    let error = failure(&world.run_words(&words), 1);
    assert!(
        error
            .contains("may already have acted on it; look with `list --name` before you try again"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_change_sends_only_the_description() {
    let world = World::ztna(4);
    let mut before = listed("c1", "pier");
    before["made_up"] = json!("later");
    let mut after = before.clone();
    after["description"] = json!("Quay");
    world.lists_connectors(std::slice::from_ref(&before));
    world.expect(one(Expect::get, "c1"), before.clone());
    world.expect_nothing(
        one(Expect::put, "c1").json(json!({"description": "Quay"})),
        200,
    );
    world.expect(one(Expect::get, "c1"), after);
    let run = world.connectors("update pier --description Quay --output json", "");
    assert_eq!(data(&run)["description"], "Quay");

    for (file, says) in [
        (
            json!({"name": "pier", "group": "g2"}),
            "`group` is not what the item has, and only `create` can set it",
        ),
        (
            json!({"name": "pier", "descripton": "x"}),
            "it has a field that scm does not know; it takes `name`, `description`, `group`",
        ),
        (
            json!({"name": "pier", "description": "a".repeat(65)}),
            "`description` has more than 64 characters",
        ),
    ] {
        world.lists_connectors(std::slice::from_ref(&before));
        world.expect(one(Expect::get, "c1"), before.clone());
        let error = failure(
            &world.connectors("replace pier --file -", &file.to_string()),
            1,
        );
        assert!(error.contains(says), "{error}");
    }
    world.done();
}

#[test]
fn an_unchanged_export_is_imported_as_unchanged() {
    let world = World::ztna(2);
    world.lists_connectors(&[listed("c1", "pier")]);
    let export = world.connectors("export", "");
    let file = export.stdout_text().into_owned();
    for gone in ["token", "redacted", "flags", "cgnx"] {
        assert!(!file.contains(gone), "{file}");
    }
    world.lists_connectors(&[listed("c1", "pier")]);
    let import = world.connectors("import --output json --file -", &file);
    assert_eq!(
        data(&import),
        json!([{"item": "pier", "result": "unchanged", "detail": null}])
    );
    world.done();
}

#[test]
fn a_deletion_is_only_requested() {
    let world = World::ztna(2);
    world.lists_connectors(&[listed("c1", "pier")]);
    world.expect_nothing(one(Expect::delete, "c1"), 202);
    let run = world.connectors("delete pier --force", "");
    assert_eq!(
        run.stderr_text(),
        format!(
            "requested the deletion of the connector pier (ID c1); `connectors list` shows whether it is still \
             there\n{LAST}"
        )
    );
    world.done();
}

#[test]
fn a_name_that_two_connectors_have_is_never_touched() {
    let words = [
        "update pier --description x",
        "delete pier --force",
        "quiesce pier --force",
        "activate pier",
        "schedule-upgrade pier --image 6.2.0 --force",
        "cancel-upgrade pier --force",
    ];
    let world = World::ztna(words.len());
    for words in words {
        world.lists_connectors(&[listed("c1", "pier"), listed("c2", "pier")]);
        let error = failure(&world.connectors(words, ""), 1);
        assert!(error.contains("2 items match"), "{words}: {error}");
        assert!(error.contains("(ID c2)"), "{words}: {error}");
    }
    world.done();
}

#[test]
fn quiesce_asks_and_both_say_only_that_it_was_requested() {
    let world = World::ztna(5);
    let what = "the connector pier (ID c1), which takes traffic away from it; nobody has tried what \
                happens to its open sessions";
    world.lists_connectors(&[listed("c1", "pier")]);
    let dry = world.connectors("quiesce pier --dry-run", "");
    assert_eq!(
        dry.stderr_text(),
        format!("dry run: would quiesce {what}; nothing changed\n{LAST}")
    );
    // There is no terminal.
    world.lists_connectors(&[listed("c1", "pier")]);
    let error = failure(&world.connectors("quiesce pier", ""), 1);
    assert!(error.contains("use `--force`"), "{error}");

    for (words, mode) in [
        ("quiesce pier --force", "QUIESCE"),
        ("activate pier", "ACTIVE"),
    ] {
        world.lists_connectors(&[listed("c1", "pier")]);
        let put = one(Expect::put, "c1/quiesce").json(json!({"mode": mode}));
        world.expect_nothing(put, 204);
        let run = world.connectors(words, "");
        let verb = words.split(' ').next().unwrap_or_default();
        assert_eq!(
            run.stderr_text(),
            format!(
                "asked the service to {verb} the connector pier (ID c1); `connectors show-state` shows its mode\n{LAST}"
            )
        );
    }
    world.done();
}

#[test]
fn a_lost_answer_to_quiesce_says_how_to_look_and_is_not_repeated() {
    let world = World::ztna(3);
    for words in ["quiesce pier --force", "activate pier"] {
        world.lists_connectors(&[listed("c1", "pier")]);
        let mode = if words.starts_with('q') {
            "QUIESCE"
        } else {
            "ACTIVE"
        };
        let put = one(Expect::put, "c1/quiesce").json(json!({"mode": mode}));
        world.expect_status(put, 503, json!({}));
        let error = failure(&world.connectors(words, ""), 1);
        assert!(
            error.contains(
                "may already have acted on it; look with `connectors show-state` before you try again"
            ),
            "{error}"
        );
    }
    world.done();
}

#[test]
fn show_state_shows_the_mode_and_only_reads() {
    let world = World::ztna(2);
    let get = || one(Expect::get, "c1/quiesce");
    world.lists_connectors(&[listed("c1", "pier")]);
    world.expect(
        get(),
        json!({"mode": "QUIESCE", "more": {"token_active": ACTIVE}}),
    );
    let run = world.connectors("show-state pier --output json", "");
    assert_eq!(
        data(&run),
        json!({"mode": "QUIESCE", "more": {"token_active": "[redacted]"}})
    );
    // It changes nothing, so there is nothing to push.
    assert!(!run.stderr_text().contains("push"), "{run:?}");

    world.lists_connectors(&[listed("c1", "pier")]);
    world.expect_status(get(), 424, json!({}));
    let error = failure(&world.connectors("show-state c1", ""), 1);
    assert!(!error.contains("may already have acted"), "{error}");
    world.done();
}

/// The vendor documents plain texts. No request for them has a region.
#[test]
fn connector_images_are_texts_and_need_no_region() {
    let world = World::ztna(3);
    world.write_ztna("");
    let get = || Expect::get(format!("{API}/connector-images"));
    world.expect(get(), json!(["6.1.0", "6.2.0"]));
    let run = world.run("sase ztna connector-images list --output json");
    assert_eq!(
        data(&run),
        json!([{"image_id": "6.1.0"}, {"image_id": "6.2.0"}])
    );
    // Nobody says what else could be in it, so nothing of it is shown.
    for answer in [json!([{"id": "6.1.0", "key": TOKEN}]), json!({"data": []})] {
        world.expect(get(), answer);
        let error = failure(&world.run("sase ztna connector-images list"), 1);
        assert!(error.contains("not a list of texts"), "{error}");
        assert!(!error.contains(TOKEN), "{error}");
    }
    world.done();
}
