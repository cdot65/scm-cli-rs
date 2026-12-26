//! `commit`: what it refuses, what it says before the push, the one request, and what follows. The
//! answers have the form that the SDK documents.

use std::fs::File;
use std::os::fd::OwnedFd;

use scm_cli_test_harness::{Expect, Reply, Run, Runner, Signal, close_reader};
use serde_json::{Value, json};

use crate::folders::{PATH as FOLDERS, tree};
use crate::jobs::{
    GO_ON, PATIENCE, assert_has, error_of, expect_job, expect_list, job, listed, one, start,
};
use crate::{DOMAINS, SCM, World, data, done, failure, page, whole};

const PUSH: &str = "/config/operations/v1/config-versions/candidate:push";
const LOOK: &str = "`scm firewalls jobs list --all --tenant lab`";
/// No spaces, for tests that divide the words there.
const TICKET: &str = "ticket-12";
const ONE: &str = "firewalls commit --folder Texas --description ticket-12 --force";

fn expect_folders(world: &World, folders: &[Value]) {
    world.expect(whole(FOLDERS, "200"), page(0, folders, folders.len()));
}

fn push(folders: &[&str], admins: &[&str]) -> Expect {
    Expect::post(PUSH).json(json!({"folders": folders, "admin": admins, "description": TICKET}))
}

fn accepted(id: &str) -> Value {
    json!({"success": true, "job_id": id, "message": "s3cret message"})
}

impl World {
    /// Expects the look at the folders and the push of Texas with the changes of the service account.
    fn expect_push(&self, status: u16, answer: Value) {
        expect_folders(self, &tree());
        let request = push(&["Texas"], &[&self.tenant.client_id]);
        self.expect_status(request, status, answer);
    }

    /// Expects the two reads of a dry run.
    fn expect_reads(&self, jobs: &[Value]) {
        expect_folders(self, &tree());
        self.expect(listed("0"), page(0, jobs, jobs.len()));
    }
}

/// What an error says if nobody knows whether something was pushed.
#[track_caller]
fn assert_lost(error: &str) {
    assert_has(
        error,
        &[
            "the service may have pushed",
            "do not push again before",
            LOOK,
        ],
    );
    assert!(!error.contains("nothing was pushed"), "{error}");
}

#[test]
fn both_domains_push_only_the_changes_of_the_service_account_and_show_the_job() {
    for domain in DOMAINS {
        let world = done(World::new(2));
        expect_folders(&world, &tree());
        let request = push(&["Texas", "Ohio"], &[&world.tenant.client_id]);
        world.expect(request, accepted("7"));
        expect_job(&world, "ACT", "PEND");
        expect_job(&world, "FIN", "OK");
        expect_list(&world, &[job("8", "7", "FIN", "OK")]);
        let run = world.run(&format!(
            "{domain} commit --folder Texas --folder Ohio --description {TICKET} --force --output json"
        ));
        assert_eq!(data(&run)["id"], "7");
        let told = run.stderr_text();
        assert_has(
            &told,
            &[
                &format!("job 7; `scm {domain} jobs wait 7 --tenant lab` waits for it"),
                "job 7 and the 1 job below it have ended with OK",
            ],
        );
        assert!(!told.contains("s3cret"), "{told}");
        world.done();
    }
}

