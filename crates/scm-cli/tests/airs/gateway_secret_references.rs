//! `scm airs gateway secret-references`: the names of secrets in AWS, Azure or HashiCorp Vault.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, traced};

const PATH: &str = "/ai_gw/admin/v2/secret-references";
const LAB: &str = "5e000000-0000-4000-8000-00000000000a";
const QUAY: &str = "5e000000-0000-4000-8000-00000000000b";
/// It has the region and what looks like a key in it, and is a name all the same.
const PLACE: &str = "eu-harbour-7/cranes/k7Qz9LmX2pR4vT8w";

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn path(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

fn listed(number: usize, name: &str, slug: &str) -> Value {
    json!({
        "id": uuid(number), "name": name, "slug": slug, "manager_type": "aws_sm", "status": "ACTIVE",
        "created_at": "2026-12-01 10:00:00", "last_updated_at": "2026-12-01 10:00:00",
        "object": "secret-reference",
    })
}

/// As `get` returns it, with these settings for signing in.
fn whole(auth_config: Value) -> Value {
    let mut item = listed(1, "Crane keys", "crane-keys");
    let more = json!({
        "organisation_id": "1234567890", "description": "Keys of the cranes", "auth_config": auth_config,
        "secret_path": PLACE, "secret_key": "openai_api_key", "allow_all_workspaces": true,
        "tags": {"team": "quay"}, "created_by": "ada",
    });
    for (name, value) in more.as_object().into_iter().flatten() {
        item[name] = value.clone();
    }
    item
}

/// One whose sign-in has nothing that a read would hide.
fn role() -> Value {
    whole(json!({
        "aws_auth_type": "assumedRole", "aws_role_arn": "arn:aws:iam::12:role/s3cret-role",
        "aws_region": "eu-harbour-7",
    }))
}

/// One with a key, as a real tenant shows it.
fn masked() -> Value {
    whole(json!({
        "aws_auth_type": "accessKey", "aws_region": "eu-harbour-7",
        "masked_aws_access_key_id": "s3cr****", "masked_aws_secret_access_key": "[REDACTED]",
    }))
}

fn with(mut item: Value, field: &str, value: Value) -> Value {
    item[field] = value;
    item
}

fn without(mut item: Value, gone: &[&str]) -> Value {
    if let Some(fields) = item.as_object_mut() {
        fields.retain(|name, _| !gone.contains(&name.as_str()));
    }
    item
}

/// As `scm` shows it.
fn shown(item: Value) -> Value {
    with(item, "auth_config", "[redacted]".into())
}

/// Only `apps`: a request to another endpoint would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn at_page(number: usize) -> Expect {
    Expect::get(PATH)
        .query("current_page", number.to_string())
        .query("page_size", "100")
}

fn page(world: &World, number: usize, items: &[Value], total: Option<usize>) {
    let mut answer = json!({"object": "list", "data": items});
    if let Some(total) = total {
        answer["total"] = total.into();
    }
    world.expect(at_page(number), 200, answer);
}

fn searched(world: &World) {
    page(world, 0, &[listed(1, "Crane keys", "crane-keys")], Some(1));
}

fn found(world: &World, item: &Value) {
    searched(world);
    world.expect(Expect::get(path(1)), 200, item.clone());
}

/// Runs `scm airs gateway secret-references <words>`, with a trace, which must not have a secret either.
#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    let args = ["airs", "gateway", "secret-references", "--debug"];
    let args = [&args[..], &["--output", "json"], words].concat();
    let run = done(world.runner(&args).stdin(stdin).run());
    for text in [run.stdout_text(), run.stderr_text()] {
        assert!(!text.contains("s3cr"), "{text}");
    }
    assert!(!traced(world).contains("s3cr"));
    run
}

#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, words, "")
}

#[track_caller]
fn run_from(world: &World, words: &[&str], file: &Value) -> Run {
    let words = [words, &["--file", "-"]].concat();
    run_with(world, &words, &file.to_string())
}

/// What a change of `item` sends if it changes nothing: all that the service takes.
fn sent(item: &Value) -> Value {
    let read_only = [
        "id",
        "slug",
        "manager_type",
        "status",
        "created_at",
        "last_updated_at",
        "object",
        "organisation_id",
        "created_by",
    ];
    without(item.clone(), &read_only)
}

const TUGS: [&str; 4] = ["update", "Crane keys", "--description", "Tugs"];

fn tugs(item: &Value) -> Value {
    with(item.clone(), "description", "Tugs".into())
}

// Lists.

#[test]
fn a_list_is_read_from_page_zero_to_its_total() {
    let world = world(1);
    let both = [
        listed(1, "Crane keys", "crane-keys"),
        listed(2, "Lamp", "lamp"),
    ];
    page(&world, 0, &both[..1], Some(2));
    page(&world, 1, &both[1..], Some(2));
    assert_eq!(data(&run(&world, &["list", "--all"])), json!(both));
    world.done();
}

#[test]
fn a_list_that_is_cut_is_an_error_with_both_numbers() {
    let world = world(1);
    page(&world, 0, &[listed(1, "Crane keys", "crane-keys")], Some(3));
    page(&world, 1, &[], Some(3));
    let error = failure(&run(&world, &["list", "--all"]), 1);
    assert!(error.contains("(1 of 3)"), "{error}");
    world.done();
}

/// Other lists of the gateway had no total on a real tenant.
#[test]
fn a_list_without_a_total_ends_with_an_empty_page() {
    let world = world(1);
    let one = listed(1, "Crane keys", "crane-keys");
    page(&world, 0, std::slice::from_ref(&one), None);
    page(&world, 1, &[], None);
    assert_eq!(data(&run(&world, &["list", "--all"])), json!([one]));
    world.done();
}

