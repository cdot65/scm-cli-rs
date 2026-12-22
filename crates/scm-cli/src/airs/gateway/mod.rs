//! `scm airs gateway`: the AI Gateway (DESIGN section 6). Its other resources come later.

mod workspaces;

use crate::resource::Area;

pub(crate) use workspaces::workspaces;

pub(super) fn area() -> Area {
    Area::new("gateway", "AI Gateway").resource(workspaces())
}
