use scm_sdk::strata::objects::ScheduleClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn schedules() -> Resource<ScheduleClient> {
    let resource = Resource::new(
        Names {
            name: "schedules",
            one: "schedule",
            about: "Schedules for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ScheduleClient::new,
    )
    .fields([
        Field::only_in_file("non-recurring")
            .at("/schedule_type/non_recurring")
            .one_of("kind")
            .required()
            .only_if_there()
            .heading("Non-recurring"),
        // What is in it shows as one of the next two.
        Field::only_in_file("recurring")
            .at("/schedule_type/recurring")
            .one_of("kind")
            .required()
            .only_in_json(),
        Field::only_in_file("daily")
            .at("/schedule_type/recurring/daily")
            .one_of("recurring")
            .only_if_there(),
        Field::only_in_file("weekly")
            .at("/schedule_type/recurring/weekly")
            .one_of("recurring")
            .only_if_there(),
    ])
    .prepare(refuse_no_times)
    .update_note("The times come from a file: use `replace` or `import`.");
    changing_calls!(reading_calls!(resource, ContainerKind::ALL))
}

fn refuse_no_times(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let recurring = &body["schedule_type"]["recurring"];
    if recurring.is_null() || !recurring["daily"].is_null() || !recurring["weekly"].is_null() {
        return Ok(());
    }
    Err(Error::Operational(
        "`schedule_type.recurring` needs `daily` or `weekly`".into(),
    ))
}
