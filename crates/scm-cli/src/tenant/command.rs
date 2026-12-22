//! `scm tenant`: the commands that manage registered tenants.

use std::collections::BTreeMap;
use std::path::PathBuf;

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use serde_json::{Map, Value, json};

use super::store::Store;
use super::{Invalid, Name, Service, Tenant, client_id, client_secret, endpoint, tsg_id};
use crate::cli::Globals;
use crate::error::Error;
use crate::output::{Column, Output};
use crate::prompt::confirm;
use crate::secret::Secret;
use crate::shortcut::Program;
use crate::{flags, redact};

const TSG_ID: &str = "tsg-id";
const CLIENT_ID: &str = "client-id";
const SECRET_STDIN: &str = "client-secret-stdin";
const SECRET_FILE: &str = "client-secret-file";
const SECRET_PROMPT: &str = "client-secret-prompt";
const RESET: &str = "reset";

const LIST: &[Column] = &[
    Column::new("Name", "/name"),
    Column::new("Selected", "/selected"),
    Column::new("TSG ID", "/tsg_id"),
    Column::new("Client ID", "/client_id"),
];

const ITEM: &[Column] = &[
    Column::new("Name", "/name"),
    Column::new("Selected", "/selected"),
    Column::new("TSG ID", "/tsg_id"),
    Column::new("Client ID", "/client_id"),
    Column::new("Client secret", "/client_secret"),
    Column::new("Token endpoint", "/endpoints/token"),
    Column::new("Apps endpoint", "/endpoints/apps"),
    Column::new("SASE endpoint", "/endpoints/sase"),
    Column::new("Strata endpoint", "/endpoints/strata"),
    Column::new("DLP endpoint", "/endpoints/dlp"),
];

const ABOUT: &str = "A registered tenant is the credentials and settings saved on this machine for one \
                     tenant. Adding or removing one never changes the tenant itself. `scm tenancy` \
                     manages the tenants in the cloud.";

/// The common item argument says only that it is a name or an ID.
const WHICH_ID: &str = "The ID of a registered tenant is its TSG ID.";

const PATH: &[Column] = &[Column::new("Name", "/name"), Column::new("Path", "/path")];

pub(crate) fn command() -> Command {
    let leaf = |name: &'static str, about: &'static str| Command::new(name).about(about);
    Command::new("tenant")
        .about("Registered tenants on this machine")
        .after_help(ABOUT)
        .subcommand_required(true)
        .subcommands([
            leaf("list", "List the registered tenants").visible_alias("ls"),
            leaf(
                "get",
                "Show a registered tenant without its secret; the selected one unless named",
            )
            .arg(flags::item().required(false))
            .after_help(WHICH_ID),
            leaf(
                "add",
                "Register a tenant; asks for the client secret unless a flag gives it",
            )
            .arg(
                Arg::new("name")
                    .value_name("NAME")
                    .required(true)
                    .help("Name for the tenant: lower-case letters, digits, `-` and `_`"),
            )
            .args([
                tsg_id_flag().required(true),
                client_id_flag().required(true),
            ])
            .args(secret_flags())
            .args(Service::ALL.map(|service| {
                let flag = endpoint_flag(service);
                let help = flag.get_help().map(ToString::to_string).unwrap_or_default();
                flag.help(format!("{help} [default: {}]", service.default_url()))
            })),
            leaf("update", "Change the given settings of a registered tenant")
                .after_help(WHICH_ID)
                .arg(flags::item())
                .args([tsg_id_flag(), client_id_flag()])
                .args(secret_flags())
                .arg(
                    Arg::new(SECRET_PROMPT)
                        .long(SECRET_PROMPT)
                        .action(ArgAction::SetTrue)
                        .conflicts_with_all([SECRET_STDIN, SECRET_FILE])
                        .help("Ask for the client secret without showing it"),
                )
                .args(Service::ALL.map(endpoint_flag))
                .arg(
                    Arg::new(RESET)
                        .long(RESET)
                        .value_name("SETTING")
                        .action(ArgAction::Append)
                        .value_parser(Service::ALL.map(endpoint_name))
                        .help("Set this setting back to its default; can be repeated"),
                ),
            leaf("remove", "Forget a registered tenant and its secret")
                .args([flags::item(), flags::force()])
                .after_help(WHICH_ID),
            leaf("switch", "Select the tenant that commands use")
                .arg(flags::item())
                .after_help(WHICH_ID),
            leaf(
                "path",
                "Show where a registered tenant is saved; the selected one unless named",
            )
            .arg(flags::item().required(false))
            .after_help(WHICH_ID),
        ])
}

