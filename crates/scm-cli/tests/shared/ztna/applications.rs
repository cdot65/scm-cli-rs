use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::{API, LAST, asks, in_region, page};
use crate::{World, data, failure};

const APPLICATIONS: &str = "applications";

/// An application as the service has it: its groups are one text.
fn application(id: &str, name: &str) -> Value {
    json!({
        "oid": id, "name": name, "description": "The crane", "group": "g1,g2",
        "spec": [{"fqdn": "crane.example.com", "tcp_port": "443,8000-9000"}],
        "app_enabled": true, "icmp_allowed": false, "use_dc_ip": false, "anycast_ip": "192.0.2.7",
        "created_time": "2026-03-01T00:00:00Z", "updated_time": "2026-03-01T00:00:00Z",
    })
}

/// The same as scm shows it.
fn shown(id: &str, name: &str) -> Value {
    let mut item = application(id, name);
    item["group"] = json!(["g1", "g2"]);
    item
}

/// What a request has of it.
fn sent(name: &str) -> Value {
    json!({
        "name": name, "description": "The crane", "group": "g1,g2",
        "spec": [{"fqdn": "crane.example.com", "tcp_port": "443,8000-9000"}],
        "app_enabled": true, "icmp_allowed": false, "use_dc_ip": false,
    })
}

fn with(mut item: Value, changes: Value) -> Value {
    for (name, value) in changes.as_object().into_iter().flatten() {
        item[name] = value.clone();
    }
    item
}

fn one(method: fn(String) -> Expect, id: &str) -> Expect {
    in_region(method(format!("{API}/{APPLICATIONS}/{id}")))
}

fn posts(body: Value) -> Expect {
    in_region(Expect::post(format!("{API}/{APPLICATIONS}"))).json(body)
}

impl World {
    fn lists_applications(&self, items: &[Value]) {
        self.expect(asks(APPLICATIONS, "100", "0"), page(items, items.len()));
    }

    /// `scm` reads the list once in a command, however many groups were typed.
    pub(super) fn lists_groups(&self, groups: &[(&str, &str)]) {
        let groups = groups
            .iter()
            .map(|(id, name)| json!({"oid": id, "name": name}));
        let groups: Vec<Value> = groups.collect();
        let expect = asks("connector-groups", "100", "0");
        self.expect(expect, page(&groups, groups.len()));
    }
}

const GROUPS: &[(&str, &str)] = &[("g1", "Harbour"), ("g2", "Quay"), ("g3", "Pier")];

#[test]
fn list_and_get_show_the_groups_as_a_list() {
    let world = World::ztna(4);
    world.lists_applications(&[application("a1", "crane")]);
    let list = data(&world.run("sase ztna applications list --output json"));
    assert_eq!(list, json!([shown("a1", "crane")]));

    let filter = r#"{"field":"name","filter":"crane"}"#;
    world.expect(
        asks(APPLICATIONS, "100", "0").query("filters", filter),
        page(&[application("a1", "crane")], 1),
    );
    let table = world.run("sase ztna applications list --filter name=crane --output table");
    for text in ["FQDNs", "crane.example.com", "Enabled", "true", "a1"] {
        assert!(table.stdout_text().contains(text), "{text}: {table:?}");
    }

    world.lists_applications(&[application("a1", "crane")]);
    world.expect(one(Expect::get, "a1"), application("a1", "crane"));
    let get = data(&world.run("sase ztna applications get crane --output json"));
    assert_eq!(get, shown("a1", "crane"));

    // An application need not name a group.
    let mut alone = application("a1", "crane");
    alone["group"] = json!("");
    world.lists_applications(&[alone]);
    let list = data(&world.run("sase ztna applications list --output json"));
    assert_eq!(list[0]["group"], json!([]));
    world.done();
}

