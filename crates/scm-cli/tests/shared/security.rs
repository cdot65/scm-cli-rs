//! The area `security`. Nobody has seen an answer of the service, so these have the fields of the vendor's
//! specification.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const RESOURCES: [&str; 8] = [
    "url-categories",
    "url-access",
    "file-blocking",
    "dns-security",
    "anti-spyware",
    "vulnerability-protection",
    "wildfire-antivirus",
    "decryption-profiles",
];

/// Most of the vendor's paths have other names than the commands.
pub(crate) fn path(resource: &str) -> &'static str {
    match resource {
        "url-categories" => "/config/security/v1/url-categories",
        "url-access" => "/config/security/v1/url-access-profiles",
        "file-blocking" => "/config/security/v1/file-blocking-profiles",
        "dns-security" => "/config/security/v1/dns-security-profiles",
        "anti-spyware" => "/config/security/v1/anti-spyware-profiles",
        "vulnerability-protection" => "/config/security/v1/vulnerability-protection-profiles",
        "wildfire-antivirus" => "/config/security/v1/wildfire-anti-virus-profiles",
        _ => "/config/security/v1/decryption-profiles",
    }
}

pub(crate) fn one(resource: &str) -> Expect {
    Expect::get(format!("{}/{}", path(resource), id(1)))
}

/// The service refuses a change of two kinds that names the container in the body. One of them needs it in the query
/// (a real tenant, 2026-12-26).
pub(crate) fn put(resource: &str, item: &Value) -> Expect {
    let mut body = sent(item);
    let mut put = Expect::put(format!("{}/{}", path(resource), id(1)));
    if ["anti-spyware", "vulnerability-protection"].contains(&resource)
        && let Some(fields) = body.as_object_mut()
    {
        for kind in ["folder", "snippet", "device"] {
            let name = fields.remove(kind);
            if resource == "vulnerability-protection"
                && let Some(name) = name.as_ref().and_then(Value::as_str)
            {
                put = put.query(kind, name);
            }
        }
    }
    put.json(body)
}

pub(crate) fn all(item: &Value) -> Value {
    page(0, std::slice::from_ref(item), 1)
}

