//! What the grammar allows by name. Every list here is an agreement: a change to one is a change to
//! the grammar, for a reviewer to accept or refuse.

/// Whether a command acts on one existing item, which it then takes as its first argument.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Required,
    Optional,
    No,
}

/// The domains of DESIGN section 2.
pub const DOMAINS: &[&str] = &[
    "airs",
    "sase",
    "firewalls",
    "browser",
    "dlp",
    "iam",
    "subscription",
    "incidents",
    "tenant",
    "doctor",
    "workflows",
];

/// The verbs every resource uses (DESIGN section 3).
pub const VERBS: &[(&str, Item)] = &[
    ("list", Item::No),
    ("get", Item::Required),
    // The new item is not there yet, so it has no ID to be named by.
    ("create", Item::No),
    ("update", Item::Required),
    ("replace", Item::Required),
    ("delete", Item::Required),
    ("export", Item::Optional),
    ("import", Item::No),
    ("add", Item::No),
    ("remove", Item::Required),
];

/// The verbs a singleton may have: those that neither list items nor make or destroy one.
pub const SINGLETON_VERBS: &[&str] = &["get", "update", "replace", "export", "import"];

/// Never the name or an alias of a command. A name that starts with `bulk-` is banned as well.
pub const BANNED_COMMANDS: &[&str] = &["patch", "set", "backup", "load"];

/// Never the name or an alias of a flag.
pub const BANNED_FLAGS: &[&str] = &["max", "page-size", "body"];

/// Parts of `firewalls` that are not shared configuration (DESIGN section 2). Everything else in
/// `firewalls` must be the same in `sase`. The names are those of `strata` (DESIGN section 5).
pub const FIREWALLS_ONLY: &[&str] = &[
    "setup devices",
    "operations",
    "network aggregate-interfaces",
    "network bgp-address-family-profiles",
    "network bgp-auth-profiles",
    "network bgp-filtering-profiles",
    "network bgp-redistribution-profiles",
    "network bgp-route-map-redistributions",
    "network bgp-route-maps",
    "network dhcp-interfaces",
    "network dns-proxies",
    "network ethernet-interfaces",
    "network interface-management-profiles",
    "network layer2-subinterfaces",
    "network layer3-subinterfaces",
    "network logical-routers",
    "network loopback-interfaces",
    "network nat-rules",
    "network ospf-auth-profiles",
    "network pbf-rules",
    "network route-access-lists",
    "network route-prefix-lists",
    "network tunnel-interfaces",
    "network vlan-interfaces",
    "network zone-protection-profiles",
];

/// Parts of `sase` that are not shared configuration (DESIGN section 2). Everything else in `sase`
/// must be the same in `firewalls`.
pub const SASE_ONLY: &[&str] = &["deployment", "mobile-agent", "ztna", "adem", "insights"];

/// What domains register as they land. Paths leave out `scm`.
#[derive(Clone, Copy)]
pub struct Registry {
    /// Verbs beyond [`VERBS`], and whether each acts on one item.
    pub actions: &'static [(&'static str, Item)],
    /// Paths of commands that are named after a task and have no verb.
    pub tasks: &'static [&'static str],
    /// Paths of resources that have exactly one item, so their commands take none.
    pub singletons: &'static [&'static str],
    /// Paths of resources of which one item is selected on this machine. Their `get` acts on that one
    /// if it is given no item.
    pub selected: &'static [&'static str],
    /// The path of a command, and `folder` or `device`, which it takes more than once. There the flag says what the
    /// command acts on, such as the folders of a push. Everywhere else it says where one item lives.
    pub repeated: &'static [(&'static str, &'static str)],
    /// The name of a command and the short name it may also answer to.
    pub short_names: &'static [(&'static str, &'static str)],
    /// The name of a flag and its letter. No flag has a second long name.
    pub short_flags: &'static [(&'static str, char)],
}

