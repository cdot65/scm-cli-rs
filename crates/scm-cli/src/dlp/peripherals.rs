//! `scm dlp peripherals`.

use clap::builder::PossibleValuesParser;
use clap::{Arg, ArgAction};
use scm_sdk::dlp::DlpClient;
use scm_sdk::dlp::models::api_v2::{
    NetworkSharePeripheralRequest, PeripheralRequest, PrinterPeripheralRequest,
    UsbPeripheralRequest,
};
use serde_json::Value;

use super::{ONE_OF_OTHERS, SEVERAL_OF_OTHERS, page, raw, without_nulls};
use crate::airs::refuse_wrong;
use crate::error::Error;
use crate::resource::{Field, FirstPage, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

const PATH: &str = "/v2/api/peripherals";
const ONE: &str = "peripheral";
const TYPES: &[&str] = &["usb", "printer", "network_share"];

/// What only some types have. The SDK lets the others through without a word.
const OF_TYPES: &[(&str, &[&str])] = &[
    ("vendor_id", &["usb", "printer"]),
    ("product_id", &["usb", "printer"]),
    ("serial_number", &["usb", "printer"]),
    ("model_name", &["usb", "printer"]),
    ("manufacturer_name", &["usb", "printer"]),
    ("printer_type", &["printer"]),
    ("printer_name", &["printer"]),
    ("ip_address", &["printer"]),
    ("server_address", &["network_share"]),
    ("directory_path", &["network_share"]),
];

pub(super) fn peripherals() -> Resource<DlpClient> {
    let resource = Resource::new(
        Names {
            name: "peripherals",
            one: ONE,
            about: "Peripherals",
        },
        Identity::id(IdForm::Hex24, "/id").named("/name"),
        Service::Dlp,
        DlpClient::new,
    )
    .fields([
        Field::choice("type", TYPES, "What the peripheral is")
            .required()
            .in_list(),
        Field::text("description", "What the peripheral is for"),
        Field::text("vendor-id", "The vendor ID of a USB device or a printer").heading("Vendor ID"),
        Field::text("product-id", "The product ID of a USB device or a printer").heading("Product ID"),
        Field::text("serial-number", "The serial number of a USB device or a printer").in_list(),
        Field::text("model-name", "The model of a USB device or a printer")
            .heading("Model")
            .in_list(),
        Field::text("manufacturer-name", "Who made a USB device or a printer").heading("Manufacturer"),
        Field::text(
            "printer-type",
            "The type of a printer, which each needs: `usb` or `network`",
        ),
        Field::text("printer-name", "The share name of a printer"),
        Field::text("ip-address", "The address of a printer in the network")
            .heading("IP address")
            .in_list(),
        Field::text("server-address", "The server of a network share, which each needs").in_list(),
        Field::text("directory-path", "The folder of a network share"),
        // Nobody says whether a change clears them, and it cannot send them.
        Field::read_only("groups").must_stay(),
        Field::read_only("version"),
        Field::read_only("is-parent-managed").heading("Of a parent tenant"),
        Field::read_only("tenant-id").heading("Tenant ID").only_in_json(),
        Field::read_only("audit-metadata").only_in_json(),
    ])
    .help_note("A peripheral is a USB device, a printer or a network share that an endpoint policy can name. The service keeps no vendor or product ID of a printer of the type `network`.")
    .change_help(
        "The groups cannot be changed, and `scm` says so if a change loses them. `replace` takes away what its file \
         leaves out.",
    )
    .update_note(
        "The service takes only a whole peripheral, so `scm` sends back what does not change. `update` cannot take a \
         field away: for another type, use `replace` with a whole definition.",
    )
    .filters([
        Arg::new("type")
            .long("type")
            .value_name("TYPE")
            .value_parser(PossibleValuesParser::new(TYPES))
            .action(ArgAction::Append)
            .help("Only those of this type; can be repeated"),
        Arg::new("with-groups")
            .long("with-groups")
            .action(ArgAction::SetTrue)
            .help("Also ask for the groups of each"),
    ]);
    with_calls(resource)
}

fn with_calls(resource: Resource<DlpClient>) -> Resource<DlpClient> {
    resource
        .answers_with_receipt()
        .id_needs_no_list()
        .only_shows(ONE_OF_OTHERS, SEVERAL_OF_OTHERS, |item| item["is_parent_managed"] == true)
        .list_is_not_enough_to_change()
        .prepare(prepare)
        .export_note("No command can put a peripheral into a group, and `import` cannot either.")
        .list_by_page_checked(FirstPage::Zero, page::SIZE, async |dlp, query, number| {
            let mut filters = Vec::new();
            let types: Vec<String> = query.filter_values("type");
            if !types.is_empty() {
                filters.push(("peripheral-type".into(), types.join(",")));
            }
            if query.filter("with-groups") == Some(true) {
                filters.push(("with-groups".into(), "true".into()));
            }
            raw::list(&dlp, PATH, &query, number, filters).await
        })
        .get_checked(async |dlp, id: String| raw::get(&dlp, PATH, &id).await)
        .create_checked(async |dlp, body: PeripheralRequest| raw::create(&dlp, PATH, body).await)
        .replace_checked(async |dlp, found, body: PeripheralRequest| {
            raw::replace(&dlp, PATH, &found.id, body).await
        })
        .delete(async |dlp, found| dlp.peripherals().delete(&found.id, None).await)
        .delete_help(
            "`scm` cannot tell whether an endpoint policy still uses the peripheral, so check that first.",
        )
        .delete_warning(async |_, _| {
            Ok(Some(
                "which an endpoint policy may still use; scm cannot tell, so check that first".into(),
            ))
        })
}

fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    without_nulls(body);
    let kind = body["type"].as_str().unwrap_or_default().to_owned();
    let schema = match kind.as_str() {
        "usb" => UsbPeripheralRequest::SCHEMA,
        "printer" => PrinterPeripheralRequest::SCHEMA,
        "network_share" => NetworkSharePeripheralRequest::SCHEMA,
        _ => {
            let types = TYPES.join("`, `");
            return Err(Error::Operational(format!(
                "`type` must be one of `{types}`"
            )));
        }
    };
    for (field, types) in OF_TYPES {
        if types.contains(&kind.as_str()) {
            continue;
        }
        // An empty text says no more than null, and may come from the service.
        let given = body.as_object_mut().and_then(|body| body.remove(*field));
        if given.is_some_and(|given| given != "") {
            return Err(Error::Operational(format!(
                "a peripheral of the type `{kind}` has no `{field}`"
            )));
        }
    }
    refuse_wrong(schema, ONE, body)
}