/// An item with every field of the specification, and at each level one that `scm` does not know.
pub(crate) fn item(resource: &str) -> Value {
    let mut item = match resource {
        "url-categories" => {
            json!({"type": "URL List", "list": ["shop.example/", "*.shop.example/"]})
        }
        "url-access" => json!({
            "allow": ["news"], "alert": ["games"], "block": ["malware", "phishing"], "continue": ["hacking"],
            "redirect": ["gambling"], "mlav_category_exception": ["partners"],
            "cloud_inline_cat": true, "local_inline_cat": false, "log_container_page_only": true,
            "log_http_hdr_referer": false, "log_http_hdr_user_agent": true, "log_http_hdr_xff": false,
            "safe_search_enforcement": true,
            "credential_enforcement": {
                "allow": [], "alert": ["news"], "block": ["phishing"], "continue": [], "log_severity": "medium",
                "mode": {"domain_credentials": {}}, "not_known_to_scm": 1,
            },
        }),
        "file-blocking" => json!({"rules": [
            {
                "name": "no-programs", "action": "block", "application": ["any"], "direction": "both",
                "file_type": ["exe", "dll"], "not_known_to_scm": {"deep": [1]},
            },
            {"name": "rest", "action": "alert", "application": ["any"], "direction": "upload", "file_type": ["any"]},
        ]}),
        "dns-security" => json!({"botnet_domains": {
            "dns_security_categories": [{
                "name": "pan-dns-sec-malware", "action": "sinkhole", "log_level": "high",
                "packet_capture": "single-packet", "not_known_to_scm": 1,
            }],
            "lists": [
                {"name": "ours", "action": {"block": {}}, "packet_capture": "disable"},
                {"name": "default-paloalto-dns", "action": {"sinkhole": {}}},
            ],
            "sinkhole": {"ipv4_address": "pan-sinkhole-default-ip", "ipv6_address": "::1"},
            "whitelist": [{"name": "shop.example", "description": "Ours"}],
            "not_known_to_scm": 1,
        }}),
        "anti-spyware" => json!({
            "cloud_inline_analysis": true, "inline_exception_edl_url": ["partners"],
            "inline_exception_ip_address": ["192.0.2.1"],
            "mica_engine_spyware_enabled": [
                {"name": "HTTP Command and Control detector", "inline_policy_action": "drop", "not_known_to_scm": 1},
            ],
            "rules": [
                {
                    "name": "critical", "severity": ["critical", "high"], "category": "any", "threat_name": "any",
                    "packet_capture": "single-packet", "not_known_to_scm": {"deep": [1]},
                    "action": {"block_ip": {"track_by": "source", "duration": 300, "not_known_to_scm": 1}},
                },
                // Words that nobody knows, and no action.
                {"name": "rest", "severity": ["new-severity"], "category": "new-category"},
            ],
            "threat_exception": [{
                "name": "10001", "action": {"default": {}}, "packet_capture": "disable", "notes": "Ours",
                "exempt_ip": [{"name": "192.0.2.1", "not_known_to_scm": 1}], "not_known_to_scm": null,
            }],
        }),
        "vulnerability-protection" => json!({
            "rules": [
                {
                    "name": "critical", "severity": ["critical"], "category": "code-execution", "host": "client",
                    "action": {"reset_both": {}}, "packet_capture": "extended-capture", "threat_name": "any",
                    "cve": ["CVE-2026-0001"], "vendor_id": ["any"], "not_known_to_scm": {"deep": [1]},
                },
                {
                    "name": "rest", "severity": ["low"], "host": "new-host", "vendor-id": ["1"],
                    "category": "inline-cloud-exploit",
                },
            ],
            "threat_exception": [{
                "name": "30001", "action": {"alert": {}}, "packet_capture": "disable", "notes": "Ours",
                "exempt_ip": [{"name": "192.0.2.1", "not_known_to_scm": 1}],
                "time_attribute": {
                    "interval": 60, "threshold": 10, "track_by": "source-and-destination", "not_known_to_scm": 1,
                },
                "not_known_to_scm": 1,
            }],
        }),
        "wildfire-antivirus" => json!({
            "packet_capture": true,
            "rules": [
                {
                    "name": "all", "analysis": "public-cloud", "application": ["any"], "direction": "both",
                    "file_type": ["any"], "not_known_to_scm": {"deep": [1]},
                },
                {"name": "rest", "direction": "new-direction"},
            ],
            "mlav_exception": [
                {"name": "ours", "filename": "tool.exe", "description": "Ours", "not_known_to_scm": 1},
            ],
            "threat_exception": [{"name": "20001", "notes": "Ours", "not_known_to_scm": 1}],
        }),
        _ => json!({
            "ssl_forward_proxy": {
                "auto_include_altname": true, "block_client_cert": false, "block_expired_certificate": true,
                "block_timeout_cert": true, "block_tls13_downgrade_no_resource": false, "block_unknown_cert": true,
                "block_unsupported_cipher": true, "block_unsupported_version": true, "block_untrusted_issuer": true,
                "restrict_cert_exts": false, "strip_alpn": false, "not_known_to_scm": 1,
            },
            "ssl_inbound_proxy": {
                "block_if_hsm_unavailable": false, "block_if_no_resource": true, "block_unsupported_cipher": true,
                "block_unsupported_version": true, "not_known_to_scm": 1,
            },
            "ssl_no_proxy": {
                "block_expired_certificate": true, "block_untrusted_issuer": false, "not_known_to_scm": 1,
            },
            "ssl_protocol_settings": {
                "auth_algo_md5": false, "auth_algo_sha1": false, "auth_algo_sha256": true, "auth_algo_sha384": true,
                "enc_algo_3des": false, "enc_algo_aes_128_cbc": true, "enc_algo_aes_128_gcm": true,
                "enc_algo_aes_256_cbc": true, "enc_algo_aes_256_gcm": true, "enc_algo_chacha20_poly1305": true,
                "enc_algo_rc4": false, "keyxchg_algo_dhe": true, "keyxchg_algo_ecdhe": true,
                "keyxchg_algo_rsa": false, "max_version": "max", "min_version": "tls1-2", "not_known_to_scm": 1,
            },
        }),
    };
    for (name, value) in [
        ("id", json!(id(1))),
        ("name", json!("staff")),
        ("folder", json!("Texas")),
        ("description", json!("For staff")),
        ("not_known_to_scm", json!([1])),
    ] {
        item[name] = value;
    }
    item
}

