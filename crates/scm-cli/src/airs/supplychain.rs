//! `scm airs supplychain`: scans of AI skills by AgentGuard (DESIGN section 6). The API is not published, and
//! nobody has seen a real answer through `scm`, so what is not known is never shown as good or as complete.

use std::collections::HashSet;

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::airs::agentguard::AgentGuardClient;
use scm_sdk::airs::agentguard::models::{
    AgentGuardPageOptions, AgentGuardScanListOptions, AgentGuardStatsOptions,
};
use scm_sdk::data::{FiniteNumber, Nullable, Optional};
use scm_sdk::{Client, Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::Value;

use super::{id_of_filter, place_of, whole};
use crate::cli::Globals;
use crate::connection::{Connection, under, without_response_defaults};
use crate::error::{Error, explain};
use crate::flags;
use crate::output::{Column, Output};
use crate::resource::{
    Area, Field, IdForm, Identity, More, Names, Resource, hide_in_addresses, hide_suspects,
};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};

/// How many items to ask for at once. The largest page is not known.
const PAGE: u32 = 100;

/// The most bytes in the vulnerabilities of one scan, which come in one answer with the source code. For this size
/// the SDK also takes at most 400,000 JSON values.
const VULNERABILITY_BYTES: usize = 32 * 1024 * 1024;

/// What is no content in a vulnerability. Anything else is, also a field that is not known.
const NO_CONTENT: [&str; 8] = [
    "uuid",
    "tsg_id",
    "created_at",
    "updated_at",
    "scan_uuid",
    "vulnerability_type",
    "attack_chain_count",
    "attack_chain_uuids",
];

pub(super) fn area() -> Area {
    let vulnerabilities = Area::new("vulnerabilities", "What a scan found in a skill");
    Area::new(
        "supplychain",
        "Scans of AI skills; another product than the supply chain groups of `model-security`",
    )
    .resource(scans())
    .areas([vulnerabilities.hand_written(list_command(), list)])
    .resource(rules())
    .resource(stats())
}

/// The client of both planes.
fn connect(client: Client) -> SdkResult<AgentGuardClient> {
    let plane = |path: &str| Ok(under(&client, path)?.endpoint().clone());
    let (data, management) = (plane("/aiag/data")?, plane("/aiag/mgmt")?);
    AgentGuardClient::new(client, data, management)
}

