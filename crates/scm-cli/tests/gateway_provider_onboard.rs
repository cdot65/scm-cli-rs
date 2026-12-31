//! `scm workflows gateway-provider-onboard` against the fixture: the look-ups, each step with a refusal and with a
//! lost answer, and the commands that it prints, which a shell then runs. The question and the hidden prompt are
//! tested in `crates/scm-cli-probe/tests/gateway_provider_onboard.rs`.

use std::fs;
use std::time::Duration;

use scm_cli_test_harness::{
    Expect, Fixture, HarnessError, Reply, Run, Runner, Sandbox, Signal, TestTenant,
};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_scm");
const ALLOWLIST: &str = "/ai_gw/admin/v2/egress-allowlist";
const INTEGRATIONS: &str = "/ai_gw/admin/v2/integrations";
const CATALOG: &str = "/ai_gw/admin/v2/utils/static-resources/ai-providers";
const PROVIDERS: &str = "/ai_gw/v2/providers";
const GATEWAY_WORKSPACES: &str = "/ai_gw/v2/workspaces";
const WORKSPACES: &str = "/airs/workspace/v1/workspaces";

const ENTRY: &str = "1b000000-0000-4000-8000-000000000001";
const FERRY: &str = "1a000000-0000-4000-8000-000000000001";
const BARGE: &str = "1a000000-0000-4000-8000-000000000002";
const TERN: &str = "a0000000-0000-4000-8000-000000000001";
const QUAY: &str = "5e000000-0000-4000-8000-00000000000a";
const SLIP: &str = "5e000000-0000-4000-8000-00000000000b";
/// A workspace that already uses the integration.
const YARD: &str = "5e000000-0000-4000-8000-00000000000c";
const KEY: &str = "tern-s3cret-key-0815";
const HOST: &str = "models.ferry.example";

const AGAIN: &str = "scm workflows gateway-provider-onboard --ai-provider tern --integration-name 'Night ferry' \
                     --slug night-ferry --base-url https://models.ferry.example:8443/v1 --bind-workspace \
                     5e000000-0000-4000-8000-00000000000a --model tern-small --tenant lab";
const GO_ON: &str = "scm workflows gateway-provider-onboard --existing-integration \
                     1a000000-0000-4000-8000-000000000001 --bind-workspace 5e000000-0000-4000-8000-00000000000a \
                     --model tern-small --global-access false --tenant lab";
const LOOK: &str = "scm airs gateway integrations get night-ferry --tenant lab";
const LIST_MODELS: &str =
    "scm airs gateway integrations list-models 1a000000-0000-4000-8000-000000000001 --tenant lab";
const LIST_PROVIDERS: &str =
    "scm airs gateway providers list --workspace 5e000000-0000-4000-8000-00000000000a --tenant lab";
const MAKE_PROVIDER: &str = "scm airs gateway providers create --workspace 5e000000-0000-4000-8000-00000000000a \
                             --name 'Night ferry' --slug night-ferry --integration \
                             1a000000-0000-4000-8000-000000000001 --tenant lab";
const TRY: &str = "scm airs gateway inference chat 'Name three rivers in Peru.' --model @night-ferry/tern-small \
                   --tenant lab";

/// A new integration on a host of its own, for one workspace.
const NEW: [&str; 13] = [
    "--ai-provider",
    "tern",
    "--integration-name",
    "Night ferry",
    "--slug",
    "night-ferry",
    "--base-url",
    "https://models.ferry.example:8443/v1",
    "--bind-workspace",
    QUAY,
    "--model",
    "tern-small",
    "--key-stdin",
];
const EXISTING: [&str; 6] = [
    "--existing-integration",
    "night-ferry",
    "--bind-workspace",
    QUAY,
    "--model",
    "tern-small",
];

struct World {
    sandbox: Sandbox,
    fixture: Fixture,
    tenant: TestTenant,
}

impl World {
    /// The program will sign in `sign_ins` times.
    fn new(sign_ins: usize) -> Self {
        let (sandbox, fixture) = (done(Sandbox::new()), done(Fixture::start()));
        let tenant = fixture.tenant();
        fixture.secret(KEY);
        let file = format!(
            "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
             [inference]\napi_key = \"gull-inference-key-77\"\n\
             [endpoints]\ntoken = \"{}\"\napps = \"{url}\"\nsase = \"{url}\"\ninference = \"{url}/v1\"\n",
            tenant.tsg_id,
            tenant.client_id,
            tenant.client_secret,
            fixture.token_url(),
            url = fixture.url(),
        );
        done(sandbox.write_config("tenants/lab.toml", file));
        done(sandbox.write_config("selected-tenant", "lab\n"));
        let world = Self {
            sandbox,
            fixture,
            tenant,
        };
        world.signs_in(sign_ins);
        world
    }

    fn signs_in(&self, times: usize) {
        for _ in 0..times {
            self.fixture.expect_token(&self.tenant);
        }
    }

    fn expect(&self, expect: Expect, reply: Reply) {
        let expect = expect.bearer(&self.tenant.access_token);
        self.fixture.expect(expect, reply);
    }

    fn reads(&self, path: &str, answer: Value) {
        self.expect(Expect::get(path), Reply::json(200, answer));
    }

    fn pages(&self, path: &str, items: &[Value]) {
        let page = Expect::get(path)
            .query("current_page", "0")
            .query("page_size", "100");
        let answer = json!({"object": "list", "total": items.len(), "data": items});
        self.expect(page, Reply::json(200, answer));
    }

    fn catalog(&self) {
        let tern = json!({"id": TERN, "slug": "tern", "name": "Tern", "status": "active"});
        self.reads(CATALOG, json!({"success": true, "data": [tern]}));
    }

    fn gateway_workspaces(&self) {
        let workspaces = [
            (QUAY, "Quay", "ws-quay"),
            (SLIP, "Slip", "ws-slip"),
            (YARD, "Yard", "ws-yard"),
        ];
        let workspaces = workspaces.map(|(id, name, slug)| {
            json!({
                "id": id, "slug": slug, "name": name, "icon": null, "description": null,
                "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
                "is_default": 0, "status": "active", "scope_name": "ferries", "object": "workspace",
            })
        });
        let answer = json!({"object": "list", "total": 3, "has_more": false, "data": workspaces});
        self.reads(GATEWAY_WORKSPACES, answer);
    }

    /// What the Workspace Service has under this name.
    fn named(&self, name: &str, items: &[Value]) {
        let named = Expect::get(WORKSPACES)
            .query("exact_name", name)
            .query("limit", "100")
            .query("offset", "0");
        let count = items.len();
        let answer = json!({"workspaces": items, "total_count": count, "limit": 100, "offset": 0});
        self.expect(named, Reply::json(200, answer));
    }

    fn allowlist(&self, domains: &[&str]) {
        let entries = domains.iter().enumerate().map(|(index, domain)| {
            let mut entry = entry(domain);
            entry["id"] = format!("1b000000-0000-4000-8000-0000000000{index:02}").into();
            entry
        });
        let entries: Vec<Value> = entries.collect();
        self.pages(ALLOWLIST, &entries);
    }

    fn providers(&self, workspace: &str, items: &[Value]) {
        let answer = json!({"object": "list", "total": items.len(), "data": items});
        self.providers_reply(workspace, Reply::json(200, answer));
    }

    fn providers_reply(&self, workspace: &str, reply: Reply) {
        self.expect(
            Expect::get(PROVIDERS).query("workspace_id", workspace),
            reply,
        );
    }

    /// Everything that is read before the first change of [`NEW`].
    fn is_free(&self) {
        self.catalog();
        self.pages(INTEGRATIONS, &[integration(BARGE, "Barge", "barge")]);
        self.gateway_workspaces();
        self.providers(QUAY, &[]);
        self.allowlist(&["other.example"]);
    }

    fn allows(&self, reply: Reply) {
        let body = json!({"domain": HOST});
        self.expect(Expect::post(ALLOWLIST).json(body), reply);
    }

    fn allowed(&self) {
        self.allows(Reply::json(200, json!({"id": ENTRY})));
        self.reads(&format!("{ALLOWLIST}/{ENTRY}"), entry(HOST));
    }

