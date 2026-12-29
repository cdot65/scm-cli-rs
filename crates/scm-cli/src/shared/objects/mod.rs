//! The area `objects`: what rules and other configuration refer to by name.

mod address_groups;
mod addresses;
mod application_filters;
mod application_groups;
mod applications;
mod dynamic_user_groups;
mod external_dynamic_lists;
mod hip_objects;
mod hip_profiles;
mod http_profiles;
mod log_forwarding_profiles;
mod quarantined_devices;
mod regions;
mod schedules;
mod service_groups;
mod services;
mod syslog_profiles;
mod tags;

use crate::resource::{Area, ContainerKind};

/// For applications and their filters, whose clients take no device.
const NO_DEVICE: &[ContainerKind] = &[ContainerKind::Folder, ContainerKind::Snippet];

/// For the groups with members: two people often change the same one.
const WHOLE_LIST: &str = "The service takes only the whole list. `--add-member` and `--remove-member` read it, change it and \
                          send all of it, so a change that somebody else makes at the same moment can be lost.";

pub(crate) fn area() -> Area {
    Area::new("objects", "Objects that rules and other configuration use")
        .short("obj")
        .resource(address_groups::address_groups())
        .resource(addresses::addresses())
        .resource(application_filters::application_filters())
        .resource(application_groups::application_groups())
        .resource(applications::applications())
        .resource(dynamic_user_groups::dynamic_user_groups())
        .resource(external_dynamic_lists::external_dynamic_lists())
        .resource(hip_objects::hip_objects())
        .resource(hip_profiles::hip_profiles())
        .resource(http_profiles::http_profiles())
        .resource(log_forwarding_profiles::log_forwarding_profiles())
        .resource(quarantined_devices::quarantined_devices())
        .resource(regions::regions())
        .resource(schedules::schedules())
        .resource(service_groups::service_groups())
        .resource(services::services())
        .resource(syslog_profiles::syslog_profiles())
        .resource(tags::tags())
}
