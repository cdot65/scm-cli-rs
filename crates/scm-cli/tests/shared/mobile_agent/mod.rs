//! `sase mobile-agent`: how mobile users sign in and connect, and which of their traffic goes through the tunnel. Only
//! `sase` has it, and only its lists were read with a real tenant.

mod agent_profiles;
mod auth_settings;
mod forwarding;
mod forwarding_profiles;
mod settings;
mod tunnel_profiles;

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{World, data, done, failure, page, whole};

const AGENT: &str = "/config/mobile-agent/v1";
/// Each change ends with it.
const LAST: &str = "this can change which traffic of mobile users goes through the tunnel; a change is not live before \
                    it is pushed, with `scm sase commit`\n";

fn path(resource: &str) -> String {
    format!("{AGENT}/{resource}")
}

/// The request for a page. The service has all of it in this one folder.
fn users(path: &str, limit: &str) -> Expect {
    whole(path, limit).query("folder", "Mobile Users")
}

fn list_of(item: &Value) -> Value {
    page(0, std::slice::from_ref(item), 1)
}

/// Each change of what decides how users sign in ends with it, and each change of settings of the whole tenant.
const LAST_OF_SIGN_IN: &str = "this can change how mobile users sign in and connect; a change is not live before it is \
                               pushed, with `scm sase commit`\n";
const LAST_FOR_ALL: &str = "this is for all mobile users of the tenant; a change is not live before it is pushed, with \
                            `scm sase commit`\n";

/// A change or a new item, whose folder is beside the body.
fn sends(request: Expect, body: &Value) -> Expect {
    let mut body = body.clone();
    body.as_object_mut().map(|fields| fields.remove("folder"));
    request.query("folder", "Mobile Users").json(body)
}

/// The answer to a request that made or changed `item`: a list with nothing else, and no total.
fn alone(item: &Value) -> Value {
    json!([item])
}

/// As a real tenant answers for other configuration.
fn not_there() -> Value {
    json!({"_errors": [{"code": "API_I00013", "message": "Your configuration is not valid"}]})
}

#[test]
fn only_sase_has_the_area_and_its_help_says_what_was_tried() {
    let world = done(World::new(0));
    let help = |words: &str| {
        let run = world.run(&format!("sase mobile-agent {words} --help"));
        let text = run.stdout_text().into_owned();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let area = help("");
    for text in [
        "Not tried: turning on mobile users",
        "agent-profiles",
        "agent-versions",
        "auth-settings",
        "enablement",
        "forwarding-destinations",
        "forwarding-profiles",
        "forwarding-proxies",
        "forwarding-source-apps",
        "forwarding-user-locations",
        "global-settings",
        "infrastructure-settings",
        "locations",
        "tunnel-profiles",
    ] {
        assert!(area.contains(text), "{text}: {area}");
    }
    assert!(!area.contains("firewalls"), "{area}");
    for resource in [
        "agent-profiles",
        "auth-settings",
        "forwarding-destinations",
        "forwarding-profiles",
        "forwarding-proxies",
        "forwarding-source-apps",
        "forwarding-user-locations",
        "tunnel-profiles",
    ] {
        for command in ["update", "replace", "import", "delete"] {
            let help = help(&format!("{resource} {command}"));
            assert!(
                help.contains("mobile users"),
                "{resource} {command}: {help}"
            );
            // The service has only the one folder.
            assert!(!help.contains("--folder"), "{resource} {command}: {help}");
        }
    }
    // Only a change can give a new name.
    for (command, about_names) in [("update", true), ("delete", false)] {
        let help = help(&format!("forwarding-destinations {command}"));
        assert_eq!(help.contains("a new name"), about_names, "{help}");
        assert_eq!(help.contains("may then send"), !about_names, "{help}");
    }
    let error = failure(&world.run("firewalls mobile-agent agent-versions list"), 2);
    assert!(
        error.contains("only `scm sase` has this: use `scm sase mobile-agent`"),
        "{error}"
    );
    world.done();
}

#[test]
fn agent_versions_are_plain_texts() {
    let world = done(World::new(4));
    let versions = path("agent-versions");
    let all = || json!({"agent_versions": ["6.2.4", "6.3.0-c10"]});

    world.expect(Expect::get(&versions), all());
    let list = world.run("sase mobile-agent agent-versions list --output json");
    assert_eq!(
        data(&list),
        json!([{"version": "6.2.4"}, {"version": "6.3.0-c10"}])
    );

    world.expect(Expect::get(&versions), all());
    let one = world.run("sase mobile-agent agent-versions get 6.3.0-c10 --output json");
    assert_eq!(data(&one), json!({"version": "6.3.0-c10"}));

    world.expect(Expect::get(&versions), all());
    let error = failure(&world.run("sase mobile-agent agent-versions get 6.3.0"), 1);
    assert!(error.contains("there is no agent version"), "{error}");

    // An answer without the list is not an empty list.
    world.expect(Expect::get(&versions), json!({}));
    failure(&world.run("sase mobile-agent agent-versions list"), 1);
    world.done();
}
