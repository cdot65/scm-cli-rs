//! `packet-captures` and `tech-support-files`: what a connector records of itself.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::{API, TOKEN, asks, page};
use crate::jobs::assert_has;
use crate::{World, data, failure};

/// Each resource, and its name in the path.
const KINDS: [(&str, &str); 2] = [
    ("packet-captures", "pcaps"),
    ("tech-support-files", "tech-support-files"),
];
/// What a file has in it, and what a download address could have. Nothing may show either.
const PRIVATE: &str = "gull-private-1";

fn file(id: &str, state: &str) -> Value {
    json!({"id": id, "state": state, "date": "2026-03-01", "filename": format!("{id}.tgz"), "filesize": 2048})
}

/// As `scm` shows it, with the ID of its connector.
fn shown(file: &Value) -> Value {
    let mut file = file.clone();
    file["connector"] = "c1".into();
    file
}

/// Without the region, which the vendor does not list for these requests.
fn at(method: fn(String) -> Expect, path: &str) -> Expect {
    method(format!("{API}/connectors/c1/{path}"))
}

impl World {
    /// Expects the look for the connector `quay`.
    fn connector(&self) {
        let quay = json!({"oid": "c1", "name": "quay", "token_secret": TOKEN});
        let berth = json!({"oid": "c2", "name": "berth"});
        self.expect(asks("connectors", "100", "0"), page(&[quay, berth], 2));
    }

    fn files(&self, path: &str, files: &[Value]) {
        self.expect(at(Expect::get, path), json!({"data": files}));
    }

    fn answers(&self, expect: Expect, reply: Reply) {
        self.fixture
            .expect(expect.bearer(&self.tenant.access_token), reply);
    }

    fn new_file(&self) -> PathBuf {
        self.sandbox.home().join("new.bin")
    }

    /// Runs a command on the connector, and looks for what may not be shown, also in the trace.
    #[track_caller]
    fn on_quay(&self, words: &str) -> Run {
        let run = self.run(&format!("sase ztna {words} --connector quay --debug"));
        let stderr = run.stderr_text();
        let trace = stderr.lines().find_map(|line| {
            let (_, path) = line.split_once("debug trace: ")?;
            fs::read_to_string(path).ok()
        });
        let trace = trace.unwrap_or_default();
        assert!(trace.contains("/connectors"), "{stderr}");
        for text in [&run.stdout_text(), &stderr, &trace.into()] {
            assert!(!text.contains(PRIVATE) && !text.contains(TOKEN), "{text}");
        }
        // The vendor's document has the region only for the look for the connector.
        for request in self.fixture.requests() {
            let path = request.path();
            if path.starts_with(&format!("{API}/connectors")) {
                let headers = request.header_names();
                let has_region = headers.iter().any(|name| name == "x-panw-region");
                assert_eq!(has_region, !path.contains("/connectors/"), "{path}");
            }
        }
        run
    }

    fn download(&self, resource: &str) -> Run {
        let file = self.new_file();
        self.on_quay(&format!(
            "{resource} download f1 --to-file {}",
            file.display()
        ))
    }
}

/// The last line of standard error.
#[track_caller]
fn error_of(run: &Run) -> String {
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    let stderr = run.stderr_text();
    stderr.lines().last().unwrap_or_default().to_owned()
}

