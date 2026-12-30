//! `workflows deploy`: a folder of files, what stops it before the first change, the order, the report and the push.
//! What a single `import` does is tested with that.

use std::fs;
use std::path::PathBuf;

use scm_cli_test_harness::{Expect, Run, Runner};
use serde_json::{Value, json};

use crate::folders::{PATH as FOLDERS, tree};
use crate::jobs::{assert_has, expect_job, expect_list, job, listed};
use crate::{SCM, World, data, done, failure, id, page, sent, texas, whole};

const TAGS: &str = "/config/objects/v1/tags";
const ADDRESSES: &str = "/config/objects/v1/addresses";
const GROUPS: &str = "/config/objects/v1/address-groups";
const RULES: &str = "/config/security/v1/security-rules";
const PUSH: &str = "/config/operations/v1/config-versions/candidate:push";
const LOCATIONS: &str = "/sse/config/v1/mobile-agent/locations";
const ENABLE: &str = "/sse/config/v1/mobile-agent/enable";

const TAG: &str = "[{name: web, folder: Texas, color: Red}]";
const ADDRESS: &str = "[{name: www, folder: Texas, fqdn: www.example, tag: [web]}]";
const GROUP: &str = "[{name: all, folder: Texas, static: [www]}]";
const COMMIT: &str = "--commit --commit-folder Texas --description ticket-12";
const NOTHING_PUSHED: &str = "nothing was pushed";

impl World {
    fn dir(&self) -> PathBuf {
        self.sandbox.root().join("config-files")
    }

    /// Puts files into the folder.
    #[track_caller]
    fn put_files(&self, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = self.dir().join(name);
            let folder = path.parent().map(fs::create_dir_all);
            assert!(folder.is_some_and(|made| made.is_ok()), "{name}");
            assert!(fs::write(path, text).is_ok(), "{name}");
        }
    }

    #[track_caller]
    fn deploy(&self, more: &str) -> Run {
        let dir = self.dir().display().to_string();
        let words = ["workflows", "deploy", "--dir", &dir];
        let runner = Runner::new(&self.sandbox, SCM).args(words);
        done(runner.args(more.split_whitespace()).stdin("").run())
    }

    /// Expects the list of Texas, with these items in it.
    fn there(&self, path: &str, items: &[Value]) {
        self.expect(texas(path, "200", "0"), page(0, items, items.len()));
    }

    /// Expects that a new item is made.
    fn creates(&self, path: &str, item: &Value) {
        self.expect(Expect::post(path).json(sent(item)), item.clone());
    }

    fn reads_folders(&self) {
        self.expect(whole(FOLDERS, "200"), page(0, &tree(), tree().len()));
    }
}

fn tag() -> Value {
    json!({"id": id(1), "name": "web", "folder": "Texas", "color": "Red"})
}

fn address() -> Value {
    json!({"id": id(2), "name": "www", "folder": "Texas", "fqdn": "www.example", "tag": ["web"]})
}

fn group() -> Value {
    json!({"id": id(3), "name": "all", "folder": "Texas", "static": ["www"]})
}

/// The file, the item and the result of each row of a report, whatever came of the command.
#[track_caller]
fn rows(run: &Run) -> Vec<[String; 3]> {
    let rows: Vec<Value> =
        serde_json::from_slice(run.stdout()).unwrap_or_else(|_| panic!("{}", run.stderr_text()));
    let text = |row: &Value, key: &str| row[key].as_str().unwrap_or_default().to_owned();
    let row = |row: &Value| ["file", "item", "result"].map(|key| text(row, key));
    rows.iter().map(row).collect()
}

/// The last line of standard error, after a failure that may have printed a report.
#[track_caller]
fn last(run: &Run, code: i32) -> String {
    let stderr = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(code), "{stderr}");
    stderr.lines().last().unwrap_or_default().to_owned()
}

#[test]
fn files_go_in_the_order_in_which_one_names_the_other_and_nothing_is_pushed() {
    let world = done(World::new(2));
    // In another order by their names, and one of them in JSON.
    let json = r#"{"name": "www", "folder": "Texas", "fqdn": "www.example", "tag": ["web"]}"#;
    world.put_files(&[
        ("objects/address-groups.yaml", GROUP),
        ("objects/addresses.json", json),
        ("objects/tags.yml", TAG),
    ]);
    world.there(TAGS, &[]);
    world.there(ADDRESSES, &[]);
    world.there(GROUPS, &[group()]);
    // Each list again, right before the import of its file.
    world.there(TAGS, &[]);
    world.creates(TAGS, &tag());
    world.there(ADDRESSES, &[]);
    world.creates(ADDRESSES, &address());
    world.there(GROUPS, &[group()]);
    let run = world.deploy("--output json");
    data(&run);
    assert_eq!(
        rows(&run),
        [
            ["objects/tags.yml", "web", "created"],
            ["objects/addresses.json", "www", "created"],
            ["objects/address-groups.yaml", "all", "unchanged"],
        ]
    );
    let told = run.stderr_text();
    assert_eq!(told.matches("a change is not live").count(), 1, "{told}");
    let commit = "`scm firewalls commit --folder <FOLDER> --description <TEXT> --tenant lab`\n";
    assert!(
        told.contains(NOTHING_PUSHED) && told.ends_with(commit),
        "{told}"
    );
    world.done();
}

