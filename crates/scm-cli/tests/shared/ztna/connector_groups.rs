use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{ACTIVE, API, LAST, TOKEN, asks, in_region, page};
use crate::{World, data, failure};

const GROUPS: &str = "connector-groups";

/// A group as `get` has it.
fn group(id: &str, name: &str) -> Value {
    json!({
        "oid": id, "name": name, "description": "The harbour", "is_autoscale": true, "preserve_user_id": false,
        "is_ngfw": false, "created_time": "2026-03-01T00:00:00Z", "updated_time": "2026-03-01T00:00:00Z",
    })
}

/// The same as a list has it, with its status.
fn listed(id: &str, name: &str) -> Value {
    let mut group = group(id, name);
    let status = json!({
        "token_active": ACTIVE, "token_secret": TOKEN,
        "counts": {"applications": 3, "connectors": 2, "wildcards": 0, "ipsubnets": 1},
        "pa_region": "us-east-1", "sw_version": "6.1.0",
    });
    for (name, value) in status.as_object().into_iter().flatten() {
        group[name] = value.clone();
    }
    group
}

fn one(method: fn(String) -> Expect, id: &str) -> Expect {
    in_region(method(format!("{API}/{GROUPS}/{id}")))
}

fn read(id: &str) -> Expect {
    one(Expect::get, id)
}

impl World {
    /// Expects a request for the whole list, as for finding a group.
    fn lists(&self, groups: &[Value]) {
        self.expect(asks(GROUPS, "100", "0"), page(groups, groups.len()));
    }

    #[track_caller]
    fn groups(&self, words: &str, stdin: &str) -> Run {
        let run = self.run_with(&format!("sase ztna {GROUPS} {words}"), stdin);
        for text in [run.stdout_text(), run.stderr_text()] {
            assert!(!text.contains(TOKEN) && !text.contains(ACTIVE), "{text}");
        }
        run
    }
}

fn posts(body: Value) -> Expect {
    in_region(Expect::post(format!("{API}/{GROUPS}"))).json(body)
}

#[test]
fn list_reads_every_page_and_hides_the_tokens() {
    let world = World::ztna(3);
    let groups: Vec<Value> = (0..101)
        .map(|n| listed(&format!("g{n}"), &format!("n{n}")))
        .collect();
    for _ in 0..2 {
        world.expect(asks(GROUPS, "100", "0"), page(&groups[..100], 101));
        world.expect(asks(GROUPS, "100", "100"), page(&groups[100..], 101));
    }
    let list = data(&world.groups("list --all --output json", ""));
    assert_eq!(list.as_array().map(Vec::len), Some(101));
    assert_eq!(list[100]["token_secret"], "[redacted]");
    assert_eq!(list[100]["token_active"], "[redacted]");
    assert_eq!(list[100]["counts"]["connectors"], 2);
    // Nobody can find a secret by guessing at it.
    let none = world.groups(&format!("list --all --search {TOKEN} --output json"), "");
    assert_eq!(data(&none), json!([]));

    let filter = r#"{"field":"pa_region","filter":"us=east"}"#;
    world.expect(
        asks(GROUPS, "2", "0").query("filters", filter),
        page(&groups[..2], 9),
    );
    let table = world.groups(
        "list --filter pa_region=us=east --limit 2 --output table --debug",
        "",
    );
    for text in ["n0", "The harbour", "g1", "us-east-1", "Region"] {
        assert!(table.stdout_text().contains(text), "{text}: {table:?}");
    }
    assert!(table.stderr_text().contains("there may be more"));
    world.done();
}

