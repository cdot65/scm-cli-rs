//! `scm dlp data-profiles`. The service can neither delete a profile nor give its name to another one.

use clap::Arg;
use scm_sdk::Result as SdkResult;
use scm_sdk::dlp::models::AdvancedDataProfileRequest;
use scm_sdk::dlp::{DataProfileListParams, DlpClient};
use serde_json::{Value, json};

use super::{LARGEST_ANSWER, OWN_FIRST, is_of_others, page, without_nulls};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::{CREATE_PROFILE, Error, REPLACE_PROFILE};
use crate::resource::{Failure, Field, FirstPage, IdForm, Identity, Names, Resource};
use crate::sase::request;
use crate::tenant::Service;

const ONE: &str = "data profile";
const PATH: &str = "/v2/api/data-profiles";
const GRANULAR: &str = "/is_granular_data_profile";

/// The kinds of rule that the SDK knows. Each has its settings in an object with the same name.
const KNOWN_RULES: &[&str] = &["expression_tree", "multi_profile"];

/// What the service shows, and neither the vendor nor the SDK has in a request.
const UNDOCUMENTED: &[&str] = &["tags", "ai_onboarding"];

pub(super) fn data_profiles() -> Resource<DlpClient> {
    Resource::new(
        Names {
            name: "data-profiles",
            one: ONE,
            about: "Data profiles",
        },
        Identity::id(IdForm::Any, "/id").named("/name").name_is_fixed(),
        Service::Dlp,
        DlpClient::new,
    )
    .fields([
        Field::text("description", "What the profile is for"),
        Field::read_only("type").in_list(),
        // `settle` refuses the kinds that are known to change.
        Field::read_only("profile-type").in_list().must_stay(),
        Field::read_only("profile-status").heading("Status").in_list(),
        Field::read_only("version").in_list(),
        Field::boolean("granular", "Whether this is a granular profile").at(GRANULAR),
        Field::only_in_file("detection-rules").required(),
        Field::read_only("is-parent-managed").heading("Of a parent tenant"),
        Field::read_only("tags").only_in_json().must_stay(),
        Field::read_only("ai-onboarding").only_in_json().must_stay(),
        // The service writes the rules in it as text.
        Field::read_only("advance-data-patterns-rule-request").only_in_json(),
        Field::read_only("tenant-id").heading("Tenant ID").only_in_json(),
        Field::read_only("audit-metadata").only_in_json(),
    ])
    .untyped("/tags")
    .untyped("/ai_onboarding")
    .help_note(OWN_FIRST)
    .create_note(
        "Think first: nothing can delete a data profile, neither `scm` nor the service, and its name stays taken. \
         `--dry-run` checks the definition, and `get --output json` of another data profile shows its form. A new \
         profile does not get the `tags` and `ai_onboarding` of such a file, because `scm` does not send them.",
    )
    .change_help(
        "The `tags` and `ai_onboarding` of a file are not used: a profile keeps those that it has, and a new one gets \
         none from the file. Only a profile of the type `advanced` can be changed, and none can get another name.",
    )
    .own_filter(
        "type",
        Arg::new("type")
            .value_name("TYPE")
            .help("Only those of this type, such as `custom` or `predefined`"),
        "/type",
    )
    .only_shows(
        "one of Palo Alto Networks or of a parent tenant, or deleted",
        "ones of Palo Alto Networks or of a parent tenant, or deleted",
        |item| is_of_others(item, &["custom"]) || item["profile_status"] == "deleted",
    )
    // Nobody says that the list has the rules in full.
    .list_is_not_enough_to_change()
    .answers_up_to(LARGEST_ANSWER)
    .answers_with_receipt()
    .settle(settle)
    .settle_after(|_, wanted, now| {
        // This is what a profile is that does not say it.
        let is_left_out = wanted.pointer(GRANULAR).is_none_or(Value::is_null);
        if let Some(has) = now.pointer_mut(GRANULAR)
            && is_left_out
            && *has == false
        {
            *has = Value::Null;
        }
    })
    .prepare(prepare)
    .check_export(|item| match shows_rules(item) {
        true => Ok(()),
        false => Err(Error::Operational(format!("nothing was exported: {}", no_rules(item)))),
    })
    .export_note(
        "The rules name data patterns by their IDs and versions, which are others in another tenant, and `scm` does \
         not change them. So a file is for the same tenant unless you put in the right ones first: nothing can delete \
         a data profile that `import` creates.",
    )
    .list_by_page_checked(FirstPage::Zero, page::SIZE, async |dlp, query, number| {
        let mut params = DataProfileListParams::default();
        params.page = Some(number);
        params.size = Some(query.size);
        params.sort = page::sorts();
        let defaults = without_response_defaults()?;
        let answer = dlp.data_profiles().list(&params, Some(&defaults)).await?;
        let more = page::total(&answer.total_elements, &answer.extensions)?;
        Ok::<_, Failure>((answer.content, more))
    })
    .get(async |dlp, id| {
        let defaults = without_response_defaults()?;
        dlp.data_profiles().get(&id, Some(&defaults)).await
    })
    .create_checked(async |dlp, body: Value| {
        let answer = send(&dlp, "POST", None, &body).await;
        answer.map_err(|error| Failure::of_dlp(error, CREATE_PROFILE))
    })
    // Also for `update`: the PATCH of a data pattern ignores most fields without a word, so this one may too.
    .replace_checked(async |dlp, found, mut body: Value| {
        // The service needs the name, although it cannot change.
        body["name"] = found.item["name"].clone();
        for field in UNDOCUMENTED {
            let now = &found.item[*field];
            if !now.is_null() {
                body[*field] = now.clone();
            }
        }
        without_nulls(&mut body);
        let answer = send(&dlp, "PUT", Some(&found.id), &body).await;
        answer.map_err(|error| Failure::of_dlp(error, REPLACE_PROFILE))
    })
}

