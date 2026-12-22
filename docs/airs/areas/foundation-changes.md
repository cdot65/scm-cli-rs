# Cross-cutting work for the `airs` domain

Reference for the PRD. This is the shared work that the `airs` areas (runtime, gateway, redteam, model-security, supplychain, workspaces) depend on.

Read at: scm-cli-rs `f2ef278`, scm-sdk-rs `c51390b` (0.10.0), prisma-airs-cli `c426e5e`. This is a reading of code and docs. Nothing was built, run or tried against a live service.

Path shorthand: `sdk:` = `scm-sdk-rs/crates/scm-sdk/src/`, `scm:` = `scm-cli-rs/crates/scm-cli/src/`, `old:` = `prisma-airs-cli/`. "Old" means prisma-airs-cli 9.x. Clean room: read `old:` for facts, never copy from it.

## 1. Summary

- **The MCP service is not a Palo Alto Networks API and the SDK does not cover it.** Recommendation: leave its 27 commands out of 1.0. This needs the maintainer's yes, because DESIGN section 9 promises everything 9.x does.
- **Two sets of credentials are missing** from registered tenants: for the scanner and for AI Gateway inference. Neither uses OAuth.
- **`connection.rs` can only make OAuth clients.** That is enough for every AIRS management API, but not for scanning or inference.
- **The shared resource implementation already has `--workspace`, `--region`, offsets, page numbers and cursors.** The main gaps are workspace names, `next_offset`, hand-written commands inside an area, and paged lists that belong to one item.
- **Two defects to fix early:**
  1. An old tenant file with an `[mcp]` table blocks the whole migration (section 5).
  2. The `customer-apps` sketch treats `next_offset: 0` as "more follows". The old CLI found that 0 means the end (section 5).

### SDK clients, hosts and authentication

Everything is behind a feature flag. scm-cli turns default features off, and turns a feature on only with its first use.

| Feature | Client | scm endpoint and path | Authentication | Tenant header |
|---|---|---|---|---|
| `scan` | `Scanner` (`sdk:airs/scan/scanner.rs:81-84`) | **new `scanner`**, no added path | Scan: API key and/or API token | none |
| `management` (also pulls `dlp`) | `ManagementClient` (`sdk:airs/management/mod.rs:188-195`) | `apps` `/aisec` | OAuth | dashboard only |
| `gateway` (also pulls `iam`) | `AIGatewayClient` (`sdk:airs/gateway/mod.rs:162-180`) | `apps` `/ai_gw/v2`, `/ai_gw/admin/v2`, `/iam/v1` | OAuth | yes (`sdk:airs/gateway/common.rs:175-178`) |
| `gateway` | `RuntimeClient` (`sdk:airs/gateway/runtime.rs:46-47`) | **new `inference`** | inference key only | none |
| `gateway` | `WorkspaceServiceClient` (`sdk:airs/gateway/workspace_service.rs:51-58`) | `sase` `/airs/workspace/v1` | OAuth | no |
| `gateway` | `AIGatewayModelPricingClient` (`sdk:airs/gateway/model_pricing.rs:29-30`) | chosen by the caller | must have none | none |
| `red-team` | `RedTeamClient` (`sdk:airs/red_team/facade.rs:44-58`) | `apps` `/ai-red-teaming/data-plane`, `/ai-red-teaming/mgmt-plane`, `/ai-red-teaming/data-plane/network-broker` | OAuth | no |
| `model-security` | `ModelSecurityClient` (`sdk:airs/model_security/client.rs:30-36`) | `apps` `/aims/data`, `/aims/mgmt` | OAuth | no |
| `agentguard` (supply chain) | `AgentGuardClient` (`sdk:airs/agentguard/client.rs:30-37`) | `apps` `/aiag/data`, `/aiag/mgmt` | OAuth | yes |

The default hosts are in `sdk:constants.rs:623-638` and `:144-145`.

## 2. Resources

This work adds no API resource. `scm tenant` stays hand-written and gets new settings.

### The tenant file

Proposed new parts, all optional:

```toml
[scanner]
api_key = "..."      # either or both
api_token = "..."

[inference]
api_key = "..."

[endpoints]
scanner = "https://..."     # default: the US host
inference = "https://..."   # no default
```

