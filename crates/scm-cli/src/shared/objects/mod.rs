//! The area `objects`: what rules and other configuration refer to by name.

mod tags;

use crate::resource::Area;

pub(crate) fn area() -> Area {
    Area::new("objects", "Objects that rules and other configuration use")
        .short("obj")
        .resource(tags::tags())
}
