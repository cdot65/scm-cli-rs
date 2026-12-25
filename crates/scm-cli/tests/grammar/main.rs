//! Every command follows the common grammar (ADR 0003, DESIGN section 3).
//!
//! `registry.rs` holds the lists a new domain adds to, and `checker.rs` the rules. The rules are
//! proven on `sample.rs`, a tree that follows them, by breaking one thing in it at a time.

mod checker;
mod registry;
mod sample;

use clap::{Arg, ArgAction, Command};
use scm_cli::flags;
use scm_cli::resource::{
    Area, ContainerKind, Entries, Field, IdForm, Identity, Names, Need, Resource, WhenUnchanged,
    WorkspaceForm,
};
use scm_cli::tenant::Service;
use scm_sdk::Client;
use serde_json::Value;

use checker::{Rule, Violation, check};
use registry::{REGISTERED, Registry};

#[test]
fn scm_follows_the_common_grammar() {
    let violations = check(&scm_cli::command(), &REGISTERED);

    assert!(violations.is_empty(), "{}", report(&violations));
}

#[test]
fn a_finished_tree_follows_the_common_grammar() {
    let violations = check(&sample::tree(), &sample::REGISTRY);

    assert!(violations.is_empty(), "{}", report(&violations));
    sample::tree().debug_assert();
}

fn report(violations: &[Violation]) -> String {
    let lines: Vec<String> = violations.iter().map(ToString::to_string).collect();
    format!("{} violation(s)\n{}", lines.len(), lines.join("\n"))
}

/// The sample tree with the command at `path` changed. The root's path is empty.
fn with(path: &str, change: impl FnOnce(Command) -> Command) -> Command {
    fn descend(
        command: Command,
        path: &[&str],
        change: Box<dyn FnOnce(Command) -> Command + '_>,
    ) -> Command {
        match path {
            [] => change(command),
            [name, rest @ ..] => command.mut_subcommand(name, |c| descend(c, rest, change)),
        }
    }
    let path: Vec<&str> = path.split_whitespace().collect();
    descend(sample::tree(), &path, Box::new(change))
}

/// `root` with the command at `path` changed.
fn change(root: Command, path: &[&str], how: &dyn Fn(Command) -> Command) -> Command {
    match path {
        [] => how(root),
        [name, rest @ ..] => root.mut_subcommand(name, |c| change(c, rest, how)),
    }
}

/// Checks that `root` breaks exactly these rules at these commands, in any order.
#[track_caller]
fn assert_breaks(root: &Command, expected: &[(&str, Rule)]) {
    assert_breaks_with(root, &sample::REGISTRY, expected);
}

#[track_caller]
fn assert_breaks_with(root: &Command, registry: &Registry, expected: &[(&str, Rule)]) {
    let violations = check(root, registry);
    let sorted = |mut found: Vec<String>| {
        found.sort();
        found
    };
    assert_eq!(
        sorted(
            violations
                .iter()
                .map(|v| format!("{}: {:?}", v.path, v.rule))
                .collect()
        ),
        sorted(
            expected
                .iter()
                .map(|(path, rule)| format!("{path}: {rule:?}"))
                .collect()
        ),
        "{}",
        report(&violations)
    );
}

#[test]
fn every_violation_is_reported_with_its_full_path() {
    let root = with("iam roles list", |c| c.about(None).alias("show"))
        .mut_subcommand("dlp", |c| c.subcommand(sample::leaf("patch")));

    assert_breaks(
        &root,
        &[
            ("scm iam roles list", Rule::Help),
            ("scm iam roles list", Rule::ShortName),
            ("scm dlp patch", Rule::BannedSpelling),
            ("scm dlp patch", Rule::Verb),
        ],
    );
}

#[test]
fn domains_are_exactly_the_designed_ones() {
    let extra = with("", |c| c.subcommand(sample::placeholder("strata")));
    assert_breaks(&extra, &[("scm strata", Rule::Domain)]);

    let renamed = with("dlp", |c| c.name("data-loss"));
    assert_breaks(
        &renamed,
        &[("scm data-loss", Rule::Domain), ("scm dlp", Rule::Domain)],
    );
}

#[test]
fn a_command_ends_in_a_verb_or_a_registered_action() {
    for name in ["show", "lists", "ancestor", "deploy"] {
        let root = with("iam roles", |c| c.subcommand(sample::leaf(name)));
        assert_breaks(&root, &[(&format!("scm iam roles {name}"), Rule::Verb)]);
    }
    // The sample registers `ancestors`, and this does not.
    let registry = Registry {
        actions: &[
            ("scan", registry::Item::No),
            ("commit", registry::Item::No),
            ("wait", registry::Item::Required),
        ],
        ..sample::REGISTRY
    };
    assert_breaks_with(
        &sample::tree(),
        &registry,
        &[
            ("scm firewalls setup folders ancestors", Rule::Verb),
            ("scm sase setup folders ancestors", Rule::Verb),
        ],
    );
}

