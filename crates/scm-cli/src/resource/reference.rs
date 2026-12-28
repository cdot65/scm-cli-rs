//! A field that has the ID of an item of another resource, or a list of them, which `scm` finds by what was typed.

use std::cell::OnceCell;

use serde_json::Value;

use super::api::{Api, Link};
use super::describe::{IdForm, spell};
use super::run::Call;
use super::{Spec, item};
use crate::error::Error;

pub(super) struct Reference {
    /// Where the new item has the ID.
    pub(super) at: &'static str,
    /// The other resource.
    pub(super) spec: Spec,
    pub(super) api: Box<dyn Api>,
    /// What else the new item has of the other one.
    pub(super) takes: Vec<&'static str>,
    /// An ID is not looked for.
    pub(super) is_id_enough: bool,
    /// The field is a list of IDs, and a change can set it too.
    pub(super) is_list: bool,
    /// Each entry of the list is asked for by itself, and the whole other list is never read.
    pub(super) looks_up_each: bool,
    /// All items of the other resource, which are read once for all entries of the lists.
    pub(super) all: OnceCell<Vec<Value>>,
}

impl Reference {
    /// Puts the ID of the one item that is meant into the body of a new item.
    pub(super) async fn settle(
        &self,
        call: &Call<'_>,
        link: &Link,
        body: &mut Value,
    ) -> Result<(), Error> {
        let Some(typed) = item::text(body, self.at) else {
            return Ok(());
        };
        let others = call.of(&self.spec, &*self.api);
        let mut fields = call.spec.fields.iter();
        let flag = fields.find(|field| field.pointer == self.at);
        let flag = flag.filter(|_| call.path().is_none());
        let form = self.spec.identity.and_then(|identity| identity.form);
        if flag.is_none() && form.is_some_and(|form| !form.fits(&typed)) {
            // The item will have the ID, so a file with a name would never fit it again.
            return Err(Error::Operational(format!(
                "`{}` must be the ID of the {} in a file; only the flag takes a name",
                spell(self.at),
                self.spec.names.one
            )));
        }
        if self.is_id_enough && form.is_some_and(|form| form.fits(&typed)) {
            if form == Some(IdForm::Uuid) {
                // As a service shows it, with which the new item is compared.
                item::set(body, self.at, typed.to_ascii_lowercase().into());
            }
            return Ok(());
        }
        let found = others.find_item(&self.link(link), &typed).await;
        let found = found.map_err(|error| match error {
            // It is not about the new item.
            Error::Operational(why) => {
                let source = self.source(call);
                let hint = if self.is_id_enough {
                    format!(
                        "; the ID works without a look at the {}",
                        self.spec.names.one
                    )
                } else {
                    String::new()
                };
                Error::Operational(format!("`{source}`: {why}{hint}"))
            }
            other => other,
        })?;
        for field in &self.takes {
            let own = found.item.pointer(field).filter(|own| !own.is_null());
            let own = own.ok_or_else(|| {
                Error::Operational(format!(
                    "the service does not say what the `{}` of the {} is, and a new {} needs it",
                    spell(field),
                    self.spec.names.one,
                    call.spec.names.one
                ))
            })?;
            if item::is_set(body, field) && body.pointer(field) != Some(own) {
                return Err(Error::Operational(format!(
                    "`{}` is not that of the {}; remove the field",
                    spell(field),
                    self.spec.names.one
                )));
            }
            item::set(body, field, own.clone());
        }
        item::set(body, self.at, found.id.into());
        Ok(())
    }

    /// Puts an ID in the place of each entry of the list in `given`, which has what a user gave. Of what the item has
    /// `before`, nothing is looked for, because it can stay.
    pub(super) async fn settle_list(
        &self,
        call: &Call<'_>,
        link: &Link,
        before: &Value,
        given: &mut Value,
    ) -> Result<(), Error> {
        let Some(typed) = given.pointer(self.at).map(item::texts) else {
            return Ok(());
        };
        let source = self.source(call);
        let ids = self.ids_of(call, link, before, &typed, &source).await?;
        if !ids.is_empty() {
            item::set(given, self.at, ids.into());
        }
        Ok(())
    }

    /// The ID of each item that `typed` has, once. `source` says where the user gave them.
    pub(super) async fn ids_of(
        &self,
        call: &Call<'_>,
        link: &Link,
        before: &Value,
        typed: &[String],
        source: &str,
    ) -> Result<Vec<String>, Error> {
        let kept = before.pointer(self.at).map(item::texts).unwrap_or_default();
        let mut others = call.of(&self.spec, &*self.api);
        others.all = (!self.looks_up_each).then_some(&self.all);
        let mut ids: Vec<String> = Vec::new();
        for (index, typed) in typed.iter().enumerate() {
            let id = if kept.contains(typed) {
                typed.clone()
            } else {
                let found = others.find_item(&self.link(link), typed).await;
                let found = found.map_err(|error| match error {
                    Error::Operational(why) => {
                        // It can be the email address of a person.
                        let which = if self.spec.name_is_private {
                            format!("number {}", index + 1)
                        } else {
                            format!("`{typed}`")
                        };
                        Error::Operational(format!("`{source}`: {which}: {why}"))
                    }
                    other => other,
                })?;
                found.id
            };
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        Ok(ids)
    }

    /// The other items are in the same region.
    fn link(&self, link: &Link) -> Link {
        let region = link.scopes.get("region");
        let region = region.filter(|_| self.spec.has_region_of_tenant);
        let scopes = region.map(|region| ("region".to_owned(), region.clone()));
        Link {
            client: link.client.clone(),
            scopes: scopes.into_iter().collect(),
        }
    }

    /// Where the user gave it: the flag, or the field of a file.
    fn source(&self, call: &Call<'_>) -> String {
        let mut fields = call.spec.fields.iter();
        let flag = fields.find(|field| field.pointer == self.at);
        let flag = flag.filter(|_| call.path().is_none());
        flag.map_or_else(|| spell(self.at), |field| format!("--{}", field.flag))
    }
}
