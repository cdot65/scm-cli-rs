# PRD: the `airs` domain

Release step 2 in [DESIGN section 9](../DESIGN.md). Written 2026-12-22. The maintainer has decided D1 to D10 in section 7. Everything else is a default that holds unless the maintainer objects.

Read with [ARCHITECTURE.md](ARCHITECTURE.md) (what changes in the code) and [areas/](areas/) (the facts for each area).

## 1. Problem

People who run Prisma AIRS use prisma-airs-cli. Its AIRS commands grew one product at a time, so the same task is spelled differently in each. `scm` has one grammar, safe secret handling and one implementation for everyday commands, but when this work began, its `airs` domain was only a placeholder.

## 2. Goal

Everything prisma-airs-cli 9.10.0 does for AIRS can be done with `scm airs …`, in the common grammar, except what section 5 leaves out.

It is done when:

- every line of [old-commands.txt](old-commands.txt), except `runtime dlp`, `scopes` and `workflows strata-deploy`, has a working new form or a recorded reason for being dropped;
- each old wording exits 2 and names its new form, or says why there is none;
- the grammar test passes with no exception to its rules;
- no secret listed in the area files can reach output, a trace or an error, and a test proves it for each;
- `airs <area> …` does the same as `scm airs <area> …`;
- the docs site, the skill and DESIGN describe what works, and nothing that does not.

## 3. Users

- **AIRS administrator:** manages profiles, topics, API keys, workspaces, gateway configuration and security groups. Wants files under version control, `--dry-run`, and no surprises.
- **AI developer or pipeline:** scans prompts and models, runs red team scans, reads the verdict from JSON and the exit code.
- **Security analyst:** reads sessions, scan results, violations and telemetry.
- **An agent** using the `scm-cli` skill: needs predictable commands, JSON, and errors that say what to do next.

## 4. Scope

| Area | What it covers | Reference |
|---|---|---|
| `airs workspaces` | Workspaces through the Workspace Service | [gateway-usage-and-workspaces](areas/gateway-usage-and-workspaces.md) |
| `airs runtime` | Profiles, topics, API keys, customer apps, deployment profiles, exception patterns, applications, sessions, and scanning | [runtime](areas/runtime.md) |
| `airs redteam` | Targets, adapters, channels, prompt sets, prompts, properties, scans, instances, devices, EULA | [redteam](areas/redteam.md) |
| `airs supplychain` | Models, their scans with labels, security groups and rules; skills, their scans, supply chain groups and overrides; and the scans, vulnerabilities, rules and statistics of AgentGuard (experimental API) | [model-security-and-supplychain](areas/model-security-and-supplychain.md) |
| `airs gateway` | Gateway configuration, API keys, telemetry, inference | [gateway-resources](areas/gateway-resources.md), [gateway-usage-and-workspaces](areas/gateway-usage-and-workspaces.md) |
| `workflows` | `workspace-bootstrap`, `gateway-provider-onboard` | [gateway-usage-and-workspaces](areas/gateway-usage-and-workspaces.md) |
| `tenant`, `workflows migrate-to-scm-cli` | Scanner and inference credentials | [foundation-changes](areas/foundation-changes.md) |

Two resources without an old command are included, because parity is of little use without them: gateway `secret-references` and `mcp-servers`.

## 5. Out of scope

- `airs runtime dlp`: becomes `scm dlp` in release step 4.
- The optional, self-hosted MCP service and its 27 commands (`airs mcp`, and `runtime history`, `jobs`, `schedules`, `receipts`, `sync`). D1.
- The four HTML reports of a whole environment (`report` in runtime, gateway and supplychain, and `redteam report` without a job). The commands for the data behind them are in scope. D4.
- Named scanners (`--scanner`, `[scanners]` tables). D3.
- Windows in hours of the old dashboard, session and scan log commands. The shortest window is `--days 1`.
- Managing tenants in the cloud. D7.
- Audio, realtime, images, files and batches of the gateway, which the old CLI never had.
- Publishing packages, cutting a release and making the repository public. The maintainer does these.

## 6. Requirements

DESIGN sections 3, 6 and 7 apply to every command. On top of them:

