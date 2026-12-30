//! Old wordings stop with an error that names their new form, or says why there is none (DESIGN
//! section 5). A flag that is still right but means something else now is no error: the section lists
//! them.

use std::ffi::OsString;

use clap::Command;

use crate::cli::is_available;
use crate::error::Error;
use crate::shortcut::Program;

mod browser;
mod strata;

/// The migration guide on the docs site (DESIGN section 8).
const MIGRATION_GUIDE: &str = "https://cdot65.github.io/scm-cli-rs/migration";

struct Moved {
    /// The first words of a prisma-airs-cli command, without the program name. The longest match wins.
    old: &'static [&'static str],
    /// The commands that replace them.
    new: &'static [&'static str],
}

const STRATA_DEPLOY: &[&str] = &["workflows", "strata-deploy"];
const ONLY_WITHOUT_CONTAINER: &str =
    "is only for items that name no container, unless `--retarget` is there too";

/// What a command in [`MOVED`] did besides, and no command does now, or what became of all its flags.
const ALSO_DROPPED: &[(&[&str], &str)] = &[
    (
        STRATA_DEPLOY,
        "it does not take a folder of prisma-airs-cli, so export again with scm, into files such as \
         `objects/addresses.yaml`",
    ),
    (
        &["redteam", "report"],
        "the HTML report of the whole environment, which it made without a job, was dropped",
    ),
    (
        RESUME,
        "a batch that prisma-airs-cli started cannot go on in scm",
    ),
    (
        FILTERING_REPLACE,
        "`update` has the flags of the fields and keeps the rest, and `replace` takes only a file with the whole profile",
    ),
    (
        INCIDENTS_QUERY,
        "it waits for the search and reads every page; `--days`, or `--start` and `--end`, say how far back, and \
         `--status`, `--severity`, `--channel` and `--data-profile-id` take the place of a filter text",
    ),
    (
        INCIDENTS_RESULTS,
        "it reads every page of a search itself; `--limit` and `--all` say how much, and `--cursor` goes on with one",
    ),
    (
        INCIDENTS_EXPORT,
        "with `--all --output json` it has every incident, and scm makes no address for a download",
    ),
    (
        INCIDENTS_GET,
        "what was matched has a command of its own, `content`, which shows it only when asked",
    ),
    (
        INCIDENTS_UPDATE,
        "it changes one incident, with a flag for each field, and does not ask",
    ),
    (LEGACY_LIST, ONLY_CURRENT),
    (LEGACY_LS, ONLY_CURRENT),
    (LEGACY_GET, ONLY_CURRENT),
    (
        LEGACY_ASSIGNEE,
        "`--assignee-id` says who, and the ID of an incident may be another one than there",
    ),
    (
        LEGACY_NOTES,
        "the flag for the notes is the same, and the ID of an incident may be another one than there",
    ),
    (
        LEGACY_STATUS,
        "`--resolution-status` has it, and the ID of an incident may be another one than there",
    ),
    (
        REPORTS_GET,
        "what was matched has a command of its own, `content`, which shows it only when asked",
    ),
    (
        DLP_RESTORE,
        "no `import` reads a backup of prisma-airs-cli, so export again with scm",
    ),
];

/// What became of `--on-conflict`. The old default was `error`.
const IF_EXISTS: &str = "is now `--if-exists`, with `fail` for `error`, which is no longer the default: without the flag, \
                         what is there and differs is changed";

/// What became of a flag of a command in [`MOVED`], if the new command does not have it like that. The error says
/// it for each one that was typed, after the command as it is there.
const FLAGS_OF_MOVED: &[(&[&str], &str, &str)] = &[
    (
        STRATA_DEPLOY,
        "--file",
        "is gone: put the file into the folder of `--dir`, or use `import --file` of its resource",
    ),
    (STRATA_DEPLOY, "--folder", ONLY_WITHOUT_CONTAINER),
    (STRATA_DEPLOY, "--snippet", ONLY_WITHOUT_CONTAINER),
    (STRATA_DEPLOY, "--device", ONLY_WITHOUT_CONTAINER),
    (
        STRATA_DEPLOY,
        "--position",
        "is gone, because the name of the file says it, such as `security/rules.pre.yaml` or \
         `security/rules.post.yaml`",
    ),
    (STRATA_DEPLOY, "--on-conflict", IF_EXISTS),
    (
        STRATA_DEPLOY,
        "--commit",
        "now also needs `--commit-folder` and `--description`",
    ),
    (
        STRATA_DEPLOY,
        "--commit-folder",
        "takes one folder and can be repeated",
    ),
    (
        STRATA_DEPLOY,
        "--admin",
        "takes one name and can be repeated",
    ),
    (
        STRATA_DEPLOY,
        "--wait",
        "is gone, because it waits unless `--no-wait` is there",
    ),
    (STRATA_DEPLOY, "--timeout", "is now `--wait-timeout`"),
    (
        STRATA_DEPLOY,
        "--poll-interval",
        "is gone, because scm chooses how often it looks",
    ),
    (
        STRATA_DEPLOY,
        "--dry-run",
        "now also reads what the tenant has",
    ),
    (SCOPES, "--workspace", ONLY_UUID),
    (GATEWAY_SCOPES, "--workspace", ONLY_UUID),
    (POLICIES_LIST, "--scope", "is now `--search`"),
    (
        POLICIES_CREATE,
        "--scope",
        "is now `--resource prn:<TSG ID>::::<scope>`",
    ),
    (
        POLICIES_CREATE,
        "--tenant-root",
        "is now `--resource prn:<TSG ID>::::`",
    ),
    (BULK_SCAN, "--output-file", TO_FILE),
    (BULK_SCAN, "--scanner", ONE_SCANNER),
    (BULK_SCAN, "--record-history", NO_HISTORY),
    (RESUME, "--output-file", TO_FILE),
    (RESUME, "--record-history", NO_HISTORY),
    (PROFILES_BACKUP, "--output-file", TO_FILE),
    (PROFILES_BACKUP, "--file-format", "is now `--output json`"),
    (
        PROFILES_BACKUP,
        "--all",
        "is gone, because `export` takes every profile unless you name one",
    ),
    (PROFILES_BACKUP, "--max-pages", NO_BOUND),
    (PROFILES_RESTORE, "--on-conflict", IF_EXISTS),
    (
        PROFILES_RESTORE,
        "--force",
        "is gone, because `import` does not ask",
    ),
    (
        PROFILES_RESTORE,
        "--expect-tsg",
        "is gone, because `import` takes a file from any tenant",
    ),
    (
        PROFILES_RESTORE,
        "--allow-other-tenant",
        "is gone, because `import` takes a file from any tenant",
    ),
    (
        PROFILES_RESTORE,
        "--name-prefix",
        "is gone, because you change it in the file",
    ),
    (
        PROFILES_RESTORE,
        "--dlp-map",
        "is gone, because you change it in the file",
    ),
    (
        PROFILES_RESTORE,
        "--on-missing-dlp",
        "is gone, because you change it in the file",
    ),
    (PROFILES_RESTORE, "--max-pages", NO_BOUND),
    (CLEANUP, "--updated-by", NOT_ASKED),
    (DASHBOARD_APP, "--app-id", AN_ITEM),
    (DASHBOARD_APP, "--app-name", LOOKED_UP),
    (DASHBOARD_VIOLATIONS, "--app-id", AN_ITEM),
    (DASHBOARD_VIOLATIONS, "--app-name", LOOKED_UP),
    (
        QUERY,
        "--filter",
        "is now `--action block` or `--action allow`",
    ),
    (QUERY, "--app-id", "is now `--app-name`"),
    (QUERY, "--offset", "is gone, because `--limit` shows more"),
    (
        QUERY,
        "--all",
        "is gone, because a high `--limit` shows everything",
    ),
    (CONTENT, "--output-file", TO_FILE),
    (LABELS_ADD, "--labels", ONE_LABEL),
    (LABELS_SET, "--labels", ONE_LABEL),
    (LABELS_DELETE, "--keys", ONE_KEY),
    (LABELS_RM, "--keys", ONE_KEY),
    (LABELS_KEYS, "--max", MOST),
    (LABELS_VALUES, "--max", MOST),
    (EVALUATIONS, "--max", MOST),
    (VIOLATIONS, "--max", MOST),
    (FILES, "--max", MOST),
    (VERSIONS, "--max", MOST),
    (VERSION_FILES, "--max", MOST),
    (
        FILES,
        "--result",
        "is gone, because `--output json` has it for each file",
    ),
    (VERSIONS, "--sort-order", NO_SORT),
    (OLD_GROUPS_LIST, "--max", MOST),
    (OLD_GROUPS_LIST, "--sort-field", NO_SORT),
    (OLD_GROUPS_LIST, "--sort-dir", NO_SORT),
    (
        OLD_GROUPS_LIST,
        "--source-types",
        "is now `--source-type`, once for each",
    ),
    (
        OLD_GROUPS_LIST,
        "--enabled-rules",
        "is now `--enabled-rule`, once for each",
    ),
    (OLD_GROUPS_CREATE, "--config", IN_FILE),
    (OLD_INSTANCES_LIST, "--max", MOST),
    (
        OLD_INSTANCES_LIST,
        "--security-rule-uuid",
        "is now `--rule-id`",
    ),
    (OLD_INSTANCES_UPDATE, "--config", IN_FILE),
    (OLD_RULES_LIST, "--max", MOST),
    (
        OLD_RULES_LIST,
        "--offset",
        "is gone, because `--limit` and `--all` show the rest",
    ),
    (OLD_SCANS_LIST, "--max", MOST),
    (OLD_SCANS_LIST, "--eval-outcome", "is now `--outcome`"),
    (OLD_SCANS_LIST, "--model-uuid", "is now `--model-id`"),
    (
        OLD_SCANS_LIST,
        "--model-version",
        "is now `--model-version-id`",
    ),
    (
        OLD_SCANS_LIST,
        "--supply-chain-group",
        "is now `--supply-chain-group-id`",
    ),
    (
        OLD_SCANS_LIST,
        "--scan-origin",
        "is gone, because `--output json` has it for each scan",
    ),
    (OLD_SCANS_CREATE, "--config", IN_FILE),
    (OLD_MODELS_LIST, "--max", MOST),
    (OLD_MODELS_LIST, "--sort-field", NO_SORT),
    (OLD_MODELS_LIST, "--sort-order", NO_SORT),
    (OLD_MODELS_LIST, "--search-query", "is now `--search`"),
    (OLD_PYPI_AUTH, "--url-file", "is now `--secret-output`"),
    (
        OLD_INSTALL,
        "--fetch-uv",
        "is gone, because scm does not download other programs, so install uv yourself",
    ),
    (OLD_GROUP_RULES_LIST, "--is-custom", "is now `--custom`"),
    (
        OLD_GROUP_RULES_LIST,
        "--security-rule-uuid",
        "is now `--rule-id`",
    ),
    (GROUP_RULES_LIST, "--is-custom", "is now `--custom`"),
    (
        GROUP_RULES_LIST,
        "--security-rule-uuid",
        "is now `--rule-id`",
    ),
    (OLD_GROUP_RULES_UPDATE, "--config", ONE_RULE),
    (GROUP_RULES_UPDATE, "--config", ONE_RULE),
    (NEW_OLD_GROUP, "--config", IN_FILE),
    (NEW_OLD_GROUP, "--name", IN_FILE),
    (NEW_OLD_GROUP, "--description", IN_FILE),
    (OLD_GROUP, "--config", MEMBERS),
    (ARTIFACT_OVERRIDES, "--config", IN_FILE),
    (ARTIFACT_OVERRIDES, "--query", "is now `--search`"),
    (ARTIFACT_OVERRIDES, "--original-scan-uuid", ORIGINAL_SCAN),
    (ARTIFACT_OVERRIDES, "--decision", ONLY_ALLOWS),
    (ARTIFACT_SCANS, "--config", IN_FILE),
    (ARTIFACT_SCANS, "--parent-uuid", "is now `--parent-id`"),
    (ARTIFACT_LOOKUP, "--config", BY_FINGERPRINT),
    (ARTIFACT_LOOKUP, "--scsg-uuid", "is now `--group-id`"),
    (SKILL_LOOKUP, "--config", BY_FINGERPRINT),
    (SKILL_LOOKUP, "--scsg-uuid", "is now `--group-id`"),
    (SKILL_SCAN, "--name", "is now `--scan-name`"),
    (SKILL_SCAN, "--timeout", "is now `--wait-timeout`"),
    (ONBOARD_MODEL, "--name", "is now `--integration-name`"),
    (ONBOARD_MODEL, "--workspace", "is now `--bind-workspace`"),
    (ONBOARD_MODEL, "--ai-provider-id", "is now `--ai-provider`"),
    (RED_TEAM_SCANS, "--target", "is now `--target-id`"),
    (RED_TEAM_SCANS, "--max", MOST),
    (RED_TEAM_SCANS_SHORT, "--target", "is now `--target-id`"),
    (RED_TEAM_SCANS_SHORT, "--max", MOST),
    (CHANNELS, "--max", MOST),
    (DOWNLOAD, "--output-file", "is now `--to-file`"),
    (ADD_VALUE, "--name", AN_ITEM),
    (STARTER_FILE, "--output-file", "is now `--to-file`"),
    (BACKUP, "--output-dir", "is now `--to-file`"),
    (BACKUP, "--file-format", "is now `--output json`"),
    (BACKUP, "--name", AN_ITEM),
    (
        RESTORE,
        "--overwrite",
        "is gone, because `import` changes the targets that are there, unless `--if-exists skip` leaves them",
    ),
    (RESTORE, "--force", "is gone, because `import` does not ask"),
    (
        RESTORE,
        "--allow-other-tenant",
        "is gone, because `import` takes a file from any tenant",
    ),
    (ADAPTER, "--adapter", AN_ITEM),
    (ADAPTER, "--channel", "is now `--channel-id`"),
    (ADAPTER, "--script-b64", "is now `--script-file`"),
    (ADAPTER, "--variables", "is now `--variables-file`"),
    (ADAPTER, "--max", MOST),
    (SET_MODELS, "--model", IN_FILE),
    (SET_MODELS, "--set", IN_FILE),
    (SET_MODELS, "--set-string", IN_FILE),
    (
        SET_WORKSPACES,
        "--workspace-binding",
        "is now `--enable` or `--disable`",
    ),
    (
        SET_WORKSPACES,
        "--preserve-existing",
        "is gone, because a workspace that is not named stays unless you give `--remove-others`",
    ),
    (SET_WORKSPACES, "--set", IN_FILE),
    (SET_WORKSPACES, "--set-string", IN_FILE),
    (SERVICE_KEYS, "--scopes", ONE_SCOPE),
    (SERVICE_KEYS, "--alert-emails", ONE_EMAIL),
    (SERVICE_KEYS, "--set", IN_FILE),
    (SERVICE_KEYS, "--set-string", IN_FILE),
    (SERVICE_KEYS, "--organisation-id", ITS_LOGIN),
    (SERVICE_KEYS, "--type", FROM_COMMAND),
    (SERVICE_KEYS, "--transition-ms", WITH_UNIT),
    (USER_KEYS, "--scopes", ONE_SCOPE),
    (USER_KEYS, "--alert-emails", ONE_EMAIL),
    (USER_KEYS, "--set", IN_FILE),
    (USER_KEYS, "--set-string", IN_FILE),
    (USER_KEYS, "--organisation-id", ITS_LOGIN),
    (USER_KEYS, "--type", FROM_COMMAND),
    (USER_KEYS, "--transition-ms", WITH_UNIT),
    (SERVICE_KEY, "--scopes", ONE_SCOPE),
    (SERVICE_KEY, "--alert-emails", ONE_EMAIL),
    (SERVICE_KEY, "--force", NO_QUESTION),
    (SERVICE_KEY, "--file", IMPORTED),
    (SERVICE_KEY, "--set", IMPORTED),
    (SERVICE_KEY, "--set-string", IMPORTED),
    (
        SERVICE_KEY,
        "--reset-usage",
        "is now the command `reset-usage`",
    ),
    (USER_KEY, "--scopes", ONE_SCOPE),
    (USER_KEY, "--alert-emails", ONE_EMAIL),
    (USER_KEY, "--force", NO_QUESTION),
    (USER_KEY, "--file", IMPORTED),
    (USER_KEY, "--set", IMPORTED),
    (USER_KEY, "--set-string", IMPORTED),
    (
        USER_KEY,
        "--reset-usage",
        "is now the command `reset-usage`",
    ),
    (SYNC_SERVERS, "--set", IN_FILE),
    (SYNC_SERVERS, "--set-string", IN_FILE),
    (SET_SERVER, "--file", FROM_FLAGS),
    (SET_SERVER, "--set", FROM_FLAGS),
    (SET_SERVER, "--set-string", FROM_FLAGS),
    (MCP_LIST, "--workspace", "is now `--in-workspace`"),
    (MCP_LIST, "--page-size", "is now `--limit`"),
    (MCP_LIST, "--current-page", "is now `--limit` or `--all`"),
    (MCP_LIST, "--organisation-id", ITS_LOGIN),
    (MCP_CREATE, "--organisation-id", ITS_LOGIN),
    (MCP_CREATE, "--configurations", IN_FILE),
    (MCP_CREATE, "--secret-mappings", IN_FILE),
    (MCP_CREATE, "--tag", IN_FILE),
    (MCP_CREATE, "--set", IN_FILE),
    (MCP_CREATE, "--set-string", IN_FILE),
    (MCP_UPDATE, "--configurations", IN_FILE),
    (MCP_UPDATE, "--secret-mappings", IN_FILE),
    (MCP_UPDATE, "--tag", IN_FILE),
    (MCP_UPDATE, "--set", IN_FILE),
    (MCP_UPDATE, "--set-string", IN_FILE),
    (
        MCP_UPDATE,
        "--clear-tags",
        "is now `tags: null` in `--file`",
    ),
    (MCP_UPDATE, "--force", NO_QUESTION),
    (MCP_SET_CAPABILITIES, "--capability", IN_FILE),
    (MCP_SET_CAPABILITIES, "--set", IN_FILE),
    (MCP_SET_CAPABILITIES, "--set-string", IN_FILE),
    (MCP_SET_WORKSPACES, "--set", IN_FILE),
    (MCP_SET_WORKSPACES, "--set-string", IN_FILE),
    (
        MCP_SET_WORKSPACES,
        "--workspace-binding",
        "is now `--enable` or `--disable`",
    ),
    (
        MCP_SET_WORKSPACES,
        "--preserve-existing",
        "is gone, because a workspace that is not named stays unless you give `--remove-others`",
    ),
    (DEPLOYMENT_ARCHIVE, "--organisation-id", ITS_LOGIN),
    (AUTH_SETTINGS_GET, "--tsg-id", ITS_LOGIN),
    (AUTH_SETTINGS_UPDATE, "--tsg-id", ITS_LOGIN),
    (
        AUTH_SETTINGS_UPDATE,
        "--domains",
        "is now `--domain`, once for each",
    ),
    (
        AUTH_SETTINGS_UPDATE,
        "--scim-token",
        "is now `--scim-token-file` or `--scim-token-stdin`",
    ),
    (AUTH_SETTINGS_UPDATE, "--auth-settings", IN_FILE),
    (AUTH_SETTINGS_UPDATE, "--set", IN_FILE),
    (AUTH_SETTINGS_UPDATE, "--set-string", IN_FILE),
    (ORGANISATION_UPDATE, "--set", IN_FILE),
    (ORGANISATION_UPDATE, "--set-string", IN_FILE),
    (ORGANISATION_UPDATE, "--force", NO_QUESTION),
    (AGENTGUARD_SCANS_LIST, "--max", MOST),
    (AGENTGUARD_RULES_LIST, "--max", MOST),
    (
        STATS,
        "--time-period",
        "is gone, because the service has only one window",
    ),
];

