//! `scm airs gateway egress-allowlist`: the domains that the AI Gateway may call, for the whole tenant.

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
        "An integration may still use the domain. The vendor does not say whether the service then refuses the \
         deletion, or what happens to the integration.",
    )
    .delete_warning(async |_, _| {
        Ok(Some(
            "which an integration may still use; nobody says what happens to that then".into(),
        ))
    })
}

const NAME: &str = "The name of an entry is its domain, such as `models.example`, without a scheme, a port or a path. \
                    The vendor does not say what a wildcard means there.";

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
    let domain = body.get("domain").and_then(Value::as_str);
    if domain.is_some_and(|domain| !is_domain(domain)) {
        return Err(Error::Operational(
            "`domain` must be a domain alone, such as `models.example`, without a scheme, a port or a path".into(),
        ));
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

/// The vendor's documents promise no more than a text of 1 to 255 characters. What an address has beside its host
/// is refused, because the service could take it and then never find it in a request. A wildcard, capitals and
/// letters that are not ASCII go as typed.
fn is_domain(text: &str) -> bool {
    !text.contains(|c: char| c.is_whitespace() || ":/\\?#@,".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_name_of_a_host_is_a_domain() {
        for right in [
            "models.example",
            "*.models.example",
            "Models.Example",
            "localhost",
        ] {
            assert!(is_domain(right), "{right}");
        }
        for wrong in [
            "a.example:443",
            "a.example/",
            "//a.example",
            "a.example\tb",
            "::1",
        ] {
            assert!(!is_domain(wrong), "{wrong}");
        }
    }
}