#[test]
fn an_answer_without_a_list_is_an_error() {
    let world = world(1);
    world.expect(at_page(0), 200, json!({"object": "list", "total": 0}));
    failure(&run(&world, &["list", "--all"]), 1);
    world.done();
}

#[test]
fn a_list_can_be_filtered() {
    let world = world(1);
    let filtered = at_page(0)
        .query("manager_type", "hashicorp_vault")
        .query("tags", r#"{"team":"quay"}"#);
    let answer = json!({"object": "list", "total": 0, "data": []});
    world.expect(filtered, 200, answer);
    let words = ["list", "--all", "--manager-type", "hashicorp_vault"];
    let words = [&words[..], &["--tag", "team=quay"]].concat();
    assert_eq!(data(&run(&world, &words)), json!([]));
    world.done();
}

#[test]
fn one_is_found_by_its_name_slug_or_id() {
    let world = world(3);
    for word in ["Crane keys", "crane-keys"] {
        found(&world, &role());
        assert_eq!(data(&run(&world, &["get", word])), shown(role()));
    }
    world.expect(Expect::get(path(1)), 200, role());
    searched(&world);
    assert_eq!(data(&run(&world, &["get", &uuid(1)])), shown(role()));
    world.done();
}

#[test]
fn two_with_one_name_want_an_id() {
    let world = world(1);
    let both = [
        listed(1, "Crane keys", "crane-keys"),
        listed(2, "Crane keys", "crane-2"),
    ];
    page(&world, 0, &both, Some(2));
    let words = ["delete", "Crane keys", "--force"];
    let error = failure(&run(&world, &words), 1);
    assert!(
        error.contains(&uuid(1)) && error.contains(&uuid(2)),
        "{error}"
    );
    world.done();
}

// What is shown.

/// Every form that the vendor documents, with a word in each value that `run` looks for in all output.
fn forms() -> Vec<(&'static str, Value)> {
    let arn = "arn:aws:iam::12:role/s3cret-role";
    let url = "https://s3cret-vault.example";
    vec![
        (
            "aws_sm",
            json!({"aws_auth_type": "accessKey", "aws_access_key_id": "s3cret-id", "aws_secret_access_key": "s3cret-key", "aws_region": "eu-harbour-7"}),
        ),
        (
            "aws_sm",
            json!({"aws_auth_type": "assumedRole", "aws_role_arn": arn, "aws_external_id": "s3cret-ext", "aws_region": "eu-harbour-7"}),
        ),
        ("aws_sm", json!({"aws_auth_type": "serviceRole"})),
        (
            "azure_kv",
            json!({"azure_auth_mode": "entra", "azure_entra_tenant_id": "s3cret-tenant", "azure_entra_client_id": "s3cret-client", "azure_entra_client_secret": "s3cret-word", "azure_vault_url": url}),
        ),
        (
            "azure_kv",
            json!({"azure_auth_mode": "managed", "azure_managed_client_id": "s3cret-managed", "azure_vault_url": url}),
        ),
        (
            "azure_kv",
            json!({"azure_auth_mode": "default", "azure_vault_url": url}),
        ),
        (
            "hashicorp_vault",
            json!({"vault_auth_type": "token", "vault_addr": url, "vault_token": "s3cret-token", "vault_namespace": "s3cret-space"}),
        ),
        (
            "hashicorp_vault",
            json!({"vault_auth_type": "approle", "vault_addr": url, "vault_role_id": "s3cret-role", "vault_secret_id": "s3cret-sid"}),
        ),
        (
            "hashicorp_vault",
            json!({"vault_auth_type": "kubernetes", "vault_addr": url, "vault_role": "s3cret-pod"}),
        ),
    ]
}

#[test]
fn the_names_are_shown_and_exported_and_the_sign_in_is_not() {
    for (manager, auth_config) in forms() {
        let item = with(whole(auth_config), "manager_type", manager.into());
        let world = world(3);
        found(&world, &item);
        assert_eq!(
            data(&run(&world, &["get", "Crane keys"])),
            shown(item.clone())
        );
        found(&world, &item);
        let export = run(&world, &["export", "Crane keys"]);
        assert_eq!(data(&export), without(item.clone(), &["auth_config"]));
        assert!(export.stderr_text().contains("`auth_config`"));
        found(&world, &item);
        let args = ["airs", "gateway", "secret-references", "get", "Crane keys"];
        let pretty = done(world.runner(&args).run());
        let text = pretty.stdout_text();
        assert!(text.contains(PLACE), "{text}");
        assert!(text.contains("openai_api_key"), "{text}");
        assert!(
            !text.contains("s3cr") && !text.contains("AuthType"),
            "{text}"
        );
        world.done();
    }
}

/// The region and the kind of sign-in are words that other fields can have too.
#[test]
fn a_word_of_the_sign_in_is_not_hidden_elsewhere() {
    let auth_config = json!({
        "aws_auth_type": "accessKey", "aws_region": "eu-harbour-7", "aws_access_key_id": "s3cret-id",
        "aws_secret_access_key": "s3cret-key",
    });
    let item = with(
        whole(auth_config),
        "description",
        "accessKey of eu-harbour-7".into(),
    );
    let world = world(1);
    found(&world, &item);
    let get = data(&run(&world, &["get", "Crane keys"]));
    assert_eq!(get["description"], "accessKey of eu-harbour-7");
    world.done();
}

/// A real tenant had a secret in an object that no document has.
#[test]
fn a_field_that_scm_does_not_know_is_hidden_and_not_exported() {
    let item = with(role(), "resolver", json!({"value": "s3cret-raw"}));
    let item = with(item, "last_used_at", Value::Null);
    let world = world(2);
    found(&world, &item);
    let get = data(&run(&world, &["get", "Crane keys"]));
    assert_eq!(get["resolver"], "[redacted]");
    found(&world, &item);
    let export = data(&run(&world, &["export", "Crane keys"]));
    assert_eq!(export, without(role(), &["auth_config"]));
    world.done();
}

// Create.

fn new(manager: &str, auth_config: &Value) -> Value {
    json!({
        "name": "Crane keys", "slug": "crane-keys", "manager_type": manager, "auth_config": auth_config,
        "secret_path": PLACE, "secret_key": "openai_api_key",
    })
}

#[test]
fn every_form_of_signing_in_can_be_created() {
    for (manager, auth_config) in forms() {
        let world = world(1);
        let file = new(manager, &auth_config);
        let mut body = file.clone();
        body["organisation_id"] = (&*world.tenant.tsg_id).into();
        // The vendor's default, said aloud.
        body["allow_all_workspaces"] = true.into();
        let receipt = json!({"id": uuid(1), "slug": "crane-keys", "object": "secret-reference"});
        world.expect(Expect::post(PATH).json(body), 200, receipt);
        let after = with(whole(auth_config), "manager_type", manager.into());
        world.expect(Expect::get(path(1)), 200, after.clone());
        let run = run_from(&world, &["create"], &file);
        assert_eq!(data(&run), shown(after));
        world.done();
    }
}

/// The service shows masks under other names.
#[test]
fn a_new_one_whose_key_comes_back_as_a_mask_is_right() {
    let world = world(1);
    let (manager, auth_config) = forms().swap_remove(0);
    let receipt = json!({"id": uuid(1), "slug": "crane-keys", "object": "secret-reference"});
    world.expect(Expect::post(PATH).any_body(), 200, receipt);
    world.expect(Expect::get(path(1)), 200, masked());
    let run = run_from(&world, &["create"], &new(manager, &auth_config));
    assert_eq!(data(&run), shown(masked()));
    world.done();
}

/// Nobody knows which of the settings it shows.
#[test]
fn a_new_one_is_right_if_the_service_leaves_out_a_part_of_the_sign_in() {
    let world = world(1);
    let (manager, auth_config) = forms().swap_remove(0);
    let receipt = json!({"id": uuid(1), "slug": "crane-keys", "object": "secret-reference"});
    world.expect(Expect::post(PATH).any_body(), 200, receipt);
    let after = whole(json!({"aws_auth_type": "accessKey"}));
    world.expect(Expect::get(path(1)), 200, after.clone());
    let run = run_from(&world, &["create"], &new(manager, &auth_config));
    assert_eq!(data(&run), shown(after));
    world.done();
}

#[test]
fn a_new_one_needs_what_its_way_of_signing_in_needs() {
    let auth = |auth_config: Value| new("aws_sm", &auth_config);
    let key =
        json!({"aws_auth_type": "accessKey", "aws_access_key_id": "s3cret-id", "aws_region": "eu"});
    for (file, wanted) in [
        (auth(key), "`auth_config.aws_secret_access_key`"),
        (
            auth(json!({"aws_region": "eu"})),
            "`auth_config.aws_auth_type`",
        ),
        (
            auth(json!({"aws_auth_type": "wish"})),
            "`accessKey`, `assumedRole` or `serviceRole`",
        ),
        // That of another manager.
        (
            auth(json!({"vault_auth_type": "token"})),
            "`auth_config.aws_auth_type`",
        ),
        (auth("[redacted]".into()), "`auth_config` is `[redacted]`"),
        (
            auth(json!({"aws_auth_type": "serviceRole", "tide": "s3cret-x"})),
            "`auth_config",
        ),
        (without(auth(json!({})), &["auth_config"]), "`auth_config`"),
        (without(auth(json!({})), &["secret_path"]), "`secret_path`"),
        (
            without(auth(json!({})), &["manager_type"]),
            "`manager_type`",
        ),
        (
            with(auth(json!({})), "manager_type", "gcp".into()),
            "`manager_type`",
        ),
    ] {
        for more in [&["create"][..], &["create", "--dry-run"]] {
            // Some are noticed only after the login.
            let world = world(0);
            let error = failure(&run_from(&world, more, &file), 1);
            assert!(error.contains(wanted), "{wanted}: {error}");
            world.done();
        }
    }
}

#[test]
fn a_dry_run_sends_nothing_and_shows_no_secret() {
    for (manager, auth_config) in forms() {
        let world = world(0);
        let run = run_from(
            &world,
            &["create", "--dry-run"],
            &new(manager, &auth_config),
        );
        let item = data(&run);
        assert_eq!(item["auth_config"], "[redacted]");
        assert_eq!(item["secret_path"], PLACE);
        world.done();
    }
}

/// A file is the only way in, because the sign-in is a secret.
#[test]
fn create_takes_only_a_file() {
    let world = world(0);
    let args = ["airs", "gateway", "secret-references", "create"];
    let args = [&args[..], &["--name", "Crane keys"]].concat();
    let error = failure(&done(world.runner(&args).run()), 2);
    assert!(error.contains("unexpected argument"), "{error}");
    assert!(error.contains("--file <PATH>"), "{error}");
    world.done();
}

#[test]
fn a_new_one_for_some_workspaces_names_them() {
    let auth_config = json!({"aws_auth_type": "serviceRole"});
    let file = new("aws_sm", &auth_config);
    let limited = with(file.clone(), "allowed_workspaces", json!([LAB]));
    // The service need not show which.
    let after = with(whole(auth_config), "allow_all_workspaces", false.into());
    for file in [
        limited.clone(),
        with(limited.clone(), "allow_all_workspaces", false.into()),
    ] {
        let world = world(1);
        let mut body = with(limited.clone(), "allow_all_workspaces", false.into());
        body["organisation_id"] = (&*world.tenant.tsg_id).into();
        world.expect(Expect::post(PATH).json(body), 200, json!({"id": uuid(1)}));
        world.expect(Expect::get(path(1)), 200, after.clone());
        data(&run_from(&world, &["create"], &file));
        world.done();
    }
    // As an export from another tenant has it.
    let unnamed = with(file, "allow_all_workspaces", false.into());
    let both = with(limited, "allow_all_workspaces", true.into());
    for (file, wanted) in [(&unnamed, "`[]`"), (&both, "`allowed_workspaces`")] {
        let world = world(0);
        let error = failure(&run_from(&world, &["create"], file), 1);
        assert!(error.contains(wanted), "{error}");
        world.done();
    }
}

#[test]
fn a_lost_answer_to_create_is_not_followed_by_another_request() {
    let world = world(1);
    world.expect(Expect::post(PATH).any_body(), 500, json!({}));
    let file = new("aws_sm", &json!({"aws_auth_type": "serviceRole"}));
    let error = failure(&run_from(&world, &["create"], &file), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

#[test]
fn a_missing_grant_names_the_root_of_the_tenant() {
    let world = world(2);
    let refused = json!({"success": false, "data": {"message": "no", "errorCode": "AB03"}});
    // The SDK signs in again and tries once more.
    world.expect(at_page(0).times(2), 403, refused);
    let error = failure(&run(&world, &["list", "--all"]), 1);
    assert!(error.contains("tenant's root"), "{error}");
    world.done();
}

// Changes.

#[test]
fn a_change_sends_all_that_was_read() {
    let world = world(1);
    found(&world, &role());
    let body = sent(&tugs(&role()));
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    world.expect(Expect::get(path(1)), 200, tugs(&role()));
    let run = run(&world, &TUGS);
    assert_eq!(data(&run), shown(tugs(&role())));
    assert!(run.stderr_text().contains("not proven"));
    world.done();
}

/// The vendor's older documents have the values in the clear for some users.
#[test]
fn a_secret_that_was_read_goes_back() {
    for (manager, auth_config) in forms() {
        let item = with(whole(auth_config), "manager_type", manager.into());
        let world = world(1);
        found(&world, &item);
        world.expect(
            Expect::put(path(1)).json(sent(&tugs(&item))),
            200,
            json!({}),
        );
        world.expect(Expect::get(path(1)), 200, tugs(&item));
        data(&run(&world, &TUGS));
        world.done();
    }
}

#[test]
fn a_change_that_could_lose_the_sign_in_is_refused_with_a_way_out() {
    let bare = |gone: &str| {
        let auth = without(
            masked()["auth_config"].clone(),
            &["masked_aws_access_key_id"],
        );
        let auth = without(auth, &["masked_aws_secret_access_key", gone]);
        whole(auth)
    };
    let own_name = json!({
        "aws_auth_type": "accessKey", "aws_region": "eu", "aws_access_key_id": "s3cret-id",
        "aws_secret_access_key": "********",
    });
    for (item, wanted) in [
        (masked(), "`auth_config.aws_access_key_id`"),
        (masked(), "`auth_config.aws_secret_access_key`"),
        (whole(own_name), "`auth_config.aws_secret_access_key`"),
        // Without any sign but the way to sign in, and without even that.
        (bare(""), "`auth_config.aws_secret_access_key`"),
        (bare("aws_auth_type"), "`auth_config`"),
        (without(role(), &["auth_config"]), "`auth_config`"),
        // Optional, so nothing but the mask tells.
        (
            whole(json!({
                "aws_auth_type": "assumedRole", "aws_role_arn": "s3cret-arn", "aws_region": "eu",
                "masked_aws_external_id": "***",
            })),
            "`auth_config.aws_external_id`",
        ),
    ] {
        for more in [&[][..], &["--dry-run"]] {
            let world = world(1);
            found(&world, &item);
            let error = failure(&run(&world, &[&TUGS, more].concat()), 1);
            assert!(error.contains(wanted), "{wanted}: {error}");
            assert!(error.contains("`update --file`"), "{error}");
            world.done();
        }
    }
}

#[test]
fn a_file_with_the_secrets_is_the_way_out() {
    let keys = json!({"aws_access_key_id": "s3cret-id-2", "aws_secret_access_key": "s3cret-key-2"});
    for command in [&["update", "Crane keys"][..], &["import"]] {
        let world = world(1);
        found(&world, &masked());
        let mut file = json!({"description": "Tugs", "auth_config": keys});
        if command == ["import"] {
            file["name"] = "Crane keys".into();
        }
        // What the service shows besides goes with it, and no mask does.
        let mut auth = keys.clone();
        auth["aws_auth_type"] = "accessKey".into();
        auth["aws_region"] = "eu-harbour-7".into();
        let body = with(sent(&tugs(&masked())), "auth_config", auth);
        world.expect(Expect::put(path(1)).json(body), 200, json!({}));
        world.expect(Expect::get(path(1)), 200, tugs(&masked()));
        data(&run_from(&world, command, &file));
        world.done();
    }
}

#[test]
fn another_way_to_sign_in_takes_the_place_of_the_whole() {
    let role = role()["auth_config"].clone();
    let world = world(1);
    found(&world, &masked());
    let body = with(sent(&masked()), "auth_config", role.clone());
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    world.expect(
        Expect::get(path(1)),
        200,
        with(masked(), "auth_config", role.clone()),
    );
    data(&run_from(
        &world,
        &["update", "Crane keys"],
        &json!({"auth_config": role}),
    ));
    world.done();
    // The new one has to be whole.
    let world = self::world(1);
    found(&world, &masked());
    let file = json!({"auth_config": {"aws_auth_type": "assumedRole"}});
    let error = failure(&run_from(&world, &["update", "Crane keys"], &file), 1);
    assert!(error.contains("`auth_config.aws_role_arn`"), "{error}");
    world.done();
}

/// What the file has is at fault here, and not what the service shows.
#[test]
fn a_change_wants_a_sign_in_that_create_would_take() {
    let ways = "`auth_config.aws_auth_type` must be `accessKey`, `assumedRole` or `serviceRole`";
    let vault = json!({"vault_auth_type": "token", "vault_addr": "https://s3cret-vault.example", "vault_token": "s3cret-token"});
    let key = json!({"aws_auth_type": "accesskey", "aws_secret_access_key": "s3cret-key"});
    let undocumented = whole(json!({"aws_auth_type": "wish", "aws_region": "eu"}));
    let only_known = "`assumedRole` takes only `auth_config.aws_role_arn`, `auth_config.aws_region` and \
                      `auth_config.aws_external_id`";
    for (item, auth_config, wanted) in [
        (masked(), key, ways),
        (role(), json!({"aws_auth_type": "assumeRole"}), ways),
        (role(), json!({"aws_auth_type": null}), ways),
        (role(), vault, ways),
        (undocumented, json!({"aws_auth_type": "hope"}), ways),
        (
            role(),
            json!({"aws_region": null}),
            "`assumedRole` also needs `auth_config.aws_region`",
        ),
        (role(), json!({"aws_regoin": "eu"}), only_known),
        (role(), json!({"vault_token": "s3cret-token"}), only_known),
    ] {
        for command in [&["update", "Crane keys"][..], &["import"]] {
            for more in [&[][..], &["--dry-run"]] {
                let world = world(1);
                found(&world, &item);
                let mut file = json!({"auth_config": auth_config});
                if command == ["import"] {
                    file["name"] = "Crane keys".into();
                }
                let run = run_from(&world, &[command, more].concat(), &file);
                assert_eq!(run.code(), Some(1));
                let text = if command == ["import"] {
                    run.stdout_text()
                } else {
                    run.stderr_text()
                };
                assert!(text.contains(wanted), "{wanted}: {text}");
                assert!(!text.contains("does not show"), "{text}");
                assert!(!text.contains("regoin"), "{text}");
                world.done();
            }
        }
    }
}

/// Only the service can say that there is such a way or setting.
#[test]
fn what_nobody_documents_stays_if_the_service_shows_it() {
    let wish = json!({"aws_auth_type": "wish", "aws_region": "eu", "tide": "low"});
    let mut more = role()["auth_config"].clone();
    more["tide"] = "low".into();
    let other = json!({"gcp_auth": "wish", "aws_region": "eu", "tide": "low"});
    for (manager, auth_config) in [("aws_sm", wish), ("aws_sm", more), ("gcp_sm", other)] {
        let item = with(whole(auth_config.clone()), "manager_type", manager.into());
        let world = world(1);
        found(&world, &item);
        let mut after = auth_config.clone();
        after["aws_region"] = "mole-2".into();
        after["tide"] = "high".into();
        let after = with(item, "auth_config", after);
        world.expect(Expect::put(path(1)).json(sent(&after)), 200, json!({}));
        world.expect(Expect::get(path(1)), 200, after);
        let file = json!({"auth_config": {"aws_region": "mole-2", "tide": "high"}});
        data(&run_from(&world, &["update", "Crane keys"], &file));
        world.done();
    }
}

#[test]
fn a_part_of_the_sign_in_that_changed_by_itself_is_an_error() {
    let mut after = tugs(&role());
    after["auth_config"]["aws_region"] = "mole".into();
    for after in [after, with(tugs(&role()), "auth_config", json!({}))] {
        let world = world(1);
        found(&world, &role());
        world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
        world.expect(Expect::get(path(1)), 200, after);
        let error = failure(&run(&world, &TUGS), 1);
        assert!(
            error.contains("`auth_config` is not what it was"),
            "{error}"
        );
        world.done();
    }
}

/// A setting that no document has can be a list or an object. The service showed a mask if there was a secret.
#[test]
fn a_mask_is_no_difference_and_a_mask_that_is_gone_is_one() {
    let odd = |hooks: Value| whole(json!({"gcp_auth": "wish", "hooks": hooks}));
    let hook = |name: &str, value: &str| json!([{"dock": {"name": "tug", name: value}}]);
    let file = json!({"auth_config": {"hooks": hook("pin", "s3cret-pin-2")}});
    for (before, after, is_right) in [
        (hook("pin", "s3cr****"), hook("pin", "s3cr****"), true),
        (
            hook("masked_pin", "s3cr****"),
            hook("masked_pin", "s3cr****"),
            true,
        ),
        // It was never shown, so nobody knows. That holds for each setting here.
        (json!([{"dock": {}}]), json!([{"dock": {}}]), true),
        (
            hook("pin", "s3cr****"),
            json!([{"dock": {"name": "tug"}}]),
            false,
        ),
        (hook("pin", "s3cr****"), json!([]), false),
    ] {
        let [before, after] =
            [before, after].map(|hooks| with(odd(hooks), "manager_type", "gcp_sm".into()));
        let world = world(1);
        found(&world, &before);
        let body = with(
            sent(&before),
            "auth_config",
            json!({"gcp_auth": "wish", "hooks": hook("pin", "s3cret-pin-2")}),
        );
        world.expect(Expect::put(path(1)).json(body), 200, json!({}));
        world.expect(Expect::get(path(1)), 200, after);
        let run = run_from(&world, &["update", "Crane keys"], &file);
        let error = run.stderr_text();
        assert_eq!(run.code(), Some(i32::from(!is_right)), "{error}");
        assert_eq!(
            error.contains("`auth_config` is not what"),
            !is_right,
            "{error}"
        );
        world.done();
    }
}

#[test]
fn a_field_that_was_not_named_and_changed_is_an_error() {
    for (field, value) in [
        ("secret_path", json!("mole")),
        ("secret_key", Value::Null),
        ("allow_all_workspaces", json!(false)),
        ("tags", Value::Null),
    ] {
        let world = world(1);
        found(&world, &role());
        world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
        let after = with(tugs(&role()), field, value);
        world.expect(Expect::get(path(1)), 200, after);
        let error = failure(&run(&world, &TUGS), 1);
        let wanted = format!("`{field}` is not what it was");
        assert!(error.contains(&wanted), "{error}");
        world.done();
    }
}

#[test]
fn an_empty_text_or_null_takes_something_away() {
    let gone = |item: Value| {
        let item = with(item, "description", Value::Null);
        with(item, "secret_key", Value::Null)
    };
    let words = [
        "update",
        "Crane keys",
        "--description",
        "",
        "--secret-key",
        "",
    ];
    let file = json!({"description": null, "secret_key": null, "tags": null});
    for (is_file, after) in [
        (false, gone(role())),
        (true, with(gone(role()), "tags", Value::Null)),
    ] {
        let world = world(1);
        found(&world, &role());
        world.expect(Expect::put(path(1)).json(sent(&after)), 200, json!({}));
        world.expect(Expect::get(path(1)), 200, after.clone());
        let run = if is_file {
            run_from(&world, &words[..2], &file)
        } else {
            run(&world, &words)
        };
        assert_eq!(data(&run), shown(after));
        world.done();
    }
}

#[test]
fn what_is_so_already_sends_nothing() {
    // Also for one that could not be changed.
    let limited = with(masked(), "allow_all_workspaces", false.into());
    let world = world(2);
    found(&world, &limited);
    let run = run(&world, &["update", "Crane keys", "--secret-path", PLACE]);
    assert_eq!(data(&run), shown(limited.clone()));
    assert!(run.stderr_text().contains("nothing changed"));
    found(&world, &limited);
    let import = run_from(&world, &["import"], &without(limited, &["auth_config"]));
    assert_eq!(data(&import)[0]["result"], "unchanged");
    world.done();
}

#[test]
fn what_only_create_can_set_is_no_change() {
    for (field, value) in [("slug", "mole"), ("manager_type", "azure_kv")] {
        let world = world(1);
        found(&world, &role());
        let file = json!({"name": "Crane keys", field: value});
        let report = run_from(&world, &["import"], &file);
        assert_eq!(report.code(), Some(1));
        let text = report.stdout_text();
        assert!(text.contains(&format!("`{field}`")), "{text}");
        assert!(text.contains("only `create` can set it"), "{text}");
        world.done();
    }
}

#[test]
fn a_field_that_scm_does_not_know_does_not_stop_a_change() {
    let item = with(role(), "resolver", json!({"value": "s3cret-raw"}));
    let item = with(item, "updated_by", Value::Null);
    let world = world(1);
    found(&world, &item);
    let body = sent(&tugs(&role()));
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = with(tugs(&item), "updated_by", "ada".into());
    world.expect(Expect::get(path(1)), 200, after);
    data(&run(&world, &TUGS));
    world.done();
    // One that is gone afterwards is a loss.
    let world = self::world(1);
    found(&world, &item);
    world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
    world.expect(Expect::get(path(1)), 200, tugs(&role()));
    let error = failure(&run(&world, &TUGS), 1);
    assert!(error.contains("`resolver` is not what it was"), "{error}");
    world.done();
}

/// An API key of a real tenant had this field, which no document and no request has.
#[test]
fn a_limit_that_cannot_go_back_stops_a_change() {
    let world = world(1);
    found(&world, &with(role(), "allowed_ips", json!(["192.0.2.7"])));
    let error = failure(&run(&world, &TUGS), 1);
    assert!(error.contains("`allowed_ips`"), "{error}");
    world.done();
    let world = self::world(1);
    found(&world, &with(role(), "allowed_ips", json!([])));
    data(&run(&world, &[&TUGS[..], &["--dry-run"]].concat()));
    world.done();
}

// Workspaces.

/// The service says that it is limited, and not to which workspaces.
fn limited() -> Value {
    with(role(), "allow_all_workspaces", false.into())
}

#[test]
fn a_change_that_could_lose_the_workspaces_is_refused_with_a_way_out() {
    let untold = without(role(), &["allow_all_workspaces"]);
    for item in [limited(), untold] {
        let world = world(1);
        found(&world, &item);
        let error = failure(&run(&world, &TUGS), 1);
        assert!(error.contains("--allowed-workspace"), "{error}");
        assert!(!error.contains("`[]`"), "{error}");
        world.done();
    }
    // An export says false without a list too, so that is no answer.
    let world = world(1);
    found(&world, &limited());
    let file = json!({"description": "Tugs", "allow_all_workspaces": false});
    let error = failure(&run_from(&world, &["update", "Crane keys"], &file), 1);
    assert!(error.contains("--allowed-workspace"), "{error}");
    world.done();
}

/// It is the user who gives no list here, and not the service.
#[test]
fn a_limit_without_workspaces_wants_them() {
    let world = world(1);
    found(&world, &role());
    let words = ["update", "Crane keys", "--allow-all-workspaces", "false"];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("nothing says which workspaces"), "{error}");
    assert!(error.contains("--allowed-workspace"), "{error}");
    assert!(error.contains("`[]`"), "{error}");
    world.done();
}

#[test]
fn a_change_names_the_workspaces_again() {
    let flags = ["--allowed-workspace", LAB, "--allowed-workspace", QUAY];
    let world = world(1);
    found(&world, &limited());
    let body = with(
        sent(&tugs(&limited())),
        "allowed_workspaces",
        json!([LAB, QUAY]),
    );
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    world.expect(Expect::get(path(1)), 200, tugs(&limited()));
    data(&run(&world, &[&TUGS[..], &flags].concat()));
    world.done();
}

/// The service takes no empty list, so nothing would ask it to take away what a workspace has.
#[test]
fn no_workspaces_are_refused_for_a_reference_that_some_can_use() {
    let some = with(limited(), "allowed_workspaces", json!([LAB]));
    let file = json!({"name": "Crane keys", "description": "Tugs", "allowed_workspaces": []});
    for item in [limited(), some] {
        for command in [&["update", "Crane keys"][..], &["import"]] {
            for more in [&[][..], &["--dry-run"]] {
                let world = world(1);
                found(&world, &item);
                let run = run_from(&world, &[command, more].concat(), &file);
                assert_eq!(run.code(), Some(1));
                let text = [run.stdout_text(), run.stderr_text()].concat();
                assert!(text.contains("no request that takes"), "{text}");
                assert!(!text.contains("to none"), "{text}");
                world.done();
            }
        }
    }
    // One that no workspace can use stays like that.
    let none = with(limited(), "allowed_workspaces", json!([]));
    let world = world(1);
    found(&world, &none);
    let body = sent(&tugs(&limited()));
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    world.expect(Expect::get(path(1)), 200, tugs(&none));
    data(&run_from(&world, &["update", "Crane keys"], &file));
    world.done();
}

#[test]
fn null_says_nothing_of_the_workspaces() {
    for item in [role(), limited()] {
        for field in ["allow_all_workspaces", "allowed_workspaces"] {
            let world = world(1);
            found(&world, &item);
            let file = json!({field: null});
            let run = run_from(&world, &["update", "Crane keys"], &file);
            assert_eq!(data(&run), shown(item.clone()));
            assert!(run.stderr_text().contains("nothing changed"));
            world.done();
        }
    }
}

#[test]
fn the_case_of_a_workspace_uuid_means_nothing() {
    let typed = LAB.to_uppercase();
    let words = ["update", "Crane keys", "--allowed-workspace", &typed];
    let only = |id: &str| with(limited(), "allowed_workspaces", json!([id]));
    let world = world(2);
    found(&world, &role());
    let body = sent(&only(LAB));
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    world.expect(Expect::get(path(1)), 200, only(LAB));
    data(&run(&world, &words));
    // Nor does that of the service.
    found(&world, &only(&typed));
    let same = run(
        &world,
        &["update", "Crane keys", "--allowed-workspace", LAB],
    );
    assert!(same.stderr_text().contains("nothing changed"));
    world.done();
}

/// No document has the list in an answer, but nothing says that it is never there.
#[test]
fn a_list_that_the_service_shows_goes_back() {
    let ids = json!([LAB, QUAY]);
    let objects = json!([{"id": LAB, "name": "lab"}, {"id": QUAY, "name": "quay"}]);
    for there in [ids.clone(), objects] {
        let item = with(limited(), "allowed_workspaces", there);
        let world = world(2);
        found(&world, &item);
        let body = with(sent(&tugs(&item)), "allowed_workspaces", ids.clone());
        world.expect(Expect::put(path(1)).json(body), 200, json!({}));
        world.expect(Expect::get(path(1)), 200, tugs(&item));
        assert_eq!(data(&run(&world, &TUGS))["allowed_workspaces"], ids);
        // One that is gone afterwards.
        found(&world, &item);
        world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
        let after = with(tugs(&item), "allowed_workspaces", json!([QUAY]));
        world.expect(Expect::get(path(1)), 200, after);
        let error = failure(&run(&world, &TUGS), 1);
        assert!(
            error.contains("`allowed_workspaces` is not what it was"),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn the_same_workspaces_in_another_order_are_no_change() {
    let world = world(1);
    found(
        &world,
        &with(limited(), "allowed_workspaces", json!([QUAY, LAB])),
    );
    let flags = ["--allowed-workspace", LAB, "--allowed-workspace", QUAY];
    let run = run(&world, &[&["update", "Crane keys"][..], &flags].concat());
    assert!(run.stderr_text().contains("nothing changed"));
    world.done();
}

#[test]
fn access_that_a_change_takes_away_is_named() {
    let only = with(limited(), "allowed_workspaces", json!([LAB, QUAY]));
    let update = ["update", "Crane keys", "--allowed-workspace", LAB];
    for (item, before) in [
        (role(), "every workspace".to_owned()),
        (only, format!("only {LAB}, {QUAY}")),
        (limited(), "some that the service does not show".to_owned()),
    ] {
        let world = world(2);
        found(&world, &item);
        let dry = run(&world, &[&update[..], &["--dry-run"]].concat());
        data(&dry);
        found(&world, &item);
        let body = with(sent(&limited()), "allowed_workspaces", json!([LAB]));
        world.expect(Expect::put(path(1)).json(body), 200, json!({}));
        world.expect(Expect::get(path(1)), 200, limited());
        let change = run(&world, &update);
        data(&change);
        for run in [dry, change] {
            let text = run.stderr_text().into_owned();
            let wanted = format!("from {before} to only {LAB}\n");
            assert!(text.contains(&wanted), "{wanted}: {text}");
        }
        world.done();
    }
    // The report of an import says it too.
    let world = world(1);
    found(&world, &role());
    let file = json!({"name": "Crane keys", "allowed_workspaces": []});
    let report = data(&run_from(&world, &["import", "--dry-run"], &file));
    let detail = report[0]["detail"].as_str().unwrap();
    assert!(detail.contains("from every workspace to none"), "{detail}");
    world.done();
}

#[test]
fn every_workspace_takes_the_place_of_a_list() {
    let item = with(limited(), "allowed_workspaces", json!([LAB]));
    let world = world(1);
    found(&world, &item);
    world.expect(Expect::put(path(1)).json(sent(&role())), 200, json!({}));
    world.expect(Expect::get(path(1)), 200, role());
    let words = ["update", "Crane keys", "--allow-all-workspaces", "true"];
    data(&run(&world, &words));
    world.done();
}

/// What a name or a slug makes scm ask.
fn looked_up(world: &World, typed: &str) {
    let named = Expect::get("/airs/workspace/v1/workspaces")
        .query("exact_name", typed)
        .query("limit", "100")
        .query("offset", "0");
    let answer = json!({"workspaces": [], "total_count": 0, "limit": 100, "offset": 0});
    world.expect(named, 200, answer);
    let items = [("lab", LAB, "ws-lab-1"), ("quay", QUAY, "ws-quay-2")].map(|(name, id, slug)| {
        json!({
            "id": id, "slug": slug, "name": name, "icon": null, "description": null,
            "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
            "is_default": 0, "status": "active", "scope_name": "dock", "object": "workspace",
        })
    });
    let answer = json!({"object": "list", "total": 2, "has_more": false, "data": items});
    world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, answer);
}

#[test]
fn a_workspace_is_named_by_name_slug_or_uuid_in_a_flag_and_a_file() {
    let list = json!(["lab", "ws-quay-2", QUAY]);
    let change = json!({"name": "Crane keys", "allowed_workspaces": list});
    let mut file = new("aws_sm", &json!({"aws_auth_type": "serviceRole"}));
    file["allowed_workspaces"] = list;
    let flags = ["lab", "ws-quay-2", QUAY].map(|word| ["--allowed-workspace", word]);
    let update = [&["update", "Crane keys"][..], &flags.concat()].concat();
    for (words, file) in [
        (&update[..], None),
        (&["import"], Some(&change)),
        (&["create"], Some(&file)),
    ] {
        // The names have a login of their own, and nothing else is asked for a new one.
        let sign_ins = if words == ["create"] { 1 } else { 2 };
        let world = done(World::new(&["apps", "sase"], sign_ins));
        looked_up(&world, "lab");
        looked_up(&world, "ws-quay-2");
        if words != ["create"] {
            found(&world, &role());
        }
        let words = [words, &["--dry-run"]].concat();
        let run = match file {
            Some(file) => run_from(&world, &words, file),
            None => run(&world, &words),
        };
        let shown = data(&run).to_string();
        let error = run.stderr_text().into_owned();
        assert!(
            error.contains(&format!("the workspace lab (ID {LAB})")),
            "{error}"
        );
        let both = format!("{LAB}\",\"{QUAY}\"]");
        assert!(
            shown.contains(&both) || shown.contains(&format!("only {LAB}, {QUAY}\"")),
            "{shown}"
        );
        world.done();
    }
}

#[test]
fn a_workspace_that_is_not_there_stops_everything() {
    let world = done(World::new(&["apps", "sase"], 1));
    looked_up(&world, "mole");
    let words = ["update", "Crane keys", "--allowed-workspace", "mole"];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("`allowed_workspaces`"), "{error}");
    assert!(error.contains("no workspace with that name"), "{error}");
    world.done();
}

// Export and import.

#[test]
fn an_export_can_be_imported_into_another_tenant_with_the_sign_in() {
    let world = world(2);
    searched(&world);
    world.expect(Expect::get(path(1)), 200, masked());
    let export = data(&run(&world, &["export"]));
    // There, it is new.
    page(&world, 0, &[], Some(0));
    let auth_config = json!({"aws_auth_type": "serviceRole"});
    let mut file = export[0].clone();
    file["auth_config"] = auth_config.clone();
    let mut body = without(sent(&role()), &["auth_config"]);
    for (name, value) in [
        ("slug", "crane-keys".into()),
        ("manager_type", "aws_sm".into()),
        ("organisation_id", (&*world.tenant.tsg_id).into()),
        ("auth_config", auth_config.clone()),
    ] {
        body[name] = value;
    }
    world.expect(Expect::post(PATH).json(body), 200, json!({"id": uuid(2)}));
    let after = with(whole(auth_config), "id", uuid(2).into());
    world.expect(Expect::get(path(2)), 200, after);
    let report = data(&run_from(&world, &["import"], &file));
    assert_eq!(report[0]["result"], "created");
    world.done();
}

#[test]
fn an_export_without_the_sign_in_makes_no_new_one() {
    let world = world(1);
    page(&world, 0, &[], Some(0));
    let file = without(role(), &["auth_config"]);
    let report = run_from(&world, &["import"], &file);
    assert_eq!(report.code(), Some(1));
    let text = report.stdout_text();
    assert!(text.contains("`auth_config` is required"), "{text}");
    world.done();
}

// Delete.

#[test]
fn a_deletion_says_what_may_still_need_it() {
    let world = world(3);
    searched(&world);
    let dry = run(&world, &["delete", "crane-keys", "--dry-run"]);
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    assert!(dry.stderr_text().contains("`secret_mappings`"));
    searched(&world);
    world.expect(Expect::delete(path(1)), 200, json!({}));
    let deleted = run(&world, &["delete", "crane-keys", "--force"]);
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    world.done();
}
