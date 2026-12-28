//! `scm browser screenshots` and `recordings`: when and on which device the browser recorded what somebody did. The
//! pictures themselves are not here.

use std::cell::OnceCell;

use scm_sdk::Client;
use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::Value;

use super::note;
use super::raw::{self, MOST, Place, own};
use super::users::{USERS, users};
use crate::resource::{CursorPage, Failure, Field, IdForm, Identity, Names, Query, Resource};
use crate::tenant::Service;

const PREVIEW: &str = "evidences";
const SCREENSHOTS: Place = Place::preview("/seb-api/v1/evidences/screenshots", PREVIEW);
const RECORDINGS: Place = Place::preview("/seb-api/v1/evidences/recordings", PREVIEW);

pub(super) struct Evidences {
    browser: PrismaBrowserClient,
    /// The ID of the user, not the external one.
    user: String,
}

pub(super) fn screenshots() -> Resource<Evidences> {
    let names = Names {
        name: "screenshots",
        one: "screenshot",
        about: "Screenshots that the browser took of what a user did",
    };
    evidences(names, SCREENSHOTS).help_note(note!(
        "The list says when and on which device the screenshots were taken, and shows no picture: `scm` cannot download one. \
         With `--cursor`, give the same user and times again. No real screenshot was seen yet."
    ))
}

pub(super) fn recordings() -> Resource<Evidences> {
    let names = Names {
        name: "recordings",
        one: "recording",
        about: "Recordings that the browser made of what a user did",
    };
    evidences(names, RECORDINGS)
        .help_note(note!(
            "The list says when, on which device and how long something was recorded, and `scm` cannot download it. A \
             recording can be missing for up to an hour after its start, so let `--end` be at least an hour ago for all of \
             them. With `--cursor`, give the same user and times again. No real recording was seen yet."
        ))
        .empty_note("a recording can be missing for up to an hour after its start")
}

fn evidences(names: Names, place: Place) -> Resource<Evidences> {
    let shown = Field::read_only;
    // The external ID of the user. The pages of a list are all about one, so one request is enough.
    let external = OnceCell::new();
    Resource::new(
        names,
        Identity::id(IdForm::Any, "/evidenceId"),
        Service::Sase,
        |client: Client| {
            Ok(Evidences {
                browser: PrismaBrowserClient::new(client)?,
                user: String::new(),
            })
        },
    )
    .fields([
        shown("time").at("/timestamp").in_list(),
        shown("device-id").at("/deviceId").in_list(),
        shown("duration")
            .at("/durationMs")
            .heading("Duration (ms)")
            .in_list(),
    ])
    .without_get()
    .parent("user", users(), |evidences, user| {
        Ok(Evidences { user, ..evidences })
    })
    .needs_start_and_end()
    .list_by_cursor_checked(MOST, async move |evidences, query, cursor| {
        let user = match external.get() {
            Some(known) => known,
            None => {
                let found = external_id(&evidences).await?;
                external.get_or_init(|| found)
            }
        };
        list(place, &evidences.browser, user, query, cursor).await
    })
}

async fn external_id(evidences: &Evidences) -> Result<String, Failure> {
    let user = raw::get(&evidences.browser, USERS, &evidences.user).await?;
    let external = user["externalId"].as_str().filter(|id| !id.is_empty());
    let Some(external) = external else {
        return Err(own(
            "the service has no external ID for this user, and lists nothing without one",
        ));
    };
    Ok(external.to_owned())
}

async fn list(
    place: Place,
    browser: &PrismaBrowserClient,
    user: &str,
    query: Query,
    cursor: Option<String>,
) -> Result<CursorPage<Value>, Failure> {
    let mut filters = vec![("userId".to_owned(), user.to_owned())];
    let times = ["startTime", "endTime"].into_iter();
    let times = times.zip(query.start_and_end());
    filters.extend(times.filter_map(|(name, time)| Some((name.to_owned(), time?))));
    raw::list(browser, place, &query, cursor, filters).await
}
