//! `scm dlp incidents`: what Enterprise DLP found and somebody has to look at.
//!
//! A real tenant had none on 2026-12-28, so all about their fields comes from the documents of the vendor. That is why
//! the answers are read without the types of the SDK, which refuse a whole page for one field of another type.

use std::time::Duration;

use clap::{Arg, ArgAction, ArgMatches, builder::PossibleValuesParser};
use scm_sdk::data::Patch;
use scm_sdk::dlp::DlpClient;
use scm_sdk::dlp::models::api_v1::{IncidentUpdateDetails, IncidentUpdateRequest};
use scm_sdk::{Client, RawRequest};
use serde_json::{Value, json};
use time::OffsetDateTime;

use super::content::{self, Known, Parted, part};
use super::failed;
use crate::error::Error;
use crate::flags;
use crate::resource::{CursorPage, Failure, Field, IdForm, Identity, Names, Query, Resource};
use crate::sase::request;
use crate::shortcut::Program;
use crate::tenant::Service;
use crate::wait::{Look, until_done};

const PATH: &str = "/v4/api/incidents";

/// The most incidents on one page, as the vendor documents it.
const MOST: u32 = 1000;

/// How long a search may take.
const LONGEST: Duration = Duration::from_secs(60);

/// The words of `--severity`, from the 5 of the service to its 1.
const SEVERITIES: [&str; 5] = ["critical", "high", "medium", "low", "informational"];

/// The fields of an incident in a list, as the vendor documents them.
const LISTED: &[Known] = &[
    ("incident_id", &[]),
    ("action", &[]),
    ("asset_name", &[]),
    ("assignee_email", &[]),
    ("assignee_id", &[]),
    ("assignee_name", &[]),
    ("control_point", &[]),
    ("created_date", &[]),
    ("data_profile_id", &[]),
    ("destination", &[]),
    ("modified_date", &[]),
    ("notes", &[]),
    ("peripheral_name", &[]),
    ("peripheral_type", &[]),
    ("policy_type", &[]),
    ("priority", &[]),
    ("report_id", &[]),
    ("resolved_by", &[]),
    ("severity", &[]),
    ("source", &[]),
    ("source_region", &[]),
    ("status", &[]),
    ("sub_policy_type", &[]),
    ("tag", &[]),
    ("url_domain", &[]),
];

/// The same for one incident by itself.
const DETAILS: &[Known] = &[
    ("id", &[]),
    ("tsg_id", &[]),
    ("control_point", &[]),
    ("created_date", &[]),
    ("modified_date", &[]),
    ("status", &[]),
    ("notes", &[]),
    ("severity", &[]),
    ("category", &[]),
    ("direction", &[]),
    ("report_id", &[]),
    ("report_date", &[]),
    ("resolved_by", &[]),
    ("source", &[]),
    ("destination", &[]),
    ("url", &[]),
    ("priority", &[]),
    ("action", &[]),
    ("asset_id", &[]),
    ("asset_name", &[]),
    ("asset_hash", &[]),
    ("asset_size", &[]),
    ("tag", &[]),
    ("asset_risk", &[]),
    ("assigned_to", &[]),
    ("assignee_name", &[]),
    ("assignee_email", &[]),
    ("app_id", &[]),
    ("app_type", &[]),
    ("app_name", &[]),
    ("app_instance_id", &[]),
    ("app_tags", &[]),
    ("data_profiles", &["id", "name", "version"]),
    (
        "data_patterns",
        &[
            "id",
            "name",
            "type",
            "technique",
            "language",
            "category_score",
            "high_confidence_frequency",
            "medium_confidence_frequency",
            "low_confidence_frequency",
            "sub_category_score",
            "total_detection_frequency",
            "total_strict_detection_frequency",
            "strict_detection_frequency",
            "detection_frequency",
            "weighted_frequency",
            "version",
        ],
    ),
    (
        "peripheral_info",
        &[
            "group_id",
            "group_name",
            "id",
            "is_known",
            "manufacturer_name",
            "name",
            "product_id",
            "product_name",
            "serial_number",
            "type",
            "vendor_id",
        ],
    ),
    ("policy", &["policy_id", "policy_type", "policy_version"]),
    (
        "device_info",
        &["id", "name", "ip", "serial_number", "loggedin_users"],
    ),
    ("reason_for_action", &[]),
    (
        "endpoint_os_info",
        &["dlp_client_version", "gp_version", "os_type", "os_version"],
    ),
    ("user_id", &[]),
    ("user_email", &[]),
    ("user_name", &[]),
    ("user_location", &[]),
    ("user_department", &[]),
    ("user_manager", &[]),
    ("exposure", &[]),
    (
        "exposure_details",
        &[
            "is_exposed_by_parent_folder",
            "is_public_url",
            "is_shared_url",
            "is_sign_in_required",
            "cloud_url",
            "public_url",
        ],
    ),
    (
        "exception_rule_results",
        &[
            "id",
            "data_profile_id",
            "source_user",
            "source_group",
            "destination_app",
            "destination_url",
            "log_severity",
            "action",
            "version",
        ],
    ),
];

