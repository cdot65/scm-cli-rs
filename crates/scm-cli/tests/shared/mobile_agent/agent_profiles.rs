//! Agent profiles have only a name and two secrets. Nobody has seen what the service sends for one.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{LAST_OF_SIGN_IN, list_of, path, sends, users};
use crate::{World, data, done, failure};

const CODE: &str = "invented-code-1";
const PASSWORD: &str = "invented-password-2";

/// With every field that the vendor documents, and with some that `scm` does not know.
fn profile() -> Value {
    json!({
        "name": "staff", "folder": "Mobile Users", "os": ["Windows", "iOS"], "source_user": ["any"],
        "save_user_credentials": "1", "third_party_vpn_clients": ["Cisco Systems VPN Adapter"],
        "certificate": {"criteria": {"certificate_profile": "users"}}, "client_certificate": {"local": "laptop"},
        "agent_ui": {
            "agent_user_override_timeout": 5, "max_agent_user_overrides": 2, "passcode": CODE,
            "uninstall_password": PASSWORD, "welcome_page": {"page": "factory-default"},
        },
        "authentication_override": {
            "accept_cookie": {"cookie_lifetime": {"lifetime_in_hours": 24}},
            "cookie_encrypt_decrypt_cert": "cookies", "generate_cookie": true,
        },
        "custom_checks": {"criteria": {"plist": [{"name": "one", "negate": false}]}},
        "gateways": {"external": {"list": [{"name": "east", "choice": {"fqdn": "east.example"}, "manual": false}]}},
        "gp_app_config": {"config": [{"name": "connect-method", "value": ["user-logon"]}]},
        "hip_collection": {"collect_hip_data": true, "max_wait_time": 20},
        "internal_host_detection": {"hostname": "in.example", "ip_address": "192.0.2.1"},
        "internal_host_detection_v6": {"hostname": "in6.example", "ip_address": "2001:db8::1"},
        "machine_account_exists_with_serialno": {"no": {}},
        "not_known_to_scm": {"deep": [1]},
    })
}

fn without_ui() -> Value {
    json!({"name": "guests", "os": ["Mac"], "source_user": ["guest"]})
}

#[track_caller]
fn run(world: &World, words: &str, stdin: &str) -> Run {
    let run = world.run_with(
        &format!("sase mobile-agent agent-profiles {words} --output json"),
        stdin,
    );
    for text in [run.stdout_text(), run.stderr_text()] {
        assert!(!text.contains(CODE) && !text.contains(PASSWORD), "{text}");
    }
    run
}

/// Expects `scm` to look for one. No call reads one by itself, so `scm` reads all.
fn find(world: &World, there: &Value) {
    world.expect(users(&path("agent-profiles"), "200"), list_of(there));
}

fn put(body: &Value) -> Expect {
    sends(Expect::put(path("agent-profiles")), body)
}

fn post(body: &Value) -> Expect {
    sends(Expect::post(path("agent-profiles")), body)
}

