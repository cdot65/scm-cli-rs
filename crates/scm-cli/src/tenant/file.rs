//! The format of a tenant file (DESIGN section 6).

use std::collections::BTreeMap;

use toml::{Table, Value};

use super::credential::Credential;
use super::{
    EndpointKey, Invalid, Name, REGION, Tenant, client_id, client_secret, endpoint, region, tsg_id,
};
use crate::secret::Secret;

const HEADING: &str = "# A registered tenant of scm. Keep this file private: it holds secrets.\n";

const OPTIONAL: &str = "
# Optional, for the AIRS runtime scanner and AI Gateway inference. To set one, remove the `#` in front
# of it and put the value in place of the placeholder, `<` and `>` included.
";

const KEYS: [&str; 8] = [
    "name",
    "tsg_id",
    "client_id",
    "client_secret",
    REGION,
    "scanner",
    "inference",
    "endpoints",
];

/// Reads the file of the tenant `name`. An error says what is wrong with it, but never repeats
/// anything that is in it.
pub(super) fn parse(name: &Name, contents: &[u8]) -> Result<Tenant, String> {
    let table = table(contents)?;
    // First, and all of them, so that each is hidden whatever else is wrong.
    let found = Credential::ALL.map(|which| (which, credential(&table, which)));
    let secret = Secret::new(string(&table, "client_secret")?)
        .map_err(|error| format!("`client_secret` is not valid: {error}"))?;

    known(&table, "", &KEYS)?;
    if string(&table, "name")? != name.as_str() {
        return Err("`name` is not the name of the file".into());
    }
    for section in ["scanner", "inference"] {
        if let Some(inner) = inner(&table, section)? {
            let ours = Credential::ALL.into_iter();
            let ours = ours.filter(|which| which.table() == section);
            let keys: Vec<_> = ours.map(Credential::key).collect();
            known(inner, &format!("{section}."), &keys)?;
        }
    }
    let mut credentials = BTreeMap::new();
    for (which, secret) in found {
        if let Some(secret) = secret? {
            credentials.insert(which, secret);
        }
    }
    Ok(Tenant {
        name: name.clone(),
        tsg_id: checked("tsg_id", tsg_id(string(&table, "tsg_id")?))?,
        client_id: checked("client_id", client_id(string(&table, "client_id")?))?,
        client_secret: checked("client_secret", client_secret(secret))?,
        credentials,
        region: match table.contains_key(REGION) {
            true => Some(checked(REGION, region(string(&table, REGION)?))?),
            false => None,
        },
        endpoints: endpoints(&table)?,
    })
}

pub(super) fn table(contents: &[u8]) -> Result<Table, String> {
    let text = str::from_utf8(contents).map_err(|_| "is not valid UTF-8")?;
    // The parser's own message quotes the file.
    text.parse().map_err(|error: toml::de::Error| {
        let start = error.span().map_or(0, |span| span.start);
        let before = text.as_bytes().iter().take(start);
        let line = 1 + before.filter(|byte| **byte == b'\n').count();
        format!("is not valid TOML on line {line}")
    })
}

/// The table `key` in `table`, if it is there.
fn inner<'a>(table: &'a Table, key: &str) -> Result<Option<&'a Table>, String> {
    match table.get(key) {
        None => Ok(None),
        Some(Value::Table(inner)) => Ok(Some(inner)),
        Some(_) => Err(format!("`{key}` must be a table")),
    }
}

fn credential(table: &Table, which: Credential) -> Result<Option<Secret>, String> {
    let setting = which.setting();
    let Some(value) = inner(table, which.table())?.and_then(|inner| inner.get(which.key())) else {
        return Ok(None);
    };
    let Value::String(text) = value else {
        return Err(format!("`{setting}` must be a string"));
    };
    let secret = Secret::new(text).map_err(|error| format!("`{setting}` is not valid: {error}"))?;
    checked(&setting, which.check(secret)).map(Some)
}

fn endpoints(table: &Table) -> Result<BTreeMap<EndpointKey, super::Url>, String> {
    let Some(endpoints) = inner(table, "endpoints")? else {
        return Ok(BTreeMap::new());
    };
    known(
        endpoints,
        "endpoints.",
        &EndpointKey::ALL.map(EndpointKey::key),
    )?;
    EndpointKey::ALL
        .into_iter()
        .filter(|which| endpoints.contains_key(which.key()))
        .map(|which| {
            let key = format!("endpoints.{}", which.key());
            let url = match endpoints.get(which.key()) {
                Some(Value::String(url)) => endpoint(url),
                _ => Err(Invalid("must be a string")),
            };
            Ok((which, checked(&key, url)?))
        })
        .collect()
}

