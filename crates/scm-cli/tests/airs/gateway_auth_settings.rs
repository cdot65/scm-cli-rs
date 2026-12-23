//! `scm airs gateway auth-settings`: who can sign in to the AI Gateway. A wrong change locks people out.
//! The question on a terminal is tested in `crates/scm-cli-probe/tests/gateway_auth_settings.rs`.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, traced};

const MASK: &str = "s3cr****";
const LOCKED: &str = "the change may have locked people out";

fn there() -> Value {
    json!({
        "auth_settings": {
            "client_id": "crane", "client_secret": "s3cret-client-1",
            "issuer": "https://login.harbour.example/crew",
        },
        "domains": ["harbour.example", "pier.example"],
        "scim_token": "s3cret-scim-1",
        "last_updated_at": "2026-12-01T10:00:00Z",
    })
}

fn shown() -> Value {
    let mut shown = there();
    shown["auth_settings"]["client_secret"] = "[redacted]".into();
    shown["scim_token"] = "[redacted]".into();
    shown
}

/// All that a request takes of it.
fn sent() -> Value {
    without(there(), "last_updated_at")
}

fn with(mut item: Value, pointer: &str, value: Value) -> Value {
    let (holder, name) = pointer.rsplit_once('/').unwrap_or_default();
    if let Some(holder) = item.pointer_mut(holder) {
        holder[name] = value;
    }
    item
}

fn without(mut item: Value, name: &str) -> Value {
    let (holder, name) = name.rsplit_once('/').unwrap_or(("", name));
    if let Some(fields) = item.pointer_mut(holder).and_then(Value::as_object_mut) {
        fields.remove(name);
    }
    item
}

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn path(world: &World) -> String {
    let tenant = &world.tenant.tsg_id;
    format!("/ai_gw/admin/v2/organisations/{tenant}/auth-settings")
}

fn read(world: &World, settings: Value) {
    let answer = json!({"success": true, "data": settings});
    world.expect(Expect::get(path(world)), 200, answer);
}

fn write(world: &World, body: Value) {
    world.expect(
        Expect::put(path(world)).json(body),
        200,
        json!({"success": true}),
    );
}

#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    let args = ["airs", "gateway", "auth-settings", "--debug"];
    let args = [&args, words, &["--output", "json"]].concat();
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

/// Runs `command`, which is `update` or `import`, with a file and without the question.
#[track_caller]
fn change(world: &World, command: &str, file: &Value) -> Run {
    let words = [command, "--force", "--file", "-"];
    run_with(world, &words, &file.to_string())
}

#[test]
fn it_shows_no_secret() {
    let world = world(3);
    read(&world, there());
    assert_eq!(data(&run(&world, &["get"])), shown());

    // Whatever a real tenant has beside what the SDK knows, and wherever it has a mask.
    let odd = with(there(), "/crew", json!({"note": "s3cret-note"}));
    let odd = with(odd, "/auth_settings/masked_client_secret", MASK.into());
    let odd = without(odd, "/auth_settings/client_secret");
    let odd = with(odd, "/auth_settings/pin", "s3cr3t9k2m4x7".into());
    let address = "https://ada:s3cret-word@login.harbour.example/crew?key=s3cret-key";
    let odd = with(odd, "/auth_settings/sign_in", address.into());
    let mut expected = with(shown(), "/crew", "[redacted]".into());
    expected["auth_settings"]["pin"] = "[redacted]".into();
    // Without the wrapper that the SDK insists on.
    world.expect(Expect::get(path(&world)).times(2), 200, odd.clone());
    let mut found = data(&run(&world, &["get"]));
    let address = found["auth_settings"]["sign_in"].take().to_string();
    assert!(address.contains("login.harbour.example/crew"), "{address}");
    assert_eq!(without(found, "/auth_settings/sign_in"), expected);

    read(&world, odd);
    let exported = data(&run(&world, &["export"]));
    assert_eq!(exported.get("crew"), None);
    assert_eq!(exported["scim_token"], "[redacted]");
    world.done();
}

