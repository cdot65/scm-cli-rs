//! Failures, their exit codes and how they are shown.

use std::fmt;
use std::io::{self, Write};

use reqwest::StatusCode;
use scm_sdk::error::DiagnosticPathSegment;
use scm_sdk::{ErrorKind, RemoteOutcome};

use crate::{redact, terminal};

/// The end of the message when nobody knows whether the service did what it was asked.
const MAY_HAVE_ACTED: &str = "; the service may already have acted on it";

/// Why a command failed. Messages never contain an argument the user typed. A known secret in one is
/// hidden whenever the error is shown, with `{:?}` too, as a failed test does.
#[derive(Clone)]
pub enum Error {
    /// The command was typed wrongly. Exit 2. The message is our own text and may have several lines.
    Usage(String),
    /// The command was understood but could not be carried out. Exit 1. The message may quote API
    /// data, so it is shown on one line with control characters escaped.
    Operational(String),
    /// A signal stopped the command, and what the command itself reported, if anything.
    Interrupted(Signal, Option<Box<Error>>),
}

/// Why a step of a longer task is not known to be done.
pub(crate) struct Undone {
    pub(crate) error: Error,
    /// Whether the service may have made the change, or surely has.
    pub(crate) may_have_acted: bool,
}

impl Undone {
    /// Nothing was sent, or the service refused it.
    pub(crate) fn surely(error: Error) -> Self {
        Self {
            error,
            may_have_acted: false,
        }
    }

    pub(crate) fn perhaps(error: Error) -> Self {
        Self {
            error,
            may_have_acted: true,
        }
    }
}

/// A signal that asks the program to stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// SIGINT, usually Ctrl-C.
    Interrupt,
    /// SIGTERM.
    Terminate,
    /// SIGHUP, when the terminal is gone.
    Hangup,
    /// SIGQUIT, usually Ctrl-\.
    Quit,
}

impl Signal {
    /// 128 plus the signal's number, as shells report it.
    #[must_use]
    pub fn exit_code(self) -> u8 {
        match self {
            Self::Interrupt => 130,
            Self::Terminate => 143,
            Self::Hangup => 129,
            Self::Quit => 131,
        }
    }
}

impl Signal {
    /// What a program that `scm` has started gets. SIGQUIT would make it leave its memory in a file, with the
    /// secrets that it was given, so it gets SIGTERM.
    pub(crate) fn to_pass_on(self) -> rustix::process::Signal {
        use rustix::process::Signal as Number;
        match self {
            Self::Interrupt => Number::INT,
            Self::Terminate | Self::Quit => Number::TERM,
            Self::Hangup => Number::HUP,
        }
    }
}