#[test]
fn the_files_of_a_connector_are_listed() {
    for (resource, path) in KINDS {
        let world = World::ztna(4);
        let mut odd = file("f2", "inprogress");
        // Nobody says that there is such a field. Its name does not say that it is a secret.
        odd["place"] = format!("https://files.example.com/f2?sig={PRIVATE}").into();
        let files = [file("f1", "complete"), odd];
        world.connector();
        world.files(path, &files);
        let list = data(&world.on_quay(&format!("{resource} list --output json")));
        assert_eq!(list[0], shown(&files[0]));
        assert_eq!(list[1]["place"], "[redacted]");

        world.connector();
        world.files(path, &files);
        let table = world.on_quay(&format!("{resource} list --output table"));
        let table = table.stdout_text();
        assert_has(&table, &["f1", "complete", "2026-03-01", "f1.tgz", "2048"]);

        // It says nothing of the files, so it does not mean that there are none.
        world.connector();
        world.expect(at(Expect::get, path), json!({}));
        let error = error_of(&world.on_quay(&format!("{resource} list")));
        assert!(error.contains("without the list"), "{error}");

        // A part is never shown as the whole.
        world.connector();
        world.expect(at(Expect::get, path), json!({"data": files, "total": 9}));
        assert_eq!(
            world.on_quay(&format!("{resource} list --all")).code(),
            Some(1)
        );
        world.done();
    }
}

/// The SDK takes `message` for a text and the vendor for a number, and `port` the other way round.
#[test]
fn a_capture_is_started_and_its_answer_is_shown_as_it_came() {
    for message in [json!(0), json!("started")] {
        let world = World::ztna(2);
        let answer = json!({"id": "f1", "status": "CDBG_OK", "message": message, "place": PRIVATE});
        let shown =
            json!({"id": "f1", "status": "CDBG_OK", "message": message, "place": "[redacted]"});
        world.connector();
        let sent = json!({"interface": "tunnel", "host": "192.0.2.7", "protocol": "TCP"});
        world.expect(at(Expect::post, "pcaps").json(sent), answer.clone());
        let words = "--interface tunnel --host 192.0.2.7 --protocol TCP --output json";
        let run = world.on_quay(&format!("packet-captures start {words}"));
        assert_eq!(data(&run), shown);
        assert_has(&run.stderr_text(), &["packet-captures stop"]);

        world.connector();
        world.files("pcaps", &[file("f1", "inprogress")]);
        world.expect(at(Expect::post, "pcaps/f1:stop"), answer);
        let run = world.on_quay("packet-captures stop f1 --output json");
        assert_eq!(data(&run), shown);
        assert_has(&run.stderr_text(), &["asked", "packet-captures list"]);
        world.done();
    }
}

/// With HTTP 200, but the vendor has a word for a failure in the answer.
#[test]
fn an_answer_that_does_not_say_ok_is_a_failure() {
    for answer in [
        json!({"id": "f1", "status": "CDBG_ERROR", "message": 7}),
        json!({"id": "f1"}),
        json!({}),
    ] {
        let world = World::ztna(2);
        world.connector();
        let sent = json!({"interface": "internal"});
        world.expect(at(Expect::post, "pcaps").json(sent), answer.clone());
        let words = "packet-captures start --interface internal --output json";
        let run = world.on_quay(words);
        assert_has(&error_of(&run), &["CDBG_OK", "packet-captures list"]);
        let shown: Value = serde_json::from_slice(run.stdout()).unwrap();
        assert_eq!(shown, answer);

        world.connector();
        world.files("pcaps", &[file("f1", "inprogress")]);
        world.expect(at(Expect::post, "pcaps/f1:stop"), answer);
        let run = world.on_quay("packet-captures stop f1 --output json");
        assert_has(&error_of(&run), &["CDBG_OK", "packet-captures list"]);
        world.done();
    }
}

