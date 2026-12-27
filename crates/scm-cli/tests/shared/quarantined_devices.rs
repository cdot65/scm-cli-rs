//! `objects quarantined-devices`: a list of host IDs, which lives in no container.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, World, data, done, failure};

const PATH: &str = "/config/objects/v1/quarantined-devices";
const DEVICES: &str = "firewalls objects quarantined-devices";
const NOT_KNOWN: &str = "whether this is live at once or has to be pushed first, with `scm firewalls commit` or \
                         `scm sase commit`, is not known\n";

fn entry(host: &str, serial: &str) -> Value {
    json!({"host_id": host, "serial_number": serial})
}

/// A request with a filter would not be this one: `scm` compares by itself.
fn whole_list() -> Expect {
    Expect::get(PATH)
}

#[test]
fn both_domains_manage_the_quarantine() {
    let world = done(World::new(2 * 4));
    let (one, two) = (entry("host-1", "S-1"), entry("host-2", "S-2"));
    let both = json!([one, two]);
    for domain in DOMAINS {
        let devices = format!("{domain} objects quarantined-devices");
        world.expect(Expect::post(PATH).json(one.clone()), one.clone());
        let create = format!("{devices} create --name host-1 --serial-number S-1 --output json");
        let created = world.run(&create);
        assert_eq!(data(&created), one, "{domain}");
        let expected =
            format!("created the entry that puts the device host-1 in quarantine\n{NOT_KNOWN}");
        assert_eq!(created.stderr_text(), expected);

        world.expect(whole_list(), both.clone());
        let list = world.run(&format!("{devices} list --all --output json"));
        assert_eq!(data(&list), both, "{domain}");

        world.expect(whole_list(), both.clone());
        world.expect_empty(Expect::delete(PATH).query("host_id", "host-1"));
        let deleted = world.run(&format!("{devices} delete host-1 --force"));
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
        let expected = format!("deleted the quarantined device host-1\n{NOT_KNOWN}");
        assert_eq!(deleted.stderr_text(), expected);
    }
    world.done();
}

#[test]
fn a_list_can_be_of_one_host_or_one_serial_number() {
    let world = done(World::new(3));
    let answer = json!([
        entry("host-1", "S-1"),
        entry("host-1", "S-2"),
        {"host_id": "host-2"},
    ]);
    for (filter, hosts) in [
        ("--name host-1", json!([answer[0], answer[1]])),
        ("--serial-number S-2", json!([answer[1]])),
        ("--serial-number S", json!([])),
    ] {
        world.expect(whole_list(), answer.clone());
        let list = world.run(&format!("{DEVICES} list {filter} --output json"));
        assert_eq!(data(&list), hosts, "{filter}");
    }
    world.done();
}

/// The answer has no total. Whatever is no list is an error, and never an empty list.
#[test]
fn an_answer_in_another_form_is_an_error() {
    let answers = [
        json!({"data": [entry("host-1", "S-1")], "offset": 0, "limit": 200, "total": 1}),
        json!({}),
        json!(null),
    ];
    let world = done(World::new(answers.len()));
    for answer in answers {
        world.expect(whole_list(), answer);
        let error = failure(&world.run(&format!("{DEVICES} list")), 1);
        assert!(error.contains("nobody has seen this list"), "{error}");
    }
    world.done();
}

/// What a real tenant answered to the request that the vendor documents.
#[test]
fn a_failure_of_the_service_is_not_blamed_on_the_form_of_the_list() {
    let answer = || json!({"_errors": [{"code": "E003", "message": "Could not initiate the job for device quarantine"}]});
    let world = done(World::new(2 * 2 + 1));
    for domain in DOMAINS {
        for words in ["list", "delete host-1 --force"] {
            world.expect_status(whole_list(), 400, answer());
            let run = world.run(&format!("{domain} objects quarantined-devices {words}"));
            let error = failure(&run, 1);
            assert!(error.contains("HTTP 400"), "{error}");
            assert!(error.contains("the service itself fails"), "{error}");
            assert!(!error.contains("another form"), "{error}");
        }
    }
    world.expect_status(whole_list(), 409, answer());
    let error = failure(&world.run(&format!("{DEVICES} list")), 1);
    assert!(!error.contains("the service itself fails"), "{error}");
    world.done();
}

#[test]
fn a_deletion_says_what_it_does_before_it_asks() {
    let world = done(World::new(2));
    let list = json!([entry("host-1", "S-1")]);
    let what = "the quarantined device host-1, which lets it back in, as far as the rules of the tenant allow";
    world.expect(whole_list(), list.clone());
    let planned = world.run(&format!("{DEVICES} delete host-1 --dry-run"));
    let expected = format!("dry run: would delete {what}; nothing changed\n{NOT_KNOWN}");
    assert_eq!(planned.stderr_text(), expected);

    // Without a terminal nobody can answer.
    world.expect(whole_list(), list);
    let asked = world.run(&format!("{DEVICES} delete host-1"));
    assert_ne!(asked.code(), Some(0));
    world.done();
}

/// The call takes only the host ID, and the specification does not say what it deletes then.
#[test]
fn a_host_id_with_several_entries_is_not_deleted() {
    let world = done(World::new(2));
    let list = json!([entry("host-1", "S-1"), {"host_id": "host-1"}, entry("host-2", "S-3")]);
    for flag in ["--force", "--dry-run"] {
        world.expect(whole_list(), list.clone());
        let error = failure(&world.run(&format!("{DEVICES} delete host-1 {flag}")), 1);
        let expected = "2 quarantined devices have that name, and they have no ID to tell them apart; `list --name` \
                        shows them";
        assert!(error.contains(expected), "{error}");
    }
    world.done();
}

#[test]
fn an_entry_has_a_host_id_that_can_be_deleted_again() {
    let world = done(World::new(0));
    let long = "h".repeat(257);
    for (name, why) in [
        ("", "invalid or missing value for `--name"),
        (" ", "must not be empty"),
        ("a\tb", "control characters"),
        (&long, "at most 256 bytes"),
    ] {
        let words = [
            "sase",
            "objects",
            "quarantined-devices",
            "create",
            "--name",
            name,
        ];
        let run = world.run_words(&[&words[..], &["--dry-run"]].concat());
        assert_ne!(run.code(), Some(0), "{name:?}");
        assert!(run.stderr_text().contains(why), "{}", run.stderr_text());
        assert_eq!(run.stdout_text(), "");
    }
    world.done();
}

#[test]
fn there_is_no_other_command_and_no_folder() {
    let world = done(World::new(0));
    for command in [
        "get x",
        "update x",
        "replace x",
        "export",
        "import",
        "list --folder Texas",
    ] {
        failure(&world.run(&format!("{DEVICES} {command}")), 2);
    }
    let help = world.run(&format!("{DEVICES} delete --help"));
    let help = help.stdout_text();
    assert!(
        help.contains("does not say whether that deletes one of them or all"),
        "{help}"
    );
    assert!(
        help.contains("`list --name <host ID>` shows the entries with their serial numbers"),
        "{help}"
    );
    let help = world.run(&format!("{DEVICES} --help"));
    assert!(
        help.stdout_text()
            .contains("refused `list` and `create` with HTTP 400")
    );
    world.done();
}
