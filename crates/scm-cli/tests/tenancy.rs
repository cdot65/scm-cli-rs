//! `scm tenancy`: each call of the SDK's client for tenant service groups. What every resource does in
//! the same way is tested in `crates/scm-cli-probe/tests/resource`, and the question of `delete` in
//! `crates/scm-cli-probe/tests/tenancy.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Run, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_scm");
const TENANTS: &str = "/tenancy/v1/tenant_service_groups";
const ID: &str = "1000000012";

fn one() -> String {
    format!("{TENANTS}/{ID}")
}

fn below() -> Expect {
    Expect::post(format!("{TENANTS}/{ID}/operations/list_children"))
}

fn acme() -> Value {
    json!({
        "id": ID, "display_name": "Acme", "parent_id": "1000000001", "vertical": "High Tech",
        "support_contact": "help@acme.example", "idp_enabled": "true", "inactivity_timeout": 30,
    })
}

fn list<'a>(items: impl IntoIterator<Item = &'a Value>) -> Value {
    let items: Vec<&Value> = items.into_iter().collect();
    json!({"items": items, "count": items.len()})
}

/// The requests that find Acme by its name.
fn by_name() -> (Expect, Value) {
    (Expect::get(TENANTS), list(&[acme()]))
}

/// The requests that find Acme by its ID, which could also be the name of another tenant.
fn by_id() -> [(Expect, Value); 2] {
    [(Expect::get(one()), acme()), by_name()]
}

/// Runs `scm tenancy <words>`, which signs in `sign_ins` times and makes exactly these requests.
#[track_caller]
fn scm(
    words: &str,
    stdin: &str,
    sign_ins: usize,
    requests: impl IntoIterator<Item = (Expect, Value)>,
) -> Run {
    let sandbox = Sandbox::new().unwrap_or_else(|error| panic!("{error}"));
    let fixture = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
    let tenant = fixture.tenant();
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
         [endpoints]\ntoken = \"{}\"\nsase = \"{}\"\n",
        tenant.tsg_id,
        tenant.client_id,
        tenant.client_secret,
        fixture.token_url(),
        fixture.url()
    );
    for (path, text) in [("tenants/lab.toml", &*file), ("selected-tenant", "lab\n")] {
        assert!(sandbox.write_config(path, text).is_ok());
    }
    for _ in 0..sign_ins {
        fixture.expect_token(&tenant);
    }
    for (expect, answer) in requests {
        let expect = expect.bearer(&tenant.access_token);
        fixture.expect(expect, Reply::json(200, answer));
    }
    let run = Runner::new(&sandbox, SCM)
        .args(["tenancy"])
        .args(words.split(' '))
        .stdin(stdin)
        .run()
        .unwrap_or_else(|error| panic!("{error}"));
    let checked = fixture.verify();
    assert!(
        checked.is_ok(),
        "{words}: {checked:?} {}",
        run.stderr_text()
    );
    run
}

