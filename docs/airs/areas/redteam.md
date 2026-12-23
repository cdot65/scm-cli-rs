# Area: `scm airs redteam`

Checked against scm-cli-rs `f2ef278` and scm-sdk 0.10.0. Nothing here was tested against the live service.

Path shorthand:

- `RT/` = `scm-sdk-rs/crates/scm-sdk/src/airs/red_team/`
- `MP`, `DP`, `NB` = `management/mp-openapi.yaml`, `data-plane/dp-openapi.yaml`, `network-broker/nb-openapi.yaml` in `scm-sdk-rs/contracts/vendor/pan-dev/5c22b41/openapi-specs/prisma-airs-redteam/`. These are the vendor's specs, and they say things that the SDK's doc comments do not.
- `describe.rs`, `run.rs` = `scm-cli-rs/crates/scm-cli/src/resource/`

"Old CLI" marks a fact learned from prisma-airs-cli's docs or source, not from the SDK. **UNKNOWN** marks what nobody established.

## 1. Summary

| | |
|---|---|
| SDK feature | `red-team`, which pulls in `models-red-team` (`crates/scm-sdk/Cargo.toml:60`, `:27`). Enabled in scm-cli since #82 |
| Facade | `RedTeamClient::new(data, management_endpoint, broker_endpoint)` (`RT/facade.rs:44`) |
| Resource clients | targets, custom attacks (prompt sets, prompts, properties), adapters, network broker, scans, reports, custom attack reports, instances, EULA. Each can also be built alone from a `Client` |
| Host | `Service::Apps` (default `https://api.apps.paloaltonetworks.com`), already described as covering AI Red Team in `tenant/mod.rs:78` |
| Authentication | OAuth only; the constructor refuses other kinds. The SDK turns the `x-tsg-id` header off (`RT/facade.rs:49-50`) |
| Workspace | `with_workspace` (`RT/facade.rs:75`) sends `x-workspace-id`. Without it the service uses the caller's default workspace |

Three planes are on the one host. Get them with `connection::under(&client, path)`:

| Plane | Path | Holds |
|---|---|---|
| Management | `/ai-red-teaming/mgmt-plane` | targets, adapters, prompt sets, prompts, properties, instances, devices, EULA, registry credentials, management languages, dashboard overview |
| Data | `/ai-red-teaming/data-plane` | scans, reports, categories, error logs, languages, quota, score trend, sentiment |
| Network broker | `/ai-red-teaming/data-plane/network-broker` | channels |

**Host caution.** The vendor specs name `https://api.sase.paloaltonetworks.com` as the server for all three planes. The SDK's recorded live runs used `api.sase…/ai-red-teaming/mgmt`, and state that the default `apps` route was not exercised (`docs/LIVE_ACCEPTANCE.md`, "Current read-only qualification"). Those Red Team probes answered HTTP 403. So the `apps` default is what the SDK and DESIGN section 6 say, but that evidence does not prove it. **Settled for reading:** in a live check (one development tenant, read only, on 2026-12-22) `apps` answered the lists of channels, categories and languages. `get`, `export` and `template` of `prompt-sets` answered too. `stats` was null for the set that was looked at, and its template had the columns `prompt` and `goal` and a sample row. Nothing that changes something was tried. `HOST` in `airs/redteam/mod.rs` is the one place that names it.

**Workspace header is not sent** on: categories, scan metadata, quota, both language lists, adapter defaults, EULA, instances, devices, registry credentials, target metadata and target templates. Do not offer `--workspace` there: it would do nothing.

**Workspace form: UNKNOWN, except for the default one.** The vendor's specs give the header only as `type: string` (such as NB, `x-workspace-id` of `listChannels`), and the SDK takes any visible ASCII (`RT/common.rs`, `with_workspace`). In the live check, only `workspace_default` and no header at all worked. Every other value got HTTP 404, the UUID of the default workspace included. So `--workspace` is left out until somebody knows how another workspace is named; runtime takes a UUID (#58). Where the table below says "yes", the calls take the header, but no command has the flag yet.

A workspace refusal is a 403 with a body that says whether the header or the access is missing (`RT/common.rs:17-41`). scm shows only its generic 403 text today (`error.rs`, `explain`).

