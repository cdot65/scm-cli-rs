//! `scm doctor`: what it reports for a machine that is set up, and for each thing that can be wrong.

use std::fs::{self, Permissions};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use scm_cli_test_harness::{
    Expect, Fixture, HarnessError, Reply, Run, Runner, Sandbox, Signal, TestTenant,
};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_scm");
const TOKEN: &str = "/oauth2/access_token";
const GROUPS: &str = "/tenancy/v1/tenant_service_groups";

fn doctor<'a>(sandbox: &'a Sandbox, args: &[&str]) -> Runner<'a> {
    Runner::new(sandbox, SCM).args(["doctor"]).args(args)
}

/// Registers `tenant` as `name`, with its token and SASE endpoints on this machine.
fn register(
    sandbox: &Sandbox,
    name: &str,
    tenant: &TestTenant,
    token: &str,
    sase: &str,
) -> Result<PathBuf, HarnessError> {
    let file = format!(
        "name = \"{name}\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
         [endpoints]\ntoken = \"{token}\"\nsase = \"{sase}\"\n",
        tenant.tsg_id, tenant.client_id, tenant.client_secret
    );
    sandbox.write_config("selected-tenant", format!("{name}\n"))?;
    sandbox.write_config(format!("tenants/{name}.toml"), file)
}

/// A sandbox in which the selected tenant `lab` is one of the fixture's.
fn set_up(fixture: &Fixture) -> Result<(Sandbox, TestTenant), HarnessError> {
    let (sandbox, tenant) = (Sandbox::new()?, fixture.tenant());
    register(
        &sandbox,
        "lab",
        &tenant,
        &fixture.token_url(),
        &fixture.url(),
    )?;
    Ok((sandbox, tenant))
}

/// The one request to the API that doctor makes.
fn groups(tenant: &TestTenant) -> Expect {
    Expect::get(GROUPS).bearer(&tenant.access_token)
}

fn healthy() -> Reply {
    Reply::json(200, json!({"items": [], "count": 0}))
}

fn seen(fixture: &Fixture) -> Vec<String> {
    let requests = fixture.requests();
    let lines = requests
        .iter()
        .map(|r| format!("{} {}", r.method(), r.path()));
    lines.collect()
}

/// Each check of a JSON report as `name status`, and the detail of the first one that failed.
#[track_caller]
fn read(run: &Run) -> (Vec<String>, String) {
    let report: Value = serde_json::from_slice(run.stdout())
        .unwrap_or_else(|error| panic!("{error}: {}", run.stderr_text()));
    let text = |check: &Value, key: &str| check[key].as_str().unwrap_or("?").to_owned();
    let checks: Vec<&Value> = report.as_array().into_iter().flatten().collect();
    for check in &checks {
        let keys: Vec<_> = check.as_object().into_iter().flatten().collect();
        assert_eq!(keys.len(), 3, "{check}");
        assert!(!text(check, "detail").is_empty(), "{check}");
    }
    let lines = checks
        .iter()
        .map(|check| format!("{} {}", text(check, "name"), text(check, "status")));
    let failed = checks.iter().find(|check| check["status"] == "failed");
    (
        lines.collect(),
        failed
            .map(|check| text(check, "detail"))
            .unwrap_or_default(),
    )
}

/// Runs doctor, checks that exactly `name` failed and the checks after it were skipped, and returns
/// the detail.
#[track_caller]
fn fails(runner: Runner<'_>, name: &str) -> String {
    let run = runner.args(["--output", "json"]).run();
    let run = run.unwrap_or_else(|error| panic!("{error}"));
    let (checks, detail) = read(&run);
    let names = ["version", "configuration", "tenant", "token", "api"];
    let at = names.iter().position(|other| *other == name);
    let expected: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(index, name)| match at.map(|at| index.cmp(&at)) {
            Some(std::cmp::Ordering::Less) => format!("{name} ok"),
            Some(std::cmp::Ordering::Equal) => format!("{name} failed"),
            _ => format!("{name} skipped"),
        })
        .collect();
    assert_eq!(checks, expected, "{detail}");
    assert_eq!(run.code(), Some(1));
    assert_eq!(run.stderr_text(), format!("error: failed checks: {name}\n"));
    detail
}