#[test]
fn a_profile_has_every_everyday_command_and_its_secrets_are_hidden() {
    let world = done(World::new(9));
    let there = profile();
    let mut shown = there.clone();
    shown["agent_ui"]["passcode"] = "[redacted]".into();
    shown["agent_ui"]["uninstall_password"] = "[redacted]".into();
    world.expect(users(&path("agent-profiles"), "100"), list_of(&there));
    assert_eq!(data(&run(&world, "list", "")), json!([shown]));
    find(&world, &there);
    assert_eq!(data(&run(&world, "get staff", "")), shown);
    find(&world, &there);
    let pretty = world.run("sase mobile-agent agent-profiles get staff");
    let text = pretty.stdout_text();
    assert!(text.contains("Agent options:"), "{text}");
    assert!(!text.contains(CODE) && !text.contains(PASSWORD), "{text}");

    let new = json!({
        "name": "guests", "os": ["Mac"], "source_user": ["guest"], "save_user_credentials": "0",
        "third_party_vpn_clients": ["PAN-Adapter"], "certificate": {"criteria": {"certificate_profile": "users"}},
        "client_certificate": {"local": "laptop"},
    });
    world.expect(post(&new), new.clone());
    find(&world, &new);
    let created = run(
        &world,
        "create --name guests --os Mac --source-user guest --save-user-credentials 0 --third-party-vpn-client \
         PAN-Adapter --certificate users --client-certificate laptop",
        "",
    );
    assert_eq!(data(&created), new);

    // The answer to a change is empty, so the item is read again.
    let mut other = without_ui();
    find(&world, &other);
    other["os"] = json!(["Linux", "iOS"]);
    world.expect_empty(put(&other));
    find(&world, &other);
    let updated = run(&world, "update guests --os Linux --os iOS", "");
    assert_eq!(data(&updated), other);

    find(&world, &there);
    let bare = json!({"name": "staff", "os": ["Linux"]});
    world.expect_empty(put(
        &json!({"name": "staff", "os": ["Linux"], "agent_ui": null}),
    ));
    find(&world, &bare);
    let replaced = run(
        &world,
        "replace staff --file -",
        "{os: [Linux], agent_ui: null}",
    );
    assert_eq!(data(&replaced), bare);

    find(&world, &there);
    world.expect_empty(
        Expect::delete(path("agent-profiles"))
            .query("name", "staff")
            .query("folder", "Mobile Users"),
    );
    let deleted = run(&world, "delete staff --force", "");
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    for run in [created, updated, replaced, deleted] {
        let said = run.stderr_text();
        assert!(said.ends_with(LAST_OF_SIGN_IN), "{said}");
    }

    find(&world, &there);
    let error = failure(&run(&world, "get nowhere", ""), 1);
    assert!(error.contains("there is no agent profile"), "{error}");
    world.done();
}

