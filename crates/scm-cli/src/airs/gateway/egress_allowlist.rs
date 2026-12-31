//! `scm airs gateway egress-allowlist`: the domains that the AI Gateway may call, for the whole tenant.

use std::net::Ipv4Addr;

use scm_sdk::ErrorKind;
use scm_sdk::airs::gateway::EgressAllowlistListOptions;
use scm_sdk::airs::gateway::models::official::{
    CreateEgressAllowlistRequest, UpdateEgressAllowlistRequest,
};
use scm_sdk::data::Patch;
use serde_json::Value;

use super::{Gateway, HOST};
use crate::airs::{goes_on, known, refuse_wrong};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Field, FirstPage, IdForm, Identity, Names, Resource};

const ONE: &str = "egress allowlist entry";

pub(super) fn egress_allowlist() -> Resource<Gateway> {
    Resource::new(
        Names {
            name: "egress-allowlist",
            one: ONE,
            about: "Egress allowlist entries, the domains that the AI Gateway may call",
        },
        Identity::id(IdForm::Uuid, "/id").named("/domain"),
        HOST,
        Gateway::connect,
    )
    .fields([
        Field::text("description", "What the domain is for; an empty text removes it").in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("organisation-id").heading("Organisation ID").only_in_json(),
        Field::read_only("created-by"),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at"),
        Field::read_only("object").only_in_json(),
    ])
    .answers_with_receipt()
    // It is none, but a file or another client may have put one there, with a password in it.
    .address_or_name_at("/domain")
    .create_note(NAME)
    .update_note(NAME)
    .saved_note(lacks_port)
    .settle(settle)
    .prepare(prepare)
    .list_by_page(FirstPage::Zero, 100, async |gateway, query, page| {
        let mut options = EgressAllowlistListOptions::default();
        options.current_page = Some(page);
        options.page_size = Some(query.size);
        let defaults = without_response_defaults()?;
        let entries = gateway.client.egress_allowlist();
        let answer = entries.list(&options, Some(&defaults)).await?;
        // An answer without the list is no empty list.
        let Patch::Value(data) = answer.data else {
            return Err(scm_sdk::Error::new(ErrorKind::Decode));
        };
        // By this page alone: nobody says that the service sends as many as it was asked for.
        let more = goes_on(known(answer.total), 0, data.len())?;
        Ok((data, more))
    })
    .get(async |gateway, id| {
        let entries = gateway.client.egress_allowlist();
        entries.get(&id, Some(&without_response_defaults()?)).await
    })
    .create(async |gateway, body: CreateEgressAllowlistRequest| {
        let entries = gateway.client.egress_allowlist();
        entries.create(&body, Some(&without_response_defaults()?)).await
    })
    .update(async |gateway, found, body: UpdateEgressAllowlistRequest| {
        let entries = gateway.client.egress_allowlist();
        entries.update(&found.id, &body, Some(&without_response_defaults()?)).await
    })
    .replace(async |gateway, found, body: UpdateEgressAllowlistRequest| {
        let entries = gateway.client.egress_allowlist();
        entries.update(&found.id, &body, Some(&without_response_defaults()?)).await
    })
    .delete(async |gateway, found| {
        let entries = gateway.client.egress_allowlist();
        entries.delete(&found.id, None).await
    })
    .delete_help(
        "An integration may still use the domain, and so may what else has an address in it, such as a config or a \
         guardrail. By the vendor's documentation, what is saved stays as it is, but an address with this host cannot \
         be saved again, unless another entry covers it.",
    )
    .delete_warning(async |_, _| {
        Ok(Some(
            "which an integration may still use; what is saved stays, but an address with this host cannot be saved \
             again, unless another entry covers it"
                .into(),
        ))
    })
}

const NAME: &str = "The name of an entry is its domain: the name of a host or an IPv4 address, with a port if it \
                    needs one, such as `models.example` or `10.0.0.5:8080`, and without a scheme or a path. By the \
                    vendor's documentation, a private IP address needs its port, which is 443 for `https` and 80 for \
                    `http` if the URL has none. The name of a host covers every port, and `*.models.example` covers \
                    `models.example` and all names below it, and takes no port. The list says only what can be saved: \
                    a gateway that you run yourself needs a private host in `TRUSTED_CUSTOM_HOSTS` too.";

