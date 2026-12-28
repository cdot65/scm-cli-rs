//! `scm browser policy`: the rules and sections of the four policies, which the vendor calls planes.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::Value;

use super::raw::{self, MOST, Place, own};
use super::written::{NAMES, id_beside, only_ids};
use super::{choice, note, typed};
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
        }
    };
}

const MODES: &[&str] = &["active", "disabled"];

pub(super) fn area() -> Area {
    let planes = [
        plane!(
            "access-and-data",
            "access and data",
            "the policy for access to applications and their data",
            &["active", "monitor", "disabled"],
            None
        ),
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
        let sections = sections(plane.sections, plane.both, plane.section);
        area.resource(rules(
            plane.rules,
            (plane.both, plane.rule),
            plane.modes,
            plane.actions,
        ))
        .resource(sections)
    })
}

fn rules(
    names: Names,
    (both, one): (Place, Place),
    modes: &'static [&'static str],
    actions: Option<&'static [&'static str]>,
) -> Resource<PrismaBrowserClient> {
    let shown = Field::read_only;
    let mode = choice("mode", modes, "Show only rules in this mode");
    let has_action = actions.is_some();
    let action =
        actions.map(|actions| choice("action", actions, "Show only rules with this action"));
    resource(names)
        .fields([
            shown("position").or_at("/priority").in_list(),
            shown("mode").in_list(),
            shown("section").at("/section/name").in_list(),
            shown("default-rule").at("/isBaseline").in_list(),
            shown("description"),
            shown("action").only_if_there(),
            shown("scope").only_in_json(),
            shown("applications").only_in_json(),
            shown("access").only_in_json(),
            shown("controls").only_in_json(),
            shown("login-controls").at("/loginControls").only_in_json(),
            shown("data-controls").at("/dataControls").only_in_json(),
            shown("dlp").only_in_json(),
            shown("tracking").only_in_json(),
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
        .help_note(note!(
            "The list has the rules in their order, without what each says. `get --output json` has all of a rule: users, \
             groups and applications are there by their IDs, and `names` says what each ID stands for. The value of a \
             custom HTTP header can be a secret, so it is hidden."
        ))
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
}

fn sections(names: Names, both: Place, one: Place) -> Resource<PrismaBrowserClient> {
    resource(names)
        .fields([Field::read_only("position").or_at("/priority").in_list()])
        .help_note(note!(
            "A section groups rules that follow each other. No real section was seen yet."
        ))
        .list_by_cursor_checked(MOST, async move |browser, query, cursor| {
            list(&browser, both, "section", query, cursor, Vec::new()).await
        })
        .get_checked(async move |browser, id: String| raw::get(&browser, one, &id).await)
}

fn resource(names: Names) -> Resource<PrismaBrowserClient> {
    Resource::new(
        names,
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

/// The rule in the form that a change takes.
fn written(mut rule: Value) -> Value {
    for list in ["users", "userGroups", "excludedUsers", "excludedUserGroups"] {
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
    id_beside(&mut rule, "/dlp", "profile", "profileId");
    // What stands for everybody can have no list beside it, not even an empty one.
    let scope = rule.get_mut("scope").and_then(Value::as_object_mut);
    let parts = scope.into_iter().flatten();
    for (_, part) in parts.filter(|(_, part)| part["isAny"] == true) {
        if let Some(fields) = part.as_object_mut() {
            fields.retain(|_, value| value.as_array().is_none_or(|list| !list.is_empty()));
        }
    }
    rule
}
