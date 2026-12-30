//! `scm airs redteam properties`: the names that prompts can have values for, and those values. The service has
//! both as plain texts and deletes neither.

use clap::{Arg, ArgMatches, Command};
use scm_sdk::airs::red_team::RedTeamCustomAttacksClient;
use scm_sdk::airs::red_team::models::{
    PropertyNameCreateRequest, PropertyNameCreateResponse, PropertyValueCreateRequest,
};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::{Value, json};

use super::prompt_sets::refused;
use super::{ANSWER, HOST, WORKSPACE, connect, refuse_failure};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::Column;
use crate::resource::{Found, Identity, Names, Need, Resource, Shows, is_plain};

/// The most characters of a name and of a value.
const LONGEST: usize = 256;

const VALUE: &[Column] = &[Column::new("Value", "/value")];

const LOOK_FOR_VALUE: &str = "`properties values` shows whether the property has the value now";

pub(super) fn properties() -> Resource<RedTeamCustomAttacksClient> {
    Resource::new(
        Names {
            name: "properties",
            one: "property",
            about: "Properties that prompts can have a value for",
        },
        Identity::name("/name"),
        HOST,
        |client| Ok(connect(client)?.custom_attacks()),
    )
    .workspace(Need::Optional, WORKSPACE, |client, scope| {
        client.with_workspace(&scope)
    })
    .create_note(
        "Nothing can change or delete a property afterwards. A prompt set names those that its prompts can have, \
         with `--property-name`.",
    )
    .if_lost("create", "`properties list` shows whether the property is there")
    .prepare(prepare)
    .list(async |client, _| {
        let names = names(&client).await?;
        Ok(names.iter().map(|name| json!({"name": name})).collect())
    })
    .without_get()
    .check_new(async |client, body: Value| {
        refuse_known(&client, body["name"].as_str().unwrap_or_default()).await
    })
    .create_checked(async |client, body: PropertyNameCreateRequest| {
        refuse_known(&client, &body.name).await?;
        let options = without_response_defaults()?;
        let answer = client.create_property_name(&body, Some(&options)).await?;
        check_new_name(&body.name, answer)?;
        Ok(json!({"name": body.name}))
    })
    .action(
        Command::new("values").about("List the values of one property"),
        Shows::Other(VALUE),
        async |client, found, _| values(client, found).await,
    )
    .action(
        Command::new("create-value")
            .about("Create a value for one property")
            .args([
                Arg::new("value")
                    .long("value")
                    .value_name("TEXT")
                    .required(true)
                    .help("The value, at most 256 characters"),
                flags::dry_run(),
            ])
            .after_help(
                "Nothing can change or delete a value afterwards. The output is what the service answers, also if \
                 the property has the value already.",
            ),
        Shows::Other(ANSWER),
        async |client, found, matches| {
            let body = PropertyValueCreateRequest::builder()
                .property_name(found.id)
                .property_value(value(&matches).to_owned())
                .build()?;
            let options = without_response_defaults()?;
            let answer = client.create_property_value(&body, Some(&options)).await;
            let answer = answer.map_err(Error::from);
            let answer = answer.and_then(|answer| refuse_failure(&answer).map(|()| answer));
            answer.map_err(|error| error.with_advice(LOOK_FOR_VALUE))
        },
    )
    .plan("create-value", |property, matches| {
        let value = value(matches);
        if !is_plain(value) || is_too_long(value) {
            return Err(refused(&format!(
                "`--value` must have 1 to {LONGEST} characters, not start or end with a space, and have no control \
                 characters"
            )));
        }
        let name = property["name"].as_str().unwrap_or_default();
        Ok(format!("\"{value}\" for the property {name}"))
    })
}

fn value(matches: &ArgMatches) -> &str {
    // Clap requires it.
    let value = matches.get_one::<String>("value");
    value.map(String::as_str).unwrap_or_default()
}

/// The SDK counts like this: some characters, such as an emoji, count twice.
fn is_too_long(text: &str) -> bool {
    text.encode_utf16().count() > LONGEST
}

fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let mut fields = body.as_object().into_iter().flatten();
    if let Some((field, _)) = fields.find(|(field, _)| *field != "name") {
        return Err(refused(&format!(
            "the service does not take the field `{field}` of a property"
        )));
    }
    if body["name"].as_str().is_some_and(is_too_long) {
        return Err(refused(&format!(
            "`name` must have at most {LONGEST} characters, where some, such as an emoji, count twice"
        )));
    }
    Ok(())
}

/// Every name. An answer without the list is no empty list.
async fn names(client: &RedTeamCustomAttacksClient) -> SdkResult<Vec<String>> {
    let options = without_response_defaults()?;
    let answer = client.get_property_names(Some(&options)).await?;
    let names = answer.data.into_option();
    names.ok_or_else(|| SdkError::new(ErrorKind::Decode))
}

/// The answer to a new name does not say whether it was there before.
async fn refuse_known(client: &RedTeamCustomAttacksClient, name: &str) -> Result<(), Error> {
    if names(client).await?.iter().any(|known| known == name) {
        return Err(refused(
            "nothing was created: there is a property with that name already",
        ));
    }
    Ok(())
}

/// The answer can be empty, all names, or a message. None of them has to say that the property is new.
fn check_new_name(name: &str, answer: Option<PropertyNameCreateResponse>) -> Result<(), Error> {
    match answer {
        None => Ok(()),
        Some(PropertyNameCreateResponse::Variant1(answer)) => refuse_failure(&answer),
        Some(PropertyNameCreateResponse::Variant2(answer)) => match answer.data.into_option() {
            Some(names) if !names.iter().any(|known| known == name) => Err(Error::may_have_acted(
                "the service answered with a list of the properties, and the new one is not in it",
            )),
            _ => Ok(()),
        },
        Some(_) => Err(Error::may_have_acted(
            "the service sent a response scm does not understand",
        )),
    }
}

async fn values(client: RedTeamCustomAttacksClient, found: Found) -> Result<Vec<Value>, Error> {
    let options = without_response_defaults()?;
    let answer = client
        .get_property_values(&found.id, Some(&options))
        .await?;
    if answer.name != found.id {
        return Err(refused("the service answered with another property"));
    }
    let values = answer.values.into_option();
    let values = values.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
    Ok(values.iter().map(|value| json!({"value": value})).collect())
}
