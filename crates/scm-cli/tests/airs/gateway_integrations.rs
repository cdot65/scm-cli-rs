//! `scm airs gateway integrations`: the accounts at AI providers that the AI Gateway uses.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, traced};

const PATH: &str = "/ai_gw/admin/v2/integrations";
const PROVIDERS: &str = "/ai_gw/admin/v2/utils/static-resources/ai-providers";
const WORKSPACES: &str = "/airs/workspace/v1/workspaces";
const GATEWAY_WORKSPACES: &str = "/ai_gw/v2/workspaces";

const LUMEN: &str = "a0000000-0000-4000-8000-000000000001";
const BASALT: &str = "a0000000-0000-4000-8000-000000000002";
const LAB: &str = "5e000000-0000-4000-8000-00000000000a";

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn path(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

/// As the list has it, without what only `get` returns.
fn listed(number: usize, name: &str, slug: &str) -> Value {
    json!({
        "id": uuid(number), "organisation_id": uuid(900), "name": name, "slug": slug, "owner_id": uuid(901),
        "status": "active", "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
        "description": "For the harbour", "type": "organisation", "workspace_id": null, "tags": {"team": "quay"},
        "ai_provider_id": LUMEN, "object": "integration",
    })
}

/// As `get` returns it, with these `configurations`.
fn whole(configurations: Value) -> Value {
    let mut item = listed(1, "Pier", "pier");
    item["masked_key"] = "zq*****7f".into();
    item["configurations"] = configurations;
    item["secret_mappings"] = json!([]);
    item["allow_all_models"] = true.into();
    item
}

fn pier() -> Value {
    whole(json!({"openai_project": "tide"}))
}

fn with(mut item: Value, field: &str, value: Value) -> Value {
    item[field] = value;
    item
}

/// Only `apps`: a request to another endpoint would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn at_page(world: &World, number: usize) -> Expect {
    Expect::get(PATH)
        .query("current_page", number.to_string())
        .query("page_size", "100")
        .header("x-tsg-id", &*world.tenant.tsg_id)
}

fn page(world: &World, number: usize, items: &[Value], total: usize, has_more: Option<bool>) {
    let mut answer = json!({"object": "list", "total": total, "data": items});
    if let Some(has_more) = has_more {
        answer["has_more"] = has_more.into();
    }
    world.expect(at_page(world, number), 200, answer);
}

/// The list and the integration, as every command on one of them reads it.
fn found(world: &World, item: &Value) {
    page(world, 0, &[listed(1, "Pier", "pier")], 1, Some(false));
    world.expect(Expect::get(path(1)), 200, item.clone());
}

fn catalog(world: &World, items: Value) {
    world.expect(
        Expect::get(PROVIDERS),
        200,
        json!({"success": true, "data": items}),
    );
}

fn provider(id: &str, name: &str, slug: &str) -> Value {
    json!({"id": id, "slug": slug, "name": name, "status": "active"})
}

fn providers(world: &World) {
    let both = json!([
        provider(LUMEN, "Lumen", "lumen"),
        provider(BASALT, "Basalt", "basalt")
    ]);
    catalog(world, both);
}

/// Runs `scm airs gateway integrations <words>`.
#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    // With a trace, which must not have a secret either.
    let args = [
        "airs",
        "gateway",
        "integrations",
        "--debug",
        "--output",
        "json",
    ];
    done(world.runner(&[&args, words].concat()).stdin(stdin).run())
}

#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, words, "")
}

fn many(numbers: std::ops::RangeInclusive<usize>) -> Vec<Value> {
    let items =
        numbers.map(|number| listed(number, &format!("Pier {number}"), &format!("p{number}")));
    items.collect()
}

/// What a change of `pier` sends: all that it takes and that was read, but no key.
fn sent(description: &str) -> Value {
    json!({
        "name": "Pier", "description": description, "tags": {"team": "quay"},
        "configurations": {"openai_project": "tide"}, "secret_mappings": [],
    })
}

// Lists.

#[test]
fn a_list_is_read_from_page_zero_to_its_total() {
    let world = world(1);
    let all = many(1..=130);
    page(&world, 0, &all[..100], 130, Some(true));
    page(&world, 1, &all[100..], 130, Some(false));
    let listed = data(&run(&world, &["list", "--all"]));
    assert_eq!(listed, Value::from(all));
    world.done();
}

/// The vendor gives neither the size of a page nor the number of the first one.
#[test]
fn a_service_with_smaller_pages_is_read_to_its_end() {
    let world = world(1);
    let all = many(1..=30);
    page(&world, 0, &all[..20], 30, None);
    page(&world, 1, &all[20..], 30, None);
    let listed = data(&run(&world, &["list", "--all"]));
    assert_eq!(listed, Value::from(all));
    world.done();
}

/// The items of a page, and the total that comes with it.
type Page<'a> = (&'a [Value], usize);

