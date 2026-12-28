//! `scm subscription`: the licenses of a tenant and the instances that use them. Both are only read (DESIGN section 5
//! says why).

use clap::{Arg, ArgAction};
use scm_sdk::shared::subscription::{InstancesClient, LicensesClient};
use serde_json::Value;

use crate::resource::guess::is_suspect;
use crate::resource::{Area, Field, IdForm, Identity, Names, Resource, WhenUnchanged, is_plain};
use crate::tenant::Service;

/// What the help of both resources says.
macro_rules! note {
    ($more:literal) => {
        concat!(
            "The service sends one list without pages and does not say \
             how many items there are, so scm cannot notice if some are missing. ",
            $more
        )
    };
}

pub(crate) fn area() -> Area {
    Area::new("subscription", "Licenses, and the instances that use them")
        .resource(instances())
        .resource(licenses())
}

/// Instances can lack an ID or share one, so the name is their identity here, and the list shows every one.
fn instances() -> Resource<InstancesClient> {
    let with_children = Arg::new("with-children")
        .long("with-children")
        .action(ArgAction::SetTrue)
        .help("Show the instances of the tenants below too");
    let resource = Resource::new(
        Names {
            name: "instances",
            one: "instance",
            about: "Instances of applications that use a license",
        },
        Identity::name("/tenant_instance_name"),
        Service::Sase,
        InstancesClient::new,
    )
    .fields([
        Field::read_only("instance-id")
            .heading("Instance ID")
            .in_list(),
        Field::read_only("app-id")
            .heading("Application")
            .in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("region").in_list(),
        Field::read_only("tsg-id").in_list(),
    ])
    .help_note(note!(
        "Several instances can have the same name, and some may have no ID.\n\n`--output json` has every field, also the serial number \
         and the names of the support account and of the person who made the instance, so take care who gets the \
         output. Secrets, such as the auth code, are hidden."
    ))
    .filters([with_children])
    .secret_at("/auth_code", WhenUnchanged::Refuse)
    .secret_at("/extra/wildfire_api_key", WhenUnchanged::Refuse)
    .address_at("/url")
    .list(async |client, query| {
        // By the vendor's document, `false` would ask for the tenants below too.
        let with_children = query.filter::<bool>("with-children");
        client.list(with_children, None).await
    })
    .without_get();
    let messages = ["/message", "/provisioning_message"];
    let resource = messages.into_iter().fold(resource, |resource, field| {
        resource.secret_unless(field, WhenUnchanged::Refuse, |item, name| {
            !item[name].as_str().is_some_and(has_more_in_address)
        })
    });
    // The first pointer of each is for a text in the place of the whole field.
    let open = [
        "/developer_defined_fields/*",
        "/developer_defined_fields/**",
        "/extra/*",
        "/extra/**",
        "/runtime_attributes/*",
        "/runtime_attributes/**",
    ];
    open.into_iter().fold(resource, |resource, field| {
        resource.secret_unless(field, WhenUnchanged::Refuse, is_public)
    })
}

/// The fields with room for anything. The vendor documents an object in each.
const OPEN: [&str; 3] = ["developer_defined_fields", "extra", "runtime_attributes"];

/// Whether what `holder` has under `name`, in one of the fields with room for anything, is no secret. In a text with
/// more than one value, such as JSON, no name of a field says what is a secret.
fn is_public(holder: &Value, name: &str) -> bool {
    let value = holder
        .get(name)
        .or_else(|| holder.get(name.parse::<usize>().ok()?));
    let Some(text) = value.and_then(Value::as_str) else {
        return true;
    };
    // As in `{"name": "api_key", "value": "..."}`. Beside a `value`, the name can be in any field.
    let is_one_of =
        |names: &[&str], name: &str| names.iter().any(|one| one.eq_ignore_ascii_case(name));
    let is_value = is_one_of(&["value", "values", "val", "data", "content"], name);
    let is_named_beside = holder.as_object().is_some_and(|fields| {
        let mut others = fields.iter().filter(|(other, _)| {
            *other != name && (is_value || is_one_of(&["name", "key"], other))
        });
        others.any(|(_, other)| other.as_str().is_some_and(is_name_of_secret))
    });
    !OPEN.contains(&name)
        && !text.contains(['{', '[', '"', '='])
        && !has_more_in_address(text)
        && !is_named_beside
}

fn is_name_of_secret(text: &str) -> bool {
    !text.contains(char::is_whitespace) && is_suspect(&format!("/{text}"))
}

/// Whether `text` has an address with more than a host and a path, such as a login or a signed query.
fn has_more_in_address(text: &str) -> bool {
    text.contains("://") && text.contains(['@', '?', '#'])
}

fn licenses() -> Resource<LicensesClient> {
    let parse = |text: &str| {
        // Clap's text is never shown.
        is_plain(text).then(|| text.to_owned()).ok_or("not a value")
    };
    let license_id = Arg::new("license-id")
        .long("license-id")
        .value_name("ID")
        .value_parser(parse)
        .help("Show only the licenses with this ID");
    Resource::new(
        Names {
            name: "licenses",
            one: "license",
            about: "Licenses that were claimed for the tenant",
        },
        // The vendor's own example has one ID for the licenses of two applications.
        Identity::id(IdForm::Any, "/license_id").id_is_shared(),
        Service::Sase,
        LicensesClient::new,
    )
    .fields([
        Field::read_only("app-id")
            .heading("Application")
            .in_list(),
        Field::read_only("claim-at").heading("Claimed").in_list(),
        Field::read_only("licenses").in_list(),
    ])
    .help_note(note!(
        "Several applications can have a license with the same ID.\n\n`licenses` has the type, the size, what is left \
         of it and the end of each license. `--output json` also has the email address of the person who claimed it, \
         so take care who gets the output."
    ))
    .filters([license_id])
    .list(async |client, query| {
        let license_id = query.filter::<String>("license-id");
        client.list(license_id.as_deref(), None).await
    })
    .without_get()
}
