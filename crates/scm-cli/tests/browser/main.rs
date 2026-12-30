//! `scm browser` against the fixture: what is particular to it. What the shared resource commands do is tested in
//! `crates/scm-cli-probe/tests/resource`.

mod application_changes;
mod application_groups;
mod application_plugins;
mod application_tags;
mod applications;
mod assets;
mod cloud_storage;
mod device_groups;
mod devices;
mod evidences;
mod export_terraform;
mod integrations;
mod pages;
mod pending_changes;
mod people_actions;
mod policy;
mod policy_changes;
mod policy_order;
mod publish;
mod published;
mod user_groups;
mod user_requests;
mod users;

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
             [endpoints]\ntoken = \"{}\"\nsase = \"{}\"\n",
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

    /// Runs `scm browser` with these words, and `more` as they are.
    fn run(&self, words: &str, more: &[&str]) -> Run {
        let args = words.split(' ').chain(more.iter().copied());
        Runner::new(&self.sandbox, SCM)
            .args(["browser"])
            .args(args)
            .stdin("")
            .run()
            .unwrap_or_else(|error| panic!("{error}"))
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

/// An ID of 29 characters. `kind` has two capital letters.
fn id(kind: &str, number: usize) -> String {
    format!("0{kind}{number:026}")
}

/// A request for the first page with at most 100 items.
fn page(path: &str) -> Expect {
    Expect::get(format!("/seb-api/v1{path}")).query("limit", "100")
}

/// The same for a list that `scm` always asks for whole pages of.
fn whole_page(path: &str) -> Expect {
    one(path).query("limit", "1000")
}

fn one(path: &str) -> Expect {
    Expect::get(format!("/seb-api/v1{path}"))
}

/// A list of one page. As the service does, it has a cursor there too.
fn listed(items: &[Value]) -> Value {
    json!({
        "data": items,
        "metadata": {"configurationVersion": {"status": "draft"}},
        "pageInfo": {"hasNextPage": false, "cursor": "past-the-end", "totalCount": items.len()},
    })
}