/// The same for each command of an area.
const FLAGS_OF_MOVED_EVERYWHERE: &[(&[&str], &str, &str)] = &[
    (DLP_PATTERNS, "--body", IN_FILE),
    (DLP_PATTERNS, "--body-file", IN_FILE),
    (DLP_PATTERNS, "--config", IN_FILE),
    (DLP_PATTERNS, "--set", ITS_FLAG),
    (DLP_PATTERNS, "--clear", WITHOUT_FIELD),
    (DLP_PATTERNS, "--include-predefined", ALWAYS_SHOWN),
    (DLP_PATTERNS, "--sort", SORTED),
    (DLP_PATTERNS, "--max", MOST),
    (DLP_PATTERNS, "--size", MOST),
    (DLP_PATTERNS, "--page", WHOLE_LIST),
    (DLP_PATTERNS, "--offset", WHOLE_LIST),
    (DLP_DICTIONARIES, "--body", IN_FILE),
    (DLP_DICTIONARIES, "--body-file", IN_FILE),
    (DLP_DICTIONARIES, "--config", IN_FILE),
    (DLP_DICTIONARIES, "--set", ITS_FLAG),
    (DLP_DICTIONARIES, "--clear", WITHOUT_FIELD),
    (DLP_DICTIONARIES, "--include-predefined", ALWAYS_SHOWN),
    (DLP_DICTIONARIES, "--sort", SORTED),
    (DLP_DICTIONARIES, "--max", MOST),
    (DLP_DICTIONARIES, "--size", MOST),
    (DLP_DICTIONARIES, "--page", WHOLE_LIST),
    (DLP_DICTIONARIES, "--offset", WHOLE_LIST),
    (
        DLP_PATTERNS,
        "--regex",
        "is now `--regexes-file`, a file with one in each line",
    ),
    (DLP_PATTERNS, "--weighted-regex", IN_FILE),
    (DLP_PATTERNS, "--tag", IN_FILE),
    (
        DLP_PATTERNS,
        "--confidence-levels",
        "is now `--confidence-level`, once for each",
    ),
    (
        DLP_DICTIONARIES,
        "--file",
        "with the keywords is now `--keywords-file`, and `--file` takes a definition of the whole dictionary",
    ),
    (DLP_DICTIONARIES, "--metadata-file", IN_FILE),
    (DLP_DICTIONARIES, "--region", "is now `--region-name`"),
    (
        DLP_DICTIONARIES,
        "--classification",
        "is gone, because the service has no such field",
    ),
    (DLP_DICTIONARIES, "--keywords", KEYWORDS_IN_JSON),
    (DLP_DICTIONARIES, "--include-keywords", KEYWORDS_IN_JSON),
    (PATTERNS_REPLACE, "--force", REPLACE_DOES_NOT_ASK),
    (DICTIONARIES_REPLACE, "--force", REPLACE_DOES_NOT_ASK),
    (DLP_PROFILES, "--body", IN_FILE),
    (DLP_PROFILES, "--body-file", IN_FILE),
    (DLP_PROFILES, "--config", IN_FILE),
    (DLP_PROFILES, "--set", ITS_FLAG),
    (DLP_PROFILES, "--clear", WITHOUT_FIELD),
    (DLP_PROFILES, "--include-predefined", ALWAYS_SHOWN),
    (DLP_PROFILES, "--pattern-id", IN_RULES),
    (DLP_PROFILES, "--combinator", IN_RULES),
    (DLP_PROFILES, "--confidence", IN_RULES),
    (
        DLP_PROFILES,
        "--profile-type",
        "is gone, because the service sets it: a new data profile is `advanced`",
    ),
    (DLP_PROFILES, "--sort", SORTED),
    (DLP_PROFILES, "--max", MOST),
    (DLP_PROFILES, "--size", MOST),
    (DLP_PROFILES, "--page", WHOLE_LIST),
    (DLP_PROFILES, "--offset", WHOLE_LIST),
    (DOCUMENT_TYPES, "--body", IN_FILE),
    (DOCUMENT_TYPES, "--body-file", IN_FILE),
    (DOCUMENT_TYPES, "--config", IN_FILE),
    (
        DOCUMENT_TYPES,
        "--file",
        "with the document is now `--sample-file`, and `--file` takes a definition",
    ),
    (DOCUMENT_TYPES, "--positive", "is now `--positive-file`"),
    (DOCUMENT_TYPES, "--negative", "is now `--negative-file`"),
    (DOCUMENT_TYPES, "--sort", SORTED),
    (DOCUMENT_TYPES, "--max", MOST),
    (DOCUMENT_TYPES, "--size", MOST),
    (DOCUMENT_TYPES, "--page", WHOLE_LIST),
    (DOCUMENT_TYPES, "--offset", WHOLE_LIST),
    (EDM_DATASETS, "--sort", SORTED),
    (EDM_DATASETS, "--max", MOST),
    (EDM_DATASETS, "--size", MOST),
    (EDM_DATASETS, "--page", WHOLE_LIST),
    (EDM_DATASETS, "--offset", WHOLE_LIST),
    (PROFILES_CREATE, "--name", IN_FILE),
    (PROFILES_CREATE, "--description", IN_FILE),
    (PROFILES_CREATE, "--granular", IN_FILE),
    (DATA_PROFILES_REPLACE, "--name", IN_FILE),
    (DATA_PROFILES_REPLACE, "--description", IN_FILE),
    (DATA_PROFILES_REPLACE, "--granular", IN_FILE),
    (DATA_PROFILES_REPLACE, "--force", REPLACE_DOES_NOT_ASK),
    (DLP_FILTERING, "--body", IN_FILE),
    (DLP_FILTERING, "--body-file", IN_FILE),
    (DLP_FILTERING, "--config", IN_FILE),
    (DLP_FILTERING, "--sort", SORTED),
    (DLP_FILTERING, "--max", MOST),
    (DLP_FILTERING, "--size", MOST),
    (DLP_FILTERING, "--page", WHOLE_LIST),
    (DLP_FILTERING, "--offset", WHOLE_LIST),
    (DLP_POLICIES, "--body", IN_FILE),
    (DLP_POLICIES, "--body-file", IN_FILE),
    (DLP_POLICIES, "--config", IN_FILE),
    (DLP_POLICIES, "--set", ITS_FLAG),
    (DLP_POLICIES, "--clear", WITHOUT_FIELD),
    (DLP_POLICIES, "--sort", SORTED),
    (DLP_POLICIES, "--max", MOST),
    (DLP_POLICIES, "--size", MOST),
    (DLP_POLICIES, "--page", WHOLE_LIST),
    (DLP_POLICIES, "--offset", WHOLE_LIST),
    (DLP_PERIPHERALS, "--body", IN_FILE),
    (DLP_PERIPHERALS, "--body-file", IN_FILE),
    (DLP_PERIPHERALS, "--config", IN_FILE),
    (DLP_PERIPHERALS, "--sort", SORTED),
    (DLP_PERIPHERALS, "--max", MOST),
    (DLP_PERIPHERALS, "--size", MOST),
    (DLP_PERIPHERALS, "--page", WHOLE_LIST),
    (DLP_PERIPHERALS, "--offset", WHOLE_LIST),
    (DLP_FILTERING, "--granular", IN_FILE),
    (FILTERING_REPLACE, "--file-based", TRUE_OR_FALSE),
    (FILTERING_REPLACE, "--non-file-based", TRUE_OR_FALSE),
    (FILTERING_REPLACE, "--end-user-coaching", TRUE_OR_FALSE),
    (
        DLP_PERIPHERALS,
        "--peripheral-type",
        "is now `--type`, once for each",
    ),
    (DLP_PERIPHERALS_REPLACE, "--force", REPLACE_DOES_NOT_ASK),
    (
        DLP_OCR,
        "--target-service",
        "is now the item, as in `ocr get ngfw`",
    ),
    (DLP_OCR, "--body", "is now `--enablement`"),
    (DLP_OCR, "--body-file", "is now `--enablement`"),
    (DLP_OCR, "--config", "is now `--enablement`"),
    (DLP_BACKUP, "--output-file", TO_FILE),
    (DLP_BACKUP, "--file-format", "is now `--output json`"),
    (
        DLP_BACKUP,
        "--resources",
        "is gone, because each resource has a file of its own",
    ),
    (DLP_BACKUP, "--max-pages", NO_BOUND),
    (
        DLP_BACKUP,
        "--skip-unsupported",
        "is gone: each `export` says what it leaves out",
    ),
    (
        DLP_RESTORE,
        "--expect-tsg",
        "is gone, because `import` takes a file from any tenant",
    ),
    (
        DLP_RESTORE,
        "--allow-other-tenant",
        "is gone, because `import` takes a file from any tenant",
    ),
    (
        DLP_RESTORE,
        "--force",
        "is gone, because `import` does not ask",
    ),
    (
        DLP_RESTORE,
        "--name-prefix",
        "is gone: change the names in the file",
    ),
    (DLP_RESTORE, "--on-conflict", IF_EXISTS),
    (DLP_RESTORE, "--pattern-map", NO_MAPPING),
    (DLP_RESTORE, "--skip-unresolved", NO_MAPPING),
    (DLP_RESTORE, "--max-pages", NO_BOUND),
    (ARTIFACTS, "--max", MOST),
    (ARTIFACTS, "--sort-field", NO_SORT),
    (ARTIFACTS, "--sort-order", NO_SORT),
    (ARTIFACTS, "--artifact-type", ONLY_SKILLS),
    (ARTIFACT_SCANS, "--max", MOST),
    (ARTIFACT_SCANS, "--sort-field", NO_SORT),
    (ARTIFACT_SCANS, "--sort-order", NO_SORT),
    (ARTIFACT_SCANS, "--artifact-type", ONLY_SKILLS),
    (
        ARTIFACT_SCANS,
        "--rule-instance-uuid",
        "is now `--rule-instance-id`",
    ),
    (ARTIFACT_OVERRIDES, "--max", MOST),
    (ARTIFACT_OVERRIDES, "--sort-field", NO_SORT),
    (ARTIFACT_OVERRIDES, "--sort-dir", NO_SORT),
    (ARTIFACT_OVERRIDES, "--artifact-type", ONLY_SKILLS),
    // These were flags of scm, when `model-security` was an area of its own.
    (OLD_INSTANCES, "--group", "is now `--model-group`"),
    (OLD_SCANS, "--group-id", "is now `--model-group-id`"),
    (EARLIER_EVALUATIONS, "--scan-id", OF_MODEL_SCAN),
    (EARLIER_VIOLATIONS, "--scan-id", OF_MODEL_SCAN),
    (EARLIER_FILES, "--scan-id", OF_MODEL_SCAN),
    (SUPPLY_CHAIN_GROUPS, "--max", MOST),
    (SUPPLY_CHAIN_GROUPS, "--sort-field", NO_SORT),
    (SUPPLY_CHAIN_GROUPS, "--sort-dir", NO_SORT),
    (SKILLS, "--max", MOST),
    (SKILLS, "--sort-field", NO_SORT),
    (SKILLS, "--sort-order", NO_SORT),
    (SKILLS, "--artifact-type", ONLY_SKILLS),
    (
        SKILLS,
        "--rule-instance-uuid",
        "is now `--rule-instance-id`",
    ),
    (GROUPS, "--max", MOST),
    (DASHBOARD, "--interval", DAYS),
    (SCAN_LOGS, "--interval", DAYS),
    (DASHBOARD, "--unit", WHOLE_DAYS),
    (SCAN_LOGS, "--unit", WHOLE_DAYS),
    (SCAN_LOGS, "--max-pages", NO_BOUND),
    (SCAN_LOGS, "--max-events", NO_BOUND),
    (SCAN_LOGS, "--max-requests", NO_BOUND),
    (SCAN_LOGS, "--concurrency", NO_BOUND),
    (SCAN_LOGS, "--timeout", NO_BOUND),
    (SCAN_LOGS, "--scanner", ONE_SCANNER),
    (
        TELEMETRY,
        "--ai-org-models",
        "is now `--model`, once for each",
    ),
    (
        TELEMETRY,
        "--api-key-ids",
        "is now `--api-key-id`, once for each",
    ),
    (
        TELEMETRY,
        "--status-codes",
        "is now `--status-code`, once for each",
    ),
    (
        TELEMETRY,
        "--metadata",
        "is now `--metadata <key>=<value>`, once for each key",
    ),
    (TELEMETRY, "--cost-min", "is now `--min-cost`"),
    (TELEMETRY, "--cost-max", "is now `--max-cost`"),
    (TELEMETRY, "--total-units-min", "is now `--min-tokens`"),
    (TELEMETRY, "--total-units-max", "is now `--max-tokens`"),
    (TELEMETRY, "--columns", "is now `--column`, once for each"),
];

/// It was the most items with `--all`.
const MOST: &str = "is now `--limit`";
const AN_ITEM: &str = "is now the item, the first argument";
const IN_FILE: &str = "is now `--file`";
const FROM_FLAGS: &str = "is now `--run-on` and `--capability-id`";

const IMPORTED: &str = "is now `import --file`";
const ONE_SCOPE: &str = "is now `--scope`, once for each";
const ONE_EMAIL: &str = "is now `--alert-email`, once for each";
const FROM_COMMAND: &str = "is gone, because the command says it";
const WITH_UNIT: &str = "is now `--transition`, which has its unit, such as `30m` or `2h`";

const NO_QUESTION: &str = "is gone, because `update` does not ask";
const ITS_LOGIN: &str = "is gone, because it is the tenant of the login";

const MCP_LIST: &[&str] = &["gateway", "mcp", "integrations", "list"];
const MCP_CREATE: &[&str] = &["gateway", "mcp", "integrations", "create"];
const MCP_UPDATE: &[&str] = &["gateway", "mcp", "integrations", "update"];
const MCP_SET_CAPABILITIES: &[&str] = &["gateway", "mcp", "integrations", "capabilities", "set"];
const MCP_SET_WORKSPACES: &[&str] = &["gateway", "mcp", "integrations", "workspaces", "set"];

const DEPLOYMENT_CREATE: &[&str] = &["gateway", "deployments", "create"];
const DEPLOYMENT_UPDATE: &[&str] = &["gateway", "deployments", "update"];
const DEPLOYMENT_ARCHIVE: &[&str] = &["gateway", "deployments", "archive"];

const ORGANISATION_UPDATE: &[&str] = &["gateway", "organisations", "self", "update"];
const AUTH_SETTINGS_GET: &[&str] = &["gateway", "organisations", "auth-settings", "get"];
const AUTH_SETTINGS_UPDATE: &[&str] = &["gateway", "organisations", "auth-settings", "update"];
const AGENTGUARD_SCANS_LIST: &[&str] = &["supplychain", "scans", "list"];
const AGENTGUARD_RULES_LIST: &[&str] = &["agentguard", "rules", "list"];
const STATS: &[&str] = &["supplychain", "stats"];
const TELEMETRY: &[&str] = &["gateway", "telemetry"];
const DLP_PATTERNS: &[&str] = &["runtime", "dlp", "patterns"];
const DLP_DICTIONARIES: &[&str] = &["runtime", "dlp", "dictionaries"];
const PATTERNS_REPLACE: &[&str] = &["runtime", "dlp", "patterns", "replace"];
const DICTIONARIES_REPLACE: &[&str] = &["runtime", "dlp", "dictionaries", "replace"];
const REPLACE_DOES_NOT_ASK: &str = "is gone, because `replace` does not ask";
const DLP_FILTERING: &[&str] = &["runtime", "dlp", "filtering-profiles"];
const FILTERING_REPLACE: &[&str] = &["runtime", "dlp", "filtering-profiles", "replace"];
const TRUE_OR_FALSE: &str = "now takes `true` or `false`";
const DLP_POLICIES: &[&str] = &["runtime", "dlp", "endpoint-policies"];
const DLP_PERIPHERALS: &[&str] = &["runtime", "dlp", "peripherals"];
const DLP_PERIPHERALS_REPLACE: &[&str] = &["runtime", "dlp", "peripherals", "replace"];
const DLP_OCR: &[&str] = &["runtime", "dlp", "ocr"];
const DLP_BACKUP: &[&str] = &["runtime", "dlp", "backup"];
const DLP_RESTORE: &[&str] = &["runtime", "dlp", "restore"];
const INCIDENTS_QUERY: &[&str] = &["runtime", "dlp", "incidents", "query"];
const INCIDENTS_RESULTS: &[&str] = &["runtime", "dlp", "incidents", "results"];
const INCIDENTS_EXPORT: &[&str] = &["runtime", "dlp", "incidents", "export"];
const INCIDENTS_GET: &[&str] = &["runtime", "dlp", "incidents", "get"];
const INCIDENTS_UPDATE: &[&str] = &["runtime", "dlp", "incidents", "update"];
const LEGACY_LIST: &[&str] = &["runtime", "dlp", "legacy-incidents", "list"];
const LEGACY_LS: &[&str] = &["runtime", "dlp", "legacy-incidents", "ls"];
const LEGACY_GET: &[&str] = &["runtime", "dlp", "legacy-incidents", "get"];
const LEGACY_ASSIGNEE: &[&str] = &["runtime", "dlp", "legacy-incidents", "set-assignee"];
const LEGACY_NOTES: &[&str] = &["runtime", "dlp", "legacy-incidents", "set-notes"];
const LEGACY_STATUS: &[&str] = &[
    "runtime",
    "dlp",
    "legacy-incidents",
    "set-resolution-status",
];
const REPORTS_GET: &[&str] = &["runtime", "dlp", "reports", "get"];
const ONLY_CURRENT: &str = "the vendor has deprecated the older API, so an incident may have another ID than there; \
                            the flags of `list` are other ones, and it needs no region";
