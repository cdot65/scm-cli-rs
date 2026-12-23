//! `scm airs workspaces`, through the Workspace Service (DESIGN section 6).

use scm_sdk::ErrorKind;
use scm_sdk::airs::gateway::{WorkspaceServiceClient, WorkspaceServiceListOptions};
use serde_json::Value;

use crate::connection::under;
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, More, Names, Resource, is_plain};
use crate::tenant::Service;

/// The most characters that the service takes.
pub(crate) const LIMITS: &[(&str, usize)] =
    &[("name", 128), ("description", 500), ("scope_name", 64)];

/// The service has no call that deletes one.
pub(crate) fn workspaces() -> Resource<WorkspaceServiceClient> {
    Resource::new(
        Names {
            name: "workspaces",
            one: "workspace",
            about: "Workspaces",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Sase,
        |client| WorkspaceServiceClient::new(under(&client, "/airs/workspace/v1")?),
    )
    .fields([
        Field::text("description", "What it is for").in_list(),
        Field::text("scope-name", "The IAM scope it is for, which has to exist")
            .required()
            .only_on_create()
            .in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("is-default"),
        Field::read_only("tsg-id"),
        Field::read_only("created-at"),
        Field::read_only("updated-at"),
        Field::read_only("created-by"),
    ])
    .create_note(
        "A workspace cannot be deleted. A new one is not bound to its scope yet, so the roles on \
         that scope do not cover it. `scm iam scopes bind <scope> --workspace-id <uuid>` binds it. \
         `scm workflows workspace-bootstrap` does all of this for a new workspace.",
    )
    .prepare(|body, _| prepare(body))
    .list_by_offset(100, async |client, query, offset| {
        let mut options = WorkspaceServiceListOptions::default();
        options.limit = Some(query.size);
        options.offset = Some(offset);
        // Not `name`, which finds parts of a name. The SDK sends no control characters.
        options.exact_name = query.name.filter(|name| is_plain(name));
        let page = client.list(&options, None).await?;
        let total = page.total_count.as_u64();
        let total = total.ok_or_else(|| scm_sdk::Error::new(ErrorKind::Decode))?;
        Ok((page.workspaces, More::Total(total)))
    })
    .get(async |client, id| client.get(&id, None).await)
    .create(async |client, body| client.create(&body, None).await)
    .replace(async |client, found, body| client.update(&found.id, &body, None).await)
}

/// A new workspace cannot have null for its description, and a change needs it, null or not. Only the
/// body of a new one has the scope.
fn prepare(body: &mut Value) -> Result<(), Error> {
    for (field, most) in LIMITS {
        let text = body[*field].as_str().unwrap_or_default();
        if text.chars().count() > *most {
            return Err(Error::Operational(format!(
                "`{field}` must have at most {most} characters"
            )));
        }
    }
    let Some(fields) = body.as_object_mut() else {
        return Ok(());
    };
    if !fields.contains_key("scope_name") {
        fields.entry("description").or_insert(Value::Null);
    } else if fields.get("description").is_some_and(Value::is_null) {
        fields.remove("description");
    }
    Ok(())
}
