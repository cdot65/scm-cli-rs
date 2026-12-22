//! `scm workflows migrate-to-scm-cli`, run on invented folders of prisma-airs-cli.

use std::collections::BTreeMap;
use std::fs::{self, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use scm_cli_test_harness::{Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_scm");
const SECRET: &str = "invented-s3cret/+\"value";
const APPS: &str = "https://api.apps.paloaltonetworks.com";

/// Every setting of the old CLI that holds a URL below the host of `apps`, and its path there.
const ON_APPS: [(&str, &str); 11] = [
    ("mgmtEndpoint", "/aisec"),
    ("mgmtDashboardEndpoint", "/aisec"),
    ("redTeamDataEndpoint", "/ai-red-teaming/data-plane"),
    ("redTeamMgmtEndpoint", "/ai-red-teaming/mgmt-plane"),
    (
        "redTeamNetworkBrokerEndpoint",
        "/ai-red-teaming/data-plane/network-broker",
    ),
    ("modelSecDataEndpoint", "/aims/data"),
    ("modelSecMgmtEndpoint", "/aims/mgmt"),
    ("supplychainDataEndpoint", "/aiag/data"),
    ("supplychainMgmtEndpoint", "/aiag/mgmt"),
    ("gatewayDataEndpoint", "/ai_gw/v2"),
    ("gatewayAdminEndpoint", "/ai_gw/admin/v2"),
];

#[track_caller]
fn done<T>(result: Result<T, impl std::fmt::Display>) -> T {
    result.unwrap_or_else(|error| panic!("{error}"))
}

/// A folder of prisma-airs-cli.
struct Old(PathBuf);

impl Old {
    /// Where the command looks unless `--from` is given.
    fn new(sandbox: &Sandbox) -> Self {
        Self::at(sandbox.config_home().join("airs-cli"))
    }

    fn at(path: PathBuf) -> Self {
        done(fs::create_dir_all(path.join("tenants")));
        chmod(&path, 0o700);
        chmod(&path.join("tenants"), 0o700);
        let old = Self(path);
        old.index(None, &[]);
        old
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        done(fs::write(&path, text));
        chmod(&path, 0o600);
        path
    }

    fn index(&self, active: Option<&str>, tenants: &[(&str, &str)]) {
        let mut text = "version = 1\n".to_owned();
        if let Some(active) = active {
            text += &format!("active = \"{active}\"\n");
        }
        for (name, tsg_id) in tenants {
            text += &format!("\n[tenants.\"{name}\"]\ntsg_id = \"{tsg_id}\"\n");
        }
        self.write("config.toml", &text);
    }

    fn tenant(&self, name: &str, tsg_id: &str, more: &str) -> PathBuf {
        let file = format!("tenants/{name}.toml");
        self.write(&file, &(credentials(tsg_id) + more))
    }

    /// Tenants without any other setting, the first of which is selected.
    fn with(sandbox: &Sandbox, tenants: &[(&str, &str)]) -> Self {
        let old = Self::new(sandbox);
        old.index(tenants.first().map(|(name, _)| *name), tenants);
        for (name, tsg_id) in tenants {
            old.tenant(name, tsg_id, "");
        }
        old
    }
}

fn credentials(tsg_id: &str) -> String {
    format!(
        "mgmtClientId = \"svc@{tsg_id}\"\nmgmtClientSecret = '{SECRET}'\nmgmtTsgId = \"{tsg_id}\"\n"
    )
}

fn chmod(path: &Path, mode: u32) {
    done(fs::set_permissions(path, Permissions::from_mode(mode)));
}

/// Everything in a folder, with what changes when something is written, moved or gets a new mode.
fn state(folder: &Path) -> BTreeMap<PathBuf, (u32, i64, i64, Vec<u8>)> {
    let mut found = BTreeMap::new();
    let mut paths = vec![folder.to_owned()];
    while let Some(path) = paths.pop() {
        let metadata = done(fs::symlink_metadata(&path));
        let mut contents = Vec::new();
        if metadata.is_dir() {
            paths.extend(done(fs::read_dir(&path)).map(|entry| done(entry).path()));
        } else if metadata.is_file() {
            contents = done(fs::read(&path));
        }
        let changed = (metadata.ctime(), metadata.ctime_nsec());
        found.insert(path, (metadata.mode(), changed.0, changed.1, contents));
    }
    found
}

fn migrating<'a>(sandbox: &'a Sandbox, args: &[&str]) -> Runner<'a> {
    Runner::new(sandbox, SCM)
        .args(["workflows", "migrate-to-scm-cli"])
        .args(args)
}

/// Runs the workflow, and returns its data and its status messages.
#[track_caller]
fn migrate(sandbox: &Sandbox, args: &[&str]) -> (Value, String) {
    let run = migrating(sandbox, args).args(["--output", "json"]).run();
    let run = run.unwrap_or_else(|error| panic!("{error}"));
    let stderr = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(0), "{stderr}");
    let stdout = run.stdout_text();
    assert!(!stdout.contains("s3cret") && !stderr.contains("s3cret"));
    (done(serde_json::from_str(&stdout)), stderr)
}

/// Runs the workflow, which must fail with `code`, and returns the error.
#[track_caller]
fn failing(sandbox: &Sandbox, args: &[&str], code: i32) -> String {
    let run = migrating(sandbox, args).run();
    let run = run.unwrap_or_else(|error| panic!("{error}"));
    let stderr = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(code), "{stderr}");
    assert_eq!(run.stdout(), b"", "{stderr}");
    assert!(stderr.starts_with("error: "), "{stderr}");
    assert!(!stderr.contains("s3cret"), "{stderr}");
    stderr
}

