//! The old commands of `strata`, which is now in `firewalls` and `sase`. There are 715, so no command has an entry
//! of its own: a group says where it is now, and its commands turn like those of other groups. What is still to come
//! is seen in the command tree, so nothing has to be changed here when a command lands.

use std::ffi::OsString;

use clap::Command;

use super::command_of;
use crate::cli::is_available;
use crate::flags;
use crate::shortcut::Program;

/// The old names of commands, divided by spaces, and what each is now. `<name>` is the old name, and `|` stands
/// between two new ones that take the place of one.
type Commands = &'static [(&'static str, &'static str)];

const NAME: &str = "<name>";

const NONE: Commands = &[];
const LIST: Commands = &[("list", NAME)];
const READ: Commands = &[("list get", NAME)];
const EVERYDAY: Commands = &[
    ("list get create update delete", NAME),
    ("backup", "export"),
    ("load", "import"),
];
const WITH_MOVE: Commands = &[
    ("list get create update delete move", NAME),
    ("backup", "export"),
    ("load", "import"),
];
const SNIPPETS: Commands = &[
    ("list get create update delete associate disassociate", NAME),
    ("backup", "export"),
    ("load", "import"),
];
const DEVICES: Commands = &[("list get update", NAME), ("backup", "export")];
const QUARANTINED: Commands = &[("list create delete", NAME), ("backup", "export")];
const JOBS: Commands = &[("list get wait", NAME)];
const LOCAL_CONFIG: Commands = &[("list download", NAME)];
const QUESTIONS: Commands = &[
    ("route-table fib-table dns-proxy bgp-policy-export", NAME),
    ("interfaces device-interfaces", "interfaces"),
    ("rules device-rules", "rules"),
    (
        "logging-service-status logging-service-forwarding-status",
        "logging-service-status",
    ),
    // With `--wait` it waited.
    ("job-status", "jobs get|jobs wait"),
];
const ALERTS: Commands = &[
    ("list get", NAME),
    ("stats statistics", "show-stats"),
    ("timeline", "trend"),
];
const INCIDENT: Commands = &[("get", NAME), ("search", "list")];
const BGP_ROUTING: Commands = &[("get update reset", NAME)];
const SETTINGS: Commands = &[
    ("get update", NAME),
    ("backup", "export"),
    ("load", "import"),
];
const GLOBAL_SETTINGS: Commands = &[("get update", NAME)];
const ENABLEMENT: Commands = &[("get status", "get"), ("enable", NAME)];
/// Of settings that the service shows only by name.
const BY_NAME: Commands = &[
    ("get list", "get"),
    ("create update delete", NAME),
    ("backup", "export"),
    ("load", "create|replace"),
];
const USER_LOCATIONS: Commands = &[
    ("get list", "get"),
    ("update", "replace"),
    ("backup", "export"),
    ("load", "import"),
];
const ZTNA: Commands = &[
    ("list get create update delete", NAME),
    ("filters", "filter-values"),
];
const CONNECTOR_GROUPS: Commands = &[
    ("list get create update delete", NAME),
    ("filters", "filter-values"),
    ("connectors applications subnets wildcards", "list-<name>"),
];
const DISCOVERED: Commands = &[("list", NAME), ("filters", "filter-values")];
const QUIESCE: Commands = &[("get", "show-state"), ("set", "quiesce|activate")];
const UPGRADE: Commands = &[
    ("create update", "schedule-upgrade"),
    ("get status", "show-upgrade"),
    ("delete", "cancel-upgrade"),
];
const FILES: Commands = &[("list stop download", NAME), ("create", "start")];
const TENANT: Commands = &[
    ("license", "license get"),
    ("status", "onboarding get"),
    ("start-onboarding", "onboarding start"),
    ("start-offboarding", "onboarding start-offboarding"),
];
const REPORTS: Commands = &[(
    "agent-metric agent-properties agent-score application-metric application-score internet-metric \
     nav-traffic route-hops rum-metric rum-score zoom-participant zoom-participant-score zoom-qos",
    "<name> get",
)];

const SHARED: &[&str] = &["firewalls", "sase"];
const FIREWALLS: &[&str] = &["firewalls"];
const SASE: &[&str] = &["sase"];
/// A domain of its own.
const INCIDENTS: &[&str] = &[""];

struct Group {
    /// Its words after `strata`.
    old: &'static str,
    /// The other names of the last one.
    also: &'static str,
    /// Its words after the domain. Empty if they are the same.
    new: &'static str,
    /// The domains that have it.
    domains: &'static [&'static str],
    commands: Commands,
}

const SAME: &str = "";

const fn group(
    old: &'static str,
    also: &'static str,
    new: &'static str,
    domains: &'static [&'static str],
    commands: Commands,
) -> Group {
    Group {
        old,
        also,
        new,
        domains,
        commands,
    }
}

