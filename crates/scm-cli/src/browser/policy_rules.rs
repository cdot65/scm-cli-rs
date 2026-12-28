//! What a rule of the four policies is when it is read, and what a change of one sends. `sent` alone decides what goes
//! into a request.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::{Map, Value, json};

use super::raw::{self, Place, own};
use super::written::{NAMES, id_beside, only_ids};
use crate::error::Error;
use crate::resource::{Failure, Found};

/// The parts of a scope, each with the lists that `isAny` stands for. The users who are left out are no such list.
const SCOPE: [(&str, &[&str]); 5] = [
    ("users", &["users", "userGroups"]),
    ("deviceGroups", &["deviceGroups"]),
    ("publicIps", &["publicIps"]),
    ("privateIps", &["privateIps"]),
    ("locations", &["locations"]),
];
const LEFT_OUT: [&str; 2] = ["excludedUsers", "excludedUserGroups"];
const APPLICATIONS: [&str; 5] = [
    "saas",
    "private",
    "nonWeb",
    "localDesktop",
    "applicationGroups",
];
const CONTROLS: [&str; 3] = ["controls", "dataControls", "loginControls"];
const URLS: &str = "/applications/saas/specific/urls";

/// The rule in the form that a change takes.
pub(super) fn written(mut rule: Value) -> Value {
    for list in ["users", "userGroups"].into_iter().chain(LEFT_OUT) {
        only_ids(&mut rule, &format!("/scope/users/{list}"));
    }
    only_ids(&mut rule, "/scope/deviceGroups/deviceGroups");
    for kind in ["saas", "private", "nonWeb", "localDesktop"] {
        only_ids(
            &mut rule,
            &format!("/applications/{kind}/specific/applicationIds"),
        );
    }
    only_ids(
        &mut rule,
        "/applications/applicationGroups/specific/applicationGroupIds",
    );
    // The place where the profile was before, which the service still shows and no longer wants.
    let old = rule.pointer_mut("/dataControls");
    let old = old.and_then(Value::as_object_mut);
    if let Some(profile) = old.and_then(|controls| controls.remove("dlpProfile"))
        && profile.is_object()
        && rule.pointer("/dlp/profile").is_none()
        && rule.pointer("/dlp/profileId").is_none()
    {
        if !rule["dlp"].is_object() {
            rule["dlp"] = json!({});
        }
        rule["dlp"]["profile"] = profile;
    }
    id_beside(&mut rule, "/dlp", "profile", "profileId");
    // What stands for everybody can have no list beside it, not even an empty one.
    for part in parts_of_scope(&mut rule) {
        if part.get("isAny") == Some(&Value::Bool(true)) {
            part.retain(|_, value| !is_empty_list(value));
        }
    }
    rule
}

fn parts_of_scope(rule: &mut Value) -> impl Iterator<Item = &mut Map<String, Value>> {
    let scope = rule.get_mut("scope").and_then(Value::as_object_mut);
    let parts = scope.into_iter().flatten();
    parts.filter_map(|(_, part)| part.as_object_mut())
}

fn is_empty_list(value: &Value) -> bool {
    value.as_array().is_some_and(Vec::is_empty)
}

fn has_entries(value: &Value) -> bool {
    value.as_array().is_some_and(|list| !list.is_empty())
}

/// Brings a definition to the form that is compared and sent, and refuses what cannot be meant.
pub(super) fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    let refused = |why: String| Err(Error::Operational(why));
    for (old, new) in [
        ("dlpProfileId", "profileId"),
        ("bypassDlpProfileValidation", "bypassProfileValidation"),
    ] {
        if !given["dataControls"][old].is_null() {
            return refused(format!("`dataControls.{old}` is now `dlp.{new}`"));
        }
    }
    let names = before.get(NAMES).cloned();
    if let Some(profile) = given.pointer("/dlp/profile").filter(|it| it.is_object())
        && given.pointer("/dlp/profileId").is_none()
    {
        after["dlp"]["profile"] = profile.clone();
        after["dlp"]
            .as_object_mut()
            .map(|dlp| dlp.remove("profileId"));
    }
    *after = written(after.take());
    if let Some(after) = after.as_object_mut() {
        after.remove(NAMES);
        after.extend(names.map(|names| (NAMES.to_owned(), names)));
    }
    settle_scope(after, given)?;
    settle_applications(after, given)?;
    settle_dlp(before, after, given)?;
    settle_tracking(before, after)?;
    refuse_shared_controls(before, after)?;
    if before["isBaseline"] == true {
        let kept = ["name", "description", "mode", "scope"];
        if let Some(field) = kept.iter().find(|field| before[**field] != after[**field]) {
            return refused(format!(
                "this is the default rule of its policy, and the service lets nobody change its `{field}`"
            ));
        }
    }
    Ok(())
}

