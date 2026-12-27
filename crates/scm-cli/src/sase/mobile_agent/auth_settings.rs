use clap::ArgMatches;
use scm_sdk::data::Patch;
use scm_sdk::prisma_access::mobile_agent::AuthSettingsClient;
use scm_sdk::prisma_access::mobile_agent::models::auth_settings::{
    AuthSettingsCreateModel, AuthSettingsMoveModel, AuthSettingsUpdateModel, MovePosition,
};
use scm_sdk::strata::ListOptions;
use serde_json::{Value, json};

use super::{LAST_OF_SIGN_IN, by_name, refuse_from_elsewhere};
use crate::error::Error;
use crate::output::Column;
use crate::resource::{
    Failure, Field, Found, Identity, Names, Resource, Shows, is_same, read_while,
};
use crate::sase::{check_named, named};
use crate::shared::calls::{PAGE, move_to_place, page};
use crate::tenant::Service;

/// All that the vendor names. `Any` is its default.
const SYSTEMS: &[&str] = &[
    "Any",
    "Android",
    "Browser",
    "Chrome",
    "IoT",
    "Linux",
    "Mac",
    "Satellite",
    "Windows",
    "WindowsUWP",
    "iOS",
];

const MOVED: &str = "the service took the move";

/// What `move` shows.
const PLACE: &[Column] = &[
    Column::new("Name", "/name"),
    Column::new("Place", "/place"),
    Column::new("Of", "/of"),
];

/// They have no ID, and the request for a change has the name only in its body.
pub(super) fn auth_settings() -> Resource<AuthSettingsClient> {
    let resource = Resource::new(
        Names {
            name: "auth-settings",
            one: "authentication setting",
            about: "Authentication settings for mobile users",
        },
        Identity::name("/name").name_is_fixed(),
        Service::Strata,
        AuthSettingsClient::new,
    )
    .fields([
        Field::choice("os", SYSTEMS, "The system that it is for")
            .heading("OS")
            // `settle` looks at that of a file.
            .file_takes_any()
            .required()
            .in_list(),
        Field::text(
            "authentication-profile",
            "The name of the authentication profile that checks the user",
        )
        .required()
        .in_list(),
        Field::boolean(
            "user-credential-or-client-cert-required",
            "Whether the credentials of the user or a client certificate are needed. The vendor does not say what \
             `false` means",
        )
        .heading("User credential or client certificate required")
        .required()
        .in_list(),
    ])
    .create_note(
        "The service does not keep the name. It gives a new authentication setting one of its own, which scm says \
         afterwards. The other commands need that one.",
    )
    .change_help(
        "A wrong value can keep mobile users from signing in. scm does not look whether the authentication profile \
         is there.",
    )
    .delete_help("It decides how mobile users sign in.")
    .order_note(
        "the service decides where a new authentication setting goes, and the first one that fits a user probably \
         counts; look at `list`, and change the order with `move`",
    )
    .prepare(check_named::<AuthSettingsUpdateModel>);
    by_name(with_move(with_calls(resource)))
        .settle(settle)
        .done_note(LAST_OF_SIGN_IN)
}

fn with_calls(resource: Resource<AuthSettingsClient>) -> Resource<AuthSettingsClient> {
    resource
        .list_by_offset_checked(PAGE, async |client, query, offset| {
            let list = async |options| client.list(&options, None).await;
            page(&query, offset, list).await
        })
        .create_checked(create)
        .names_new_itself()
        // Not the SDK's type, for which the name can be missing.
        .replace_checked(async |client, found, body: Value| {
            let body: AuthSettingsUpdateModel = named(body, &found.id)?;
            Ok(client.update(&body, None).await?)
        })
        // The vendor documents no body for the answer to a change.
        .answers_with_receipt()
        .delete(async |client, found| client.delete(&found.id, None).await)
        .delete_warning(async |_, _| {
            Ok(Some(
                "after which its users may not be able to sign in, or do it as another one says"
                    .into(),
            ))
        })
}

/// The service ignores the name of a new one and makes one up (scm-sdk-rs issue 52). Its answer may not say it. So
/// the new one is what was not in the list before.
async fn create(
    client: AuthSettingsClient,
    body: AuthSettingsCreateModel,
) -> Result<Value, Failure> {
    let before = names(client.clone()).await;
    let before = before.map_err(|error| error.before_the_change("nothing was created"))?;
    client.create(&body, None).await?;

    // From here on there is a new one, whatever comes.
    let unknown = |why: &str| {
        Failure::from(Error::Operational(format!(
            "the service created the authentication setting, but its name is not known: {why}; look at `list` before \
             you try again"
        )))
    };
    let after = settings(client).await;
    let after =
        after.map_err(|error| unknown(&format!("the list cannot be read again: {error}")))?;
    let given = serde_json::to_value(&body).unwrap_or_default();
    let fields = || given.as_object().into_iter().flatten();
    let is_it = |one: &Value| {
        let is_new = !before.iter().any(|name| one["name"] == **name);
        is_new
            && fields().all(|(name, value)| name == "name" || is_same(Some(value), one.get(name)))
    };
    let mut new = after.into_iter().filter(is_it);
    match (new.next(), new.next()) {
        (Some(one), None) => Ok(one),
        (None, _) => Err(unknown("the list has no new one with what was given")),
        _ => Err(unknown("the list has several new ones with what was given")),
    }
}