/// The SDK takes an answer without `data` for an empty list.
#[test]
fn an_empty_list_names_the_region_and_one_without_a_total_is_an_error() {
    let world = World::ztna(4);
    world.lists(&[]);
    let list = world.groups("list --output json", "");
    assert_eq!(data(&list), json!([]));
    assert_eq!(
        list.stderr_text(),
        "the service sent no connector groups for the region americas; a wrong region can look like this\n"
    );
    // The region has groups, but none so far down.
    world.expect(asks(GROUPS, "20", "500"), page(&[], 5));
    let list = world.groups("list --limit 20 --offset 500 --output json", "");
    assert_eq!(data(&list), json!([]));
    assert_eq!(list.stderr_text(), "");
    world.expect(asks(GROUPS, "100", "0"), json!({}));
    let error = failure(&world.groups("list", ""), 1);
    assert!(
        error.contains("did not say how many items the list has"),
        "{error}"
    );
    world.expect(
        Expect::get(format!("{API}/{GROUPS}"))
            .query("limit", "100")
            .query("offset", "0")
            .header("x-panw-region", "europe"),
        page(&[], 0),
    );
    let error = failure(&world.groups("get lab --region europe", ""), 1);
    assert!(
        error.contains("there is no connector group with that name or ID in the region europe"),
        "{error}"
    );
    world.done();
}

/// The answer to `create` has nothing, not even an ID. Another group can have the same name.
#[test]
fn create_finds_the_new_group_by_its_name() {
    let world = World::ztna(1);
    let old = listed("g1", "lab");
    world.lists(std::slice::from_ref(&old));
    let sent = json!({
        "name": "lab", "description": "The harbour", "is_autoscale": true, "preserve_user_id": false, "is_ngfw": false,
    });
    world.expect_nothing(posts(sent), 201);
    world.lists(&[old, listed("g2", "lab"), listed("g3", "other")]);
    world.expect(read("g2"), group("g2", "lab"));
    let words =
        "create --name lab --autoscale true --preserve-user-id false --ngfw false --output json";
    let run = world.run_words(
        &["sase", "ztna", GROUPS]
            .into_iter()
            .chain(words.split(' '))
            .chain(["--description", "The harbour"])
            .collect::<Vec<_>>(),
    );
    assert_eq!(data(&run), group("g2", "lab"));
    assert_eq!(
        run.stderr_text(),
        format!("created the connector group lab\n{LAST}")
    );

    let dry = world.groups(
        "create --dry-run --output json --file -",
        r#"{"name": "lab", "pba_project_name": "pier"}"#,
    );
    assert_eq!(
        data(&dry),
        json!({"name": "lab", "pba_project_name": "pier"})
    );
    world.done();
}

#[test]
fn a_new_group_that_cannot_be_told_is_an_error_and_never_made_again() {
    let sent = || posts(json!({"name": "lab"}));
    for (after, says) in [
        (
            vec![listed("g1", "lab")],
            "but its list does not have a new one of that name",
        ),
        (
            vec![listed("g2", "lab"), listed("g3", "lab")],
            "but its list has 2 new ones of that name (IDs g2, g3), so scm cannot tell which one it is",
        ),
    ] {
        let world = World::ztna(1);
        world.lists(&[listed("g1", "lab")]);
        world.expect_nothing(sent(), 201);
        world.lists(&after);
        let error = failure(&world.groups("create --name lab", ""), 1);
        assert!(
            error.contains("the service took the request to create the connector group lab"),
            "{error}"
        );
        assert!(error.contains(says), "{error}");
        assert!(
            error.contains("look with `list --name` before you try again"),
            "{error}"
        );
        assert!(error.contains(LAST), "{error}");
        world.done();
    }

    // Nobody knows whether this one was made, whoever asked for it.
    for (words, stdin) in [
        ("create --name lab", ""),
        ("import --file -", "name: lab\n"),
    ] {
        let world = World::ztna(1);
        world.lists(&[]);
        if words.starts_with("import") {
            world.lists(&[]);
        }
        world.expect_status(sent(), 500, json!({}));
        let run = world.groups(words, stdin);
        assert_eq!(run.code(), Some(1), "{run:?}");
        let all = format!("{}{}", run.stdout_text(), run.stderr_text());
        assert!(
            all.contains(
                "may already have acted on it; look with `list --name` before you try again"
            ),
            "{all}"
        );
        world.done();
    }

    // Before the request nothing is there to look for.
    let world = World::ztna(1);
    world.expect_status(asks(GROUPS, "100", "0"), 500, json!({}));
    let error = failure(&world.groups("create --name lab", ""), 1);
    assert!(error.contains("; nothing was created"), "{error}");
    assert!(!error.contains("may already have acted"), "{error}");
    world.done();
}

