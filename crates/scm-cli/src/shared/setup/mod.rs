//! The area `setup`: where configuration lives, the labels for that, and the variables. Only variables live in a
//! container. The others belong to the tenant.

mod associate;
mod folders;
mod labels;
mod snippets;
mod variables;

pub(super) use folders::{folders, is_firewall};

use crate::resource::Area;

pub(crate) fn area() -> Area {
    Area::new("setup", "Folders, snippets, labels and variables")
        .resource(folders())
        .resource(snippets::snippets())
        .resource(labels::labels())
        .resource(variables::variables())
}