fn scans() -> Resource<AgentGuardClient> {
    Resource::new(
        Names {
            name: "scans",
            one: "scan",
            about: "Scans of AI skills",
        },
        Identity::id(IdForm::Uuid, "/uuid"),
        Service::Apps,
        connect,
    )
    .fields([
        Field::read_only("name").in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("eval-outcome")
            .heading("Outcome")
            .in_list(),
        Field::read_only("vulnerability-count")
            .at("/summary/vulnerability_count")
            .heading("Vulnerabilities")
            .in_list(),
        Field::read_only("is-batch").heading("Batch").in_list(),
        Field::read_only("parent-uuid").heading("Part of").in_list(),
        Field::read_only("created-at").in_list(),
        Field::read_only("updated-at"),
        Field::read_only("tsg-id"),
        Field::read_only("git-url"),
        Field::read_only("artifact-type"),
        Field::read_only("error-message"),
        Field::read_only("summary"),
        Field::read_only("eval-summary"),
        Field::read_only("eval-details"),
        Field::read_only("duration-seconds"),
        Field::read_only("fingerprint"),
        Field::read_only("scanner-version"),
        Field::read_only("child-scan-uuids"),
    ])
    .address_at("/git_url")
    // Nobody says that the service does not take the name from the address.
    .address_or_name_at("/name")
    // `device_metadata` is no field here, so it is hidden like one that nobody knows.
    .hides_unknown_fields()
    .hides_unknown_parts(
        "/summary".into(),
        ["vulnerability_count", "attack_chain_count"],
    )
    .hides_unknown_parts("/eval_summary".into(), ["total_rules", "blocked", "allowed"])
    .hides_unknown_parts(
        "/eval_details".into(),
        ["rule_outcomes", "skill_override_applied"],
    )
    .hides_unknown_parts(
        "/eval_details/rule_outcomes".into(),
        [
            "rule_instance_uuid",
            "rule_name",
            "vulnerability_types",
            "state",
            "outcome",
            "description",
            "remediation",
            "vulnerability_count",
        ],
    )
    .help_note(
        "Only a scan with the status `COMPLETED` and the outcome `ALLOWED` passed. One that failed or has not \
         finished can show few vulnerabilities or none, and says nothing about the skill.\n\n\
         A batch is listed with the scans that are its parts, so a sum over all of them counts twice. A batch has \
         `is_batch` and `child_scan_uuids`, and a part has the ID of its batch in `parent_uuid`.\n\n\
         `device_metadata` can say whose device it was, so it is always shown as `[redacted]`. So are \
         `batch_summary`, `unknown_findings` and every field that scm does not know, and a user name or a token in \
         `git_url` or in another address in `name` or `error_message`.\n\n\
         Scans of skills by AI model security are in `model-security artifact-scans`.",
    )
    .start_and_end()
    .without_get()
    .list_by_offset_checked(PAGE, async |client, query, offset| {
        let mut page = AgentGuardScanListOptions::builder()
            .skip(Optional::Value(offset.into()))
            .limit(Optional::Value(query.size.into()));
        let [start, end] = query.start_and_end();
        if let Some(start) = start {
            page = page.start_time(Optional::Value(start));
        }
        if let Some(end) = end {
            page = page.end_time(Optional::Value(end));
        }
        let options = without_response_defaults()?;
        let answer = client.list_scans(&page.build()?, Some(&options)).await;
        let mut answer = answer.map_err(explained)?;
        for scan in &mut answer.scans {
            // Git repeats the address in its errors.
            if let Nullable::Value(message) = &mut scan.error_message {
                *message = hide_in_addresses(message);
            }
        }
        let more = until_empty(answer.pagination.total_items, offset, answer.scans.len())?;
        Ok::<_, Error>((answer.scans, more))
    })
}

fn rules() -> Resource<AgentGuardClient> {
    Resource::new(
        Names {
            name: "rules",
            one: "rule",
            about: "The catalog of rules for skills",
        },
        Identity::id(IdForm::Uuid, "/uuid"),
        Service::Apps,
        connect,
    )
    .fields([
        Field::read_only("name").in_list(),
        Field::read_only("vulnerability-types").in_list(),
        Field::read_only("default-state").in_list(),
        Field::read_only("description"),
        Field::read_only("remediation"),
    ])
    .help_note(
        "The state is the default of the catalog. It does not say what applies in this tenant. The rules of AI \
         model security are in `model-security rules`.",
    )
    .without_get()
    .list_by_offset_checked(PAGE, async |client, query, offset| {
        let page = AgentGuardPageOptions::builder()
            .skip(Optional::Value(offset.into()))
            .limit(Optional::Value(query.size.into()))
            .build()?;
        let options = without_response_defaults()?;
        let answer = client.list_rules(&page, Some(&options)).await;
        let answer = answer.map_err(explained)?;
        let more = until_empty(answer.pagination.total_items, offset, answer.rules.len())?;
        Ok::<_, Error>((answer.rules, more))
    })
}

fn stats() -> Resource<AgentGuardClient, ()> {
    Resource::singleton(
        Names {
            name: "stats",
            one: "statistics",
            about: "Numbers of the last 30 days",
        },
        Service::Apps,
        connect,
    )
    .fields([
        Field::read_only("skills-scanned")
            .at("/unique_skills_scanned/count")
            .heading("Different skills scanned"),
        Field::read_only("skills-change")
            .at("/unique_skills_scanned/percent_change")
            .heading("Change of skills (%)"),
        Field::read_only("vulnerabilities")
            .at("/total_vulnerabilities_found/count")
            .heading("Vulnerabilities found"),
        Field::read_only("vulnerabilities-change")
            .at("/total_vulnerabilities_found/percent_change")
            .heading("Change of vulnerabilities (%)"),
        Field::read_only("top-type")
            .at("/top_vulnerability/vulnerability_type")
            .heading("Most frequent type"),
        Field::read_only("top-count")
            .at("/top_vulnerability/finding_count")
            .heading("Vulnerabilities of that type"),
    ])
    .help_note(
        "The service counts over the last 30 days, and has no other window. A `-` in a table, or null in JSON, \
         means that the service does not give the number. That is not 0.",
    )
    .get_checked(async |client, ()| {
        let options = without_response_defaults()?;
        let window = AgentGuardStatsOptions::builder().build()?;
        let answer = client.get_scan_stats(&window, Some(&options)).await;
        answer.map_err(|error| explained(error).into())
    })
}