/// A change sends what the vendor's type for it has, and no more.
#[test]
fn a_change_sends_neither_the_tokens_nor_what_cannot_change() {
    let world = World::ztna(5);
    let mut before = listed("g1", "lab");
    before["pba_project_name"] = json!("pier");
    before["made_up"] = json!("later");
    let mut after = before.clone();
    after["description"] = json!("The quay");
    let put = |description: &str| {
        let body = json!({"description": description, "pba_project_name": "pier"});
        one(Expect::put, "g1").json(body)
    };

    world.lists(std::slice::from_ref(&before));
    world.expect(read("g1"), before.clone());
    world.expect_nothing(put("Quay"), 200);
    after["description"] = json!("Quay");
    world.expect(read("g1"), after.clone());
    let run = world.groups("update lab --description Quay --output json", "");
    assert_eq!(data(&run)["description"], "Quay");
    assert_eq!(
        run.stderr_text(),
        format!("updated the connector group lab (ID g1)\n{LAST}")
    );

    // What `get` showed can go back, but for a token, which the vendor does not promise there. The service ignores
    // this change, and nobody would notice.
    world.lists(std::slice::from_ref(&before));
    world.expect(read("g1"), before.clone());
    world.expect_nothing(put("Berth"), 200);
    world.expect(read("g1"), before.clone());
    let mut file = data(&run);
    file["description"] = json!("Berth");
    let masked = failure(&world.groups("replace g1 --file -", &file.to_string()), 1);
    assert!(masked.contains("remove the field"), "{masked}");
    for token in ["token_secret", "token_active"] {
        file.as_object_mut().map(|fields| fields.remove(token));
    }
    let error = failure(&world.groups("replace g1 --file -", &file.to_string()), 1);
    assert!(
        error.contains("`description` is not what was asked for"),
        "{error}"
    );

    for (file, says) in [
        (
            json!({"name": "other"}),
            "`name` is not what the item has, and only `create` can set it",
        ),
        (
            json!({"name": "lab", "is_ngfw": true}),
            "`is_ngfw` is not what the item has, and only `create` can set it",
        ),
        (
            json!({"name": "lab", "descripton": "x"}),
            "it has a field that scm does not know; it takes `name`, `description`",
        ),
    ] {
        world.lists(std::slice::from_ref(&before));
        world.expect(read("g1"), before.clone());
        let error = failure(&world.groups("replace lab --file -", &file.to_string()), 1);
        assert!(error.contains(says), "{error}");
    }
    world.done();
}

#[test]
fn a_name_that_two_groups_have_is_never_touched() {
    let world = World::ztna(3);
    for words in [
        "update lab --description x",
        "delete lab --force",
        "list-connectors lab",
    ] {
        world.lists(&[listed("g1", "lab"), listed("g2", "lab")]);
        let error = failure(&world.groups(words, ""), 1);
        assert!(error.contains("2 items match"), "{words}: {error}");
        assert!(error.contains("(ID g2)"), "{words}: {error}");
    }
    world.done();
}

#[test]
fn a_deletion_is_only_requested() {
    let world = World::ztna(3);
    let asks = "the connector group lab (ID g1), which has 2 connectors, 3 applications, 1 subnet and 0 wildcards; \
                nobody has tried what happens to them";
    world.lists(&[listed("g1", "lab")]);
    let dry = world.groups("delete lab --dry-run", "");
    assert_eq!(
        dry.stderr_text(),
        format!("dry run: would request the deletion of {asks}; nothing changed\n{LAST}")
    );
    world.lists(&[listed("g1", "lab")]);
    world.expect_nothing(one(Expect::delete, "g1"), 202);
    let run = world.groups("delete lab --force", "");
    assert_eq!(run.code(), Some(0), "{run:?}");
    assert_eq!(
        run.stderr_text(),
        format!(
            "requested the deletion of the connector group lab (ID g1); `connector-groups list` shows whether it is \
             still there\n{LAST}"
        )
    );
    world.done();
}

