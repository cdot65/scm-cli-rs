//! `scm dlp filtering-profiles`. The service lets nobody create or delete one.

use clap::Arg;
use scm_sdk::dlp::models::DataFilteringProfileRequest;
use scm_sdk::dlp::{DataFilteringProfileListParams, DlpClient};
use serde::Serialize;
use serde_json::Value;

use super::{
    ONE_OF_OTHERS, OWN_FIRST, SEVERAL_OF_OTHERS, is_of_others, page, raw, says_nothing,
    without_nulls,
};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Failure, Field, FirstPage, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

const PATH: &str = "/v2/api/data-filtering-profiles";
const ONE: &str = "data filtering profile";
const DIRECTIONS: &[&str] = &["BOTH", "UPLOAD", "DOWNLOAD"];
/// The words of the service for a direction, and those of its documents.
const WORDS: &[(&str, &str)] = &[("c2s", "UPLOAD"), ("s2c", "DOWNLOAD"), ("both", "BOTH")];
const SEVERITIES: &[&str] = &["CRITICAL", "HIGH", "MEDIUM", "LOW", "INFORMATIONAL"];

pub(super) fn filtering_profiles() -> Resource<DlpClient> {
    let resource = Resource::new(
        Names {
            name: "filtering-profiles",
            one: ONE,
            about: "Data filtering profiles",
        },
        Identity::id(IdForm::Hex24, "/id")
            .named("/name")
            .name_is_fixed(),
        Service::Dlp,
        DlpClient::new,
    )
    .fields(fields())
    .help_note(OWN_FIRST)
    .get_help(
        "The service has words of its own for the direction and the severity, such as `c2s` and `low`. `scm` shows \
         those that a change takes: `UPLOAD` for `c2s`, `DOWNLOAD` for `s2c`, and the severity in capitals.",
    )
    .change_help(
        "This decides what people may send, so it always asks first. `--force` does not ask, and without a \
         terminal only `--force` works. A dry run asks nothing. \
         `replace` takes away what its file leaves out.",
    )
    .update_note("The service takes only a whole profile, so `scm` sends back what does not change.")
    .own_filter(
        "type",
        Arg::new("type")
            .value_name("TYPE")
            .help("Only those of this type, such as `custom` or `predefined`"),
        "/type",
    )
    .only_shows(ONE_OF_OTHERS, SEVERAL_OF_OTHERS, |item| {
        is_of_others(item, &["custom"])
    });
    with_calls(resource)
}

fn fields() -> Vec<Field> {
    vec![
        Field::text("description", "What the profile is for"),
        Field::read_only("type").in_list(),
        Field::integer(
            "data-profile-id",
            "The ID of the data profile whose matches count, as Enterprise DLP shows it",
        )
        .heading("Data profile ID")
        .in_list(),
        Field::choice("direction", DIRECTIONS, "Which traffic is looked at").in_list(),
        Field::choice(
            "log-severity",
            SEVERITIES,
            "The severity of a match in the log",
        )
        .in_list(),
        Field::choice(
            "scan-type",
            &["include", "exclude"],
            "Whether the file types are those to look at, or those to leave out",
        ),
        Field::boolean("file-based", "Whether files are looked at").in_list(),
        Field::boolean(
            "non-file-based",
            "Whether traffic without a file is looked at",
        )
        .in_list(),
        Field::texts("file-type", "A file type").heading("File types"),
        Field::boolean("end-user-coaching", "Whether users are told about a match")
            .at("/is_end_user_coaching_enabled"),
        Field::text(
            "euc-template-id",
            "The ID of the template for what users are told",
        )
        .heading("Coaching template ID"),
        Field::only_in_file("rule1").heading("Rule 1"),
        Field::only_in_file("rule2").heading("Rule 2"),
        Field::only_in_file("criteria-details"),
        Field::only_in_file("exception-rules"),
        Field::only_in_file("exclusions"),
        Field::only_in_file("is-granular-profile").heading("Granular"),
        Field::read_only("version"),
        Field::read_only("is-parent-managed").heading("Of a parent tenant"),
        Field::read_only("tenant-id")
            .heading("Tenant ID")
            .only_in_json(),
        Field::read_only("audit-metadata").only_in_json(),
    ]
}

