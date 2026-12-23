//! The commands that a workflow prints for a user to type as they are, and the flags whose values it can repeat there.

use clap::Arg;

use crate::resource::is_plain;
use crate::shell::flag;
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::terminal;

/// A flag whose value is on one line, with nothing in it that cannot be seen. So the commands in messages can
/// repeat it.
pub(super) fn text(name: &'static str, value: &'static str, help: &'static str) -> Arg {
    let parse = |text: &str| {
        let is_visible = is_plain(text) && terminal::escape(text) == text;
        // Clap's text is never shown.
        is_visible.then(|| text.to_owned()).ok_or("not a value")
    };
    Arg::new(name)
        .long(name)
        .value_name(value)
        .value_parser(parse)
        .help(help)
}

/// Writes commands for one tenant.
pub(super) struct Commands {
    program: Program,
    tenant: String,
}

impl Commands {
    pub(super) fn new(program: Program, tenant: &Tenant) -> Self {
        Self {
            program,
            tenant: tenant.name().to_string(),
        }
    }

    /// `more` is quoted already.
    pub(super) fn line(&self, command: &str, more: &[String]) -> String {
        let more = more.join(" ");
        let tenant = flag("--tenant", &self.tenant);
        format!("{} {more} {tenant}", self.program.spell(command))
    }

    pub(super) fn help(&self, command: &str) -> String {
        format!("{} --help", self.program.spell(command))
    }
}

/// Commands in the order in which to type them.
pub(super) fn list(commands: &[String]) -> String {
    format!("`{}`", commands.join("`, then `"))
}