impl Error {
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Operational(_) => 1,
            Self::Usage(_) => 2,
            Self::Interrupted(signal, _) => signal.exit_code(),
        }
    }

    /// An error in the answer to a request that may have changed something.
    pub(crate) fn may_have_acted(problem: &str) -> Self {
        Self::Operational(format!("{problem}{MAY_HAVE_ACTED}"))
    }

    /// The same error for a request whose answer would have had a secret that is shown only once. `left` says
    /// what is there without it.
    pub(crate) fn with_lost_secret(self, left: Option<&str>) -> Self {
        match self {
            Self::Operational(message) if message.ends_with(MAY_HAVE_ACTED) => {
                let left = left.map(|left| format!(" and {left}"));
                Self::Operational(format!(
                    "{message}, and then the secret that it made is lost{}",
                    left.unwrap_or_default()
                ))
            }
            other => other,
        }
    }

    /// The same error with what to do if the service did act on the request.
    pub(crate) fn with_advice(self, advice: &str) -> Self {
        match self {
            Self::Operational(message) if message.ends_with(MAY_HAVE_ACTED) => {
                Self::Operational(format!("{message}; {advice}"))
            }
            other => other,
        }
    }

    /// The same error with the place, such as ` in the default workspace`, in which the service may have acted.
    pub(crate) fn in_place(self, place: &str) -> Self {
        match self {
            Self::Operational(message) => {
                let acted = format!("{MAY_HAVE_ACTED}{place}");
                Self::Operational(message.replacen(MAY_HAVE_ACTED, &acted, 1))
            }
            Self::Interrupted(signal, Some(cause)) => {
                Self::Interrupted(signal, Some(Box::new(cause.in_place(place))))
            }
            other => other,
        }
    }

    /// The same error for a request before the one that changes something. `nothing` says what was not done.
    pub(crate) fn before_the_change(self, nothing: &str) -> Self {
        match self {
            Self::Operational(message) if message.contains(MAY_HAVE_ACTED) => {
                Self::Operational(message.replacen(MAY_HAVE_ACTED, &format!("; {nothing}"), 1))
            }
            // It can go on with some advice.
            Self::Operational(message) if message.contains(nothing) => Self::Operational(message),
            Self::Operational(message) => Self::Operational(format!("{message}; {nothing}")),
            other => other,
        }
    }

    fn message(&self) -> String {
        match self {
            Self::Usage(message) => redact::text(message),
            // In this order, because escaping changes how a secret looks.
            Self::Operational(message) => terminal::escape(&redact::text(message)),
            Self::Interrupted(_, None) => "interrupted".into(),
            Self::Interrupted(_, Some(cause)) => format!("interrupted: {}", cause.message()),
        }
    }

    /// Writes the error to standard error, as text whatever `--output` says. A failed write is
    /// ignored, because there is nowhere left to report it; the exit code still tells the caller.
    pub(crate) fn report(&self) {
        let _ = writeln!(io::stderr(), "error: {}", self.message());
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl From<scm_sdk::Error> for Error {
    fn from(error: scm_sdk::Error) -> Self {
        Self::of_request(&error, error.operation().unwrap_or_default())
    }
}

impl Error {
    /// The error of a request to the AI Gateway that `scm` makes with the SDK's client alone, which does not say
    /// what it was for.
    pub(crate) fn of_gateway(error: scm_sdk::Error) -> Self {
        Self::of_request(&error, GATEWAY)
    }

    /// The same for ZTNA Connector.
    pub(crate) fn of_ztna(error: scm_sdk::Error) -> Self {
        Self::of_request(&error, ZTNA)
    }

    /// The same for Strata.
    pub(crate) fn of_strata(error: scm_sdk::Error) -> Self {
        Self::of_request(&error, STRATA)
    }

    /// The same for Enterprise DLP, with what the SDK calls the same request.
    pub(crate) fn of_dlp(error: scm_sdk::Error, operation: &str) -> Self {
        let mut message = explain_for(&error, operation);
        let only_read = only_reads(operation) || error.operation().is_some_and(only_reads);
        if error.remote_outcome() == RemoteOutcome::Unknown && !only_read {
            message.push_str(MAY_HAVE_ACTED);
        }
        Self::Operational(message)
    }

    /// `operation` says what the request was for, and can be only the start of a name in the SDK.
    fn of_request(error: &scm_sdk::Error, operation: &str) -> Self {
        let mut message = explain_for(error, operation);
        let only_read = error.operation().is_some_and(only_reads);
        if error.remote_outcome() == RemoteOutcome::Unknown && !only_read {
            message.push_str(MAY_HAVE_ACTED);
        }
        Self::Operational(message)
    }
}

/// Whether a request with this name in the SDK changes nothing, whatever came of it. One that this does not know may
/// have changed something.
fn only_reads(operation: &str) -> bool {
    /// Each makes a secret or an address that works like one, which the name does not say.
    const MAKE: [&str; 5] = [
        "airs.management.oauth.get_access_token",
        "airs.model_security.get_pypi_auth",
        "airs.red_team.instances.get_registry_credentials",
        "airs.red_team.reports.get_download_url",
        "red_team.targets.get_copilot_auth_url",
    ];
    /// Reads whose names do not say so.
    const READ: &[&str] = &[
        // What `scm` asks for without the SDK's types, with `RawRequest::read`.
        "custom.read",
        "airs.gateway.deployments.ping",
        "airs.gateway.integrations.catalog",
        "airs.scan.reports",
        "airs.scan.results",
        "dlp.incidents.query",
        "prisma_access.insights.query",
        "prisma_access.ztna.connectors.pcaps.download",
        "prisma_access.ztna.connectors.tsf.download",
        "prisma_access.ztna.applications.filters",
        "prisma_access.ztna.discovered.filters",
        "prisma_access.ztna.connectors.filters",
        "prisma_access.ztna.connectors.upgrade.status",
        "prisma_access.ztna.groups.applications",
        "prisma_access.ztna.groups.connectors",
        "prisma_access.ztna.groups.filters",
        "prisma_access.ztna.groups.subnets",
        "prisma_access.ztna.groups.upgrade.status",
        "prisma_access.ztna.groups.wildcards",
        "prisma_access.ztna.license",
        "prisma_access.ztna.tenant.status",
        "prisma_access.ztna.subnets.filters",
        "prisma_access.ztna.wildcards.filters",
        "red_team.custom_attacks.download_template",
        "strata.incidents.search",
        "strata.operations.local_config.download",
    ];
    const READ_ONLY_AREAS: [&str; 3] = [
        "airs.gateway.telemetry.",
        "airs.management.dashboard.",
        "prisma_access.adem.",
    ];
    let call = operation.rsplit('.').next().unwrap_or_default();
    let is_named_so =
        ["get", "list"].contains(&call) || call.starts_with("get_") || call.starts_with("list_");
    (is_named_so && !MAKE.contains(&operation))
        || READ.contains(&operation)
        || READ_ONLY_AREAS
            .iter()
            .any(|area| operation.starts_with(area))
}

/// The AI Gateway's code for a refusal with several causes, of which this is the most common one. An error
/// does not say on which plane it came, so this names the place for both.
const UNGRANTED: &str = "; its code AB03 can mean that the service account lacks a grant: on the workspace, for \
                         what belongs to one, or at the tenant's root, for what belongs to the whole tenant";

/// What else the same code can mean for a new provider.
const NOT_ENABLED: &str = "; or that the workspace may not use the integration: `integrations list-workspaces` shows \
                           which ones may, and `integrations set-workspaces` with `--enable <WORKSPACE>` allows it";

const UNUSABLE_HOST: &str = "; its code AB01 has three known causes: the host is not on the egress allowlist, which \
                             `egress-allowlist list` shows, a private IP address only with its port; no \
                             credential was given; or the host is unsafe or cannot be resolved";

const REFUSED_ENTRY: &str = "; by the vendor's documentation, it refuses an entry that is there already, a private IP \
                             address without its port, and a host that is never safe to call";

const UNKNOWN_PROVIDER: &str = "; its code AB01 most likely means that a target of the config names a provider which \
                                is not in the workspace: `providers list` shows those that are";

/// The code is a general one, and only one refusal with it was seen: that of a new folder without a firewall below it.
const INVALID_PUSH: &str = "; its code API_I00013 means that the service found the configuration or the target of the \
                            push not valid, most likely because a folder has no firewall and no Prisma Access below \
                            it: `--dry-run` shows the folders and firewalls below each folder, but not which \
                            belong to Prisma Access";

/// What the names of requests to a service begin with in the SDK.
const GATEWAY: &str = "airs.gateway.";
const ZTNA: &str = "prisma_access.ztna.";
const STRATA: &str = "strata.";
const PRISMA_ACCESS: &str = "prisma_access.";
const DLP: &str = "dlp.";

const NO_DLP: &str = "; Enterprise DLP may not be licensed for the tenant, or not be allowed for this service account";

/// The requests that always send the region of a dictionary. The PATCH sends it only if it changes.
const WITH_A_REGION: [&str; 2] = ["dlp.dictionaries.create", "dlp.dictionaries.replace"];
const WRONG_REGION: &str = "; one known cause is `region_name`, which has to be a name as the web interface shows it, \
                            such as `United States`: `us` and `GLOBAL` failed";

pub(crate) const CREATE_PROFILE: &str = "dlp.data_profiles.create";
pub(crate) const REPLACE_PROFILE: &str = "dlp.data_profiles.replace";
const TAKEN_NAME: &str = "; a data profile that was deleted in the web interface keeps its name, so take another one if \
                          `list` does not show it";
const FAILED_CHANGE: &str = "; the service was seen to fail like this with a change that it does not support, and `get` \
                             shows whether the data profile is still what it was";

/// The services that refuse a tenant without their license like one with wrong credentials, by how the SDK names their
/// requests.
const LICENSED: [(&str, &str); 1] = [(ZTNA, "ZTNA Connector")];

/// What else a refusal by one of them can mean.
fn missing_license(error: &scm_sdk::Error, operation: &str) -> Option<String> {
    // A sign-in that failed is of another kind.
    if error.kind() != ErrorKind::Http || !matches!(error.status(), Some(401 | 424)) {
        return None;
    }
    let mut licensed = LICENSED.iter();
    let (_, service) = licensed.find(|(prefix, _)| operation.starts_with(prefix))?;
    Some(format!(
        "; a tenant without the license for {service} gets this answer too"
    ))
}

pub(crate) fn has_ungranted_code(error: &scm_sdk::Error) -> bool {
    error.status() == Some(403) && error.service_code() == Some("AB03")
}

/// What is known of the code that came with a refusal. In another service, or for another request, the same one could
/// mean anything.
fn meaning(error: &scm_sdk::Error, operation: &str) -> Option<String> {
    if error.kind() == ErrorKind::Http && operation.starts_with(DLP) {
        return match error.status()? {
            403 => Some(NO_DLP.into()),
            409 if operation == CREATE_PROFILE => Some(TAKEN_NAME.into()),
            500 if operation == REPLACE_PROFILE => Some(FAILED_CHANGE.into()),
            400 | 415 if WITH_A_REGION.contains(&operation) => Some(WRONG_REGION.into()),
            _ => None,
        };
    }
    if operation.starts_with(GATEWAY) && has_ungranted_code(error) {
        let is_new_provider = operation == "airs.gateway.providers.create";
        let more = if is_new_provider { NOT_ENABLED } else { "" };
        return Some(format!("{UNGRANTED}{more}"));
    }
    if error.status() != Some(400) {
        return None;
    }
    if let "airs.gateway.egress_allowlist.create" | "airs.gateway.egress_allowlist.update" =
        operation
    {
        return Some(REFUSED_ENTRY.into());
    }
    let meaning = match (error.service_code()?, operation) {
        (
            "AB01",
            "airs.gateway.integrations.create"
            | "airs.gateway.integrations.update"
            | "airs.gateway.mcp_integrations.create"
            | "airs.gateway.mcp_integrations.update",
        ) => UNUSABLE_HOST,
        ("AB01", "airs.gateway.configs.create" | "airs.gateway.configs.update") => UNKNOWN_PROVIDER,
        ("API_I00013", "strata.operations.commit") => INVALID_PUSH,
        _ => return None,
    };
    Some(meaning.into())
}

/// The reason that Strata gives for a refusal, if it is one of the texts that the vendor documents. The SDK compares it
/// with a fixed list and withholds every other text, which could quote a configuration.
///
/// Other services answer with other texts, in the form of RFC 7807. The SDK knows some of these too, but they say
/// hardly more than the status does. One with a `detail` and nothing else looks the same here.
fn reason(error: &scm_sdk::Error, operation: &str) -> Option<&'static str> {
    let is_strata = operation.starts_with(STRATA) || operation.starts_with(PRISMA_ACCESS);
    if error.kind() != ErrorKind::Http || !is_strata {
        return None;
    }
    let problem = error.problem()?;
    if problem.redacted() || problem.title().is_some() || problem.errors().is_some() {
        return None;
    }
    let status = StatusCode::from_u16(error.status()?).ok()?;
    let detail = problem.detail()?;
    // One of them is a sentence with a full stop.
    (status.canonical_reason() != Some(detail)).then(|| detail.trim_end_matches('.'))
}

