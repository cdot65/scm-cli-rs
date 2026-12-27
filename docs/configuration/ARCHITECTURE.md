# Architecture: shared configuration, `firewalls` and `sase`

How the domains in [PRD.md](PRD.md) fit the code that exists. [AGENTS.md](../../AGENTS.md) and [DESIGN.md](../DESIGN.md) stay the authority on rules and behaviour; [ADR 0006](../adr/0006-a-resource-is-described-by-its-sdk-calls.md) describes the shared resource implementation. Line numbers here and in the area files were right on 2026-12-24, at scm-cli-rs `4d6da41` and scm-sdk-rs 0.12.0 (`2ac17b4`). Look at the code before relying on one.

Settled decisions belong in DESIGN or a new ADR, not here. The tests in `old_wordings/strata.rs` read `old-commands.txt` and `old-flags.txt`, so move them before anybody deletes this folder.

## 1. Where things go

```
scm (cli.rs)
├── firewalls                src/firewalls/mod.rs    calls shared, and adds its own parts
│   ├── setup devices        src/firewalls/devices.rs
│   ├── operations           src/firewalls/operations/
│   └── network …            src/firewalls/network/  interfaces, routing, NAT, PBF, DNS proxies
├── sase                     src/sase/mod.rs         calls shared, and adds its own parts
│   ├── deployment           src/sase/deployment/
│   ├── mobile-agent         src/sase/mobile_agent/
│   ├── ztna                 src/sase/ztna/
│   ├── adem                 src/sase/adem.rs        one table for 13 reports
│   └── insights             src/sase/insights.rs
└── (in both)                src/shared/
    ├── calls.rs             the macro for the calls, and the one function for a page
    ├── objects/  identity/  security/  setup/
    ├── network/             VPN, QoS, and zones (C1)
    └── push.rs              commit, jobs, and following a job
```

This layout was the proposal. AGENTS.md says where things are now. `iam.rs` is the pattern for a file: resource descriptions first, then an `Area`, then the hand-written commands.

- **One function for each shared area** returns an `Area`, and both domains call it. An `Area` cannot be cloned. `firewalls` adds its own resources to `shared::network()` and `shared::setup()` with `.resource(…)`, and names them with `.about(…)`. Done for `setup devices` (B4).
- **Both domains get a shared command in the same pull request.** The grammar test compares the two trees, with the help (`tests/grammar/checker.rs:396-463`). What only one has is in `FIREWALLS_ONLY` or `SASE_ONLY` (`registry.rs:53-84`).
- **Errors name the domain that was typed.** `Area::run` builds the path from it (`resource/mod.rs:2021-2043`). Only help names both, with a text that is the same in both.
- **An everyday command is a `Resource`.** Written by hand are `commit`, `jobs wait`, `snippets associate` and `disassociate`, `local-config download`, the questions to firewalls, the captures and support files of ZTNA, ADEM, `insights query` and `workflows deploy`. Section 3 of each area file has the details.

## 2. Hosts and credentials

All of it signs in with the OAuth client of the tenant. There is no new credential.

| Clients | Endpoint of the tenant | Path | Also needs |
|---|---|---|---|
| Objects, identity, security, network, setup | `strata` | `/config/<area>/v1`. Authentication rules are under `identity` | |
| Commit and configuration jobs | `strata` | `/config/operations/v1` | |
| Local configuration, questions to firewalls | `strata` | `/operations/v1` | |
| Deployment and mobile agent, most of it | `strata` | `/config/deployment/v1`, `/config/mobile-agent/v1` | |
| Remote networks, locations and enablement of mobile users | `sase` | `/sse/config/v1` | |
| ZTNA | `sase` | `/sse/connector/v2.0/api` | A region |
| ADEM | `sase` | `/adem/telemetry/v2` | The TSG ID in a header |
| Insights | `strata` | `/insights/v3.0/resource/query` | A region and the TSG ID in headers |

- `Connection::client(Service::Strata)` and `Service::Sase` are enough. Make each SDK client with its own `new`, never the facades `StrataClient` and `PrismaAccessClient`, which have endpoints of their own. Each `new` refuses another kind of sign-in.
- The vendor's document has Insights on `sase`, and the SDK has it on `strata`, which has answered.
- Turn on an SDK feature in the pull request that first calls it: `strata-objects`, `strata-identity`, `strata-security`, `strata-network`, `strata-setup`, `strata-operations`, `prisma-access-deployment`, `-mobile-agent`, `-ztna`, `-adem`, `-insights`. Never the groups `strata` and `prisma-access`, which have all of them.
- `error.rs:211-240` knows by its name whether a call only reads. Add `strata.operations.local_config.download`, the queries of Insights, the reports of ADEM and the reads of ZTNA, or a lost answer says that the service may have acted.

## 3. The tenant file

One new, optional setting (C9):

```toml
region = "americas"
```