/// Where each group is now. The first row is `strata` itself. A command that does not fit in its group has a row of
/// its own.
#[rustfmt::skip]
const GROUPS: &[Group] = &[
    group("", "", SAME, SHARED, NONE),
    group("adem", "", SAME, SASE, REPORTS),
    group("commit", "", SAME, SHARED, NONE),
    group("deployment", "dep", SAME, SASE, NONE),
    group("deployment bandwidth-allocations", "bandwidth-allocation", SAME, SASE, EVERYDAY),
    group("deployment bgp-routing", "bgp", SAME, SASE, BGP_ROUTING),
    group("deployment internal-dns-servers", "internal-dns-server", SAME, SASE, EVERYDAY),
    group("deployment locations", "network-locations location network-location", SAME, SASE, READ),
    group("deployment remote-networks", "remote-network", SAME, SASE, EVERYDAY),
    group("deployment service-connections", "service-connection", SAME, SASE, EVERYDAY),
    group("deployment shared-infrastructure-settings", "shared-infrastructure shared-infra shared-infrastructure-setting", SAME, SASE, SETTINGS),
    group("identity", "id", SAME, SHARED, NONE),
    group("identity auth-profiles", "authentication-profiles auth-profile authentication-profile", SAME, SHARED, EVERYDAY),
    group("identity kerberos-profiles", "kerberos-server-profiles kerberos-profile kerberos-server-profile", SAME, SHARED, EVERYDAY),
    group("identity ldap-profiles", "ldap-server-profiles ldap-profile ldap-server-profile", SAME, SHARED, EVERYDAY),
    group("identity radius-profiles", "radius-server-profiles radius-profile radius-server-profile", SAME, SHARED, EVERYDAY),
    group("identity saml-profiles", "saml-server-profiles saml-profile saml-server-profile", SAME, SHARED, EVERYDAY),
    group("identity tacacs-profiles", "tacacs-server-profiles tacacs-profile tacacs-server-profile", SAME, SHARED, EVERYDAY),
    group("incidents", "incident", SAME, INCIDENTS, INCIDENT),
    group("insights", "insight", SAME, SASE, NONE),
    group("insights alerts", "alert", SAME, SASE, ALERTS),
    group("insights alerts query", "", "insights query", SASE, NONE),
    group("jobs", "", SAME, SHARED, JOBS),
    group("mobile-agent", "mobile gp", SAME, SASE, NONE),
    group("mobile-agent agent-profiles", "agent-profile", SAME, SASE, EVERYDAY),
    group("mobile-agent agent-versions", "agent-version", SAME, SASE, READ),
    group("mobile-agent auth-settings", "authentication-settings auth-setting authentication-setting", SAME, SASE, WITH_MOVE),
    group("mobile-agent enablement", "mobile-users-enable", SAME, SASE, ENABLEMENT),
    group("mobile-agent forwarding-destinations", "forwarding-profile-destinations forwarding-destination", SAME, SASE, EVERYDAY),
    group("mobile-agent forwarding-profiles", "forwarding-profile", SAME, SASE, EVERYDAY),
    group("mobile-agent forwarding-proxies", "forwarding-profile-regional-and-custom-proxies forwarding-proxy", SAME, SASE, EVERYDAY),
    group("mobile-agent forwarding-source-apps", "forwarding-profile-source-applications forwarding-source-app", SAME, SASE, EVERYDAY),
    group("mobile-agent forwarding-user-locations", "forwarding-profile-user-locations forwarding-user-location", SAME, SASE, EVERYDAY),
    group("mobile-agent global-settings", "global-setting", SAME, SASE, GLOBAL_SETTINGS),
    group("mobile-agent infrastructure-settings", "infrastructure-setting", SAME, SASE, BY_NAME),
    group("mobile-agent locations", "mobile-users-locations location", SAME, SASE, USER_LOCATIONS),
    group("mobile-agent tunnel-profiles", "tunnel-profile", SAME, SASE, EVERYDAY),
    group("network", "net", SAME, SHARED, NONE),
    group("network aggregate-interfaces", "aggregate-interface", SAME, FIREWALLS, EVERYDAY),
    group("network bgp-address-family-profiles", "bgp-address-family-profile", SAME, FIREWALLS, EVERYDAY),
    group("network bgp-auth-profiles", "bgp-auth-profile", SAME, FIREWALLS, EVERYDAY),
    group("network bgp-filtering-profiles", "bgp-filtering-profile", SAME, FIREWALLS, EVERYDAY),
    group("network bgp-redistribution-profiles", "bgp-redistribution-profile", SAME, FIREWALLS, EVERYDAY),
    group("network bgp-route-map-redistributions", "bgp-route-map-redistribution", SAME, FIREWALLS, EVERYDAY),
    group("network bgp-route-maps", "bgp-route-map", SAME, FIREWALLS, EVERYDAY),
    group("network dhcp-interfaces", "dhcp-interface", SAME, FIREWALLS, EVERYDAY),
    group("network dns-proxies", "dns-proxy", SAME, FIREWALLS, EVERYDAY),
    group("network ethernet-interfaces", "ethernet-interface", SAME, FIREWALLS, EVERYDAY),
    group("network ike-crypto-profiles", "ike-crypto-profile", SAME, SHARED, EVERYDAY),
    group("network ike-gateways", "ike-gateway", SAME, SHARED, EVERYDAY),
    group("network interface-management-profiles", "interface-management-profile", SAME, FIREWALLS, EVERYDAY),
    group("network ipsec-crypto-profiles", "ipsec-crypto-profile", SAME, SHARED, EVERYDAY),
    group("network ipsec-tunnels", "ipsec-tunnel", SAME, SHARED, EVERYDAY),
    group("network layer2-subinterfaces", "layer2-subinterface", SAME, FIREWALLS, EVERYDAY),
    group("network layer3-subinterfaces", "layer3-subinterface", SAME, FIREWALLS, EVERYDAY),
    group("network logical-routers", "logical-router", SAME, FIREWALLS, EVERYDAY),
    group("network loopback-interfaces", "loopback-interface", SAME, FIREWALLS, EVERYDAY),
    group("network nat-rules", "nat-rule", SAME, FIREWALLS, EVERYDAY),
    group("network ospf-auth-profiles", "ospf-auth-profile", SAME, FIREWALLS, EVERYDAY),
    group("network pbf-rules", "pbf-rule", SAME, FIREWALLS, EVERYDAY),
    group("network qos-profiles", "qos-profile", SAME, SHARED, EVERYDAY),
    group("network qos-rules", "qos-policy-rules qos-rule qos-policy-rule", SAME, SHARED, WITH_MOVE),
    group("network route-access-lists", "route-access-list", SAME, FIREWALLS, EVERYDAY),
    group("network route-prefix-lists", "route-prefix-list", SAME, FIREWALLS, EVERYDAY),
    group("network tunnel-interfaces", "tunnel-interface", SAME, FIREWALLS, EVERYDAY),
    group("network vlan-interfaces", "vlan-interface", SAME, FIREWALLS, EVERYDAY),
    group("network zone-protection-profiles", "zone-protection-profile", SAME, FIREWALLS, EVERYDAY),
    group("network zones", "security-zones zone security-zone", SAME, SHARED, EVERYDAY),
    group("objects", "obj", SAME, SHARED, NONE),
    group("objects address-groups", "address-group", SAME, SHARED, EVERYDAY),
    group("objects addresses", "address", SAME, SHARED, EVERYDAY),
    group("objects application-filters", "application-filter", SAME, SHARED, EVERYDAY),
    group("objects application-groups", "application-group", SAME, SHARED, EVERYDAY),
    group("objects applications", "application", SAME, SHARED, EVERYDAY),
    group("objects auto-tag-actions", "auto-tag-action", SAME, SHARED, EVERYDAY),
    group("objects dynamic-user-groups", "dynamic-user-group", SAME, SHARED, EVERYDAY),
    group("objects external-dynamic-lists", "external-dynamic-list edls edl", SAME, SHARED, EVERYDAY),
    group("objects hip-objects", "hip-object", SAME, SHARED, EVERYDAY),
    group("objects hip-profiles", "hip-profile", SAME, SHARED, EVERYDAY),
    group("objects http-profiles", "http-server-profiles http-profile http-server-profile", SAME, SHARED, EVERYDAY),
    group("objects log-forwarding-profiles", "log-forwarding-profile", SAME, SHARED, EVERYDAY),
    group("objects quarantined-devices", "quarantined-device", SAME, SHARED, QUARANTINED),
    group("objects regions", "region", SAME, SHARED, EVERYDAY),
    group("objects schedules", "schedule", SAME, SHARED, EVERYDAY),
    group("objects service-groups", "service-group", SAME, SHARED, EVERYDAY),
    group("objects services", "service", SAME, SHARED, EVERYDAY),
    group("objects syslog-profiles", "syslog-server-profiles syslog-profile syslog-server-profile", SAME, SHARED, EVERYDAY),
    group("objects tags", "tag", SAME, SHARED, EVERYDAY),
    group("operations", "ops", SAME, FIREWALLS, NONE),
    group("operations commit", "", "commit", SHARED, NONE),
    group("operations device", "", SAME, FIREWALLS, QUESTIONS),
    group("operations jobs", "", "jobs", SHARED, JOBS),
    group("operations local-config", "", SAME, FIREWALLS, LOCAL_CONFIG),
    group("security", "sec", SAME, SHARED, NONE),
    group("security anti-spyware", "anti-spyware-profiles anti-spyware-profile", SAME, SHARED, EVERYDAY),
    group("security app-override-rules", "app-override-rule", SAME, SHARED, WITH_MOVE),
    group("security auth-rules", "authentication-rules auth-rule authentication-rule", SAME, SHARED, WITH_MOVE),
    group("security decryption-profiles", "decryption-profile", SAME, SHARED, EVERYDAY),
    group("security decryption-rules", "decryption-rule", SAME, SHARED, WITH_MOVE),
    group("security dns-security", "dns-security-profiles dns-security-profile", SAME, SHARED, EVERYDAY),
    group("security file-blocking", "file-blocking-profiles file-blocking-profile", SAME, SHARED, EVERYDAY),
    group("security rules", "security-rules rule security-rule", SAME, SHARED, WITH_MOVE),
    group("security url-access", "url-access-profiles url-access-profile", SAME, SHARED, EVERYDAY),
    group("security url-categories", "url-category", SAME, SHARED, EVERYDAY),
    group("security vulnerability-protection", "vulnerability-protection-profiles vulnerability-protection-profile", SAME, SHARED, EVERYDAY),
    group("security wildfire-antivirus", "wildfire-anti-virus-profiles wildfire-antivirus-profiles wildfire-antivirus-profile", SAME, SHARED, EVERYDAY),
    group("setup", "", SAME, SHARED, NONE),
    group("setup devices", "device", SAME, FIREWALLS, DEVICES),
    group("setup folders", "folder", SAME, SHARED, EVERYDAY),
    group("setup labels", "label", SAME, SHARED, EVERYDAY),
    group("setup snippets", "snippet", SAME, SHARED, SNIPPETS),
    group("setup variables", "variable", SAME, SHARED, EVERYDAY),
    group("ztna", "", SAME, SASE, NONE),
    group("ztna applications", "apps", SAME, SASE, ZTNA),
    group("ztna connector-groups", "groups", SAME, SASE, CONNECTOR_GROUPS),
    group("ztna connector-groups scheduled-upgrade", "", "ztna connector-groups", SASE, UPGRADE),
    group("ztna connector-images", "images", SAME, SASE, LIST),
    group("ztna connectors", "connector", SAME, SASE, ZTNA),
    group("ztna connectors pcaps", "pcap", "ztna packet-captures", SASE, FILES),
    group("ztna connectors quiesce", "", "ztna connectors", SASE, QUIESCE),
    group("ztna connectors scheduled-upgrade", "", "ztna connectors", SASE, UPGRADE),
    group("ztna connectors tech-support", "tech-support-files", "ztna tech-support-files", SASE, FILES),
    group("ztna discovered-applications", "discovered-apps", SAME, SASE, DISCOVERED),
    group("ztna subnets", "subnet", SAME, SASE, ZTNA),
    group("ztna tenant", "", "ztna", SASE, TENANT),
    group("ztna wildcards", "wildcard", SAME, SASE, ZTNA),
];