#[test]
fn an_unchanged_export_is_unchanged_unless_it_has_secrets() {
    let world = done(World::new(4));
    find(&world, &without_ui());
    let file = data(&run(&world, "export", ""));
    find(&world, &without_ui());
    let same = run(&world, "import --file -", &file.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");

    // The marks have to go first.
    find(&world, &profile());
    let mut file = data(&run(&world, "export", ""));
    assert_eq!(file[0]["agent_ui"]["passcode"], "[redacted]");
    let error = failure(&run(&world, "import --file -", &file.to_string()), 1);
    assert!(error.contains("[redacted]"), "{error}");
    file[0]["agent_ui"]["passcode"] = CODE.into();
    file[0]["agent_ui"]["uninstall_password"] = PASSWORD.into();
    find(&world, &profile());
    let same = run(&world, "import --file -", &file.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");
    world.done();
}

/// The service may leave the secrets out, or send a text of its own for one. Nothing of that goes back.
#[test]
fn each_change_needs_both_secrets_again() {
    let mut left_out = profile();
    let mut empty = profile();
    let mut masked = profile();
    for secret in ["passcode", "uninstall_password"] {
        left_out["agent_ui"][secret] = Value::Null;
        empty["agent_ui"][secret] = "".into();
        masked["agent_ui"][secret] = "********".into();
    }
    left_out["agent_ui"] = json!({"max_agent_user_overrides": 2});
    for there in [profile(), left_out, empty, masked] {
        let world = done(World::new(3));
        for words in [
            "update staff --os Mac",
            "update staff --os Mac --passcode-stdin",
        ] {
            find(&world, &there);
            let error = failure(&run(&world, words, CODE), 1);
            assert!(error.contains("agent_ui"), "{error}");
        }
        find(&world, &there);
        let file = json!({
            "name": "staff", "os": ["Mac"], "agent_ui": {"passcode": CODE, "uninstall_password": null},
        });
        let dry = run(&world, "import --dry-run --file -", &file.to_string());
        assert_eq!(data(&dry)[0]["result"], "would update");
        world.done();
    }
}

/// Neither a secret nor the object that has both goes away without a word.
#[test]
fn a_profile_loses_its_secrets_only_if_the_file_says_so() {
    let world = done(World::new(4));
    for words in ["replace staff", "replace staff --dry-run"] {
        find(&world, &profile());
        let error = failure(&run(&world, &format!("{words} --file -"), "os: [Linux]"), 1);
        assert!(
            error.contains("`agent_ui.passcode`")
                && error.contains("`agent_ui.uninstall_password`")
                && error.contains("null"),
            "{error}"
        );
    }
    find(&world, &profile());
    let file = "{name: staff, os: [Linux]}";
    let import = run(&world, "import --file -", file);
    assert_eq!(import.code(), Some(1));
    let said = data_of_failure(&import);
    assert!(said.contains("agent_ui"), "{said}");
    // One that has none needs no word.
    find(&world, &without_ui());
    let dry = run(&world, "replace guests --dry-run --file -", "os: [Linux]");
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    world.done();
}

#[test]
fn both_secrets_can_come_from_files() {
    let world = done(World::new(1));
    let secret = |name: &str, text: &str| done(world.sandbox.write_config(name, text));
    let code = secret("code", CODE);
    let password = secret("password", PASSWORD);
    let there = profile();
    let mut other = there.clone();
    other["agent_ui"]["passcode"] = "invented-code-3".into();
    find(&world, &other);
    world.expect_empty(put(&there));
    find(&world, &there);
    let words = format!(
        "update staff --passcode-file {} --uninstall-password-file {}",
        code.display(),
        password.display()
    );
    let updated = run(&world, &words, "");
    assert_eq!(data(&updated)["agent_ui"]["passcode"], "[redacted]");
    for flag in ["passcode", "uninstall-password"] {
        let error = failure(&run(&world, &format!("update staff --{flag} x"), ""), 2);
        assert!(error.contains("unexpected argument"), "{error}");
    }
    world.done();
}

#[test]
fn a_new_profile_needs_a_word_on_both_secrets() {
    let world = done(World::new(1));
    for ui in [
        json!({}),
        json!({"passcode": CODE}),
        json!({"passcode": CODE, "uninstall_password": ""}),
    ] {
        let file = json!({"name": "staff", "agent_ui": ui}).to_string();
        let error = failure(&run(&world, "create --file -", &file), 1);
        assert!(
            error.contains("needs `agent_ui.") && error.contains("null where there is none"),
            "{error}"
        );
    }
    // An import of a new one, too.
    let file = json!({"name": "new", "agent_ui": {"passcode": CODE}}).to_string();
    find(&world, &profile());
    let import = run(&world, "import --file -", &file);
    assert_eq!(import.code(), Some(1));
    let said = data_of_failure(&import);
    assert!(said.contains("agent_ui.uninstall_password"), "{said}");
    let file = json!({"name": "new", "agent_ui": {"passcode": null, "uninstall_password": null}});
    let dry = run(&world, "create --dry-run --file -", &file.to_string());
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    world.done();
}

fn data_of_failure(run: &Run) -> String {
    format!("{}{}", run.stdout_text(), run.stderr_text())
}

/// A service that takes a change and does something else with it is no success.
#[test]
fn a_change_that_the_service_did_not_make_is_an_error() {
    let world = done(World::new(1));
    let there = without_ui();
    let mut asked = there.clone();
    asked["os"] = json!(["Linux"]);
    find(&world, &there);
    world.expect_empty(put(&asked));
    find(&world, &there);
    let error = failure(&run(&world, "update guests --os Linux", ""), 1);
    assert!(
        error.contains("the service changed") && error.contains("`os` is not what was asked for"),
        "{error}"
    );
    world.done();
}

#[test]
fn what_the_service_would_refuse_is_refused_before_a_request() {
    let world = done(World::new(0));
    let both = json!({"fqdn": "a.example", "ip": {"ipv4": "192.0.2.1"}});
    for (file, says) in [
        (
            json!({"name": "a", "os": ["windows"]}),
            "each `os` must be one of",
        ),
        (
            json!({"name": "a", "gateways": {"internal": {"list": [{"name": "b", "choice": both}]}}}),
            "`gateways.internal.list` has both",
        ),
        (
            json!({"name": "a", "authentication_override": {"accept_cookie": {"cookie_lifetime": {
                "lifetime_in_days": 1, "lifetime_in_hours": 1,
            }}}}),
            "cookie_lifetime.lifetime_in_days",
        ),
        (
            json!({"name": "a", "machine_account_exists_with_serialno": {"yes": {}, "no": {}}}),
            "machine_account_exists_with_serialno.yes",
        ),
        (json!({"name": "a", "folder": "All"}), "is from elsewhere"),
    ] {
        let error = failure(
            &run(&world, "create --dry-run --file -", &file.to_string()),
            1,
        );
        assert!(error.contains(says), "{says}: {error}");
    }
    world.done();
}
