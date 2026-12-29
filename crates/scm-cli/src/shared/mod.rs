//! Shared configuration, the same under `firewalls` and `sase` (ADR 0002). A function here returns one area, and
//! both domains call it. `sase` marks it as checked elsewhere, so that a debug build looks for mistakes only once.

mod below;
pub(crate) mod calls;
mod commit;
mod identity;
mod jobs;
mod network;
mod objects;
mod security;
pub(crate) mod sent;
pub(crate) mod settle;
mod setup;
mod spellings;

use serde_json::Value;

pub(crate) use commit::{Push, Typed, command as commit_command, push_flags, run as commit};
pub(crate) use identity::area as identity;
pub(crate) use jobs::{Follower, is_word, jobs, said};
pub(crate) use network::area as network;
pub(crate) use objects::area as objects;
pub(crate) use security::area as security;
pub(crate) use setup::area as setup;
pub use spellings::name_both_spellings;
pub(crate) use spellings::only_in_other_domain;

/// For an object at the pointer `at` whose key says which of several it is, such as the kind of a profile. If the
/// user gives one, nothing else stays, also nothing that only the service knows. A null gives none.
fn keep_only_given(at: &str, after: &mut Value, given: &Value) {
    let given = given.pointer(at);
    let is_given = |name: &String| {
        let value = given.and_then(|given| given.get(name));
        value.is_some_and(|value| !value.is_null())
    };
    if let Some(all) = after.pointer_mut(at).and_then(Value::as_object_mut)
        && all.keys().any(is_given)
    {
        all.retain(|name, _| is_given(name));
    }
}

#[cfg(test)]
mod tests {
    use crate::resource::checked_by;
    use crate::{firewalls, sase};

    /// The check takes most of the time in which a debug build starts, and so of each test that starts it.
    #[test]
    fn a_shared_description_is_checked_once_in_each_run() {
        let in_firewalls = checked_by(|| firewalls::area().command());
        let in_sase = checked_by(|| sase::area().command());
        assert!(in_firewalls.iter().any(|(name, _)| *name == "tags"));
        for resource in in_sase {
            assert!(!in_firewalls.contains(&resource), "{resource:?}");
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
