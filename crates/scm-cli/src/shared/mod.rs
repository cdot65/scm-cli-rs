//! Shared configuration, the same under `firewalls` and `sase` (ADR 0002). A function here returns one area, and
//! both domains call it. `sase` marks it as checked elsewhere, so that a debug build looks for mistakes only once.

mod below;
pub(crate) mod calls;
mod commit;
mod identity;
mod jobs;
mod objects;
mod setup;
mod spellings;

pub(crate) use commit::{command as commit_command, run as commit};
pub(crate) use identity::area as identity;
pub(crate) use jobs::jobs;
pub(crate) use objects::area as objects;
pub(crate) use setup::area as setup;
pub use spellings::name_both_spellings;
pub(crate) use spellings::only_in_other_domain;

#[cfg(test)]
mod tests {
    use crate::resource::checked_by;
    use crate::{firewalls, sase};

    /// The check takes most of the time in which a debug build starts, and so of each test that starts it.
    #[test]
    fn a_shared_description_is_checked_once_in_each_run() {
        let in_firewalls = checked_by(|| firewalls::area().command());
        let in_sase = checked_by(|| sase::area().command());
        assert!(in_firewalls.contains(&"tags"));
        for name in in_sase {
            assert!(!in_firewalls.contains(&name), "{name}");
        }
    }

    /// `scm` itself leaves out the shared areas of `sase`. A mistake that is only there fails here.
    #[test]
    fn every_description_of_both_domains_is_right() {
        for domain in [firewalls::area(), sase::area()] {
            domain.command_with_all_checked();
        }
    }
}