const ITS_FLAG: &str = "is now the flag of the field, or `replace --file`";
const WITHOUT_FIELD: &str = "is now `replace --file` with a definition that lacks the field";
const ALWAYS_SHOWN: &str =
    "is gone, because `list` always shows them; `--type custom` leaves them out";
const SORTED: &str = "is gone, because `list` is always sorted by the name";
const WHOLE_LIST: &str = "is gone: `--limit` and `--all` show the rest";
const KEYWORDS_IN_JSON: &str =
    "is gone, because `get --output json` always has them and `list` never does";
const NO_MAPPING: &str =
    "is gone: put the IDs and versions of the other tenant into the file of the data profiles";
const DLP_PROFILES: &[&str] = &["runtime", "dlp", "profiles"];
const PROFILES_CREATE: &[&str] = &["runtime", "dlp", "profiles", "create"];
const DATA_PROFILES_REPLACE: &[&str] = &["runtime", "dlp", "profiles", "replace"];
const IN_RULES: &str = "is now a part of `detection_rules` in `--file`";
const DOCUMENT_TYPES: &[&str] = &["runtime", "dlp", "document-types"];
const EDM_DATASETS: &[&str] = &["runtime", "dlp", "edm-datasets"];
const PLUGIN_CREATE: &[&str] = &["gateway", "plugins", "create"];

const RED_TEAM_SCANS: &[&str] = &["redteam", "list"];
const RED_TEAM_SCANS_SHORT: &[&str] = &["redteam", "ls"];
const CHANNELS: &[&str] = &["redteam", "network-broker"];
const DOWNLOAD: &[&str] = &["redteam", "prompt-sets", "download"];
const ADD_VALUE: &[&str] = &["redteam", "properties", "add-value"];
const STARTER_FILE: &[&str] = &["redteam", "targets", "init"];
const BACKUP: &[&str] = &["redteam", "targets", "backup"];
const RESTORE: &[&str] = &["redteam", "targets", "restore"];
const ADAPTER: &[&str] = &["redteam", "adapter"];
const SET_MODELS: &[&str] = &["gateway", "integrations", "models", "set"];
const SET_WORKSPACES: &[&str] = &["gateway", "integrations", "workspaces", "set"];
/// The API keys of the gateway of each kind, and the change of one.
const SERVICE_KEYS: &[&str] = &["gateway", "api-keys", "service"];
const SERVICE_KEY: &[&str] = &["gateway", "api-keys", "service", "update"];
const USER_KEYS: &[&str] = &["gateway", "api-keys", "user"];
const USER_KEY: &[&str] = &["gateway", "api-keys", "user", "update"];
const SYNC_SERVERS: &[&str] = &["gateway", "admin-guardrails", "mcp-servers", "sync"];
const SET_SERVER: &[&str] = &["gateway", "admin-guardrails", "mcp-servers", "upsert"];

