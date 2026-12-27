//! What an item is after a write whose answer is only a receipt (see
//! [`Resource::answers_with_receipt`](super::Resource::answers_with_receipt)).
//!
//! Once the receipt is there, the write was made. So every error from here on says that first.

use serde_json::{Map, Value};

use super::api::{Failure, Found, Link};
use super::describe::{IdForm, Kind, spell};
use super::item;
use super::page::Want;
use super::run::{Call, Change, LOOK_FIRST, SendError, answer_or};
use crate::error::{Error, explain};

impl Call<'_> {
    /// Makes a new item from `body`. If the answer has nothing, not even an ID, the one that is returned here has the
    /// ID of the item that was not there before. See
    /// [`Resource::finds_new_by_name`](super::Resource::finds_new_by_name).
    pub(super) async fn create_new(&self, link: &Link, body: &Value) -> Result<Value, Failure> {
        let identity = self.spec.identity.filter(|_| self.spec.finds_new);
        let Some(identity) = identity else {
            return self.api.create(link, body.clone()).await;
        };
        let before = self.ids_of_name(link, body).await;
        let before = before.map_err(|error| error.before_the_change("nothing was created"))?;
        self.api.create(link, body.clone()).await?;
        self.has_changed.set(true);
        let error = |why: &str| {
            Failure::Own(Error::Operational(format!(
                "the service took the request to create {}, but {why}; {LOOK_FIRST}",
                self.label(body)
            )))
        };
        let after = self.ids_of_name(link, body).await;
        let mut new = after.map_err(|why| error(&format!("its list could not be read: {why}")))?;
        new.retain(|id| !before.contains(id));
        match new.as_slice() {
            [id] => {
                let mut answer = Value::Object(Map::new());
                item::set(&mut answer, identity.key, id.as_str().into());
                Ok(answer)
            }
            [] => Err(error("its list does not have a new one of that name")),
            several => Err(error(&format!(
                "its list has {} new ones of that name (IDs {}), so scm cannot tell which one it is",
                several.len(),
                several.join(", ")
            ))),
        }
    }

    /// The IDs of all items that have the name of `body`.
    async fn ids_of_name(&self, link: &Link, body: &Value) -> Result<Vec<String>, Error> {
        let name = self.name_of(body);
        let is_same = |item: &Value| self.name_of(item) == name;
        let want = Want {
            name: name.clone(),
            filter: Some(&is_same),
            ..Want::all(None)
        };
        let items = self.read(link, want).await?.items;
        Ok(items.iter().filter_map(|item| self.id_of(item)).collect())
    }

    /// The item that `create` made from `body`.
    pub(super) async fn after_create(
        &self,
        link: &Link,
        body: &Value,
        answer: &Value,
    ) -> Result<Value, SendError> {
        if !self.spec.has_receipts {
            return Ok(answer_or(answer, body).clone());
        }
        let place = self.place("in");
        let Some(identity) = self.spec.identity else {
            return Ok(body.clone());
        };
        let form = identity.form.unwrap_or(IdForm::Any);
        // A name is what was sent, whatever the answer has, unless the service gives another one.
        let id = self.id_of(if identity.form.is_some() || self.spec.names_new {
            answer
        } else {
            body
        });
        let Some(id) = id.filter(|id| !id.trim().is_empty() && form.fits(id)) else {
            return Err(done_but(
                false,
                format!(
                    "the service created {}{place}, but sent no ID for it, so what it has now is not known; look \
                     at it with `get` before you try again",
                    self.label(body)
                ),
            ));
        };
        let mut made = body.clone();
        item::set(&mut made, identity.key, id.as_str().into());
        let done = format!("the service created {}{place}", self.label(&made));
        let now = self.read_after(link, &id, &done).await?;
        self.refuse_difference(&done, &Value::Null, &made, &now)?;
        Ok(now)
    }

    /// The item after `change`, or nothing if the answer to that is the item itself.
    pub(super) async fn after_receipt(
        &self,
        link: &Link,
        found: &Found,
        change: &Change,
    ) -> Result<Option<Value>, SendError> {
        if !self.spec.has_receipts {
            return Ok(None);
        }
        let label = self.label(&found.item);
        let done = format!("the service changed {label}{}", self.place("in"));
        let now = self.read_after(link, &found.id, &done).await?;
        self.refuse_other_secret(&done, &found.item, &change.body, &now)?;
        self.refuse_difference(&done, &found.item, &change.result, &now)?;
        Ok(Some(now))
    }

    fn refuse_difference(
        &self,
        done: &str,
        before: &Value,
        result: &Value,
        now: &Value,
    ) -> Result<(), SendError> {
        let Some(problem) = self.difference(before, result, now) else {
            return Ok(());
        };
        let error = format!("{done}, but {problem}; look at it with `get`");
        // The next change could lose the same.
        Err(done_but(true, error))
    }

    /// Fails if a secret that was not in `sent` is no longer the one that it was, as far as the service shows.
    fn refuse_other_secret(
        &self,
        done: &str,
        before: &Value,
        sent: &Value,
        now: &Value,
    ) -> Result<(), SendError> {
        let mut fingerprints = self.spec.fingerprints.iter();
        let lost = fingerprints.find(|(secret, shown)| {
            !item::is_set(sent, secret)
                && item::is_set(before, shown)
                && !is_same(before.pointer(shown), now.pointer(shown))
        });
        let Some((secret, shown)) = lost else {
            return Ok(());
        };
        let mut fields = self.spec.fields.iter();
        let has_flag = fields.any(|field| field.pointer == *secret);
        let (secret, shown) = (spell(secret), spell(shown));
        let advice = if has_flag {
            format!("look at it with `get`, and give `{secret}` again")
        } else {
            "look at it with `get`; no command of scm can give it back".into()
        };
        // The next change could lose the same.
        Err(done_but(
            true,
            format!(
                "{done}, but `{shown}` is not what it was, so its `{secret}` may be lost, although nothing was to \
                 change it; {advice}"
            ),
        ))
    }

    async fn read_after(&self, link: &Link, id: &str, done: &str) -> Result<Value, SendError> {
        let (is_general, why) = match self.read_again(link, id).await {
            Ok(Some(item)) => return Ok(item),
            Ok(None) => (false, "the service does not find it".to_owned()),
            Err(failure) => {
                let is_general = failure.is_general();
                let why = match failure {
                    // Without the words for a request that may have changed something: this one only reads.
                    Failure::Sdk(error) => explain(&error),
                    other => Error::from(other).to_string(),
                };
                (is_general, why)
            }
        };
        Err(done_but(
            is_general,
            self.with_way_out(format!(
                "{done}, but what it has now is not known, because it could not be read again: {why}; look at it \
                 with `get` before you try again"
            )),
        ))
    }

    async fn read_again(&self, link: &Link, id: &str) -> Result<Option<Value>, Failure> {
        if self.api.offers().get {
            return self.read_one(link, id).await;
        }
        let mut items = self.read(link, Want::all(None)).await?.items;
        items.retain(|item| self.id_of(item).as_deref() == Some(id));
        if items.len() > 1 {
            return Err(Error::Operational("the list has several of that name".into()).into());
        }
        Ok(items.pop())
    }

    /// What is wrong with an item that is `now` there, if it should be `result` and was `before`. That is null for
    /// a new item. The service may add fields of its own to the item, and to what the user has changed: that takes
    /// nothing away. But a field that a user can set must not come by itself. Inside an object that the user has
    /// changed, `settle_after` has to put null in `result` for each such field.
    fn difference(&self, before: &Value, result: &Value, now: &Value) -> Option<String> {
        let is_new = before.is_null();
        let mut items = [before, result, now].map(Value::clone);
        if let Some(settle) = self.spec.settle_after {
            let [before, result, now] = &mut items;
            settle(before, result, now);
        }
        let [before, result, now] = items.map(|item| self.comparable(&item, before));
        let fields = result.as_object()?;
        let more = now.as_object()?.keys();
        let more = more.filter(|name| !is_new && !fields.contains_key(*name));
        let (mut lost, mut wrong) = (Vec::new(), Vec::new());
        for name in fields.keys().chain(more) {
            let (had, asked, has) = (before.get(name), result.get(name), now.get(name));
            let is_named = is_new || !is_same(had, asked);
            let had: Vec<&Value> = had.into_iter().collect();
            if compare(asked, has, is_named.then_some(&had))
                || (is_new && has.is_none() && self.may_be_missing(name))
                || ([before.get(name), result.get(name)]
                    .into_iter()
                    .all(is_nothing)
                    && !self.can_be_set(name))
            {
                continue;
            }
            let place = if is_named { &mut wrong } else { &mut lost };
            place.push(format!("`{name}`"));
        }
        let problems = [
            (lost, "not what it was, although nothing was to change it"),
            (wrong, "not what was asked for"),
        ];
        let problems = problems.into_iter().filter(|(names, _)| !names.is_empty());
        let problems = problems.map(|(names, what)| format!("{} is {what}", names.join(", ")));
        let problems: Vec<String> = problems.collect();
        (!problems.is_empty()).then(|| problems.join(", and "))
    }

    /// Whether a user can give this field of the item itself.
    fn can_be_set(&self, name: &str) -> bool {
        let mut fields = self.spec.fields.iter();
        fields.any(|field| !matches!(field.kind, Kind::ReadOnly) && field.pointer[1..] == *name)
    }

    /// Whether the service takes this field and never returns it.
    fn may_be_missing(&self, name: &str) -> bool {
        let mut fields = self.spec.fields.iter();
        fields.any(|field| field.only_if_there && field.pointer[1..] == *name)
    }

    /// What a change can send of `item`, and what must stay although it cannot be sent. In the place of a secret is only that there is one, and nothing for one
    /// that the item did not have `before`, because a service may never return it.
    fn comparable(&self, item: &Value, before: &Value) -> Value {
        let mut body = self.new_body(item);
        for field in self.spec.fields.iter().filter(|field| field.must_stay) {
            if let Some(value) = item.pointer(&field.pointer) {
                item::set(&mut body, &field.pointer, value.clone());
            }
        }
        let mut item = self.hide(&body);
        for pointer in self.all_secrets(&item) {
            if !item::is_set(before, &pointer)
                && let Some(secret) = item.pointer_mut(&pointer)
            {
                *secret = Value::Null;
            }
        }
        item
    }
}

