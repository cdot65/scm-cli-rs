//! The parts of `scm workflows gateway-provider-onboard`: each look at the AI Gateway and each change, made with the
//! resources that have the commands for them. The workflow itself decides about their order and the report.

use clap::ArgMatches;
use serde_json::{Value, json};

use super::egress_allowlist::egress_allowlist;
use super::integration_models::Models;
use super::integration_workspaces::{ForProviders, Wanted, Workspaces};
use super::integrations::integrations;
use super::item_lists::{self, Change, List, Plan, Site, State};
use super::providers::providers;
use crate::connection::Connection;
use crate::error::{Error, Undone};
use crate::resource::{IdForm, Workspace, WorkspaceForm};
use crate::shortcut::Program;

pub(crate) use super::integration_models::Chosen;

type AccessOf = Wanted<ForProviders>;

/// The way to the resources.
pub(crate) struct Onboarding<'a> {
    pub(crate) program: Program,
    pub(crate) matches: &'a ArgMatches,
    pub(crate) connection: &'a Connection,
}

/// A change of an integration that was compared with what is there, and not sent yet.
pub(crate) struct Settled {
    before: State,
    plan: Plan,
    is_of_models: bool,
}

/// What a workspace has of the integration.
pub(crate) enum Use {
    /// A provider with this slug.
    Works(String),
    /// A provider with this slug, and the status that keeps it from working.
    Idle(String, String),
    /// The slug belongs to a provider of another integration.
    Taken,
    Missing,
    /// The service does not say for which integration the provider with the slug is.
    Unclear,
}