#[test]
fn both_domains_have_every_everyday_command_and_keep_every_field() {
    // A deletion signs in twice.
    let world = done(World::new(2 * RESOURCES.len() * 10));
    for domain in DOMAINS {
        for resource in RESOURCES {
            let there = &item(resource);
            let run = |words: &str, stdin: &str| {
                let words = format!("{domain} security {resource} {words} --output json");
                world.run_with(&words, stdin)
            };
            let (path, about) = (path(resource), format!("{domain} {resource}"));

            world.expect(texas(path, "100", "0"), all(there));
            let list = run("list --folder Texas", "");
            assert_eq!(data(&list), json!([there]), "{about}");
            world.expect(one(resource), there.clone());
            let got = run(&format!("get {}", id(1)), "");
            assert_eq!(data(&got), *there, "{about}");

            world.expect(Expect::post(path).json(sent(there)), there.clone());
            let created = run("create --file -", &there.to_string());
            assert_eq!(data(&created), *there, "{about}");
            assert!(created.stderr_text().ends_with(NOT_LIVE), "{about}");

            let mut changed = there.clone();
            // Decryption profiles have no description.
            let flag = if resource == "decryption-profiles" {
                changed["ssl_protocol_settings"]["min_version"] = "tls1-3".into();
                "--min-version tls1-3"
            } else {
                changed["description"] = "All".into();
                "--description All"
            };
            world.expect(named(path, "staff"), all(there));
            world.expect(one(resource), there.clone());
            world.expect(put(resource, &changed), changed.clone());
            let updated = run(&format!("update staff {flag} --folder Texas"), "");
            assert_eq!(data(&updated), changed, "{about}");

            // What the file leaves out is not sent.
            let mut short = json!({"id": id(1), "name": "staff", "folder": "Texas"});
            // The SDK needs the list, and the service refuses an empty one for the first.
            match resource {
                "vulnerability-protection" => short["rules"] = there["rules"].clone(),
                "wildfire-antivirus" => short["rules"] = json!([]),
                _ => {}
            }
            world.expect(one(resource), there.clone());
            world.expect(put(resource, &short), short.clone());
            let replaced = run(&format!("replace {} --file -", id(1)), &short.to_string());
            assert_eq!(data(&replaced), short, "{about}");

            world.expect(texas(path, "200", "0"), all(there));
            let file = data(&run("export --folder Texas", ""));
            world.expect(texas(path, "200", "0"), all(there));
            let same = run("import --file -", &file.to_string());
            assert_eq!(data(&same)[0]["result"], "unchanged", "{about}");

            world.expect(one(resource), there.clone());
            world.expect_empty(Expect::delete(format!("{path}/{}", id(1))));
            let deleted = run(&format!("delete {} --force", id(1)), "");
            assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());

            // One that the vendor made is treated as an address is.
            let mut vendors = there.clone();
            vendors.as_object_mut().unwrap().remove("folder");
            world.expect(one(resource), vendors);
            let error = failure(&run(&format!("update {} --name all", id(1)), ""), 1);
            assert!(error.contains("names no folder"), "{about}: {error}");
        }
    }
    world.done();
}

#[test]
fn flags_make_a_url_category() {
    let world = done(World::new(1));
    let made = json!({
        "name": "shops", "type": "Category Match", "list": ["shopping", "auctions"], "description": "Shops",
        "folder": "Texas",
    });
    let mut answer = made.clone();
    answer["id"] = id(1).into();
    world.expect(
        Expect::post(path("url-categories")).json(made),
        answer.clone(),
    );
    let create = "firewalls security url-categories create --name shops --folder Texas";
    let mut words: Vec<_> = create.split_whitespace().collect();
    words.extend(["--type", "Category Match", "--description", "Shops"]);
    words.extend([
        "--entry", "shopping", "--entry", "auctions", "--output", "json",
    ]);
    assert_eq!(data(&world.run_words(&words)), answer);

    let error = failure(
        &world.run(&format!("{create} --entry a.example,b.example")),
        2,
    );
    assert!(error.contains("`--entry` takes one"), "{error}");
    world.done();
}

#[test]
fn flags_change_a_url_access_profile_and_leave_the_rest() {
    let world = done(World::new(1));
    let there = item("url-access");
    let mut changed = there.clone();
    for (name, value) in [
        ("allow", json!(["a", "b"])),
        ("alert", json!(["c"])),
        ("block", json!(["d"])),
        ("continue", json!(["e"])),
        ("redirect", json!(["f"])),
        ("mlav_category_exception", json!(["g"])),
        ("cloud_inline_cat", json!(false)),
        ("local_inline_cat", json!(true)),
        ("log_container_page_only", json!(false)),
        ("log_http_hdr_referer", json!(true)),
        ("log_http_hdr_user_agent", json!(false)),
        ("log_http_hdr_xff", json!(true)),
        ("safe_search_enforcement", json!(false)),
    ] {
        changed[name] = value;
    }
    world.expect(one("url-access"), there);
    world.expect(put("url-access", &changed), changed.clone());
    let update = format!("firewalls security url-access update {}", id(1));
    let run = world.run(&format!(
        "{update} --allow a --allow b --alert c --block d --continue e --redirect f --mlav-category-exception g \
         --cloud-inline-cat false --local-inline-cat true --log-container-page-only false \
         --log-http-hdr-referer true --log-http-hdr-user-agent false --log-http-hdr-xff true \
         --safe-search-enforcement false --output json"
    ));
    assert_eq!(data(&run), changed);
    for flag in ["allow", "mlav-category-exception"] {
        let error = failure(&world.run(&format!("{update} --{flag} a,b")), 2);
        assert!(error.contains(&format!("`--{flag}` takes one")), "{error}");
    }
    world.done();
}

