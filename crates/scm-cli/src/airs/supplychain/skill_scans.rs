//! `scm airs supplychain skill-scans`: scans of skills. Nothing changes or deletes one.

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::airs::model_security::models::data_plane::{
    ArtifactScanCreateRequest, ArtifactScanLookupRequest,
};
use scm_sdk::airs::model_security::{ArtifactScanListOptions, ModelSecurityArtifactScansClient};
use scm_sdk::data::Optional;
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::{Value, json};

use super::skills::{SKILL, fingerprint};
use super::{CHANNELS, HOST, PAGE, WORKSPACE, connect, id_of_filter, known, settings, upload_url};
use crate::airs::{goes_on, refuse_wrong, whole};
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::Error;
use crate::flags;
use crate::output::Output;
use crate::resource::{Field, IdForm, Identity, More, Names, Need, Resource, WITHOUT_THE_FLAG};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;

const ONE: &str = "skill scan";

/// What to do if nobody knows whether `lookup` started a scan.
const LOOK_FIRST: &str = "if it did, there is a scan that may be billed, so look for it with `skill-scans list \
                          --fingerprint` before you start another one";

const STATUSES: [&str; 5] = [
    "CLASSIFYING",
    "ANALYZING",
    "PARTIALLY_COMPLETED",
    "COMPLETED",
    "FAILED",
];

/// What the service takes of a new scan, and of the upload in it.
const TAKEN: [&str; 5] = ["name", "scsg_uuid", "upload", "artifact_type", "channel"];
const TAKEN_OF_UPLOAD: [&str; 3] = ["scan_uuid", "checksum_crc32c", "uri"];

pub(super) const NOT_ALL_REPORTED: &str = "the outcome of the scan is final, but one of the scanners has not reported, so this may not be everything that it \
     finds";