/// Whether a list goes on after a page. The total of the rules is only the number of rules on the page, and that
/// of the scans may be too. So one that is not larger than what came so far does not end the list.
fn until_empty(total: FiniteNumber, offset: u64, received: usize) -> SdkResult<More> {
    let total = whole(total)?;
    let is_larger = total > offset.saturating_add(received as u64);
    Ok(if is_larger {
        More::Total(total)
    } else {
        More::Unknown
    })
}

/// Says what helps with the two errors that are likely here.
fn explained(error: SdkError) -> Error {
    if (error.kind(), error.status()) == (ErrorKind::Http, Some(403)) {
        return Error::Operational(format!(
            "{}; the service account may have no role for scans of AI skills (AgentGuard), or the tenant may not \
             have this product",
            explain(&error)
        ));
    }
    if error.kind() != ErrorKind::Decode {
        return error.into();
    }
    let place = place_of(&error);
    let place = place.map_or(String::new(), |place| {
        format!(": `{place}` is missing or not what scm expects")
    });
    Error::Operational(format!(
        "{}{place}; so nothing is shown, which does not mean that there is nothing",
        explain(&error)
    ))
}

fn list_command() -> Command {
    Command::new("list")
        .visible_alias("ls")
        .about("List what a scan found in a skill")
        .args([
            Arg::new("scan-id")
                .long("scan-id")
                .value_name("ID")
                .value_parser(id_of_filter)
                .required(true)
                .help("ID of the scan"),
            Arg::new("include-content")
                .long("include-content")
                .action(ArgAction::SetTrue)
                .help("Show source code, file paths and descriptions too, which may be private"),
            flags::limit(),
            flags::all().conflicts_with("limit"),
        ])
        .after_help(
            "Without `--include-content`, source code, suggested fixes, file paths, titles, descriptions and every \
             field that scm does not know are left out. With it, a table has only the title and the file, and \
             `--output json` has everything.\n\n\
             The service does not say how severe a vulnerability is. The exit code is 0 also if there are \
             vulnerabilities.\n\n\
             scm looks for the scan in the list of all scans first, to say whether it exists and has finished. The \
             service sends all vulnerabilities of a scan at once. If they are more than 32 MiB, or have more than \
             about 400,000 values, the command fails and shows nothing. If they are fewer than the scan counts, a \
             message says that some may be missing.",
        )
}

fn list(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let output = Output::new(&globals);
    let typed = matches.get_one::<String>("scan-id");
    let typed = typed.map(String::as_str).unwrap_or_default();
    let mut found = Vec::new();
    let scans = scans();
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let scan = scans.find(program, matches, &connection, None, typed);
        let scan = scan.await.map_err(|error| match error {
            Error::Operational(why) => Error::Operational(format!("`--scan-id`: {why}")),
            other => other,
        })?;
        for note in notes(&scan) {
            output.status(note);
        }
        found = vulnerabilities(&connection, typed, &scan).await?;
        if let Some(note) = missing(&scan, found.len()) {
            output.status(&note);
        }
        Ok(())
    })?;

    let total = found.len();
    if !matches.get_flag("all") {
        let limit = matches.get_one::<u64>("limit").copied();
        let limit = limit.and_then(|limit| usize::try_from(limit).ok());
        found.truncate(limit.unwrap_or(usize::MAX));
    }
    let shows_content = matches.get_flag("include-content");
    let mut is_left_out = false;
    for item in &mut found {
        *item = hide_suspects(item);
        if let Some(fields) = item.as_object_mut().filter(|_| !shows_content) {
            let all = fields.len();
            fields.retain(|name, _| NO_CONTENT.contains(&name.as_str()));
            is_left_out |= fields.len() < all;
        }
    }
    let mut columns = vec![
        Column::new("ID", "/uuid"),
        Column::new("Type", "/vulnerability_type"),
        Column::new("Attack chains", "/attack_chain_count"),
        Column::new("Created at", "/created_at"),
    ];
    if shows_content {
        columns.push(Column::new("Title", "/title"));
        columns.push(Column::new("File", "/file_path"));
    }
    output.list(&columns, &found)?;
    if found.len() < total {
        output.status(&format!(
            "showing {} vulnerabilities of {total} that the service sent; `--all` shows all of them",
            found.len()
        ));
    }
    if is_left_out {
        output.status(
            "source code, file paths, descriptions and unknown fields are left out, because they may be private; \
             `--include-content` shows them",
        );
    }
    Ok(())
}