/// The answer to `create` has nothing, not even an ID, and another one can have the same name.
#[test]
fn create_finds_the_groups_and_then_the_new_application() {
    let world = World::ztna(1);
    let old = application("a1", "crane");
    world.lists_groups(GROUPS);
    world.lists_applications(std::slice::from_ref(&old));
    world.expect_nothing(posts(sent("crane")), 201);
    world.lists_applications(&[old, application("a2", "crane")]);
    world.expect(one(Expect::get, "a2"), application("a2", "crane"));
    let run = world.run_words(&[
        "sase",
        "ztna",
        APPLICATIONS,
        "create",
        "--name",
        "crane",
        "--description",
        "The crane",
        "--group",
        "Harbour",
        "--group",
        "g2",
        "--fqdn",
        "crane.example.com",
        "--tcp-port",
        "443,8000-9000",
        "--app-enabled",
        "true",
        "--icmp-allowed",
        "false",
        "--use-dc-ip",
        "false",
        "--output",
        "json",
    ]);
    assert_eq!(data(&run), shown("a2", "crane"));
    assert_eq!(
        run.stderr_text(),
        format!("created the application crane\n{LAST}")
    );
    world.done();
}

/// What the service takes for a field that is left out.
#[test]
fn create_says_which_defaults_the_service_takes() {
    let words = "sase ztna applications create --name crane --group Harbour --fqdn crane.example.com --output json";
    let says = "`app_enabled` is not true, so the application is off: `update` with `--app-enabled true` turns it on; \
                `icmp_allowed` is not given, so the service allows ICMP; crane.example.com has no port, so the \
                service takes TCP 443";
    let world = World::ztna(2);
    world.lists_groups(GROUPS);
    let dry = world.run(&format!("{words} --dry-run"));
    assert_eq!(
        data(&dry),
        json!({"name": "crane", "group": ["g1"], "spec": [{"fqdn": "crane.example.com"}]})
    );
    assert_eq!(
        dry.stderr_text(),
        format!("dry run: would create the application crane; nothing changed\n{says}\n{LAST}")
    );

    let body = json!({"name": "crane", "group": "g1", "spec": [{"fqdn": "crane.example.com"}]});
    let made = json!({
        "oid": "a1", "name": "crane", "group": "g1", "app_enabled": false, "icmp_allowed": true,
        "spec": [{"fqdn": "crane.example.com", "tcp_port": "443"}],
    });
    world.lists_groups(GROUPS);
    world.lists_applications(&[]);
    world.expect_nothing(posts(body), 201);
    world.lists_applications(std::slice::from_ref(&made));
    world.expect(one(Expect::get, "a1"), made);
    let run = world.run(words);
    assert_eq!(data(&run)["app_enabled"], false);
    assert!(run.stderr_text().contains(says), "{run:?}");
    world.done();

    let world = World::ztna(0);
    let help = world.run("sase ztna applications create --help");
    let help = help
        .stdout_text()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for text in [
        "false for a new one if left out",
        "true for a new one if left out",
        "Without a TCP and a UDP port, the service takes TCP 443",
    ] {
        assert!(help.contains(text), "{text}: {help}");
    }
    world.done();
}