    fn makes(&self, reply: Reply) {
        let body = json!({
            "organisation_id": self.tenant.tsg_id, "ai_provider_id": TERN, "name": "Night ferry",
            "slug": "night-ferry", "key": KEY, "create_default_provider": false,
            "configurations": {"custom_host": "https://models.ferry.example:8443/v1"},
        });
        self.expect(Expect::post(INTEGRATIONS).json(body), reply);
    }

    fn made(&self) {
        self.makes(Reply::json(
            200,
            json!({"id": FERRY, "slug": "night-ferry"}),
        ));
        let mut ferry = ferry();
        ferry["configurations"] = json!({"custom_host": "https://models.ferry.example:8443/v1"});
        self.reads(&format!("{INTEGRATIONS}/{FERRY}"), ferry);
    }

    /// It is found by its slug.
    fn is_there(&self) {
        self.pages(INTEGRATIONS, &[ferry()]);
    }

    fn models(&self, answer: &Value) {
        self.reads(&models_path(), answer.clone());
    }

    /// Reads the models once for the plan and once more right before the request.
    fn sets_models(&self, before: &Value, body: Value, reply: Reply) {
        self.models(before);
        self.models(before);
        self.expect(Expect::put(models_path()).json(body), reply);
    }

    /// The change that [`NEW`] makes to the models of the AI provider.
    fn chooses(&self, reply: Reply) {
        self.sets_models(&all_on(), only_small(), reply);
    }

    fn chosen(&self) {
        self.chooses(ok());
        self.models(&small_on());
    }

    fn access(&self, answer: &Value) {
        self.reads(&access_path(), answer.clone());
    }

    fn sets_access(&self, before: &Value, workspace: &str, reply: Reply) {
        self.access(before);
        self.access(before);
        self.expect(Expect::put(access_path()).json(binds(workspace)), reply);
    }

    fn bound(&self, before: &[&str], workspace: &str) {
        self.sets_access(&access(before), workspace, ok());
        self.access(&access(&[before, &[workspace]].concat()));
    }

    fn start(&self, words: &[&str]) -> Runner<'_> {
        // With a trace, which must not have the key either.
        let start = [
            "workflows",
            "gateway-provider-onboard",
            "--debug",
            "--output",
            "json",
        ];
        let runner = Runner::new(&self.sandbox, SCM).args(start).args(words);
        runner.stdin(format!("{KEY}\n"))
    }

    #[track_caller]
    fn run(&self, words: &[&str]) -> Run {
        done(self.start(words).run())
    }

    /// Lets a shell run a command as it was printed.
    #[track_caller]
    fn types(&self, command: &str) -> Run {
        let script = format!("scm() {{ \"$0\" \"$@\"; }}\n{command}");
        let runner = Runner::new(&self.sandbox, "/bin/sh");
        done(runner.args(["-c", &script, SCM]).run())
    }

    #[track_caller]
    fn succeeds(&self, command: &str) {
        let run = self.types(command);
        assert_eq!(run.code(), Some(0), "{command}: {}", run.stderr_text());
    }

    /// Ends the test: the service got exactly the requests that were expected, and no trace has the key.
    #[track_caller]
    fn done(self) {
        let folder = self.sandbox.home().join(".local/state/scm-cli/traces");
        for file in fs::read_dir(folder).into_iter().flatten() {
            let text = file.and_then(|file| fs::read_to_string(file.path()));
            let text = text.unwrap_or_else(|error| panic!("{error}"));
            assert!(!text.contains(KEY), "{text}");
        }
        done(self.fixture.verify());
    }
}

#[track_caller]
fn done<T>(result: Result<T, HarnessError>) -> T {
    result.unwrap_or_else(|error| panic!("{error}"))
}

fn ok() -> Reply {
    Reply::json(200, json!({"success": true}))
}

fn refused(status: u16) -> Reply {
    // Without this header, HTTP 403 makes the SDK sign in again.
    Reply::json(status, json!({"message": "no"})).header("x-opa-decision", "false")
}

/// Nobody knows what the service did.
fn lost() -> Reply {
    Reply::empty(502)
}

fn models_path() -> String {
    format!("{INTEGRATIONS}/{FERRY}/models")
}

fn access_path() -> String {
    format!("{INTEGRATIONS}/{FERRY}/workspaces")
}

fn entry(domain: &str) -> Value {
    json!({
        "id": ENTRY, "organisation_id": ENTRY, "domain": domain, "description": null, "status": "active",
        "created_by": ENTRY, "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
        "object": "egress-allowlist",
    })
}

fn integration(id: &str, name: &str, slug: &str) -> Value {
    json!({
        "id": id, "organisation_id": id, "name": name, "slug": slug, "owner_id": id, "status": "active",
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z", "description": null,
        "type": "organisation", "workspace_id": null, "tags": null, "ai_provider_id": TERN,
        "object": "integration",
    })
}

fn ferry() -> Value {
    integration(FERRY, "Night ferry", "night-ferry")
}

fn model(slug: &str, enabled: bool) -> Value {
    json!({
        "slug": slug, "name": format!("Model {slug}"), "enabled": enabled, "is_custom": false,
        "is_finetune": null, "base_model_slug": null, "pricing_config": null,
    })
}

/// A real tenant sent no total.
fn models(models: &[Value], allow_all: bool) -> Value {
    json!({"object": "list", "models": models, "allow_all_models": allow_all})
}

/// As a new integration may begin.
fn all_on() -> Value {
    let all = [
        model("tern-small", false),
        model("tern-large", true),
        model("tern-old", false),
    ];
    models(&all, true)
}

fn small_on() -> Value {
    let all = [
        model("tern-small", true),
        model("tern-large", false),
        model("tern-old", false),
    ];
    models(&all, false)
}

fn row(slug: &str, enabled: bool) -> Value {
    json!({"slug": slug, "enabled": enabled, "is_custom": false})
}

fn only_small() -> Value {
    json!({
        "models": [row("tern-small", true), row("tern-large", false)], "allow_all_models": false,
    })
}

fn access_with(workspaces: &[&str], global: Value) -> Value {
    let rows = workspaces.iter().map(|id| {
        json!({
            "id": id, "enabled": true, "usage_limits": null, "rate_limits": null, "status": "active",
            "created_at": "2026-12-01T10:00:00Z", "last_updated_at": null, "last_reset_at": null,
        })
    });
    let rows: Vec<Value> = rows.collect();
    json!({"object": "list", "workspaces": rows, "global_workspace_access": global})
}

fn access(workspaces: &[&str]) -> Value {
    access_with(workspaces, json!({"enabled": false}))
}

/// The request that lets one more workspace use the integration, and asks for a provider there.
fn binds(workspace: &str) -> Value {
    json!({
        "workspaces": [{"id": workspace, "enabled": true}], "global_workspace_access": {"enabled": false},
        "override_existing_workspace_access": false, "create_default_provider": true,
        "default_provider_slug": "night-ferry",
    })
}

fn provider(slug: &str, integration: &str) -> Value {
    json!({
        "id": "1c000000-0000-4000-8000-000000000001", "name": "Night ferry", "slug": slug,
        "integration_id": integration, "note": null, "status": "active", "usage_limits": null,
        "rate_limits": [], "created_at": "2026-12-01T10:00:00Z", "expires_at": null, "object": "provider",
    })
}

/// The rows of the report.
#[track_caller]
fn report(run: &Run) -> Vec<Value> {
    serde_json::from_slice(run.stdout())
        .unwrap_or_else(|error| panic!("{error}: {}", run.stderr_text()))
}

/// What a column has in each row.
#[track_caller]
fn column(run: &Run, name: &str) -> Vec<String> {
    let report = report(run);
    let texts = report.iter().map(|step| step[name].as_str());
    texts
        .map(|text| text.unwrap_or_default().to_owned())
        .collect()
}

#[track_caller]
fn details(run: &Run) -> String {
    column(run, "detail").join("\n")
}

/// The commands in a message, which stand between backticks.
fn commands(run: &Run) -> Vec<String> {
    let text = run.stderr_text().into_owned();
    let quoted = text.split('`').skip(1).step_by(2);
    let commands = quoted.filter(|text| text.contains("scm ") && text.contains("--tenant"));
    commands.map(str::to_owned).collect()
}