#[test]
fn a_list_that_is_cut_is_an_error_with_both_numbers() {
    let all = many(1..=40);
    let cases: [(&[Page], &str, &str); 4] = [
        // It stops before its total.
        (&[(&all[..20], 30), (&[], 30)], "20", "30"),
        // The first page again, as if pages were counted from one.
        (&[(&all[..20], 30), (&all[..20], 30)], "20", "30"),
        // Some come twice, in the place of others.
        (&[(&all[..20], 30), (&all[15..25], 30)], "25", "30"),
        // An empty first page.
        (&[(&[], 3)], "0", "3"),
    ];
    for (pages, received, announced) in cases {
        let world = world(1);
        for (number, (items, total)) in pages.iter().enumerate() {
            page(&world, number, items, *total, None);
        }
        let error = failure(&run(&world, &["list", "--all"]), 1);
        let numbers = format!("({received} of {announced})");
        assert!(error.contains(&numbers), "{error}");
        world.done();
    }
}

/// The service says that there are more than its total, so only an empty page is the end.
#[test]
fn a_total_that_the_service_itself_denies_does_not_end_the_list() {
    let world = world(1);
    let all = many(1..=30);
    page(&world, 0, &all[..20], 20, Some(true));
    page(&world, 1, &all[20..], 30, Some(true));
    page(&world, 2, &[], 30, Some(false));
    let listed = data(&run(&world, &["list", "--all"]));
    assert_eq!(listed, Value::from(all));
    world.done();
}