#[test]
fn several_fqdns_come_from_a_file_that_can_name_the_groups() {
    let world = World::ztna(1);
    world.lists_groups(GROUPS);
    let file = json!({
        "name": "crane", "group": ["Quay"],
        "spec": [
            {"fqdn": "a.example.com", "udp_port": "53"},
            {"fqdn": "b.example.com", "probe_type": "tcp_ping", "probe_port": "443"},
        ],
    });
    let words = "sase ztna applications create --dry-run --output json --file -";
    let dry = world.run_with(words, &file.to_string());
    let mut body = file.clone();
    body["group"] = json!(["g2"]);
    assert_eq!(data(&dry), body);
    assert!(
        dry.stderr_text().contains("; b.example.com has no port"),
        "{dry:?}"
    );
    world.done();

    let world = World::ztna(0);
    let entry = |entry: Value| json!({"name": "crane", "group": ["g1"], "spec": [entry]});
    for (file, says) in [
        (
            entry(json!({"fqdn": "a.example.com", "tcp_prt": "1"})),
            "has `tcp_prt`, which scm does not know",
        ),
        (
            entry(json!({"fqdn": "a.example.com", "tcp_port": 443})),
            "`tcp_port` in `spec` must be text; put it in quotes",
        ),
        (
            entry(json!({"tcp_port": "443"})),
            "each entry of `spec` needs an `fqdn`",
        ),
        (
            entry(json!("a.example.com")),
            "each entry of `spec` needs an `fqdn`",
        ),
        (
            entry(json!({"fqdn": "a.example.com", "probe_type": "ping"})),
            "`probe_type` in `spec` must be `tcp_ping` or `icmp_ping`",
        ),
        (
            json!({"name": "crane", "group": ["g1"], "spec": []}),
            "`spec` must not be empty",
        ),
        (
            json!({"name": "crane", "group": [], "spec": [{"fqdn": "a.example.com"}]}),
            "`group` must not be empty",
        ),
        (json!({"name": "crane", "group": ["g1"]}), "`spec`"),
        (
            json!({"name": "crane", "spec": [{"fqdn": "a.example.com"}]}),
            "`group` is required",
        ),
        (
            with(
                entry(json!({"fqdn": "a.example.com"})),
                json!({"enabled": true}),
            ),
            "a field that scm does not know",
        ),
        (
            with(
                entry(json!({"fqdn": "a.example.com"})),
                json!({"name": "a".repeat(65)}),
            ),
            "more than 64 characters",
        ),
    ] {
        let error = failure(&world.run_with(words, &file.to_string()), 1);
        assert!(error.contains(says), "{says}: {error}");
    }
    for words in [
        "create --name crane --group g1",
        "create --name crane --group g1 --tcp-port 443",
        "create --name crane --fqdn a.example.com",
        "create --name crane --group a,b --fqdn a.example.com",
    ] {
        failure(&world.run(&format!("sase ztna applications {words}")), 2);
    }
    world.done();
}

/// Nothing is sent for a group that is not there, or whose name two groups have.
#[test]
fn an_unknown_or_ambiguous_group_is_an_error_before_any_change() {
    let two = &[("g1", "Harbour"), ("g2", "Harbour")];
    for (name, says) in [
        ("Harbour", "2 items match"),
        (
            "Pier",
            "there is no connector group with that name or ID in the region americas",
        ),
    ] {
        let world = World::ztna(3);
        let create = "create --name crane --fqdn a.example.com";
        for (words, stdin) in [
            (format!("{create} --group {name}"), String::new()),
            (format!("update crane --group {name}"), String::new()),
            (
                "import --file -".into(),
                format!(
                    "- {{name: crane, description: new}}\n\
                     - {{name: other, group: [{name}], spec: [{{fqdn: a.example.com}}]}}\n"
                ),
            ),
        ] {
            if !words.starts_with("create") {
                world.lists_applications(&[application("a1", "crane")]);
            }
            if words.starts_with("update") {
                world.expect(one(Expect::get, "a1"), application("a1", "crane"));
            }
            world.lists_groups(two);
            let error = failure(
                &world.run_with(&format!("sase ztna applications {words}"), &stdin),
                1,
            );
            assert!(error.contains(says), "{words}: {error}");
            assert!(error.contains("group`: "), "{words}: {error}");
        }
        world.done();
    }
}

#[test]
fn a_new_application_that_cannot_be_told_is_never_made_again() {
    let words = "sase ztna applications create --name crane --group g1 --fqdn a.example.com";
    let body =
        || posts(json!({"name": "crane", "group": "g1", "spec": [{"fqdn": "a.example.com"}]}));
    let world = World::ztna(1);
    world.lists_groups(GROUPS);
    world.lists_applications(&[application("a1", "crane")]);
    world.expect_nothing(body(), 201);
    world.lists_applications(&[application("a1", "crane")]);
    let error = failure(&world.run(words), 1);
    assert!(
        error.contains("but its list does not have a new one of that name; look with `list --name` before you try again"),
        "{error}"
    );
    world.done();

    let world = World::ztna(1);
    world.lists_groups(GROUPS);
    world.lists_applications(&[]);
    world.expect_status(body(), 500, json!({}));
    let error = failure(&world.run(words), 1);
    assert!(
        error
            .contains("may already have acted on it; look with `list --name` before you try again"),
        "{error}"
    );
    world.done();
}

