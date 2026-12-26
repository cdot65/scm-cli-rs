//! `sase ztna`: ZTNA Connector. Only `sase` has it, and no real tenant with a license was asked. So the answers have the
//! form of the vendor's document.

mod applications;
mod connector_groups;
mod connectors;
mod diagnostic_files;
mod discovered_applications;
mod onboarding;
mod subnets;
mod upgrades;
mod wildcards;

use scm_cli_test_harness::{Expect, Reply};
use serde_json::{Value, json};

use crate::{World, done, failure};

const API: &str = "/sse/connector/v2.0/api";
const REGION: &str = "americas";
/// Each change ends with it.
const LAST: &str =
    "nobody has tried yet whether a change of ZTNA Connector acts at once or needs a push\n";
/// In the status of each connector and group.
const TOKEN: &str = "invented-token-1";
const ACTIVE: &str = "invented-active-1";

impl World {
    /// The tenant has the region `americas`, and only the endpoint of ZTNA Connector.
    fn ztna(sign_ins: usize) -> Self {
        let world = done(Self::new(sign_ins));
        world.write_ztna("region = \"americas\"\n");
        world
    }

    fn write_ztna(&self, region: &str) {
        let (tenant, fixture) = (&self.tenant, &self.fixture);
        let file = format!(
            "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n{region}\
             [endpoints]\ntoken = \"{}\"\nsase = \"{}\"\n",
            tenant.tsg_id,
            tenant.client_id,
            tenant.client_secret,
            fixture.token_url(),
            fixture.url(),
        );
        done(self.sandbox.write_config("tenants/lab.toml", file));
    }

    /// An answer without a body, as every write has it.
    fn expect_nothing(&self, expect: Expect, status: u16) {
        let expect = expect.bearer(&self.tenant.access_token);
        self.fixture.expect(expect, Reply::empty(status));
    }
}

fn in_region(expect: Expect) -> Expect {
    expect.header("x-panw-region", REGION)
}

/// The request for a page of a list.
fn asks(path: &str, limit: &str, offset: &str) -> Expect {
    let expect = Expect::get(format!("{API}/{path}"));
    in_region(expect.query("limit", limit).query("offset", offset))
}

fn page(items: &[Value], total: usize) -> Value {
    json!({"data": items, "total": total, "limit": 100, "offset": 0})
}