/// How sign-ins are noticed says nothing secret, although one way has a name that looks like it.
#[test]
fn an_import_of_another_way_to_notice_sign_ins_leaves_nothing_of_the_old_one() {
    let ways = [
        json!({"disabled": {}}),
        json!({"domain_credentials": {}}),
        json!({"ip_user": {}}),
        json!({"group_mapping": "staff"}),
    ];
    let world = done(World::new(ways.len()));
    for (index, old) in ways.iter().enumerate() {
        let new = &ways[(index + 1) % ways.len()];
        let mut there = item("url-access");
        there["credential_enforcement"]["mode"] = old.clone();
        let mut changed = there.clone();
        changed["credential_enforcement"]["mode"] = new.clone();
        world.expect(texas(path("url-access"), "200", "0"), all(&there));
        world.expect(one("url-access"), there);
        world.expect(put("url-access", &changed), changed);
        let file =
            json!({"name": "staff", "folder": "Texas", "credential_enforcement": {"mode": new}});
        let import = "firewalls security url-access import --file - --output json";
        let run = world.run_with(import, &file.to_string());
        assert_eq!(data(&run)[0]["result"], "updated", "{old} to {new}");
    }
    world.done();
}

/// The SDK takes no sinkhole with one address, and its own error does not say so.
#[test]
fn a_dns_sinkhole_has_both_addresses() {
    let world = done(World::new(4));
    let profiles = "firewalls security dns-security";
    let create = format!("{profiles} create --name staff --folder Texas");
    let both = "--sinkhole-ipv4 127.0.0.1 --sinkhole-ipv6 ::1";
    let sinkhole = json!({"ipv4_address": "127.0.0.1", "ipv6_address": "::1"});
    let made =
        json!({"name": "staff", "folder": "Texas", "botnet_domains": {"sinkhole": sinkhole}});
    let mut answer = made.clone();
    answer["id"] = id(1).into();
    world.expect(
        Expect::post(path("dns-security")).json(made),
        answer.clone(),
    );
    let created = world.run(&format!("{create} {both} --output json"));
    assert_eq!(data(&created), answer);

    let needs_both = "`botnet_domains.sinkhole` needs both `ipv4_address` and `ipv6_address`";
    let dry_run = format!("{create} --sinkhole-ipv4 127.0.0.1 --dry-run");
    let error = failure(&world.run(&dry_run), 1);
    assert!(error.contains(needs_both), "{error}");

    let mut without = item("dns-security");
    let domains = without["botnet_domains"].as_object_mut().unwrap();
    domains.remove("sinkhole");
    world.expect(one("dns-security"), without);
    let update = format!("{profiles} update {} --sinkhole-ipv4 127.0.0.1", id(1));
    let error = failure(&world.run(&update), 1);
    assert!(error.contains(needs_both), "{error}");

    // One is enough if the other is there. What else is in the object stays.
    let there = item("dns-security");
    let mut changed = there.clone();
    changed["botnet_domains"]["sinkhole"]["ipv4_address"] = "127.0.0.1".into();
    world.expect(one("dns-security"), there.clone());
    world.expect(put("dns-security", &changed), changed.clone());
    let updated = world.run(&format!("{update} --output json"));
    assert_eq!(data(&updated), changed);

    // A file can have an address that is not in the vendor's list.
    changed["botnet_domains"]["sinkhole"]["ipv4_address"] = "192.0.2.1".into();
    world.expect(one("dns-security"), there);
    world.expect(put("dns-security", &changed), changed.clone());
    let replace = format!("{profiles} replace {} --file - --output json", id(1));
    let replaced = world.run_with(&replace, &changed.to_string());
    assert_eq!(data(&replaced), changed);
    world.done();
}

#[test]
fn a_list_of_dns_domains_needs_an_action() {
    let world = done(World::new(0));
    let create = "firewalls security dns-security create --folder Texas --dry-run --file -";
    let file = "{name: staff, botnet_domains: {lists: [{name: ours}]}}";
    let error = failure(&world.run_with(create, file), 1);
    let needed = "each entry in `botnet_domains.lists` needs an `action`";
    assert!(error.contains(needed), "{error}");
    world.done();
}