| Old setting (`old:crates/airs-runtime-core/src/tenant/config.rs:13-47`) | New place |
|---|---|
| `airsApiKey` | `[scanner] api_key` |
| `airsApiToken` | `[scanner] api_token` |
| `airsApiEndpoint` | `[endpoints] scanner` |
| `gatewayInferenceApiKey` | `[inference] api_key` |
| `gatewayInferenceEndpoint` | `[endpoints] inference` |
| `gatewayInferenceModel`, `gatewayEmbeddingModel` | none; `--model` is typed |
| `airsNumRetries`, `scanConcurrency`, `defaultOutput` | none; dropped |
| `[scanners.<name>]` | none for now (decision 2) |
| `[mcp]` | none (decision 1) |

Facts to design around:

- `scm:tenant/file.rs` refuses unknown settings. Existing files stay valid because the new settings are optional. But **an older scm refuses a file that uses them**, so say this in the release notes.
- `Service` in `scm:tenant/mod.rs:73-112` gives every endpoint a default (`default_url -> &'static str`). `inference` has none, so that must become optional, or inference must be kept apart from `Service`.
- Old inference endpoints normally end in `/v1`. Endpoint settings already accept a path: the check at `scm:tenant/mod.rs:233-236` refuses only user info, a query and a fragment.
- The SDK lists regional scanner hosts for the US (the default), Germany, India and Singapore (`sdk:airs/scan/scanner.rs:25-35`). A scan region is only an endpoint. Do not add `--region`.
- `client_id` and `client_secret` stay required, so a tenant for scanning only cannot be registered (decision 4).

## 3. Commands and flags

### `scm tenant`

| Command | Change |
|---|---|
| `add`, `update` | `--scanner-api-key-stdin`, `-file`, `-prompt`; the same three for `--scanner-api-token` and `--inference-api-key`; `--scanner-endpoint`, `--inference-endpoint` |
| `add` | Never asks for the optional secrets by itself |
| `update --reset` | Also resets the two endpoints and removes each new secret. Today it handles endpoints only |
| `get`, `list` | Shows each new secret as `[redacted]` or "not set", never its value |

Only one `*-stdin` flag can be used in a run, because there is one standard input. Make that a usage error.

A command that needs a missing setting should fail before any request, and name the exact `tenant update` flag.

### `workflows migrate-to-scm-cli`

- Copy the five flat scanner and inference settings. A bad value refuses that tenant, as other bad values do now.
- Keep listing everything that has no place in `not_copied`, and add `mcp`.
- Fill in tenants that are already registered (below).

**Tenants migrated before this change** keep working, but have no scanner or inference settings. Running the workflow again skips them. `--force` replaces the whole tenant and loses later edits. Recommended: a new action, for example `fill`, that:

- adds only settings that are missing, and never overwrites one;
- acts only if the TSG ID is the same;
- appears in `--dry-run` like the other actions;
- leaves a tenant without missing settings as `skip`.

If the user has deleted the old folder, `scm tenant update` is the way.

### `scm doctor`

No change. DESIGN says it always has five checks and contacts only `token` and `sase` (decision 8).

### `connection.rs`

Today (`scm:connection.rs`): `Connection::new` always prepares the OAuth sign-in and checks the token endpoint for a proxy. `client(service)` always uses OAuth, a 60-second operation limit, and a policy that allows only that endpoint's origin. `under(client, path)` adds a path.

It needs:

1. **A scanner client and an inference client**, each with its own authentication. They must get the same proxy check, guarded transport, session and one-origin policy.
2. **A sign-in that is made only when needed.** Otherwise a problem with the token endpoint blocks a scan that does not use it.
3. **No mixing of credentials.** Test that the scanner host never receives the OAuth or inference secret, and the same for the other pairs. The SDK also refuses the wrong kind.
4. **A way to raise limits for one client.** SDK defaults: 8 MiB responses, 2 retries, 30 seconds for a stream to start or be idle. The old CLI needed 32 MiB for supply chain (`old:crates/airs-runtime-core/src/clients.rs:1093`).
5. **A time limit per command** for inference and for waiting on scans; pass `RequestOptions` for this.

Traps:

- Build all three `AIGatewayClient` endpoints from the **`apps`** client with `under`. An IAM endpoint on `sase` is another origin and fails with a Destination error.
- The Workspace Service is on `sase`, unlike the rest of the gateway feature.
- Connection cannot make the credential-free client that model pricing requires. The gateway area must say whether it is needed.
- `scm:transport.rs:15` already hides `authorization`, `x-pan-token` and `x-portkey-api-key`. No change is needed.

## 4. Secrets