pub(super) fn known(table: &Table, prefix: &str, keys: &[&str]) -> Result<(), String> {
    if table.keys().all(|key| keys.contains(&key.as_str())) {
        return Ok(());
    }
    let keys: Vec<String> = keys.iter().map(|key| format!("`{prefix}{key}`")).collect();
    Err(format!(
        "has a setting that scm does not know; it knows {}",
        keys.join(", ")
    ))
}

pub(super) fn string<'a>(table: &'a Table, key: &str) -> Result<&'a str, String> {
    match table.get(key) {
        Some(Value::String(text)) => Ok(text),
        Some(_) => Err(format!("`{key}` must be a string")),
        None => Err(format!("`{key}` is missing")),
    }
}

pub(super) fn checked<T>(key: &str, value: Result<T, Invalid>) -> Result<T, String> {
    value.map_err(|Invalid(rule)| format!("`{key}` {rule}"))
}

/// The contents of the tenant's file, secrets included.
///
/// Each optional credential that is not set is a comment, and so are the endpoints that go with them.
/// Without its `#`, such a line sets what it names and nothing else. So a credential has its full
/// name, and `[endpoints]` is always there (ADR 0007).
pub(super) fn render(tenant: &Tenant) -> String {
    let line = |key: &str, value: &str| format!("{key} = {}\n", Value::from(value));
    let mut text = HEADING.to_owned();
    text.push_str(&line("name", tenant.name()));
    text.push_str(&line("tsg_id", &tenant.tsg_id));
    text.push_str(&line("client_id", &tenant.client_id));
    text.push_str(&line("client_secret", tenant.client_secret.expose()));
    // Few people need one, so nothing stands for one that is not set.
    if let Some(region) = &tenant.region {
        text.push_str(&line(REGION, region));
    }
    text.push_str(OPTIONAL);
    for which in Credential::ALL {
        text.push_str(&match tenant.credentials.get(&which) {
            Some(secret) => line(&which.setting(), secret.expose()),
            None => {
                let placeholder = format!("<{}>", which.label());
                format!("# {}", line(&which.setting(), &placeholder))
            }
        });
    }
    text.push_str("\n[endpoints]\n");
    for which in EndpointKey::ALL {
        match tenant.endpoints.get(&which) {
            Some(url) => text.push_str(&line(which.key(), &url.0)),
            // The others have long been there, and few people need them.
            None if matches!(which, EndpointKey::Service(_)) => {}
            None => {
                let placeholder = format!("<{} endpoint>", which.key());
                text.push_str(&format!("# {}", line(which.key(), &placeholder)));
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;
    use crate::tenant::Service;

    #[test]
    fn every_value_comes_back_as_it_was_saved() {
        let name = Name::new("lab").unwrap();
        for text in [
            "unit \"' \\ é🔥 # = [x]",
            "'''\"\"\"''",
            "\\u0041\\n",
            "\"\"\" unit",
        ] {
            let tenant = Tenant {
                name: name.clone(),
                tsg_id: "0012".into(),
                client_id: text.into(),
                client_secret: Secret::new(format!(" {text} ")).unwrap(),
                credentials: BTreeMap::new(),
                region: Some("americas".into()),
                endpoints: [(
                    EndpointKey::Service(Service::Dlp),
                    super::super::Url("https://a.example/é".into()),
                )]
                .into(),
            };
            let saved = render(&tenant);
            let read = parse(&name, saved.as_bytes()).unwrap_or_else(|why| panic!("{why}"));
            assert_eq!(read.tsg_id, "0012");
            assert_eq!(read.client_id, text);
            assert_eq!(read.region.as_deref(), Some("americas"));
            assert_eq!(read.client_secret.expose(), format!(" {text} "));
            assert_eq!(read.url(Service::Dlp), "https://a.example/%C3%A9");
        }
    }

    #[test]
    fn the_secrets_of_a_file_are_hidden_even_if_the_file_is_refused() {
        let name = Name::new("lab").unwrap();
        // The second has its brackets left on, and the last a character that it cannot have.
        let text = "client_secret = \"unit-secret-refused\"\ntypo = 1\n\
                    scanner.api_key = \"unit-refused-key\"\n\
                    scanner.api_token = \"<unit-refused-token>\"\n\
                    inference.api_key = \"unit-refused inference\"\n";
        assert!(parse(&name, text.as_bytes()).is_err());
        for secret in [
            "unit-secret-refused",
            "unit-refused-key",
            "unit-refused-token",
            "unit-refused inference",
        ] {
            let error = Error::Operational(secret.into());
            assert_eq!(error.to_string(), "[redacted]");
        }
        // The text of a placeholder is no secret, and an error may need it.
        let text = "inference.api_key = \"<inference API key>\"\n";
        assert!(parse(&name, text.as_bytes()).is_err());
        let error = Error::Operational("inference API key".into());
        assert_eq!(error.to_string(), "inference API key");
    }
}
