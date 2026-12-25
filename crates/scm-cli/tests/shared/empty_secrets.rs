//! The service may show an empty text in place of a secret that it has. An export then has that, and says nothing of
//! the secret, so a change with that file must not empty it. Nobody has seen in which form the service shows them.
//! `server_profiles` and `deployment` have the same test for theirs.

use serde_json::{Value, json};

use crate::{World, data, done, id, page, texas};

/// The command, the vendor's path, the fields, and the place of the secret as an error spells it.
fn cases() -> [(&'static str, &'static str, Value, &'static str); 7] {
    [
        (
            "identity auth-profiles",
            "identity/v1/authentication-profiles",
            json!({"method": {"local_database": {}}, "single_sign_on": {"kerberos_keytab": "", "realm": "EXAMPLE"}}),
            "single_sign_on.kerberos_keytab",
        ),
        (
            "objects external-dynamic-lists",
            "objects/v1/external-dynamic-lists",
            json!({"type": {"ip": {
                "url": "https://feeds.example/bad.txt", "recurring": {"hourly": {}},
                "auth": {"username": "reader", "password": ""},
            }}}),
            "type.*.auth.password",
        ),
        (
            "objects http-profiles",
            "objects/v1/http-server-profiles",
            json!({"server": [{
                "name": "one", "address": "logs.example", "protocol": "HTTPS", "port": 443, "http_method": "POST",
                "username": "ann", "password": "",
            }]}),
            "server.*.password",
        ),
        (
            "network ike-gateways",
            "network/v1/ike-gateways",
            json!({
                "authentication": {"pre_shared_key": {"key": ""}}, "peer_address": {"ip": "192.0.2.1"},
                "protocol": {"version": "ikev2"},
            }),
            "authentication.pre_shared_key.key",
        ),
        (
            "network bgp-auth-profiles",
            "network/v1/bgp-auth-profiles",
            json!({"secret": ""}),
            "secret",
        ),
        (
            "network ospf-auth-profiles",
            "network/v1/ospf-auth-profiles",
            json!({"password": ""}),
            "password",
        ),
        (
            "network ospf-auth-profiles",
            "network/v1/ospf-auth-profiles",
            json!({"md5": [{"name": 1, "key": "", "preferred": true}]}),
            "md5.*.key",
        ),
    ]
}

#[test]
fn an_export_with_an_empty_secret_never_empties_it() {
    let cases = cases();
    let world = done(World::new(cases.len() * 2));
    for (command, path, fields, secret) in cases {
        let mut there = fields;
        for (name, value) in [
            ("id", id(1)),
            ("name", "one".into()),
            ("folder", "Texas".into()),
        ] {
            there[name] = value.into();
        }
        let path = format!("/config/{path}");
        let list = || {
            world.expect(
                texas(&path, "200", "0"),
                page(0, std::slice::from_ref(&there), 1),
            )
        };
        let import = format!("firewalls {command} import --file - --output json");

        list();
        let same = world.run_with(&import, &there.to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged", "{command}");

        list();
        let mut file = there.clone();
        file["not_known_to_scm"] = json!([2]);
        let run = world.run_with(&import, &file.to_string());
        assert_eq!(run.code(), Some(1), "{command}");
        let report = run.stdout_text();
        assert!(
            report.contains(&format!("would lose `{secret}`")),
            "{command}: {report}"
        );
    }
    world.done();
}
