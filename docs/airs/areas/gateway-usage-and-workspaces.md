# AI Gateway usage (telemetry, inference), workspaces, and two workflows

SDK paths are relative to `scm-sdk-rs/`; `gw/` is short for `crates/scm-sdk/src/airs/gateway/` and `models/` for `crates/scm-sdk/src/models/`. CLI paths are relative to `scm-cli-rs/`. "Old CLI" is prisma-airs-cli: its documents are evidence about the API, not text to copy. "UNKNOWN" means that neither the SDK nor the old CLI's documents settle it. Nothing here was tried against a live service while writing this.

## 1. Summary

| Part | SDK client | `Service` and path | Authentication |
|---|---|---|---|
| Workspaces (Workspace Service) | `WorkspaceServiceClient` (`gw/workspace_service.rs:33`) | `Sase`, `/airs/workspace/v1` (`:9`) | OAuth, **without** `x-tsg-id` (`:51-58`) |
| Gateway view of workspaces | `AIGatewayWorkspacesClient` (`gw/workspaces.rs:9`) | `Apps`, `/ai_gw/v2` (data plane) and `/ai_gw/admin/v2` (admin plane) | OAuth with `x-tsg-id` |
| Telemetry | `AIGatewayTelemetryClient` (`gw/telemetry.rs:164`) | `Apps`, `/ai_gw/v2` | OAuth with `x-tsg-id` |
| Inference | `RuntimeClient` (`gw/runtime.rs:24`) | **None of our five.** An endpoint of the customer's own deployment, no default in the SDK (`docs/GATEWAY.md:14`) | **Not OAuth.** A gateway API key in `x-portkey-api-key`; the constructor refuses OAuth (`gw/runtime.rs:46-47`) |
| `workspace-bootstrap` | `WorkspaceServiceClient::provision` (`gw/provision.rs:538`) | `Sase`: `/airs/workspace/v1` and `/iam/v1` | OAuth |
| `gateway-provider-onboard` | egress allowlist, integrations, workspaces, providers | `Apps`, both planes | OAuth |

**Features.** `gateway` covers all of it, and turns on `iam` and `models-gateway`. `realtime` adds WebSockets, and `ws-transport` the native connector (TLS and framing crates). Section 8 recommends neither.

**Building clients.** A `Connection` client admits only its own origin (SDK `engine.rs:383-389`, `with_endpoint` at `:494`), so:
- `AIGatewayClient::new` (`gw/mod.rs:162`) needs its data, admin and IAM endpoints on one host. Do not give it the `sase` IAM endpoint. Use the standalone constructors with `connection::under`.
- `WorkspaceServiceClient::new(under(sase, "/airs/workspace/v1"))` with `.with_iam_endpoint(<sase>/iam/v1)` works, because both are on `sase`.

**The fact that shapes this area: one workspace has three names.**

| Who needs it | Form |
|---|---|
| Workspace Service `get` and `update`, IAM binding, `workspace_id` of the gateway control plane | UUID (`gw/workspace_service.rs:116,136`; `gw/mod.rs:187`) |
| Telemetry | gateway **slug** (`gw/telemetry.rs:58`), only letters, digits, `_` and `-` (`gw/common.rs:272`) |
| People | display name, which need not be unique |

The Workspace Service's item has no slug (`models/gateway_official.rs:6195`). The gateway's list has `id`, `slug`, `name` and `scope_name` (`models/generated/gateway_7.rs:5283`). The SDK says that Workspace Service IDs are the `workspace_id` values the gateway expects (`gw/workspace_service.rs:26-32`), so the UUID joins the two.

## 2. Resources

