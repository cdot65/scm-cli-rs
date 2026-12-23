//! A secret of a new item that `scm` takes from an item of another resource, so that nobody has to see it.

use serde_json::Value;

use super::api::Api;
use super::describe::spell;
use super::run::{Call, has_mask};
use super::{Spec, item};
use crate::connection::Connection;
use crate::error::Error;
use crate::secret::Secret;

pub(super) struct Lookup {
    /// Where the secret is, in the new item and in the other one.
    pub(super) secret: &'static str,
    /// Where the new item has the name of the other one.
    pub(super) by: &'static str,
    /// The other resource.
    pub(super) spec: Spec,
    pub(super) api: Box<dyn Api>,
}

impl Lookup {
    /// Puts the secret into the body of `create`, if that names the other item.
    pub(super) fn fill(&self, call: &Call, body: &mut Value) -> Result<(), Error> {
        let Some(name) = item::text(body, self.by) else {
            return Ok(());
        };
        let others = call.of(&self.spec, &*self.api);
        let secret = call.connected(async |connection| {
            // For the workspace of the new item, which comes before any other request.
            call.own_link(connection).await?;
            let found = self.find(&others, connection, &name).await;
            found.map_err(|error| match error {
                // It is not about the new item.
                Error::Operational(why) => {
                    Error::Operational(format!("`{}`: {why}", self.source(call)))
                }
                other => other,
            })
        })?;
        item::set(body, self.secret, secret.expose().into());
        Ok(())
    }

    /// The secret of the one item that has this name.
    async fn find(
        &self,
        others: &Call<'_>,
        connection: &Connection,
        name: &str,
    ) -> Result<Secret, Error> {
        let link = others.own_link(connection).await?;
        let found = others.find_item(&link, name).await?;
        let secret = item::text(&found.item, self.secret).unwrap_or_default();
        if secret.is_empty() || has_mask(&secret) {
            return Err(Error::Operational(format!(
                "the service did not send its `{}`",
                spell(self.secret)
            )));
        }
        Secret::new(secret)
    }

    /// What named the other item: the flag, or the field in a file.
    fn source(&self, call: &Call) -> String {
        let mut fields = call.spec.fields.iter();
        match fields.find(|field| field.pointer == self.by) {
            Some(field) if call.path().is_none() => format!("--{}", field.flag),
            _ => spell(self.by),
        }
    }
}
