//! Registered tenants: the credentials and settings saved on this machine (DESIGN section 6).
//!
//! A command that talks to an API starts with [`Tenant::for_command`], which gives it the tenant to
//! act on. The files are the only source of credentials and endpoints; no environment variable is
//! read for them.

mod command;
mod credential;
mod file;
pub(crate) mod migrate;
mod old;
mod store;

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use scm_sdk::Endpoint;
use scm_sdk::auth::AuthContext;
use scm_sdk::constants::{DEFAULT_ENDPOINT, DEFAULT_TOKEN_ENDPOINT};

pub(crate) use command::{command, run};
use credential::Credential;
use store::Store;

use crate::cli::Globals;
use crate::error::Error;
use crate::secret::Secret;
use crate::shortcut::Program;

/// The longest endpoint in bytes, as it is saved. The SDK allows longer ones, but no real one comes
/// close.
const LONGEST_ENDPOINT: usize = 2048;

/// The name of the region in a tenant file, and of its flag.
const REGION: &str = "region";

/// Names that some systems keep for devices, whatever the file extension. A folder may be shared with
/// or copied to such a system.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// The name of a registered tenant, which is also the name of its file.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name(String);

impl Name {
    /// What a name must look like, for an error message.
    pub(crate) const RULE: &str = "1 to 64 lower-case letters, digits, `-` and `_`, starting with \
         a letter or digit, not only digits, and not a device name such as `con`";

    /// Without upper case, two names cannot be one file on a file system that ignores case. Only
    /// digits would look like a TSG ID.
    pub(crate) fn new(text: &str) -> Option<Self> {
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c);
        let valid = (1..=64).contains(&text.len())
            && text.chars().all(allowed)
            && !text.starts_with(['-', '_'])
            && !text.chars().all(|c| c.is_ascii_digit())
            && !is_device(text);
        valid.then(|| Self(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// `con` and the like, and `com1` to `com9` and `lpt1` to `lpt9`.
fn is_device(name: &str) -> bool {
    let port = name
        .strip_prefix("com")
        .or_else(|| name.strip_prefix("lpt"))
        .is_some_and(|number| matches!(number.as_bytes(), [b'0'..=b'9']));
    port || DEVICES.contains(&name)
}

/// A host that takes the access token of the tenant, or gives it. The services on one host share an
/// endpoint, and each adds its own path.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Service {
    /// Where access tokens come from. The whole URL, path included.
    Token,
    /// AIRS management, AI Gateway, AI Red Team and Model Security.
    Apps,
    /// IAM, the tenants that `scm doctor` asks for, subscriptions, Prisma Access Browser and SASE configuration.
    Sase,
    /// Strata Cloud Manager configuration and insights.
    Strata,
    /// Enterprise DLP.
    Dlp,
}

impl Service {
    /// The name in a tenant file and in JSON output.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Token => "token",
            Self::Apps => "apps",
            Self::Sase => "sase",
            Self::Strata => "strata",
            Self::Dlp => "dlp",
        }
    }

    pub(crate) fn default_url(self) -> &'static str {
        match self {
            Self::Token => DEFAULT_TOKEN_ENDPOINT,
            Self::Apps => "https://api.apps.paloaltonetworks.com",
            Self::Sase => "https://api.sase.paloaltonetworks.com",
            Self::Strata => "https://api.strata.paloaltonetworks.com",
            Self::Dlp => "https://api.dlp.paloaltonetworks.com",
        }
    }
}

/// An endpoint that a tenant file can set. Those that are no [`Service`] take a credential of their
/// own, so a client that signs in with OAuth cannot be made for them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EndpointKey {
    Service(Service),
    /// The AIRS runtime scanner.
    Scanner,
    /// AI Gateway inference.
    Inference,
}

impl EndpointKey {
    const ALL: [Self; 7] = [
        Self::Service(Service::Token),
        Self::Service(Service::Apps),
        Self::Service(Service::Sase),
        Self::Service(Service::Strata),
        Self::Service(Service::Dlp),
        Self::Scanner,
        Self::Inference,
    ];

    /// The name in a tenant file and in JSON output.
    fn key(self) -> &'static str {
        match self {
            Self::Service(service) => service.key(),
            Self::Scanner => "scanner",
            Self::Inference => "inference",
        }
    }

    fn default_url(self) -> Option<&'static str> {
        match self {
            Self::Service(service) => Some(service.default_url()),
            Self::Scanner => Some(DEFAULT_ENDPOINT),
            Self::Inference => None,
        }
    }
}

/// One registered tenant. Every setting in it has been checked, and its secrets are hidden from output.
#[derive(Clone)]
pub struct Tenant {
    name: Name,
    tsg_id: String,
    client_id: String,
    client_secret: Secret,
    /// Only those that are set.
    credentials: BTreeMap<Credential, Secret>,
    /// Some services need one with each request. There is no default.
    region: Option<String>,
    /// Only those that are set.
    endpoints: BTreeMap<EndpointKey, Url>,
}

