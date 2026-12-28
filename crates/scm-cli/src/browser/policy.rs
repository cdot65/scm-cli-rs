//! `scm browser policy`: the rules and sections of the four policies, which the vendor calls planes.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::Value;

use super::policy_order::{Kind, with_move};
use super::policy_rules::{self, busy, refuse_default, written};
use super::raw::{self, MOST, Place, own};
use super::written::NAMES;
use super::{DRAFT, choice, typed};
use crate::error::Error;
use crate::resource::{
    Area, CursorPage, Failure, Field, IdForm, Identity, Names, Query, Resource, WhenUnchanged,
};
use crate::tenant::Service;

/// One of the four, with the names that its two resources have.
struct Plane {
    /// Its rules and sections in one list.
    both: Place,
    rules: Names,
    rule: Place,
    sections: Names,
    section: Place,
    modes: &'static [&'static str],
    actions: Option<&'static [&'static str]>,
    /// Its rules are about applications, and not about the browser.
    has_applications: bool,
}

macro_rules! plane {
    ($name:literal, $one:literal, $about:literal, $modes:expr, $actions:expr) => {
        Plane {
            both: Place::new(concat!("/seb-api/v1/policy/", $name)),
            rules: Names {
                name: concat!($name, "-rules"),
                one: concat!($one, " rule"),
                about: concat!("Rules of ", $about),
            },
            rule: Place::new(concat!("/seb-api/v1/policy/", $name, "/rules")),
            sections: Names {
                name: concat!($name, "-sections"),
                one: concat!($one, " section"),
                about: concat!("Sections of ", $about),
            },
            section: Place::new(concat!("/seb-api/v1/policy/", $name, "/sections")),
            modes: $modes,
            actions: $actions,
            has_applications: false,
        }
    };
}

const MODES: &[&str] = &["active", "disabled"];

pub(super) fn area() -> Area {
    let planes = [
        Plane {
            has_applications: true,
            ..plane!(
                "access-and-data",
                "access and data",
                "the policy for access to applications and their data",
                &["active", "monitor", "disabled"],
                None
            )
        },
        plane!(
            "customization",
            "customization",
            "the policy for how the browser looks and behaves",
            MODES,
            None
        ),
        plane!(
            "security",
            "security",
            "the policy for the security of the browser itself",
            MODES,
            None
        ),
        plane!(
            "sign-in",
            "sign-in",
            "the policy for who may sign in to the browser",
            MODES,
            Some(&["allow", "block", "prompt"])
        ),
    ];
    let area = Area::new("policy", "Policies of the browser");
    planes.into_iter().fold(area, |area, plane| {
        area.resource(rules(&plane)).resource(sections(&plane))
    })
}

/// What a rule has beside its name, by its policy.
struct Settings {
    fields: Vec<Field>,
    /// The names that these have in a change.
    names: &'static [&'static str],
    longest_name: usize,
}

const COMMON: &[&str] = &["name", "description", "mode", "scope"];

fn settings(plane: &Plane) -> Settings {
    let in_file = |name| Field::only_in_file(name).only_in_json();
    if let Some(actions) = plane.actions {
        return Settings {
            fields: vec![
                Field::choice("action", actions, "What happens when somebody signs in").required(),
            ],
            names: &["action"],
            longest_name: 300,
        };
    }
    if plane.has_applications {
        return Settings {
            fields: vec![
                in_file("applications").required(),
                in_file("access").required(),
                in_file("tracking").required(),
                in_file("login-controls").at("/loginControls"),
                in_file("data-controls").at("/dataControls"),
                in_file("dlp"),
                in_file("authentication-state").at("/authenticationState"),
            ],
            names: &[
                "applications",
                "access",
                "tracking",
                "loginControls",
                "dataControls",
                "dlp",
                "authenticationState",
            ],
            longest_name: 350,
        };
    }
    Settings {
        fields: vec![in_file("controls").required()],
        names: &["controls"],
        longest_name: 300,
    }
}

