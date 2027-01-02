# Using and maintaining scm

`scm` is one command line for everything managed through Strata Cloud Manager. Claude, an AI assistant, has built it for
the maintainer since 2026-12-21. These pages are for the people who work with it from now on: who use it, change it, and
help when something fails. They describe the source on `main` as it was on 2027-01-02. Its commands are those of the
release **0.1.5**, but a build of it already says `0.1.6`. The [changelog](../../CHANGELOG.md) says what each version
brought.

**New in the team? Begin with the [presentation](presentation.html).** It is made of these pages and has three parts:
setting up the CLI, the command reference, and the architecture of the source code. Each ends with something to try. Get
this repository and open the file in a browser: it needs no network. It is also [on the docs site](https://cdot65.github.io/scm-cli-rs/guide/),
where each part is a file of its own. Its links to these pages lead to GitHub. **Links to issues in these pages lead to
Forgejo and need an account.**

**What can it do?** [Supported commands](10-supported-commands.md) lists everything that works today.

## Something failed

| You see | Most likely | Go to |
|---|---|---|
| Exit code 2, `unknown command` | A typing error, or a command of prisma-airs-cli | [The command is wrong](04-when-something-fails.md#exit-code-2-the-command-is-wrong), [old wordings](04-when-something-fails.md#old-wordings-of-prisma-airs-cli) |
| Nothing works, not even a list | The tenant file, the secret or the network | [What `doctor` checks](04-when-something-fails.md#what-doctor-checks) |
| `HTTP` and a number | The service refused it | [Errors of the service](04-when-something-fails.md#errors-of-the-service) |
| It is in the list, but cannot be changed | It is inherited from a folder above | [Inherited items](03-using-scm.md#inherited-items) |
| It is changed, but the firewall does not have it | Nobody has pushed it | [Commit and jobs](03-using-scm.md#commit-and-jobs) |
| `PUSHFAIL` | Committed, but one target did not take it | [Committed, but not delivered](04-when-something-fails.md#committed-but-not-delivered) |
| `may already have acted` | The answer was lost. **Do not repeat it yet** | [The answer was lost](04-when-something-fails.md#the-answer-was-lost) |
| A scan gives no output | No clear verdict. Treat it as not allowed | [A scan without a verdict](04-when-something-fails.md#a-scan-without-a-verdict) |
| Your pull request is red | One of the CI jobs | [Read a failure](07-testing-and-ci.md#read-a-failure) |
| A test fails only sometimes | Something that it shares with other tests, or how the tests were started | [A test that fails only sometimes](07-testing-and-ci.md#a-test-that-fails-only-sometimes) |
| You found a mistake in `scm` | | [Report it](04-when-something-fails.md#report-a-problem) |

## Be careful

- **`scm` cannot undo a push.** It takes whole folders and can reach every firewall below them. Run `commit` with `--dry-run`
  first, and look at the changes in the web interface: `scm` cannot show them.
- **`iam`, `airs` and `dlp` have no push.** A change there does not wait for a second step.
- **`browser` has a draft of its own.** Without `--change`, `scm browser publish` gives all of it to all users, also
  what others changed. `scm` cannot undo that.
- **The file of a tenant has its secrets as plain text.** Never copy it into a ticket or a repository.
- **Much was never tried.** All live results come from one development tenant.
  [What was tried](09-mistakes-and-open-points.md#what-was-tried-with-a-real-tenant) says what worked there.

## Your first task

[Install `scm`](03-using-scm.md#install-it), [register a tenant](03-using-scm.md#register-a-tenant), run `scm doctor`, and
[find out where an address is defined](03-using-scm.md#1-find-out-where-an-address-is-defined). None of this changes
anything in the cloud. To change `scm` itself, begin with
[setting up a computer](06-making-a-change.md#set-up-a-computer).

## The pages

| Page | What is in it | Read it if you want to know |
|---|---|---|
| [1. What happened](01-what-happened.md) | The request, the decisions with their reasons, a timeline, the numbers of 2026-12-31 | how it came to this |
| [2. How it works](02-how-it-works.md) | The way of one command, credentials and hosts, secrets, traces, the draft and the push | what happens when you press Enter |
| [3. Using scm](03-using-scm.md) | Installing it, tenants, the grammar, files, rules, pushes, ten everyday tasks | how to do your work with it |
| [4. When something fails](04-when-something-fails.md) | Exit codes, messages, what `doctor` says, pushes that fail, lost answers, traces | what to do after `error:` |
| [5. The code](05-the-code.md) | The six crates, the main files, where to look for a change, the rules and what enforces them | where to change what |
| [6. Making a change](06-making-a-change.md) | Setting up a computer, the way to a pull request, three worked examples, common traps | how to get your first change in |
| [7. Testing and CI](07-testing-and-ci.md) | The harness, the network guard, how to write a test, every required check, where CI runs | whether your change is good |
| [8. The SDK, releases, and what is not in git](08-sdk-and-releases.md) | The exact version of `scm-sdk`, what to do when it lacks something, how a release is made, the mirror on GitHub and the docs site | how the two repositories fit together, and how a change gets to the public |
| [9. Mistakes and open points](09-mistakes-and-open-points.md) | What went wrong, what `scm` cannot do, what nobody has tried, what is open | what to be careful with |
| [10. Supported commands](10-supported-commands.md) | Every command by domain and area, with its verbs, and what is not available yet | what `scm` can do today |

## In one minute

**Asked for:** one command line for everything managed through Strata Cloud Manager, in place of prisma-airs-cli, with one
grammar for all products.

**Built:** the domains `iam`, `incidents`, `subscription`, `airs`, `dlp`, `firewalls`, `sase` and `browser`, with 1,387 different commands, and the workflows that join
several of them. Most commands come from short descriptions, so they behave alike. The library `scm-sdk` sends every
request. The tests start the real program against a made-up server.

**State on 2027-01-02:** version 0.1.5 is released as [archives](08-sdk-and-releases.md#releases) on GitHub, for
everybody. The source and the [docs site](https://cdot65.github.io/scm-cli-rs/) are public there too. Nothing is on npm or
Homebrew.
[What is open](09-mistakes-and-open-points.md#what-is-open) needs a decision or a tenant that nobody has.

## Words

| Word | What it means here |
|---|---|
| Tenant, registered tenant | One tenant of Strata Cloud Manager with a TSG ID. Registered: its credentials and settings are saved on your computer |
| Domain | The first word after `scm`, for one product or one shared service |
| Resource, item | A kind of thing, such as addresses, and one of them |
| Folder, snippet, device | The containers that an item can live in. A device is one firewall |
| Shared configuration | What firewalls and Prisma Access both use. The same command is under `firewalls` and under `sase` |
| Candidate configuration | The configuration with every change, pushed or not |
| Commit, push | `commit` pushes the changes in folders to firewalls and Prisma Access |
| Job | What a push starts. Jobs below it deliver to each target |
| Workspace | A part of the Prisma AIRS of a tenant, with its own keys and access |

[GLOSSARY](../../GLOSSARY.md) has all of them.

## What wins

These documents are kept up to date and win if a page here says something else:

- [AGENTS.md](../../AGENTS.md): the rules for every change.
- [DESIGN](../DESIGN.md): what `scm` does. [The decisions](../adr) say why.
- [GLOSSARY](../../GLOSSARY.md): the words of the project.
- [The docs site](../../docs-site/docs/index.md): every command, for people who only use `scm`.