/// The JSON that a command prints.
#[track_caller]
fn data(words: &str, requests: impl IntoIterator<Item = (Expect, Value)>) -> Value {
    let run = scm(&format!("{words} --output json"), "", 1, requests);
    assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
    serde_json::from_slice(run.stdout()).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn list_shows_every_tenant() {
    assert_eq!(data("list", [by_name()]), json!([acme()]));

    let run = scm("list --output table", "", 1, [by_name()]);
    let expected = "Name  ID          Parent ID\nAcme  1000000012  1000000001\n";
    assert_eq!(run.stdout_text(), expected);
}

#[test]
fn list_can_nest_the_tenants_in_each_other() {
    let tree = json!({"id": "1000000001", "display_name": "Top", "children": [acme()]});
    let request = Expect::get(TENANTS).query("hierarchy", "true");
    let shown = data("list --hierarchy", [(request, list([&tree]))]);
    assert_eq!(shown, json!([tree]));
}

#[test]
fn get_takes_a_name_or_an_id() {
    assert_eq!(data(&format!("get {ID}"), by_id()), acme());
    let whole = (Expect::get(one()), acme());
    assert_eq!(data("get Acme", [by_name(), whole.clone()]), acme());

    let run = scm("get Acme", "", 1, [by_name(), whole]);
    assert_eq!(
        run.stdout_text(),
        "Name:            Acme\n\
         ID:              1000000012\n\
         Parent ID:       1000000001\n\
         Support contact: help@acme.example\n\
         Vertical:        High Tech\n"
    );
}

/// The API's documentation has examples of tenants with only a `name`.
#[test]
fn a_tenant_without_a_display_name_goes_by_its_name() {
    let old = json!({"id": ID, "name": "Old"});
    let requests = [
        (Expect::get(TENANTS), list([&old])),
        (Expect::get(one()), old.clone()),
    ];
    let shown = data("get Old", requests);
    assert_eq!(shown["display_name"], "Old");

    let tree = json!({"id": "1000000001", "display_name": "Top", "children": [old]});
    let request = Expect::get(TENANTS).query("hierarchy", "true");
    let shown = data("list --hierarchy", [(request, list(&[tree]))]);
    assert_eq!(shown[0]["children"][0]["display_name"], "Old");

    let old = || json!({"id": ID, "name": "Old"});
    let shown = data(
        "create --name Old",
        [(
            Expect::post(TENANTS).json(json!({"display_name": "Old"})),
            old(),
        )],
    );
    assert_eq!(shown["display_name"], "Old");
    let requests = [
        (Expect::get(one()), old()),
        (Expect::get(TENANTS), list(&[old()])),
        (
            Expect::put(one()).json(json!({"display_name": "Old", "vertical": "Finance"})),
            old(),
        ),
    ];
    let shown = data(&format!("update {ID} --vertical Finance"), requests);
    assert_eq!(shown["display_name"], "Old");
}

#[test]
fn create_sends_the_fields_given() {
    let body = json!({
        "display_name": "Acme", "parent_id": "1000000001", "support_contact": "help@acme.example",
        "vertical": "Finance",
    });
    let words = "create --name Acme --parent-id 1000000001 --support-contact help@acme.example \
                 --vertical Finance";
    let shown = data(words, [(Expect::post(TENANTS).json(body), acme())]);
    assert_eq!(shown["id"], ID);
}

/// The SDK refuses these too, but only when the request is sent and without saying what is wrong.
#[test]
fn a_dry_run_refuses_what_cannot_be_sent() {
    for (flags, wrong) in [
        ("--parent-id Top", "`parent_id` must be a TSG ID"),
        ("--support-contact=", "`support_contact` must not be empty"),
        ("--name \t", "`display_name` must not"),
    ] {
        for dry_run in ["", " --dry-run"] {
            let name = if flags.contains("--name") {
                ""
            } else {
                " --name Acme"
            };
            let run = scm(&format!("create{name} {flags}{dry_run}"), "", 0, []);
            assert_eq!(run.code(), Some(1), "{flags}");
            assert_eq!(run.stdout_text(), "");
            assert!(run.stderr_text().contains(wrong), "{}", run.stderr_text());
        }
    }

    let file = "- display_name: New\n  parent_id: Top\n";
    for dry_run in ["", " --dry-run"] {
        let list = (Expect::get(TENANTS), list(&[]));
        let words = format!("import --file - --output json{dry_run}");
        let run = scm(&words, file, 1, [list]);
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let report = run.stdout_text();
        assert!(report.contains("`parent_id` must be a TSG ID"), "{report}");
    }
}

/// An update sends what the tenant has in the other fields, and the SDK does not take everything.
#[test]
fn update_names_a_value_of_the_service_that_cannot_be_sent_back() {
    let mut tenant = acme();
    tenant["support_contact"] = json!("help@acme.example ");
    let found = || {
        [
            (Expect::get(one()), tenant.clone()),
            (Expect::get(TENANTS), list([&tenant])),
        ]
    };
    for dry_run in ["", " --dry-run"] {
        let words = format!("update {ID} --vertical Finance{dry_run}");
        let run = scm(&words, "", 1, found());
        assert_eq!(run.code(), Some(1));
        let error = run.stderr_text();
        assert!(
            error.contains("the `support_contact` that the tenant has cannot be sent back"),
            "{error}"
        );
    }

    let words = format!("update {ID} --support-contact help@acme.example --dry-run");
    let run = scm(&words, "", 1, found());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

    // The service may have an empty text where there is nothing. It is not sent.
    tenant["support_contact"] = json!("");
    tenant["parent_id"] = json!("");
    let body = json!({"display_name": "Acme", "vertical": "Finance"});
    let requests = [
        (Expect::get(one()), tenant.clone()),
        (Expect::get(TENANTS), list([&tenant])),
        (Expect::put(one()).json(body), tenant.clone()),
    ];
    data(&format!("update {ID} --vertical Finance"), requests);
}

/// The API's documentation does not say whether it keeps a field that is left out.
#[test]
fn update_also_sends_what_it_keeps() {
    let body = json!({
        "display_name": "Acme", "support_contact": "new@acme.example", "vertical": "High Tech",
    });
    let requests = [
        by_name(),
        (Expect::get(one()), acme()),
        (Expect::put(one()).json(body), acme()),
    ];
    data("update Acme --support-contact new@acme.example", requests);

    // It cannot move a tenant.
    let run = scm("update Acme --parent-id 1", "", 0, []);
    assert_eq!(run.code(), Some(2));
}

#[test]
fn delete_with_force_deletes_the_tenant_that_was_found() {
    let requests = [by_name(), (Expect::delete(one()), acme())];
    let run = scm("delete Acme --force", "", 2, requests);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(run.stdout_text(), "");
    assert_eq!(
        run.stderr_text(),
        "deleted the tenant Acme (ID 1000000012)\n"
    );
}

#[test]
fn a_dry_run_of_delete_says_what_is_below_the_tenant() {
    let child = |id: &str| json!({"id": id, "display_name": "Child", "parent_id": ID});
    let (one, two) = (child("1000000013"), child("1000000014"));
    for (children, warning) in [
        (vec![], ""),
        (vec![one.clone()], ", which has 1 tenant directly below it"),
        (vec![one, two], ", which has 2 tenants directly below it"),
    ] {
        let requests = [by_name(), (below(), list(&children))];
        let run = scm("delete Acme --dry-run", "", 1, requests);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let expected = format!(
            "dry run: would delete the tenant Acme (ID 1000000012){warning}; nothing changed\n"
        );
        assert_eq!(run.stderr_text(), expected);
    }
}

/// The SDK takes any JSON object for a list.
#[test]
fn an_answer_without_a_list_does_not_mean_that_there_is_nothing() {
    let run = scm(
        "delete Acme --dry-run",
        "",
        1,
        [by_name(), (below(), json!({}))],
    );
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());

    let run = scm("list", "", 1, [(Expect::get(TENANTS), json!({}))]);
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
}