#[test]
fn a_change_needs_a_confirmation_and_without_a_terminal_force() {
    let file = json!({"domains": ["harbour.example"]}).to_string();
    for (words, stdin) in [
        (&["update", "--domain", "harbour.example"][..], ""),
        (&["update", "--file", "-"], &file),
        (&["import", "--file", "-"], &file),
    ] {
        let world = world(3);
        read(&world, there());
        let error = failure(&run_with(&world, words, stdin), 1);
        assert!(error.contains("use `--force`"), "{error}");

        // A dry run asks nothing and says what would change.
        read(&world, there());
        let dry = run_with(&world, &[words, &["--dry-run"]].concat(), stdin);
        data(&dry);
        let said = [dry.stdout_text(), dry.stderr_text()].concat();
        assert!(said.contains("remove the domain pier.example"), "{said}");

        let now = with(there(), "/domains", json!(["harbour.example"]));
        read(&world, there());
        write(&world, without(now.clone(), "last_updated_at"));
        read(&world, now);
        data(&run_with(&world, &[words, &["--force"]].concat(), stdin));
        world.done();
    }
}

#[test]
fn a_change_that_could_lose_a_secret_is_refused_with_a_way_out() {
    let file = json!({"domains": ["harbour.example"]});
    for (secret, flag) in [
        ("scim_token", "--scim-token-file"),
        ("auth_settings/client_secret", "--client-secret-file"),
    ] {
        let pointer = format!("/{secret}");
        let named = format!("`{}`", secret.replace('/', "."));
        for shown in [Some(json!(MASK)), Some(json!("")), Some(Value::Null), None] {
            let current = match shown {
                Some(value) => with(there(), &pointer, value),
                None => without(there(), &pointer),
            };
            let world = world(3);
            for _ in 0..3 {
                read(&world, current.clone());
            }
            for run in [
                run(
                    &world,
                    &["update", "--force", "--domain", "harbour.example"],
                ),
                change(&world, "update", &file),
                change(&world, "import", &file),
            ] {
                let error = failure(&run, 1);
                for part in ["could lose", &named, flag, "null"] {
                    assert!(error.contains(part), "{part}: {error}");
                }
            }
            world.done();
        }
    }
}

#[test]
fn a_change_that_could_lose_the_rest_is_refused_too() {
    for (gone, words) in [
        ("domains", &["update", "--client-secret-stdin"][..]),
        ("auth_settings", &["update", "--domain", "harbour.example"]),
        // It alone is not what the others are.
        ("auth_settings", &["update", "--client-secret-stdin"]),
    ] {
        let world = world(1);
        read(&world, without(there(), gone));
        let run = run_with(&world, &[words, &["--force"]].concat(), "s3cret-client-2");
        let error = failure(&run, 1);
        assert!(error.contains(&format!("could lose `{gone}`")), "{error}");
        world.done();
    }
}

#[test]
fn a_file_can_say_that_there_is_no_secret() {
    for command in ["update", "import"] {
        let world = world(1);
        let current = with(there(), "/scim_token", Value::Null);
        let current = without(current, "/auth_settings/client_secret");
        let domains = json!(["harbour.example"]);
        let file = json!({
            "domains": domains, "scim_token": null, "auth_settings": {"client_secret": null},
        });
        let now = with(current.clone(), "/domains", domains);
        read(&world, current);
        write(
            &world,
            without(without(now.clone(), "scim_token"), "last_updated_at"),
        );
        read(&world, now);
        data(&change(&world, command, &file));
        world.done();
    }
    // No request can take one away, and an empty text would erase it or be left out.
    for (name, file) in [
        ("scim_token", json!({"scim_token": null})),
        ("domains", json!({"domains": null})),
        ("auth_settings", json!({"auth_settings": null})),
        (
            "auth_settings.client_secret",
            json!({"auth_settings": {"client_secret": null}}),
        ),
        ("scim_token", json!({"scim_token": "", "domains": ["a"]})),
        (
            "auth_settings.client_secret",
            json!({"auth_settings": {"client_secret": ""}}),
        ),
    ] {
        for masked in [false, true] {
            let mut current = there();
            if masked {
                current["scim_token"] = MASK.into();
                current["auth_settings"]["client_secret"] = MASK.into();
            }
            let world = world(1);
            read(&world, current);
            let error = failure(&change(&world, "update", &file), 1);
            let is_empty = file.to_string().contains("\"\"");
            let what = if is_empty { "empty" } else { "null" };
            let said = format!("`{name}` is {what} in the file");
            assert!(error.contains(&said), "{error}");
            world.done();
        }
    }
    // An empty text for what is not there says the same as null.
    let world = world(1);
    let current = with(there(), "/scim_token", Value::Null);
    let now = with(current.clone(), "/domains", json!(["quay.example"]));
    read(&world, current);
    write(
        &world,
        without(without(now.clone(), "scim_token"), "last_updated_at"),
    );
    read(&world, now);
    let file = json!({"domains": ["quay.example"], "scim_token": ""});
    data(&change(&world, "update", &file));
    world.done();
}