#[test]
fn only_sase_has_the_area_and_its_help_says_what_was_tried() {
    let world = World::ztna(0);
    let help = |words: &str| {
        let run = world.run(&format!("sase ztna {words} --help"));
        let text = run.stdout_text().into_owned();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    for words in [
        "",
        "connector-groups",
        "connector-groups filter-values",
        "packet-captures",
        "packet-captures download",
        "tech-support-files",
        "tech-support-files start",
        "license",
        "onboarding",
        "onboarding start-offboarding",
        "applications",
        "discovered-applications",
        "subnets",
        "wildcards",
        "connector-groups schedule-upgrade",
        "connectors",
        "connectors quiesce",
        "connectors show-upgrade",
        "connector-images",
    ] {
        let help = help(words);
        assert!(
            help.contains("Nobody has seen this work with a real tenant yet: the only one that was asked refused every list"),
            "{words}: {help}"
        );
        assert!(!help.contains("firewalls"), "{words}: {help}");
    }
    // Only the lookup of an upgrade has a region, and not the request that changes something.
    for kind in ["connector-groups", "connectors"] {
        let about = help(kind);
        assert!(
            about.contains("Only those for the plan of an upgrade name none"),
            "{about}"
        );
        for command in ["show-upgrade", "schedule-upgrade", "cancel-upgrade"] {
            let help = help(&format!("{kind} {command}"));
            assert!(!help.contains("The requests go to one region"), "{help}");
            assert!(
                help.contains("The requests for the plan itself name no region"),
                "{help}"
            );
        }
    }
    let error = failure(&world.run("firewalls ztna connector-groups list"), 2);
    assert!(
        error.contains("only `scm sase` has this: use `scm sase ztna`"),
        "{error}"
    );
    world.done();
}

#[test]
fn without_a_region_nothing_is_sent_and_the_error_names_the_setting() {
    let world = World::ztna(0);
    world.write_ztna("");
    for words in [
        "packet-captures list --connector quay",
        "packet-captures start --connector quay --interface tunnel",
        "tech-support-files start --connector quay",
        "tech-support-files stop f1 --connector quay",
        "license get",
        "onboarding get",
        "onboarding start --dry-run",
        "onboarding start-offboarding --force",
    ] {
        let error = failure(&world.run(&format!("sase ztna {words}")), 1);
        assert!(
            error.contains("scm tenant update lab --region <REGION>"),
            "{words}: {error}"
        );
    }
    for words in [
        "list",
        "get lab",
        "create --name lab",
        "create --name lab --dry-run",
        "update lab --description x",
        "delete lab --force",
        "export",
        "list-connectors lab",
        "filter-values",
    ] {
        let error = failure(
            &world.run(&format!("sase ztna connector-groups {words}")),
            1,
        );
        assert!(
            error.contains("scm tenant update lab --region <REGION>"),
            "{words}: {error}"
        );
    }
    world.done();
}

/// Else it would read as a wrong password.
#[test]
fn an_error_says_that_the_license_can_be_missing() {
    for (status, says) in [
        (401, "the service did not accept the credentials (HTTP 401)"),
        (424, "the service returned an error (HTTP 424)"),
    ] {
        for words in ["list", "filter-values"] {
            // The SDK signs in again and asks a second time after the first.
            let times = if status == 401 { 2 } else { 1 };
            let world = World::ztna(times);
            let path = if words == "list" {
                asks("connector-groups", "100", "0")
            } else {
                in_region(Expect::get(format!("{API}/connector-groups/filters")))
            };
            world.expect_status(
                path.times(times),
                status,
                json!({"error": {"message": "no"}}),
            );
            let error = failure(
                &world.run(&format!("sase ztna connector-groups {words}")),
                1,
            );
            let license = "; a tenant without the license for ZTNA Connector gets this answer too";
            assert!(error.contains(&format!("{says}{license}")), "{error}");
            // It only reads.
            assert!(!error.contains("may already have acted"), "{error}");
            world.done();
        }
    }
}

/// `scm` asks for the subnets without the SDK's client.
#[test]
fn a_documented_reason_and_the_code_come_before_what_the_answer_can_mean() {
    let license = "; a tenant without the license for ZTNA Connector gets this answer too";
    for (status, more) in [(424, license), (400, "")] {
        for resource in ["connector-groups", "subnets"] {
            let world = World::ztna(1);
            let answer = json!({"_errors": [{"code": "E016", "message": "Invalid Credential"}]});
            world.expect_status(asks(resource, "100", "0"), status, answer);
            let error = failure(&world.run(&format!("sase ztna {resource} list")), 1);
            let says = format!("(HTTP {status}): Invalid Credential; its code is E016{more}\n");
            assert!(error.ends_with(&says), "{error}");
            world.done();
        }
    }
}

#[test]
fn filter_values_works_for_what_belongs_to_a_group_too() {
    for kind in [
        "applications",
        "discovered-applications",
        "subnets",
        "wildcards",
    ] {
        let world = World::ztna(2);
        let filters = || in_region(Expect::get(format!("{API}/{kind}/filters")));
        let words =
            format!("sase ztna {kind} filter-values --field name --search cra --output json");
        world.expect(
            filters().query("field", "name").query("search", "cra"),
            json!(["crane"]),
        );
        let run = world.run(&words);
        assert_eq!(crate::data(&run), json!([{"value": "crane"}]), "{kind}");
        world.expect_status(filters(), 500, json!({}));
        let error = failure(&world.run(&format!("sase ztna {kind} filter-values")), 1);
        // It only reads.
        assert!(!error.contains("may already have acted"), "{kind}: {error}");
        for words in [
            format!("sase ztna {kind} filter-values --field token_secret"),
            format!("sase ztna {kind} list --filter token_active=a"),
        ] {
            let error = failure(&world.run(&words), 2);
            assert!(error.contains("is a secret"), "{error}");
        }
        world.done();
    }
}