/// Checks a run that a problem stopped in the middle.
#[track_caller]
fn stops(run: &Run, expected: &[&str], printed: &[&str]) {
    let error = run.stderr_text();
    assert_eq!(run.code(), Some(1), "{error}");
    assert_eq!(column(run, "result"), expected, "{error}");
    assert_eq!(commands(run), printed, "{error}");
    hides_the_key(run);
}

#[track_caller]
fn succeeds(run: &Run, expected: &[&str]) {
    let error = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{error}");
    assert_eq!(column(run, "result"), expected, "{error}");
    hides_the_key(run);
}

#[track_caller]
fn hides_the_key(run: &Run) {
    assert!(!run.stdout_text().contains(KEY), "{}", run.stdout_text());
    assert!(!run.stderr_text().contains(KEY), "{}", run.stderr_text());
}

/// Checks a run that stopped before it changed something.
#[track_caller]
fn changes_nothing(run: &Run, code: i32) -> String {
    let error = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(code), "{error}");
    assert_eq!(run.stdout_text(), "");
    hides_the_key(run);
    error
}

#[track_caller]
fn says(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "`{part}` is missing: {text}");
    }
}

// A new integration.

#[test]
fn every_step_is_done() {
    let world = World::new(3);
    world.is_free();
    world.allowed();
    world.made();
    world.chosen();
    world.bound(&[], QUAY);
    world.providers(QUAY, &[provider("night-ferry", FERRY)]);
    let run = world.run(&NEW);
    succeeds(&run, &["done"; 5]);
    let steps = column(&run, "step").join("\n");
    says(
        &steps,
        &[HOST, "Night ferry", "models", "Quay", "the provider"],
    );
    says(
        &details(&run),
        &[
            FERRY,
            "disable the model tern-large",
            "no longer allow all models",
        ],
    );
    // The key is there, and no request went to a model: that costs money.
    assert_eq!(commands(&run), [TRY]);
    says(&run.stderr_text(), &["API key", "billed"]);

    world.expect_inference();
    // The answer is none of a model, but the command is one that scm takes, and it asks the right model.
    let run = world.types(TRY);
    assert_ne!(run.code(), Some(2), "{}", run.stderr_text());
    world.pages(INTEGRATIONS, &[ferry()]);
    world.reads(&format!("{INTEGRATIONS}/{FERRY}"), ferry());
    world.succeeds(LOOK);
    world.done();
}

impl World {
    fn expect_inference(&self) {
        let ask = Expect::post("/v1/chat/completions").any_body();
        self.fixture.expect(ask, refused(400));
    }
}

#[test]
fn a_dry_run_looks_and_asks_for_no_key() {
    let world = World::new(1);
    world.is_free();
    let words = [&NEW[..12], &["--dry-run"]].concat();
    let run = world.run(&words);
    succeeds(&run, &["would do"; 5]);
    says(&run.stderr_text(), &["dry run", "nothing changed"]);
    // Which models a new integration has, nobody knows before it is there.
    says(
        &details(&run),
        &["tern-small", "every other", "not known", "night-ferry"],
    );
    assert_eq!(commands(&run), [""; 0]);
    world.done();
}

#[test]
fn the_key_can_come_from_a_file_which_the_commands_name() {
    let world = World::new(2);
    let path = world.sandbox.home().join("tern key.txt");
    fs::write(&path, format!("{KEY}\n")).unwrap();
    let path = path.to_str().unwrap();
    world.is_free();
    world.allows(refused(403));
    let words = [&NEW[..12], &["--key-file", path]].concat();
    let run = world.run(&words);
    let again = AGAIN.replace(
        " --bind-workspace",
        &format!(" --key-file '{path}' --bind-workspace"),
    );
    stops(
        &run,
        &["failed", "not tried", "not tried", "not tried", "not tried"],
        &[&again],
    );
    says(&run.stderr_text(), &["nothing was made"]);

    world.signs_in(2);
    world.is_free();
    world.allowed();
    world.made();
    world.chosen();
    world.bound(&[], QUAY);
    world.providers(QUAY, &[provider("night-ferry", FERRY)]);
    world.succeeds(&again);
    world.done();
}

/// The key comes after everything that could stop the run, and nothing else asks.
#[test]
fn without_a_key_and_a_terminal_nothing_changes() {
    let world = World::new(1);
    world.is_free();
    let error = changes_nothing(&world.run(&NEW[..12]), 1);
    says(&error, &["no terminal", "nothing changed"]);
    world.done();
}

#[test]
fn an_entry_that_is_there_already_stays() {
    let world = World::new(1);
    world.catalog();
    world.pages(INTEGRATIONS, &[]);
    world.gateway_workspaces();
    world.providers(QUAY, &[]);
    world.allowlist(&["Models.Ferry.example"]);
    let run = world.run(&[&NEW[..], &["--dry-run"]].concat());
    succeeds(
        &run,
        &[
            "there already",
            "would do",
            "would do",
            "would do",
            "would do",
        ],
    );
    world.done();
}

/// Only the name of the host itself counts, and the report says so.
#[test]
fn a_wildcard_does_not_count() {
    let world = World::new(1);
    world.catalog();
    world.pages(INTEGRATIONS, &[]);
    world.gateway_workspaces();
    world.providers(QUAY, &[]);
    world.allowlist(&["*.ferry.example", "*.other.example"]);
    let run = world.run(&[&NEW[..], &["--dry-run"]].concat());
    succeeds(&run, &["would do"; 5]);
    let details = details(&run);
    says(&details, &["*.ferry.example", "wildcard"]);
    assert!(!details.contains("*.other.example"), "{details}");
    world.done();
}

#[test]
fn an_entry_that_is_not_active_stops_it() {
    let world = World::new(1);
    world.catalog();
    world.pages(INTEGRATIONS, &[]);
    world.gateway_workspaces();
    world.providers(QUAY, &[]);
    let mut idle = entry(HOST);
    idle["status"] = "archived".into();
    world.pages(ALLOWLIST, &[idle]);
    let error = changes_nothing(&world.run(&NEW), 1);
    says(&error, &["archived", HOST, "nothing changed"]);
    world.done();
}

#[test]
fn without_a_base_url_there_is_no_host_to_allow() {
    let world = World::new(2);
    let words = [&NEW[..6], &NEW[8..12], &["--dry-run"]].concat();
    let skips = [&NEW[..12], &["--skip-egress-allowlist", "--dry-run"]].concat();
    for (words, part) in [(words, "no `--base-url`"), (skips, "not looked at")] {
        world.catalog();
        world.pages(INTEGRATIONS, &[]);
        world.gateway_workspaces();
        world.providers(QUAY, &[]);
        let run = world.run(&words);
        succeeds(&run, &["would do"; 4]);
        says(&details(&run), &[part]);
    }
    world.done();
}

#[test]
fn a_base_url_has_to_be_an_address_with_the_name_of_a_host() {
    let world = World::new(0);
    for (address, part) in [
        ("https://ada:s3cret@models.ferry.example/v1", "a password"),
        ("https://models.ferry.example/v1?sig=s3cret", "a query"),
        ("https://models.ferry.example/v1#s3cret", "a fragment"),
        (
            "https://models.ferry.example/t/s3cretk4Jx9QmZ27vLpW8sTn3Rb6YcD1f",
            "in its path",
        ),
        (
            r"https://models.ferry.example\t\s3cretk4Jx9QmZ27vLpW8sTn3Rb6YcD1f",
            r"`\`",
        ),
        (
            "https://models.ferry.example/v1?sig=s3cret",
            "egress-allowlist create",
        ),
        ("models.ferry.example", "http"),
        ("ftp://models.ferry.example", "http"),
        ("https://", "http"),
        ("https://10.1.2.3/v1", "--skip-egress-allowlist"),
        ("https://10.1.2.3/v1", "egress-allowlist create"),
        ("https://[fd00::7]:8443/v1", "IPv6"),
        ("https://[fd00::7]:8443/v1", "--skip-egress-allowlist"),
        ("https://0x0a.1/v1", "name of a host"),
        ("https://fähre.example/v1", "xn--"),
        ("https://*.ferry.example/v1", "name of a host"),
        ("https://models.ferry.example./v1", "name of a host"),
    ] {
        let words = [&NEW[..6], &["--base-url", address], &NEW[8..]].concat();
        let error = changes_nothing(&world.run(&words), 2);
        says(&error, &["--base-url", part]);
        assert!(!error.contains("s3cret"), "{error}");
    }
    world.done();
}