/// Where registered tenants are kept, and what is wrong with who may open the folder and its files.
pub(crate) fn inspect_files(program: Program) -> Result<(PathBuf, Vec<io::Error>), Error> {
    Ok(Store::locate()?.inspect(program))
}

impl Tenant {
    /// The tenant a command acts on: the one that `--tenant` names, or else the selected one.
    pub fn for_command(program: Program, globals: &Globals) -> Result<Self, Error> {
        let store = Store::locate()?;
        let name = store.active(program, globals)?;
        store.load(program, &name)
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    #[must_use]
    pub fn tsg_id(&self) -> &str {
        &self.tsg_id
    }

    #[must_use]
    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    #[must_use]
    pub fn client_secret(&self) -> &Secret {
        &self.client_secret
    }

    pub fn endpoint(&self, service: Service) -> Result<Endpoint, Error> {
        Ok(parse_endpoint(self.url(service))?)
    }

    /// What only the runtime scanner takes: its API key and its API token, each if it is set.
    pub(crate) fn scanner_credentials(&self) -> [Option<&Secret>; 2] {
        [Credential::ScannerApiKey, Credential::ScannerApiToken]
            .map(|which| self.credentials.get(&which))
    }

    pub(crate) fn scanner_endpoint(&self) -> Result<Endpoint, Error> {
        let url = self.endpoints.get(&EndpointKey::Scanner);
        Ok(parse_endpoint(url.map_or(DEFAULT_ENDPOINT, |url| &url.0))?)
    }

    /// What only AI Gateway inference takes, if it is set.
    pub(crate) fn inference_key(&self) -> Option<&Secret> {
        self.credentials.get(&Credential::InferenceApiKey)
    }

    /// There is no default: each customer has a gateway of its own.
    pub(crate) fn inference_endpoint(&self) -> Result<Option<Endpoint>, Error> {
        let url = self.endpoints.get(&EndpointKey::Inference);
        Ok(url.map(|url| parse_endpoint(&url.0)).transpose()?)
    }

    /// The region that a command acts in: the one that was `typed` after `--region`, or else that of the tenant.
    /// None is ever guessed, because the service may answer for a wrong one as if there were nothing.
    pub(crate) fn region(&self, program: Program, typed: Option<&str>) -> Result<String, Error> {
        if let Some(typed) = typed {
            return region(typed)
                .map_err(|Invalid(rule)| Error::Usage(format!("`--{REGION}` {rule}")));
        }
        self.region.clone().ok_or_else(|| {
            Error::Operational(format!(
                "this command needs a region, and the registered tenant has none; set it with `{} {} --region \
                 <REGION>`, or give `--region` for this command alone",
                program.spell("tenant update"),
                self.name()
            ))
        })
    }

    /// Who signs in, and where. [`Connection`](crate::connection::Connection) uses it.
    pub fn auth_context(&self) -> Result<AuthContext, Error> {
        let issuer = self.endpoint(Service::Token)?;
        // Nothing replaces the credentials while a command runs, so there is one generation.
        Ok(AuthContext::new(issuer, &self.client_id, 1, &self.tsg_id)?)
    }

    /// The same endpoint as it is saved, to show to the user.
    pub(crate) fn url(&self, service: Service) -> &str {
        self.endpoints
            .get(&EndpointKey::Service(service))
            .map_or(service.default_url(), |url| &url.0)
    }

    /// The endpoint in use, which is nothing if none is set and there is no default.
    fn effective_url(&self, which: EndpointKey) -> Option<&str> {
        let set = self.endpoints.get(&which).map(|url| url.0.as_str());
        set.or(which.default_url())
    }
}

/// The URL of an endpoint that has been checked.
#[derive(Clone)]
struct Url(String);

/// A setting with a value that is not allowed. It says what is, never what was given.
struct Invalid(&'static str);

/// `scm` writes a setting that is not set as a comment with a placeholder, such as `<scanner endpoint>`.
const PLACEHOLDER: Invalid =
    Invalid("starts with `<` or ends with `>`, as a placeholder does; give the value without them");

fn tsg_id(value: &str) -> Result<String, Invalid> {
    let valid = (1..=32).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit());
    if valid {
        Ok(value.to_owned())
    } else {
        Err(Invalid("must be 1 to 32 digits"))
    }
}

/// What the SDK can send in a header.
fn region(value: &str) -> Result<String, Invalid> {
    let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"-_".contains(&byte);
    if (1..=64).contains(&value.len()) && value.bytes().all(is_allowed) {
        Ok(value.to_owned())
    } else {
        Err(Invalid(
            "must be 1 to 64 letters, digits, `-` and `_`, such as `americas`",
        ))
    }
}

fn client_id(value: &str) -> Result<String, Invalid> {
    let valid = (1..=1024).contains(&value.len())
        && value.trim() == value
        && !value.chars().any(char::is_control);
    if valid {
        Ok(value.to_owned())
    } else {
        Err(Invalid(
            "must be 1 to 1024 bytes of text without control characters or white space around it",
        ))
    }
}

/// The SDK signs in with no secret that has a control character.
fn client_secret(secret: Secret) -> Result<Secret, Invalid> {
    if secret.expose().chars().any(char::is_control) {
        return Err(Invalid(
            "has a control character, such as a line ending, in it",
        ));
    }
    Ok(secret)
}

fn endpoint(value: &str) -> Result<Url, Invalid> {
    // A URL parser drops some of these characters without a word.
    let plain = |c: char| !c.is_whitespace() && !c.is_control();
    if value.chars().all(plain)
        && let Ok(endpoint) = parse_endpoint(value)
    {
        let url = endpoint.url();
        // The parser adds this slash.
        let text = match url.path() {
            "/" => url.as_str().trim_end_matches('/'),
            _ => url.as_str(),
        };
        // The parser also encodes characters, which makes the text longer than what was given.
        if text.len() <= LONGEST_ENDPOINT {
            return Ok(Url(text.to_owned()));
        }
    }
    if value.starts_with('<') {
        return Err(PLACEHOLDER);
    }
    Err(Invalid(
        "must be an `https` URL of at most 2048 bytes when encoded, without user info, query or \
         fragment; `http` works only for this machine, such as `http://127.0.0.1:8080`",
    ))
}

pub(crate) fn parse_endpoint(url: &str) -> scm_sdk::Result<Endpoint> {
    if url.starts_with("https:") {
        Endpoint::parse(url)
    } else {
        Endpoint::loopback(url)
    }
}

#[cfg(test)]
mod tests {
    use scm_sdk::constants;

