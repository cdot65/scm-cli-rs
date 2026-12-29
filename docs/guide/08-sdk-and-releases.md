# 8. The SDK, releases, and what is not in git

This page is for whoever changes how `scm` uses its SDK, asks how a release comes about, or looks for something that
the repository does not hold.

State: 2026-12-28.

## Two repositories

An *SDK* is a library for one service. [scm-sdk-rs](https://github.com/cdot65/scm-sdk-rs) is the SDK for Strata Cloud
Manager in Rust. `scm` is built on it.

| | scm-sdk-rs | scm-cli-rs (this repository) |
|---|---|---|
| What it is | A library | A program |
| Signs in, sends requests, repeats reads that failed | Yes | No, it calls the SDK |
| Knows the form of each request and answer | Yes, as types | It describes which fields have a flag |
| Commands, questions, output, files, exit codes, messages | No | Yes |
| Where to get it | `scm-sdk` on crates.io | [Archives on a release](#releases), or from the source |

```
 you ─► scm ─► description of the resource ─► SDK client ─► guarded transport ─► service
        (this repository)                     (scm-sdk)     (this repository)
```

The *guarded transport* is a thin layer of ours around the HTTPS of the SDK. It hides the credentials of each request in
all output, and writes the trace of `--debug`.

`scm` sends two kinds of requests that the SDK client does not make as `scm` needs them: the upload of a skill to a
signed address, and requests with the header that names a workspace. Both are in our code (`upload.rs`, `transport.rs`).
That is why `reqwest` is among our own dependencies, with the same features as in the SDK.

## The exact version

[Cargo.toml](../../Cargo.toml) in the root has:

```toml
scm-sdk = { version = "=0.13.1", default-features = false }
```

- **`=`** means this version and no other. Without it, Cargo could take a newer 0.13 with another behaviour. For a
  program that changes firewalls, a new SDK is a change that somebody tests.
- **`default-features = false`** turns everything off. Each part of the SDK is a *feature*.
- [crates/scm-cli/Cargo.toml](../../crates/scm-cli/Cargo.toml) turns on what `scm` calls. Turn one on only in the change
  that first calls it.

`scm` turns on 24 features today:

| For | Features |
|---|---|
| HTTPS | `reqwest-transport` |
| `scm airs` | `agentguard`, `gateway`, `management`, `model-security`, `red-team`, `scan` |
| `scm iam`, and `scm doctor` | `iam`, `tenancy` |
| `scm incidents` | `strata-incidents` |
| `scm subscription` | `subscription` |
| `scm dlp` | `dlp` |
| `scm browser` | `prisma-browser` |
| `scm firewalls` and `scm sase` | `strata-identity`, `strata-network`, `strata-objects`, `strata-operations`, `strata-security`, `strata-setup` |
| `scm sase` only | `prisma-access-adem`, `prisma-access-deployment`, `prisma-access-insights`, `prisma-access-mobile-agent`, `prisma-access-ztna` |

The SDK has more. What no command calls stays off.

Cargo merges the features of all crates that it builds together. So no other crate may turn one on, except
`scm-cli-sdk-tests`, which is tested alone. `scripts/ci/check-test-features.sh` compares a release with the tests.

### Which versions there were

The days are those of the owner (UTC-6). `git log` shows some of these commits in UTC, so its day can be the next one.

| Version | In `scm` since | Commit | What it brought |
|---|---|---|---|
| 0.10.0 | 2026-12-21 | `d8dee25a` (#16) | The start |
| 0.11.0 | 2026-12-23 | `8dcffb46` (#169) | A missing flag in a verdict of a scan is not taken for "no" |
| 0.12.0 | 2026-12-23 | `b9c7f7ea` (#193) | Integrations whose global access nobody has set can be read |
| 0.13.0 | 2026-12-24 | `874c6b3e` (#198) | A stream of a model goes on at an event that nobody knows |
| 0.13.1 | 2026-12-25 | `9230b494` | The reason why Strata refused a request |

## When the SDK lacks something

First find out which of these it is:

| What is wrong | What to do in `scm` | Example |
|---|---|---|
| The types do not know a field that the service has | `.untyped("/place")` in the description. `scm` then shows it, sends it back and lets a file set it | `shared/network/qos_profiles.rs` |
| The service drops a field with a wrong name, and the SDK has such names | Send only what the service was seen to keep. Refuse the rest, and name the right one | `shared/sent.rs`, used by `shared/objects/applications.rs` |
| Only one of the two has a field | No flag. `Field::only_in_file` with `.only_if_there()`, and a sentence in DESIGN | `description` in `shared/objects/regions.rs` |
| The type cannot read a real answer | Send the request yourself, without the type, with `RawRequest` on the client that `connection.rs` made | `sase/ztna/subnets.rs` |
| The API needs the header for a workspace | `Connection::client_in_workspace` | `airs/supplychain/upload_url.rs` |
| The SDK reads a doubtful answer as an empty list | Make it an error. `page` in `shared/calls.rs` refuses a list without a total | `shared/calls.rs` |
| The calls for a change contradict the specification, and nobody has seen a real item | Hold it back. Offer `list`, `get` and `delete` only, or no command | `firewalls/held_back.rs`, automatic tag actions |

Then always do these three things:

1. **Open an issue in scm-sdk-rs** that says what the SDK does, what the service or the specification says, and how you
   know. The maintainer has allowed one for each gap of shared configuration (decision C12 in the
   [PRD](../configuration/PRD.md)).
2. **Write it down here.** The table of the known gaps is in section 9 of the PRD. It has the SDK issues #34 to #47.
3. **Leave a comment in the code** with the version of the SDK, such as "scm-sdk-rs 0.13.0". So somebody can find it
   when the SDK has changed: `git grep -n 'scm-sdk-rs 0'`.

Never change scm-sdk-rs as part of a change in this repository, and never use a path or a git address for the SDK.
`deny.toml` allows no git sources.

An error of the SDK becomes one of ours with `?`. A `RawRequest` does not know which service it was for, so its error
goes through `Error::of_strata`, `Error::of_ztna` or `Error::of_gateway`. Without that, the message loses what is known
of the service.

## Take a new version

1. Read the changelog of the SDK. Look for "Breaking" and for the gaps in the PRD that it closes.
2. Change the number in the root `Cargo.toml`, for example to `=0.14.0`. That number is made up.
3. Run `cargo check --workspace --all-targets`, **without** `--locked`. This changes `Cargo.lock` too. Commit both.
4. Look at the difference in `Cargo.lock`. New crates need a licence that [deny.toml](../../deny.toml) allows. The
   oldest Rust version of the SDK must not be above ours, 1.89. Then run `cargo run --package scm-cli-licences`, and
   commit the licence texts that it writes.
5. Run the two test commands from [page 7](07-testing-and-ci.md#every-required-check). A debug build compares each
   description with the new types, so a field with a new name is found at the start.
6. Look for workarounds that are no longer needed: `git grep -n 'scm-sdk'` and `git grep -n untyped crates/scm-cli/src`.
   Some tests wait for this. `a_bare_list_cannot_be_told_from_a_whole_one` says what to do when it fails.
7. Correct DESIGN, the PRD and the site where they say that something does not work because of the SDK.

**It worked** if [every required check](07-testing-and-ci.md#every-required-check) is green. That does not prove that the
real service agrees. **Stop** if a test fails because a request or an answer has changed, and you do not know which form
the service has. Do not change the test to make it pass. **To go back,** restore the old number in `Cargo.toml` and the
old `Cargo.lock` from git, together. This changes only the code, and no tenant.

So far, a new version came in the same change as the behaviour that needed it. That keeps the reason in one place.

## Releases

**The first preview is version 0.1.0, with the tag `v0.1.0`. It is out since 2026-12-28.** A release is made in
Forgejo first. Then the same archives are put on the [releases page](https://github.com/cdot65/scm-cli-rs/releases) on
GitHub, where everybody can download them.
[Install scm](../../docs-site/docs/install.md) is for those who use it.

| What | How it is |
|---|---|
| Archives | `scm-cli-<version>-<target>.tar.gz`, and `SHA256SUMS` beside them |
| Targets | `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, and `aarch64-apple-darwin`, signed and notarised. If signing cannot be done, Linux alone. **Never an unsigned program for macOS** |
| In each | One folder with `scm`, `README.md`, `LICENSE`, `NOTICE` and `THIRD-PARTY-LICENSES.txt` |
| The text of a release | Its section in [CHANGELOG.md](../../CHANGELOG.md). A change that a user notices belongs there |
| How it is made | With `scripts/release.sh`, and with its flag `--github` for GitHub. [RELEASING.md](../RELEASING.md) has the steps for the maintainer |

What comes later, by [DESIGN, sections 8 and 9](../DESIGN.md#8-names-and-packages):

| What | Plan |
|---|---|
| Packages | npm `@cdot65/scm-cli`, and a Homebrew tap `cdot65/scm-cli`. When is not decided |
| 1.0 | When `scm` does everything that prisma-airs-cli 9.x does, but for a list of exceptions |
| The command `airs` | Comes with `scm` only after prisma-airs-cli is retired. Until then `scm` is installed alone |
| Conflict | prisma-airs-cli and the Python `pan-scm-cli` have a command `scm` too. [What a user does then](../../docs-site/docs/install.md#another-scm) |

All crates have the same version, with `publish = false`. There is no workflow for a release, and CI has no key to sign
with. It builds a release program for Linux and one for macOS on every run, checks them, prints their size and throws them
away. The maintainer makes a release with [`scripts/release.sh`](../../scripts/release.sh), as
[RELEASING.md](../RELEASING.md) says. Cutting a release and publishing a package are for the
maintainer. Do not do them on the side.

The release build has its own profile in `Cargo.toml`: `opt-level = "s"` and no symbols, because `scm` waits for the
network most of the time. A build with glibc on Linux has about 70 MB (69,882,384 bytes on 2026-12-27).

## What is not in this repository

If you clone the repository on a new computer, these are missing:

| What | Where it is | What you have to know |
|---|---|---|
| Issues, milestones, pull requests and their reviews | Forgejo, [cdot.io/scm-cli-rs](https://git.cdot.io/cdot.io/scm-cli-rs) | Many open questions are only there. The commits name them |
| Branch protection of `main` | The settings of the repository in Forgejo | It requires `linux`, `musl`, `docs` and `macos` by name, and a branch that is up to date |
| The Linux runners | The folder `guests/rust-ci` in the repository `cdot/proxmox` | They run in containers on `enterprise`, the maintainer's workstation. While it is off or asleep, jobs wait |
| The macOS runner | On the Mac `jadzia`, in `/opt/scm-ci-runner` | The script [setup-macos-runner.sh](../../scripts/ci/setup-macos-runner.sh) is here, the registration with its token is not. See [macos-build-host.md](../macos-build-host.md) |
| The caches of CI | On the runners' side | They can be lost at any time. The next push to `main` makes new ones |
| Registered tenants | `~/.config/scm-cli` on each computer | **Credentials.** They never go into git, an issue or a chat. No backup of them is part of this project |
| The credentials of prisma-airs-cli | `~/.config/airs-cli` | `scm workflows migrate-to-scm-cli` reads them and never writes there |
| The SDK | Its own repository, and crates.io | See above |
| Real answers of a tenant | Nowhere | What they showed is in DESIGN, in words and without names |
| Worktrees and `target` | Only on your computer | Each worktree has a `target` of its own. It grows large: one had 21 GB on 2026-12-27 |

## The mirror on GitHub

[cdot65/scm-cli-rs](https://github.com/cdot65/scm-cli-rs) is a public copy of this repository with the whole history,
decided on 2026-12-29. Forgejo pushes to it. Never push or merge there: the next push of the mirror would undo it. The
work, the issues and the pull requests stay in Forgejo, and are not copied. People without an account there report
problems in the issues on GitHub.

The docs site is in `docs-site/`. CI in Forgejo builds it. On GitHub,
[docs.yml](../../.github/workflows/docs.yml) builds it again after each push to `main` and publishes it at
<https://cdot65.github.io/scm-cli-rs/>. That is the only workflow there.
