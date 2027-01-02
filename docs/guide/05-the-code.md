# 5. The code

This page is a tour: which crates there are, what the main files do, how large they are, and who may use what. Then it
says where to look for a change, and which rules protect the product and what enforces each. How a command runs through
these parts is in [How it works](02-how-it-works.md). How to make a change is in
[Making a change](06-making-a-change.md).

Line counts are those of 2026-12-31 at commit `eb0f7776`, with comments, blank lines and the unit tests inside a file.
They show where the weight is and will change.

## The crates

A crate is a Rust package. The [workspace](../../Cargo.toml) has six, and only the first one is the product.

| Crate | What it is | Lines in `src` | Lines in `tests` |
|---|---|---|---|
| [`scm-cli`](../../crates/scm-cli) | The program `scm`: a library, and a `main.rs` of 8 lines | 97,091 in 353 files | 114,824 in 219 files |
| [`scm-cli-probe`](../../crates/scm-cli-probe) | Programs for tests of behaviour that no shipped command has yet, such as made-up resources | 2,064 | 11,322 |
| [`scm-cli-test-harness`](../../crates/scm-cli-test-harness) | Starts `scm` in a test, plays the service, and stops the test if the program tries to leave this machine | 3,043 | 1,205 |
| [`scm-cli-reference`](../../crates/scm-cli-reference) | Writes the command reference of the docs site and page 10 of this guide from the command tree, and compares the slides with it | 757 | In `src` |
| [`scm-cli-licences`](../../crates/scm-cli-licences) | Writes `THIRD-PARTY-LICENSES.txt`, the licence texts of what a release has in it. It uses no other crate here | 594 | In `src` |
| [`scm-cli-sdk-tests`](../../crates/scm-cli-sdk-tests) | Tests the real SDK client. It is apart so that its SDK features do not get into `scm` | 50 | 260 |

```
 scm-cli-reference ─┐
 scm-cli-probe ─────┼──► scm-cli ──► scm-sdk 0.14.0 (crates.io) ──► the services
 scm-cli-sdk-tests ─┘       ▲               ▲
        │                   │ starts it     │ turns on no feature
        └──► scm-cli-test-harness ──────────┘
             all tests start programs through it
```

- **Nothing that is shipped depends on a test crate.** `scm-cli` uses the harness only for its tests.
- **`scm-sdk` is a library of its own**, in the repository `cdot.io/scm-sdk-rs`. It knows the paths and types of the
  APIs, signs in and repeats reads. The version is pinned exactly. See [SDK and releases](08-sdk-and-releases.md).
- **Only `scm-cli` turns on SDK features for the product.** Cargo merges the features of all crates that it builds
  together, so another crate could hide that one is missing.

## Inside `crates/scm-cli/src`

```
 main.rs ─► lib.rs ─► cli.rs ─► a domain ─► resource/ ─► connection.rs ─► transport.rs ─► scm-sdk
            errors,    the       airs/        runs the     clients          hides, traces
            exit code  tree      firewalls/   everyday
                                 sase/        commands ─► output.rs ─► redact.rs ─► terminal.rs
                                 shared/
                                 browser/
                                 dlp/, iam.rs …
```

### The domains

| Part | What is in it | Files | Lines |
|---|---|---|---|
| [`airs/`](../../crates/scm-cli/src/airs) | The domain `airs` | 111 | 34,016 |
| - `gateway/` | AI Gateway, with inference and telemetry | 41 | 16,278 |
| - `redteam/` | AI Red Teaming | 18 | 6,578 |
| - `runtime/` | Runtime security: profiles, topics, scans | 21 | 6,145 |
| - `supplychain/` | Security of AI models and skills | 28 | 4,702 |
| [`shared/`](../../crates/scm-cli/src/shared) | Shared configuration, with `jobs.rs` and `commit.rs` | 62 | 7,028 |
| [`sase/`](../../crates/scm-cli/src/sase) | What only Prisma Access has | 40 | 7,182 |
| [`firewalls/`](../../crates/scm-cli/src/firewalls) | What only firewalls have | 33 | 4,692 |
| [`browser/`](../../crates/scm-cli/src/browser) | Prisma Access Browser. `raw.rs` makes every request there, without the types of the SDK | 26 | 4,560 |
| [`dlp/`](../../crates/scm-cli/src/dlp) | Enterprise DLP | 15 | 2,974 |
| [`workflows/`](../../crates/scm-cli/src/workflows) | Tasks of several steps, such as `deploy` | 7 | 3,066 |
| [`iam.rs`](../../crates/scm-cli/src/iam.rs) | The domain `iam`. A good first file to read: nine resources in one place | 1 | 608 |
| [`incidents.rs`](../../crates/scm-cli/src/incidents.rs), [`subscription.rs`](../../crates/scm-cli/src/subscription.rs) | Two small domains that only read | 2 | 467 |

