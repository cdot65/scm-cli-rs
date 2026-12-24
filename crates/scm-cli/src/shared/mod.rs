//! Shared configuration, the same under `firewalls` and `sase` (ADR 0002). A function here returns one area, and
//! both domains call it.

mod calls;
mod objects;
mod spellings;

pub(crate) use objects::area as objects;
pub use spellings::name_both_spellings;
