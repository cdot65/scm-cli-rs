//! Changes of cloud storage, with its credentials.

use super::*;

const PATH: &str = "/integrations/cloud-storage";
const SECRET: &str = "hush-11cc22dd33ee";

fn microsoft(client: &str) -> Value {
    json!({
        "id": "st-1", "displayName": "quay store", "type": "microsoft", "status": "connected",
        "microsoft": {"tenantId": "t-1", "clientId": client},
    })
}

fn run_with(world: &World, words: &str, more: &[&str], secret: &str) -> Run {
    let args = words.split(' ').chain(more.iter().copied());
    Runner::new(&world.sandbox, SCM)
        .args(["browser", "cloud-storage"])
        .args(args)
        .stdin(secret)
        .run()
        .unwrap_or_else(|error| panic!("{error}"))
}

const NEW: &str = "create --type microsoft --microsoft-tenant-id t-1 --microsoft-client-id c-1 \
                   --client-secret-stdin --debug --output json --name";

#[test]
fn a_new_one_sends_the_secret_and_shows_it_nowhere() {
    let world = World::new(1);
    let body = json!({
        "displayName": "quay store", "type": "microsoft",
        "microsoft": {"tenantId": "t-1", "clientId": "c-1", "clientSecret": SECRET},
    });
    let request = Expect::post(format!("/seb-api/v1{PATH}")).json(body);
    world.expect(request, 201, microsoft("c-1"));
    world.expect(one(&format!("{PATH}/st-1")), 200, microsoft("c-1"));
    let run = run_with(&world, NEW, &["quay store"], SECRET);
    assert_eq!(data(&run), microsoft("c-1"));
    for text in [&*run.stderr_text(), &world.traced()] {
        assert!(!text.contains(SECRET), "{text}");
    }
    world.done();
}

#[test]
fn a_key_of_google_comes_from_a_file() {
    let world = World::new(1);
    let key = "{\n  \"private_key\": \"hush-99aa77bb55\"\n}";
    let path = world.sandbox.home().join("key.json");
    assert!(fs::write(&path, key).is_ok());
    let google = json!({
        "id": "st-2", "displayName": "drive", "type": "google", "status": "connected",
        "google": {"emailAddress": "admin@quay.example"},
    });
    let body = json!({
        "displayName": "drive", "type": "google",
        "google": {"emailAddress": "admin@quay.example", "serviceAccountKey": key},
    });
    let request = Expect::post(format!("/seb-api/v1{PATH}")).json(body);
    world.expect(request, 201, google.clone());
    world.expect(one(&format!("{PATH}/st-2")), 200, google);
    let words = "create --type google --name drive --google-email admin@quay.example --service-account-key-file";
    let run = run_with(&world, words, &[&path.to_string_lossy()], "");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(!run.stdout_text().contains("hush"), "{}", run.stdout_text());
    world.done();
}

#[test]
fn a_new_one_needs_all_of_its_kind_and_nothing_of_the_other() {
    for (words, secret, what) in [
        (
            "--type microsoft --microsoft-tenant-id t-1 --client-secret-stdin",
            SECRET,
            "--microsoft-client-id",
        ),
        (
            "--type microsoft --microsoft-tenant-id t-1 --microsoft-client-id c-1",
            "",
            "--client-secret",
        ),
        (
            "--type google --google-email admin@quay.example",
            "",
            "--service-account-key",
        ),
        (
            "--type google --google-email admin@quay.example --service-account-key-stdin --microsoft-client-id c-1",
            SECRET,
            "microsoft",
        ),
    ] {
        let world = World::new(0);
        let run = run_with(
            &world,
            &format!("create --dry-run --name quay {words}"),
            &[],
            secret,
        );
        let error = failure(&run, 1);
        assert!(error.contains(what), "{error}");
        assert!(!error.contains("admin@"), "{error}");
        world.done();
    }
    let world = World::new(0);
    let error = failure(&run_with(&world, NEW, &[&"q".repeat(31)], SECRET), 1);
    assert!(error.contains("30 characters"), "{error}");
    world.done();
}

