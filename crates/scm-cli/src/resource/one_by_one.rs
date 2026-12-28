//! Adds single texts to a list and removes some, for a [`Field::one_by_one`]. Only `update` does so, with the list
//! that it has just read.

use clap::{Arg, ArgAction};
use serde_json::Value;

use super::api::Link;
use super::describe::{Field, spell};
use super::item;
use super::run::Call;
use crate::error::Error;

impl Field {
    fn add_flag(&self) -> String {
        format!("add-{}", self.flag)
    }

    fn remove_flag(&self) -> String {
        format!("remove-{}", self.flag)
    }

    fn refuse_both(&self, add: &[String], remove: &[String]) -> Result<(), Error> {
        if !add.iter().any(|text| remove.contains(text)) {
            return Ok(());
        }
        Err(Error::Usage(format!(
            "`--{}` and `--{}` have the same name",
            self.add_flag(),
            self.remove_flag()
        )))
    }

    /// The IDs of the flags for single texts, if it has them.
    pub(super) fn single_flag_ids(&self) -> Vec<String> {
        if self.one_by_one {
            vec![self.add_flag(), self.remove_flag()]
        } else {
            vec![]
        }
    }

    /// These flags. They go with each other, but not with one of `others`, which say what the whole list is or what
    /// takes its place.
    pub(super) fn single_flags(&self, others: &[String]) -> Vec<Arg> {
        let about = ["Add this to the list", "Remove this from the list"];
        let ids = self.single_flag_ids().into_iter().zip(about);
        ids.map(|(id, about)| {
            Arg::new(id.clone())
                .long(id)
                .value_name("TEXT")
                .action(ArgAction::Append)
                .conflicts_with_all(others)
                .help(format!(
                    "{about} of `--{}` and keep the others; can be repeated",
                    self.flag
                ))
        })
        .collect()
    }
}

/// What to add to one list and what to remove from it.
pub(super) struct Singles<'a> {
    field: &'a Field,
    add: Vec<String>,
    remove: Vec<String>,
}

impl<'a> Call<'a> {
    /// What the flags for single texts say.
    pub(super) fn typed_singles(&self) -> Result<Vec<Singles<'a>>, Error> {
        let mut found = Vec::new();
        for field in self.spec.fields.iter().filter(|field| field.one_by_one) {
            let typed = |flag: String| {
                let mut texts: Vec<String> = Vec::new();
                for text in self.matches.get_many::<String>(&flag).into_iter().flatten() {
                    if !texts.contains(text) {
                        texts.push(text.clone());
                    }
                }
                self.refuse_odd_names(field, &flag, &texts)?;
                Ok::<_, Error>(texts)
            };
            let (add, remove) = (typed(field.add_flag())?, typed(field.remove_flag())?);
            field.refuse_both(&add, &remove)?;
            if !(add.is_empty() && remove.is_empty()) {
                found.push(Singles { field, add, remove });
            }
        }
        Ok(found)
    }

    /// The same `singles` with the ID in the place of each name, if the list has the IDs of items of another resource.
    pub(super) async fn find_singles(
        &self,
        link: &Link,
        current: &Value,
        singles: &[Singles<'a>],
    ) -> Result<Vec<Singles<'a>>, Error> {
        let mut found = Vec::new();
        for Singles { field, add, remove } in singles {
            let mut references = self.spec.references.iter();
            let reference = references.find(|one| one.is_list && one.at == field.pointer);
            let ids = async |typed: &[String], flag: String| match reference {
                Some(reference) => {
                    let source = format!("--{flag}");
                    reference.ids_of(self, link, current, typed, &source).await
                }
                None => Ok(typed.to_vec()),
            };
            let add = ids(add, field.add_flag()).await?;
            let remove = ids(remove, field.remove_flag()).await?;
            // An ID and a name can mean the same item.
            field.refuse_both(&add, &remove)?;
            found.push(Singles { field, add, remove });
        }
        Ok(found)
    }

    /// Puts the whole list that `singles` make of the one in `current` into `given`. Returns what to say about those
    /// that change nothing.
    pub(super) fn settle_singles(
        &self,
        singles: &[Singles<'_>],
        current: &Value,
        given: &mut Value,
    ) -> Result<Vec<String>, Error> {
        let mut notes = Vec::new();
        for Singles { field, add, remove } in singles {
            let at = spell(&field.pointer);
            let mut others = self.spec.fields.iter().filter(|other| {
                let is_other = other.group == field.group && other.flag != field.flag;
                field.group.is_some() && is_other && item::is_set(current, &other.pointer)
            });
            let has = match (others.next(), current.pointer(&field.pointer)) {
                (None, Some(Value::Array(list))) => Ok(list),
                (None, _) => Err(format!("no list in `{at}`")),
                (Some(other), _) => {
                    let other = spell(&other.pointer);
                    Err(format!("`{other}` in the place of `{at}`"))
                }
            };
            let list = has.map_err(|has| {
                Error::Operational(format!(
                    "the {} has {has}, so nothing can be added or removed; `--{}` gives it a whole list",
                    self.spec.names.one, field.flag
                ))
            })?;
            let has = |text: &&String| list.iter().any(|there| there == text.as_str());
            let (there, new): (Vec<&String>, Vec<&String>) = add.iter().partition(has);
            let missing: Vec<&String> = remove.iter().filter(|text| !has(text)).collect();
            for (names, what) in [(there, "already in"), (missing, "not in")] {
                if !names.is_empty() {
                    let names: Vec<&str> = names.into_iter().map(String::as_str).collect();
                    notes.push(format!("{what} `{at}`: {}", names.join(", ")));
                }
            }
            let stays = |there: &&Value| !remove.iter().any(|text| *there == text.as_str());
            let mut list: Vec<Value> = list.iter().filter(stays).cloned().collect();
            list.extend(new.into_iter().map(|text| text.as_str().into()));
            item::set(given, &field.pointer, list.into());
        }
        Ok(notes)
    }
}