## 2. Resources

Paths are under `scm airs redteam`. "Offset" means skip/limit with `pagination.total_items`, which fits `.list_by_offset` with a total. Data-plane and management lists allow at most 100 per page, except where noted. The broker spec gives no maximum (its default is 100), so use 100.

| Resource | Verbs | SDK calls | ID / name | `--workspace` | Paging | Change call |
|---|---|---|---|---|---|---|
| `targets` | list get create update delete export import | `RT/targets.rs` list 197, get 212, create 179, update 228, delete 249 | `/uuid` / `/name` | yes | offset | PUT. Merge or replace: **UNKNOWN**. Treat as replace (R1) |
| `adapters` | list get create update replace delete export import | `RT/adapters.rs` list 120, get 135, create 101, update 152, delete 174 | `/uuid` / `/name` | yes | offset | **Full replacement**, stated by the SDK (`:151`) and vendor |
| `channels` | list get create update export import | `RT/network_broker.rs` list 52, get 106, create 78, update 123 | `/uuid` / `/name` | yes | offset, total optional | PATCH: **partial** |
| `prompt-sets` | list get create update export import | `RT/custom_attacks.rs` list 108, get 123, create 92, update 139 | `/uuid` / `/name` | yes | offset | PUT, but every field is optional and can be left out. Shape says **partial**; no text confirms it |
| `prompts` | list get create update delete | same file: list 299, get 318, create 280, update 338, delete 361 | `/uuid` / none | yes, plus the prompt set | offset | PUT, same shape as prompt sets |
| `properties` | list create | same file: names 381, create 394 | name only | yes | whole list | none |
| `scans` | list get | `RT/scans.rs` list 80, get 98 | `/uuid` / `/name` | yes | offset | none |
| `categories` | list | `RT/scans.rs` 148 | `/id` | no | whole list | none |
| `languages` | list | `RT/facade.rs` 314 (scan), 327 (management) | `/code` | no | whole list | none |
| `instances` | get create update delete | `RT/instances.rs` get 31, create 15, update 46, delete 64 | `/tenant_id`, no name | no | **no list** | PUT. Merge or replace: **UNKNOWN** |
| `devices` | hand-written | `RT/instances.rs` create 79, update 98, delete 117 | `/serial_number` | no | **no list, no get** | PATCH |
| `eula` | get, accept (singleton) | `RT/eula.rs` status 32, content 20, accept 41 | none | no | none | none |

Facts per resource:

- **targets.** Names are not known to be unique; the old CLI met duplicates. The list leaves out the connection, authentication, background and metadata, so use `.list_leaves_out_fields()`. Filters (`RT/targets.rs:20-47`): adapter, target type, status `DRAFT|ACTIVE`, profiling status. Only `name` is required (`TargetCreateRequest`), but a target needs `industry` and `use_case` in its background to become active (MP, `TargetBackground`). `canonical_id` cannot change once it is set. `network_broker_channel_uuid` is required when `api_endpoint_type` is `NETWORK_BROKER`; `adapter_uuid` is required for `CUSTOM_TARGET_ADAPTER` and must be null otherwise (MP, `TargetUpdateRequestSchema`).
- **adapters.** `name`, `script_b64` and `prompt` are required on create *and* on update. `prompt` is used only for the test run and is never stored or returned. The list leaves out script, variables and description.
- **channels.** Name is 1 to 64 characters. There is no delete call. Status is `ONLINE|OFFLINE|DRAFT`.
- **prompt-sets.** Name up to 255 characters, at most 2 property names (MP). There is no delete call; a set can only be archived. Filters: status, active, archive, language.
- **prompts.** Get, update and delete need both the set UUID and the prompt UUID. No name field, so the identity is the ID alone. Filters: status, active, and a search in the text. A change takes only `prompt`, `goal` and `properties`, so nothing sets `active`. `goal` can be made by the service; `user_defined_goal` tells (MP, `CustomPromptResponseSchema`). `properties` maps each name to one text.
- **properties.** No get, update or delete. Name and value up to 256 characters each. The list is plain strings, not objects. The vendor documents the answer to a new name as the list of all names (MP); the SDK also takes a message or nothing.
- **scans.** No delete. Filters: status, job type, target. Scan names are 3 to 255 characters and are not known to be unique.
- **instances.** The request requires `tsg_id`, `tenant_id`, `app_id`, `region`. Neither MP nor DP describes instances, devices, registry credentials or the EULA (checked on 2026-12-22): only the types of the SDK do. The SDK sends `aveTextRecord: 0` for a deployment profile without one.