pub(super) fn skill_scans() -> Resource<ModelSecurityArtifactScansClient> {
    Resource::new(
        Names {
            name: "skill-scans",
            one: ONE,
            about: "Scans of skills, which can be billed",
        },
        // Several scans of a skill can share a name, and no list has the parent of a batch.
        Identity::id(IdForm::Uuid, "/uuid"),
        HOST,
        |client| Ok(connect(client)?.artifact_scans()),
    )
    .workspace(Need::Optional, WORKSPACE, |client, _| Ok(client))
    .fields([
        Field::text("scan-name", "What to call the scan").at("/name").heading("Name").required().in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("eval-outcome")
            .heading("Outcome")
            .in_list(),
        Field::read_only("rules-failed")
            .at("/eval_summary/rules_failed")
            .in_list(),
        Field::read_only("rules-passed").at("/eval_summary/rules_passed"),
        Field::read_only("total-rules").at("/eval_summary/total_rules"),
        Field::read_only("override-applied").at("/eval_summary/override_applied"),
        Field::text(
            "group-id",
            "ID of the supply chain group whose rules apply",
        )
        .at("/scsg_uuid")
        .required(),
        Field::read_only("supply-chain-group")
            .at("/scsg_name")
            .in_list(),
        Field::text("upload-id", "The upload ID that `upload-url` showed")
            .at("/upload/scan_uuid")
            .required()
            .only_in_json(),
        Field::text(
            "checksum",
            "The CRC32C of the uploaded archive, as its 4 bytes in base64",
        )
        .at("/upload/checksum_crc32c")
        .required()
        .only_in_json(),
        Field::text(
            "source-uri",
            "Where the archive came from, which is only noted, without a user name, a password or a query, \
             for which `--file` is",
        )
        .at("/upload/uri")
        .only_in_json(),
        Field::choice(
            "channel",
            &CHANNELS,
            "How the scan was started, which is only a label",
        ),
        Field::read_only("uri").heading("Source URI"),
        Field::read_only("source-type"),
        Field::only_in_file("artifact-type"),
        Field::read_only("fingerprint"),
        Field::read_only("error-message"),
        Field::read_only("duration-seconds"),
        Field::read_only("artifact-id").at("/artifact_uuid"),
        Field::read_only("artifact-version-id").at("/artifact_version_uuid"),
        Field::read_only("parent-id")
            .at("/parent_uuid")
            .heading("Batch ID"),
        Field::read_only("batch-total")
            .at("/batch_summary/total")
            .heading("Scans in the batch"),
        Field::read_only("batch-completed")
            .at("/batch_summary/completed")
            .heading("Completed in the batch"),
        Field::read_only("batch-failed")
            .at("/batch_summary/failed")
            .heading("Failed in the batch"),
        Field::read_only("batch-blocked")
            .at("/batch_summary/blocked")
            .heading("Blocked in the batch"),
        Field::read_only("batch-allowed")
            .at("/batch_summary/allowed")
            .heading("Allowed in the batch"),
        Field::read_only("created-at").in_list(),
        Field::read_only("updated-at"),
        Field::read_only("tsg-id").only_in_json(),
    ])
    .address_at("/uri")
    .address_at("/upload/uri")
    .create_note(
        "This scans the archive of a skill that you uploaded with what `upload-url` gave you. Each scan counts \
         toward the daily limit of the tenant for scans of skills and may be billed. `--dry-run` starts none.\n\n\
         The service starts only one scan for each upload. The same upload ID again shows the scan that is \
         there, and it is an error if that has another name, group or channel.\n\n\
         The service scans in the background: `get` shows the status, and an outcome when there is one. A \
         source URI with a user name, a password or a signed query belongs in a file with `name`, `scsg_uuid` \
         and `upload`, which `--file` reads. Those parts are never shown again.",
    )
    .if_lost(
        "create",
        "if it did, there is a scan that may be billed; the same command again, with the same upload ID, shows \
         that scan and starts no second one",
    )
    .parent_note(|scan| {
        if !scan["batch_summary"].is_null() {
            return Some(
                "this is a batch, so what was found belongs to its scans, which `skill-scans list \
                 --parent-id` shows",
            );
        }
        match scan["status"].as_str() {
            Some("COMPLETED") => None,
            Some("PARTIALLY_COMPLETED") => Some(NOT_ALL_REPORTED),
            Some("CLASSIFYING" | "ANALYZING") => {
                Some("the scan has not finished, so this may not be everything that it finds")
            }
            Some("FAILED") => Some("the scan failed, so this may not be everything that is wrong"),
            _ => Some("the scan has no status that scm knows, so this may not be everything"),
        }
    })
    .start_and_end()
    .filters([
        Arg::new("parent-id")
            .long("parent-id")
            .value_name("ID")
            .value_parser(id_of_filter)
            .help(
                "Show only the scans in the batch with this ID; the batch itself is in no list, and `get` with \
                 its ID shows it",
            ),
        Arg::new("status")
            .long("status")
            .value_name("STATUS")
            .value_parser(STATUSES)
            .action(ArgAction::Append)
            .help("Show only scans with this status; can be repeated"),
        Arg::new("fingerprint")
            .long("fingerprint")
            .value_name("SHA256")
            .value_parser(fingerprint)
            .help("Show only scans of the skill with this fingerprint"),
    ])
    .prepare(prepare)
    // The same upload again answers with the scan that is there.
    .plan("create", |body, _| {
        Ok(format!(
            "the {ONE} {}, unless this upload already had one, which is then shown",
            body["name"].as_str().unwrap_or_default()
        ))
    })
    .known_later(&["artifact_type", "scsg_uuid"])
    .list_by_offset(PAGE, async |client, query, offset| {
        let mut page = ArtifactScanListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.parent_uuid = query.filter("parent-id");
        page.statuses =
            Some(query.filter_values::<String>("status")).filter(|all| !all.is_empty());
        page.fingerprint = query.filter("fingerprint");
        [page.start_time, page.end_time] = query.start_and_end();
        let options = without_response_defaults()?;
        let answer = client.list(&page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = if matches!(answer.count_capped, Optional::Value(true)) {
            // The service stopped counting there.
            More::AtLeast(total.map(whole).transpose()?)
        } else {
            goes_on(total, offset, answer.scans.len())?
        };
        Ok((answer.scans, more))
    })
    .get(async |client, id| client.get(&id, Some(&without_response_defaults()?)).await)
    .create(async |client, body: ArtifactScanCreateRequest| {
        client
            .create(&body, Some(&without_response_defaults()?))
            .await
    })
    .hand_written(lookup_command(), lookup)
    .hand_written(upload_url::command(), upload_url::run)
}

/// Refuses what the service or the SDK would, so that a dry run does too, and names the field.
fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    settings::refuse_others(body, &TAKEN, ONE)?;
    let mut of_upload = body["upload"]
        .as_object()
        .into_iter()
        .flat_map(|upload| upload.keys());
    if let Some(field) = of_upload.find(|field| !TAKEN_OF_UPLOAD.contains(&field.as_str())) {
        return Err(Error::Operational(format!(
            "the service does not take the field `upload.{field}` in the {ONE}"
        )));
    }
    if let Some(fields) = body.as_object_mut() {
        let kind = fields.entry("artifact_type").or_insert(Value::Null);
        if kind.is_null() {
            *kind = SKILL.into();
        }
    }
    refuse_wrong(ArtifactScanCreateRequest::SCHEMA, ONE, body)?;
    // The SDK takes any text.
    let checksum = body["upload"]["checksum_crc32c"].as_str();
    if !checksum.is_some_and(is_checksum) {
        return Err(Error::Operational(
            "`upload.checksum_crc32c` must be the 4 bytes of a CRC32C in base64: 6 characters and `==`".into(),
        ));
    }
    Ok(())
}