/// Nobody knows what the service says in its answer. It could be the address of the file.
#[test]
fn a_secret_in_the_answer_of_a_capture_is_not_shown() {
    let address = format!("https://files.example.com/f1?token={PRIVATE}");
    let object = json!({"url": address, "password": PRIVATE});
    let failed = format!("upload to {address} failed");
    let of =
        |status: &str, message: Value| json!({"id": "f1", "status": status, "message": message});
    for (answer, code, says) in [
        (
            of("CDBG_OK", address.clone().into()),
            0,
            "files.example.com",
        ),
        (of("CDBG_ERROR", failed.into()), 1, "upload to"),
        (of("CDBG_OK", object.clone()), 0, "[redacted]"),
        (json!([object]), 1, ""),
        (address.clone().into(), 1, ""),
    ] {
        for output in ["json", "pretty"] {
            let world = World::ztna(2);
            world.connector();
            let sent = at(Expect::post, "pcaps").any_body();
            world.expect(sent, answer.clone());
            let start = "packet-captures start --interface tunnel";
            let start = world.on_quay(&format!("{start} --output {output}"));
            world.connector();
            world.files("pcaps", &[file("f1", "inprogress")]);
            world.expect(at(Expect::post, "pcaps/f1:stop"), answer.clone());
            let stop = world.on_quay(&format!("packet-captures stop f1 --output {output}"));
            for run in [start, stop] {
                assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
                let shown = run.stdout_text();
                assert!(shown.contains(says), "{shown}");
                assert_eq!(shown.is_empty(), says.is_empty(), "{shown}");
            }
            world.done();
        }
    }
}

/// Also for the requests that `scm` makes without the SDK's types.
#[test]
fn a_refusal_that_can_mean_a_missing_license_says_so() {
    for (words, before, method, path) in [
        (
            "packet-captures list",
            None,
            Expect::get as fn(String) -> Expect,
            "pcaps",
        ),
        (
            "packet-captures start --interface tunnel",
            None,
            Expect::post,
            "pcaps",
        ),
        (
            "packet-captures stop f1",
            Some("pcaps"),
            Expect::post,
            "pcaps/f1:stop",
        ),
        (
            "tech-support-files list",
            None,
            Expect::get,
            "tech-support-files",
        ),
    ] {
        for status in [401, 424] {
            // A read is asked again after HTTP 401, with a new sign-in.
            let times = if status == 401 && words.ends_with("list") {
                2
            } else {
                1
            };
            let world = World::ztna(times);
            world.connector();
            if let Some(path) = before {
                world.files(path, &[file("f1", "inprogress")]);
            }
            for _ in 0..times {
                let mut asked = at(method, path);
                if words.contains("start") {
                    asked = asked.any_body();
                }
                world.expect_status(asked, status, json!({}));
            }
            let error = error_of(&world.on_quay(words));
            assert_has(&error, &[&format!("HTTP {status}"), "without the license"]);
            world.done();
        }
    }
}

/// It was started, but nobody could stop it without the ID.
#[test]
fn a_capture_without_an_id_is_an_error() {
    let world = World::ztna(1);
    world.connector();
    let sent = json!({"interface": "external"});
    world.expect(
        at(Expect::post, "pcaps").json(sent),
        json!({"status": "CDBG_OK"}),
    );
    let run = world.on_quay("packet-captures start --interface external");
    assert_has(&error_of(&run), &["no ID", "packet-captures list"]);
    world.done();
}

#[test]
fn the_port_and_what_no_capture_takes_are_refused_before_any_request() {
    let world = World::ztna(0);
    let start = "sase ztna packet-captures start --connector quay";
    for words in [
        "",
        "--interface internal --port 443",
        "--interface wan",
        "--interface internal --protocol tls",
        "--interface internal --host quay.example.com",
    ] {
        failure(&world.run(&format!("{start} {words}")), 2);
    }
    let help = world.run("sase ztna packet-captures start --help");
    let help = help.stdout_text().into_owned();
    let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_has(
        &help,
        &["no flag for the port", "refused every list with HTTP 424"],
    );
    world.done();
}

#[test]
fn a_start_or_a_stop_is_sent_once() {
    for (words, before, request) in [
        ("packet-captures start --interface tunnel", None, "pcaps"),
        ("packet-captures stop f1", Some("pcaps"), "pcaps/f1:stop"),
        (
            "tech-support-files start",
            Some("tech-support-files"),
            "tech-support-files",
        ),
        (
            "tech-support-files stop f1",
            Some("tech-support-files"),
            "tech-support-files/f1:stop",
        ),
    ] {
        let world = World::ztna(1);
        world.connector();
        if let Some(path) = before {
            world.files(path, &[file("f1", "inprogress")]);
        }
        let sent = at(Expect::post, request).any_body();
        world.expect_status(sent, 503, json!({"error": PRIVATE}));
        let error = error_of(&world.on_quay(words));
        assert_has(&error, &["may already have acted", "list --connector"]);
        world.done();
    }
}