| Command path | Verbs | SDK calls | Identity | Scope | Paging | Change call |
|---|---|---|---|---|---|---|
| `scm airs workspaces` | `list` `get` `create` `update` `replace` `export` `import` | Workspace Service `list` `get` `create` `update` | `Identity::id(Uuid, "/id").named("/name")` | none | offset, pages of at most 100 (service default 20), `total_count` | **Replace**: PUT; name and description are both required, description may be null (`gw/workspace_service.rs:129`, `models/gateway_official.rs:6101`) |
| `scm airs gateway workspaces` (read only) | `list` `get` | `AIGatewayWorkspacesClient` `list` `get` | ID `/id`, name `/name`, **also** `/slug` | none | one answer with `total` and `has_more`; no way to ask for more | none offered, see section 8. The API's PUT is a **partial** update (`gw/workspaces.rs:103`) |
| `scm airs gateway telemetry logs` | `list` | `logs` | `/id`; no `get` call on this plane | `--workspace` required | page number from **zero**, `total` | none |

**`workspaces`**
- Fields: `description` (text, in list); `scope-name` (text, required, only on create); read-only `status` (in list), `is-default`, `tsg-id`, `created-at`, `updated-at`, `created-by`.
- Limits in the specification: name 1 to 128 characters, description at most 500, scope name 1 to 64. Check them in `.prepare`, so a dry run refuses too.
- Pass `query.name` as `exact_name`. The API's `name` is a substring filter (`gw/workspace_service.rs:18-22`), so never use it for an exact name.
- `create` needs an IAM scope that exists, and does **not** bind the workspace to it. See sections 5 and 8.
- There is no delete call. The SDK's live probe got HTTP 405 (`docs/PROVISIONING.md`, "No workspace deletion").
- `status` is `pending`, `active`, `broken`, `failed` or `deleting`, or a value the SDK does not know (`models/gateway_official.rs:6385`).

**`gateway workspaces`**
- `get` returns more than `list`: `defaults`, `usage_limits`, `rate_limits`, `security_settings`, `settings` (`gateway_7.rs:6004`). Use `.list_leaves_out_fields()`.
- Filters: `--status active|archived`. Without it the service lists only active ones (`gw/workspaces.rs:40`).
- The data plane lists what the service account may use, the admin plane the whole tenant.

**`telemetry logs`**
- Table fields: `created_at`, `ai_model`, `ai_org`, `response_status_code`, `total_units`, `cost` (cents), `trace_id`. The full record is at `models/generated/gateway_6.rs:1387`.
- The API filters by `--trace-id` and `--status-code`, and by the time window.
- The largest page size is UNKNOWN: the SDK sends what it is given. The old CLI used 50, so use 50.

## 3. Actions and hand-written commands

### 3.1 Telemetry: 17 charts, the filter boundaries, and groups

`scm airs gateway telemetry <metric> get --workspace <ref> [--days N | --start T] [--end T] [filters]`

A chart has no items and no ID. It is one answer for a workspace and a window, so each is a **singleton** with only `get`. That keeps the shape `<area> <resource> <verb>`. It is hand-written because `get` of a singleton cannot take flags of its own (section 7). Write one function and one table of charts, not 18 commands. Done in #139.

| `<metric>` | SDK method (`gw/telemetry.rs`) | Chart filters |
|---|---|---|
| `cost` | `cost` :410 | yes |
| `requests` | `requests` :427 | yes |
| `latency` | `latency` :444 | yes |
| `tokens` | `tokens` :461 | yes |
| `errors`, `users`, `user-trends`, `error-trends`, `error-category-trends`, `grouped-errors`, `rescued-retries` | same names, :261 to :357 | no |
| `cache-summary`, `cache-hit-trend` | :303, :316 | no |
| `feedback-trend`, `feedback-weighted`, `feedback-score-distribution`, `feedback-models` | :358 to :409 | no |
| `filter-boundaries` | :478 | no |