| Secret | In the new tenant file | Sent as | If left out of `tenant update` |
|---|---|---|---|
| Scanner API key | `/scanner/api_key` | `x-pan-token`, and signs the body (`x-payload-hash`) | kept |
| Scanner API token | `/scanner/api_token` | `Authorization: Bearer` | kept |
| Inference key | `/inference/api_key` | `x-portkey-api-key` | kept |

- All are input only, stored in the tenant file (as `client_secret` is), and never printed.
- With both scanner secrets set, the SDK sends both headers. Which one the service prefers is UNKNOWN. Only the key signs the body (`sdk:auth.rs`, `prepare`, about 764-790).
- Limits: the SDK has 2048 for the scanner key and token (`sdk:constants.rs:650`, `:662`) and allows only visible ASCII in header secrets (`sdk:auth.rs:859-868`). Check these when the secret is entered, not at the first request.
- Every new secret must be registered for hiding before the first message, also in the migration. Extend the existing migration test that checks this.
- Secrets inside API answers belong to the area documents.

## 5. Quirks that lose data or mislead

1. **`[mcp]` blocks migration.** `mcp` is not in `NO_PLACE` (`scm:tenant/old.rs:32-47`), so `convert` (from `:331`) refuses the tenant as having an unknown setting. Migration is all-or-nothing, so one such tenant stops all of them. `tests/migrate.rs:482-524` covers `scanners` but not `mcp`.
2. **`next_offset: 0` means the end.**
   - Evidence: the old CLI (`old:src/commands/profiles.rs:40`, `old:src/runtime/list.rs:98`) and the SDK's own paging (`sdk:airs/management/mod.rs:323-335`).
   - The `customer_apps` sketch maps any present value to `More::Yes`. With 0 on the last page, scm asks for one more page. If that is empty, `page.rs:195` reports an error, so `--all` fails.
   - The sketch test only leaves the field out, so it does not notice. Do not copy the sketch as it is.
3. **A missing list looks like an empty one.** The same sketch uses `unwrap_or_default()` on `customer_apps`. AGENTS.md wants an error, as in `iam.rs`.
4. **Management always sends a workspace.** Without a choice, the SDK sends `x-workspace-id: workspace_default` (`sdk:airs/management/mod.rs:57-62`). So a list without `--workspace` shows the default workspace, not all of them. Help must say so. The dashboard, deployment profiles, DLP profiles and OAuth management never send it, so do not offer the flag there.
5. **A workspace takes different forms.** The gateway wants a UUID, management an opaque ID (section 7).
6. **A new-style file and an old scm.** See section 2.
7. **Keep the old folder.** Until migration copies the new settings, deleting it loses the scanner and inference keys. The message, `migration.md` and the skill say so now, and must change together.
8. **Scan and inference requests are not repeated** by the SDK by default. A timeout therefore means "outcome unknown", not "failed". The error must say so.

## 6. Old to new commands

### The MCP service: 27 commands

`airs-mcp` is an optional service that a user runs in their own Kubernetes cluster behind an MCP gateway. It keeps an encrypted history of runtime events, collects on a schedule, makes reports, and offers tools to agents. Its server, client and store are crates in the prisma-airs-cli repository. The old docs call it in development, and the 9.0 and 9.1 release notes say they did not build or deploy it (`old:docs-site/docs/commands/runtime.md:357-366`).

Rebuilding the client would need its own browser sign-in, session files, operation receipts and an MCP library with its own HTTP. All of that would go around scm's guarded transport and its one sign-in. The SDK's `gateway` MCP servers and integrations are a different thing and stay in the gateway area.

| Old command | New |
|---|---|
| `runtime history status`, `coverage`, `query`, `reports`, `download`, `import`, `export`, `prune`, `compact`, `backup`, `recover`, `restore` (12) | dropped |
| `runtime jobs list`, `get`, `cancel` (3) | dropped |
| `runtime schedules list`, `set`, `disable` (3) | dropped |
| `runtime receipts upload` (1) | dropped |
| `runtime sync` (1) | dropped |
| `mcp connections list`, `set`, `remove`; `mcp login`, `logout`, `status`, `confirm` (7) | dropped |
| Flags `runtime report --mcp` (and the flags that need it) and `--record-history` on `scan`, `bulk-scan`, `resume-poll` | dropped; the commands themselves belong to the runtime area |

Reason for all: the service is separate, has no public API contract, and prisma-airs-cli remains its client.

### Tenant and doctor

**The old command inventory does not list `tenant` or `doctor`.** They are in `old:docs-site/docs/reference/commands/tenant.md` and `doctor.md`.

