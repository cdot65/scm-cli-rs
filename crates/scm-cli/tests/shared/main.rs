//! Shared configuration against the fixture, under `firewalls`; for each area one test shows that `sase` does the
//! same. What the shared resource commands do is tested in `crates/scm-cli-probe/tests/resource`.

mod spellings;
mod tags;

use scm_cli_test_harness::{
    Expect, Fixture, HarnessError, Reply, Run, Runner, Sandbox, TestTenant,
};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_scm");

/// The two domains with shared configuration.
const DOMAINS: [&str; 2] = ["firewalls", "sase"];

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
        self.fixture.expect(
            expect.bearer(&self.tenant.access_token),
            Reply::json(200, answer),
        );
    }

    #[track_caller]
    fn run(&self, words: &str) -> Run {
        let runner = Runner::new(&self.sandbox, SCM);
        done(runner.args(words.split_whitespace()).run())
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