#[test]
fn a_verb_comes_last() {
    for name in ["list", "scan"] {
        let root = with("iam", |c| {
            c.subcommand(sample::group(name, [sample::leaf("import")]))
        });
        assert_breaks(&root, &[(&format!("scm iam {name}"), Rule::Verb)]);
    }
}

#[test]
fn a_task_has_no_verb() {
    for path in ["doctor", "workflows deploy"] {
        let name = path.rsplit(' ').next().unwrap();
        let root = with(path, |_| sample::group(name, [sample::leaf("list")]));
        assert_breaks(&root, &[(&format!("scm {path}"), Rule::Verb)]);
    }
}

#[test]
fn a_group_does_nothing_without_a_verb() {
    let root = with("iam roles", |c| c.subcommand_required(false));
    assert_breaks(&root, &[("scm iam roles", Rule::Verb)]);
}

/// Otherwise the setting that marks a placeholder would hide a command from this test.
#[test]
fn only_an_empty_placeholder_accepts_unknown_commands() {
    for path in ["iam roles", "iam roles get"] {
        let root = with(path, |c| c.allow_external_subcommands(true));
        assert_breaks(&root, &[(&format!("scm {path}"), Rule::Verb)]);
    }
}

#[test]
fn a_command_on_one_item_takes_it_first() {
    let id_flag = Arg::new("id").long("id").value_name("ID");
    let rulebase = Arg::new("rulebase").value_name("RULEBASE").required(true);
    let broken = [
        sample::leaf("get"),
        sample::leaf("get").arg(id_flag),
        sample::leaf("get").arg(rulebase.clone()),
        sample::leaf("get").args([rulebase.clone(), flags::item()]),
        sample::leaf("get").args([flags::item().index(2), rulebase.index(1)]),
        sample::leaf("get").arg(flags::item().required(false)),
        sample::leaf("get").arg(flags::item().value_name("ID")),
        sample::leaf("get").arg(flags::item().help("The role")),
        sample::leaf("get").arg(flags::item().num_args(1..)),
        sample::leaf("get").arg(flags::item().value_delimiter(',')),
        sample::leaf("get").arg(flags::item().last(true)),
        sample::leaf("get").arg(flags::item().allow_hyphen_values(true)),
    ];
    for get in broken {
        let shown = format!("{get:?}");
        let violations = check(&with("iam roles get", |_| get), &sample::REGISTRY);
        assert_eq!(violations.len(), 1, "{}\n{shown}", report(&violations));
        assert_eq!(violations[0].path, "scm iam roles get");
        assert_eq!(violations[0].rule, Rule::Item, "{shown}");
    }
    for verb in ["update", "replace", "delete"] {
        let root = with(&format!("iam roles {verb}"), |_| sample::leaf(verb));
        assert_breaks(&root, &[(&format!("scm iam roles {verb}"), Rule::Item)]);
    }
    let root = with("tenant remove", |_| sample::leaf("remove"));
    assert_breaks(&root, &[("scm tenant remove", Rule::Item)]);
}

/// An item written by hand under another name, or a second argument, is as wrong as a missing one.
#[test]
fn an_everyday_command_takes_nothing_but_its_item_before_the_flags() {
    let id = || Arg::new("id").value_name("ID");
    let resource = "iam roles";
    let singleton = "sase deployment infrastructure";
    for (parent, verb) in [
        (resource, "list"),
        (resource, "create"),
        (resource, "import"),
        (resource, "export"),
        (singleton, "get"),
        (singleton, "update"),
    ] {
        for arg in [id(), id().required(true)] {
            let path = format!("{parent} {verb}");
            let root = with(&path, |_| sample::leaf(verb).arg(arg));
            assert_breaks(&root, &[(&format!("scm {path}"), Rule::Item)]);
        }
    }
    for verb in ["get", "export"] {
        let path = format!("{resource} {verb}");
        for args in [[flags::item(), id()], [id(), flags::item()]] {
            let root = with(&path, |_| sample::leaf(verb).args(args));
            assert_breaks(&root, &[(&format!("scm {path}"), Rule::Item)]);
        }
    }
}