/// Capitals mean nothing in the name of a host. The path keeps its own.
#[test]
fn a_host_is_sent_in_lower_case() {
    let world = World::new(2);
    world.is_free();
    world.allowed();
    let body = json!({
        "organisation_id": world.tenant.tsg_id, "ai_provider_id": TERN, "name": "Night ferry",
        "slug": "night-ferry", "key": KEY, "create_default_provider": false,
        "description": "For the crossing", "configurations": {"custom_host": "https://models.ferry.example/V1"},
    });
    world.expect(Expect::post(INTEGRATIONS).json(body), refused(400));
    let words = [
        &NEW[..6],
        &[
            "--base-url",
            "https://Models.FERRY.example/V1",
            "--description",
            "For the crossing",
        ],
        &NEW[8..],
    ];
    let run = world.run(&words.concat());
    let again = AGAIN.replace(
        "--base-url https://models.ferry.example:8443/v1",
        "--description 'For the crossing' --base-url https://models.ferry.example/V1",
    );
    stops(
        &run,
        &["done", "failed", "not tried", "not tried", "not tried"],
        &[&again],
    );
    world.done();
}

/// An address on a network of its own works if somebody else sees to the allowlist.
#[test]
fn an_ip_address_needs_the_flag_that_skips_the_allowlist() {
    let world = World::new(1);
    world.catalog();
    world.pages(INTEGRATIONS, &[]);
    world.gateway_workspaces();
    world.providers(QUAY, &[]);
    let words = [
        &NEW[..6],
        &["--base-url", "http://10.1.2.3:8080/v1"],
        &NEW[8..],
        &["--skip-egress-allowlist", "--dry-run"],
    ];
    succeeds(&world.run(&words.concat()), &["would do"; 4]);
    world.done();
}

#[test]
fn an_entry_with_a_lost_answer_is_not_known() {
    for reply in [lost(), refused(408)] {
        let world = World::new(2);
        world.is_free();
        world.allows(reply);
        let run = world.run(&NEW);
        stops(
            &run,
            &[
                "not known",
                "not tried",
                "not tried",
                "not tried",
                "not tried",
            ],
            &[AGAIN],
        );
        // It says how the key gets in, because the command does not have it.
        says(&run.stderr_text(), &["asks for the key"]);
        world.done();
    }
}

#[test]
fn an_integration_that_is_refused_leaves_the_entry() {
    let world = World::new(2);
    world.is_free();
    world.allowed();
    let no = Reply::json(400, json!({"error": {"code": "AB01"}})).header("x-opa-decision", "false");
    world.makes(no);
    let run = world.run(&NEW);
    stops(
        &run,
        &["done", "failed", "not tried", "not tried", "not tried"],
        &[AGAIN],
    );
    says(
        &run.stderr_text(),
        &["4 of 5 steps are not done", HOST, "stays"],
    );
    world.done();
}

#[test]
fn an_integration_with_a_lost_answer_is_not_known() {
    for reply in [lost(), refused(408)] {
        let world = World::new(2);
        world.is_free();
        world.allowed();
        world.makes(reply);
        let run = world.run(&NEW);
        let by_slug = GO_ON.replace(FERRY, "night-ferry");
        stops(
            &run,
            &["done", "not known", "not tried", "not tried", "not tried"],
            &[LOOK, &by_slug, AGAIN],
        );
        // It is there after all, and the second run goes on without another one.
        world.signs_in(2);
        world.is_there();
        world.gateway_workspaces();
        world.models(&small_on());
        world.access(&access(&[]));
        world.providers(QUAY, &[]);
        world.bound(&[], QUAY);
        world.providers(QUAY, &[provider("night-ferry", FERRY)]);
        world.succeeds(&by_slug);
        world.done();
    }
}

/// It has an ID, so nobody has to look for it by its slug.
#[test]
fn an_integration_that_cannot_be_read_again_is_there() {
    let world = World::new(2);
    world.is_free();
    world.allowed();
    world.makes(Reply::json(
        200,
        json!({"id": FERRY, "slug": "night-ferry"}),
    ));
    world.expect(Expect::get(format!("{INTEGRATIONS}/{FERRY}")), refused(403));
    let run = world.run(&NEW);
    let look = LOOK.replace("night-ferry", FERRY);
    stops(
        &run,
        &["done", "not known", "not tried", "not tried", "not tried"],
        &[&look, GO_ON],
    );
    world.done();
}

/// What came in the place of the ID may be a secret, and no command takes it.
#[test]
fn an_id_of_the_wrong_form_is_not_shown() {
    let world = World::new(2);
    world.is_free();
    world.allowed();
    let answer = json!({"id": "other-s3cret-value-99", "slug": "night-ferry"});
    world.makes(Reply::json(200, answer));
    let run = world.run(&NEW);
    let by_slug = GO_ON.replace(FERRY, "night-ferry");
    stops(
        &run,
        &["done", "not known", "not tried", "not tried", "not tried"],
        &[LOOK, &by_slug, AGAIN],
    );
    assert!(!run.stderr_text().contains("s3cret-value"));
    assert!(!run.stdout_text().contains("s3cret-value"));
    world.done();
}

/// Each step after the integration, with the command that goes on. It makes no second one.
#[test]
fn models_that_are_not_done_are_finished_by_a_second_run() {
    for (reply, result) in [
        (refused(403), "failed"),
        (lost(), "not known"),
        (refused(408), "not known"),
    ] {
        let world = World::new(2);
        world.is_free();
        world.allowed();
        world.made();
        world.chooses(reply);
        let run = world.run(&NEW);
        stops(
            &run,
            &["done", "done", result, "not tried", "not tried"],
            &[GO_ON],
        );
        says(&run.stderr_text(), &[FERRY]);

        world.signs_in(2);
        world.pages(INTEGRATIONS, &[ferry()]);
        world.reads(&format!("{INTEGRATIONS}/{FERRY}"), ferry());
        world.gateway_workspaces();
        world.models(&all_on());
        world.access(&access(&[]));
        world.providers(QUAY, &[]);
        world.models(&all_on());
        world.expect(Expect::put(models_path()).json(only_small()), ok());
        world.models(&small_on());
        world.bound(&[], QUAY);
        world.providers(QUAY, &[provider("night-ferry", FERRY)]);
        // It switches models off, and nobody is there to answer.
        world.succeeds(&format!("{GO_ON} --force"));
        world.done();
    }
}

#[test]
fn an_access_that_is_not_done_is_finished_by_a_second_run() {
    for (reply, result) in [
        (refused(403), "failed"),
        (lost(), "not known"),
        (refused(408), "not known"),
    ] {
        let world = World::new(2);
        world.is_free();
        world.allowed();
        world.made();
        world.chosen();
        world.sets_access(&access(&[]), QUAY, reply);
        let run = world.run(&NEW);
        stops(
            &run,
            &["done", "done", "done", result, "not tried"],
            &[GO_ON],
        );

        world.signs_in(2);
        world.pages(INTEGRATIONS, &[ferry()]);
        world.reads(&format!("{INTEGRATIONS}/{FERRY}"), ferry());
        world.gateway_workspaces();
        world.models(&small_on());
        world.access(&access(&[]));
        world.providers(QUAY, &[]);
        world.bound(&[], QUAY);
        world.providers(QUAY, &[provider("night-ferry", FERRY)]);
        world.succeeds(GO_ON);
        world.done();
    }
}

