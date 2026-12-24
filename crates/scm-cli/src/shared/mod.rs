//! Shared configuration, the same under `firewalls` and `sase` (ADR 0002). A function here returns one area, and
//! both domains call it.

mod calls;
mod objects;

pub(crate) use objects::area as objects;