1. **Never lose data silently.** Where nobody knows whether an API keeps a field that is left out, read the item and send everything. The area files say where this is unknown.
2. **Never show a partial list as the whole.** A count that does not add up is an error. Telemetry groups are the one exception: they warn. If a service gives no count at all, say that the list may not be complete.
3. **Say what a delete does.** Some only archive, bring back an earlier revision, or take other things with them. The question and the dry run say so.
4. **Say what a request costs.** Model and red team scans use quota. Help says so.
5. **An unclear scan is a failure.** A completed scan exits 0 with its verdict in the output, blocked or not. One that failed or has no clear verdict exits 1, with nothing on standard output. `--fail-on-block` makes a blocked one exit 1 too, with its verdict. `topics eval` scans many prompts, so it prints its report all the same, counts an unclear one as neither right nor wrong, and exits 1. A look-up or a search of earlier scans shows an unclear one as `unclear`, never as allowed.
6. **A lost answer is not a failure.** Scans and inference are not sent again. The error says that the outcome is unknown.
7. **Keep credentials apart.** The scanner never receives the OAuth or inference secret, and the same for each other pair.

## 7. Decisions

### Decided by the maintainer

| # | Decision |
|---|---|
| D1 | The MCP service's 27 commands are out. The MCP server will probably move to a project of its own, and integrations with a CLI are discussed there. |
| D2 | A registered tenant gets optional settings: the scanner's API key and token, for ad hoc runtime security scans, and the gateway inference key, for testing the AI Gateway end to end. `scm` also writes them into the tenant's file as commented-out lines with a placeholder ([ADR 0007](../adr/0007-a-registered-tenant-can-hold-more-credentials.md)). |
| D3 | One runtime scanner and one inference key for each registered tenant. No named scanners, decided for good on 2026-12-23. |
| D4 | The four HTML reports of a whole environment are out. Another approach will be found, possibly through the MCP server. |
| D5 | The maintainer's tenant is a dev tenant. Ask each time before running anything against it, with the exact commands. |
| D6 | Merge each `airs` pull request once it is reviewed and CI is green. |
| D7 | `scm` does not manage tenants in the cloud: it never creates, updates or deletes one. `scm tenancy` is removed (#34). `scm tenant` is the only tenant command, and its `switch` is now `use` (#35). |
| D8 | The flag for rules is `--rulebase pre\|post`, not `--position` (#35). |
| D9 | `rm` also stands for `remove`, as in `scm tenant rm` (#35). |
| D10 | Each SDK gap has an issue in scm-sdk-rs (section 9). Do not change that repository. |

### Defaults

D1 to D10 always mean the table above. An area file numbers its own decisions; cite those with the file name.

Section 8 of each area file lists its product decisions with a recommended answer. Follow the recommendation. Raise one with the maintainer only if the work shows it to be wrong. Where an area file and this list differ, this list holds:

- `scm doctor` keeps its five checks and two hosts. It does not check the scanner or inference.
- `--workspace` takes a name or an ID, resolved in one shared place.
- A flag that names a parent item is called after it, such as `--group` or `--prompt-set`, and takes a name or an ID. If the parent has no usable name, it ends in `-id` and takes only an ID, such as `--scan-id`.
- No HTML report of a whole environment is built (D4). `redteam scans report <scan>` shows one scan as data. It is not one of them, and belongs to milestone D.
- Waiting for a job and one-time secrets with several values are each built once, by the first issue that needs them. So are the flags for a time window: `--start` and `--end` (RFC 3339) and `--days`. A command offers only those that its API can do. `--days` has no shared default. `runtime.md` says how to define them without clashing with list filters.

## 8. Order of work

Each milestone leaves `main` releasable. Create Forgejo issues for one milestone at a time, because what is learned changes the next. The area files split each area into pull requests.

| Milestone | Contents | Needs |
|---|---|---|
| **A. Groundwork** | See below | |
| **B. Runtime management** | See below | A |
| **C. Scanning** | See below | B |
| **D. Red team** | See below, then `redteam.md` issues 2 to 13. Settle the host after issue 1 (section 9) | A |
| **E. Model security and supply chain** | See below, and `model-security-and-supplychain.md` issues 1 to 13. Of 1 and 2, build only what milestone A did not: filters with several values, a delete that is only requested, and `--secret-output` for a command without an item | A |
| **F. Gateway** | See below; `gateway-resources.md` issues 1 to 15, telemetry, then inference | A; inference needs C |
| **G. Workflows** | `workspace-bootstrap` (can come right after A), `gateway-provider-onboard` | F |
| **H. Parity** | A last check against `old-commands.txt`, the new parts of prisma-airs-cli 9.10.0, live checks | all |

D, E and F do not depend on each other. If the maintainer needs one sooner, change the order.

### Milestone A

The issues of the Forgejo milestone, in order:

1. **#33: record the decisions** in these documents.
2. **#34: remove `scm tenancy`,** and give old wordings that were dropped an error with the reason.
3. **#35: small changes to shipped commands:** `tenant use`, `rm` for `remove`, `--rulebase`, and migration of an old tenant file that has an `[mcp]` table. Such a file blocked the whole migration.
4. **#36: the `airs` command tree,** with "not available yet" for each area, and hand-written commands inside an `Area`.
5. **#37: the service's own next offset.** In the AIRS management API, `next_offset: 0` means the end. Correct the `customer_apps` sketch, which gets this wrong.
6. **#38: `airs workspaces`,** the first real area.
7. **#39: `--workspace` by name or ID,** and `airs gateway workspaces` (read only).
8. **#40: parent items:** the shared parent flag, lists that belong to one item, and a way to switch off `get`, `export` and `import` for a resource.

Build #39 and #40 with a real command that uses them, or with `resource-probe`, not on speculation.

### Milestone B

The issues of the Forgejo milestone, in order. Each names those that it needs.

1. **#49: start `airs runtime`** with its client, `deployment-profiles` and `exception-patterns`.
2. **#50: `customer-apps`,** and who made a change.
3. **#51: `api-keys`.**
4. **#52: `topics`.**
5. **#53: `profiles`,** with an ID that changes with every update.
6. **#54: `profiles revisions` and `prune`.**
7. **#55: `topics apply` and `revert`,** which put a topic in a profile and take it out.
8. **#56: `applications`,** `customer-apps consumption` and the flag `--days`.
9. **#57: `sessions`.**
10. **#58: `--workspace`** for those that belong to a workspace, after a live check under D5. Done: the check was on 2026-12-22, and [runtime](areas/runtime.md) has what it showed.

### Milestone C

The issues of the Forgejo milestone, in order. [foundation-changes](areas/foundation-changes.md) has the details of the first three, and [runtime](areas/runtime.md) those of the rest.

1. **#68: the scanner and inference settings** of a registered tenant, in its file and in `scm tenant`.
2. **#69: migration copies them,** and fills them in for tenants that are already registered.
3. **#70: `scan`,** with the scanner's client.
4. **#71: `scan-results` and `scan-reports`,** looked up by ID.
5. **#72: `topics eval`.**
6. **#73: `scan-batches`,** with `start` and `resume`, and waiting for a job of a service.
7. **#74: `scan-results search`.**

### Milestone D

The issues of the Forgejo milestone, in order. All of them are built. `--workspace` came later, with #365 ([redteam](areas/redteam.md), section 1).

1. **#82: start `airs redteam`** with its client for the three planes, `channels`, `categories` and `languages`. The live check of the host (section 9) is done.
2. **#107: `prompt-sets`,** with `archive`, `unarchive`, `template` and `upload`.
3. **#108: `prompts` and `properties`.**
4. **#109: `targets`, reading.**
5. **#110: `targets`, writing.**
6. **#111: `targets probe` and `validate-auth`.**
7. **#112: `adapters`.**
8. **#113: `scans`, reading and stopping.**
9. **#114: `scan` and `scans wait`.**
10. **#115: `instances`, `devices`, registry credentials and the EULA.**
11. **#116: check the area for parity.** One test types every old command with its flags. [redteam](areas/redteam.md) section 10 has the live checks that are left.

### Milestone E

The issues of the Forgejo milestone, in order. All of them are built. [model-security-and-supplychain](areas/model-security-and-supplychain.md) has the details.

1. **#84: start `airs model-security`** with its client for both planes, `rules` and `groups`, a filter with several values and a delete that is only requested.
2. **#85: `rule-instances`.**
3. **#86: `scans`,** with their evaluations, violations and files.
4. **#87: the labels of scans.**
5. **#88: `models`,** `model-versions` and `model-version-files`.
6. **#89: `supply-chain-groups`,** with their members and rule instances.
7. **#90: `artifacts` and `artifact-overrides`.**
8. **#91: `artifact-scans`.**
9. **#92: `pypi-auth`.**
10. **#93: `install`.**
11. **#94: AgentGuard in `supplychain`:** scans, vulnerabilities, rules and statistics. Read only. Since #191 their names start with `agentguard-`.

### Milestone F

The issues of the Forgejo milestone, in order. All of them are built. [gateway-resources](areas/gateway-resources.md) has the details, and [gateway-usage-and-workspaces](areas/gateway-usage-and-workspaces.md) those of telemetry and inference.

1. **#124: start `airs gateway`** with its client for both planes, `egress-allowlist`, writes that answer with a receipt, and bodies that need the ID of the tenant.
2. **#125: `ai-providers` and `integrations`.** Done. What a change does with a key or a secret that it leaves out still needs a live check.
3. **#126: the models and workspaces of `integrations`.** Done. Since #189, that includes an integration whose global access nobody has set yet. A change that leaves it out leaves it unset, as a live check showed.
4. **#127: `providers`.** Done. Whether a change keeps the credentials still needs a live check, and long lists need pages in the SDK.
5. **#128: `configs`.** Done. What a change does with what it leaves out, and what makes a version, still needs a live check.
6. **#129: `guardrail-checks` and `guardrails`.** Done. A real tenant leaves out what nobody set (#187). What a change does with what it leaves out still needs a live check. It is not known whether the service takes `sequential` of the actions back. The SDK cannot read a list without a total.
7. **#130: `admin-guardrails`.** Done. Only the list was tried with a real tenant. An MCP server is named only by its ID here, because the guardrail does not say in which workspace to look.
8. **#131: `service-api-keys` and `user-api-keys`.** Done. Whether the calls work without a workspace, and what a change does with what it leaves out, still needs a live check.
9. **#132: `mcp-integrations`.** Done. What a change does with what it leaves out still needs a live check. The SDK cannot read capabilities without a total, more than 100 of them, or the metadata of a server that was never reached.
10. **#133: `mcp-servers`.** Done. Only reading was tried with a real tenant.
11. **#134: `deployments`.** Done. Only reading and dry runs were tried with a real tenant: whether a change keeps what it leaves out, how workspaces are taken away, and whether old credentials stop at once still need a live check.
12. **#135: `organisation`, `auth-settings` and `plugins`.** Done. Nothing of it was tried with a real tenant, and the vendor documents none of it: what each answer looks like, and whether a change keeps what it leaves out, still need a live check.
13. **#136: `audit-logs list`.** Done. Read from a real tenant, which showed that the list comes in pages of 50 that the SDK cannot ask for. `scm` asks for them itself.
14. **#137: `secret-references`.** Done. A change is refused if it could lose the sign-in or the workspaces, because it is not known what the service does with what is left out. That needs a live check.
15. **#138: `usage-limits` and `rate-limits`.** Done. Nothing of it was tried with a real tenant: the unit of a cost, whether a change keeps what it leaves out, and whether whoever has used up a limit can go on after it is raised, still need a live check.
16. **#139: `telemetry`** with its charts. Done.
17. **#140: the logs and groups of telemetry.** Done.
18. **#141: `inference`.** Done.
19. **#142: `--stream` for `inference`.** Done.
20. **#143: check the area for parity.** Done. One test types every old command with its flags, and compares the errors with the migration page. `providers update --reset-usage` has no new form. The first changes with a real tenant came after this, with #187.

### Milestone G

Both workflows are built. Only dry runs were tried with a real tenant. [gateway-usage-and-workspaces](areas/gateway-usage-and-workspaces.md) has the details.

1. **#178: `workflows workspace-bootstrap`:** a workspace, its scope, the binding and the roles in one go. If it stops, it prints the commands that finish the rest.
2. **#179: `workflows gateway-provider-onboard`:** the egress allowlist, an integration, its models and its workspaces in one go.

### Milestone H

1. **#184: check every old command.** Done. One test types each command of [old-commands.txt](old-commands.txt) and each flag of [old-flags.txt](old-flags.txt), under both names, and compares the errors with the migration page. Everything has a working new form or an error with the reason. `runtime dlp` and `workflows strata-deploy` name a form that is not available yet. DESIGN section 5 lists the few flags that mean something else now and cannot be an error.
2. **Named scanners (D3):** left out for good.
3. **Live checks (D5):** the first changes on a real tenant were made on 2026-12-23: integrations, configs, guardrails, API keys and topics. Most worked. **#187** has the faults. With the fixes of #187 and #189, integrations, their workspaces, providers, guardrails and API keys were created, changed and deleted there on 2026-12-24 without an error. On the same day, `runtime scan`, `scan-batches start` and `supplychain scan` were tried there and did what DESIGN says, and an API key was created together with its customer app and deleted with it (#197). Requests to models and AgentGuard are tried by the maintainer.
4. **#188: the scanning of AI skills is in `airs supplychain`.** Done, with `scan`, which uploads an archive and waits for the outcome, and `--workspace`. The issues #89, #90 and #91 above have the names from before.
5. **#189: integrations without global access.** Done, with scm-sdk 0.12.0.
6. **#191: the commands of AgentGuard say so in their names.** Done. The issues above have the names from before.
7. **prisma-airs-cli 9.10.0:** compared, and nothing was missing. Its one new flag, `redteam registry-credentials --secret-output`, was in `scm` already. `scm` stops at the first Ctrl-C while it waits for piped input, which 9.10.0 fixes there.
8. **#197: scm-sdk 0.13.0,** with which a `responses` answer goes on at an event that nobody knows, and what the live scans showed. Done.
9. **#322: what was `airs model-security` is in `airs supplychain` too.** Done. The issues #84 to #93 above have the names from before.

## 9. Risks

| Risk | What to do |
|---|---|
| The API behaves differently from what the SDK and vendor files say. The area files were written by reading only. | Each area file lists its unknowns. Take the safe reading, say so in DESIGN, and settle it with a live check under D5. |
| The `apps` host may not serve red team or model security for everything. | Settled for reading: a live check (one development tenant, read only, on 2026-12-22) got an answer from `apps` for all lists that `scm` had. On 2026-12-24, `supplychain scan` worked there too. Nothing else that changes or starts something was tried on these two. |
| The SDK could not read what AgentGuard sends: `null` where it wants text. | Fixed in scm-sdk 0.11.0 for the two fields that are known (#164), so the SDK no longer blocked #94. Another null still fails the whole list, and the error then names the field and says that nothing is shown. Nobody has seen a real answer yet: on 2026-12-23 one tenant refused its service account with HTTP 403. |
| The scanner may leave `timeout`, `error` and `errors` out of finished results, as an example of the vendor does. Then every result of `scan-results` and `scan-batches` is `unclear`. | Not seen: on 2026-12-24, both finished results of a batch had all three. A result without one stays `unclear`, and DESIGN section 6 says why. |
| The shared implementation grows an option for each odd API. | Two resources need it, or it stays in the domain's own code. |
| A new secret field is missed. | Declare each one from section 4 of its area file, and test each. The guess from the name misses `auth_code` and signed URLs. |

The SDK gaps found so far, with their issues in cdot.io/scm-sdk-rs:

- #13: scope updates drop fields that the SDK does not know.
- #14: no paging for gateway providers, guardrails, API keys and MCP capabilities.
- #15: access policies refuse OAuth.

Fixed in 0.11.0, which `scm` has since #164: #12 (the AgentGuard `null`), #16 (scan results without their flags or without a result), #17 (a field that is sent twice in a scan answer) and #18 (the latest topics by ID).

Fixed in 0.12.0, which `scm` has since #189: #22 (the workspaces of an integration whose global access is null or missing).

Fixed in 0.13.0, which `scm` has since #197: #23 (an unknown event broke off a `responses` stream) and #30 (guardrails without `async`, `sequential`, `deny` or `is_enabled`).
