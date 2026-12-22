//! The item of another resource that items belong to, such as the prompt set of a prompt (DESIGN section 3).

use clap::Arg;
use clap::builder::NonEmptyStringValueParser;

use super::Spec;
use super::api::Api;
use super::run::Call;
use crate::connection::Connection;
use crate::error::Error;

pub(super) struct Parent {
    /// The name of the flag, and of the scope that the calls get its ID by.
    pub(super) flag: &'static str,
    /// The other verbs find an item by its own ID, so they have no such flag.
    pub(super) only_to_list: bool,
    pub(super) spec: Spec,
    pub(super) api: Box<dyn Api>,
}

impl Parent {
    pub(super) fn new(
        flag: &'static str,
        only_to_list: bool,
        mut spec: Spec,
        api: impl Api + 'static,
    ) -> Self {
        if takes_only_an_id(flag)
            && let Some(identity) = &mut spec.identity
        {
            identity.only_by_id();
        }
        let api = Box::new(api);
        Self {
            flag,
            only_to_list,
            spec,
            api,
        }
    }

    pub(super) fn arg(&self) -> Arg {
        let (value, by) = match self.spec.identity {
            Some(identity) if identity.form.is_none() => ("NAME", "Name"),
            Some(identity) if identity.name.is_none() => ("ID", "ID"),
            Some(identity) if identity.slug.is_some() => ("NAME_OR_ID", "Name, ID or slug"),
            _ => ("NAME_OR_ID", "Name or ID"),
        };
        let limit = self.spec.finding_limit();
        let limit = limit.map(|limit| format!("; {limit}"));
        let limit = limit.unwrap_or_default();
        Arg::new(self.flag)
            .long(self.flag)
            .value_name(value)
            .value_parser(NonEmptyStringValueParser::new())
            .required(true)
            .help(format!("{by} of the {}{limit}", self.spec.names.one))
    }

    /// The ID of the one parent that `typed` names. It is looked for in the scopes of `call`, which wants
    /// to act on what belongs to it.
    pub(super) async fn find(
        &self,
        call: &Call<'_>,
        connection: &Connection,
        typed: &str,
    ) -> Result<String, Error> {
        let parents = call.of(&self.spec, &*self.api);
        let form = self.spec.identity.and_then(|identity| identity.form);
        let found = if takes_only_an_id(self.flag) && form.is_some_and(|form| !form.fits(typed)) {
            Err(parents.missing(false))
        } else {
            let link = parents.own_link(connection).await?;
            parents.find_item(&link, typed).await
        };
        let found = found.and_then(|found| {
            if !call.only_reads {
                // A change to what belongs to it may do nothing.
                parents.refuse_deleted(&found.item)?;
            } else if let Some(deleted) = parents.deleted(&found.item) {
                parents.output.status(&deleted);
            }
            if let Some(note) = self.spec.parent_note.and_then(|note| note(&found.item)) {
                call.output.status(note);
            }
            Ok(found.id)
        });
        match found {
            Ok(id) => Ok(id),
            // It is not about the item of the command.
            Err(Error::Operational(why)) => {
                Err(Error::Operational(format!("`--{}`: {why}", self.flag)))
            }
            Err(other) => Err(other),
        }
    }
}

/// A flag of a parent without a usable name ends in `-id`.
pub(super) fn takes_only_an_id(flag: &str) -> bool {
    flag.ends_with("-id")
}

#[cfg(test)]
mod tests {
    use scm_sdk::Client;
    use serde_json::Value;

    use super::*;
    use crate::resource::{Field, IdForm, Identity, Names, Resource};
    use crate::tenant::Service;

    #[test]
    fn help_says_what_finds_the_parent() {
        let help = |flag, identity| {
            let names = Names {
                name: "groups",
                one: "group",
                about: "Groups",
            };
            let parent = Resource::new(names, identity, Service::Apps, Ok::<Client, _>)
                .fields([Field::read_only("slug")])
                .list(async |_, _| Ok(Vec::<Value>::new()))
                .finds_only("active groups");
            let parent = Parent::new(flag, false, parent.spec, parent.calls);
            parent.arg().get_help().map(ToString::to_string)
        };
        let id = Identity::id(IdForm::Uuid, "/id").named("/name");
        for (flag, identity, expected) in [
            (
                "group",
                id,
                "Name or ID of the group; a name finds only active groups",
            ),
            (
                "group",
                id.with_slug("/slug"),
                "Name, ID or slug of the group; a name or a slug finds only active groups",
            ),
            ("group-id", id.with_slug("/slug"), "ID of the group"),
        ] {
            assert_eq!(help(flag, identity).as_deref(), Some(expected));
        }
    }
}
