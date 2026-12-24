# AIRS gateway resources

Scope: what the AI Gateway stores and configures. Telemetry, inference and workspaces are in `gateway-usage-and-workspaces.md`.

Citations: `gw/` is `scm-sdk-rs/crates/scm-sdk/src/airs/gateway/`. `gN` is `.../src/models/generated/gateway_N.rs`, `go` is `.../src/models/gateway_official.rs`. "Specification" is `scm-sdk-rs/contracts/vendor/panw-ai-gateway/22c32c3/openapi.yaml`. "Live" means somebody saw it against a real tenant, according to the SDK's or the old CLI's docs. Everything else comes from reading code and specification; nothing was run for this document. **UNKNOWN** means not established.

## 1. Summary

- **Feature:** `gateway` (`scm-sdk-rs/crates/scm-sdk/Cargo.toml:55`), which turns on `models-gateway` and `iam`.
- **Client:** `AIGatewayClient::new(data, admin_endpoint, iam_endpoint)` (`gw/mod.rs:162`), then one accessor per resource.
- **Host:** the `apps` endpoint (`Service::Apps`). Two paths:
  - data plane `/ai_gw/v2`: configs, guardrails, providers, API keys, MCP servers, rate limits, usage limits, log exports
  - admin plane `/ai_gw/admin/v2`: the rest
- **IAM endpoint:** the facade needs one even though this area never calls it. The connection's token may go to one host only, so give it `/iam/v1` on the *apps* host.
- **Authentication:** OAuth bearer. Two exceptions, both left out (section 2.3): access policies and model pricing.
- **Workspace:** `with_workspace(uuid)` (`gw/mod.rs:197`) adds the `workspace_id` query to configs, guardrails, providers, MCP servers, rate limits and usage limits. It takes a **UUID only**. It does **not** affect API keys or log exports (`gw/mod.rs:291`-`300`). The separate leaf clients (`AIGatewayConfigsClient::new` and so on) cannot select a workspace, so always go through the facade.
- **Tenant ID:** many bodies and three calls need the numeric TSG ID (`organisation_id`). `Client::oauth_context()` gives it (`crates/scm-sdk/src/engine.rs:486`, `auth.rs:174`), so `connect` can read it. No flag is needed.
- **Retries:** the SDK sends each write once.

Suggested client type for all resources here: a small struct with the facade, the TSG ID and the selected workspace UUID.

## 2. Resources

All under `scm airs gateway`. "Standard" verbs are `list get create update delete export import`. Every ID is a UUID at `/id` unless noted.

**Replace or partial update?** Every update call here is `PUT`, and every field of every update type is optional. That shape suggests a partial update, but no document says so: `docs/GATEWAY.md` speaks of both "full replacements where required" and "partial patches". Use `.update`, not `.replace`, because the bodies refuse fields that only the API sets. Until a live check shows that a resource keeps absent fields, follow PRD section 6 item 1: in `.prepare`, also send the current value of every field that the update type accepts and that can be read back. Exceptions: orders such as `reset_usage`, `override_existing` and `rotate_auth`, and masked values and objects that hold a secret which cannot be sent back. Leave those out and name them in the help as unverified (section 4 says when to refuse instead). After the write, read the item again and exit 1 if a field that was not named has changed. Live proof exists only for `tags` on MCP integrations and servers: absent keeps, null clears, a value replaces. For all others "an absent field is kept" is **UNKNOWN** and needs one live check per resource. So does whether a nested object (`configurations`, `auth_settings`, `usage_limits`) is merged or replaced.

The SDK refuses an empty update for configs, guardrails, API keys, providers, deployments, integrations, MCP integrations, organisation, auth settings and secret references. It also refuses unknown fields in nearly every create and update body, before sending. The exceptions are the two organisation updates and parts inside `configurations`, `config`, `actions` and `defaults`.

### 2.1 Resources that replace old commands