#[test]
fn an_action_that_may_take_an_item_takes_it_first() {
    let registry = Registry {
        actions: &[
            ("scan", registry::Item::Optional),
            ("commit", registry::Item::No),
            ("wait", registry::Item::Required),
            ("ancestors", registry::Item::Required),
        ],
        ..sample::REGISTRY
    };
    let text = || Arg::new("text").value_name("TEXT");
    let scan = |args: Vec<Arg>| {
        with("iam roles", |c| {
            c.subcommand(sample::leaf("scan").args(args))
        })
    };
    for args in [vec![], vec![text()], vec![flags::item(), text()]] {
        assert_breaks_with(&scan(args), &registry, &[]);
    }
    assert_breaks_with(
        &scan(vec![text(), flags::item()]),
        &registry,
        &[("scm iam roles scan", Rule::Item)],
    );
}

#[test]
fn an_action_takes_an_item_only_if_it_is_registered_to() {
    let root = with("iam roles", |c| c.subcommand(sample::leaf("ancestors")));
    assert_breaks(&root, &[("scm iam roles ancestors", Rule::Item)]);

    for verb in ["scan", "list", "create", "import", "add"] {
        let command = sample::leaf(verb).arg(flags::item());
        let root = with("iam scopes", |_| sample::group("scopes", [command]));
        assert_breaks(&root, &[(&format!("scm iam scopes {verb}"), Rule::Item)]);
    }
}

#[test]
fn a_singleton_is_registered_and_takes_no_item() {
    let unregistered = Registry {
        singletons: &[],
        ..sample::REGISTRY
    };
    assert_breaks_with(
        &sample::tree(),
        &unregistered,
        &[
            ("scm sase deployment infrastructure get", Rule::Item),
            ("scm sase deployment infrastructure update", Rule::Item),
        ],
    );

    let with_an_item = with("sase deployment infrastructure get", |c| {
        c.arg(flags::item())
    });
    assert_breaks(
        &with_an_item,
        &[("scm sase deployment infrastructure get", Rule::Item)],
    );

    // An action takes one elsewhere, but not here, where there is nothing to choose between.
    let action =
        |command: Command| with("sase deployment infrastructure", |c| c.subcommand(command));
    assert_breaks(&action(sample::leaf("ancestors")), &[]);
    assert_breaks(
        &action(sample::leaf("ancestors").arg(flags::item())),
        &[("scm sase deployment infrastructure ancestors", Rule::Item)],
    );
}

#[test]
fn only_a_registered_resource_has_a_selected_item_to_get() {
    let unregistered = Registry {
        selected: &[],
        ..sample::REGISTRY
    };
    assert_breaks_with(
        &sample::tree(),
        &unregistered,
        &[("scm tenant get", Rule::Item)],
    );

    // It can still be named, and only `get` may leave it out.
    let without = with("tenant get", |_| sample::leaf("get"));
    assert_breaks(&without, &[]);
    let other = with("tenant get", |_| {
        sample::leaf("get").arg(Arg::new("id").value_name("ID"))
    });
    assert_breaks(&other, &[("scm tenant get", Rule::Item)]);
    let remove = with("tenant remove", |_| {
        sample::leaf("remove").arg(flags::item().required(false))
    });
    assert_breaks(&remove, &[("scm tenant remove", Rule::Item)]);

    let registry = Registry {
        selected: &["tenant", "iam groups"],
        ..sample::REGISTRY
    };
    assert_breaks_with(
        &sample::tree(),
        &registry,
        &[("scm iam groups", Rule::Registration)],
    );
}

#[test]
fn a_resource_with_several_items_is_not_a_singleton() {
    let root = with("sase deployment infrastructure", |c| {
        c.subcommands([sample::leaf("list"), sample::leaf("delete")])
    });
    assert_breaks(
        &root,
        &[
            ("scm sase deployment infrastructure list", Rule::Verb),
            ("scm sase deployment infrastructure delete", Rule::Verb),
        ],
    );
}

#[test]
fn a_registered_singleton_exists() {
    let registry = Registry {
        singletons: &[
            "sase deployment infrastructure",
            "iam gone",
            "iam roles get",
        ],
        ..sample::REGISTRY
    };
    assert_breaks_with(
        &sample::tree(),
        &registry,
        &[
            ("scm iam gone", Rule::Registration),
            ("scm iam roles get", Rule::Registration),
        ],
    );
}