/// Each domain adds its own entries here when it lands. Those of `strata` are in [`strata`].
const MOVED: &[Moved] = &[
    Moved {
        old: &["runtime", "dlp"],
        new: &["dlp"],
    },
    Moved {
        old: DLP_PATTERNS,
        new: &["dlp data-patterns"],
    },
    Moved {
        old: &["runtime", "dlp", "patterns", "patch"],
        new: &["dlp data-patterns update"],
    },
    Moved {
        old: DLP_DICTIONARIES,
        new: &["dlp dictionaries"],
    },
    Moved {
        old: &["runtime", "dlp", "dictionaries", "patch"],
        new: &["dlp dictionaries update"],
    },
    Moved {
        old: PATTERNS_REPLACE,
        new: &["dlp data-patterns replace"],
    },
    Moved {
        old: DICTIONARIES_REPLACE,
        new: &["dlp dictionaries replace"],
    },
    Moved {
        old: DLP_BACKUP,
        new: &[
            "dlp dictionaries export",
            "dlp data-patterns export",
            "dlp data-profiles export",
        ],
    },
    Moved {
        old: DLP_RESTORE,
        new: &[
            "dlp dictionaries import --file",
            "dlp data-patterns import --file",
            "dlp data-profiles import --file",
        ],
    },
    Moved {
        old: DLP_PROFILES,
        new: &["dlp data-profiles"],
    },
    Moved {
        old: PROFILES_CREATE,
        new: &["dlp data-profiles create"],
    },
    Moved {
        old: &["runtime", "dlp", "profiles", "patch"],
        new: &["dlp data-profiles update"],
    },
    Moved {
        old: DATA_PROFILES_REPLACE,
        new: &["dlp data-profiles replace"],
    },
    Moved {
        old: DLP_FILTERING,
        new: &["dlp filtering-profiles"],
    },
    Moved {
        old: FILTERING_REPLACE,
        new: &[
            "dlp filtering-profiles update",
            "dlp filtering-profiles replace",
        ],
    },
    Moved {
        old: DOCUMENT_TYPES,
        new: &["dlp document-types"],
    },
    Moved {
        old: EDM_DATASETS,
        new: &["dlp edm-datasets"],
    },
    Moved {
        old: DLP_POLICIES,
        new: &["dlp endpoint-policies"],
    },
    Moved {
        old: &["runtime", "dlp", "endpoint-policies", "patch"],
        new: &["dlp endpoint-policies update"],
    },
    Moved {
        old: DLP_OCR,
        new: &["dlp ocr"],
    },
    Moved {
        old: &["runtime", "dlp", "ocr", "get"],
        new: &["dlp ocr get", "dlp ocr list"],
    },
    Moved {
        old: DLP_PERIPHERALS,
        new: &["dlp peripherals"],
    },
    Moved {
        old: DLP_PERIPHERALS_REPLACE,
        new: &["dlp peripherals replace"],
    },
    Moved {
        old: &["runtime", "dlp", "reports"],
        new: &["dlp reports"],
    },
    Moved {
        old: &["runtime", "dlp", "incidents"],
        new: &["dlp incidents"],
    },
    Moved {
        old: &["runtime", "dlp", "legacy-incidents"],
        new: &["dlp incidents"],
    },
    Moved {
        old: INCIDENTS_QUERY,
        new: &["dlp incidents list"],
    },
    Moved {
        old: INCIDENTS_RESULTS,
        new: &["dlp incidents list"],
    },
    Moved {
        old: INCIDENTS_EXPORT,
        new: &["dlp incidents list"],
    },
    Moved {
        old: INCIDENTS_GET,
        new: &["dlp incidents get"],
    },
    Moved {
        old: INCIDENTS_UPDATE,
        new: &["dlp incidents update"],
    },
    Moved {
        old: LEGACY_LIST,
        new: &["dlp incidents list"],
    },
    Moved {
        old: LEGACY_LS,
        new: &["dlp incidents list"],
    },
    Moved {
        old: LEGACY_GET,
        new: &["dlp incidents get"],
    },
    Moved {
        old: LEGACY_ASSIGNEE,
        new: &["dlp incidents update"],
    },
    Moved {
        old: LEGACY_NOTES,
        new: &["dlp incidents update"],
    },
    Moved {
        old: LEGACY_STATUS,
        new: &["dlp incidents update"],
    },
    Moved {
        old: REPORTS_GET,
        new: &["dlp reports get"],
    },
    Moved {
        old: PROFILES_BACKUP,
        new: &["airs runtime profiles export"],
    },
    Moved {
        old: PROFILES_RESTORE,
        new: &["airs runtime profiles import --file"],
    },
    Moved {
        old: &["runtime", "dashboard"],
        new: &["airs runtime applications"],
    },
    Moved {
        old: &["runtime", "dashboard", "applications"],
        new: &["airs runtime applications list"],
    },
    Moved {
        old: DASHBOARD_APP,
        new: &["airs runtime applications get"],
    },
    Moved {
        old: DASHBOARD_VIOLATIONS,
        new: &["airs runtime applications violations"],
    },
    Moved {
        old: &["runtime", "dashboard", "top-applications"],
        new: &["airs runtime applications ranking"],
    },
    Moved {
        old: &["runtime", "dashboard", "violations-trend"],
        new: &["airs runtime applications trend"],
    },
    Moved {
        old: &["runtime", "dashboard", "apps-list"],
        new: &["airs runtime applications list"],
    },
    Moved {
        old: CLEANUP,
        new: &["airs runtime profiles prune"],
    },
    Moved {
        old: CONTENT,
        new: &["airs runtime sessions content"],
    },
    Moved {
        old: QUERY,
        new: &["airs runtime scan-results search"],
    },
    Moved {
        old: BULK_SCAN,
        new: &["airs runtime scan-batches start"],
    },
    Moved {
        old: RESUME,
        new: &["airs runtime scan-batches resume"],
    },
    Moved {
        old: &["runtime", "scan-logs", "results"],
        new: &["airs runtime scan-results lookup"],
    },
    Moved {
        old: &["runtime", "scan-logs", "reports"],
        new: &["airs runtime scan-reports lookup"],
    },
    Moved {
        old: CHANNELS,
        new: &["airs redteam channels"],
    },
    Moved {
        old: &["redteam", "network-broker", "stats"],
        new: &["airs redteam channels show-stats"],
    },
    Moved {
        old: DOWNLOAD,
        new: &["airs redteam prompt-sets template"],
    },
    Moved {
        old: &["redteam", "prompts", "add"],
        new: &["airs redteam prompts create --prompt-set"],
    },
    Moved {
        old: ADD_VALUE,
        new: &["airs redteam properties create-value"],
    },
    Moved {
        old: RED_TEAM_SCANS,
        new: &["airs redteam scans list"],
    },
    Moved {
        old: RED_TEAM_SCANS_SHORT,
        new: &["airs redteam scans list"],
    },
    Moved {
        old: &["redteam", "status"],
        new: &["airs redteam scans get"],
    },
    Moved {
        old: &["redteam", "abort"],
        new: &["airs redteam scans abort"],
    },
    // With `--attacks` it was the second one.
    Moved {
        old: &["redteam", "report"],
        new: &["airs redteam scans report", "airs redteam scans attacks"],
    },
    Moved {
        old: &["redteam", "targets", "templates"],
        new: &["airs redteam targets starter-file --provider"],
    },
    Moved {
        old: STARTER_FILE,
        new: &["airs redteam targets starter-file --provider"],
    },
    Moved {
        old: BACKUP,
        new: &["airs redteam targets export"],
    },
    Moved {
        old: RESTORE,
        new: &["airs redteam targets import"],
    },
    Moved {
        old: ADAPTER,
        new: &["airs redteam adapters"],
    },
    Moved {
        old: &["redteam", "eula", "status"],
        new: &["airs redteam eula get"],
    },
    // The area is a part of `supplychain` now.
    Moved {
        old: &["model-security"],
        new: &["airs supplychain"],
    },
    Moved {
        old: &["model-security", "groups"],
        new: &["airs supplychain model-groups"],
    },
    Moved {
        old: OLD_GROUPS_LIST,
        new: &["airs supplychain model-groups list"],
    },
    Moved {
        old: &["model-security", "groups", "get"],
        new: &["airs supplychain model-groups get"],
    },
    Moved {
        old: OLD_GROUPS_CREATE,
        new: &["airs supplychain model-groups create"],
    },
    Moved {
        old: &["model-security", "groups", "update"],
        new: &["airs supplychain model-groups update"],
    },
    Moved {
        old: &["model-security", "groups", "delete"],
        new: &["airs supplychain model-groups delete"],
    },
    Moved {
        old: OLD_INSTANCES,
        new: &["airs supplychain model-rule-instances"],
    },
    Moved {
        old: OLD_INSTANCES_LIST,
        new: &["airs supplychain model-rule-instances list --model-group"],
    },
    Moved {
        old: &["model-security", "rule-instances", "get"],
        new: &["airs supplychain model-rule-instances get --model-group"],
    },
    Moved {
        old: OLD_INSTANCES_UPDATE,
        new: &["airs supplychain model-rule-instances update --model-group"],
    },
    Moved {
        old: &["model-security", "rules"],
        new: &["airs supplychain rules"],
    },
    Moved {
        old: OLD_RULES_LIST,
        new: &["airs supplychain rules list"],
    },
    Moved {
        old: &["model-security", "rules", "get"],
        new: &["airs supplychain rules get"],
    },
    Moved {
        old: OLD_SCANS,
        new: &["airs supplychain model-scans"],
    },
    Moved {
        old: OLD_SCANS_LIST,
        new: &["airs supplychain model-scans list"],
    },
    Moved {
        old: &["model-security", "scans", "get"],
        new: &["airs supplychain model-scans get"],
    },
    Moved {
        old: OLD_SCANS_CREATE,
        new: &["airs supplychain model-scans create"],
    },
    Moved {
        old: &["model-security", "scans", "label"],
        new: &["airs supplychain model-scans label"],
    },
    Moved {
        old: &["model-security", "scans", "unlabel"],
        new: &["airs supplychain model-scans unlabel"],
    },
    Moved {
        old: &["model-security", "scans", "replace-labels"],
        new: &["airs supplychain model-scans replace-labels"],
    },
    Moved {
        old: EARLIER_EVALUATIONS,
        new: &["airs supplychain model-scan-evaluations"],
    },
    Moved {
        old: &["model-security", "scan-evaluations", "list"],
        new: &["airs supplychain model-scan-evaluations list --model-scan-id"],
    },
    Moved {
        old: &["model-security", "scan-evaluations", "get"],
        new: &["airs supplychain model-scan-evaluations get"],
    },
    Moved {
        old: EARLIER_VIOLATIONS,
        new: &["airs supplychain model-scan-violations"],
    },
    Moved {
        old: &["model-security", "scan-violations", "list"],
        new: &["airs supplychain model-scan-violations list --model-scan-id"],
    },
    Moved {
        old: &["model-security", "scan-violations", "get"],
        new: &["airs supplychain model-scan-violations get"],
    },
    Moved {
        old: EARLIER_FILES,
        new: &["airs supplychain model-scan-files"],
    },
    Moved {
        old: &["model-security", "scan-files", "list"],
        new: &["airs supplychain model-scan-files list --model-scan-id"],
    },
    Moved {
        old: &["model-security", "scan-label-keys"],
        new: &["airs supplychain model-scan-label-keys"],
    },
    Moved {
        old: &["model-security", "scan-label-keys", "list"],
        new: &["airs supplychain model-scan-label-keys list"],
    },
    Moved {
        old: &["model-security", "scan-label-values"],
        new: &["airs supplychain model-scan-label-values"],
    },
    Moved {
        old: &["model-security", "scan-label-values", "list"],
        new: &["airs supplychain model-scan-label-values list --label-key"],
    },
    Moved {
        old: &["model-security", "models"],
        new: &["airs supplychain models"],
    },
    Moved {
        old: OLD_MODELS_LIST,
        new: &["airs supplychain models list"],
    },
    Moved {
        old: &["model-security", "models", "get"],
        new: &["airs supplychain models get"],
    },
    Moved {
        old: &["model-security", "model-versions"],
        new: &["airs supplychain model-versions"],
    },
    Moved {
        old: &["model-security", "model-versions", "list"],
        new: &["airs supplychain model-versions list --model"],
    },
    Moved {
        old: &["model-security", "model-versions", "get"],
        new: &["airs supplychain model-versions get"],
    },
    Moved {
        old: &["model-security", "model-version-files"],
        new: &["airs supplychain model-version-files"],
    },
    Moved {
        old: &["model-security", "model-version-files", "list"],
        new: &["airs supplychain model-version-files list --model-version-id"],
    },
    Moved {
        old: OLD_PYPI_AUTH,
        new: &["airs supplychain pypi-auth --secret-output"],
    },
    Moved {
        old: OLD_INSTALL,
        new: &["airs supplychain install"],
    },
    Moved {
        old: EVALUATIONS,
        new: &["airs supplychain model-scan-evaluations list --model-scan-id"],
    },
    Moved {
        old: &["model-security", "scans", "evaluation"],
        new: &["airs supplychain model-scan-evaluations get"],
    },
    Moved {
        old: VIOLATIONS,
        new: &["airs supplychain model-scan-violations list --model-scan-id"],
    },
    Moved {
        old: &["model-security", "scans", "violation"],
        new: &["airs supplychain model-scan-violations get"],
    },
    Moved {
        old: FILES,
        new: &["airs supplychain model-scan-files list --model-scan-id"],
    },
    Moved {
        old: SUPPLY_CHAIN_GROUPS,
        new: &["airs supplychain groups"],
    },
    Moved {
        old: NEW_OLD_GROUP,
        new: &["airs supplychain groups create"],
    },
    Moved {
        old: OLD_GROUP,
        new: &["airs supplychain groups update"],
    },
    Moved {
        old: &["model-security", "supply-chain-groups", "rule-instances"],
        new: &["airs supplychain rule-instances"],
    },
    Moved {
        old: OLD_GROUP_RULES_LIST,
        new: &["airs supplychain rule-instances list --group"],
    },
    Moved {
        old: &[
            "model-security",
            "supply-chain-groups",
            "rule-instances",
            "get",
        ],
        new: &["airs supplychain rule-instances get --group"],
    },
    Moved {
        old: OLD_GROUP_RULES_UPDATE,
        new: &["airs supplychain rule-instances update --group"],
    },
    Moved {
        old: &["supplychain", "groups", "rule-instances"],
        new: &["airs supplychain rule-instances"],
    },
    Moved {
        old: GROUP_RULES_LIST,
        new: &["airs supplychain rule-instances list --group"],
    },
    Moved {
        old: &["supplychain", "groups", "rule-instances", "get"],
        new: &["airs supplychain rule-instances get --group"],
    },
    Moved {
        old: GROUP_RULES_UPDATE,
        new: &["airs supplychain rule-instances update --group"],
    },
    Moved {
        old: ARTIFACT_OVERRIDES,
        new: &["airs supplychain overrides"],
    },
    Moved {
        old: ARTIFACTS,
        new: &["airs supplychain skills"],
    },
    Moved {
        old: &["supplychain", "skills", "inventory"],
        new: &["airs supplychain skills"],
    },
    Moved {
        old: ARTIFACT_SCANS,
        new: &["airs supplychain skill-scans"],
    },
    Moved {
        old: SKILL_SCAN,
        new: &["airs supplychain scan"],
    },
    Moved {
        old: &["model-security", "artifact-scans", "evaluations"],
        new: &["airs supplychain skill-scan-evaluations list --skill-scan-id"],
    },
    Moved {
        old: &["model-security", "artifact-scans", "violations"],
        new: &["airs supplychain skill-scan-violations list --skill-scan-id"],
    },
    Moved {
        old: &["supplychain", "skills", "evaluations"],
        new: &["airs supplychain skill-scan-evaluations list --skill-scan-id"],
    },
    Moved {
        old: &["supplychain", "skills", "violations"],
        new: &["airs supplychain skill-scan-violations list --skill-scan-id"],
    },
    Moved {
        old: ARTIFACT_LOOKUP,
        new: &["airs supplychain skill-scans lookup --fingerprint"],
    },
    Moved {
        old: SKILL_LOOKUP,
        new: &["airs supplychain skill-scans lookup --fingerprint"],
    },
    Moved {
        old: LABELS_ADD,
        new: &["airs supplychain model-scans label"],
    },
    Moved {
        old: LABELS_SET,
        new: &["airs supplychain model-scans replace-labels"],
    },
    Moved {
        old: LABELS_DELETE,
        new: &["airs supplychain model-scans unlabel"],
    },
    Moved {
        old: LABELS_RM,
        new: &["airs supplychain model-scans unlabel"],
    },
    Moved {
        old: LABELS_KEYS,
        new: &["airs supplychain model-scan-label-keys list"],
    },
    Moved {
        old: LABELS_VALUES,
        new: &["airs supplychain model-scan-label-values list --label-key"],
    },
    Moved {
        old: VERSIONS,
        new: &["airs supplychain model-versions list --model"],
    },
    Moved {
        old: &["model-security", "models", "version"],
        new: &["airs supplychain model-versions get"],
    },
    Moved {
        old: VERSION_FILES,
        new: &["airs supplychain model-version-files list --model-version-id"],
    },
    Moved {
        old: SCOPES,
        new: &["iam scopes"],
    },
    Moved {
        old: POLICIES,
        new: &["iam access-policies"],
    },
    Moved {
        old: POLICIES_LIST,
        new: &["iam access-policies list"],
    },
    Moved {
        old: POLICIES_CREATE,
        new: &["iam access-policies create"],
    },
    // Short names of groups, for a command that is otherwise right.
    Moved {
        old: &["workspace"],
        new: &["airs workspaces"],
    },
    Moved {
        old: &["workflow"],
        new: &["workflows"],
    },
    Moved {
        old: &["gateway", "workspace"],
        new: &["airs gateway workspaces"],
    },
    Moved {
        old: &["gateway", "integrations", "providers"],
        new: &["airs gateway ai-providers list"],
    },
    Moved {
        old: &["gateway", "integrations", "models"],
        new: &[
            "airs gateway integrations list-models",
            "airs gateway integrations set-models",
        ],
    },
    Moved {
        old: SET_MODELS,
        new: &["airs gateway integrations set-models"],
    },
    Moved {
        old: &["gateway", "integrations", "workspaces"],
        new: &[
            "airs gateway integrations list-workspaces",
            "airs gateway integrations set-workspaces",
        ],
    },
    Moved {
        old: SET_WORKSPACES,
        new: &["airs gateway integrations set-workspaces"],
    },
    Moved {
        old: &["gateway", "integrations", "models", "list"],
        new: &["airs gateway integrations list-models"],
    },
    Moved {
        old: &["gateway", "integrations", "workspaces", "list"],
        new: &["airs gateway integrations list-workspaces"],
    },
    Moved {
        old: &["gateway", "mcp"],
        new: &["airs gateway mcp-integrations", "airs gateway mcp-servers"],
    },
    Moved {
        old: &["gateway", "mcp", "integrations"],
        new: &["airs gateway mcp-integrations"],
    },
    Moved {
        old: MCP_LIST,
        new: &["airs gateway mcp-integrations list"],
    },
    Moved {
        old: &["gateway", "mcp", "integrations", "get"],
        new: &["airs gateway mcp-integrations get"],
    },
    Moved {
        old: MCP_CREATE,
        new: &["airs gateway mcp-integrations create"],
    },
    Moved {
        old: MCP_UPDATE,
        new: &["airs gateway mcp-integrations update"],
    },
    Moved {
        old: &["gateway", "mcp", "integrations", "delete"],
        new: &["airs gateway mcp-integrations delete"],
    },
    Moved {
        old: &["gateway", "mcp", "integrations", "capabilities"],
        new: &[
            "airs gateway mcp-integrations list-capabilities",
            "airs gateway mcp-integrations set-capabilities",
        ],
    },
    Moved {
        old: &["gateway", "mcp", "integrations", "capabilities", "list"],
        new: &["airs gateway mcp-integrations list-capabilities"],
    },
    Moved {
        old: MCP_SET_CAPABILITIES,
        new: &["airs gateway mcp-integrations set-capabilities"],
    },
    Moved {
        old: &["gateway", "mcp", "integrations", "metadata"],
        new: &["airs gateway mcp-integrations show-metadata"],
    },
    Moved {
        old: &["gateway", "mcp", "integrations", "workspaces"],
        new: &[
            "airs gateway mcp-integrations list-workspaces",
            "airs gateway mcp-integrations set-workspaces",
        ],
    },
    Moved {
        old: &["gateway", "mcp", "integrations", "workspaces", "list"],
        new: &["airs gateway mcp-integrations list-workspaces"],
    },
    Moved {
        old: MCP_SET_WORKSPACES,
        new: &["airs gateway mcp-integrations set-workspaces"],
    },
    Moved {
        old: DEPLOYMENT_ARCHIVE,
        new: &["airs gateway deployments delete"],
    },
    Moved {
        old: &["gateway", "organisations"],
        new: &["airs gateway organisation", "airs gateway auth-settings"],
    },
    Moved {
        old: &["gateway", "organisations", "self"],
        new: &["airs gateway organisation"],
    },
    Moved {
        old: &["gateway", "organisations", "self", "get"],
        new: &["airs gateway organisation get"],
    },
    Moved {
        old: ORGANISATION_UPDATE,
        new: &["airs gateway organisation update"],
    },
    Moved {
        old: &["gateway", "organisations", "auth-settings"],
        new: &["airs gateway auth-settings"],
    },
    Moved {
        old: AUTH_SETTINGS_GET,
        new: &["airs gateway auth-settings get"],
    },
    Moved {
        old: AUTH_SETTINGS_UPDATE,
        new: &["airs gateway auth-settings update"],
    },
    Moved {
        old: &["gateway", "configs", "versions"],
        new: &["airs gateway configs list-versions"],
    },
    Moved {
        old: &["gateway", "guardrails", "catalog"],
        new: &["airs gateway guardrail-checks list"],
    },
    Moved {
        old: &["gateway", "api-keys"],
        new: &[
            "airs gateway service-api-keys",
            "airs gateway user-api-keys",
        ],
    },
    Moved {
        old: SERVICE_KEYS,
        new: &["airs gateway service-api-keys"],
    },
    Moved {
        old: SERVICE_KEY,
        new: &["airs gateway service-api-keys update"],
    },
    Moved {
        old: USER_KEYS,
        new: &["airs gateway user-api-keys"],
    },
    Moved {
        old: USER_KEY,
        new: &["airs gateway user-api-keys update"],
    },
    Moved {
        old: &["gateway", "admin-guardrails", "mcp-servers"],
        new: &[
            "airs gateway admin-guardrails list-mcp-servers",
            "airs gateway admin-guardrails sync-mcp-servers",
            "airs gateway admin-guardrails set-mcp-server",
        ],
    },
    Moved {
        old: &["gateway", "admin-guardrails", "mcp-servers", "list"],
        new: &["airs gateway admin-guardrails list-mcp-servers"],
    },
    Moved {
        old: SYNC_SERVERS,
        new: &["airs gateway admin-guardrails sync-mcp-servers"],
    },
    Moved {
        old: SET_SERVER,
        new: &["airs gateway admin-guardrails set-mcp-server"],
    },
    Moved {
        old: &["gateway", "telemetry", "cache"],
        new: &[
            "airs gateway telemetry cache-summary get",
            "airs gateway telemetry cache-hit-trend get",
        ],
    },
    Moved {
        old: &["gateway", "telemetry", "cache", "summary"],
        new: &["airs gateway telemetry cache-summary get"],
    },
    Moved {
        old: &["gateway", "telemetry", "cache", "trend"],
        new: &["airs gateway telemetry cache-hit-trend get"],
    },
    Moved {
        old: &["gateway", "telemetry", "feedback"],
        new: &[
            "airs gateway telemetry feedback-trend get",
            "airs gateway telemetry feedback-weighted get",
            "airs gateway telemetry feedback-score-distribution get",
            "airs gateway telemetry feedback-models get",
        ],
    },
    Moved {
        old: &["gateway", "telemetry", "feedback", "distribution"],
        new: &["airs gateway telemetry feedback-score-distribution get"],
    },
    Moved {
        old: &["gateway", "telemetry", "feedback", "models"],
        new: &["airs gateway telemetry feedback-models get"],
    },
    Moved {
        old: &["gateway", "telemetry", "feedback", "trend"],
        new: &["airs gateway telemetry feedback-trend get"],
    },
    Moved {
        old: &["gateway", "telemetry", "feedback", "weighted"],
        new: &["airs gateway telemetry feedback-weighted get"],
    },
    Moved {
        old: &["gateway", "telemetry", "group-by"],
        new: &["airs gateway telemetry groups list --by"],
    },
    // The dimensions with another name. The others are the same.
    Moved {
        old: &["gateway", "telemetry", "group-by", "ai_service"],
        new: &["airs gateway telemetry groups list --by ai-service"],
    },
    Moved {
        old: &["gateway", "telemetry", "group-by", "api_key"],
        new: &["airs gateway telemetry groups list --by api-key"],
    },
    Moved {
        old: &["gateway", "telemetry", "group-by", "status_code"],
        new: &["airs gateway telemetry groups list --by status-code"],
    },
    Moved {
        old: &["gateway", "telemetry", "group-by", "users"],
        new: &["airs gateway telemetry groups list --by user"],
    },
    Moved {
        old: GATEWAY_SCOPES,
        new: &["iam scopes"],
    },
    // These are still right without `airs`, but for `prisma-browser`.
    Moved {
        old: &["airs", "browser"],
        new: &["browser"],
    },
    Moved {
        old: &["airs", "seb"],
        new: &["browser"],
    },
    Moved {
        old: &["prisma-browser"],
        new: &["browser"],
    },
    Moved {
        old: &["airs", "subscription"],
        new: &["subscription"],
    },
    Moved {
        old: &["airs", "subscription", "instances", "list"],
        new: &["subscription instances list"],
    },
    Moved {
        old: &["airs", "subscription", "licenses", "list"],
        new: &["subscription licenses list"],
    },
    Moved {
        old: &["airs", "iam"],
        new: &["iam"],
    },
    Moved {
        old: &["tenant", "create"],
        new: &["tenant add"],
    },
    Moved {
        old: &["tenant", "delete"],
        new: &["tenant remove"],
    },
    Moved {
        old: &["tenant", "read"],
        new: &["tenant get"],
    },
    Moved {
        old: &["tenant", "set"],
        new: &["tenant update"],
    },
    Moved {
        old: &["tenant", "unset"],
        new: &["tenant update"],
    },
    Moved {
        old: &["tenant", "switch"],
        new: &["tenant use"],
    },
    Moved {
        old: &["agentguard"],
        new: &["airs supplychain"],
    },
    Moved {
        old: &["supplychain", "scans"],
        new: &["airs supplychain agentguard-scans"],
    },
    Moved {
        old: AGENTGUARD_SCANS_LIST,
        new: &["airs supplychain agentguard-scans list"],
    },
    Moved {
        old: &["supplychain", "scans", "vulnerabilities"],
        new: &["airs supplychain agentguard-vulnerabilities list --scan-id"],
    },
    Moved {
        old: &["agentguard", "rules"],
        new: &["airs supplychain agentguard-rules"],
    },
    Moved {
        old: AGENTGUARD_RULES_LIST,
        new: &["airs supplychain agentguard-rules list"],
    },
    Moved {
        old: STATS,
        new: &["airs supplychain agentguard-stats get"],
    },
    Moved {
        old: STRATA_DEPLOY,
        new: &["workflows deploy"],
    },
    Moved {
        old: ONBOARD_MODEL,
        new: &["workflows gateway-provider-onboard"],
    },
];

/// The short names and earlier names of groups, and their whole ones, by which the other tables have them. The first
/// match wins.
const SHORT_GROUPS: &[(&[&str], &[&str])] = &[
    (&["scope", "policies"], POLICIES),
    (&["scope"], SCOPES),
    (&["scopes", "policies"], POLICIES),
    (&["workspace"], &["workspaces"]),
    (&["workflow"], &["workflows"]),
    (
        &["model-security", "scsg"],
        &["model-security", "supply-chain-groups"],
    ),
    (&["gateway", "workspace"], &["gateway", "workspaces"]),
    // `supplychain rules` has those of AI model security.
    (&["agentguard", "rules"], &["agentguard", "rules"]),
    (&["agentguard"], &["supplychain"]),
    (&["subscription", "instance"], INSTANCES),
    (&["subscriptions", "instance"], INSTANCES),
    (&["subscription", "license"], LICENSES),
    (&["subscriptions", "license"], LICENSES),
    (&["subscriptions"], &["subscription"]),
];

/// Old commands whose words are now the name of a resource, so they are old only without a verb.
const MOVED_WITHOUT_VERB: &[Moved] = &[
    Moved {
        old: &["redteam", "categories"],
        new: &["airs redteam categories list"],
    },
    Moved {
        old: &["redteam", "languages"],
        new: &["airs redteam languages list"],
    },
    Moved {
        old: &["redteam", "registry-credentials"],
        new: &["airs redteam registry-credentials create --secret-output"],
    },
    Moved {
        old: &["gateway", "telemetry", "cost"],
        new: &["airs gateway telemetry cost get"],
    },
    Moved {
        old: &["gateway", "telemetry", "requests"],
        new: &["airs gateway telemetry requests get"],
    },
    Moved {
        old: &["gateway", "telemetry", "latency"],
        new: &["airs gateway telemetry latency get"],
    },
    Moved {
        old: &["gateway", "telemetry", "tokens"],
        new: &["airs gateway telemetry tokens get"],
    },
    Moved {
        old: &["gateway", "telemetry", "errors"],
        new: &["airs gateway telemetry errors get"],
    },
    Moved {
        old: &["gateway", "telemetry", "users"],
        new: &["airs gateway telemetry users get"],
    },
    Moved {
        old: &["gateway", "telemetry", "user-trends"],
        new: &["airs gateway telemetry user-trends get"],
    },
    Moved {
        old: &["gateway", "telemetry", "error-trends"],
        new: &["airs gateway telemetry error-trends get"],
    },
    Moved {
        old: &["gateway", "telemetry", "error-category-trends"],
        new: &["airs gateway telemetry error-category-trends get"],
    },
    Moved {
        old: &["gateway", "telemetry", "grouped-errors"],
        new: &["airs gateway telemetry grouped-errors get"],
    },
    Moved {
        old: &["gateway", "telemetry", "rescued-retries"],
        new: &["airs gateway telemetry rescued-retries get"],
    },
    Moved {
        old: &["gateway", "telemetry", "filter-boundaries"],
        new: &["airs gateway telemetry filter-boundaries get"],
    },
];

/// A flag that made another command of an old one. The command without it is still right.
struct MovedFlag {
    /// As in [`Moved`].
    old: &'static [&'static str],
    flag: &'static str,
    new: &'static str,
}

const REVISIONS: &str = "airs runtime profiles revisions";

const BOOTSTRAP: &[&str] = &["workflows", "workspace-bootstrap"];
const ONBOARD: &[&str] = &["workflows", "gateway-provider-onboard"];
const ONBOARD_MODEL: &[&str] = &["workflows", "gateway-model-onboard"];