/// A failure that must not have created or changed anything of scm's.
#[track_caller]
fn refused(sandbox: &Sandbox, args: &[&str]) -> String {
    let before = own_state(sandbox);
    let stderr = failing(sandbox, args, 1);
    assert_eq!(own_state(sandbox), before, "{stderr}");
    stderr
}

fn own(sandbox: &Sandbox) -> PathBuf {
    sandbox.config_home().join("scm-cli")
}

fn own_state(sandbox: &Sandbox) -> BTreeMap<PathBuf, (u32, i64, i64, Vec<u8>)> {
    let folder = own(sandbox);
    if folder.exists() {
        state(&folder)
    } else {
        BTreeMap::new()
    }
}

#[track_caller]
fn tenant(sandbox: &Sandbox, args: &[&str]) -> Value {
    let run = Runner::new(sandbox, SCM)
        .args(["tenant"])
        .args(args)
        .args(["--output", "json"])
        .run()
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(run.code(), Some(0), "{args:?}: {}", run.stderr_text());
    serde_json::from_slice(run.stdout()).unwrap_or(Value::Null)
}

fn add(sandbox: &Sandbox, name: &str, tsg_id: &str) {
    let run = done(
        Runner::new(sandbox, SCM)
            .args(["tenant", "add", name, "--tsg-id", tsg_id])
            .args(["--client-id", "own", "--client-secret-stdin"])
            .stdin("another-invented-value")
            .run(),
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
}

/// Name, TSG ID and whether it is selected, for each registered tenant.
fn registered(sandbox: &Sandbox) -> Vec<(String, String, bool)> {
    let listed = tenant(sandbox, &["list"]);
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let items = listed.as_array().into_iter().flatten();
    items
        .map(|item| {
            let selected = item["selected"] == true;
            (text(&item["name"]), text(&item["tsg_id"]), selected)
        })
        .collect()
}

fn entry(name: &str, tsg_id: &str, selected: bool) -> (String, String, bool) {
    (name.into(), tsg_id.into(), selected)
}

/// The action for each tenant, by its new name.
fn actions(data: &Value) -> Vec<(&str, &str)> {
    let items = data.as_array().into_iter().flatten();
    items
        .map(|item| {
            let text = |key: &str| item[key].as_str().unwrap_or_default();
            (text("name"), text("action"))
        })
        .collect()
}

#[test]
fn every_tenant_is_copied_and_the_old_folder_is_only_read() {
    let sandbox = Sandbox::new().unwrap();
    let old = Old::with(&sandbox, &[("prod", "200"), ("lab", "100")]);
    // Reading must be enough.
    for (path, mode) in [
        ("tenants/lab.toml", 0o400),
        ("tenants/prod.toml", 0o400),
        ("config.toml", 0o400),
        ("tenants", 0o500),
        ("", 0o500),
    ] {
        chmod(&old.0.join(path), mode);
    }
    let before = state(&old.0);

    let (data, stderr) = migrate(&sandbox, &[]);

    assert_eq!(state(&old.0), before);
    assert_eq!(
        data,
        json!([
            {"old_name": "lab", "name": "lab", "tsg_id": "100", "action": "copy",
             "selected": false, "not_copied": []},
            {"old_name": "prod", "name": "prod", "tsg_id": "200", "action": "copy",
             "selected": true, "not_copied": []},
        ])
    );
    assert!(stderr.contains("copied 2"), "{stderr}");
    assert!(stderr.contains("`scm doctor`"), "{stderr}");
    assert_eq!(
        registered(&sandbox),
        [entry("lab", "100", false), entry("prod", "200", true)]
    );
    let file = own(&sandbox).join("tenants/lab.toml");
    assert_eq!(fs::metadata(&file).unwrap().mode() & 0o7777, 0o600);
    let text = fs::read_to_string(&file).unwrap();
    let saved: toml::Table = text.parse().unwrap();
    assert_eq!(saved["client_secret"].as_str(), Some(SECRET));
    assert_eq!(saved["client_id"].as_str(), Some("svc@100"));
    let endpoints = saved["endpoints"].as_table();
    assert!(endpoints.is_some_and(toml::Table::is_empty), "{text}");
    chmod(&old.0, 0o700);
    chmod(&old.0.join("tenants"), 0o700);
}

#[test]
fn a_registered_tenant_is_skipped_unless_force_is_given() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", "1");
    Old::with(&sandbox, &[("prod", "200"), ("lab", "100")]);

    let (data, stderr) = migrate(&sandbox, &[]);
    assert_eq!(actions(&data), [("lab", "skip"), ("prod", "copy")]);
    assert!(stderr.contains("skipped lab"), "{stderr}");
    assert!(stderr.contains("`--force`"), "{stderr}");
    // One was selected already.
    assert_eq!(
        registered(&sandbox),
        [entry("lab", "1", true), entry("prod", "200", false)]
    );

    let (data, _) = migrate(&sandbox, &["--force"]);
    assert_eq!(actions(&data), [("lab", "replace"), ("prod", "replace")]);
    assert_eq!(
        registered(&sandbox),
        [entry("lab", "100", true), entry("prod", "200", false)]
    );
}

#[test]
fn a_second_run_changes_nothing_that_the_user_changed() {
    let sandbox = Sandbox::new().unwrap();
    Old::with(&sandbox, &[("lab", "100"), ("prod", "200")]);
    migrate(&sandbox, &[]);
    tenant(&sandbox, &["update", "lab", "--client-id", "changed"]);
    tenant(&sandbox, &["use", "prod"]);
    let before = own_state(&sandbox);

    let (data, stderr) = migrate(&sandbox, &[]);

    assert_eq!(actions(&data), [("lab", "skip"), ("prod", "skip")]);
    assert!(!stderr.contains("`scm doctor`"), "{stderr}");
    assert_eq!(own_state(&sandbox), before);
}

