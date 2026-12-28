//! `scm browser application-plugins`: how the browser sees a sign-in to an application. An application has at most one,
//! and each call takes the ID of the application. That of the plugin is of no use anywhere.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::{Value, json};

use super::change::{To, send};
use super::raw::{self, Place};
use crate::error::Error;
use crate::resource::{Failure, Field, IdForm, Identity, More, Names, Resource, WhenUnchanged};
use crate::tenant::Service;

const PATH: &str = "/seb-api/v1/applications";
const APPLICATIONS: Place = Place::new(PATH);
const PLUGINS: Place = Place::new("/seb-api/v1/applications/plugins");
/// What follows the ID of the application.
const PART: &str = "plugins";

const PARTS: [&str; 3] = ["events", "links", "elements"];
/// The most entries in each of them.
const MOST: usize = 50;

const LOOK: &str = "look at it with `application-plugins get` before you try again";
const THERE: &str =
    "most likely the application has a plugin already, which `application-plugins replace` changes";

pub(super) fn application_plugins() -> Resource<PrismaBrowserClient> {
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "application-plugins",
            one: "application plugin",
            about: "Plugins with which the browser recognizes sign-ins to an application",
        },
        Identity::id(IdForm::Pulid, "/applicationId").id_is_given(),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .fields([
        Field::only_in_file("plugin").required().only_in_json(),
        shown("plugin-id").at("/id").heading("Plugin ID"),
        shown("created").at("/createTime").in_list(),
        shown("updated").at("/updateTime").in_list(),
    ])
    // A header that tells a sign-in can have a token in it.
    .secret_at("/plugin/events/*/headers/*/content", WhenUnchanged::SendBack)
    .address_at("/plugin/events/*/requestUrl")
    .address_at("/plugin/events/*/triggerUrl")
    .address_at("/plugin/links/*/resetPasswordUrl")
    .address_at("/plugin/links/*/loginPageUrl")
    .help_note(
        "An application has at most one plugin, and the ID of the application is the ID here. What a plugin does is only \
         in JSON. The service takes a plugin only for an application that is published.",
    )
    .create_note(
        "The file needs `applicationId`, which `applications get` shows, and `plugin`, an object with one or more of the \
         lists `events`, `links` and `elements`.",
    )
    .change_help(
        "The file has the whole `plugin`, and what it leaves out is gone. `get` hides the values of headers, so put them \
         in again.",
    )
    .done_note(
        "A plugin is no part of the draft, so this holds already.",
    )
    .unknown_id_is_bad_request()
    .prepare(prepare)
    .answers_with_receipt()
    .without_export()
    .list_with_total_checked(async |browser, _| {
        let items = raw::whole_list(&browser, PLUGINS, "data").await?;
        Ok::<_, Failure>((items, More::No))
    })
    .get_checked(async |browser, id: String| raw::part(&browser, APPLICATIONS, &id, PART).await)
    .create_checked(async |browser, body: Value| {
        let id = body["applicationId"].as_str().unwrap_or_default();
        let to: To<'_> = ("POST", PATH, &[id, PART]);
        send(&browser, to, &sent(&body), &[(409, THERE)], LOOK).await?;
        // The answer has only the ID of the plugin.
        Ok::<_, Failure>(json!({"applicationId": id}))
    })
    .replace_checked(async |browser, found, body: Value| {
        let to: To<'_> = ("PUT", PATH, &[&found.id, PART]);
        Ok::<_, Failure>(send(&browser, to, &sent(&body), &[], LOOK).await?)
    })
    .delete_checked(async |browser, found| {
        let to: To<'_> = ("DELETE", PATH, &[&found.id, PART]);
        send(&browser, to, &Value::Null, &[], LOOK).await?;
        Ok(())
    })
}

/// What the service takes of a plugin.
fn sent(body: &Value) -> Value {
    json!({"plugin": body["plugin"]})
}

fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let wrong = |why: String| Err(Error::Operational(why));
    let plugin = body["plugin"].as_object();
    let is_known = |name: &String| PARTS.contains(&name.as_str());
    let Some(plugin) = plugin.filter(|plugin| !plugin.is_empty() && plugin.keys().all(is_known))
    else {
        return wrong(
            "`plugin` needs to be an object with one or more of the lists `events`, `links` and `elements`, and \
             nothing else"
                .into(),
        );
    };
    for (name, entries) in plugin {
        let is_list =
            |entries: &&Vec<Value>| entries.len() <= MOST && entries.iter().all(Value::is_object);
        if entries.as_array().filter(is_list).is_none() {
            return wrong(format!(
                "`plugin.{name}` needs to be a list of at most {MOST} objects"
            ));
        }
    }
    Ok(())
}