`firewalls.rs` (29 lines) and `sase.rs` (73 lines) are beside their folders. They put the areas together: both call the
same functions of `shared/`, and each adds its own parts.

### The machine that makes the everyday commands

[`resource/`](../../crates/scm-cli/src/resource) has 15,735 lines in 20 files. A resource is a kind of thing, such as
addresses. A description says what it is called, which fields it has and which SDK calls there are.

| File | Lines | What it does |
|---|---|---|
| [`run.rs`](../../crates/scm-cli/src/resource/run.rs) | 4,725 | Runs `list`, `get`, `create` and the others. The largest file of the product |
| [`mod.rs`](../../crates/scm-cli/src/resource/mod.rs) | 2,689 | `Resource` and `Area`, with every option of a description and its documentation |
| [`check.rs`](../../crates/scm-cli/src/resource/check.rs) | 2,132 | Finds mistakes in a description. Runs in debug builds, so in every test |
| [`describe.rs`](../../crates/scm-cli/src/resource/describe.rs) | 967 | `Field`, `Identity` and the other words of a description |
| [`api.rs`](../../crates/scm-cli/src/resource/api.rs) | 713 | The SDK calls, without their types: from here on an item is JSON |
| [`import.rs`](../../crates/scm-cli/src/resource/import.rs) | 716 | `import` with its report |
| [`file.rs`](../../crates/scm-cli/src/resource/file.rs) | 636 | Reads and writes YAML and JSON, and makes the new file for a secret |
| [`command.rs`](../../crates/scm-cli/src/resource/command.rs) | 525 | Makes the clap commands and flags |
| [`receipt.rs`](../../crates/scm-cli/src/resource/receipt.rs) | 399 | Compares an item with what was asked for, after a write |
| [`page.rs`](../../crates/scm-cli/src/resource/page.rs) | 383 | Reads a list page by page and notices if a part is missing |
| [`guess.rs`](../../crates/scm-cli/src/resource/guess.rs) | 341 | Guesses from the name of a field that it is a secret |
| [`secrets.rs`](../../crates/scm-cli/src/resource/secrets.rs) | 154 | The rules for the secrets of an item, and which encrypted ones go back in a change |
| [`workspace.rs`](../../crates/scm-cli/src/resource/workspace.rs) | 247 | Finds the workspace after `--workspace` |

The size has a reason. A rule that is written here once holds for nearly every resource, and there are about 200 of them.

### The foundation

