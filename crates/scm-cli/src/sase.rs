//! `scm sase`: shared configuration, and later what only Prisma Access has (DESIGN section 2).

use crate::resource::Area;
use crate::shared;

pub(crate) fn area() -> Area {
    // `firewalls` has them too, and checks them.
    Area::new("sase", "Prisma Access")
        .areas(
            [
                shared::identity(),
                shared::objects(),
                shared::security(),
                shared::setup(),
            ]
            .map(Area::checked_elsewhere),
        )
        .resource(shared::jobs("sase").checked_elsewhere())
        .hand_written(shared::commit_command(), |program, matches| {
            shared::commit(program, "sase", matches)
        })
}