#[test]
fn a_dry_run_shows_the_same_and_changes_nothing() {
    let sandbox = Sandbox::new().unwrap();
    Old::with(&sandbox, &[("lab", "100"), ("Prod", "200")]);

    let (planned, stderr) = migrate(&sandbox, &["--dry-run"]);
    assert!(!own(&sandbox).exists(), "a dry run created the folder");
    assert!(stderr.contains("nothing was changed"), "{stderr}");
    assert!(stderr.contains("Prod -> prod"), "{stderr}");
    assert!(!stderr.contains("copied 2"), "{stderr}");
    assert!(!stderr.contains("`scm doctor`"), "{stderr}");

    let (done, _) = migrate(&sandbox, &[]);
    assert_eq!(planned, done);

    let before = own_state(&sandbox);
    let (planned, _) = migrate(&sandbox, &["--dry-run", "--force"]);
    assert_eq!(actions(&planned), [("prod", "replace"), ("lab", "replace")]);
    assert_eq!(own_state(&sandbox), before);
}

#[test]
fn a_run_that_was_interrupted_is_finished_by_the_next() {
    let sandbox = Sandbox::new().unwrap();
    Old::with(&sandbox, &[("lab", "100"), ("prod", "200")]);
    migrate(&sandbox, &[]);
    // What a program that is killed leaves: a part of the tenants, and no selection yet.
    fs::remove_file(own(&sandbox).join("tenants/prod.toml")).unwrap();
    fs::remove_file(own(&sandbox).join("selected-tenant")).unwrap();
    let unfinished = sandbox.write_config("tenants/.unfinished", SECRET).unwrap();

    let (data, _) = migrate(&sandbox, &[]);

    assert_eq!(actions(&data), [("lab", "skip"), ("prod", "copy")]);
    assert!(!unfinished.exists());
    let all = [entry("lab", "100", true), entry("prod", "200", false)];
    assert_eq!(registered(&sandbox), all);

    // Interrupted just before the selection.
    fs::remove_file(own(&sandbox).join("selected-tenant")).unwrap();
    migrate(&sandbox, &[]);
    assert_eq!(registered(&sandbox), all);
}

#[test]
fn the_old_selection_never_selects_another_tenant() {
    // A tenant of the user that only has the same name.
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", "1");
    fs::remove_file(own(&sandbox).join("selected-tenant")).unwrap();
    let old = Old::with(&sandbox, &[("lab", "100"), ("prod", "200")]);
    let (_, stderr) = migrate(&sandbox, &[]);
    assert!(stderr.contains("no tenant is selected"), "{stderr}");
    assert!(!stderr.contains("`scm doctor`"), "{stderr}");
    assert_eq!(
        registered(&sandbox),
        [entry("lab", "1", false), entry("prod", "200", false)]
    );

    // A selection that was left by a tenant whose file is gone.
    let sandbox2 = Sandbox::new().unwrap();
    sandbox2.write_config("selected-tenant", "prod\n").unwrap();
    old.index(None, &[("prod", "200")]);
    let from = old.0.to_str().unwrap();
    migrate(&sandbox2, &["--from", from]);
    assert_eq!(registered(&sandbox2), [entry("prod", "200", false)]);

    // The same while another tenant is registered. It selects nothing, so the old selection counts.
    let sandbox3 = Sandbox::new().unwrap();
    add(&sandbox3, "other", "1");
    sandbox3.write_config("selected-tenant", "gone\n").unwrap();
    old.index(Some("prod"), &[("prod", "200")]);
    migrate(&sandbox3, &["--from", from]);
    assert_eq!(
        registered(&sandbox3),
        [entry("other", "1", false), entry("prod", "200", true)]
    );
}

/// The way that the error for a refused tenant shows leads to another selection than in the old CLI.
#[test]
fn a_tenant_registered_by_hand_can_keep_the_selection_and_the_user_is_told() {
    let sandbox = Sandbox::new().unwrap();
    let old = Old::with(&sandbox, &[("prod", "200"), ("Lab-X", "100")]);
    old.tenant("Lab-X", "100", "dlpEndpoint = 5\n");
    let stderr = refused(&sandbox, &[]);
    assert!(stderr.contains("Lab-X -> lab-x: `dlpEndpoint`"), "{stderr}");
    assert!(stderr.contains("becomes the selected one"), "{stderr}");

    add(&sandbox, "lab-x", "100");
    for args in [&["--dry-run"][..], &[]] {
        let (_, stderr) = migrate(&sandbox, args);
        assert!(
            stderr.contains(
                "lab-x stays selected, not prod as in prisma-airs-cli; to change that, use \
                 `scm tenant use prod`\n"
            ),
            "{stderr}"
        );
    }
    assert_eq!(
        registered(&sandbox),
        [entry("lab-x", "100", true), entry("prod", "200", false)]
    );

    tenant(&sandbox, &["use", "prod"]);
    let (_, stderr) = migrate(&sandbox, &[]);
    assert!(!stderr.contains("stays selected"), "{stderr}");
}