/// One workspace that fails does not keep the others back.
#[test]
fn each_workspace_is_a_step_of_its_own() {
    let world = World::new(2);
    world.catalog();
    world.pages(INTEGRATIONS, &[]);
    world.gateway_workspaces();
    world.gateway_workspaces();
    world.providers(QUAY, &[]);
    world.providers(SLIP, &[]);
    world.allowlist(&[HOST]);
    world.made();
    world.chosen();
    world.sets_access(&access(&[]), QUAY, refused(400));
    world.bound(&[], SLIP);
    world.providers(SLIP, &[provider("night-ferry", FERRY)]);
    let run = world.run(&[&NEW[..], &["--bind-workspace", SLIP]].concat());
    let go_on = GO_ON.replace(" --model", &format!(" --bind-workspace {SLIP} --model"));
    stops(
        &run,
        &[
            "there already",
            "done",
            "done",
            "failed",
            "done",
            "not tried",
            "done",
        ],
        &[&go_on],
    );
    world.done();
}

/// Nobody knows whether the service makes a provider when it is asked to.
#[test]
fn a_provider_that_is_not_there_has_a_command_that_makes_it() {
    let world = World::new(3);
    world.is_free();
    world.allowed();
    world.made();
    world.chosen();
    world.bound(&[], QUAY);
    // One of another integration is no match, whatever its name.
    world.providers(QUAY, &[provider("barge", BARGE)]);
    let run = world.run(&NEW);
    stops(
        &run,
        &["done", "done", "done", "done", "failed"],
        &[MAKE_PROVIDER],
    );

    world.pages(INTEGRATIONS, &[ferry()]);
    world.reads(&format!("{INTEGRATIONS}/{FERRY}"), ferry());
    let body = json!({
        "name": "Night ferry", "slug": "night-ferry", "integration_id": FERRY, "ai_provider_id": TERN,
        "workspace_id": QUAY,
    });
    let make = Expect::post(PROVIDERS).query("workspace_id", QUAY);
    let made = provider("night-ferry", FERRY);
    world.expect(
        make.json(body),
        Reply::json(
            200,
            json!({"id": made["id"], "slug": "night-ferry", "object": "provider"}),
        ),
    );
    let path = format!("{PROVIDERS}/{}", made["id"].as_str().unwrap());
    let get = Expect::get(path).query("workspace_id", QUAY);
    let mut whole = made;
    whole["ai_provider_name"] = "tern".into();
    whole["model_config"] = json!({});
    whole["masked_api_key"] = "no*****ne".into();
    whole["key"] = "made-up-key-of-the-provider".into();
    for empty in ["reset_usage", "last_reset_at", "tags"] {
        whole[empty] = Value::Null;
    }
    world.expect(get, Reply::json(200, whole));
    world.succeeds(MAKE_PROVIDER);
    world.done();
}

/// A list that is not whole says nothing about what it leaves out.
#[test]
fn a_list_of_providers_that_is_not_whole_is_not_known() {
    let part = json!({"object": "list", "total": 2, "data": [provider("barge", BARGE)]});
    let no_total = json!({"object": "list", "data": []});
    let mut unnamed = provider("night-ferry", FERRY);
    unnamed.as_object_mut().unwrap().remove("integration_id");
    let unnamed = json!({"object": "list", "total": 1, "data": [unnamed]});
    for reply in [
        Reply::json(200, part),
        Reply::json(200, no_total),
        Reply::json(200, unnamed),
        refused(403),
    ] {
        let world = World::new(3);
        world.is_free();
        world.allowed();
        world.made();
        world.chosen();
        world.bound(&[], QUAY);
        world.providers_reply(QUAY, reply);
        let run = world.run(&NEW);
        stops(
            &run,
            &["done", "done", "done", "done", "not known"],
            &[LIST_PROVIDERS, MAKE_PROVIDER],
        );
        world.providers(QUAY, &[provider("night-ferry", FERRY)]);
        world.succeeds(LIST_PROVIDERS);
        world.done();
    }
}

#[test]
fn a_provider_that_cannot_be_used_is_not_done() {
    let mut expired = provider("night-ferry", FERRY);
    expired["status"] = "expired".into();
    for (found, part) in [
        (expired, "expired"),
        (provider("night-ferry", BARGE), "another integration"),
    ] {
        let world = World::new(2);
        world.is_free();
        world.allowed();
        world.made();
        world.chosen();
        world.bound(&[], QUAY);
        world.providers(QUAY, &[found]);
        let run = world.run(&NEW);
        stops(
            &run,
            &["done", "done", "done", "done", "failed"],
            &[LIST_PROVIDERS],
        );
        says(&details(&run), &[part]);
        world.done();
    }
}

/// The service may choose a slug of its own.
#[test]
fn the_command_to_try_a_model_has_the_slug_that_is_there() {
    let world = World::new(2);
    world.is_free();
    world.allowed();
    world.made();
    world.chosen();
    world.bound(&[], QUAY);
    world.providers(QUAY, &[provider("night-ferry-2", FERRY)]);
    let run = world.run(&NEW);
    succeeds(&run, &["done"; 5]);
    says(&details(&run), &["night-ferry-2"]);
    assert_eq!(
        commands(&run),
        [TRY.replace("@night-ferry/", "@night-ferry-2/")]
    );
    world.done();
}

/// The catalog of the AI provider does not have it, which is most likely on a host of one's own. A wrong word must
/// not become a model, so that is left to the user.
#[test]
fn a_model_that_the_integration_does_not_have_is_added_by_a_command() {
    let world = World::new(3);
    world.is_free();
    world.allowed();
    world.made();
    let there = models(&[model("tern-large", true)], true);
    world.models(&there);
    let run = world.run(&NEW);
    let add = format!(
        "printf %s '{{\"models\":[{{\"enabled\":true,\"is_custom\":true,\"slug\":\"tern-small\"}}]}}' | scm airs \
         gateway integrations set-models {FERRY} --file - --tenant lab"
    );
    stops(
        &run,
        &["done", "done", "failed", "not tried", "not tried"],
        &[LIST_MODELS, &add, GO_ON],
    );
    says(&details(&run), &["tern-small"]);

    let get = || {
        world.pages(INTEGRATIONS, &[ferry()]);
        world.reads(&format!("{INTEGRATIONS}/{FERRY}"), ferry());
    };
    get();
    world.models(&there);
    world.signs_in(2);
    world.succeeds(LIST_MODELS);
    get();
    world.models(&there);
    world.models(&there);
    let own = json!({"slug": "tern-small", "enabled": true, "is_custom": true});
    let body = json!({"models": [own], "allow_all_models": true});
    world.expect(Expect::put(models_path()).json(body), ok());
    world.models(&models(&[model("tern-large", true), own], true));
    world.succeeds(&add);
    world.done();
}

/// A real tenant sent null for a new integration. The workflow decides then, and says off.
#[test]
fn a_new_integration_without_global_access_gets_it_turned_off() {
    let mut missing = access(&[]);
    let fields = missing.as_object_mut().unwrap();
    fields.remove("global_workspace_access");
    for before in [access_with(&[], Value::Null), missing] {
        let world = World::new(2);
        world.is_free();
        world.allowed();
        world.made();
        world.chosen();
        world.sets_access(&before, QUAY, ok());
        world.access(&access(&[QUAY]));
        world.providers(QUAY, &[provider("night-ferry", FERRY)]);
        let run = world.run(&NEW);
        succeeds(&run, &["done"; 5]);
        says(&details(&run), &["set global access to off"]);
        world.done();
    }
}

/// Nobody has decided it for an existing one, so the workflow does not either.
#[test]
fn an_existing_integration_without_global_access_stays_so() {
    let null = |workspaces: &[&str]| access_with(workspaces, Value::Null);
    let world = World::new(3);
    found(&world, &small_on(), &null(&[YARD]), &[]);
    let run = world.run(&[&EXISTING[..], &["--dry-run"]].concat());
    let expected = ["there already", "there already", "would do", "would do"];
    succeeds(&run, &expected);
    assert!(
        !details(&run).contains("global access"),
        "{}",
        details(&run)
    );

    found(&world, &small_on(), &null(&[YARD]), &[]);
    world.access(&null(&[YARD]));
    world.access(&null(&[YARD]));
    let mut body = binds(QUAY);
    let fields = body.as_object_mut().unwrap();
    fields.remove("global_workspace_access");
    world.expect(Expect::put(access_path()).json(body), ok());
    world.access(&null(&[YARD, QUAY]));
    world.providers(QUAY, &[provider("night-ferry", FERRY)]);
    let run = world.run(&EXISTING);
    succeeds(&run, &["there already", "there already", "done", "done"]);
    assert!(
        !details(&run).contains("global access"),
        "{}",
        details(&run)
    );
    world.done();
}