#[test]
fn a_common_flag_is_the_one_the_library_defines() {
    let broken = [
        flags::limit().value_name("COUNT"),
        flags::limit().help("Items per page"),
        flags::limit().long_help("Items per page"),
        flags::limit().default_value("20"),
        flags::limit().action(ArgAction::Append),
        flags::limit().value_parser(["1", "2"]),
        flags::limit().hide(true),
        flags::limit().global(true),
        flags::limit().value_delimiter(','),
        flags::limit().require_equals(true),
        flags::limit().default_value_if("all", "true", "0"),
        flags::limit().num_args(0..=1).default_missing_value("5"),
        flags::limit().value_terminator(";"),
        // The same flag under another name, and another flag under its name.
        flags::limit().long("count"),
        Arg::new("count").long("limit").value_name("N"),
        Arg::new("limit").long("limit").action(ArgAction::SetTrue),
    ];
    for flag in broken {
        let shown = format!("{flag:?}");
        let root = with("iam roles list", |_| sample::leaf("list").arg(flag));
        let violations = check(&root, &sample::REGISTRY);
        assert_eq!(violations.len(), 1, "{}\n{shown}", report(&violations));
        assert_eq!(violations[0].path, "scm iam roles list");
        assert_eq!(violations[0].rule, Rule::CommonFlag, "{shown}");
    }
}

#[test]
fn a_command_decides_how_its_arguments_combine() {
    let root = with("iam roles update", |_| {
        sample::leaf("update").next_help_heading("Scope").args([
            flags::item().index(1).conflicts_with("all"),
            flags::all().exclusive(true).display_order(1),
            flags::folder().required(true).group("scope"),
            flags::snippet()
                .required_unless_present("folder")
                .overrides_with("device"),
            flags::device().required_if_eq("all", "true"),
            flags::file().requires("folder"),
        ])
    });
    assert_breaks(&root, &[]);
}

#[test]
fn every_common_flag_is_compared() {
    for flag in checker::common_flags() {
        let name = flag.get_id().to_string();
        let flag = flag.global(false).help("Something else");
        let root = with("iam roles list", |_| sample::leaf("list").arg(flag));
        let violations = check(&root, &sample::REGISTRY);
        assert!(
            violations.iter().any(|v| v.rule == Rule::CommonFlag),
            "--{name}: {}",
            report(&violations)
        );
    }
}

#[test]
fn name_is_a_filter_on_a_list_and_the_name_of_the_item_elsewhere() {
    for (verb, right, wrong) in [
        ("list", flags::name(), flags::new_name()),
        ("create", flags::new_name(), flags::name()),
        ("update", flags::new_name(), flags::name()),
    ] {
        let path = format!("iam roles {verb}");
        let with_flag = |flag: Arg| {
            with(&path, |_| match verb {
                "update" => sample::leaf(verb).args([flags::item(), flag]),
                _ => sample::leaf(verb).arg(flag),
            })
        };
        assert_breaks(&with_flag(right), &[]);
        let broken = format!("scm {path}");
        assert_breaks(&with_flag(wrong), &[(&broken, Rule::CommonFlag)]);
    }
}

/// Every command that `scm_cli::resource` can make, in the domains of the sample.
#[test]
fn the_shared_resource_commands_follow_the_common_grammar() {
    let shared = || {
        let rules = resource("rules", Identity::id(IdForm::Uuid, "/id").named("/name"))
            .containers(ContainerKind::ALL)
            .filters([Arg::new("unused").long("unused").action(ArgAction::SetTrue)])
            .list_by_offset(9, async |_, _, _| Ok((Vec::<Value>::new(), None)));
        Area::new("security", "Security").resource(rules)
    };
    let roles = resource("roles", Identity::name("/name"))
        .shown_once("create", "/made")
        .region(Need::Optional, |client, _| Ok(client))
        .list_by_cursor(9, async |_, _, _| Ok((Vec::<Value>::new(), None)));
    let infrastructure =
        Resource::singleton(names("infrastructure"), Service::Sase, Ok::<Client, _>)
            .workspace(Need::Required, WorkspaceForm::Uuid, |client, _| Ok(client))
            .get(async |_, ()| Ok(Value::Null))
            .replace(async |_, (), body: Value| Ok(body));
    let deployment = Area::new("deployment", "Deployment").resource(infrastructure);

    let mut root = sample::without_spellings().mut_subcommand("sase", |sase| {
        sase.mut_subcommand("deployment", |_| deployment.command())
    });
    for domain in ["sase", "firewalls"] {
        root = root.mut_subcommand(domain, |domain| {
            domain.mut_subcommand("security", |_| shared().command())
        });
    }
    root = scm_cli::name_both_spellings(root);
    let sets = || {
        resource("sets", Identity::id(IdForm::Uuid, "/id").named("/name"))
            .list_by_offset(9, async |_, _, _| Ok((Vec::<Value>::new(), None)))
            .without_export()
            .item_list_by_offset(
                Command::new("ancestors").about("List what is in one"),
                |_, _| {
                    Ok(Entries {
                        key: "/id",
                        told_apart_by: &[],
                        columns: &[],
                    })
                },
                9,
                async |_, _, _, _| Ok((Vec::<Value>::new(), None)),
            )
    };
    let prompts = Resource::new(
        names("prompts"),
        Identity::name("/path"),
        Service::Sase,
        Ok::<Client, _>,
    )
    .parent("prompt-set", sets(), |client, _| Ok(client))
    .list(async |_, _| Ok(Vec::<Value>::new()))
    .without_get();
    let iam = Area::new("iam", "IAM").resource(roles);
    let iam = iam.resource(sets()).resource(prompts);
    root = root.mut_subcommand("iam", |_| iam.command());
    // What is switched off is no command, which breaks no rule.
    let verbs = |path: &str| {
        let resource = path.split(' ').fold(&root, |command, name| {
            command.find_subcommand(name).unwrap_or(command)
        });
        let verbs = resource.get_subcommands().map(Command::get_name);
        verbs.collect::<Vec<_>>()
    };
    assert_eq!(verbs("iam prompts"), ["list"]);
    let expected = [
        "list",
        "get",
        "create",
        "update",
        "replace",
        "delete",
        "ancestors",
    ];
    assert_eq!(verbs("iam sets"), expected);

    let violations = check(&root, &sample::REGISTRY);
    assert!(violations.is_empty(), "{}", report(&violations));
    root.debug_assert();
}