/// One request, which the SDK does not repeat.
fn with_move(resource: Resource<AuthSettingsClient>) -> Resource<AuthSettingsClient> {
    let help = [
        "Make it the first one",
        "Make it the last one",
        "Put it before the one with this name",
        "Put it after the one with this name",
    ];
    let command = move_to_place(
        "Move one authentication setting to another place in the list",
        "NAME",
        help,
    )
    .after_help(
        "The first one that fits a user probably decides how that user signs in, so a wrong order can keep users \
         from signing in: look first with `--dry-run`. This asks no question, because another `move` can undo it. \
         scm reads the list again afterwards, and says the new place.",
    );
    resource
        .action(command, Shows::Other(PLACE), move_one)
        .plan("move", |setting, _| {
            let name = setting["name"].as_str().unwrap_or_default();
            // The request has the name in its path, and the SDK does not send these there.
            if matches!(name, "." | "..") || name.contains(['/', '\\']) {
                return Err(Error::Operational(
                    "the name of this one has a character that the request for a move cannot have, so scm cannot \
                     move it; move the others around it"
                        .into(),
                ));
            }
            Ok(format!("the authentication setting `{name}`"))
        })
        .says_where("move", "top", "to the top")
        .says_where("move", "bottom", "to the bottom")
        .names_another("move", "before", "to the place before")
        .names_another("move", "after", "to the place after")
}

async fn move_one(
    client: AuthSettingsClient,
    found: Found,
    matches: ArgMatches,
) -> Result<Value, Error> {
    let place = match &found.other_id {
        Some(_) if matches.contains_id("before") => MovePosition::Before,
        Some(_) => MovePosition::After,
        None if matches.get_flag("top") => MovePosition::Top,
        None => MovePosition::Bottom,
    };
    let to = found.other_id.clone().map_or(Patch::Unset, Patch::Value);
    let body = AuthSettingsMoveModel::builder()
        .name(found.id.clone())
        .r#where(place.clone())
        .destination(to)
        .build()?;
    client.move_rule(&body, None).await?;

    // From here on the service has moved it, whatever comes.
    let names = names(client).await.map_err(|error| {
        Error::Operational(format!(
            "{MOVED}, but the list cannot be read again: {error}; look at it with `list` before you try again"
        ))
    })?;
    let place_of = |name: &str| names.iter().position(|one| one == name);
    let now = place_of(&found.id);
    let other = found.other_id.as_deref().and_then(place_of);
    let is_there = now.is_some_and(|now| match place {
        MovePosition::Top => now == 0,
        MovePosition::Bottom => now + 1 == names.len(),
        MovePosition::Before => other == Some(now + 1),
        _ => other.is_some_and(|other| other + 1 == now),
    });
    match now {
        Some(now) if is_there => Ok(json!({"name": found.id, "place": now + 1, "of": names.len()})),
        _ => Err(Error::Operational(format!(
            "{MOVED}, but the list does not have it at that place; look at it with `list`"
        ))),
    }
}

/// The names in the order of the list.
async fn names(client: AuthSettingsClient) -> Result<Vec<String>, Error> {
    let settings = settings(client).await?;
    let names = settings.iter().filter_map(|one| one["name"].as_str());
    Ok(names.map(str::to_owned).collect())
}

/// All of them, in the order of the list.
async fn settings(client: AuthSettingsClient) -> Result<Vec<Value>, Error> {
    let mut all = Vec::new();
    let list = async |client: AuthSettingsClient, size, offset| {
        let offset = u32::try_from(offset)
            .map_err(|_| scm_sdk::Error::new(scm_sdk::ErrorKind::Validation))?;
        let options = ListOptions::new().limit(size).offset(offset);
        let page = client.list(&options, None).await?;
        Ok((page.data, page.total))
    };
    read_while(
        client,
        PAGE,
        "/name",
        &[],
        list,
        async |settings: &[Value]| {
            all.extend_from_slice(settings);
            Ok(false)
        },
    )
    .await?;
    Ok(all)
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    refuse_from_elsewhere(before, after, given)?;
    let os = &given["os"];
    if os.is_null() || before["os"] == *os || SYSTEMS.iter().any(|known| os == known) {
        return Ok(());
    }
    Err(Error::Operational(format!(
        "`os` must be one of {}",
        SYSTEMS.join(", ")
    )))
}