/// What a change can send and no answer has under that name.
const NEVER_RETURNED: [&str; 3] = ["resolution_status", "assignee_id", "assignee_display_name"];

const NOTE: &str = "\
These are the incidents of Enterprise DLP. `scm incidents` has those of all other products.

`list` shows the last 7 days unless `--days`, or `--start` and `--end`, say something else. The filters are joined: an \
incident has to pass each kind. The service tells what a filter means, and a word that it does not know may give an empty \
list. Its severities are numbers, from 5 for critical to 1 for informational. The times are shown as the service sends \
them, which are microseconds since 1970 in the examples of the vendor.

`--cursor` goes on with an earlier search, which decides the time and the filters. Nobody knows how long the service \
keeps one.

An incident names people, devices, addresses and files, so take care who gets the output. Fields that scm does not know \
could have what was matched in them, so they are `[hidden]`; `content` can show them.

No real incident was seen yet, so all of this comes from the documents of the vendor.";

const UPDATE_NOTE: &str = "\
Only the given fields change. The service shows the resolution status, the ID and the display name of the assignee under \
no name that scm knows, so scm cannot check them after the change: look at the status and the assignee. The email \
address, the ID and the display name of an assignee are the `principal`, `id` and `principal_display_name` of an access \
policy, which `scm iam access-policies list --output json` has.";

pub(super) fn incidents() -> Resource<Client> {
    let filter = |name: &'static str, value: &'static str, help: &'static str| {
        let flag = Arg::new(name).long(name).value_name(value);
        flag.action(ArgAction::Append).help(help)
    };
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "incidents",
            one: "incident",
            about: "Incidents of Enterprise DLP",
        },
        Identity::id(IdForm::Uuid, "/incident_id"),
        Service::Dlp,
        Ok::<Client, _>,
    )
    .help_note(NOTE)
    .fields([
        shown("created-date").heading("Created").in_list(),
        shown("severity").in_list(),
        shown("status").in_list(),
        Field::integer("priority", "The priority, from 1 to 5").in_list(),
        shown("action").in_list(),
        shown("control-point").in_list(),
        shown("data-profile-id").only_if_there().in_list(),
        shown("report-id").in_list(),
        Field::text("notes", "Notes on the incident").multiline(),
        Field::text("tag", "The tag of the incident"),
        Field::text(
            "resolution-status",
            "The new status, such as `under_investigation` or `closed`",
        )
        .only_if_there(),
        Field::text("resolved-by", "Who resolved the incident"),
        Field::text("assignee-email", "The email address of the assignee"),
        shown("assignee-name"),
        Field::text("assignee-id", "The ID of the assignee").only_if_there(),
        Field::text("assignee-display-name", "The display name of the assignee").only_if_there(),
        shown("assigned-to").only_if_there(),
        shown("modified-date").heading("Modified"),
        shown("source"),
        shown("source-region").only_if_there(),
        shown("destination"),
        shown("url").only_if_there(),
        shown("url-domain").only_if_there(),
        shown("category").only_if_there(),
        shown("direction").only_if_there(),
        shown("reason-for-action").only_if_there(),
        shown("report-date").only_if_there(),
        shown("asset-name"),
        shown("asset-id").only_if_there(),
        shown("asset-hash").only_if_there(),
        shown("asset-size").only_if_there(),
        shown("asset-risk").only_if_there(),
        shown("app-name").only_if_there(),
        shown("app-id").only_if_there(),
        shown("app-type").only_if_there(),
        shown("app-instance-id").only_if_there(),
        shown("app-tags").only_if_there(),
        shown("data-profiles").only_if_there(),
        shown("data-patterns").only_if_there(),
        shown("policy").only_if_there(),
        shown("policy-type").only_if_there(),
        shown("sub-policy-type").only_if_there(),
        shown("exception-rule-results").only_if_there(),
        shown("user-name").only_if_there(),
        shown("user-email").only_if_there(),
        shown("user-id").only_if_there(),
        shown("user-location").only_if_there(),
        shown("user-department").only_if_there(),
        shown("user-manager").only_if_there(),
        shown("device-info").only_if_there(),
        shown("endpoint-os-info").only_if_there(),
        shown("peripheral-info").only_if_there(),
        shown("peripheral-name").only_if_there(),
        shown("peripheral-type").only_if_there(),
        shown("exposure").only_if_there(),
        shown("exposure-details").only_if_there(),
        shown("tsg-id").heading("TSG ID").only_if_there(),
    ])
    .address_at("/url")
    .address_at("/exposure_details/public_url")
    .address_at("/exposure_details/cloud_url")
    .filters([
        filter(
            "status",
            "STATUS",
            "Show only incidents with this status, such as `New` or `closed`; can be repeated",
        ),
        filter(
            "severity",
            "SEVERITY",
            "Show only incidents of this severity; can be repeated",
        )
        .value_parser(PossibleValuesParser::new(SEVERITIES)),
        filter(
            "channel",
            "CHANNEL",
            "Show only incidents of this channel, such as `NGFW` or `PRISMA_ACCESS`; can be repeated",
        ),
        filter(
            "data-profile-id",
            "ID",
            "Show only incidents of the data profile with this ID; can be repeated",
        ),
    ])
    .days(flags::days(&["1", "7", "30", "90"], "7").conflicts_with_all(["start", "end"]))
    .start_and_end()
    .list_by_cursor_checked(MOST, list)
    .get_checked(async |client, id| Ok::<_, Failure>(read(client, id, false).await?.item))
    .update_checked(update)
    .update_note(UPDATE_NOTE)
    .answers_with_receipt()
    .settle_after(settle_after)
    .difference_note(|before, after| {
        let sent = |field: &&str| !after[*field].is_null() && after[*field] != before[*field];
        let fields: Vec<String> = NEVER_RETURNED
            .iter()
            .filter(|field| sent(field))
            .map(|field| format!("`{field}`"))
            .collect();
        (!fields.is_empty()).then(|| {
            format!(
                "scm cannot check {} after the change, because the service shows no field of that name; look at the \
                 status and the assignee",
                fields.join(", ")
            )
        })
    })
    .hand_written(content::command("incident"), show_content)
}

