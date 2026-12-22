//! Reads the tenants of prisma-airs-cli from its folder (DESIGN section 6). Only the workflow that
//! copies them does. Nothing here writes, locks or creates anything.
//!
//! The format is the one its documentation describes: `config.toml` lists the tenants with their TSG
//! IDs and names the selected one, and `tenants/<name>.toml` holds the settings of each.

use std::collections::BTreeMap;
use std::io;
use std::path::{Component, Path};

use toml::{Table, Value};

use super::file::{checked, known, string, table};
use super::store::Store;
use super::{EndpointKey, Name, Service, Tenant, Url, client_id, client_secret, endpoint, tsg_id};
use crate::error::Error;
use crate::private::{Folder, at};
use crate::redact;
use crate::secret::Secret;

const INDEX: &str = "config.toml";
const TENANTS: &str = "tenants";

/// The old CLI refuses larger files.
const LONGEST_FILE: u64 = 1024 * 1024;

const TSG_ID: &str = "mgmtTsgId";
const CLIENT_ID: &str = "mgmtClientId";
const CLIENT_SECRET: &str = "mgmtClientSecret";

/// Settings that are not copied. `scm` has a place for some of them, but the workflow does not fill it yet.
const NOT_COPIED: [&str; 15] = [
    "airsApiEndpoint",
    "airsApiKey",
    "airsApiToken",
    "airsNumRetries",
    "defaultOutput",
    "gatewayEmbeddingModel",
    "gatewayInferenceApiKey",
    "gatewayInferenceEndpoint",
    "gatewayInferenceModel",
    MCP,
    "scanConcurrency",
    "scanners",
    "strataBearerToken",
    "strataDefaultFolder",
    "strataRegion",
];

/// The connections of the tenant to the MCP service.
const MCP: &str = "mcp";

/// How deep the settings of a connection are, as in `mcp.connections.<name>.url`.
const MCP_DEPTH: usize = 3;

/// The addresses directly in an MCP connection.
const MCP_ADDRESSES: [&str; 2] = ["url", "discoveryOrigins"];

/// What else is directly in an MCP connection. The old CLI shows all of it.
const MCP_PUBLIC: [&str; 6] = [
    "cache",
    "clientId",
    "expectedTsg",
    "revision",
    "role",
    "serviceTenant",
];

/// The old endpoints that one endpoint of ours stands for: each is ours followed by a path. For
/// those that are not set, the old CLI uses the default host and that path.
const ENDPOINTS: [(Service, &[(&str, &str)]); 5] = [
    // The token URLs are whole ones.
    (
        Service::Token,
        &[("mgmtTokenEndpoint", ""), (STRATA_TOKEN, "")],
    ),
    (
        Service::Apps,
        &[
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
        ],
    ),
    (
        Service::Sase,
        &[
            ("workspaceServiceEndpoint", "/airs/workspace/v1"),
            (IAM, "/iam/v1"),
            (STRATA, ""),
        ],
    ),
    (Service::Strata, &[(STRATA, "")]),
    (Service::Dlp, &[("dlpEndpoint", "")]),
];

/// By default the old CLI reaches IAM on the host of `apps`, which serves the same as that of `sase`.
const IAM: &str = "iamEndpoint";

/// Once set, the old CLI uses it for Prisma Access Browser and remote networks too, whose default is
/// the SASE host.
const STRATA: &str = "strataEndpoint";

/// Unless set, it is the same as `mgmtTokenEndpoint`.
const STRATA_TOKEN: &str = "strataTokenEndpoint";

/// What the folder of prisma-airs-cli holds.
pub(super) struct Old {
    /// Sorted by their old names.
    pub(super) tenants: Vec<OldTenant>,
    /// The new name of the tenant that is selected there.
    pub(super) selected: Option<Name>,
    /// Files that look like tenants but that the old CLI does not list, so it ignores them.
    pub(super) unlisted: Vec<String>,
}

pub(super) struct OldTenant {
    pub(super) old_name: String,
    pub(super) name: Name,
    pub(super) tsg_id: String,
    /// The settings that are not copied, or nothing if the file cannot be read.
    pub(super) not_copied: Option<Vec<&'static str>>,
    /// The tenant as `scm` saves it, or why it cannot.
    pub(super) tenant: Result<Tenant, String>,
}