| Command | Verbs | SDK calls | Name | Scope | Paging | Notes |
|---|---|---|---|---|---|---|
| `egress-allowlist` | standard | `gw/egress_allowlist.rs` list :31, create :54, get :70, update :88, delete :111 | `/domain` | tenant | page from **zero**, at most 100; total optional | Simplest: do it first. `domain` 1 to 255, `description` up to 500, null clears it. API search exists. Not live-verified by the SDK |
| `integrations` | standard | `gw/integrations.rs` list_with_options :43, get :67, create :83, update :99, delete :118 | `/name` (also `/slug`) | tenant; filter `--in-workspace` | pages; size and first page number **UNKNOWN**; total and has_more (g7:8402) | delete needs the TSG ID. `slug`, `ai_provider_id`, `workspace_id` only on create. Filters: type, tags |
| `ai-providers` (read only) | `list get` | `catalog` :136 | `/name`; also slug | tenant | whole | The providers an integration can be made for. Old name was `integrations providers`, easy to confuse with `providers` |
| `providers` | standard | `gw/providers.rs` list :18, get :34, create :50, update :65, delete :84 | `/name`, `/slug` | `--workspace` required | the SDK has no paging; the specification does | SDK requires `ai_provider_id` and `slug` on create (g6:11385). `integration_id`, `slug` fixed after that |
| `configs` | standard | `gw/configs.rs` list :18, get :34, create :67, update :82, delete :101 | `/name` | `--workspace` required | whole, with total and has_more (g7:8021) | See quirk 1: `config` is text when read, an object when written |
| `guardrails` | standard | `gw/guardrails.rs` list :38, get :55, create :71, update :87, delete :106 | `/name` | `--workspace` required | the SDK has no paging; the specification does (default 100) | `target` (`llm`, `mcp_tools`) only on create. For `llm` both `checks` and `actions` are needed on create |
| `admin-guardrails` | standard | `gw/admin_guardrails.rs` list :15, get :50, create :66, update :82, delete :101 | `/name` | tenant; filter `--in-workspace` | page from **zero**, at most 1000, total (g1:4349) | List leaves out `checks`, `actions` and mappings: `.list_leaves_out_fields()`. Writes never verified live |
| `guardrail-checks` (read only) | `list get` | `gw/guardrails.rs` get_catalog :22 | the SDK has a type for an item; ID form `Any`, as `checks[].id` of a guardrail takes it | tenant | whole (g2:530) | What checks exist and their parameters. Admin plane, so it needs more access than `guardrails` |
| `service-api-keys` | standard | `gw/api_keys.rs` list :16, get :32, delete :48, create :59, update :75 | `/name` | `--workspace` required | whole, total and has_more (g7:7673) | Section 4. Only `id`, `name`, `object` are typed when read (g1:4863), so many fields need `.untyped`. delete revokes |
| `user-api-keys` | standard | same file: list :116, get :132, delete :148, create :159, update :175 | `/name` | `--workspace` required | same | As above plus `user_id` (UUID), only on create |
| `mcp-integrations` | standard | `gw/mcp_integrations.rs` list_with_options :31, get :64, create :82, update :100, delete :119 | `/name`, `/slug` | tenant; filter `--in-workspace` | page from **zero**, at most 1000 | `slug`, `workspace_id` only on create. List has `configurations` as text, get as an object: `.list_leaves_out_fields()` and drop it from the list |
| `deployments` | standard | `gw/deployments.rs` list :18, get :27, create :43, update :59, delete :95 | `/name` | tenant | whole; no parameters | delete **archives** and needs the TSG ID. Section 4 for the two one-time secrets |
| `plugins` | `list get create` | `gw/plugins.rs` list :16, create :25 | no name field; ID only | tenant | whole | `get` comes from the list. The SDK has no update and no delete, so there is no way to remove one: say so in the help |
| `organisation` (singleton) | `get update export import` | `gw/organisations.rs` get_self :35, update_self :48, get_info :18 | none | tenant | none | Answer is wrapped in `/data`. Only `name` is typed for update |
| `auth-settings` (singleton) | `get update export import` | same file :64, :81 | none | tenant | none | Needs the TSG ID. Wrapped in `/data`. Wrong values can lock users out: ask first |

`organisation` and `auth-settings` are singular because each is a singleton; register both in the grammar test.

`--in-workspace` is a filter of `list`. It cannot be called `--workspace`: a filter may not have the name of a common flag, and `.workspace(…)` would add it to every command of a resource that belongs to the tenant.

### 2.2 New resources worth adding

| Command | Verbs | SDK calls | Scope and paging | Why |
|---|---|---|---|---|
| `secret-references` | standard | `gw/secret_references.rs` list :16, create :46, get :62, update :78, delete :97 | tenant; page from zero, at most 100 | **Yes.** Lets an integration name a secret in AWS, Azure or Vault, so no provider key passes through the CLI. List leaves fields out (g7:424). `slug`, `manager_type` fixed after create |
| `mcp-servers` | standard | `gw/mcp_servers.rs` list :19, create :53, get :69, update :87, delete :106 | `--workspace` required; page from zero, at most 100 | **Yes.** Without it an MCP integration can be made but never used in a workspace. create, get, update, delete are live-verified |
| `usage-limits` | standard | `gw/usage_limits.rs` list :16, create :46, get :62, update :89, delete :108 | `--workspace` required; page from zero | **Yes, later.** Cost and token budgets. `type`, `group_by` fixed after create |
| `rate-limits` | standard | `gw/rate_limits.rs` list :18, create :50, get :66, update :93, delete :112 | `--workspace` required; page number and size | **Yes, with usage limits.** `type`, `group_by`, `target` fixed after create |

