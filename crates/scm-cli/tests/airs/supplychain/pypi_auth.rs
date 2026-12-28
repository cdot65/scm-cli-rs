//! `scm airs supplychain pypi-auth`: the address of the vendor's package index has a credential in it, and only
//! its file may have that.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use scm_cli_test_harness::{Reply, Runner};

use super::super::traced;
use super::*;

const PATH: &str = "/aims/mgmt/v1/pypi/authenticate";
const URL: &str =
    "https://oauth2accesstoken:keel%2Bbilge%2D77.Zq@wharf.example/depot/sextants/simple/";
const TOKEN: &str = "keel+bilge-77.Zq";
const SECRETS: [&str; 5] = [
    TOKEN,
    "keel%2Bbilge%2D77.Zq",
    "bilge",
    "wharf.example/depot",
    "sextants",
];
const EXPIRES: &str = "2026-05-03T11:42:19";

fn answer(url: &str) -> Value {
    json!({"url": url, "expires_at": EXPIRES})
}

/// Runs the command for a file with this name in the home folder.
#[track_caller]
fn ask(world: &World, answer: Value, name: &str, more: &str) -> Run {
    world.expect(Expect::get(PATH), 200, answer);
    let path = path(world, name);
    run(world, &format!("pypi-auth --secret-output {path}{more}"))
}