/// What has no new form: the group or the command, the end of the error, and the command to look at instead, in the
/// domains of the group. If the tree has the new form after all, it counts.
const NO_NEW_FORM: &[(&str, &str, &str)] = &[
    (
        "setup devices backup",
        "was dropped, because an import could not create a device",
        "setup devices list",
    ),
    (
        "objects quarantined-devices backup",
        "was dropped, because they are a state and not a definition",
        "objects quarantined-devices list --all --output json",
    ),
    (
        "objects auto-tag-actions",
        "has no new form yet, because the vendor documents other calls for it than the SDK has",
        "",
    ),
    (
        "mobile-agent infrastructure-settings backup",
        "was dropped, because the service shows these settings only one at a time, by name",
        "mobile-agent infrastructure-settings get",
    ),
];

/// Groups that may get only some of their commands, or none (DESIGN section 5, what 1.0 leaves out).
const DISPUTED: &[&str] = &["ztna subnets"];

/// What became of a flag in all of `strata`: the flags, the new commands that it is about, divided by spaces, or none
/// if it is about every one, and what the error says. A flag that ends in `-` stands for all that begin like it. An old
/// command that is now an action or a task of its own, such as `schedule-upgrade`, has nothing here.
const FLAGS: &[(&[&str], &str, &str)] = &[
    (
        &["--position"],
        "",
        "is now `--rulebase`, which is always required; it was `pre` if left out",
    ),
    (&["--file"], "export", "is now `--to-file`"),
    (
        &["--format"],
        "export",
        "is now `--output json`, or nothing for YAML",
    ),
    (
        &["--file"],
        "update replace",
        "is now `--file` of `replace` or `import`, where the resource has them",
    ),
    // Only quarantined devices had it.
    (&["--host-id"], "create list", "is now `--name`"),
    (&["--on-conflict"], "import", super::IF_EXISTS),
    (
        &[
            "--exact-match",
            "--exclude-folder",
            "--exclude-snippet",
            "--exclude-device",
        ],
        "list",
        "is gone, because it had no effect",
    ),
    (
        &["--destination", "--destination-rule", "--where", "--anchor"],
        "move",
        "is now `--top`, `--bottom`, `--before` or `--after`",
    ),
    (
        &["--set", "--set-string"],
        "create update replace",
        "is gone; use the flag of the field, or a file",
    ),
    (&["--clear"], "create", "is gone; leave the field out"),
    // Only bandwidth allocations had it, and `replace` keeps the nodes that a file does not name.
    (
        &["--clear-spn-names"],
        "update",
        "is gone; put an empty `spn_name_list` in the file of `replace`, because without the list the nodes stay",
    ),
    (
        &["--clear", "--clear-"],
        "update replace",
        "is gone; leave the field out of the file of `replace`, where the resource has it",
    ),
    // A device had them too, and a file is all that is left for it.
    (
        &["--add-snippet", "--remove-snippet"],
        "update",
        "is gone; for a folder, use `setup snippets associate` or `disassociate`, and a file has the whole list",
    ),
    (
        &["--add-", "--remove-"],
        "update replace",
        "is gone; the flag of the field, or a file, has the whole list",
    ),
    (
        &["--timeout"],
        "wait commit job-status route-table fib-table dns-proxy interfaces rules bgp-policy-export logging-service-status",
        "is now `--wait-timeout`",
    ),
    (
        &["--poll-interval"],
        "wait commit job-status route-table fib-table dns-proxy interfaces rules bgp-policy-export logging-service-status",
        "is gone, because the pauses grow from 1 to 30 seconds",
    ),
    (
        &["--wait"],
        "commit route-table fib-table dns-proxy interfaces rules bgp-policy-export logging-service-status",
        "is gone, because it now waits unless `--no-wait` is given",
    ),
    (&["--wait"], "job-status", "is now `jobs wait`"),
    // Only a saved configuration of a firewall had these.
    (
        &["--config-version", "--local-version"],
        "download",
        "is now the first argument, which is the ID of the version and not its local version",
    ),
    (&["--output-file"], "download", "is now `--to-file`"),
    (
        &["--force"],
        "download",
        "is gone, because no file is ever overwritten",
    ),
];

/// What became of `--on-conflict` where `import` never creates and so has no `--if-exists`.
const ALWAYS_THERE: &str = "is gone, because these settings are always there and `import` changes them; look first \
                            with `--dry-run`";

/// The groups and commands that had `--position`. It was `pre` if nobody typed it, so the error always names it.
const HAD_POSITION: &[&str] = &[
    "security rules",
    "security decryption-rules",
    "security app-override-rules",
    "security auth-rules",
    "network nat-rules",
    "network qos-rules list",
    "network qos-rules move",
];

/// Flags that begin like one for a part of a list, and to which the common words about those do not apply. The first
/// three have words of their own, the next two are still there, for the members of groups, and the others are fields.
const NO_PART: &[&str] = &[
    "--add-snippet",
    "--remove-snippet",
    "--clear-spn-names",
    "--add-member",
    "--remove-member",
    "--add-host-route-to-ike-peer",
    "--remove-private-as",
];

const LATER: &str = ", which is still to come";

/// The error for `words`, which came after `strata`, without the link to the guide. `flags` are the names of the
/// flags that were typed. It repeats only what is in the tables above.
pub(super) fn find(program: Program, root: &Command, words: &[&str], flags: &[&str]) -> String {
    let (group, rest) = group_of(words);
    let command = rest.first().and_then(|word| group.command(word));
    let (name, new) = command.unwrap_or(("", ""));
    let old = join(&[group.old, name]);
    let forms = group.forms(name, new);
    let spell = |forms: &[String]| {
        let forms: Vec<String> = forms.iter().map(|form| program.spell(form)).collect();
        format!("`{}`", forms.join("` or `"))
    };
    if !are_there(root, &forms)
        && let Some((old, why, instead)) = no_new_form(&old)
    {
        let see = if instead.is_empty() {
            String::new()
        } else {
            let domains = group.domains.iter();
            let forms: Vec<String> = domains.map(|domain| join(&[domain, instead])).collect();
            let later = if are_there(root, &forms) { "" } else { LATER };
            format!("; see {}{later}", spell(&forms))
        };
        return format!("`strata {old}` {why}{see}");
    }
    let mut found = forms.iter().filter_map(|form| command_of(root, form));
    let later = if !are_there(root, &forms) {
        if DISPUTED.contains(&group.old) {
            ", which is still to come or may be left out, because the vendor's documents and the SDK disagree about it"
        } else {
            LATER
        }
    } else if !found.any(is_available) {
        ", which is not available yet"
    } else if command.is_none() && !group.is_whole(root) {
        ", which does not have every command yet"
    } else {
        ""
    };
    let had_position = command.is_some() && HAD_POSITION.iter().any(|had| is_in(&old, had));
    let position: &[&str] = if had_position { &["--position"] } else { &[] };
    let flags = [flags, position].concat();
    // `commit` was a group without a command in it.
    let new = if command.is_none() {
        let form = forms.first().and_then(|form| form.rsplit(' ').next());
        form.unwrap_or_default().to_owned()
    } else if name == "job-status" {
        // It is two commands now, and its flags are about the waiting.
        name.to_owned()
    } else {
        new.replace(NAME, name)
    };
    let changed = FLAGS
        .iter()
        .filter(|(_, of, _)| of.is_empty() || of.split(' ').any(|of| of == new))
        .flat_map(|(names, _, now)| names.iter().map(move |name| (*name, *now)))
        .filter(|(name, _)| flags.iter().any(|flag| is_flag(name, flag)));
    let is_always_there = forms.iter().filter_map(|form| command_of(root, form));
    let is_always_there = is_always_there
        .filter(|now| now.get_name() == "import")
        .any(|now| {
            !now.get_arguments()
                .any(|flag| flag.get_id() == flags::IF_EXISTS)
        });
    let changed: String = changed
        .map(|(name, now)| {
            let more = if name.ends_with('-') { "…" } else { "" };
            let now = match name == "--on-conflict" && is_always_there {
                true => ALWAYS_THERE,
                false => now,
            };
            format!("; `{name}{more}` {now}")
        })
        .collect();
    let old = join(&["strata", &old]);
    let new = spell(&forms);
    format!("`{old}` from prisma-airs-cli is now {new}{later}{changed}")
}

