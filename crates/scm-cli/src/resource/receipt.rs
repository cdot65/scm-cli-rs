//! What an item is after a write whose answer is only a receipt (see
//! [`Resource::answers_with_receipt`](super::Resource::answers_with_receipt)).
//!
//! Once the receipt is there, the write was made. So every error from here on says that first.

use serde_json::Value;

use super::api::{Failure, Found, Link};
use super::describe::{IdForm, spell};
use super::item;
use super::run::{Call, Change, SendError, answer_or};
use crate::error::{Error, explain};

impl Call<'_> {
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
        let id = self.id_of(answer);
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
        self.refuse_difference(&done, &Value::Null, body, &now)?;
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
        let (is_general, why) = match self.read_one(link, id).await {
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

    /// What is wrong with an item that is `now` there, if it should be `result` and was `before`. That is null for
    /// a new item, to which the service may add fields, also inside its objects.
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
            if is_same_or_more(result.get(name), now.get(name), is_new)
                || (is_new && now.get(name).is_none() && self.may_be_missing(name))
            {
                continue;
            }
            let is_named = is_new || !is_same(before.get(name), result.get(name));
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
    is_same_or_more(one, other, false)
}

/// The same, but if `may_have_more`, the objects in `other` can have fields that are not in `one`.
pub(crate) fn is_same_or_more(
    one: Option<&Value>,
    other: Option<&Value>,
    may_have_more: bool,
) -> bool {
    let is_nothing = |value: Option<&Value>| match value {
        None | Some(Value::Null) => true,
        Some(value) => value == "",
    };
    match (one, other) {
        (Some(Value::Object(one)), Some(Value::Object(other))) => {
            let more = other.keys().filter(|_| !may_have_more);
            let mut names = one.keys().chain(more);
            names.all(|name| is_same_or_more(one.get(name), other.get(name), may_have_more))
        }
        (Some(Value::Array(one)), Some(Value::Array(other))) => {
            let mut pairs = one.iter().zip(other);
            one.len() == other.len()
                && pairs.all(|(one, other)| is_same_or_more(Some(one), Some(other), may_have_more))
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
}