#[test]
fn a_name_that_does_not_fit_is_changed_and_shown() {
    let sandbox = Sandbox::new().unwrap();
    Old::with(
        &sandbox,
        &[
            ("My  Lab!", "1"),
            ("PROD_eu-", "2"),
            ("fits-", "3"),
            ("é.Test", "4"),
        ],
    );
    let (data, stderr) = migrate(&sandbox, &[]);
    let items = data.as_array().unwrap().iter();
    let names: Vec<_> = items
        .map(|item| {
            (
                item["old_name"].as_str().unwrap(),
                item["name"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            ("My  Lab!", "my-lab"),
            ("PROD_eu-", "prod_eu"),
            ("fits-", "fits-"),
            ("é.Test", "test"),
        ]
    );
    for renamed in [
        "My  Lab! -> my-lab\n",
        "PROD_eu- -> prod_eu\n",
        "é.Test -> test\n",
    ] {
        assert!(stderr.contains(renamed), "{stderr}");
    }
    assert!(!stderr.contains("fits- ->"), "{stderr}");
    assert_eq!(registered(&sandbox)[0], entry("fits-", "3", false));
}

#[test]
fn names_that_cannot_be_kept_apart_or_made_valid_stop_everything() {
    let sandbox = Sandbox::new().unwrap();
    Old::with(
        &sandbox,
        &[
            ("Lab", "1"),
            ("lab", "2"),
            ("fine", "3"),
            ("123", "4"),
            ("CON", "5"),
        ],
    );
    for args in [&[][..], &["--force"], &["--dry-run"]] {
        let stderr = refused(&sandbox, args);
        for part in ["Lab, lab -> lab", "123", "CON", "nothing was copied"] {
            assert!(stderr.contains(part), "{part}: {stderr}");
        }
        assert!(!stderr.contains("fine"), "{stderr}");
    }
}

#[test]
fn a_setting_without_a_place_is_named_and_its_value_never_shown() {
    let sandbox = Sandbox::new().unwrap();
    let old = Old::with(&sandbox, &[("lab", "100"), ("plain", "200")]);
    old.tenant(
        "lab",
        "100",
        "airsApiKey = \"s3cret-key\"\nairsApiToken = \"s3cret-token\"\n\
         airsApiEndpoint = \"https://typed.example\"\nairsNumRetries = 3\n\
         gatewayInferenceEndpoint = \"https://typed.example/v1\"\n\
         gatewayInferenceApiKey = \"s3cret-inference\"\ngatewayInferenceModel = \"typed\"\n\
         gatewayEmbeddingModel = \"typed\"\nstrataRegion = \"typed\"\n\
         strataDefaultFolder = \"typed\"\nstrataBearerToken = \"s3cret-bearer\"\n\
         scanConcurrency = 7\ndefaultOutput = \"json\"\n\
         [mcp.connections.typed]\nurl = \"https://typed.example\"\n\
         [scanners.monitor]\napplicationId = \"typed\"\napiKey = \"s3cret-scanner\"\n",
    );
    let all = [
        "airsApiEndpoint",
        "airsApiKey",
        "airsApiToken",
        "airsNumRetries",
        "defaultOutput",
        "gatewayEmbeddingModel",
        "gatewayInferenceApiKey",
        "gatewayInferenceEndpoint",
        "gatewayInferenceModel",
        "mcp",
        "scanConcurrency",
        "scanners",
        "strataBearerToken",
        "strataDefaultFolder",
        "strataRegion",
    ];
    // Also when nothing is copied, because the old folder is then as easily deleted.
    for args in [&["--dry-run"][..], &[], &[]] {
        let (data, stderr) = migrate(&sandbox, args);
        assert_eq!(data[0]["not_copied"], json!(all));
        assert_eq!(data[1]["not_copied"], json!([]));
        assert!(stderr.contains("keep the old folder"), "{stderr}");
        assert!(!data.to_string().contains("typed"), "{data}");
        assert!(!stderr.contains("typed"), "{stderr}");
    }
    let run = migrating(&sandbox, &["--output", "table"]).run().unwrap();
    assert!(run.stdout_text().contains("airsApiKey"));
}

/// Every secret is known before the first message. The names here are the secrets themselves.
#[test]
fn a_secret_of_an_old_file_is_hidden_wherever_it_turns_up() {
    let sandbox = Sandbox::new().unwrap();
    let old = Old::with(
        &sandbox,
        &[
            ("s3cret-key", "1"),
            ("s3cret-scan", "2"),
            ("s3cret-mgmt", "3"),
        ],
    );
    old.tenant("s3cret-key", "1", "airsApiKey = \"s3cret-key\"\n");
    old.tenant(
        "s3cret-scan",
        "2",
        "[scanners.a]\napiToken = \"s3cret-scan\"\n[scanners.b]\napiKey = \"s3cret-mgmt\"\n",
    );
    let (data, _) = migrate(&sandbox, &["--dry-run"]);
    assert_eq!(data[0]["name"], "[redacted]");
    // A tenant that is refused, and before the files that hold the secrets are read.
    old.write("tenants/s3cret-key.toml", "not TOML");
    old.index(
        None,
        &[
            ("s3cret-key", "1"),
            ("s3cret-scan", "2"),
            ("s3cret-mgmt", "3"),
        ],
    );
    old.tenant("s3cret-mgmt", "3", "airsApiToken = \"s3cret-key\"\n");
    refused(&sandbox, &[]);
}

/// The MCP connections of a tenant, as prisma-airs-cli writes them. They are no reason to stop, and
/// what they share with the tenant itself is still shown.
#[test]
fn a_tenant_with_mcp_connections_is_copied_without_them() {
    let connections = "[mcp]\n[mcp.connections.first]\n\
         url = \"https://typed.example/ws/airs/mcp\"\nclientId = \"typed-client\"\n\
         serviceTenant = \"lab-typed\"\nexpectedTsg = \"1234567890\"\n\
         discoveryOrigins = [\"https://typed.example\", \"https://idp.typed.example\"]\n\
         role = \"ordinary\"\ncache = \"private\"\n\
         revision = \"00000000-0000-4000-8000-0000000typed\"\n";
    for (text, args) in [
        (connections, &["--dry-run"][..]),
        (connections, &[]),
        (connections, &["--debug"]),
        ("[mcp]\n", &[]),
        // Not what prisma-airs-cli writes, but nothing of it is copied.
        ("mcp = \"typed\"\n", &[]),
        ("[mcp]\ntyped = [1, { typed = true }]\n", &[]),
    ] {
        let sandbox = Sandbox::new().unwrap();
        let old = Old::with(&sandbox, &[("plain", "200"), ("lab", "1234567890")]);
        old.tenant("lab", "1234567890", text);
        let before = state(&old.0);

        let (data, stderr) = migrate(&sandbox, args);

        assert_eq!(actions(&data), [("lab", "copy"), ("plain", "copy")]);
        assert_eq!(data[0]["not_copied"], json!(["mcp"]));
        assert_eq!(data[0]["tsg_id"], "1234567890");
        assert_eq!(data[1]["not_copied"], json!([]));
        assert!(stderr.contains("keep the old folder"), "{stderr}");
        assert!(!data.to_string().contains("typed"), "{data}");
        assert!(!stderr.contains("typed"), "{stderr}");
        assert_eq!(state(&old.0), before);
        if args == ["--dry-run"] {
            continue;
        }
        let saved = fs::read_to_string(own(&sandbox).join("tenants/lab.toml")).unwrap();
        assert!(!saved.contains("typed") && !saved.contains("mcp"));
        let traces = sandbox.home().join(".local/state/scm-cli/traces");
        for trace in fs::read_dir(traces).into_iter().flatten() {
            let text = fs::read_to_string(trace.unwrap().path()).unwrap();
            assert!(!text.contains("typed"), "{text}");
        }
    }
}

/// prisma-airs-cli allows no secret among the MCP connections, but a file can be edited by hand. As
/// above, the name of a tenant is the secret itself, so that it would be shown.
#[test]
fn whatever_may_be_a_secret_in_mcp_connections_is_hidden() {
    for setting in [
        "url = \"https://user:s3cret-value@mcp.example/mcp\"",
        "url = \"https://s3cret-value:x-oauth@mcp.example/mcp\"",
        "url = \"https://s3cret-value@mcp.example/mcp\"",
        "url = \"https://user:s3cret%2Dvalue@mcp.example/mcp\"",
        "url = \"user:s3cret-value@mcp.example/mcp\"",
        "url = \"https://mcp.example/mcp?a=b&sig=s3cret-value\"",
        "url = \"https://mcp.example/mcp?mail=a@b.example&sig=s3cret-value#end\"",
        "url = \"https://mcp.example/mcp?s3cret-value\"",
        "url = \"https://mcp.example/mcp#access_token=s3cret-value\"",
        "discoveryOrigins = [\"https://a.example\", \"https://user:s3cret-value@b.example\"]",
        "revision = \"https://user:s3cret-value@mcp.example\"",
        "clientSecret = \"s3cret-value\"",
        // Nobody knows what these are.
        "credential = \"s3cret-value\"",
        "headers = { Authorization = \"Bearer s3cret-value\" }",
        "extra = [[\"s3cret-value\"]]",
        // The secret is only a part of the text.
        "headers = { Authorization = \"Bearer\\ts3cret-value\" }",
        "headers = [\"Authorization: Bearer s3cret-value\"]",
        "headers = [\"Authorization:s3cret-value\"]",
        "headers = { X = \"Custom realm s3cret-value\" }",
        "headers = { Cookie = \"a=b; session=s3cret-value; path=/\" }",
        "url = \"https://mcp.example/mcp?auth=Bearer%20s3cret-value\"",
        "url = \"https://mcp.example/mcp?a=b;sig=s3cret-value\"",
        "url = \"https://mcp.example/mcp?next=https://user:s3cret-value@b.example/\"",
        // Public only directly in a connection.
        "headers = { role = \"s3cret-value\" }",
    ] {
        let sandbox = Sandbox::new().unwrap();
        let old = Old::with(&sandbox, &[("lab", "100"), ("s3cret-value", "200")]);
        old.tenant("lab", "100", &format!("[mcp.connections.a]\n{setting}\n"));
        old.write("tenants/x-s3cret-value.toml", "");

        for args in [&["--dry-run"][..], &["--debug"], &["--force"]] {
            let (data, _) = migrate(&sandbox, args);
            assert_eq!(data[0]["not_copied"], json!(["mcp"]), "{setting}");
            assert_eq!(data[1]["name"], "[redacted]", "{setting}");
        }
        let traces = sandbox.home().join(".local/state/scm-cli/traces");
        let trace = fs::read_dir(traces).unwrap().next().unwrap().unwrap();
        let text = fs::read_to_string(trace.path()).unwrap();
        assert!(!text.contains("s3cret"), "{setting}: {text}");

        // Also if another tenant is refused.
        old.tenant("s3cret-value", "200", "typed = 1\n");
        let stderr = refused(&sandbox, &["--force"]);
        assert!(stderr.contains("[redacted]: has a setting"), "{stderr}");
    }
}

/// The client ID of a service account has an `@`, but is no address with a user name in it.
#[test]
fn a_public_setting_of_an_mcp_connection_hides_nothing() {
    let sandbox = Sandbox::new().unwrap();
    let old = Old::with(&sandbox, &[("lab", "100"), ("typed-name", "200")]);
    let setting = "clientId = \"typed-name@100.iam.example\"";
    old.tenant("lab", "100", &format!("[mcp.connections.a]\n{setting}\n"));
    let (data, _) = migrate(&sandbox, &["--dry-run"]);
    assert_eq!(data[1]["name"], "typed-name");
}

/// The same in an address outside the MCP connections.
#[test]
fn credentials_in_an_old_endpoint_are_hidden() {
    let sandbox = Sandbox::new().unwrap();
    let old = Old::with(&sandbox, &[("lab", "100"), ("s3cret-value", "200")]);
    let setting = "airsApiEndpoint = \"https://user:s3cret-value@typed.example\"\n";
    old.tenant("lab", "100", setting);
    let (data, _) = migrate(&sandbox, &["--dry-run"]);
    assert_eq!(data[1]["name"], "[redacted]");
}

#[test]
fn a_debug_trace_has_nothing_of_the_old_files() {
    let sandbox = Sandbox::new().unwrap();
    let old = Old::with(&sandbox, &[("lab", "100")]);
    old.tenant("lab", "100", "airsApiKey = \"s3cret-key\"\n");
    let run = migrating(&sandbox, &["--debug"]).run().unwrap();
    assert_eq!(run.code(), Some(0));
    let traces = sandbox.home().join(".local/state/scm-cli/traces");
    let trace = fs::read_dir(traces).unwrap().next().unwrap().unwrap();
    let text = fs::read_to_string(trace.path()).unwrap();
    assert!(text.contains("scm workflows migrate-to-scm-cli"), "{text}");
    assert!(!text.contains("s3cret") && !text.contains("svc@"), "{text}");
}

#[test]
fn an_endpoint_is_copied_only_where_it_means_the_same() {
    let lines = |base: &str, settings: &[(&str, &str)]| {
        let lines = settings.iter();
        lines
            .map(|(key, path)| format!("{key} = \"{base}{path}\"\n"))
            .collect::<String>()
    };
    let custom = "https://proxy.example/base";
    let default = json!({});
    for (what, text, expected) in [
        ("the old defaults", lines(APPS, &ON_APPS), default.clone()),
        (
            "the defaults of the other hosts",
            "strataEndpoint = \"https://api.strata.paloaltonetworks.com/\"\n\
             workspaceServiceEndpoint = \"https://api.sase.paloaltonetworks.com/airs/workspace/v1\"\n\
             iamEndpoint = \"https://api.sase.paloaltonetworks.com/iam/v1\"\n\
             dlpEndpoint = \"https://api.dlp.paloaltonetworks.com\"\n\
             mgmtTokenEndpoint = \"https://auth.apps.paloaltonetworks.com/oauth2/access_token\"\n"
                .into(),
            default.clone(),
        ),
        (
            "the old default of IAM, which is on another host than ours",
            lines(APPS, &[("iamEndpoint", "/iam/v1")]),
            default,
        ),
        (
            "every service of apps on one other host",
            lines(custom, &ON_APPS),
            json!({"apps": custom}),
        ),
        (
            "a slash at the end",
            lines(custom, &ON_APPS).replace("/aisec\"", "/aisec/\""),
            json!({"apps": custom}),
        ),
        (
            "one token URL, which the old CLI then uses for everything",
            lines(custom, &[("mgmtTokenEndpoint", "/token")]),
            json!({"token": format!("{custom}/token")}),
        ),
        (
            "the other hosts",
            lines(
                custom,
                &[
                    ("strataEndpoint", ""),
                    ("workspaceServiceEndpoint", "/airs/workspace/v1"),
                    ("iamEndpoint", "/iam/v1"),
                    ("dlpEndpoint", "/dlp"),
                    ("mgmtTokenEndpoint", "/token"),
                    ("strataTokenEndpoint", "/token"),
                ],
            ),
            json!({
                "token": format!("{custom}/token"),
                "sase": custom,
                "strata": custom,
                "dlp": format!("{custom}/dlp"),
            }),
        ),
    ] {
        let sandbox = Sandbox::new().unwrap();
        let old = Old::with(&sandbox, &[("lab", "100")]);
        old.tenant("lab", "100", &text);
        migrate(&sandbox, &[]);
        let saved = fs::read_to_string(own(&sandbox).join("tenants/lab.toml")).unwrap();
        let saved: toml::Table = saved.parse().unwrap();
        let endpoints = saved.get("endpoints").and_then(toml::Value::as_table);
        let endpoints: BTreeMap<_, _> = endpoints
            .into_iter()
            .flatten()
            .map(|(key, url)| (key.as_str(), url.as_str().unwrap()))
            .collect();
        assert_eq!(json!(endpoints), expected, "{what}");
    }

    for (text, reasons) in [
        // The rest of `apps` stays where it was.
        (
            lines(custom, &ON_APPS[..1]),
            &["`apps`", "`mgmtEndpoint`"][..],
        ),
        (
            lines(custom, &ON_APPS[..10]),
            &["`apps`", "`modelSecDataEndpoint`"],
        ),
        (
            lines(custom, &[("gatewayDataEndpoint", "/other")]),
            &["`gatewayDataEndpoint`", "`/ai_gw/v2`"],
        ),
        (
            "iamEndpoint = \"https://iam/v1\"\n".into(),
            &["`iamEndpoint`"],
        ),
        // The rest of `sase` stays where it was.
        (
            lines(custom, &[("iamEndpoint", "/iam/v1")]),
            &["`sase`", "`iamEndpoint`"],
        ),
        (
            lines(custom, &[("strataEndpoint", "")]),
            &["`sase`", "`strataEndpoint`"],
        ),
        (
            lines(
                custom,
                &[
                    ("mgmtTokenEndpoint", "/token"),
                    ("strataTokenEndpoint", "/x"),
                ],
            ),
            &["`token`", "`strataTokenEndpoint`"],
        ),
        (
            lines(custom, &[("strataTokenEndpoint", "/token")]),
            &["`token`", "`strataTokenEndpoint`"],
        ),
        (
            "dlpEndpoint = \"http://proxy.example\"\n".into(),
            &["`dlpEndpoint`", "https"],
        ),
        ("dlpEndpoint = 5\n".into(), &["`dlpEndpoint`", "string"]),
    ] {
        let sandbox = Sandbox::new().unwrap();
        let old = Old::with(&sandbox, &[("lab", "100")]);
        old.tenant("lab", "100", &text);
        let stderr = refused(&sandbox, &[]);
        for reason in reasons {
            assert!(stderr.contains(reason), "{reason}: {stderr}");
        }
        assert!(!stderr.contains("proxy.example"), "{stderr}");
    }
}

#[test]
fn one_refused_tenant_stops_the_copy_until_it_is_registered_by_hand() {
    let sandbox = Sandbox::new().unwrap();
    let old = Old::with(&sandbox, &[("good", "1"), ("odd", "2"), ("poor", "3")]);
    old.write(
        "tenants/odd.toml",
        "mgmtTsgId = \"2\"\nairsApiKey = \"s3cret-key\"\n",
    );
    old.write("tenants/poor.toml", "not TOML s3cret");
    for args in [&[][..], &["--dry-run"], &["--force"]] {
        let stderr = refused(&sandbox, args);
        for part in [
            "odd: `mgmtClientSecret` is missing",
            "poor: is not valid TOML on line 1",
            "nothing was copied",
            "`scm tenant add`",
        ] {
            assert!(stderr.contains(part), "{part}: {stderr}");
        }
        assert!(!stderr.contains("good"), "{stderr}");
    }

    add(&sandbox, "odd", "2");
    add(&sandbox, "poor", "3");
    let (data, _) = migrate(&sandbox, &[]);
    let expected = [("good", "copy"), ("odd", "skip"), ("poor", "skip")];
    assert_eq!(actions(&data), expected);
    assert_eq!(data[1]["not_copied"], json!(["airsApiKey"]));
    // Its settings cannot be read, which is not the same as having none.
    assert_eq!(data[2]["not_copied"], Value::Null);
}

#[test]
fn a_tenant_that_scm_would_not_take_is_refused() {
    let without = |key: &str| {
        let lines = credentials("100");
        let lines = lines.lines().filter(|line| !line.starts_with(key));
        lines.map(|line| format!("{line}\n")).collect::<String>()
    };
    for (text, reason) in [
        (credentials("100") + "typed = 1\n", "does not know"),
        (credentials("999"), "`mgmtTsgId`"),
        (without("mgmtTsgId"), "`mgmtTsgId` is missing"),
        (without("mgmtClientId"), "`mgmtClientId` is missing"),
        (
            without("mgmtClientId") + "mgmtClientId = \" typed \"\n",
            "`mgmtClientId` must be",
        ),
        (
            without("mgmtClientSecret") + "mgmtClientSecret = \"abc\"\n",
            "fewer than 4",
        ),
        (
            without("mgmtClientSecret") + "mgmtClientSecret = \"s3cret\\nline\"\n",
            "control character",
        ),
        (
            without("mgmtClientSecret") + "mgmtClientSecret = 12345678\n",
            "`mgmtClientSecret` must be a string",
        ),
    ] {
        let sandbox = Sandbox::new().unwrap();
        let old = Old::with(&sandbox, &[("lab", "100")]);
        old.write("tenants/lab.toml", &text);
        let stderr = refused(&sandbox, &[]);
        assert!(stderr.contains(reason), "{reason}: {stderr}");
        assert!(!stderr.contains("typed"), "{stderr}");
    }
}

#[test]
fn an_unsafe_old_file_or_folder_is_refused() {
    type Break = fn(&Path);
    let cases: &[(Break, &[&str])] = &[
        (
            |old| chmod(&old.join("tenants/lab.toml"), 0o640),
            &["lab.toml", "0600"],
        ),
        (
            |old| chmod(&old.join("config.toml"), 0o604),
            &["config.toml", "0600"],
        ),
        (
            |old| chmod(&old.join("tenants"), 0o770),
            &["tenants", "writable"],
        ),
        (|old| chmod(old, 0o702), &["airs-cli", "writable"]),
        (
            |old| {
                fs::rename(old.join("tenants/lab.toml"), old.join("real")).unwrap();
                symlink(old.join("real"), old.join("tenants/lab.toml")).unwrap();
            },
            &["lab.toml", "symbolic link"],
        ),
        (
            |old| {
                fs::rename(old.join("tenants"), old.join("real")).unwrap();
                symlink(old.join("real"), old.join("tenants")).unwrap();
            },
            &["tenants", "symbolic link"],
        ),
        (
            |old| {
                let file = fs::File::options()
                    .append(true)
                    .open(old.join("tenants/lab.toml"));
                file.unwrap().set_len(1024 * 1024 + 1).unwrap();
            },
            &["lab.toml", "too large"],
        ),
        (
            |old| fs::remove_file(old.join("tenants/lab.toml")).unwrap(),
            &["lab", "missing"],
        ),
    ];
    for (break_it, reasons) in cases {
        let sandbox = Sandbox::new().unwrap();
        let old = Old::with(&sandbox, &[("lab", "100")]);
        break_it(&old.0);
        let before = state(&old.0);
        let stderr = refused(&sandbox, &[]);
        for reason in *reasons {
            assert!(stderr.contains(reason), "{reason}: {stderr}");
        }
        assert_eq!(state(&old.0), before);
    }
}

#[test]
fn an_old_folder_of_someone_else_is_refused() {
    let sandbox = Sandbox::new().unwrap();
    let owner = |path: &Path| fs::metadata(path).unwrap().uid();
    if owner(Path::new("/usr")) == owner(sandbox.home()) {
        // Run as root, there is no folder of someone else to try.
        return;
    }
    let stderr = refused(&sandbox, &["--from", "/usr"]);
    assert!(stderr.contains("must belong to you"), "{stderr}");
}

/// The old CLI accepts a folder that others may read, because its files are closed.
#[test]
fn an_old_folder_that_others_may_only_read_is_accepted() {
    let sandbox = Sandbox::new().unwrap();
    let old = Old::with(&sandbox, &[("lab", "100")]);
    chmod(&old.0, 0o755);
    chmod(&old.0.join("tenants"), 0o755);
    migrate(&sandbox, &[]);
    assert_eq!(registered(&sandbox).len(), 1);
}

#[test]
fn from_names_another_folder_and_errors_do_not_repeat_it() {
    let sandbox = Sandbox::new().unwrap();
    let real = Old::at(sandbox.home().join("typed"));
    real.index(None, &[("lab", "100")]);
    real.tenant("lab", "100", "");
    // Relative, and through a link to the folder itself.
    symlink(&real.0, sandbox.home().join("link")).unwrap();
    for from in ["typed", "link"] {
        let (data, _) = migrate(&sandbox, &["--from", from, "--dry-run"]);
        assert_eq!(actions(&data), [("lab", "copy")]);
    }

    chmod(&real.0.join("tenants/lab.toml"), 0o644);
    fs::create_dir(sandbox.home().join("typed-empty")).unwrap();
    for (from, reason) in [
        ("typed", "tenants/lab.toml"),
        ("typed/config.toml", "ot a directory"),
        ("typed-empty", "`config.toml`"),
        ("typed-nowhere", "there is no folder"),
    ] {
        let stderr = refused(&sandbox, &["--from", from]);
        assert!(stderr.contains(reason), "{reason}: {stderr}");
        assert!(!stderr.contains("typed"), "{stderr}");
    }
}

#[test]
fn the_folder_of_scm_is_not_an_old_one() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", "1");
    let folder = own(&sandbox);
    // Even if it looks like one.
    sandbox
        .write_config("config.toml", "version = 1\n")
        .unwrap();
    sandbox
        .write_config("tenants/config.toml", "version = 1\n")
        .unwrap();
    symlink(&folder, sandbox.home().join("link")).unwrap();
    let tenants = folder.join("tenants");
    for from in [folder.to_str().unwrap(), "link", tenants.to_str().unwrap()] {
        let stderr = refused(&sandbox, &["--from", from, "--force"]);
        assert!(stderr.contains("scm's own folder"), "{stderr}");
    }

    // The new folder would be made inside the old one.
    let sandbox = Sandbox::new().unwrap();
    let old = Old::at(sandbox.config_home().to_owned());
    let stderr = refused(&sandbox, &["--from", old.0.to_str().unwrap()]);
    assert!(stderr.contains("scm's own folder"), "{stderr}");
}

#[test]
fn without_an_old_folder_the_error_names_where_it_looked() {
    let sandbox = Sandbox::new().unwrap();
    let stderr = refused(&sandbox, &[]);
    let place = sandbox.config_home().join("airs-cli");
    assert!(stderr.contains(place.to_str().unwrap()), "{stderr}");
    assert!(stderr.contains("`--from`"), "{stderr}");
}

#[test]
fn an_old_list_of_tenants_that_cannot_be_trusted_is_refused() {
    let tenant = "[tenants.lab]\ntsg_id = \"100\"\n";
    for (text, reason) in [
        (format!("version = 2\n{tenant}"), "`version`"),
        (tenant.to_owned(), "`version`"),
        ("version = 1\ntyped = 2\n".into(), "does not know"),
        ("version = 1\nactive = \"typed\"\n".into(), "`active`"),
        ("version = 1\ntenants = 5\n".into(), "`tenants`"),
        (
            "version = 1\n[tenants.\"../typed\"]\ntsg_id = \"1\"\n".into(),
            "`/`",
        ),
        ("version = 1\n[tenants.lab]\n".into(), "`tsg_id`"),
        (format!("version = 1\n{tenant}typed = 1\n"), "does not know"),
        ("version = 1\ntyped".into(), "line 2"),
    ] {
        let sandbox = Sandbox::new().unwrap();
        let old = Old::with(&sandbox, &[("lab", "100")]);
        old.write("config.toml", &text);
        let stderr = refused(&sandbox, &[]);
        assert!(stderr.contains(reason), "{reason}: {stderr}");
        assert!(!stderr.contains("typed"), "{stderr}");
    }
}

#[test]
fn an_empty_list_copies_nothing_and_files_outside_it_are_named() {
    let sandbox = Sandbox::new().unwrap();
    let old = Old::new(&sandbox);
    old.tenant("forgotten", "1", "");
    old.tenant(".backup", "1", "");
    let (data, stderr) = migrate(&sandbox, &[]);
    assert_eq!(data, json!([]));
    assert!(stderr.contains("forgotten.toml"), "{stderr}");
    assert!(!stderr.contains("backup"), "{stderr}");
    assert!(!own(&sandbox).exists());
}

#[test]
fn a_failed_write_says_what_was_copied() {
    let sandbox = Sandbox::new().unwrap();
    Old::with(&sandbox, &[("a", "1"), ("b", "2")]);
    // A folder with the name of the file is not a registered tenant's file, but cannot be replaced.
    let blocked = own(&sandbox).join("tenants/b.toml");
    fs::create_dir_all(&blocked).unwrap();
    chmod(&own(&sandbox), 0o700);
    chmod(&own(&sandbox).join("tenants"), 0o700);
    let stderr = failing(&sandbox, &["--force"], 1);
    assert!(stderr.contains("copied before that: a"), "{stderr}");
    assert!(own(&sandbox).join("tenants/a.toml").exists());
    assert!(!own(&sandbox).join("tenants/.unfinished").exists());
}

#[test]
fn the_tenant_flag_is_refused() {
    let sandbox = Sandbox::new().unwrap();
    Old::with(&sandbox, &[("lab", "100")]);
    let stderr = failing(&sandbox, &["--tenant", "typed"], 2);
    assert!(stderr.contains("`--tenant`"), "{stderr}");
    assert!(!stderr.contains("typed"), "{stderr}");
}

#[test]
fn airs_runs_the_same_workflow() {
    let sandbox = Sandbox::new().unwrap();
    Old::with(&sandbox, &[("lab", "100")]);
    let run = migrating(&sandbox, &[]).through_airs_link().run().unwrap();
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(registered(&sandbox), [entry("lab", "100", true)]);
}