/// Off stops neither this workspace nor the next, and on is a fault.
#[test]
fn global_access_that_comes_by_itself_is_in_the_report() {
    for on in [false, true] {
        let null = access_with(&[YARD], Value::Null);
        let global = json!({"enabled": on});
        let world = World::new(2);
        world.is_there();
        world.gateway_workspaces();
        world.gateway_workspaces();
        world.models(&small_on());
        world.access(&null);
        world.providers(QUAY, &[]);
        world.providers(SLIP, &[]);
        let mut body = binds(QUAY);
        let fields = body.as_object_mut().unwrap();
        fields.remove("global_workspace_access");
        world.access(&null);
        world.access(&null);
        world.expect(Expect::put(access_path()).json(body), ok());
        let after = access_with(&[YARD, QUAY], global.clone());
        for _ in 0..3 {
            world.access(&after);
        }
        let mut body = binds(SLIP);
        body["global_workspace_access"] = global.clone();
        world.expect(Expect::put(access_path()).json(body), ok());
        world.access(&access_with(&[YARD, QUAY, SLIP], global));
        if !on {
            world.providers(QUAY, &[provider("night-ferry", FERRY)]);
        }
        world.providers(SLIP, &[provider("night-ferry", FERRY)]);
        let run = world.run(&[&EXISTING[..], &["--bind-workspace", SLIP]].concat());
        let results = column(&run, "result");
        if on {
            assert_eq!(run.code(), Some(1));
            assert_eq!(results[2..], ["not known", "done", "not tried", "done"]);
            says(&details(&run), &["`global_workspace_access` is different"]);
        } else {
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            assert_eq!(results[2..], ["done"; 4]);
            assert_eq!(details(&run).matches("off by itself").count(), 1);
        }
        world.done();
    }
}

#[test]
fn global_access_is_said_before_it_is_given() {
    let world = World::new(2);
    world.is_free();
    world.allowed();
    world.made();
    world.chosen();
    let mut body = binds(QUAY);
    body["global_workspace_access"] = json!({"enabled": true});
    world.access(&access(&[]));
    world.access(&access(&[]));
    world.expect(Expect::put(access_path()).json(body), ok());
    world.access(&access_with(&[QUAY], json!({"enabled": true})));
    world.providers(QUAY, &[provider("night-ferry", FERRY)]);
    let run = world.run(&[&NEW[..], &["--global-access", "true"]].concat());
    succeeds(&run, &["done"; 5]);
    says(&run.stderr_text(), &["every workspace"]);
    says(&details(&run), &["turn on global access"]);
    world.done();
}

/// Ctrl-C while each step waits for its answer.
#[test]
fn an_interrupted_run_says_what_is_there() {
    let by_slug = GO_ON.replace(FERRY, "night-ferry");
    // Signing in and five that read come first, and then signing in again.
    let cases: [(usize, &[&str], &[&str]); 4] = [
        (
            8,
            &[
                "not known",
                "not tried",
                "not tried",
                "not tried",
                "not tried",
            ],
            &[AGAIN],
        ),
        (
            10,
            &["done", "not known", "not tried", "not tried", "not tried"],
            &[LOOK, &by_slug, AGAIN],
        ),
        (
            14,
            &["done", "done", "not known", "not tried", "not tried"],
            &[GO_ON],
        ),
        (
            18,
            &["done", "done", "done", "not known", "not tried"],
            &[GO_ON],
        ),
    ];
    for (requests, expected, printed) in cases {
        let world = World::new(2);
        world.is_free();
        if requests == 8 {
            world.allows(Reply::stall());
        } else {
            world.allowed();
        }
        if requests == 10 {
            world.makes(Reply::stall());
        } else if requests > 10 {
            world.made();
        }
        if requests == 14 {
            world.chooses(Reply::stall());
        } else if requests > 14 {
            world.chosen();
        }
        if requests == 18 {
            world.sets_access(&access(&[]), QUAY, Reply::stall());
        }
        let running = done(world.start(&NEW).start());
        let limit = Duration::from_secs(20);
        done(world.fixture.wait_for_requests(requests, limit));
        done(running.signal(Signal::Interrupt));
        let run = done(running.finish());
        assert_eq!(run.code(), Some(130), "{}", run.stderr_text());
        assert_eq!(column(&run, "result"), expected);
        assert_eq!(commands(&run), printed);
        hides_the_key(&run);
        world.done();
    }
}

// An integration that is there.

/// Everything that is read before the first change of [`EXISTING`].
fn found(world: &World, models: &Value, access: &Value, providers: &[Value]) {
    world.is_there();
    world.gateway_workspaces();
    world.models(models);
    world.access(access);
    world.providers(QUAY, providers);
}

#[test]
fn an_integration_that_is_like_that_already_is_not_changed() {
    let world = World::new(2);
    let there = [provider("night-ferry", FERRY)];
    found(&world, &small_on(), &access(&[YARD, QUAY]), &there);
    world.access(&access(&[YARD, QUAY]));
    world.providers(QUAY, &there);
    let run = world.run(&EXISTING);
    succeeds(&run, &["there already"; 4]);
    assert_eq!(commands(&run), [TRY]);
    world.done();
}

/// Its other workspaces, its custom models and its global access stay. What is switched off needs a yes.
#[test]
fn an_existing_integration_loses_nothing_that_is_not_named() {
    let mut custom = model("own-tern", true);
    custom["is_custom"] = true.into();
    let with = |small: bool, large: bool, all: bool| {
        let list = [
            model("tern-small", small),
            model("tern-large", large),
            custom.clone(),
        ];
        models(&list, all)
    };
    let global = json!({"enabled": true});
    let before = access_with(&[YARD], global.clone());
    let world = World::new(4);
    found(&world, &with(false, true, true), &before, &[]);
    let run = world.run(&[&EXISTING[..], &["--dry-run"]].concat());
    succeeds(&run, &["there already", "would do", "would do", "would do"]);
    let losses = [
        "disable the model tern-large",
        "no longer allow all models that the AI provider adds later",
    ];
    says(&details(&run), &losses);
    says(&details(&run), &["own-tern"]);

    found(&world, &with(false, true, true), &before, &[]);
    let error = changes_nothing(&world.run(&EXISTING), 1);
    says(&error, &["--force"]);

    found(&world, &with(false, true, true), &before, &[]);
    world.models(&with(false, true, true));
    world.expect(Expect::put(models_path()).json(only_small()), ok());
    world.models(&with(true, false, false));
    world.access(&before);
    world.access(&before);
    let mut body = binds(QUAY);
    body["global_workspace_access"] = global.clone();
    world.expect(Expect::put(access_path()).json(body), ok());
    world.access(&access_with(&[YARD, QUAY], global));
    world.providers(QUAY, &[provider("night-ferry", FERRY)]);
    let run = world.run(&[&EXISTING[..], &["--force"]].concat());
    succeeds(&run, &["there already", "done", "done", "done"]);
    says(&run.stderr_text(), &["stay enabled: own-tern"]);
    // The host of such an integration may not be allowed.
    says(&details(&run), &["the egress allowlist was not looked at"]);
    world.done();
}

/// A request without the settings of a custom model could lose them, and nobody could say which they are.
#[test]
fn a_custom_model_with_hidden_settings_is_not_sent() {
    let custom = |enabled: bool| {
        let mut custom = model("tern-small", enabled);
        custom["is_custom"] = true.into();
        custom
    };
    for before in [
        models(&[custom(false), model("tern-large", true)], true),
        // The service takes `allow_all_models` only together with a model.
        models(&[custom(true)], true),
    ] {
        let world = World::new(1);
        world.is_there();
        world.gateway_workspaces();
        world.models(&before);
        let run = world.run(&[&EXISTING[..], &["--force"]].concat());
        let error = changes_nothing(&run, 1);
        let help = "scm airs gateway integrations set-models --help";
        says(
            &error,
            &["tern-small", "`configurations`", help, "nothing changed"],
        );
        world.succeeds(help);
        world.done();
    }
}