/// Whether a code of a service, such as `AB01`, is up to four capital letters and then up to four digits. Any other
/// text could have a secret or somebody's name in it.
fn is_plain_code(code: &str) -> bool {
    let digits = code.trim_start_matches(|letter: char| letter.is_ascii_uppercase());
    let letters = code.len() - digits.len();
    (1..=4).contains(&letters)
        && (1..=4).contains(&digits.len())
        && digits.bytes().all(|digit| digit.is_ascii_digit())
}

/// Where the JSON is that does not fit, as in `scans.3.status`. A name that the SDK does not know is a `*`.
pub(crate) fn place_of(error: &scm_sdk::Error) -> Option<String> {
    let path = error.diagnostic().map(|diagnostic| diagnostic.path());
    let words = path
        .unwrap_or_default()
        .iter()
        .map(|segment| match segment {
            DiagnosticPathSegment::Field(name) => name.clone(),
            DiagnosticPathSegment::Index(index) => index.to_string(),
            _ => "*".into(),
        });
    let words: Vec<String> = words.collect();
    (!words.is_empty()).then(|| words.join("."))
}

/// What went wrong with a request. Keeps only what is safe to show: the kind of failure, the HTTP status, the place
/// in an answer that does not fit, the reason of Strata if the vendor documents it, and a code of the service if it has
/// the form of one.
///
/// The SDK reports every refusal of a token endpoint as a failed authentication. Only some of them
/// are about the credentials.
pub(crate) fn explain(error: &scm_sdk::Error) -> String {
    explain_for(error, error.operation().unwrap_or_default())
}

