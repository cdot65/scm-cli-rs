# 1. What happened

The first commit of `scm` is from 2026-12-21. A week later, on 2026-12-28, every planned domain was there and the first
preview was released, and on 2026-12-29 the source became public. This page says why, what was decided, what came when,
and where the work stands. [Page 9](09-mistakes-and-open-points.md) says what went wrong and what is still open.

It was written on 2026-12-27 and brought up to date on 2027-01-02, from the history in git, the documents of this
repository, the issues and the program itself. The words of the first request are not in the repository. What follows is
what the documents say was wanted.

## What was asked for

One program, `scm`, for everything that a customer manages through Strata Cloud Manager (SCM), the cloud service of Palo
Alto Networks. That is [section 1 of the design](../DESIGN.md#1-what-it-is). Two older programs did parts of it:

| Older program | What it does | What becomes of it |
|---|---|---|
| prisma-airs-cli, started as `airs` or `scm` | Prisma AIRS (security for AI), and firewalls and Prisma Access under `airs strata` | It keeps shipping. After `scm` 1.0 it is maintained for a couple of major releases, while people move |
| `pan-scm-cli`, written in Python | Among other things, Best Practice Assessments | It is retired when `scm` 1.0 ships. The assessments are not carried over |

The goal for 1.0 is that `scm` can do everything that prisma-airs-cli 9.x can, except a
[written list of exceptions](../DESIGN.md#what-10-leaves-out).

## Why a rebuild and not a new version

prisma-airs-cli already did most of it. Its problem was that it grew one product at a time:

| Problem in the old program | What it meant | Source |
|---|---|---|
| The same idea was spelled in different ways | AIRS wanted the ID of an item, `strata` also took its name. `--limit` was one page here and a total there. Files moved with `backup` and `load`, `backup` and `restore`, or `bulk-create` | [ADR 0003](../adr/0003-one-command-grammar-across-products.md) |
| It could hit the wrong item | An `update` or a `delete` in a folder also reached an item that the folder only inherits. That changed the folder above it | [PRD](../configuration/PRD.md#1-problem) |
| It said less than it should | `commit` neither asked nor waited. Four flags on 83 list commands never did anything. A list ended after one page without a word | same |
| Firewalls and Prisma Access were mixed in one tree | Most people have only one of the two | same |

The owner chose a **clean room**: no code, tests, documents or history of the old program, so that the new grammar is not
bent around old structure ([ADR 0004](../adr/0004-clean-room-rebuild.md)). You may read it to learn how a service
behaves, and then write your own version. Both programs share only the SDK,
[scm-sdk-rs](https://github.com/cdot65/scm-sdk-rs), the Rust library that talks to the services.

## The decisions

An **ADR** (architecture decision record) is a short file about a decision that is hard to reverse. A **PRD** says what
one step has to do. The PRD of `airs` has the decisions D1 to D10, that of shared configuration C1 to C12.

| Decision | Why | The price | Where |
|---|---|---|---|
| Start without anything of the old program | The new grammar is not bent around old structure | Everything is written again | [ADR 0004](../adr/0004-clean-room-rebuild.md) |
| One grammar: `scm <domain> <area> <resource> <verb>` | Who knows one command knows the others | Every old wording breaks. The error names the new one | [ADR 0003](../adr/0003-one-command-grammar-across-products.md) |
| Shared configuration is under both `firewalls` and `sase` | An admin stays in the domain of their own product | The same command has two spellings. The folder decides what it touches, not the domain | [ADR 0002](../adr/0002-shared-configuration-in-each-product-domain.md) |
| One implementation makes the everyday commands | Each resource is a description and not eight programs | An adapter for each part of the SDK that is unusual | [ADR 0005](../adr/0005-one-implementation-for-everyday-commands.md), [0006](../adr/0006-a-resource-is-described-by-its-sdk-calls.md) |
| Started as `airs`, the program is already in the domain `airs` | People who only use AIRS can leave the word out | It behaves differently under its two names | [ADR 0001](../adr/0001-airs-enters-the-airs-domain.md) |
| A registered tenant can also hold a scanner key and an inference key | Two services do not accept the usual credential | More secrets in one private file | [ADR 0007](../adr/0007-a-registered-tenant-can-hold-more-credentials.md) |
| `scm` never creates, changes or deletes a tenant in the cloud (D7) | Decided by the owner, without a reason in the documents. `scm tenancy` was built late on 12-21 and removed seven hours later | `scm` cannot even show the tenants in the cloud | [PRD](../airs/PRD.md#7-decisions) |
| `commit` asks before it pushes, and waits (C3) | It changes live firewalls, and `scm` cannot take it back | Old scripts stop until they get `--force` | [PRD](../configuration/PRD.md#7-decisions) |
| `commit` pushes only the changes of the service account. Everybody's need `--admin all` (C2) | `all` also pushes what a colleague has not finished | The first push of Prisma Access may need `all`, by the old guide. Our tenant took the three folders without it, but not as its first push, and with none of them in use | same |
| `import` moves no rule (C5) | Nobody knows for sure that a list has the order that a firewall uses | The order has to be set with `move` | same |
| A change sends an encrypted secret back that nobody said anything of (#309) | A new description needs no password. A live test showed for each such field that the secret stays. Only some OSPFv3 keys of a logical router were not tried | Nobody has checked a sign-in with a real server after a push | [Page 9](09-mistakes-and-open-points.md#encrypted-secrets-309) |
| The repository is public on GitHub, with the whole history, as a mirror (#347) | Everybody can read the source and the docs, and the work stays in one place | What is merged is public at once, also names of machines. Nobody can merge a pull request on GitHub | [Page 8](08-sdk-and-releases.md#the-mirror-on-github) |
| What the vendor's documents and the SDK describe in different ways is held back (C8) | A change could write a wrong field without an error | Some old commands have no new form yet | [PRD](../configuration/PRD.md#7-decisions), and [page 9](09-mistakes-and-open-points.md#what-is-held-back) |

## The timeline

The number in brackets is an issue or a pull request. All days and times on this page are those of the owner (UTC-6).
**`git log` shows other ones for the first part:** up to the evening of 12-24 most commits have their time in UTC, which
is six hours later. Within a day the commits are not always in the order of their times.

| Date | Commits | What came |
|---|---|---|
| Mon 12-21 | 16 | The empty repository, at 17:56. Design and ADRs (#1). Framework, test harness, secrets, `tenant`, `doctor`, `iam`, all before midnight |
| Tue 12-22 | 48 | The plan for `airs` (#32). `workspaces`, `runtime`, `model-security` and most of `redteam` |
| Wed 12-23 | 36 | `gateway`, `supplychain`, two workflows. Every old `airs` command gets an answer (#186). The faults that the first real changes showed (#190) |
| Thu 12-24 | 42 | The plan for shared configuration (#196). `firewalls` and `sase` open with one resource, and most areas follow, with `commit` |
| Fri 12-25 | 18 | The rest of `firewalls` and `sase`, `workflows deploy`, every old `strata` command checked. The first push is delivered to a real firewall |
| Sat 12-26 | 18 | Nearly every command of `firewalls` and `sase` is tried with a real tenant (#308). Eight fixes in one evening, `59448b27` to `923e2d78` |
| Sun 12-27 | 18 | The CI jobs run side by side (#272), the tests start a faster program (#315), and CI moves to the owner's workstation (#317). This guide (#318). `incidents` and `subscription` (#326) |
| Mon 12-28 | 40 | `dlp` (#335, #336) and `browser` (#339, #340). **The first preview, 0.1.0, is released** (#343). Live tests, which bring changes of HIP objects and all fields of applications (#352) |
| Tue 12-29 | 49 | A change keeps encrypted secrets (#354). Changes of management profiles, DNS proxies and prefix lists (#353). **The repository becomes public** on GitHub, with the docs site (#355). Route maps, redistributions and logical routers can be changed (#357). **0.1.1 and 0.1.2 are released** |
| Wed 12-30 | 31 | An `import` can leave out what is there, or stop at it (#363). `--workspace` for `airs redteam` (#365). `--published` for `browser` (#364). **0.1.3 is released.** The presentation is published in three parts, and its claims are checked (#375, #377) |
| Thu 12-31 | 11 | **0.1.4 is released.** The egress allowlist of the AI Gateway takes a port (#381). **0.1.5 is released.** Two tests that failed now and then are repaired (#382) |

### Step by step

The [release plan](../DESIGN.md#9-release-plan) has four steps, and all are built.

| Step | Built | What it brought | Commits to look at |
|---|---|---|---|
| 1. The foundation | 12-21 | One output for people (`pretty`, `table`) and one for programs (`json`). Secrets hidden everywhere. A test that walks the command tree and fails on any command that breaks the grammar. `tenant`, `doctor`, `iam` | `d8a1ed49`, `25ba40b5`, `6ca4bb85`, `39a85d34` |
| 2. `airs` | 12-22 to 12-24 | `workspaces`, `runtime`, `redteam`, `model-security`, `supplychain`, `gateway`, and the workflows `workspace-bootstrap` and `gateway-provider-onboard` | `514d9535`, `f569c52d`, `ca6e376e`, `d64b1d73` |
| 3. Shared configuration, `firewalls`, `sase` | 12-24 to 12-26 | `objects`, `identity`, `security`, `network`, `setup`, `commit`, `jobs`. For firewalls also `operations`. For Prisma Access also `deployment`, `mobile-agent`, `ztna`, `insights` and `adem`. And `workflows deploy` | `127193d5`, `61e7764c`, `6ff1535e`, `e3fd63c6` |
| 4. `browser`, `dlp`, `subscription`, `incidents` | 12-27 and 12-28 | `incidents`, `subscription`, `dlp` and `browser` | #323, #324, #327 to #334 |

### How an issue was built

The rules are in [PROMPT.md](../airs/PROMPT.md). For each issue:

1. A branch in a worktree of its own.
2. A failing test, then the code, then the documents in the same change.
3. A review by an agent that did not write it. A change to credentials also gets a security review.
4. Fixes for the findings that hold.
5. A pull request, merged when CI is green.

Areas were written side by side, each in a worktree of its own. Most of the code was written by
AI agents under these rules, and the owner decided and merged or allowed the merge (D6). [Page 6](06-making-a-change.md)
has the steps for you.

## The SDK moved too

`scm` wants one exact version of the SDK. The changes show what was found on the way:

| Version | In `scm` since | Why |
|---|---|---|
| 0.10.0 | 12-21, `d8dee25a` | The start |
| 0.11.0 | 12-23, `8dcffb46` | It could not read some answers of AgentGuard and of scans |
| 0.12.0 | 12-23, `b9c7f7ea` | It could not read an integration whose global access nobody has set |
| 0.13.0 | 12-24, `874c6b3e` | An unknown event broke off a streamed answer of a model |
| 0.13.1 | 12-25, `9230b494` | It reads the error format of Strata, so `scm` can say why a request was refused |
| 0.14.0 | 12-29, #351 | It had other names and types than the service for some objects, routing and devices |

More on [page 8](08-sdk-and-releases.md).

## The state today

Measured on 2026-12-31 at commit `eb0f7776`, but for the size of the build, which is from 2026-12-27.

| What | Number | How it was counted |
|---|---|---|
| Commits | 326 | `git log --oneline`. 154 are `feat`, 86 `docs`, 54 `fix`, 11 `test`, 10 `build`, 6 `ci`, 2 `chore`, 2 `refactor` and 1 `perf` |
| Crates (Rust packages) in the workspace | 6 | `crates/` |
| Rust files and lines | 651 and 231,210 | All `.rs` files in git, with tests, comments and empty lines |
| Tests declared | 3,929 | Lines with `#[test]`. Not a count of tests that ran |
| Commands that work | 1,769 | Leaves of the tree by `--help`, without short names and placeholders |
| Different commands | 1,387 | The same, with the 382 shared ones counted once |
| Placeholders | 0 | Every domain has commands |
| Old commands that get an answer | 1,239 | [524 of AIRS and the browser](../airs/old-commands.txt) and [716 of `strata`](../configuration/old-commands.txt). Both lists have `workflows strata-deploy` |
| Pages of the docs site | 50 | 19 of them are the command reference, which a program writes |
| Size of a release build | 69.9 MB | Linux with glibc on x86-64, built with `opt-level = "s"` and without symbols |
| Version | 0.1.5 | [Released](08-sdk-and-releases.md#releases) on 2026-12-31. The first preview, 0.1.0, came out on 2026-12-28. The source has the next number |

"Works" means that the command is in the program and has tests against a server on the same machine. Whether it was
tried with a real tenant is another question. [Page 9](09-mistakes-and-open-points.md#what-was-tried-with-a-real-tenant)
answers it.

### The six crates

| Crate | Lines | Tests declared | What it is |
|---|---|---|---|
| [`scm-cli`](../../crates/scm-cli) | 211,915 | 3,435 | The program and its tests. More than half are tests |
| [`scm-cli-probe`](../../crates/scm-cli-probe) | 13,386 | 381 | A program only for tests, for behaviour that no command of `scm` has yet |
| [`scm-cli-test-harness`](../../crates/scm-cli-test-harness) | 4,248 | 79 | Starts `scm` in a test and answers it from `127.0.0.1` |
| [`scm-cli-reference`](../../crates/scm-cli-reference) | 757 | 15 | Writes the command reference of the docs site and [page 10](10-supported-commands.md), and compares the slides with the program |
| [`scm-cli-licences`](../../crates/scm-cli-licences) | 594 | 9 | Writes the licence texts of what a release has in it |
| [`scm-cli-sdk-tests`](../../crates/scm-cli-sdk-tests) | 310 | 10 | Tests the SDK client apart from `scm` |

[Page 5](05-the-code.md) shows what is where.

### The commands by domain

| Domain | Commands | The largest areas |
|---|---|---|
| `sase` | 596 | `objects` 139, `security` 100, `mobile-agent` 83, `ztna` 68, `network` 57 |
| `firewalls` | 580 | `network` 241, `objects` 139, `security` 100, `identity` 48, `setup` 37 |
| `airs` | 358 | `gateway` 175, `redteam` 69, `supplychain` 59, `runtime` 48 |
| `browser` | 122 | `policy` 48 |
| `dlp` | 57 | |
| `iam` | 40 | |
| `tenant` | 7 | |
| `workflows` | 4 | |
| `incidents` | 2 | |
| `subscription` | 2 | |
| `doctor` | 1 | |

382 commands are the same in `sase` and `firewalls`. 214 are only in `sase` and 198 only in `firewalls`.

### What the program says today

An old command exits with 2. The error names both spellings, because tags are shared configuration:

```text
$ scm airs strata objects tags list
error: `strata objects tags list` from prisma-airs-cli is now `scm firewalls objects tags list` or `scm sase objects tags list`
Migration guide: https://cdot65.github.io/scm-cli-rs/migration
```

Next: [how it works](02-how-it-works.md), or straight to [using `scm`](03-using-scm.md).