| File | Lines | What it does | Who uses it |
|---|---|---|---|
| [`lib.rs`](../../crates/scm-cli/src/lib.rs) | 188 | `run`: parses, runs, reports the error, returns the exit code | `main.rs`, the probe |
| [`cli.rs`](../../crates/scm-cli/src/cli.rs) | 210 | The command tree, the placeholders, which code runs for which domain | `lib.rs`, the reference tool |
| [`flags.rs`](../../crates/scm-cli/src/flags.rs) | 374 | The item argument and each common flag, once | Every command |
| [`tenant/`](../../crates/scm-cli/src/tenant) | 3,196 | Registered tenants. `store.rs` alone touches the files, `file.rs` knows their format | Every command that calls an API |
| [`connection.rs`](../../crates/scm-cli/src/connection.rs) | 290 | Makes every SDK client | `resource/`, commands written by hand |
| [`transport.rs`](../../crates/scm-cli/src/transport.rs) | 273 | Hides the credentials of a request, writes the trace | `connection.rs` |
| [`runtime.rs`](../../crates/scm-cli/src/runtime.rs) | 248 | Runs network work so that a signal can stop it | Whoever talks to a service |
| [`redact.rs`](../../crates/scm-cli/src/redact.rs) | 1,615 | Finds known secrets in everything that is written | `output.rs`, `error.rs`, `trace.rs` |
| [`secret.rs`](../../crates/scm-cli/src/secret.rs) | 158 | `Secret`: reads one, makes it known to the redaction, has no way to print it | Whoever takes a secret |
| [`output.rs`](../../crates/scm-cli/src/output.rs) | 328 | `pretty`, `table`, `json` and messages | Every command |
| [`terminal.rs`](../../crates/scm-cli/src/terminal.rs) | 149 | Makes control characters from a service harmless | `output.rs`, `error.rs` |
| [`error.rs`](../../crates/scm-cli/src/error.rs) | 614 | `Error` with its exit code, and what an SDK error means in words | Everybody |
| [`usage.rs`](../../crates/scm-cli/src/usage.rs) | 122 | Errors of the command line that do not repeat what was typed | `lib.rs` |
| [`prompt.rs`](../../crates/scm-cli/src/prompt.rs) | 474 | The question before a deletion, and the hidden prompt | `resource/`, `secret.rs` |
| [`trace.rs`](../../crates/scm-cli/src/trace.rs) | 265 | The file of `--debug` | `lib.rs`, `transport.rs` |
| [`private.rs`](../../crates/scm-cli/src/private.rs) | 428 | Folders and files that only the user may read | `tenant/`, `trace.rs`, scan batches |
| [`wait.rs`](../../crates/scm-cli/src/wait.rs) | 83 | Waits for a job, with a limit and growing pauses | `shared/jobs.rs`, `airs/` and others |
| [`child.rs`](../../crates/scm-cli/src/child.rs) | 388 | Starts another program. Only `airs supplychain install` does so, with `uv` | That command |
| [`upload.rs`](../../crates/scm-cli/src/upload.rs) | 221 | Sends an archive to a signed address, without a credential | `airs supplychain scan` |
| [`doctor.rs`](../../crates/scm-cli/src/doctor.rs) | 214 | `scm doctor` | |
| [`shortcut.rs`](../../crates/scm-cli/src/shortcut.rs) | 167 | The program under the name `airs` | `lib.rs` |
| [`old_wordings.rs`](../../crates/scm-cli/src/old_wordings.rs) | 4,054 | Names the new command for each old one of prisma-airs-cli. `old_wordings/strata.rs` has 1,667 more, `old_wordings/browser.rs` 350 | `lib.rs` |

### An area of shared configuration, from the outside in

To see how little a resource needs, open these files in this order:

1. [`firewalls.rs`](../../crates/scm-cli/src/firewalls.rs) calls `shared::objects()`.
2. [`shared/objects/mod.rs`](../../crates/scm-cli/src/shared/objects/mod.rs) puts 18 resources into the area `objects`.
3. [`shared/objects/addresses.rs`](../../crates/scm-cli/src/shared/objects/addresses.rs) describes one of them in 37
   lines.
4. [`shared/calls.rs`](../../crates/scm-cli/src/shared/calls.rs) (448 lines) has the macros `reading_calls!` and
   `changing_calls!`, which add the SDK calls. The SDK clients of this configuration have the same methods.
5. [`tests/shared/addresses.rs`](../../crates/scm-cli/tests/shared/addresses.rs) runs the program and checks what it
   sent.

## Who may use what

| To do this | Use this | Never this |
|---|---|---|
| Print data or a message | `output.rs` | `println!`, `eprintln!` |
| Talk to a service | `Connection`, inside `runtime::block_on` | `Client::builder` in a command |
| Get credentials or an endpoint | `Tenant::for_command` | An environment variable, a file of your own |
| Hold a secret | `Secret`, made before anything can fail or print | A `String` |
| Write a file of ours | `private.rs` | `File::create` |
| Write a file with a secret or private data | `resource::NewFile`, `SecretFile` | `File::create` |
| Add a common flag | `flags.rs` | A copy in your command |
| Find an item, a parent item or a workspace | `resource/` | A search of your own |
| Wait for a job | `wait.rs`, and `Follower` in `shared/jobs.rs` for a configuration job | A loop with `sleep` |
| Start another program | `child.rs` | `std::process::Command` |
| Ask before a deletion | `confirm` | A question of your own |
| Name a command in a message | `Program::spell`, and `shell.rs` for a value in it | A fixed text with `scm` in it, which is wrong under the name `airs` |

