//! A tree shaped like the finished `scm`, for judging the checker before real commands exist. Its
//! commands are examples, not a plan. The violation tests break one thing in it at a time.

use clap::{Arg, ArgAction, Command};
use scm_cli::flags;

use crate::registry::{Item, REGISTERED, Registry};

/// What the domains in this tree would have registered.
pub const REGISTRY: Registry = Registry {
    actions: &[
        ("scan", Item::No),
        ("commit", Item::No),
        ("wait", Item::Required),
        ("ancestors", Item::Required),
    ],
    singletons: &["sase deployment infrastructure"],
    repeated: &[("firewalls commit", "folder"), ("sase commit", "folder")],
    ..REGISTERED
};

pub fn tree() -> Command {
    scm_cli::name_both_spellings(without_spellings())
}

/// The same before the help of shared configuration names both spellings.
pub fn without_spellings() -> Command {
    Command::new("scm")
        .about("Everything")
        .subcommand_required(true)
        .arg(
            Arg::new("version")
                .long("version")
                .short('V')
                .action(ArgAction::SetTrue),
        )
        .args(flags::global())
        .subcommands([
            airs(),
            sase(),
            firewalls(),
            group("browser", [resource("users", &[])]).visible_alias("seb"),
            group("dlp", [resource("patterns", &[])]),
            group("iam", [resource("roles", &[]), resource("scopes", &[])]),
            group("subscription", [resource("licenses", &[])]),
            resource("incidents", &[]),
            tenant(),
            leaf("doctor"),
            group(
                "workflows",
                [leaf("deploy").args([flags::folder(), flags::dry_run()])],
            ),
        ])
}

fn airs() -> Command {
    let scan = leaf("scan")
        .arg(flags::workspace())
        .arg(Arg::new("prompt").value_name("PROMPT").required(true))
        .arg(Arg::new("profile").long("profile").value_name("PROFILE"));
    group(
        "airs",
        [
            group(
                "runtime",
                [resource("profiles", &[flags::workspace()]), scan],
            ),
            resource("workspaces", &[]),
        ],
    )
}

fn sase() -> Command {
    let infrastructure = group(
        "infrastructure",
        [leaf("get"), leaf("update").arg(flags::file())],
    );
    group(
        "sase",
        [
            group(
                "deployment",
                [
                    infrastructure,
                    resource("remote-networks", &[flags::folder(), flags::region()]),
                ],
            ),
            group("setup", shared_setup()),
            // Its own help, because `firewalls network` also has parts that are not shared.
            group("network", shared_network())
                .visible_alias("net")
                .about("VPN and QoS"),
        ],
    )
    .subcommands(shared())
}

fn firewalls() -> Command {
    let interfaces = resource("vlan-interfaces", &[flags::folder()]);
    let devices = group("devices", [leaf("list").args(list_flags()), get()]);
    group(
        "firewalls",
        [
            group("network", [interfaces])
                .visible_alias("net")
                .subcommands(shared_network()),
            group("setup", [devices]).subcommands(shared_setup()),
            placeholder("operations"),
        ],
    )
    .visible_alias("ngfw")
    .subcommands(shared())
}

/// The shared configuration that `firewalls` and `sase` mount whole.
fn shared() -> [Command; 4] {
    let scope = [flags::folder(), flags::snippet(), flags::device()];
    [
        group("objects", [resource("addresses", &scope)]).visible_alias("obj"),
        group("security", [resource("rules", &scope)]).alias("sec"),
        leaf("commit").args([flags::folders(), flags::force()]),
        group(
            "jobs",
            [
                leaf("list").args(list_flags()),
                get(),
                leaf("wait").arg(flags::item()),
            ],
        ),
    ]
}

fn shared_network() -> [Command; 1] {
    [resource("ike-gateways", &[flags::folder()])]
}

fn shared_setup() -> [Command; 1] {
    [resource("folders", &[]).subcommand(leaf("ancestors").arg(flags::item()))]
}

/// Things on this machine: `add` and `remove`, not `create` and `delete`.
fn tenant() -> Command {
    let add = leaf("add").arg(Arg::new("name").value_name("NAME").required(true));
    let remove = leaf("remove")
        .visible_alias("rm")
        .args([flags::item(), flags::force()]);
    let get = leaf("get").arg(flags::item().required(false));
    group("tenant", [leaf("list"), get, add, remove])
}

pub fn resource(name: &'static str, scope: &[Arg]) -> Command {
    group(name, everyday(scope))
}

/// Every verb for things in the cloud, each with the scope flags.
fn everyday(scope: &[Arg]) -> Vec<Command> {
    [
        leaf("list").visible_alias("ls").args(list_flags()),
        get(),
        leaf("create").args([flags::file(), flags::new_name(), flags::dry_run()]),
        leaf("update").args([flags::item(), flags::file(), flags::dry_run()]),
        leaf("replace").args([flags::item(), flags::file().required(true)]),
        leaf("delete")
            .visible_alias("rm")
            .args([flags::item(), flags::force(), flags::dry_run()]),
        leaf("export").args([
            flags::item().required(false),
            flags::to_file(),
            flags::force(),
        ]),
        leaf("import").args([flags::file().required(true), flags::dry_run()]),
    ]
    .map(|command| command.args(scope))
    .into()
}

fn get() -> Command {
    leaf("get").arg(flags::item())
}

fn list_flags() -> [Arg; 6] {
    [
        flags::name(),
        flags::search(),
        flags::limit(),
        flags::all(),
        flags::offset(),
        flags::cursor(),
    ]
}

pub fn leaf(name: &'static str) -> Command {
    Command::new(name).about("What it does")
}

pub fn group(name: &'static str, commands: impl IntoIterator<Item = Command>) -> Command {
    leaf(name).subcommand_required(true).subcommands(commands)
}

/// A command that is not available yet, in the form `scm_cli::is_available` recognises.
pub fn placeholder(name: &'static str) -> Command {
    leaf(name).allow_external_subcommands(true)
}