/// `args` without the `--region` of `ztna`, which was also taken before the command and between its words.
pub(super) fn without_region(args: &[OsString]) -> Vec<OsString> {
    let mut left = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            left.push(arg.clone());
            break;
        }
        if arg == "--region" {
            args.next();
        } else if !arg.to_str().is_some_and(|arg| arg.starts_with("--region=")) {
            left.push(arg.clone());
        }
    }
    left.extend(args.cloned());
    left
}

impl Group {
    /// The command that was typed as `word`, by its name in the table, and what it is now.
    fn command(&self, word: &str) -> Option<(&'static str, &'static str)> {
        // Both CLIs have these short names.
        let word = match word {
            "ls" => "list",
            "rm" => "delete",
            word => word,
        };
        self.commands().find(|(name, _)| *name == word)
    }

    fn commands(&self) -> impl Iterator<Item = (&'static str, &'static str)> + use<> {
        let commands = self.commands.iter();
        commands.flat_map(|(names, new)| names.split(' ').map(move |name| (name, *new)))
    }

    /// What its old command `name` is now in each domain, if `new` is what the table has for it. With two empty
    /// texts, the group itself.
    fn forms(&self, name: &str, new: &str) -> Vec<String> {
        let group = if self.new == SAME { self.old } else { self.new };
        let new = || new.split('|').map(|new| new.replace(NAME, name));
        let domains = self.domains.iter();
        domains
            .flat_map(|domain| new().map(move |new| join(&[domain, group, &new])))
            .collect()
    }

    /// Whether the tree has all that this group and those in it had, but for what has no new form.
    fn is_whole(&self, root: &Command) -> bool {
        let mut inside = GROUPS.iter().filter(|inner| is_in(inner.old, self.old));
        inside.all(|group| {
            let mut commands = group.commands().chain([("", "")]);
            commands.all(|(name, new)| {
                no_new_form(&join(&[group.old, name])).is_some()
                    || are_there(root, &group.forms(name, new))
            })
        })
    }
}