/// Reads everything in `folder`, which messages call `shown`. From then on, all secrets in it are
/// hidden, those that are not copied included. Fails if the tenants cannot all have a name of their
/// own.
pub(super) fn read(store: &Store, folder: &Path, shown: &Path) -> Result<Old, Error> {
    let opened = Folder::open_other(folder, shown).map_err(unreadable)?;
    let opened = opened.ok_or_else(|| {
        Error::Operational(format!(
            "there is no folder of prisma-airs-cli at {}; name it with `--from`",
            shown.display()
        ))
    })?;
    if is_ours(&store.folder(), folder).map_err(|error| unreadable(at(shown, error)))? {
        return Err(Error::Operational(
            "scm's own folder cannot be, hold or be inside the folder of prisma-airs-cli".into(),
        ));
    }
    let index = opened.read(INDEX, LONGEST_FILE).map_err(unreadable)?;
    let index = index.ok_or_else(|| {
        let problem = format!("has no `{INDEX}`, so it is not a folder of prisma-airs-cli");
        unreadable(at(shown, problem))
    })?;
    let (listed, selected) = read_index(&index)
        .map_err(|problem| unreadable(at(&opened.path().join(INDEX), problem)))?;

    let files = opened.other_inner(TENANTS).map_err(unreadable)?;
    // All of them before anything else, so that every secret is hidden from the first message on.
    let settings: Vec<_> = listed
        .iter()
        .map(|(name, _)| read_settings(files.as_ref(), name))
        .collect();
    let names = new_names(&listed)?;
    let selected = listed
        .iter()
        .zip(&names)
        .find(|((old, _), _)| Some(old) == selected.as_ref())
        .map(|(_, name)| name.clone());

    let mut unlisted = match &files {
        Some(files) => files.names().map_err(unreadable)?,
        None => Vec::new(),
    };
    unlisted.retain(|file| {
        let name = file.strip_suffix(".toml");
        !file.starts_with('.')
            && name.is_some_and(|name| listed.iter().all(|(listed, _)| listed != name))
    });
    unlisted.sort();

    let tenants = listed.into_iter().zip(names).zip(settings);
    let tenants = tenants.map(|(((old_name, tsg_id), name), settings)| OldTenant {
        not_copied: settings.as_ref().ok().map(|settings| {
            let keys = NOT_COPIED.into_iter();
            keys.filter(|key| settings.contains_key(*key)).collect()
        }),
        tenant: settings.and_then(|settings| convert(&name, &tsg_id, &settings)),
        old_name,
        name,
        tsg_id,
    });
    Ok(Old {
        tenants: tenants.collect(),
        selected,
        unlisted,
    })
}

/// Whether `folder` is `ours`, inside it, or around it. Copying would then write into the folder that
/// is only to be read. Fails if that cannot be told.
fn is_ours(ours: &Path, folder: &Path) -> io::Result<bool> {
    let folder = folder.canonicalize()?;
    let inside = ours
        .canonicalize()
        .is_ok_and(|ours| folder.starts_with(ours));
    // It may not exist yet, but the place for it does.
    let place = ours
        .ancestors()
        .find_map(|place| Some((place, place.canonicalize().ok()?)));
    let Some((place, resolved)) = place else {
        return Ok(inside);
    };
    let missing = ours.strip_prefix(place).unwrap_or(ours);
    if missing
        .components()
        .any(|part| part == Component::ParentDir)
    {
        // Once the missing folders are made, it may lead anywhere.
        return Err(io::Error::other(
            "scm's own folder could be inside it, because `XDG_CONFIG_HOME` or `HOME` has a `..` \
             after a folder that does not exist",
        ));
    }
    Ok(inside || resolved.starts_with(folder))
}

/// The names of the tenants with their TSG IDs, and the name of the selected one.
type Index = (Vec<(String, String)>, Option<String>);

fn read_index(contents: &[u8]) -> Result<Index, String> {
    let index = table(contents)?;
    if index.get("version") != Some(&Value::Integer(1)) {
        return Err("`version` must be 1, the only one that scm knows".into());
    }
    known(&index, "", &["version", "active", "tenants"])?;
    let mut tenants = Vec::new();
    match index.get("tenants") {
        None => {}
        Some(Value::Table(listed)) => {
            for (name, tenant) in listed {
                // The name is the name of a file in the folder, never a path to another.
                if name.is_empty() || name.contains(['/', '\0']) {
                    return Err("the name of a tenant is empty or has a `/` in it".into());
                }
                let Value::Table(tenant) = tenant else {
                    return Err("each tenant in `tenants` must be a table".into());
                };
                known(tenant, "tenants.<name>.", &["tsg_id"])?;
                tenants.push((name.clone(), string(tenant, "tsg_id")?.to_owned()));
            }
        }
        Some(_) => return Err("`tenants` must be a table".into()),
    }
    let selected = match index.get("active") {
        None => None,
        Some(_) => Some(string(&index, "active")?.to_owned()),
    };
    if let Some(selected) = &selected
        && tenants.iter().all(|(name, _)| name != selected)
    {
        return Err("`active` is not one of the tenants in it".into());
    }
    Ok((tenants, selected))
}