| Old | New |
|---|---|
| `tenant list`, `switch`, `path` | same names |
| `tenant create`, `read`, `set`, `unset`, `delete` | `tenant add`, `get`, `update`, `update --reset`, `remove`; all five are in `old_wordings.rs:84-109`. Check that the `unset` entry is still right when `--reset` grows |
| `tenant get <name> <key>` | `tenant get <name>`, which shows all settings. Not caught as an old wording, because the words are the same |
| `tenant scanners list`, `set`, `bind-default`, `remove`, `snapshots`, `restore`, `delete-snapshot`; `--scanner NAME` | not in the first version (decision 2) |
| `doctor` | `doctor` |

### Elsewhere

- `runtime dlp`: later `scm dlp`. `scopes`: already `scm iam`.
- Old `gateway inference --endpoint`: dropped. DESIGN takes endpoints only from the tenant file.

## 7. What the shared implementation cannot do yet

### Works today

| Need | Where | Proof |
|---|---|---|
| `--workspace`, `--region`, optional or required | `scm:resource/mod.rs:355-369` | probe `apps()` and `events()`; sketch `customer_apps()` |
| Offset, page number (from 0 or 1), cursor | `scm:resource/mod.rs:137-203`, `page.rs` | probe; `scm-cli-probe/tests/resource/lists.rs:148-230` |
| "More follows" without a total | `More` in `scm:resource/api.rs:49-56` | sketch; `scm-cli-sdk-tests/tests/sketches.rs:166-199` |
| Repeated pages or cursors, shrinking totals | `page.rs` | errors, never a short list |

No AIRS client needs `--region`.

### How the APIs page

| API | Paging | Helper |
|---|---|---|
| Management | offset, `next_offset`, no total | `list_by_offset`, see gap 2 |
| Red Team, most of Model Security | skip and limit, `total_items` | `list_by_offset` |
| Some Model Security lists | `next_token` (`sdk:airs/model_security/query.rs:362-363`, `:591-592`) | `list_by_cursor` |
| Gateway egress allowlist | `current_page` from 0, `page_size` at most 100 | `list_by_page` |
| Gateway integrations | `current_page`, `page_size` | `list_by_page`; first page number UNKNOWN |
| Workspace Service | offset, limit 1-100, `name`, `exact_name` (`sdk:airs/gateway/workspace_service.rs:15-23`) | `list_by_offset` |
| Scan logs | page number, size **and** a page token (`sdk:airs/management/inventory.rs:62-68`) | none; hand-written |

### Gaps

1. **A workspace by name.**
   - The typed text goes to the SDK as it is. The closure is synchronous and cannot look anything up.
   - Management sends a header with an opaque ID of up to 256 bytes (`sdk:airs/management/mod.rs:102-124`). Red Team sends the same header only when a workspace is chosen (`sdk:airs/red_team/common.rs:45-50`). The gateway sends a query value that must be a UUID, on some routes only (`sdk:airs/gateway/common.rs:20-28`, `:49-119`). Model Security and AgentGuard have no workspace.
   - A lookup needs the `sase` host, but a resource has one host. A bad value gives an SDK validation error that does not name the flag, and `create --dry-run` does not notice it.
2. **The service's own next offset.** `page.rs` continues at offset plus items received, and uses `next_offset` only as yes or no. If the two ever differ, items could be skipped. Add something like `More::Next(u64)`, where 0 and absence both end the list, and an offset that does not advance is an error.
3. **Hand-written commands and placeholders in an `Area`** (`scm:resource/mod.rs:527-583`). `iam.rs` adds one by changing the finished command and matching it early. That gets clumsy for `airs`, which has many, deeper down.
4. **Paged lists that belong to one item**, such as the results of a scan. An action has no `--limit`, `--all` or filters.
5. **A list that requires a filter**, such as a time range. Other commands never see filters, so they cannot find an item by name or export.
6. **Limits and time per resource.** There is no way to choose them; see `connection.rs` above.
7. **Streaming output.** `scm:output.rs` has functions for a list, an item and a status only. Streamed inference needs one more, and it must still hide secrets that are split over two pieces.

## 8. Decisions needed

| # | Question | Recommendation |
|---|---|---|
| 1 | Is the MCP service part of 1.0? | No. Record the exception in DESIGN sections 2 and 9. |
| 2 | Named scanners (`[scanners]`, `--scanner`)? | Not in the first version. Keep reporting them in `not_copied`, and decide again before 1.0. |
| 3 | Scanner key and token, or only one? | Accept both, both optional. A scan needs at least one. |
| 4 | A tenant without OAuth, for scanning only? | Not now. |
| 5 | Should migration fill in registered tenants? | Yes: only missing settings, only with the same TSG ID. |
| 6 | Default models, retries, concurrency, output format? | Drop. Flags cover them. |
| 7 | `--endpoint` for inference? | Drop. Use the tenant file. |
| 8 | Should `doctor` check the scanner and inference? | No. |
| 9 | Does `--workspace` take a name? | Yes, a name or an ID, resolved in one shared place for every area. |

