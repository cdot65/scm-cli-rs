use std::collections::BTreeMap;

use scm_sdk::ErrorKind;
use scm_sdk::strata::setup::FolderClient;
use serde_json::Value;

use crate::error::{Error, explain};
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::tenant::Service;

const BELOW_ALL: &str = "one known cause is a folder directly below `All`, for which a real tenant answered so; it made \
                         one below `ngfw-shared`";

pub(in crate::shared) fn folders() -> Resource<FolderClient> {
    let resource = Resource::new(
        Names {
            name: "folders",
            one: "folder",
            about: "Folders for configuration",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        FolderClient::new,
    )
    .help_note(
        "The list also has the firewalls. Their type is `on-prem`, and no command here changes them.",
    )
    .fields([
        Field::text("parent", "The name of the folder that it is in")
            .required()
            .in_list(),
        Field::only_in_file("type").in_list(),
        Field::text("display-name", "The name to show for it").in_list(),
        Field::text("description", "What it is for"),
        Field::texts("label", "The name of a label")
            .at("/labels")
            .without_commas(),
        Field::only_in_file("snippets"),
        // The vendor says that only a firewall has these two.
        Field::only_in_file("model").only_if_there(),
        Field::only_in_file("serial_number").only_if_there(),
        // What the service finds below. An old copy that goes back could move something.
        Field::read_only("children").only_in_json(),
    ])
    .untyped("/children")
    .prepare(refuse_new_firewall)
    .create_note(
        "`--parent` has to be a folder that is there, by its exact name. The new folder inherits from it. On the one \
         tenant where this was tried, the service answered HTTP 500 for a new folder directly below `All`, and made \
         one below `ngfw-shared`.",
    )
    .change_help(
        "A new `parent` moves the folder with everything below it, folders and firewalls. They then inherit from \
         the new place and no longer from the old one, which can change the rules that apply to them.",
    )
    .difference_note(says_a_move)
    // `import` does nothing with them, and there can be firewalls among them.
    .settle_export(|folder| {
        if let Some(fields) = folder.as_object_mut() {
            fields.remove("children");
        }
    })
    .only_shows("a firewall", "firewalls", is_firewall)
    .check_among_all("/parent", check_parent)
    .delete_help(
        "The service does not delete a folder that has another one below it, so delete those first. It answers as if it \
         had, so scm looks for the folder afterwards, and it is an error if it is still there. What the service does \
         with firewalls below the folder, and with what lives in it, is not known, so look first with `--dry-run`.",
    )
    .delete_warning_among_all(what_is_below);
    changing_calls!(reading_calls!(resource))
        .create_checked(async |client, body| {
            let made = client.create(&body, None).await;
            made.map_err(|error| {
                // The status alone could also be that of an answer that broke off, after which `import` stops.
                let is_answer = error.kind() == ErrorKind::Http && error.status() == Some(500);
                if is_answer && body.parent == "All" {
                    Error::from(error).with_advice(BELOW_ALL).into()
                } else {
                    Failure::from(error)
                }
            })
        })
        .delete_checked(async |client, found| {
            refuse_cloud(&found.item)?;
            client.delete(&found.id, None).await?;
            is_gone(client.get(&found.id, None).await)
        })
}

/// Takes what the service answers for a folder after it took its deletion. A real tenant answered HTTP 200 for one with
/// another folder below it, and deleted nothing (2026-12-28).
fn is_gone<T>(read: Result<T, scm_sdk::Error>) -> Result<(), Error> {
    let problem = match read {
        Err(error) if error.kind() == ErrorKind::Http && error.status() == Some(404) => {
            return Ok(());
        }
        Ok(_) => "nothing was deleted: the service took the request, but the folder is still there; one known cause is \
                  a folder below it, which has to be deleted first"
            .into(),
        Err(error) => format!(
            "the service took the request, but it is not known whether the folder is gone: {}; look with `folders get`",
            explain(&error)
        ),
    };
    Err(Error::Operational(problem))
}

/// The vendor's specification has the type `on-prem` for a firewall, and says that only one has a serial number or a
/// model. It does not say that of `device_only`.
pub(in crate::shared) fn is_firewall(entry: &Value) -> bool {
    let has = |field| !text(entry, field).trim().is_empty();
    entry["type"] == "on-prem" || has("serial_number") || has("model")
}

fn refuse_new_firewall(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    if is_firewall(body) {
        return Err(Error::Operational(
            "an entry with the `type` `on-prem`, a `serial_number` or a `model` is a firewall, and scm makes only \
             folders"
                .into(),
        ));
    }
    Ok(())
}

/// The type `cloud` is for a part of Prisma Access.
fn refuse_cloud(folder: &Value) -> Result<(), Error> {
    if folder["type"] == "cloud" {
        return Err(Error::Operational(
            "nothing was deleted: the folder has the type `cloud`, so it is a part of Prisma Access".into(),
        ));
    }
    Ok(())
}

fn text<'a>(folder: &'a Value, field: &str) -> &'a str {
    folder[field].as_str().unwrap_or_default()
}