- It is no credential and no endpoint. Only `insights` and `ztna` use it, and `scm incidents` later. `--region` replaces it for one command. With neither, the command fails before any request and names the setting.
- `migrate-to-scm-cli` takes it from `strataRegion`, and adds it to a tenant that is registered already, as it does with the scanner's settings. `strataRegion` leaves `NO_PLACE` in `tenant/old.rs`. `strataDefaultFolder` and `strataBearerToken` stay there.
- Existing files stay valid. An older `scm` refuses a file that has the setting.

## 4. What the shared implementation needs

What is there: containers, a required `--rulebase`, finding by name in a container, an export without inherited items, an import that matches in the container, one of several fields, a PUT of the whole item, secrets that have to be given again. Several areas found the same gaps. Build each once, in the order the milestones need them.

| Gap | Needed by | Direction |
|---|---|---|
| The calls of about 80 equal clients | all | Done: `reading_calls!` and `changing_calls!`, and with D3 `rule_calls!`, which adds `--rulebase`, and `move_call!`. All are in `shared/calls.rs`. Each takes the kinds of container, because applications and application filters take no device. The SDK's clients have no trait in common, and ADR 0006 allows this |
| An answer that hides that its list is missing | all | The macro reads every page through one function. **No `total` is an error.** The SDK shows a missing `data` as an empty list, and `without_response_defaults` does not reach these types. A bare list gets its length as the total from the SDK, so `scm` cannot notice that one. The lists of route access and prefix lists come like that (2026-12-26), and their help says it |
| Help and reference with both spellings | both domains | Done with A4: a pass over the finished tree, and a rule in the grammar test. No area is marked. The pass and the reference generator compare the two domains. B4 added how both treat an area with parts of one product |
| An item that the service made | objects, security, network, setup | Done with A7: an item without a container or without an ID. `list` and `get` show it, `export` leaves it out and says how many, and every change refuses it. For items that live in no container, `.only_shows` does the same, as for the firewalls among the folders (B1). The vendor's snippets do too (B2), and what is probably the place of a snippet among the rules, for which `.only_shown_are_no_items` adds a message to `list` and `get` and stops a whole `import` (#287) |
| The container in the error for an item that lives elsewhere | all | Done with A7 |
| An import into another container | all with containers | Done with A8: `import --retarget`. The container, the ID and the version in the file are not used for finding either |
| "Nothing is live before `commit`" | all but ZTNA and the reports | Done with A7: `.done_note`, which `changing_calls!` adds. Its text is once in `shared/calls.rs` |
| One of several objects by its key, such as `protocol.tcp` | services, schedules, lists, sign-in profiles, NAT, PBF, interfaces | Done with C2: `.in_object` names the object that goes with a member of a group. When another member takes its place, the whole object goes, and a message says if that loses more than the field. A key that no member names is refused, unless the service has it, if the object has nothing but the kinds |
| `--add-member` and `--remove-member` (C7) | three kinds of group | Done with C1: `Field::one_by_one`. It reads the item, changes the list and sends it. A member that is there already, or is not, is a message and no failure |
| A flag for a list of objects that only have a `name` | addresses of interfaces, gateways of a tunnel | An option of `Field::texts` that writes `[{name: …}]` |
| The rulebase as a thing that the code knows | five kinds of rule and NAT | Done with D3: `.rulebase`. Like the container: in messages, questions and the dry run; in each item of an export, and compared by `import`; and before a change by ID, the ID is looked for in the list of that rulebase |
| An action with a second item | `move` of rules and of `auth-settings` | Done with D3: `.names_another`, an option of an action: this flag names another item of the same resource. The shared code finds it in the same container and rulebase before a dry run ends |
| What an import did to the order | rules | Done with D3: `.order_note`, a note of the resource after the report, also in the dry run (C5), and after `create` |
| Items that the SDK cannot read | decryption rules, perhaps others | Read once more without the SDK's types, as the gateway does. Only where a real item needs it |
| `--folder` and `--device` more than once (done: `flags::folders`, `flags::devices`) | `commit`, the questions to firewalls | Two more definitions in `flags.rs`, with the same names. The checker allows them for the commands in a list. This is issue 8 of [setup-and-operations](areas/setup-and-operations.md), which needs nothing else |
| A job of the configuration (done: `Follower::follow` in `shared/jobs.rs`) | `commit`, `jobs wait`, `workflows deploy` | One function on top of `wait::until_done`. It takes the entry with the right ID, wants `FIN` and `OK`, and then waits for the jobs below within the same limit. One that failed, one that still runs and a list that cannot be read are three different errors |
| `import` that a workflow can call (done: `resource/bundle.rs`) | `workflows deploy` | `import` in parts: read and check a file, look, change, give the rows of the report |
| A region from the tenant | Insights, ZTNA | `.region` with a default from the registered tenant |
| A new item whose answer has no ID, and a deletion that leaves no mark | ZTNA | Done with H1: `.finds_new_by_name` compares the list before and after the request, and `.deletion_only_requested` has a message that says only that |
| A window in whole seconds | alerts, ADEM | Beside `flags::in_utc` |
| A question before a change that takes something away | locations of mobile users (C10) | Done: `.asks_if`, which asks only if a function finds a reason |
| A list that can be cut and has no total | alerts | Ask for one more than the limit. If the most that the service gives comes back, `--all` is an error |