/// The answer has nothing, not even an ID.
#[test]
fn a_new_tech_support_file_is_found_in_the_list() {
    const PATH: &str = "tech-support-files";
    let old = file("f1", "complete");
    for (after, finds) in [
        (vec![old.clone(), file("f2", "inprogress")], true),
        (vec![old.clone()], false),
        (
            vec![
                old.clone(),
                file("f2", "inprogress"),
                file("f3", "inprogress"),
            ],
            false,
        ),
    ] {
        let world = World::ztna(1);
        world.connector();
        world.files(PATH, std::slice::from_ref(&old));
        world.answers(at(Expect::post, PATH), Reply::empty(200));
        world.files(PATH, &after);
        let run = world.on_quay("tech-support-files start --output json");
        if finds {
            assert_eq!(data(&run), shown(&after[1]));
            assert_has(&run.stderr_text(), &["tech-support-files stop"]);
        } else {
            assert_eq!(run.stdout_text(), "");
            let error = error_of(&run);
            assert_has(&error, &["took the request", "tech-support-files list"]);
        }
        world.done();
    }

    let world = World::ztna(2);
    world.connector();
    world.files(PATH, std::slice::from_ref(&old));
    world.answers(at(Expect::post, PATH), Reply::empty(200));
    world.expect_status(at(Expect::get, PATH), 400, json!({}));
    let error = error_of(&world.on_quay("tech-support-files start"));
    assert_has(&error, &["took the request", "HTTP 400"]);

    world.connector();
    world.files(PATH, &[file("f2", "inprogress")]);
    world.answers(
        at(Expect::post, "tech-support-files/f2:stop"),
        Reply::empty(200),
    );
    let run = world.on_quay("tech-support-files stop f2");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_has(&run.stderr_text(), &["asked", "tech-support-files list"]);
    world.done();
}

/// A file that a list left out could be taken for the new one.
#[test]
fn a_short_list_does_not_say_which_tech_support_file_is_new() {
    const PATH: &str = "tech-support-files";
    let (old, other) = (file("f1", "complete"), file("f2", "complete"));
    let world = World::ztna(2);
    world.connector();
    world.expect(at(Expect::get, PATH), json!({"data": [old], "total": 2}));
    let run = world.on_quay("tech-support-files start");
    assert_has(&error_of(&run), &["more files", "nothing was started"]);

    world.connector();
    world.expect(at(Expect::get, PATH), json!({"data": [old], "total": 1}));
    world.answers(at(Expect::post, PATH), Reply::empty(200));
    let after = json!({"data": [old, other], "total": 3});
    world.expect(at(Expect::get, PATH), after);
    let run = world.on_quay("tech-support-files start");
    assert_eq!(run.stdout_text(), "");
    assert_has(&error_of(&run), &["took the request", "more files"]);
    world.done();
}

/// The vendor names no format, so it could be a log.
#[test]
fn a_text_that_only_starts_like_json_is_a_file() {
    for text in ["[2026-03-01] boot ok\n", "{boot} ok", "\"boot\" ok"] {
        let world = World::ztna(1);
        world.connector();
        world.files("tech-support-files", &[file("f1", "complete")]);
        let get = at(Expect::get, "tech-support-files/f1:download");
        world.answers(get, Reply::empty(200).body(text));
        let run = world.download("tech-support-files");
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert_eq!(fs::read_to_string(world.new_file()).unwrap(), text);
        world.done();
    }
}