#[test]
fn a_change_is_made_once_and_from_what_is_there_right_before() {
    let world = done(World::new(2));
    world.put_files(&[("objects/tags.yaml", TAG)]);
    let mut blue = tag();
    blue["color"] = "Blue".into();
    let one = format!("{TAGS}/{}", id(1));
    world.there(TAGS, std::slice::from_ref(&blue));
    world.expect(Expect::get(&one), blue.clone());
    // Somebody adds this after the look.
    blue["comments"] = "Web".into();
    world.there(TAGS, std::slice::from_ref(&blue));
    world.expect(Expect::get(&one), blue.clone());
    blue["color"] = "Red".into();
    world.expect(Expect::put(&one).json(sent(&blue)), blue);
    let run = world.deploy("--output json");
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

/// The question and the files before can take any time.
#[test]
fn what_was_as_in_the_file_is_looked_at_again_before_its_import() {
    let world = done(World::new(2));
    world.put_files(&[
        ("objects/tags.yaml", TAG),
        ("objects/addresses.yaml", ADDRESS),
        ("objects/address-groups.yaml", GROUP),
    ]);
    world.there(TAGS, &[]);
    world.there(ADDRESSES, &[address()]);
    world.there(GROUPS, &[group()]);
    world.there(TAGS, &[]);
    world.creates(TAGS, &tag());
    // By now somebody has changed the one and deleted the other.
    let mut changed = address();
    changed["fqdn"] = "other.example".into();
    world.there(ADDRESSES, std::slice::from_ref(&changed));
    let one = format!("{ADDRESSES}/{}", id(2));
    world.expect(Expect::get(&one), changed);
    world.expect(Expect::put(&one).json(sent(&address())), address());
    world.there(GROUPS, &[]);
    world.creates(GROUPS, &group());
    let run = world.deploy("--output json");
    data(&run);
    let results: Vec<String> = rows(&run).into_iter().map(|[.., it]| it).collect();
    assert_eq!(results, ["created", "updated", "created"]);
    world.done();
}

#[test]
fn a_dry_run_looks_at_every_file_and_says_what_it_cannot_know() {
    let world = done(World::new(1));
    world.put_files(&[
        ("objects/tags.yaml", TAG),
        ("objects/addresses.yaml", ADDRESS),
    ]);
    world.there(TAGS, &[]);
    world.there(ADDRESSES, &[address()]);
    let run = world.deploy("--dry-run --output json");
    data(&run);
    assert_eq!(
        rows(&run),
        [
            ["objects/tags.yaml", "web", "would create"],
            ["objects/addresses.yaml", "www", "unchanged"],
        ]
    );
    let told = run.stderr_text();
    assert_has(
        &told,
        &[
            "dry run: nothing changed and nothing was pushed",
            "what an earlier one would only create",
        ],
    );
    world.done();
}

/// Nothing is asked of the service, not even to sign in.
#[test]
fn a_file_that_is_not_right_stops_all_of_them() {
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "objects/adresses.yaml",
            ADDRESS,
            &[
                "`objects/adresses.yaml`",
                "no resource",
                "`objects/tags.yaml`",
            ],
        ),
        ("objects/tags.txt", TAG, &["`objects/tags.txt`", "`.yaml`"]),
        (
            "objects/quarantined-devices.yaml",
            "[]",
            &["no resource with `import`"],
        ),
        (
            "objects/more/tags.yaml",
            TAG,
            &["`objects/more`", "ordinary file"],
        ),
        ("tricks/tags.yaml", TAG, &["`tricks`", "no area"]),
        (
            "setup/folders.yaml",
            "[]",
            &["`setup`", "can move firewalls"],
        ),
        (
            "ztna/connector-groups.yaml",
            "[]",
            &["`ztna`", "needs a push"],
        ),
        // The names of prisma-airs-cli.
        (
            "addresses.yaml",
            ADDRESS,
            &[
                "`addresses.yaml`",
                "`objects/addresses.yaml`",
                "prisma-airs-cli",
            ],
        ),
        (
            "rules.yaml",
            "[]",
            &["`security/rules.pre.yaml`", "export again"],
        ),
        ("readme.md", "", &["`readme.md`", "folder of its area"]),
        (
            "security/rules.yaml",
            "[]",
            &["`rules.pre.yaml` or `rules.post.yaml`"],
        ),
        (
            "objects/tags.pre.yaml",
            TAG,
            &["`objects/tags.pre.yaml`", "have none"],
        ),
        (
            "objects/tags.json",
            TAG,
            &[
                "`objects/tags.json` and `objects/tags.yaml`",
                "same resource",
            ],
        ),
        // What is in it.
        (
            "objects/services.yaml",
            "{services: [{name: web}]}",
            &["the key `services`", "prisma-airs-cli"],
        ),
        (
            "objects/regions.yaml",
            "[{name: lab}]",
            &["`objects/regions.yaml`: ", "does not say where it lives"],
        ),
        (
            "objects/schedules.yaml",
            "[",
            &["`objects/schedules.yaml`: ", "not valid YAML"],
        ),
        (
            "objects/addresses.yaml",
            "[{name: a, folder: Texas, fqdn: a, ip_netmask: b}]",
            &["`objects/addresses.yaml`: "],
        ),
        (
            "security/rules.post.yaml",
            "[{name: a, folder: Texas, rulebase: pre}]",
            &["`security/rules.post.yaml`: ", "another rulebase"],
        ),
    ];
    for (name, text, says) in cases {
        for more in ["", "--force", "--dry-run"] {
            let world = done(World::new(0));
            world.put_files(&[("objects/tags.yaml", TAG), (name, text)]);
            let error = failure(&world.deploy(more), 1);
            assert_has(&error, says);
            assert_has(&error, &["nothing changed"]);
            world.done();
        }
    }
}