    use super::*;

    fn tenant(endpoints: BTreeMap<EndpointKey, Url>) -> Tenant {
        Tenant {
            name: Name::new("lab").unwrap(),
            tsg_id: tsg_id("1234567890").ok().unwrap(),
            client_id: client_id("svc@example").ok().unwrap(),
            client_secret: Secret::new("unit-secret-tenant").unwrap(),
            credentials: BTreeMap::new(),
            region: None,
            endpoints,
        }
    }

    #[test]
    fn a_tenant_has_what_an_sdk_client_needs() {
        let url = endpoint("http://127.0.0.1:9/token").ok().unwrap();
        let tenant = tenant([(EndpointKey::Service(Service::Token), url)].into());

        let context = tenant.auth_context().unwrap();

        assert_eq!(context.issuer().url().as_str(), "http://127.0.0.1:9/token");
        assert_eq!(context.client_id(), "svc@example");
        assert_eq!(context.scopes(), ["tsg_id:1234567890"]);
        let sase = tenant.endpoint(Service::Sase).unwrap();
        assert_eq!(sase.origin(), "https://api.sase.paloaltonetworks.com");
        assert_eq!(tenant.client_secret().expose(), "unit-secret-tenant");
    }

    #[test]
    fn two_names_are_never_one_file_and_none_looks_like_a_tsg_id() {
        for name in ["lab", "a", "9-lab_2", "123a", "console", "com10", "com0x"] {
            assert!(Name::new(name).is_some(), "{name}");
        }
        for name in [
            "LAB",
            "Lab",
            "1234567890",
            "aux",
            "com0",
            "lpt1",
            "a.b",
            "a b",
            "\u{212a}",
        ] {
            assert!(Name::new(name).is_none(), "{name}");
        }
    }

    /// The SDK has one default for each service, which is a host of ours and the path of the service.
    #[test]
    fn the_defaults_are_the_hosts_of_the_sdk() {
        for (service, defaults) in [
            (
                Service::Apps,
                &[
                    constants::DEFAULT_MGMT_ENDPOINT,
                    constants::DEFAULT_AI_GW_ADMIN_ENDPOINT,
                    constants::DEFAULT_AI_GW_DATA_ENDPOINT,
                    constants::DEFAULT_MODEL_SEC_DATA_ENDPOINT,
                    constants::DEFAULT_MODEL_SEC_MGMT_ENDPOINT,
                    constants::DEFAULT_RED_TEAM_DATA_ENDPOINT,
                    constants::DEFAULT_RED_TEAM_MGMT_ENDPOINT,
                ][..],
            ),
            (
                Service::Sase,
                &[scm_sdk::shared::iam::DEFAULT_SASE_IAM_ENDPOINT],
            ),
            (Service::Dlp, &[constants::DEFAULT_DLP_ENDPOINT]),
        ] {
            for default in defaults {
                let origin = Endpoint::parse(default).unwrap().origin().to_owned();
                assert_eq!(origin, service.default_url());
            }
        }
        for default in EndpointKey::ALL
            .into_iter()
            .filter_map(EndpointKey::default_url)
        {
            let checked = endpoint(default).ok().unwrap();
            assert_eq!(checked.0, default);
        }
    }
}
