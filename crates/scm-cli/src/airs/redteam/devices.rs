//! `scm airs redteam devices`: the devices of an instance. The service has no call that shows one, and answers a change
//! for each device apart, also with a good HTTP status.

use std::collections::HashSet;
use std::path::PathBuf;

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgMatches, Command};
use scm_sdk::Client;
use scm_sdk::airs::red_team::RedTeamInstancesClient;
use scm_sdk::airs::red_team::models::{DeviceRequest, DeviceResponse, DeviceStatus};
use serde_json::{Value, json};

use super::instances::instances;
use super::{HOST, connect};
use crate::airs::refuse_wrong;
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::prompt::confirm;
use crate::resource::{
    Area, IdForm, Identity, Names, Resource, WhenUnchanged, has_mask, hide_in_addresses,
    read_definition, read_definitions,
};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;

/// What the service takes of a device.
const TAKEN: [&str; 9] = [
    SERIAL,
    "model",
    "sku",
    "device_type",
    "device_name",
    "tsg_id",
    "support_account_id",
    "asset_type",
    "licenses",
];
const SERIAL: &str = "serial_number";
/// Of a licence, besides what may be a secret.
const HARMLESS: [&str; 5] = [
    "expirationDate",
    "partNumber",
    "registrationDate",
    "serialNumber",
    "subtypeName",
];
const MAYBE_SECRET: [&str; 2] = ["authorizationCode", "licensePanDbIdentification"];

const DEVICE: [Column; 6] = [
    Column::new("Serial number", "/serial_number"),
    Column::new("Device name", "/device_name"),
    Column::new("Model", "/model"),
    Column::new("SKU", "/sku"),
    Column::new("Device type", "/device_type"),
    Column::new("Licenses", "/licenses"),
];

const REPORT: [Column; 4] = [
    Column::new("Serial number", "/serial_number"),
    Column::new("Result", "/result"),
    Column::new("Status", "/status"),
    Column::new("Detail", "/detail"),
];

const NO_LOOK: &str =
    "the service has no call that shows a device, so scm cannot look what is there now";

const CANNOT_SHOW: &str = "The service has no call that shows a device, so scm cannot say what an instance has. It \
     answers for each device apart. The exit code is 1 unless it says for each one that it is done.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Create,
    Update,
    Delete,
}

impl Change {
    fn verb(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }

    /// The only status of the service that means that it is done, in lower case, and what the report says then.
    fn done(self) -> &'static str {
        match self {
            Self::Create => "created",
            Self::Update => "updated",
            Self::Delete => "deleted",
        }
    }
}

pub(super) fn area() -> Area {
    let to_instance = || {
        Arg::new("instance-id")
            .long("instance-id")
            .value_name("ID")
            .required(true)
            .value_parser(NonEmptyStringValueParser::new())
            .help("ID of the instance that has the devices, which is its tenant ID")
    };
    let file = || flags::file().required(true);
    Area::new("devices", "Devices of an instance of AI Red Teaming")
        .hand_written(
            Command::new("create")
                .about("Create devices from a file")
                .args([
                    to_instance(),
                    file(),
                    flags::dry_run(),
                ])
                .after_help(format!(
                    "The file is YAML or JSON with one device or a list of them. Each needs a \
                     `serial_number`, as text. {CANNOT_SHOW}"
                )),
            |program, matches| run(Change::Create, program, matches),
        )
        .hand_written(
            Command::new("update")
                .about("Update one device from a file")
                .args([
                    flags::item(),
                    to_instance(),
                    file(),
                    flags::dry_run(),
                ])
                .after_help(format!(
                    "The item is the serial number of the device. The file is YAML or JSON with the \
                     fields to change, and the service gets only what is in it. It is not known what it \
                     does with a field that is left out, or with a list of licenses that is shorter than \
                     before. {CANNOT_SHOW}"
                )),
            |program, matches| run(Change::Update, program, matches),
        )
        .hand_written(
            Command::new("delete")
                .about("Delete one device")
                .visible_alias("rm")
                .args([flags::item(), to_instance(), flags::force(), flags::dry_run()])
                .after_help(format!(
                    "The item is the serial number of the device. {CANNOT_SHOW}"
                )),
            |program, matches| run(Change::Delete, program, matches),
        )
}