/// A resource with every verb but a way to list.
fn resource(name: &'static str, identity: Identity) -> Resource<Client> {
    Resource::new(names(name), identity, Service::Sase, Ok::<Client, _>)
        .fields([
            Field::text("note", "A note").one_of("text").required(),
            Field::texts("line", "A line").one_of("text").required(),
            Field::integer("size", "The size"),
            Field::boolean("enabled", "Whether it is on"),
            Field::choice("mode", &["a", "b"], "The mode"),
            Field::secret("key", WhenUnchanged::Refuse, "the key"),
        ])
        .get(async |_, _| Ok(Value::Null))
        .create(async |_, body: Value| Ok(body))
        .replace(async |_, _, body: Value| Ok(body))
        .delete(async |_, _| Ok(()))
}

fn names(name: &'static str) -> Names {
    Names {
        name,
        one: "thing",
        about: "Things",
    }
}

/// Each command says which numbers of days its API takes, and which one it uses without the flag.
#[test]
fn only_the_days_and_their_default_differ_between_commands() {
    let list = |flag: Arg| with("iam roles list", |c| c.arg(flag));
    for right in [flags::days(&["7", "30"], "30"), flags::any_days("1")] {
        assert_breaks(&list(right), &[]);
    }
    let own = Arg::new("days").long("days").value_name("N");
    let own = own.help("Look back this many days").default_value("7");
    for wrong in [
        own,
        flags::any_days("1").default_value(None),
        flags::any_days("1").help("Look back this long"),
        flags::any_days("1").value_name("DAYS"),
        flags::any_days("1").long("last"),
    ] {
        assert_breaks(&list(wrong), &[("scm iam roles list", Rule::CommonFlag)]);
    }
}

/// Only what the registry names takes `--folder` or `--device` more than once, and then it has to.
#[test]
fn only_a_registered_command_takes_several_folders_or_devices() {
    let elsewhere = with("iam roles list", |c| c.arg(flags::folders()));
    assert_breaks(&elsewhere, &[("scm iam roles list", Rule::CommonFlag)]);

    let registry = Registry {
        repeated: &[
            ("iam roles list", "device"),
            ("firewalls commit", "folder"),
            ("sase commit", "folder"),
        ],
        ..sample::REGISTRY
    };
    let list = |flags: &[Arg]| with("iam roles list", |c| c.args(flags));
    let broken = [("scm iam roles list", Rule::CommonFlag)];
    assert_breaks_with(&list(&[flags::devices()]), &registry, &[]);
    assert_breaks_with(&list(&[flags::folder(), flags::devices()]), &registry, &[]);
    assert_breaks_with(
        &list(&[flags::folders(), flags::devices()]),
        &registry,
        &broken,
    );
    for wrong in [
        flags::device(),
        flags::devices().value_delimiter(','),
        flags::devices().value_name("SERIAL"),
        flags::devices().help("Ask this device"),
        flags::devices().num_args(1..),
    ] {
        assert_breaks_with(&list(&[wrong]), &registry, &broken);
    }
}

