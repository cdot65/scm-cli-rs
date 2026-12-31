# 7. Testing and CI

This page says which tests there are, how to write and run one, what CI checks, and how to read a failure. The rules are
in [AGENTS.md](../../AGENTS.md). What to write a test for is in [Making a change](06-making-a-change.md).

State: 2026-12-31. The repository has about 3,900 test functions. About 3,400 of them are in the crate `scm-cli`.

## The idea

A test does what a user does. It starts the built program, gives it arguments, and looks at three things: standard
output, standard error and the exit code. A fake server on the same computer plays Strata Cloud Manager. The test says
which requests this server must get, and it fails on any other.

**No test talks to a real service.** That is one of the [invariants](../../AGENTS.md#invariants), and a guard enforces
it.

## The layers

| Layer | Where | What it tests | Test functions |
|---|---|---|---|
| Unit tests | `#[cfg(test)]` in [crates/scm-cli/src](../../crates/scm-cli/src) | Functions that need no program, such as finding secrets in a text | 237 |
| `scm` as a program | [crates/scm-cli/tests](../../crates/scm-cli/tests) | The commands, with a fake server. `airs` has 1,776, `shared` 800, `browser` 162 and `dlp` 124 | 3,198 |
| The grammar | [tests/grammar](../../crates/scm-cli/tests/grammar), a part of the row above | The whole command tree: verbs, flags, help, both domains the same | 42 |
| The probes | [crates/scm-cli-probe](../../crates/scm-cli-probe) | What all resources share, and every question on a terminal | 381 |
| The harness itself | [crates/scm-cli-test-harness](../../crates/scm-cli-test-harness) | The fake server and the network guard | 79 |
| The SDK client | [crates/scm-cli-sdk-tests](../../crates/scm-cli-sdk-tests) | The real SDK through the harness, and what a debug build finds wrong in a description | 10 |
| The command reference | [crates/scm-cli-reference](../../crates/scm-cli-reference) | The committed pages are what the tool would write, and the slides name every resource | 15 |
| The licence texts | [crates/scm-cli-licences](../../crates/scm-cli-licences) | Equal texts are there once, and a missing one is an error | 9 |

These are the lines with `#[test]` at commit `eb0f7776`, counted on 2026-12-31. One function often runs many cases, so the
numbers count functions and not cases.

Live tests are apart from all this. Somebody runs `scm` by hand against a development tenant, after asking. They are not
in CI, and what they showed is written in [DESIGN](../DESIGN.md).

## The harness

The *harness* is a library for tests. Every test that starts `scm` does it through the harness. It has these parts:

| Part | What it is |
|---|---|
| `Sandbox` | A new empty home folder for the program, deleted at the end |
| `Runner` | Starts a program in the sandbox, with a cleared environment. The program may take 30 seconds unless the test says otherwise |
| `Run` | What came of it: `code()`, `stdout_text()`, `stderr_text()` |
| `Running` | A program that still runs, to wait for a text or to send it a signal |
| `Fixture` | The fake server on `127.0.0.1`, with a free port |
| `Expect` | One request that must come: method, path, query, body, token |
| `Reply` | What the server answers: JSON, nothing, late, or never |
| `ClosedPort` | An address on `127.0.0.1` that refuses every connection, for a test of a server that is not there |

```
  test                          scm (in a Sandbox)              Fixture on 127.0.0.1
   │  expect(GET /…/tags, answer)                                       │
   ├───────────────────────────────────────────────────────────────────►│
   │  run "firewalls objects tags list …"                               │
   ├──────────────────────────────►│  POST /token                       │
   │                               ├───────────────────────────────────►│
   │                               │  GET /…/tags?folder=Texas&…        │
   │                               ├───────────────────────────────────►│ is it expected?
   │  output, messages, exit code  │◄───────────────────────────────────┤ yes: the answer
   │◄──────────────────────────────┤                                    │ no: HTTP 400, and
   │  verify()                                                          │     the test fails
   ├───────────────────────────────────────────────────────────────────►│
```

`verify()` also fails if an expected request never came.

### The network guard

It is always on. There is no switch.

| System | What it does |
|---|---|
| Linux on x86-64 and Arm64 | Watches the program and everything that it starts, with `ptrace`. That is the system call that debuggers use. It reads each address before a packet leaves. Anything but this computer ends the program and fails the test |
| macOS | Starts the program with `sandbox-exec` and a profile that allows only this computer. The error cannot name the address |
| Both | The proxy variables lead to a trap that writes down the host name and refuses |

What follows for you:

- Write `127.0.0.1`, never `localhost`: looking up a name counts as leaving.
- Under a debugger or `strace`, tests fail on Linux, because only one program can watch.
- The guard watches the child, not the test. Do not make an SDK client inside a test.
- It finds our own mistakes. It is no cage for hostile code.

The full list of what it does not cover is at the top of
[lib.rs](../../crates/scm-cli-test-harness/src/lib.rs).

## The probes

Some behaviour has no good test in `scm` itself. For that there are programs that are never shipped. All are in
`crates/scm-cli-probe`:

| Program | What it is |
|---|---|
| `resource-probe` | `scm` with made-up resources. Between them they have every verb, every way to page and every scope flag, but not every option of a description: [AGENTS.md](../../AGENTS.md#describing-a-resource) lists the others. It tests `list`, `import`, lost secrets and so on **once**, for all real resources |
| `shortcut-probe` | A made-up `scm` for the shortcut `airs` |
| `whole-scm` | `scm` exactly as it is. It is here because Cargo tells the tests of a crate only where the programs of that crate are |
| `in-terminal` | Gives a program a terminal and types an answer. Every test of a question ("Delete …? [y/N]") uses it with `whole-scm` or a probe |
| `scm-cli-probe` | The rest, such as reading secrets |

Never add a hidden test command to `scm`. Add it to a probe.

## Write one test

This is a complete test for shared configuration. It would go in a file in
[crates/scm-cli/tests/shared](../../crates/scm-cli/tests/shared):

```rust
use scm_cli_test_harness::Expect;
use serde_json::json;

use crate::{World, data, done, id, page, texas};

const PATH: &str = "/config/objects/v1/tags";

#[test]
fn the_tags_of_a_folder_are_listed() {
    let world = done(World::new(1));
    let tag = json!({"id": id(1), "name": "web", "folder": "Texas", "color": "Red"});
    world.expect(
        texas(PATH, "100", "0"),
        page(0, std::slice::from_ref(&tag), 1),
    );
    let run = world.run("firewalls objects tags list --folder Texas --output json");
    assert_eq!(data(&run), json!([tag]));
    world.done();
}
```

| Helper in [main.rs](../../crates/scm-cli/tests/shared/main.rs) | What it does |
|---|---|
| `World::new(1)` | A sandbox, a server and the registered tenant `lab`. The number says how often `scm` will sign in: normally once for each run that sends something, and 0 if none does |
| `texas(path, limit, offset)` | The request for one page of the made-up folder Texas. `list` asks for 100, and a search by name for 200 |
| `page(offset, items, total)` | An answer with one page |
| `id(1)` | A made-up UUID |
| `data(&run)` | Fails unless the exit code is 0, and gives standard output as JSON |
| `failure(&run, 2)` | Fails unless the exit code is 2 and standard output is empty, and gives standard error |
| `world.done()` | Fails unless exactly the expected requests came |

Rules for a good one:

- The name is a sentence that says what is true, such as `a_name_that_two_tags_have_is_an_error_with_both`.
- Put in a field that `scm` does not know, and see that it is shown and sent back.
- Check messages with `contains` on the part that matters, and data with `assert_eq!` on all of it.
- For a secret, look for it in standard output, standard error and the trace, with an answer of the service that has it.
- For a limit in time, measure the time of the processor and not that of the clock. A busy computer failed such tests
  before (commit `8eaf4d88`).

## Run tests

```sh
# One test
cargo test --package scm-cli --test shared --locked tags::a_name_that_two_tags_have_is_an_error_with_both
# One file
cargo test --package scm-cli --test shared --locked tags::
# One area of airs
cargo test --package scm-cli --test airs --locked redteam::
# Unit tests only
cargo test --package scm-cli --lib --locked
# The grammar, the generated pages, the shared resource commands
cargo test --package scm-cli --test grammar --locked
cargo test --package scm-cli-reference --locked
cargo test --package scm-cli-probe --test resource --locked
```

What follows `--locked` is a part of a test name. Everything after `--` goes to the test program: `-- --nocapture` shows
what a test prints, `-- --exact` takes the name as a whole.

**Never run a plain `cargo test --workspace`.** Cargo builds all crates together and merges their SDK features.
`scm-cli-sdk-tests` turns on features for itself. Today `scm` has the same ones, but with another one `scm` could pass
its tests and lack it in a release. The tests run in two parts for this reason. `check-test-features.sh` checks that no
other crate adds one.

### The test profile

A *profile* is a set of compiler settings. [Cargo.toml](../../Cargo.toml) has one for tests:

```toml
[profile.test]
opt-level = 1
debug = "line-tables-only"
```

- **`opt-level = 1`** optimises a little. Most tests start `scm`, and each start builds the whole command tree. Without
  it, `scm --help` takes about 230 ms of CPU, with it about 75 ms
  ([ARCHITECTURE](../configuration/ARCHITECTURE.md)). Compiling takes longer, and thousands of starts win that
  back. It came with commit `45c1e64f` on 2026-12-27.
- **`line-tables-only`** keeps the line numbers in a panic and leaves out the rest, so the build fits into a CI job.
- Debug assertions and overflow checks stay on. The comparison of a description with the types of the SDK needs them.

## Every required check

CI runs all of these on each pull request and on each push to `main`.

| Check | Command | CI job |
|---|---|---|
| Layout of the code | `cargo fmt --all -- --check` | `lint` |
| Clippy, the linter of Rust. Any warning fails | `cargo clippy --workspace --all-targets --locked -- -D warnings` | `lint`, `macos` |
| Tests use the SDK features of a release | `scripts/ci/check-test-features.sh` | `lint` |
| The release script refuses what it has to, with fake tools | `scripts/ci/release.test.sh` | `lint` |
| Tests of `scm` and the crates around it | `cargo test --workspace --exclude scm-cli-sdk-tests --locked` | `tests`, `macos` |
| Tests of the SDK client | `cargo test --package scm-cli-sdk-tests --locked` | `tests`, `macos` |
| It compiles with the oldest supported Rust | `cargo +1.89.0 check --workspace --all-targets --locked` | `msrv` |
| Licences, known vulnerabilities, sources | `cargo deny --locked --all-features check` | `deny` |
| The licence texts of a release are complete and up to date | `cargo run --locked --package scm-cli-licences -- --check` | `deny` |
| Static Linux program | `cargo build --release --locked --package scm-cli --target x86_64-unknown-linux-musl` | `musl` |
| It is static and says its version | `scripts/ci/check-static-binary.sh target/x86_64-unknown-linux-musl/release/scm` | `musl` |
| macOS program | `cargo build --release --locked --package scm-cli` | `macos` |
| It is for Apple Silicon and needs only system libraries | `scripts/ci/check-macos-binary.sh target/release/scm` | `macos` |
| Test of the skill check | `node --test scripts/ci/check-skill.test.mjs` | `docs` |
| The skill: at most 100 lines, no role names | `node scripts/ci/check-skill.mjs skills/scm-cli` | `docs` |
| The docs site builds, no broken link | `(cd docs-site && pnpm install --frozen-lockfile && pnpm build)` | `docs` |

For the static build, set `CC_x86_64_unknown_linux_musl=musl-gcc` in front of the command.

While you work, run the tests of your area, the grammar, the reference, Clippy and `cargo fmt`. Run everything once
before the pull request, or leave the slow parts to CI.

## CI

The workflow is [.forgejo/workflows/ci.yml](../../.forgejo/workflows/ci.yml). A *runner* is a program that takes jobs
from Forgejo and runs them on a computer. GitHub only [publishes the docs site](08-sdk-and-releases.md#the-mirror-on-github).

```
 pull request ──┬─► tests ─┐
                ├─► lint  ─┤
                ├─► msrv  ─┼─► linux ─┐
                ├─► deny  ─┘          │
                ├─► musl  ────────────┼─► may be merged
                ├─► docs  ────────────┤   (these four are required)
                └─► macos ────────────┘
```

| Job | Runs on | Stops after | Takes about |
|---|---|---|---|
| `tests` | Label `scm-cli-rs`: containers on `enterprise`, the maintainer's workstation | 60 minutes | 14 minutes |
| `lint`, `msrv`, `musl` | The same | 30 minutes | Usually under 4 minutes each |
| `deny`, `docs` | The same | 15 minutes | Usually under 4 minutes each |
| `linux` | The same | 5 minutes | It only reads the results of `tests`, `lint`, `msrv` and `deny` |
| `macos` | Label `macos-arm64`: directly on `jadzia`, a Mac with Apple Silicon | 30 minutes | 19 minutes |

The times are from the runs of 2026-12-31. They grow with the number of tests.

- **Three Linux jobs run at the same time.** Each may use 8 CPUs and 16 GB of memory. The others wait. The source is
  [AGENTS.md](../../AGENTS.md). The setting itself is in `guests/rust-ci` of the repository `cdot/proxmox`.
- **Jobs wait while the computer is off or asleep.** A job that does not start is usually this, and no fault of yours.
- **`linux` tests nothing.** It fails if one of its four parts failed, was cancelled or was skipped. If you add a part,
  add it to `needs` *and* to the comparison in the job, or nothing requires it.
- **`main` requires `linux`, `musl`, `docs` and `macos` by name.** That is
  [set in Forgejo](08-sdk-and-releases.md#what-is-not-in-this-repository), not in git. A renamed job blocks every merge
  until the rule is changed too.
- **The branch has to be up to date with `main`** before it can be merged. So with several open pull requests, each
  merge means one more CI run for the others.
- **No job gets a secret.** The Mac has no container around its jobs, so read
  [macos-build-host.md](../macos-build-host.md) before you change `macos`. Its scripts must work with bash 3.2.
- Actions are pinned to a commit, and downloads to a version and a checksum.

### Caches

A *cache* keeps files from one run for the next. `tests` and `musl` have one. It holds the downloaded crates and what
was built **for the dependencies**.

| Rule | Why |
|---|---|
| Nothing of this workspace is in it | So `scm` and its tests are always built from the source of the branch |
| Only a push to `main` saves one | The branch of a pull request cannot put something into it |
| Only pull requests use one. `main` builds from nothing | A push to any branch could have written a cache that others read |
| The key has the job, the Rust version, `Cargo.lock` and all `Cargo.toml` | A changed dependency makes a new cache |

So a pull request that changes `Cargo.lock` or a `Cargo.toml` finds no cache and takes longer. Whatever else changes how
a dependency is built has to go into the key.

`lint`, `msrv`, `deny`, `docs` and `macos` have no cache in the workflow.

## Read a failure

Start with the job. `linux` red means: look at which of `tests`, `lint`, `msrv` and `deny` is red. The page of the pull
request in Forgejo has the logs. The API of Forgejo gives none, so a script or an agent has to repeat the failure on its
own computer. The state of a commit is there:

```sh
tea api repos/cdot.io/scm-cli-rs/commits/<sha>/status
```

| You see | It means | Do this |
|---|---|---|
| `received but not expected: PUT /config/… (different: …)` | The request came and is not the expected one. The text in brackets says what differs | Compare the body in the test with what a user would want. One of the two is wrong |
| `received but not expected: GET … (nothing is expected for this method and path)` | `scm` asked for something that the test does not know | Is the request needed? Then expect it. Look at the path first |
| `… (already received 1 times)` | The same request came again | `.times(2)`, or `scm` asks twice for no reason |
| `received but not expected`, with a path that your test has nothing to do with | Another test sends to a port that it no longer owns | [A test that fails only sometimes](#a-test-that-fails-only-sometimes) |
| `expected but not received: POST … (0 of 1 came)` | The request never came | `scm` stopped before. Read its standard error, which `data()` and `failure()` print |
| The same, or `already received`, for the token request | The number in `World::new(…)` is wrong | Count the runs that send something |
| `the child tried to leave this machine: 192.0.2.7:443` | The network guard stopped the program | The command uses an address that the test tenant does not have, or `localhost` |
| `the network guard failed: …` | The guard could not start | A debugger, `strace`, or a container that forbids `ptrace` |
| `nothing happened within 30s` | The program hangs or waits for an answer | A question without `--force`, or a `Reply::stall()`. After `signal`: [a signal that is ignored](#a-test-that-fails-only-sometimes) |
| `put it into ORDER, or its area into LEFT_OUT with a reason` | A new resource with `import` is not in the list of `workflows deploy` | [Making a change](06-making-a-change.md#step-5-the-lists-that-a-test-checks) |
| `the_committed_reference_is_up_to_date` or `the_committed_list_of_supported_commands_is_up_to_date` fails | A help text changed | `cargo run --package scm-cli-reference`, and commit the pages |
| `the_slides_name_every_supported_command` fails | A resource is new, gone or has another name | Correct the command reference in `docs/guide/presentation.html`. The message has the name |
| Every test that starts `scm` fails at once, and the message has a pointer such as `/coments` | A mistake in one description. A debug build checks all of them at the start | Correct the name, or use `.untyped` if the service really has the field |
| `only scm-cli and scm-cli-sdk-tests may turn on SDK features` | Another crate asks for a feature | Take it out |
| `cannot update the lock file … because --locked was passed` | `Cargo.toml` changed and `Cargo.lock` did not | Run `cargo check` without `--locked`, and commit `Cargo.lock` |
| Only `macos` fails | The systems differ, for example in what the sandbox allows | A test that cannot work there gets `#[cfg(...)]` and a comment that says why |
| Only `msrv` fails | The code uses something newer than Rust 1.89 | `cargo +1.89.0 check --workspace --all-targets --locked` |
| `THIRD-PARTY-LICENSES.txt is out of date` in `deny` | A linked crate is new, gone or has another version | `cargo run --package scm-cli-licences`, and commit the file |
| Everything is green, but the docs site still shows the old text after the merge | The site is built on GitHub, not here | [Look at the run of `Docs` there](08-sdk-and-releases.md#the-docs-site) |
| `deny` fails and you changed no dependency | A new vulnerability was published | Update that crate. An exception in [deny.toml](../../deny.toml) needs a reason in the pull request |

### A test that fails only sometimes

If one test fails, run just that one with its full name. If it passes alone, do not call it chance and do not just start
it again. Note its name and what it said, and look for one of these. Each has happened here:

| What it was | How it looks | What to use |
|---|---|---|
| **A port that is free again.** A test ended its `Fixture` to have an address where nothing answers. The system gave the port to the server of another test | Two tests fail together. One of them got a request that belongs to the other | `ClosedPort`. It keeps the port until it is dropped |
| **A copy that a child holds.** While one test starts a program, that program has a copy of what the other tests have open, for a short time. A pipe or a port that you closed is then still open | Something that must fail works, such as a write or a connection | `close_reader` for a pipe, `ClosedPort` for a port. Both wait until the last copy is gone |
| **A signal that is ignored.** A shell without job control, as in a script, starts what is behind a `&` with SIGINT and SIGQUIT ignored. Every program that starts from there ignores them too | `nothing happened within 30s` after `signal`. **Such a test failed every time behind a `&` in a script, and never in the foreground** | Nothing for a program that the harness starts: since 2026-12-31 it has the default for SIGINT and SIGTERM. Take care with one that you start in another way |
| **The clock on the wall.** A busy computer takes longer | A time limit is passed when much else runs | Measure the time of the processor (`8eaf4d88`) |

**Repeat it as it failed.** The third one passed more than 100,000 times under load, because those runs were started in
another way than the one that had failed. So look at that command first: was it in a script, in the background, beside
other tests? Then repeat the test in the same way:

```sh
for i in $(seq 20); do
    cargo test --package scm-cli --test airs --locked -- --exact NAME_OF_THE_TEST || break
done
```

The first two need other tests beside them. For these, leave out `-- --exact` and the name, or give a part of the name
that many tests share, such as `supplychain::`.

To see which signals are ignored there (only on Linux), put this line in the place of the command that failed, with the
same `&` behind it if it had one. In another place it says something else:

```sh
sed -n 's/^SigIgn:[[:space:]]*//p' /proc/self/status
```

It is a number in base 16, and only its last digit matters here. If that is 2, 3, 6, 7, a, b, e or f, SIGINT is ignored.
Do not use `awk` or `grep` for it: some of them change signals for themselves, and then the number is theirs.

If none of the four fits, open an issue with the name of the test, what it said and the command that was run.

You know that it is repaired when the test passes many times **in the way in which it failed**. How to use the parts of
the harness is in AGENTS.md under [The test harness](../../AGENTS.md#the-test-harness).