fn read_settings(files: Option<&Folder>, name: &str) -> Result<Table, String> {
    let read = files.map(|files| files.read(&format!("{name}.toml"), LONGEST_FILE));
    let contents = match read {
        Some(Err(error)) => return Err(error.to_string()),
        None | Some(Ok(None)) => return Err("its file is missing".into()),
        Some(Ok(Some(contents))) => contents,
    };
    let settings = table(&contents)?;
    for (key, value) in &settings {
        if key == MCP {
            hide_in_mcp(key, value, 0);
        } else {
            hide_secrets(key, value);
        }
    }
    Ok(settings)
}

/// Hides every text whose key says that it is a secret, at any depth and in settings that nobody
/// knows too, and the credentials in every address.
fn hide_secrets(key: &str, value: &Value) {
    match value {
        Value::Table(table) => table
            .iter()
            .for_each(|(key, value)| hide_secrets(key, value)),
        Value::Array(values) => values.iter().for_each(|value| hide_secrets(key, value)),
        Value::String(text) => {
            if text.contains("://") {
                redact::learn_address(text);
            }
            let key = key.to_ascii_lowercase();
            if ["key", "secret", "token", "password"]
                .iter()
                .any(|end| key.ends_with(end))
            {
                // One that is too short to hide is refused if it would be copied, and is never
                // printed.
                let _ = redact::learn(text);
            }
        }
        _ => {}
    }
}

/// The MCP connections should have no secret, so this hides every text that is not a known public
/// setting, its longer words too, and the credentials in every address. Numbers, the names of
/// settings and the path of an address stay.
fn hide_in_mcp(key: &str, value: &Value, depth: usize) {
    match value {
        Value::Table(table) => table
            .iter()
            .for_each(|(key, value)| hide_in_mcp(key, value, depth + 1)),
        Value::Array(values) => values
            .iter()
            .for_each(|value| hide_in_mcp(key, value, depth)),
        Value::String(text) => {
            let is_address = depth == MCP_DEPTH && MCP_ADDRESSES.contains(&key);
            let is_public = depth == MCP_DEPTH && MCP_PUBLIC.contains(&key);
            if is_address || text.contains("://") {
                redact::learn_address(text);
            }
            if !is_address && !is_public {
                let _ = redact::learn(text);
                redact::learn_words(text);
                // As in `Bearer <token>`, where the token may be a short one.
                if let Some((_, rest)) = text.split_once(char::is_whitespace) {
                    let _ = redact::learn(rest);
                }
            }
        }
        _ => {}
    }
}

/// A name for each tenant that fits our rule. Names the tenants for which there is none, or that would
/// get the same one.
fn new_names(listed: &[(String, String)]) -> Result<Vec<Name>, Error> {
    let mut names = Vec::new();
    let mut by_name: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    let mut problems = Vec::new();
    for (old, _) in listed {
        let new = Name::new(old).map_or_else(|| simplify(old), |name| name.0);
        match Name::new(&new) {
            Some(name) => names.push(name),
            None => problems.push(format!("{old} cannot be made a valid name")),
        }
        by_name.entry(new).or_default().push(old);
    }
    let clashes = by_name.iter().filter(|(_, old)| old.len() > 1);
    problems.extend(clashes.map(|(new, old)| format!("{} -> {new} is one name", old.join(", "))));
    if problems.is_empty() {
        return Ok(names);
    }
    Err(Error::Operational(format!(
        "nothing was copied, because not every tenant can have a name of its own: {}; a name has {}",
        problems.join("; "),
        Name::RULE
    )))
}

/// Lower case, with one `-` for each run of characters that a name cannot have, and none at the ends.
fn simplify(old: &str) -> String {
    let mut new = String::new();
    let mut in_run = false;
    for c in old.chars().map(|c| c.to_ascii_lowercase()) {
        let fits = c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c);
        if fits {
            new.push(c);
        } else if !in_run {
            new.push('-');
        }
        in_run = !fits;
    }
    new.trim_matches('-').to_owned()
}