/// An entry that nothing uses would let a later command in without a look.
#[test]
fn a_command_that_is_registered_to_repeat_a_flag_has_it() {
    for (entry, path) in [
        (("iam roles list", "device"), "scm iam roles list"),
        (("iam rolls", "folder"), "scm iam rolls"),
    ] {
        let repeated = [
            entry,
            ("firewalls commit", "folder"),
            ("sase commit", "folder"),
        ];
        let registry = Registry {
            repeated: Box::leak(Box::new(repeated)),
            ..sample::REGISTRY
        };
        assert_breaks_with(&sample::tree(), &registry, &[(path, Rule::Registration)]);
    }
}

#[test]
fn a_repeated_flag_gives_every_value_in_order() {
    let command = || Command::new("push").args([flags::folders(), flags::devices()]);
    let typed = ["push", "--folder", "Texas", "--device", "1", "--folder=a,b"];
    let matches = command().try_get_matches_from(typed).unwrap();
    let folders: Vec<&String> = matches.get_many("folder").unwrap().collect();
    assert_eq!(folders, ["Texas", "a,b"]);
    let blank = command().try_get_matches_from(["push", "--folder", "Texas", "--folder", " "]);
    assert!(blank.is_err());
}

/// `checker::common_flags` lists them by hand, so a new definition could be left out.
#[test]
fn every_flag_in_the_library_is_a_common_flag() {
    let source = include_str!("../../src/flags.rs");
    let defined = source.lines().filter_map(|line| {
        let (name, rest) = line.strip_prefix("pub fn ")?.split_once('(')?;
        rest.ends_with("-> Arg {").then(|| name.replace('_', "-"))
    });
    let known: Vec<String> = checker::common_flags()
        .iter()
        .map(|flag| flag.get_id().to_string())
        .collect();

    let missing: Vec<String> = defined
        .filter(|name| {
            let others = [
                "item",
                "new-name",
                "any-days",
                "folders",
                "devices",
                "own-region",
            ];
            !others.contains(&name.as_str()) && !known.contains(name)
        })
        .collect();

    assert!(missing.is_empty(), "{missing:?}");
    assert_eq!(known.len(), 31);
}

#[test]
fn global_flags_belong_to_the_root_and_nothing_else() {
    let [output, ..] = flags::global();
    let root = with("iam roles list", |c| c.arg(output));
    assert_breaks(&root, &[("scm iam roles list", Rule::CommonFlag)]);

    let root = with("", |c| {
        let commands: Vec<Command> = c.get_subcommands().cloned().collect();
        let [_, quiet, debug, tenant] = flags::global();
        sample::group("scm", commands).args([quiet, debug, tenant])
    });
    assert_breaks(&root, &[("scm", Rule::CommonFlag)]);

    for name in ["output", "quiet", "debug", "tenant"] {
        let root = with("", |c| c.mut_arg(name, |flag| flag.global(false)));
        assert_breaks(&root, &[("scm", Rule::CommonFlag)]);

        let root = with("", |c| c.mut_arg(name, |_| Arg::new(name)));
        assert_breaks(&root, &[("scm", Rule::BeforeVerb)]);
    }

    let root = with("", |c| {
        c.mut_arg("output", |output| output.value_parser(["pretty", "json"]))
    });
    assert_breaks(&root, &[("scm", Rule::CommonFlag)]);
}

/// Only the root's own flags may come before the verb.
#[test]
fn arguments_are_written_after_the_verb() {
    let own = [
        flags::item(),
        flags::item().required(false),
        Arg::new("id").long("id").value_name("ID").required(true),
        Arg::new("verbose")
            .long("verbose")
            .action(ArgAction::SetTrue)
            .global(true),
    ];
    let common = checker::common_flags()
        .into_iter()
        .filter(|flag| !flag.is_global_set());
    for arg in own.into_iter().chain(common) {
        for path in ["", "iam", "iam roles"] {
            let root = with(path, |c| c.arg(arg.clone()));
            let path = format!("scm {path}");
            assert_breaks(&root, &[(path.trim(), Rule::BeforeVerb)]);
        }
    }
}

#[test]
fn the_version_flag_belongs_to_the_root_alone() {
    let root = with("", |c| c.mut_arg("version", |version| version.global(true)));
    assert_breaks(&root, &[("scm", Rule::BeforeVerb)]);
}

#[test]
fn banned_command_spellings_are_not_used() {
    for name in ["patch", "set", "backup", "load", "bulk-create"] {
        let path = format!("scm iam roles {name}");
        let root = with("iam roles", |c| c.subcommand(sample::leaf(name)));
        assert_breaks(&root, &[(&path, Rule::BannedSpelling), (&path, Rule::Verb)]);

        let group = sample::group(name, [sample::leaf("import")]);
        let root = with("iam", |c| c.subcommand(group));
        assert_breaks(&root, &[(&format!("scm iam {name}"), Rule::BannedSpelling)]);

        for root in [
            with("iam roles update", |c| c.alias(name)),
            with("iam roles update", |c| c.visible_alias(name)),
        ] {
            let path = "scm iam roles update";
            assert_breaks(
                &root,
                &[(path, Rule::BannedSpelling), (path, Rule::ShortName)],
            );
        }
    }
}