/// Runs doctor against a token endpoint that gives `reply`.
#[track_caller]
fn token_fails(reply: Reply) -> String {
    let fixture = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
    let (sandbox, tenant) = set_up(&fixture).unwrap_or_else(|error| panic!("{error}"));
    fixture.expect(
        Expect::post(TOKEN)
            .oauth_client(&tenant.client_id, &tenant.client_secret)
            .any_body(),
        reply,
    );
    let detail = fails(doctor(&sandbox, &[]), "token");
    assert_eq!(seen(&fixture), [format!("POST {TOKEN}")]);
    assert!(detail.starts_with(&fixture.token_url()), "{detail}");
    assert!(!detail.contains(&tenant.client_secret), "{detail}");
    detail
}

/// Runs doctor against an API that gives `reply` to a signed-in request.
#[track_caller]
fn api_fails(reply: Reply) -> String {
    let fixture = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
    let (sandbox, tenant) = set_up(&fixture).unwrap_or_else(|error| panic!("{error}"));
    fixture.expect_token(&tenant);
    fixture.expect(groups(&tenant), reply);
    let detail = fails(doctor(&sandbox, &[]), "api");
    assert_eq!(
        seen(&fixture),
        [format!("POST {TOKEN}"), format!("GET {GROUPS}")]
    );
    assert!(detail.starts_with(&fixture.url()), "{detail}");
    assert!(!detail.contains(&tenant.access_token), "{detail}");
    detail
}

#[test]
fn every_check_passes_on_a_machine_that_is_set_up() {
    let fixture = Fixture::start().unwrap();
    let (sandbox, tenant) = set_up(&fixture).unwrap();
    fixture.expect_token(&tenant);
    fixture.expect(groups(&tenant), healthy());

    let run = doctor(&sandbox, &["--output", "json"]).run().unwrap();

    assert_eq!(run.code(), Some(0), "{}", run.stdout_text());
    assert_eq!(run.stderr(), b"");
    let folder = sandbox.config_home().join("scm-cli");
    assert_eq!(
        serde_json::from_slice::<Value>(run.stdout()).unwrap(),
        json!([
            {"name": "version", "status": "ok", "detail": env!("CARGO_PKG_VERSION")},
            {"name": "configuration", "status": "ok",
             "detail": format!("{} is private", folder.display())},
            {"name": "tenant", "status": "ok",
             "detail": format!("lab, TSG {}", tenant.tsg_id)},
            {"name": "token", "status": "ok",
             "detail": format!("{} gave an access token", fixture.token_url())},
            {"name": "api", "status": "ok", "detail": format!("{} answered", fixture.url())},
        ])
    );
    assert_eq!(
        seen(&fixture),
        [format!("POST {TOKEN}"), format!("GET {GROUPS}")]
    );
    fixture.verify().unwrap();
}

#[test]
fn people_see_a_block_or_a_row_for_each_check() {
    let sandbox = Sandbox::new().unwrap();
    let pretty = doctor(&sandbox, &[]).run().unwrap();
    assert_eq!(pretty.code(), Some(1));
    let text = pretty.stdout_text();
    assert!(
        text.starts_with("Check:  version\nStatus: ok\nDetail: "),
        "{text}"
    );
    assert_eq!(text.matches("Status: skipped\n").count(), 3, "{text}");

    let table = doctor(&sandbox, &["--output", "table"]).run().unwrap();
    let text = table.stdout_text();
    assert_eq!(text.lines().count(), 6, "{text}");
    assert!(
        text.starts_with("Check          Status   Detail\n"),
        "{text}"
    );
}

#[test]
fn airs_doctor_is_scm_doctor() {
    let fixture = Fixture::start().unwrap();
    let (sandbox, tenant) = set_up(&fixture).unwrap();
    for _ in 0..2 {
        fixture.expect_token(&tenant);
        fixture.expect(groups(&tenant), healthy());
    }
    let scm = doctor(&sandbox, &[]).run().unwrap();
    let airs = doctor(&sandbox, &[]).through_airs_link().run().unwrap();
    assert_eq!(airs.code(), Some(0), "{}", airs.stdout_text());
    assert_eq!(airs.stdout_text(), scm.stdout_text());

    let empty = Sandbox::new().unwrap();
    let detail = fails(doctor(&empty, &[]).through_airs_link(), "configuration");
    for command in ["`airs tenant add`", "`airs workflows migrate-to-scm-cli`"] {
        assert!(detail.contains(command), "{detail}");
    }
    fixture.verify().unwrap();
}