fn run(change: Change, program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let tenant = Tenant::for_command(program, &globals)?;
    let devices = given(change, program, matches)?;
    let typed = matches.get_one::<String>("instance-id").map(String::as_str);
    let mut body = Value::Null;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let typed = typed.unwrap_or_default();
        let of = instances();
        let instance = of.find(program, matches, &connection, None, typed);
        let instance = instance.await.map_err(|error| match error {
            Error::Operational(why) => Error::Operational(format!("`--instance-id`: {why}")),
            other => other,
        })?;
        body = request(&instance, &devices)?;
        Ok(())
    })?;
    let id = body["instance"]["tenant_id"].as_str().unwrap_or_default();
    let what = match devices.as_slice() {
        [device] => format!("the device {}", serial_of(device)),
        _ => format!("{} devices", devices.len()),
    };
    let what = format!("{what} of the instance {id}");
    let hidden: Vec<Value> = devices
        .iter()
        .map(|device| described().hide(program, matches, device))
        .collect();
    if matches.get_flag("dry-run") {
        let verb = change.verb();
        if change == Change::Delete {
            output.status(&format!(
                "dry run: would {verb} {what}; nothing changed; {NO_LOOK}"
            ));
            return Ok(());
        }
        output.status(&format!("dry run: would {verb} {what}; nothing changed"));
        return output.list(&DEVICE, &hidden);
    }
    if change == Change::Delete {
        let question = format!(
            "Delete {what}, although the service has no call that shows a device, so that nobody can see \
             whether it is there and what goes with it?"
        );
        confirm(&question, matches.get_flag("force"))?;
    }
    let mut answer = None;
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(HOST)?;
        let sent = send(change, &connect(client)?.instances(), id, &body, &devices).await;
        answer = Some(sent.map_err(|error| error.with_advice(NO_LOOK))?);
        Ok(())
    })?;
    let serials: Vec<&str> = devices.iter().map(serial_of).collect();
    let rows = answer.map(|answer| report(change, &serials, &answer));
    let rows = rows.unwrap_or_default();
    output.list(&REPORT, &rows)?;
    finish(change, serials.len(), &rows, &output)
}

/// The devices that the command is about, checked as far as that goes without the service.
fn given(change: Change, program: Program, matches: &ArgMatches) -> Result<Vec<Value>, Error> {
    let wrong = |what: String| Err(Error::Operational(what));
    let typed = matches.try_get_one::<String>("item").ok().flatten();
    if typed.is_some_and(|typed| !is_serial(typed)) {
        return wrong(format!("the serial number {SERIAL_RULE}"));
    }
    let path = matches.try_get_one::<PathBuf>("file").ok().flatten();
    let mut devices = match (change, path) {
        (Change::Create, Some(path)) => read_definitions(path)?,
        (Change::Update, Some(path)) => vec![read_definition(path)?],
        _ => vec![json!({})],
    };
    for device in &devices {
        // From here on, no output has a secret of it.
        described().learn_given(program, matches, device)?;
    }
    if devices.is_empty() {
        return wrong("there are no devices in the file".into());
    }
    if let (Some(typed), [device]) = (typed, devices.as_mut_slice()) {
        let is_other = |own: &Value| !own.is_null() && own.as_str() != Some(typed);
        if device.get(SERIAL).is_some_and(is_other) {
            return wrong(format!(
                "the file has another device: its `{SERIAL}` is not the one given"
            ));
        }
        device[SERIAL] = typed.as_str().into();
        if change == Change::Update && device.as_object().is_none_or(|fields| fields.len() < 2) {
            return wrong("there is nothing to change in the file".into());
        }
    }
    let mut serials = HashSet::new();
    for device in &devices {
        if !device[SERIAL].as_str().is_some_and(is_serial) {
            return wrong(format!(
                "`{SERIAL}` is required as text for each device, and {SERIAL_RULE}"
            ));
        }
        if !serials.insert(serial_of(device)) {
            return wrong(format!(
                "the file has the device {} twice",
                serial_of(device)
            ));
        }
        let licenses = device["licenses"].as_array().into_iter().flatten();
        let mut unknown = licenses
            .flat_map(|license| license.as_object().into_iter().flatten())
            .filter(|(field, _)| {
                !HARMLESS.contains(&field.as_str()) && !MAYBE_SECRET.contains(&field.as_str())
            })
            .map(|(field, _)| format!("licenses.{field}"));
        let mut own = device.as_object().into_iter().flatten();
        let own = own.find(|(field, _)| !TAKEN.contains(&field.as_str()));
        if let Some(field) = own
            .map(|(field, _)| field.clone())
            .or_else(|| unknown.next())
        {
            return wrong(format!(
                "the service does not know the field `{field}` of a device"
            ));
        }
        if is_masked(device) {
            return wrong(
                "a value of a device has a mask, as scm or a service shows it in place of a secret; put in the \
                 secret, or remove the field"
                    .into(),
            );
        }
    }
    let one = json!({"app_id": "a", "region": "a", "tenant_id": "a", "tsg_id": "a"});
    refuse_wrong(
        DeviceRequest::SCHEMA,
        "file",
        &json!({"instance": one, "devices": devices}),
    )?;
    Ok(devices)
}

const SERIAL_RULE: &str =
    "must have only visible ASCII characters and no comma, which would make it two";

/// The service takes several, with commas between them.
fn is_serial(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_graphic() && c != ',')
}

fn serial_of(device: &Value) -> &str {
    device[SERIAL].as_str().unwrap_or_default()
}

fn is_masked(value: &Value) -> bool {
    match value {
        Value::String(text) => has_mask(text),
        Value::Array(list) => list.iter().any(is_masked),
        Value::Object(fields) => fields.values().any(is_masked),
        _ => false,
    }
}

