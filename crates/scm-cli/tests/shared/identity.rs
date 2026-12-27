//! The area `identity`: how users sign in. Nobody has seen an answer of the service, so these have the fields of the
//! vendor's specification.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, named, page, sent, texas};

const KEYTAB: &str = "a2V5dGFiLWludmVudGVk";

/// The vendor's paths have other names than the commands.
fn path(resource: &str) -> &'static str {
    match resource {
        "auth-profiles" => "/config/identity/v1/authentication-profiles",
        "kerberos-profiles" => "/config/identity/v1/kerberos-server-profiles",
        _ => "/config/identity/v1/saml-server-profiles",
    }
}

fn one(resource: &str) -> Expect {
    Expect::get(format!("{}/{}", path(resource), id(1)))
}

fn put(resource: &str, item: &Value) -> Expect {
    Expect::put(format!("{}/{}", path(resource), id(1))).json(sent(item))
}

/// An item with `fields` and one that `scm` does not know.
fn item(fields: &Value) -> Value {
    let mut item =
        json!({"id": id(1), "name": "staff", "folder": "Texas", "not_known_to_scm": [1]});
    for (name, value) in fields.as_object().into_iter().flatten() {
        item[name] = value.clone();
    }
    item
}

fn auth(method: &Value) -> Value {
    item(&json!({
        "method": method, "allow_list": ["all"], "user_domain": "example",
        "lockout": {"failed_attempts": 5, "lockout_time": 30}, "username_modifier": "%USERINPUT%",
        "multi_factor_auth": {"mfa_enable": true, "factors": ["push"]},
    }))
}

fn kerberos() -> Value {
    item(&json!({"server": [
        {"name": "kdc-1", "host": "192.0.2.1", "port": 88}, {"name": "kdc-2", "host": "kdc.example"},
    ]}))
}

fn saml() -> Value {
    item(&json!({
        "certificate": "idp-cert", "entity_id": "https://idp.example/entity", "sso_url": "https://idp.example/sso",
        "sso_bindings": "post", "slo_url": "https://idp.example/slo", "slo_bindings": "redirect",
        "max_clock_skew": 60, "validate_idp_certificate": true, "want_auth_requests_signed": false,
    }))
}

fn methods() -> [Value; 7] {
    [
        json!({"local_database": {}}),
        json!({"saml_idp": {"server_profile": "idp", "certificate_profile": "ca", "enable_single_logout": true}}),
        json!({"ldap": {"server_profile": "ad", "login_attribute": "uid", "passwd_exp_days": 7}}),
        json!({"radius": {"server_profile": "nps", "checkgroup": true}}),
        json!({"tacplus": {"server_profile": "ise", "checkgroup": false}}),
        json!({"kerberos": {"server_profile": "kdc", "realm": "EXAMPLE"}}),
        json!({"cloud": {"profile_name": "cie"}}),
    ]
}

