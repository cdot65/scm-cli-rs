//! The settings of a rule in a security group. The SDK would send any, also those that the service does not know.

use serde_json::Value;

use crate::error::Error;
use crate::resource::IdForm;

pub(super) const STATES: [&str; 3] = ["DISABLED", "ALLOWING", "BLOCKING"];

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
pub(super) fn is_known(rule: &Value) -> bool {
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
pub(super) fn known() -> String {
    format!(
        "`state` ({}) and its `field_values`, which take only lists of texts, named {}",
        STATES.join(", "),
        FIELD_VALUES.map(|name| format!("`{name}`")).join(", ")
    )
}

/// Refuses a field of `body` that is not one of those `taken` for `one`, such as `security group`.
pub(super) fn refuse_others(body: &Value, taken: &[&str], one: &str) -> Result<(), Error> {
    let mut fields = body.as_object().into_iter().flat_map(|body| body.keys());
    let other = fields.find(|field| !taken.contains(&field.as_str()));
    other.map_or(Ok(()), |field| {
        Err(Error::Operational(format!(
            "the service does not take the field `{field}` in the {one}"
        )))
    })
}

/// The value of a flag that takes the ID of a rule.
pub(super) fn rule_id(text: &str) -> Result<String, &'static str> {
    let is_id = IdForm::Uuid.fits(text);
    is_id.then(|| text.to_owned()).ok_or("not the ID of a rule")
}