/// A change is a PUT of the whole application, so it has what the change does not name.
#[test]
fn a_change_sends_everything_that_can_change() {
    let world = World::ztna(5);
    let before = with(application("a1", "crane"), json!({"made_up": "later"}));
    let found = || {
        world.lists_applications(std::slice::from_ref(&before));
        world.expect(one(Expect::get, "a1"), before.clone());
    };
    let kept = || with(sent("crane"), json!({"made_up": "later"}));

    found();
    world.lists_groups(GROUPS);
    let put = with(kept(), json!({"group": "g3", "name": "winch"}));
    world.expect_nothing(one(Expect::put, "a1").json(put), 200);
    let after = with(before.clone(), json!({"group": "g3", "name": "winch"}));
    world.expect(one(Expect::get, "a1"), after);
    let run =
        world.run("sase ztna applications update crane --group Pier --name winch --output json");
    assert_eq!(data(&run)["group"], json!(["g3"]));
    assert_eq!(
        run.stderr_text(),
        format!("updated the application crane (ID a1)\n{LAST}")
    );

    // The same groups in another order are the same, and the service may sort them.
    found();
    let run = world.run("sase ztna applications update crane --group g2 --group g1 --output json");
    assert_eq!(data(&run)["group"], json!(["g1", "g2"]));
    assert!(run.stderr_text().contains("no change needed"), "{run:?}");

    found();
    let spec = json!([{"fqdn": "crane.example.com", "udp_port": "53"}]);
    let put = with(kept(), json!({"spec": spec}));
    world.expect_nothing(one(Expect::put, "a1").json(put), 200);
    world.expect(
        one(Expect::get, "a1"),
        with(before.clone(), json!({"spec": spec})),
    );
    let file = with(before.clone(), json!({"spec": spec, "group": ["g2", "g1"]}));
    let run = world.run_with(
        "sase ztna applications replace crane --file -",
        &file.to_string(),
    );
    assert_eq!(run.code(), Some(0), "{run:?}");

    // The service ignores this one, and nobody would notice.
    found();
    let put = with(kept(), json!({"app_enabled": false}));
    world.expect_nothing(one(Expect::put, "a1").json(put), 200);
    world.expect(one(Expect::get, "a1"), before.clone());
    let error = failure(
        &world.run("sase ztna applications update crane --app-enabled false"),
        1,
    );
    assert!(
        error.contains("`app_enabled` is not what was asked for"),
        "{error}"
    );

    found();
    let run = world
        .run("sase ztna applications update crane --app-enabled false --dry-run --output json");
    assert!(
        run.stderr_text().contains("so the application is off"),
        "{run:?}"
    );
    world.done();
}

/// The vendor calls the FQDN read-only in a change.
#[test]
fn no_change_sets_another_fqdn() {
    let before = application("a1", "crane");
    for spec in [
        json!([{"fqdn": "winch.example.com"}]),
        json!([{"fqdn": "crane.example.com"}, {"fqdn": "winch.example.com"}]),
        json!([]),
        json!(null),
    ] {
        let file = json!({"name": "crane", "group": ["g1", "g2"], "spec": spec}).to_string();
        for words in ["replace crane --file -", "import --file -"] {
            // Without `spec`, the file is wrong for each application.
            let is_looked_for = !spec.is_null() || words.starts_with("import");
            let world = World::ztna(is_looked_for.into());
            if is_looked_for {
                world.lists_applications(std::slice::from_ref(&before));
            }
            if is_looked_for && words.starts_with("replace") {
                world.expect(one(Expect::get, "a1"), before.clone());
            }
            let run = world.run_with(&format!("sase ztna applications {words}"), &file);
            assert_eq!(run.code(), Some(1), "{words}: {run:?}");
            let all = format!("{}{}", run.stdout_text(), run.stderr_text());
            assert!(all.contains("spec"), "{words}: {all}");
            world.done();
        }
    }
    let world = World::ztna(0);
    failure(
        &world.run("sase ztna applications update crane --fqdn winch.example.com"),
        2,
    );
    world.done();
}