/// The API returns a list in one answer, with the number of tenants in it.
#[test]
fn a_part_of_a_list_is_never_taken_for_the_whole() {
    let part = |items: Value, count: Value| json!({"items": items, "count": count});
    let all = |answer| (Expect::get(TENANTS), answer);
    // An item that comes twice counts once.
    for answer in [
        part(json!([acme()]), json!(5)),
        part(json!([acme()]), json!("2")),
        part(json!([acme(), acme()]), json!(2)),
    ] {
        for words in ["list", "delete Acme --force", "export"] {
            let run = scm(words, "", 1, [all(answer.clone())]);
            assert_eq!(run.code(), Some(1), "{words}: {}", run.stderr_text());
            assert_eq!(run.stdout_text(), "");
        }
    }
    for words in ["delete Acme --dry-run", "children Acme"] {
        let none = (below(), part(json!([]), json!(3)));
        let run = scm(words, "", 1, [by_name(), none]);
        assert_eq!(run.code(), Some(1), "{words}: {}", run.stderr_text());
        assert_eq!(run.stdout_text(), "");
    }

    // The API's documentation has examples where the tenants inside others count too.
    let tree = json!([{"id": "1000000001", "display_name": "Top", "children": [acme()]}]);
    for (count, code) in [("1", 0), ("2", 0), ("3", 1)] {
        let request = Expect::get(TENANTS).query("hierarchy", "true");
        let answer = part(tree.clone(), json!(count));
        let run = scm("list --hierarchy", "", 1, [(request, answer)]);
        assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
    }
}

