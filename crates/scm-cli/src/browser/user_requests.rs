//! `scm browser user-requests`: what people asked to be let through.

use clap::{Arg, ArgMatches, Command};
use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::{Value, json};

use super::change::send;
use super::raw::{self, Place};
use super::users::external_id;
use super::{choice, filter, typed};
use crate::error::Error;
use crate::flags;
use crate::resource::{Field, Found, IdForm, Identity, Names, Resource, Shows};
use crate::tenant::Service;

const PATH: &str = "/seb-api/v1/user-requests";
const REQUESTS: Place = Place::new(PATH);

/// How long an approval can hold, in the words of the vendor.
const DURATIONS: &[&str] = &[
    "Once", "10m", "1h", "4h", "9h", "12h", "24h", "3d", "7d", "14d", "30d", "60d", "90d",
];

const APPROVED: &str = "Approved";

/// The vendor names no greatest size of a page here, and 100 is what its other lists have by themselves.
const MOST: u32 = 100;

pub(super) fn user_requests() -> Resource<PrismaBrowserClient> {
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "user-requests",
            one: "user request",
            about: "Requests of users for access",
        },
        Identity::id(IdForm::Pulid, "/id"),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .fields([
        shown("type").in_list(),
        shown("status").in_list(),
        shown("url").in_list(),
        shown("created").at("/createdAt").in_list(),
        shown("user-id").at("/userId"),
        shown("device-id").at("/deviceId"),
        shown("rule-id").at("/ruleId"),
        shown("reason"),
        shown("remote-application").at("/remoteApplication").only_if_there(),
        shown("responded-by").at("/respondedBy").only_if_there(),
        shown("response-time").at("/responseTime").only_if_there(),
        shown("admin-comment").at("/adminComment").only_if_there(),
        shown("revoked-by").at("/revokedBy").only_if_there(),
        shown("revoked").at("/revokedAt").only_if_there(),
        shown("revoker-comment").at("/revokerComment").only_if_there(),
    ])
    .address_at("/url")
    .help_note("A request says which page or application somebody wanted to open, and why. This is personal data, so take care \
         who gets the output. No real request was seen yet.\n\n`approve`, `decline` and `revoke` act at once and not in the \
         draft. None of them was tried with a real request yet.")
    .filters([
        choice(
            "type",
            &["WebAccess", "AppLogin"],
            "Show only requests of this type",
        ),
        choice(
            "status",
            &["Pending", "Approved", "Declined", "Revoked"],
            "Show only requests with this status",
        ),
        filter("user-id", "ID", "Show only requests of the user with this ID, as `users list` shows it"),
    ])
    .unknown_id_is_bad_request()
    .cursor_needs_filters()
    .list_by_cursor_checked(MOST, async |browser, query, cursor| {
        let filters = [
            ("type", "request.type"),
            ("status", "request.status"),
            ("user-id", "request.user_id"),
        ];
        let mut filters = typed(&query, &filters);
        for (name, value) in &mut filters {
            if name == "request.user_id" && IdForm::Pulid.fits(value) {
                *value = external_id(&browser, value).await?;
            }
        }
        raw::list(&browser, REQUESTS, &query, cursor, filters).await
    })
    .get_checked(async |browser, id: String| raw::get(&browser, REQUESTS, &id).await)
    .action(
        Command::new("approve")
            .about("Let one user through for a time")
            .args([
                choice("duration", DURATIONS, "How long the approval holds").required(true),
                comment(),
                flags::dry_run(),
            ])
            .after_help(
                "The approval holds for all applications of the rule that stopped the user. `revoke` ends it early.",
            ),
        Shows::Item,
        async |browser, found, matches: ArgMatches| {
            let duration = matches.get_one::<String>("duration");
            let body = json!({"action": "approve", "adminBypassTimeframe": duration});
            let asked = Asked { path: "action", body, comment: "adminComment", status: APPROVED };
            answer(&browser, &found, &matches, asked).await
        },
    )
    .plan("approve", |request, matches| {
        let duration = matches.get_one::<String>("duration").map(String::as_str);
        let duration = match duration.unwrap_or_default() {
            "Once" => "once".into(),
            time => format!("for {time}"),
        };
        Ok(format!("the user request {} {duration}", request["id"].as_str().unwrap_or("without an ID")))
    })
    .action(
        Command::new("decline")
            .about("Refuse what one user asked for")
            .args([comment(), flags::force(), flags::dry_run()]),
        Shows::Item,
        async |browser, found, matches: ArgMatches| {
            let body = json!({"action": "decline"});
            let asked = Asked { path: "action", body, comment: "adminComment", status: "Declined" };
            answer(&browser, &found, &matches, asked).await
        },
    )
    .action(
        Command::new("revoke")
            .about("End an approval, so that the user is stopped again")
            .args([comment(), flags::force(), flags::dry_run()]),
        Shows::Item,
        async |browser, found, matches: ArgMatches| {
            let asked = Asked { path: "revoke", body: json!({}), comment: "revokerComment", status: "Revoked" };
            answer(&browser, &found, &matches, asked).await
        },
    )
}

fn comment() -> Arg {
    filter("comment", "TEXT", "Say why; the request then has it")
}

/// One answer to a request of a user.
struct Asked {
    /// What follows the ID in the path.
    path: &'static str,
    body: Value,
    /// Where the comment is, in the body and in the item.
    comment: &'static str,
    /// What the request is then.
    status: &'static str,
}

/// Sends the answer, reads the request again, because nobody saw what the service sends back, and compares what was
/// asked for. How long an approval holds cannot be compared: the service shows a number without a unit. So a second
/// approval counts only if the service shows a new time or a new answer.
async fn answer(
    browser: &PrismaBrowserClient,
    found: &Found,
    matches: &ArgMatches,
    asked: Asked,
) -> Result<Value, Error> {
    let Asked {
        path,
        mut body,
        comment,
        status,
    } = asked;
    if let Some(text) = matches.get_one::<String>("comment") {
        body[comment] = text.as_str().into();
    }
    let look = "look at the request with `user-requests get` before you try again";
    send(
        browser,
        ("POST", PATH, &[&found.id, path]),
        &body,
        &[],
        look,
    )
    .await?;
    let but = |why: String| {
        let done = format!(
            "the service took the request to change the user request {}",
            found.id
        );
        Error::Operational(format!("{done}, but {why}; {look}"))
    };
    let now = raw::get(browser, REQUESTS, &found.id).await;
    let now =
        now.map_err(|why| but(format!("it could not be read again: {}", Error::from(why))))?;
    let is = now["status"].as_str().unwrap_or_default();
    if !is.eq_ignore_ascii_case(status) {
        return Err(but(format!("its `status` is not `{status}`")));
    }
    if !body[comment].is_null() && now[comment] != body[comment] {
        return Err(but(format!("its `{comment}` is not what was asked for")));
    }
    let before = &found.item;
    let was = before["status"].as_str().unwrap_or_default();
    let same = |field: &str| before[field] == now[field];
    if status == APPROVED
        && was.eq_ignore_ascii_case(APPROVED)
        && same("adminBypassTimeframe")
        && same("responseTime")
    {
        return Err(but(
            "it was approved before, and neither its `adminBypassTimeframe` nor its `responseTime` changed, so the \
             old approval may still hold"
                .into(),
        ));
    }
    Ok(now)
}