#[test]
fn an_unchanged_export_is_imported_as_unchanged() {
    let world = World::ztna(4);
    let mut group = listed("g1", "lab");
    group["made_up"] = json!("later");
    world.lists(std::slice::from_ref(&group));
    let export = world.groups("export", "");
    assert_eq!(export.code(), Some(0), "{export:?}");
    assert!(export.stderr_text().contains("and no token"), "{export:?}");
    let file = export.stdout_text().into_owned();
    for gone in ["token", "redacted", "counts", "made_up"] {
        assert!(!file.contains(gone), "{file}");
    }
    world.lists(&[group]);
    let import = world.groups("import --output json --file -", &file);
    assert_eq!(
        data(&import),
        json!([{"item": "lab", "result": "unchanged", "detail": null}])
    );
    assert!(!import.stderr_text().contains(LAST), "{import:?}");

    // What the service sets is never sent, so it is no change.
    world.lists(&[listed("g1", "lab")]);
    let status =
        r#"{"name": "lab", "description": "The harbour", "status": "mars", "pa_region": "mars"}"#;
    let import = world.groups("import --output json --file -", status);
    assert_eq!(data(&import)[0]["result"], "unchanged", "{import:?}");

    // In another tenant it makes a new one.
    let sent = json!({
        "name": "lab", "description": "The harbour", "is_autoscale": true, "preserve_user_id": false, "is_ngfw": false,
    });
    world.lists(&[]);
    world.lists(&[]);
    world.expect_nothing(posts(sent), 201);
    world.lists(&[listed("g7", "lab")]);
    world.expect(read("g7"), self::group("g7", "lab"));
    let import = world.groups("import --output json --file -", &file);
    assert_eq!(data(&import)[0]["result"], "created");
    world.done();
}

#[test]
fn what_the_vendor_does_not_take_is_refused_before_a_request() {
    let world = World::ztna(0);
    let long = "a".repeat(65);
    for (file, says) in [
        (json!({"name": long}), "`name` has more than 64 characters"),
        (
            json!({"name": "lab", "description": long}),
            "`description` has more than 64 characters",
        ),
        (json!({"name": " lab"}), "start or end with a space"),
        (
            json!({"name": "lab", "status": "up", "made_up": 1}),
            "it has a field that scm does not know",
        ),
    ] {
        let error = failure(
            &world.groups("create --dry-run --file -", &file.to_string()),
            1,
        );
        assert!(error.contains(says), "{error}");
    }
    world.done();
}