#[test]
fn the_tenant_flag_chooses_the_tenant() {
    let fixture = Fixture::start().unwrap();
    let (sandbox, tenant) = set_up(&fixture).unwrap();
    // Selected now, and nothing listens there.
    register(
        &sandbox,
        "other",
        &fixture.tenant(),
        "http://127.0.0.1:9/token",
        "http://127.0.0.1:9",
    )
    .unwrap();
    fixture.expect_token(&tenant);
    fixture.expect(groups(&tenant), healthy());

    let run = doctor(&sandbox, &["--tenant", "lab"]).run().unwrap();
    assert_eq!(run.code(), Some(0), "{}", run.stdout_text());
    fixture.verify().unwrap();

    let detail = fails(doctor(&sandbox, &["--tenant", "invented-typo"]), "tenant");
    assert!(detail.contains("registered: lab, other"), "{detail}");
    assert!(!detail.contains("invented-typo"), "{detail}");
}

#[test]
fn without_a_folder_doctor_says_how_to_start_and_creates_nothing() {
    let sandbox = Sandbox::new().unwrap();
    let detail = fails(doctor(&sandbox, &[]), "configuration");
    assert!(detail.contains("scm-cli: does not exist"), "{detail}");
    for command in ["`scm tenant add`", "`scm workflows migrate-to-scm-cli`"] {
        assert!(detail.contains(command), "{detail}");
    }
    assert_eq!(fs::read_dir(sandbox.config_home()).unwrap().count(), 0);

    let no_home = doctor(&sandbox, &[])
        .without_home()
        .config_home(None::<&str>);
    let detail = fails(no_home, "configuration");
    assert!(detail.contains("set HOME"), "{detail}");
}

#[test]
fn a_folder_or_file_that_others_can_open_is_named_and_not_repaired() {
    for (path, mode, private) in [
        ("", 0o755, "0700"),
        ("tenants", 0o750, "0700"),
        ("tenants/lab.toml", 0o644, "0600"),
        ("selected-tenant", 0o640, "0600"),
    ] {
        let fixture = Fixture::start().unwrap();
        let (sandbox, _) = set_up(&fixture).unwrap();
        let path = sandbox.config_home().join("scm-cli").join(path);
        fs::set_permissions(&path, Permissions::from_mode(mode)).unwrap();

        let detail = fails(doctor(&sandbox, &[]), "configuration");

        let shown = path.display().to_string();
        assert!(detail.contains(shown.trim_end_matches('/')), "{detail}");
        assert!(detail.contains(private), "{detail}");
        let after = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(after & 0o777, mode, "{shown}");
        fixture.verify().unwrap();
    }
}

/// Everything that is wrong is listed, and a tenant that works in spite of it is still checked.
#[test]
fn files_that_this_tenant_does_not_need_do_not_stop_its_checks() {
    let fixture = Fixture::start().unwrap();
    let (sandbox, tenant) = set_up(&fixture).unwrap();
    let others = ["tenants/one.toml", "tenants/two.toml", "lock"];
    for name in others {
        let file = sandbox.write_config(name, "").unwrap();
        fs::set_permissions(file, Permissions::from_mode(0o644)).unwrap();
    }
    fixture.expect_token(&tenant);
    fixture.expect(groups(&tenant), healthy());

    let run = doctor(&sandbox, &["--output", "json"]).run().unwrap();

    let (checks, detail) = read(&run);
    assert_eq!(
        checks,
        [
            "version ok",
            "configuration failed",
            "tenant ok",
            "token ok",
            "api ok"
        ]
    );
    for name in others {
        assert!(detail.contains(&format!("/{name}: ")), "{detail}");
    }
    assert_eq!(run.code(), Some(1));
    fixture.verify().unwrap();
}

