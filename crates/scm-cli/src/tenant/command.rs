//! `scm tenant`: the commands that manage registered tenants.

use std::collections::BTreeMap;
use std::path::PathBuf;

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use serde_json::{Map, Value, json};

use super::credential::Credential;
use super::store::Store;
use super::{
    EndpointKey, Invalid, Name, REGION, Service, Tenant, client_id, client_secret, endpoint,
    region, tsg_id,
};
use crate::cli::Globals;
use crate::error::Error;
use crate::output::{Column, Output};
use crate::prompt::confirm;
use crate::secret::Secret;
use crate::shortcut::Program;
use crate::{flags, redact};

const TSG_ID: &str = "tsg-id";
const CLIENT_ID: &str = "client-id";
const RESET: &str = "reset";

/// The flags that give one secret.
struct SecretFlags {
    stdin: &'static str,
    file: &'static str,
    prompt: &'static str,
    what: &'static str,
}

const CLIENT_SECRET: SecretFlags = SecretFlags {
    stdin: "client-secret-stdin",
    file: "client-secret-file",
    prompt: "client-secret-prompt",
    what: "client secret",
};

impl Credential {
    /// Its name for `--reset`, and the start of its flags.
    fn flag(self) -> &'static str {
        match self {
            Self::ScannerApiKey => "scanner-api-key",
            Self::ScannerApiToken => "scanner-api-token",
            Self::InferenceApiKey => "inference-api-key",
        }
    }

    fn question(self) -> &'static str {
        match self {
            Self::ScannerApiKey => "Scanner API key",
            Self::ScannerApiToken => "Scanner API token",
            Self::InferenceApiKey => "Inference API key",
        }
    }

    fn flags(self) -> SecretFlags {
        let (stdin, file, prompt) = match self {
            Self::ScannerApiKey => (
                "scanner-api-key-stdin",
                "scanner-api-key-file",
                "scanner-api-key-prompt",
            ),
            Self::ScannerApiToken => (
                "scanner-api-token-stdin",
                "scanner-api-token-file",
                "scanner-api-token-prompt",
            ),
            Self::InferenceApiKey => (
                "inference-api-key-stdin",
                "inference-api-key-file",
                "inference-api-key-prompt",
            ),
        };
        SecretFlags {
            stdin,
            file,
            prompt,
            what: self.label(),
        }
    }
}

const LIST: &[Column] = &[
    Column::new("Name", "/name"),
    Column::new("Selected", "/selected"),
    Column::new("TSG ID", "/tsg_id"),
    Column::new("Client ID", "/client_id"),
    Column::new("Region", "/region"),
];

const ITEM: &[Column] = &[
    Column::new("Name", "/name"),
    Column::new("Selected", "/selected"),
    Column::new("TSG ID", "/tsg_id"),
    Column::new("Client ID", "/client_id"),
    Column::new("Client secret", "/client_secret"),
    Column::new("Region", "/region"),
    Column::new("Scanner API key", "/scanner/api_key"),
    Column::new("Scanner API token", "/scanner/api_token"),
    Column::new("Inference API key", "/inference/api_key"),
    Column::new("Token endpoint", "/endpoints/token"),
    Column::new("Apps endpoint", "/endpoints/apps"),
    Column::new("SASE endpoint", "/endpoints/sase"),
    Column::new("Strata endpoint", "/endpoints/strata"),
    Column::new("DLP endpoint", "/endpoints/dlp"),
    Column::new("Scanner endpoint", "/endpoints/scanner"),
    Column::new("Inference endpoint", "/endpoints/inference"),
];

const ABOUT: &str = "A registered tenant is the credentials and settings saved on this machine for one \
                     tenant. Adding or removing one never changes the tenant itself. `scm` does not \
                     manage tenants in the cloud.";

/// The common item argument says only that it is a name or an ID.
const WHICH_ID: &str = "The ID of a registered tenant is its TSG ID.";

/// Most tenants need none of them.
const OPTIONAL: &str = "The scanner settings are for runtime scans. The inference settings are for requests \
                       to a model through the AI Gateway.";

