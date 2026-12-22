//! The format of a tenant file (DESIGN section 6).

use std::collections::BTreeMap;

use toml::{Table, Value};

use super::{Invalid, Name, Service, Tenant, client_id, client_secret, endpoint, tsg_id};
use crate::secret::Secret;

const HEADING: &str = "# A registered tenant of scm. Keep this file private: it holds a secret.\n";

const KEYS: [&str; 5] = ["name", "tsg_id", "client_id", "client_secret", "endpoints"];

/// Reads the file of the tenant `name`. An error says what is wrong with it, but never repeats
/// anything that is in it.
pub(super) fn parse(name: &Name, contents: &[u8]) -> Result<Tenant, String> {
    let table = table(contents)?;
    // First, so that the secret is hidden whatever else is wrong.
    let secret = Secret::new(string(&table, "client_secret")?)
        .map_err(|error| format!("`client_secret` is not valid: {error}"))?;

    known(&table, "", &KEYS)?;
    if string(&table, "name")? != name.as_str() {
        return Err("`name` is not the name of the file".into());
    }
    Ok(Tenant {
        name: name.clone(),
        tsg_id: checked("tsg_id", tsg_id(string(&table, "tsg_id")?))?,
        client_id: checked("client_id", client_id(string(&table, "client_id")?))?,
        client_secret: checked("client_secret", client_secret(secret))?,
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

fn endpoints(table: &Table) -> Result<BTreeMap<Service, super::Url>, String> {
    let endpoints = match table.get("endpoints") {
        None => return Ok(BTreeMap::new()),
        Some(Value::Table(endpoints)) => endpoints,
        Some(_) => return Err("`endpoints` must be a table".into()),
    };
    known(endpoints, "endpoints.", &Service::ALL.map(Service::key))?;
    Service::ALL
        .into_iter()
        .filter(|service| endpoints.contains_key(service.key()))
        .map(|service| {
            let key = format!("endpoints.{}", service.key());
            let url = match endpoints.get(service.key()) {
                Some(Value::String(url)) => endpoint(url),
                _ => Err(Invalid("must be a string")),
            };
            Ok((service, checked(&key, url)?))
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

/// The contents of the tenant's file, secret included.
pub(super) fn render(tenant: &Tenant) -> String {
    let line = |key: &str, value: &str| format!("{key} = {}\n", Value::from(value));
    let mut text = HEADING.to_owned();
    text.push_str(&line("name", tenant.name()));
    text.push_str(&line("tsg_id", &tenant.tsg_id));
    text.push_str(&line("client_id", &tenant.client_id));
    text.push_str(&line("client_secret", tenant.client_secret.expose()));
    if !tenant.endpoints.is_empty() {
        text.push_str("\n[endpoints]\n");
        for (service, url) in &tenant.endpoints {
            text.push_str(&line(service.key(), &url.0));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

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
                endpoints: [(
                    Service::Dlp,
                    super::super::Url("https://a.example/é".into()),
                )]
                .into(),
            };
            let saved = render(&tenant);
            let read = parse(&name, saved.as_bytes()).unwrap_or_else(|why| panic!("{why}"));
            assert_eq!(read.tsg_id, "0012");
            assert_eq!(read.client_id, text);
            assert_eq!(read.client_secret.expose(), format!(" {text} "));
            assert_eq!(read.url(Service::Dlp), "https://a.example/%C3%A9");
        }
    }

    #[test]
    fn the_secret_of_a_file_is_hidden_even_if_the_file_is_refused() {
        let name = Name::new("lab").unwrap();
        let text = "client_secret = \"unit-secret-refused\"\ntypo = 1\n";
        assert!(parse(&name, text.as_bytes()).is_err());
        let error = Error::Operational("unit-secret-refused".into());
        assert_eq!(error.to_string(), "[redacted]");
    }
}
