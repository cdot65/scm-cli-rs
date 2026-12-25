use serde_json::json;

use super::{asks, page};
use crate::{World, data, failure};

/// An item is what one tenant has, and not one application.
#[test]
fn list_shows_what_each_tenant_has() {
    let world = World::ztna(2);
    let item = json!({
        "tenant_id": "1234567890", "count": 1, "cie_tenant_id": "cie-1",
        "applications": [{
            "id": "d1", "name": "crane", "fqdn": "crane.example.com", "port": "443", "protocol": "tcp",
            "provider": "aws", "app_spec": [{"fqdn": "crane.example.com", "port": "443", "protocol": "tcp"}],
        }],
    });
    for format in ["json", "table"] {
        world.expect(
            asks("discovered-applications", "100", "0"),
            page(std::slice::from_ref(&item), 1),
        );
        let run = world.run(&format!(
            "sase ztna discovered-applications list --output {format}"
        ));
        if format == "json" {
            assert_eq!(data(&run), json!([item]));
            continue;
        }
        for text in ["1234567890", "Applications", "cie-1"] {
            assert!(run.stdout_text().contains(text), "{text}: {run:?}");
        }
    }
    let help = world.run("sase ztna discovered-applications --help");
    let help = help
        .stdout_text()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(help.contains("Each item is one tenant"), "{help}");
    failure(&world.run("sase ztna discovered-applications get x"), 2);
    world.done();
}