#[test]
fn a_folder_without_files_or_that_is_not_there_is_an_error() {
    let world = done(World::new(0));
    let error = failure(&world.deploy(""), 1);
    assert_has(&error, &["cannot read the folder of `--dir`"]);
    assert!(!error.contains("config-files"), "{error}");
    assert!(fs::create_dir_all(world.dir().join("objects")).is_ok());
    assert_has(&failure(&world.deploy(""), 1), &["has no file"]);
    world.done();
}

#[test]
fn a_link_may_stay_in_the_folder_but_not_lead_out_of_it() {
    use std::os::unix::fs::symlink;
    let world = done(World::new(1));
    world.put_files(&[
        ("objects/tags.yaml", TAG),
        ("../elsewhere/addresses.yaml", ADDRESS),
    ]);
    let (dir, outside) = (world.dir(), world.sandbox.root().join("elsewhere"));
    let file = dir.join("objects/addresses.yaml");
    for (target, link) in [
        (outside.join("addresses.yaml"), &file),
        (outside, &dir.join("security")),
    ] {
        assert!(symlink(target, link).is_ok());
        let error = failure(&world.deploy(""), 1);
        assert_has(&error, &["leads out of the folder", "nothing changed"]);
        assert!(fs::remove_file(link).is_ok());
    }
    assert!(fs::rename(dir.join("objects/tags.yaml"), dir.join("objects/tags.json")).is_ok());
    assert!(symlink("tags.json", dir.join("objects/tags.yaml")).is_ok());
    assert_has(&failure(&world.deploy(""), 1), &["same resource"]);
    assert!(fs::remove_file(dir.join("objects/tags.json")).is_ok());
    assert_has(&failure(&world.deploy(""), 1), &["cannot be read"]);
    assert!(fs::remove_file(dir.join("objects/tags.yaml")).is_ok());
    // The folder itself can be behind one.
    world.put_files(&[("../real/objects/tags.yaml", TAG)]);
    assert!(fs::remove_dir_all(&dir).is_ok());
    assert!(symlink("real", &dir).is_ok());
    world.there(TAGS, &[tag()]);
    data(&world.deploy("--dry-run --output json"));
    world.done();
}