#[test]
fn a_tenant_that_cannot_be_used_is_explained() {
    let sandbox = Sandbox::new().unwrap();
    sandbox.write_config("lock", "").unwrap();
    let detail = fails(doctor(&sandbox, &[]), "tenant");
    assert!(detail.contains("no tenant is registered"), "{detail}");
    let copy = "`scm workflows migrate-to-scm-cli`";
    assert!(detail.contains(copy), "{detail}");

    let file = sandbox
        .write_config("tenants/lab.toml", "client_secret = \"invented-s3cret\"\n")
        .unwrap();
    let detail = fails(doctor(&sandbox, &[]), "tenant");
    assert!(detail.contains("no tenant is selected"), "{detail}");

    sandbox.write_config("selected-tenant", "lab\n").unwrap();
    let detail = fails(doctor(&sandbox, &[]), "tenant");
    assert!(detail.contains(&file.display().to_string()), "{detail}");
    assert!(detail.contains("`name` is missing"), "{detail}");
    assert!(!detail.contains("invented-s3cret"), "{detail}");
}

#[test]
fn a_wrong_secret_is_not_the_same_as_a_tenant_that_is_closed_to_the_account() {
    // An answer may say anything, a secret included, so none of it is shown.
    let refused = json!({"error": "invalid_client", "error_description": "s3cret-answer"});
    let wrong = token_fails(Reply::json(401, refused.clone()));
    assert!(wrong.contains("refused the client ID"), "{wrong}");
    assert!(wrong.contains("(HTTP 401)"), "{wrong}");
    assert!(wrong.contains("`scm tenant update`"), "{wrong}");

    let closed = token_fails(Reply::json(403, refused));
    assert!(closed.contains("(HTTP 403)"), "{closed}");
    assert!(!closed.contains("refused the client ID"), "{closed}");
    assert!(!wrong.contains("s3cret") && !closed.contains("s3cret"));
}

#[test]
fn a_token_endpoint_that_is_broken_is_not_a_wrong_secret() {
    let down = token_fails(Reply::json(503, json!({})));
    assert!(down.contains("returned an error (HTTP 503)"), "{down}");
    for malformed in [
        Reply::empty(200).body("<html>Sign in</html>"),
        Reply::json(200, json!({"token": "s3cret-answer"})),
    ] {
        let detail = token_fails(malformed);
        assert!(detail.contains("does not understand"), "{detail}");
        assert!(!detail.contains("s3cret"), "{detail}");
    }
}

#[test]
fn the_api_tells_an_unknown_token_from_a_missing_permission() {
    let unknown = api_fails(Reply::json(401, json!({"error": "s3cret-answer"})));
    assert!(
        unknown.contains("did not accept the credentials"),
        "{unknown}"
    );
    assert!(unknown.contains("(HTTP 401)"), "{unknown}");
    assert!(unknown.contains("may not belong together"), "{unknown}");
    let forbidden = api_fails(Reply::json(403, json!({"error": "s3cret-answer"})));
    assert!(forbidden.contains("not allowed"), "{forbidden}");
    assert!(forbidden.contains("(HTTP 403)"), "{forbidden}");
    assert!(
        forbidden.contains("ask who manages the tenant"),
        "{forbidden}"
    );
    assert!(!unknown.contains("s3cret") && !forbidden.contains("s3cret"));
}

#[test]
fn an_api_that_is_broken_fails_after_one_request() {
    for status in [500, 503] {
        let detail = api_fails(Reply::json(status, json!({"error": "s3cret-answer"})));
        assert!(detail.contains(&format!("(HTTP {status})")), "{detail}");
        assert!(!detail.contains("s3cret"), "{detail}");
    }
    for reply in [
        Reply::empty(200).body("<html></html>"),
        Reply::empty(204),
        Reply::json(200, json!({})),
        Reply::json(200, json!({"error": "s3cret-answer"})),
        Reply::json(200, json!({"items": null})),
    ] {
        let detail = api_fails(reply);
        assert!(detail.contains("does not understand"), "{detail}");
        assert!(!detail.contains("s3cret"), "{detail}");
    }
}

