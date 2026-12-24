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
        ("setup", "setup"),
        ("setup folders rm", "setup folders delete"),
        ("setup snippets rm", "setup snippets delete"),
        ("setup variables", "setup variables"),
        ("setup variables ls", "setup variables list"),
        ("commit", "commit"),
    ] {
        // Of `setup`, only variables live in a folder. The others belong to the tenant and have no `--folder`.
        let scope = if path.starts_with("setup") && !path.contains("variables") {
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