impl Onboarding<'_> {
    /// Whether the domain is on the egress allowlist, and the entries with a wildcard that may be about it.
    pub(crate) async fn is_allowed(&self, domain: &str) -> Result<(bool, Vec<String>), Error> {
        let entries = egress_allowlist()
            .all(self.program, self.matches, self.connection, None)
            .await?;
        let text = |entry: &Value, field: &str| entry[field].as_str().map(str::to_owned);
        let mut wildcards = Vec::new();
        for entry in &entries {
            let name = text(entry, "domain").unwrap_or_default();
            let end = name.strip_prefix('*').map(str::to_ascii_lowercase);
            if end.is_some_and(|end| domain.ends_with(&end)) {
                wildcards.push(name);
            } else if name.eq_ignore_ascii_case(domain) {
                let status = text(entry, "status");
                return match status.filter(|status| status != "active") {
                    None => Ok((true, Vec::new())),
                    Some(status) => Err(Error::Operational(format!(
                        "the egress allowlist has an entry for {domain} with the status `{status}`, and nobody says \
                         whether the AI Gateway may call the domain then"
                    ))),
                };
            }
        }
        Ok((false, wildcards))
    }

    pub(crate) async fn allow(&self, domain: &str) -> Result<(), Undone> {
        let (program, matches, connection) = (self.program, self.matches, self.connection);
        let resource = egress_allowlist();
        let item = json!({ "domain": domain });
        let body = resource.settled_new(program, matches, connection, &item);
        let body = body.await.map_err(Undone::surely)?;
        let made = resource.create_settled(program, matches, connection, body);
        made.await.map(drop).map_err(|(undone, _)| undone)
    }

    /// The ID of the integration that has the slug, also if it belongs to a single workspace.
    pub(crate) async fn holder_of(&self, slug: &str) -> Result<Option<String>, Error> {
        let all = integrations()
            .all(self.program, self.matches, self.connection, None)
            .await?;
        let holder = all.iter().find(|item| item["slug"] == slug);
        // Its slug would do as well.
        Ok(holder.map(|item| item["id"].as_str().unwrap_or(slug).to_owned()))
    }

    pub(crate) async fn integration(&self, typed: &str) -> Result<Value, Error> {
        integrations()
            .find(self.program, self.matches, self.connection, None, typed)
            .await
    }

    /// The body for a new integration, still without its key.
    pub(crate) async fn new_integration(&self, item: &Value) -> Result<Value, Error> {
        integrations()
            .settled_new(self.program, self.matches, self.connection, item)
            .await
    }

    /// Makes the integration. If that is not certain, the error comes with the ID that the service sent.
    pub(crate) async fn make_integration(
        &self,
        body: Value,
    ) -> Result<Value, (Undone, Option<String>)> {
        integrations()
            .create_settled(self.program, self.matches, self.connection, body)
            .await
    }

    /// The workspace that was typed. A UUID counts only if the AI Gateway lists it.
    pub(crate) async fn workspace(&self, typed: &str) -> Result<Workspace, Error> {
        let is_uuid = IdForm::Uuid.fits(typed);
        let form = if is_uuid {
            WorkspaceForm::Slug
        } else {
            WorkspaceForm::Uuid
        };
        let integrations = integrations();
        let found =
            integrations.workspace_called(self.program, self.matches, self.connection, typed, form);
        let mut found = found.await?;
        if is_uuid {
            found.value = typed.into();
        }
        found.value.make_ascii_lowercase();
        Ok(found)
    }

    /// What the workspace has of the integration with this ID, or of a new one. Fails if the list is not whole.
    pub(crate) async fn provider(
        &self,
        workspace: &Workspace,
        slug: &str,
        integration: Option<&str>,
    ) -> Result<Use, Error> {
        let all = providers()
            .all(self.program, self.matches, self.connection, Some(workspace))
            .await?;
        Ok(use_of(&all, slug, integration))
    }

    fn site(&self, id: &str) -> Result<Site<'_>, Error> {
        let item = json!({ "id": id });
        item_lists::at(
            self.program,
            self.matches,
            self.connection,
            id.into(),
            None,
            item,
        )
    }

    /// The change of the models, or those that the integration does not have.
    pub(crate) async fn settle_models(
        &self,
        id: &str,
        chosen: &Chosen<'_>,
    ) -> Result<Result<Settled, Vec<String>>, Error> {
        let site = self.site(id)?;
        let before = Models::read(&site).await?;
        let missing = chosen.missing(&before);
        if !missing.is_empty() {
            return Ok(Err(missing));
        }
        let plan = chosen.settle(&site, &before).await?;
        Ok(Ok(Settled {
            before,
            plan,
            is_of_models: true,
        }))
    }

    /// The change that lets workspaces use the integration, one change for each. All are compared with the same
    /// state. With a slug, the service is asked for a default provider in that workspace.
    pub(crate) async fn settle_access(
        &self,
        id: &str,
        workspaces: &[(&Workspace, Option<&str>)],
        global: Option<bool>,
    ) -> Result<Vec<Settled>, Error> {
        let site = self.site(id)?;
        let before = Workspaces::<ForProviders>::read(&site).await?;
        let mut all = Vec::new();
        for (workspace, slug) in workspaces {
            let wanted = AccessOf::one(&workspace.value, global, *slug);
            let plan = wanted.settle(&site, &before).await?;
            all.push(Settled {
                before: before.clone(),
                plan,
                is_of_models: false,
            });
        }
        Ok(all)
    }

    /// Sends the change if all is still as it was, and compares what is there then. Returns what the service did
    /// besides, if that is no fault.
    pub(crate) async fn change(
        &self,
        id: &str,
        settled: Settled,
    ) -> Result<Option<String>, Undone> {
        let Settled {
            before,
            plan,
            is_of_models,
        } = settled;
        let site = self.site(id).map_err(Undone::surely)?;
        if is_of_models {
            let made = item_lists::make::<Chosen<'_>>(&site, &before, plan.body, &plan.after);
            return made.await.map(|_| None);
        }
        let now = item_lists::make::<AccessOf>(&site, &before, plan.body, &plan.after).await?;
        Ok(now.by_itself::<Workspaces<ForProviders>>(&plan.after))
    }
}