#[test]
fn a_download_goes_only_to_a_new_file_that_nobody_else_can_read() {
    for (resource, path) in KINDS {
        let world = World::ztna(1);
        // Not even UTF-8, and more than the SDK takes by default.
        let mut bytes = format!("\u{1}{PRIVATE}").into_bytes();
        bytes.resize(9 * 1024 * 1024, 0xff);
        world.connector();
        world.files(path, &[file("f1", "complete"), file("f2", "complete")]);
        let get = at(Expect::get, &format!("{path}/f1:download"));
        world.answers(get, Reply::empty(200).body(bytes.clone()));
        let run = world.download(resource);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert_eq!(run.stdout_text(), "");
        assert!(fs::read(world.new_file()).unwrap() == bytes);
        let mode = fs::metadata(world.new_file()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        world.done();
    }
}

#[test]
fn a_download_overwrites_nothing_and_follows_no_link() {
    for (resource, _) in KINDS {
        let world = World::ztna(0);
        let (new, mine) = (world.new_file(), world.sandbox.home().join("mine"));
        let download = |to: &str| {
            let words = format!("sase ztna {resource} download f1 --connector quay --to-file {to}");
            world.run(&words)
        };
        fs::write(&new, "mine").unwrap();
        let error = failure(&download(&new.display().to_string()), 1);
        assert_has(&error, &["`--to-file`", "exists already"]);
        assert_eq!(fs::read(&new).unwrap(), b"mine");
        fs::remove_file(&new).unwrap();
        // One that leads nowhere yet, too.
        symlink(&mine, &new).unwrap();
        failure(&download(&new.display().to_string()), 1);
        assert!(!mine.exists());
        let error = failure(&download("-"), 2);
        assert!(
            error.contains("never written to standard output"),
            "{error}"
        );
        world.done();
    }
}

/// A redirect or an answer with an address could have a token in it, and lead to another host.
#[test]
fn a_download_that_fails_leaves_no_file_and_no_address() {
    let address = format!("https://files.example.com/f1?token={PRIVATE}");
    let json = json!({"url": address}).to_string();
    for (resource, path) in KINDS {
        for (reply, says) in [
            (Reply::json(404, json!({"error": PRIVATE})), "HTTP 404"),
            (Reply::empty(200), "empty"),
            (
                Reply::empty(302).header("location", &address),
                "a redirect, which scm does not follow",
            ),
            (Reply::empty(200).body(format!(" \n{json}")), "not the file"),
            (Reply::empty(200).body(address.clone()), "not the file"),
        ] {
            let world = World::ztna(1);
            world.connector();
            world.files(path, &[file("f1", "stopped")]);
            world.answers(at(Expect::get, &format!("{path}/f1:download")), reply);
            let error = error_of(&world.download(resource));
            assert!(error.contains(says), "{says}: {error}");
            assert!(!error.contains("may already have acted"), "{error}");
            assert!(!world.new_file().exists());
            world.done();
        }
    }
}

/// Its file is not whole yet.
#[test]
fn what_is_in_progress_or_not_there_is_not_downloaded() {
    for (resource, path) in KINDS {
        let world = World::ztna(2);
        world.connector();
        world.files(path, &[file("f1", "inprogress")]);
        let error = error_of(&world.download(resource));
        assert_has(&error, &["still in progress", "stop"]);
        world.connector();
        world.files(path, &[file("f2", "complete")]);
        let error = error_of(&world.download(resource));
        assert!(error.contains("with that ID"), "{error}");
        assert!(!world.new_file().exists());
        world.done();
    }
}

#[test]
fn a_connector_that_is_not_there_is_named_as_such() {
    let world = World::ztna(4);
    for words in [
        "packet-captures list",
        "packet-captures start --interface tunnel",
        "tech-support-files start",
        "tech-support-files stop f1",
    ] {
        world.expect(asks("connectors", "100", "0"), page(&[], 0));
        let error = error_of(&world.on_quay(words));
        assert_has(&error, &["no connector with that name or ID", "americas"]);
    }
    world.done();
}