`scm airs gateway telemetry groups list --by ai-service|model|api-key|provider|status-code|user [--column …] …` calls `group_by` (:498), `by_status_code` (:540) and `by_user` (:547).
- It is hand-written because the rows have no ID, and the row type and columns depend on `--by`.
- `by_user` takes no columns, so `--column` with `--by user` is a usage error. Its path is `/logs/groups/users`.
- The SDK's row has no field for the dimension itself, so only `_user` is documented. On a real tenant the others were `ai_service`, `model`, `api_key` (a UUID), `provider` and `status_code`. Done in #140.
- Columns: `cost`, `avg-latency`, `avg-tokens`, `total-tokens`, `success-rate`, `last-seen` (:89-107).

**Window flags** (all telemetry): `--days` (default 7), `--start`, `--end`, the same in every area. The default differs by command, so it is not part of the shared definition. Times must have `Z` or an offset. `--days` with `--start` is a usage error, because the SDK would silently ignore `days` (:42-44). Always send UTC (`offset_minutes` 0). `--start` after `--end` is refused by the SDK (:53) without saying which; check it first.

**Chart filter flags:** `--trace-id`, `--metadata KEY=VALUE`, `--status-code`, `--api-key-id`, `--model` (a `provider__model` pair), `--min-tokens`, `--max-tokens`, `--min-cost`, `--max-cost` (cents). Repeat a flag for a list.

### 3.2 Inference

All under `scm airs gateway inference`. Each is an action that takes no existing item (register with `Item::No`). None is an everyday command: nothing is stored, the call is billed, and it uses another credential and host.

| Action | SDK method | Own flags |
|---|---|---|
| `chat [PROMPT]` | `create_chat_completion` (`gw/runtime.rs:270`), stream :292 | `--max-tokens`, `--stream` |
| `responses [PROMPT]` | `create_response` :335, stream :353 | `--max-tokens`, `--stream` |
| `embeddings [TEXT]` | `create_embedding` :320 | `--dimensions`, `--encoding float\|base64` |
| `messages [PROMPT]` | `create_message` (`gw/runtime_messages.rs:15`) | `--max-tokens` (the API requires a value), `--system` |
| `count-tokens [PROMPT]` | `count_message_tokens` :39 | `--system` |
| `decisions` | `create_decisions` :68 | only `--file` |

