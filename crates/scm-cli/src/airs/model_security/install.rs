//! `scm airs model-security install`: installs the vendor's Python package with `uv`, from the vendor's index.
//!
//! `scm` writes a new project, and `uv` resolves and installs it. The address of the index, with its credential,
//! is only in the environment of `uv`. The project names the index without it.

use std::fs::{self, DirBuilder};
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

use clap::builder::PathBufValueParser;
use clap::builder::TypedValueParser;
use clap::{Arg, ArgAction, ArgMatches, Command};
use rustix::fs::{Access, access};

use super::pypi_auth::{PackageIndex, package_index};
use super::{HOST, connect};
use crate::child;
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::flags;
use crate::output::Output;
use crate::redact;
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;

/// From the vendor's installation guide, as are its extras and the versions of Python.
const PACKAGE: &str = "model-security-client";
const EXTRAS: [&str; 6] = ["all", "aws", "gcp", "azure", "artifactory", "gitlab"];
const PYTHON: &str = ">=3.11,<3.13";

/// What the project calls the vendor's index.
const INDEX: &str = "model-security";

/// `--no-config` leaves out the user's settings, which can change where packages come from. `--no-build` runs no
/// code of a package, which would see the credential.
const ARGUMENTS: [&str; 3] = ["sync", "--no-config", "--no-build"];

/// Settings of `uv` that change neither where packages come from nor who gets the credential.
const SETTINGS: [&str; 4] = [
    "UV_HTTP_TIMEOUT",
    "UV_NATIVE_TLS",
    "UV_PYTHON_DOWNLOADS",
    "UV_SYSTEM_CERTS",
];

/// More of them, each with a path.
const PATHS: [&str; 2] = ["UV_CACHE_DIR", "UV_PYTHON_INSTALL_DIR"];

pub(super) fn command() -> Command {
    let is_path = |path: PathBuf| {
        let is_empty = path.as_os_str().is_empty();
        (!is_empty).then_some(path).ok_or("empty")
    };
    Command::new("install")
        .about("Install the vendor's Python package for model scans with `uv`")
        .arg(
            Arg::new("dir")
                .long("dir")
                .value_name("PATH")
                .value_parser(PathBufValueParser::new().try_map(is_path))
                .default_value("model-security")
                .help("Make this new folder for the project"),
        )
        .arg(
            Arg::new("extras")
                .long("extras")
                .value_name("EXTRA")
                .action(ArgAction::Append)
                .value_parser(EXTRAS)
                .default_value("all")
                .help("Install what models from this source need; can be repeated"),
        )
        .arg(flags::dry_run())
        .after_help(
            "This makes a new project with `model-security-client` in it, and starts `uv` there, which has to be \
             in your PATH. `uv` makes the environment `.venv` with Python 3.11 or 3.12, and downloads that Python \
             if this machine has none.\n\n\
             `uv` gets a new address of the vendor's package index in its environment. The credential in it is \
             on no command line and in no file. The package itself only comes from that index. What it needs \
             comes from there too, or from PyPI if it is not there.\n\n\
             Your own settings for where `uv` and pip find packages, such as `UV_DEFAULT_INDEX`, do not apply, \
             because they could send the credential or the search for the package elsewhere. If you need them, use \
             `pypi-auth`. Packages that would have to be built are refused, because their code could read the \
             credential.\n\n\
             Of your variables for `uv`, only those for the cache, Python, the timeout and certificates apply: \
             UV_CACHE_DIR, UV_PYTHON_DOWNLOADS, UV_PYTHON_INSTALL_DIR, UV_HTTP_TIMEOUT, UV_NATIVE_TLS and \
             UV_SYSTEM_CERTS. With `UV_PYTHON_DOWNLOADS=never`, `uv` downloads no Python.",
        )
}