#[test]
fn the_first_file_with_a_failure_ends_it_and_nothing_is_pushed_or_repeated() {
    let world = done(World::new(2));
    world.put_files(&[
        (
            "objects/tags.yaml",
            "[{name: web, folder: Texas, color: Red}, {name: db, folder: Texas}]",
        ),
        ("objects/addresses.yaml", ADDRESS),
        ("objects/address-groups.yaml", GROUP),
    ]);
    world.reads_folders();
    for path in [TAGS, ADDRESSES, GROUPS] {
        world.there(path, &[]);
    }
    world.there(TAGS, &[]);
    let answer = json!({"_errors": [{"code": "E016", "message": "Name Not Unique"}]});
    world.expect_status(Expect::post(TAGS).json(sent(&tag())), 500, answer);
    let db = json!({"id": id(4), "name": "db", "folder": "Texas"});
    world.creates(TAGS, &db);
    let run = world.deploy(&format!("{COMMIT} --force --output json"));
    let error = last(&run, 1);
    assert_eq!(
        rows(&run),
        [
            ["objects/tags.yaml", "web", "failed"],
            ["objects/tags.yaml", "db", "created"],
            ["objects/addresses.yaml", "www", "not tried"],
            ["objects/address-groups.yaml", "all", "not tried"],
        ]
    );
    assert_has(
        &error,
        &[
            "`objects/tags.yaml`: 1 of 2 items failed",
            "the 2 files after it were not started",
            NOTHING_PUSHED,
            "run the same command again",
        ],
    );
    let report = run.stdout_text();
    let reason =
        "(HTTP 500): Name Not Unique; its code is E016; the service may already have acted";
    assert!(report.contains(reason), "{report}");
    world.done();
}

/// A dry run would show it too.
#[test]
fn what_the_look_finds_wrong_stops_all_of_them() {
    let world = done(World::new(1));
    world.put_files(&[
        ("objects/tags.yaml", TAG),
        (
            "objects/addresses.yaml",
            &format!(
                "[{{name: www, id: {}, folder: Texas, fqdn: www.example}}]",
                id(7)
            ),
        ),
    ]);
    world.there(TAGS, &[]);
    let mut other = address();
    (other["id"], other["name"]) = (id(7).into(), "other".into());
    world.there(ADDRESSES, &[other]);
    let run = world.deploy("--output json");
    let error = last(&run, 1);
    assert_has(
        &error,
        &[
            "`objects/addresses.yaml`: 1 of 1 items failed",
            "nothing changed",
        ],
    );
    assert_eq!(rows(&run)[1][2], "failed");
    world.done();

    let world = done(World::new(1));
    world.put_files(&[("objects/tags.yaml", TAG)]);
    world.expect_status(texas(TAGS, "200", "0"), 404, json!({}));
    let error = failure(&world.deploy(""), 1);
    assert_has(&error, &["`objects/tags.yaml`: ", "404", "nothing changed"]);
    world.done();
}

#[test]
fn only_retarget_moves_what_names_another_folder() {
    let world = done(World::new(2));
    world.put_files(&[("objects/tags.yaml", TAG)]);
    let error = failure(&world.deploy("--folder Ohio"), 1);
    assert_has(
        &error,
        &["names another container", "`--retarget`", "nothing changed"],
    );
    failure(&world.deploy("--retarget"), 2);

    let ohio = |path| {
        let list = Expect::get(path).query("folder", "Ohio");
        list.query("limit", "200").query("offset", "0")
    };
    world.expect(ohio(TAGS), page(0, &[], 0));
    world.expect(ohio(TAGS), page(0, &[], 0));
    let mut new = tag();
    new["folder"] = "Ohio".into();
    world.creates(TAGS, &new);
    let run = world.deploy("--folder Ohio --retarget --output json");
    assert_eq!(
        data(&run),
        json!([{
            "file": "objects/tags.yaml", "item": "web", "from": "folder Texas", "to": "folder Ohio",
            "result": "created", "detail": null,
        }])
    );
    world.done();

    // An application cannot live in a device.
    let world = done(World::new(0));
    world.put_files(&[("objects/applications.yaml", "[{name: a, folder: Texas}]")]);
    for more in ["--device fw-1", "--device fw-1 --retarget"] {
        let error = failure(&world.deploy(more), 1);
        assert_has(
            &error,
            &["`objects/applications.yaml`", "cannot live in a device"],
        );
    }
    world.done();
}

#[test]
fn rules_have_a_file_for_each_rulebase_and_are_not_put_in_order() {
    let world = done(World::new(1));
    let rule = "[{name: web, folder: Texas, action: allow, from: [any], to: [any], source: [any], \
                destination: [any], source_user: [any], application: [any], service: [any], category: [any]}]";
    world.put_files(&[
        ("security/rules.post.yaml", rule),
        ("security/rules.pre.yaml", rule),
    ]);
    for rulebase in ["pre", "post"] {
        let list = texas(RULES, "200", "0").query("position", rulebase);
        world.expect(list, page(0, &[], 0));
    }
    let run = world.deploy("--dry-run --output json");
    data(&run);
    let files: Vec<String> = rows(&run).into_iter().map(|[file, ..]| file).collect();
    assert_eq!(
        files,
        ["security/rules.pre.yaml", "security/rules.post.yaml"]
    );
    let told = run.stderr_text();
    assert_eq!(
        told.matches("neither `create` nor `import` moves one")
            .count(),
        1,
        "{told}"
    );
    world.done();
}