fn done_but(is_general: bool, error: String) -> SendError {
    SendError {
        is_general,
        error: Error::Operational(error),
    }
}

/// Whether both mean the same. A service may leave out what is null or empty, and write a number in another way.
pub(crate) fn is_same(one: Option<&Value>, other: Option<&Value>) -> bool {
    compare(one, other, None)
}

/// The same, but if `may_have_more`, the objects in `other` can have fields that are not in `one`.
pub(crate) fn is_same_or_more(
    one: Option<&Value>,
    other: Option<&Value>,
    may_have_more: bool,
) -> bool {
    compare(one, other, may_have_more.then_some(&[]))
}

fn is_nothing(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(value) => value == "",
    }
}

/// The objects in `other` can have no more fields than those in `one`. With `had`, which is what was there before, they
/// can, but for one that was there: that should have gone.
fn compare(one: Option<&Value>, other: Option<&Value>, had: Option<&[&Value]>) -> bool {
    match (one, other) {
        (Some(Value::Object(one)), Some(Value::Object(other))) => {
            let more = other.keys().filter(|name| !one.contains_key(*name));
            let mut names = one.keys().chain(more);
            names.all(|name| {
                let had = had.map(|had| {
                    let values = had.iter().filter_map(|had| had.get(name));
                    values.filter(|value| !value.is_null()).collect()
                });
                let is_added = !one.contains_key(name) && had.as_ref().is_some_and(Vec::is_empty);
                is_added || compare(one.get(name), other.get(name), had.as_deref())
            })
        }
        (Some(Value::Array(one)), Some(Value::Array(other))) => {
            // Nothing says which entry was which.
            let had: Option<Vec<&Value>> = had.map(|had| {
                let lists = had.iter().filter_map(|had| had.as_array());
                lists.flatten().collect()
            });
            let mut pairs = one.iter().zip(other);
            one.len() == other.len()
                && pairs.all(|(one, other)| compare(Some(one), Some(other), had.as_deref()))
        }
        (Some(Value::Number(one)), Some(Value::Number(other))) => {
            one == other || ((one.is_f64() || other.is_f64()) && one.as_f64() == other.as_f64())
        }
        _ => one == other || (is_nothing(one) && is_nothing(other)),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_what_means_the_same_is_the_same() {
        let same = |one: Value, other: Value| is_same(Some(&one), Some(&other));
        assert!(is_same(None, Some(&Value::Null)));
        assert!(is_same(Some(&json!("")), None));
        assert!(same(json!(2), json!(2.0)));
        assert!(same(json!({"a": [1, {"b": null}]}), json!({"a": [1, {}]})));
        assert!(!same(json!([1]), json!([1, null])));
        assert!(!same(json!(false), json!(null)));
        assert!(!same(json!([]), json!(null)));
        assert!(!same(json!("2"), json!(2)));
        // As floats they would be equal.
        let large = 9_007_199_254_740_993_u64;
        assert!(!same(json!(large), json!(large - 1)));
    }

    #[test]
    fn a_new_item_can_have_more_fields_but_no_other_ones() {
        let fits = |asked: Value, now: Value| is_same_or_more(Some(&asked), Some(&now), true);
        let asked = json!({"a": [{"b": 1}], "c": {"d": "x"}});
        let more = json!({"a": [{"b": 1, "id": 7}], "c": {"d": "x", "e": true}, "f": 2});
        assert!(fits(asked.clone(), more.clone()));
        assert!(!is_same(Some(&asked), Some(&more)));
        assert!(!fits(more, asked.clone()));
        assert!(!fits(
            asked.clone(),
            json!({"a": [{"b": 2}], "c": {"d": "x"}})
        ));
        assert!(!fits(asked, json!({"a": [{"b": 1}, {}], "c": {"d": "x"}})));
    }

    #[test]
    fn what_was_there_before_and_should_have_gone_is_not_added() {
        let had = json!({"a": [{"b": 1}, {"b": 2, "berth": "east"}], "c": {"d": "x", "e": null}});
        let kept = |asked: Value, now: Value| compare(Some(&asked), Some(&now), Some(&[&had]));
        let asked = json!({"a": [{"b": 3}], "c": {}});
        assert!(kept(
            asked.clone(),
            json!({"a": [{"b": 3, "id": 7}], "c": {"e": true}})
        ));
        assert!(!kept(
            asked.clone(),
            json!({"a": [{"b": 3}], "c": {"d": "x"}})
        ));
        assert!(!kept(
            asked.clone(),
            json!({"a": [{"b": 3, "berth": "east"}], "c": {}})
        ));
        assert!(!kept(asked, json!({"a": [{}], "c": {}})));
    }
}