fn convert(name: &Name, listed_tsg_id: &str, settings: &Table) -> Result<Tenant, String> {
    let endpoints = ENDPOINTS.iter().flat_map(|(_, old)| old.iter());
    let mut keys = vec![TSG_ID, CLIENT_ID, CLIENT_SECRET];
    keys.extend(endpoints.map(|(key, _)| *key));
    keys.extend(NOT_COPIED);
    if !settings.keys().all(|key| keys.contains(&key.as_str())) {
        return Err("has a setting that scm does not know".into());
    }
    let secret = Secret::new(string(settings, CLIENT_SECRET)?)
        .map_err(|error| format!("`{CLIENT_SECRET}` is not valid: {error}"))?;
    let tsg_id = checked(TSG_ID, tsg_id(string(settings, TSG_ID)?))?;
    if tsg_id != listed_tsg_id {
        return Err(format!("`{TSG_ID}` is not the one in `{INDEX}`"));
    }
    let mut endpoints = BTreeMap::new();
    for (service, old) in ENDPOINTS {
        if let Some(url) = common_endpoint(service, old, settings)? {
            endpoints.insert(EndpointKey::Service(service), url);
        }
    }
    Ok(Tenant {
        name: name.clone(),
        tsg_id,
        client_id: checked(CLIENT_ID, client_id(string(settings, CLIENT_ID)?))?,
        client_secret: checked(CLIENT_SECRET, client_secret(secret))?,
        credentials: BTreeMap::new(),
        endpoints,
    })
}

/// Our endpoint that gives every service the URL it had, or nothing if that is the default. Fails if
/// there is no such endpoint.
fn common_endpoint(
    service: Service,
    old: &[(&str, &str)],
    settings: &Table,
) -> Result<Option<Url>, String> {
    let mut moved = Vec::new();
    let mut found: Vec<Option<Url>> = Vec::new();
    for (key, path) in old {
        if !settings.contains_key(*key) {
            if *key != STRATA_TOKEN {
                found.push(None);
            }
            continue;
        }
        let url = checked(key, endpoint(string(settings, key)?))?;
        let base = match *path {
            "" => Some(url),
            path => {
                let base = url.0.trim_end_matches('/').strip_suffix(path);
                base.and_then(|base| endpoint(base).ok())
            }
        };
        let base = base.ok_or_else(|| {
            format!("`{key}` does not end in `{path}`, which scm adds to its own endpoint")
        })?;
        let is_default = base.0 == service.default_url()
            || (*key == STRATA && base.0 == Service::Strata.default_url())
            || (*key == IAM && base.0 == Service::Apps.default_url());
        if is_default {
            found.push(None);
        } else {
            moved.push(format!("`{key}`"));
            found.push(Some(base));
        }
    }
    let url = |found: &Option<Url>| found.as_ref().map(|url| url.0.clone());
    if found.windows(2).any(|two| url(&two[0]) != url(&two[1])) {
        let all: Vec<String> = old.iter().map(|(key, _)| format!("`{key}`")).collect();
        return Err(format!(
            "scm has one endpoint, `{}`, for {}, but only {} moved, or not all to the same place",
            service.key(),
            all.join(", "),
            moved.join(", ")
        ));
    }
    Ok(found.pop().flatten())
}

fn unreadable(error: io::Error) -> Error {
    Error::Operational(format!(
        "cannot read the tenants of prisma-airs-cli: {error}"
    ))
}

#[cfg(test)]
mod tests {
    use scm_cli_test_harness::Sandbox;

    use super::*;

    /// The harness starts no program with `..` in `XDG_CONFIG_HOME`, so this asks the guard itself.
    #[test]
    fn a_path_that_leads_into_the_old_folder_once_it_is_made_is_refused() {
        let sandbox = Sandbox::new().unwrap();
        let config = sandbox.config_home();
        let old = config.join("airs-cli");
        std::fs::create_dir(&old).unwrap();

        let ours = config.join("missing/../airs-cli/scm-cli");
        let error = is_ours(&ours, &old).unwrap_err().to_string();
        assert!(error.contains("`..`"), "{error}");

        // These resolve, or have only folders to make.
        assert!(is_ours(&config.join("airs-cli/../airs-cli/scm-cli"), &old).unwrap());
        assert!(is_ours(&config.join("airs-cli/missing/scm-cli"), &old).unwrap());
        assert!(!is_ours(&config.join("airs-cli/../scm-cli"), &old).unwrap());
        assert!(!is_ours(&config.join("missing/scm-cli"), &old).unwrap());
    }
}
