//! The area `objects`: what rules and other configuration refer to by name.

mod address_groups;
mod addresses;
mod application_groups;
mod dynamic_user_groups;
mod regions;
mod schedules;
mod service_groups;
mod services;
mod tags;

use crate::resource::Area;

/// For the groups with members: two people often change the same one.
const WHOLE_LIST: &str = "The service takes only the whole list. `--add-member` and `--remove-member` read it, change it and \
                          send all of it, so a change that somebody else makes at the same moment can be lost.";

pub(crate) fn area() -> Area {
    Area::new("objects", "Objects that rules and other configuration use")
        .short("obj")
        .resource(address_groups::address_groups())
        .resource(addresses::addresses())
        .resource(application_groups::application_groups())
        .resource(dynamic_user_groups::dynamic_user_groups())
        .resource(regions::regions())
        .resource(schedules::schedules())
        .resource(service_groups::service_groups())
        .resource(services::services())
        .resource(tags::tags())
}