const COMMENTS: &str =
    "The file of the tenant is written anew, so comments that you added to it are lost.";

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
                "Show a registered tenant without its secrets; the selected one unless named",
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
                flags::own_region(),
            ])
            .args(secret_flags(false))
            .args(EndpointKey::ALL.map(|which| {
                let flag = endpoint_flag(which);
                let Some(default) = which.default_url() else {
                    return flag;
                };
                let help = flag.get_help().map(ToString::to_string).unwrap_or_default();
                flag.help(format!("{help} [default: {default}]"))
            }))
            .after_help(OPTIONAL),
            leaf("update", "Change the given settings of a registered tenant")
                .after_help(format!("{WHICH_ID}\n\n{COMMENTS}\n\n{OPTIONAL}"))
                .arg(flags::item())
                .args([tsg_id_flag(), client_id_flag(), flags::own_region()])
                .args(secret_flags(true))
                .args(EndpointKey::ALL.map(endpoint_flag))
                .arg(
                    Arg::new(RESET)
                        .long(RESET)
                        .value_name("SETTING")
                        .action(ArgAction::Append)
                        .value_parser(resettable())
                        .help(
                            "Set this setting back to its default, or remove it if it has none; can \
                             be repeated",
                        ),
                ),
            leaf("remove", "Forget a registered tenant and its secrets")
                .visible_alias("rm")
                .args([flags::item(), flags::force()])
                .after_help(WHICH_ID),
            leaf("use", "Select the tenant that commands use")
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

/// The flags of every secret. `add` asks for the client secret by itself, so only `update` has a flag for
/// that.
fn secret_flags(with_client_prompt: bool) -> Vec<Arg> {
    let secrets = [
        CLIENT_SECRET,
        Credential::ScannerApiKey.flags(),
        Credential::ScannerApiToken.flags(),
        Credential::InferenceApiKey.flags(),
    ];
    let has_prompt = |flags: &SecretFlags| with_client_prompt || flags.stdin != CLIENT_SECRET.stdin;
    let mut args = Vec::new();
    for flags in &secrets {
        let what = flags.what;
        // There is one standard input, and a prompt needs it to be a terminal.
        let others = secrets.iter().filter(|other| other.stdin != flags.stdin);
        let prompts = secrets.iter().filter(|other| has_prompt(other));
        args.push(
            Arg::new(flags.stdin)
                .long(flags.stdin)
                .action(ArgAction::SetTrue)
                .conflicts_with(flags.file)
                .conflicts_with_all(others.map(|other| other.stdin))
                .conflicts_with_all(prompts.map(|other| other.prompt))
                .help(format!("Read the {what} from standard input")),
        );
        args.push(
            Arg::new(flags.file)
                .long(flags.file)
                .value_name("PATH")
                .value_parser(value_parser!(PathBuf))
                .help(format!("Read the {what} from this file")),
        );
        if has_prompt(flags) {
            args.push(
                Arg::new(flags.prompt)
                    .long(flags.prompt)
                    .action(ArgAction::SetTrue)
                    .conflicts_with(flags.file)
                    .help(format!("Ask for the {what} without showing it")),
            );
        }
    }
    args
}

/// What `--reset` takes.
fn resettable() -> Vec<&'static str> {
    let endpoints = EndpointKey::ALL.map(endpoint_name);
    let credentials = Credential::ALL.map(Credential::flag);
    let all = endpoints.into_iter().chain(credentials);
    all.chain([REGION]).collect()
}

/// The flag of an endpoint, and its name for `--reset`.
fn endpoint_name(which: EndpointKey) -> &'static str {
    match which {
        EndpointKey::Service(Service::Token) => "token-endpoint",
        EndpointKey::Service(Service::Apps) => "apps-endpoint",
        EndpointKey::Service(Service::Sase) => "sase-endpoint",
        EndpointKey::Service(Service::Strata) => "strata-endpoint",
        EndpointKey::Service(Service::Dlp) => "dlp-endpoint",
        EndpointKey::Scanner => "scanner-endpoint",
        EndpointKey::Inference => "inference-endpoint",
    }
}