fn tsg_id_flag() -> Arg {
    Arg::new(TSG_ID)
        .long(TSG_ID)
        .value_name("ID")
        .help("ID of the tenant service group")
}

fn client_id_flag() -> Arg {
    Arg::new(CLIENT_ID)
        .long(CLIENT_ID)
        .value_name("ID")
        .help("Client ID of the service account")
}

fn secret_flags() -> [Arg; 2] {
    [
        Arg::new(SECRET_STDIN)
            .long(SECRET_STDIN)
            .action(ArgAction::SetTrue)
            .conflicts_with(SECRET_FILE)
            .help("Read the client secret from standard input"),
        Arg::new(SECRET_FILE)
            .long(SECRET_FILE)
            .value_name("PATH")
            .value_parser(value_parser!(PathBuf))
            .help("Read the client secret from this file"),
    ]
}

/// The flag of an endpoint, and its name for `--reset`.
fn endpoint_name(service: Service) -> &'static str {
    match service {
        Service::Token => "token-endpoint",
        Service::Apps => "apps-endpoint",
        Service::Sase => "sase-endpoint",
        Service::Strata => "strata-endpoint",
        Service::Dlp => "dlp-endpoint",
    }
}

fn endpoint_flag(service: Service) -> Arg {
    let what = match service {
        Service::Token => "URL that gives access tokens",
        Service::Apps => "Base URL of AIRS management, AI Gateway, AI Red Team and Model Security",
        Service::Sase => "Base URL of the SASE platform, such as IAM and tenancy",
        Service::Strata => "Base URL of Strata Cloud Manager configuration",
        Service::Dlp => "Base URL of Enterprise DLP",
    };
    Arg::new(endpoint_name(service))
        .long(endpoint_name(service))
        .value_name("URL")
        .help(what)
}

/// `matches` is what clap made of the words after `scm`.
pub(crate) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    // Clap requires a command.
    let Some((verb, matches)) = matches.subcommand() else {
        return Ok(());
    };
    let globals = Globals::from_matches(matches);
    let call = Call {
        program,
        matches,
        output: Output::new(&globals),
        store: Store::locate()?,
        globals,
    };
    match verb {
        "list" => call.list(),
        "get" => call.get(),
        "add" => call.add(),
        "update" => call.update(),
        "remove" => call.remove(),
        "switch" => call.switch(),
        _ => call.path(),
    }
}

/// One run of a command.
struct Call<'a> {
    program: Program,
    matches: &'a ArgMatches,
    globals: Globals,
    output: Output,
    store: Store,
}