fn explain_for(error: &scm_sdk::Error, operation: &str) -> String {
    let mut message = String::from(match (error.kind(), error.status()) {
        (ErrorKind::Authentication | ErrorKind::Destination, Some(300..=399)) => {
            "the service sent a redirect, which scm does not follow"
        }
        (ErrorKind::Authentication, Some(400 | 401)) => {
            "the service refused the client ID, the client secret or the TSG ID"
        }
        (ErrorKind::Authentication, Some(403)) => {
            "the service does not let this service account sign in to the tenant"
        }
        (ErrorKind::Http, Some(401)) => "the service did not accept the credentials",
        (ErrorKind::Http, Some(403)) => {
            "the service accepted the credentials, but they are not allowed to do this"
        }
        (ErrorKind::Http | ErrorKind::Authentication, Some(_)) => "the service returned an error",
        (ErrorKind::Authentication, None) => "authentication failed",
        (ErrorKind::Configuration, _) => "the connection settings are not valid",
        (ErrorKind::Validation, _) => "the request is not valid",
        (ErrorKind::Destination, _) => "the request was refused because of where it would go",
        (ErrorKind::Io, _) => "a file could not be read or written",
        (ErrorKind::Transport, _) => "the service could not be reached",
        (ErrorKind::Decode | ErrorKind::Protocol | ErrorKind::Pagination, _) => {
            "the service sent a response scm does not understand"
        }
        (ErrorKind::Limit, _) => "a size limit was exceeded",
        (ErrorKind::Deadline, _) => "the request took too long",
        (ErrorKind::Cancelled, _) => "the request was cancelled",
        _ => "the request failed",
    });
    if let Some(status) = error.status() {
        message.push_str(&format!(" (HTTP {status})"));
    }
    if error.kind() == ErrorKind::Decode
        && let Some(place) = place_of(error)
    {
        message.push_str(&format!(": `{place}` is missing or not what scm expects"));
    }
    if let Some(reason) = reason(error, operation) {
        message.push_str(&format!(": {reason}"));
    }
    if let Some(meaning) = meaning(error, operation) {
        message.push_str(&meaning);
    } else if let Some(code) = error.service_code().filter(|code| is_plain_code(code)) {
        message.push_str(&format!("; its code is {code}"));
    }
    if let Some(license) = missing_license(error, operation) {
        message.push_str(&license);
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_follow_the_design() {
        let interrupted = |signal| Error::Interrupted(signal, None);
        assert_eq!(Error::Operational(String::new()).exit_code(), 1);
        assert_eq!(Error::Usage(String::new()).exit_code(), 2);
        assert_eq!(interrupted(Signal::Interrupt).exit_code(), 130);
        assert_eq!(interrupted(Signal::Terminate).exit_code(), 143);
        assert_eq!(interrupted(Signal::Hangup).exit_code(), 129);
        assert_eq!(interrupted(Signal::Quit).exit_code(), 131);
    }

    #[test]
    fn an_sdk_error_never_shows_its_free_text() {
        let error = scm_sdk::Error::custom("s3cret", None, Default::default()).unwrap();
        assert!(!Error::from(error).message().contains("s3cret"));
    }

    /// In doubt, a request may have changed something.
    #[test]
    fn only_a_request_that_is_known_to_read_can_have_changed_nothing() {
        for name in [
            "airs.gateway.guardrails.get",
            "airs.gateway.guardrails.list",
            "airs.gateway.mcp_servers.get_user_access",
            "airs.gateway.telemetry.cost",
            "airs.red_team.get_quota",
            "custom.read",
            "prisma_access.adem.zoom_qos",
            "prisma_access.insights.query",
            "prisma_access.ztna.connectors.filters",
            "prisma_access.ztna.connectors.quiesce.get",
            "prisma_access.ztna.connectors.upgrade.get",
            "prisma_access.ztna.connectors.upgrade.status",
            "prisma_access.ztna.groups.upgrade.status",
            "prisma_access.ztna.images.list",
            "prisma_access.ztna.groups.filters",
            "prisma_access.ztna.groups.list",
            "prisma_access.ztna.groups.wildcards",
            "prisma_access.ztna.tenant.status",
            "prisma_access.ztna.wildcards.filters",
            "strata.incidents.search",
            "strata.operations.local_config.download",
        ] {
            assert!(only_reads(name), "{name}");
        }
        for name in [
            "airs.gateway.guardrails.create",
            "airs.gateway.listing.update",
            "airs.model_security.get_pypi_auth",
            "airs.red_team.instances.get_registry_credentials",
            "airs.scan.sync_scan",
            "custom.request",
            "getter",
            "prisma_access.ztna.connectors.pcaps.stop",
            "prisma_access.ztna.applications.create",
            "prisma_access.ztna.connectors.quiesce.set",
            "prisma_access.ztna.connectors.upgrade.create",
            "prisma_access.ztna.connectors.upgrade.delete",
            "prisma_access.ztna.connectors.upgrade.update",
            "prisma_access.ztna.groups.create",
            "prisma_access.ztna.tenant.start_offboarding",
            "prisma_access.ztna.groups.upgrade.create",
            "strata.operations.device_operations.route_table",
            "",
        ] {
            assert!(!only_reads(name), "{name}");
        }
    }

    #[test]
    fn a_request_before_the_change_says_that_nothing_was_done() {
        let before = |why: Error| why.before_the_change("nothing changed").message();
        let lost = before(Error::may_have_acted("no answer"));
        assert_eq!(lost, "no answer; nothing changed");
        let plain = || Error::Operational("no answer".into());
        assert_eq!(before(plain()), lost);
        assert_eq!(before(plain().before_the_change("nothing changed")), lost);
        let advised = "no answer, so nothing changed; look again";
        assert_eq!(before(Error::Operational(advised.into())), advised);
    }

    #[test]
    fn a_usage_error_shows_no_secret() {
        redact::learn("unit-secret-3").unwrap();
        let usage = || Error::Usage("not unit-secret-3".into());
        assert_eq!(usage().message(), "not [redacted]");
        let interrupted = Error::Interrupted(Signal::Interrupt, Some(Box::new(usage())));
        assert_eq!(interrupted.message(), "interrupted: not [redacted]");
    }

    #[test]
    fn an_interrupted_command_still_says_what_it_reported() {
        let cause = Error::from(scm_sdk::Error::new(ErrorKind::Cancelled));
        let error = Error::Interrupted(Signal::Interrupt, Some(Box::new(cause)));
        assert_eq!(error.message(), "interrupted: the request was cancelled");
    }

    #[test]
    fn only_an_error_after_which_something_may_have_changed_gets_the_place() {
        let lost = Error::may_have_acted("no answer").with_lost_secret(Some("a key is there"));
        let interrupted = Error::Interrupted(Signal::Interrupt, Some(Box::new(lost)));
        assert_eq!(
            interrupted.in_place(" in the shed").message(),
            "interrupted: no answer; the service may already have acted on it in the shed, and then the secret \
             that it made is lost and a key is there"
        );
        let refused = Error::Operational("no".into());
        assert_eq!(refused.in_place(" in the shed").message(), "no");
    }
}
