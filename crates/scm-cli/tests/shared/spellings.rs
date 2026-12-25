use super::{DOMAINS, World, done};

/// Help of a shared command says how to type it in each domain, whichever name it was asked under.
#[test]
fn help_of_a_shared_command_ends_with_both_spellings() {
    let world = done(World::new(0));
    for (typed, path) in [
        ("objects", "objects"),
        ("obj", "objects"),
        ("objects tags", "objects tags"),
        ("objects tags list", "objects tags list"),
        ("obj tags ls", "objects tags list"),
        ("objects tags get", "objects tags get"),
        ("obj addresses rm", "objects addresses delete"),
        ("objects services", "objects services"),
        ("obj schedules ls", "objects schedules list"),
        ("objects regions create", "objects regions create"),
        ("identity", "identity"),
        ("identity auth-profiles ls", "identity auth-profiles list"),
        ("objects edl", "objects external-dynamic-lists"),
        ("obj edl rm", "objects external-dynamic-lists delete"),
        ("objects http-profiles", "objects http-profiles"),
        ("objects syslog-profiles", "objects syslog-profiles"),
        (
            "obj log-forwarding-profiles rm",
            "objects log-forwarding-profiles delete",
        ),
        ("objects quarantined-devices", "objects quarantined-devices"),
        (
            "obj quarantined-devices rm",
            "objects quarantined-devices delete",
        ),
        ("security", "security"),
        ("sec rules move", "security rules move"),
        ("sec url-access rm", "security url-access delete"),
        ("network", "network"),
        ("net ipsec-tunnels ls", "network ipsec-tunnels list"),
        ("setup", "setup"),
        ("setup folders rm", "setup folders delete"),
        ("setup snippets rm", "setup snippets delete"),
        ("setup variables", "setup variables"),
        ("setup variables ls", "setup variables list"),
        ("commit", "commit"),
    ] {
        // Of `setup`, only variables live in a folder. The others belong to the tenant and have no `--folder`, and nor
        // have the quarantined devices, so not all of `objects` does.
        let has_no_folder = path == "objects"
            || path.contains("quarantined-devices")
            || path.starts_with("setup") && !path.contains("variables");
        let scope = if has_no_folder {
            "What it touches does not depend on the domain."
        } else {
            "The folder decides what it touches, not the domain."
        };
        let end = format!("`scm firewalls {path}`, `scm sase {path}`.\n{scope}\n");
        for domain in ["firewalls", "ngfw", "sase"] {
            let help = world.run(&format!("{domain} {typed} --help"));
            let help = help.stdout_text();
            assert!(help.ends_with(&end), "{domain} {typed}: {help}");
            assert_eq!(help.matches(&end).count(), 1, "{domain} {typed}: {help}");
        }
    }
    world.done();
}

#[test]
fn help_of_a_domain_names_only_itself() {
    let world = done(World::new(0));
    for (domain, other) in [(DOMAINS[0], DOMAINS[1]), (DOMAINS[1], DOMAINS[0])] {
        let help = world.run(&format!("{domain} --help"));
        assert!(!help.stdout_text().contains(&format!("scm {other}")));
    }
    world.done();
}

/// An area with a part of one product says so in both domains, and nobody is sent to a command that is not there.
#[test]
fn help_of_setup_says_that_only_firewalls_has_devices() {
    let world = done(World::new(0));
    for domain in DOMAINS {
        let help = world.run(&format!("{domain} setup --help"));
        let says = "Only `scm firewalls setup` has `devices`. The other commands are the same: `scm firewalls setup`, \
                    `scm sase setup`.\n";
        assert!(help.stdout_text().contains(says), "{help:?}");
    }
    for words in ["", " list", " get"] {
        let help = world.run(&format!("firewalls setup devices{words} --help"));
        assert!(!help.stdout_text().contains("scm sase"), "{help:?}");
    }
    world.done();
}