/// One item that the SDK cannot read fails the list, and it does not say which one it was.
#[test]
fn a_list_that_the_sdk_cannot_read_is_an_error_with_the_causes() {
    let mut one_address = item("dns-security");
    let sinkhole = one_address["botnet_domains"]["sinkhole"].as_object_mut();
    sinkhole.unwrap().remove("ipv6_address");
    let mut no_action = item("dns-security");
    let list = no_action["botnet_domains"]["lists"][0].as_object_mut();
    list.unwrap().remove("action");
    let mut unreadable: Vec<_> = RESOURCES
        .map(|resource| (resource, sent(&item(resource)), "without an ID"))
        .into();
    unreadable.push(("dns-security", one_address, "a sinkhole with one address"));
    unreadable.push(("dns-security", no_action, "without an `action`"));

    let world = done(World::new(unreadable.len()));
    for (resource, bad, cause) in unreadable {
        let items = [item(resource), bad];
        world.expect(texas(path(resource), "100", "0"), page(0, &items, 2));
        let list = format!("firewalls security {resource} list --folder Texas");
        let error = failure(&world.run(&list), 1);
        assert!(error.contains(cause), "{resource}: {error}");
    }
    world.done();
}

/// By its ID, the SDK cannot read such a profile either.
#[test]
fn a_dns_profile_that_the_sdk_cannot_read_by_its_id_is_an_error_with_the_causes() {
    let mut one_address = item("dns-security");
    let sinkhole = one_address["botnet_domains"]["sinkhole"].as_object_mut();
    sinkhole.unwrap().remove("ipv6_address");
    let mut no_action = item("dns-security");
    let list = no_action["botnet_domains"]["lists"][0].as_object_mut();
    list.unwrap().remove("action");

    let world = done(World::new(6));
    for (bad, cause) in [
        (one_address, "a sinkhole with one address"),
        (no_action, "without an `action`"),
    ] {
        for (command, flags) in [
            ("get", ""),
            ("update", " --description x"),
            ("delete", " --force"),
        ] {
            world.expect(one("dns-security"), bad.clone());
            let id = id(1);
            let run = world.run(&format!(
                "firewalls security dns-security {command} {id}{flags}"
            ));
            let error = failure(&run, 1);
            assert!(error.contains(cause), "{command}: {error}");
        }
    }
    world.done();
}

/// An answer without `data` must not look like an empty folder: an import would then make everything again.
#[test]
fn a_list_without_its_data_is_an_error() {
    let world = done(World::new(2));
    for answer in [json!({}), json!({"offset": 0, "limit": 200, "total": 3})] {
        world.expect(texas(path("url-categories"), "200", "0"), answer);
        let export = "firewalls security url-categories export --folder Texas";
        failure(&world.run(export), 1);
    }
    world.done();
}

#[test]
fn help_says_what_was_tried() {
    let world = done(World::new(0));
    let area = ["security", "sec"].map(|words| {
        (
            words.to_owned(),
            "only the four kinds of rules were changed so far",
        )
    });
    let resources = RESOURCES.map(|resource| {
        let says = match resource {
            "anti-spyware" => {
                "It took a change without the container, which is what scm sends now."
            }
            "vulnerability-protection" => {
                "only if the query of the request names the container, which is what scm sends now."
            }
            _ => "only lists were read so far",
        };
        (format!("security {resource}"), says)
    });
    for (words, says) in area.into_iter().chain(resources) {
        let help = world.run(&format!("sase {words} --help"));
        let help = help.stdout_text().replace('\n', " ");
        assert!(help.contains(says), "{words}: {help}");
    }
    world.done();
}

#[test]
fn an_old_command_names_the_one_that_works() {
    let world = done(World::new(0));
    for (old, new) in [
        ("url-category ls", "url-categories list"),
        ("url-access-profiles load", "url-access import"),
        ("file-blocking-profile backup", "file-blocking export"),
        ("dns-security-profile create", "dns-security create"),
        ("anti-spyware-profiles load", "anti-spyware import"),
        (
            "vulnerability-protection-profile rm",
            "vulnerability-protection delete",
        ),
        (
            "wildfire-anti-virus-profiles backup",
            "wildfire-antivirus export",
        ),
        ("decryption-profile update", "decryption-profiles update"),
    ] {
        let error = failure(&world.run(&format!("strata sec {old}")), 2);
        let both = format!("`scm firewalls security {new}` or `scm sase security {new}`");
        assert!(error.contains(&both), "{old}: {error}");
        assert!(!error.contains("still to come"), "{old}: {error}");
    }
    world.done();
}