fn settle_scope(after: &mut Value, given: &Value) -> Result<(), Error> {
    for (part, lists) in SCOPE {
        let asked = &given["scope"][part];
        let now = after.pointer_mut(&format!("/scope/{part}"));
        let Some(now) = now.and_then(Value::as_object_mut) else {
            continue;
        };
        if asked.is_null() || now.get("isAny") != Some(&Value::Bool(true)) {
            continue;
        }
        if let Some(list) = lists.iter().find(|list| has_entries(&asked[**list])) {
            return Err(Error::Operational(format!(
                "`scope.{part}` has `isAny: true` beside `{list}`; add `isAny: false` for only those, or leave \
                 `{list}` out for all"
            )));
        }
        now.retain(|name, _| !lists.contains(&name.as_str()));
    }
    Ok(())
}

fn settle_applications(after: &mut Value, given: &Value) -> Result<(), Error> {
    for kind in APPLICATIONS {
        let asked = &given["applications"][kind];
        let now = after.pointer_mut(&format!("/applications/{kind}"));
        let Some(now) = now.and_then(Value::as_object_mut) else {
            continue;
        };
        let is_specific = now.get("accessMode").is_none_or(|mode| mode == "specific");
        if asked.is_null() || is_specific {
            continue;
        }
        if !asked["specific"].is_null() {
            return Err(Error::Operational(format!(
                "`applications.{kind}` has `specific` beside an `accessMode` that is not `specific`"
            )));
        }
        now.remove("specific");
    }
    // The form for a new one, which says nothing more than its text.
    let urls = after.pointer_mut(URLS).and_then(Value::as_array_mut);
    for url in urls.into_iter().flatten() {
        if url["strict_mode"] != true && url["url"].is_string() {
            *url = url["url"].take();
        }
    }
    Ok(())
}

fn has_another_profile(before: &Value, after: &Value) -> bool {
    before["dlp"]["profileId"] != after["dlp"]["profileId"]
}

/// The service sets the confidence anew for another profile, and refuses one for a rule without a profile.
fn settle_dlp(before: &Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    const FIELD: &str = "detectionConfidence";
    let is_another = has_another_profile(before, after);
    if !given["dlp"][FIELD].is_null() {
        return Ok(());
    }
    let Some(dlp) = after.get_mut("dlp").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    if is_another || before["dlp"][FIELD].is_null() {
        dlp.remove(FIELD);
    } else if dlp.get(FIELD) == Some(&Value::Null) {
        return Err(Error::Operational(
            "nothing takes `dlp.detectionConfidence` away while the rule keeps its profile; `relaxed` is the default"
                .into(),
        ));
    }
    Ok(())
}

/// The service changes only what is sent of `tracking`, and takes no null in it. What does not go with a new value can
/// only go together with that one.
fn settle_tracking(before: &Value, after: &mut Value) -> Result<(), Error> {
    let Some(tracking) = after.get_mut("tracking").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    let before = &before["tracking"];
    tracking.retain(|name, value| !value.is_null() || before.get(name).is_some());
    let mut changed = tracking
        .iter()
        .filter(|(name, value)| before[name.as_str()] != **value)
        .peekable();
    let Some((name, _)) = changed.peek().copied() else {
        return Ok(());
    };
    match changed.all(|(_, value)| value.is_null()) {
        true => Err(Error::Operational(format!(
            "null alone does not take `tracking.{name}` away; give the value that it does not go with too, such as \
             another `logLevel`"
        ))),
        false => Ok(()),
    }
}

/// Nobody knows whether a change would cut the link to the control set, or change it for every rule that has it.
fn refuse_shared_controls(before: &Value, after: &Value) -> Result<(), Error> {
    if before["controlSet"].is_null() {
        return Ok(());
    }
    let mut kinds = CONTROLS.iter();
    match kinds.find(|kind| before[**kind] != after[**kind]) {
        Some(kind) => Err(Error::Operational(format!(
            "this rule has its controls from a control set, which other rules can share, and nobody has tried what a \
             change of `{kind}` does to it; change them in the web interface"
        ))),
        None => Ok(()),
    }
}