#[test]
fn an_unchanged_export_is_imported_as_unchanged() {
    let world = World::ztna(3);
    let item = with(application("a1", "crane"), json!({"made_up": "later"}));
    world.lists_applications(std::slice::from_ref(&item));
    let export = world.run("sase ztna applications export");
    assert_eq!(export.code(), Some(0), "{export:?}");
    let file = export.stdout_text().into_owned();

    // The service may have the groups in another order now. It is not asked for them.
    world.lists_applications(&[with(item, json!({"group": "g2,g1"}))]);
    let import = world.run_with(
        "sase ztna applications import --output json --file -",
        &file,
    );
    assert_eq!(
        data(&import),
        json!([{"item": "crane", "result": "unchanged", "detail": null}])
    );

    // In another tenant the names of the groups can be in the file, and it makes a new one.
    let file = json!({"name": "crane", "group": ["Harbour", "Quay"], "spec": [{"fqdn": "crane.example.com"}]});
    let body = json!({"name": "crane", "group": "g1,g2", "spec": [{"fqdn": "crane.example.com"}]});
    let made = with(body.clone(), json!({"oid": "a7"}));
    world.lists_applications(&[]);
    world.lists_groups(GROUPS);
    world.lists_applications(&[]);
    world.expect_nothing(posts(body), 201);
    world.lists_applications(std::slice::from_ref(&made));
    world.expect(one(Expect::get, "a7"), made);
    let import = world.run_with(
        "sase ztna applications import --output json --file -",
        &file.to_string(),
    );
    let import = data(&import);
    assert_eq!(import[0]["result"], "created", "{import}");
    let detail = import[0]["detail"].as_str().unwrap_or_default();
    assert!(detail.contains("so the application is off"), "{import}");
    world.done();
}

#[test]
fn a_name_that_two_have_is_never_touched_and_a_deletion_is_only_requested() {
    let world = World::ztna(4);
    for words in ["update crane --description x", "delete crane --force"] {
        world.lists_applications(&[application("a1", "crane"), application("a2", "crane")]);
        let error = failure(&world.run(&format!("sase ztna applications {words}")), 1);
        assert!(error.contains("2 items match"), "{words}: {error}");
    }
    world.lists_applications(&[application("a1", "crane")]);
    world.expect_nothing(one(Expect::delete, "a1"), 202);
    let run = world.run("sase ztna applications delete crane --force");
    assert_eq!(
        run.stderr_text(),
        format!(
            "requested the deletion of the application crane (ID a1); `applications list` shows whether it is still \
             there\n{LAST}"
        )
    );
    world.done();
}

/// The service fills in what a file leaves out, as the vendor documents it. The dry run says so before.
#[test]
fn a_replace_takes_the_documented_defaults_and_no_other_value() {
    let before = with(application("a1", "crane"), json!({"icmp_allowed": true}));
    let file =
        json!({"name": "crane", "group": ["g1", "g2"], "spec": [{"fqdn": "crane.example.com"}]});
    let put = with(file.clone(), json!({"group": "g1,g2"}));
    let after = with(
        before.clone(),
        json!({
            "description": null, "app_enabled": false, "icmp_allowed": true, "use_dc_ip": false,
            "spec": [{"fqdn": "crane.example.com", "tcp_port": "443"}],
        }),
    );
    for (odd, wrong) in [
        (json!({}), None),
        (json!({"app_enabled": true}), Some("app_enabled")),
        (json!({"icmp_allowed": false}), Some("icmp_allowed")),
        (json!({"use_dc_ip": true}), Some("use_dc_ip")),
        (
            json!({"spec": [{"fqdn": "crane.example.com", "tcp_port": "8000"}]}),
            Some("spec"),
        ),
        (
            json!({"spec": [{"fqdn": "crane.example.com", "tcp_port": "443", "udp_port": "53"}]}),
            Some("spec"),
        ),
    ] {
        let world = World::ztna(1);
        world.lists_applications(std::slice::from_ref(&before));
        world.expect(one(Expect::get, "a1"), before.clone());
        world.expect_nothing(one(Expect::put, "a1").json(put.clone()), 200);
        world.expect(one(Expect::get, "a1"), with(after.clone(), odd));
        let run = world.run_with(
            "sase ztna applications replace crane --file -",
            &file.to_string(),
        );
        match wrong {
            None => assert_eq!(run.code(), Some(0), "{run:?}"),
            Some(field) => {
                let error = failure(&run, 1);
                let says = format!("but `{field}` is not what was asked for");
                assert!(error.contains(&says), "{field}: {error}");
            }
        }
        world.done();
    }
}