IDs of these four are opaque text of up to 512 characters in the SDK, so use `IdForm::Any` unless live answers show UUIDs. They do for the limits: #138 uses `IdForm::Uuid`, and `Any` only for an entity. Then a name that looks like an ID is possible; `find` handles it.

**MCP tags** is not a client. `mcp_tags_filter` (`gw/mcp_tags.rs:21`) builds the filter text. It becomes a `tags` field, plus a `--tag key=value` filter on `integrations`, `mcp-integrations` and `mcp-servers`.

### 2.3 Not now

| Client | Why not |
|---|---|
| Access policies | The SDK refuses OAuth and wants a gateway runtime key (`gw/access_policies.rs`, `docs/ACCESS_POLICIES.md`); `scm` tenants have none. The specification puts the same calls on the data plane with a bearer token. The SDK has to accept OAuth first (scm-sdk-rs #15) |
| Log exports | start, cancel and download were never seen to succeed. No delete. Download answers with a signed URL, which is itself a secret |
| Model pricing | Public catalog on another host without a login (`gw/model_pricing.rs:42`). It is not tenant configuration |

## 3. Actions and hand-written commands

An action name is registered for the **whole** command tree and may not equal the name of any resource or area. So `workspaces`, `mcp-servers` and `capabilities` cannot be actions. Hence the `list-…` and `set-…` names. A name also has one meaning for the item in the whole tree: every action below takes one existing item.

| Command | Flags | SDK call | Why not an everyday command |
|---|---|---|---|
| `service-api-keys rotate`, `user-api-keys rotate` | `--secret-output` (required), `--transition <duration>` with its unit (at least `30m`), `--force`, `--dry-run` | `gw/api_keys.rs:94`, `:194` | Makes a new secret, shown once. The old key keeps working until `key_transition_expires_at`: print that |
| `service-api-keys reset-usage`, `user-api-keys reset-usage` | `--force`, `--dry-run` | `update` :75, :175 with `reset_usage: true` | An order, not a setting (quirk 17). `providers` have the same order and could use the same name |
| `configs list-versions` | none | `gw/configs.rs:50` | Versions cannot be changed and have no `get` |
| `integrations list-models` | none | `gw/integrations.rs:149` | Belongs to one integration |
| `integrations set-models` | `--file`, `--allow-all-models <bool>`, `--dry-run`, `--force` | `:166` | Several models in one call. Changes **only the models named** (live). The list has no total and no `has_more` on a real tenant, and neither has that of the workspaces, whose IDs are UUIDs there |
| `integrations delete-models` | `--model <slug>` repeatable, `--force`, `--dry-run` | `:253` | New. Removes custom models; without it a wrong one stays |
| `integrations list-workspaces`, `mcp-integrations list-workspaces` | none | `:186`; `gw/mcp_integrations.rs:205` | Belongs to one integration |
| `integrations set-workspaces`, `mcp-integrations set-workspaces` | `--file`, or `--enable <ws>`, `--disable <ws>`, `--global-access <bool>`; `--remove-others`; for integrations also `--create-default-provider <bool>`, `--default-provider-slug`; `--dry-run`, `--force` | `:203`; `:184` | Several bindings in one call; can take away access (quirk 7) |
| `mcp-integrations list-capabilities`, `set-capabilities` | set: `--file`, `--dry-run`, `--force` | `:130`, `:164` | Found by the gateway, not created by a user |
| `mcp-integrations show-metadata` | none | `:147` | Read-only facts about the remote server |
| `guardrails`/`admin-guardrails` `list-mcp-servers` | none | `gw/guardrails.rs:117`; `gw/admin_guardrails.rs:112` | A mapping has no life of its own |
| … `sync-mcp-servers` | `--file`, `--force`, `--dry-run` | `:134`; `:129` | Replaces **all** mappings |
| … `set-mcp-server` | `--file` or flags for one mapping, `--dry-run` | `:154`; `:149` | Changes one mapping |
| `deployments ping` | none | `gw/deployments.rs:78` | A check. Exit 1 unless `/status` is `healthy` |
| `deployments rotate-credentials` | `--secret-output`, `--force`, `--dry-run` | `update` :59 with `rotate_auth: true` | Only this form of update answers with secrets. As a field of `update` it would make `--secret-output` depend on another flag |
| `mcp-servers test` | none | `gw/mcp_servers.rs:122` | A check |
| `mcp-servers list-capabilities`, `set-capabilities` | as above | `:139`, `:167` | as above. This list has pages from **one**, at most 500 |
| `mcp-servers list-users`, `set-users` | set: `--file`, `--force`, `--dry-run` | `:187`, `:215` | User access to one server |
| `mcp-servers list-connections`, `disconnect` | `disconnect`: `--user <id>` or `--all-users`, `--force`, `--dry-run` | `:235`, `:263` | Never send it without a user: by the vendor's documents that is refused, or ends only the caller's own. `--all-users` sends one request for each user in the list. Whether the list has everybody is **UNKNOWN** |
| `usage-limits list-entities`, `reset-entity` | reset: `--entity <id>`, `--force`, `--dry-run` | `gw/usage_limits.rs:124`, `:152` | Counters, not settings |
| `audit-logs list` | `--start`, `--end` (both required), `--limit`, `--all`, own filters done locally | `gw/audit_logs.rs:29` | **Hand-written.** It needs a time window, a resource's filters cannot be required, and a resource would also get a `get` that cannot work |

`organisations info` needs no action: `organisation get` can add what `get_info` returns, except `/settings` (section 4). If the two calls need different access, keep `get` on `get_self` alone and drop `info`.

## 4. Secrets

The SDK's own table is `AI_GATEWAY_SECRET_FIELDS` in `crates/scm-sdk/src/constants.rs`, lines 180 to 514. It is not complete. "In" is sent, "out" is answered.

| Resource | Pointer | In/out | Once? | If left out of an update |
|---|---|---|---|---|
| API keys, create and rotate | `/key` (:254-287) | out | **yes** | not part of an update |
| Deployments, create, and update with `rotate_auth` | `/client_auth` **and** `/credentials/password` (:298, :316) | out | **yes, both** | The vendor's documents promise `credentials` only to a tenant with registry credentials, and only `client_auth` for a rotation. Not part of an update. `get` may also contain them: hide both there |
| Integrations | `/key` (:334, :367) | in | no | probably kept: **UNKNOWN**. Reads give `/masked_key` |
| Integrations | `/configurations/` + `azure_entra_client_secret`, `aws_secret_access_key`, `oauth_client_secret`, `custom_headers/*`, and the object `vertex_service_account_json` | in, and out in `get` | no | `configurations` merged or replaced: **UNKNOWN** |
| MCP integrations | `/configurations/` + `client_secret`, `oauth_client_secret`, `custom_headers/*`, and the object `oauth_metadata` (:400, :428) | in, and out in `get` | no | same |
| Providers | `/key`, objects `/model_config` and `/credentials`, `/configurations/…` as above (:514) | out | no | not part of an update |
| Secret references | object `/auth_config` (:191-243) | in, and out with masks under `masked_…` names (live) | no | **UNKNOWN** |
| Auth settings | `/scim_token` (:456, :474), `/auth_settings/client_secret` | in and out | no | **UNKNOWN**. #135 sends back what the service shows, and refuses a change if that is a mask or nothing, also for a secret deeper in the settings |
| Organisation | object `/settings` in `get_info` (:180) | out | no | never show it |
| Plugins | `/credentials/*` (:503) | in, and out in `list` | no | no update |
| Integration models | `/models/*/configurations/custom_headers/*` | in and out | no | not listed by the SDK |
| Configs | anything in `/config`: `api_key`, service accounts, headers | in and out | no | see below |
| Guardrails | webhook headers and keys in `/checks/*/parameters` | in and out | no | see below |
| Audit logs | `/request_body`, `/request_headers`, `/query_params` | out | no | not redacted by the service (`gw/audit_logs.rs:28`) |

Rules to follow:

- `/key` of an integration: `WhenUnchanged::LeaveOut`.
- Secrets inside `configurations`, `auth_config` and `auth_settings`: `WhenUnchanged::Refuse` until the merge question has a live answer. A change of a URL beside an unseen secret could otherwise erase the secret. #125 is less strict where that is safe: a secret of an integration that the service shows goes back, and a mask or a missing one stops the change.
- Whole objects: `.secret_at("/auth_config", …)` hides an object as one value (`resource/run.rs:1389`), so this works for output. There is no flag for an object that is secret; such values come with `--file`.
- `configs`: decode the text first (quirk 1). Then the shared guess at secret names covers `api_key` and similar. While it is one text, **nothing in it is hidden**. #128 hides more than the guess does: every text in a config whose name is not known to be harmless. On a real tenant, the list and the versions had right totals, and the newest version came first.
- `guardrails`: declare `/checks/*/parameters/headers`; whether the pointer form covers each evaluator needs a check against `guardrail-checks`. #129 hides more: every text of a check that the vendor does not describe as harmless.
- Audit logs: never show the three fields, in any format. Show that they exist.
- `/masked_key` and `/masked_api_key` are fingerprints, safe to show, and must never be sent back.
- `/secret_key` and `/secret_path` of a secret reference are *names* in the vault. So is `/secret_mappings/*/secret_key` of integrations, MCP integrations and providers. Declare `.public_at("/secret_key")` and `.public_at("/secret_mappings/*/secret_key")`, or they are hidden and an export cannot be imported.

## 5. Quirks that lose data or mislead

1. **A config does not round-trip.** `get` answers `config` as JSON inside a text (g1:11012). create (g1:10675) and update (g1:11405) take an object. An exported file would be refused on import. Decode it in the `get` call; if it is not valid JSON, fail.
2. **A provider does not round-trip.** `rate_limits` is a list when read (g6:11671) and one object when written (g6:12083). With more than one entry, an update of that field must be refused.
3. **A deployment does not round-trip.** `is_default` and `allow_all_workspaces` are 0 or 1 when read and booleans when written (g1:14122, g1:15334). Taking workspaces away needs `remove_workspaces_allowed`, so a shorter list probably removes nothing.
4. **Writes answer with a receipt**, not the item: `{id, slug, version_id}` or `{success, data: {version_id}}` (g1:3590, g1:10780, g7:6778). Shown as it is, the user sees an item with most fields empty.
5. **Lists that stop early.** The SDK sends no page for `providers`, `guardrails`, API keys and MCP integration capabilities, although the specification has pages (100 by default). Use `list_with_total`, so that a short answer is an error. Provider lists were seen to report a larger total than they returned (old CLI). Whether every answer has a total: **UNKNOWN**.
6. **Audit logs have pages,** which neither the SDK nor the specification of the AI Gateway says. Found in #136 on a real tenant (read only, 2026-12-23): 50 entries unless asked otherwise, `current_page` from zero, `page_size` up to 100 by the vendor's Portkey specifications (`contracts/vendor/portkey-access` and `portkey-mcp-tags`, `/audit-logs`), and a total for the whole window. 429 entries came in five pages, the newest first, each once. `organisation_id`, which those documents call required, is not needed. The SDK cannot ask for a page.
7. **`set-workspaces` can take access away.** With `override_existing_workspace_access: true`, bindings that are not named are dropped (live). Always send `override_existing_workspace_access` explicitly. For `global_workspace_access`: if `--global-access` was not typed, read the current value with `get_workspaces` (for MCP integrations, `get`) and send that back, with its limits, or leave the field out if it is null or missing. Never default it to false: that takes access from every workspace that relies on it. If the flag turns it from true to false, ask first and say so in the plan.
8. **`create_default_provider` defaults to true** (specification), so binding a workspace can also create a provider. Say so in the plan and always send the field.
9. **`set-models` is not a replacement,** though the old help said so. A new integration for the OpenAI catalog starts with all models allowed and the default ones on (live).
10. **Deleting a deployment archives it.** `status: archived` in an update does the same. Whether it stays in the list, and whether `status: active` brings it back: **UNKNOWN**. Rate and usage limits also have an archived state, so their deletes may be the same: **UNKNOWN**.
11. **HTTP 403 with code `AB03`** means a missing grant, on the workspace scope for the data plane and on the tenant root for the admin plane. For `mcp-servers create` it can also mean the MCP integration is not enabled in that workspace (live). The same holds for `providers create` and the integration (live, 2026-12-23).
12. **`AB01` when an integration is created** covers three causes: the host is not on the egress allowlist, no credential was given, or the host is unsafe or cannot be resolved (live). Name all three in the error. For `configs create` it came with a target that named a provider which was not in the workspace (live, 2026-12-23).
13. **One slug, several providers.** Another integration, or an archived provider, can have the same slug (old CLI). Match on `integration_id` too.
14. **Catalog slugs differ by tenant**, such as `openai` and `open-ai` (live). `resolve_provider_id` (`gw/integrations.rs:224`) takes the first match without case; do our own lookup and refuse two matches.
15. **API key calls carry no workspace** for get, update, delete and rotate, though the specification requires one. Whether the service accepts that today: **UNKNOWN**. Take `--workspace` anyway, so the command does not change if the SDK adds it.
16. **Unknown fields are kept** in answers (`extensions`), but the strict request bodies refuse them. So a field the API adds later appears in `export` and then makes `import` fail. Remove fields that only the API sets.
17. **`reset_usage` is an order, not a setting** (API keys, providers), and so is `override_existing` (deployments). Never fill them from the current item.

## 6. Old commands to new

All 76 old commands of this area. New commands start with `scm airs gateway`. The aliases `ls` and `rm` stay.

| Old, after `airs gateway` | New |
|---|---|
| `admin-guardrails list/get/create/update/delete` (5) | same words |
| `admin-guardrails mcp-servers list/sync/upsert` (3) | `admin-guardrails list-mcp-servers`, `sync-mcp-servers`, `set-mcp-server` |
| `api-keys service list/get/create/update/delete/rotate` (6) | `service-api-keys …` |
| `api-keys user list/get/create/update/delete/rotate` (6) | `user-api-keys …` |
| `audit-logs list` (1) | same words |
| `configs list/get/create/update/delete` (5) | same words |
| `configs versions` (1) | `configs list-versions` |
| `deployments list/get/create/update/ping` (5) | same words; the credential change becomes `rotate-credentials` |
| `deployments archive` (1) | `deployments delete`, with a warning that it archives |
| `egress-allowlist list/get/create/update/delete` (5) | same words |
| `guardrails list/get/create/update/delete` (5) | same words |
| `guardrails catalog` (1) | `guardrail-checks list` |
| `integrations list/get/create/update/delete` (5) | same words |
| `integrations providers` (1) | `ai-providers list` |
| `integrations models list/set` (2) | `integrations list-models`, `set-models` |
| `integrations workspaces list/set` (2) | `integrations list-workspaces`, `set-workspaces` |
| `mcp integrations list/get/create/update/delete` (5) | `mcp-integrations …` |
| `mcp integrations capabilities list/set` (2) | `mcp-integrations list-capabilities`, `set-capabilities` |
| `mcp integrations metadata` (1) | `mcp-integrations show-metadata` |
| `mcp integrations workspaces list/set` (2) | `mcp-integrations list-workspaces`, `set-workspaces` |
| `organisations self get/update` (2) | `organisation get/update` |
| `organisations info` (1) | dropped as a command; its safe fields join `organisation get` |
| `organisations auth-settings get/update` (2) | `auth-settings get/update` |
| `plugins list/create` (2) | same words, plus `get` |
| `providers list/get/create/update/delete` (5) | same words |

Elsewhere: `gateway scopes …` is `scm iam scopes` (done). `gateway inference`, `telemetry` and `workspaces`, and the dropped `report`, are in the other gateway document. `workflows gateway-provider-onboard` stays a workflow and needs issues 1 to 4 below.

Every changed wording needs an entry in `old_wordings.rs`. Any old flag that takes a secret on the command line is dropped for `--…-stdin`, `--…-file` or `--file`.

## 7. What the shared implementation cannot express today

Checked against `crates/scm-cli/src/resource/{describe,mod,api,run,import}.rs`.

1. **Receipts.** `create` and `update` show the answer if it is an object that is not empty (`answer_or`, `run.rs:1630`). Needed: a way to say "the answer is a receipt", then read the item again by its ID. If only that read fails, say the change was made. Affects most resources here. **Done in #124:** `.answers_with_receipt`, which also fails if a change lost a field that it did not name.
2. **Two one-time secrets in one answer.** `shown_once` allows one pointer per command (`check.rs:138` refuses two) and `save_secret` writes one text. Deployments need two. **Done in #134:** `.shown_once` can be repeated, and `.saved_beside` adds the user name.
3. **The tenant ID and the workspace in a body.** `.prepare` is a plain function without the client (`mod.rs:442`). create bodies need `organisation_id` or `workspace_id`, and the typed body is checked before the call closure could add them. Needed: `prepare` also gets the client value. **Done in #124:** `.prepare_with`.
4. **`--workspace` by name or slug.** The closure is not async and gets the text as typed. These calls need a UUID. The other gateway document asks for the same shared resolver.
5. **Different shapes for reading and writing** (quirks 1 to 3). Can be done today inside the list and get calls by answering `JsonValue`. The cost is that the debug check of field pointers against SDK types no longer helps, so test these by hand.
6. **Repeated filters.** A filter takes one value or is a switch (`check.rs:67`). `--tag a=b --tag c=d` is refused. One `--tag` works today. **Done in #84:** a flag with `ArgAction::Append` can be repeated.
7. **Flags for maps.** No field kind for `key=value` (tags, custom headers, credentials). `--file` works meanwhile.
8. **Decimal numbers.** `Field::integer` is `i64`. `credit_limit`, `alert_threshold` and rate-limit `value` may be decimals in the SDK. Use `only_in_file`, or add a number kind. **Done in #138:** `Field::number`.
9. **Lists inside an action.** No `--limit`, no pages, no check against a total. Bindings, capabilities and entities can be cut short without a word. Each action must check the total itself, or the shared code gets a helper. **Done in #126** for integrations: `State::new` in `gateway/item_lists.rs`.
10. **A plan that needs a request.** `.plan` sees the item and the flags, not the client. `set-workspaces --remove-others --dry-run` cannot name the bindings it would drop. **Done in #126** with commands written by hand. `gateway/item_lists.rs` has the steps that they share. Since #129 they work for the lists of any item, which a `Holder` describes, so #132 can use them for `mcp-integrations`.
11. **A list without `get`, and required filters.** Both needed for audit logs, hence the hand-written command.
12. **An item with a name and a slug.** `Identity` has one name. Integrations, providers and MCP integrations are usually called by slug. Same gap as for workspaces.
13. **A change from a file.** `update` takes `--file` only with `.update_from_file` (#85), which is for resources with neither `replace` nor `import`. A field that only a file can set, such as `checks` or `config`, is changed with `import` where `.replace` is not offered.

Not gaps: hiding an object, `list` leaving fields out, a singleton, delete warnings, page numbers from zero.

## 8. Decisions needed

| # | Question | Recommendation |
|---|---|---|
| 1 | API keys: one resource or two? | Two, `service-api-keys` and `user-api-keys`. The API has separate calls and lists, and an ID does not say which kind it is |
| 2 | `mcp integrations` or `mcp-integrations`? | `mcp-integrations` and `mcp-servers`, one level less. The old `airs mcp` was something else, the MCP service, which is left out |
| 3 | What does `set-workspaces` do with bindings that are not named? | Keep them. `--remove-others` drops them, after a question that names them. The old default dropped them |
| 4 | `deployments archive` or `delete`? | `delete` with a warning. No second word for one call |
| 5 | How are two one-time secrets saved? | One JSON file with both values and the username, mode 0600, through the one `--secret-output`. Two flags are easy to half-forget, and the secrets cannot be read again |
| 6 | Create an API key or a deployment through `import`? | No, as the shared code already does: the secret would be lost |
| 7 | Show audit request bodies and headers? | Never. No switch for it either |
| 8 | Lists that are cut short, until the SDK has pages | An error with both numbers. The SDK is asked for pages on providers, guardrails, API keys and MCP capabilities (scm-sdk-rs #14) |
| 9 | Secrets inside a changed `configurations` object | Refuse unless given again, until a live check shows the API merges |
| 10 | Which new clients? | Secret references and MCP servers now, usage and rate limits after parity. Not access policies, log exports, model pricing |
| 11 | Ask before `auth-settings update`? | Yes, always, with `--force` to skip it. It can lock people out. An update normally does not ask, so note the exception in DESIGN |
| 12 | Keep `guardrails` and `admin-guardrails` apart? | Yes. Different access, different paging. Say in both helps when to use which |
| 13 | `organisation` or `organisations`? | `organisation`: there is one. British spelling as in the API |
| 14 | Default for `create_default_provider` | Do not change the API's default, but always send it and name it in the plan. #125 and #126 send false unless `--create-default-provider true` is given |

### Fields that the SDK needs and the service can leave out

The service leaves out what nobody has set (live, 2026-12-23, with a guardrail). The table has what SDK 0.13.0 insists on in an answer, although a request need not have it (#187). "Null" means that null is enough for the SDK, but not that the field is missing.

| Resource | Needed in the answer of `get` | In that of the list | What `scm` does |
| --- | --- | --- | --- |
| `guardrails` | `checks` and their `parameters`, `actions`, `feedback` in `on_success` and `on_fail`, `organisation_id` | `organisation_id` | Reads `get` once more without the types. The service sets `organisation_id` by itself. Since 0.13.0 the SDK reads an answer without `is_enabled`, `deny`, `async` or `sequential` (#197), but not with null for one of them |
| `admin-guardrails` | Only what the service sets, such as `owner_id` | The same | Reads `get` once more too, because the actions are the same |
| `providers` | `rate_limits`; null: `note`, `expires_at`, `usage_limits` | Nothing | Reads `get` once more |
| `integrations` | Null: `description`, `workspace_id` | The same | Reads both once more |
| `mcp-integrations` | `configurations`; null: `description`, `workspace_id`, `secret_mappings` | `configurations` | Reads both once more. `configurations` of another type than an object or a text is an error: a secret in it could not be found |
| `usage-limits`, `rate-limits` | `organisation_id`, `workspace_id` | The same | Nothing: `scm` always sends the workspace, and the service sets the other |
| `service-api-keys`, `user-api-keys`, `configs`, `mcp-servers`, `secret-references` | Nothing | Nothing, but some need a total | Nothing more |
| `deployments`, `plugins`, `organisation`, `auth-settings` | Several | Several | Read once more since #134 and #135 |

## 9. Issues, in order

Each adds its old wordings, grammar entries, docs page and tests. "Live check" needs the user's permission and a test tenant.

1. **Gateway connection and `egress-allowlist`.** Feature `gateway`, facade on the apps host, TSG ID in the client value. **Done in #124.** The `gateway` feature was on already.
2. **Shared: receipts and `prepare` with the client** (section 7, points 1 and 3). Tested with the resource probe. **Done in #124.**
3. **`ai-providers` and `integrations`** with all secrets. Errors for `AB01` and `AB03`. **Done in #125,** which refuses what could lose a secret. Live check: `key` stays when it is left out, because `masked_key` was the same (2026-12-23). Still open: what happens to `configurations` when left out, what a read has in the place of a secret, and which page is the first.
4. **Actions of `integrations`:** models and workspaces. Section 7, points 9 and 10. **Done in #126,** and in #189 for global access that nobody has set, which is null (live, 2026-12-23). A change that leaves it out leaves it null (live, 2026-12-24).
5. **`providers`.** Needs the shared workspace resolver from the workspaces issues. **Done in #127.** An ID works also if the list is cut short. On a real tenant, the lists of ten workspaces were whole, with right totals, and no provider had a limit. Live check, still open: whether a change keeps the credentials, and what `reset_usage` means in an answer.
6. **`configs`** and `list-versions`. Decoding and round-trip test. **Done in #128.** A new config and `delete` work (live, 2026-12-23). Live check, still open: whether a change keeps what it leaves out, what makes a version, which statuses there are, what `delete` does, and whether `virtual_key` is a secret.
7. **`guardrail-checks`, `guardrails`** and their MCP mappings. **Done in #129.** The mappings share `item_lists.rs` with the lists of an integration. Live check of 2026-12-23: the service adds `failOnError: true` to the parameters of `default.contains`, and leaves out what nobody set, such as `async` and `is_enabled`. Still open: whether a change keeps what it leaves out, whether the ID in the catalog is always the one that a check takes, and whether the list has a total.
8. **`admin-guardrails`** and mappings, reusing 7. **Done in #130.** `guardrails.rs` describes both kinds, and `Kind` in `guardrail_mcp_servers.rs` has the calls for the mappings. Live check, still open: all that is open for 7, whether one kind shows up in the list of the other, what `workspace_id` filters, whether the list has a total, and whether a new one checks anything before it is chosen in the settings of the tenant.
9. **`service-api-keys` and `user-api-keys`** with `rotate` and `reset-usage`. **Done in #131.** Live check of 2026-12-23, with service API keys: `create`, `update`, `rotate` with a time, `reset-usage` and `delete` work without a workspace, `defaults.allow_config_override` can be read, and after the first change the top of the answer has fields that nobody sent. Still open: whether the list has a total, whether a change keeps what it leaves out, whether `rotation_policy` can be read, how long a transition is without a time, and what a second rotation does.
10. **`mcp-integrations`** and its actions. **Done in #132.** Both kinds of integration share `integration_settings.rs` and `integration_workspaces.rs`. Live check, still open: whether a change keeps what it leaves out, whether `set-capabilities` keeps what it does not name, whether the list of capabilities has a total and shows the disabled ones, and in which form the workspaces come.
11. **`mcp-servers`** and its actions. Needs 10 to be useful. **Done in #133.** It shares the capabilities with 10 (`Offer` in `mcp_integration_capabilities.rs`). Live check, still open: whether a change keeps what it leaves out, whether `test` changes anything, whether a capability that is off in the integration works here, whether `set-users` replaces the list, whether a user ID is always a UUID, whether the service drops a setting of a user that is like the default, and whether `list-connections` has everybody.
12. **Shared: several one-time secrets, then `deployments`** (section 7, point 2). **Done in #134.** Live check, still open: whether a change keeps what it leaves out, whether an archived one stays in the list and can come back, whether `remove_workspaces_allowed` works, whether `workspaces_allowed` has slugs and an empty one means every workspace, as the vendor's documents say, whether the private link proxy hides the address of the gateway, where a rotation has the secrets, whether the old ones stop at once, and what becomes of the default before.
13. **`organisation`, `auth-settings`, `plugins`.** **Done in #135.** `.asks_before_change` makes a singleton ask. Live check, still open, and first read only: where each field is, whether `get_info` needs other access than `get_self`, whether the service shows `scim_token` and `client_secret`, in the clear or as a mask, and what it shows if there are none, whether a change keeps what it leaves out, what an empty list of domains means, and whether an integration can have two plugins.
14. **`audit-logs list`.** Shares its time flags with telemetry. **Done in #136,** with `--user-id`, `--method` and `--action` as local filters. Read from a real tenant: 429 entries, with the documented fields and no others. Still open: how far back they go.
15. **`secret-references`.** **Done in #137.** Live check, still open: whether a change keeps the parts of `auth_config` and the workspaces that it leaves out, whether any answer has `allowed_workspaces`, whether the list has a total, and whether `delete` is refused while an integration names the reference.
16. **`usage-limits` and `rate-limits`.** Decimal field kind. **Done in #138.** `gateway/limits.rs` has what both share. The IDs are taken for UUIDs, as in the SDK's recorded answers. Live check, still open: whether a cost is in cents or dollars, whether a change keeps what it leaves out, what a limit of 0 does, whether whoever has used up a limit goes on after it is raised, whether `delete` archives, whether a new one needs `organisation_id`, and whether a reset takes an entity off the list.

`workflows gateway-provider-onboard` can start after 5. Parity for this area was reached after 14, and #143 checked it.