pub(super) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let output = Output::new(&globals);
    let package = package(matches);
    let folder = matches.get_one::<PathBuf>("dir");
    let folder = std::path::absolute(folder.map_or(Path::new(INDEX), PathBuf::as_path));
    let folder = folder.map_err(|error| unusable(&error))?;
    let at = folder.display();
    let uv = child::find("uv").ok_or_else(|| {
        Error::Operational(
            "there is no `uv` in the folders of PATH, where only absolute ones count; install it first, \
             as scm does not download it"
                .into(),
        )
    })?;
    let mut arguments = ARGUMENTS.to_vec();
    if globals.quiet {
        arguments.push("--quiet");
    }
    let words = format!("`{} {}`", uv.display(), arguments.join(" "));

    if matches.get_flag("dry-run") {
        check(&folder)?;
        output.status(&format!(
            "dry run: would make a project with `{package}` in {at} and start {words} there, with the address of \
             the vendor's package index in its environment; nothing was started or asked for"
        ));
        return Ok(());
    }

    let project = NewProject::create(folder.clone())?;
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(HOST)?;
        let index = package_index(&connect(client)?).await?;
        project.save(&definition(&package, &index)?)?;
        output.status(&format!("starting {words} in {at}"));

        let mut command = child::command(&uv, &SETTINGS, &PATHS);
        command.args(&arguments).current_dir(&folder);
        command.env("UV_INDEX", format!("{INDEX}={}", index.address.expose()));
        let status = child::run(command);
        let problem = match status {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => failure(status),
            Err(error) => error.to_string(),
        };
        Err(Error::Operational(format!(
            "{problem}; {at} has an unfinished project, so delete it before you try again"
        )))
    })?;
    output.status(&format!("`{package}` is installed in {at}/.venv"));
    Ok(())
}

/// The package with its extras. Only what [`EXTRAS`] has can be one.
fn package(matches: &ArgMatches) -> String {
    let asked: Vec<&String> = matches.get_many("extras").into_iter().flatten().collect();
    let extras = EXTRAS
        .iter()
        .filter(|extra| asked.iter().any(|asked| asked == *extra));
    let extras: Vec<&str> = extras.copied().collect();
    format!("{PACKAGE}[{}]", extras.join(","))
}

fn failure(status: ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(code), _) => format!("`uv` failed with exit code {code}"),
        (_, Some(signal)) => format!("`uv` was ended by signal {signal}"),
        _ => "`uv` failed".into(),
    }
}

/// The project for `uv`.
///
/// `sources` lets the package come from no index but the vendor's: PyPI has one of the same name. The table
/// `workspace` keeps `uv` from taking the project for a part of one in a folder above.
fn definition(package: &str, index: &PackageIndex) -> Result<String, Error> {
    // `package_index` has checked that both are there. The first `@` ends the user name and the token.
    let address = index.address.expose().split_once('@');
    let address = address.map(|(_, rest)| format!("https://{rest}"));
    let address = address.filter(|address| redact::text(address) == *address);
    let address = address.ok_or_else(|| {
        Error::Operational("the address of the package index repeats its credential".into())
    })?;
    // It has only ASCII characters that can be seen, for which a text in JSON is one in TOML too.
    let address = serde_json::Value::from(address);
    Ok(format!(
        "# Made by `scm airs model-security install`. The index needs a credential, which is not saved here:\n\
         # `scm airs model-security pypi-auth` gives another one.\n\
         [project]\n\
         name = \"model-security-environment\"\n\
         version = \"0\"\n\
         requires-python = \"{PYTHON}\"\n\
         dependencies = [\"{package}\"]\n\n\
         [tool.uv.sources]\n\
         {PACKAGE} = {{ index = \"{INDEX}\" }}\n\n\
         [[tool.uv.index]]\n\
         name = \"{INDEX}\"\n\
         url = {address}\n\n\
         [tool.uv.workspace]\n"
    ))
}

/// Finds out for a dry run whether the folder could be made.
fn check(folder: &Path) -> Result<(), Error> {
    if fs::symlink_metadata(folder).is_ok() {
        return Err(unusable(&io::ErrorKind::AlreadyExists.into()));
    }
    let above = folder.parent().unwrap_or(folder);
    if !above.is_dir() {
        return Err(unusable(&io::ErrorKind::NotFound.into()));
    }
    access(above, Access::WRITE_OK | Access::EXEC_OK).map_err(|error| unusable(&error.into()))
}

fn unusable(error: &io::Error) -> Error {
    Error::Operational(match error.kind() {
        io::ErrorKind::AlreadyExists => {
            "the folder of `--dir` exists already, and scm only makes a new one".into()
        }
        _ => format!("cannot make the folder of `--dir`: {error}"),
    })
}

/// A folder that was made for the project. It is removed again if nothing was saved in it.
struct NewProject {
    folder: PathBuf,
}

impl NewProject {
    fn create(folder: PathBuf) -> Result<Self, Error> {
        let made = DirBuilder::new().create(&folder);
        made.map_err(|error| unusable(&error))?;
        Ok(Self { folder })
    }

    fn save(&self, definition: &str) -> Result<(), Error> {
        let path = self.folder.join("pyproject.toml");
        let saved = fs::write(path, definition);
        saved.map_err(|error| Error::Operational(format!("cannot write the project: {error}")))
    }
}

impl Drop for NewProject {
    fn drop(&mut self) {
        // Fails if anything is in it.
        let _ = fs::remove_dir(&self.folder);
    }
}