/// What [`COMMIT`] sends.
fn push_of(world: &World) -> Value {
    let admin = &world.tenant.client_id;
    json!({"folders": ["Texas"], "admin": [admin], "description": "ticket-12"})
}

#[test]
fn a_push_comes_after_the_import_and_goes_like_that_of_commit() {
    let world = done(World::new(3));
    world.put_files(&[("objects/tags.yaml", TAG)]);
    world.reads_folders();
    // Also if nothing changed: an earlier run may have stopped before its push.
    world.there(TAGS, &[tag()]);
    world.there(TAGS, &[tag()]);
    world.reads_folders();
    let answer = json!({"success": true, "job_id": "7", "message": ""});
    world.expect(Expect::post(PUSH).json(push_of(&world)), answer);
    expect_job(&world, "FIN", "OK");
    expect_list(&world, &[]);
    let run = world.deploy(&format!("{COMMIT} --force --output json"));
    assert_eq!(data(&run)[0]["result"], "unchanged");
    let told = run.stderr_text();
    assert_has(
        &told,
        &[
            "accepted the push as the job 7; `scm firewalls jobs wait 7 --tenant lab` waits for it",
            "the job 7 has ended with OK",
        ],
    );
    assert!(!told.contains(NOTHING_PUSHED), "{told}");
    world.done();
}

#[test]
fn a_push_that_is_not_delivered_is_a_failure_and_the_report_is_there() {
    let world = done(World::new(3));
    world.put_files(&[("objects/tags.yaml", TAG)]);
    world.reads_folders();
    world.there(TAGS, &[tag()]);
    world.there(TAGS, &[tag()]);
    world.reads_folders();
    let answer = json!({"success": true, "job_id": "7", "message": ""});
    world.expect(Expect::post(PUSH).json(push_of(&world)), answer);
    expect_job(&world, "FIN", "OK");
    expect_list(&world, &[job("8", "7", "PUSHFAIL", "FAIL")]);
    let run = world.deploy(&format!("{COMMIT} --force --output json"));
    let error = last(&run, 1);
    assert_has(&error, &["committed, but not delivered", "jobs get 8"]);
    assert!(!error.contains("push again"), "{error}");
    assert_eq!(rows(&run)[0][2], "unchanged");
    world.done();
}

#[test]
fn a_push_that_is_refused_is_not_sent_again_and_the_report_is_there() {
    for (answer, says) in [
        (
            json!({"code": "E003", "message": "Invalid Object"}),
            "(HTTP 400): Invalid Object; its code is E003; ",
        ),
        (
            json!({"code": "API_I00013", "message": "invented", "details": {"message": ["invented"]}}),
            "(HTTP 400); its code API_I00013 means that the service found the configuration or the target",
        ),
    ] {
        let world = done(World::new(3));
        world.put_files(&[("objects/tags.yaml", TAG)]);
        world.reads_folders();
        world.there(TAGS, &[]);
        world.there(TAGS, &[]);
        world.creates(TAGS, &tag());
        world.reads_folders();
        world.expect_status(
            Expect::post(PUSH).json(push_of(&world)),
            400,
            json!({"_errors": [answer]}),
        );
        let run = world.deploy(&format!("{COMMIT} --force --output json"));
        assert_has(&last(&run, 1), &[says, NOTHING_PUSHED]);
        assert!(!run.stderr_text().contains("invented"));
        assert_eq!(rows(&run)[0][2], "created");
        world.done();
    }
}

#[test]
fn a_report_that_cannot_be_written_stops_the_push_and_the_error_says_so() {
    if !std::path::Path::new("/dev/full").exists() {
        return;
    }
    let world = done(World::new(2));
    world.put_files(&[("objects/tags.yaml", TAG)]);
    world.reads_folders();
    world.there(TAGS, &[]);
    world.there(TAGS, &[]);
    world.creates(TAGS, &tag());
    let full = fs::OpenOptions::new().write(true).open("/dev/full");
    let dir = world.dir().display().to_string();
    let runner = Runner::new(&world.sandbox, SCM)
        .args(["workflows", "deploy", "--dir", &dir, "--force"])
        .args(COMMIT.split(' '));
    let run = done(runner.stdout_to(full.unwrap()).run());
    assert_has(
        &last(&run, 1),
        &[
            "cannot write to standard output",
            "all files were imported",
            NOTHING_PUSHED,
            "run the same command again",
        ],
    );
    world.done();
}