const MOVED_FLAGS: &[MovedFlag] = &[
    MovedFlag {
        old: &["workspaces", "list"],
        flag: "--exact-name",
        new: "airs workspaces list --name",
    },
    MovedFlag {
        old: &["workspaces", "list"],
        flag: "--status",
        new: "airs gateway workspaces list --status",
    },
    MovedFlag {
        old: &["workspaces", "update"],
        flag: "--clear-description",
        new: "airs workspaces replace --file",
    },
    MovedFlag {
        old: ONBOARD,
        flag: "--name",
        new: "workflows gateway-provider-onboard --integration-name",
    },
    MovedFlag {
        old: ONBOARD,
        flag: "--workspace",
        new: "workflows gateway-provider-onboard --bind-workspace",
    },
    MovedFlag {
        old: ONBOARD,
        flag: "--ai-provider-id",
        new: "workflows gateway-provider-onboard --ai-provider",
    },
    MovedFlag {
        old: BOOTSTRAP,
        flag: "--name",
        new: "workflows workspace-bootstrap --workspace-name",
    },
    MovedFlag {
        old: BOOTSTRAP,
        flag: "--self-role",
        new: "workflows workspace-bootstrap --assign-self",
    },
    MovedFlag {
        old: &["gateway", "egress-allowlist", "create"],
        flag: "--domain",
        new: "airs gateway egress-allowlist create --name",
    },
    MovedFlag {
        old: &["gateway", "egress-allowlist", "update"],
        flag: "--domain",
        new: "airs gateway egress-allowlist update --name",
    },
    MovedFlag {
        old: &["gateway", "egress-allowlist", "update"],
        flag: "--clear-description",
        new: "airs gateway egress-allowlist update --description \"\"",
    },
    MovedFlag {
        old: &["gateway", "egress-allowlist", "create"],
        flag: "--set",
        new: "airs gateway egress-allowlist create --file",
    },
    MovedFlag {
        old: &["gateway", "egress-allowlist", "create"],
        flag: "--set-string",
        new: "airs gateway egress-allowlist create --file",
    },
    MovedFlag {
        old: &["gateway", "egress-allowlist", "update"],
        flag: "--file",
        new: "airs gateway egress-allowlist import --file",
    },
    MovedFlag {
        old: &["gateway", "egress-allowlist", "update"],
        flag: "--set",
        new: "airs gateway egress-allowlist import --file",
    },
    MovedFlag {
        old: &["gateway", "egress-allowlist", "update"],
        flag: "--set-string",
        new: "airs gateway egress-allowlist import --file",
    },
    MovedFlag {
        old: &["gateway", "egress-allowlist", "list"],
        flag: "--page-size",
        new: "airs gateway egress-allowlist list --limit",
    },
    MovedFlag {
        old: &["gateway", "egress-allowlist", "list"],
        flag: "--current-page",
        new: "airs gateway egress-allowlist list --all",
    },
    MovedFlag {
        old: NEW_PROVIDER,
        flag: "--integration-id",
        new: "airs gateway providers create --integration",
    },
    MovedFlag {
        old: NEW_PROVIDER,
        flag: "--rate-limit",
        new: "airs gateway providers create --file",
    },
    MovedFlag {
        old: NEW_PROVIDER,
        flag: "--usage-limit",
        new: "airs gateway providers create --file",
    },
    MovedFlag {
        old: NEW_PROVIDER,
        flag: "--set",
        new: "airs gateway providers create --file",
    },
    MovedFlag {
        old: NEW_PROVIDER,
        flag: "--set-string",
        new: "airs gateway providers create --file",
    },
    MovedFlag {
        old: PROVIDER,
        flag: "--rate-limit",
        new: "airs gateway providers update --file",
    },
    MovedFlag {
        old: PROVIDER,
        flag: "--usage-limit",
        new: "airs gateway providers update --file",
    },
    MovedFlag {
        old: PROVIDER,
        flag: "--set",
        new: "airs gateway providers update --file",
    },
    MovedFlag {
        old: PROVIDER,
        flag: "--set-string",
        new: "airs gateway providers update --file",
    },
    MovedFlag {
        old: INTEGRATIONS_LIST,
        flag: "--workspace",
        new: "airs gateway integrations list --in-workspace",
    },
    MovedFlag {
        old: INTEGRATIONS_LIST,
        flag: "--page-size",
        new: "airs gateway integrations list --limit",
    },
    MovedFlag {
        old: INTEGRATIONS_LIST,
        flag: "--current-page",
        new: "airs gateway integrations list --all",
    },
    MovedFlag {
        old: NEW_INTEGRATION,
        flag: "--ai-provider-id",
        new: "airs gateway integrations create --ai-provider",
    },
    MovedFlag {
        old: NEW_INTEGRATION,
        flag: "--key",
        new: "airs gateway integrations create --key-file",
    },
    MovedFlag {
        old: NEW_INTEGRATION,
        flag: "--base-url",
        new: "airs gateway integrations create --file",
    },
    MovedFlag {
        old: NEW_INTEGRATION,
        flag: "--configurations",
        new: "airs gateway integrations create --file",
    },
    MovedFlag {
        old: NEW_INTEGRATION,
        flag: "--header",
        new: "airs gateway integrations create --file",
    },
    MovedFlag {
        old: NEW_INTEGRATION,
        flag: "--secret-mappings",
        new: "airs gateway integrations create --file",
    },
    MovedFlag {
        old: NEW_INTEGRATION,
        flag: "--tag",
        new: "airs gateway integrations create --file",
    },
    MovedFlag {
        old: INTEGRATION,
        flag: "--key",
        new: "airs gateway integrations update --key-file",
    },
    MovedFlag {
        old: INTEGRATION,
        flag: "--base-url",
        new: "airs gateway integrations update --file",
    },
    MovedFlag {
        old: INTEGRATION,
        flag: "--configurations",
        new: "airs gateway integrations update --file",
    },
    MovedFlag {
        old: INTEGRATION,
        flag: "--header",
        new: "airs gateway integrations update --file",
    },
    MovedFlag {
        old: INTEGRATION,
        flag: "--secret-mappings",
        new: "airs gateway integrations update --file",
    },
    MovedFlag {
        old: INTEGRATION,
        flag: "--tag",
        new: "airs gateway integrations update --file",
    },
    MovedFlag {
        old: INTEGRATION,
        flag: "--clear-tags",
        new: "airs gateway integrations update --file",
    },
    MovedFlag {
        old: NEW_INTEGRATION,
        flag: "--set",
        new: "airs gateway integrations create --file",
    },
    MovedFlag {
        old: NEW_INTEGRATION,
        flag: "--set-string",
        new: "airs gateway integrations create --file",
    },
    MovedFlag {
        old: INTEGRATION,
        flag: "--set",
        new: "airs gateway integrations update --file",
    },
    MovedFlag {
        old: INTEGRATION,
        flag: "--set-string",
        new: "airs gateway integrations update --file",
    },
    MovedFlag {
        old: NEW_CONFIG,
        flag: "--name",
        new: "airs gateway configs create --file",
    },
    MovedFlag {
        old: NEW_CONFIG,
        flag: "--set",
        new: "airs gateway configs create --file",
    },
    MovedFlag {
        old: NEW_CONFIG,
        flag: "--set-string",
        new: "airs gateway configs create --file",
    },
    MovedFlag {
        old: CONFIG,
        flag: "--file",
        new: "airs gateway configs import --file",
    },
    MovedFlag {
        old: CONFIG,
        flag: "--set",
        new: "airs gateway configs import --file",
    },
    MovedFlag {
        old: CONFIG,
        flag: "--set-string",
        new: "airs gateway configs import --file",
    },
    MovedFlag {
        old: CONFIG,
        flag: "--status",
        new: "airs gateway configs import --file",
    },
    MovedFlag {
        old: NEW_GUARDRAIL,
        flag: "--checks",
        new: "airs gateway guardrails create --file",
    },
    MovedFlag {
        old: NEW_GUARDRAIL,
        flag: "--actions",
        new: "airs gateway guardrails create --file",
    },
    MovedFlag {
        old: NEW_GUARDRAIL,
        flag: "--set",
        new: "airs gateway guardrails create --file",
    },
    MovedFlag {
        old: NEW_GUARDRAIL,
        flag: "--set-string",
        new: "airs gateway guardrails create --file",
    },
    MovedFlag {
        old: GUARDRAIL,
        flag: "--file",
        new: "airs gateway guardrails import --file",
    },
    MovedFlag {
        old: GUARDRAIL,
        flag: "--checks",
        new: "airs gateway guardrails import --file",
    },
    MovedFlag {
        old: GUARDRAIL,
        flag: "--actions",
        new: "airs gateway guardrails import --file",
    },
    MovedFlag {
        old: GUARDRAIL,
        flag: "--set",
        new: "airs gateway guardrails import --file",
    },
    MovedFlag {
        old: GUARDRAIL,
        flag: "--set-string",
        new: "airs gateway guardrails import --file",
    },
    MovedFlag {
        old: ADMIN_GUARDRAILS,
        flag: "--workspace",
        new: "airs gateway admin-guardrails list --in-workspace",
    },
    MovedFlag {
        old: ADMIN_GUARDRAILS,
        flag: "--page-size",
        new: "airs gateway admin-guardrails list --limit",
    },
    MovedFlag {
        old: ADMIN_GUARDRAILS,
        flag: "--current-page",
        new: "airs gateway admin-guardrails list --all",
    },
    MovedFlag {
        old: NEW_ADMIN_GUARDRAIL,
        flag: "--checks",
        new: "airs gateway admin-guardrails create --file",
    },
    MovedFlag {
        old: NEW_ADMIN_GUARDRAIL,
        flag: "--actions",
        new: "airs gateway admin-guardrails create --file",
    },
    MovedFlag {
        old: NEW_ADMIN_GUARDRAIL,
        flag: "--set",
        new: "airs gateway admin-guardrails create --file",
    },
    MovedFlag {
        old: NEW_ADMIN_GUARDRAIL,
        flag: "--set-string",
        new: "airs gateway admin-guardrails create --file",
    },
    MovedFlag {
        old: NEW_ADMIN_GUARDRAIL,
        flag: "--workspace",
        new: "airs gateway admin-guardrails create --file",
    },
    MovedFlag {
        old: ADMIN_GUARDRAIL,
        flag: "--file",
        new: "airs gateway admin-guardrails import --file",
    },
    MovedFlag {
        old: ADMIN_GUARDRAIL,
        flag: "--checks",
        new: "airs gateway admin-guardrails import --file",
    },
    MovedFlag {
        old: ADMIN_GUARDRAIL,
        flag: "--actions",
        new: "airs gateway admin-guardrails import --file",
    },
    MovedFlag {
        old: ADMIN_GUARDRAIL,
        flag: "--set",
        new: "airs gateway admin-guardrails import --file",
    },
    MovedFlag {
        old: ADMIN_GUARDRAIL,
        flag: "--set-string",
        new: "airs gateway admin-guardrails import --file",
    },
    MovedFlag {
        old: DEPLOYMENT_CREATE,
        flag: "--auth-settings",
        new: "airs gateway deployments create --file",
    },
    MovedFlag {
        old: DEPLOYMENT_CREATE,
        flag: "--deployment-config",
        new: "airs gateway deployments create --file",
    },
    MovedFlag {
        old: DEPLOYMENT_CREATE,
        flag: "--set",
        new: "airs gateway deployments create --file",
    },
    MovedFlag {
        old: DEPLOYMENT_CREATE,
        flag: "--set-string",
        new: "airs gateway deployments create --file",
    },
    MovedFlag {
        old: DEPLOYMENT_UPDATE,
        flag: "--rotate-auth",
        new: "airs gateway deployments rotate-credentials --secret-output",
    },
    MovedFlag {
        old: DEPLOYMENT_UPDATE,
        flag: "--secret-output",
        new: "airs gateway deployments rotate-credentials --secret-output",
    },
    MovedFlag {
        old: DEPLOYMENT_UPDATE,
        flag: "--auth-settings",
        new: "airs gateway deployments update --file",
    },
    MovedFlag {
        old: DEPLOYMENT_UPDATE,
        flag: "--deployment-config",
        new: "airs gateway deployments update --file",
    },
    MovedFlag {
        old: DEPLOYMENT_UPDATE,
        flag: "--set",
        new: "airs gateway deployments update --file",
    },
    MovedFlag {
        old: DEPLOYMENT_UPDATE,
        flag: "--set-string",
        new: "airs gateway deployments update --file",
    },
    MovedFlag {
        old: AUDIT_LOGS,
        flag: "--days",
        new: "airs gateway audit-logs list --start",
    },
    MovedFlag {
        old: PLUGIN_CREATE,
        flag: "--credential",
        new: "airs gateway plugins create --file",
    },
    MovedFlag {
        old: PLUGIN_CREATE,
        flag: "--integration-id",
        new: "airs gateway plugins create --file",
    },
    MovedFlag {
        old: PLUGIN_CREATE,
        flag: "--set",
        new: "airs gateway plugins create --file",
    },
    MovedFlag {
        old: PLUGIN_CREATE,
        flag: "--set-string",
        new: "airs gateway plugins create --file",
    },
    MovedFlag {
        old: TELEMETRY_LOGS,
        flag: "--page-size",
        new: "airs gateway telemetry logs list --limit",
    },
    MovedFlag {
        old: TELEMETRY_LOGS,
        flag: "--current-page",
        new: "airs gateway telemetry logs list --all",
    },
    MovedFlag {
        old: &["runtime", "profiles", "list"],
        flag: "--all-versions",
        new: REVISIONS,
    },
    MovedFlag {
        old: &["runtime", "profiles", "get"],
        flag: "--all-versions",
        new: REVISIONS,
    },
    MovedFlag {
        old: &["runtime", "profiles", "get"],
        flag: "--revision",
        new: REVISIONS,
    },
    MovedFlag {
        old: APPLY,
        flag: "--name",
        new: "airs runtime topics apply",
    },
    MovedFlag {
        old: REVERT,
        flag: "--name",
        new: "airs runtime topics revert",
    },
    MovedFlag {
        old: EVAL,
        flag: "--prompts",
        new: "airs runtime topics eval --file",
    },
    MovedFlag {
        old: EVAL,
        flag: "--topic",
        new: "airs runtime topics eval",
    },
    MovedFlag {
        old: SCAN,
        flag: "--response",
        new: "airs runtime scan --response-file",
    },
    MovedFlag {
        old: &["redteam", "scan"],
        flag: "--name",
        new: "airs redteam scan --scan-name",
    },
    MovedFlag {
        old: &["redteam", "scan"],
        flag: "--categories",
        new: "airs redteam scan --category",
    },
    MovedFlag {
        old: &["redteam", "scan"],
        flag: "--prompt-sets",
        new: "airs redteam scan --prompt-set",
    },
    MovedFlag {
        old: &["redteam", "scan"],
        flag: "--goals",
        new: "airs redteam scan --goal",
    },
    MovedFlag {
        old: &["redteam", "languages"],
        flag: "--management",
        new: "airs redteam languages list --plane management",
    },
    MovedFlag {
        old: &["redteam", "prompt-sets", "archive"],
        flag: "--unarchive",
        new: "airs redteam prompt-sets unarchive",
    },
    MovedFlag {
        old: NEW_INSTANCE,
        flag: "--tsg-id",
        new: "airs redteam instances create --file",
    },
    MovedFlag {
        old: NEW_INSTANCE,
        flag: "--tenant-id",
        new: "airs redteam instances create --file",
    },
    MovedFlag {
        old: NEW_INSTANCE,
        flag: "--app-id",
        new: "airs redteam instances create --file",
    },
    MovedFlag {
        old: NEW_INSTANCE,
        flag: "--region",
        new: "airs redteam instances create --file",
    },
    MovedFlag {
        old: INSTANCE,
        flag: "--tsg-id",
        new: "airs redteam instances update --file",
    },
    MovedFlag {
        old: INSTANCE,
        flag: "--app-id",
        new: "airs redteam instances update --file",
    },
    MovedFlag {
        old: INSTANCE,
        flag: "--region",
        new: "airs redteam instances update --file",
    },
    MovedFlag {
        old: &["redteam", "targets", "list"],
        flag: "--max",
        new: "airs redteam targets list --limit",
    },
    MovedFlag {
        old: SETS,
        flag: "--max",
        new: "airs redteam prompt-sets list --limit",
    },
    MovedFlag {
        old: &["redteam", "prompts", "list"],
        flag: "--max",
        new: "airs redteam prompts list --limit",
    },
    MovedFlag {
        old: PROPERTIES,
        flag: "--max",
        new: "airs redteam properties list --limit",
    },
    MovedFlag {
        old: &["redteam", "targets", "create"],
        flag: "--config",
        new: "airs redteam targets create --file",
    },
    // `update` takes only flags, and `import` finds the target by what is in the file.
    MovedFlag {
        old: &["redteam", "targets", "update"],
        flag: "--config",
        new: "airs redteam targets import --file",
    },
    MovedFlag {
        old: &["redteam", "targets", "update-profile"],
        flag: "--config",
        new: "airs redteam targets update-profile --file",
    },
    MovedFlag {
        old: &["redteam", "targets", "probe"],
        flag: "--config",
        new: "airs redteam targets probe --file",
    },
    // Its credentials were either those of the file or those of the target, by what the file had.
    MovedFlag {
        old: CHECK,
        flag: "--target-id",
        new: "airs redteam targets validate-auth",
    },
    MovedFlag {
        old: CHECK,
        flag: "--config",
        new: "airs redteam targets validate-auth --file",
    },
    MovedFlag {
        old: CHECK,
        flag: "--auth-type",
        new: "airs redteam targets validate-auth --file",
    },
    MovedFlag {
        old: &["redteam", "devices", "create"],
        flag: "--config",
        new: "airs redteam devices create --file",
    },
    MovedFlag {
        old: &["redteam", "devices", "update"],
        flag: "--config",
        new: "airs redteam devices update --file",
    },
    // One at a time, with the instance in `--instance-id`.
    MovedFlag {
        old: &["redteam", "devices", "delete"],
        flag: "--serial-numbers",
        new: "airs redteam devices delete",
    },
    MovedFlag {
        old: &["redteam", "eula", "accept"],
        flag: "--confirm",
        new: "airs redteam eula accept --force",
    },
    // `skills` had the scans.
    MovedFlag {
        old: &["supplychain", "skills", "list"],
        flag: "--status",
        new: "airs supplychain skill-scans list --status",
    },
    MovedFlag {
        old: &["supplychain", "skills", "list"],
        flag: "--parent-uuid",
        new: "airs supplychain skill-scans list --parent-id",
    },
    // `rules` had those of AgentGuard. Without these two flags, nothing tells which are meant.
    MovedFlag {
        old: &["supplychain", "rules", "list"],
        flag: "--max",
        new: "airs supplychain agentguard-rules list --limit",
    },
    MovedFlag {
        old: &["supplychain", "rules", "list"],
        flag: "--offset",
        new: "airs supplychain agentguard-rules list --offset",
    },
];