Common: `--model`, `--file` (a whole request; not together with a prompt), `--timeout SECONDS`.
- Each request is sent once. The SDK's default is no replay (`gw/runtime.rs:51`), and an HTTP 5xx can still have been billed. Never turn replay on.
- Since SDK 0.13.0, the stream of `responses` yields an event of an unknown type and goes on (#197). A known event that does not fit, a new kind of item in one, and an event without a type still end it with an error. DESIGN section 6 says what `scm` does then.
- `messages` has no streaming: the SDK refuses `stream: true` (`gw/runtime_messages.rs:13-14`).
- `chat` and `responses` refuse a file whose `stream` does not fit the call (`gw/runtime.rs:133-139`).

**In the SDK, never in the old CLI:** completions, prompt completions, images, rerank, OCR, moderation, audio (`create_transcription`, `create_translation`, `create_speech`; `gw/runtime_audio.rs:239,309,368`), files, fine-tuning, models, stored responses, vector stores, batches, feedback, runtime logs (`gw/runtime_resources.rs`), and realtime (`gw/runtime.rs:60`). Section 8 leaves them out.

### 3.3 Report

Left out (D4 in the PRD).

### 3.4 `scm workflows workspace-bootstrap`

`--workspace-name`, `--description`, `--scope-name`, `--existing-scope`, `--assign PRINCIPAL:ROLE` (repeatable), `--assign-self ROLE`, `--dry-run`.

The flag is not `--name`: outside `create` and `update`, the grammar test takes `--name` for the list filter and compares it with the shared definition (`tests/grammar/checker.rs`, `flag`).

The SDK does the four steps: create the scope, create the workspace, bind its UUID to the scope, assign the roles (`gw/provision.rs:522-802`). It checks every body before the first write. It deletes the scope only if it made it **and** the workspace was definitely refused (:728). If it does not know whether the workspace was made, it keeps the scope (:742). Use it instead of writing the order again.

On failure, read `WorkspaceProvisionRecovery` (:448) and report each step, with the commands that finish the job. Those exist already: `scm iam scopes bind <scope> --workspace-id <uuid>` and `scm iam scopes assign <scope> --principal … --role …`. Each printed command names `--tenant`.

### 3.5 `scm workflows gateway-provider-onboard`

Flags: `--bind-workspace` (repeatable; not `--workspace`, the common flag, which takes one value), `--ai-provider`, `--integration-name` (not `--name`, as above), `--slug`, `--description`, `--base-url`, `--key-file` / `--key-stdin` or a hidden prompt, `--existing-integration`, `--skip-egress-allowlist`, `--model` (repeatable), `--keep-catalog-models`, `--global-access true|false`, `--force`, `--dry-run`.

| Step | SDK call | Watch for |
|---|---|---|
| Resolve workspaces, provider, existing integration | gateway workspace list; `integrations.catalog` or `resolve_provider_id` (`gw/integrations.rs:136,224`) | `resolve_provider_id` takes the **first** slug that matches. Ambiguity must be an error, so match the catalog yourself |
| Allow the host | `egress_allowlist.list`, `create` (`gw/egress_allowlist.rs:31,54`) | Host name only, no scheme, port or path. Add it only if it is absent |
| Create the integration | `integrations.create` :83 | Sends the secret `key`. A slug that is taken stops the run before any write |
| Choose the models | `get_models` :149, `set_models` :166 | By default sets `allow_all_models` to false and disables the other enabled models, so it can break other users of an existing integration. The question must name them |
| Bind the workspaces | `get_workspaces` :186, `set_workspaces` :203 | The body has `override_existing_workspace_access` and `global_workspace_access` (`models/generated/gateway_5.rs:15810`). Keep the other bindings, and keep the current global access unless `--global-access` is typed. If it is null, nobody has set it: leave the field out (#189). A new integration gets `false`. The old workflow always sent `false`, which is wrong for `--existing-integration` |
| Verify | `providers.list` (`gw/providers.rs:18`) for each workspace | Match slug **and** `integration_id`. A list that is not whole means "unknown", not "missing" |

`--dry-run` makes the reads and asks for no key. The workflow makes no inference call, because that is billed. It prints a test command.

## 4. Secrets

| Secret | Where | In or out | Once? | If left out of a change |
|---|---|---|---|---|
| Gateway API key for inference | not in a body; header `x-portkey-api-key` | in | no | not applicable. `transport.rs` already hides this header |
| Provider key in `gateway-provider-onboard` | `/key` of `GatewayIntegrationCreateRequest` (`models/generated/gateway_5.rs:13971`) | in | no | not applicable: the workflow only creates |
| Provider settings in the same request | `/configurations/*`, such as `oauth_client_secret` (`docs/GATEWAY_CONTROL.md:123`), and `/secret_mappings` | in | no | The workflow offers no flag for them. The gateway configuration area owns them |
| `unique_api_keys`, `unique_virtual_keys` | `/data/unique_api_keys/*`, `/data/unique_virtual_keys/*` of `filter-boundaries` (`models/generated/gateway_1.rs:16295`) | out | no | read only. Whether they are IDs, hints or keys is UNKNOWN. `guess.rs` hides the first and **not** the second. Hide both |

Workspaces have no secret field in either service, as far as the SDK's types say. The gateway's open maps (`defaults`, `settings`, `data_plane_security_settings`) can hold anything, and `guess.rs` is the only guard there.

Not secret, but private: log records have `_user`, `request_url`, and `metadata_key` with `metadata_value`. Prompts and answers go to standard output only, never to status, errors or the trace. The trace already leaves out bodies and query strings.

## 5. Quirks that lose data or mislead

**Workspaces**
- **A created workspace is not bound.** The service leaves the scope's `resources` empty even when the workspace is `active` (`docs/PROVISIONING.md`, step 2). Until it is bound, roles on that scope do not cover it.
- **Creating is asynchronous.** The answer can say `pending` (`gw/workspace_service.rs:97-98`).
- **No undo.** A workspace made by mistake stays, because nothing deletes it.
- **`scope_name` in a PUT.** The SDK's type keeps unknown fields, and its check lets them through. What the service does with it is UNKNOWN. Since #38, `only_on_create` takes the field out of every change.
- **Null descriptions.** An update must have `description`, null included. A create may leave it out but not send null. So `import` of an exported workspace without a description fails unless something drops the null: `.prepare` in `airs/workspaces.rs` does.
- **Long names.** `provision` makes a scope name `ws_<name>_<6 characters>` without a length limit (SDK `helpers.rs:466`), but the service takes at most 64. A name of more than 54 letters and digits then fails with an error that does not say why. Check first and ask for `--scope-name`.
- **HTTP 409** is a documented answer to create and update. What conflicts is UNKNOWN. A scope that already has a workspace is one possibility.
- **Concurrent changes.** There is no version field: the last change wins, for workspaces and for the scope's bindings.

**Gateway view of workspaces**
- Writes on the admin plane fail with HTTP 403 (`AB03`) where Strata Cloud Manager manages the workspaces (`docs/PROVISIONING.md`). The deletion was probed live; for create and update the SDK says it in general.
- `AB03` also appears when an account lacks access to a workspace, so do not explain every `AB03` as "managed elsewhere".
- DELETE only archives (`gw/workspaces.rs:123`), and there is no way back. The old CLI's notes say that `get` of an archived workspace then answers 404.
- PUT keeps fields that are left out, but the old CLI's notes say that it replaces `defaults`, `usage_limits` and `rate_limits` as whole blocks. The answer does not contain the new state.
- `is_default` is a number here and a boolean in the Workspace Service.

**Telemetry**
- Money is in **cents**, latency in milliseconds (`docs/GATEWAY.md`, "Telemetry contracts"). Say so in headings and help.
- `isQuotaExceeded` true (`is_quota_exceeded` in groups) means that numbers may be too low, with HTTP 200. Always warn on standard error.
- Null means "no data", not zero: averages and percentiles of an empty window are null.
- The error charts can count HTTP 2xx answers, so their total is not the number of failed requests. 446 is an AIRS block (both from the old report's notes).
- `groups` has a `total` but no paging. If `total` is larger than the number of rows, rows are missing and cannot be fetched.
- **A window must be fixed once.** Without `--end`, the SDK takes the present time in **every** call (`gw/telemetry.rs:33-40`), so page 2 of the logs would have another window than page 1.
- Logs have `total` and `capturedTotal` (`gateway_6.rs:1854`). What the second counts is UNKNOWN. The service promises no snapshot.
- Dimension names differ: `ai_service` in the path is `ai_org` in a log record.

**Inference**
- A 200 answer can be a failure: `status` of a response can be `failed` or `incomplete`. Show the text, then exit 1.
- **`hide_suspects` would damage answers.** Log probabilities have a text field called `token` (`models/generated/gateway_2.rs:7153`), which `guess.rs` takes for a secret. Known secrets must still be hidden; guessed ones must not.
- The one deadline is 60 seconds by default, stream included. `connection.rs` sets the same. Long answers need more; the SDK allows up to 24 hours. It also gives up after 30 seconds without a new part of a stream (`stream_idle_timeout`), so `connection::inference` raises that.
- An endpoint without `/v1` gives 404 or 405, because the SDK appends `/chat/completions`. The error should mention `/v1`.
- `responses` may be stored by the service. The old CLI sent `store: false` unless the file said otherwise.

**Workflows**
- `provision` runs under **one** deadline for all steps (`gw/provision.rs:532`). With many assignments, 60 seconds can end it half way. Give it more time.
- An assignment that exists already answers HTTP 409 (old CLI's notes). `provision` treats that as a failure and stops there, without trying the rest.

## 6. Old to new

`→` gives the new form without `scm`.

| Old command | New |
|---|---|
| `workspaces list` | → `airs workspaces list`. `--exact-name` is `--name`, the substring filter is `--search`. `--plane data`, `--plane admin`, `--status` → `airs gateway workspaces list` |
| `workspaces get` | → `airs workspaces get`. Gateway settings → `airs gateway workspaces get` |
| `workspaces create` | → `workflows workspace-bootstrap` for all steps; → `airs workspaces create --scope-name` for the workspace alone. `--icon`, `--users`, `--defaults`, `--metadata`, `--usage-limits`, `--rate-limits` dropped with admin-plane writes |
| `workspaces update` | → `airs workspaces update`. `--clear-description` → `replace` with `description: null`. The gateway flags dropped |
| `workspaces archive` (and hidden `delete`) | dropped: the Workspace Service cannot delete, and the gateway refuses with 403 |
| `gateway workspaces list`, `get` | → `airs gateway workspaces list`, `get` |
| `gateway workspaces create`, `update`, `archive` | dropped, as above; the error names the `airs workspaces` commands and the workflow |
| `gateway telemetry cost`, `requests`, `latency`, `tokens`, `errors`, `users`, `user-trends`, `error-trends`, `error-category-trends`, `grouped-errors`, `rescued-retries`, `filter-boundaries` | → `airs gateway telemetry <same name> get` |
| `gateway telemetry cache summary`, `cache trend` | → `airs gateway telemetry cache-summary get`, `cache-hit-trend get` |
| `gateway telemetry feedback distribution`, `models`, `trend`, `weighted` | → `airs gateway telemetry feedback-score-distribution get`, `feedback-models get`, `feedback-trend get`, `feedback-weighted get` |
| `gateway telemetry group-by <dimension>` | → `airs gateway telemetry groups list --by <dimension>` |
| `gateway telemetry logs list` | → same path. `--page-size` and `--current-page` → `--limit` and `--all` |
| `gateway inference chat`, `responses`, `embeddings`, `messages`, `count-tokens`, `decisions` | → same paths. `--endpoint` → a tenant setting. `--timeout` in seconds, not milliseconds. `decisions --state`, `--questions` and `--model` → `--file` |
| `gateway report` (alias `dashboard`) | dropped (D4 in the PRD) |
| `workflows workspace-bootstrap` | → same. `--name` → `--workspace-name`. `--workspace` and `--skip-bind` dropped: finish with `iam scopes bind` and `assign`. `--self-role` and `--no-assign-self` → `--assign-self ROLE` |
| `workflows gateway-provider-onboard` (alias `gateway-model-onboard`) | → same; the alias goes. `--name` → `--integration-name`, `--workspace` → `--bind-workspace`. `--ai-provider-id` merges into `--ai-provider`, which takes a slug, name or UUID |

That is 5 + 5 + 20 + 6 + 1 + 2 = **39 commands**, all accounted for. `gateway integrations workspaces …` and `gateway mcp integrations workspaces …` belong to the gateway configuration area. The old site also mentions `workspaces users list` and `workspaces defaults set`; the inventory has neither.

`old_wordings.rs` is a table of prefixes. `cache`, `feedback` and `group-by` each need an entry. A bare `telemetry cost` stays a prefix of the new form, so check that it gives a useful error and not only "a command is required".

## 7. What the shared implementation cannot express today

Checked against `crates/scm-cli/src/resource/{describe,mod,api,run}.rs`.

1. **Resolving `--workspace`.** `.workspace(need, select)` takes a closure that is not async and gets the text as typed (`mod.rs`, `scope`). A name can not become a UUID or slug, because that needs a request. **This concerns every AIRS area**: some want a UUID, telemetry a slug, and red team and runtime send a workspace header. Done in #39: `.workspace` also takes a `WorkspaceForm`.
2. **A list without `get`.** A list call always gives `list` **and** `get`. For logs, `get <id>` would silently search only the default window. Done in #40: `.without_get`.
3. **State that lasts for a run.** A list call gets a `Query` for each page and has nowhere to keep the window. It needs a value computed once per run. The logs do without since #140: they are a hand-written `list` on `resource::read_by_page`.
4. **Flags for `get`.** `.filters` is for `list` only, so a singleton's `get` cannot take a window. Section 3.1 is hand-written because of this. If other areas have the same need, extend `Resource` instead.
5. **`.prepare` cannot tell `create` from `replace`.** Both pass no current item. Workspaces need different bodies for the two. There, only the body of a new one has a `scope_name`.
6. **`only_on_create` stayed in a `replace` body.** Done in #38.
7. **An item with three names.** `Identity` has one ID and one name; the gateway's workspaces also have a slug. Done in #39: `Identity::with_slug`.
8. **A warning beside the data.** Nothing lets a call say "the quota was exceeded" on standard error.
9. **Not in `Resource`, but missing for this area:**
   - `Connection` makes only OAuth clients for the five hosts, with a fixed 60 seconds. Inference needs a runtime-key client, another endpoint and a longer time. Done in #141: `connection::inference`.
   - `Output` has lists and items, but no plain text of several lines, no text that arrives in parts, and no file of another kind. `terminal::escape` has to keep line breaks for model text. Done in #141 for a whole text: `terminal::escape_lines`. Done in #142 for parts: `redact::Parts` and `output::write_part`.
   - No common flags for a time window or `--timeout`. `flags.rs` and `common_flags()` in the grammar checker both need them. Done in #139 and #141. Leave them out of `common_flags()` in `resource/command.rs`: `check.rs` refuses a filter with a name from that list, and some lists have a time filter.

10. **The grammar test.** Every telemetry singleton and inference action must be registered in `tests/grammar/registry.rs`.

No gap for `airs workspaces` itself beyond points 5 and 6: it can ship first.

## 8. Decisions needed

| # | Question | Recommendation |
|---|---|---|
| 1 | Where do the inference endpoint and key come from? A tenant file has a place for them since #68. The migration copies them since #69. | Decided: D2 in the PRD and [ADR 0007](../../adr/0007-a-registered-tenant-can-hold-more-credentials.md). Optional tenant settings, set with `scm tenant update` and read only by inference; the key through `--…-stdin`, `--…-file` or a prompt. The migration copies the old settings |
| 2 | Should a tenant have a default model? | No. `--model` or the file. A default would be a second place to look |
| 3 | What does `airs workspaces create` do? | One call, with a required `--scope-name`. Its help says that the workspace is not bound yet and names the workflow. A create that secretly makes three changes breaks "a verb is one call" |
| 4 | Does `gateway workspaces` stay? | Yes, read only. It is the only place with the slug and the gateway's settings. If a customer has tenants that Strata Cloud Manager does not manage, add writes then |
| 5 | Which plane does `gateway workspaces` read? | The data plane. A switch such as `--all-in-tenant` reads the admin plane, which needs more access |
| 6 | Shape of the telemetry commands | Singletons with `get`. The alternative, each metric as an action, cannot work as it is: action names are registered for the whole tree, and a command group with the name of an action is an error. An action `users` would break `scm iam users` |
| 7 | Names of the inference actions | Keep the API's six names. They are nouns, but known, and nothing is created that could be listed. The cost: no resource in any domain can then be called `chat`, `responses`, `messages`, `embeddings` or `decisions` (see decision 6). `report` has the same cost, because red team registers it |
| 8 | Cost in dollars or cents? | JSON as the API gives it. `pretty` and `table` in cents with the unit in the heading. Dollars in one format and cents in another invite errors of a factor of 100 |
| 9 | Groups with fewer rows than `total` | Show them, warn, and exit 0, as `list` does when a limit ends it. An error would make the command useless, since nothing fetches the rest. This is an exception to "a part is never shown as the whole", so put it in DESIGN |
| 10 | Values in `filter-boundaries` | Show models, status codes and ranges. Hide the API and virtual keys until somebody looks at a real answer |
| 11 | Streaming | A later issue, for `pretty` only. One JSON object per line is a new output form that DESIGN section 3 does not have |
| 12 | Audio, realtime, images, files, batches and the rest of the runtime client | Not in this milestone: the old CLI never had them. Realtime also has no successful live test, and its connector opens its own sockets (`docs/REALTIME.md`), past our guarded transport and the proxy settings |
| 13 | The HTML report | Decided: left out (D4 in the PRD) |
| 14 | Which role does the CLI's own service account get? | None unless `--assign-self ROLE` is given. The old default was a full administrator, and our rule is that nothing names a role |
| 15 | Assignment that exists already | Treat HTTP 409 as "already there" and go on. `provision` stops at it, so give it no assignments and make those calls after it |
| 16 | Existing workspace in `workspace-bootstrap`? | No. What is left then is `iam scopes bind` and `assign` |

## 9. Issues, in order

1. **`scm airs workspaces`.** Turns on the `gateway` feature and makes the `airs` domain, unless another area did. Everyday commands, limits, null descriptions, old wordings. Fix section 7 point 6 here, with a test in `resource-probe`.
2. **Shared workspace resolver and `scm airs gateway workspaces`.** UUID, slug or name to the form a call needs, an ambiguous name an error. Read-only resource. *Needs 1. Other AIRS areas depend on it, so do it early.*
3. **Time window and `telemetry <metric> get`.** Window flags in `flags.rs`, the chart table, chart filters, quota warning. Split off the filters if it grows too large. *Needs 2.* Done in #139: `telemetry_query.rs` has the window, the filters and the quota message, for issue 4 as well.
4. **`telemetry logs list` and `telemetry groups list`.** With points 2 and 3 of section 7. *Needs 3.* Done in #140: hand-written, because the window has to be checked before the first request. `resource::read_by_page` reads the pages.
5. **`workspace-bootstrap`.** On `provision`, with a report of each step, commands to finish, and decision 15. *Needs 1.* Done in #178: `workflows/workspace_bootstrap.rs`, with the report in `workflows/steps.rs`.
6. **Inference credentials.** Tenant settings, `Connection` for a runtime key, migration. *Shared with the runtime area.*
7. **Inference: `chat`, `responses`, `messages`, `count-tokens`, `embeddings`, `decisions`.** Text output of several lines, `--timeout`. *Needs 6.* Done in #141: `airs/gateway/inference/`.
8. **Inference: `--stream`.** Output in parts, with a known secret hidden even if it is divided over two events. *Needs 7.* Done in #142: `airs/gateway/inference/stream.rs`.
9. **`gateway-provider-onboard`.** *Needs 2, and the egress allowlist, integrations and providers of the gateway configuration area.* Done in #179: `workflows/gateway_provider_onboard.rs`, with its requests in `airs/gateway/onboarding.rs`. Custom models stay enabled, and are named.

Issues 1 to 5 need no decision about credentials and can start at once.

## Open points (UNKNOWN)

- Whether gateway lists include workspaces that are still `pending` in the Workspace Service, and how long a new one takes to get a slug.
- Whether the slug can be derived from `scope_name`. Do not assume it.
- Largest `pageSize` of logs (50 works); meaning of `capturedTotal`; meaning of `total` in groups (on a real tenant it was the number of groups each time).
- What conflicts when the Workspace Service answers 409, and what it does with extra fields in a PUT.
- What `unique_api_keys` and `unique_virtual_keys` contain.
- Whether logs and groups cut a window at 365 days, as the metrics do.
- Whether any supported tenant accepts workspace writes on the gateway's admin plane.
- Inference, realtime and the four-step workflow under load: the SDK's live record covers the four steps once, and has no successful realtime call.
