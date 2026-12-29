use scm_sdk::strata::network::InterfaceManagementProfileClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, only_names_tried, reading_calls};
use crate::shared::sent::Sent;
use crate::tenant::Service;

const PERMITTED: &str = "permitted_ip";

/// From the vendor's specification, whose names the service has. Those of the SDK (scm-sdk-rs 0.13.1) have hyphens.
const SENT: Sent = Sent {
    fields: &[
        "device",
        "http",
        "https",
        "telnet",
        "ssh",
        "ping",
        "http_ocsp",
        "response_pages",
        "userid_service",
        "userid_syslog_listener_ssl",
        "userid_syslog_listener_udp",
        PERMITTED,
    ],
    inside: &[(PERMITTED, &["name"])],
    wrong: &[
        ("http-ocsp", Some("http_ocsp")),
        ("response-pages", Some("response_pages")),
        ("userid-service", Some("userid_service")),
        (
            "userid-syslog-listener-ssl",
            Some("userid_syslog_listener_ssl"),
        ),
        (
            "userid-syslog-listener-udp",
            Some("userid_syslog_listener_udp"),
        ),
        ("permitted-ip", Some(PERMITTED)),
        // Only the SDK has it, and nobody has tried it.
        ("snmp", None),
    ],
};

/// For each command that sends something.
macro_rules! names {
    () => {
        "The addresses that may use the services come only from a file, such as \
         `permitted_ip: [{name: 192.0.2.0/24}]`. Without them, the profile limits nobody. Any field that scm does not \
         know is an error, because the service could ignore it without an error."
    };
}

pub(super) fn interface_management_profiles() -> Resource<InterfaceManagementProfileClient> {
    let resource = Resource::new(
        Names {
            name: "interface-management-profiles",
            one: "interface management profile",
            about: "Which services a firewall offers on an interface, and to whom",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        InterfaceManagementProfileClient::new,
    )
    .fields([
        Field::boolean("https", "Whether it offers HTTPS")
            .heading("HTTPS")
            .in_list(),
        Field::boolean("ssh", "Whether it offers SSH")
            .heading("SSH")
            .in_list(),
        Field::boolean("ping", "Whether it answers to ping").in_list(),
        Field::boolean("http", "Whether it offers HTTP, which is not encrypted")
            .heading("HTTP")
            .in_list(),
        Field::boolean("telnet", "Whether it offers Telnet, which is not encrypted").in_list(),
        // Only the SDK has it, and `SENT` refuses it. A read-only field would be taken out of a file without a word.
        Field::only_in_file("snmp").heading("SNMP").only_if_there(),
        Field::boolean("http-ocsp", "Whether it offers OCSP over HTTP").heading("HTTP OCSP"),
        Field::boolean("response-pages", "Whether it shows response pages"),
        Field::boolean("userid-service", "Whether it offers the User-ID service")
            .heading("User-ID service"),
        Field::boolean(
            "userid-syslog-listener-ssl",
            "Whether it listens for the syslog messages of User-ID over SSL",
        )
        .heading("User-ID syslog listener (SSL)"),
        Field::boolean(
            "userid-syslog-listener-udp",
            "Whether it listens for the syslog messages of User-ID over UDP",
        )
        .heading("User-ID syslog listener (UDP)"),
        Field::only_in_file("permitted-ip").heading("Permitted addresses"),
    ])
    .untyped("/http_ocsp")
    .untyped("/response_pages")
    .untyped("/userid_service")
    .untyped("/userid_syslog_listener_ssl")
    .untyped("/userid_syslog_listener_udp")
    .untyped("/permitted_ip")
    .settle(|before, after, _| SENT.refuse_change(before, after))
    .prepare(|body, _| {
        SENT.refuse_others(body)?;
        refuse_texts(body)
    })
    .difference_note(|before, after| {
        super::what_is_taken_out(before, after, &[], &["/permitted_ip"])
    })
    .help_note(only_names_tried!())
    .create_note(names!())
    .change_help(concat!(
        names!(),
        " A profile that has such a field already cannot be changed. An interface may no longer answer to HTTPS, SSH or \
         ping after a change, which can be the way to the firewall itself."
    ))
    .delete_help(
        "scm does not check which interfaces still name it. An interface without its profile may no longer answer to \
         HTTPS, SSH or ping, which can be the way to the firewall itself.",
    );
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
        .delete_warning(async |_, found| Ok(SENT.cannot_make_again(&found.item)))
}

/// The SDK has a list of texts, which the service refuses. Nobody knows what it does with another form, and without an
/// address the profile limits nobody.
fn refuse_texts(body: &Value) -> Result<(), Error> {
    let has_name = |entry: &Value| {
        entry["name"]
            .as_str()
            .is_some_and(|name| !name.trim().is_empty())
    };
    let is_right = match &body[PERMITTED] {
        Value::Null => true,
        Value::Array(entries) => entries.iter().all(has_name),
        _ => false,
    };
    if is_right {
        return Ok(());
    }
    Err(Error::Operational(
        "`permitted_ip` needs a list of objects with a `name`, such as `[{\"name\": \"192.0.2.0/24\"}]`"
            .into(),
    ))
}