#[test]
fn what_belongs_to_a_group_is_listed() {
    let world = World::ztna(9);
    let more = json!({"token_active": ACTIVE, "token_secret": TOKEN, "group": "g1", "flags": {"tunnel_up": true}});
    let child = |id: &str| {
        let mut child = more.clone();
        child[id] = json!("c1");
        child["name"] = json!("pier-1");
        child
    };
    for (kind, id, field, heading) in [
        (
            "connectors",
            "oid",
            json!({"flags": {"tunnel_up": true}}),
            "Tunnel up",
        ),
        (
            "applications",
            "oid",
            json!({"app_enabled": true}),
            "Enabled",
        ),
        (
            "subnets",
            "oid",
            json!({"ip_subnets": "192.0.2.0/24"}),
            "Subnets",
        ),
        ("wildcards", "id", json!({"fqdn": "*.example.com"}), "FQDN"),
    ] {
        let mut child = child(id);
        for (name, value) in field.as_object().into_iter().flatten() {
            child[name] = value.clone();
        }
        let filter = r#"{"field":"name","filter":"pier-1"}"#;
        for format in ["table", "json"] {
            world.lists(&[listed("g1", "lab")]);
            world.expect(
                asks(&format!("{GROUPS}/g1/{kind}"), "100", "0").query("filters", filter),
                json!({"group": group("g1", "lab"), kind: page(std::slice::from_ref(&child), 1)}),
            );
            let words = format!("list-{kind} lab --filter name=pier-1 --output {format}");
            let run = world.groups(&words, "");
            if format == "json" {
                assert_eq!(data(&run)[0]["token_active"], "[redacted]");
                continue;
            }
            assert_eq!(run.code(), Some(0), "{run:?}");
            for text in ["pier-1", "c1", heading] {
                assert!(run.stdout_text().contains(text), "{text}: {run:?}");
            }
        }
    }
    world.lists(&[listed("g1", "lab")]);
    world.expect(
        asks(&format!("{GROUPS}/g1/connectors"), "100", "0"),
        json!({"group": group("g1", "lab")}),
    );
    let error = failure(&world.groups("list-connectors g1", ""), 1);
    assert!(error.contains("without the list `connectors`"), "{error}");
    world.done();
}

/// The vendor documents a total for what belongs to a group, but no pages and no offset.
#[test]
fn what_belongs_to_a_group_is_read_to_its_end_or_is_an_error() {
    let children: Vec<Value> = (0..130)
        .map(
            |n| json!({"oid": format!("c{n}"), "id": format!("c{n}"), "name": format!("pier-{n}")}),
        )
        .collect();
    for kind in ["connectors", "applications", "subnets", "wildcards"] {
        let world = World::ztna(3);
        let expect = |offset: &str, children: &[Value], total: usize| {
            world.expect(
                asks(&format!("{GROUPS}/g1/{kind}"), "100", offset),
                json!({"group": group("g1", "lab"), kind: page(children, total)}),
            );
        };
        let words = format!("list-{kind} lab --all --output json");

        world.lists(&[listed("g1", "lab")]);
        expect("0", &children[..100], 130);
        expect("100", &children[100..], 130);
        assert_eq!(data(&world.groups(&words, "")), json!(children));

        // The service does not know the offset.
        world.lists(&[listed("g1", "lab")]);
        expect("0", &children[..100], 200);
        expect("100", &children[..100], 200);
        let error = failure(&world.groups(&words, ""), 1);
        assert!(error.contains("sent the same page twice"), "{error}");

        world.lists(&[listed("g1", "lab")]);
        expect("0", &children[..3], 2);
        let error = failure(&world.groups(&words, ""), 1);
        assert!(
            error.contains("sent more items than it announced"),
            "{error}"
        );
        world.done();
    }

    // So scm counts the offset itself.
    let world = World::ztna(2);
    for (flags, shown) in [("--offset 2", 2..5), ("--offset 1 --limit 2", 1..3)] {
        world.lists(&[listed("g1", "lab")]);
        world.expect(
            asks(&format!("{GROUPS}/g1/connectors"), "100", "0"),
            json!({"group": group("g1", "lab"), "connectors": page(&children[..5], 5)}),
        );
        let run = world.groups(&format!("list-connectors lab {flags} --output json"), "");
        assert_eq!(data(&run), json!(children[shown]), "{flags}");
        let is_cut = run.stderr_text().contains("there may be more");
        assert_eq!(is_cut, flags.contains("--limit"), "{run:?}");
    }
    world.done();
}