#[test]
fn registering_a_banned_spelling_does_not_allow_it() {
    let registry = Registry {
        actions: &[("patch", registry::Item::No)],
        singletons: &[],
        ..sample::REGISTRY
    };
    let root = with("iam roles", |c| c.subcommand(sample::leaf("patch")));
    assert!(
        check(&root, &registry)
            .iter()
            .any(|v| v.path == "scm iam roles patch" && v.rule == Rule::BannedSpelling)
    );
}

#[test]
fn a_name_that_only_contains_a_banned_word_is_fine() {
    let root = with("iam", |c| {
        c.subcommand(sample::group("load-balancers", [sample::leaf("list")]))
    });
    assert_breaks(&root, &[]);
}

#[test]
fn banned_flag_spellings_are_not_used() {
    let path = "scm iam roles list";
    for name in ["max", "page-size", "body"] {
        let root = with("iam roles list", |c| c.arg(Arg::new(name).long(name)));
        assert_breaks(&root, &[(path, Rule::BannedSpelling)]);

        for flag in [
            Arg::new("other").long("other").alias(name),
            Arg::new("other").long("other").visible_alias(name),
        ] {
            let root = with("iam roles list", |c| c.arg(flag));
            assert_breaks(
                &root,
                &[(path, Rule::BannedSpelling), (path, Rule::ShortName)],
            );
        }
    }
}

#[test]
fn short_names_come_from_the_agreed_list() {
    for change in [
        |c: Command| c.alias("l"),
        |c: Command| c.visible_alias("l"),
        // Agreed, but for another command.
        |c: Command| c.visible_alias("obj"),
        |c: Command| c.short_flag('L'),
        |c: Command| c.long_flag("list"),
        |c: Command| c.short_flag_alias('L'),
        |c: Command| c.long_flag_alias("list"),
    ] {
        let root = with("iam roles list", change);
        assert_breaks(&root, &[("scm iam roles list", Rule::ShortName)]);
    }
    let root = with("dlp", |c| c.visible_alias("dp"));
    assert_breaks(&root, &[("scm dlp", Rule::ShortName)]);
}

#[test]
fn flags_have_only_the_agreed_letters_and_no_second_name() {
    let flag = || Arg::new("kind").long("kind").value_name("KIND");
    for flag in [
        flag().short('k'),
        flag().short_alias('k'),
        flag().visible_short_alias('k'),
        flag().alias("type"),
        flag().visible_alias("type"),
        // Agreed, but for another flag.
        flag().short('V'),
        // A common flag's other names are part of its definition too.
        flags::folder().short('f'),
        flags::folder().short_alias('f'),
        flags::folder().alias("container"),
    ] {
        let root = with("iam roles list", |c| c.arg(flag));
        assert_breaks(&root, &[("scm iam roles list", Rule::ShortName)]);
    }
    // Taking a common flag's name as a second name is also a second meaning for it.
    let root = with("iam roles list", |_| {
        sample::leaf("list").arg(flag().alias("folder"))
    });
    assert_breaks(
        &root,
        &[
            ("scm iam roles list", Rule::ShortName),
            ("scm iam roles list", Rule::CommonFlag),
        ],
    );
}

#[test]
fn every_command_has_help() {
    for path in ["", "iam", "iam roles", "iam roles list", "incidents"] {
        for help in ["", "  "] {
            let root = with(path, |c| c.about(help));
            let path = format!("scm {path}");
            assert_breaks(&root, &[(path.trim(), Rule::Help)]);
        }
    }
    let root = with("iam roles list", |c| c.hide(true).about(None));
    assert_breaks(&root, &[("scm iam roles list", Rule::Help)]);
}

