use scm_sdk::Result as SdkResult;
use scm_sdk::strata::network::QosProfileClient;
use scm_sdk::strata::{ListOptions, ListPage};

use crate::resource::{
    ContainerKind, Failure, Field, IdForm, Identity, More, Names, Query, Resource,
};
use crate::shared::calls::{self, NO_ID, changing_calls, reading_calls, with_refusal};
use crate::tenant::Service;

/// The only folders that a real tenant took for the list.
const FOLDERS: [&str; 2] = ["Remote Networks", "Service Connections"];

const OTHER_FOLDER: &str = "a real tenant lists QoS profiles only for the folders `Remote Networks` and \
                            `Service Connections`, or for a snippet";

const NOTE: &str = "\
A real tenant listed these only for the folders `Remote Networks` and `Service Connections` and for a snippet. \
For another folder it answered HTTP 400. Nobody has tried a change with one yet.";

pub(super) fn qos_profiles() -> Resource<QosProfileClient> {
    let classes = |name, pointer, heading| {
        let field = Field::only_in_file(name).at(pointer).heading(heading);
        field.one_of("classes").only_if_there()
    };
    let resource = Resource::new(
        Names {
            name: "qos-profiles",
            one: "QoS profile",
            about: "QoS profiles for sharing out bandwidth",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        QosProfileClient::new,
    )
    .fields([
        Field::only_in_file("aggregate-bandwidth").only_if_there(),
        classes(
            "class-bandwidth-mbps",
            "/class_bandwidth_type/mbps",
            "Class bandwidth in Mbps",
        ),
        classes(
            "class-bandwidth-percentage",
            "/class_bandwidth_type/percentage",
            "Class bandwidth in percent",
        ),
    ])
    // For the SDK, this is an object with anything in it.
    .untyped("/class_bandwidth_type/mbps")
    .untyped("/class_bandwidth_type/percentage")
    .create_note("The bandwidths come only from a file. Without one, the profile has none.")
    .update_note("The bandwidths come from a file: use `replace` or `import`.")
    .help_note(NOTE);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID, page: page))
}

/// `scm` sends any folder, because nobody knows whether every tenant refuses the others.
async fn page<T>(
    query: &Query,
    offset: u64,
    list: impl AsyncFnOnce(ListOptions) -> SdkResult<ListPage<T>>,
) -> Result<(Vec<T>, More), Failure> {
    let container = query.container.as_ref();
    let is_other = container.is_some_and(|container| {
        container.kind() == ContainerKind::Folder && !FOLDERS.contains(&container.name())
    });
    let page = calls::page(query, offset, list).await;
    page.map_err(|failure| {
        if is_other {
            with_refusal(failure, OTHER_FOLDER)
        } else {
            failure
        }
    })
}