#[test]
fn an_admin_that_is_named_takes_the_place_of_the_service_account() {
    for (typed, admins) in [
        (
            "--admin ann@example.com --admin bob@example.com",
            &["ann@example.com", "bob@example.com"][..],
        ),
        ("--admin all", &["all"]),
    ] {
        let world = done(World::new(2));
        expect_folders(&world, &tree());
        world.expect(push(&["Texas"], admins), accepted("7"));
        let run = world.run(&format!("{ONE} {typed} --no-wait"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        world.done();
    }
}

/// Nothing is asked and nothing is sent, not even to sign in.
#[test]
fn wrong_flags_are_usage_errors() {
    let long = "x".repeat(256);
    let texas = ["--folder", "Texas"];
    let what = ["--description", TICKET];
    let both = [texas, what].concat();
    let with = |more: &[&'static str]| [&both[..], more].concat();
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (what.to_vec(), "--folder"),
        (texas.to_vec(), "--description"),
        (with(&["--folder", "Texas"]), "same folder"),
        (with(&["--folder", " "]), "--folder"),
        (with(&["--folder", "s3c\nret"]), "`--folder`"),
        (
            [&texas[..], &["--description", " "]].concat(),
            "`--description`",
        ),
        (
            [&texas[..], &["--description", "a\nb"]].concat(),
            "`--description`",
        ),
        (
            [&texas[..], &["--description", &long]].concat(),
            "`--description`",
        ),
        (
            with(&["--admin", "all", "--admin", "s3cret"]),
            "`--admin all`",
        ),
        (
            with(&["--admin", "s3cret", "--admin", "all"]),
            "`--admin all`",
        ),
        (
            with(&["--admin", "s3cret", "--admin", "s3cret"]),
            "same admin",
        ),
        (with(&["--admin", "s3cret,all"]), "comma"),
        (with(&["--admin", ""]), "`--admin`"),
        (with(&["--admin", " s3cret"]), "`--admin`"),
        (with(&["--no-wait", "--wait-timeout", "5"]), "--no-wait"),
    ];
    let world = done(World::new(0));
    for (flags, says) in cases {
        for last in ["--force", "--dry-run"] {
            let words = [&["firewalls", "commit"], &flags[..], &[last]].concat();
            let error = failure(&world.run_words(&words), 2);
            assert!(error.contains(says), "{words:?}: {error}");
            assert!(!error.contains("s3c"), "{words:?}: {error}");
        }
    }
    for odd in ["ALL", "All", " all", "all ", "a ll", "\tall"] {
        let words = [&["sase", "commit"], &both[..], &["--force", "--admin", odd]].concat();
        let error = failure(&world.run_words(&words), 2);
        assert!(error.contains("`all`"), "{odd:?}: {error}");
    }
    world.done();
}

/// Without `--admin` it would push the changes of everybody, although nobody said so.
#[test]
fn a_client_id_that_reads_like_all_is_not_sent() {
    let world = done(World::new(0));
    let file =
        std::fs::read_to_string(world.sandbox.config_home().join("scm-cli/tenants/lab.toml"));
    let file = file.unwrap().replace(&world.tenant.client_id, "all");
    done(world.sandbox.write_config("tenants/lab.toml", file));
    let error = error_of(&world.run(ONE), 1);
    assert_has(&error, &["client ID", "`all`", "nothing was pushed"]);
    world.done();
}

/// `--force` leaves out only the question.
#[test]
fn a_folder_that_is_not_exactly_one_in_the_list_is_never_sent() {
    let twice = json!({"id": crate::id(8), "name": "Twin", "parent": "All", "type": "container"});
    let mut again = twice.clone();
    again["id"] = crate::id(9).into();
    // The service would have to guess which one is meant.
    let mut firewall = tree()[4].clone();
    firewall["name"] = "Ohio".into();
    firewall["id"] = crate::id(10).into();
    let folders = [tree(), vec![twice, again, firewall]].concat();
    for (name, says) in [
        ("Dallas", "exact name"),
        ("texas", "exact name"),
        ("Tex", "exact name"),
        ("Texas ", "exact name"),
        ("Texas,Austin", "exact name"),
        ("Shared", "`Shared` is not in the list of folders"),
        ("fw-1", "is a firewall"),
        ("Twin", "several"),
        ("Ohio", "several"),
    ] {
        for last in ["--force", "--dry-run"] {
            let world = done(World::new(1));
            expect_folders(&world, &folders);
            let words = ["sase", "commit", "--description", TICKET, last];
            let words = [&words[..], &["--folder", "Texas", "--folder", name]].concat();
            let error = failure(&world.run_words(&words), 1);
            assert_has(&error, &[says, "nothing was pushed"]);
            if name != "Shared" {
                assert_has(&error, &["`--folder` number 2"]);
                assert!(!error.contains(name), "{error}");
            }
            world.done();
        }
    }
}

#[test]
fn a_folder_on_a_later_page_is_found() {
    let world = done(World::new(2));
    let mut folders = tree();
    let more = (100..296).map(|n| {
        json!({"id": crate::id(n), "name": format!("f{n}"), "parent": "Ohio", "type": "container"})
    });
    folders.extend(more);
    let last = |offset: &str| {
        Expect::get(FOLDERS)
            .query("limit", "200")
            .query("offset", offset)
    };
    world.expect(last("0"), page(0, &folders[..200], 201));
    world.expect(last("200"), page(200, &folders[200..], 201));
    world.expect(push(&["f295"], &[&world.tenant.client_id]), accepted("7"));
    let run = world.run(&format!("{} --no-wait", ONE.replace("Texas", "f295")));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn a_list_of_folders_that_is_not_whole_stops_the_push() {
    for (status, answer) in [
        (500, json!({})),
        (404, json!({})),
        (200, json!({"data": tree(), "offset": 0, "limit": 200})),
        (200, page(0, &tree(), 2)),
    ] {
        let world = done(World::new(1));
        world.expect_status(whole(FOLDERS, "200"), status, answer);
        let error = error_of(&world.run(ONE), 1);
        assert_has(&error, &["nothing was pushed"]);
        world.done();
    }
}

fn dry_run(world: &World, more: &str) -> Run {
    world.run(&format!(
        "firewalls commit --folder Texas --folder Ohio --description {TICKET} --dry-run {more}"
    ))
}

#[test]
fn a_dry_run_says_what_a_push_may_reach_and_only_reads() {
    let world = done(World::new(1));
    world.expect_reads(&[
        job("4", "0", "PUSHFAIL", "FAIL"),
        job("5", "0", "FIN", "FAIL"),
        job("6", "0", "ACT", "PEND"),
    ]);
    let run = dry_run(&world, "--output json");
    assert_eq!((run.code(), run.stdout()), (Some(0), &b""[..]));
    let told = run.stderr_text();
    let client = &world.tenant.client_id;
    assert_has(
        &told,
        &[
            &format!("the tenant lab (TSG ID {})", world.tenant.tsg_id),
            "\nfolder Texas, with 1 folder (Austin) and 1 firewall below it\n",
            "\nfolder Ohio, with no folder and no firewall below it\n",
            &format!("only those of the service account that scm signs in with, {client}\n"),
            "\ndescription: ticket-12\n",
            "\nconfiguration jobs that have not ended: 6 (fw-6) with the status ACT\n",
            "may reach",
            "users",
            "cannot show the changes themselves",
            "web interface of Strata Cloud Manager",
            "dry run: nothing was sent\n",
        ],
    );
    for never in ["no changes", "s3cret", "everybody", "fw-5"] {
        assert!(!told.contains(never), "{told}");
    }
    world.done();
}

#[test]
fn a_dry_run_names_at_most_20_folders_below_each() {
    let world = done(World::new(1));
    let mut folders = tree();
    folders.extend((100..122).map(|n| {
        json!({"id": crate::id(n), "name": format!("f{n}"), "parent": "Ohio", "type": "container"})
    }));
    expect_folders(&world, &folders);
    world.expect(listed("0"), page(0, &[], 0));
    let run = dry_run(&world, "");
    let names: Vec<String> = (100..120).map(|n| format!("f{n}")).collect();
    let line = format!(
        "\nfolder Ohio, with 22 folders ({} and 2 more) and no firewall below it\n",
        names.join(", ")
    );
    assert_has(&run.stderr_text(), &[&line]);
    world.done();
}

/// Only with its warning: it takes along what others have not finished.
#[test]
fn help_says_what_a_push_of_prisma_access_needs_and_what_that_takes_along() {
    for domain in DOMAINS {
        let world = done(World::new(0));
        let run = world.run(&format!("{domain} commit --help"));
        assert_has(
            &run.stdout_text(),
            &[
                "the first push of Prisma Access, and each that brings in mobile users or remote networks",
                "`Mobile Users`, `Remote Networks` and `Service Connections` together and `--admin all`",
                "nobody has tried",
                "two pushes of a folder with one firewall were delivered on 2026-12-25",
                "a push to Prisma Access that is delivered, `--admin`, or several folders or firewalls in one push",
                "`--admin all` also pushes what others have not finished yet",
                "`jobs list --all`",
            ],
        );
        world.done();
    }
}

#[test]
fn a_dry_run_with_all_says_that_unfinished_changes_of_others_go_live() {
    let world = done(World::new(1));
    world.expect_reads(&[]);
    let run = dry_run(&world, "--admin all");
    assert_has(
        &run.stderr_text(),
        &[
            "changes: those of EVERYBODY, also what others have not finished yet, which then goes live too",
            "that have not ended: none\n",
        ],
    );
    world.done();

    let world = done(World::new(1));
    world.expect_reads(&[]);
    let run = dry_run(&world, "--admin ann@example.com --admin bob@example.com");
    let told = run.stderr_text();
    assert_has(
        &told,
        &["changes: those of ann@example.com, bob@example.com\n"],
    );
    assert!(!told.contains("service account"), "{told}");
    world.done();
}

#[test]
fn a_dry_run_goes_on_if_the_jobs_cannot_be_read() {
    let world = done(World::new(1));
    expect_folders(&world, &tree());
    world.expect_status(listed("0"), 500, json!({}));
    let run = dry_run(&world, "");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_has(
        &run.stderr_text(),
        &[
            "that have not ended: not known, because",
            "HTTP 500",
            "nothing was sent",
        ],
    );
    world.done();
}

#[test]
fn without_a_terminal_it_stops_unless_it_is_forced() {
    let world = done(World::new(1));
    world.expect_reads(&[]);
    let run = world.run_with(&ONE.replace(" --force", ""), "y\n");
    let error = error_of(&run, 1);
    assert_has(&error, &["`--force`"]);
    world.done();
}

/// The fixture fails on a second request of any kind, also on another sign-in.
#[test]
fn a_refused_push_is_sent_once_and_pushed_nothing() {
    for status in [
        307, 308, 400, 401, 403, 404, 405, 406, 409, 410, 411, 413, 414, 415, 422, 429, 431,
    ] {
        let world = done(World::new(2));
        world.expect_push(status, json!({"message": "s3cret"}));
        let error = error_of(&world.run(ONE), 1);
        assert_has(&error, &["nothing was pushed", &format!("HTTP {status}")]);
        assert!(!error.contains("may have pushed"), "{error}");
        assert_eq!(error.contains("role"), status == 403, "{error}");
        world.done();
    }
}

/// A read signs in again and is repeated. The push after it is not.
#[test]
fn a_new_sign_in_never_repeats_the_push() {
    let world = done(World::new(3));
    world.expect_status(whole(FOLDERS, "200"), 401, json!({}));
    world.expect_push(401, json!({}));
    let error = error_of(&world.run(ONE), 1);
    assert_has(&error, &["nothing was pushed"]);
    world.done();
}

#[test]
fn a_lost_answer_is_not_sent_again_and_says_how_to_look() {
    for status in [
        301, 302, 303, 402, 408, 412, 418, 499, 500, 502, 503, 504, 599,
    ] {
        let world = done(World::new(2));
        world.expect_push(status, json!({"message": "s3cret"}));
        let error = error_of(&world.run(ONE), 1);
        assert_lost(&error);
        assert_has(&error, &[&format!("HTTP {status}")]);
        world.done();
    }
    // It was accepted, and nobody can read as what.
    for answer in [
        Reply::empty(204),
        Reply::empty(200).body("s3cret"),
        Reply::json(200, json!([])),
        Reply::json(200, json!({"success": true, "message": "s3cret"})),
        Reply::json(200, json!({"job_id": "7", "message": "s3cret"})),
    ] {
        let world = done(World::new(2));
        expect_folders(&world, &tree());
        let request = push(&["Texas"], &[&world.tenant.client_id]);
        let request = request.bearer(&world.tenant.access_token);
        world.fixture.expect(request, answer);
        assert_lost(&error_of(&world.run(ONE), 1));
        world.done();
    }
}

#[test]
fn a_push_that_is_not_confirmed_is_not_known_to_have_done_nothing() {
    for (success, id) in [(false, "7"), (false, ""), (true, ""), (true, " ")] {
        for more in ["", " --no-wait"] {
            let world = done(World::new(2));
            let answer = json!({"success": success, "job_id": id, "message": "s3cret"});
            world.expect_push(200, answer);
            let error = error_of(&world.run(&format!("{ONE}{more}")), 1);
            assert_lost(&error);
            assert_eq!(error.contains("job 7"), id == "7", "{error}");
            world.done();
        }
    }
}

/// Somebody would copy the command into a shell.
#[test]
fn a_job_id_that_is_no_plain_word_is_in_no_command() {
    for id in ["7; echo gulls", "$(gulls)", "../gulls", "-gulls", "gulls\n"] {
        for more in ["", " --no-wait"] {
            let world = done(World::new(2));
            world.expect_push(200, accepted(id));
            let error = failure(&world.run(&format!("{ONE}{more}")), 1);
            assert_lost(&error);
            assert!(!error.contains("gulls"), "{error}");
            world.done();
        }
    }
}

#[test]
fn a_job_that_the_service_does_not_know_yet_is_waited_for() {
    let world = done(World::new(2));
    world.expect_push(200, accepted("7"));
    world.expect_status(one("7"), 404, json!({}));
    expect_job(&world, "FIN", "OK");
    expect_list(&world, &[]);
    let run = world.run(&format!("{ONE} --output json"));
    assert_eq!(data(&run)["id"], "7");
    assert_has(&run.stderr_text(), &["does not know the job 7 yet"]);
    world.done();

    // It never becomes a success.
    let world = done(World::new(2));
    world.expect_push(200, accepted("7"));
    world.expect_status(one("7"), 404, json!({}));
    let error = error_of(&world.run(&format!("{ONE} --wait-timeout 0")), 1);
    assert_has(
        &error,
        &[
            "not finished after 0 seconds",
            "does not know the job 7 yet",
            "do not push again",
            GO_ON,
        ],
    );
    world.done();

    // Once it was there, that it is gone is no matter of time.
    let world = done(World::new(2));
    world.expect_push(200, accepted("7"));
    expect_job(&world, "ACT", "PEND");
    world.expect_status(one("7"), 404, json!({}));
    let error = error_of(&world.run(ONE), 1);
    assert_has(
        &error,
        &[
            "cannot be looked at",
            "HTTP 404",
            "do not push again",
            GO_ON,
        ],
    );
    world.done();
}

#[test]
fn a_push_that_failed_or_failed_below_its_job_is_a_failure() {
    let world = done(World::new(2));
    world.expect_push(200, accepted("7"));
    expect_job(&world, "FIN", "FAIL");
    let error = error_of(&world.run(ONE), 1);
    assert_has(
        &error,
        &["job 7 has ended with the result FAIL", "jobs get 7"],
    );
    world.done();

    let world = done(World::new(2));
    world.expect_push(200, accepted("7"));
    expect_job(&world, "FIN", "OK");
    expect_list(&world, &[job("8", "7", "PUSHFAIL", "FAIL")]);
    let error = error_of(&world.run(ONE), 1);
    assert_has(
        &error,
        &[
            "the job 7 was committed, but not delivered",
            "8 (fw-8) with the status PUSHFAIL and the result FAIL",
            "`scm firewalls jobs get 8 --tenant lab` shows why",
        ],
    );
    assert!(!error.contains("push again"), "{error}");
    world.done();
}

#[test]
fn without_waiting_it_shows_the_id_and_claims_no_end() {
    for (output, shown) in [("json", "{\n  \"id\": \"7\"\n}\n"), ("pretty", "ID: 7\n")] {
        let world = done(World::new(2));
        world.expect_push(200, accepted("7"));
        let run = world.run(&format!("{ONE} --no-wait --output {output}"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert_eq!(run.stdout_text(), shown);
        let told = run.stderr_text();
        assert_has(
            &told,
            &["accepted the push as the job 7", "not finished", GO_ON],
        );
        assert!(!told.contains("ended with OK"), "{told}");
        world.done();
    }
}

#[test]
fn the_id_is_there_before_the_waiting_and_a_signal_loses_nothing() {
    for (signal, code) in [(Signal::Interrupt, 130), (Signal::Terminate, 143)] {
        let world = done(World::new(2));
        world.expect_push(200, accepted("7"));
        let look = one("7").bearer(&world.tenant.access_token);
        world.fixture.expect(look, Reply::stall());
        let mut running = start(&world, ONE);
        done(running.wait_for_stderr(GO_ON));
        done(world.fixture.wait_for_requests(5, PATIENCE));
        done(running.signal(signal));
        let error = error_of(&done(running.finish()), code);
        assert_has(&error, &["interrupted", "do not push again", GO_ON]);
        world.done();
    }
}

#[test]
fn a_signal_during_the_push_says_that_it_may_have_happened() {
    let world = done(World::new(2));
    expect_folders(&world, &tree());
    let request = push(&["Texas"], &[&world.tenant.client_id]);
    let request = request.bearer(&world.tenant.access_token);
    world.fixture.expect(request, Reply::stall());
    let running = start(&world, ONE);
    done(world.fixture.wait_for_requests(4, PATIENCE));
    done(running.signal(Signal::Interrupt));
    assert_lost(&error_of(&done(running.finish()), 130));
    world.done();
}

/// The second sign-in is for the push, which then never leaves.
#[test]
fn a_sign_in_that_fails_before_the_push_says_that_nothing_was_pushed() {
    let world = done(World::new(1));
    expect_folders(&world, &tree());
    let url = world.fixture.token_url();
    let path = url.strip_prefix(&world.fixture.url()).unwrap_or_default();
    let tenant = &world.tenant;
    let token = Expect::post(path)
        .oauth_client(&tenant.client_id, &tenant.client_secret)
        .any_body();
    world.fixture.expect(token, Reply::json(500, json!({})));
    let error = error_of(&world.run(ONE), 1);
    assert_has(&error, &["nothing was pushed"]);
    assert!(!error.contains("may have"), "{error}");
    world.done();
}

#[test]
fn quiet_and_a_trace_have_no_description_no_admin_and_no_text_of_the_service() {
    let admin = "ann@example.com";
    let no_text = |text: &str| {
        for private in [TICKET, admin, "s3cret"] {
            assert!(!text.contains(private), "{text}");
        }
    };
    let world = done(World::new(3));
    expect_folders(&world, &tree());
    world.expect(push(&["Texas"], &[admin]), accepted("7"));
    expect_job(&world, "FIN", "FAIL");
    let run = world.run(&format!("{ONE} --admin {admin} --quiet --debug"));
    let stderr = failure(&run, 1);
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    no_text(&stderr);

    world.expect_reads(&[]);
    let run = dry_run(&world, &format!("--admin {admin} --quiet --debug"));
    assert_eq!((run.code(), &*run.stderr_text()), (Some(0), ""));
    let folder = world.sandbox.home().join(".local/state/scm-cli/traces");
    let traces: Vec<_> = std::fs::read_dir(folder).unwrap().collect();
    assert_eq!(traces.len(), 2);
    for trace in traces {
        no_text(&std::fs::read_to_string(trace.unwrap().path()).unwrap());
    }
    world.done();
}

/// A script needs the ID even if the disk is full.
#[test]
fn a_failed_write_still_names_the_job() {
    if !std::path::Path::new("/dev/full").exists() {
        return;
    }
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full");
    assert_names_the_job(full.unwrap());
}

/// Nobody has the ID then, so this is no reader that has all it wants.
#[test]
fn a_closed_pipe_still_names_the_job() {
    let (reader, writer) = std::io::pipe().unwrap();
    done(close_reader(reader, &writer));
    assert_names_the_job(OwnedFd::from(writer).into());
}

#[track_caller]
fn assert_names_the_job(stdout: File) {
    let world = done(World::new(2));
    world.expect_push(200, accepted("7"));
    let args = format!("{ONE} --no-wait --quiet");
    let run = done(
        Runner::new(&world.sandbox, SCM)
            .args(args.split(' '))
            .stdout_to(stdout)
            .run(),
    );
    assert_eq!(run.code(), Some(1));
    assert_has(&run.stderr_text(), &["standard output", GO_ON]);
    world.done();
}
