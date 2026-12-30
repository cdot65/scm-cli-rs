//! `import` for a workflow that runs it for several resources: all files are read and checked, then the service is
//! looked at, and only then the first item changes. Each step is that of the command.

use std::ffi::OsString;

use clap::{Arg, ArgMatches, Command};
use serde_json::Value;

use super::api::Api;
use super::run::Call;
use super::{Spec, command, import};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::flags;
use crate::output::Column;
use crate::shortcut::Program;
use crate::tenant::Tenant;

/// A resource with `import`, for [`Area::importers`](super::Area::importers).
pub(crate) struct Importer<'a> {
    /// Its words after the domain, such as `objects tags`.
    pub(crate) path: String,
    spec: &'a Spec,
    api: &'a dyn Api,
}

impl<'a> Importer<'a> {
    /// Nothing if the resource has no `import`.
    pub(super) fn new(path: String, spec: &'a Spec, api: &'a dyn Api) -> Option<Self> {
        let has_import = command::can_import(spec, api.offers()) && !spec.no_export;
        has_import.then_some(Self { path, spec, api })
    }

    fn command(&self) -> Command {
        let all = command::build(self.spec, self.api.offers());
        let import = all.find_subcommand("import");
        let import = import.cloned().unwrap_or_default();
        let has = |flag: &Arg| flag.get_id() == flags::IF_EXISTS;
        if import.get_arguments().any(has) {
            return import;
        }
        // Among many files, one with settings that are always there must not be changed either.
        import.arg(flags::if_exists())
    }

    /// Whether `import` has this flag.
    pub(crate) fn takes(&self, flag: &str) -> bool {
        let command = self.command();
        command.get_arguments().any(|arg| arg.get_id() == flag)
    }

    /// What was typed after `import`, for [`import`](Self::import).
    pub(crate) fn matches(&self, words: Vec<OsString>) -> Result<ArgMatches, Error> {
        let words = [OsString::from("import")].into_iter().chain(words);
        // The error of clap would repeat them.
        self.command().try_get_matches_from(words).map_err(|_| {
            Error::Operational("the flags of the command do not fit this resource".into())
        })
    }

    pub(crate) fn import(
        &self,
        program: Program,
        globals: &Globals,
        tenant: &Tenant,
        matches: &'a ArgMatches,
    ) -> Import<'a> {
        let globals = globals.clone();
        let tenant = Ok(tenant.clone());
        Import {
            call: Call::for_tenant(program, self.spec, self.api, matches, globals, tenant),
            file: None,
        }
    }
}

/// One file and what becomes of it: [`read`](Self::read), [`look`](Self::look), [`change`](Self::change).
pub(crate) struct Import<'a> {
    call: Call<'a>,
    file: Option<import::File>,
}

impl Import<'_> {
    /// Reads the file. Give all files to this before one is [checked](Self::check): an error about one may have
    /// a secret of another.
    pub(crate) fn read(&self) -> Result<Vec<Value>, Error> {
        import::read(&self.call)
    }

    /// Whether there is only one of what the file is about, such as the settings of a tenant.
    pub(crate) fn is_singleton(&self) -> bool {
        self.call.spec.identity.is_none()
    }

    /// Checks what [`read`](Self::read) returned, as far as that goes without the service.
    pub(crate) fn check(&mut self, items: Vec<Value>) -> Result<(), Error> {
        self.file = Some(import::check(&self.call, items)?);
        Ok(())
    }

    /// Finds out what [`change`](Self::change) would do, as a dry run does. The report then says that. Returns what
    /// `--if-exists fail` finds there already, for [`import::refuse_there`]: then nothing may be changed, in no file.
    pub(crate) async fn look(&mut self, connection: &Connection) -> Result<Vec<String>, Error> {
        self.call.only_looks.set(true);
        self.run(connection).await
    }

    /// What has to be confirmed before [`change`](Self::change), if the last look found something. A change that is
    /// not the one that was looked at then fails.
    pub(crate) fn question(&self) -> Option<&str> {
        self.call.question()
    }

    /// Makes the report one of items that were not tried. The [question](Self::question) stays.
    pub(crate) fn forget_look(&mut self) {
        if let Some(file) = &mut self.file {
            file.forget_report();
        }
        self.call.has_changed.set(false);
    }

    /// Creates and updates the items. Only a failure before the first one is an error here. The others are in the
    /// report. What is there is read again, because a question and other files may have come after the look.
    pub(crate) async fn change(&mut self, connection: &Connection) -> Result<(), Error> {
        self.call.only_looks.set(false);
        import::refuse_there(&self.run(connection).await?)
    }

    async fn run(&mut self, connection: &Connection) -> Result<Vec<String>, Error> {
        self.forget_look();
        let Some(file) = &self.file else {
            return Ok(Vec::new());
        };
        let link = self.call.own_link(connection).await?;
        let looked = import::look(&self.call, &link, file).await?;
        if looked.refused.is_empty() {
            import::change(&self.call, &link, file, &looked).await;
        }
        Ok(looked.refused)
    }

    pub(crate) fn count(&self) -> usize {
        self.file.as_ref().map_or(0, |file| file.items.len())
    }

    /// What to say if not everything in the file was done.
    pub(crate) fn problem(&self) -> Option<String> {
        let file = self.file.as_ref()?;
        file.end().problem(file.items.len())
    }

    /// The rows of the report, one for each item.
    pub(crate) fn rows(&self) -> Vec<Value> {
        let rows = self.file.as_ref().map(|file| file.rows(&self.call));
        rows.unwrap_or_default()
    }

    /// Whether something changed, or in a look would change.
    pub(crate) fn has_changed(&self) -> bool {
        self.call.has_changed.get()
    }

    /// What the command says about the order of the items.
    pub(crate) fn order_note(&self) -> Option<&'static str> {
        self.call.spec.order_note
    }

    /// What the command says after a change.
    pub(crate) fn done_note(&self) -> Option<&'static str> {
        self.call.spec.done_note
    }
}

/// The columns of the report, with those for the containers if `is_retargeted`. The first has the file.
pub(crate) fn columns(is_retargeted: bool) -> Vec<Column> {
    let columns = import::columns(is_retargeted).iter().cloned();
    [Column::new("File", "/file")]
        .into_iter()
        .chain(columns)
        .collect()
}