#[test]
fn a_list_can_be_filtered_by_tags_and_type() {
    let world = world(1);
    let filtered = at_page(&world, 0)
        .query("tags", r#"{"stage":"a=b,c","team":"quay"}"#)
        .query("type", "workspace");
    let answer = json!({"object": "list", "total": 0, "data": []});
    world.expect(filtered, 200, answer);
    let words = [
        "list",
        "--tag",
        "team=quay",
        "--tag",
        "stage=a=b,c",
        "--type",
        "workspace",
    ];
    assert_eq!(data(&run(&world, &words)), json!([]));
    world.done();
}

#[test]
fn a_wrong_tag_is_refused_before_anything_is_sent() {
    for (tags, why) in [
        (&["--tag", "quay"][..], "<key>=<value>"),
        (&["--tag", "=quay"], "<key>=<value>"),
        (&["--tag", "a=1", "--tag", "a=2"], "each key only once"),
    ] {
        let world = world(0);
        let error = failure(&run(&world, &[&["list"], tags].concat()), 2);
        assert!(error.contains(why), "{error}");
        assert!(!error.contains("quay"), "{error}");
        world.done();
    }
}

#[test]
fn a_list_can_be_filtered_by_a_workspace_that_is_looked_up() {
    let in_service = json!({
        "id": LAB, "name": "orchard", "description": null, "scope_name": "fruit", "is_default": false,
        "status": "active", "tsg_id": "1", "created_at": "2026-12-01T10:00:00Z", "updated_at": null,
        "created_by": "ops@example.test",
    });
    let in_gateway = json!({
        "id": LAB, "slug": "ws-orch", "name": "orchard", "icon": null, "description": null,
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z", "is_default": 0,
        "status": "active", "scope_name": "fruit", "object": "workspace",
    });
    for (typed, items) in [
        ("orchard", vec![in_service]),
        ("ws-orch", vec![]),
        (LAB, vec![]),
    ] {
        let world = done(World::new(&["apps", "sase"], 1));
        if typed != LAB {
            let named = Expect::get(WORKSPACES).query("exact_name", typed);
            let named = named.query("limit", "100").query("offset", "0");
            let answer = json!({
                "workspaces": items, "total_count": items.len(), "limit": 100, "offset": 0,
            });
            world.expect(named, 200, answer);
            let answer =
                json!({"object": "list", "total": 1, "has_more": false, "data": [in_gateway]});
            world.expect(Expect::get(GATEWAY_WORKSPACES), 200, answer);
        }
        let filtered = at_page(&world, 0).query("workspace_id", LAB);
        let answer = json!({"object": "list", "total": 1, "data": [listed(1, "Pier", "pier")]});
        world.expect(filtered, 200, answer);
        let listed = data(&run(&world, &["list", "--in-workspace", typed]));
        assert_eq!(listed[0]["name"], "Pier");
        world.done();
    }
}

#[test]
fn one_is_found_by_its_name_slug_or_id() {
    let world = world(3);
    let id = uuid(1);
    for word in ["Pier", "pier"] {
        found(&world, &pier());
        assert_eq!(data(&run(&world, &["get", word])), pier());
    }
    world.expect(Expect::get(path(1)), 200, pier());
    page(&world, 0, &[listed(1, "Pier", "pier")], 1, None);
    assert_eq!(data(&run(&world, &["get", &id])), pier());
    world.done();
}

// Secrets.

/// All that can be in `configurations`, whatever the provider, with a word in each secret.
fn with_every_secret() -> Value {
    json!({
        "azure_entra_client_secret": "s3cret-entra-1", "aws_secret_access_key": "s3cret-aws-2",
        "oauth_client_secret": "s3cret-oauth-3",
        "vertex_service_account_json": {
            "type": "service_account", "private_key": "s3cret-pem-4", "note": ["s3cret-list-5"],
        },
        "custom_headers": {"X-Harbour": "s3cret-header-6"},
        "harbour_pass": "s3cret-unknown-7", "nested": {"deep": "s3cret-nested-8"},
        "azure_deployment_config": [{
            "alias": "small", "azure_api_version": "2026-01-01", "azure_deployment_name": "s1",
            "door": "s3cret-door-9",
        }],
        "custom_host": "https://ada:s3cret-host-10@models.example/v1",
        "oauth_token_endpoint": "https://login.example/token?api_key=s3cret-query-11",
        "azure_foundry_url": "https://ada:s3cret-foundry-12@foundry.example",
        "huggingface_base_url": "https://ada:s3cret-hub-13@hub.example",
        "amzn_sagemaker_harbour": "s3cret-new-14", "amzn_sagemaker_custom_attributes": "auth=s3cret-free-15",
        "amzn_sagemaker_session_id": "s3cret-session-16",
        "amzn_sagemaker_target_container_hostname": "https://ada:s3cret-container-17@box.example",
        "amzn_sagemaker_target_model": "small.tar.gz",
        "aws_region": "eu-west-1", "aws_auth_type": "accessKey",
    })
}

#[test]
fn no_secret_of_any_provider_is_shown() {
    let text = Value::from(with_every_secret().to_string());
    // The vendor's documents have an object, and the SDK a JSON text too.
    for configurations in [with_every_secret(), text, "s3cret-no-json".into()] {
        let world = world(3);
        let item = whole(configurations.clone());
        let mut in_list = listed(1, "Pier", "pier");
        in_list["configurations"] = configurations.clone();
        page(&world, 0, &[in_list], 1, None);
        let list = run(&world, &["list"]);
        data(&list);
        found(&world, &item);
        let get = run(&world, &["get", "Pier"]);
        let shown = data(&get);
        found(&world, &item);
        let export = run(&world, &["export", "Pier"]);
        assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
        for run in [&list, &get, &export] {
            assert!(
                !run.stdout_text().contains("s3cret"),
                "{}",
                run.stdout_text()
            );
            assert!(
                !run.stderr_text().contains("s3cret"),
                "{}",
                run.stderr_text()
            );
        }
        assert!(!traced(&world).contains("s3cret"));
        assert_eq!(shown["masked_key"], "zq*****7f");
        if configurations != "s3cret-no-json" {
            let shown = &shown["configurations"];
            assert_eq!(shown["aws_region"], "eu-west-1");
            assert_eq!(shown["amzn_sagemaker_target_model"], "small.tar.gz");
            assert_eq!(shown["amzn_sagemaker_harbour"], "[redacted]");
            assert_eq!(shown["azure_deployment_config"][0]["alias"], "small");
            let account = json!({
                "type": "[redacted]", "private_key": "[redacted]", "note": "[redacted]",
            });
            assert_eq!(shown["vertex_service_account_json"], account);
        }
        world.done();
    }
}

#[test]
fn the_names_in_a_vault_are_shown() {
    let world = world(1);
    let mappings = json!([{
        "target_field": "key", "secret_reference_id": "vault-1", "secret_key": "harbour/pier",
        "value_format": "string",
    }]);
    let item = with(pier(), "secret_mappings", mappings.clone());
    found(&world, &item);
    let shown = data(&run(&world, &["get", "Pier"]));
    assert_eq!(shown["secret_mappings"], mappings);
    world.done();
}

// Create.

const NEW: [&str; 7] = [
    "create",
    "--name",
    "Pier",
    "--slug",
    "pier",
    "--ai-provider",
    "lumen",
];

fn new_body(world: &World) -> Value {
    json!({
        "name": "Pier", "slug": "pier", "ai_provider_id": LUMEN, "key": "s3cret-key-1",
        "organisation_id": world.tenant.tsg_id, "create_default_provider": false,
    })
}

#[test]
fn an_integration_is_created_with_a_key_from_standard_input() {
    let world = world(1);
    providers(&world);
    let receipt = json!({"id": uuid(1), "slug": "pier"});
    world.expect(Expect::post(PATH).json(new_body(&world)), 200, receipt);
    world.expect(Expect::get(path(1)), 200, pier());
    let run = run_with(
        &world,
        &[&NEW[..], &["--key-stdin"]].concat(),
        "s3cret-key-1\n",
    );
    assert_eq!(data(&run), pier());
    assert!(run.stderr_text().contains("created the integration Pier"));
    assert!(!traced(&world).contains("s3cret"));
    world.done();
}

#[test]
fn a_dry_run_shows_the_body_without_the_key() {
    let world = world(1);
    providers(&world);
    let words = [
        &NEW[..],
        &[
            "--key-stdin",
            "--dry-run",
            "--create-default-provider",
            "true",
        ],
    ]
    .concat();
    let run = run_with(&world, &words, "s3cret-key-1\n");
    let mut body = new_body(&world);
    body["key"] = "[redacted]".into();
    body["create_default_provider"] = true.into();
    assert_eq!(data(&run), body);
    assert!(!run.stderr_text().contains("s3cret"));
    world.done();
}

/// The service never says whether it made a default provider, or with which slug.
#[test]
fn what_the_service_never_returns_is_no_difference() {
    let world = world(1);
    providers(&world);
    world.expect(Expect::post(PATH).any_body(), 200, json!({"id": uuid(1)}));
    world.expect(Expect::get(path(1)), 200, pier());
    let words = [
        &NEW[..],
        &[
            "--create-default-provider",
            "true",
            "--default-provider-slug",
            "jetty",
        ],
    ]
    .concat();
    assert_eq!(data(&run(&world, &words)), pier());
    world.done();
}

/// As the vendor's documents have them.
fn with_defaults(mut item: Value) -> Value {
    item["configurations"]["is_key_required"] = true.into();
    item["configurations"]["provider_auth_type"] = "apiKey".into();
    item
}

#[test]
fn defaults_that_the_service_adds_to_a_new_integration_are_no_difference() {
    let world = world(1);
    let file = json!({
        "name": "Pier", "slug": "pier", "ai_provider_id": LUMEN, "tags": {},
        "configurations": {"openai_project": "tide"},
    });
    providers(&world);
    world.expect(Expect::post(PATH).any_body(), 200, json!({"id": uuid(1)}));
    let made = with_defaults(with(pier(), "tags", json!({})));
    world.expect(Expect::get(path(1)), 200, made.clone());
    let words = ["create", "--file", "-"];
    let run = run_with(&world, &words, &file.to_string());
    assert_eq!(data(&run)["configurations"], made["configurations"]);
    world.done();
}

#[test]
fn an_import_goes_on_after_a_new_integration_with_defaults() {
    let world = world(1);
    let new = |number: usize, name: &str, slug: &str| {
        let mut item = with(pier(), "id", uuid(number).into());
        item["name"] = name.into();
        item["slug"] = slug.into();
        item
    };
    let both = [new(1, "Pier", "pier"), new(2, "Mole", "mole")];
    page(&world, 0, &[], 0, None);
    for (number, item) in (1..).zip(&both) {
        providers(&world);
        let created = Expect::post(PATH).any_body();
        world.expect(created, 200, json!({"id": uuid(number)}));
        let made = with_defaults(item.clone());
        world.expect(Expect::get(path(number)), 200, made);
    }
    let file = Value::from(both.to_vec()).to_string();
    let report = data(&run_with(&world, &["import", "--file", "-"], &file));
    assert_eq!(report[0]["result"], "created");
    assert_eq!(report[1]["result"], "created");
    world.done();
}

#[test]
fn a_provider_is_named_by_its_slug_name_or_id() {
    let world = world(4);
    let id = LUMEN.to_uppercase();
    for word in ["lumen", "Lumen", LUMEN, &id] {
        providers(&world);
        let words = [
            "create",
            "--name",
            "Pier",
            "--slug",
            "pier",
            "--ai-provider",
            word,
            "--dry-run",
        ];
        let body = data(&run(&world, &words));
        assert_eq!(body["ai_provider_id"], LUMEN, "{word}");
    }
    world.done();
}

#[test]
fn a_provider_that_is_not_clear_is_refused_before_anything_is_written() {
    let two = json!([
        provider(LUMEN, "Lumen", "basalt"),
        provider(BASALT, "basalt", "stone")
    ]);
    let like_an_id = json!([
        provider(LUMEN, "Lumen", "lumen"),
        provider(BASALT, LUMEN, "stone")
    ]);
    for (catalogue, word, why) in [
        (two.clone(), "basalt", "2 items match"),
        (two.clone(), "BASALT", "there is no AI provider"),
        (two, "slate", "there is no AI provider"),
        (like_an_id, LUMEN, "2 items match"),
    ] {
        for more in [&[][..], &["--dry-run"]] {
            let world = world(1);
            catalog(&world, catalogue.clone());
            let words = [
                "create",
                "--name",
                "Pier",
                "--slug",
                "pier",
                "--ai-provider",
                word,
            ];
            let error = failure(&run(&world, &[&words, more].concat()), 1);
            assert!(error.contains("`--ai-provider`"), "{error}");
            assert!(error.contains(why), "{error}");
            world.done();
        }
    }
}

/// The service gives one code for three causes.
#[test]
fn a_refused_host_names_the_three_causes_for_a_new_integration_and_a_change() {
    let causes = ["egress-allowlist", "no credential", "cannot be resolved"];
    let refused = json!({"success": false, "data": {"message": "no", "errorCode": "AB01"}});
    let world = world(3);
    providers(&world);
    world.expect(Expect::post(PATH).any_body(), 400, refused.clone());
    let error = failure(&run(&world, &NEW), 1);
    assert!(causes.iter().all(|cause| error.contains(cause)), "{error}");

    found(&world, &pier());
    world.expect(Expect::put(path(1)).any_body(), 400, refused);
    let error = failure(&run(&world, &["update", "Pier", "--description", "x"]), 1);
    assert!(causes.iter().all(|cause| error.contains(cause)), "{error}");

    providers(&world);
    let other = json!({"success": false, "data": {"message": "no", "errorCode": "AB02"}});
    world.expect(Expect::post(PATH).any_body(), 400, other);
    let error = failure(&run(&world, &NEW), 1);
    assert!(!causes.iter().any(|cause| error.contains(cause)), "{error}");
    world.done();
}

#[test]
fn a_lost_answer_to_create_is_not_followed_by_another_request() {
    let world = world(1);
    providers(&world);
    world.expect(Expect::post(PATH).any_body(), 500, json!({}));
    let error = failure(&run(&world, &NEW), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

/// A visible flag value would be in the history of the shell and in the list of processes.
#[test]
fn a_key_is_no_flag_value() {
    let world = world(0);
    for words in [
        &[&NEW[..], &["--key", "s3cret-typed"]].concat()[..],
        &["update", "Pier", "--key", "s3cret-typed"],
    ] {
        let error = failure(&run(&world, words), 2);
        assert!(!error.contains("s3cret"), "{error}");
        assert!(error.contains("--key-file"), "{error}");
    }
    world.done();
}

// Changes.

/// A real service kept the key, and `scm` still looks.
const IS_COMPARED: &str = "looks at `masked_key` before and after";

/// Nobody says whether the service keeps the rest of what a change leaves out.
#[test]
fn a_change_sends_what_it_does_not_name_but_no_key() {
    let world = world(1);
    found(&world, &pier());
    world.expect(Expect::put(path(1)).json(sent("Tugs")), 200, json!({}));
    let after = with(pier(), "description", "Tugs".into());
    world.expect(Expect::get(path(1)), 200, after.clone());
    let run = run(&world, &["update", "pier", "--description", "Tugs"]);
    assert_eq!(data(&run), after);
    assert!(
        run.stderr_text().contains(IS_COMPARED),
        "{}",
        run.stderr_text()
    );
    world.done();
}

/// The service may add fields to a mapping, and takes none of them back.
#[test]
fn a_change_sends_the_prices_and_the_names_in_a_vault() {
    let world = world(1);
    let prices = json!({"multiplier": {"default": 1.5}});
    let mapping =
        json!({"target_field": "key", "secret_reference_id": "vault-1", "secret_key": "pier"});
    let item = with(pier(), "pricing_adjustments", prices.clone());
    let mut as_read = mapping.clone();
    as_read["id"] = uuid(7).into();
    let item = with(item, "secret_mappings", json!([as_read]));
    found(&world, &item);
    let mut body = sent("Tugs");
    body["pricing_adjustments"] = prices;
    body["secret_mappings"] = json!([mapping]);
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = with(item, "description", "Tugs".into());
    world.expect(Expect::get(path(1)), 200, after.clone());
    let run = run(&world, &["update", "Pier", "--description", "Tugs"]);
    assert_eq!(data(&run), after);
    world.done();
}

/// The service takes no null there.
#[test]
fn null_in_a_file_removes_the_description() {
    let world = world(1);
    found(&world, &pier());
    world.expect(Expect::put(path(1)).json(sent("")), 200, json!({}));
    let after = with(pier(), "description", Value::Null);
    world.expect(Expect::get(path(1)), 200, after.clone());
    let file = json!({"description": null}).to_string();
    let run = run_with(&world, &["update", "Pier", "--file", "-"], &file);
    assert_eq!(data(&run), after);
    world.done();
}

#[test]
fn null_takes_away_one_tag_or_all_of_them() {
    let two = with(pier(), "tags", json!({"team": "quay", "stage": "lab"}));
    for (file, tags, answers) in [
        (
            json!({"tags": {"team": null, "crew": "a"}}),
            json!({"stage": "lab", "crew": "a"}),
            vec![json!({"stage": "lab", "crew": "a"})],
        ),
        // The service may say in two ways that there are none.
        (
            json!({"tags": null}),
            Value::Null,
            vec![Value::Null, json!({})],
        ),
        (
            json!({"tags": {"team": null, "stage": null}}),
            Value::Null,
            vec![Value::Null, json!({})],
        ),
    ] {
        for answer in answers {
            let world = world(1);
            found(&world, &two);
            let body = with(sent("For the harbour"), "tags", tags.clone());
            world.expect(Expect::put(path(1)).json(body), 200, json!({}));
            world.expect(Expect::get(path(1)), 200, with(pier(), "tags", answer));
            let words = ["update", "Pier", "--file", "-"];
            let run = run_with(&world, &words, &file.to_string());
            assert_eq!(data(&run)["tags"], tags, "{file}");
            world.done();
        }
    }
    // What a file leaves out stays, and what is not there cannot go.
    for file in [json!({"tags": {}}), json!({"tags": {"mole": null}})] {
        let world = world(1);
        found(&world, &two);
        let words = ["update", "Pier", "--file", "-"];
        let run = run_with(&world, &words, &file.to_string());
        assert_eq!(data(&run)["tags"], two["tags"]);
        assert!(run.stderr_text().contains("nothing changed"));
        world.done();
    }
}

#[test]
fn a_tag_that_stays_although_it_was_taken_away_is_an_error() {
    let world = world(1);
    found(&world, &pier());
    world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
    world.expect(Expect::get(path(1)), 200, pier());
    let file = json!({"tags": {"team": null}}).to_string();
    let error = failure(
        &run_with(&world, &["update", "Pier", "--file", "-"], &file),
        1,
    );
    assert!(
        error.contains("`tags` is not what was asked for"),
        "{error}"
    );
    world.done();
}

#[test]
fn the_help_of_update_says_what_becomes_of_the_key() {
    let world = world(0);
    let args = ["airs", "gateway", "integrations", "update", "--help"];
    let run = done(world.runner(&args).run());
    let help = run
        .stdout_text()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(help.contains(IS_COMPARED), "{help}");
    world.done();
}

/// The one sign that the key is still there.
#[test]
fn a_change_after_which_the_key_is_gone_or_another_is_an_error() {
    for masked in [Value::Null, "".into(), "aa*****00".into()] {
        let world = world(1);
        found(&world, &pier());
        world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
        let after = with(pier(), "description", "Tugs".into());
        world.expect(Expect::get(path(1)), 200, with(after, "masked_key", masked));
        let error = failure(
            &run(&world, &["update", "Pier", "--description", "Tugs"]),
            1,
        );
        assert!(
            error.contains("the service changed the integration Pier"),
            "{error}"
        );
        assert!(error.contains("`key`"), "{error}");
        world.done();
    }
}

#[test]
fn a_key_that_is_given_replaces_the_old_one() {
    let world = world(2);
    let mut body = sent("For the harbour");
    body["key"] = "s3cret-key-2".into();
    found(&world, &pier());
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = with(pier(), "masked_key", "aa*****00".into());
    world.expect(Expect::get(path(1)), 200, after.clone());
    let words = ["update", "Pier", "--key-stdin"];
    let done = run_with(&world, &words, "s3cret-key-2");
    assert_eq!(data(&done), after);

    found(&world, &pier());
    let dry = run_with(
        &world,
        &[&words[..], &["--dry-run"]].concat(),
        "s3cret-key-2",
    );
    assert_eq!(data(&dry)["key"], "[redacted]");
    for run in [done, dry] {
        assert!(!run.stderr_text().contains("s3cret"));
    }
    assert!(!traced(&world).contains("s3cret"));
    world.done();
}

/// A secret that the service shows goes back as it is.
#[test]
fn a_secret_that_was_read_is_sent_back() {
    let world = world(1);
    let secrets = with_every_secret();
    found(&world, &whole(secrets.clone()));
    let mut body = sent("Tugs");
    body["configurations"] = secrets.clone();
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = with(whole(secrets), "description", "Tugs".into());
    world.expect(Expect::get(path(1)), 200, after);
    let run = run(&world, &["update", "Pier", "--description", "Tugs"]);
    data(&run);
    assert!(!run.stdout_text().contains("s3cret"));
    assert!(!run.stderr_text().contains("s3cret"));
    world.done();
}

/// Whatever the change names: the rest goes with it, and a mask would take the place of the secret.
#[test]
fn a_change_that_could_erase_a_secret_is_refused() {
    let cases = [
        (
            json!({"aws_secret_access_key": "ab****yz"}),
            "configurations.aws_secret_access_key",
        ),
        (
            json!({"custom_headers": {"X-Harbour": "********"}}),
            "configurations.custom_headers",
        ),
        (
            json!({"vertex_service_account_json": "********"}),
            "configurations.vertex_service_account_json",
        ),
        // A header without its value.
        (
            json!({"custom_headers": {"X-Harbour": ""}}),
            "configurations.custom_headers.X-Harbour",
        ),
        (
            json!({"custom_headers": {"X-Harbour": null}}),
            "configurations.custom_headers.X-Harbour",
        ),
        (
            json!({"vertex_service_account_json": {"private_key": "*****"}}),
            "configurations",
        ),
        (json!({"harbour_pass": "*****"}), "configurations"),
        (
            json!({"custom_host": "https://ada:*****@models.example"}),
            "configurations.custom_host",
        ),
        // The service says how it signs in, and does not show with what.
        (
            json!({"aws_auth_type": "accessKey", "aws_access_key_id": "AKHARBOUR", "aws_region": "eu-west-1"}),
            "configurations.aws_secret_access_key",
        ),
        (
            json!({"aws_auth_type": "accessKey", "aws_secret_access_key": null}),
            "configurations.aws_secret_access_key",
        ),
        (
            json!({"azure_auth_mode": "entra"}),
            "configurations.azure_entra_client_secret",
        ),
        (
            json!({"vertex_auth_type": "serviceAccount"}),
            "configurations.vertex_service_account_json",
        ),
        (
            json!({"provider_auth_type": "oauthClientCredentials"}),
            "configurations.oauth_client_secret",
        ),
        (
            json!({"provider_auth_type": "wif", "oauth_client_id": "c1"}),
            "configurations.oauth_client_secret",
        ),
        // Only the ID that belongs to the secret says so.
        (
            json!({"oauth_client_id": "c1"}),
            "configurations.oauth_client_secret",
        ),
        (
            json!({"aws_access_key_id": "AKHARBOUR", "aws_region": "eu-west-1"}),
            "configurations.aws_secret_access_key",
        ),
        (
            json!({"azure_entra_client_id": "c1"}),
            "configurations.azure_entra_client_secret",
        ),
    ];
    for (configurations, field) in cases {
        for more in [&[][..], &["--dry-run"]] {
            let world = world(1);
            found(&world, &whole(configurations.clone()));
            let words = [&["update", "Pier", "--description", "Tugs"], more].concat();
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains(field), "{configurations}: {error}");
            // Another ID would need its secret too, and so does this one after another way to sign in.
            if configurations.to_string().contains("_id\"") {
                assert!(!error.contains("another `"), "{error}");
            }
            assert!(error.contains("--file"), "{error}");
            world.done();
        }
    }
}

#[test]
fn a_file_that_has_the_secret_makes_the_change_possible() {
    for (read, given) in [
        (
            json!({"aws_auth_type": "accessKey", "aws_secret_access_key": "ab****yz"}),
            json!({"aws_secret_access_key": "s3cret-aws-2"}),
        ),
        (
            json!({"aws_auth_type": "accessKey"}),
            json!({"aws_secret_access_key": "s3cret-aws-2"}),
        ),
        // The user knows that there is none.
        (
            json!({"provider_auth_type": "apiKey", "oauth_client_id": "c1"}),
            json!({"oauth_client_secret": null}),
        ),
        // Another way to sign in, which has no secret.
        (
            json!({"aws_auth_type": "accessKey", "aws_secret_access_key": "ab****yz"}),
            json!({"aws_auth_type": "assumedRole", "aws_secret_access_key": null}),
        ),
        (
            json!({"provider_auth_type": "wif", "oauth_client_id": "c1"}),
            json!({"provider_auth_type": "apiKey", "oauth_client_id": null}),
        ),
    ] {
        let world = world(1);
        found(&world, &whole(read.clone()));
        let mut body = sent("For the harbour");
        body["configurations"] = read.clone();
        for (name, value) in given.as_object().unwrap() {
            body["configurations"][name] = value.clone();
        }
        world.expect(Expect::put(path(1)).json(body.clone()), 200, json!({}));
        let after = with(pier(), "configurations", body["configurations"].clone());
        world.expect(Expect::get(path(1)), 200, after);
        let file = json!({"configurations": given}).to_string();
        let run = run_with(&world, &["update", "Pier", "--file", "-"], &file);
        data(&run);
        assert!(!run.stdout_text().contains("s3cret"));
        assert!(!run.stderr_text().contains("s3cret"));
        world.done();
    }
}

/// The service can show null or an empty text itself, which does not say so. A file does.
#[test]
fn null_in_a_file_says_that_there_is_no_secret() {
    let read = json!({
        "oauth_client_id": "c1", "oauth_client_secret": null, "custom_headers": {"X-Harbour": ""},
    });
    let given = json!({"oauth_client_secret": null, "custom_headers": {"X-Harbour": null}});
    let world = world(1);
    found(&world, &whole(read.clone()));
    let mut body = sent("Tugs");
    body["configurations"] = read.clone();
    body["configurations"]["custom_headers"] = given["custom_headers"].clone();
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = with(whole(read), "description", "Tugs".into());
    world.expect(Expect::get(path(1)), 200, after);
    let file = json!({"description": "Tugs", "configurations": given}).to_string();
    data(&run_with(&world, &["update", "Pier", "--file", "-"], &file));
    world.done();
}

/// Then the secret is in a vault, and there is none that a change could lose.
#[test]
fn a_secret_from_a_vault_is_not_missing() {
    let world = world(1);
    let mappings =
        json!([{"target_field": "aws_secret_access_key", "secret_reference_id": "vault-1"}]);
    let item = whole(json!({"aws_auth_type": "accessKey"}));
    let item = with(item, "secret_mappings", mappings.clone());
    found(&world, &item);
    let run = run(
        &world,
        &["update", "Pier", "--description", "Tugs", "--dry-run"],
    );
    assert_eq!(data(&run)["secret_mappings"], mappings);
    world.done();
}

#[test]
fn a_field_that_was_not_named_and_changed_is_an_error() {
    for (field, value) in [
        ("tags", json!({})),
        ("configurations", json!({})),
        ("name", "Mole".into()),
    ] {
        let world = world(1);
        found(&world, &pier());
        world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
        let after = with(pier(), "description", "Tugs".into());
        world.expect(Expect::get(path(1)), 200, with(after, field, value));
        let error = failure(
            &run(&world, &["update", "Pier", "--description", "Tugs"]),
            1,
        );
        assert!(
            error.contains(&format!("`{field}` is not what it was")),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn what_only_create_can_set_is_no_change() {
    for (field, value) in [
        ("slug", json!("mole")),
        ("ai_provider_id", json!(BASALT)),
        ("workspace_id", json!(LAB)),
    ] {
        let world = world(1);
        found(&world, &pier());
        let file = json!({field: value, "description": "Tugs"}).to_string();
        let error = failure(
            &run_with(&world, &["update", "Pier", "--file", "-"], &file),
            1,
        );
        assert!(error.contains(&format!("`{field}`")), "{error}");
        assert!(error.contains("only `create` can set it"), "{error}");
        world.done();
    }
}

// Export and import.

#[test]
fn an_export_comes_back_unchanged_or_asks_for_its_secrets() {
    let world = world(4);
    found(&world, &pier());
    let file = run(&world, &["export"]).stdout_text().into_owned();
    found(&world, &pier());
    let report = data(&run_with(&world, &["import", "--file", "-"], &file));
    assert_eq!(report[0]["result"], "unchanged");

    let secret =
        whole(json!({"aws_secret_access_key": "s3cret-aws-2", "aws_auth_type": "accessKey"}));
    found(&world, &secret);
    let run_export = run(&world, &["export"]);
    let file = run_export.stdout_text().into_owned();
    assert!(!file.contains("s3cret"));
    assert!(
        run_export.stderr_text().contains("`key`"),
        "{}",
        run_export.stderr_text()
    );
    let error = failure(&run_with(&world, &["import", "--file", "-"], &file), 1);
    assert!(
        error.contains("`configurations.aws_secret_access_key`"),
        "{error}"
    );
    // With the secret in it again, it is what the service has.
    found(&world, &secret);
    let file = file.replace("[redacted]", "s3cret-aws-2");
    let run = run_with(&world, &["import", "--file", "-"], &file);
    assert_eq!(data(&run)[0]["result"], "unchanged");
    world.done();
}

/// The IDs in the file are those of the tenant that it came from.
#[test]
fn an_import_into_another_tenant_needs_its_own_provider() {
    let file = json!([with(pier(), "key", "s3cret-key-1".into())]).to_string();
    let world = world(2);
    page(&world, 0, &[], 0, None);
    catalog(&world, json!([provider(BASALT, "Lumen", "lumen")]));
    let run = run_with(&world, &["import", "--file", "-"], &file);
    assert_eq!(run.code(), Some(1));
    let report = run.stdout_text();
    assert!(report.contains("`ai_provider_id`"), "{report}");
    assert!(report.contains("there is no AI provider"), "{report}");

    page(&world, 0, &[], 0, None);
    providers(&world);
    let body = json!({
        "name": "Pier", "slug": "pier", "ai_provider_id": LUMEN, "key": "s3cret-key-1",
        "organisation_id": world.tenant.tsg_id, "create_default_provider": false,
        "description": "For the harbour", "tags": {"team": "quay"}, "secret_mappings": [],
        "configurations": {"openai_project": "tide"},
    });
    world.expect(Expect::post(PATH).json(body), 200, json!({"id": uuid(1)}));
    world.expect(Expect::get(path(1)), 200, pier());
    let run = run_with(&world, &["import", "--file", "-"], &file);
    assert_eq!(data(&run)[0]["result"], "created");
    assert!(!run.stdout_text().contains("s3cret"));
    world.done();
}

/// Such a file would make a new integration once and then never fit again.
#[test]
fn a_file_has_the_id_of_the_provider() {
    let world = world(0);
    let file = json!({"name": "Pier", "slug": "pier", "ai_provider_id": "lumen"}).to_string();
    let error = failure(&run_with(&world, &["create", "--file", "-"], &file), 1);
    assert!(error.contains("`ai_provider_id` must be the ID"), "{error}");
    world.done();
}

#[test]
fn a_mask_in_a_file_is_refused() {
    let world = world(0);
    for item in [
        with(pier(), "key", "zq*****7f".into()),
        whole(json!({"aws_secret_access_key": "ab****yz"})),
    ] {
        let error = failure(
            &run_with(
                &world,
                &["import", "--file", "-"],
                &json!([item]).to_string(),
            ),
            1,
        );
        assert!(error.contains("mask"), "{error}");
    }
    world.done();
}

// Delete.

#[test]
fn a_deletion_names_the_tenant_and_warns() {
    let world = world(3);
    page(&world, 0, &[listed(1, "Pier", "pier")], 1, None);
    let dry = run(&world, &["delete", "pier", "--dry-run"]);
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    for word in ["provider", "config"] {
        assert!(dry.stderr_text().contains(word), "{}", dry.stderr_text());
    }
    page(&world, 0, &[listed(1, "Pier", "pier")], 1, None);
    let delete = Expect::delete(path(1)).query("organisation_id", &*world.tenant.tsg_id);
    world.expect(delete, 200, json!({}));
    let done = run(&world, &["delete", "pier", "--force"]);
    assert_eq!(done.code(), Some(0), "{}", done.stderr_text());
    world.done();
}

/// The service leaves out what nobody set, and the SDK insists on some of it. So there is a second request.
#[test]
fn an_integration_without_what_nobody_set_is_read_too() {
    let bare = |mut item: Value| {
        for name in ["description", "workspace_id", "tags", "secret_mappings"] {
            item.as_object_mut().unwrap().remove(name);
        }
        item
    };
    let world = world(1);
    let item = bare(pier());
    let listed = bare(listed(1, "Pier", "pier"));
    for _ in 0..2 {
        page(&world, 0, std::slice::from_ref(&listed), 1, Some(false));
    }
    for _ in 0..2 {
        world.expect(Expect::get(path(1)), 200, item.clone());
    }
    let body =
        json!({"name": "Pier", "description": "x", "configurations": {"openai_project": "tide"}});
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = with(item, "description", "x".into());
    for _ in 0..2 {
        world.expect(Expect::get(path(1)), 200, after.clone());
    }
    let run = run(&world, &["update", "Pier", "--description", "x"]);
    assert_eq!(data(&run)["description"], "x");
    world.done();
}

#[test]
fn the_second_request_for_a_list_has_the_same_filters() {
    let world = world(2);
    let mut item = listed(1, "Pier", "pier");
    item.as_object_mut().unwrap().remove("description");
    for _ in 0..2 {
        let filtered = at_page(&world, 0)
            .query("tags", r#"{"team":"quay"}"#)
            .query("type", "workspace")
            .query("workspace_id", LAB);
        let answer = json!({"object": "list", "total": 1, "data": [item]});
        world.expect(filtered, 200, answer);
    }
    let words = ["list", "--all", "--tag", "team=quay", "--type", "workspace"];
    let run = run(&world, &[&words[..], &["--in-workspace", LAB]].concat());
    assert_eq!(data(&run), json!([item]));
    // A list that does not say how long it is stays one that nobody can trust.
    for _ in 0..2 {
        world.expect(
            at_page(&world, 0),
            200,
            json!({"object": "list", "data": [item]}),
        );
    }
    let error = failure(&self::run(&world, &["list", "--all"]), 1);
    assert!(error.contains("does not understand"), "{error}");
    assert!(error.contains("` is missing or not"), "{error}");
    world.done();
}
