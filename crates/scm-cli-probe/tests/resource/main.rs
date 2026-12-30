//! The shared resource commands (DESIGN section 3), on the made-up resources of `resource-probe`.

mod addresses;
mod archived;
mod areas;
mod asking;
mod changes;
mod changing_ids;
mod containers;
mod days;
mod files;
mod if_exists;
mod import;
mod items;
mod lists;
mod lookup;
mod once;
mod own_errors;
mod parents;
mod receipts;
mod retarget;
mod secrets;
mod soft_delete;
mod times;
mod who;
mod workspaces;

use std::fs;
use std::path::PathBuf;

use scm_cli_test_harness::{Expect, Fixture, Reply, Run, Runner, Sandbox, TestTenant};
use serde_json::{Value, json};

const PROBE: &str = env!("CARGO_BIN_EXE_resource-probe");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");

const TEXAS: [&str; 2] = ["--folder", "Texas"];

/// The program, a tenant and the service it talks to.
struct World {
    sandbox: Sandbox,
    fixture: Fixture,
    tenant: TestTenant,
}

impl World {
    /// The program will sign in this many times.
    fn new(sign_ins: usize) -> Self {
        let sandbox = Sandbox::new().unwrap_or_else(|error| panic!("{error}"));
        let fixture = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
        let tenant = fixture.tenant();
        let file = tenant_file("lab", &fixture, &tenant);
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
        self.fixture.expect(
            expect.bearer(&self.tenant.access_token),
            Reply::json(status, answer),
        );
    }

    fn expect_empty(&self, expect: Expect) {
        self.fixture
            .expect(expect.bearer(&self.tenant.access_token), Reply::empty(204));
    }

    fn run(&self, args: &[&str]) -> Run {
        self.run_with(args, "")
    }

    fn run_with(&self, args: &[&str], stdin: &str) -> Run {
        Runner::new(&self.sandbox, PROBE)
            .args(args)
            .stdin(stdin)
            .run()
            .unwrap_or_else(|error| panic!("{error}"))
    }

    /// Runs it on a terminal, where standard output has everything.
    fn answer(&self, args: &[&str], typed: &str) -> Run {
        Runner::new(&self.sandbox, IN_TERMINAL)
            .args([PROBE])
            .args(args)
            .stdin(typed)
            .run()
            .unwrap_or_else(|error| panic!("{error}"))
    }

    fn file(&self, name: &str, contents: &str) -> String {
        let path = self.path(name);
        fs::write(&path, contents).unwrap_or_else(|error| panic!("{error}"));
        path.to_string_lossy().into_owned()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.sandbox.home().join(name)
    }

    /// Ends the test: the service got exactly the requests that were expected.
    fn done(self) {
        self.fixture
            .verify()
            .unwrap_or_else(|error| panic!("{error}"));
    }
}

/// The file of a tenant whose services are all in `fixture`.
fn tenant_file(name: &str, fixture: &Fixture, tenant: &TestTenant) -> String {
    let mut file = format!(
        "name = \"{name}\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
         [endpoints]\ntoken = \"{}\"\n",
        tenant.tsg_id,
        tenant.client_id,
        tenant.client_secret,
        fixture.token_url()
    );
    for service in ["apps", "sase", "strata"] {
        file.push_str(&format!("{service} = \"{}\"\n", fixture.url()));
    }
    file
}

/// Standard output as JSON, after a success.
fn data(run: &Run) -> Value {
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    serde_json::from_slice(run.stdout()).unwrap_or_else(|error| panic!("{error}"))
}

/// Standard error, after a failure that printed no data.
fn failure(run: &Run, code: i32) -> String {
    assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
    assert_eq!(run.stdout_text(), "");
    run.stderr_text().into_owned()
}

fn uuid(number: u32) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn address(number: u32, name: &str) -> Value {
    json!({
        "id": uuid(number), "name": name, "folder": "Texas", "ip_netmask": "192.0.2.1/32",
        "revision": number,
    })
}

/// A request for a page of the addresses in Texas.
fn page_of_texas(offset: u32, limit: u32) -> Expect {
    Expect::get("/addresses")
        .query("folder", "Texas")
        .query("offset", offset.to_string())
        .query("limit", limit.to_string())
}

fn page(items: impl IntoIterator<Item = Value>, total: usize) -> Value {
    json!({"data": items.into_iter().collect::<Vec<_>>(), "total": total})
}

fn names(list: &Value) -> Vec<&str> {
    let items = list.as_array().into_iter().flatten();
    items.filter_map(|item| item["name"].as_str()).collect()
}

fn args<'a>(words: &'a str, more: &[&'a str]) -> Vec<&'a str> {
    words.split(' ').chain(more.iter().copied()).collect()
}