/// Every vulnerability of `scan`, whose ID is `id`.
async fn vulnerabilities(
    connection: &Connection,
    id: &str,
    scan: &Value,
) -> Result<Vec<Value>, Error> {
    let client = connection.client_for_answers_of(Service::Apps, VULNERABILITY_BYTES)?;
    let options = without_response_defaults()?;
    let client = connect(client)?;
    let answer = client.list_scan_vulnerabilities(id, Some(&options)).await;
    let answer = answer.map_err(|error| match error.kind() {
        ErrorKind::Limit => Error::Operational(
            "the vulnerabilities of this scan are more than scm takes, which is 32 MiB or about 400,000 values, so \
             nothing is shown"
                .into(),
        ),
        _ => explained(error),
    })?;
    let total = whole(answer.pagination.total_items)?;

    let parts = scan["child_scan_uuids"].as_array().into_iter().flatten();
    let own: Vec<&str> = parts.filter_map(Value::as_str).chain([id]).collect();
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for item in answer.vulnerabilities {
        if !own
            .iter()
            .any(|own| own.eq_ignore_ascii_case(&item.scan_uuid))
        {
            return Err(Error::Operational(
                "the service answered with a vulnerability of another scan, so nothing is shown"
                    .into(),
            ));
        }
        if seen.insert(item.uuid.clone()) {
            let item = serde_json::to_value(item);
            found.push(item.map_err(|_| SdkError::new(ErrorKind::Decode))?);
        }
    }
    if (found.len() as u64) < total {
        return Err(Error::Operational(format!(
            "the service sent fewer different vulnerabilities than it announced ({} of {total}), so nothing is \
             shown; try again",
            found.len()
        )));
    }
    Ok(found)
}

/// What to say if the service sent only `came` vulnerabilities and that may not be all. The total of the answer may be
/// only that of a page, and the call has no way to ask for another one.
fn missing(scan: &Value, came: usize) -> Option<String> {
    let count = scan.pointer("/summary/vulnerability_count");
    match count.and_then(Value::as_u64) {
        Some(count) if count > came as u64 => Some(format!(
            "the scan counts {count} vulnerabilities, but the service sent {came}, so some may be missing"
        )),
        // The other notes already say that this may not be everything.
        None if notes(scan).next().is_none() => Some(
            "it is not known how many vulnerabilities the scan has, so some may be missing".into(),
        ),
        _ => None,
    }
}

/// What to know of a scan before its vulnerabilities are listed. Few or none may not mean that the skill is good.
fn notes(scan: &Value) -> impl Iterator<Item = &'static str> {
    let word = |name: &str| scan[name].as_str();
    let state = match (word("status"), word("eval_outcome")) {
        (Some("FAILED"), _) | (_, Some("ERROR")) => {
            Some("the scan failed, so this may not be everything that is wrong")
        }
        (Some("RUNNING" | "PENDING"), _) | (_, Some("PENDING")) => {
            Some("the scan has not finished, so this may not be everything that it finds")
        }
        (Some("COMPLETED"), Some("ALLOWED" | "BLOCKED")) => None,
        _ => Some("it is not known whether the scan has finished, so this may not be everything"),
    };
    let batch = "the scan is a batch, and what was found may be listed only with the scans that are its parts, \
                 which have its ID in `parent_uuid`";
    let batch = (scan["is_batch"] == true).then_some(batch);
    state.into_iter().chain(batch)
}
