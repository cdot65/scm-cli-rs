use scm_sdk::strata::network::InterfaceManagementProfileClient;

use crate::firewalls::held_back::held_back_calls;
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

pub(super) fn interface_management_profiles() -> Resource<InterfaceManagementProfileClient> {
    // The first place is that of the vendor, and the second that of the SDK.
    let either = |name, pointer, heading| Field::read_only(name).or_at(pointer).heading(heading);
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
        Field::read_only("https").heading("HTTPS").in_list(),
        Field::read_only("ssh").heading("SSH").in_list(),
        Field::read_only("ping").in_list(),
        Field::read_only("http").heading("HTTP").in_list(),
        Field::read_only("telnet").in_list(),
        // Only the SDK has it.
        Field::read_only("snmp").heading("SNMP").only_if_there(),
        either("http-ocsp", "/http-ocsp", "HTTP OCSP"),
        either("response-pages", "/response-pages", "Response pages"),
        either("userid-service", "/userid-service", "User-ID service"),
        either(
            "userid-syslog-listener-ssl",
            "/userid-syslog-listener-ssl",
            "User-ID syslog listener (SSL)",
        ),
        either(
            "userid-syslog-listener-udp",
            "/userid-syslog-listener-udp",
            "User-ID syslog listener (UDP)",
        ),
        either("permitted-ip", "/permitted-ip", "Permitted addresses"),
    ])
    .untyped("/http_ocsp")
    .untyped("/response_pages")
    .untyped("/userid_service")
    .untyped("/userid_syslog_listener_ssl")
    .untyped("/userid_syslog_listener_udp")
    .untyped("/permitted_ip");
    held_back_calls!(resource).delete_help(
        "scm cannot make it again, and does not check which interfaces still name it. An interface without its \
         profile may no longer answer to HTTPS, SSH or ping, which can be the way to the firewall itself.",
    )
}