/// An FQDN without a port is the same as one with TCP 443, which is what the service makes of it.
#[test]
fn a_file_with_an_fqdn_without_a_port_can_be_imported_again() {
    let world = World::ztna(2);
    let stored = |id: &str, name: &str, spec: Value| {
        with(application(id, name), json!({"group": "g1", "spec": spec}))
    };
    let crane = stored(
        "a1",
        "crane",
        json!([
            {"fqdn": "a.example.com", "tcp_port": "443"},
            {"fqdn": "b.example.com", "udp_port": "53"},
        ]),
    );
    let winch = stored(
        "a2",
        "winch",
        json!([{"fqdn": "winch.example.com", "tcp_port": "80"}]),
    );
    // The entries are in another order too.
    let file = json!([
        {"name": "crane", "spec": [{"fqdn": "b.example.com", "udp_port": "53"}, {"fqdn": "a.example.com"}]},
        {"name": "winch", "spec": [{"fqdn": "winch.example.com"}]},
    ])
    .to_string();
    let words = "sase ztna applications import --output json --file -";

    world.lists_applications(&[crane.clone(), winch.clone()]);
    world.expect(one(Expect::get, "a2"), winch);
    let put = with(
        sent("winch"),
        json!({"group": "g1", "spec": [{"fqdn": "winch.example.com"}]}),
    );
    world.expect_nothing(one(Expect::put, "a2").json(put), 200);
    let winch = stored(
        "a2",
        "winch",
        json!([{"fqdn": "winch.example.com", "tcp_port": "443"}]),
    );
    world.expect(one(Expect::get, "a2"), winch.clone());
    let report = data(&world.run_with(words, &file));
    assert_eq!(report[0]["result"], "unchanged", "{report}");
    assert_eq!(report[1]["result"], "updated", "{report}");

    world.lists_applications(&[crane, winch]);
    let report = data(&world.run_with(words, &file));
    for item in [&report[0], &report[1]] {
        assert_eq!(item["result"], "unchanged", "{report}");
    }
    world.done();
}

#[test]
fn the_service_may_send_the_fqdns_in_another_order() {
    let world = World::ztna(1);
    let spec = |port: &str| json!([{"fqdn": "a.example.com", "tcp_port": port}, {"fqdn": "b.example.com", "tcp_port": "80"}]);
    let before = with(application("a1", "crane"), json!({"spec": spec("80")}));
    world.lists_applications(std::slice::from_ref(&before));
    world.expect(one(Expect::get, "a1"), before.clone());
    let put = with(sent("crane"), json!({"spec": spec("81")}));
    world.expect_nothing(one(Expect::put, "a1").json(put), 200);
    let turned = json!([spec("81")[1], spec("81")[0]]);
    world.expect(
        one(Expect::get, "a1"),
        with(before.clone(), json!({"spec": turned})),
    );
    let file = with(before, json!({"spec": spec("81"), "group": ["g1", "g2"]}));
    let run = world.run_with(
        "sase ztna applications replace crane --file -",
        &file.to_string(),
    );
    assert_eq!(run.code(), Some(0), "{run:?}");
    world.done();
}

/// However many groups a file names, `scm` reads their list once.
#[test]
fn an_import_reads_the_list_of_the_groups_once() {
    let world = World::ztna(1);
    world.lists_applications(&[]);
    world.lists_groups(GROUPS);
    let item = |name: &str, group: &str| json!({"name": name, "group": [group], "spec": [{"fqdn": "a.example.com"}]});
    let file = json!([
        item("crane", "Harbour"),
        item("winch", "Quay"),
        item("hoist", "g3")
    ]);
    let run = world.run_with(
        "sase ztna applications import --dry-run --output json --file -",
        &file.to_string(),
    );
    assert_eq!(data(&run)[2]["result"], "would create", "{run:?}");
    world.done();
}
