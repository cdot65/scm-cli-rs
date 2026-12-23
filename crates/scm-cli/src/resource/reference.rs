//! A field of a new item that has the ID of an item of another resource, which `scm` finds by what was typed.

use std::collections::HashMap;

use serde_json::Value;

use super::api::{Api, Link};
use super::describe::spell;
use super::run::Call;
use super::{Spec, item};
use crate::error::Error;

pub(super) struct Reference {
    /// Where the new item has the ID.
    pub(super) at: &'static str,
    /// The other resource.
    pub(super) spec: Spec,
    pub(super) api: Box<dyn Api>,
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
                Error::Operational(format!("`{source}`: {why}"))
            }
            other => other,
        })?;
        item::set(body, self.at, found.id.into());
        Ok(())
    }
}
