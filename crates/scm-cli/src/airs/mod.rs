//! `scm airs`: Prisma AIRS (DESIGN section 2).

pub(crate) mod gateway;
mod runtime;
mod workspaces;

use crate::resource::Area;

pub(crate) use workspaces::workspaces;

/// An area that lands replaces its placeholder.
pub(crate) fn area() -> Area {
    Area::new("airs", "Prisma AIRS")
        .areas([runtime::area(), gateway::area()])
        .placeholder("redteam", "AI Red Teaming")
        .placeholder("model-security", "AI model security")
        .placeholder("supplychain", "Agent and skill supply chain")
        .resource(workspaces())
}