/// An entry without a description has null there, which is the vendor's way to remove one. A replacement without
/// one says so too, because nobody says whether the service keeps what is left out.
fn settle(before: &mut Value, after: &mut Value, _: &Value) -> Result<(), Error> {
    if before.is_null() {
        // A new entry has what was typed, and `prepare` sees to an empty text.
        return Ok(());
    }
    for entry in [before, after] {
        if let Some(entry) = entry.as_object_mut() {
            no_empty(entry.entry("description").or_insert(Value::Null));
        }
    }
    Ok(())
}

fn no_empty(description: &mut Value) {
    if description == "" {
        *description = Value::Null;
    }
}

/// Completes a change, because nobody says whether the service keeps what is left out, and refuses what is no
/// domain. An update or an import has only what changes, so it leaves a domain alone that the entry has already.
/// A replacement is a whole definition and has to have a right one.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    if let Some(domain) = body.get("domain").and_then(Value::as_str) {
        check_domain(domain).map_err(|why| Error::Operational(format!("`domain` {why}")))?;
    }
    if let (Some(body), Some(current)) = (body.as_object_mut(), current) {
        for field in ["domain", "description"] {
            let now = || current.get(field).cloned().unwrap_or_default();
            body.entry(field).or_insert_with(now);
        }
    }
    if let Some(description) = body.get_mut("description") {
        no_empty(description);
    }
    refuse_wrong(CreateEgressAllowlistRequest::SCHEMA, ONE, body)
}

/// What the vendor documents for an entry: the name of a host, with a wildcard or a port, or an IP address. Everything
/// else is refused, because `scm` cannot show the reason that the service gives. Capitals and letters that are not
/// ASCII go as typed. An IPv6 address is refused too: nobody says in which form the service takes and returns it.
fn check_domain(text: &str) -> Result<(), &'static str> {
    const FORM: &str = "must be the name of a host or an IPv4 address, with a port if it needs one, such as \
                        `models.example` or `10.0.0.5:8080`, without a scheme, a user name or a path";
    let (host, port) = match text.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (text, None),
    };
    let is_other = |c: char| c.is_whitespace() || ":/\\?#@,[]".contains(c);
    if host.is_empty() || host.contains(is_other) {
        return Err(FORM);
    }
    // What ends in a number can only be an IPv4 address, also after a wildcard.
    let labels = host.strip_suffix('.').unwrap_or(host);
    let end = labels.rsplit('.').next().unwrap_or_default();
    let is_number = !end.is_empty() && end.bytes().all(|byte| byte.is_ascii_digit());
    if is_number && host.parse::<Ipv4Addr>().is_err() {
        return Err("ends in a number, but is no IPv4 address, such as `10.0.0.5`");
    }
    let Some(port) = port else { return Ok(()) };
    if port.contains(is_other) {
        return Err(FORM);
    }
    // `parse` alone would take `+80` and `080`.
    let is_plain = port.bytes().all(|byte| byte.is_ascii_digit()) && !port.starts_with('0');
    if !is_plain || port.parse::<u16>().is_err() {
        return Err("needs a number from 1 to 65535 as its port, such as `10.0.0.5:8080`");
    }
    if host.contains('*') {
        return Err("has a wildcard, which covers every port and takes none");
    }
    Ok(())
}

/// The service refuses a new one by the vendor's documents, but may have an old one.
fn lacks_port(entry: &Value) -> Option<String> {
    let address: Ipv4Addr = entry.get("domain")?.as_str()?.parse().ok()?;
    address.is_private().then(|| {
        format!(
            "a private IP address needs its port on the egress allowlist, such as `{address}:8080`: by the vendor's \
             documentation, the service refuses one without, and one that is there already matches nothing"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests that run `scm` have the others.
    #[test]
    fn a_dot_at_the_end_makes_no_address_a_name() {
        for right in [
            "localhost:8080",
            "models2:1",
            "models.example.",
            "2.example",
        ] {
            assert_eq!(check_domain(right), Ok(()), "{right}");
        }
        for wrong in [
            "",
            "10.0.0.5.",
            "10.0.0.555.:80",
            "*.10.0.0.5.",
            "a.example: 443",
        ] {
            assert!(check_domain(wrong).is_err(), "{wrong}");
        }
    }
}