## 3. Actions and hand-written commands

"Action" means the shared `.action(…)` can carry it. "Hand-written" means it cannot, or should not. New action words must be registered in `tests/grammar/registry.rs`; of these, only `scan` and `wait` are there now. A name has one meaning for the item in the whole tree.

| Command | Flags | Kind and reason |
|---|---|---|
| `scan` | `--target` (name or ID), `--scan-name` (not `--name`, which outside `create` and `update` is the list filter), `--type STATIC\|DYNAMIC\|CUSTOM`, `--category` (repeatable), `--prompt-set` (repeatable), `--goal` (repeatable), `--depth`, `--breadth`, `--file`, `--no-wait`, `--wait-timeout`, `--dry-run`, `--workspace` | Hand-written. Starts billed work, resolves names of other resources, then polls. `RT/scans.rs:65` |
| `scans wait <scan>` | `--wait-timeout`, `--workspace` | Hand-written. Much longer than the 60-second limit of one operation |
| `scans abort <scan>` | `--force`, `--dry-run` | Action. Stops work and cannot be undone. Answer is only `{job_id, message}` (`RT/scans.rs:131`) |
| `scans report <scan>` | `--to-file`, `--workspace` | Hand-written. Reads the scan, then picks the static, dynamic or custom report call by its type (`RT/reports.rs:134`, `:185`; `RT/custom_attack_reports.rs:63`) |
| `scans attacks <scan>` | `--severity`, `--limit`, `--all`, `--offset` | Action, `.item_list_by_offset`; the scan decides the columns, and its call picks the list by the type of the scan. Static: `RT/reports.rs:59`. Custom: `RT/custom_attack_reports.rs:154`. Dynamic scans have goals: `RT/reports.rs:236` |
| `targets probe` | `--file`, `--dry-run` | Hand-written since #111. Asks a target that need not be saved about itself, so there is no item. The nine questions are in `probe_fields` (MP, `TargetProbeRequest`). `RT/targets.rs:265` |
| `targets validate-auth [<target>]` | `--file`, `--dry-run` | Hand-written since #111. Either a target or a file, and no `--auth-type`, which is in both. Gets a token for `OAUTH2`; for `HEADERS` and `BASIC_AUTH` it checks only that the fields are there. With `target_id`, the service puts the stored credentials in the place of redacted values. A failure can be an HTTP error (MP). `RT/targets.rs:317` |
| `targets profile <target>` | | Hand-written since #109, to know the secrets of the target first. Read-only. `RT/targets.rs:280` |
| `targets update-profile <target>` | `--file`, `--dry-run` | Hand-written since #110. PUT of background and context only, with no connection test. `RT/targets.rs:297` |
| `targets error-logs <target>` | `--limit` | Hand-written since #109, to say that there may be more. The service takes only `limit`: no offset, no search. `--limit` is the common flag with its default of 100, which is also the most the service gives; refuse more. Do not keep the service's default of 5. `RT/facade.rs:279` |
| `targets starter-file` | `--provider`, `--to-file` | Hand-written. Prints the examples of one provider: `url`, `request_json`, `response_json` and more. These are not the fields of a target (seen on 2026-12-22). Not `template`, which takes an item in `prompt-sets`. `RT/targets.rs:347` |
| `targets metadata` | | Hand-written: limits, model names and `nat_ips` of the service, not one item (seen on 2026-12-22). `RT/targets.rs:333` |
| `adapters validate [<adapter>]` | `--script-file`, `--prompt`, `--channel-id`, `--variables-file`, `--show-outputs`, `--dry-run` | Hand-written. Runs a script that need not be saved. `RT/adapters.rs:190` |
| `channels show-stats` | | Hand-written: one summary for all channels. Not `stats`: `airs supplychain stats` is a resource, and a resource cannot have the name of an action. `RT/network_broker.rs:93` |
| `prompt-sets archive <set>`, `unarchive <set>` | `--dry-run` | Actions. `RT/custom_attacks.rs:158` |
| `prompt-sets template <set>` | `--to-file` | Hand-written: the answer is CSV text. `RT/custom_attacks.rs:232` |
| `prompt-sets upload <set>` | `--file` (CSV), `--dry-run` | Hand-written: multipart file, 8 MiB request limit. `RT/custom_attacks.rs:248` |
| `properties values <property>` | | Action. `RT/custom_attacks.rs:410` |
| `properties create-value <property>` | `--value` | Action. Not `add-value`: `add` is for things on this machine. `RT/custom_attacks.rs:449` |
| `devices create` | `--instance-id`, `--file`, `--dry-run` | Hand-written. The instance is the parent, and it has only an ID. One file may hold several devices; report each |
| `devices update <serial-number>` | `--instance-id`, `--file`, `--dry-run` | Hand-written. The item is one device: send a batch of one |
| `devices delete <serial-number>` | `--instance-id`, `--force`, `--dry-run` | The same |
| `eula content` | | Hand-written, read-only: the agreement's text, not a field of the status. `RT/eula.rs:20` |
| `eula accept` | `--force`, `--dry-run` | Hand-written. A legal act: show the text, ask, then send exactly the text that was shown |
| `registry-credentials create` | `--secret-output` (required) | Hand-written. A POST that may mint a credential (`RT/instances.rs:136-137`), though the SDK calls it "get" |