/// Evens out what the service writes in another way than it was sent, or does not show although it has it.
pub(super) fn settle_after(before: &mut Value, wanted: &mut Value, now: &mut Value) {
    if has_another_profile(before, wanted)
        && wanted["dlp"]["detectionConfidence"].is_null()
        && let Some(dlp) = now.get_mut("dlp").and_then(Value::as_object_mut)
    {
        dlp.remove("detectionConfidence");
    }
    if now["dlp"]["bypassProfileValidation"].is_null()
        && let Some(dlp) = wanted.get_mut("dlp").and_then(Value::as_object_mut)
    {
        dlp.remove("bypassProfileValidation");
    }
    if let Some(tracking) = wanted.get_mut("tracking").and_then(Value::as_object_mut) {
        tracking.retain(|name, value| *value != false || !now["tracking"][name].is_null());
    }
    if wanted["authenticationState"] == "authenticated" && now["authenticationState"].is_null() {
        now["authenticationState"] = "authenticated".into();
    }
    even_urls(wanted, now);
    for rule in [before, wanted, now] {
        for part in parts_of_scope(rule) {
            part.retain(|_, value| !is_empty_list(value));
        }
        for part in ["scope", "applications"] {
            if let Some(part) = rule.get_mut(part) {
                sort_lists(part);
            }
        }
        // Controls that were all taken away are gone as a whole.
        for controls in ["controls", "dataControls", "loginControls"] {
            if let Some(controls) = rule.get_mut(controls)
                && let Some(each) = controls.as_object()
                && each.values().all(Value::is_null)
            {
                *controls = Value::Null;
            }
        }
        let dlp = rule.get_mut("dlp");
        if let Some(dlp) = dlp.filter(|dlp| {
            let fields = dlp.as_object();
            fields.is_some_and(|fields| fields.values().all(Value::is_null))
        }) {
            *dlp = Value::Null;
        }
    }
}

/// Puts the form of the service in the place of each URL that was sent in another one.
fn even_urls(wanted: &mut Value, now: &Value) {
    let shown = now.pointer(URLS).and_then(Value::as_array);
    let wanted = wanted.pointer_mut(URLS).and_then(Value::as_array_mut);
    let (Some(shown), Some(wanted)) = (shown, wanted) else {
        return;
    };
    let mut free: Vec<&str> = shown.iter().filter_map(Value::as_str).collect();
    let mut others = Vec::new();
    for url in wanted {
        let text = url["url"].as_str().or(url.as_str());
        match free.iter().position(|one| Some(*one) == text) {
            Some(same) => *url = free.remove(same).into(),
            None => others.push(url),
        }
    }
    for url in others {
        let text = url["url"].as_str().or(url.as_str());
        let same = text.and_then(|text| free.iter().position(|one| is_stored_as(text, one)));
        if let Some(same) = same {
            *url = free.remove(same).into();
        }
    }
}

/// Whether the service could show the URL `sent` as `shown`, by what the vendor documents that it adds and changes.
fn is_stored_as(sent: &str, shown: &str) -> bool {
    let ((sent_scheme, sent), (shown_scheme, shown)) = (parts_of(sent), parts_of(shown));
    sent == shown && (sent_scheme.is_none() || sent_scheme == shown_scheme)
}

/// The scheme of a URL, if it has one, and the rest. Only the path has capitals that mean something.
fn parts_of(url: &str) -> (Option<String>, String) {
    let url = url.trim().split('?').next().unwrap_or_default();
    let (scheme, url) = match url.split_once("://") {
        Some((scheme, rest)) => (Some(scheme.to_ascii_lowercase()), rest),
        None => (None, url),
    };
    let (host, path) = url.split_at(url.find('/').unwrap_or(url.len()));
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let path = if path.len() < 2 { "/*" } else { path };
    (scheme, format!("{host}{path}"))
}

/// These lists are sets, so the service can send them in any order.
fn sort_lists(value: &mut Value) {
    match value {
        Value::Array(list) if list.iter().all(Value::is_string) => {
            list.sort_by(|one, other| one.as_str().cmp(&other.as_str()));
        }
        Value::Object(fields) => fields.values_mut().for_each(sort_lists),
        _ => {}
    }
}

