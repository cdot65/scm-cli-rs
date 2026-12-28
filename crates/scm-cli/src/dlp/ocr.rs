//! `scm dlp ocr`: whether Enterprise DLP reads the text in images, for each service that uses it.

use scm_sdk::dlp::DlpClient;
use scm_sdk::dlp::models::api_v2::OcrEnablementRequest;
use scm_sdk::{ErrorKind, RawRequest};
use serde_json::{Map, Value, json};

use super::raw;
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Failure, Field, Identity, More, Names, Resource};
use crate::tenant::Service;

const ONE: &str = "OCR setting";

pub(super) fn ocr() -> Resource<DlpClient> {
    Resource::new(
        Names {
            name: "ocr",
            one: ONE,
            about: "OCR settings",
        },
        Identity::name("/service_name").name_is_fixed(),
        Service::Dlp,
        DlpClient::new,
    )
    .fields([
        Field::choice(
            "enablement",
            &["ENABLED", "DISABLED", "REQUESTED"],
            "Whether the service reads text in images; the vendor does not say what `REQUESTED` does",
        )
        .at("/ocr_enablement")
        .heading("OCR")
        .in_list(),
        Field::read_only("banner").at("/ocr_enablement_banner"),
        Field::read_only("audit-metadata").only_in_json(),
    ])
    .help_note(
        "OCR reads the text in images. Each service has a setting of its own: the item is the name of a service, such as `ngfw` or `prisma-access`. `list` shows all of them. The setting \
         of `airs` can only be looked at.",
    )
    .update_note(
        "This is for everybody who uses the service, so it always asks first. `--force` does not ask, and without a \
         terminal only `--force` works. A dry run asks nothing.",
    )
    .answers_with_receipt()
    .asks_before_change(
        "is for everything in the tenant that uses this service",
        "look at the setting with `get`, because it may already count",
    )
    .prepare(prepare)
    // The SDK reads one object, and a real tenant answered with a list, also if one service was asked for.
    .list_with_total_checked(async |dlp, _| {
        let services = raw::send(&dlp, RawRequest::read("/v2/api/ocr")).await?;
        let Value::Array(services) = services else {
            return Err(scm_sdk::Error::new(ErrorKind::Decode).into());
        };
        let total = More::Total(services.len() as u64);
        Ok::<_, Failure>((services, total))
    })
    .update(async |dlp, _, body: Map<String, Value>| {
        let body: OcrEnablementRequest = serde_json::from_value(body.into())
            .map_err(|_| scm_sdk::Error::new(ErrorKind::Validation))?;
        dlp.ocr().update(&body, Some(&without_response_defaults()?)).await
    })
}

/// The request names the service in another field than the answer, and does not take every service of the list.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    const TARGET: &str = "target_service_name";
    let service = current.map_or(Value::Null, |current| current["service_name"].clone());
    let probe = json!({TARGET: service, "ocr_enablement": "ENABLED"});
    if refuse_wrong(OcrEnablementRequest::SCHEMA, ONE, &probe).is_err() {
        return Err(Error::Operational(
            "nothing changed: the vendor documents no change for this service, so it can only be looked at".into(),
        ));
    }
    body[TARGET] = service;
    refuse_wrong(OcrEnablementRequest::SCHEMA, ONE, body)
}