/// Whether `text` is 4 bytes in base64, as the vendor's documents want the checksum. The last character has only
/// two bits of them.
fn is_checksum(text: &str) -> bool {
    let digits = text.strip_suffix("==").unwrap_or_default();
    digits.len() == 6
        && digits
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+/".contains(&byte))
        && digits.ends_with(['A', 'Q', 'g', 'w'])
}

fn lookup_command() -> Command {
    Command::new("lookup")
        .about("Start a scan of a skill that was scanned before, without its archive")
        .args([
            Arg::new("fingerprint")
                .long("fingerprint")
                .value_name("SHA256")
                .value_parser(fingerprint)
                .required(true)
                .help("The SHA-256 fingerprint of the skill"),
            Arg::new("group-id")
                .long("group-id")
                .value_name("ID")
                .value_parser(id_of_filter)
                .required(true)
                .help("ID of the supply chain group whose rules apply"),
            Arg::new("channel")
                .long("channel")
                .value_name("VALUE")
                .value_parser(CHANNELS)
                .help("How the scan was started, which is only a label"),
            flags::workspace(),
            flags::dry_run(),
        ])
        .after_help(format!(
            "This does more than look: if the service knows the skill, it starts a scan each time, from what it \
             found before and with the rules of this group. The vendor says that such a scan does not count \
             toward the daily limit, but it may be billed. `--dry-run` starts none. To only look, use \
             `skill-scans list --fingerprint`.\n\n\
             If the service does not know the skill, the command fails and starts nothing. Then `scan` takes \
             the archive.\n\n{WITHOUT_THE_FLAG}"
        ))
}

fn lookup(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let output = Output::new(&globals);
    let text = |flag: &str| matches.get_one::<String>(flag).map(String::as_str);
    let (print, group) = (text("fingerprint"), text("group-id"));
    let mut body = json!({"fingerprint": print, "scsg_uuid": group});
    if let Some(channel) = text("channel") {
        body["channel"] = channel.into();
    }
    refuse_wrong(ArtifactScanLookupRequest::SCHEMA, ONE, &body)?;
    let request: ArtifactScanLookupRequest =
        serde_json::from_value(body.clone()).map_err(|_| SdkError::new(ErrorKind::Validation))?;
    let is_dry = matches.get_flag("dry-run");
    let (mut scan, mut place) = (Value::Null, String::new());
    let looked_up = runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let scans = skill_scans();
        let workspace = scans.find_workspace(program, matches, &connection);
        let workspace = workspace
            .await
            .map_err(|error| error.before_the_change("no scan was started"))?;
        place = format!(" in {}", workspace.label);
        if is_dry {
            output.status(&format!(
                "dry run: would start a scan of the skill with the fingerprint {} for the supply chain group \
                 {}{place}, if the service knows that skill; nothing changed",
                print.unwrap_or_default(),
                group.unwrap_or_default()
            ));
            return Ok(());
        }
        let client = connection.client_in_workspace(HOST, &workspace.value)?;
        let options = without_response_defaults()?;
        let answer = connect(client)?.artifact_scans();
        let answer = answer.lookup(&request, Some(&options)).await;
        let answer = answer.map_err(explain)?;
        scan = serde_json::to_value(answer).map_err(|_| SdkError::new(ErrorKind::Decode))?;
        Ok(())
    });
    looked_up.map_err(|error| error.in_place(&place))?;
    if is_dry {
        return Ok(());
    }
    let id = scan["uuid"].as_str().unwrap_or_default();
    if !IdForm::Uuid.fits(id) {
        let error = Error::may_have_acted(&format!("the service sent no ID for the {ONE}"));
        return Err(error.with_advice(LOOK_FIRST).in_place(&place));
    }
    // The service may not have filled in everything yet.
    let is_other = |field: &&str| -> bool {
        let (asked, got) = (body[*field].as_str(), scan[*field].as_str());
        let same = asked
            .zip(got)
            .map(|(asked, got)| asked.eq_ignore_ascii_case(got));
        same == Some(false)
    };
    if let Some(field) = ["fingerprint", "scsg_uuid"].into_iter().find(is_other) {
        return Err(Error::may_have_acted(&format!(
            "the service answered with the {ONE} {id}, whose `{field}` is not what was sent"
        ))
        .in_place(&place));
    }
    output.status(&format!("started the {ONE} {id}{place}"));
    skill_scans().show(program, matches, &scan)
}

/// What a failed lookup means.
fn explain(error: SdkError) -> Error {
    if (error.kind(), error.status()) == (ErrorKind::Http, Some(404)) {
        return Error::Operational(
            "the service knows no skill with this fingerprint for this group, so no scan was started (HTTP 404); \
             `scan` uploads its archive and scans that"
                .into(),
        );
    }
    Error::from(error).with_advice(LOOK_FIRST)
}
