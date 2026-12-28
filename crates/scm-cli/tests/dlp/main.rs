//! `scm dlp` against the fixture: what is particular to it. What the shared resource commands do is tested in
//! `crates/scm-cli-probe/tests/resource`.

mod data_patterns;
mod data_profiles;
mod dictionaries;
mod document_types;
mod edm_datasets;
mod endpoint_policies;
mod filtering_profiles;
mod incidents;
mod ocr;
mod peripherals;
mod reports;

use std::fs;

use scm_cli_test_harness::{Expect, Fixture, Reply, Run, Runner, Sandbox, TestTenant};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_scm");

struct World {
    sandbox: Sandbox,
    fixture: Fixture,
    tenant: TestTenant,
}

impl World {
    #[track_caller]
    fn new(sign_ins: usize) -> Self {
        let sandbox = Sandbox::new().unwrap_or_else(|error| panic!("{error}"));
        let fixture = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
        let tenant = fixture.tenant();
        let file = format!(
            "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
             [endpoints]\ntoken = \"{}\"\ndlp = \"{}\"\n",
            tenant.tsg_id,
            tenant.client_id,
            tenant.client_secret,
            fixture.token_url(),
            fixture.url(),
        );
        for (path, text) in [("tenants/lab.toml", &*file), ("selected-tenant", "lab\n")] {
            assert!(sandbox.write_config(path, text).is_ok());
        }
        for _ in 0..sign_ins {
            fixture.expect_token(&tenant);
        }
        Self {
            sandbox,
            fixture,
            tenant,
        }
    }

    fn expect(&self, expect: Expect, status: u16, answer: Value) {
        self.reply(expect, Reply::json(status, answer));
    }

    fn reply(&self, expect: Expect, reply: Reply) {
        self.fixture
            .expect(expect.bearer(&self.tenant.access_token), reply);
    }

    /// Runs `scm dlp` with these words, and `more` as they are.
    fn run(&self, words: &str, more: &[&str]) -> Run {
        let args = words.split(' ').chain(more.iter().copied());
        Runner::new(&self.sandbox, SCM)
            .args(["dlp"])
            .args(args)
            .stdin("")
            .run()
            .unwrap_or_else(|error| panic!("{error}"))
    }

    fn file(&self, name: &str, contents: &str) -> String {
        let path = self.sandbox.home().join(name);
        fs::write(&path, contents).unwrap_or_else(|error| panic!("{error}"));
        path.to_string_lossy().into_owned()
    }

    /// The debug traces of all runs.
    fn traced(&self) -> String {
        let folder = self.sandbox.home().join(".local/state/scm-cli/traces");
        let files = fs::read_dir(folder).unwrap_or_else(|error| panic!("{error}"));
        let texts = files.map(|file| {
            let path = file.unwrap_or_else(|error| panic!("{error}")).path();
            fs::read_to_string(path).unwrap_or_else(|error| panic!("{error}"))
        });
        texts.collect()
    }

    /// Ends the test: the service got exactly the requests that were expected.
    #[track_caller]
    fn done(self) {
        self.fixture
            .verify()
            .unwrap_or_else(|error| panic!("{error}"));
    }
}

#[track_caller]
fn data(run: &Run) -> Value {
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    serde_json::from_slice(run.stdout()).unwrap_or_else(|error| panic!("{error}"))
}

#[track_caller]
fn failure(run: &Run, code: i32) -> String {
    let error = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(code), "{error}");
    assert_eq!(run.stdout_text(), "");
    error
}

fn id(number: usize) -> String {
    format!("{number:024x}")
}

/// A request for one page, with both sorts.
fn page(path: &str, number: usize) -> Expect {
    Expect::get(path)
        .query("page", number.to_string())
        .query("size", "50")
        .query("sort", "name,asc")
        .query("sort", "id,asc")
}

/// A list of one page.
fn listed(items: &[Value]) -> Value {
    json!({"content": items, "size": 50, "total_elements": items.len(), "total_pages": 1, "last": true})
}