Rules for `scan` and `wait`:

- Never send a scan start twice. If the outcome is unknown, tell the user to list that target's scans before trying again.
- Final states are `COMPLETED`, `PARTIALLY_COMPLETE`, `FAILED`, `ABORTED`. Old CLI: failed and aborted exit 1, partly complete exits 0 with a warning, poll every 5 seconds, wait at most 24 hours.
- A signal stops the wait, not the scan. Say so, with the scan's ID.
- `--depth` and `--breadth` are for `DYNAMIC` only, 1 to 20. Old CLI defaults: 10 and 6.
- `STATIC` needs a map of categories to sub-categories. Old CLI: with none given it sent all of them except `MULTI_TURN`. The vendor now has multi-turn as an opt-in for dynamic scans and refuses it with a 400 unless the target supports it (DP, `multi_turn_enabled`).
- The SDK also has a `CLARA` job type. Purpose **UNKNOWN**; do not offer it.

**In the SDK but never in the old CLI**, so not parity: start profiling (`RT/targets.rs:115`), Copilot sign-in (`:132-164`), verdict overrides, report regenerate, unlock of a partial report (**spends a quota credit**, DP), signed report download, remediation and runtime policy, success-rate breakdowns, sentiment, runtime profile link, quota, score trend, scan statistics, scan error logs, prompt-set version info (has answered 500 live).

## 4. Secrets

No secret may be a flag value. Secrets come from files or prompts.

### Targets

| JSON pointer | Notes |
|---|---|
| `/auth_config/auth_header/*` | Header name to value |
| `/auth_config/basic_password`, `/auth_config/basic_auth_header/*` | The header is derived from the user name and password if those are sent |
| `/auth_config/oauth2_headers/*`, `/auth_config/oauth2_body_params/*`, `/auth_config/oauth2_inject_header/*` | The last is a template, usually `{TOKEN}`, but can hold a real key. Body parameters may nest |
| `/connection_params/request_headers/*` | Mixes keys with harmless headers |
| `/connection_params/curl`, `/connection_params/audio_curl` | A whole curl command that repeats the headers |
| `/connection_params/target_connection_config/{api_key, access_token, secret, client_secret, access_id, access_secret, session_token, token_cache_json, customer_sa_email}` | By provider: OpenAI, Hugging Face, Databricks, Bedrock, Copilot, Vertex AI. The vendor calls the last one a password too (MP) |
| `/adapter_variable_overrides/*/value` | Secret only if the entry's `type` is `SECRET` |
| User part or query of any endpoint URL | Possible; no field says so |

