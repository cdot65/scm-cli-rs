use scm_sdk::prisma_access::mobile_agent::ForwardingProfileUserLocationsClient;
use scm_sdk::strata::{ListOptions, ListPage};
use scm_sdk::{Client, RawRequest, Result as SdkResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{
    DELETE_IN_RULES, DELETED_FROM_RULES, FOLDER, IN_RULES, folder, refuse_from_elsewhere, with_id,
};
use crate::error::Error;
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource};
use crate::sase::request;
use crate::shared::calls::{PAGE, page};
use crate::tenant::Service;

const PATH: &str = "/config/mobile-agent/v1/forwarding-profile-user-locations";

/// The client of the SDK, and one for what its types cannot say.
type Clients = (ForwardingProfileUserLocationsClient, Client);

/// A user location as the service has it. The vendor's specification, and so the SDK, puts both ways to find a user
/// below `choice`, which the service drops without a word (scm-sdk-rs issue 53).
#[derive(Serialize, Deserialize)]
struct UserLocation {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ip_addresses: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    internal_host_detection: Option<HostDetection>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

#[derive(Serialize, Deserialize)]
struct HostDetection {
    #[serde(skip_serializing_if = "Option::is_none")]
    ip_address: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fqdn: Option<String>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

pub(super) fn forwarding_user_locations() -> Resource<Clients> {
    let way = |name| {
        Field::only_in_file(name)
            .one_of("way to find it")
            .required()
    };
    let resource = Resource::new(
        Names {
            name: "forwarding-user-locations",
            one: "user location",
            about: "User locations for the rules of forwarding profiles",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        |client| {
            let sdk = ForwardingProfileUserLocationsClient::new(client.clone())?;
            Ok((sdk, client))
        },
    )
    .fields([
        Field::text("description", "What it is for"),
        way("internal-host-detection").only_if_there(),
        way("ip-addresses").heading("IP addresses").only_if_there(),
    ])
    .help_note(
        "It says where a user is, such as in the office. It is not a location of Prisma Access.",
    )
    .update_note("The internal host or the addresses come from a file: use `replace` or `import`.")
    .change_help(IN_RULES)
    .delete_help(DELETE_IN_RULES);
    with_id(with_calls(resource))
        .settle(settle)
        .delete_warning(async |_, _| Ok(Some(DELETED_FROM_RULES.into())))
}

fn with_calls(resource: Resource<Clients>) -> Resource<Clients> {
    resource
        .list_by_offset_checked(PAGE, async |(_, client), query, offset| {
            let page = page(&query, offset, async |options| list(&client, options).await).await;
            page.map_err(|failure| match failure {
                Failure::Sdk(error) => Failure::of_strata(error),
                failure => failure,
            })
        })
        .get_checked(async |(_, client), id: String| {
            let request = RawRequest::read(PATH).segment(id)?;
            let location = client.send_json(request, None).await;
            location.map_err(Failure::of_strata) as Result<UserLocation, _>
        })
        .create_checked(async |(_, client), body: UserLocation| {
            let request = request(&client, "POST", PATH, &body)?.query(folder());
            let location = client.send_json(request, None).await;
            location.map_err(Failure::of_strata) as Result<UserLocation, _>
        })
        .replace_checked(async |(_, client), found, body: UserLocation| {
            let request = request(&client, "PUT", PATH, &body)?.segment(&found.id)?;
            let location = client.send_json(request, None).await;
            location.map_err(Failure::of_strata) as Result<UserLocation, _>
        })
        .delete(async |(sdk, _), found| sdk.delete(&found.id, None).await)
}

async fn list(client: &Client, options: ListOptions) -> SdkResult<ListPage<UserLocation>> {
    let numbers = [("limit", options.limit), ("offset", options.offset)];
    let numbers = numbers.map(|(name, number)| (name, number.map(|number| number.to_string())));
    let texts = [("folder", Some(FOLDER.to_owned())), ("name", options.name)];
    let query = texts.into_iter().chain(numbers);
    let query = query.filter_map(|(name, value)| Some((name.to_owned(), value?)));
    client
        .send_json(RawRequest::read(PATH).query(query), None)
        .await
}

/// The service would take it, and make a location that finds nobody.
fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    if !given["choice"].is_null() {
        return Err(Error::Operational(
            "the service ignores `choice`, which the vendor documents; put `ip_addresses`, a list of texts, or \
             `internal_host_detection` in the place of it"
                .into(),
        ));
    }
    refuse_from_elsewhere(before, after, given)
}
