//! The area `setup`: the folders, and what they and firewalls are labelled with. All of it belongs to the tenant.

mod folders;
mod labels;

use crate::resource::Area;

pub(crate) fn area() -> Area {
    Area::new("setup", "Folders, and labels for them")
        .resource(folders::folders())
        .resource(labels::labels())
}