## 9. What to change when an area lands

| Place | Change |
|---|---|
| `scm:cli.rs` | Take `airs` out of `NOT_AVAILABLE_YET`; add its command and a `dispatch` arm. Use placeholders inside `airs` for areas still to come |
| `scm:old_wordings.rs` | `Moved` requires a new form, and a test requires it to start with a domain. Dropped commands need another kind of entry, with a reason. It runs before the command line is parsed (`scm:lib.rs:113`) and matches leading words only, so changed flags or arguments are not caught |
| `scm:workflows.rs` | Replace the placeholders `workspace-bootstrap` and `gateway-provider-onboard`; their names are already registered |
| `tests/grammar/registry.rs` | Register new `actions`, `tasks`, `singletons` and `short_names`. An action name has one meaning for the item in the whole tree, so search the other area files for it first. No area may use the name or short name of a domain |
| `scm:shortcut.rs` | None expected; it reads the tree |
| Tests that use `airs` as "not available yet" | `tests/usage.rs:30`, `:119-120`; `scm-cli-reference/src/main.rs:126`, `:158-162`, `:198`. Move them to a later domain such as `sase` |
| `tests/shortcut.rs:119-135` | Compares `airs X` with `scm airs X`; check it still passes |
| `scm-cli-sdk-tests` | Remove the `customer_apps` sketch when the real one ships, unless it proves something else |
| `crates/scm-cli/Cargo.toml` | Turn on an SDK feature with its first use; `check-test-features.sh` checks this |
| Docs site | New airs page and `sidebars.js`; `index.md`, `concepts.md`, `command-grammar.md`, `migration.md`, `tenants.md` (and `doctor.md` if its text mentions settings). Regenerate the reference with `cargo run --package scm-cli-reference` |
| README, DESIGN 2, 5, 6; GLOSSARY | What works, tenant settings, endpoints; new words if any |
| `skills/scm-cli/SKILL.md` | It has 99 of at most 100 lines, so something must be cut or moved first. Update what works and `not_copied` |

### Stale statements

| Where | Says | Fact |
|---|---|---|
| DESIGN.md:16 | `mcp` under `airs` | depends on decision 1 |
| DESIGN section 6, endpoint table | leaves out supply chain (`apps`) and the Workspace Service (`sase`) | its migration table has both |

For the next session: AGENTS.md forbids an AI co-author trailer on commits. Claude Code adds one by default, so tell it not to.

## 10. Suggested issues, in order

1. **Correct these two statements and record the decisions** (PRD milestone A, issue 1). Needs decision 1.
2. **Migration accepts an `[mcp]` table** and reports it. Small, and useful now.
3. **Scanner and inference settings** in the tenant file and `scm tenant`, with docs.
4. **Migration copies them and fills in registered tenants.** After 3.
5. **`connection.rs`: scanner and inference clients**, late sign-in, limits. After 3. If CI rejects unused code, combine it with the first scan command.
6. **The `airs` skeleton:** inner placeholders, hand-written commands in `Area`, dropped entries in `old_wordings.rs`, and moved tests. This one unblocks every area.
7. **The next offset** (gap 2), and the corrected sketch. Before any management list.
8. **`workspaces` list and get**, then **`--workspace` by name** (gap 1). Before the areas that use it.
9. **Paged lists under one item** (gap 4), with the first command that needs it.
10. **The areas**, each with its docs, registry entries, old wordings and skill text in the same pull request.
11. **A last check** against the old inventory, plus `tenant` and `doctor`.

Issues 1, 2, 3, 6 and 7 do not depend on each other.

## UNKNOWN

- Which scanner credential the service prefers when both are sent.
- Whether `next_offset` ever differs from offset plus items received.
- The first page number of gateway integrations.
- Whether any old command uses public model pricing (gateway area).
- Whether management and Red Team take the Workspace Service ID as `x-workspace-id`. The SDK says that ID is the one the gateway expects (`sdk:airs/gateway/workspace_service.rs:28-32`), but says it only for the gateway. Issue 8 depends on this.
- Whether anyone uses the MCP commands or named scanners. Only the maintainer can say.