#[test]
fn the_models_of_the_catalog_can_stay() {
    let world = World::new(2);
    found(&world, &all_on(), &access(&[QUAY]), &[]);
    world.models(&all_on());
    let body = json!({"models": [row("tern-small", true)], "allow_all_models": true});
    world.expect(Expect::put(models_path()).json(body), ok());
    let mut after = all_on();
    after["models"][0]["enabled"] = true.into();
    world.models(&after);
    // It has the access, but no provider.
    let there = access(&[QUAY]);
    world.access(&there);
    world.access(&there);
    let mut body = binds(QUAY);
    body["workspaces"][0]["usage_limits"] = Value::Null;
    body["workspaces"][0]["rate_limits"] = Value::Null;
    world.expect(Expect::put(access_path()).json(body), ok());
    world.access(&there);
    world.providers(QUAY, &[provider("night-ferry", FERRY)]);
    let run = world.run(&[&EXISTING[..], &["--keep-catalog-models"]].concat());
    succeeds(&run, &["there already", "done", "done", "done"]);

    // Without a model there is none to try.
    world.signs_in(3);
    world.is_there();
    world.gateway_workspaces();
    world.access(&access(&[QUAY]));
    let there = [provider("night-ferry", FERRY)];
    world.providers(QUAY, &there);
    world.access(&access(&[QUAY]));
    world.providers(QUAY, &there);
    let run = world.run(&[&EXISTING[..4], &["--keep-catalog-models"]].concat());
    succeeds(&run, &["there already"; 3]);
    assert_eq!(commands(&run), [LIST_MODELS]);
    world.pages(INTEGRATIONS, &[ferry()]);
    world.reads(&format!("{INTEGRATIONS}/{FERRY}"), ferry());
    world.models(&all_on());
    world.succeeds(LIST_MODELS);
    world.done();
}

/// Somebody turns it on after the look-ups, so nobody was asked about turning it off.
#[test]
fn global_access_that_is_new_is_not_turned_off() {
    let world = World::new(2);
    found(&world, &small_on(), &access(&[YARD]), &[]);
    world.access(&access_with(&[YARD], json!({"enabled": true})));
    let words = [&EXISTING[..], &["--global-access", "false"]].concat();
    let run = world.run(&words);
    stops(
        &run,
        &["there already", "there already", "failed", "not tried"],
        &[GO_ON],
    );
    says(&details(&run), &["somebody else", "turn off global access"]);
    world.done();
}

/// The command that goes on has what was typed.
#[test]
fn a_command_that_goes_on_keeps_the_global_access() {
    let on = |command: &str| command.replace("--global-access false", "--global-access true");
    let mut body = binds(QUAY);
    body["global_workspace_access"] = json!({"enabled": true});
    let typed = ["--global-access", "true"];

    let world = World::new(4);
    world.is_free();
    world.allows(refused(403));
    let run = world.run(&[&NEW[..], &typed].concat());
    let again = AGAIN.replace(" --tenant", " --global-access true --tenant");
    assert_eq!(commands(&run), [again]);

    world.is_free();
    world.allowed();
    world.made();
    world.chosen();
    world.access(&access(&[]));
    world.access(&access(&[]));
    world.expect(Expect::put(access_path()).json(body.clone()), refused(403));
    let run = world.run(&[&NEW[..], &typed].concat());
    let expected = ["done", "done", "done", "failed", "not tried"];
    stops(&run, &expected, &[&on(GO_ON)]);

    world.signs_in(2);
    found(&world, &small_on(), &access(&[]), &[]);
    world.access(&access(&[]));
    world.access(&access(&[]));
    world.expect(Expect::put(access_path()).json(body), refused(403));
    let run = world.run(&[&EXISTING[..], &typed].concat());
    let expected = ["there already", "there already", "failed", "not tried"];
    stops(&run, &expected, &[&on(GO_ON)]);
    world.done();
}

/// Global access that is turned off is a loss too.
#[test]
fn global_access_is_only_turned_off_if_that_is_typed() {
    let world = World::new(1);
    let before = access_with(&[YARD], json!({"enabled": true}));
    found(&world, &small_on(), &before, &[]);
    let words = [&EXISTING[..], &["--global-access", "false"]].concat();
    let error = changes_nothing(&world.run(&words), 1);
    says(&error, &["--force"]);
    world.done();
}

/// Its own provider counts, whatever its slug, and a second one is not asked for.
#[test]
fn a_provider_that_is_there_already_is_used() {
    let world = World::new(2);
    let own = [provider("crossing", FERRY)];
    found(&world, &small_on(), &access(&[]), &own);
    world.access(&access(&[]));
    world.access(&access(&[]));
    let mut body = binds(QUAY);
    body["create_default_provider"] = false.into();
    body.as_object_mut()
        .unwrap()
        .remove("default_provider_slug");
    world.expect(Expect::put(access_path()).json(body), ok());
    world.access(&access(&[QUAY]));
    world.providers(QUAY, &own);
    let run = world.run(&EXISTING);
    succeeds(
        &run,
        &["there already", "there already", "done", "there already"],
    );
    assert_eq!(commands(&run), [TRY.replace("@night-ferry/", "@crossing/")]);
    world.done();
}

/// The look-up shows already that the last step cannot be done.
#[test]
fn a_dry_run_says_that_a_provider_cannot_be_used() {
    let mut expired = provider("night-ferry", FERRY);
    expired["status"] = "expired".into();
    let mut unnamed = provider("night-ferry", FERRY);
    unnamed.as_object_mut().unwrap().remove("integration_id");
    for (there, part) in [
        (expired, "night-ferry has the status `expired`"),
        (unnamed, "does not say for which integration"),
    ] {
        let world = World::new(1);
        found(&world, &small_on(), &access(&[QUAY]), &[there]);
        let run = world.run(&[&EXISTING[..], &["--dry-run"]].concat());
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        says(&details(&run), &["will not be done", part]);
        world.done();
    }
}

/// What is not known is not asked for: there could be one already.
#[test]
fn a_list_of_providers_that_cannot_be_read_does_not_stop_it() {
    let world = World::new(2);
    world.is_there();
    world.gateway_workspaces();
    world.models(&small_on());
    world.access(&access(&[QUAY]));
    world.providers_reply(QUAY, refused(403));
    world.access(&access(&[QUAY]));
    world.providers_reply(QUAY, refused(403));
    let run = world.run(&EXISTING);
    stops(
        &run,
        &[
            "there already",
            "there already",
            "there already",
            "not known",
        ],
        &[LIST_PROVIDERS, MAKE_PROVIDER],
    );
    world.done();
}

// What stops it before the first change.

#[test]
fn a_slug_that_is_taken_stops_it() {
    // Who typed `--force` did so for an integration of their own, so the command does not have it.
    for more in [&[][..], &["--force"]] {
        let world = World::new(1);
        world.catalog();
        // One that belongs to a single workspace is in this list too.
        let mut other = ferry();
        other["type"] = "workspace".into();
        other["workspace_id"] = YARD.into();
        world.pages(INTEGRATIONS, &[other]);
        let error = world.run(&[&NEW[..], more].concat());
        let printed = commands(&error);
        let error = changes_nothing(&error, 1);
        says(&error, &["`--slug`", "nothing changed", "in use"]);
        let go_on = GO_ON.replace(" --global-access false", "");
        assert_eq!(printed, [go_on]);
        world.done();
    }
}

/// Without the whole list, the slug could be taken, and that would show only after the changes.
#[test]
fn a_new_integration_needs_the_whole_list_of_providers() {
    let part = json!({"object": "list", "total": 2, "data": [provider("barge", BARGE)]});
    for reply in [refused(403), Reply::json(200, part)] {
        for more in [&[][..], &["--dry-run"]] {
            let world = World::new(1);
            world.catalog();
            world.pages(INTEGRATIONS, &[]);
            world.gateway_workspaces();
            world.providers_reply(QUAY, reply.clone());
            let error = changes_nothing(&world.run(&[&NEW[..], more].concat()), 1);
            says(
                &error,
                &["`--slug`", "not known", "Quay", "nothing changed"],
            );
            world.done();
        }
    }
}

