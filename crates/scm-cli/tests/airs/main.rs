//! `scm airs` against the fixture: what is particular to each area. What the shared resource commands do
//! is tested in `crates/scm-cli-probe/tests/resource`.

mod gateway;
mod gateway_admin_guardrails;
mod gateway_ai_providers;
mod gateway_api_keys;
mod gateway_audit_logs;
mod gateway_auth_settings;
mod gateway_configs;
mod gateway_deployments;
mod gateway_egress_allowlist;
mod gateway_guardrail_checks;
mod gateway_guardrail_mcp_servers;
mod gateway_guardrails;
mod gateway_integration_models;
mod gateway_integration_workspaces;
mod gateway_integrations;
mod gateway_mcp_integration_capabilities;
mod gateway_mcp_integration_workspaces;
mod gateway_mcp_integrations;
mod gateway_mcp_server_capabilities;
mod gateway_mcp_server_users;
mod gateway_mcp_servers;
mod gateway_organisation;
mod gateway_plugins;
mod gateway_providers;
mod gateway_rate_limits;
mod gateway_secret_references;
mod gateway_usage_limit_entities;
mod gateway_usage_limits;
mod gateway_workspaces;
mod model_security;
mod old_commands;
mod redteam;
mod runtime;
mod supplychain;
mod workspaces;

use std::fs;
use std::time::Duration;

use scm_cli_test_harness::{
    Expect, Fixture, HarnessError, Reply, Run, Runner, Sandbox, Signal, TestTenant,
};
use serde_json::Value;

const SCM: &str = env!("CARGO_BIN_EXE_scm");

struct World {
    sandbox: Sandbox,
    fixture: Fixture,
    tenant: TestTenant,
}

impl World {
    /// Has a tenant with only the endpoints named, because a request to another would leave this
    /// machine. The program will sign in `sign_ins` times.
    fn new(endpoints: &[&str], sign_ins: usize) -> Result<Self, HarnessError> {
        let (sandbox, fixture) = (Sandbox::new()?, Fixture::start()?);
        let tenant = fixture.tenant();
        let mut file = format!(
            "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
             [endpoints]\ntoken = \"{}\"\n",
            tenant.tsg_id,
            tenant.client_id,
            tenant.client_secret,
            fixture.token_url(),
        );
        for endpoint in endpoints {
            file.push_str(&format!("{endpoint} = \"{}\"\n", fixture.url()));
        }
        sandbox.write_config("tenants/lab.toml", file)?;
        sandbox.write_config("selected-tenant", "lab\n")?;
        for _ in 0..sign_ins {
            fixture.expect_token(&tenant);
        }
        Ok(Self {
            sandbox,
            fixture,
            tenant,
        })
    }

    fn expect(&self, expect: Expect, status: u16, answer: Value) {
        self.fixture.expect(
            expect.bearer(&self.tenant.access_token),
            Reply::json(status, answer),
        );
    }

    fn runner(&self, args: &[&str]) -> Runner<'_> {
        Runner::new(&self.sandbox, SCM).args(args)
    }

    /// Ends the test: the service got exactly the requests that were expected.
    #[track_caller]
    fn done(self) {
        done(self.fixture.verify());
    }
}

#[track_caller]
fn done<T>(result: Result<T, HarnessError>) -> T {
    result.unwrap_or_else(|error| panic!("{error}"))
}

/// Standard output as JSON, after a success.
#[track_caller]
fn data(run: &Run) -> Value {
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    serde_json::from_slice(run.stdout()).unwrap_or_else(|error| panic!("{error}"))
}

/// Standard error, after a failure that printed no data.
#[track_caller]
fn failure(run: &Run, code: i32) -> String {
    let stderr = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(code), "{stderr}");
    assert_eq!(run.stdout_text(), "");
    stderr
}

/// The debug traces of all runs.
fn traced(world: &World) -> String {
    let folder = world.sandbox.home().join(".local/state/scm-cli/traces");
    let files = fs::read_dir(folder).unwrap_or_else(|error| panic!("{error}"));
    let texts = files.map(|file| {
        let path = file.unwrap_or_else(|error| panic!("{error}")).path();
        fs::read_to_string(path).unwrap_or_else(|error| panic!("{error}"))
    });
    texts.collect()
}

fn path(world: &World, name: &str) -> String {
    world
        .sandbox
        .home()
        .join(name)
        .to_string_lossy()
        .into_owned()
}

#[track_caller]
fn hides(text: &str, secrets: &[&str]) {
    let text = text.to_lowercase();
    for secret in secrets {
        assert!(!text.contains(&secret.to_lowercase()), "{secret}: {text}");
    }
}

/// Interrupts the program after it has sent `request`, which is never answered, and returns its error.
#[track_caller]
fn interrupted(world: &World, request: Expect, words: &str) -> String {
    let request = request.bearer(&world.tenant.access_token);
    world.fixture.expect(request, Reply::stall());
    let words = format!("airs {words}");
    let words: Vec<&str> = words.split(' ').collect();
    let running = done(world.runner(&words).start());
    // The first one was for the token.
    done(world.fixture.wait_for_requests(2, Duration::from_secs(20)));
    done(running.signal(Signal::Interrupt));
    failure(&done(running.finish()), 130)
}