/// What became of the flags of commands that are still there, for commands of which a user typed many flags that
/// have changed.
struct ChangedFlags {
    commands: &'static [&'static str],
    flags: &'static [&'static str],
    /// Goes on after the name of the flag.
    now: &'static str,
}

const fn changed(
    commands: &'static [&'static str],
    flags: &'static [&'static str],
    now: &'static str,
) -> ChangedFlags {
    ChangedFlags {
        commands,
        flags,
        now,
    }
}

const CHANGED_FLAGS: &[ChangedFlags] = &[
    changed(
        &[
            "runtime api-keys list",
            "runtime customer-apps list",
            "runtime profiles list",
            "runtime sessions list",
            "runtime topics list",
            "supplychain groups list",
            "supplychain overrides list",
            "supplychain skills list",
        ],
        &["--max"],
        MOST,
    ),
    changed(
        &[
            "supplychain groups list",
            "supplychain overrides list",
            "supplychain skills list",
        ],
        &["--sort-field", "--sort-order", "--sort-dir"],
        NO_SORT,
    ),
    changed(
        &["runtime topics list"],
        &["--offset"],
        "is gone, because `--limit` and `--all` show the rest",
    ),
    changed(&["runtime api-keys create"], &["--config"], IN_FILE),
    changed(
        &["runtime api-keys create", "runtime api-keys regenerate"],
        &["--key-file"],
        "is now `--secret-output`",
    ),
    changed(
        &["runtime api-keys regenerate"],
        &["--interval"],
        "is now `--rotation-interval`",
    ),
    changed(
        &["runtime api-keys regenerate"],
        &["--unit"],
        "is now `--rotation-unit`",
    ),
    changed(
        &["runtime customer-apps update"],
        &["--config"],
        "is now a flag for each field",
    ),
    changed(
        &["runtime customer-apps update", "workspaces update"],
        &["--force"],
        NO_QUESTION,
    ),
    changed(
        &["runtime customer-apps consumption"],
        &["--time-interval"],
        "is now `--days`",
    ),
    changed(
        &[
            "runtime exception-patterns create",
            "runtime profiles create",
        ],
        &["--config"],
        IN_FILE,
    ),
    changed(
        &["runtime profiles create"],
        &["--name", "--no-active", "--direction"],
        IN_FILE,
    ),
    changed(&["runtime profiles create"], POLICY, IN_FILE),
    changed(
        &["runtime profiles update"],
        &["--no-active"],
        "is now `--active false`",
    ),
    changed(
        &["runtime profiles update"],
        &["--config", "--ai-profile-index", "--direction"],
        IMPORTED,
    ),
    changed(&["runtime profiles update"], POLICY, IMPORTED),
    changed(
        &["runtime profiles delete", "runtime topics delete"],
        &["--updated-by"],
        NOT_ASKED,
    ),
    changed(
        &[
            "runtime sessions list",
            "runtime sessions get",
            "runtime sessions transaction",
            "runtime sessions chart",
        ],
        &["--interval"],
        DAYS,
    ),
    changed(
        &[
            "runtime sessions list",
            "runtime sessions get",
            "runtime sessions transaction",
            "runtime sessions chart",
        ],
        &["--unit"],
        WHOLE_DAYS,
    ),
    changed(
        &["runtime sessions get", "runtime sessions transaction"],
        &["--session-id"],
        AN_ITEM,
    ),
    changed(
        &["runtime sessions get", "runtime sessions transaction"],
        &["--app-name"],
        LOOKED_UP,
    ),
    changed(
        &["runtime sessions get"],
        &["--limit", "--offset"],
        "is gone, because `get` shows every scan of the session",
    ),
    changed(
        &["runtime topics create"],
        &["--examples"],
        "is now `--example`, once for each",
    ),
    changed(&["runtime topics update"], &["--config"], IMPORTED),
    changed(
        &["runtime topics get", "runtime topics list"],
        &["--all-versions", "--revision"],
        "is gone, because scm shows only the latest revision of a topic",
    ),
    changed(
        &["supplychain groups create"],
        &["--config", "--name", "--description"],
        IN_FILE,
    ),
    changed(&["supplychain groups update"], &["--config"], MEMBERS),
    changed(&["supplychain overrides create"], &["--config"], IN_FILE),
    changed(
        &["supplychain overrides create"],
        &["--original-scan-uuid"],
        ORIGINAL_SCAN,
    ),
    changed(
        &["supplychain overrides create"],
        &["--decision"],
        ONLY_ALLOWS,
    ),
    changed(
        &["supplychain overrides list"],
        &["--query"],
        "is now `--search`",
    ),
    changed(
        &[
            "supplychain overrides create",
            "supplychain overrides list",
            "supplychain skills list",
        ],
        &["--artifact-type"],
        ONLY_SKILLS,
    ),
    changed(
        &["workspaces create", "workspaces update"],
        &[
            "--icon",
            "--users",
            "--defaults",
            "--metadata",
            "--usage-limits",
            "--rate-limits",
        ],
        "is gone, because the gateway refuses it",
    ),
    changed(
        &["workspaces create", "workspaces update"],
        &["--plane"],
        "is gone, because this command asks only the Workspace Service",
    ),
];

/// The parts of the policy of a profile.
const POLICY: &[&str] = &[
    "--prompt-injection",
    "--toxic-content",
    "--contextual-grounding",
    "--malicious-code",
    "--url-action",
    "--allow-url-categories",
    "--block-url-categories",
    "--alert-url-categories",
    "--agent-security",
    "--dlp-action",
    "--dlp-profiles",
    "--db-security-create",
    "--db-security-read",
    "--db-security-update",
    "--db-security-delete",
    "--inline-timeout-action",
    "--max-inline-latency",
    "--mask-data-inline",
    "--no-mask-data-inline",
    "--mask-data-in-storage",
    "--no-mask-data-in-storage",
    "--enable-full-conversation-inspection",
    "--no-enable-full-conversation-inspection",
];

/// Flags that are still right, but do something else now. An error about another flag of the command says it too,
/// because nothing else can: alone they are no error (DESIGN section 5).
const OTHER_MEANING: &[(&str, &str, &str)] = &[
    (
        "gateway workspaces list",
        "--all",
        "no longer adds archived workspaces or those that the service account may not use",
    ),
    (
        "redteam scan",
        "--wait-timeout",
        "now has seconds, not minutes",
    ),
    (
        "gateway inference",
        "--timeout",
        "now has seconds, not milliseconds",
    ),
    (
        "runtime topics create",
        "--name",
        "no longer changes a topic that is there, but `import --file` does",
    ),
    (
        "runtime topics delete",
        "--force",
        "now only leaves out the question",
    ),
    (
        "runtime profiles delete",
        "--force",
        "now only leaves out the question",
    ),
];

/// The groups that took `--workspace` before the command, and what else there is to know.
const WORKSPACE_FIRST: &[(&[&str], &str)] = &[
    (
        &[
            "runtime",
            "runtime api-keys",
            "runtime customer-apps",
            "runtime exception-patterns",
            "runtime profiles",
            "runtime topics",
        ],
        "Only commands of `api-keys`, `customer-apps` (without `consumption`), `exception-patterns`, `profiles` and \
         `topics` have it",
    ),
    (
        &[
            "supplychain",
            "supplychain groups",
            "supplychain overrides",
            "supplychain skills",
        ],
        "It takes the name, the slug or the UUID of the workspace, and not its scope name. The \
         commands of AgentGuard and those for models do not have it",
    ),
    (
        &[
            "redteam",
            "redteam prompt-sets",
            "redteam prompts",
            "redteam properties",
            "redteam targets",
        ],
        "It takes the name, the slug or the UUID of the workspace, and not its scope name. \
         The help of `redteam` says which commands do not have it",
    ),
];

const TO_FILE: &str = "is now `--to-file`";
const ONE_SCANNER: &str = "is gone, because a registered tenant has one scanner";
const NO_HISTORY: &str = "is gone, because scm does not include the MCP service";
const NO_BOUND: &str = "is gone, because scm chooses it";
const NOT_ASKED: &str = "is gone, because scm does not ask for it";
const LOOKED_UP: &str = "is gone, because scm looks it up";
const NO_SORT: &str = "is gone, because scm does not sort";
const ONLY_SKILLS: &str = "is gone, because the service knows no artifacts but skills";
const ONLY_ALLOWS: &str = "is gone, because an override can only allow";
const ORIGINAL_SCAN: &str = "is now `--original-scan-id`";
const ONE_RULE: &str = "is now `--file`, for one rule instance at a time";
const BY_FINGERPRINT: &str = "is gone, because `--fingerprint` and `--group-id` say it";
const MEMBERS: &str = "is gone, because the name and the description have flags, and `group-members` changes the members";
const DAYS: &str = "is now `--days`, which counts whole days";
const WHOLE_DAYS: &str = "is gone, and so are windows in hours";
const ONE_LABEL: &str = "is now `--label <key>=<value>`, once for each";
const ONE_KEY: &str = "is now `--key`, once for each";
const ONLY_UUID: &str = "is now `--workspace-id`, which takes only the UUID";

const BULK_SCAN: &[&str] = &["runtime", "bulk-scan"];
const RESUME: &[&str] = &["runtime", "resume-poll"];
const PROFILES_BACKUP: &[&str] = &["runtime", "profiles", "backup"];
const PROFILES_RESTORE: &[&str] = &["runtime", "profiles", "restore"];
const CLEANUP: &[&str] = &["runtime", "profiles", "cleanup"];
const DASHBOARD_APP: &[&str] = &["runtime", "dashboard", "application"];
const DASHBOARD_VIOLATIONS: &[&str] = &["runtime", "dashboard", "application-violations"];
const QUERY: &[&str] = &["runtime", "scan-logs", "query"];
const CONTENT: &[&str] = &["runtime", "sessions", "scan-content"];
const OLD_GROUPS_LIST: &[&str] = &["model-security", "groups", "list"];
const OLD_GROUPS_CREATE: &[&str] = &["model-security", "groups", "create"];
const OLD_INSTANCES: &[&str] = &["model-security", "rule-instances"];
const OLD_INSTANCES_LIST: &[&str] = &["model-security", "rule-instances", "list"];
const OLD_INSTANCES_UPDATE: &[&str] = &["model-security", "rule-instances", "update"];
const OLD_RULES_LIST: &[&str] = &["model-security", "rules", "list"];
const OLD_SCANS: &[&str] = &["model-security", "scans"];
const OLD_SCANS_LIST: &[&str] = &["model-security", "scans", "list"];
const OLD_SCANS_CREATE: &[&str] = &["model-security", "scans", "create"];
const OLD_MODELS_LIST: &[&str] = &["model-security", "models", "list"];
const OLD_PYPI_AUTH: &[&str] = &["model-security", "pypi-auth"];
const OLD_INSTALL: &[&str] = &["model-security", "install"];
const EARLIER_EVALUATIONS: &[&str] = &["model-security", "scan-evaluations"];
const EARLIER_VIOLATIONS: &[&str] = &["model-security", "scan-violations"];
const EARLIER_FILES: &[&str] = &["model-security", "scan-files"];
const OF_MODEL_SCAN: &str = "is now `--model-scan-id`";
/// What only scm had in `model-security`, before that moved.
const EARLIER: &[&[&str]] = &[
    EARLIER_EVALUATIONS,
    EARLIER_VIOLATIONS,
    EARLIER_FILES,
    &["model-security", "scan-label-keys"],
    &["model-security", "scan-label-values"],
    &["model-security", "model-versions"],
    &["model-security", "model-version-files"],
    &["model-security", "scans", "label"],
    &["model-security", "scans", "unlabel"],
    &["model-security", "scans", "replace-labels"],
];
const LABELS_ADD: &[&str] = &["model-security", "labels", "add"];
const LABELS_SET: &[&str] = &["model-security", "labels", "set"];
const LABELS_DELETE: &[&str] = &["model-security", "labels", "delete"];
const LABELS_RM: &[&str] = &["model-security", "labels", "rm"];
const LABELS_KEYS: &[&str] = &["model-security", "labels", "keys"];
const LABELS_VALUES: &[&str] = &["model-security", "labels", "values"];
const EVALUATIONS: &[&str] = &["model-security", "scans", "evaluations"];
const VIOLATIONS: &[&str] = &["model-security", "scans", "violations"];
const FILES: &[&str] = &["model-security", "scans", "files"];
const VERSIONS: &[&str] = &["model-security", "models", "versions"];
const VERSION_FILES: &[&str] = &["model-security", "models", "files"];
const ARTIFACTS: &[&str] = &["model-security", "artifacts"];
const ARTIFACT_OVERRIDES: &[&str] = &["model-security", "artifact-overrides"];
const ARTIFACT_SCANS: &[&str] = &["model-security", "artifact-scans"];
const ARTIFACT_LOOKUP: &[&str] = &["model-security", "artifact-scans", "lookup"];
const SUPPLY_CHAIN_GROUPS: &[&str] = &["model-security", "supply-chain-groups"];
const NEW_OLD_GROUP: &[&str] = &["model-security", "supply-chain-groups", "create"];
const OLD_GROUP: &[&str] = &["model-security", "supply-chain-groups", "update"];
const OLD_GROUP_RULES_LIST: &[&str] = &[
    "model-security",
    "supply-chain-groups",
    "rule-instances",
    "list",
];
const OLD_GROUP_RULES_UPDATE: &[&str] = &[
    "model-security",
    "supply-chain-groups",
    "rule-instances",
    "update",
];
const SKILLS: &[&str] = &["supplychain", "skills"];
const SKILL_SCAN: &[&str] = &["supplychain", "skills", "scan"];
const SKILL_LOOKUP: &[&str] = &["supplychain", "skills", "lookup"];
const GROUPS: &[&str] = &["supplychain", "groups"];
const GROUP_RULES_LIST: &[&str] = &["supplychain", "groups", "rule-instances", "list"];
const GROUP_RULES_UPDATE: &[&str] = &["supplychain", "groups", "rule-instances", "update"];
const SCOPES: &[&str] = &["scopes"];
const GATEWAY_SCOPES: &[&str] = &["gateway", "scopes"];
const POLICIES: &[&str] = &["scopes", "access-policies"];
const INSTANCES: &[&str] = &["subscription", "instances"];
const LICENSES: &[&str] = &["subscription", "licenses"];
const POLICIES_LIST: &[&str] = &["scopes", "access-policies", "list"];
const POLICIES_CREATE: &[&str] = &["scopes", "access-policies", "create"];
const SCAN_LOGS: &[&str] = &["runtime", "scan-logs"];
const DASHBOARD: &[&str] = &["runtime", "dashboard"];

const INFERENCE: &[&str] = &["gateway", "inference"];
const DECISIONS: &[&str] = &["gateway", "inference", "decisions"];
const WHOLE_REQUEST: &str = "the file of `--file` has the whole request";
const SETS: &[&str] = &["redteam", "prompt-sets", "list"];
const PROPERTIES: &[&str] = &["redteam", "properties", "list"];
/// A new provider, and the change of one.
const NEW_PROVIDER: &[&str] = &["gateway", "providers", "create"];
const PROVIDER: &[&str] = &["gateway", "providers", "update"];
const INTEGRATIONS_LIST: &[&str] = &["gateway", "integrations", "list"];
/// A new integration, and the change of one.
const NEW_INTEGRATION: &[&str] = &["gateway", "integrations", "create"];
const INTEGRATION: &[&str] = &["gateway", "integrations", "update"];
/// A new config, and the change of one, which only `import` makes from a file.
const NEW_CONFIG: &[&str] = &["gateway", "configs", "create"];
const CONFIG: &[&str] = &["gateway", "configs", "update"];

const NEW_GUARDRAIL: &[&str] = &["gateway", "guardrails", "create"];
const GUARDRAIL: &[&str] = &["gateway", "guardrails", "update"];
const ADMIN_GUARDRAILS: &[&str] = &["gateway", "admin-guardrails", "list"];
const NEW_ADMIN_GUARDRAIL: &[&str] = &["gateway", "admin-guardrails", "create"];
const ADMIN_GUARDRAIL: &[&str] = &["gateway", "admin-guardrails", "update"];
const AUDIT_LOGS: &[&str] = &["gateway", "audit-logs"];
const TELEMETRY_LOGS: &[&str] = &["gateway", "telemetry", "logs"];

const NEW_INSTANCE: &[&str] = &["redteam", "instances", "create"];

const INSTANCE: &[&str] = &["redteam", "instances", "update"];

const CHECK: &[&str] = &["redteam", "targets", "validate-auth"];

const SCAN: &[&str] = &["runtime", "scan"];

const EVAL: &[&str] = &["runtime", "topics", "eval"];
const APPLY: &[&str] = &["runtime", "topics", "apply"];
const REVERT: &[&str] = &["runtime", "topics", "revert"];

const EVERY_PART: &str = "`revert` takes the topic out of every part of the policy";

/// A flag that has no new form, of a command that is still there.
struct DroppedFlag {
    /// As in [`Moved`].
    old: &'static [&'static str],
    flag: &'static str,
    /// As in [`Dropped`].
    reason: &'static str,
    instead: &'static [&'static str],
}

