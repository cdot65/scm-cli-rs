//! `scm airs`: Prisma AIRS (DESIGN section 2).

use crate::resource::Area;

/// An area that lands replaces its placeholder.
pub(crate) fn area() -> Area {
    Area::new("airs", "Prisma AIRS")
        .placeholder("runtime", "Runtime security")
        .placeholder("gateway", "AI Gateway")
        .placeholder("redteam", "AI Red Teaming")
        .placeholder("model-security", "AI model security")
        .placeholder("supplychain", "Agent and skill supply chain")
        .placeholder("workspaces", "Workspaces")
}