/// Only what the service itself sets may be in a file and is left out.
#[test]
fn a_file_with_an_unknown_field_is_refused_and_not_cut() {
    let mut whole = microsoft("c-1");
    whole["microsoft"]["clientSecret"] = SECRET.into();
    for (extra, named) in [("", "folder"), ("microsoft", "microsoft.subfolder")] {
        for more in [&[][..], &["--dry-run"]] {
            let mut item = whole.clone();
            match extra {
                "" => item["folder"] = "deck-5".into(),
                kind => item[kind]["subfolder"] = "deck-5".into(),
            }
            let world = World::new(0);
            let run = run_with(&world, "create --file -", more, &item.to_string());
            let error = failure(&run, 1);
            assert!(error.contains(&format!("`{named}`")), "{error}");
            assert!(
                !error.contains("deck-5") && !error.contains(SECRET),
                "{error}"
            );
            world.done();
        }
    }
    let world = World::new(0);
    let run = run_with(&world, "create --file - --dry-run", &[], &whole.to_string());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn a_change_sends_all_credentials_and_nothing_else() {
    let world = World::new(1);
    let path = format!("{PATH}/st-1");
    world.expect(one(PATH), 200, json!({"providers": [microsoft("c-1")]}));
    world.expect(one(&path), 200, microsoft("c-1"));
    let body = json!({"microsoft": {"tenantId": "t-1", "clientId": "c-2", "clientSecret": SECRET}});
    let request = Expect::put(format!("/seb-api/v1{path}")).json(body);
    world.expect(request, 200, json!({}));
    world.expect(one(&path), 200, microsoft("c-2"));
    let words = "update --microsoft-client-id c-2 --client-secret-stdin --output json st-1";
    assert_eq!(
        data(&run_with(&world, words, &[], SECRET)),
        microsoft("c-2")
    );
    world.done();
}

#[test]
fn a_change_without_the_secret_or_of_the_other_kind_is_refused() {
    for (words, secret, what) in [
        ("--microsoft-client-id c-2", "", "--client-secret-stdin"),
        (
            "--google-email admin@quay.example --service-account-key-stdin",
            SECRET,
            "google",
        ),
    ] {
        let world = World::new(1);
        world.expect(one(PATH), 200, json!({"providers": [microsoft("c-1")]}));
        world.expect(one(&format!("{PATH}/st-1")), 200, microsoft("c-1"));
        let error = failure(
            &run_with(&world, &format!("update st-1 {words}"), &[], secret),
            1,
        );
        assert!(error.contains(what), "{error}");
        world.done();
    }
}

#[test]
fn what_the_service_refuses_is_explained() {
    let world = World::new(1);
    let request = Expect::post(format!("/seb-api/v1{PATH}")).any_body();
    let answer = json!({"error": {"code": "UNPROCESSABLE", "message": SECRET}});
    world.expect(request, 422, answer);
    let error = failure(&run_with(&world, NEW, &["quay store"], SECRET), 1);
    assert!(error.contains("did not accept"), "{error}");
    assert!(!error.contains(SECRET), "{error}");
    world.done();

    let world = World::new(2);
    world.expect(one(PATH), 200, json!({"providers": [microsoft("c-1")]}));
    let request = Expect::delete(format!("/seb-api/v1{PATH}/st-1"));
    world.expect(
        request,
        409,
        json!({"error": {"code": "PROVIDER_IN_USE", "message": "x"}}),
    );
    let error = failure(&run_with(&world, "delete --force st-1", &[], ""), 1);
    assert!(error.contains("a rule still uses"), "{error}");
    world.done();
}

#[test]
fn one_is_deleted_and_asks_first() {
    let world = World::new(3);
    let list = json!({"providers": [microsoft("c-1")]});
    world.expect(one(PATH).times(2), 200, list);
    let error = failure(&run_with(&world, "delete st-1", &[], ""), 1);
    assert!(error.contains("--force"), "{error}");
    let request = Expect::delete(format!("/seb-api/v1{PATH}/st-1"));
    world.reply(request, Reply::empty(204));
    let run = run_with(&world, "delete --force st-1", &[], "");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}
