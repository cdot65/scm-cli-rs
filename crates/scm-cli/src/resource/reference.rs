//! A field of a new item that has the ID of an item of another resource, which `scm` finds by what was typed.

use std::collections::HashMap;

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
        let link = Link {
            client: link.client.clone(),
            scopes: HashMap::new(),
        };
        let found = others.find_item(&link, &typed).await;
        let found = found.map_err(|error| match error {
            // It is not about the new item.
            Error::Operational(why) => {
                let source = flag.map(|field| format!("--{}", field.flag));
                let source = source.unwrap_or_else(|| spell(self.at));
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
}
