//! `scm firewalls`: shared configuration, and what only firewalls have (DESIGN section 2).

mod devices;
mod held_back;
mod network;
mod operations;
mod routing;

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
            routing::add_to(network::area()),
            shared::objects(),
            shared::security(),
            setup,
            operations::area(),
        ])
        .resource(shared::jobs("firewalls"))
        .hand_written(shared::commit_command(), |program, matches| {
            shared::commit(program, "firewalls", matches)
        })
}