/// `--search` is applied by scm to what the table shows, on every page, and the limit and the offset count what passes.
#[test]
fn what_belongs_to_a_group_can_be_searched() {
    let mut children: Vec<Value> = (0..130)
        .map(
            |n| json!({"oid": format!("c{n}"), "id": format!("c{n}"), "name": format!("pier-{n}")}),
        )
        .collect();
    children[3]["token_secret"] = json!(TOKEN);
    for kind in ["connectors", "applications", "subnets", "wildcards"] {
        let world = World::ztna(3);
        let search = |flags: &str| {
            world.lists(&[listed("g1", "lab")]);
            for (offset, part) in [("0", &children[..100]), ("100", &children[100..])] {
                world.expect(
                    asks(&format!("{GROUPS}/g1/{kind}"), "100", offset),
                    json!({"group": group("g1", "lab"), kind: page(part, 130)}),
                );
            }
            world.groups(&format!("list-{kind} lab {flags} --output json"), "")
        };
        let all = search("--search PIER-12 --all");
        let mut found = vec![children[12].clone()];
        found.extend_from_slice(&children[120..]);
        assert_eq!(data(&all), json!(found));

        let some = search("--search pier-12 --offset 1 --limit 2");
        assert_eq!(data(&some), json!(children[120..122]));
        assert!(some.stderr_text().contains("there may be more"), "{some:?}");

        // A secret is not found by guessing at it.
        let none = search(&format!("--search {TOKEN} --all"));
        assert_eq!(data(&none), json!([]));
        assert!(!none.stderr_text().contains(TOKEN), "{none:?}");
        world.done();
    }
}

#[test]
fn filter_values_shows_fields_and_their_values_but_no_token() {
    let world = World::ztna(7);
    let filters = || in_region(Expect::get(format!("{API}/{GROUPS}/filters")));
    world.expect(filters(), json!(["name", "pa_region"]));
    let run = world.groups("filter-values --output json", "");
    assert_eq!(
        data(&run),
        json!([{"value": "name"}, {"value": "pa_region"}])
    );

    world.expect(
        filters().query("field", "pa_region").query("search", "us"),
        json!(["us-east-1"]),
    );
    let run = world.groups(
        "filter-values --field pa_region --search us --output table",
        "",
    );
    assert!(run.stdout_text().contains("us-east-1"), "{run:?}");

    world.expect(filters().query("field", "sw_version"), json!([]));
    let run = world.groups("filter-values --field sw_version --output json", "");
    assert_eq!(data(&run), json!([]));
    assert!(run.stderr_text().contains("the region americas"), "{run:?}");

    // What is a secret by its name is hidden.
    world.expect(filters().query("field", "api_key"), json!([TOKEN]));
    let run = world.groups("filter-values --field api_key --output json", "");
    assert_eq!(data(&run), json!([{"value": "[redacted]"}]));

    // Nobody knows whether a value can be an object.
    world.expect(
        filters().query("field", "status"),
        json!([{"more": [{"token_active": ACTIVE, "token_secret": TOKEN, "token_state": "fresh"}]}, ACTIVE]),
    );
    let run = world.groups("filter-values --field status --output json", "");
    let more = json!([{"token_active": "[redacted]", "token_secret": "[redacted]", "token_state": "fresh"}]);
    assert_eq!(
        data(&run),
        json!([{"value": {"more": more}}, {"value": "[redacted]"}])
    );

    // This one has to find the group first.
    world.lists(&[listed("g1", "lab")]);
    let error = failure(
        &world.groups("list-connectors g1 --filter status.token_active=a", ""),
        2,
    );
    assert!(error.contains("is a secret"), "{error}");

    // It is public.
    world.expect(filters().query("field", "token_state"), json!(["fresh"]));
    let run = world.groups("filter-values --field token_state --output json", "");
    assert_eq!(data(&run), json!([{"value": "fresh"}]));
    world.done();

    // Nor does a token have another spelling that the service may take.
    let world = World::ztna(0);
    for field in [
        "token_secret",
        "Token_Active",
        " token_secret",
        "status.token_active",
        "status/token_secret",
        "token-active",
        "tokenActive",
    ] {
        for words in [
            ["filter-values", "--field", field],
            ["list", "--filter", &format!("{field}=a")],
        ] {
            let words = ["sase", "ztna", GROUPS].into_iter().chain(words);
            failure(&world.run_words(&words.collect::<Vec<_>>()), 2);
        }
    }
    failure(&world.groups("filter-values --field=", ""), 2);
    world.done();
}
