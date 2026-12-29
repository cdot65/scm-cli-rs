//! Agent profiles have only a name and two secrets. The service sends each that there is, encrypted, and it answers a
//! change with a list of one.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{LAST_OF_SIGN_IN, alone, list_of, path, sends, users};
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
    world.expect(post(&new), alone(&new));
    find(&world, &new);
    let created = run(
        &world,
        "create --name guests --os Mac --source-user guest --save-user-credentials 0 --third-party-vpn-client \
         PAN-Adapter --certificate users --client-certificate laptop",
        "",
    );
    assert_eq!(data(&created), new);

    // The item is read again, because the answer can also be empty.
    let mut other = without_ui();
    find(&world, &other);
    other["os"] = json!(["Linux", "iOS"]);
    world.expect(put(&other), alone(&other));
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

/// What the service shows in any other form than its encrypted one never goes back.
#[test]
fn each_change_needs_both_secrets_again() {
    let mut empty = profile();
    let mut masked = profile();
    for secret in ["passcode", "uninstall_password"] {
        empty["agent_ui"][secret] = "".into();
        masked["agent_ui"][secret] = "********".into();
    }
    for there in [profile(), empty, masked] {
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

/// The form in which a real service showed both on 2026-12-26, and took them back.
#[test]
fn an_encrypted_secret_goes_back_unless_the_file_has_a_word_on_it() {
    const SHOWN: [(&str, &str); 2] = [
        ("passcode", "-AQ==petrel/Code+1=="),
        ("uninstall_password", "-AQ==petrel/Password+2=="),
    ];
    let mut there = profile();
    let mut bare = profile();
    for (secret, text) in SHOWN {
        there["agent_ui"][secret] = text.into();
        bare["agent_ui"].as_object_mut().unwrap().remove(secret);
    }
    let changed = |secrets: [Value; 2]| {
        let mut changed = there.clone();
        changed["os"] = json!(["Mac"]);
        let [code, password] = secrets;
        changed["agent_ui"]["passcode"] = code;
        changed["agent_ui"]["uninstall_password"] = password;
        changed
    };
    let kept = SHOWN.map(|(_, text)| json!(text));
    let mut file = bare.clone();
    file["os"] = json!(["Mac"]);
    let mut new_code = file.clone();
    new_code["agent_ui"]["passcode"] = CODE.into();
    let mut no_code = file.clone();
    no_code["agent_ui"]["passcode"] = Value::Null;
    let replace = "replace staff --file -";
    let import = "import --file -";
    for (words, stdin, body) in [
        ("update staff --os Mac", Value::Null, changed(kept.clone())),
        (replace, file.clone(), changed(kept.clone())),
        (import, file, changed(kept.clone())),
        (import, new_code, changed([CODE.into(), kept[1].clone()])),
        (replace, no_code, changed([Value::Null, kept[1].clone()])),
    ] {
        let world = done(World::new(1));
        find(&world, &there);
        world.expect(put(&body), alone(&body));
        find(&world, &body);
        let run = run(&world, words, &stdin.to_string());
        assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
        let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
        assert!(!shown.contains("petrel"), "{shown}");
        world.done();
    }

    let world = done(World::new(2));
    find(&world, &there);
    let same = run(&world, import, &bare.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");
    // Without `agent_ui` the file says nothing of what else goes.
    find(&world, &there);
    let error = failure(&run(&world, replace, "{\"os\": [\"Mac\"]}"), 1);
    assert!(error.contains("`agent_ui.passcode`"), "{error}");
    let error = failure(&run(&world, import, &there.to_string()), 1);
    assert!(
        error.contains("`agent_ui.passcode` begins with `-AQ==`"),
        "{error}"
    );
    world.done();
}

/// The service gives every profile a welcome page in `agent_ui`, and shows no secret there because it has none.
#[test]
fn a_profile_without_a_secret_can_change_without_a_word_on_one() {
    let mut there = without_ui();
    there["agent_ui"] = json!({"welcome_page": {"page": "factory-default"}});
    let mut other = there.clone();
    other["os"] = json!(["Linux"]);

    let world = done(World::new(4));
    find(&world, &there);
    // Nothing in the request speaks of a secret.
    world.expect(put(&other), alone(&other));
    find(&world, &other);
    let updated = run(&world, "update guests --os Linux", "");
    assert_eq!(data(&updated), other);

    // It adds the page again.
    find(&world, &there);
    world.expect(
        put(&json!({"name": "guests", "os": ["Linux"]})),
        alone(&other),
    );
    let mut now = other.clone();
    now.as_object_mut().unwrap().remove("source_user");
    find(&world, &now);
    let replaced = run(&world, "replace guests --file -", "os: [Linux]");
    assert_eq!(data(&replaced), now);

    // An export is a file for a change.
    find(&world, &there);
    world.expect(put(&other), alone(&other));
    find(&world, &other);
    let import = run(&world, "import --file -", &other.to_string());
    assert_eq!(data(&import)[0]["result"], "updated");

    // A first secret needs no word on the other one.
    let mut with_code = there.clone();
    with_code["agent_ui"]["passcode"] = CODE.into();
    find(&world, &there);
    world.expect(put(&with_code), alone(&with_code));
    find(&world, &with_code);
    let updated = run(&world, "update guests --passcode-stdin", CODE);
    assert_eq!(data(&updated)["agent_ui"]["passcode"], "[redacted]");
    world.done();
}

/// The default page can come back, but not the one that was to go.
#[test]
fn a_welcome_page_that_the_service_keeps_is_an_error() {
    let world = done(World::new(3));
    let mut there = without_ui();
    there["agent_ui"] =
        json!({"welcome_page": {"page": "company"}, "agent_user_override_timeout": 5});
    let mut asked = there.clone();
    asked["agent_ui"]["welcome_page"] = Value::Null;
    let file = json!({"name": "guests", "agent_ui": {"welcome_page": null}}).to_string();
    find(&world, &there);
    world.expect(put(&asked), alone(&there));
    find(&world, &there);
    let import = run(&world, "import --file -", &file);
    assert_eq!(import.code(), Some(1), "{import:?}");
    let said = data_of_failure(&import);
    assert!(
        said.contains("`agent_ui` is not what was asked for"),
        "{said}"
    );

    find(&world, &there);
    world.expect(put(&without_ui()), alone(&there));
    find(&world, &there);
    let file = without_ui().to_string();
    let error = failure(&run(&world, "replace guests --file -", &file), 1);
    assert!(
        error.contains("`agent_ui` is not what was asked for"),
        "{error}"
    );

    let mut now = there.clone();
    now["agent_ui"] = json!({"welcome_page": {"page": "factory-default"}});
    find(&world, &there);
    world.expect(put(&without_ui()), alone(&now));
    find(&world, &now);
    let replaced = run(&world, "replace guests --file -", &file);
    assert_eq!(data(&replaced), now);
    world.done();
}

/// `profile` as the service has it: with options of its own, in another order.
fn completed(profile: &Value) -> Value {
    let mut profile = profile.clone();
    let given = profile["gp_app_config"]["config"].take();
    let mut options: Vec<Value> = given.as_array().into_iter().flatten().cloned().collect();
    options.reverse();
    for (name, value) in [
        ("connect-method", "user-logon"),
        ("log-gateway", "no"),
        ("tls-mode", "auto"),
    ] {
        if !options.iter().any(|option| option["name"] == name) {
            options.insert(0, json!({"name": name, "value": [value]}));
        }
    }
    profile["gp_app_config"] = json!({"config": options});
    profile
}

fn with_options(options: &Value) -> Value {
    let mut profile = without_ui();
    profile["gp_app_config"] = json!({"config": options});
    profile
}

#[test]
fn an_option_that_the_service_adds_is_no_difference() {
    let given = with_options(&json!([
        {"name": "connect-method", "value": ["on-demand"]}, {"name": "tls-mode", "value": ["tls"]},
    ]));
    for asked in [given, with_options(&json!([])), without_ui()] {
        let world = done(World::new(6));
        let there = completed(&asked);
        let file = asked.to_string();

        world.expect(post(&asked), alone(&there));
        find(&world, &there);
        let created = run(&world, "create --file -", &file);
        assert_eq!(data(&created), there, "{asked}");

        find(&world, &json!({"name": "other"}));
        world.expect(post(&asked), alone(&there));
        find(&world, &there);
        let imported = run(&world, "import --file -", &file);
        assert_eq!(data(&imported)[0]["result"], "created", "{asked}");
        find(&world, &there);
        let again = run(&world, "import --file -", &file);
        assert_eq!(data(&again)[0]["result"], "unchanged", "{asked}");

        // A flag changes something else, and all options go along.
        let mut other = there.clone();
        other["os"] = json!(["Linux"]);
        let mut now = other.clone();
        now["gp_app_config"]["config"]
            .as_array_mut()
            .unwrap()
            .reverse();
        find(&world, &there);
        world.expect(put(&other), alone(&now));
        find(&world, &now);
        let updated = run(&world, "update guests --os Linux", "");
        assert_eq!(data(&updated), now, "{asked}");

        // A file has the whole list.
        let mut before = there.clone();
        before["gp_app_config"]["config"][0]["value"] = json!(["old"]);
        before["os"] = json!(["Linux"]);
        find(&world, &before);
        world.expect(put(&asked), alone(&there));
        find(&world, &there);
        let replaced = run(&world, "replace guests --file -", &file);
        assert_eq!(data(&replaced), there, "{asked}");

        let mut changed = asked.clone();
        changed["os"] = json!(["Linux"]);
        find(&world, &there);
        let mut body = changed.clone();
        if asked.get("gp_app_config").is_none() {
            body["gp_app_config"] = there["gp_app_config"].clone();
        }
        world.expect(put(&body), alone(&other));
        find(&world, &other);
        let imported = run(&world, "import --file -", &changed.to_string());
        assert_eq!(data(&imported)[0]["result"], "updated", "{asked}");
        world.done();
    }
}

#[test]
fn an_option_that_was_given_has_to_be_there_with_its_value() {
    let asked = with_options(&json!([
        {"name": "connect-method", "value": ["on-demand"]}, {"name": "of-ours", "value": ["yes"]},
    ]));
    let mut missing = completed(&asked);
    let options = missing["gp_app_config"]["config"].as_array_mut().unwrap();
    options.retain(|option| option["name"] != "of-ours");
    let mut other = completed(&asked);
    let options = other["gp_app_config"]["config"].as_array_mut().unwrap();
    for option in options {
        if option["name"] == "of-ours" {
            option["value"] = json!(["no"]);
        }
    }
    let file = asked.to_string();
    for now in [missing, other] {
        let world = done(World::new(3));
        world.expect(post(&asked), alone(&now));
        find(&world, &now);
        let created = run(&world, "create --file -", &file);
        // `import` sees the difference, and so does the look after its change.
        find(&world, &now);
        world.expect(put(&asked), alone(&now));
        find(&world, &now);
        let imported = run(&world, "import --file -", &file);
        find(&world, &now);
        world.expect(put(&asked), alone(&now));
        find(&world, &now);
        let replaced = run(&world, "replace guests --file -", &file);
        for run in [created, imported, replaced] {
            assert_eq!(run.code(), Some(1), "{now}");
            let said = data_of_failure(&run);
            assert!(
                said.contains("`gp_app_config` is not what was asked for"),
                "{said}"
            );
        }
        world.done();
    }
}

#[test]
fn the_help_says_that_an_option_left_out_is_no_difference() {
    let world = done(World::new(0));
    let help = run(&world, "import --help", "")
        .stdout_text()
        .replace('\n', " ");
    assert!(
        help.contains("that a file leaves out is no difference"),
        "{help}"
    );
    world.done();
}

#[test]
fn a_second_value_for_a_given_option_is_a_difference() {
    let asked = with_options(&json!([{"name": "tls-mode", "value": ["tls"]}]));
    let mut there = completed(&asked);
    let options = there["gp_app_config"]["config"].as_array_mut().unwrap();
    options.push(json!({"name": "tls-mode", "value": ["auto"]}));
    let world = done(World::new(2));
    world.expect(post(&asked), alone(&there));
    find(&world, &there);
    let error = failure(&run(&world, "create --file -", &asked.to_string()), 1);
    assert!(
        error.contains("`gp_app_config` is not what was asked for"),
        "{error}"
    );
    find(&world, &there);
    let plan = run(&world, "import --file - --dry-run", &asked.to_string());
    assert_eq!(data(&plan)[0]["result"], "would update");
    world.done();
}

/// The service takes `tunnel-mtu` only as a number and answers with a text.
#[test]
fn a_number_that_comes_back_as_a_text_is_no_difference() {
    let asked = with_options(&json!([{"name": "tunnel-mtu", "value": [1300]}]));
    let text = |value: &str| {
        completed(&with_options(
            &json!([{"name": "tunnel-mtu", "value": [value]}]),
        ))
    };
    let world = done(World::new(3));
    let file = asked.to_string();
    world.expect(post(&asked), alone(&text("1300")));
    find(&world, &text("1300"));
    let created = run(&world, "create --file -", &file);
    assert_eq!(data(&created), text("1300"));
    find(&world, &text("1300"));
    let again = run(&world, "import --file -", &file);
    assert_eq!(data(&again)[0]["result"], "unchanged");
    find(&world, &text("1400"));
    world.expect(put(&asked), alone(&text("1400")));
    find(&world, &text("1400"));
    let error = failure(&run(&world, "replace guests --file -", &file), 1);
    assert!(
        error.contains("`gp_app_config` is not what was asked for"),
        "{error}"
    );
    world.done();
}

#[test]
fn an_option_that_is_no_object_is_no_bug_of_scm() {
    let there = completed(&without_ui());
    for option in [json!("tls-mode"), json!(5), json!(["a"])] {
        let file = with_options(&json!([option])).to_string();
        let world = done(World::new(2));
        for words in ["replace guests", "import"] {
            find(&world, &there);
            let run = run(&world, &format!("{words} --file - --dry-run"), &file);
            assert!(
                !run.stderr_text().contains("has a bug"),
                "{}",
                run.stderr_text()
            );
        }
        world.done();
    }
}

/// The service gives its own values to what a request leaves out.
#[test]
fn what_the_service_fills_in_is_no_difference() {
    let asked = without_ui();
    let mut there = completed(&asked);
    there["agent_ui"] = json!({"welcome_page": {"page": "factory-default"}});
    there["authentication_override"] = json!({});
    there["gateways"] = json!({"external": {"list": [{"name": "All", "fqdn": "gw.example.com"}]}});
    there["hip_collection"] = json!({"collect_hip_data": true});
    there["save_user_credentials"] = "1".into();
    let world = done(World::new(3));
    world.expect(post(&asked), alone(&there));
    find(&world, &there);
    let created = run(&world, "create --file -", &asked.to_string());
    assert_eq!(data(&created), there);
    find(&world, &there);
    world.expect(put(&asked), alone(&there));
    find(&world, &there);
    let replaced = run(&world, "replace guests --file -", &asked.to_string());
    assert_eq!(data(&replaced), there);

    let mut other = asked.clone();
    other["save_user_credentials"] = "0".into();
    find(&world, &there);
    world.expect(put(&other), alone(&there));
    find(&world, &there);
    let error = failure(
        &run(&world, "replace guests --file -", &other.to_string()),
        1,
    );
    assert!(
        error.contains("`save_user_credentials` is not what was asked for"),
        "{error}"
    );
    world.done();
}

/// A real service refuses more than two, also those that it sent.
#[test]
fn a_refusal_of_many_options_says_what_is_known() {
    let there = completed(&without_ui());
    let mut other = there.clone();
    other["os"] = json!(["Linux"]);
    let world = done(World::new(2));
    find(&world, &there);
    world.expect_status(put(&other), 400, json!({}));
    let error = failure(&run(&world, "update guests --os Linux", ""), 1);
    assert!(
        error.contains("(HTTP 400)") && error.contains("at most two options"),
        "{error}"
    );
    let two = with_options(&json!([{"name": "a", "value": ["b"]}, {"name": "c", "value": ["d"]}]));
    world.expect_status(post(&two), 400, json!({}));
    let error = failure(&run(&world, "create --file -", &two.to_string()), 1);
    assert!(!error.contains("options"), "{error}");
    world.done();
}

/// Only the secret that is there is asked for.
#[test]
fn a_profile_with_one_secret_needs_only_that_one_again() {
    let mut there = profile();
    there["agent_ui"]
        .as_object_mut()
        .unwrap()
        .remove("uninstall_password");
    let mut other = there.clone();
    other["os"] = json!(["Mac"]);
    let world = done(World::new(3));
    find(&world, &there);
    let error = failure(&run(&world, "update staff --os Mac", ""), 1);
    assert!(error.contains("`agent_ui.passcode`"), "{error}");
    find(&world, &there);
    let file = r#"{"os": ["Mac"], "agent_ui": {"max_agent_user_overrides": 3}}"#;
    let error = failure(&run(&world, "replace staff --file -", file), 1);
    assert!(error.contains("`agent_ui.passcode`"), "{error}");
    find(&world, &there);
    world.expect(put(&other), alone(&other));
    find(&world, &other);
    let updated = run(&world, "update staff --os Mac --passcode-stdin", CODE);
    assert_eq!(updated.code(), Some(0), "{}", updated.stderr_text());
    world.done();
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

#[test]
fn an_answer_without_exactly_one_profile_says_that_the_service_may_have_acted() {
    let there = without_ui();
    for answer in [json!([]), json!([there, there])] {
        let world = done(World::new(2));
        world.expect(post(&there), answer.clone());
        let words = "create --name guests --os Mac --source-user guest";
        let created = run(&world, words, "");
        let mut other = there.clone();
        other["os"] = json!(["Linux"]);
        find(&world, &there);
        world.expect(put(&other), answer.clone());
        let updated = run(&world, "update guests --os Linux", "");
        for run in [created, updated] {
            let error = failure(&run, 1);
            assert!(
                error.contains("exactly one agent profile")
                    && error.contains("may already have acted"),
                "{answer}: {error}"
            );
        }
        world.done();
    }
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
