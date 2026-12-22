//! What a debug build finds wrong in a description, with the types of the SDK (ADR 0006).

use std::panic::{AssertUnwindSafe, catch_unwind};

use scm_cli::resource::{Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use scm_cli::tenant::Service;
use scm_sdk::airs::management::{
    ManagementClient, PaginationOptions, ProfilesClient, TopicListOptions, TopicsClient,
};
use scm_sdk::shared::iam::{IamCustomRolesClient, IamServiceAccountsClient};
use scm_sdk::strata::{ListOptions, objects::AddressClient};

const NAMES: Names = Names {
    name: "things",
    one: "thing",
    about: "Things",
};
const NAMED: Identity = Identity::id(IdForm::Any, "/id").named("/name");

/// What is wrong, or nothing if the commands can be made.
fn problem<C: 'static>(resource: &Resource<C>) -> String {
    match catch_unwind(AssertUnwindSafe(|| resource.command())) {
        Ok(_) => String::new(),
        Err(panic) => panic.downcast_ref::<String>().cloned().unwrap_or_default(),
    }
}

fn addresses(identity: Identity) -> Resource<AddressClient> {
    Resource::new(NAMES, identity, Service::Strata, AddressClient::new)
        .list(async |client, _| Ok(client.list(&ListOptions::new(), None).await?.data))
        .create(async |client, body| client.create(&body, None).await)
}

#[test]
fn a_typo_is_found_wherever_the_pointer_is() {
    assert_eq!(problem(&addresses(NAMED)), "");
    let wrong_id = Identity::id(IdForm::Uuid, "/idd").named("/name");
    let wrong_name = Identity::id(IdForm::Uuid, "/id").named("/nam");
    for (resource, pointer) in [
        (addresses(wrong_id), "/idd"),
        (addresses(wrong_name), "/nam"),
        (addresses(NAMED).version("/revison"), "/revison"),
        (
            addresses(NAMED).secret_at("/nope", WhenUnchanged::LeaveOut),
            "/nope",
        ),
        (
            addresses(NAMED).fields([Field::read_only("nope2")]),
            "/nope2",
        ),
    ] {
        let problem = problem(&resource);
        assert!(problem.contains(&format!("`{pointer}`")), "{problem}");
    }
}

#[test]
fn a_typo_is_found_although_the_body_needs_more() {
    let topics = |version, flag| {
        let identity = Identity::id(IdForm::Uuid, "/topic_id").named("/topic_name");
        let connect = |client| Ok(ManagementClient::new(client)?.topics());
        Resource::new(NAMES, identity, Service::Apps, connect)
            .list(async |client: TopicsClient, _| {
                let page = client.list(TopicListOptions::default(), None).await?;
                Ok(page.custom_topics.into_option().unwrap_or_default())
            })
            .create(async |client, body| client.create(&body, None).await)
            .version(version)
            .fields([Field::boolean(flag, "Whether it is in use")])
    };
    assert_eq!(problem(&topics("/revision", "active")), "");
    assert!(problem(&topics("/revison", "active")).contains("`/revison`"));
    assert!(problem(&topics("/revision", "activ")).contains("`/activ`"));
}

#[test]
fn a_call_for_a_whole_item_is_not_taken_for_one_for_changes() {
    let roles = || {
        Resource::new(NAMES, NAMED, Service::Sase, IamCustomRolesClient::new)
            .list(async |client, _| Ok(client.list(None).await?.items().to_vec()))
            .get(async |client, id| client.get(&id, None).await)
    };
    let whole =
        roles().replace(async |client, found, body| client.update(&found.id, &body, None).await);
    assert_eq!(problem(&whole), "");
    let changes =
        roles().update(async |client, found, body| client.update(&found.id, &body, None).await);
    assert!(problem(&changes).contains("`replace`"));
}

/// The first keeps a wrong value for a field it knows. The second needs a field that is not in the
/// description, and does not say which. This is why every secret and version needs a test of its own.
#[test]
fn some_types_tell_nothing() {
    let accounts = Resource::new(NAMES, NAMED, Service::Sase, IamServiceAccountsClient::new)
        .list(async |client, _| Ok(client.list(None).await?.items().to_vec()))
        .get(async |client, id| client.get(&id, None).await)
        .secret_at("/client_secrte", WhenUnchanged::LeaveOut);
    assert_eq!(problem(&accounts), "");

    let identity = Identity::id(IdForm::Uuid, "/profile_id").named("/profile_name");
    let connect = |client| Ok(ManagementClient::new(client)?.profiles());
    let profiles = Resource::<ProfilesClient>::new(NAMES, identity, Service::Apps, connect)
        .list(async |client, _| {
            let page = client.list(PaginationOptions::default(), None).await?;
            Ok(page.ai_profiles.into_option().unwrap_or_default())
        })
        .get(async |client, id| client.get(&id, None).await)
        .create(async |client, body| client.create(&body, None).await)
        .fields([Field::boolean("activ", "Whether it is in use")]);
    assert_eq!(problem(&profiles), "");
}