/// The SDK can read a rule that it does not know, and refuses to send it. So the body goes out as it is.
async fn send(dlp: &DlpClient, method: &str, id: Option<&str>, body: &Value) -> SdkResult<Value> {
    let mut request = request(dlp.client(), method, PATH, body)?;
    if let Some(id) = id {
        request = request.segment(id)?;
    }
    dlp.client().send_json(request, None).await
}

fn shows_rules(item: &Value) -> bool {
    let rules = item["detection_rules"].as_array();
    rules.is_some_and(|rules| !rules.is_empty())
}

fn no_rules(item: &Value) -> String {
    format!(
        "the service shows no `detection_rules` of the {ONE} {} ({}), as it was seen to do for the profile type \
         `basic`, so they would be lost",
        item["name"].as_str().unwrap_or_default(),
        item["id"].as_str().unwrap_or_default(),
    )
}

/// Checks the rules here and not in `prepare`, because one that the profile already has is taken as it is, whatever
/// the SDK knows of it.
fn settle(before: &mut Value, after: &mut Value, _: &Value) -> Result<(), Error> {
    if !before.is_null() && !shows_rules(before) {
        return Err(Error::Operational(format!(
            "nothing changed: {}",
            no_rules(before)
        )));
    }
    // prisma-airs-cli saw a change make a `basic` profile an `advanced` one, and no request can say the type.
    if let Some(kind) = before["profile_type"].as_str()
        && kind != "advanced"
    {
        return Err(Error::Operational(format!(
            "nothing changed: the {ONE} {} ({}) has the profile type `{kind}`, and a change can make it an `advanced` \
             one, which `scm` cannot undo",
            before["name"].as_str().unwrap_or_default(),
            before["id"].as_str().unwrap_or_default(),
        )));
    }
    let refused = |place: &str, what: &str| Err(Error::Operational(format!("`{place}` {what}")));
    if !shows_rules(after) {
        return refused("detection_rules", "must be a list with at least one rule");
    }
    let had = before["detection_rules"].as_array();
    let is_there = |rule: &Value| had.is_some_and(|had| had.contains(rule));
    let mut checked = after["detection_rules"].clone();
    let rules = checked.as_array_mut().into_iter().flatten();
    for (index, rule) in rules.enumerate() {
        let place = format!("detection_rules.{index}");
        if !rule.is_object() {
            return refused(&place, "must be an object with a `rule_type`");
        }
        let kind = rule["rule_type"].as_str().map(str::to_owned);
        let is_known = kind
            .as_deref()
            .is_none_or(|kind| KNOWN_RULES.contains(&kind));
        if is_there(rule) || !is_known {
            // Something in its place that the SDK takes, so that an error counts the others right.
            *rule = json!({"rule_type": KNOWN_RULES[0]});
        } else if let Some(kind) = kind
            && rule[&kind]
                .as_object()
                .is_none_or(serde_json::Map::is_empty)
        {
            return refused(
                &format!("{place}.{kind}"),
                "is missing or has nothing in it",
            );
        }
    }
    let mut body = json!({"name": "x", "detection_rules": checked});
    without_nulls(&mut body);
    refuse_wrong(AdvancedDataProfileRequest::SCHEMA, ONE, &body)
}

fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let name = body.get("name").and_then(Value::as_str);
    if name.is_some_and(|name| !(1..=64).contains(&name.chars().count())) {
        return Err(Error::Operational(
            "`name` must have 1 to 64 characters".into(),
        ));
    }
    without_nulls(body);
    Ok(())
}