/// Refuses a body with a field that the service does not take in a rule of this policy, or a text that is too long.
pub(super) fn check(body: &Value, known: &[&str], longest_name: usize) -> Result<(), Error> {
    let mut fields = body.as_object().into_iter().flat_map(Map::keys);
    if let Some(unknown) = fields.find(|field| !known.contains(&field.as_str())) {
        return Err(Error::Operational(if unknown == "positioning" {
            "a definition has no `positioning`; use `move` after `create`".into()
        } else {
            format!("`{unknown}` is no field that a rule of this policy can have in a change")
        }));
    }
    for (field, longest) in [("name", longest_name), ("description", 300)] {
        let length = body[field].as_str().map(|text| text.chars().count());
        if length.is_some_and(|length| length > longest) {
            return Err(Error::Operational(format!(
                "`{field}` must have at most {longest} characters"
            )));
        }
    }
    Ok(())
}

/// The body of the request for a new rule, or for a change of `before`. Its objects are whole, because the vendor says
/// that `access` is replaced, and does not say what becomes of a control that a change leaves out. Only of `tracking` it
/// says that what is left out stays.
fn sent(mut body: Value, before: &Value) -> Value {
    if let Some(fields) = body.as_object_mut() {
        fields.retain(|name, value| !value.is_null() || !before[name].is_null());
        for (name, value) in fields.iter_mut() {
            let Some(parts) = value.as_object_mut() else {
                continue;
            };
            // Null takes a control or the DLP profile away. Deeper it means nothing, and in these two the service does
            // not take it.
            let before = &before[name];
            let takes_null = !["access", "tracking"].contains(&name.as_str());
            parts.retain(|part, value| !value.is_null() || takes_null && !before[part].is_null());
            if name == "tracking" {
                parts.retain(|part, value| before[part] != *value);
            }
            parts.values_mut().for_each(drop_nulls);
        }
    }
    // Some tenants cannot leave out anybody, and an empty list could already be too much for them.
    if let Some(users) = body
        .pointer_mut("/scope/users")
        .and_then(Value::as_object_mut)
    {
        users.retain(|name, value| {
            !LEFT_OUT.contains(&name.as_str())
                || !is_empty_list(value)
                || has_entries(&before["scope"]["users"][name])
        });
    }
    let urls = body.pointer_mut(URLS).and_then(Value::as_array_mut);
    for url in urls.into_iter().flatten().filter(|url| url.is_string()) {
        *url = json!({"url": url.take()});
    }
    body
}

fn drop_nulls(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.retain(|_, value| !value.is_null());
            fields.values_mut().for_each(drop_nulls);
        }
        Value::Array(list) => list.iter_mut().for_each(drop_nulls),
        _ => {}
    }
}

pub(super) async fn create(
    browser: &PrismaBrowserClient,
    rules: Place,
    body: Value,
) -> Result<Value, Failure> {
    let request = rules.write(browser, "POST", Some(&sent(body, &Value::Null)))?;
    raw::send(browser, request).await.map_err(refusal)
}

pub(super) async fn update(
    browser: &PrismaBrowserClient,
    rules: Place,
    found: &Found,
    body: Value,
) -> Result<Value, Failure> {
    let request = rules.write(browser, "PATCH", Some(&sent(body, &found.item)))?;
    let answer = raw::send(browser, request.segment(&found.id)?).await;
    answer.map_err(refusal)
}

/// What the vendor says that a refusal of a rule means.
fn refusal(failure: Failure) -> Failure {
    match failure {
        Failure::Sdk(error) if error.status() == Some(501) => own(
            "nothing changed: this tenant cannot leave out users or groups from a rule (HTTP 501); take \
             `excludedUsers` and `excludedUserGroups` out of `scope.users`",
        ),
        Failure::Sdk(error) if error.status() == Some(403) => own(&format!(
            "{}; it can also mean that this tenant does not have a control that the rule names",
            crate::error::explain(&error)
        )),
        other => busy(other),
    }
}

/// The same for any change of a policy.
pub(super) fn busy(failure: Failure) -> Failure {
    match failure {
        Failure::Sdk(error) if error.status() == Some(409) => own(
            "nothing changed: somebody else is changing this policy at the same time (HTTP 409); try it again",
        ),
        other => other,
    }
}

/// The error for a default rule, if `rule` is one.
pub(super) fn refuse_default(rule: &Value, why: &str) -> Result<(), Error> {
    match rule["isBaseline"] == true {
        true => Err(Error::Operational(format!(
            "this is the default rule of its policy, {why}"
        ))),
        false => Ok(()),
    }
}