/// A page of a search. The cursor is where the page starts and the token of the search.
async fn list(
    client: Client,
    query: Query,
    cursor: Option<String>,
) -> Result<CursorPage<Value>, Failure> {
    let (offset, token, first) = match cursor {
        Some(cursor) => {
            let (offset, token) = place(&cursor)?;
            (offset, token, None)
        }
        None => {
            let request = request(&client, "POST", PATH, &search(&query)?)?;
            let answer: Value = client
                .send_json(request, None)
                .await
                .map_err(|error| failed(error, "dlp.incidents.query"))?;
            let token = answer["query_token"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            (0, token, Some(answer))
        }
    };
    let mut answer = finished(&client, "searching", first, || {
        if token.trim().is_empty() {
            return Err(does_not_fit("query_token"));
        }
        let query = [
            ("token", token.clone()),
            ("offset", offset.to_string()),
            ("pageSize", query.size.to_string()),
        ];
        let query = query.map(|(name, value)| (name.to_owned(), value));
        Ok((RawRequest::read(PATH).query(query), "dlp.incidents.results"))
    })
    .await?;
    let rows = rows(&mut answer)?;
    let Some(total) = answer["total_rows"].as_u64() else {
        return Err(own(
            "the service did not say how many incidents there are, so nobody knows whether the list is complete",
        ));
    };
    let received = rows.len() as u64;
    let end = offset.saturating_add(received);
    if received > 0 && end > total {
        return Err(own("the service sent more incidents than it announced"));
    }
    if received == 0 && end < total {
        return Err(own(
            "the service sent fewer incidents than it announced, so one may be missing; try again",
        ));
    }
    // A later page may not repeat it.
    let token = answer["query_token"].as_str().unwrap_or(&token);
    if end < total && token.trim().is_empty() {
        return Err(does_not_fit("query_token"));
    }
    let next = (end < total).then(|| format!("{end}:{token}"));
    let rows = rows.into_iter().map(|row| part(row, LISTED).item);
    Ok((rows.collect(), next, Some(total)))
}

fn place(cursor: &str) -> Result<(u64, String), Error> {
    let parts = cursor.split_once(':');
    let parts = parts.filter(|(_, token)| !token.trim().is_empty());
    let place = parts.and_then(|(offset, token)| Some((offset.parse().ok()?, token.to_owned())));
    place.ok_or_else(|| Error::Usage("`--cursor` is not one that this `list` gave".into()))
}

fn search(query: &Query) -> Result<Value, Error> {
    let mut body = json!({"page_size": query.size});
    let milliseconds = |flag| {
        let time: Option<OffsetDateTime> = query.filter(flag);
        time.map(|time| time.unix_timestamp_nanos() / 1_000_000)
    };
    body["time_range"] = match (milliseconds("start"), milliseconds("end")) {
        (None, None) => match query.days() {
            Some(1) => "HOUR_24",
            Some(7) => "DAY_7",
            Some(30) => "DAY_30",
            _ => "DAY_90",
        },
        (Some(start), Some(end)) => {
            let fits = |time| i64::try_from(time).unwrap_or_default();
            body["start_time"] = fits(start).into();
            body["end_time"] = fits(end).into();
            "CUSTOM"
        }
        _ => {
            return Err(Error::Usage(
                "`--start` and `--end` are only possible together".into(),
            ));
        }
    }
    .into();
    let filters = [
        ("status", "Status"),
        ("severity", "Severity"),
        ("channel", "Channel"),
        ("data-profile-id", "DataProfile"),
    ];
    let mut rules = Vec::new();
    for (flag, name) in filters {
        let mut values: Vec<String> = query.filter_values(flag);
        // Nobody says how the service wants a quote in a value.
        let is_plain =
            |value: &String| !value.contains(['\'', '\\']) && !value.contains(char::is_control);
        if !values.iter().all(is_plain) {
            return Err(Error::Usage(format!(
                "`--{flag}` cannot have a quote, a backslash or a control character"
            )));
        }
        if flag == "severity" {
            values
                .iter_mut()
                .for_each(|value| *value = number_of(value));
        }
        let quoted: Vec<String> = values.iter().map(|value| format!("'{value}'")).collect();
        match quoted.as_slice() {
            [] => {}
            [one] => rules.push(format!("{name} = {one}")),
            several => rules.push(format!("{name} in ({})", several.join(","))),
        }
    }
    if !rules.is_empty() {
        body["filter"] = rules.join(" AND ").into();
    }
    Ok(body)
}

fn number_of(severity: &str) -> String {
    let place = SEVERITIES.iter().position(|word| *word == severity);
    (SEVERITIES.len() - place.unwrap_or_default()).to_string()
}

/// One incident. The answer is a list, and the ID has another name there than in the list of all.
async fn read(client: Client, id: String, with_content: bool) -> Result<Parted, Failure> {
    let mut answer = finished(&client, "reading the incident", None, || {
        let query = [("includeSnippets".to_owned(), with_content.to_string())];
        let request = RawRequest::read(PATH).segment(&id)?.query(query);
        Ok((request, "dlp.incidents.get"))
    })
    .await?;
    let mut rows = rows(&mut answer)?;
    let row = rows.pop();
    if !rows.is_empty() {
        return Err(does_not_fit("rows"));
    }
    let row = row.ok_or_else(|| own("there is no DLP incident with that ID"))?;
    let mut parted = part(row, DETAILS);
    if let Some(fields) = parted.item.as_object_mut()
        && let Some(id) = fields.remove("id")
    {
        fields.insert("incident_id".into(), id);
    }
    // What was matched could also be beside the incident.
    for field in [
        "rows",
        "status",
        "status_description",
        "query_token",
        "total_rows",
    ] {
        answer.as_object_mut().map(|answer| answer.remove(field));
    }
    for (at, value) in part(answer, &[]).content {
        parted.content.insert(format!("/answer{at}"), value);
    }
    Ok(parted)
}

/// The answer once the service has finished it, which `first` may be already. `ask` makes the request for it.
async fn finished(
    client: &Client,
    what: &str,
    mut first: Option<Value>,
    ask: impl Fn() -> Result<(RawRequest, &'static str), Failure>,
) -> Result<Value, Failure> {
    // `until_done` has only errors of ours, and the caller may need the status of this one.
    let mut failure = None;
    let look = async || {
        let answer = match first.take() {
            Some(answer) => Ok(answer),
            None => match ask() {
                Ok((request, name)) => {
                    let answer = client.send_json::<Value>(request, None).await;
                    answer.map_err(|error| failed(error, name))
                }
                Err(error) => Err(error),
            },
        };
        match answer {
            Ok(answer) => look_at(answer, what),
            Err(error) => {
                failure = Some(error);
                Err(Error::Operational(String::new()))
            }
        }
    };
    let result = until_done(&client.session(), LONGEST, look).await;
    result.map_err(|error| failure.unwrap_or(Failure::Own(error)))
}

fn look_at(answer: Value, what: &str) -> Result<Look<Value>, Error> {
    match answer["status"].as_str() {
        Some("READY") => Ok(Look::Done(answer)),
        Some("PENDING") => Ok(Look::NotYet(format!("the service is still {what}"))),
        _ => Err(Error::Operational(format!(
            "the service did not finish {what}: its answer is neither ready nor pending"
        ))),
    }
}

fn rows(answer: &mut Value) -> Result<Vec<Value>, Failure> {
    match answer["rows"].take() {
        Value::Array(rows) if rows.iter().all(Value::is_object) => Ok(rows),
        _ => Err(does_not_fit("rows")),
    }
}

async fn update(
    client: Client,
    found: crate::resource::Found,
    details: IncidentUpdateDetails,
) -> Result<(), Failure> {
    let request = json!({"incident_ids": [found.id], "update_details": details});
    let request: IncidentUpdateRequest =
        serde_json::from_value(request).map_err(|_| Failure::Body)?;
    let answer = DlpClient::new(client)?
        .incidents()
        .update(&request, None)
        .await?;
    // The answer can be HTTP 200 and still have an error. Its text could have anything in it.
    if matches!(answer.error, Patch::Value(_)) {
        return Err(own(
            "the service refused the change of the incident; look at it with `get`",
        ));
    }
    // Nobody says what the number counts, but 0 is no change. For some fields nothing else tells it.
    if matches!(answer.success, Patch::Value(number) if number.as_f64() == Some(0.0)) {
        return Err(own(
            "the service says that it changed no incident; look at it with `get`",
        ));
    }
    Ok(())
}

/// Takes out of the comparison what the service never returns, and what it may set by itself with that.
fn settle_after(before: &mut Value, wanted: &mut Value, now: &mut Value) {
    let is_sent = |wanted: &Value, field: &str| !wanted[field].is_null();
    let sets = [
        ("resolution_status", "resolved_by"),
        ("assignee_id", "assignee_email"),
        ("assignee_display_name", "assignee_email"),
    ];
    for (sent, other) in sets {
        if is_sent(wanted, sent) && wanted[other] == before[other] {
            for item in [&mut *before, &mut *wanted, &mut *now] {
                item[other] = Value::Null;
            }
        }
    }
    for field in NEVER_RETURNED {
        for item in [&mut *before, &mut *wanted, &mut *now] {
            item[field] = Value::Null;
        }
    }
}

fn show_content(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let read = async |client, id| read(client, id, true).await;
    content::show(
        program,
        matches,
        &incidents(),
        ("Incident ID", "incident_id"),
        read,
    )
}

fn own(why: &str) -> Failure {
    Failure::Own(Error::Operational(why.into()))
}

/// The same words as for an answer that the SDK cannot read.
fn does_not_fit(field: &str) -> Failure {
    own(&format!(
        "the service sent a response scm does not understand: `{field}` is missing or not what scm expects"
    ))
}

#[cfg(test)]
mod tests {
    use scm_sdk::dlp::models::api_v1::{IncidentDetailEntity, IncidentInventoryEntity};

    use super::*;

    /// The SDK's types come from the documents of the vendor.
    #[test]
    fn the_fields_are_those_of_the_documents() {
        let nulls = |known: &[Known]| {
            let fields = known
                .iter()
                .map(|(name, _)| ((*name).to_owned(), Value::Null));
            Value::Object(fields.collect())
        };
        let row: IncidentInventoryEntity = serde_json::from_value(nulls(LISTED)).unwrap();
        assert!(row.extensions.is_empty());
        let row: IncidentDetailEntity = serde_json::from_value(nulls(DETAILS)).unwrap();
        assert!(row.extensions.is_empty());
    }

    /// The wait itself ends with an error, as the tests of `wait` and of its other users show.
    #[test]
    fn what_is_not_ready_is_waited_for_and_nothing_else() {
        let look = |status: Value| look_at(json!({"status": status, "rows": []}), "searching");
        assert!(matches!(look("READY".into()), Ok(Look::Done(_))));
        assert!(matches!(look("PENDING".into()), Ok(Look::NotYet(_))));
        assert!(look("FAILED".into()).is_err());
        assert!(look(Value::Null).is_err());
    }
}
