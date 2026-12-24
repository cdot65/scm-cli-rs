//! The area `objects`: what rules and other configuration refer to by name.

mod addresses;
mod tags;

use crate::resource::Area;

pub(crate) fn area() -> Area {
    Area::new("objects", "Objects that rules and other configuration use")
        .short("obj")
        .resource(addresses::addresses())
        .resource(tags::tags())
}