#[test]
fn a_dry_run_and_the_question_have_what_commit_says() {
    let world = done(World::new(2));
    world.put_files(&[("objects/tags.yaml", TAG)]);
    for _ in 0..2 {
        world.reads_folders();
        world.there(TAGS, &[]);
        world.expect(listed("0"), page(0, &[], 0));
    }
    let run = world.deploy(&format!("{COMMIT} --dry-run"));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_has(
        &run.stderr_text(),
        &[
            "a push to the tenant lab",
            "folder Texas, with 1 folder (Austin) and 1 firewall below it",
            "only those of the service account",
        ],
    );
    // There is no terminal to ask on.
    let error = failure(&world.deploy(COMMIT), 1);
    assert_has(&error, &["`--force`", "nothing changed"]);
    world.done();
}

/// The checks of `commit`, with the name of the flag here.
#[test]
fn flags_of_a_push_that_are_wrong_or_alone_are_usage_errors() {
    let world = done(World::new(0));
    world.put_files(&[("objects/tags.yaml", TAG)]);
    for (more, says) in [
        ("--commit", "--commit-folder"),
        ("--commit --commit-folder Texas", "--description"),
        ("--commit --description a", "--commit-folder"),
        ("--commit-folder Texas", "--commit"),
        ("--description a", "--commit"),
        ("--admin all", "--commit"),
        ("--no-wait", "--commit"),
        ("--wait-timeout 5", "--commit"),
        ("--folder Texas --snippet a", "cannot be used with"),
    ] {
        let error = failure(&world.deploy(more), 2);
        assert_has(&error, &[says]);
    }
    let error = failure(&world.deploy(&format!("{COMMIT} --commit-folder Texas")), 2);
    assert_has(&error, &["same folder", "`--commit-folder`"]);
    let error = failure(&world.deploy(&format!("{COMMIT} --admin ALL")), 2);
    assert_has(&error, &["`--admin all`"]);
    world.done();

    let world = done(World::new(1));
    world.put_files(&[("objects/tags.yaml", TAG)]);
    world.reads_folders();
    let commit = COMMIT.replace("Texas", "s3cret");
    let error = failure(&world.deploy(&format!("{commit} --force")), 1);
    assert_has(&error, &["`--commit-folder` number 1", "nothing changed"]);
    assert!(!error.contains("s3cret"), "{error}");
    world.done();
}

fn locations(names: &[&str]) -> Value {
    json!({"region": [{"name": "americas", "locations": names}]})
}

impl World {
    fn mobile_users(&self, are_on: bool) {
        self.expect(Expect::get(ENABLE), json!({"enabled": are_on}));
    }

    fn locations(&self, names: &[&str]) {
        let get = Expect::get(LOCATIONS).query("folder", "Mobile Users");
        self.expect(get, locations(names));
    }
}

/// A tenant with an endpoint for Prisma Access too.
fn on_sase(sign_ins: usize) -> World {
    let world = done(World::new(sign_ins));
    let path = world.sandbox.config_home().join("scm-cli/tenants/lab.toml");
    let file = fs::read_to_string(path).unwrap_or_default();
    let file = format!("{file}sase = \"{}\"\n", world.fixture.url());
    done(world.sandbox.write_config("tenants/lab.toml", file));
    world
}

/// A question of one resource comes before the first change of any.
#[test]
fn a_location_that_goes_away_is_asked_about_before_the_first_change() {
    let world = on_sase(4);
    world.put_files(&[
        ("objects/tags.yaml", TAG),
        (
            "mobile-agent/locations.yaml",
            &locations(&["us-west"]).to_string(),
        ),
    ]);
    let looks = || {
        world.mobile_users(true);
        world.there(TAGS, &[]);
        world.locations(&["us-east", "us-west"]);
    };
    looks();
    let error = failure(&world.deploy(""), 1);
    assert_has(&error, &["`--force`", "nothing changed"]);

    looks();
    let dry = world.deploy("--dry-run");
    let told = dry.stderr_text();
    assert_eq!(dry.code(), Some(0), "{told}");
    assert_has(
        &told,
        &[
            "would ask: Change the locations of the mobile users, which can disconnect the mobile users there",
            "without `us-east` in `americas`",
            "`--admin all`",
        ],
    );

    looks();
    world.there(TAGS, &[]);
    world.creates(TAGS, &tag());
    world.locations(&["us-east", "us-west"]);
    let put = Expect::put(LOCATIONS).query("folder", "Mobile Users");
    world.expect_empty(put.json(locations(&["us-west"])));
    world.locations(&["us-west"]);
    let run = world.deploy("--force --output json");
    data(&run);
    assert_eq!(
        rows(&run)[1],
        [
            "mobile-agent/locations.yaml",
            "locations of the mobile users",
            "updated"
        ]
    );
    let told = run.stderr_text();
    assert_has(&told, &["`scm sase commit --folder", "`--admin all`"]);
    world.done();
}

