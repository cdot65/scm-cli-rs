//! `scm airs runtime customer-apps`. The service has no call that creates one.

use scm_sdk::airs::management::{CustomerAppsClient, PaginationOptions};
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::Value;

use super::{WORKSPACE, connect, consumption};
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, More, Names, Need, Resource, WhenUnchanged};
use crate::tenant::Service;

/// The API keys that use the app, each with the auth code of its deployment profile.
const KEYS: &str = "api_keys_dp_info";

/// The SDK's type for the PUT takes no null in these, but its type for the list lets one through.
const NEVER_NULL: [&str; 2] = ["created_by", "status"];

pub(super) fn customer_apps() -> Resource<CustomerAppsClient> {
    Resource::new(
        Names {
            name: "customer-apps",
            one: "customer app",
            about: "Customer apps",
        },
        Identity::id(IdForm::Any, "/customer_appId").named("/app_name"),
        Service::Apps,
        |client| Ok(connect(client)?.customer_apps()),
    )
    .workspace(Need::Optional, WORKSPACE, |client, id| {
        client.with_workspace(&id)
    })
    .fields([
        Field::text("cloud-provider", "The cloud that it runs in")
            .required()
            .in_list(),
        Field::text("environment", "The environment that it runs in")
            .required()
            .in_list(),
        Field::text("model-name", "The AI model that it uses").in_list(),
        Field::text(
            "ai-agent-framework",
            "The framework that its AI agent is built with",
        )
        .heading("AI agent framework"),
        Field::read_only("tsg-id"),
        Field::read_only("updated-by"),
        Field::read_only("api-keys-dp-info").heading("API keys"),
    ])
    .secret_at("/api_keys_dp_info/*/auth_code", WhenUnchanged::LeaveOut)
    .list_by_offset(100, async |client, query, offset| {
        let mut page = PaginationOptions::default();
        (page.offset, page.limit) = (offset, query.size);
        let page = client.list(page, None).await?;
        // An answer without the list is no empty list.
        let unknown = || SdkError::new(ErrorKind::Decode);
        let apps = page.customer_apps.into_option().ok_or_else(unknown)?;
        let next = page.next_offset.into_option();
        let next = next.map(|next| next.as_u64().ok_or_else(unknown));
        Ok((apps, More::NextOffset(next.transpose()?)))
    })
    .prepare(keep_all)
    .update(async |client, found, body| client.update(&found.id, &body, None).await)
    .updated_by_at("update", "/updated_by")
    .delete(async |client, found| {
        let name = found.item["app_name"].as_str().unwrap_or_default();
        client.delete(name, &found.updated_by, None).await
    })
    .updated_by("delete")
    .deleted_by_name()
    .delete_warning(async |_, found| {
        let keys = found.item[KEYS].as_array().map_or(0, Vec::len);
        let keys = match keys {
            0 => return Ok(None),
            1 => "1 API key uses, and nobody knows what happens to that".to_owned(),
            count => format!("{count} API keys use, and nobody knows what happens to those"),
        };
        Ok(Some(format!("which {keys}")))
    })
    .hand_written(consumption::command(), consumption::run)
}

/// The PUT takes the whole app, and nobody says whether it clears what is left out. So it gets all that the
/// app has, except the keys, which the service sets, and a null that the SDK does not take.
fn keep_all(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    if let (Some(body), Some(now)) = (body.as_object_mut(), current.and_then(Value::as_object)) {
        for (key, value) in now {
            if key == KEYS || (value.is_null() && NEVER_NULL.contains(&key.as_str())) {
                continue;
            }
            body.entry(key).or_insert_with(|| value.clone());
        }
    }
    Ok(())
}
