use scm_sdk::prisma_access::ztna::ZtnaClient;
use serde_json::{Value, json};

use crate::error::Error;
use crate::resource::{Failure, Identity, Names, Resource};
use crate::tenant::Service;

/// Not with the region that the other resources have: no request for the images has one.
pub(super) fn connector_images() -> Resource<ZtnaClient> {
    Resource::new(
        Names {
            name: "connector-images",
            one: "connector image",
            about: "Versions of the software of connectors",
        },
        Identity::name("/image_id"),
        Service::Sase,
        ZtnaClient::new,
    )
    .help_note(
        "Nobody has tried this with a real tenant yet.\n\nAn image is what `--image` of `schedule-upgrade` takes, for \
         a connector or a connector group. The request names no region, because the vendor documents none for it, so \
         there is no `--region`. Nothing says whether the list is whole.",
    )
    .list_with_total_checked(async |client, _| {
        let answer = client.connector_images().list(None).await?;
        let images = answer.as_value().as_array();
        let images = images.and_then(|images| images.iter().map(Value::as_str).collect());
        // Anything else could have a secret in it.
        let images: Vec<&str> = images.ok_or_else(|| {
            Error::Operational(
                "the service answered with something that is not a list of texts, so scm does not show it".into(),
            )
        })?;
        let images = images.iter().map(|image| json!({"image_id": image}));
        Ok::<(Vec<Value>, Option<u64>), Failure>((images.collect(), None))
    })
    .without_get()
}