impl Settled {
    /// What it takes away.
    pub(crate) fn losses(&self) -> Vec<String> {
        let losses = self.plan.changes.iter().filter(|step| step.takes_away);
        losses.map(|step| step.text.clone()).collect()
    }

    /// What it does, or nothing if all is like that already.
    pub(crate) fn changes(&self) -> Option<String> {
        let changes = item_lists::texts(&self.plan.changes);
        (!changes.is_empty()).then(|| changes.join("; "))
    }

    /// What there is to know besides.
    pub(crate) fn notes(&self) -> &[String] {
        &self.plan.notes
    }
}

/// Checks a new integration again, now with its key.
pub(crate) fn check_new(program: Program, matches: &ArgMatches, item: &Value) -> Result<(), Error> {
    integrations().check_given(program, matches, item, true)
}

/// The question about changes of the integration that is called `label`, if one of them takes something away.
pub(crate) fn question<'a>(
    label: &str,
    settled: impl Iterator<Item = &'a Settled>,
) -> Option<String> {
    let mut steps: Vec<item_lists::Step> = Vec::new();
    for step in settled.flat_map(|settled| &settled.plan.changes) {
        // Each workspace has the change of global access.
        if !steps.iter().any(|known| known.text == step.text) {
            steps.push(step.clone());
        }
    }
    steps.sort_by_key(|step| !step.takes_away);
    let is_needed = steps.first().is_some_and(|step| step.takes_away);
    is_needed.then(|| format!("Change {label}: {}?", item_lists::asked(&steps)))
}

/// The provider with the slug counts first, and then any other of the integration.
fn use_of(providers: &[Value], slug: &str, integration: Option<&str>) -> Use {
    let is_own = |provider: &&Value| {
        let of = provider["integration_id"].as_str();
        of.zip(integration)
            .is_some_and(|(of, id)| of.eq_ignore_ascii_case(id))
    };
    let has_slug = |provider: &&Value| provider["slug"] == slug;
    let status = |provider: &Value| {
        let status = provider["status"].as_str().unwrap_or("active");
        status.to_owned()
    };
    let mut own: Vec<&Value> = providers.iter().filter(is_own).collect();
    own.sort_by_key(|provider| (status(provider) != "active", !has_slug(provider)));
    if let Some(provider) = own.first() {
        let slug = provider["slug"].as_str().unwrap_or_default().to_owned();
        return match status(provider) {
            status if status == "active" => Use::Works(slug),
            status => Use::Idle(slug, status),
        };
    }
    match providers.iter().find(has_slug) {
        None => Use::Missing,
        Some(other) if integration.is_none() || other["integration_id"].is_string() => Use::Taken,
        Some(_) => Use::Unclear,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_provider_is_told_by_its_integration_and_its_slug() {
        let one = |slug: &str, of: Value, status: &str| json!({"slug": slug, "integration_id": of, "status": status});
        let says = |providers: &[Value], id| match use_of(providers, "a", id) {
            Use::Works(slug) => format!("works {slug}"),
            Use::Idle(slug, status) => format!("{status} {slug}"),
            Use::Taken => "taken".into(),
            Use::Missing => "missing".into(),
            Use::Unclear => "unclear".into(),
        };
        let (own, other) = (|| json!("AB"), || json!("cd"));
        for (providers, id, expected) in [
            (vec![], Some("ab"), "missing"),
            (vec![one("b", other(), "active")], Some("ab"), "missing"),
            (vec![one("a", other(), "active")], Some("ab"), "taken"),
            (vec![one("a", Value::Null, "active")], Some("ab"), "unclear"),
            (vec![one("a", Value::Null, "active")], None, "taken"),
            (
                vec![one("b", own(), "active"), one("a", own(), "active")],
                Some("ab"),
                "works a",
            ),
            (
                vec![one("a", own(), "expired"), one("b", own(), "active")],
                Some("ab"),
                "works b",
            ),
            (vec![one("a", own(), "expired")], Some("ab"), "expired a"),
        ] {
            assert_eq!(says(&providers, id), expected);
        }
    }
}
