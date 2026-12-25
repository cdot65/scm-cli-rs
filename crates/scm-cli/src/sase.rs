//! `scm sase`: shared configuration, and later what only Prisma Access has (DESIGN section 2).

use crate::resource::Area;
use crate::shared;

pub(crate) fn area() -> Area {
    Area::new("sase", "Prisma Access").areas(
        // `firewalls` has them too.
        [shared::objects(), shared::setup()].map(Area::checked_elsewhere),
    )
}