fn rules(plane: &Plane) -> Resource<PrismaBrowserClient> {
    let (both, one, names) = (plane.both, plane.rule, &plane.rules);
    let shown = Field::read_only;
    let mode = choice("mode", plane.modes, "Show only rules in this mode");
    let has_action = plane.actions.is_some();
    let action = plane
        .actions
        .map(|actions| choice("action", actions, "Show only rules with this action"));
    let settings = settings(plane);
    let known: Vec<&str> = COMMON.iter().chain(settings.names).copied().collect();
    let rules = resource(names)
        .fields([
            shown("position").or_at("/priority").in_list(),
            Field::choice("mode", plane.modes, "Whether the rule is in use")
                .required()
                .in_list(),
            shown("section").at("/section/name").in_list(),
            shown("default-rule").at("/isBaseline").in_list(),
            Field::text("description", "What the rule is for"),
            Field::only_in_file("scope").only_in_json(),
        ])
        .fields(settings.fields)
        .fields([
            shown("section-id").at("/section").only_in_json(),
            shown("control-set").at("/controlSet").only_in_json(),
            shown("type").only_in_json(),
            shown("evaluation-order").at("/evaluationOrder").only_in_json(),
            shown(NAMES).only_in_json(),
            shown("metadata").only_in_json(),
        ])
        // Nothing in the name says that it can be a token.
        .secret_at(
            "/dataControls/customHttpHeader/customHeaderValue",
            WhenUnchanged::SendBack,
        )
        .secret_at(
            "/controls/customHttpHeader/customHeaderValue",
            WhenUnchanged::SendBack,
        )
        .help_note(
            "The list has the rules in their order, without what each says. `get --output json` has all of a rule: users, \
             groups and applications are there by their IDs, and `names` says what each ID stands for. The value of a \
             custom HTTP header can be a secret, so it is hidden.",
        )
        .create_note(
            "A new rule goes to the top, so it comes before every other one: create it with the mode `disabled`, and \
             put it in its place with `move` first. The file can be what `get --output json` printed of another rule, \
             but for the value of a custom HTTP header, which is hidden there. For `customization-rules`, take \
             `customHttpHeader` and `userAgent` out of it: the service refuses both there.",
        )
        .update_note(
            "In a file, a list takes the place of the whole list, null takes a control away, and what the file does \
             not name stays. If another mode or action does not go with a setting that the rule has, set that to null \
             too. With another `dlp.profileId`, the service sets `dlp.detectionConfidence` anew unless the file has it. \
             If `get --output json` shows a `controlSet`, scm does not change the controls, because other rules can \
             share them. The default rule keeps its name, description, mode and scope.",
        )
        .delete_help("The default rule cannot be deleted.")
        .update_from_file()
        .without_export()
        .answers_with_receipt()
        .done_note(DRAFT)
        .settle(policy_rules::settle)
        .settle_after(policy_rules::settle_after)
        .prepare_with(move |_, body, _| policy_rules::check(body, &known, settings.longest_name))
        .filters([mode].into_iter().chain(action))
        .cursor_needs_filters()
        .list_by_cursor_checked(MOST, async move |browser, query, cursor| {
            let mut filters = typed(&query, &[("mode", "mode")]);
            if has_action {
                filters.extend(typed(&query, &[("action", "action")]));
            }
            list(&browser, both, "rule", query, cursor, filters).await
        })
        .get_checked(async move |browser, id: String| {
            Ok::<_, Failure>(written(raw::get(&browser, one, &id).await?))
        })
        .create_checked(async move |browser, body: Value| {
            policy_rules::create(&browser, one, body).await
        })
        .update_checked(async move |browser, found, body: Value| {
            policy_rules::update(&browser, one, &found, body).await
        })
        .delete_warning_checked(async |_, found| {
            refuse_default(&found.item, NO_DELETION)?;
            Ok(None)
        })
        .delete_checked(async move |browser, found| {
            // With `--force`, nothing else has looked.
            refuse_default(&found.item, NO_DELETION)?;
            delete(&browser, one, &found.id).await
        });
    with_move(rules, names.one, Kind::Rule, (both, one))
}

const NO_DELETION: &str = "and nothing can delete it";

fn sections(plane: &Plane) -> Resource<PrismaBrowserClient> {
    let (both, one, names) = (plane.both, plane.section, &plane.sections);
    let shown = Field::read_only;
    let sections = resource(names)
        .fields([
            shown("position").or_at("/priority").in_list(),
            shown("type").only_in_json(),
            shown("metadata").only_in_json(),
        ])
        .help_note(
            "A section groups rules that follow each other.",
        )
        .create_note(
            "A new section goes to the top of the policy and is empty. `move --section-id` of the rules puts a rule \
             into it.",
        )
        .delete_help("The rules in it stay, and are then in no section.")
        .without_export()
        .answers_with_receipt()
        .done_note(DRAFT)
        .prepare(|body, _| policy_rules::check(body, &["name"], 255))
        .list_by_cursor_checked(MOST, async move |browser, query, cursor| {
            list(&browser, both, "section", query, cursor, Vec::new()).await
        })
        .get_checked(async move |browser, id: String| raw::get(&browser, one, &id).await)
        .create_checked(async move |browser, body: Value| {
            let request = one.write(&browser, "POST", Some(&body))?;
            raw::send(&browser, request).await.map_err(busy)
        })
        // A PUT, but a section has nothing else that it could lose.
        .update_checked(async move |browser, found, body: Value| {
            let request = one.write(&browser, "PUT", Some(&body))?;
            let answer = raw::send(&browser, request.segment(&found.id)?).await;
            answer.map_err(busy)
        })
        .delete_warning(async |_, _| Ok(Some("whose rules stay and are then in no section".into())))
        .delete_checked(async move |browser, found| delete(&browser, one, &found.id).await);
    with_move(sections, names.one, Kind::Section, (both, one))
}

async fn delete(browser: &PrismaBrowserClient, place: Place, id: &str) -> Result<(), Error> {
    let request = place.write(browser, "DELETE", None)?;
    let answer = raw::send(browser, request.segment(id)?).await;
    answer.map_err(busy)?;
    Ok(())
}

fn resource(names: &Names) -> Resource<PrismaBrowserClient> {
    let Names { name, one, about } = *names;
    Resource::new(
        Names { name, one, about },
        Identity::id(IdForm::Pulid, "/id").named("/name"),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .unknown_id_is_bad_request()
    .id_needs_no_list()
}

/// A page of the list that has both, with only the entries of this kind. The document of the vendor writes `Rule` and a
/// real tenant `rule`.
async fn list(
    browser: &PrismaBrowserClient,
    both: Place,
    wanted: &str,
    mut query: Query,
    cursor: Option<String>,
    filters: Vec<(String, String)>,
) -> Result<CursorPage<Value>, Failure> {
    // The size that was asked for counts entries of one kind, and many of the other can come before them.
    query.size = MOST;
    let (items, next, total) = raw::list(browser, both, &query, cursor, filters).await?;
    let mut found = Vec::new();
    for item in items {
        let kind = item["type"].as_str().unwrap_or_default();
        let kind = kind.to_ascii_lowercase();
        if !["rule", "section"].contains(&&*kind) {
            return Err(own(
                "the service sent an entry that is neither a rule nor a section, so scm does not know what the policy says",
            ));
        }
        if kind == wanted {
            found.push(item);
        }
    }
    Ok((found, next, total))
}