/// It is checked as `integrations create` checks it.
#[test]
fn a_mark_in_the_place_of_the_key_stops_it() {
    let world = World::new(1);
    let path = world.sandbox.home().join("key.txt");
    fs::write(&path, "[redacted]\n").unwrap();
    world.is_free();
    let words = [&NEW[..12], &["--key-file", path.to_str().unwrap()]].concat();
    let error = changes_nothing(&world.run(&words), 1);
    says(&error, &["`key` is", "nothing changed"]);
    world.done();
}

#[test]
fn what_is_not_there_or_not_unique_stops_it() {
    let world = World::new(5);
    world.reads(CATALOG, json!({"success": true, "data": []}));
    let error = changes_nothing(&world.run(&NEW), 1);
    says(&error, &["`--ai-provider`", "nothing changed"]);

    let twin = |id: &str| json!({"id": id, "slug": "tern", "name": "Tern", "status": "active"});
    world.reads(
        CATALOG,
        json!({"success": true, "data": [twin(TERN), twin(BARGE)]}),
    );
    let error = changes_nothing(&world.run(&NEW), 1);
    says(&error, &[TERN, BARGE, "nothing changed"]);

    world.pages(INTEGRATIONS, &[]);
    let error = changes_nothing(&world.run(&EXISTING), 1);
    says(&error, &["`--existing-integration`", "nothing changed"]);

    // A UUID that the gateway does not list, and a name that nobody has.
    world.is_there();
    world.gateway_workspaces();
    let words = [&EXISTING[..2], &["--bind-workspace", BARGE], &EXISTING[4..]].concat();
    let error = changes_nothing(&world.run(&words), 1);
    says(&error, &["`--bind-workspace`", "nothing changed"]);

    world.is_there();
    world.named("Pontoon", &[]);
    world.gateway_workspaces();
    let words = [
        &EXISTING[..2],
        &["--bind-workspace", "Pontoon"],
        &EXISTING[4..],
    ];
    let error = changes_nothing(&world.run(&words.concat()), 1);
    says(&error, &["`--bind-workspace`", "nothing changed"]);
    world.done();
}

#[test]
fn a_workspace_has_a_name_a_slug_and_an_id() {
    let world = World::new(2);
    let words = |typed| [&EXISTING[..2], &["--bind-workspace", typed], &EXISTING[4..]].concat();
    world.is_there();
    world.named("ws-quay", &[]);
    world.gateway_workspaces();
    world.models(&small_on());
    world.access(&access(&[]));
    world.providers(QUAY, &[]);
    let run = world.run(&[&words("ws-quay")[..], &["--dry-run"]].concat());
    succeeds(
        &run,
        &["there already", "there already", "would do", "would do"],
    );

    // Two flags can mean the same one.
    world.is_there();
    world.gateway_workspaces();
    world.named("ws-quay", &[]);
    world.gateway_workspaces();
    let run = world.run(&[&EXISTING[..], &["--bind-workspace", "ws-quay"]].concat());
    says(&changes_nothing(&run, 2), &["more than once"]);
    world.done();
}

#[test]
fn a_model_that_an_existing_integration_does_not_have_stops_it() {
    let world = World::new(1);
    world.is_there();
    world.gateway_workspaces();
    world.models(&models(&[model("tern-large", true)], true));
    let run = world.run(&EXISTING);
    let error = changes_nothing(&run, 1);
    says(&error, &["tern-small", "nothing changed"]);
    let printed = commands(&run);
    assert_eq!(printed.len(), 2, "{error}");
    assert_eq!(printed[0], LIST_MODELS);
    world.done();
}

/// Its provider could not have the slug that the workflow asks for.
#[test]
fn a_slug_that_a_provider_of_the_workspace_has_stops_it() {
    let world = World::new(2);
    world.catalog();
    world.pages(INTEGRATIONS, &[]);
    world.gateway_workspaces();
    world.providers(QUAY, &[provider("night-ferry", BARGE)]);
    let error = changes_nothing(&world.run(&NEW), 1);
    says(&error, &["Quay", "night-ferry", "nothing changed"]);

    world.is_there();
    world.gateway_workspaces();
    world.models(&small_on());
    world.providers(QUAY, &[provider("night-ferry", BARGE)]);
    let run = world.run(&EXISTING);
    let error = changes_nothing(&run, 1);
    says(&error, &["Quay", "nothing changed"]);
    let enable = format!(
        "scm airs gateway integrations set-workspaces {FERRY} --enable {QUAY} --tenant lab"
    );
    assert_eq!(commands(&run), [&*enable]);
    let help = "scm airs gateway providers create --help";
    says(&run.stderr_text(), &[&format!("`{help}`")]);
    world.succeeds(help);
    world.signs_in(2);
    world.is_there();
    world.reads(&format!("{INTEGRATIONS}/{FERRY}"), ferry());
    world.access(&access(&[]));
    world.access(&access(&[]));
    let mut body = binds(QUAY);
    body["create_default_provider"] = false.into();
    body.as_object_mut()
        .unwrap()
        .remove("default_provider_slug");
    world.expect(Expect::put(access_path()).json(body), ok());
    world.access(&access(&[QUAY]));
    world.succeeds(&enable);
    world.done();
}

/// Somebody changes the models while the question is open.
#[test]
fn what_changed_in_the_meantime_is_not_overwritten() {
    let world = World::new(2);
    found(&world, &all_on(), &access(&[QUAY]), &[]);
    world.models(&small_on());
    let run = world.run(&[&EXISTING[..], &["--force"]].concat());
    let go_on = GO_ON.replace(" --global-access false", " --force");
    stops(
        &run,
        &["there already", "failed", "not tried", "not tried"],
        &[&go_on],
    );
    says(&details(&run), &["somebody else"]);
    world.done();
}

// What is typed.

#[test]
fn what_is_unclear_is_a_usage_error() {
    let world = World::new(0);
    let without = |at: usize| [&NEW[..at], &NEW[at + 2..]].concat();
    let with = |more: &[&'static str]| [&NEW[..], more].concat();
    let existing = |more: &[&'static str]| [&EXISTING[..], more].concat();
    const USES: &str =
        "`--existing-integration <INTEGRATION>` is given more than once or cannot be used with";
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (without(0), "--ai-provider"),
        (without(2), "--integration-name"),
        (without(4), "--slug"),
        (without(8), "--bind-workspace"),
        (without(10), "--model"),
        (with(&["--key-file", "s3cret"]), "--key-stdin"),
        (with(&["--model", "tern-small"]), "more than once"),
        (with(&["--global-access", "s3cret"]), "--global-access"),
        (
            [&NEW[..4], &["--slug", "s3cret slug"], &NEW[6..]].concat(),
            "--slug",
        ),
        (with(&["--description", "a\u{200b}s3cret"]), "--description"),
        // Each of these would be ignored.
        (existing(&["--ai-provider", "s3cret"]), USES),
        (existing(&["--integration-name", "s3cret"]), USES),
        (existing(&["--slug", "s3cret"]), USES),
        (existing(&["--description", "s3cret"]), USES),
        (existing(&["--base-url", "https://s3cret.example"]), USES),
        (existing(&["--key-stdin"]), USES),
        (existing(&["--key-file", "s3cret"]), USES),
        (existing(&["--skip-egress-allowlist"]), USES),
        (
            [&NEW[..6], &NEW[8..], &["--skip-egress-allowlist"]].concat(),
            "--base-url",
        ),
    ];
    for (words, part) in cases {
        let error = changes_nothing(&world.run(&words), 2);
        says(&error, &[part]);
        assert!(!error.contains("s3cret"), "{error}");
    }
    world.done();
}

#[test]
fn help_says_what_to_know_first() {
    let world = World::new(0);
    let help = world.run(&["--help"]);
    assert_eq!(help.code(), Some(0));
    let help = help.stdout_text().replace('\n', " ");
    says(
        &help,
        &[
            "--existing-integration",
            "--keep-catalog-models",
            "wildcard",
            "every other model",
            "nothing is deleted",
            "billed",
        ],
    );
    assert!(!help.contains("global_workspace_access"), "{help}");
    world.done();
}