#[test]
fn ancestors_lists_the_tenants_above() {
    let above = || Expect::post(format!("{TENANTS}/{ID}/operations/list_ancestors"));
    let top = json!({"id": "1000000001", "display_name": "Top"});
    let answer = || list([&top]);
    let shown = data("ancestors Acme", [by_name(), (above(), answer())]);
    assert_eq!(shown, json!([top]));

    for sort in ["asc", "desc"] {
        let request = above().query("sort", sort).query("include_self", "true");
        let words = format!("ancestors {ID} --sort {sort} --include-self");
        let [get, all] = by_id();
        data(&words, [get, all, (request, answer())]);
    }
}

#[test]
fn children_lists_the_tenants_below() {
    let child = json!({"id": "1000000013", "display_name": "Child", "parent_id": ID});
    let answer = || list([&child]);
    let shown = data("children Acme", [by_name(), (below(), answer())]);
    assert_eq!(shown, json!([child]));

    let request = below()
        .query("hierarchy", "true")
        .query("include_self", "true");
    let words = "children Acme --hierarchy --include-self";
    data(words, [by_name(), (request, answer())]);
}

/// What only the service sets is in the export, and is not sent back.
#[test]
fn an_export_can_be_imported() {
    let run = scm("export", "", 1, [by_name()]);
    let exported = run.stdout_text().into_owned();
    assert!(exported.contains("inactivity_timeout: 30"), "{exported}");

    let file = format!("{exported}  name: Acme\n  children: []\n");
    let body = json!({
        "display_name": "Acme", "parent_id": "1000000001", "vertical": "High Tech",
        "support_contact": "help@acme.example",
    });
    let requests = [
        (Expect::get(TENANTS), list(&[])),
        (Expect::post(TENANTS).json(body), acme()),
    ];
    let run = scm("import --file -", &file, 1, requests);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

    let run = scm("import --file - --output json", &file, 1, [by_name()]);
    assert!(
        run.stdout_text().contains("unchanged"),
        "{}",
        run.stdout_text()
    );
}

#[test]
fn the_short_names_are_the_same_command() {
    for short in ["tsg", "tsgs"] {
        let sandbox = Sandbox::new().unwrap();
        let help = |name| {
            Runner::new(&sandbox, SCM)
                .args([name, "list", "--help"])
                .run()
        };
        let (short, long) = (help(short).unwrap(), help("tenancy").unwrap());
        assert_eq!(short.code(), Some(0));
        assert_eq!(short.stdout_text(), long.stdout_text());
    }
}

/// `scm tenant` and `scm tenancy` are easy to confuse, and only one of them changes the cloud.
#[test]
fn help_tells_a_tenant_from_a_registered_tenant() {
    let sandbox = Sandbox::new().unwrap();
    for (command, other) in [("tenancy", "`scm tenant`"), ("tenant", "`scm tenancy`")] {
        let help = Runner::new(&sandbox, SCM).args([command, "--help"]).run();
        let help = help.unwrap();
        let text = help.stdout_text();
        assert!(text.contains(other), "{text}");
        assert!(text.contains("registered tenant"), "{text}");
    }
}