/// `--force` skips the question, which would have said it.
#[test]
fn a_forced_push_of_mobile_users_says_what_it_may_need() {
    for (admin, is_told) in [("", true), (" --admin all", false)] {
        let world = on_sase(3);
        let same = locations(&["us-west"]);
        world.put_files(&[("mobile-agent/locations.yaml", &same.to_string())]);
        world.mobile_users(true);
        world.reads_folders();
        world.locations(&["us-west"]);
        world.locations(&["us-west"]);
        world.reads_folders();
        let mut body = push_of(&world);
        if !is_told {
            body["admin"] = json!(["all"]);
        }
        let answer = json!({"success": true, "job_id": "7", "message": ""});
        world.expect(Expect::post(PUSH).json(body), answer);
        let run = world.deploy(&format!("{COMMIT} --force --no-wait{admin}"));
        let told = run.stderr_text();
        assert_eq!(run.code(), Some(0), "{told}");
        let hints = told.matches("`Service Connections` together").count();
        assert_eq!(hints, usize::from(is_told), "{told}");
        world.done();
    }
}

#[test]
fn settings_of_mobile_users_need_mobile_users() {
    let world = on_sase(1);
    world.put_files(&[("mobile-agent/locations.yaml", "region: []")]);
    world.mobile_users(false);
    let error = failure(&world.deploy("--force"), 1);
    assert_has(
        &error,
        &[
            "mobile users are off",
            "`scm sase mobile-agent enablement enable --tenant lab`",
            "nothing changed",
        ],
    );
    world.done();
}

#[test]
fn a_secret_in_a_file_is_in_no_report_trace_or_error() {
    const KEY: &str = "aQ7-invented-key";
    let world = done(World::new(3));
    let radius = json!({
        "name": "radius", "folder": "Texas", "protocol": {"CHAP": {}},
        "server": [{"name": "a", "ip_address": "192.0.2.1", "secret": KEY}],
    });
    let file = radius.to_string();
    let path = "/config/identity/v1/radius-server-profiles";
    // The name of another file's item is the same text.
    let tags = format!("[{{name: {KEY}, folder: Texas}}]");
    world.put_files(&[
        ("identity/radius-profiles.yaml", &file),
        ("objects/tags.yaml", &tags),
    ]);
    let hidden = |run: &Run| {
        let said = format!("{}{}", run.stdout_text(), run.stderr_text());
        assert!(!said.contains(KEY), "{said}");
        let traces = world.sandbox.home().join(".local/state/scm-cli");
        let mut open = vec![traces];
        while let Some(place) = open.pop() {
            for entry in fs::read_dir(place).into_iter().flatten().flatten() {
                match fs::read_to_string(entry.path()) {
                    Ok(text) => assert!(!text.contains(KEY), "{text}"),
                    Err(_) => open.push(entry.path()),
                }
            }
        }
        said
    };
    for more in ["--dry-run", ""] {
        world.there(TAGS, &[]);
        world.there(path, &[]);
        if more.is_empty() {
            world.there(TAGS, &[]);
            world.creates(TAGS, &json!({"id": id(1), "name": KEY, "folder": "Texas"}));
            world.there(path, &[]);
            let answer = json!({"message": format!("bad secret {KEY}")});
            world.expect_status(Expect::post(path).json(radius.clone()), 400, answer);
        }
        let run = world.deploy(&format!("{more} --debug --output json"));
        let said = hidden(&run);
        assert_has(&said, &["[redacted]"]);
    }
    world.done();
}

#[test]
fn help_says_what_was_tried_and_what_it_does_not_do() {
    let world = done(World::new(0));
    let help = done(
        Runner::new(&world.sandbox, SCM)
            .args(["workflows", "deploy", "--help"])
            .run(),
    );
    assert_has(
        &help.stdout_text(),
        &[
            "this worked with one real tenant",
            "Not tried with this command: a push of mobile users, remote networks or service connections",
            "a push of these three folders together was delivered",
            "HTTP 400",
            "HTTP 500",
            "Rules are not put in order",
            "nothing is deleted",
            "an item with a secret can be updated again",
        ],
    );
    world.done();
}

