//! `scm browser cloud-storage`: where the browser can save files. The service never shows the credentials, tries them
//! before it saves them, and wants all of them with each change.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::{Value, json};

use super::change::{To, send};
use super::integrations::{STORAGE_PATH, storage};
use crate::error::Error;
use crate::resource::{Failure, Field, Resource, WhenUnchanged};

/// What each kind needs, by the name of its object: the field, and its flag.
const KINDS: &[(&str, &[(&str, &str)])] = &[
    (
        "microsoft",
        &[
            ("tenantId", "--microsoft-tenant-id"),
            ("clientId", "--microsoft-client-id"),
            (
                "clientSecret",
                "--client-secret-stdin` or `--client-secret-file",
            ),
        ],
    ),
    (
        "google",
        &[
            ("emailAddress", "--google-email"),
            (
                "serviceAccountKey",
                "--service-account-key-stdin` or `--service-account-key-file",
            ),
        ],
    ),
];

const LONGEST_NAME: usize = 30;

const LOOK: &str = "look at it with `cloud-storage list` before you try again";
const REFUSED: &str = "the provider did not accept these credentials, and nothing was saved";
const IN_USE: &str = "a rule still uses this cloud storage, so take it out of the rule first";
const TAKEN: &str = "another cloud storage has this name";

pub(super) fn cloud_storage() -> Resource<PrismaBrowserClient> {
    storage()
        .fields([
            Field::choice("type", &["microsoft", "google"], "Whose storage it is: OneDrive or Google Drive")
                .required()
                .only_on_create()
                .in_list(),
            Field::read_only("status").in_list(),
            Field::text("microsoft-tenant-id", "ID of the tenant in Microsoft Entra ID")
                .at("/microsoft/tenantId")
                .only_if_there(),
            Field::text("microsoft-client-id", "ID of the application in Microsoft Entra ID")
                .at("/microsoft/clientId")
                .only_if_there(),
            Field::secret("client-secret", WhenUnchanged::Refuse, "the client secret of the application")
                .at("/microsoft/clientSecret")
                .only_if_there(),
            Field::text("google-email", "Email address of an administrator of Google Workspace")
                .at("/google/emailAddress")
                .only_if_there(),
            Field::secret(
                "service-account-key",
                WhenUnchanged::Refuse,
                "the JSON key of the service account at Google",
            )
            .at("/google/serviceAccountKey")
            .only_if_there(),
        ])
        .help_note(
            "The service tries each connection for these commands, so they can take a while. It never shows the \
             credentials. No real one was seen yet: a real tenant only refused credentials that were wrong.",
        )
        .create_note(
            "`microsoft` needs `--microsoft-tenant-id`, `--microsoft-client-id` and the client secret, and `google` \
             needs `--google-email` and the key, as Google gave it or as base64. The service tries them before it saves anything.",
        )
        .update_note(
            "Only the credentials can change, and the client secret or the key is needed with every change. The old \
             ones are gone then.",
        )
        .prepare(prepare)
        .answers_with_receipt()
        .without_export()
        .create_checked(async |browser, body: Value| {
            let to = ("POST", STORAGE_PATH, &[][..]);
            let known = [(409, TAKEN), (422, REFUSED)];
            Ok::<_, Failure>(send(&browser, to, &body, &known, LOOK).await?)
        })
        .update_checked(async |browser, found, body: Value| {
            let to: To<'_> = ("PUT", STORAGE_PATH, &[&found.id]);
            Ok::<_, Failure>(send(&browser, to, &body, &[(422, REFUSED)], LOOK).await?)
        })
        .delete_checked(async |browser, found| {
            let to: To<'_> = ("DELETE", STORAGE_PATH, &[&found.id]);
            send(&browser, to, &Value::Null, &[(409, IN_USE)], LOOK).await?;
            Ok(())
        })
}

/// Makes `body` what the service takes: all credentials of the one kind, and for a new one also its name and kind.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let wrong = |why: String| Err(Error::Operational(why));
    let kind = current.unwrap_or(body)["type"].as_str().unwrap_or_default();
    let Some((kind, needed)) = KINDS.iter().find(|(name, _)| *name == kind) else {
        return wrong("scm knows only the types `microsoft` and `google`".into());
    };
    let is_other = |name: &&str| name != kind && !body[*name].is_null();
    if let Some(other) = KINDS.iter().map(|(name, _)| *name).find(is_other) {
        return wrong(format!(
            "it has the type `{kind}`, so it takes nothing of `{other}`"
        ));
    }
    if current.is_none()
        && let Some(field) = unknown(body, kind, needed)
    {
        return wrong(format!(
            "scm does not know the field `{field}` of a cloud storage of the type `{kind}`, so it would be lost"
        ));
    }
    let mut credentials = json!({});
    for (field, flag) in *needed {
        let value = &body[*kind][*field];
        if value.as_str().is_none_or(|value| value.trim().is_empty()) {
            return wrong(format!("the type `{kind}` needs `{flag}`"));
        }
        credentials[*field] = value.clone();
    }
    let mut sent = json!({*kind: credentials});
    if current.is_none() {
        let name = body["displayName"].as_str().unwrap_or_default();
        if name.chars().count() > LONGEST_NAME {
            return wrong(format!(
                "the name can have at most {LONGEST_NAME} characters"
            ));
        }
        sent["displayName"] = name.into();
        sent["type"] = (*kind).into();
    }
    *body = sent;
    Ok(())
}

/// The first field of a new item that `prepare` would leave out. The ID and the status are gone by then, and null is
/// nothing to lose.
fn unknown(body: &Value, kind: &str, needed: &[(&str, &str)]) -> Option<String> {
    let given = |item: &Value| -> Vec<String> {
        let fields = item.as_object().into_iter().flatten();
        let fields = fields.filter(|(_, value)| !value.is_null());
        fields.map(|(name, _)| name.clone()).collect()
    };
    let mut top = given(body).into_iter();
    let top = top.find(|name| !["displayName", "type", kind].contains(&name.as_str()));
    top.or_else(|| {
        let mut inner = given(&body[kind]).into_iter();
        let name = inner.find(|name| needed.iter().all(|(known, _)| known != name))?;
        Some(format!("{kind}.{name}"))
    })
}