/// Fails unless the parent of `after` is another folder of `all`, and not one below it. The service names a parent by
/// its name, so names are all there is to compare.
fn check_parent(all: &[Value], before: Option<&Value>, after: &Value) -> Result<(), Error> {
    let refuse = |why: &str| Err(Error::Operational(why.into()));
    let called = |name: &str| {
        let mut folders = all.iter().filter(|entry| !is_firewall(entry));
        folders.find(|folder| text(folder, "name") == name)
    };
    let parent = text(after, "parent");
    if parent.is_empty() {
        return refuse("a folder needs a `parent`");
    }
    let Some(mut above) = called(parent) else {
        return refuse(if all.iter().any(|entry| text(entry, "name") == parent) {
            "`parent` names a firewall, and a folder can only be in a folder"
        } else {
            "there is no folder with the name in `parent`, which has to be exact; `folders list` shows them, and in a \
             file for `import` a new one has to come before those in it"
        });
    };
    let own = before.map(|before| text(before, "name"));
    // No way up is longer than the list, unless the folders of the service form a circle.
    for _ in all {
        if own == Some(text(above, "name")) {
            return refuse(
                "`parent` is the folder itself or one below it, and a folder cannot be below itself",
            );
        }
        match called(text(above, "parent")) {
            Some(next) => above = next,
            None => return Ok(()),
        }
    }
    refuse(
        "the folders above the one in `parent` form a circle, so scm cannot tell what a move does",
    )
}

fn says_a_move(before: &Value, after: &Value) -> Option<String> {
    (before["parent"] != after["parent"]).then(|| {
        "this moves the folder with everything below it, which then inherits from the new place and no longer from the \
         old one"
            .into()
    })
}

/// What is right below `folder`, from the parents in the list and from what the service has in the folder.
fn what_is_below(all: &[Value], folder: &Value) -> Result<Option<String>, Error> {
    refuse_cloud(folder)?;
    let children = folder["children"].as_array().into_iter().flatten();
    let name = text(folder, "name");
    let below = all.iter().filter(|entry| text(entry, "parent") == name);
    let mut kinds = BTreeMap::new();
    for entry in below.chain(children) {
        // One of the two may say less of it.
        *kinds.entry(text(entry, "name")).or_default() |= is_firewall(entry);
    }
    let firewalls = kinds.values().filter(|is_firewall| **is_firewall).count();
    let folders = kinds.len() - firewalls;
    let stays = if folders > 0 {
        ", and the service does not delete a folder that has another one below it"
    } else {
        ""
    };
    let counts = [(folders, "folder"), (firewalls, "firewall")];
    let counts = counts.into_iter().filter(|(count, _)| *count > 0);
    let counts: Vec<_> = counts
        .map(|(count, one)| format!("{count} {one}{}", if count == 1 { "" } else { "s" }))
        .collect();
    Ok(
        (!counts.is_empty())
            .then(|| format!("with {} right below it{stays}", counts.join(" and "))),
    )
}