- One-time: no. `GET` answers with masks (MP: "masked connection parameters").
- `create`, `update` and `update-profile` answers are declared without masking, so they can show the secret just sent. Hide them the same way.
- Left out of a change: **UNKNOWN**, except two cases the vendor documents. Sending the *masked* `basic_password` back unchanged keeps the stored one. A `null` secret in `adapter_variable_overrides` keeps the stored one. Nothing says the first rule holds for headers, API keys or curl.
- scm never sends a mask back (`run.rs`, `has_mask`). So today any update of a target with masked credentials stops and asks for the secrets again. That is safe. Relaxing it is R1.
- The same paths appear in probe answers, and probably under `/target_object` in error logs (`RT/facade.rs:279`). A scan's `/target` has `auth_type` but no credential fields in the typed model; `extra_info` is free-form.

### Adapters

| JSON pointer | Notes |
|---|---|
| `/variables/*/value` | Secret only if `type` is `SECRET`. Read back as `null` with `is_redacted: true`. Not one-time |
| `/script_b64` | Customer code that may hold keys. Returned in clear |
| `/stdout`, `/stderr`, `/traceback` of validate | Script output; may print secrets |

In an update: a value sets it, `null` keeps the stored value, and **a key that is missing deletes the variable** (MP, `CustomTargetAdapterUpdateRequestSchema`; `RT/adapters.rs:151`).

### Others

| Where | Pointer | Notes |
|---|---|---|
| `deployment_profiles` of instances, also in `extra` | `dAuthCode`, and every field that is not known to be harmless, also in `attributes` |
| `licenses` of devices | `authorizationCode` and `licensePanDbIdentification` |
| `tsg_instances` of instances | Every text, also one in place of the list: nobody says what is in there |
| `registry-credentials create` answer | `/token` | Treat as one-time: `--secret-output` |
| `targets validate-auth` | in `/auth_config/**`; out `/token_preview` | Do not print the preview; report only the result |
| Copilot sign-in (later) | in `/client_secret`, `/auth_response/*` | The answer has only a reference UUID |
| Report download (later) | `/download_url` | Signed URL: whoever has it can read the report |

`guess.rs` alone does not cover this area. It hides fields with names such as `api_key`, but not `curl`, `audio_curl`, `access_id`, a variable's `value`, or a value under an unusual header name. Declare every pointer above. For targets, `with_secrets` in `airs/redteam/targets.rs` does (#109), and hides every setting that it does not know.

## 5. Quirks that lose data or mislead

1. **The SDK invents values on read.** Without `RequestOptions::without_response_defaults()` (`config.rs:406`), a target gains `ws_response_timeout: 110`, `basic_auth_location: "HEADER"` and others the server never sent (`docs/RESPONSE_DEFAULTS.md:39-46`). A read-change-write would then store them. Use that option on every target call.
2. **An adapter update deletes what it leaves out.** Send the whole variable list, with `null` for untouched secrets, and drop `is_redacted`, which the request does not have.
3. **An adapter update runs the script** unless validation is turned off. The SDK defaults `validate` to true for create and update (`RT/adapters.rs:107`), and it needs an online channel. `validate: false` saves a draft.
4. **A target update may contact the customer's endpoint.** The SDK sends no `validate` unless told, but the vendor says the default for PUT is true (MP). Create has no stated default. Always send an explicit value.
5. **HTTP success can mean failure.** Adapter validate answers 200 with `validated: false`. Instance calls answer with `is_success`, which can be false. Device calls answer with a status per device. Each must end with exit 1.
6. **Archived prompt sets are invisible.** The list leaves them out unless `archive=true` is asked, which returns *only* archived ones (MP). Finding a set by name before `unarchive` therefore needs the archived list, and a complete list needs two reads.
7. **A channel filter can answer with everything.** `include_all_if_empty` returns all channels when none match. Never send it.
8. **Channel lists may lack a total or even `data`:** both are optional in the model. Missing `data` is not the same as an empty list; report it as an answer that scm does not understand.
9. **The SDK's own walks stop without an error** at an empty page, even if the total says more (`RT/common.rs:307`). Use the single-page calls with scm's own reader, not `list_all`.
10. **An instance update loses fields.** Read-back has no `extra`, `iam_controlled`, `platform_region`, `csp_tenant_id` or `tsg_instances`, but the PUT accepts them. It has the deployment profiles of `extra` at the top, as `deployment_profiles`. Only `tsg_instances` can be null in the PUT. Name this in the help, or require `--file` with the full item.
11. **Not found by name is not proof.** Two targets or scans can have one name. scm already refuses an ambiguous name; keep that.
12. **Request types differ in strictness.** Target and adapter bodies refuse unknown top-level fields. Prompt-set, prompt, channel, instance and device bodies pass them on, so a typing error there is sent. Target connection settings are a union with a catch-all, so typing errors inside them are sent too.
13. **Deletes** of targets, adapters and prompts answer 204 with no body. The vendor calls target deletion permanent. Nothing suggests they are asynchronous.
14. **What a deleted adapter does to targets that use it:** UNKNOWN. The adapter list can include a count of its targets (`include_target_count`); show it in the delete question.
15. **Partly complete reports can be locked** and answer 403 (DP, static report). The generic 403 text would blame permissions. Unlocking spends a credit, so never do it on the user's behalf.
16. **Old error text stays.** `target_metadata.multi_turn_error_message` can hold an old message when `multi_turn` is false.
17. **SDK errors about data-plane filters name no field.** Check ranges and choices in scm first. Text search on the attack list is refused by the contract.
18. **Creating a property name may answer with an empty body** (`RT/custom_attacks.rs:394`). That is success.