Section 7 of each area file has the evidence. Before adding an option, check that a second resource needs it. If not, keep it in the domain.

**Never use** `fetch`, `list_all`, `commit_and_wait` or `wait_for_job` of the SDK. The first returns another item if none fits, the second can stop early, the third loses the ID of the job, and the last looks at the first entry whatever its ID is.

## 5. Size and time

Measured with 64 real clients, without the symbols, on Linux with glibc ([foundation-changes](areas/foundation-changes.md), section 6):

- The program grows from 57 to 78 MB, and with `opt-level = "s"` from 45 to 59 MB. About 60% of the growth is code that reads the SDK's types, so shorter descriptions save nothing. The second domain costs no size.
- `scm --help` takes 9 ms instead of 2 in a release, and 243 ms instead of 115 in a debug build. Every test that starts `scm` paid the second one. That was measured while a debug build checked the descriptions of both domains. It now checks shared ones only for `firewalls` (`Area::checked_elsewhere`). Since then, tests start a program built with `opt-level = 1`, where it takes about 75 ms of CPU instead of 230.
- So tests of many commands, such as those of old wordings, build the tree once inside one process, and only a few start the program.
- Not measured: the whole test suite and the CI jobs.

## 6. Old wordings

[old-commands.txt](old-commands.txt) has the 716 commands: 715 under `strata` in 114 groups, and `workflows strata-deploy`. [old-flags.txt](old-flags.txt) has their 6401 flags, for the 690 commands that had any of their own. Both were written by a script from the names in the generated reference of prisma-airs-cli 9.10.0, with descriptions of ours.

- **A rule and a short table** instead of an entry for each. A row has the old group, its other names, the new resource and the domains that have it. One list turns the verbs. What does not fit, such as `ztna connectors pcaps`, `insights alerts timeline` or `operations device job-status`, has a row of its own.
- The table has every group from the start (A9), and an error that names a form that is still to come says so.
- Two tests hold the lists against the real command tree: each command has a working new form or is an exception with its reason in DESIGN and on the migration page, and each flag is one of the new command, or in the table of common flags on that page, or in `old_wordings/lost_flags.txt` with the new flag, and named on the page.
- `find` in `old_wordings.rs` takes the first entry that fits, from the words before the first flag of the command.

## 7. What every pull request touches

The command tree, `old_wordings.rs`, `tests/grammar/registry.rs`, the SDK features in `crates/scm-cli/Cargo.toml`, DESIGN, a page in `docs-site/` with its place in `sidebars.js`, the generated reference, and the skill, which has at most 100 lines.

- **An action has one meaning in the whole tree,** and no area or resource can have its name. So the seven questions to firewalls are registered by their paths, as tasks: an action `rules` would forbid `security rules`. Search all area files for a name before registering it.
- **New actions:** `move`, `associate`, `disassociate`, `download`, `stop`, `enable`, and those of ZTNA in section 3 of [sase](areas/sase.md). `commit`, `wait`, `start`, `reset`, `show-stats` and `trend` are registered already.
- **New singletons,** once for each domain: `bgp-routing`, `shared-infrastructure-settings`, `global-settings`, `locations` and `enablement` of the mobile agent, `license` and `onboarding` of ZTNA, and the 13 reports of ADEM.
- **A field cannot have the name of a common flag.** So there are `--location-region`, `--auth-timeout`, `--server-timeout` for RADIUS and TACACS+, `--move-to` for the folder of a device, and `--in-folder` for the filter of alerts. A debug build refuses most such names, but not `--timeout` and `--wait-timeout`: they are missing in `resource/command.rs:14-43`, and only the grammar test finds them (`tests/grammar/checker.rs:629-630`).

## 8. Testing

- Every test talks to a `Fixture` on `127.0.0.1` through the harness.
- Tests of shared configuration are in `crates/scm-cli/tests/shared`, with a file for each resource. They run under `firewalls`. One test for each area shows that `sase` sends the same request.
- For each resource: one `list`, one change, each secret, each filter. For each group of forms: a change from one to another. The shared implementation has its own tests.
- One test walks all shared resources and holds what they have in common: the container flags, `--rulebase` only where the API has one, `export` together with `import`.
- For `commit`: a lost answer, an interruption while it waits, a job that ends without `OK`, a job below it that failed, one that still runs when the parent has ended, one that still runs at the limit, a list of jobs that cannot be read, an answer without the ID, and that nothing is sent without a folder.
- For rules: a rule in the other rulebase, by name and by ID; `move` beside a rule that does not exist; an import that would need another order.
- Live checks only under C12, reads first, with the lists in section 10 of the area files. Never put real tenant data in a fixture, a test, an issue or a commit.
