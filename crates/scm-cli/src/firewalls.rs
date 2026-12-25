//! `scm firewalls`: shared configuration, and what only firewalls have (DESIGN section 2).

mod devices;

use crate::resource::Area;
use crate::shared;

pub(crate) fn area() -> Area {
    let setup = shared::setup()
        .about("Folders, snippets, labels, variables and devices")
        .resource(devices::devices());
    Area::new("firewalls", "Firewalls")
        .short("ngfw")
        .areas([
            shared::identity(),
            shared::network(),
            shared::objects(),
            shared::security(),
            setup,
        ])
        .resource(shared::jobs("firewalls"))
        .hand_written(shared::commit_command(), |program, matches| {
            shared::commit(program, "firewalls", matches)
        })
}
