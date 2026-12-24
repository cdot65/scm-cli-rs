//! The settings of a rule in a security group. The SDK would send any, also those that the service does not know.

use serde_json::{Value, json};

use crate::error::Error;
use crate::resource::IdForm;

/// Where a new group has the settings of its rules.
pub(in crate::airs) const RULES: &str = "rule_configurations";

/// What a change of a rule instance takes.
const CHANGED: [&str; 2] = ["state", "field_values"];

pub(in crate::airs) const STATES: [&str; 3] = ["DISABLED", "ALLOWING", "BLOCKING"];

/// The values that a rule can have, each a list of texts. The descriptions in the vendor's documents leave the
/// last one out, but their list of names has it.
const FIELD_VALUES: [&str; 6] = [
    "approved_formats",
    "approved_locations",
    "approved_licenses",
    "deny_orgs",
    "denied_org_models",
    "approved_org_models",
];

/// Whether `rule` has nothing that the service would not know.
pub(in crate::airs) fn is_known(rule: &Value) -> bool {
    let mut settings = rule.as_object().into_iter().flatten();
    settings.all(|(key, value)| match key.as_str() {
        "state" => value.is_null() || value.as_str().is_some_and(|state| STATES.contains(&state)),
        "field_values" => value.as_object().is_some_and(|values| {
            values.iter().all(|(name, value)| {
                let texts = value.as_array();
                FIELD_VALUES.contains(&name.as_str())
                    && texts.is_some_and(|texts| texts.iter().all(Value::is_string))
            })
        }),
        _ => false,
    })
}

/// What [`is_known`] accepts, for an error.
pub(in crate::airs) fn known() -> String {
    format!(
        "`state` ({}) and its `field_values`, which take only lists of texts, named {}",
        STATES.join(", "),
        FIELD_VALUES.map(|name| format!("`{name}`")).join(", ")
    )
}

/// Refuses settings of rules in a new group or member that would not count as they are meant.
pub(in crate::airs) fn refuse_unknown_rules(body: &Value) -> Result<(), Error> {
    let mut rules = body[RULES].as_object().into_iter().flatten();
    if rules.all(|(id, rule)| IdForm::Uuid.fits(id) && is_known(rule)) {
        return Ok(());
    }
    Err(Error::Operational(format!(
        "`{RULES}` must have the ID of each rule, with nothing but its {}",
        known()
    )))
}

/// Completes a change with what the rule instance has, because nobody says whether the service keeps what is
/// left out. If that is not known, or is something that the service may refuse or drop, nothing is sent.
pub(in crate::airs) fn complete(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    refuse_others(body, &CHANGED, "rule instance")?;
    if let (Some(fields), Some(current)) = (body.as_object_mut(), current) {
        for field in CHANGED {
            let now = current.get(field).filter(|now| !now.is_null());
            let now = now.ok_or_else(|| {
                Error::Operational(format!(
                    "the service did not say what `{field}` of the rule instance is, and a change could lose it"
                ))
            })?;
            if !is_known(&json!({field: now})) {
                return Err(Error::Operational(format!(
                    "the service has something in `{field}` of the rule instance that scm does not know, and a \
                     change could lose it"
                )));
            }
            fields.entry(field).or_insert_with(|| now.clone());
        }
    }
    if body["state"].is_null() || !is_known(body) {
        return Err(Error::Operational(format!(
            "with this change, the rule instance would have something else than a {}",
            known()
        )));
    }
    Ok(())
}

/// Refuses a field of `body` that is not one of those `taken` for `one`, such as `security group`.
pub(in crate::airs) fn refuse_others(body: &Value, taken: &[&str], one: &str) -> Result<(), Error> {
    let mut fields = body.as_object().into_iter().flat_map(|body| body.keys());
    let other = fields.find(|field| !taken.contains(&field.as_str()));
    other.map_or(Ok(()), |field| {
        Err(Error::Operational(format!(
            "the service does not take the field `{field}` in the {one}"
        )))
    })
}

/// The value of a flag that takes the ID of a rule.
pub(in crate::airs) fn rule_id(text: &str) -> Result<String, &'static str> {
    let is_id = IdForm::Uuid.fits(text);
    is_id.then(|| text.to_owned()).ok_or("not the ID of a rule")
}