const DROPPED_FLAGS: &[DroppedFlag] = &[
    DroppedFlag {
        old: &["workspaces", "create"],
        flag: "--existing-scope",
        reason: "the scope always has to exist, and a command of its own binds it",
        instead: &["iam scopes bind", "workflows workspace-bootstrap"],
    },
    DroppedFlag {
        old: &["workspaces", "list"],
        flag: "--plane",
        reason: ONE_SERVICE,
        instead: &["airs gateway workspaces list"],
    },
    DroppedFlag {
        old: &["workspaces", "get"],
        flag: "--plane",
        reason: ONE_SERVICE,
        instead: &["airs gateway workspaces get"],
    },
    DroppedFlag {
        old: BOOTSTRAP,
        flag: "--workspace",
        reason: "the workflow only sets up a new workspace, and two commands finish one that is there",
        instead: &["iam scopes bind", "iam scopes assign"],
    },
    DroppedFlag {
        old: BOOTSTRAP,
        flag: "--skip-bind",
        reason: "a new workspace is always bound to its scope, and roles alone have a command of their own",
        instead: &["iam scopes assign"],
    },
    DroppedFlag {
        old: BOOTSTRAP,
        flag: "--no-assign-self",
        reason: "the service account gets a role only if you give it one",
        instead: &["workflows workspace-bootstrap --assign-self"],
    },
    DroppedFlag {
        old: AUDIT_LOGS,
        flag: "--reveal-sensitive",
        reason: "the bodies, headers and query parameters of requests are never shown",
        instead: &["airs gateway audit-logs list"],
    },
    DroppedFlag {
        old: APPLY,
        flag: "--ai-profile-index",
        reason: "scm refuses to put a topic in a policy with more than one entry",
        instead: &["airs runtime profiles import"],
    },
    DroppedFlag {
        old: REVERT,
        flag: "--ai-profile-index",
        reason: EVERY_PART,
        instead: &[],
    },
    DroppedFlag {
        old: REVERT,
        flag: "--direction",
        reason: EVERY_PART,
        instead: &[],
    },
    DroppedFlag {
        old: SCAN,
        flag: "--scanner",
        reason: "a registered tenant has one scanner",
        instead: &["tenant update"],
    },
    DroppedFlag {
        old: SCAN,
        flag: "--record-history",
        reason: MCP_SERVICE,
        instead: &[],
    },
    DroppedFlag {
        old: NEW_PROVIDER,
        flag: "--ai-provider-id",
        reason: "scm takes it from the integration, which `--integration` names",
        instead: &["airs gateway providers create"],
    },
    DroppedFlag {
        old: PROVIDER,
        flag: "--reset-usage",
        reason: "it is an order and no setting, and scm has no command for it",
        instead: &[],
    },
    DroppedFlag {
        old: DEPLOYMENT_CREATE,
        flag: "--organisation-id",
        reason: TENANT_OF_LOGIN,
        instead: &["airs gateway deployments create"],
    },
    DroppedFlag {
        old: DEPLOYMENT_UPDATE,
        flag: "--status",
        reason: "`delete` archives a deployment, and a file with `status: active` asks for it back",
        instead: &[
            "airs gateway deployments delete",
            "airs gateway deployments update --file",
        ],
    },
    DroppedFlag {
        old: DEPLOYMENT_UPDATE,
        flag: "--override-existing",
        reason: "nobody says what it does",
        instead: &["airs gateway deployments update"],
    },
    DroppedFlag {
        old: PLUGIN_CREATE,
        flag: "--organisation-id",
        reason: TENANT_OF_LOGIN,
        instead: &["airs gateway plugins create"],
    },
    DroppedFlag {
        old: NEW_INTEGRATION,
        flag: "--organisation-id",
        reason: TENANT_OF_LOGIN,
        instead: &["airs gateway integrations create"],
    },
    DroppedFlag {
        old: &["gateway", "integrations", "delete"],
        flag: "--organisation-id",
        reason: TENANT_OF_LOGIN,
        instead: &["airs gateway integrations delete"],
    },
    DroppedFlag {
        old: INTEGRATION,
        flag: "--force",
        reason: UPDATE_DOES_NOT_ASK,
        instead: &["airs gateway integrations update"],
    },
    DroppedFlag {
        old: PROVIDER,
        flag: "--force",
        reason: UPDATE_DOES_NOT_ASK,
        instead: &["airs gateway providers update"],
    },
    DroppedFlag {
        old: DEPLOYMENT_UPDATE,
        flag: "--force",
        reason: UPDATE_DOES_NOT_ASK,
        instead: &["airs gateway deployments update"],
    },
    DroppedFlag {
        old: &["gateway", "workspaces", "list"],
        flag: "--plane",
        reason: PLANES,
        instead: &["airs gateway workspaces list"],
    },
    DroppedFlag {
        old: &["gateway", "workspaces", "get"],
        flag: "--plane",
        reason: PLANES,
        instead: &["airs gateway workspaces get"],
    },
    DroppedFlag {
        old: NEW_ADMIN_GUARDRAIL,
        flag: "--organisation",
        reason: TENANT_OF_LOGIN,
        instead: &["airs gateway admin-guardrails create"],
    },
    DroppedFlag {
        old: INFERENCE,
        flag: "--endpoint",
        reason: "it is a setting of the registered tenant, `--inference-endpoint`",
        instead: &["tenant update"],
    },
    DroppedFlag {
        old: DECISIONS,
        flag: "--state",
        reason: WHOLE_REQUEST,
        instead: &["airs gateway inference decisions"],
    },
    DroppedFlag {
        old: DECISIONS,
        flag: "--questions",
        reason: WHOLE_REQUEST,
        instead: &["airs gateway inference decisions"],
    },
    DroppedFlag {
        old: DECISIONS,
        flag: "--model",
        reason: WHOLE_REQUEST,
        instead: &["airs gateway inference decisions"],
    },
    DroppedFlag {
        old: SETS,
        flag: "--offset",
        reason: NO_OFFSET,
        instead: &["airs redteam prompt-sets list"],
    },
    DroppedFlag {
        old: PROPERTIES,
        flag: "--offset",
        reason: NO_OFFSET,
        instead: &["airs redteam properties list"],
    },
    DroppedFlag {
        old: ERROR_LOGS,
        flag: "--offset",
        reason: ONLY_LIMIT,
        instead: &["airs redteam targets error-logs"],
    },
    DroppedFlag {
        old: ERROR_LOGS,
        flag: "--search",
        reason: ONLY_LIMIT,
        instead: &["airs redteam targets error-logs"],
    },
];

/// The same for each command of an area. The error for a command that has moved says it too. Any other error that
/// knows more about the command comes before it.
const DROPPED_EVERYWHERE: &[DroppedFlag] = &[
    in_no_workspace(&["redteam", "categories"]),
    in_no_workspace(&["redteam", "devices"]),
    in_no_workspace(&["redteam", "eula"]),
    in_no_workspace(&["redteam", "instances"]),
    in_no_workspace(&["redteam", "languages"]),
    in_no_workspace(&["redteam", "registry-credentials"]),
    in_no_workspace(&["redteam", "targets", "init"]),
    in_no_workspace(&["redteam", "targets", "metadata"]),
    in_no_workspace(&["redteam", "targets", "templates"]),
    DroppedFlag {
        old: &["gateway", "admin-guardrails"],
        flag: "--workspace",
        reason: "these are the guardrails of the whole tenant; those of one workspace have a command of their own",
        instead: &["airs gateway guardrails"],
    },
];

const fn in_no_workspace(old: &'static [&'static str]) -> DroppedFlag {
    DroppedFlag {
        old,
        flag: "--workspace",
        reason: "what this is about belongs to no workspace",
        instead: &[],
    }
}

const ONE_SERVICE: &str = "this command asks only the Workspace Service";
const TENANT_OF_LOGIN: &str = "it is the tenant of the login";
const UPDATE_DOES_NOT_ASK: &str = "`update` does not ask";
const PLANES: &str =
    "the data plane is the default, and `--all-in-tenant` looks at the admin plane";

const NO_OFFSET: &str = "`--limit` and `--all` show the rest";

const ERROR_LOGS: &[&str] = &["redteam", "targets", "error-logs"];
const ONLY_LIMIT: &str =
    "the service shows the latest errors, at most 100, and takes only `--limit`";

/// An old command that has no new form.
struct Dropped {
    /// As in [`Moved`]. It may not be the start of a wording there.
    old: &'static [&'static str],
    /// Goes on after "was dropped, because".
    reason: &'static str,
    /// The commands to look at instead, if there are any.
    instead: &'static [&'static str],
}

const TENANTS: &str = "scm does not manage tenants in the cloud, only registered tenants on this \
                       machine";

const NOT_UNDONE: &str =
    "scm does not manage tenants in the cloud, and nothing can undo this request";

const MCP_SERVICE: &str = "scm does not include the commands of the MCP service, and prisma-airs-cli \
                           remains its client";

const NO_REPORT: &str = "scm makes no HTML report of the whole environment";

const NO_DELETE: &str = "the service cannot delete a workspace";

const MANAGED: &str =
    "Strata Cloud Manager manages the workspaces, and the gateway refuses to change them";

const MANAGED_FOR_EVER: &str =
    "Strata Cloud Manager manages the workspaces, and nothing can delete one";

const NO_FILE_NAME: &str = "a change of a document type needs the name of the first file, which the service does not always show; \
                            a new document type can take its place";

const NO_ASSIGNEES: &str =
    "the vendor has deprecated these requests, and assignees now come from access policies";

const DROPPED: &[Dropped] = &[
    Dropped {
        old: &["runtime", "dlp", "profiles", "delete"],
        reason: "the service cannot delete a data profile",
        instead: &[],
    },
    Dropped {
        old: &["runtime", "dlp", "profiles", "rm"],
        reason: "the service cannot delete a data profile",
        instead: &[],
    },
    Dropped {
        old: &["runtime", "dlp", "document-types", "patch"],
        reason: NO_FILE_NAME,
        instead: &[],
    },
    Dropped {
        old: &["runtime", "dlp", "document-types", "replace"],
        reason: NO_FILE_NAME,
        instead: &[],
    },
    Dropped {
        old: &["runtime", "dlp", "legacy-incidents", "delete-notes"],
        reason: "the service does not say how to remove notes",
        instead: &[],
    },
    Dropped {
        old: &["runtime", "dlp", "legacy-incidents", "list-assignees"],
        reason: NO_ASSIGNEES,
        instead: &[],
    },
    Dropped {
        old: &["runtime", "dlp", "legacy-incidents", "get-assignee"],
        reason: NO_ASSIGNEES,
        instead: &[],
    },
    Dropped {
        old: &["runtime", "dlp", "legacy-incidents", "save-assignee"],
        reason: NO_ASSIGNEES,
        instead: &[],
    },
    Dropped {
        old: &["gateway", "organisations", "info"],
        reason: "`get` of the organisation has its fields too, but for the settings, which can have secrets",
        instead: &["airs gateway organisation get"],
    },
    Dropped {
        old: &["mcp"],
        reason: MCP_SERVICE,
        instead: &[],
    },
    Dropped {
        old: &["runtime", "history"],
        reason: MCP_SERVICE,
        instead: &[],
    },
    Dropped {
        old: &["runtime", "jobs"],
        reason: MCP_SERVICE,
        instead: &[],
    },
    Dropped {
        old: &["runtime", "schedules"],
        reason: MCP_SERVICE,
        instead: &[],
    },
    Dropped {
        old: &["runtime", "receipts"],
        reason: MCP_SERVICE,
        instead: &[],
    },
    Dropped {
        old: &["runtime", "sync"],
        reason: MCP_SERVICE,
        instead: &[],
    },
    Dropped {
        old: &["runtime", "topics", "sample"],
        reason: "the help of `eval` has an example of the file",
        instead: &["airs runtime topics eval"],
    },
    Dropped {
        old: &["redteam", "dashboard"],
        reason: "scm makes no HTML report of the whole environment, only reports of single scans",
        instead: &["airs redteam scans report"],
    },
    Dropped {
        old: &["runtime", "report"],
        reason: NO_REPORT,
        instead: &[
            "airs runtime applications list",
            "airs runtime scan-results search",
        ],
    },
    Dropped {
        old: &["gateway", "report"],
        reason: NO_REPORT,
        instead: &["airs gateway telemetry"],
    },
    Dropped {
        old: &["gateway", "dashboard"],
        reason: NO_REPORT,
        instead: &["airs gateway telemetry"],
    },
    Dropped {
        old: &["supplychain", "report"],
        reason: NO_REPORT,
        instead: &[
            "airs supplychain agentguard-stats get",
            "airs supplychain agentguard-scans list",
        ],
    },
    Dropped {
        old: &["workspaces", "archive"],
        reason: NO_DELETE,
        instead: &[],
    },
    Dropped {
        old: &["workspaces", "delete"],
        reason: NO_DELETE,
        instead: &[],
    },
    Dropped {
        old: &["gateway", "workspaces", "create"],
        reason: MANAGED,
        instead: &["airs workspaces create"],
    },
    Dropped {
        old: &["gateway", "workspaces", "update"],
        reason: MANAGED,
        instead: &["airs workspaces update"],
    },
    Dropped {
        old: &["gateway", "workspaces", "archive"],
        reason: MANAGED_FOR_EVER,
        instead: &["airs workspaces"],
    },
    Dropped {
        old: &["gateway", "workspaces", "delete"],
        reason: MANAGED_FOR_EVER,
        instead: &["airs workspaces"],
    },
    Dropped {
        old: &["tenancy"],
        reason: TENANTS,
        instead: &["tenant"],
    },
    Dropped {
        old: &["tsg"],
        reason: TENANTS,
        instead: &["tenant"],
    },
    Dropped {
        old: &["tsgs"],
        reason: TENANTS,
        instead: &["tenant"],
    },
    Dropped {
        old: &["subscription", "instances", "create-free"],
        reason: NOT_UNDONE,
        instead: &["subscription instances list"],
    },
    Dropped {
        old: &["subscription", "instances", "onboard"],
        reason: NOT_UNDONE,
        instead: &["subscription instances list"],
    },
];

/// How every command of the Python CLI began. None of them is a domain.
const PYTHON_VERBS: &[&str] = &["show", "set", "delete", "load", "backup"];