#[test]
fn both_domains_have_every_everyday_command_for_each_profile() {
    let ldap = &methods()[2];
    let profiles = [
        ("auth-profiles", auth(ldap)),
        ("kerberos-profiles", kerberos()),
        ("saml-profiles", saml()),
    ];
    // A deletion signs in twice.
    let world = done(World::new(2 * 3 * 10));
    for domain in DOMAINS {
        for (resource, there) in &profiles {
            let run = |words: &str, stdin: &str| {
                let words = format!("{domain} identity {resource} {words} --output json");
                world.run_with(&words, stdin)
            };
            let (path, about) = (path(resource), format!("{domain} {resource}"));
            let one_path = format!("{path}/{}", id(1));
            let all = || page(0, std::slice::from_ref(there), 1);

            world.expect(texas(path, "100", "0"), all());
            let list = run("list --folder Texas", "");
            assert_eq!(data(&list), json!([there]), "{about}");
            world.expect(one(resource), there.clone());
            let got = run(&format!("get {}", id(1)), "");
            assert_eq!(data(&got), *there, "{about}");

            world.expect(Expect::post(path).json(sent(there)), there.clone());
            let created = run("create --file -", &there.to_string());
            assert_eq!(data(&created), *there, "{about}");
            assert!(created.stderr_text().ends_with(NOT_LIVE), "{about}");

            let mut renamed = there.clone();
            renamed["name"] = "all".into();
            world.expect(named(path, "staff"), all());
            world.expect(one(resource), there.clone());
            world.expect(put(resource, &renamed), renamed.clone());
            let updated = run("update staff --name all --folder Texas", "");
            assert_eq!(data(&updated), renamed, "{about}");

            world.expect(one(resource), there.clone());
            world.expect(put(resource, &renamed), renamed.clone());
            let words = format!("replace {} --file -", id(1));
            let replaced = run(&words, &renamed.to_string());
            assert_eq!(data(&replaced), renamed, "{about}");

            world.expect(texas(path, "200", "0"), all());
            let file = data(&run("export --folder Texas", ""));
            world.expect(texas(path, "200", "0"), all());
            let same = run("import --file -", &file.to_string());
            assert_eq!(data(&same)[0]["result"], "unchanged", "{about}");

            world.expect(one(resource), there.clone());
            world.expect_empty(Expect::delete(&one_path));
            let deleted = run(&format!("delete {} --force", id(1)), "");
            assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());

            // One of the vendor's, or of a snippet, is treated as an address is.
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
fn the_flags_of_an_authentication_profile_change_what_they_name() {
    let world = done(World::new(1));
    let there = auth(&methods()[0]);
    let mut changed = there.clone();
    changed["allow_list"] = json!(["admins", "staff"]);
    changed["user_domain"] = "corp".into();
    changed["lockout"] = json!({"failed_attempts": 3, "lockout_time": 0});
    world.expect(one("auth-profiles"), there);
    world.expect(put("auth-profiles", &changed), changed.clone());
    let auth = "firewalls identity auth-profiles";
    let run = world.run(&format!(
        "{auth} update {} --allow-list admins --allow-list staff --user-domain corp --failed-attempts 3 \
         --lockout-time 0 --output json",
        id(1)
    ));
    assert_eq!(data(&run), changed);
    let run = world.run(&format!("{auth} update {} --allow-list a,b", id(1)));
    let error = failure(&run, 2);
    assert!(error.contains("`--allow-list` takes one"), "{error}");
    world.done();
}

#[test]
fn an_import_of_another_method_leaves_nothing_of_the_old_one() {
    let methods = methods();
    let world = done(World::new(methods.len()));
    for (index, old) in methods.iter().enumerate() {
        let new = &methods[(index + 1) % methods.len()];
        let (there, changed) = (auth(old), auth(new));
        let path = path("auth-profiles");
        world.expect(
            texas(path, "200", "0"),
            page(0, std::slice::from_ref(&there), 1),
        );
        world.expect(one("auth-profiles"), there);
        world.expect(put("auth-profiles", &changed), changed);
        let file = json!({"name": "staff", "folder": "Texas", "method": new});
        let import = "firewalls identity auth-profiles import --file - --output json";
        let run = world.run_with(import, &file.to_string());
        assert_eq!(data(&run)[0]["result"], "updated", "{old} to {new}");
    }
    world.done();
}

#[test]
fn an_authentication_profile_has_one_method_and_comes_from_a_file() {
    let world = done(World::new(1));
    let auth_profiles = "firewalls identity auth-profiles";
    let create = format!("{auth_profiles} create --folder Texas");
    let error = failure(&world.run(&create), 2);
    assert!(error.contains("--file"), "{error}");
    let file =
        json!({"name": "staff", "method": {"local_database": {}, "cloud": {"profile_name": "a"}}});
    let run = world.run_with(&format!("{create} --file -"), &file.to_string());
    let error = failure(&run, 1);
    assert!(error.contains("one of `method.local_database`"), "{error}");

    // Without any method it is what the vendor documents, but not with an empty one.
    let there = auth(&methods()[2]);
    let file = json!({"name": "staff", "method": {}}).to_string();
    let run = world.run_with(&format!("{create} --file -"), &file);
    let error = failure(&run, 1);
    assert!(
        error.contains("exactly one of `method.local_database`"),
        "{error}"
    );
    world.expect(
        texas(path("auth-profiles"), "200", "0"),
        page(0, &[there], 1),
    );
    let run = world.run_with(
        &format!("{auth_profiles} import --file - --output json"),
        "{name: staff, folder: Texas, method: {ldap: null}}",
    );
    assert_eq!(run.code(), Some(1));
    let report = run.stdout_text();
    assert!(
        report.contains("exactly one of `method.local_database`"),
        "{report}"
    );
    world.done();
}

/// A slip such as `tacacs` is refused before it is sent, and never goes beside the method that the service has.
#[test]
fn a_method_that_scm_does_not_know_is_refused_unless_the_service_has_it() {
    let world = done(World::new(2 * 2 + 2));
    let auth_profiles = "firewalls identity auth-profiles";
    let path = path("auth-profiles");
    let tacacs = json!({"tacacs": {"server_profile": "ise"}});
    let file = json!({"name": "staff", "folder": "Texas", "method": tacacs}).to_string();
    let refused = "`method.tacacs` is not known; it needs exactly one of `method.local_database`";

    let ldap = auth(&methods()[2]);
    let import = format!("{auth_profiles} import --file - --output json");
    let all = |item: &Value| page(0, std::slice::from_ref(item), 1);
    for more in ["", " --dry-run"] {
        let create = format!("{auth_profiles} create --file -{more}");
        let error = failure(&world.run_with(&create, &file), 1);
        assert!(error.contains(refused), "{more}: {error}");

        world.expect(one("auth-profiles"), ldap.clone());
        let replace = format!("{auth_profiles} replace {} --file -{more}", id(1));
        let error = failure(&world.run_with(&replace, &file), 1);
        assert!(error.contains(refused), "{more}: {error}");

        world.expect(texas(path, "200", "0"), all(&ldap));
        let run = world.run_with(&format!("{import}{more}"), &file);
        assert_eq!(run.code(), Some(1), "{more}");
        let report = run.stdout_text();
        assert!(report.contains(refused), "{more}: {report}");
    }

    // The service may have one that came later. It stays, and another one takes its place.
    let later = auth(&json!({"passkey": {"server_profile": "a"}}));
    for method in [
        json!({"passkey": {"server_profile": "b"}}),
        methods()[2].clone(),
    ] {
        let changed = auth(&method);
        world.expect(texas(path, "200", "0"), all(&later));
        world.expect(one("auth-profiles"), later.clone());
        world.expect(put("auth-profiles", &changed), changed);
        let file = json!({"name": "staff", "folder": "Texas", "method": method});
        let run = world.run_with(&import, &file.to_string());
        assert_eq!(data(&run)[0]["result"], "updated", "{method}");
    }
    world.done();
}

/// Such as `method: ldap`. A profile can be without a method, but not with one in a wrong form.
#[test]
fn a_method_that_is_no_object_is_refused_for_its_form() {
    let world = done(World::new(2 * 2));
    let auth_profiles = "firewalls identity auth-profiles";
    let refused = "it needs exactly one of `method.local_database`";
    let there = auth(&methods()[2]);
    for method in [json!("ldap"), json!(["ldap"])] {
        let file = json!({"name": "staff", "folder": "Texas", "method": method}).to_string();
        let run = |words: &str| {
            let words = format!("{auth_profiles} {words} --file - --output json --dry-run");
            world.run_with(&words, &file)
        };
        let created = failure(&run("create"), 1);
        world.expect(one("auth-profiles"), there.clone());
        let replaced = failure(&run(&format!("replace {}", id(1))), 1);
        let list = texas(path("auth-profiles"), "200", "0");
        world.expect(list, page(0, std::slice::from_ref(&there), 1));
        let imported = run("import");
        assert_eq!(imported.code(), Some(1), "{method}");
        for text in [created, replaced, imported.stdout_text().into()] {
            assert!(text.contains(refused), "{method}: {text}");
            assert!(!text.contains("not known"), "{method}: {text}");
        }
    }
    world.done();
}

/// `import` agrees with `replace`: null does not take the servers out.
#[test]
fn an_import_with_null_for_the_servers_of_a_kerberos_profile_is_refused() {
    let world = done(World::new(1));
    let mut file = kerberos();
    file["server"] = Value::Null;
    let list = texas(path("kerberos-profiles"), "200", "0");
    world.expect(list, page(0, &[kerberos()], 1));
    let import = "firewalls identity kerberos-profiles import --file - --output json";
    let run = world.run_with(import, &file.to_string());
    assert_eq!(run.code(), Some(1), "{}", run.stdout_text());
    let report = run.stdout_text();
    assert!(report.contains("`server` is required"), "{report}");
    world.done();
}

#[test]
fn a_kerberos_profile_needs_its_servers_from_a_file() {
    let world = done(World::new(0));
    let create = "firewalls identity kerberos-profiles create --folder Texas";
    let error = failure(&world.run(&format!("{create} --name kdc")), 2);
    assert!(error.contains("--file"), "{error}");
    let run = world.run_with(&format!("{create} --file -"), "{name: kdc}");
    let error = failure(&run, 1);
    assert!(error.contains("`server` is required"), "{error}");
    world.done();
}

/// The profile with a keytab, as `scm` may not show it.
fn with_keytab() -> Value {
    let mut item = auth(&methods()[0]);
    item["single_sign_on"] = json!({"kerberos_keytab": KEYTAB, "realm": "EXAMPLE", "spare_password": "invented-spare-1"});
    item
}

#[test]
fn a_keytab_and_what_is_named_like_a_secret_are_never_shown() {
    let there = with_keytab();
    let path = path("auth-profiles");
    let world = done(World::new(4));
    let all = || page(0, std::slice::from_ref(&there), 1);
    world.expect(texas(path, "100", "0"), all());
    world.expect(one("auth-profiles"), there.clone());
    world.expect(texas(path, "200", "0"), all());
    world.expect(Expect::post(path).json(sent(&there)), there.clone());
    let file = there.to_string();
    for (words, stdin) in [
        ("list --folder Texas --output json", ""),
        (&format!("get {} --output json", id(1)), ""),
        ("export --folder Texas", ""),
        ("create --file - --output json --debug", &file),
        ("create --file - --output json --dry-run", &file),
    ] {
        let run = world.run_with(&format!("sase identity auth-profiles {words}"), stdin);
        assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
        let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
        for secret in [KEYTAB, "invented-spare-1"] {
            assert!(!shown.contains(secret), "{words}: {shown}");
        }
        assert!(shown.contains("EXAMPLE"), "{words}: {shown}");
    }
    world.done();
}

/// Nobody knows what the service sends for a keytab, so it is never sent back.
#[test]
fn a_change_needs_the_keytab_again_or_null() {
    let mut there = with_keytab();
    if let Some(fields) = there["single_sign_on"].as_object_mut() {
        fields.remove("spare_password");
    }
    let auth_profiles = "firewalls identity auth-profiles";
    let world = done(World::new(1 + 2));
    world.expect(one("auth-profiles"), there.clone());
    let run = world.run(&format!(
        "{auth_profiles} update {} --user-domain corp",
        id(1)
    ));
    let error = failure(&run, 1);
    assert!(
        error.contains("would lose `single_sign_on.kerberos_keytab`"),
        "{error}"
    );
    assert!(error.contains("`import` or `replace`"), "{error}");
    assert!(!error.contains(KEYTAB), "{error}");

    for keytab in [json!("bmV3LWludmVudGVk"), Value::Null] {
        let mut changed = there.clone();
        changed["user_domain"] = "corp".into();
        changed["single_sign_on"]["kerberos_keytab"] = keytab.clone();
        world.expect(
            texas(path("auth-profiles"), "200", "0"),
            page(0, std::slice::from_ref(&there), 1),
        );
        world.expect(one("auth-profiles"), there.clone());
        world.expect(put("auth-profiles", &changed), changed);
        let file = json!({
            "name": "staff", "folder": "Texas", "user_domain": "corp", "single_sign_on": {"kerberos_keytab": keytab},
        });
        let import = format!("{auth_profiles} import --file - --output json");
        let run = world.run_with(&import, &file.to_string());
        assert_eq!(data(&run)[0]["result"], "updated", "{keytab}");
    }
    world.done();
}

/// An export can lack the keytab, if the service leaves it out. A copy must not lose it without a word.
#[test]
fn new_single_sign_on_needs_a_word_on_its_keytab() {
    let auth_profiles = "sase identity auth-profiles";
    let world = done(World::new(1));
    let mut bare = auth(&methods()[0]);
    bare["single_sign_on"] = json!({"realm": "EXAMPLE"});
    let mut empty = bare.clone();
    empty["single_sign_on"]["kerberos_keytab"] = "".into();
    let create = format!("{auth_profiles} create --file - --dry-run");
    for file in [&bare, &empty] {
        let error = failure(&world.run_with(&create, &file.to_string()), 1);
        assert!(
            error.contains("needs `single_sign_on.kerberos_keytab`"),
            "{error}"
        );
    }
    let mut told = bare.clone();
    told["single_sign_on"]["kerberos_keytab"] = Value::Null;
    let run = world.run_with(&create, &told.to_string());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

    // The profile is there, and has no single sign-on yet.
    let there = auth(&methods()[0]);
    world.expect(
        texas(path("auth-profiles"), "200", "0"),
        page(0, std::slice::from_ref(&there), 1),
    );
    let run = world.run_with(
        &format!("{auth_profiles} import --file - --output json"),
        "{name: staff, folder: Texas, single_sign_on: {realm: EXAMPLE}}",
    );
    assert_eq!(run.code(), Some(1), "{}", run.stdout_text());
    let report = run.stdout_text();
    assert!(report.contains("kerberos_keytab"), "{report}");
    world.done();
}

#[test]
fn single_sign_on_without_a_keytab_needs_a_null_and_a_file_can_take_all_of_it_out() {
    let auth_profiles = "firewalls identity auth-profiles";
    let world = done(World::new(3));
    let mut realm_only = auth(&methods()[0]);
    realm_only["single_sign_on"] = json!({"realm": "EXAMPLE"});
    world.expect(one("auth-profiles"), realm_only);
    let run = world.run(&format!("{auth_profiles} update {} --name all", id(1)));
    let error = failure(&run, 1);
    assert!(error.contains("has null where there is none"), "{error}");

    let new = auth(&methods()[0]);
    world.expect(one("auth-profiles"), with_keytab());
    world.expect(put("auth-profiles", &new), new.clone());
    let words = format!("{auth_profiles} replace {} --file - --output json", id(1));
    assert_eq!(data(&world.run_with(&words, &new.to_string())), new);

    // A null for the whole object in a file for `import` says the same.
    world.expect(
        texas(path("auth-profiles"), "200", "0"),
        page(0, &[with_keytab()], 1),
    );
    world.expect(one("auth-profiles"), with_keytab());
    let mut without = new.clone();
    without["single_sign_on"] = Value::Null;
    world.expect(put("auth-profiles", &without), new);
    let run = world.run_with(
        &format!("{auth_profiles} import --file - --output json"),
        "{name: staff, folder: Texas, single_sign_on: null}",
    );
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

#[test]
fn a_saml_profile_is_made_with_flags() {
    let world = done(World::new(1));
    let mut new = saml();
    for field in ["not_known_to_scm", "slo_url"] {
        new.as_object_mut().unwrap().remove(field);
    }
    world.expect(
        Expect::post(path("saml-profiles")).json(sent(&new)),
        new.clone(),
    );
    let create =
        "firewalls identity saml-profiles create --name staff --folder Texas --output json";
    let run = world.run(&format!(
        "{create} --certificate idp-cert --entity-id https://idp.example/entity --sso-url https://idp.example/sso \
         --sso-bindings post --slo-bindings redirect --max-clock-skew 60 --validate-idp-certificate true \
         --want-auth-requests-signed false"
    ));
    assert_eq!(data(&run), new);
    let error = failure(&world.run(&format!("{create} --certificate idp-cert")), 2);
    for flag in ["--entity-id", "--sso-url", "--sso-bindings"] {
        assert!(error.contains(flag), "{error}");
    }
    world.done();
}

/// Some identity providers have the ID of the customer in the query of all three.
#[test]
fn what_an_address_of_a_saml_profile_can_hide_is_hidden_and_stays() {
    const SECRETS: [&str; 3] = ["invented-pass-1", "C0invented77", "invented-token-9"];
    let mut there = saml();
    there["sso_url"] = "https://idp.example/sso?idpid=C0invented77".into();
    there["slo_url"] = "https://user:invented-pass-1@idp.example/slo?token=invented-token-9".into();
    there["entity_id"] = "https://idp.example/entity?idpid=C0invented77".into();
    let saml_profiles = "firewalls identity saml-profiles";
    let world = done(World::new(4));
    world.expect(one("saml-profiles"), there.clone());
    let mut changed = there.clone();
    changed["max_clock_skew"] = 90.into();
    world.expect(one("saml-profiles"), there.clone());
    world.expect(put("saml-profiles", &changed), changed);
    let list = || page(0, std::slice::from_ref(&there), 1);
    world.expect(texas(path("saml-profiles"), "200", "0"), list());
    let mut exported = String::new();
    for words in [
        format!("get {} --output json", id(1)),
        format!("update {} --max-clock-skew 90 --output json", id(1)),
        "export --folder Texas --output json".into(),
    ] {
        let run = world.run(&format!("{saml_profiles} {words}"));
        assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
        exported = run.stdout_text().into_owned();
        let shown = format!("{exported}{}", run.stderr_text());
        for secret in SECRETS {
            assert!(!shown.contains(secret), "{words}: {shown}");
        }
        assert!(shown.contains("https://idp.example/sso?idpid="), "{shown}");
    }
    // The marks of an export never reach the service.
    let mut only_entity: Value = serde_json::from_str(&exported).unwrap();
    for field in ["sso_url", "slo_url"] {
        only_entity[0][field] = there[field].clone();
    }
    for file in [exported, only_entity.to_string()] {
        let run = world.run_with(&format!("{saml_profiles} import --file -"), &file);
        let error = failure(&run, 1);
        assert!(
            error.contains("mask") || error.contains("in place of"),
            "{error}"
        );
    }
    // A command line is no place for them.
    for flag in ["--sso-url", "--entity-id"] {
        let address = "https://idp.example/sso?idpid=C0invented77";
        let run = world.run(&format!(
            "{saml_profiles} update {} {flag} {address}",
            id(1)
        ));
        let error = failure(&run, 2);
        assert!(error.contains(flag), "{error}");
        assert!(!error.contains("C0invented77"), "{error}");
    }
    // An entity ID need not be an address.
    let mut changed = there.clone();
    changed["entity_id"] = "urn:example:idp".into();
    world.expect(one("saml-profiles"), there);
    world.expect(put("saml-profiles", &changed), changed);
    let run = world.run(&format!(
        "{saml_profiles} update {} --entity-id urn:example:idp --output json",
        id(1)
    ));
    assert_eq!(data(&run)["entity_id"], "urn:example:idp");
    world.done();
}

/// The vendor takes any text there. What is before an `@` alone is no user name, and may be the name of the profile.
#[test]
fn an_entity_id_that_is_no_address_is_shown_and_a_flag_takes_it() {
    let mut there = saml();
    there["entity_id"] = "staff@example.com".into();
    let saml_profiles = "firewalls identity saml-profiles";
    let world = done(World::new(2));
    world.expect(one("saml-profiles"), there.clone());
    let run = world.run(&format!("{saml_profiles} get {} --output json", id(1)));
    assert_eq!(data(&run), there);

    let mut changed = there.clone();
    changed["entity_id"] = "admins@example.com".into();
    world.expect(one("saml-profiles"), there);
    world.expect(put("saml-profiles", &changed), changed.clone());
    let update = format!("{saml_profiles} update {} --output json --entity-id", id(1));
    assert_eq!(
        data(&world.run(&format!("{update} admins@example.com"))),
        changed
    );

    // Without a scheme it can still be an address with something to hide.
    for address in [
        "user:invented-pass-1@idp.example",
        "idp.example/entity?idpid=invented-pass-1",
        "https://invented-pass-1@idp.example",
    ] {
        let error = failure(&world.run(&format!("{update} {address}")), 2);
        assert!(error.contains("`--entity-id` takes no address"), "{error}");
        assert!(!error.contains("invented-pass-1"), "{error}");
    }
    world.done();
}

/// The SDK reads no profile without an ID, and does not say which one it was.
#[test]
fn a_profile_without_an_id_fails_the_list_and_the_error_says_what_it_may_be() {
    let world = done(World::new(3));
    for (resource, vendors) in [
        ("auth-profiles", auth(&methods()[0])),
        ("kerberos-profiles", kerberos()),
        ("saml-profiles", saml()),
    ] {
        world.expect(
            texas(path(resource), "100", "0"),
            page(0, &[sent(&vendors)], 1),
        );
        let run = world.run(&format!(
            "firewalls identity {resource} list --folder Texas"
        ));
        let error = failure(&run, 1);
        assert!(error.contains("without an ID"), "{resource}: {error}");
    }
    world.done();
}

#[test]
fn help_says_what_was_tried() {
    let world = done(World::new(0));
    let tried = "every command here worked with one real tenant";
    for (words, says) in [
        ("", tried),
        (" auth-profiles", tried),
        (" kerberos-profiles list", tried),
        (" saml-profiles", tried),
        (
            " ldap-profiles",
            "gave the bind password back as another text",
        ),
        (" radius-profiles", tried),
        (" tacacs-profiles", tried),
    ] {
        let help = world.run(&format!("sase identity{words} --help"));
        assert_eq!(help.code(), Some(0), "{}", help.stderr_text());
        let text = help.stdout_text();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(text.contains(says), "{words}: {text}");
    }
    world.done();
}

#[test]
fn an_old_wording_names_the_new_form() {
    let world = done(World::new(0));
    for (old, new) in [
        ("identity auth-profiles list", "identity auth-profiles list"),
        (
            "id kerberos-server-profile backup",
            "identity kerberos-profiles export",
        ),
        (
            "identity saml-server-profiles load",
            "identity saml-profiles import",
        ),
        (
            "identity ldap-server-profile load",
            "identity ldap-profiles import",
        ),
        (
            "identity radius-server-profile load",
            "identity radius-profiles import",
        ),
        (
            "identity tacacs-server-profile load",
            "identity tacacs-profiles import",
        ),
    ] {
        let error = failure(&world.run(&format!("strata {old}")), 2);
        let now = format!("is now `scm firewalls {new}` or `scm sase {new}`");
        assert!(error.contains(&now), "{old}: {error}");
        assert!(!error.contains("still to come"), "{old}: {error}");
    }
    world.done();
}