A description in a domain does not print, does not ask and does not look anything up. It names things and calls the
SDK. The reasons are in [AGENTS.md](../../AGENTS.md#making-a-change), which is binding.

## I want to change X

Paths without a link start in `crates/scm-cli/src`.

| I want to | Look in | And do not forget |
|---|---|---|
| Fix the help text of a flag of one resource | The file of the resource, such as `shared/objects/addresses.rs` | Write the command reference again |
| Add a field to a resource | The same file, `.fields([…])` | A secret needs `Field::secret` or `.secret_at`, and a test |
| Add a resource to shared configuration | A new file in `shared/<area>/`, and its `mod.rs` | A place in `workflows/deploy/order.rs` if it has `import`, and its name in the command reference of [the slides](presentation.html), by hand |
| Add a part that only firewalls have | `firewalls/` | `FIREWALLS_ONLY` in [`registry.rs`](../../crates/scm-cli/tests/grammar/registry.rs) |
| Add a part that only Prisma Access has | `sase/` | `SASE_ONLY` in the same file |
| Change what `list` or `update` does for all resources | `resource/run.rs` | A test in [`scm-cli-probe/tests/resource/`](../../crates/scm-cli-probe/tests/resource), and DESIGN section 3 |
| Let an item keep a stored secret in a change | `WhenUnchanged::SendBackEncrypted` in the description | Only after a live test of this very field, and a case in [`kept_secrets.rs`](../../crates/scm-cli/tests/shared/kept_secrets.rs) |
| Refuse a field name that the service drops | `shared/sent.rs` | The name that the service keeps goes into the error |
| Add an action, such as `move` | `.action` in the description | `actions` in `registry.rs` |
| Add a command that fits no pattern | `.hand_written` in the description or the area | The words in `registry.rs` |
| Add a common flag | `flags.rs` | `common_flags()` in [`checker.rs`](../../crates/scm-cli/tests/grammar/checker.rs) |
| Add a change to `browser` | The file of the resource in `browser/` | DESIGN, the skill, and that a test finds the old flags in `old_wordings/browser.rs` |
| Change how an error of a service reads | `error.rs`, `explain` | Never show text of the service |
| Change what `commit` checks or says | `shared/commit.rs`, `shared/below.rs` | DESIGN, Commit |
| Change the waiting for a push | `shared/jobs.rs` | `commit`, `jobs wait` and `workflows deploy` share it |
| Add a setting to the tenant file | `tenant/file.rs`, `tenant/command.rs` | DESIGN section 6. An older `scm` refuses the new file |
| Change the redaction | `redact.rs` | A test for each form of a secret |
| Change what a trace has | `trace.rs`, `transport.rs` | Never a query, a header or a body |
| Change `pretty` or `table` | `output.rs`, and `resource/run.rs`, `columns` | JSON always has every field |
| Name the new form of an old command | `old_wordings.rs`, `old_wordings/strata.rs`, `old_wordings/browser.rs` | [The migration guide](../../docs-site/docs/migration.md) |
| Turn on an SDK feature | [`crates/scm-cli/Cargo.toml`](../../crates/scm-cli/Cargo.toml) | Only in the change that first calls it |
| Change what CI runs | [`ci.yml`](../../.forgejo/workflows/ci.yml), [`scripts/ci/`](../../scripts/ci) | [Testing and CI](07-testing-and-ci.md) |
| Change how a release is made | [`scripts/release.sh`](../../scripts/release.sh) | [`release.test.sh`](../../scripts/ci/release.test.sh), and [RELEASING.md](../RELEASING.md). Both scripts must work with bash 3.2 |
| Change how the docs site is published | [`.github/workflows/docs.yml`](../../.github/workflows/docs.yml) | It runs only on GitHub, so no check here tries it |
| Change how the presentation is cut into its parts | [`presentation.mjs`](../../docs-site/scripts/presentation.mjs) | It runs with `pnpm build`, so the job `docs` tries it |

After any change of a command, a flag or a help text, run this and commit what it writes:

```sh
cargo run --package scm-cli-reference
```

## Rules that protect the product

A rule holds best if a machine checks it. The last part of this list has the rules that only a review can check. Look
at those twice.

### Checked by the compiler or a linter

| Rule | What enforces it |
|---|---|
| No `unsafe` code | `unsafe_code = "forbid"` in [`Cargo.toml`](../../Cargo.toml), for all six crates |
| No `unwrap()` or `expect()` outside tests | `unwrap_used` and `expect_used` are errors of Clippy. [`clippy.toml`](../../clippy.toml) allows them in tests |
| Nothing prints past `output.rs` | `clippy::print_stdout` and `print_stderr` are errors in `lib.rs` |
| A `Secret` cannot get into a message by accident | It has no `Display`, and its `Debug` prints `[redacted]` |
| A description fits the SDK | The calls use the types of the SDK, so a changed SDK breaks the build |
| Only allowed licences, no known vulnerability | [`deny.toml`](../../deny.toml), with `cargo deny` in CI |
| A release has the licence text of all that is linked into it | `scm-cli-licences` with `--check` in CI |

### Checked by a test

| Rule | What enforces it |
|---|---|
| Every command follows one grammar | [`tests/grammar/`](../../crates/scm-cli/tests/grammar) walks the whole tree and names each command that breaks it |
| Shared configuration is the same in both domains | The same test |
| No debug formatting, which would show all fields of an answer | [`tests/debug_formatting.rs`](../../crates/scm-cli/tests/debug_formatting.rs) reads the source of the product |
| A description has no typo in a pointer and no flag twice | `resource/check.rs`, when a debug build makes the tree. It cannot see everything: some SDK types take any value |
| No program that a test starts reaches another machine | The harness ends the program that tries. On systems other than Linux and macOS it notices less. It does not watch the test itself |
| `workflows deploy` knows every resource that has `import` | A test in `workflows/deploy/order.rs` |
| The command reference is up to date | A test in `scm-cli-reference` |
| A usage error does not repeat what was typed | [`tests/usage.rs`](../../crates/scm-cli/tests/usage.rs), [`tests/version.rs`](../../crates/scm-cli/tests/version.rs) |
| Every old command gets an answer | For `airs` and `browser`, [`old_commands.rs`](../../crates/scm-cli/tests/airs/old_commands.rs) types each with its flags. For `strata`, the tests in [`old_wordings/strata.rs`](../../crates/scm-cli/src/old_wordings/strata.rs) do |

### Checked by a script in CI

| Rule | Script |
|---|---|
| The tests build `scm` with the same SDK features as a release | [`check-test-features.sh`](../../scripts/ci/check-test-features.sh) |
| The Linux binary needs no library of the system | [`check-static-binary.sh`](../../scripts/ci/check-static-binary.sh) |
| The macOS program is for Apple Silicon and needs only system libraries | [`check-macos-binary.sh`](../../scripts/ci/check-macos-binary.sh) |
| The release script refuses what it has to | [`release.test.sh`](../../scripts/ci/release.test.sh), with fake tools |
| The agent skill has at most 100 lines and names no IAM role | [`check-skill.mjs`](../../scripts/ci/check-skill.mjs) |

### Checked while the program runs

| Rule | What enforces it |
|---|---|
| No known secret in any output | `output.rs`, `error.rs` and `trace.rs` all go through `redact.rs` |
| A credential that cannot be hidden is not sent | `learn_credentials` in `transport.rs` |
| A credential goes only to its own endpoint | `connection.rs` makes each client for one endpoint. No redirect is followed |
| A deletion asks | `confirm`. Without a terminal it stops |
| A stored secret does not go to another address | `keep_encrypted` in `resource/run.rs`. The description names the address and the protection |
| A part of a list is not shown as the whole | `resource/page.rs`, and `page` in `shared/calls.rs` |
| A private file is private | `private.rs` refuses links, other owners and open modes |

### Checked only by a review

- Each secret of a resource is named, with what the API does if a change leaves it out. `guess.rs` can miss one.
- `.replace` is for an API that forgets what is left out, and `.update` for one that keeps it. The wrong one loses data.
- `Client::builder` and `std::process::Command` stay out of commands. No linter or test looks for them.
- Private data, such as prompts, is shown only if somebody asked for it. The redaction does not know it.
- Nothing planned is described as working.
- What users read links to files on GitHub and to the docs site, never to Forgejo. On the pages of this
  guide, links to issues are the exception, but not in its slides, which are on the docs site.
- **Clean room:** no code, test or text comes from prisma-airs-cli ([ADR 0004](../adr/0004-clean-room-rebuild.md)). You
  may read it to learn how an API behaves.

What went wrong in spite of these rules is in [Mistakes and open points](09-mistakes-and-open-points.md).