/// A tenant answered like this: a secret deeper in the settings, which only a file can give.
#[test]
fn a_masked_secret_deep_in_the_settings_needs_a_file_with_it() {
    let password = "/auth_settings/registry_credentials/password";
    let mut current = without(with(there(), "/scim_token", Value::Null), "last_updated_at");
    current["auth_settings"] = json!({
        "jwks": null, "jwt_settings": {"iss": "https://login.harbour.example", "algorithms": ["RS256"]},
        "registry_credentials": {"username": "crane", "password": MASK},
    });
    let mut file = json!({
        "domains": ["quay.example"], "scim_token": null, "auth_settings": {"client_secret": null},
    });
    for command in ["update", "import"] {
        let world = world(1);
        read(&world, current.clone());
        let error = failure(&change(&world, command, &file), 1);
        let named = "`auth_settings.registry_credentials.password`";
        assert!(error.contains(named), "{error}");
        world.done();
    }
    file["auth_settings"]["registry_credentials"] = json!({"password": "s3cret-registry-2"});
    let now = with(current.clone(), "/domains", json!(["quay.example"]));
    let body = with(now.clone(), password, json!("s3cret-registry-2"));
    for command in ["update", "import"] {
        let world = world(1);
        read(&world, current.clone());
        write(&world, without(body.clone(), "scim_token"));
        read(&world, now.clone());
        data(&change(&world, command, &file));
        world.done();
    }
    // The rest that is as deep must still be there.
    for lost in [json!(null), json!("raven")] {
        let world = world(1);
        read(&world, current.clone());
        write(&world, without(body.clone(), "scim_token"));
        let user = "/auth_settings/registry_credentials/username";
        read(&world, with(now.clone(), user, lost));
        let error = failure(&change(&world, "update", &file), 1);
        assert!(
            error.contains("`auth_settings` is not what it was"),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn settings_that_are_null_and_none_at_all_are_the_same() {
    let file = json!({"auth_settings": {"client_secret": null}});
    for current in [
        without(there(), "auth_settings"),
        with(there(), "/auth_settings", Value::Null),
    ] {
        let world = world(1);
        read(&world, current);
        let error = failure(&change(&world, "update", &file), 1);
        assert!(error.contains("could lose `auth_settings`"), "{error}");
        world.done();
    }
}

/// A mask before and after cannot show that nothing was saved.
#[test]
fn a_change_that_the_service_says_has_failed_is_an_error() {
    let current = with(there(), "/scim_token", MASK.into());
    let world = world(1);
    read(&world, current);
    let body = with(sent(), "/scim_token", "s3cret-new-7".into());
    let failed = json!({"success": false, "data": {"message": "s3cret-new-7"}});
    world.expect(Expect::put(path(&world)).json(body), 200, failed);
    let words = ["update", "--force", "--scim-token-stdin"];
    let error = failure(&run_with(&world, &words, "s3cret-new-7"), 1);
    for part in ["says that it failed", "may already have acted", LOCKED] {
        assert!(error.contains(part), "{error}");
    }
    world.done();
}

#[test]
fn a_new_secret_comes_from_a_file_or_standard_input() {
    for (flag, pointer) in [
        ("--scim-token", "/scim_token"),
        ("--client-secret", "/auth_settings/client_secret"),
    ] {
        // The other one is there, and this one is only a mask, before and after.
        let current = with(there(), pointer, MASK.into());
        let world = world(2);
        let body = with(sent(), pointer, "s3cret-new-7".into());
        let new = world.sandbox.home().join("new");
        std::fs::write(&new, "s3cret-new-7").unwrap_or_else(|error| panic!("{error}"));
        let new = new.to_string_lossy();
        let (from_file, from_stdin) = (format!("{flag}-file"), format!("{flag}-stdin"));
        for (words, stdin) in [
            (vec!["update", "--force", &*from_file, &*new], ""),
            (vec!["update", "--force", &*from_stdin], "s3cret-new-7"),
        ] {
            read(&world, current.clone());
            write(&world, body.clone());
            read(&world, current.clone());
            let run = run_with(&world, &words, stdin);
            assert_eq!(data(&run), shown());
            let said = format!("a new `{}`", pointer[1..].replace('/', "."));
            assert!(run.stderr_text().contains(&said), "{}", run.stderr_text());
        }
        world.done();
    }
}

#[test]
fn it_says_what_a_change_does() {
    for (file, parts) in [
        (
            json!({"domains": ["harbour.example", "quay.example", "Harbour.example"]}),
            &[
                "add the domain quay.example",
                "remove the domain pier.example",
            ][..],
        ),
        (
            json!({"domains": []}),
            &[
                "remove the domains harbour.example and pier.example",
                "nobody says whether that lets everybody or nobody in",
            ],
        ),
        (
            json!({"auth_settings": {"issuer": "https://other.example", "depth": 3}}),
            &["change `auth_settings.depth` and `auth_settings.issuer`"],
        ),
    ] {
        let world = world(1);
        read(&world, there());
        let words = ["update", "--dry-run", "--file", "-"];
        let run = run_with(&world, &words, &file.to_string());
        data(&run);
        for part in parts {
            assert!(run.stderr_text().contains(part), "{}", run.stderr_text());
        }
        world.done();
    }
    // Least is known if the service does not show the domains.
    for (domains, says_none) in [(json!([]), true), (json!(["quay.example"]), false)] {
        let world = world(1);
        read(&world, without(there(), "domains"));
        let words = ["update", "--dry-run", "--file", "-"];
        let file = json!({"domains": domains}).to_string();
        let run = run_with(&world, &words, &file);
        data(&run);
        let said = run.stderr_text();
        assert!(said.contains("which the service does not show"), "{said}");
        assert_eq!(said.contains("leave no domain"), says_none, "{said}");
        world.done();
    }
    // The order says nothing, nor do capitals.
    let world = world(1);
    read(&world, there());
    let words = [
        "update",
        "--domain",
        "Pier.example",
        "--domain",
        "harbour.example",
    ];
    let same = run(&world, &words);
    data(&same);
    let said = "no change needed for the auth settings; nothing changed";
    assert!(same.stderr_text().contains(said));
    world.done();
}

#[test]
fn a_file_with_something_that_scm_does_not_know_is_refused() {
    let limited = with(there(), "/allowed_ips", json!(["192.0.2.7"]));
    for (current, file, part) in [
        (
            there(),
            json!({"domains": [], "crew": "s3cret"}),
            "scm can change only",
        ),
        (there(), json!({"domains": ["a", ""]}), "`domains.1`"),
        (limited, json!({"domains": []}), "`allowed_ips`"),
    ] {
        for command in ["update", "import"] {
            let world = world(1);
            read(&world, current.clone());
            let error = failure(&change(&world, command, &file), 1);
            assert!(error.contains(part), "{error}");
            world.done();
        }
    }
}

#[test]
fn what_is_not_as_it_should_be_afterwards_is_an_error() {
    let current = with(there(), "/crew", json!({"note": "s3cret-note"}));
    let asked = with(current.clone(), "/domains", json!(["harbour.example"]));
    let body = with(sent(), "/domains", json!(["harbour.example"]));
    for (pointer, now) in [
        ("/domains", json!(["harbour.example", "pier.example"])),
        ("/scim_token", Value::Null),
        ("/scim_token", json!("s3cret-other")),
        ("/auth_settings/client_secret", json!("s3cret-other")),
        ("/auth_settings/issuer", json!("https://other.example")),
        ("/crew", json!({"note": "s3cret-other"})),
    ] {
        let world = world(1);
        read(&world, current.clone());
        write(&world, body.clone());
        read(&world, with(asked.clone(), pointer, now));
        let words = ["update", "--force", "--domain", "harbour.example"];
        let error = failure(&run(&world, &words), 1);
        let field = pointer[1..].split('/').next().unwrap_or_default();
        assert!(error.contains(&format!("`{field}` is not what")), "{error}");
        world.done();
    }
    // None of this is a loss.
    let world = world(1);
    let now = with(asked, "/synced_at", "2026-12-23T10:00:00Z".into());
    let now = with(now, "/scim_token", MASK.into());
    let now = with(now, "/auth_settings/checked", true.into());
    let now = with(now, "/domains", json!(["Harbour.example"]));
    read(
        &world,
        with(current, "/synced_at", "2026-12-01T10:00:00Z".into()),
    );
    write(&world, body);
    read(&world, now);
    let words = ["update", "--force", "--domain", "harbour.example"];
    data(&run(&world, &words));
    world.done();
}

#[test]
fn an_unknown_end_says_that_people_may_be_locked_out() {
    let words = ["update", "--force", "--domain", "harbour.example"];
    let body = with(sent(), "/domains", json!(["harbour.example"]));
    let world = world(3);
    read(&world, there());
    let put = Expect::put(path(&world)).json(body.clone());
    world.expect(put, 504, json!({}));
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("may already have acted on it"), "{error}");
    assert!(error.contains(LOCKED), "{error}");

    read(&world, there());
    write(&world, body);
    // The client signs in again and asks once more.
    let get = Expect::get(path(&world)).times(2);
    world.expect(get, 401, json!({}));
    let error = failure(&run(&world, &words), 1);
    assert!(
        error.contains("the service changed the auth settings"),
        "{error}"
    );
    assert!(error.contains(LOCKED), "{error}");
    world.done();
}

#[test]
fn an_export_can_be_imported_without_its_marks() {
    let world = world(3);
    read(&world, there());
    let exported = data(&run(&world, &["export"]));
    let error = failure(&change(&world, "import", &exported), 1);
    assert!(error.contains("[redacted]"), "{error}");

    let file = without(exported, "scim_token");
    let file = without(file, "/auth_settings/client_secret");
    read(&world, there());
    let report = data(&change(&world, "import", &file));
    assert_eq!(report[0]["result"], "unchanged");

    let file = with(file, "/domains", json!(["quay.example"]));
    let now = with(there(), "/domains", json!(["quay.example"]));
    read(&world, there());
    write(&world, without(now.clone(), "last_updated_at"));
    read(&world, now);
    let report = data(&change(&world, "import", &file));
    assert_eq!(report[0]["result"], "updated");
    world.done();
}

/// Null in an export would else be the word of the user, who never said it.
#[test]
fn an_export_does_not_say_that_there_is_no_secret() {
    for nothing in [Value::Null, json!("")] {
        let mut current = json!({
            "auth_settings": {
                "client_id": "crane", "client_secret": nothing, "jwks": null,
                "mooring": {"user": "crane", "password": nothing},
                "providers": [{"id": "tug", "secret": nothing}], "tokens": [nothing],
            },
            "domains": ["harbour.example"], "scim_token": nothing,
        });
        let world = world(2);
        read(&world, current.clone());
        let run = run(&world, &["export"]);
        assert!(run.stderr_text().contains("leaves out"));
        let mut file = data(&run);
        assert_eq!(
            file["auth_settings"],
            json!({
                "client_id": "crane", "jwks": null, "mooring": {"user": "crane"},
                "providers": [{"id": "tug"}],
            })
        );
        assert_eq!(file.get("scim_token"), None);

        // Each has to be named, one after the other.
        file["domains"] = json!(["quay.example"]);
        for (named, pointer, value) in [
            ("scim_token", "/scim_token", Value::Null),
            (
                "auth_settings.client_secret",
                "/auth_settings/client_secret",
                Value::Null,
            ),
            (
                "auth_settings.mooring.password",
                "/auth_settings/mooring/password",
                Value::Null,
            ),
            (
                "auth_settings.providers.*.secret",
                "/auth_settings/providers/0/secret",
                Value::Null,
            ),
            (
                "auth_settings.tokens.*",
                "/auth_settings/tokens",
                json!([null]),
            ),
        ] {
            let world = done(World::new(&["apps"], 1));
            read(&world, current.clone());
            let error = failure(&change(&world, "import", &file), 1);
            let said = format!("could lose `{named}`");
            assert!(error.contains(&said), "{said}: {error}");
            world.done();
            let (holder, name) = pointer.rsplit_once('/').unwrap_or_default();
            file.pointer_mut(holder)
                .unwrap_or_else(|| panic!("{holder}"))[name] = value;
        }
        read(&world, current.clone());
        let put = Expect::put(path(&world)).any_body();
        world.expect(put, 200, json!({"success": true}));
        current["domains"] = json!(["quay.example"]);
        read(&world, current);
        let report = data(&change(&world, "import", &file));
        assert_eq!(report[0]["result"], "updated");
        world.done();
    }
    // What stops a change when it is missing has to be missing.
    for name in ["domains", "auth_settings"] {
        let world = world(2);
        let current = with(there(), &format!("/{name}"), Value::Null);
        read(&world, current.clone());
        let file = data(&run(&world, &["export"]));
        assert_eq!(file.get(name), None);
        let file = without(file, "scim_token");
        let file = without(file, "/auth_settings/client_secret");
        // As it is, it changes nothing.
        read(&world, current);
        let report = data(&change(&world, "import", &file));
        assert_eq!(report[0]["result"], "unchanged");
        world.done();
    }
}

#[test]
fn a_refusal_says_which_access_is_missing() {
    let world = world(2);
    let answer = json!({"success": false, "data": {"message": "no", "errorCode": "AB03"}});
    world.expect(Expect::get(path(&world)).times(2), 403, answer);
    let error = failure(&run(&world, &["get"]), 1);
    assert!(
        error.contains("AB03") && error.contains("tenant's root"),
        "{error}"
    );
    world.done();
}

/// Once a real tenant had a secret in a place that no document names.
#[test]
fn a_domain_that_is_no_text_shows_nothing_of_itself() {
    let odd = json!([{"host": "harbour.example", "note": "s3cret-note"}, "pier.example"]);
    let world = world(3);
    read(&world, with(there(), "/domains", odd.clone()));
    let shown = data(&run(&world, &["get"]));
    assert_eq!(shown["domains"][0]["note"], "[redacted]");

    let words = ["update", "--domain", "pier.example"];
    read(&world, with(there(), "/domains", odd.clone()));
    let dry = run(&world, &[&words[..], &["--dry-run"]].concat());
    let said = dry.stderr_text();
    assert!(said.contains("remove the domain that is no text"), "{said}");

    // It cannot go back either.
    read(&world, with(there(), "/domains", odd));
    let words = ["update", "--client-secret-stdin", "--force"];
    let error = failure(&run_with(&world, &words, "s3cret-new-7"), 1);
    assert!(error.contains("`domains.0`"), "{error}");
    world.done();
}

// How the settings below `auth_settings` are compared, wherever a secret is in them.

/// The auth settings with these below `auth_settings`, and nothing else that a change could lose.
fn with_settings(settings: &Value) -> Value {
    json!({"auth_settings": settings, "domains": ["harbour.example"], "scim_token": "s3cret-scim-1"})
}

/// Gives `file` for `auth_settings` where the service has `before`, and `after` when it is asked again.
#[track_caller]
fn changed(before: &Value, file: &Value, after: &Value) -> Run {
    let world = world(1);
    read(&world, with_settings(before));
    let put = Expect::put(path(&world)).any_body();
    world.expect(put, 200, json!({"success": true}));
    read(&world, with_settings(after));
    let run = change(&world, "update", &json!({"auth_settings": file}));
    world.done();
    run
}

#[test]
fn a_secret_that_the_service_does_not_show_is_no_difference() {
    let own = |more: Value| {
        let mut settings = json!({"client_secret": "s3cret-client-1", "issuer": "crew"});
        for (name, value) in more.as_object().into_iter().flatten() {
            settings[name] = value.clone();
        }
        settings
    };
    let new = json!({"client_secret": "s3cret-client-2"});
    let password = |value: Value| own(json!({"mooring": {"user": "crane", "password": value}}));
    let new_password = json!({"mooring": {"password": "s3cret-word-2"}});
    let providers = |secret: Value| json!({"providers": [{"id": "tug", "secret": secret}]});
    let mut wrong = Vec::new();
    for (before, file, after) in [
        // A mask in a list, below an entry and as one.
        (
            own(providers(MASK.into())),
            providers("s3cret-tug-2".into()),
            own(providers("s3cr****-2".into())),
        ),
        (
            own(json!({"tokens": [MASK]})),
            json!({"tokens": ["s3cret-one", "s3cret-two"]}),
            own(json!({"tokens": [MASK, MASK]})),
        ),
        // One that is always null, empty or missing, or now one and then another of these.
        (
            own(json!({"client_secret": null})),
            new.clone(),
            own(json!({"client_secret": null})),
        ),
        (
            own(json!({"client_secret": null})),
            new.clone(),
            without(own(json!({})), "client_secret"),
        ),
        (
            own(json!({"client_secret": ""})),
            new.clone(),
            own(json!({"client_secret": null})),
        ),
        (
            password(Value::Null),
            new_password.clone(),
            password(Value::Null),
        ),
        (
            own(providers(Value::Null)),
            providers("s3cret-tug-2".into()),
            own(providers(Value::Null)),
        ),
        // An empty list, for which it has null.
        (
            own(json!({"claims": null})),
            json!({"claims": []}),
            own(json!({"claims": null})),
        ),
        // New ones, by the name or by the look, that it never shows.
        (
            own(json!({})),
            json!({"mooring": {"password": "s3cret-word"}, "pin": "s3cr3t9k2m4x7", "tokens": ["s3cret"]}),
            own(json!({})),
        ),
        // It is no secret, but looks like one.
        (
            own(json!({})),
            json!({"client_id": "7d0c5a52-93f1-4e0b-8a53-5f1f0f0e6b11"}),
            own(json!({})),
        ),
    ] {
        let run = changed(&before, &file, &after);
        if run.code() != Some(0) {
            wrong.push(format!("{before} and {file}: {}", run.stderr_text()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_setting_that_is_lost_or_not_taken_is_an_error() {
    let own = json!({
        "client_secret": "s3cret-client-1", "jwt_settings": {"iss": "https://login.harbour.example"},
    });
    let deep = |more: Value| with(own.clone(), "/mooring", more);
    let list = |entries: Value| with(own.clone(), "/providers", entries);
    let one = |id: &str, secret: Value| json!([{"id": id, "secret": secret}]);
    let mut wrong = Vec::new();
    for (before, file, after) in [
        // It is no secret, so the service would show it.
        (
            own.clone(),
            json!({"require_sso": true, "client_secret": "s3cret-client-1"}),
            own.clone(),
        ),
        (own.clone(), json!({"max_age": 30}), own.clone()),
        (
            own.clone(),
            json!({"jwt_settings": {"aud": "gateway"}}),
            own.clone(),
        ),
        (
            own.clone(),
            json!({"mooring": {"user": "crane", "password": "s3cret-word"}}),
            own.clone(),
        ),
        (
            own.clone(),
            json!({"registries": ["quay.example"]}),
            own.clone(),
        ),
        // It was shown as a mask, so there is none now.
        (
            with(own.clone(), "/client_secret", MASK.into()),
            json!({"client_secret": "s3cret-client-2"}),
            without(own.clone(), "client_secret"),
        ),
        (
            with(own.clone(), "/client_secret", MASK.into()),
            json!({"client_secret": "s3cret-client-2"}),
            with(own.clone(), "/client_secret", Value::Null),
        ),
        (
            deep(json!({"user": "crane", "password": MASK})),
            json!({"mooring": {"password": "s3cret-word-2"}}),
            deep(json!({"user": "crane"})),
        ),
        (
            list(one("tug", MASK.into())),
            json!({"providers": one("tug", "s3cret-tug-2".into())}),
            list(json!([{"id": "tug"}])),
        ),
        // The rest of a list counts, whatever is masked in it.
        (
            list(one("tug", MASK.into())),
            json!({"providers": one("tug", "s3cret-tug-2".into())}),
            list(one("raven", MASK.into())),
        ),
        (
            list(one("tug", MASK.into())),
            json!({"providers": one("tug", "s3cret-tug-2".into())}),
            list(json!([])),
        ),
        // One more or one less, although every other entry is right or can be hidden.
        (
            list(one("tug", MASK.into())),
            json!({"providers": one("tug", "s3cret-tug-2".into())}),
            list(json!([{"id": "tug", "secret": MASK}, {"id": "raven"}])),
        ),
        (
            own.clone(),
            json!({"tokens": ["s3cret-one", "s3cret-two"]}),
            with(own.clone(), "/tokens", json!([MASK])),
        ),
    ] {
        let run = changed(&before, &file, &after);
        let error = run.stderr_text();
        if run.code() != Some(1) || !error.contains("`auth_settings` is not what") {
            wrong.push(format!("{before} and {file}: {error}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_deep_secret_that_is_shown_as_nothing_has_to_be_named() {
    let mooring = "`auth_settings.mooring.password`";
    let provider = "`auth_settings.providers.*.secret`";
    for nothing in [Value::Null, json!("")] {
        let deep = json!({
            "client_secret": "s3cret-client-1", "mooring": {"user": "crane", "password": nothing},
        });
        let list = json!({
            "client_secret": "s3cret-client-1", "providers": [{"id": "tug", "secret": nothing}],
        });
        for (settings, file, wanted) in [
            (&deep, json!({"domains": ["quay.example"]}), mooring),
            (
                &deep,
                json!({"auth_settings": {"mooring": {"user": "tug"}}}),
                mooring,
            ),
            (&list, json!({"domains": ["quay.example"]}), provider),
            // The list takes the place of the old one, so what it lacks is gone.
            (
                &list,
                json!({"auth_settings": {"providers": [{"id": "raven"}]}}),
                provider,
            ),
        ] {
            for command in ["update", "import"] {
                let world = world(1);
                read(&world, with_settings(settings));
                let error = failure(&change(&world, command, &file), 1);
                for part in ["could lose", wanted, "null"] {
                    assert!(error.contains(part), "{part}: {error}");
                }
                world.done();
            }
        }
        // Null in the file says that there is none.
        for (settings, file) in [
            (&deep, json!({"mooring": {"user": "tug", "password": null}})),
            (
                &list,
                json!({"providers": [{"id": "raven", "secret": null}]}),
            ),
        ] {
            let mut after = settings.clone();
            for (name, value) in file.as_object().into_iter().flatten() {
                after[name] = value.clone();
            }
            data(&changed(settings, &file, &after));
        }
    }
    // An entry that stays as it is needs nothing, whatever another one needs.
    let before = json!({
        "client_secret": "s3cret-client-1",
        "providers": [{"id": "tug", "secret": null}, {"id": "raven"}],
    });
    let file = json!({"providers": [{"id": "tug", "secret": "s3cret-tug-2"}, {"id": "raven"}]});
    data(&changed(&before, &file, &before));
}

/// Unlike the client secret and the SCIM token, one that is deeper can be taken away.
#[test]
fn a_file_can_take_a_deep_secret_away() {
    for old in [MASK, "s3cret-word-1"] {
        for nothing in [Value::Null, json!("")] {
            let settings = |password: Value| {
                with_settings(&json!({
                    "client_secret": "s3cret-client-1",
                    "mooring": {"user": "crane", "password": password},
                }))
            };
            let world = world(1);
            read(&world, settings(old.into()));
            write(&world, settings(nothing.clone()));
            read(&world, settings(nothing.clone()));
            let file = json!({"auth_settings": {"mooring": {"password": nothing}}});
            data(&change(&world, "update", &file));
            world.done();
        }
    }
}

/// The form of a real tenant. Much in it is null and no secret.
#[test]
fn what_is_null_and_no_secret_stops_nothing() {
    let settings = json!({
        "allowed_registries": ["quay.example"], "ch_db": null, "disable_portkey_gateway": 0,
        "jwks": null, "jwks_url": "https://login.harbour.example/keys",
        "jwt_settings": {
            "algorithms": ["RS256"], "aud": null, "iss": "https://login.harbour.example",
            "required_claims": [],
        },
        "registry_credentials": {"username": "crane", "password": MASK},
    });
    let current = json!({
        "auth_settings": settings, "domains": [], "scim_token": null, "scim_settings": null,
        "session_settings": null, "encryption_settings": null,
    });
    let file = json!({
        "domains": ["quay.example"], "scim_token": null,
        "auth_settings": {
            "client_secret": null, "registry_credentials": {"password": "s3cret-registry-2"},
        },
    });
    let now = with(current.clone(), "/domains", json!(["quay.example"]));
    let password = "/auth_settings/registry_credentials/password";
    let body = with(now.clone(), password, "s3cret-registry-2".into());
    let body = json!({"auth_settings": body["auth_settings"], "domains": body["domains"]});
    for command in ["update", "import"] {
        let world = world(1);
        read(&world, current.clone());
        write(&world, body.clone());
        read(&world, now.clone());
        data(&change(&world, command, &file));
        world.done();
    }
}

/// Else the error would name `masked_password`, and a file with that would lose the password.
#[test]
fn a_masked_name_is_the_real_one_however_deep_it_is() {
    let settings = json!({
        "client_secret": "s3cret-client-1", "mooring": {"user": "crane", "masked_password": MASK},
        "providers": [{"id": "tug", "masked_secret": MASK}],
    });
    let world = world(2);
    read(&world, with_settings(&settings));
    let domains = json!({"domains": ["quay.example"]});
    let error = failure(&change(&world, "update", &domains), 1);
    assert!(
        error.contains("`auth_settings.mooring.password`"),
        "{error}"
    );

    let file = json!({
        "mooring": {"password": "s3cret-word-2"}, "providers": [{"id": "tug", "secret": "s3cret-tug-2"}],
    });
    read(&world, with_settings(&settings));
    write(
        &world,
        with_settings(&json!({
            "client_secret": "s3cret-client-1",
            "mooring": {"user": "crane", "password": "s3cret-word-2"},
            "providers": [{"id": "tug", "secret": "s3cret-tug-2"}],
        })),
    );
    read(&world, with_settings(&settings));
    data(&change(&world, "update", &json!({"auth_settings": file})));
    world.done();
}

/// A mask that is null hides nothing, and a switch with such a name is no mask.
#[test]
fn a_masked_name_without_a_mask_is_no_secret() {
    let settings = json!({"issuer": "crew", "masked_client_secret": null, "masked_mode": true});
    let world = world(1);
    read(&world, with_settings(&settings));
    let body = with_settings(&json!({
        "issuer": "tug", "client_secret": null, "masked_mode": true,
    }));
    write(&world, body);
    let after = with(settings, "/issuer", "tug".into());
    read(&world, with_settings(&after));
    let file = json!({"auth_settings": {"issuer": "tug", "client_secret": null}});
    data(&change(&world, "update", &file));
    world.done();
}
