//! `scm browser export-terraform`: what the service writes for the import of a tenant into Terraform.

use std::path::PathBuf;

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::RawRequest;
use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::json;

use super::choice;
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::output::{self, Format, Output};
use crate::resource::Target;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};
use crate::{flags, redact, runtime, terminal};

const PATH: &str = "/seb-api/v1/configuration-management/export-to-terraform";

/// The vendor's own limit is 10 MB.
const LARGEST: usize = 32 << 20;

const TYPES: &[&str] = &[
    "pb_access_and_data_rule",
    "pb_access_and_data_section",
    "pb_customization_rule",
    "pb_customization_section",
    "pb_security_rule",
    "pb_security_section",
    "pb_sign_in_rule",
    "pb_sign_in_section",
    "pb_policy_positions",
    "pb_user_group",
    "pb_device_group",
    "pb_custom_application",
];

pub(super) fn command() -> Command {
    Command::new("export-terraform")
        .about("Write the configuration as import blocks for Terraform")
        .args([
            choice(
                "resource-type",
                TYPES,
                "Write only the blocks of this type; every type unless given",
            ),
            Arg::new("without-baseline-rules")
                .long("without-baseline-rules")
                .action(ArgAction::SetTrue)
                .help("Leave out the default rule of each policy"),
            flags::to_file(),
            flags::force(),
        ])
        .after_help(
            "The text has one `import` block for each item, with its ID and nothing of what is in the item. So it is no \
             backup. Save it as `import.tf`, and `terraform plan -generate-config-out=generated.tf` then asks the \
             service for the rest.\n\nIt is about the draft, so it can have what nobody has published yet.\n\nWith \
             `--output json`, the text is in the field `terraform`.",
        )
}

pub(super) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let to = matches.get_one::<PathBuf>("to-file");
    let target = Target::new(to.map(PathBuf::as_path), matches.get_flag("force"))?;
    let mut query = Vec::new();
    if let Some(kind) = matches.get_one::<String>("resource-type") {
        query.push(("resourceType".into(), kind.clone()));
    }
    if matches.get_flag("without-baseline-rules") {
        query.push(("includeBaselineRules".into(), "false".into()));
    }
    let tenant = Tenant::for_command(program, &globals)?;
    let mut text = String::new();
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let client = connection.client_for_answers_of(Service::Sase, LARGEST)?;
        let browser = PrismaBrowserClient::new(client)?;
        let request = RawRequest::read(PATH).query(query);
        let answer = browser.client().send_text(request, None).await;
        text = answer.map_err(|error| {
            let is_too_large = error.service_code() == Some("RESPONSE_TOO_LARGE");
            match Error::from(error) {
                Error::Operational(why) if is_too_large => Error::Operational(format!(
                    "{why}; the whole text is too large for the service, so ask for one type at a time with \
                     `--resource-type`"
                )),
                error => error,
            }
        })?;
        Ok(())
    })?;
    if text.trim().is_empty() {
        return Err(Error::Operational(
            "the service answered with an empty text, so nothing was written; `list` of the resource shows whether \
             there is anything"
                .into(),
        ));
    }
    let is_shown = matches!(target, Target::StandardOutput);
    target.write_text(&match globals.format {
        Format::Json => output::json(&json!({"terraform": text})),
        _ if is_shown => terminal::escape_lines(&redact::text(&text)),
        _ => redact::text(&text),
    })?;
    if !is_shown {
        Output::new(&globals).status("the file has the import blocks, with IDs of the draft");
    }
    Ok(())
}