/// The innermost group that `words` name, also by its other names, and the words after it.
fn group_of<'a, 'b>(words: &'a [&'b str]) -> (&'static Group, &'a [&'b str]) {
    let (mut found, mut rest) = (&GROUPS[0], words);
    while let Some((word, after)) = rest.split_first() {
        let mut inside = GROUPS[1..].iter().filter(|group| {
            let (outer, _) = group.old.rsplit_once(' ').unwrap_or_default();
            outer == found.old
        });
        let inner = inside.find(|group| {
            let last = group.old.rsplit(' ').next();
            last == Some(word) || group.also.split_whitespace().any(|also| also == *word)
        });
        let Some(inner) = inner else {
            break;
        };
        (found, rest) = (inner, after);
    }
    (found, rest)
}

fn no_new_form(old: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    NO_NEW_FORM.iter().find(|(gone, _, _)| is_in(old, gone))
}

/// Whether the words of `old` begin with those of `group`. All of them are in `strata`, which has none.
fn is_in(old: &str, group: &str) -> bool {
    let rest = old.strip_prefix(group);
    group.is_empty() || rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

fn are_there(root: &Command, forms: &[String]) -> bool {
    forms.iter().all(|form| command_of(root, form).is_some())
}

/// Whether `flag` is the flag `name` of [`FLAGS`].
fn is_flag(name: &str, flag: &str) -> bool {
    if name.ends_with('-') {
        flag.starts_with(name) && !NO_PART.contains(&flag)
    } else {
        flag == name
    }
}

/// The words of `parts` with a space between them. A part can be empty.
fn join(parts: &[&str]) -> String {
    let words = parts.iter().flat_map(|part| part.split_whitespace());
    words.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::ffi::OsString;

    use clap::Command;

    use crate::shortcut::Program;

    /// The flags that begin like those for a part of a list, and are no such flag, will stay or have a row of their own.
    const NO_PART: &[&str] = &[
        "--add-snippet",
        "--remove-snippet",
        "--clear-spn-names",
        "--add-member",
        "--remove-member",
        "--add-host-route-to-ike-peer",
        "--remove-private-as",
    ];

    fn read(path: &str) -> String {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        std::fs::read_to_string(root.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    /// The first line of the error for `line`. Nothing if it is no old wording.
    fn error(program: Program, root: &Command, line: &str) -> String {
        let args: Vec<OsString> = line.split(' ').map(OsString::from).collect();
        let error = crate::old_wordings::find(program, root, &args);
        let error = error.map(|error| error.to_string()).unwrap_or_default();
        error.lines().next().unwrap_or_default().to_owned()
    }

    /// The texts of `text` between backticks.
    fn code(text: &str) -> Vec<&str> {
        text.split('`').skip(1).step_by(2).collect()
    }

    /// An old command in `old-commands.txt`, by its group and its own name, without `strata`.
    struct Old {
        group: String,
        name: String,
        aliases: Vec<String>,
    }

    /// Every command of `strata`, and the other names of each group by its whole one.
    fn old_commands() -> (Vec<Old>, BTreeMap<String, Vec<String>>) {
        let split = |names: &str| -> Vec<String> { names.split(", ").map(str::to_owned).collect() };
        let (mut commands, mut others) = (Vec::new(), BTreeMap::new());
        for line in read("docs/configuration/old-commands.txt").lines() {
            if let Some(names) = line.strip_prefix("# Other names: ") {
                let names = names.split("; ").filter_map(|name| name.split_once(" = "));
                others.extend(names.map(|(whole, names)| (whole.to_owned(), split(names))));
            }
            let command = line.strip_prefix("strata ");
            let Some((command, about)) = command.and_then(|line| line.split_once(" — ")) else {
                continue;
            };
            let (group, name) = command.rsplit_once(' ').unwrap_or(("", command));
            let aliases = about.split_once("[aliases: ");
            commands.push(Old {
                group: group.to_owned(),
                name: name.to_owned(),
                aliases: aliases
                    .map_or_else(Vec::new, |(_, names)| split(names.trim_end_matches(']'))),
            });
        }
        (commands, others)
    }

    /// Every way to type the name of `group`.
    fn spellings(group: &str, others: &BTreeMap<String, Vec<String>>) -> Vec<String> {
        let mut all = vec![String::new()];
        let mut whole = String::new();
        for word in group.split(' ').filter(|word| !word.is_empty()) {
            whole = format!("{whole} {word}").trim_start().to_owned();
            let names = others.get(&whole).into_iter().flatten();
            let names: Vec<&str> = [word]
                .into_iter()
                .chain(names.map(String::as_str))
                .collect();
            all = all
                .iter()
                .flat_map(|start| names.iter().map(move |name| format!("{start} {name}")))
                .collect();
        }
        all.iter()
            .map(|name| name.trim_start().to_owned())
            .collect()
    }

    /// A row of the table of groups on the migration page.
    struct Row {
        old: Vec<String>,
        now: String,
        domains: Vec<String>,
    }

    impl Row {
        fn may_be_left_out(&self) -> bool {
            self.now.contains("may be left out")
        }

        /// What the page has for the command `name` of the group `old`, after `scm`. Nothing if it has no new form.
        fn new_forms(&self, old: &str, name: &str) -> Vec<String> {
            let mut parts = self.now.split("; ");
            let first = parts.next().unwrap_or_default();
            if first.starts_with("None") {
                return Vec::new();
            }
            let group = code(first).first().copied();
            let group = group.unwrap_or(old);
            let mut verbs = vec![
                match name {
                    "backup" => "export",
                    "load" => "import",
                    // The row is about this one command.
                    _ if old.split(' ').next_back() == Some(name) => "",
                    name => name,
                }
                .to_owned(),
            ];
            for part in parts {
                let Some((new, olds)) = part.split_once("for ") else {
                    continue;
                };
                if new == "none " {
                    if code(olds).first() == Some(&name) {
                        return Vec::new();
                    }
                    continue;
                }
                if code(olds).contains(&name) || olds.starts_with("each ") {
                    verbs = code(new)
                        .iter()
                        .map(|new| new.replace("<name>", name))
                        .collect();
                }
            }
            let forms = self.domains.iter().flat_map(|domain| {
                let forms = verbs
                    .iter()
                    .map(move |verb| format!("{domain} {group} {verb}"));
                forms.map(|form| form.trim_end().to_owned())
            });
            forms.collect()
        }
    }

    /// The rows of the table on the migration page that has this heading.
    fn table(heading: &str) -> Vec<Vec<String>> {
        let page = read("docs-site/docs/migration.md");
        let mut lines = page.lines().skip_while(|line| *line != heading);
        assert!(lines.next().is_some(), "no table `{heading}`");
        let rows = lines.skip(1).take_while(|line| line.starts_with('|'));
        rows.map(|row| {
            let cells = row.trim_matches('|').split(" | ");
            cells.map(|cell| cell.trim().to_owned()).collect()
        })
        .collect()
    }

    fn groups() -> Vec<Row> {
        let owned = |texts: Vec<&str>| texts.into_iter().map(str::to_owned).collect();
        let rows = table("| Under `airs strata` | Now | In |");
        rows.iter()
            .map(|cells| Row {
                old: owned(code(&cells[0])),
                now: cells[1].clone(),
                domains: owned(code(&cells[2])),
            })
            .collect()
    }

    /// The row about a command, and the group that it has there: the longest one that fits.
    fn row_of<'a>(rows: &'a [Row], old: &Old) -> (&'a Row, &'a str) {
        let whole = format!("{} {} ", old.group, old.name);
        let whole = whole.trim_start();
        let all = rows
            .iter()
            .flat_map(|row| row.old.iter().map(move |old| (row, old.as_str())));
        let fit = all.filter(|(_, old)| whole.starts_with(&format!("{old} ")));
        let row = fit.max_by_key(|(_, old)| old.len());
        row.unwrap_or_else(|| panic!("`{whole}` is not on the migration page"))
    }

    /// Whether the tree has every word of this command.
    fn is_there(root: &Command, form: &str) -> bool {
        let mut words = form.split(' ').skip(1);
        let found = words.try_fold(root, |command, word| command.find_subcommand(word));
        found.is_some()
    }

    const POSITION: &str =
        "; `--position` is now `--rulebase`, which is always required; it was `pre` if left out";

    /// The flags of each command of `strata` that had one of its own.
    fn old_flags() -> BTreeMap<String, Vec<String>> {
        let text = read("docs/configuration/old-flags.txt");
        let lines = text.lines().filter(|line| line.starts_with("strata "));
        let lines = lines.filter_map(|line| line.split_once(": "));
        let mut all: BTreeMap<String, Vec<String>> = lines
            .map(|(command, flags)| {
                let flags = flags.split(' ').map(str::to_owned);
                (command.to_owned(), flags.collect())
            })
            .collect();
        // The hidden names, which only the head of the file has.
        let moved = all.get_mut("strata mobile-agent auth-settings move");
        moved
            .unwrap()
            .extend(["--where", "--anchor"].map(str::to_owned));
        all
    }

    /// Every old command, also with its other names and under both names of the program, has the error that the
    /// migration page has too.
    #[test]
    fn every_old_command_says_what_the_migration_page_says() {
        let root = crate::command();
        let rows = groups();
        let (commands, others) = old_commands();
        let flags = old_flags();
        // With `workflows strata-deploy` these are the 716 of the list.
        assert_eq!(commands.len(), 715);
        let mut wrong = Vec::new();
        for old in &commands {
            let (row, group) = row_of(&rows, old);
            let forms = row.new_forms(group, &old.name);
            let whole = format!("strata {} {}", old.group, old.name).replace("  ", " ");
            let had = flags.get(&whole);
            let position = if had.is_some_and(|had| had.iter().any(|flag| flag == "--position")) {
                POSITION
            } else {
                ""
            };
            let short = match old.name.as_str() {
                "list" => "ls",
                "delete" => "rm",
                name => name,
            };
            let names = [old.name.as_str(), short].into_iter();
            let names: BTreeSet<&str> = names
                .chain(old.aliases.iter().map(String::as_str))
                .collect();
            for typed in spellings(&old.group, &others) {
                for name in &names {
                    let line = format!("strata {typed} {name}").replace("  ", " ");
                    let scm = error(Program::Scm, &root, &line);
                    let whole = format!("`strata {}", old.group);
                    let is_whole = scm.starts_with(whole.trim_end());
                    let is_right = if forms.is_empty() {
                        !scm.contains("is now") && scm.contains(", because ")
                    } else {
                        let later = if forms.iter().all(|form| is_there(&root, form)) {
                            ""
                        } else if row.may_be_left_out() {
                            ", which is still to come or may be left out, because the vendor's documents and the SDK \
                             disagree about it"
                        } else {
                            ", which is still to come"
                        };
                        let now = format!(
                            " from prisma-airs-cli is now `{}`{later}{position}",
                            forms.join("` or `")
                        );
                        scm.ends_with(&now)
                    };
                    // None of these domains is reached from `airs`, so the error is the same.
                    let others = [
                        error(Program::Airs, &root, &line),
                        error(Program::Scm, &root, &format!("airs {line}")),
                    ];
                    if !is_whole || !is_right || others.iter().any(|other| *other != scm) {
                        wrong.push(format!("{line}: not {forms:?}: {scm}"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        for program in [Program::Scm, Program::Airs] {
            let deploy = error(program, &root, "workflows strata-deploy");
            let new = program.spell("workflows deploy");
            assert!(deploy.contains(&format!("is now `{new}`; ")), "{deploy}");
        }
    }

    /// The page and the program have nothing that prisma-airs-cli did not have.
    #[test]
    fn every_group_and_name_was_there() {
        let (commands, others) = old_commands();
        let old: Vec<String> = commands
            .iter()
            .map(|old| {
                format!("{} {} ", old.group, old.name)
                    .trim_start()
                    .to_owned()
            })
            .collect();
        let was_there = |group: &str| old.iter().any(|old| old.starts_with(&format!("{group} ")));
        for group in groups().iter().flat_map(|row| &row.old) {
            assert!(was_there(group), "{group}");
        }
        for group in super::GROUPS.iter().filter(|group| !group.old.is_empty()) {
            assert!(was_there(group.old), "{}", group.old);
            let also: Vec<&str> = group.also.split_whitespace().collect();
            let listed = others.get(group.old).map_or(&[][..], Vec::as_slice);
            assert_eq!(also, listed, "{}", group.old);
            for name in group
                .commands
                .iter()
                .flat_map(|(names, _)| names.split(' '))
            {
                let is_old = commands.iter().any(|old| {
                    old.group == group.old
                        && (old.name == name || old.aliases.iter().any(|alias| alias == name))
                });
                assert!(is_old, "{} {name}", group.old);
            }
        }
        for (old, _, _) in super::NO_NEW_FORM {
            assert!(was_there(old), "{old}");
        }
        for old in super::DISPUTED {
            assert!(was_there(old), "{old}");
        }
    }

    /// Whether a row of the table of common flags is about this flag of an old command.
    fn is_about(row: &[String], command: &str, flag: &str) -> bool {
        // Their new form is none of the common commands, so the common rows are not about them.
        let is_other = command.contains(" scheduled-upgrade ")
            || command == "strata insights alerts query"
            || command == "strata mobile-agent infrastructure-settings load";
        let verb = command.rsplit(' ').next().unwrap_or_default();
        let is_flag = code(&row[0]).iter().any(|old| match old.strip_suffix('…') {
            Some(start) => flag.starts_with(start) && !NO_PART.contains(&flag),
            None => *old == flag,
        });
        is_flag
            && !is_other
            && (row[1] == "Every command that had it" || code(&row[1]).contains(&verb))
    }

    /// Each flag that changed for all of `strata` says what the page says, and no other flag is named.
    #[test]
    fn every_common_flag_says_what_the_migration_page_says() {
        let root = crate::command();
        let rows = table("| Old flag | Of | Now |");
        let mut used = BTreeSet::new();
        let mut wrong = Vec::new();
        for (flags, _, _) in super::FLAGS {
            for flag in *flags {
                let flag = flag
                    .strip_suffix('-')
                    .map_or((*flag).to_owned(), |start| format!("{start}-…"));
                let is_on_page = rows.iter().any(|row| code(&row[0]).contains(&&*flag));
                assert!(is_on_page, "`{flag}` is not on the migration page");
            }
        }
        for (command, flags) in &old_flags() {
            let had_position = flags.iter().any(|flag| flag == "--position");
            for flag in flags {
                let flag = flag.as_str();
                let found = rows.iter().position(|row| is_about(row, command, flag));
                let error = error(Program::Scm, &root, &format!("{command} {flag}=s3cret"));
                // A command without a new form says only that.
                if !error.contains("is now") {
                    continue;
                }
                // `on_conflict_names_if_exists_only_where_the_import_has_it` is about these.
                if error.contains(super::ALWAYS_THERE) {
                    continue;
                }
                // It is there for every command that had it, also if another flag was typed.
                let mut error = error;
                if had_position {
                    assert!(error.contains(POSITION), "{error}");
                    if flag != "--position" {
                        error = error.replace(POSITION, "");
                    }
                }
                let about = error.split_once("; ").map_or("", |(_, about)| about);
                let is_right = match found {
                    None => about.is_empty(),
                    Some(row) => {
                        used.insert(row);
                        let now = &rows[row][2];
                        let new = code(now).into_iter().filter(|_| !now.starts_with("None"));
                        let starts = code(&rows[row][0]);
                        let named = starts
                            .iter()
                            .any(|old| about.starts_with(&format!("`{old}` is ")));
                        named
                            && about.contains("is gone") == now.starts_with("None")
                            && new
                                .into_iter()
                                .all(|new| about.contains(&format!("`{new}`")))
                    }
                };
                if !is_right || error.contains("s3cret") {
                    wrong.push(format!("{command} {flag}: {error}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        assert_eq!(
            used.len(),
            rows.len(),
            "a row of the page is about no old flag"
        );
        let all = "strata objects tags update --file x --set a --set b --add-s3cret x -- --clear";
        let error = error(Program::Scm, &root, all);
        for (flag, times) in [
            ("`--file` is", 1),
            ("`--set`", 1),
            ("`--add-…`", 1),
            ("--clear", 0),
        ] {
            assert_eq!(error.matches(flag).count(), times, "{error}");
        }
        assert!(!error.contains("s3cret"), "{error}");
    }

    /// Old commands without a working new form: the group, its commands, or none for the whole group, and the reason,
    /// which DESIGN and the migration page both give in these words.
    const EXCEPTIONS: &[(&str, &str, &str)] = &[
        (
            "setup devices",
            "backup",
            "an import could not create a device",
        ),
        (
            "objects quarantined-devices",
            "backup",
            "they are a state and not a definition",
        ),
        (
            "mobile-agent infrastructure-settings",
            "backup",
            "the service shows these settings only one at a time, by name",
        ),
        (
            "objects auto-tag-actions",
            "",
            "the vendor documents other calls for them than the SDK has",
        ),
        ("ztna subnets", "create update", DISAGREE),
    ];
    const DISAGREE: &str = "the vendor's documents and the SDK disagree about their fields";

    /// What `text` has between this heading and the next one.
    fn section<'a>(text: &'a str, heading: &str) -> &'a str {
        let after = text.split_once(&format!("\n{heading}\n"));
        let (_, after) = after.unwrap_or_else(|| panic!("no section `{heading}`"));
        let ends = ["\n## ", "\n### "].map(|next| after.find(next).unwrap_or(after.len()));
        &after[..ends[0].min(ends[1])]
    }

    /// Whether every one of `domains` has this flag in one of `forms`, or in all of its commands below them.
    fn in_each_domain(root: &Command, domains: &[String], forms: &[String], flag: &str) -> bool {
        fn has(command: &Command, name: &str) -> bool {
            let mut args = command.get_arguments();
            args.any(|arg| arg.get_long() == Some(name))
                || command.get_subcommands().any(|command| has(command, name))
        }
        let name = flag.trim_start_matches("--");
        let is_global = root
            .get_arguments()
            .any(|arg| arg.is_global_set() && arg.get_long() == Some(name));
        is_global
            || domains.iter().all(|domain| {
                let mut forms = forms.iter().filter(|form| form.starts_with(&**domain));
                forms.any(|form| {
                    let form = form.strip_prefix("scm ").unwrap_or(form);
                    super::command_of(root, form).is_some_and(|command| has(command, name))
                })
            })
    }

    /// The flags that a text names, without their values.
    fn flags_in(text: &str) -> Vec<&str> {
        let words = code(text).into_iter().flat_map(|code| code.split(' '));
        let flags = words.filter(|word| word.starts_with("--") && !word.ends_with('…'));
        flags.filter(|flag| *flag != "--help").collect()
    }

    /// A paragraph of the migration page, or one entry of a list, and the groups of `strata` that it is about.
    struct Part<'a> {
        text: &'a str,
        about: Vec<&'a str>,
    }

    /// The name of an area alone stands for all groups in it, and an entry that names no group is about those that the
    /// line above its list names.
    fn parts<'a>(page: &'a str, groups: &BTreeSet<&'a str>) -> Vec<Part<'a>> {
        let named = |text: &str, area: Option<&str>| -> Vec<&'a str> {
            let codes = code(text);
            let is_named = |group: &&'a str| {
                let (of, own) = group.split_once(' ').unwrap_or((group, ""));
                let is_own = !own.is_empty() && area.is_none_or(|area| area == of);
                codes.iter().any(|code| {
                    *code == of || is_own && super::is_in(code, own) || super::is_in(code, group)
                })
            };
            groups.iter().copied().filter(is_named).collect()
        };
        let mut all = Vec::new();
        let mut above = Vec::new();
        for text in page
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('|'))
        {
            let about = if text.starts_with("- ") {
                let area = above
                    .first()
                    .and_then(|group: &&str| group.split(' ').next());
                let own = named(text, area);
                if own.is_empty() { above.clone() } else { own }
            } else {
                above = named(text, None);
                above.clone()
            };
            all.push(Part { text, about });
        }
        all
    }

    /// A line of `lost_flags.txt`.
    struct Lost {
        group: String,
        commands: Vec<String>,
        /// The old flags, and the new one that took the place of each.
        flags: Vec<(String, Option<String>)>,
        /// The words of the page, if it does not name the flags.
        words: Option<String>,
    }

    fn lost_flags() -> Vec<Lost> {
        let text = include_str!("lost_flags.txt");
        let lines = text.lines().filter(|line| !line.starts_with('#'));
        let owned = |text: &str| text.split(' ').map(str::to_owned).collect();
        lines
            .map(|line| {
                let cells: Vec<&str> = line.split(" | ").collect();
                let flags = cells[2].split(' ').map(|flag| match flag.split_once('=') {
                    Some((old, new)) => (old.to_owned(), Some(new.to_owned())),
                    None => (flag.to_owned(), None),
                });
                Lost {
                    group: cells[0].to_owned(),
                    commands: owned(cells[1]),
                    flags: flags.collect(),
                    words: cells.get(3).map(|words| (*words).to_owned()),
                }
            })
            .collect()
    }

    /// Each old command has a new form in the tree, in each domain that the migration page names, or it is one of the
    /// exceptions, whose reason DESIGN and the page have, and whose error does not promise the command.
    #[test]
    fn every_old_command_has_a_working_new_form_or_a_reason() {
        let root = crate::command();
        let rows = groups();
        let mut seen = BTreeSet::new();
        let mut wrong = Vec::new();
        for old in old_commands().0 {
            let (row, group) = row_of(&rows, &old);
            let forms = row.new_forms(group, &old.name);
            let works = !forms.is_empty()
                && forms.iter().all(|form| {
                    let form = form.strip_prefix("scm ").unwrap_or(form);
                    let command = super::command_of(&root, form);
                    command.is_some_and(|command| {
                        !command.has_subcommands() && crate::is_available(command)
                    })
                });
            let is_exception = EXCEPTIONS.iter().any(|(group, names, _)| {
                *group == old.group
                    && (names.is_empty() || names.split(' ').any(|name| name == old.name))
            });
            if is_exception {
                let error = error(
                    Program::Scm,
                    &root,
                    &format!("strata {} {}", old.group, old.name),
                );
                if error.contains(super::LATER) && !error.contains("may be left out, because ") {
                    wrong.push(format!("the error promises it: {error}"));
                }
                seen.insert((old.group.clone(), old.name.clone()));
            }
            match (works, is_exception) {
                (false, false) => wrong.push(format!("{} {}: no {forms:?}", old.group, old.name)),
                (true, true) => {
                    wrong.push(format!("{} {}: no exception any more", old.group, old.name))
                }
                _ => {}
            }
        }
        for (group, names, _) in EXCEPTIONS {
            for name in names.split(' ').filter(|name| !name.is_empty()) {
                if !seen.contains(&((*group).to_owned(), name.to_owned())) {
                    wrong.push(format!("{group} {name}: no old command"));
                }
            }
        }
        let design = read("docs/DESIGN.md");
        let page = read("docs-site/docs/migration.md");
        for (text, heading) in [
            (&design, "### What 1.0 leaves out"),
            (&page, "### What scm leaves out"),
        ] {
            let text = section(text, heading);
            for (group, _, why) in EXCEPTIONS {
                let mut lines = text.lines();
                let is_there =
                    lines.any(|line| line.contains(&format!("{group}`")) && line.contains(why));
                if !is_there {
                    wrong.push(format!("{heading}: not that {group}: {why}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Each old flag is one of the new command, or in the table of common flags, or in `lost_flags.txt`. A flag that took
    /// its place is there, and the migration page names both where it is about that group. It cannot tell whether the
    /// page says the right thing about them.
    #[test]
    fn every_old_flag_is_still_there_or_on_the_migration_page() {
        let root = crate::command();
        let rows = groups();
        let common = table("| Old flag | Of | Now |");
        let (commands, _) = old_commands();
        let flags = old_flags();
        let page = read("docs-site/docs/migration.md");
        let page = section(&page, "### Firewalls and Prisma Access");
        let names = commands.iter().filter(|old| !old.group.is_empty());
        let parts = parts(page, &names.map(|old| old.group.as_str()).collect());
        let mut listed = BTreeMap::new();
        let mut wrong = Vec::new();
        for lost in lost_flags() {
            let mut about = parts
                .iter()
                .filter(|part| part.about.contains(&&*lost.group));
            for (flag, new) in &lost.flags {
                let is_on_page = about.clone().any(|part| {
                    let named = flags_in(part.text);
                    let is_named = |flag: &str| {
                        // The page has these as "`--password`, also with `-prompt`".
                        let ending = ["-prompt", "-stdin", "-file"].iter().find_map(|ending| {
                            Some((flag.strip_suffix(ending)?, format!("`{ending}`")))
                        });
                        named.contains(&flag)
                            || ending.is_some_and(|(start, ending)| {
                                named.contains(&start) && part.text.contains(&ending)
                            })
                    };
                    is_named(flag) && new.as_deref().is_none_or(is_named)
                });
                if lost.words.is_none() && !is_on_page {
                    wrong.push(format!("{} {flag}: not on the page", lost.group));
                }
                for command in &lost.commands {
                    let key = (lost.group.clone(), command.clone(), flag.clone());
                    let twice = listed.insert(key, new.clone());
                    assert!(twice.is_none(), "{} {command} {flag} twice", lost.group);
                }
            }
            if let Some(words) = &lost.words
                && !about.any(|part| part.text.contains(&**words))
            {
                wrong.push(format!("{}: `{words}` is not on the page", lost.group));
            }
        }
        // What the page can name for a group: what its commands have now, and what is lost or changed.
        let mut known: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let mut new_groups: BTreeMap<&str, (&[String], Vec<String>)> = BTreeMap::new();
        for old in &commands {
            let (row, group) = row_of(&rows, old);
            let forms = row.new_forms(group, &old.name);
            let whole = format!("strata {} {}", old.group, old.name).replace("  ", " ");
            let new_group = code(row.now.split("; ").next().unwrap_or_default());
            let new_group = new_group.first().copied().unwrap_or(group);
            let domains = row.domains.iter();
            let whole_group: Vec<String> = domains
                .map(|domain| format!("{domain} {new_group}"))
                .collect();
            let there =
                |forms: &[String], flag: &str| in_each_domain(&root, &row.domains, forms, flag);
            let known = known.entry(&old.group).or_default();
            // The other test is about those that are missing.
            let is_new = forms.iter().any(|form| is_there(&root, form));
            for flag in flags.get(&whole).into_iter().flatten() {
                let in_common = common.iter().find(|cells| is_about(cells, &whole, flag));
                if !is_new || in_common.is_some() {
                    known.insert(flag);
                }
                if !is_new {
                    continue;
                }
                if let Some(cells) = in_common {
                    let now = cells[2].split(". ").next().unwrap_or_default();
                    // Some are flags of another command, which the cell names too.
                    let is_other = code(now).iter().any(|code| !code.starts_with("--"));
                    let forms = if is_other { &whole_group } else { &forms };
                    // "Where the resource has them": a device has no `replace` and no `import`.
                    let has_none = whole == "strata setup devices update" && flag == "--file";
                    for new in flags_in(now) {
                        if !has_none && !there(forms, new) {
                            wrong.push(format!("{whole} {flag}: no {new}, which the table names"));
                        }
                    }
                    continue;
                }
                let key = (old.group.clone(), old.name.clone(), flag.clone());
                match (there(&forms, flag), listed.remove(&key)) {
                    (true, None) => {}
                    (true, Some(_)) => wrong.push(format!("{whole} {flag}: is still there")),
                    (false, None) => wrong.push(format!("{whole} {flag}: lost")),
                    (false, Some(new)) => {
                        known.insert(flag);
                        if let Some(new) = new.filter(|new| !there(&forms, new)) {
                            wrong.push(format!("{whole} {flag}: no {new}"));
                        }
                    }
                }
            }
            new_groups.insert(&old.group, (&row.domains, whole_group));
        }
        for (group, command, flag) in listed.keys() {
            wrong.push(format!("{group} {command} {flag}: no such old flag"));
        }
        // A part can be about several groups, so one of them has to have the flag.
        for part in &parts {
            for flag in flags_in(part.text) {
                let mut about = part.about.iter();
                let is_right = part.about.is_empty()
                    || about.any(|group| {
                        let (domains, whole_group) = &new_groups[group];
                        known[group].contains(flag)
                            || in_each_domain(&root, domains, whole_group, flag)
                    });
                if !is_right {
                    wrong.push(format!("no {flag}: {}", part.text));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The one old command that is not in `strata`. Its flags have a table of their own on the page.
    #[test]
    fn every_old_flag_of_strata_deploy_is_still_there_or_on_the_migration_page() {
        let root = crate::command();
        let text = read("docs/configuration/old-flags.txt");
        let had = text
            .lines()
            .find_map(|line| line.strip_prefix("workflows strata-deploy: "));
        let had: Vec<&str> = had.unwrap_or_default().split(' ').collect();
        let page = read("docs-site/docs/migration.md");
        let page = section(&page, "### Deploy a folder of files");
        let rows = page.lines().filter(|line| line.starts_with("| `"));
        let rows: Vec<(&str, &str)> = rows.filter_map(|line| line.split_once(" | ")).collect();
        let forms = ["scm workflows deploy".to_owned()];
        let there = |flag: &str| in_each_domain(&root, &["scm".to_owned()], &forms, flag);
        let mut wrong = Vec::new();
        for flag in had {
            let row = rows.iter().find(|(old, _)| flags_in(old).contains(&flag));
            let Some((_, now)) = row else {
                wrong.push(format!("{flag}: not on the page"));
                continue;
            };
            if now.starts_with("The same") && !there(flag) {
                wrong.push(format!("{flag}: not the same"));
            }
            let named = code(now).into_iter().filter(|code| code.starts_with("--"));
            for new in named.filter_map(|code| code.split(' ').next()) {
                if !there(new) {
                    wrong.push(format!("{flag}: no {new}"));
                }
            }
            let line = format!("workflows strata-deploy {flag}");
            let error = error(Program::Scm, &root, &line);
            if !there(flag) && !error.contains(&format!("`{flag}` is ")) {
                wrong.push(format!("{flag}: {error}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// An import of settings that are always there does not have `--if-exists`, so its error must not name it.
    #[test]
    fn on_conflict_names_if_exists_only_where_the_import_has_it() {
        let root = crate::command();
        let (mut with, mut without, mut wrong) = (0, 0, Vec::new());
        for group in super::GROUPS.iter().filter(|group| !group.old.is_empty()) {
            let Some((name, new)) = group.command("load").filter(|(_, new)| *new == "import")
            else {
                continue;
            };
            let forms = group.forms(name, new);
            if !super::are_there(&root, &forms) {
                continue;
            }
            let has_it = forms.iter().all(|form| {
                let import = super::command_of(&root, form).unwrap();
                import
                    .get_arguments()
                    .any(|flag| flag.get_id() == "if-exists")
            });
            *if has_it { &mut with } else { &mut without } += 1;
            let line = format!("strata {} load --file s3cret --on-conflict skip", group.old);
            let error = error(Program::Scm, &root, &line);
            let says = if has_it {
                "`--on-conflict` is now `--if-exists`"
            } else {
                "`--on-conflict` is gone, because these settings are always there"
            };
            if !error.contains(says) {
                wrong.push(error);
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        assert!(
            with > 30 && without >= 2,
            "{with} with it, {without} without"
        );
    }

    /// What the user has to do instead is not the same for every command that had such a flag.
    #[test]
    fn a_common_flag_says_what_fits_the_new_command() {
        let root = made_up();
        for (typed, says) in [
            (
                "strata objects tags create --clear /s3cret",
                "; `--clear` is gone; leave the field out",
            ),
            (
                "strata mobile-agent auth-settings move s3cret --where before --anchor s3cret",
                "; `--where` is now `--top`, `--bottom`, `--before` or `--after`; `--anchor` is now `--top`, `--bottom`, \
                 `--before` or `--after`",
            ),
            (
                "strata ztna connectors scheduled-upgrade update s3cret --file s3cret --set a=b --clear /s3cret",
                "`scm sase ztna connectors schedule-upgrade`, which is still to come",
            ),
            (
                "strata insights alerts query --file s3cret --set a=b --clear /s3cret",
                "`scm sase insights query`, which is still to come",
            ),
            (
                "strata mobile-agent infrastructure-settings load --file s3cret --on-conflict skip",
                "`scm sase mobile-agent infrastructure-settings replace`, which is still to come",
            ),
            ("strata security rule ls --folder s3cret", POSITION),
            (
                "strata security decryption-rules",
                "`scm firewalls security decryption-rules` or `scm sase security decryption-rules`, which is still to come",
            ),
        ] {
            let error = error(Program::Scm, &root, typed);
            assert!(error.ends_with(says), "{typed}: {error}");
            assert!(!error.contains("s3cret"), "{error}");
        }
    }

    /// `ztna` took its `--region` in every place.
    #[test]
    fn the_region_of_ztna_hides_no_command() {
        let root = made_up();
        let list = "`strata ztna connectors list` from prisma-airs-cli is now `scm sase ztna connectors list`, which is \
                    still to come";
        let after = "; `--region` now goes after the whole command";
        for (typed, says) in [
            (
                "strata ztna connectors list --region s3cret",
                list.to_owned(),
            ),
            (
                "strata ztna --region s3cret connectors list",
                format!("{list}{after}"),
            ),
            (
                "strata ztna --region=s3cret connector ls",
                format!("{list}{after}"),
            ),
            (
                "airs strata ztna connectors --region s3cret list",
                format!("{list}{after}"),
            ),
            (
                "strata ztna --region s3cret",
                "`strata ztna` from prisma-airs-cli is now `scm sase ztna`, which is still to come"
                    .to_owned(),
            ),
            (
                "strata ztna -- --region s3cret connectors list",
                "`strata ztna` from prisma-airs-cli is now `scm sase ztna`, which is still to come"
                    .to_owned(),
            ),
        ] {
            assert_eq!(error(Program::Scm, &root, typed), says, "{typed}");
        }
    }

    /// A group that is typed without a command that it had names only the group.
    #[test]
    fn a_group_says_what_became_of_it() {
        const IN_PART: &str = ", which does not have every command yet";
        const LATER: &str = ", which is still to come";
        let root = made_up();
        for (typed, new) in [
            ("strata", format!("`scm firewalls` or `scm sase`{IN_PART}")),
            (
                "strata s3cret",
                format!("`scm firewalls` or `scm sase`{IN_PART}"),
            ),
            (
                "strata obj",
                format!("`scm firewalls objects` or `scm sase objects`{IN_PART}"),
            ),
            (
                "strata objects tag s3cret",
                format!("`scm firewalls objects tags` or `scm sase objects tags`{IN_PART}"),
            ),
            (
                "strata sec",
                format!("`scm firewalls security` or `scm sase security`{LATER}"),
            ),
            ("strata ops", format!("`scm firewalls operations`{LATER}")),
            (
                "strata gp location",
                format!("`scm sase mobile-agent locations`{LATER}"),
            ),
            (
                "strata ztna connector pcap",
                format!("`scm sase ztna packet-captures`{LATER}"),
            ),
            (
                "strata incident",
                "`scm incidents`, which does not have every command yet".to_owned(),
            ),
        ] {
            let error = error(Program::Scm, &root, typed);
            assert!(
                error.ends_with(&format!(" is now {new}")),
                "{typed}: {error}"
            );
            assert!(!error.contains("s3cret"), "{error}");
        }
    }

    /// `root` with this command in it.
    fn with(root: Command, path: &[&'static str]) -> Command {
        let Some((first, rest)) = path.split_first() else {
            return root;
        };
        if root.find_subcommand(first).is_some() {
            root.mut_subcommand(first, |command| with(command, rest))
        } else {
            root.subcommand(with(Command::new(*first), rest))
        }
    }

    /// A tree in which little has landed, so that these tests stay the same when more lands in the real one.
    fn made_up() -> Command {
        let mut root = Command::new("scm")
            .subcommand(Command::new("incidents").subcommand(Command::new("get")));
        for domain in ["firewalls", "sase"] {
            for verb in ["list", "get"] {
                root = with(root, &[domain, "objects", "tags", verb]);
            }
        }
        root
    }

    /// Nothing has to be changed here when a command lands: the error looks for it in the tree.
    #[test]
    fn a_command_that_lands_is_no_longer_to_come() {
        let old = [
            ("strata network zones list", ["network", "zones", "list"]),
            ("strata objects tags backup", ["objects", "tags", "export"]),
            (
                "strata objects auto-tag-actions get",
                ["objects", "auto-tag-actions", "get"],
            ),
        ];
        for (typed, new) in old {
            let root = with(made_up(), &[&["firewalls"][..], &new].concat());
            let in_one = error(Program::Scm, &root, typed);
            assert!(
                in_one.contains(", because ") || in_one.ends_with("still to come"),
                "{in_one}"
            );
            let root = with(root, &[&["sase"][..], &new].concat());
            let new = new.join(" ");
            let now = format!("is now `scm firewalls {new}` or `scm sase {new}`");
            let error = error(Program::Scm, &root, typed);
            assert!(error.ends_with(&now), "{typed}: {error}");
        }
        // With the last command that a group had, the group is whole.
        let mut root = made_up();
        for verb in ["create", "update", "delete", "export", "import"] {
            for domain in ["firewalls", "sase"] {
                assert!(
                    error(Program::Scm, &root, "strata objects tags")
                        .ends_with("every command yet")
                );
                root = with(root, &[domain, "objects", "tags", verb]);
            }
        }
        let whole = error(Program::Scm, &root, "strata objects tags");
        assert!(whole.ends_with("`scm sase objects tags`"), "{whole}");
    }

    #[test]
    fn what_has_no_new_form_says_why() {
        let root = made_up();
        for (typed, says) in [
            (
                "strata setup device backup --file x",
                "`strata setup devices backup` was dropped, because an import could not create a device; see \
                 `scm firewalls setup devices list`, which is still to come",
            ),
            (
                "strata objects quarantined-devices backup",
                "`strata objects quarantined-devices backup` was dropped, because they are a state and not a definition; \
                 see `scm firewalls objects quarantined-devices list --all --output json` or `scm sase objects \
                 quarantined-devices list --all --output json`, which is still to come",
            ),
            (
                "strata objects auto-tag-action load",
                "`strata objects auto-tag-actions` has no new form yet, because the vendor documents other calls for it \
                 than the SDK has",
            ),
            (
                "strata gp infrastructure-setting backup",
                "`strata mobile-agent infrastructure-settings backup` was dropped, because the service shows these \
                 settings only one at a time, by name; see `scm sase mobile-agent infrastructure-settings get`, which \
                 is still to come",
            ),
        ] {
            assert_eq!(error(Program::Scm, &root, typed), says);
        }
    }
}