#[test]
fn an_endpoint_that_has_no_such_page_may_be_the_wrong_one() {
    for status in [404, 405] {
        let token = token_fails(Reply::json(status, json!({})));
        assert!(
            token.contains("`scm tenant update --token-endpoint`"),
            "{token}"
        );
        let api = api_fails(Reply::json(status, json!({})));
        assert!(api.contains("`scm tenant update --sase-endpoint`"), "{api}");
    }
}

/// The other host never hears from scm, so it cannot get the credentials.
#[test]
fn a_redirect_to_another_host_is_not_followed() {
    let other = Fixture::start().unwrap();
    for status in [302, 307, 308] {
        let redirect =
            |path: &str| Reply::empty(status).header("location", format!("{}{path}", other.url()));
        for detail in [token_fails(redirect(TOKEN)), api_fails(redirect(GROUPS))] {
            assert!(detail.contains("redirect"), "{detail}");
            assert!(!detail.contains(&other.url()), "{detail}");
        }
    }
    assert!(seen(&other).is_empty());
    other.verify().unwrap();
}

#[test]
fn a_host_that_cannot_be_reached_is_named() {
    // Nothing listens on this port any more, but the open connection keeps it, so no listener of another
    // test gets it. The port of `client` would not do: Linux may give that one to `scm` as its own.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let client = TcpStream::connect(address).unwrap();
    let (held, _) = listener.accept().unwrap();
    drop(listener);
    let nobody = format!("http://{address}");
    let fixture = Fixture::start().unwrap();
    let (sandbox, tenant) = (Sandbox::new().unwrap(), fixture.tenant());

    register(
        &sandbox,
        "lab",
        &tenant,
        &format!("{nobody}/token"),
        &nobody,
    )
    .unwrap();
    let detail = fails(doctor(&sandbox, &[]), "token");
    assert!(detail.starts_with(&format!("{nobody}/token: ")), "{detail}");
    assert!(detail.contains("could not be reached"), "{detail}");
    assert!(detail.contains("; check the address"), "{detail}");

    register(&sandbox, "lab", &tenant, &fixture.token_url(), &nobody).unwrap();
    fixture.expect_token(&tenant);
    let detail = fails(doctor(&sandbox, &[]), "api");
    assert!(detail.starts_with(&format!("{nobody}: ")), "{detail}");
    assert!(detail.contains("could not be reached"), "{detail}");
    assert!(detail.contains("; check the address"), "{detail}");
    fixture.verify().unwrap();
    drop((client, held));
}

/// The harness sets the proxy variables, with only 127.0.0.1, localhost and ::1 in `NO_PROXY`. Its
/// proxy fails the run if it is asked for anything.
#[test]
fn a_proxy_never_gets_the_credentials_for_an_http_endpoint() {
    let fixture = Fixture::start().unwrap();
    let (sandbox, tenant) = (Sandbox::new().unwrap(), fixture.tenant());
    let proxied = "http://127.0.0.2:9";

    let token = format!("{proxied}/token");
    register(&sandbox, "lab", &tenant, &token, &fixture.url()).unwrap();
    let detail = fails(doctor(&sandbox, &[]), "token");
    assert!(detail.contains(proxied), "{detail}");
    assert!(detail.contains("add 127.0.0.2 to NO_PROXY"), "{detail}");

    register(&sandbox, "lab", &tenant, &fixture.token_url(), proxied).unwrap();
    fixture.expect_token(&tenant);
    let detail = fails(doctor(&sandbox, &[]), "api");
    assert!(detail.contains(proxied), "{detail}");
    assert!(detail.contains("add 127.0.0.2 to NO_PROXY"), "{detail}");
    fixture.verify().unwrap();
}

