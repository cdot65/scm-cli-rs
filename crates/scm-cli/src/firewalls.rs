//! `scm firewalls`: shared configuration, and later what only firewalls have (DESIGN section 2).

use crate::resource::Area;
use crate::shared;

pub(crate) fn area() -> Area {
    Area::new("firewalls", "Firewalls")
        .short("ngfw")
        .areas([shared::objects(), shared::setup()])
        .resource(shared::jobs("firewalls"))
        .hand_written(shared::commit_command(), |program, matches| {
            shared::commit(program, "firewalls", matches)
        })
}