#[test]
fn shared_configuration_is_the_same_in_firewalls_and_sase() {
    let broken = [
        // Help, a flag, an alias, a whole command, and a command that is not available on one side.
        (
            with("sase objects addresses list", |c| c.about("Other")),
            "scm sase objects addresses list",
        ),
        (
            with("sase objects addresses create", |c| {
                c.arg(Arg::new("tag").long("tag"))
            }),
            "scm sase objects addresses create",
        ),
        (
            with("sase objects addresses", |c| c.about("Other")),
            "scm sase objects addresses",
        ),
        (
            with("sase setup folders list", |c| c.hide(true)),
            "scm sase setup folders list",
        ),
        (
            with("firewalls security rules", |c| {
                c.subcommand(sample::leaf("scan"))
            }),
            "scm firewalls security rules scan",
        ),
        (
            with("sase network", |c| {
                c.subcommand(sample::resource("qos-profiles", &[]))
            }),
            "scm sase network qos-profiles",
        ),
        (
            with("sase", |c| c.subcommand(sample::placeholder("identity"))),
            "scm sase identity",
        ),
        (
            with("sase jobs", |_| sample::placeholder("jobs")),
            "scm sase jobs",
        ),
        (with("sase objects", |c| c.hide(true)), "scm sase objects"),
        // `sec` is an alias on both sides, but shown in help on only one.
        (
            with("sase security", |c| {
                let commands: Vec<Command> = c.get_subcommands().cloned().collect();
                sample::group("security", commands).visible_alias("sec")
            }),
            "scm sase security",
        ),
        // `firewalls security` has the hidden alias `sec`.
        (
            with("sase security", |c| {
                let commands: Vec<Command> = c.get_subcommands().cloned().collect();
                sample::group("security", commands)
            }),
            "scm sase security",
        ),
        // Even where the group's help may differ, its other names may not.
        (
            with("sase network", |c| {
                let commands: Vec<Command> = c.get_subcommands().cloned().collect();
                sample::group("network", commands)
            }),
            "scm sase network",
        ),
    ];
    for (root, path) in broken {
        assert_breaks(&root, &[(path, Rule::SharedConfiguration)]);
    }
}

#[test]
fn a_part_of_one_product_is_not_shared() {
    // `operations` belongs to `firewalls` and `ztna` to `sase`, not the other way round.
    let root = with("sase", |c| {
        c.subcommands([
            sample::placeholder("operations"),
            sample::placeholder("ztna"),
        ])
    });
    assert_breaks(&root, &[("scm sase operations", Rule::SharedConfiguration)]);
}

#[test]
fn a_shared_command_names_both_spellings() {
    // A command, a group, and a command and a group beside parts of only one product.
    for path in [
        "objects addresses list",
        "objects addresses",
        "commit",
        "setup folders ancestors",
        "network ike-gateways",
    ] {
        for help in ["", "`scm firewalls` only.", "Also `scm sase commit`."] {
            let words: Vec<&str> = path.split(' ').collect();
            let mut root = sample::tree();
            for domain in ["firewalls", "sase"] {
                let path = [&[domain], &words[..]].concat();
                root = change(root, &path, &|c| c.after_help(help));
            }
            let expected = ["firewalls", "sase"].map(|domain| format!("scm {domain} {path}"));
            let expected = expected
                .each_ref()
                .map(|p| (p.as_str(), Rule::BothSpellings));
            assert_breaks(&root, &expected);
        }
    }
    // The help of such a group may differ, so each side is looked at.
    let root = with("sase network", |c| c.after_help("Other"));
    assert_breaks(&root, &[("scm sase network", Rule::BothSpellings)]);
    // `--help` prints the long form if there is one.
    let root = with("firewalls network", |c| c.after_long_help("Other"));
    assert_breaks(&root, &[("scm firewalls network", Rule::BothSpellings)]);
}

#[test]
fn a_command_of_one_product_does_not_name_the_other() {
    for path in [
        "firewalls network vlan-interfaces",
        "firewalls setup devices list",
        "sase deployment infrastructure get",
    ] {
        let (_, words) = path.split_once(' ').unwrap();
        let both = format!("`scm firewalls {words}`, `scm sase {words}`.");
        let root = with(path, |c| c.after_help(both));
        assert_breaks(&root, &[(&format!("scm {path}"), Rule::BothSpellings)]);
    }
    // It may name a shared command, or say where else to look.
    let root = with("firewalls network vlan-interfaces", |c| {
        c.after_help("See `scm sase objects addresses`.")
    });
    assert_breaks(&root, &[]);
}

#[test]
fn an_area_of_airs_shares_no_name_with_a_domain() {
    let short_names = REGISTERED
        .short_names
        .iter()
        .filter(|(name, _)| registry::DOMAINS.contains(name))
        .map(|(_, short)| short);
    for name in registry::DOMAINS.iter().chain(short_names) {
        let area = sample::resource(name, &[]);
        let root = with("airs", |c| c.subcommand(area));
        assert_breaks(&root, &[(&format!("scm airs {name}"), Rule::AirsShortcut)]);
    }

    // A short name clashes as well.
    let root = with("airs workspaces", |c| c.alias("iam"));
    assert_breaks(
        &root,
        &[
            ("scm airs workspaces", Rule::AirsShortcut),
            ("scm airs workspaces", Rule::ShortName),
        ],
    );
}
