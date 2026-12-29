//! Shared configuration against the fixture, under `firewalls`; for each area one test shows that `sase` does the
//! same. What the shared resource commands do is tested in `crates/scm-cli-probe/tests/resource`.

mod addresses;
mod adem;
mod applications;
mod associate;
mod commit;
mod deploy;
mod deployment;
mod devices;
mod empty_secrets;
mod ethernet_interfaces;
mod external_dynamic_lists;
mod files;
mod folders;
mod groups;
mod hip;
mod http_profiles;
mod identity;
mod ike_gateways;
mod incidents;
mod insights;
mod jobs;
mod kept_secrets;
mod labels;
mod log_forwarding_profiles;
mod mobile_agent;
mod network;
mod network_rules;
mod operations;
mod other_rules;
mod places_of_snippets;
mod quarantined_devices;
mod refusals;
mod regions;
mod route_maps;
mod routing;
mod routing_auth;
mod rules_of_snippets;
mod schedules;
mod security;
mod security_rules;
mod server_profiles;
mod service_names;
mod services;
mod snippets;
mod spellings;
mod syslog_profiles;
mod tags;
mod threat_profiles;
mod variables;
mod zones_and_interfaces;
mod ztna;

use scm_cli_test_harness::{
    Expect, Fixture, HarnessError, Reply, Run, Runner, Sandbox, TestTenant,
};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_scm");

/// The two domains with shared configuration.
const DOMAINS: [&str; 2] = ["firewalls", "sase"];

/// The end of what every change says.
const NOT_LIVE: &str = "a change is not live before it is pushed, with `scm firewalls commit` or `scm sase commit`, \
                        which do the same\n";

struct World {
    sandbox: Sandbox,
    fixture: Fixture,
    tenant: TestTenant,
}

impl World {
    /// The program will sign in `sign_ins` times.
    fn new(sign_ins: usize) -> Result<Self, HarnessError> {
        let (sandbox, fixture) = (Sandbox::new()?, Fixture::start()?);
        let tenant = fixture.tenant();
        // Only the endpoint of this configuration. A request to another would leave this machine.
        let file = format!(
            "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
             [endpoints]\ntoken = \"{}\"\nstrata = \"{}\"\n",
            tenant.tsg_id,
            tenant.client_id,
            tenant.client_secret,
            fixture.token_url(),
            fixture.url(),
        );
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

    /// Expects one more request.
    fn expect(&self, expect: Expect, answer: Value) {
        self.expect_status(expect, 200, answer);
    }

    fn expect_status(&self, expect: Expect, status: u16, answer: Value) {
        self.fixture.expect(
            expect.bearer(&self.tenant.access_token),
            Reply::json(status, answer),
        );
    }

    fn expect_empty(&self, expect: Expect) {
        self.fixture
            .expect(expect.bearer(&self.tenant.access_token), Reply::empty(204));
    }

    #[track_caller]
    fn run(&self, words: &str) -> Run {
        self.run_with(words, "")
    }

    #[track_caller]
    fn run_with(&self, words: &str, stdin: &str) -> Run {
        let runner = Runner::new(&self.sandbox, SCM).stdin(stdin);
        done(runner.args(words.split_whitespace()).run())
    }

    /// For words with spaces in them.
    #[track_caller]
    fn run_words(&self, words: &[&str]) -> Run {
        done(Runner::new(&self.sandbox, SCM).args(words).run())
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

/// One page of a list, in the form that the vendor documents.
fn page(offset: usize, items: &[Value], total: usize) -> Value {
    json!({"data": items, "offset": offset, "limit": 200, "total": total})
}

fn id(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

/// The request for a page of the folder Texas.
fn texas(path: &str, limit: &str, offset: &str) -> Expect {
    Expect::get(path)
        .query("folder", "Texas")
        .query("limit", limit)
        .query("offset", offset)
}

fn named(path: &str, name: &str) -> Expect {
    texas(path, "200", "0").query("name", name)
}

/// The request for a page of a list whose items live in no container.
fn whole(path: &str, limit: &str) -> Expect {
    Expect::get(path).query("limit", limit).query("offset", "0")
}

/// An item without its ID, as a change sends it.
fn sent(item: &Value) -> Value {
    let mut body = item.clone();
    body.as_object_mut().map(|fields| fields.remove("id"));
    body
}