/// What `scm` has registered.
pub const REGISTERED: Registry = Registry {
    actions: &[
        ("scan", Item::No),
        ("commit", Item::No),
        // Of the draft of the browser, which the whole tenant shares: makes it live, and throws it away.
        ("publish", Item::No),
        ("discard", Item::No),
        // Waits for one job.
        ("wait", Item::Required),
        ("use", Item::Required),
        // Of rules, whose order decides what a firewall lets pass.
        ("move", Item::Required),
        // Shows where the item is saved on this machine.
        ("path", Item::Optional),
        // Of IAM scopes.
        ("assign", Item::Required),
        ("bind", Item::Required),
        ("unbind", Item::Required),
        // Gives a service account a new secret, and settings their default values.
        ("reset", Item::Required),
        // Gives an API key a new value.
        ("regenerate", Item::Required),
        // Of API keys of the AI Gateway: gives one a new value while the old one still works for a time, and starts
        // to count its usage from zero again.
        ("rotate", Item::Required),
        ("reset-usage", Item::Required),
        // Of a deployment of the AI Gateway: whether the service reaches it, and new credentials in the place of the
        // old ones, which may stop at once.
        ("ping", Item::Required),
        ("rotate-credentials", Item::Required),
        // Asks about an email address, which need not have an account.
        ("verify", Item::No),
        // What the dashboard of runtime security says about one application, and about all of them. `trend` is also of the
        // alerts of Prisma Access.
        ("violations", Item::Required),
        ("ranking", Item::No),
        ("trend", Item::No),
        ("consumption", Item::Optional),
        // Of security profiles: shows the revisions of one, and deletes the old ones of one or of all.
        ("revisions", Item::Required),
        ("prune", Item::Optional),
        // Of custom topics: puts one in a security profile, and takes it out and deletes it.
        ("apply", Item::Required),
        ("revert", Item::Required),
        // Of custom topics: scans prompts and counts how often one topic is right.
        ("eval", Item::Required),
        // One scan of a session, the content of one that needs no session, or that of an incident or a report of
        // Enterprise DLP, and the number of all sessions over time.
        ("transaction", Item::Required),
        ("content", Item::Optional),
        ("chart", Item::No),
        // Takes an ID or a fingerprint with a flag and shows what the service has for it. For a skill, the
        // service starts a scan with that.
        ("lookup", Item::No),
        // Of scans of skills: asks for a signed URL, to which an archive can be uploaded once.
        ("upload-url", Item::No),
        // Of scans of models: adds labels or overwrites their values, removes some, and swaps in a whole new set.
        ("label", Item::Required),
        ("unlabel", Item::Required),
        ("replace-labels", Item::Required),
        // Looks for scans in all sessions and joins them with what the scanner has. No API lists scan results.
        ("search", Item::No),
        // Of batches of scans: begins one, whose state is kept on this machine, and goes on with one. `start` is also
        // of the files of a connector and of the onboarding to ZTNA Connector.
        ("start", Item::No),
        ("resume", Item::Required),
        // Of snippets: attaches one to a folder, and detaches it.
        ("associate", Item::Required),
        ("disassociate", Item::Required),
        // Of an integration of the AI Gateway: its models and the workspaces that may use it. A change is only about
        // those that are named. The two for workspaces mean the same for an integration with MCP servers.
        ("list-models", Item::Required),
        ("set-models", Item::Required),
        ("delete-models", Item::Required),
        ("list-workspaces", Item::Required),
        ("set-workspaces", Item::Required),
        // Of an integration of the AI Gateway with an MCP server: what the gateway found there, which nobody can add
        // or delete, and what the server says about itself. The first two mean the same for an MCP server of a
        // workspace.
        ("list-capabilities", Item::Required),
        ("set-capabilities", Item::Required),
        ("show-metadata", Item::Required),
        // Of an MCP server of a workspace: whether the gateway reaches it, who may use it, and who is connected to it.
        // Nobody can make a connection here, so ending one is no `delete`.
        ("test", Item::Required),
        ("list-users", Item::Required),
        ("set-users", Item::Required),
        ("list-connections", Item::Required),
        ("disconnect", Item::Required),
        // Of a usage limit of the AI Gateway: who has used how much of it, and starts to count one of these from zero
        // again.
        ("list-entities", Item::Required),
        ("reset-entity", Item::Required),
        // Of a guardrail of the AI Gateway: the MCP servers that it looks at. `sync` replaces the whole list, and
        // `set` adds or changes one. They mean the same for a guardrail of the whole tenant.
        ("list-mcp-servers", Item::Required),
        ("sync-mcp-servers", Item::Required),
        ("set-mcp-server", Item::Required),
        // Of the mobile users of a tenant: turns them on, which nothing can undo.
        ("enable", Item::No),
        // Of an agreement: shows its text, asks, and accepts it for the tenant.
        ("accept", Item::No),
        // Of red team channels, and of the alerts of Prisma Access: one summary of all. `stats` alone would look like a resource.
        ("show-stats", Item::No),
        // Take one item out of the everyday list, where nothing can delete it, and bring it back.
        ("archive", Item::Required),
        ("unarchive", Item::Required),
        // Of prompt sets: writes a CSV file with the columns for the prompts of one, and sends such a file to one.
        ("template", Item::Required),
        ("upload", Item::Required),
        // Of targets of attacks: changes only what is known of the background of one.
        ("update-profile", Item::Required),
        // Of the properties of prompts: lists the values of one, and gives it another.
        ("values", Item::Required),
        ("create-value", Item::Required),
        // Of red team scans: asks the service to stop one, lists what one tried, and shows what came of it.
        ("abort", Item::Required),
        ("attacks", Item::Required),
        ("report", Item::Required),
        // Of red team targets: what the service found out about one, and the errors of finding it out.
        ("profile", Item::Required),
        ("error-logs", Item::Required),
        // Of adapters: runs the script of one, or one that is not saved yet, and saves nothing.
        ("validate", Item::Optional),
        // Of red team targets too: asks one that need not be saved about itself, and checks how the service
        // signs in to one, saved or from a file.
        ("probe", Item::No),
        ("validate-auth", Item::Optional),
        // Of AI Gateway inference: each sends one request to the API of this name. Nouns, because that is what
        // everybody calls these APIs, and nothing is kept that could be listed.
        ("chat", Item::No),
        ("responses", Item::No),
        ("messages", Item::No),
        ("count-tokens", Item::No),
        ("embeddings", Item::No),
        ("decisions", Item::No),
        // Of what the service keeps every version of, where a version has no command of its own.
        ("list-versions", Item::Required),
        // Of the saved configurations of a firewall, and of the files of a connector: writes one to a new file.
        ("download", Item::Required),
        // Of connector groups: what belongs to one.
        ("list-connectors", Item::Required),
        ("list-applications", Item::Required),
        ("list-subnets", Item::Required),
        ("list-wildcards", Item::Required),
        // Of ZTNA Connector: the fields that `--filter` takes, or the values that one of them has.
        ("filter-values", Item::No),
        // Of the files of a connector: ends one that is in progress.
        ("stop", Item::Required),
        // Of the onboarding to ZTNA Connector: asks the service to remove the tenant from it.
        ("start-offboarding", Item::No),
        // Of connectors: the mode of one.
        ("quiesce", Item::Required),
        ("activate", Item::Required),
        ("show-state", Item::Required),
        // Of connectors and connector groups: the planned upgrade of one.
        ("schedule-upgrade", Item::Required),
        ("show-upgrade", Item::Required),
        ("cancel-upgrade", Item::Required),
        // Of users and devices of Prisma Access Browser: takes the browser away until `resume`, and makes the person sign
        // in again.
        ("suspend", Item::Required),
        ("force-reauth", Item::Required),
        // Of what a user of the browser asked for: lets the user through for a time, refuses, and ends an approval.
        ("approve", Item::Required),
        ("decline", Item::Required),
        ("revoke", Item::Required),
        // Of the configuration of the browser: writes import blocks for Terraform, which no `import` of scm takes.
        ("export-terraform", Item::No),
    ],
    tasks: &[
        "doctor",
        "workflows workspace-bootstrap",
        "workflows gateway-provider-onboard",
        "workflows deploy",
        "workflows migrate-to-scm-cli",
        // Asks for the address of the vendor's package index, which has a new credential in it each time.
        "airs supplychain pypi-auth",
        // Starts `uv`, which installs the vendor's Python package from that index into a new project.
        "airs supplychain install",
        // Describes the fields that a target can have, and writes a file to fill in for a new one. Neither is
        // about a target that is there.
        "airs redteam targets metadata",
        "airs redteam targets starter-file",
        // A query of the user's own, in a file.
        "sase insights query",
        // Questions to live firewalls, each of which starts a job. They are named after what they ask for, and
        // `rules` as an action would forbid that name to a resource.
        "firewalls operations device route-table",
        "firewalls operations device fib-table",
        "firewalls operations device dns-proxy",
        "firewalls operations device interfaces",
        "firewalls operations device rules",
        "firewalls operations device bgp-policy-export",
        "firewalls operations device logging-service-status",
    ],
    singletons: &[
        "iam user-info",
        "airs redteam eula",
        // What AgentGuard counted in the last 30 days.
        "airs supplychain agentguard-stats",
        // A tenant has one organisation in the AI Gateway, and one set of rules for who can sign in.
        "airs gateway organisation",
        "airs gateway auth-settings",
        // What the AI Gateway counted: one answer for a workspace and a window.
        "airs gateway telemetry cost",
        "airs gateway telemetry requests",
        "airs gateway telemetry latency",
        "airs gateway telemetry tokens",
        "airs gateway telemetry errors",
        "airs gateway telemetry users",
        "airs gateway telemetry user-trends",
        "airs gateway telemetry error-trends",
        "airs gateway telemetry error-category-trends",
        "airs gateway telemetry grouped-errors",
        "airs gateway telemetry rescued-retries",
        "airs gateway telemetry cache-summary",
        "airs gateway telemetry cache-hit-trend",
        "airs gateway telemetry feedback-trend",
        "airs gateway telemetry feedback-weighted",
        "airs gateway telemetry feedback-score-distribution",
        "airs gateway telemetry feedback-models",
        "airs gateway telemetry filter-boundaries",
        // How Prisma Access is set up.
        "sase deployment bgp-routing",
        "sase deployment shared-infrastructure-settings",
        // Reports on the digital experience: one answer for a tenant and a window.
        "sase adem agent-properties",
        "sase adem agent-metric",
        "sase adem agent-score",
        "sase adem application-metric",
        "sase adem application-score",
        "sase adem internet-metric",
        "sase adem nav-traffic",
        "sase adem route-hops",
        "sase adem rum-metric",
        "sase adem rum-score",
        "sase adem zoom-participant",
        "sase adem zoom-participant-score",
        "sase adem zoom-qos",
        // For all mobile users of a tenant.
        "sase mobile-agent enablement",
        "sase mobile-agent global-settings",
        "sase mobile-agent locations",
        // What a tenant has of ZTNA Connector.
        "sase ztna license",
        "sase ztna onboarding",
    ],
    selected: &["tenant"],
    repeated: &[
        ("firewalls commit", "folder"),
        ("sase commit", "folder"),
        ("firewalls operations device route-table", "device"),
        ("firewalls operations device fib-table", "device"),
        ("firewalls operations device dns-proxy", "device"),
        ("firewalls operations device interfaces", "device"),
        ("firewalls operations device rules", "device"),
        ("firewalls operations device bgp-policy-export", "device"),
        (
            "firewalls operations device logging-service-status",
            "device",
        ),
    ],
    short_names: &[
        ("list", "ls"),
        ("delete", "rm"),
        ("remove", "rm"),
        ("objects", "obj"),
        ("external-dynamic-lists", "edl"),
        ("security", "sec"),
        ("network", "net"),
        ("browser", "seb"),
        ("firewalls", "ngfw"),
    ],
    short_flags: &[("version", 'V')],
};