/// The server answers a TLS greeting with plain text. Nothing but the greeting may reach it.
#[test]
fn a_failed_tls_handshake_sends_no_credentials() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("https://{}", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut received = vec![0; 16 * 1024];
        let length = stream.read(&mut received).unwrap();
        received.truncate(length);
        stream
            .write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n")
            .unwrap();
        // The client may close the connection with an error.
        let _ = stream.read_to_end(&mut received);
        received
    });
    let fixture = Fixture::start().unwrap();
    let (sandbox, tenant) = (Sandbox::new().unwrap(), fixture.tenant());
    register(&sandbox, "lab", &tenant, &format!("{url}/token"), &url).unwrap();

    let detail = fails(doctor(&sandbox, &[]), "token");

    assert!(detail.contains("could not be reached"), "{detail}");
    assert!(detail.contains("certificate"), "{detail}");
    let received = server.join().unwrap();
    // The first byte of a TLS handshake record.
    assert_eq!(received.first(), Some(&22));
    let received = String::from_utf8_lossy(&received).to_lowercase();
    assert!(!received.contains("authorization") && !received.contains("basic"));
    fixture.verify().unwrap();
}

/// macOS asks its Keychain about certificates and ignores both variables.
#[cfg(not(target_os = "macos"))]
#[test]
fn without_root_certificates_doctor_says_so() {
    let fixture = Fixture::start().unwrap();
    let (sandbox, _) = set_up(&fixture).unwrap();
    fs::write(sandbox.home().join("empty.pem"), "").unwrap();
    // Either variable replaces the certificates of the system, so it may be the cause.
    for (variable, path) in [
        ("SSL_CERT_FILE", "empty.pem"),
        ("SSL_CERT_FILE", "missing"),
        ("SSL_CERT_DIR", "missing"),
    ] {
        let path = sandbox.home().join(path);
        let detail = fails(doctor(&sandbox, &[]).env(variable, path), "token");
        assert!(detail.contains("root certificates"), "{detail}");
        assert!(detail.contains(variable), "{detail}");
    }
    fixture.verify().unwrap();
}

#[test]
fn a_signal_stops_doctor_while_a_server_is_slow() {
    for (signal, code) in [(Signal::Interrupt, 130), (Signal::Terminate, 143)] {
        for slow in ["token", "api"] {
            let fixture = Fixture::start().unwrap();
            let (sandbox, tenant) = set_up(&fixture).unwrap();
            let requests = if slow == "token" {
                fixture.expect(
                    Expect::post(TOKEN)
                        .any_body()
                        .oauth_client(&tenant.client_id, &tenant.client_secret),
                    Reply::stall(),
                );
                1
            } else {
                fixture.expect_token(&tenant);
                fixture.expect(groups(&tenant), Reply::stall());
                2
            };
            let running = doctor(&sandbox, &["--output", "json"]).start().unwrap();
            fixture
                .wait_for_requests(requests, Duration::from_secs(20))
                .unwrap();
            running.signal(signal).unwrap();
            let run = running.finish().unwrap();

            assert_eq!((run.code(), run.signal()), (Some(code), None), "{slow}");
            assert_eq!(run.stdout(), b"", "{slow}");
            assert_eq!(run.stderr_text(), "error: interrupted\n", "{slow}");
            fixture.verify().unwrap();
        }
    }
}

#[test]
fn a_server_that_never_answers_is_given_up() {
    let started = Instant::now();
    let detail = token_fails(Reply::stall());
    assert!(detail.contains("took too long"), "{detail}");
    // 15 seconds, and some for a busy machine.
    let waited = started.elapsed().as_secs();
    assert!((15..22).contains(&waited), "{waited}");
}

#[test]
fn neither_the_output_nor_the_trace_shows_a_secret() {
    let fixture = Fixture::start().unwrap();
    let (sandbox, tenant) = set_up(&fixture).unwrap();
    fixture.expect_token(&tenant);
    fixture.expect(groups(&tenant), healthy());

    let run = doctor(&sandbox, &["--debug"]).run().unwrap();

    assert_eq!(run.code(), Some(0), "{}", run.stdout_text());
    let traces = sandbox.home().join(".local/state/scm-cli/traces");
    let entry = fs::read_dir(traces).unwrap().next().unwrap().unwrap();
    let trace = fs::read_to_string(entry.path()).unwrap();
    assert!(
        trace.contains("\"scm doctor\"") && trace.contains(GROUPS),
        "{trace}"
    );
    for text in [&*run.stdout_text(), &*run.stderr_text(), &trace] {
        for secret in [&tenant.client_secret, &tenant.access_token] {
            assert!(!text.contains(secret.as_str()));
        }
    }
    fixture.verify().unwrap();
}