/// The error for `args` if they are an old wording. It repeats only words from the tables above, and
/// names each new form as `program` reaches it. `root` is always the `scm` tree.
pub(crate) fn find(program: Program, root: &Command, args: &[OsString]) -> Option<Error> {
    let typed = command_words(root, args);
    let words = with_whole_groups(&typed);
    let spell = |commands: &[&str]| {
        let spelled: Vec<String> = commands.iter().map(|new| program.spell(new)).collect();
        format!("`{}`", spelled.join("` or `"))
    };
    let see = |instead: &[&str]| match instead {
        [] => String::new(),
        instead => format!("; see {}", spell(instead)),
    };
    let flags = || {
        // What comes after `--` is no flag.
        let args = args.iter().take_while(|arg| *arg != "--");
        let flags = args.filter_map(|arg| arg.to_str()?.split('=').next());
        flags
            .filter(|arg| arg.starts_with("--"))
            .collect::<Vec<_>>()
    };
    if let Some((rest, may_be_new)) = after_browser(&words)
        && let Some(error) = browser::find(
            program,
            root,
            rest,
            &flags(),
            may_be_new && program == Program::Scm,
        )
    {
        return Some(Error::Usage(format!(
            "{error}\nMigration guide: {MIGRATION_GUIDE}"
        )));
    }
    if let ["strata", rest @ ..] = inside_airs(&words) {
        let all = args;
        let flags = flags();
        let mut error = strata::find(program, root, rest, &flags);
        if rest.first() == Some(&"ztna") {
            let args = strata::without_region(all);
            let words = command_words(root, &args);
            let rest = inside_airs(&words).get(1..).unwrap_or_default();
            let whole = strata::find(program, root, rest, &flags);
            if whole != error {
                error = format!("{whole}; `--region` now goes after the whole command");
            }
        }
        return Some(Error::Usage(format!(
            "{error}\nMigration guide: {MIGRATION_GUIDE}"
        )));
    }
    if let Some(old) = DROPPED.iter().find(|dropped| is_typed(dropped.old, &words)) {
        return Some(Error::Usage(format!(
            "`{}` was dropped, because {}{}\nMigration guide: {MIGRATION_GUIDE}",
            old.old.join(" "),
            old.reason,
            see(old.instead),
        )));
    }
    let has = |flag: &str| {
        // What comes after `--` is no flag. It may be a prompt that looks like one.
        let mut args = args.iter().take_while(|arg| *arg != "--");
        args.any(|arg| {
            arg.to_str()
                .is_some_and(|arg| arg.split('=').next() == Some(flag))
        })
    };
    let now = |moved: &Moved| {
        let is_there = moved.new.iter().all(|new| command_of(root, new).is_some());
        let mut others = ALSO_DROPPED.iter();
        let also = others.find(|(old, _)| *old == moved.old);
        let also = also.map_or(String::new(), |(_, dropped)| format!("; {dropped}"));
        let everywhere = FLAGS_OF_MOVED_EVERYWHERE.iter();
        let everywhere = everywhere.filter(|(old, _, _)| moved.old.starts_with(old));
        let flags = FLAGS_OF_MOVED
            .iter()
            .filter(|(old, _, _)| *old == moved.old);
        let flags = flags.chain(everywhere).filter(|(_, flag, _)| has(flag));
        let flags: String = flags
            .map(|(_, flag, now)| format!("; `{flag}` {now}"))
            .collect();
        let gone = DROPPED_EVERYWHERE.iter();
        let gone = gone.filter(|gone| moved.old.starts_with(gone.old) && has(gone.flag));
        let gone: String = gone
            .map(|gone| format!("; `{}` was dropped, because {}", gone.flag, gone.reason))
            .collect();
        let mut new = moved.new.iter().filter_map(|new| command_of(root, new));
        let later = if !is_there {
            ", which is still to come"
        } else if !new.any(is_available) {
            ", which is not available yet"
        } else {
            ""
        };
        let is_ours = EARLIER.iter().any(|ours| moved.old.starts_with(ours));
        let of = if is_ours { "" } else { " from prisma-airs-cli" };
        Error::Usage(format!(
            "`{}`{of} is now {}{later}{also}{flags}{gone}\nMigration guide: {MIGRATION_GUIDE}",
            moved.old.join(" "),
            spell(moved.new),
        ))
    };
    // Both CLIs have these short names.
    let verbs = words.iter().map(|word| match *word {
        "ls" => "list",
        "rm" => "delete",
        word => word,
    });
    let verbs: Vec<&str> = verbs.collect();
    // Under an old group, the short name is that of an old command: `… models ls`. Elsewhere it can be right as it
    // is: `tenant rm`.
    if let Some(typed) = longest_match(&words) {
        let whole = longest_match(&verbs).filter(|whole| whole.old.len() > typed.old.len());
        return Some(now(whole.unwrap_or(typed)));
    }
    // The flags of a command that is still there: each with the start of an error about it, and what became of it.
    let is_old = |old: &[&str], flag: &str| is_typed(old, &verbs) && has(flag);
    let gone = |flags: &'static [DroppedFlag]| {
        let flags = flags.iter().filter(|gone| is_old(gone.old, gone.flag));
        flags.map(|gone| {
            let now = format!("was dropped, because {}{}", gone.reason, see(gone.instead));
            let start = format!("`{} {}` {now}", gone.old.join(" "), gone.flag);
            (gone.flag, start, now)
        })
    };
    let moved = MOVED_FLAGS
        .iter()
        .filter(|moved| is_old(moved.old, moved.flag));
    let moved = moved.map(|moved| {
        let (old, flag, new) = (moved.old.join(" "), moved.flag, spell(&[moved.new]));
        let start = format!("`{old} {flag}` from prisma-airs-cli is now {new}");
        (flag, start, format!("is now {new}"))
    });
    let changed = CHANGED_FLAGS.iter().flat_map(|changed| {
        let commands = changed.commands.iter();
        let command = commands.copied().find(|old| is_typed_as(old, &verbs));
        let flags = changed.flags.iter().filter(|flag| has(flag));
        flags.filter_map(move |flag| Some((command?, *flag, changed.now)))
    });
    let changed = changed.map(|(command, flag, now)| {
        let command = spell(&[&format!("airs {command}")]);
        let start = format!("{command} has other flags than in prisma-airs-cli; `{flag}` {now}");
        (flag, start, now.to_owned())
    });
    // The first says which command it is about. If two tables have a flag, the first one counts.
    let about_flags = |flags: Vec<(&str, String, String)>| {
        let (first, mut error, _) = flags.first()?.clone();
        let mut named = vec![first];
        for (flag, _, now) in &flags {
            if !named.contains(flag) {
                named.push(flag);
                error.push_str(&format!("; `{flag}` {now}"));
            }
        }
        for (old, flag, now) in OTHER_MEANING {
            if is_typed_as(old, &verbs) && has(flag) {
                error.push_str(&format!("; `{flag}` {now}"));
            }
        }
        Some(Error::Usage(format!(
            "{error}\nMigration guide: {MIGRATION_GUIDE}"
        )))
    };
    let mut flags: Vec<_> = gone(DROPPED_FLAGS).chain(moved).chain(changed).collect();
    if !flags.is_empty() {
        flags.extend(gone(DROPPED_EVERYWHERE));
        return about_flags(flags);
    }
    let group = inside_airs(&words).join(" ");
    let mut groups = WORKSPACE_FIRST.iter();
    if let Some((_, note)) = groups.find(|(groups, _)| groups.contains(&group.as_str()))
        && has("--workspace")
    {
        return Some(Error::Usage(format!(
            "`{group} --workspace` from prisma-airs-cli now goes after the whole command. {note}\n\
             Migration guide: {MIGRATION_GUIDE}"
        )));
    }
    // The resource has a help of its own.
    if !has("--help") && !has("-h") {
        let mut resources = MOVED_WITHOUT_VERB.iter();
        if let Some(moved) = resources.find(|moved| inside_airs(&words) == moved.old) {
            return Some(now(moved));
        }
    }
    if let Some(error) = about_flags(gone(DROPPED_EVERYWHERE).collect()) {
        return Some(error);
    }
    // Only the short name of its group is old.
    if let Some(short) = longest_match(&typed) {
        return Some(now(short));
    }
    // They were part of `airs`, and still are under that name.
    if program == Program::Scm
        && let ["airs", domain @ ("workflows" | "tenant"), ..] = words[..]
    {
        return Some(Error::Usage(format!(
            "`airs {domain}` from prisma-airs-cli is now {}\nMigration guide: {MIGRATION_GUIDE}",
            spell(&[domain]),
        )));
    }
    // The Python CLI was never called `airs`.
    if program == Program::Scm
        && words
            .first()
            .is_some_and(|word| PYTHON_VERBS.contains(word))
    {
        return Some(Error::Usage(format!(
            "commands no longer start with a verb; they are now `scm <domain> <area> <resource> \
             <verb>`\nMigration guide: {MIGRATION_GUIDE}"
        )));
    }
    None
}

/// Whether `words`, which were typed after `airs`, name a command that prisma-airs-cli had for the browser. `airs` does
/// not reach that domain, but can say more about such a command than that.
pub(crate) fn is_of_browser(words: &[&str]) -> bool {
    after_browser(words).is_some_and(|(rest, _)| browser::is_old(rest))
}

/// The words after the name of the browser, and whether `scm` has this name for it too.
fn after_browser<'a, 'b>(words: &'a [&'b str]) -> Option<(&'a [&'b str], bool)> {
    match words {
        ["browser" | "seb", rest @ ..] => Some((rest, true)),
        ["prisma-browser", rest @ ..]
        | ["airs", "browser" | "seb" | "prisma-browser", rest @ ..] => Some((rest, false)),
        _ => None,
    }
}

/// `words` with the whole name of a group in the place of its short one.
fn with_whole_groups<'a>(words: &[&'a str]) -> Vec<&'a str> {
    let inside = inside_airs(words);
    let (airs, _) = words.split_at(words.len() - inside.len());
    let mut groups = SHORT_GROUPS.iter();
    match groups.find(|(short, _)| inside.starts_with(short)) {
        Some((short, whole)) => [airs, whole, &inside[short.len()..]].concat(),
        None => words.to_vec(),
    }
}

/// The command that `new` names, or the part of `scm` with it that says itself that it is not available yet.
fn command_of<'a>(root: &'a Command, new: &str) -> Option<&'a Command> {
    let mut command = root;
    for word in new.split(' ').take_while(|word| !word.starts_with('-')) {
        if !command.has_subcommands() {
            break;
        }
        command = command.find_subcommand(word)?;
    }
    Some(command)
}

fn longest_match(words: &[&str]) -> Option<&'static Moved> {
    MOVED
        .iter()
        .filter(|moved| is_typed(moved.old, words))
        .max_by_key(|moved| moved.old.len())
}

/// `airs X` was also typed as `scm X`, so an old wording may follow a leading `airs`.
fn is_typed(old: &[&str], words: &[&str]) -> bool {
    words.starts_with(old) || inside_airs(words).starts_with(old)
}

/// The same for an old wording in one text.
fn is_typed_as(old: &str, words: &[&str]) -> bool {
    let old: Vec<&str> = old.split(' ').collect();
    is_typed(&old, words)
}

fn inside_airs<'a, 'b>(words: &'a [&'b str]) -> &'a [&'b str] {
    words.strip_prefix(&["airs"]).unwrap_or(words)
}

/// The words that name the command: everything but the root's own flags, up to the first argument
/// that is something else.
pub(crate) fn command_words<'a>(root: &Command, args: &'a [OsString]) -> Vec<&'a str> {
    let mut words = Vec::new();
    let mut args = args.iter().map_while(|arg| arg.to_str());
    while let Some(arg) = args.next() {
        if !arg.starts_with('-') {
            words.push(arg);
            continue;
        }
        let (name, value) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (arg, None),
        };
        let known = root
            .get_arguments()
            .find(|known| match name.strip_prefix("--") {
                Some(long) => known.get_long() == Some(long),
                None => known.get_short().is_some_and(|short| {
                    name.strip_prefix('-') == Some(short.to_string().as_str())
                }),
            });
        match known {
            Some(flag) if flag.get_action().takes_values() && value.is_none() => {
                args.next();
            }
            Some(_) => {}
            // It may take a value, which must not be read as a command word.
            None => break,
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The command that these words of `scm` name, which may end in arguments, with the flags in them. None if there
    /// is no such command. A placeholder takes any words, so nothing in it can be checked.
    fn command_and_flags<'a>(
        root: &'a Command,
        form: &'a str,
    ) -> Option<(&'a Command, Vec<&'a str>)> {
        let mut command = root;
        let mut words = form.split(' ').peekable();
        while let Some(word) = words.peek() {
            let Some(next) = command.find_subcommand(word) else {
                break;
            };
            command = next;
            words.next();
        }
        let is_whole = command.is_allow_external_subcommands_set()
            || words
                .peek()
                .is_none_or(|word| !command.has_subcommands() && word.starts_with(['-', '<']));
        let flags = words.filter_map(|word| word.strip_prefix("--"));
        is_whole.then(|| (command, flags.collect()))
    }

    fn has_flag(command: &Command, flag: &str) -> bool {
        let name = flag.split(['=', ' ']).next();
        command.is_allow_external_subcommands_set()
            || command.get_arguments().any(|arg| arg.get_long() == name)
    }

    /// What the plan of DLP names and no version has yet. One that lands has to leave this list.
    const PLANNED: &[&str] = &[];

    #[test]
    fn what_is_planned_is_not_there_yet() {
        let root = crate::command();
        for form in PLANNED {
            assert!(command_of(&root, form).is_none(), "{form}");
        }
    }

    #[test]
    fn every_new_form_exists_with_its_flags() {
        let root = crate::command();
        let moved = MOVED.iter().chain(MOVED_WITHOUT_VERB);
        let moved = moved.flat_map(|moved| moved.new);
        let dropped = DROPPED.iter().flat_map(|dropped| dropped.instead);
        let flags = DROPPED_FLAGS.iter().chain(DROPPED_EVERYWHERE);
        let flags = flags.flat_map(|dropped| dropped.instead);
        let forms = moved.chain(dropped).chain(flags);
        let forms = forms.chain(MOVED_FLAGS.iter().map(|moved| &moved.new));
        for form in forms.filter(|form| !PLANNED.contains(form)) {
            let (command, flags) =
                command_and_flags(&root, form).unwrap_or_else(|| panic!("no `{form}`"));
            for flag in flags {
                assert!(has_flag(command, flag), "`{form}` has no --{flag}");
            }
        }
    }

    #[test]
    fn every_new_flag_of_a_moved_command_exists() {
        let root = crate::command();
        for (old, old_flag, text) in FLAGS_OF_MOVED.iter().chain(FLAGS_OF_MOVED_EVERYWHERE) {
            let moved = MOVED.iter().chain(MOVED_WITHOUT_VERB);
            let commands = moved
                .filter(|moved| moved.old.starts_with(old))
                .flat_map(|moved| moved.new)
                .filter_map(|new| command_and_flags(&root, new));
            let commands: Vec<&Command> = commands.map(|(command, _)| command).collect();
            assert!(!commands.is_empty(), "{}", old.join(" "));
            for new in text.split('`').skip(1).step_by(2) {
                // Another verb of the same resource has it: "`import --file`".
                let Some(flag) = new.split("--").nth(1) else {
                    continue;
                };
                let verb = new.split(' ').next().filter(|verb| !verb.starts_with("--"));
                let is_there = commands.iter().any(|command| {
                    // A moved resource is its own parent; a moved command has one.
                    verb.is_some()
                        || has_flag(&root, flag)
                        || has_flag(command, flag)
                        || command.get_subcommands().any(|verb| has_flag(verb, flag))
                });
                assert!(is_there, "{} {old_flag} {text}", old.join(" "));
            }
        }
    }

    /// The command of `scm` that has a flag of the same command of prisma-airs-cli in one of these tables.
    fn command_there<'a>(root: &'a Command, command: &str) -> &'a Command {
        let found = command_of(root, &format!("airs {command}"));
        found.unwrap_or_else(|| panic!("no `{command}`"))
    }

    #[test]
    fn a_changed_flag_is_not_there_and_its_new_form_is() {
        let root = crate::command();
        for changed in CHANGED_FLAGS {
            for old in changed.commands {
                let command = command_there(&root, old);
                for flag in changed.flags {
                    let flag = flag.trim_start_matches("--");
                    assert!(!has_flag(command, flag), "{old} --{flag}");
                }
                for new in changed.now.split('`').skip(1).step_by(2) {
                    let Some((verb, flag)) = new.split_once("--") else {
                        continue;
                    };
                    let verb = verb.trim();
                    let command = if verb.is_empty() {
                        command
                    } else {
                        let (resource, _) = old.rsplit_once(' ').unwrap();
                        command_there(&root, &format!("{resource} {verb}"))
                    };
                    let is_there = has_flag(command, flag) || has_flag(&root, flag);
                    assert!(is_there, "{old}: {new}");
                }
            }
        }
    }

    #[test]
    fn a_flag_with_another_meaning_is_still_there() {
        let root = crate::command();
        for (old, flag, _) in OTHER_MEANING {
            let command = command_there(&root, old);
            let flag = flag.trim_start_matches("--");
            let is_there = |command: &Command| has_flag(command, flag);
            let mut verbs = command.get_subcommands();
            assert!(is_there(command) || verbs.any(is_there), "{old} --{flag}");
        }
    }

    #[test]
    fn a_group_that_took_a_workspace_is_there() {
        let root = crate::command();
        for group in WORKSPACE_FIRST.iter().flat_map(|(groups, _)| *groups) {
            let whole = format!("airs {group}");
            let command = command_of(&root, &whole);
            assert!(command.is_some_and(Command::has_subcommands), "{group}");
        }
    }

    #[test]
    fn a_short_group_hides_no_entry_of_a_table() {
        let old = MOVED_FLAGS.iter().map(|moved| moved.old);
        let old = old.chain(DROPPED.iter().map(|dropped| dropped.old));
        let old = old.chain(DROPPED_FLAGS.iter().map(|dropped| dropped.old));
        for old in old.chain(FLAGS_OF_MOVED.iter().map(|(old, _, _)| *old)) {
            assert_eq!(with_whole_groups(old), old);
        }
        for (_, whole) in SHORT_GROUPS {
            assert_eq!(&with_whole_groups(whole), whole);
        }
    }

    #[test]
    fn every_new_form_starts_with_a_domain() {
        let root = crate::command();
        for moved in MOVED {
            assert!(!moved.new.is_empty());
            for new in moved.new {
                let domain = new.split(' ').next().unwrap();
                assert!(root.find_subcommand(domain).is_some(), "{new}");
                let words: Vec<&str> = new.split(' ').collect();
                assert!(longest_match(&words).is_none(), "{new} is itself old");
            }
        }
    }

    #[test]
    fn each_flag_belongs_to_a_moved_command() {
        for (old, flag, _) in FLAGS_OF_MOVED {
            let mut moved = MOVED.iter().chain(MOVED_WITHOUT_VERB);
            let is_moved = moved.any(|moved| moved.old == *old);
            assert!(is_moved, "{} {flag}", old.join(" "));
        }
    }

    #[test]
    fn a_dropped_wording_hides_no_moved_one() {
        for moved in MOVED {
            let hidden = DROPPED.iter().any(|old| is_typed(old.old, moved.old));
            assert!(!hidden, "{}", moved.old.join(" "));
        }
    }

    #[test]
    fn every_new_form_can_be_typed_as_it_is_spelled() {
        let scm = crate::command();
        let airs = crate::shortcut::root(&scm);
        let moved = MOVED.iter().chain(MOVED_WITHOUT_VERB);
        let moved = moved.map(|moved| moved.new);
        let dropped = DROPPED.iter().map(|dropped| dropped.instead);
        let dropped = dropped.chain(DROPPED_FLAGS.iter().map(|dropped| dropped.instead));
        let flags = MOVED_FLAGS.iter().map(|moved| &moved.new);
        for new in moved.chain(dropped).flatten().chain(flags) {
            for program in [Program::Scm, Program::Airs] {
                let spelled = program.spell(new);
                let (name, rest) = spelled.split_once(' ').unwrap();
                let root = if name == "airs" { &airs } else { &scm };
                let first = rest.split(' ').next().unwrap();
                assert!(root.find_subcommand(first).is_some(), "{spelled}");
                let args: Vec<OsString> = rest.split(' ').map(OsString::from).collect();
                assert!(find(program, &scm, &args).is_none(), "{spelled}");
            }
        }
    }

    #[test]
    fn the_migration_guide_is_a_page_of_the_docs_site() {
        let site = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs-site");
        let config = std::fs::read_to_string(site.join("docusaurus.config.js")).unwrap();
        let setting = |name: &str| {
            let start = format!("  {name}: '");
            let value = config.lines().find_map(|line| line.strip_prefix(&start));
            value.unwrap().trim_end_matches("',")
        };
        let base = format!("{}{}", setting("url"), setting("baseUrl"));
        assert_eq!(base, "https://cdot65.github.io/scm-cli-rs/");
        let page = MIGRATION_GUIDE.strip_prefix(&base).unwrap();
        assert!(site.join(format!("docs/{page}.md")).is_file(), "{page}");
    }

    #[test]
    fn no_domain_is_an_old_wording() {
        for domain in crate::command().get_subcommands() {
            assert!(!PYTHON_VERBS.contains(&domain.get_name()));
            assert_ne!(domain.get_name(), "strata");
            assert!(longest_match(&[domain.get_name()]).is_none());
            let dropped = |old: &Dropped| is_typed(old.old, &[domain.get_name()]);
            assert!(!DROPPED.iter().any(dropped));
        }
    }
}