fn with_calls(resource: Resource<DlpClient>) -> Resource<DlpClient> {
    resource
        .id_needs_no_list()
        .answers_with_receipt()
        .asks_before_change(
            "decides what may be sent through every firewall and by every user that it is used for",
            "look at the profile with `get`, because it may already count",
        )
        .settle_after(settle_after)
        .prepare(prepare)
        .list_by_page_checked(FirstPage::Zero, page::SIZE, async |dlp, query, number| {
            let mut params = DataFilteringProfileListParams::default();
            params.page = Some(number);
            params.size = Some(query.size);
            params.sort = page::sorts();
            let defaults = without_response_defaults()?;
            let answer = dlp
                .data_filtering_profiles()
                .list(&params, Some(&defaults))
                .await?;
            let more = page::total(&answer.total_elements, &answer.extensions)?;
            let items: Result<Vec<Value>, Failure> = answer.content.into_iter().map(read).collect();
            Ok::<_, Failure>((items?, more))
        })
        .get_checked(async |dlp, id: String| {
            read(
                dlp.data_filtering_profiles()
                    .get(&id, Some(&without_response_defaults()?))
                    .await?,
            )
        })
        .replace_checked(async |dlp, found, mut body: Value| {
            // The service refuses `UPLOAD` and `DOWNLOAD`, which the SDK insists on.
            let direction = body["direction"].as_str();
            if let Some((sent, _)) = WORDS.iter().find(|(_, word)| Some(*word) == direction) {
                body["direction"] = (*sent).into();
            }
            raw::replace(&dlp, PATH, &found.id, body).await
        })
}

/// The profile with the words that a change takes. The vendor names both sets for the same fields, and nobody says
/// how they pair: that an upload goes from the client to the server is our conclusion. Any other word stays, and
/// [`prepare`] refuses it.
fn read(profile: impl Serialize) -> Result<Value, Failure> {
    let decode = |_| scm_sdk::Error::new(scm_sdk::ErrorKind::Decode);
    let mut profile = serde_json::to_value(profile).map_err(decode)?;
    let direction = profile["direction"].as_str();
    if let Some((_, word)) = WORDS.iter().find(|(own, _)| Some(*own) == direction) {
        profile["direction"] = (*word).into();
    }
    let severity = profile["log_severity"]
        .as_str()
        .map(str::to_ascii_uppercase);
    if let Some(severity) = severity.filter(|severity| SEVERITIES.contains(&severity.as_str())) {
        profile["log_severity"] = severity.into();
    }
    Ok(profile)
}

/// The service puts an exclusion of its own into a profile, whether the change has it or not.
fn settle_after(_: &mut Value, wanted: &mut Value, now: &mut Value) {
    for item in [wanted, now] {
        if let Some(apps) = item.pointer_mut("/exclusions/app_exclusion_list")
            && let Some(apps) = apps.as_array_mut()
        {
            apps.retain(|app| app["app_id"] != "DLP App Exclusion");
        }
        if let Some(filters) = item.pointer_mut("/exclusions/exclusion_list/application")
            && let Some(filters) = filters.as_array_mut()
        {
            filters.retain(|filter| filter != "DLP App Exclusion Filter");
        }
        // Then what is empty goes, from the inside out, so that it is the same as nothing.
        for place in ["/exclusions/exclusion_list", "/exclusions"] {
            if let Some(lists) = item.pointer_mut(place).and_then(Value::as_object_mut) {
                lists.retain(|_, list| !says_nothing(list));
            }
        }
        if let Some(exclusions) = item.get_mut("exclusions")
            && says_nothing(exclusions)
        {
            *exclusions = Value::Null;
        }
    }
}

fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    without_nulls(body);
    refuse_wrong(DataFilteringProfileRequest::SCHEMA, ONE, body)
}