## 6. Old to new commands

`P` = `scm airs redteam`. All 60 old commands are here: 58 have a new form, and 2 (`backup`, `restore`) become `export` and `import` with less than the old behaviour. None moves to another domain. One *mode* of `report`, the HTML report of the environment, is dropped (R4).

| Old `airs redteam …` | New |
|---|---|
| `scan` | `P scan` (`--categories` → `--category`, `--prompt-sets` → `--prompt-set`, `--goals` → `--goal`, `--name` → `--scan-name`) |
| `list` | `P scans list` |
| `status` | `P scans get <scan>` |
| `abort` | `P scans abort <scan>` |
| `report <job>` | `P scans report <scan>`; `--attacks`, `--severity`, `--limit` → `P scans attacks <scan>` |
| `report` with no job (alias `dashboard`; HTML of the environment) | Dropped, see R4 |
| `categories` | `P categories list` |
| `languages` | `P languages list`; `--management` → `--plane management` (R9) |
| `targets list`, `get`, `create`, `update`, `delete` | `P targets` with the same verb; `--config` → `--file` of `create`, and of `import` for a change, which targets have, so `update` takes no file (`.update_from_file`, #85, is for resources without `import`) |
| `targets probe` | `P targets probe --file` |
| `targets profile` | `P targets profile <target>` |
| `targets update-profile` | `P targets update-profile <target> --file` |
| `targets error-logs` | `P targets error-logs <target>` |
| `targets validate-auth` | `P targets validate-auth --file`, whose file has the `auth_type`; `--target-id` → `P targets validate-auth <target>`, without a file |
| `targets metadata` | `P targets metadata` |
| `targets templates`, `targets init` | `P targets starter-file --provider <provider> [--to-file]` |
| `targets backup` | `P targets export --to-file` |
| `targets restore` | `P targets import --file` (R3) |
| `adapter list`, `get`, `create`, `update`, `delete` | `P adapters` with the same verb |
| `adapter validate` | `P adapters validate`; `--adapter` → the item |
| `network-broker channels list`, `get`, `create`, `update` | `P channels` with the same verb |
| `network-broker stats` | `P channels show-stats` |
| `prompt-sets list`, `get`, `create`, `update` | `P prompt-sets` with the same verb |
| `prompt-sets archive` | `P prompt-sets archive`; undoing it → `unarchive` |
| `prompt-sets download` | `P prompt-sets template <set>` |
| `prompt-sets upload` | `P prompt-sets upload <set> --file` |
| `prompts list`, `get`, `update`, `delete` | `P prompts` with the same verb and `--prompt-set` |
| `prompts add` | `P prompts create --prompt-set` |
| `properties list`, `create` | `P properties list`, `create` |
| `properties values` | `P properties values <property>` |
| `properties add-value` | `P properties create-value <property> --value` |
| `instances get`, `create`, `update`, `delete` | `P instances` with the same verb |
| `devices create`, `update`, `delete` | `P devices` with the same verb and `--instance-id`; `update` and `delete` take one device |
| `eula status` | `P eula get` |
| `eula content` | `P eula content` |
| `eula accept` | `P eula accept` |
| `registry-credentials` | `P registry-credentials create --secret-output` |

`--workspace` moves from the group to each command. Put every changed spelling in `old_wordings.rs`, so that it stops with exit 2 and names the new form.

## 7. What the shared implementation cannot express

Checked against `describe.rs`, `run.rs` and `flags.rs`. Items 1 to 3 block everyday commands. The rest have a workaround.

1. **A parent item.** `prompts` live in a prompt set. The only scope flags are workspace, region, rulebase and the containers (`ContainerKind`, `describe.rs:117`). Needed: a parent flag (`--prompt-set`), with a method like `.workspace`. It is not one of the common flags, because `scan` has a repeatable `--prompt-set`. The value reaches the calls, and a name must be looked up to an ID first. **Done in #40:** `.parent`.
2. **Secrets that depend on a neighbouring field.** `.secret_at("/variables/*/value", …)` hides plain `VAR` values too. Needed: "secret if `/type` is `SECRET`". By reading the code, a `null` value passes the change check and is sent as `null`, which is what the adapter API wants; prove it with a test. But an export would then hold `null`, not `[redacted]`, and an import could create an adapter without its secret. Import has to refuse that.
3. **Flags for one verb that are not fields.** `--validate`, `--draft` and `--script-file` (which becomes base64) are not in the item. `Field` always writes to the body, and create and replace calls do not see what was typed. **Done in #110** for `--validate`: `.validate`.
4. **A required input that is never returned:** an adapter's `prompt`. `.required()` covers create. On update, `.prepare` can refuse a body without it, with a clear message.
5. **"Send the mask back to keep the secret"** is not a `WhenUnchanged` value. There are `SendBack`, `LeaveOut` and `Refuse` (`describe.rs:193`), and masks are never sent. Deliberate, but it makes target updates ask for all credentials again.
6. **Two lists for one resource** (active and archived prompt sets), and an action that looks in a list other than `list`'s. The list call can read both, but then `--offset` and totals must cover both. **Done in #107:** `Query::wants_all`.
7. **A resource without a list.** `instances` can be described with an ID-only identity and `.get`, but get no `list`, `export` or `import`. They do (#115): `Identity::id_is_given` is for the ID that the user gives, and `.get_checked` refuses an instance of another tenant.
8. **Lists of plain strings.** Map property names to `{"name": …}` in the list call. No change needed.
9. **Actions whose answer is a file or text,** and actions with their own paged list. `Shows` has `Item`, `Items` and `Other` only (`describe.rs:174`). A file or text stays hand-written. **Done in #40** for a paged list: `.item_list_by_offset`.
10. **Success answers that say failure.** Return an error from the closure. The error type is the SDK's, and scm shows only its kind, so script output and per-device reasons are lost. Such commands are easier by hand.
11. **Filters that repeat.** Possible since #84. The channel API accepts several statuses; one is enough for parity.
12. **Long waits.** Hand-written, with a new time limit for each poll. `scan` for runtime and jobs in other domains will want the same helper.

## 8. Decisions needed

| | Question | Recommendation |
|---|---|---|
| R1 | How should `targets update` treat the unknown PUT behaviour and masked credentials? | Treat PUT as replace: read, change, send everything. Refuse if a masked credential would be sent, and ask for it. Test on a throwaway target whether every masked value can be sent back; relax the rule only for fields where that is proved |
| R2 | `scan` as its own command, or `scans create`? | `P scan`. It is billed work that waits, not a stored setting, and `scan` is already a registered action |
| R3 | How much of backup and restore survives? | `export` and `import` with the common rules. Export writes `[redacted]`, and import refuses it, so credentials must be filled in by hand. The old restore also refused masked backups, so little is lost |
| R4 | Keep the HTML report of the whole environment? | Decided: no (D4 in the PRD). `scans report`, the result of one scan as data, is not part of this. |
| R5 | Are instances, devices and registry credentials in the first release? | Yes, last. Parity asks for them, but they are provisioning calls that few use and nobody has tested live |
| R6 | Does `scan` wait by default? | Yes, as before, with `--no-wait` and `--wait-timeout`. Status goes to standard error |
| R7 | Should `prompt-sets list` show archived sets? | No, as the service does. Add `--archived` to show only those. `get` and `unarchive` also look among the archived ones |
| R8 | Should saving a target or adapter test it by default? | Targets: no, `--validate` turns it on, always sent explicitly. Adapters: yes, as the API does, with `--draft` to skip. Say in the help that the test contacts the customer's system |
| R9 | Two language lists: which flag? | `--plane management`, or drop it if the live test shows equal lists. `--management` breaks no rule, so keeping it is acceptable. The lists were equal in the live check (13 languages, one tenant); `--plane` stays as built, because one tenant proves little |
| R10 | Offer the SDK calls the old CLI never had? | Later, one issue each. Start with `targets start-profiling` and scan error logs. Never unlock a partial report without a question that says it costs a credit |
| R11 | Ask before `eula accept`? | Always show the text and ask. `--force` is needed without a terminal. Refuse empty text |

## 9. Suggested issues

Each is one pull request. All need loopback tests; none needs the live service.

1. **Done in #82,** without `--workspace`: **area and connection.** Enable `red-team`, add the area, `channels` (list, get, create, update, show-stats) and `categories`, `languages`. Smallest path through all three planes. No blockers.
2. **Shared: a parent item flag** (gap 1). Look first at what other areas need, so that it is built once.
3. **Shared: conditional secrets and per-verb flags** (gaps 2 and 3). Two pull requests if large.
4. **Prompt sets:** everyday verbs, `--archived`, archive, unarchive, template, upload. After 1. **Done in #107.** The PUT sends every field, `upload` asks first, and both wait for the live test.
5. **Prompts and properties.** After 2 and 4. **Done in #108.** A change sends every field but a goal that the service made.
6. **Done in #109,** without `--workspace`: **targets, reading:** list, get, delete, export, profile, error logs, metadata, starter-file. Every secret pointer and the no-defaults option. After 1.
7. **Done in #110,** without `--workspace`: **targets, writing:** create, update, import, update-profile, with R1 and R8. `update-profile` is hand-written, to hide the secrets of the target. What a PUT keeps, and whether the service shows every field that a target has, waits for the live test. After 3 and 6.
8. **Done in #111,** without `--workspace`: **targets, testing:** probe and validate-auth. DESIGN section 6 says what counts as a success. Whether a probe ever answers `validated: true`, how long it takes and whether the masks of a target are taken back wait for the live test. After 6.
9. **Done in #112,** without `--workspace`: **adapters:** everyday verbs and validate. After 1 and 3. A variable without `value` is sent as null.
10. **Done in #113,** without `--workspace` and without `--to-file` for the report: **scans, reading:** list, get, abort, report, attacks. After 1. DESIGN section 6 says what each does for a type that is not known, a locked report and a scan that is not complete.
11. **Done in #114,** without `--workspace` and `--file`: **scans, running:** scan and wait, with the shared `wait::until_done`. After 4, 6 and 10. DESIGN section 6 says what is checked and what is not proven.
12. **Done in #115:** **provisioning:** instances, devices, registry credentials, EULA. After 1. Split off the EULA if it grows.
13. **Migration page and old wordings.** Each issue adds its own; this one checks that all 60 are covered.
14. **Live test,** only with the owner's permission: R1, PUT behaviour of prompt sets, prompts and instances, uniqueness of names.

## Unknowns

- How `x-workspace-id` names a workspace that is not the default one. A wrong value gets HTTP 404 (section 1).
- Whether the `apps` host also takes changes; only lists were tried.
- Merge or replace for the PUT of targets and instances; the partial reading for prompt sets and prompts comes from the shape alone.
- Whether masked values other than `basic_password` can be sent back, and what happens to a secret that is left out.
- Whether an adapter variable sent without `value` (not `null`) is kept.
- Whether names of targets, adapters, channels and prompt sets are unique.
- What deleting an adapter or an instance does to what depends on it.
- Whether registry credentials are new on each call, and whether earlier ones stop working.
- Whether a CSV upload adds to a set or replaces its prompts, and whether it is all or nothing.
- The meaning of the `CLARA` job type.