#[test]
fn the_address_goes_to_its_file_and_nowhere_else() {
    let world = world(3);
    // The service may repeat a secret in a field that nobody knows.
    let mut answer = answer(URL);
    answer["hint"] = format!("--index-url {URL}").into();
    answer["again"] = json!({"token": TOKEN, "user": "oauth2accesstoken"});
    for format in ["json", "pretty", "table"] {
        let run = ask(
            &world,
            answer.clone(),
            format,
            &format!(" --debug --output {format}"),
        );
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        for text in [run.stdout_text(), run.stderr_text()] {
            hides(&text, &SECRETS);
            hides(&text, &["oauth2accesstoken"]);
        }
        assert!(run.stdout_text().contains(EXPIRES), "{}", run.stdout_text());
        if format == "json" {
            assert_eq!(data(&run), json!({"expires_at": EXPIRES}));
        }
        let path = path(&world, format);
        assert!(run.stderr_text().contains(&path), "{}", run.stderr_text());
        assert_eq!(fs::read_to_string(&path).unwrap(), URL);
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    hides(&traced(&world), &SECRETS);
    hides(&traced(&world), &["oauth2accesstoken"]);
    world.done();
}

/// The message has the name of the file, so that shows what is hidden from then on.
#[test]
fn the_token_is_hidden_in_every_form_and_ordinary_words_are_not() {
    let long = "https://dinghy%2D0123456789abcdef:keel-77@wharf.example/simple/";
    for (url, name, shown) in [
        (URL, "keel+bilge-77.Zq", "/[redacted]"),
        (URL, "keel%2Bbilge%2D77.Zq", "/[redacted]"),
        (URL, "keel%2bbilge-77%2eZq", "/[redacted]"),
        // `oauth2accesstoken:` and the token, as basic authentication has them.
        (
            URL,
            "b2F1dGgyYWNjZXNzdG9rZW46a2VlbCtiaWxnZS03Ny5acQ==",
            "[redacted]",
        ),
        (
            URL,
            "oauth2accesstoken.wharf.example",
            "/oauth2accesstoken.wharf.example",
        ),
        // Too long for a word, so it may be a token too.
        (long, "dinghy-0123456789abcdef", "/[redacted]"),
        (long, "dinghy%2D0123456789abcdef", "/[redacted]"),
        // Encoded twice, and what each decoding gives.
        (
            "https://u:keel%252Bbilge@wharf.example/",
            "keel%2Bbilge",
            "/[redacted]",
        ),
        (
            "https://u:keel%252Bbilge@wharf.example/",
            "keel+bilge",
            "/[redacted]",
        ),
    ] {
        let world = world(1);
        let run = ask(&world, answer(url), name, " --output json");
        assert_eq!(data(&run), json!({"expires_at": EXPIRES}));
        let error = run.stderr_text();
        assert!(error.contains(shown), "{name}: {error}");
        assert_eq!(shown.contains("redacted"), !error.contains(name), "{error}");
        assert_eq!(fs::read_to_string(path(&world, name)).unwrap(), url);
        world.done();
    }
}

#[test]
fn an_answer_without_a_usable_address_is_not_saved_and_not_shown() {
    let with = |part: &str, new: &str| URL.replace(part, new);
    for url in [
        String::new(),
        "****".into(),
        with("https", "http"),
        with("https", "file"),
        with("https://", ""),
        // Without a token.
        with("oauth2accesstoken:keel%2Bbilge%2D77.Zq@", ""),
        with(":keel%2Bbilge%2D77.Zq", ""),
        with("keel%2Bbilge%2D77.Zq", ""),
        with("oauth2accesstoken", ""),
        // A mask in its place.
        with("keel%2Bbilge%2D77.Zq", "****"),
        with("%2Bbilge", "***"),
        with("keel%2Bbilge%2D77.Zq", "[redacted]"),
        with("keel%2Bbilge%2D77.Zq", "%5Bredacted%5D"),
        with("keel%2Bbilge%2D77.Zq", "%2A%2A%2A%2A"),
        // What would end the address early, or make two of it.
        format!("{URL}\n"),
        format!(" {URL}"),
        format!("{URL} https://bilge.example/"),
        with("depot", "de\u{1b}[2Jpot"),
        with("depot", "d\u{e9}pot"),
        with("keel", "ke/el"),
        with("keel", "ke@el"),
        with("wharf.example", ""),
        with("wharf.example", "wharf.example\\bilge"),
        // pip and uv add the name of the package at the end.
        format!("{URL}?bilge=1"),
        format!("{URL}#bilge"),
    ] {
        let world = world(1);
        let run = ask(&world, answer(&url), "index.txt", " --debug");
        let error = failure(&run, 1);
        assert!(error.contains("usable `url`"), "{url}: {error}");
        hides(&error, &SECRETS);
        hides(&traced(&world), &SECRETS);
        assert!(!fs::exists(path(&world, "index.txt")).unwrap());
        world.done();
    }
}

#[test]
fn an_answer_with_a_field_missing_is_an_error() {
    for answer in [
        json!({"expires_at": EXPIRES}),
        json!({"url": null, "expires_at": EXPIRES}),
        json!({"url": URL}),
        json!({"url": URL, "expires_at": null}),
        json!([URL]),
    ] {
        let world = world(1);
        let error = failure(&ask(&world, answer, "index.txt", ""), 1);
        assert!(error.contains("ask for another"), "{error}");
        hides(&error, &SECRETS);
        assert!(!fs::exists(path(&world, "index.txt")).unwrap());
        world.done();
    }
}

/// The address works without it, and what came in its place may be a secret.
#[test]
fn what_is_no_time_is_not_shown() {
    for time in [
        "",
        "soon",
        "1777808539",
        "2026-05-03",
        "2026-13-03T11:42:19",
        TOKEN,
        URL,
    ] {
        let world = world(1);
        let mut answer = answer(URL);
        answer["expires_at"] = time.into();
        let run = ask(&world, answer, "index.txt", " --output json");
        assert_eq!(data(&run), json!({"expires_at": null}));
        let error = run.stderr_text();
        assert!(error.contains("when it expires"), "{error}");
        hides(&error, &SECRETS);
        let saved = fs::read_to_string(path(&world, "index.txt")).unwrap();
        assert_eq!(saved, URL);
        world.done();
    }
    for time in ["2026-05-03T11:42:19Z", "2026-05-03T11:42:19.250417+02:00"] {
        let world = world(1);
        let mut answer = answer(URL);
        answer["expires_at"] = time.into();
        let run = ask(&world, answer, "index.txt", " --output json");
        assert_eq!(data(&run), json!({"expires_at": time}));
        world.done();
    }
}

#[test]
fn nothing_is_asked_for_if_the_file_cannot_be_written() {
    let world = world(0);
    let taken = path(&world, "taken");
    fs::write(&taken, "mine").unwrap();
    for (more, code, says) in [
        (String::new(), 2, "--secret-output"),
        (" --secret-output -".into(), 2, "standard output"),
        (format!(" --secret-output {taken}"), 1, "exists already"),
    ] {
        let error = failure(&run(&world, &format!("pypi-auth{more}")), code);
        assert!(error.contains(says), "{error}");
    }
    assert_eq!(fs::read_to_string(&taken).unwrap(), "mine");
    world.done();
}

#[test]
fn an_address_that_cannot_be_saved_is_reported_as_lost() {
    let world = world(1);
    let path = path(&world, "index.txt");
    world.expect(Expect::get(PATH), 200, answer(URL));
    // The file can be created, but nothing can be written to it.
    let script = "trap '' XFSZ; ulimit -f 0; exec \"$0\" \"$@\"";
    let runner = Runner::new(&world.sandbox, "/bin/sh").args(["-c", script, super::super::SCM]);
    let words = ["airs", "supplychain", "pypi-auth", "--secret-output"];
    let error = failure(&done(runner.args(words).args([&path]).run()), 1);
    for text in [
        "is lost",
        "`--secret-output`",
        "; you can ask for another address with `pypi-auth`",
    ] {
        assert!(error.contains(text), "{error}");
    }
    hides(&error, &SECRETS);
    assert!(!fs::exists(&path).unwrap());
    world.done();
}

#[test]
fn an_address_that_does_not_come_leaves_no_file() {
    let request = || Expect::get(PATH);
    let refused = world(1);
    let file = path(&refused, "index.txt");
    let words = format!("pypi-auth --secret-output {file}");
    refused.expect(request(), 404, answer(URL));
    hides(&failure(&run(&refused, &words), 1), &SECRETS);
    assert!(!fs::exists(&file).unwrap());
    refused.done();

    let broken = world(1);
    let file = path(&broken, "index.txt");
    let words = format!("pypi-auth --secret-output {file}");
    let reply = Reply::empty(200).header("content-type", "application/json");
    let reply = reply.body(format!("{{\"url\":\"{URL}\""));
    let request = request().bearer(&broken.tenant.access_token);
    broken.fixture.expect(request, reply);
    let error = failure(&run(&broken, &words), 1);
    assert!(error.contains("ask for another"), "{error}");
    hides(&error, &SECRETS);
    assert!(!fs::exists(&file).unwrap());
    broken.done();

    let stopped = world(1);
    let file = path(&stopped, "index.txt");
    let words = format!("pypi-auth --secret-output {file}");
    let error = interrupted(&stopped, Expect::get(PATH), &format!("supplychain {words}"));
    let says = "is lost and you can ask for another address with `pypi-auth`";
    assert!(error.contains(says), "{error}");
    assert!(!fs::exists(&file).unwrap());
    stopped.done();
}

#[test]
fn help_says_how_to_use_the_file() {
    let world = world(0);
    let help = help(&world, "pypi-auth");
    for text in [
        "UTC",
        "UV_INDEX=\"$(cat <file>)\" uv pip install <package>",
        // Without the option, pip can start another pip with the address in an argument.
        "PIP_INDEX_URL=\"$(cat <file>)\" pip install --only-binary :all: <package>",
        "delete the file",
    ] {
        assert!(help.contains(text), "{help}");
    }
    world.done();
}

#[test]
fn the_old_flag_names_the_new_one() {
    let world = world(0);
    let old = [
        "airs",
        "model-security",
        "pypi-auth",
        "--url-file",
        "s3cret",
    ];
    let error = failure(&done(world.runner(&old).run()), 2);
    assert!(
        error.contains("supplychain pypi-auth --secret-output`"),
        "{error}"
    );
    assert!(!error.contains("s3cret"), "{error}");
    world.done();
}
