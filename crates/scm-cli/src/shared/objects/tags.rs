use scm_sdk::strata::objects::TagClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::tenant::Service;

/// The names in the vendor's specification, in its order.
const COLOURS: &[&str] = &[
    "Red",
    "Green",
    "Blue",
    "Yellow",
    "Copper",
    "Orange",
    "Purple",
    "Gray",
    "Light Green",
    "Cyan",
    "Light Gray",
    "Blue Gray",
    "Lime",
    "Black",
    "Gold",
    "Brown",
    "Olive",
    "Maroon",
    "Red-Orange",
    "Yellow-Orange",
    "Forest Green",
    "Turquoise Blue",
    "Azure Blue",
    "Cerulean Blue",
    "Midnight Blue",
    "Medium Blue",
    "Cobalt Blue",
    "Violet Blue",
    "Blue Violet",
    "Medium Violet",
    "Medium Rose",
    "Lavender",
    "Orchid",
    "Thistle",
    "Peach",
    "Salmon",
    "Magenta",
    "Red Violet",
    "Mahogany",
    "Burnt Sienna",
    "Chestnut",
];

pub(super) fn tags() -> Resource<TagClient> {
    let resource = Resource::new(
        Names {
            name: "tags",
            one: "tag",
            about: "Tags, which mark other objects and rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        TagClient::new,
    )
    .fields([
        // Nobody knows whether the vendor's list is complete.
        Field::choice(
            "color",
            COLOURS,
            "Its color; a file can also have another one",
        )
        .file_takes_any()
        .in_list(),
        Field::text("comments", "What it is for").in_list(),
    ])
    .prepare(refuse_other_comments);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL))
}

/// The SDK says that an answer can have an object there, and a change takes only text.
fn refuse_other_comments(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    match &body["comments"] {
        Value::Null | Value::String(_) => Ok(()),
        _ => Err(Error::Operational(
            "the service sent `comments` that are not text, and scm cannot send them back; give the text in the \
             same change with `--comments`"
                .into(),
        )),
    }
}