impl Call<'_> {
    fn list(&self) -> Result<(), Error> {
        let selected = self.store.marked(self.program)?;
        let tenants = self.store.all()?;
        let items: Vec<Value> = tenants
            .iter()
            .map(|tenant| describe(tenant, selected.as_ref()))
            .collect();
        self.output.list(LIST, &items)
    }

    fn get(&self) -> Result<(), Error> {
        let name = self.name_or_active()?;
        let tenant = self.store.load(self.program, &name)?;
        self.show(&tenant, self.store.marked(self.program)?.as_ref())
    }

    fn path(&self) -> Result<(), Error> {
        let name = self.name_or_active()?;
        let path = self.store.path(&name);
        let path = path
            .to_str()
            .ok_or_else(|| Error::Operational("the path is not valid UTF-8".into()))?;
        self.output
            .item(PATH, &json!({ "name": name.as_str(), "path": path }))
    }

    fn add(&self) -> Result<(), Error> {
        // Before anything can fail. The prompt comes last, so that nobody types a secret for nothing.
        let given = self.given_secret()?;
        self.refuse_tenant_flag()?;
        let name = self.text("name").and_then(Name::new).ok_or_else(|| {
            Error::Usage(format!(
                "the tenant name is not valid; it needs {}",
                Name::RULE
            ))
        })?;
        let tsg_id = self.setting(TSG_ID, tsg_id)?;
        let client_id = self.setting(CLIENT_ID, client_id)?;
        let mut endpoints = BTreeMap::new();
        for service in Service::ALL {
            if let Some(url) = self.setting(endpoint_name(service), endpoint)? {
                endpoints.insert(service, url);
            }
        }
        self.refuse_existing(&name)?;
        self.store.marked(self.program)?;
        let secret = match given {
            Some(secret) => secret,
            None => checked_secret(Secret::from_prompt("Client secret")?)?,
        };
        let tenant = Tenant {
            name,
            // Clap requires both.
            tsg_id: tsg_id.unwrap_or_default(),
            client_id: client_id.unwrap_or_default(),
            client_secret: secret,
            endpoints,
        };

        let change = self.store.change()?;
        self.refuse_existing(&tenant.name)?;
        let first = self.store.names()?.is_empty();
        let mut selected = self.store.marked(self.program)?;
        if selected.as_ref() == Some(&tenant.name) {
            // The user deleted the file of an older tenant. Only `switch` selects the new one.
            change.deselect()?;
            selected = None;
        }
        change.save(&tenant)?;
        if first {
            change.select(&tenant.name)?;
            selected = Some(tenant.name.clone());
        }
        drop(change);
        self.output.status(&if first {
            format!("added and selected the tenant {}", tenant.name())
        } else {
            format!(
                "added the tenant {}; to use it, run `{}`",
                tenant.name(),
                self.program
                    .spell(&format!("tenant switch {}", tenant.name()))
            )
        });
        self.show(&tenant, selected.as_ref())
    }

    fn update(&self) -> Result<(), Error> {
        let mut secret = self.given_secret()?;
        self.refuse_tenant_flag()?;
        let tsg_id = self.setting(TSG_ID, tsg_id)?;
        let client_id = self.setting(CLIENT_ID, client_id)?;
        let reset: Vec<&String> = self
            .matches
            .get_many::<String>(RESET)
            .unwrap_or_default()
            .collect();
        // The new endpoint, or nothing for the default.
        let mut endpoints = Vec::new();
        for service in Service::ALL {
            let name = endpoint_name(service);
            let url = self.setting(name, endpoint)?;
            let is_reset = reset.iter().any(|setting| *setting == name);
            if is_reset && url.is_some() {
                return Err(Error::Usage(format!(
                    "`--{name}` and `--{RESET} {name}` cannot be used together"
                )));
            }
            if is_reset || url.is_some() {
                endpoints.push((service, url));
            }
        }
        let asks = self.matches.get_flag(SECRET_PROMPT);
        if tsg_id.is_none()
            && client_id.is_none()
            && endpoints.is_empty()
            && secret.is_none()
            && !asks
        {
            return Err(Error::Usage(
                "nothing to change; give at least one setting".into(),
            ));
        }
        let name = self.item()?;
        if asks {
            // A file that cannot be read cannot be updated either, so say so before asking.
            self.store.load(self.program, &name)?;
            self.store.marked(self.program)?;
            secret = Some(checked_secret(Secret::from_prompt("New client secret")?)?);
        }

        let change = self.store.change()?;
        let selected = self.store.marked(self.program)?;
        let mut tenant = self.store.load(self.program, &name)?;
        if let Some(tsg_id) = tsg_id {
            tenant.tsg_id = tsg_id;
        }
        if let Some(client_id) = client_id {
            tenant.client_id = client_id;
        }
        if let Some(secret) = secret {
            tenant.client_secret = secret;
        }
        for (service, url) in endpoints {
            match url {
                Some(url) => tenant.endpoints.insert(service, url),
                None => tenant.endpoints.remove(&service),
            };
        }
        change.save(&tenant)?;
        drop(change);
        self.output
            .status(&format!("updated the tenant {}", tenant.name()));
        self.show(&tenant, selected.as_ref())
    }

    fn remove(&self) -> Result<(), Error> {
        self.refuse_tenant_flag()?;
        let name = self.item()?;
        self.store.marked(self.program)?;
        confirm(
            &format!(
                "Remove the registered tenant {} and its secret?",
                name.as_str()
            ),
            self.matches.get_flag("force"),
        )?;
        let change = self.store.change()?;
        // Another program may have removed it during the question.
        if !self.store.names()?.contains(&name) {
            return Err(self.store.not_registered(self.program, "name"));
        }
        let selected = self.store.marked(self.program)?.as_ref() == Some(&name);
        change.remove(&name, selected)?;
        let is_last = self.store.names()?.is_empty();
        drop(change);
        let mut message = format!("removed the tenant {} from this machine", name.as_str());
        if selected && !is_last {
            message.push_str(&format!(
                "; no tenant is selected now, select one with `{}`",
                self.program.spell("tenant switch <name>")
            ));
        }
        self.output.status(&message);
        Ok(())
    }

    fn switch(&self) -> Result<(), Error> {
        self.refuse_tenant_flag()?;
        let name = self.item()?;
        let change = self.store.change()?;
        // Also makes sure that the tenant can be used.
        let tenant = self.store.load(self.program, &name)?;
        change.select(&name)?;
        drop(change);
        self.output
            .status(&format!("selected the tenant {}", name.as_str()));
        self.show(&tenant, Some(&name))
    }

    fn show(&self, tenant: &Tenant, selected: Option<&Name>) -> Result<(), Error> {
        self.output.item(ITEM, &describe(tenant, selected))
    }

    fn text(&self, id: &str) -> Option<&str> {
        self.matches.get_one::<String>(id).map(String::as_str)
    }

    /// The value of a flag, if it was given.
    fn setting<T>(
        &self,
        flag: &str,
        check: impl Fn(&str) -> Result<T, Invalid>,
    ) -> Result<Option<T>, Error> {
        self.text(flag)
            .map(check)
            .transpose()
            .map_err(|Invalid(rule)| Error::Usage(format!("`--{flag}` {rule}")))
    }

    /// The secret, if it comes from standard input or a file.
    fn given_secret(&self) -> Result<Option<Secret>, Error> {
        if self.matches.get_flag(SECRET_STDIN) {
            return checked_secret(Secret::from_stdin()?).map(Some);
        }
        match self.matches.get_one::<PathBuf>(SECRET_FILE) {
            Some(path) => checked_secret(Secret::from_file(path)?).map(Some),
            None => Ok(None),
        }
    }

    fn item(&self) -> Result<Name, Error> {
        self.store
            .find(self.program, self.text("item").unwrap_or_default())
    }

    fn name_or_active(&self) -> Result<Name, Error> {
        if self.text("item").is_some() {
            self.refuse_tenant_flag()?;
            return self.item();
        }
        self.store.active(self.program, &self.globals)
    }

    /// For a command that names a tenant itself. With two names it would have to guess.
    fn refuse_tenant_flag(&self) -> Result<(), Error> {
        if self.globals.tenant.is_some() {
            return Err(Error::Usage(
                "`--tenant` cannot be used here, because the command already names a tenant".into(),
            ));
        }
        Ok(())
    }

    fn refuse_existing(&self, name: &Name) -> Result<(), Error> {
        if self.store.names()?.contains(name) {
            return Err(Error::Operational(format!(
                "a tenant with that name is already registered; change it with `{}`, or remove it \
                 first with `{}`",
                self.program.spell("tenant update"),
                self.program.spell("tenant remove"),
            )));
        }
        Ok(())
    }
}

fn checked_secret(secret: Secret) -> Result<Secret, Error> {
    client_secret(secret)
        .map_err(|Invalid(rule)| Error::Operational(format!("the client secret {rule}")))
}

/// A tenant as JSON, with the endpoints it uses, defaults included.
fn describe(tenant: &Tenant, selected: Option<&Name>) -> Value {
    let endpoints: Map<String, Value> = Service::ALL
        .into_iter()
        .map(|service| (service.key().to_owned(), tenant.url(service).into()))
        .collect();
    json!({
        "name": tenant.name(),
        "tsg_id": tenant.tsg_id(),
        "client_id": tenant.client_id(),
        "client_secret": redact::HIDDEN,
        "endpoints": endpoints,
        "selected": selected == Some(&tenant.name),
    })
}