/// Such as a file that was exported before `scm` knew these entries.
#[test]
fn a_file_with_the_place_of_a_snippet_among_the_rules_changes_nothing() {
    let place = json!({"id": id(1), "name": "best", "folder": "Texas", "policy_type": "Security"});
    let rules = json!([{"id": id(1), "name": "best", "folder": "Texas", "rulebase": "pre"}]);
    for flags in ["", "--dry-run", "--force"] {
        let world = done(World::new(1));
        world.put_files(&[
            ("objects/tags.yaml", TAG),
            ("security/rules.pre.yaml", &rules.to_string()),
        ]);
        world.there(TAGS, &[]);
        let list = texas(RULES, "200", "0").query("position", "pre");
        world.expect(list, page(0, std::slice::from_ref(&place), 1));
        let error = last(&world.deploy(flags), 1);
        assert!(
            error.contains("no rule but probably the place of a snippet"),
            "{flags}: {error}"
        );
        world.done();
    }
}

/// `skip` changes nothing that is there, also no settings that always are.
#[test]
fn if_exists_skip_only_adds_what_is_missing() {
    for (more, first) in [(" --dry-run", "would create"), ("", "created")] {
        // Once for the look, and once more for the import.
        let looks = if more.is_empty() { 2 } else { 1 };
        let world = on_sase(looks);
        world.put_files(&[
            ("objects/tags.yaml", TAG),
            ("objects/addresses.yaml", ADDRESS),
            ("mobile-agent/locations.yaml", &locations(&[]).to_string()),
        ]);
        world.mobile_users(true);
        let mut other = address();
        other["fqdn"] = "other.example".into();
        for number in 1..=looks {
            world.there(TAGS, &[]);
            if number == 2 {
                world.creates(TAGS, &tag());
            }
            world.there(ADDRESSES, std::slice::from_ref(&other));
        }
        let run = world.deploy(&format!("--if-exists skip --output json{more}"));
        data(&run);
        assert_eq!(
            rows(&run),
            [
                ["objects/tags.yaml", "web", first],
                ["objects/addresses.yaml", "www", "skipped"],
                [
                    "mobile-agent/locations.yaml",
                    "locations of the mobile users",
                    "skipped"
                ],
            ]
        );
        world.done();
    }
}

/// The last file has something, so the first is not imported either, and the error has what is there of all.
#[test]
fn if_exists_fail_looks_at_every_file_before_the_first_change() {
    for more in ["", " --dry-run", " --force"] {
        let world = on_sase(1);
        world.put_files(&[
            ("objects/tags.yaml", TAG),
            ("objects/addresses.yaml", ADDRESS),
            ("objects/address-groups.yaml", GROUP),
            ("mobile-agent/locations.yaml", &locations(&[]).to_string()),
        ]);
        world.mobile_users(true);
        world.there(TAGS, &[]);
        world.there(ADDRESSES, &[address()]);
        world.there(GROUPS, &[group()]);
        let error = failure(&world.deploy(&format!("--if-exists fail{more}")), 1);
        assert_has(
            &error,
            &[
                "nothing was imported",
                "`--if-exists fail`",
                "`objects/addresses.yaml`: item 1: the address www",
                "`objects/address-groups.yaml`: item 1: the address group all",
                "`mobile-agent/locations.yaml`: the locations of the mobile users",
                "nothing changed",
            ],
        );
        assert!(!error.contains("tags.yaml"), "{error}");
        world.done();
    }
}

/// By then the files before are imported, so the same command would only stop at them.
#[test]
fn if_exists_fail_stops_at_an_item_that_appears_after_the_look() {
    let world = done(World::new(2));
    world.put_files(&[
        ("objects/tags.yaml", TAG),
        ("objects/addresses.yaml", ADDRESS),
        ("objects/address-groups.yaml", GROUP),
    ]);
    for path in [TAGS, ADDRESSES, GROUPS] {
        world.there(path, &[]);
    }
    world.there(TAGS, &[]);
    world.creates(TAGS, &tag());
    world.there(ADDRESSES, &[address()]);
    let run = world.deploy("--if-exists fail --output json");
    assert_has(
        &last(&run, 1),
        &[
            "`objects/addresses.yaml`: nothing was imported",
            "item 1: the address www",
            "the file after it was not started",
            NOTHING_PUSHED,
            "`--if-exists skip`",
        ],
    );
    let results: Vec<String> = rows(&run).into_iter().map(|[.., it]| it).collect();
    assert_eq!(results, ["created", "not tried", "not tried"]);
    world.done();
}