/// The body for `devices` of `instance`, as the service returned it.
fn request(instance: &Value, devices: &[Value]) -> Result<Value, Error> {
    let tsg_id = &instance["tsg_id"];
    let mut others = devices.iter().filter_map(|device| device.get("tsg_id"));
    if others.any(|other| other != tsg_id) {
        return Err(Error::Operational(
            "a device in the file belongs to another tenant: its `tsg_id` is not that of the instance".into(),
        ));
    }
    let body = json!({
        "instance": {
            "app_id": instance["app_id"], "region": instance["region"],
            "tenant_id": instance["tenant_id"], "tsg_id": tsg_id,
        },
        "devices": devices,
    });
    refuse_wrong(DeviceRequest::SCHEMA, "instance", &body)?;
    Ok(body)
}

async fn send(
    change: Change,
    client: &RedTeamInstancesClient,
    id: &str,
    body: &Value,
    devices: &[Value],
) -> Result<DeviceResponse, Error> {
    let options = without_response_defaults()?;
    let options = Some(&options);
    if change == Change::Delete {
        let serial = devices.first().map_or("", serial_of);
        return Ok(client.delete_devices(id, serial, options).await?);
    }
    let body = serde_json::from_value(body.clone())
        .map_err(|_| Error::Operational("the devices are not what the service takes".into()))?;
    Ok(match change {
        Change::Create => client.create_devices(id, &body, options).await?,
        _ => client.update_devices(id, &body, options).await?,
    })
}

/// A row for each device that was sent, and then one for each that the service added. Only the one status that is known
/// to mean success is one.
fn report(change: Change, serials: &[&str], answer: &DeviceResponse) -> Vec<Value> {
    let done = change.done();
    let is_done = |status: &str| status.eq_ignore_ascii_case(done);
    let entries = || answer.devices.as_ref().into_option().into_iter().flatten();
    let whole = answer
        .status
        .as_ref()
        .into_option()
        .filter(|status| !is_done(status));
    let error_of = |entry: &DeviceStatus| {
        let error = entry
            .error
            .as_ref()
            .into_option()
            .filter(|error| !error.trim().is_empty());
        error.map(|error| hide_in_addresses(error))
    };
    let row = |serial: Option<&str>, result: &str, status: Option<&str>, detail: Option<String>| json!({"serial_number": serial, "result": result, "status": status, "detail": detail});
    let mut rows = Vec::new();
    for serial in serials {
        let own = entries().filter(|entry| {
            entry
                .serial_number
                .as_ref()
                .into_option()
                .map(String::as_str)
                == Some(*serial)
        });
        let own: Vec<&DeviceStatus> = own.collect();
        let not_known = |why: &str| {
            let status = own.first().map(|entry| entry.status.as_str());
            row(Some(serial), "not known", status, Some(why.into()))
        };
        rows.push(match own.as_slice() {
            [] => not_known("the service did not mention it"),
            [entry] => match (is_done(&entry.status), error_of(entry), whole) {
                (true, None, None) => row(Some(serial), done, Some(&entry.status), None),
                (true, None, Some(whole)) => {
                    not_known(&format!("the answer as a whole has the status {whole}"))
                }
                (true, Some(error), _) => not_known(&format!(
                    "the service says that it is done, and an error: {error}"
                )),
                (false, Some(error), _) => {
                    row(Some(serial), "failed", Some(&entry.status), Some(error))
                }
                (false, None, _) => not_known("scm does not know this status"),
            },
            _ => not_known("the service answered for it more than once"),
        });
    }
    for entry in entries() {
        let serial = entry
            .serial_number
            .as_ref()
            .into_option()
            .map(String::as_str);
        if serial.is_none_or(|serial| !serials.contains(&serial)) {
            let detail = error_of(entry);
            rows.push(row(serial, "not asked for", Some(&entry.status), detail));
        }
    }
    rows
}

/// Says what came of it, which is an error unless every device is done.
fn finish(change: Change, sent: usize, rows: &[Value], output: &Output) -> Result<(), Error> {
    let done = change.done();
    let count = |result: &str| rows.iter().filter(|row| row["result"] == result).count();
    let noun = if sent == 1 { "device" } else { "devices" };
    if count(done) == rows.len() && rows.len() == sent {
        output.status(&format!("{done} {sent} {noun}"));
        return Ok(());
    }
    let problem = format!(
        "the service says for {} of {sent} {noun} that it is {done}, and the report has the rest",
        count(done)
    );
    Err(if count("failed") + count(done) == rows.len() {
        Error::Operational(format!("{problem}; {NO_LOOK}"))
    } else {
        Error::may_have_acted(&problem).with_advice(NO_LOOK)
    })
}

/// Where a device has a secret. It is no command, because nothing can find a device.
fn described() -> Resource<Client> {
    Resource::new(
        Names {
            name: "devices",
            one: "device",
            about: "Devices",
        },
        Identity::id(IdForm::Any, "/serial_number"),
        HOST,
        Ok::<Client, _>,
    )
    .secret_at("/licenses/*/authorizationCode", WhenUnchanged::SendBack)
    .secret_at(
        "/licenses/*/licensePanDbIdentification",
        WhenUnchanged::SendBack,
    )
    .secret_unless("/licenses/*/*", WhenUnchanged::SendBack, |_, name| {
        HARMLESS.contains(&name)
    })
}