fn endpoint_flag(which: EndpointKey) -> Arg {
    let what = match which {
        EndpointKey::Service(Service::Token) => "URL that gives access tokens",
        EndpointKey::Service(Service::Apps) => {
            "Base URL of AIRS management, AI Gateway, AI Red Team and Model Security"
        }
        EndpointKey::Service(Service::Sase) => "Base URL of the SASE platform, such as IAM",
        EndpointKey::Service(Service::Strata) => "Base URL of Strata Cloud Manager configuration",
        EndpointKey::Service(Service::Dlp) => "Base URL of Enterprise DLP",
        EndpointKey::Scanner => "Base URL of the AIRS runtime scanner",
        EndpointKey::Inference => "Base URL of AI Gateway inference; it has no default",
    };
    Arg::new(endpoint_name(which))
        .long(endpoint_name(which))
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
        "use" => call.select(),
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
        self.refuse_stdin_with_a_prompt()?;
        // Before anything can fail. The prompt comes last, so that nobody types a secret for nothing.
        let given = self.given_secret(&CLIENT_SECRET, client_secret)?;
        let mut credentials = self.given_credentials()?;
        self.refuse_tenant_flag()?;
        let name = self.text("name").and_then(Name::new).ok_or_else(|| {
            Error::Usage(format!(
                "the tenant name is not valid; it needs {}",
                Name::RULE
            ))
        })?;
        let tsg_id = self.setting(TSG_ID, tsg_id)?;
        let client_id = self.setting(CLIENT_ID, client_id)?;
        let region = self.setting(REGION, region)?;
        let mut endpoints = BTreeMap::new();
        for which in EndpointKey::ALL {
            if let Some(url) = self.setting(endpoint_name(which), endpoint)? {
                endpoints.insert(which, url);
            }
        }
        self.refuse_existing(&name)?;
        self.store.marked(self.program)?;
        let secret = match given {
            Some(secret) => secret,
            None => ask("Client secret", CLIENT_SECRET.what, client_secret)?,
        };
        self.ask_for_credentials(&mut credentials)?;
        let tenant = Tenant {
            name,
            // Clap requires both.
            tsg_id: tsg_id.unwrap_or_default(),
            client_id: client_id.unwrap_or_default(),
            client_secret: secret,
            credentials,
            region,
            endpoints,
        };

        let change = self.store.change()?;
        self.refuse_existing(&tenant.name)?;
        let first = self.store.names()?.is_empty();
        let mut selected = self.store.marked(self.program)?;
        if selected.as_ref() == Some(&tenant.name) {
            // The user deleted the file of an older tenant. Only `use` selects the new one.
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
                self.program.spell(&format!("tenant use {}", tenant.name()))
            )
        });
        self.show(&tenant, selected.as_ref())
    }

    fn update(&self) -> Result<(), Error> {
        let mut secret = self.given_secret(&CLIENT_SECRET, client_secret)?;
        let mut credentials = self.given_credentials()?;
        self.refuse_tenant_flag()?;
        let tsg_id = self.setting(TSG_ID, tsg_id)?;
        let client_id = self.setting(CLIENT_ID, client_id)?;
        let region = self.setting(REGION, region)?;
        let reset: Vec<&String> = self
            .matches
            .get_many::<String>(RESET)
            .unwrap_or_default()
            .collect();
        let asks_for: Vec<Credential> = Credential::ALL
            .into_iter()
            .filter(|which| self.matches.get_flag(which.flags().prompt))
            .collect();
        let is_reset = |name: &str, has_value: bool| {
            let is_reset = reset.iter().any(|setting| *setting == name);
            if is_reset && has_value {
                return Err(Error::Usage(format!(
                    "`--{RESET} {name}` and a new value for it cannot be used together"
                )));
            }
            Ok(is_reset)
        };
        // The new endpoint, or nothing for the default.
        let mut endpoints = Vec::new();
        for which in EndpointKey::ALL {
            let name = endpoint_name(which);
            let url = self.setting(name, endpoint)?;
            if is_reset(name, url.is_some())? || url.is_some() {
                endpoints.push((which, url));
            }
        }
        let mut removed = Vec::new();
        for which in Credential::ALL {
            let has_value = credentials.contains_key(&which) || asks_for.contains(&which);
            if is_reset(which.flag(), has_value)? {
                removed.push(which);
            }
        }
        let changes_region = is_reset(REGION, region.is_some())? || region.is_some();
        let asks = self.matches.get_flag(CLIENT_SECRET.prompt);
        if tsg_id.is_none()
            && client_id.is_none()
            && !changes_region
            && endpoints.is_empty()
            && secret.is_none()
            && credentials.is_empty()
            && removed.is_empty()
            && asks_for.is_empty()
            && !asks
        {
            return Err(Error::Usage(
                "nothing to change; give at least one setting".into(),
            ));
        }
        let name = self.item()?;
        if asks || !asks_for.is_empty() {
            // A file that cannot be read cannot be updated either, so say so before asking.
            self.store.load(self.program, &name)?;
            self.store.marked(self.program)?;
            if asks {
                let new = ask("New client secret", CLIENT_SECRET.what, client_secret)?;
                secret = Some(new);
            }
            self.ask_for_credentials(&mut credentials)?;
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
        if changes_region {
            tenant.region = region;
        }
        tenant.credentials.extend(credentials);
        for which in removed {
            tenant.credentials.remove(&which);
        }
        for (which, url) in endpoints {
            match url {
                Some(url) => tenant.endpoints.insert(which, url),
                None => tenant.endpoints.remove(&which),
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
                "Remove the registered tenant {} and its secrets?",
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
                self.program.spell("tenant use <name>")
            ));
        }
        self.output.status(&message);
        Ok(())
    }

    fn select(&self) -> Result<(), Error> {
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

    /// A secret, if it comes from standard input or a file. An error names the flag, because there are
    /// several.
    fn given_secret(
        &self,
        flags: &SecretFlags,
        check: impl Fn(Secret) -> Result<Secret, Invalid>,
    ) -> Result<Option<Secret>, Error> {
        let (flag, secret) = if self.matches.get_flag(flags.stdin) {
            (flags.stdin, Secret::from_stdin())
        } else if let Some(path) = self.matches.get_one::<PathBuf>(flags.file) {
            (flags.file, Secret::from_file(path))
        } else {
            return Ok(None);
        };
        let secret = secret.map_err(|error| Error::Operational(format!("`--{flag}`: {error}")))?;
        check(secret).map(Some).map_err(|Invalid(rule)| {
            Error::Operational(format!("`--{flag}`: the {} {rule}", flags.what))
        })
    }

    fn given_credentials(&self) -> Result<BTreeMap<Credential, Secret>, Error> {
        let mut given = BTreeMap::new();
        for which in Credential::ALL {
            let secret = self.given_secret(&which.flags(), |secret| which.check(secret))?;
            given.extend(secret.map(|secret| (which, secret)));
        }
        Ok(given)
    }

    /// For `add`, which asks for the client secret by itself. Clap knows only the prompts that have a flag.
    fn refuse_stdin_with_a_prompt(&self) -> Result<(), Error> {
        if self.matches.contains_id(CLIENT_SECRET.file) {
            return Ok(());
        }
        for flags in Credential::ALL.map(Credential::flags) {
            if self.matches.get_flag(flags.stdin) {
                return Err(Error::Usage(format!(
                    "`--{}` needs `--{}` too, because `add` cannot ask for the client secret when \
                     standard input has another one",
                    flags.stdin, CLIENT_SECRET.file
                )));
            }
        }
        Ok(())
    }

    /// Asks for those that a flag wants to be asked for.
    fn ask_for_credentials(&self, given: &mut BTreeMap<Credential, Secret>) -> Result<(), Error> {
        for which in Credential::ALL {
            if self.matches.get_flag(which.flags().prompt) {
                let secret = ask(which.question(), which.label(), |secret| {
                    which.check(secret)
                })?;
                given.insert(which, secret);
            }
        }
        Ok(())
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

/// An error says which secret it is about, because there are several.
fn ask(
    question: &str,
    what: &str,
    check: impl Fn(Secret) -> Result<Secret, Invalid>,
) -> Result<Secret, Error> {
    let secret = Secret::from_prompt(question)
        .map_err(|error| Error::Operational(format!("the {what}: {error}")))?;
    check(secret).map_err(|Invalid(rule)| Error::Operational(format!("the {what} {rule}")))
}

/// A tenant as JSON, with the endpoints it uses, defaults included. What is not set is `null`.
fn describe(tenant: &Tenant, selected: Option<&Name>) -> Value {
    let endpoints: Map<String, Value> = EndpointKey::ALL
        .into_iter()
        .map(|which| (which.key().to_owned(), tenant.effective_url(which).into()))
        .collect();
    let secret = |which| tenant.credentials.get(&which).map(|_| redact::HIDDEN);
    json!({
        "name": tenant.name(),
        "tsg_id": tenant.tsg_id(),
        "client_id": tenant.client_id(),
        "client_secret": redact::HIDDEN,
        "scanner": {
            "api_key": secret(Credential::ScannerApiKey),
            "api_token": secret(Credential::ScannerApiToken),
        },
        "inference": { "api_key": secret(Credential::InferenceApiKey) },
        "region": tenant.region,
        "endpoints": endpoints,
        "selected": selected == Some(&tenant.name),
    })
}
