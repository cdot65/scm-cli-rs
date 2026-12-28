# Model Security and Supply Chain (`scm airs supplychain`)

How to read this file. SDK facts are cited as `path:line` under `scm-sdk-rs/crates/scm-sdk/src/` (0.10.0), with these short forms:

- `ms/` = `airs/model_security/`
- `gen` = `models/generated/model_security.rs`
- `mgmt` = `models/model_security_management.rs`
- `dp` = `models/model_security_data_plane.rs`
- `ag` = `models/generated/agentguard.rs`
- `spec` = the vendor's OpenAPI text in `scm-sdk-rs/contracts/vendor/pan-dev/5c22b41/openapi-specs/prisma-airs-model-security/`. It is the vendor's claim, not something observed.

"Old CLI" marks a fact learned from prisma-airs-cli's docs or source. UNKNOWN means it could not be established from these sources. Nothing here was tried against a tenant for this document.

**Since #188, everything about skills is in `scm airs supplychain`,** and this file has the names from after it. The issues before it, #89, #90 and #91, have the old ones. DESIGN section 6 has what holds now.

**Since #322, what was `scm airs model-security` is in `scm airs supplychain` too,** with `model-` before `groups`, `rule-instances`, `scans` and what started with `scan-`. The tables in sections 2, 3 and 6 have the new names. The rest of the text has those from before.

## 1. Summary

| | Model Security, also for skills | AgentGuard |
|---|---|---|
| SDK feature | `model-security` | `agentguard` |
| Client | `ModelSecurityClient::new(client, data, management)` (`ms/client.rs`) | `AgentGuardClient::new(client, data, management)` (`airs/agentguard/client.rs:30`) |
| Host | `apps` | `apps` |
| Paths | `/aims/data`, `/aims/mgmt` (`constants.rs:630-631`) | `/aiag/data`, `/aiag/mgmt` (`constants.rs:144-145`) |
| Authentication | OAuth; the SDK turns the `x-tsg-id` header **off** (`ms/mod.rs:84-87`) | OAuth; the SDK turns `x-tsg-id` **on** (`airs/agentguard/client.rs:30-32`) |
| Maturity | Published API. The SDK's document says that the supply chain groups, skills, skill scans and overrides were never exercised live (`docs/MODEL_SECURITY.md:77`). Since then, their lists and `supplychain scan` have worked with one tenant (2026-12-24). Changes to groups, members, rule instances and overrides worked on 2026-12-27 | Experimental, read-only, derived from browser traffic, no published contract (`docs/AGENTGUARD.md:24`) |

- Each SDK client sets the tenant header itself, so scm must not add its own.
- Turn on each feature only in the change that first calls it. scm-cli-rs pins the SDK with default features off.
- The vendor spec names `api.sase.paloaltonetworks.com` as the host; the SDK defaults to `api.apps`. Keep `apps`, as DESIGN's endpoint table does. In a live check (one development tenant, read only, on 2026-12-22) `apps` answered every list of Model Security that `scm` had then. Nothing that changes something was tried then, and nothing of AgentGuard. On 2026-12-24, `supplychain scan` worked on `apps`. On 2026-12-23 `apps` answered the scans, the rules and the statistics of AgentGuard with HTTP 403 for that tenant. Whether `sase` serves the API too is UNKNOWN.
- **Two products scan AI skills,** and `supplychain` has both. `skills`, `skill-scans` and what belongs to them, `groups`, `group-members`, `rule-instances` and `overrides` are of Model Security, which calls a skill an artifact. Those whose names start with `agentguard-` are of AgentGuard (#191). The two share no IDs that the SDK documents. Help text must say so.
- What `supplychain` has of Model Security takes `--workspace` (#188). No other resource here takes that, `--folder` or another common scope flag. Some need a parent item (section 7, gap 1).

## 2. Resources

Unless noted: items are identified by a UUID at `/uuid`, and lists page by `skip`/`limit` with `pagination.total_items`, which can be null or missing. Send at most 100 per page. `limit=0` is refused.

### `scm airs supplychain …`, of Model Security, for models

| Resource | Verbs | SDK client and calls | Name field | Parent | Change call | Notes |
|---|---|---|---|---|---|---|
| `model-groups` | list get create update delete | `security_groups()`: `ms/groups.rs:21,37,97,113,132` | `/name` | none | **PUT**; body has only `name` and `description`, both nullable (`gen:4660`). Whether an omitted one is kept is UNKNOWN | No `replace`: the body has only the two texts. `source_type` and `rule_configurations` can be set only on create (`gen:4194`). Soft delete |
| `model-rule-instances` | list get update | `security_groups()`: `ms/groups.rs:143,162,182` | none | group, every call | **PUT**; `state`, `field_values`; body must repeat `security_group_uuid` (`gen:5174`). Omitted fields UNKNOWN | Made by the service with the group. Page maximum not stated |
| `rules` | list get | `security_rules()`: `ms/inventory.rs:263,323` | `/name` | none | none | Vendor catalog. Page maximum not stated |
| `model-scans` | list get create | `scans()`: `ms/scans.rs:107,123,194` | none | none | none, and no delete exists | Create is billed (old CLI) and asynchronous |
| `model-scan-evaluations` | list get | `ms/scans.rs:210` (list), `:362` (get) | none | scan, list only | none | |
| `model-scan-violations` | list get | `ms/scans.rs:310` (list), `:378` (get) | none | scan, list only | none | |
| `model-scan-files` | list | `ms/scans.rs:229` | path | scan | none | Tree: only the direct children of `query_path` unless `recursive`. Page maximum 1000 (`spec`) |
| `model-scan-label-keys` | list | `ms/scans.rs:329` | the key | none | none | Items are plain texts |
| `model-scan-label-values` | list | `ms/scans.rs:344` | the value | label key | none | Items are plain texts |
| `models` | list get | `models()`: `ms/inventory.rs:22,82` | `/name` | none | none | Appear through scans |
| `model-versions` | list get | `ms/inventory.rs:94` (list), `:165` (get) | none | model, list only | none | |
| `model-version-files` | list | `ms/inventory.rs:181` | path | model version | none | |
| `custom-rules` (new, optional) | list get create update | `custom_rules()`: `ms/custom_rules.rs:22,82,98,114` | `/name` | none | **PUT**, all fields nullable (`gen:1727`). Omitted fields UNKNOWN | No delete, only archive. `compatible_sources` and `artifact_type` only on create |

Useful filters (one value each, optional). SDK option types are in `ms/query.rs`, `ms/supply_chain_groups.rs`, `ms/artifact_overrides.rs`, `ms/artifact_scans.rs`, `ms/artifacts.rs`.

| Resource | Filters |
|---|---|
| `model-scans` | `--outcome`*, `--source-type`*, `--model-group-id`, `--supply-chain-group-id`, `--model-id`, `--model-version-id`, `--start`, `--end`, `--labels-query` |
| `model-scan-evaluations`, `supplychain skill-scan-evaluations` | `--result`, `--rule-instance-id` |
| `model-scan-files` | `--path`, `--recursive`, `--type`. Not `--result`: only the SDK has it, `spec` does not |
| `models` | `--outcome`*, `--format`*, `--source-type`*, `--scanned-before`, `--start`, `--end` |
| `model-groups` | `--source-type`*, `--enabled-rule`* |
| `model-rule-instances`, `supplychain rule-instances` | `--rule-id`, `--state`, `--custom`; the second also `--artifact-type` |
| `rules` | `--source-type`, `--artifact-type` |
| `supplychain groups` | `--source-type`* |
| `supplychain skills` | `--fingerprint`, `--outcome`*, `--source-type`*, `--channel`*, `--start`, `--end` |
| `supplychain skill-scans` | `--parent-id`, `--status`*, `--fingerprint`, `--start`, `--end` |
| `supplychain overrides` | `--fingerprint`, `--trusted-by`, `--artifact-name` |

\* The API takes several values (gap 3). `--model-group` and `--model` take a name or an ID where they name the parent. A filter cannot look a name up, so those of `model-scans` (#86) take only an ID, and end in `-id`. Common `--search` stays client-side, as everywhere in scm. The server's own search is not exposed; for groups, rules and overrides it also refuses fewer than 3 characters (`spec`).

### `scm airs supplychain …`, of Model Security, for skills

| Resource | Verbs | SDK client and calls | Name field | Parent | Change call | Notes |
|---|---|---|---|---|---|---|
| `groups` | list get create update delete | `supply_chain_security_groups()`: `ms/supply_chain_groups.rs:77,144,167,186,213` | `/name` | none | **PATCH, partial**, stated by the SDK (`:186`) | List items carry counts, not the member groups (`mgmt:7521` against `mgmt:7879`), so use `list_leaves_out_fields` |
| `group-members` | list create delete | list: the arrays in the parent's `get`; create and delete: `operations` in the same PATCH (`mgmt:7774`) | none; ID is `/artifact_sg_uuid` (`mgmt:505-509`) | supply chain group | none offered (see below) | At least one member on create, at most one SKILL member |
| `rule-instances` | list get update | `ms/supply_chain_groups.rs:225,291,318` | none | supply chain group, every call | **PATCH, partial**: `spec` says an omitted `state` is unchanged; it says nothing on `field_values` | The call takes a map of up to 100 instances and applies all or none; send a map of one |
| `skills` | list get | `artifacts()`: `ms/artifacts.rs:87,152` | `/name` | none | none | `artifact_type` is required and only `SKILL` exists: scm sends it, no flag |
| `skill-scans` | list get create | `artifact_scans()`: `ms/artifact_scans.rs:105,170,227` | none (`/name` is not unique) | none | none, and no delete | Create needs an upload first (section 3) |
| `skill-scan-evaluations` | list | `ms/artifact_scans.rs:247` | none | skill scan | none | Whether the by-ID call for scan evaluations accepts these is UNKNOWN |
| `skill-scan-violations` | list | `ms/artifact_scans.rs:270` | none | skill scan | none | Same |
| `overrides` | list get create delete | `artifact_overrides()`: `ms/artifact_overrides.rs:56,123,146,166` | none (`/artifact_name` is not a unique name) | none | none: immutable (`spec`) | Create takes `SKILL` and `ALLOW` only (`mgmt:49`) |

The operation `UPDATE` on a member group exists, but the spec forbids a payload with it, so what it does is UNKNOWN. Do not offer it. Change a member through `supplychain rule-instances`.

### `scm airs supplychain …`, of AgentGuard

| Resource | Verbs | SDK calls (`airs/agentguard/client.rs`) | Identity | Paging | Notes |
|---|---|---|---|---|---|
| `agentguard-scans` | list | `list_scans` `:47` | `/uuid`, `/name` | skip/limit | No get in the API. **Done in #94,** without `/name` as a name, because two scans can share one |
| `agentguard-vulnerabilities` | list | `list_scan_vulnerabilities` `:106` | `/uuid` | whole list, with `total_items` to check against | Parent: a scan. Sensitive content. **Done in #94,** hand-written |
| `agentguard-rules` | list | `list_rules` `:127` | `/uuid`, `/name` (`ag:106`) | skip/limit; `total_items` counts **the page** | No get in the API. **Done in #94** |
| `agentguard-stats` | get (singleton) | `get_scan_stats` `:78` | none | none | 30 days only. **Done in #94** |

## 3. Actions and hand-written commands

| Command | Flags | Why it is not an everyday command |
|---|---|---|
| `model-scans label <scan>` | `--label key=value` (repeat), `--dry-run` | Merges by key and overwrites the value of a key that exists (`ms/scans.rs:248`; `spec`). Labels are not an item of their own |
| `model-scans replace-labels <scan>` | `--label` (repeat), `--force`, `--dry-run` | PUT: drops every label not given (`ms/scans.rs:268`; `spec`) |
| `model-scans unlabel <scan>` | `--key` (repeat), `--force`, `--dry-run` | Deletes by key (`ms/scans.rs:288`). A key that is absent succeeds silently (old CLI), so compare with the scan first and say what was not there |
| `supplychain skill-scans upload-url` | `--secret-output <file>` | No item. Returns a signed URL and headers (`ms/artifact_scans.rs:207`). A zip of up to 100 MB (`spec`; `scm` takes 100 MiB, the limit in the signed headers according to DESIGN section 6), valid 15 minutes, starts no scan (`spec`) |
| `supplychain skill-scans lookup` | `--fingerprint`, `--group-id`, `--channel`, `--dry-run` | Looks like a read but **creates a scan** each time it finds one (`ms/artifact_scans.rs:186`; `spec`). Uses no quota. 404 means "upload it instead" |
| `supplychain scan <zip>` | `--group`, `--scan-name`, `--no-wait`, `--wait-timeout`, `--fail-on-block`, `--dry-run` | Task of several steps: upload URL, PUT, create, wait. The SDK has no upload call. Not `--name`, which outside `create` and `update` is the list filter. **Done in #188** |
| `pypi-auth` | `--secret-output <file>` | Mints a time-limited credential (`ms/client.rs:100`); no item. **Done in #92** |
| `install` | `--extras`, `--dir`, `--dry-run` | Starts `uv` with the credential from `pypi_auth.rs`, whose `package_index` gives the address without a file; no SDK call of its own. **Done in #93** |
| `custom-rules archive` / `unarchive <rule>` (new) | `--force`, `--dry-run` on archive | The API has no delete (`ms/custom_rules.rs:133,145`) |
| `custom-rules bind` / `unbind <rule>` (new) | `--group` | Assignments (`ms/custom_rules.rs:177,197`). Bind answers HTTP 207: some groups can fail while others succeed, so read every entry and exit 1 on any failure |

Grammar work in `crates/scm-cli/tests/grammar/registry.rs`, in the same pull request as each command:

- `set` is banned, and `add`/`remove` mean "on this machine", so the old label verbs cannot stay.
- Done in #91: `upload-url`, and the meaning of `lookup`.
- Done in #87: `label`, `replace-labels` and `unlabel`.
- Register new actions: `archive`, `unarchive`. A name has one meaning for the item in the whole tree: runtime uses `lookup` and red team `archive` and `unarchive` in the same way. `bind` and `unbind` exist already.
- Done in #92: the task `airs supplychain pypi-auth`.
- Done in #93: the task `airs supplychain install`.
- Done in #94: the singleton `airs supplychain agentguard-stats`.

## 4. Secrets

| Where | JSON pointer | Direction | One-time | If left out of a change |
|---|---|---|---|---|
| `pypi-auth` | `/url` (`gen:6016`). User name and access token are inside the URL | out | Time-limited (`/expires_at`); a new call gives a new one | Not a stored field |
| `supplychain skill-scans upload-url` | `/upload_url` and `/upload_headers/*` (`dp:1313`) | out | Expires at `/upload_expires_at` | Not a stored field |
| `scans` | `/model_uri` can carry a user name, password or signed query (old CLI) | in and out | no | Scans cannot be changed |
| `models`, `model-versions` | `/name`, `/latest_version_revision`, `/revision`: inferred, because a scan need not name its model or version, and the service may take them from the URI. **Done in #88:** `.address_or_name_at`, because `cutter@2` is a name | out | no | Cannot be changed |
| `supplychain skill-scans` | `/upload/uri` in (`dp:498`), `/uri` out (`dp:660`): same risk, inferred | in and out | no | Cannot be changed |

- No resource here has a secret field that an update could lose.
- The URI of `scans` is done in #86 with `.address_at`, which the other addresses here can use too. `resource/guess.rs` works on field names. It catches none of `url`, `upload_url`, `model_uri` and `uri`. It catches an upload header only if the header's name looks secret. Mark these explicitly.
- The whole `/url` is the secret, and so is the token inside it. **Done in #92:** both are hidden, also decoded, before anything is printed. The user name is hidden only if it is long, because Google's `oauth2accesstoken` is the same for everybody.
- Not credentials, but sensitive: AgentGuard findings hold source code, a suggested fix, a file path and a description (`ag:1873`); scans hold a Git URL and device metadata (`ag:425`). **Done in #94:** the first are left out without `--include-content`, `.address_at` hides what is secret in the URL, and the metadata is always hidden.

## 5. Quirks that would lose data or mislead

**Would lose data**

1. **An exported group is not a full copy.** The group response has no `rule_configurations` (`gen:4366`); the rule states live in `rule-instances`. Import would recreate the group with default rules, silently. The same goes for supply chain groups, whose members come back as summaries (`mgmt:505`), not as something `create` takes.
2. **PUT with an omitted field** is UNKNOWN for groups, rule instances and custom rules. Always send the current value of every field the body knows. For groups and custom rules use a `prepare` step (`keep_texts` covers texts only). For rule instances always send `state` and `field_values` together.
3. **`field_values`** is an object that holds several lists. Whether a change replaces it whole or merges by key is UNKNOWN. Send it whole.
4. **Label replace** drops all other labels. Label by key overwrites. The answer to each change is empty (`spec`), so #87 reads the scan before and after it. A request takes 1 to 50 labels, a key 1 to 128 and a value 1 to 256 of `a-zA-Z0-9_-` (`spec`).
5. **Deleting a supply chain group** also deletes its member groups (`spec`). Use `delete_warning` to say how many.
6. `version` on a supply chain group is shown but not accepted by the PATCH (`mgmt:7774`), so concurrent changes are not detected. Do not call `.version`.
7. The vendor's documents allow no unknown keys in the body of a group, but the SDK passes them on, and an unknown state of a rule too. So `groups` refuses them itself (#84). Look at the schema of each other body before you rely on the SDK. Response types keep unknown fields in `extensions`. No type in this area was found to drop fields silently.

**Would mislead**

8. **Deletes are soft.** After a 204, a group can still be read by UUID, for a time even as `ACTIVE` (old CLI), with `is_tombstone: true` later (`gen:4366`). `delete` must say "deletion requested" or confirm by 404 or tombstone. `get <uuid>` must point out a tombstone.
9. **Totals can be caps.** `count_capped: true` means that `total_items` is a ceiling: scans (`ms/scans.rs:160-168`), skill scans (`ms/artifact_scans.rs:142`), skills (`ms/artifacts.rs:124`). Done in #86 for scans and in #90 for skills: return `More::AtLeast` then, which also notices a list that ends before the cap. When the total is null, return `More::AtLeast(None)`, so that a total of a later page is not taken for the real one.
10. **Invented zeros.** The SDK fills missing evaluation counts with 0 (`gen:2038`), so "0 rules failed" can be made up. Pass `RequestOptions::without_response_defaults()` (`config.rs:406`) in every scan and model version call. `connection::without_response_defaults` does.
11. **SKILL rules are hidden by default.** `rules` and `custom-rules` read `MODEL` only unless `artifact_type` is given (`spec`). Read both types, or say so in the help. Custom rules also hide archived ones by default.
12. **Batches.** Model Security's skill scans leave a batch's parent out of the list (`spec`). AgentGuard lists parents **and** children, so a sum counts twice (old CLI). The two are opposites. The help says so since #94.
13. **`PARTIALLY_COMPLETED`** on a skill scan already has its final outcome (`spec`), so a wait must stop there. Seen live (one development tenant, 2026-12-24), with the outcome `ALLOWED`.
14. **AgentGuard scans can have nulls.** The service sends `"fingerprint": null` (old CLI, seen live 2026-10-20). Since 0.11.0 the SDK takes null there and in `artifact_type`. Before, one such scan failed the whole list. A null in another required field still does, and the error names it (#94).
15. **AgentGuard rules have no total**: the number is the page's own count (`airs/agentguard/client.rs:126`). **Done in #94:** `More::Unknown`, unless the number is larger than what came. The same for scans, because nobody has seen their total.
16. **AgentGuard findings can be large.** The old CLI raised the response limit to 32 MiB for them; scm's default is 8 MiB (`config.rs:290`). **Done in #94:** 32 MiB, only for this call.
17. A rule instance of a custom rule has `custom_rule` in place of `rule` (old CLI; `gen:4837`), so a name column must look at both. **Done in #85:** `.or_at` of a field.
18. **Repeat safety.** The SDK does not repeat a change. Repeating `skill-scans create` with the same upload ID returns the existing scan (`spec`), with HTTP 200 and not 201, which the SDK does not show. Repeating `scans create` makes, and bills, a second one.
19. Version histories (rules, groups, custom rules) use a cursor in which an **empty text is a valid token** (`docs/MODEL_SECURITY.md`, "Paging and saved positions").

## 6. Old to new commands

All 56 old commands: 51 in `model-security`, 5 in `supplychain`. New paths leave out `scm airs`.

| Old (`airs …`) | New |
|---|---|
| `model-security groups list / get / create / update / delete` (5) | `supplychain model-groups …`, same verbs |
| `model-security rule-instances list / get / update` (3) | `supplychain model-rule-instances …`; the group moves from an argument to `--model-group` |
| `model-security rules list / get` (2) | `supplychain rules …` |
| `model-security scans list / get / create` (3) | `supplychain model-scans …` |
| `model-security scans evaluations` (1) | `supplychain model-scan-evaluations list --model-scan-id` |
| `model-security scans evaluation` (1) | `supplychain model-scan-evaluations get` |
| `model-security scans violations` (1) | `supplychain model-scan-violations list --model-scan-id` |
| `model-security scans violation` (1) | `supplychain model-scan-violations get` |
| `model-security scans files` (1) | `supplychain model-scan-files list --model-scan-id` |
| `model-security labels add` (1) | `supplychain model-scans label` |
| `model-security labels set` (1) | `supplychain model-scans replace-labels` |
| `model-security labels delete` (1) | `supplychain model-scans unlabel` |
| `model-security labels keys` (1) | `supplychain model-scan-label-keys list` |
| `model-security labels values` (1) | `supplychain model-scan-label-values list --label-key` |
| `model-security models list / get` (2) | `supplychain models …` |
| `model-security models versions` (1) | `supplychain model-versions list --model` |
| `model-security models version` (1) | `supplychain model-versions get` |
| `model-security models files` (1) | `supplychain model-version-files list --model-version-id` |
| `model-security supply-chain-groups list / get / create / update / delete` (5) | `supplychain groups …`; member changes from the old update file move to `supplychain group-members create / delete` |
| `model-security supply-chain-groups rule-instances list / get / update` (3) | `supplychain rule-instances …`; update takes one instance, not a file of many |
| `model-security artifacts list / get` (2) | `supplychain skills …` |
| `model-security artifact-scans list / get / create` (3) | `supplychain skill-scans …` |
| `model-security artifact-scans evaluations` (1) | `supplychain skill-scan-evaluations list --skill-scan-id` |
| `model-security artifact-scans violations` (1) | `supplychain skill-scan-violations list --skill-scan-id` |
| `model-security artifact-scans lookup` (1) | `supplychain skill-scans lookup` |
| `model-security artifact-scans upload-url` (1) | `supplychain skill-scans upload-url --secret-output` |
| `model-security artifact-overrides list / get / create / delete` (4) | `supplychain overrides …` |
| `model-security pypi-auth` (1) | `supplychain pypi-auth --secret-output` (was `--url-file`) |
| `model-security install` (1) | `supplychain install`, without `--fetch-uv` (decision 3) |
| `supplychain scans list` (1) | `supplychain agentguard-scans list` |
| `supplychain scans vulnerabilities` (1) | `supplychain agentguard-vulnerabilities list --scan-id` |
| `supplychain rules list` (1) | `supplychain agentguard-rules list` |
| `supplychain stats` (1) | `supplychain agentguard-stats get` |
| `supplychain report` (1) | **Dropped** (D4 in the PRD): it is a presentation of data that the other commands return as JSON |

None moves to another domain, but everything of `model-security` moves to `supplychain`. Each issue adds its rows to `crates/scm-cli/src/old_wordings.rs`. The old short name `scsg` is not registered (decision 8).

## 7. What the shared resource implementation cannot express today

Checked against `crates/scm-cli/src/resource/{mod,describe,command,check,run}.rs`.

1. **A parent item as a scope.** `scope()` is private (`mod.rs:391`); only workspace, folder and its kin, region and rulebase exist. Needed: a required parent flag on every call. Its closure is synchronous, so a parent **name** cannot be looked up today; it has to be, as an item is. **Done in #40:** `.parent`.
2. **A parent that only `list` needs.** Evaluations, violations and model versions need the parent to list but not to get. A filter must be optional (`check.rs:60-73`), so it cannot be the way. **Done in #40:** `.parent_only_to_list`.
3. **Filters with several values.** `check.rs` allows one value and no separator. **Done in #84:** `ArgAction::Append` and `Query::filter_values`.
4. **List without get.** `command.rs` adds `get` to anything with a list. For `scan-files`, label values and AgentGuard resources that is noise, or a whole list read for one item. Needed: a way to switch it off. **Done in #40:** `.without_get`.
5. **Create and update without export and import.** `can_import` (`command.rs:174`) adds both by itself. Groups and supply chain groups must not have them until rule states travel along (section 5, item 1). **Done in #40:** `.without_export`.
6. **Soft and unconfirmed deletes.** `delete` always reports "deleted" (`run.rs`). Needed: "requested" as an outcome, or a confirming read, and a mark for tombstones. **Done in #84:** `.deleted_softly`.
7. **Secrets from a command without an item.** `shown_once` (`mod.rs:326`) covers create and actions on an item, and one pointer. `pypi-auth` and `upload-url` have no item, and the second has several secret values. The writer behind `--secret-output` must be callable from hand-written commands. **Done in #91:** `resource::SecretFile`.
8. **Lists of plain texts.** Label keys and values have no fields, so a description must wrap each as `{"key": …}` itself. Workable in the closure; no change needed.
9. **`rule-instances` update body.** The SDK's type needs `security_group_uuid`, so the check that `update` takes an empty change (`check.rs`, `needs_whole_item`) would reject it. `.parent_id_at` tells the check about it and adds the group, so the SDK's type fits as it is (#85).
10. **Per-request options and response limit.** A closure can pass `RequestOptions` itself for quirk 10. The larger limit for findings needs support in `connection.rs`. **Done in #94:** `Connection::client_for_answers_of`.
11. **A change from a file without `replace`.** `update` has flags only, and `rule-instances` have no `import`. So `field_values`, an object of lists, needs an `update` that takes `--file`, or a hand-written one. **Done in #85:** `.update_from_file`, the smaller of the two. Flags such as `--deny-org` would need no change, but cannot empty a list.

## 8. Product decisions needed

1. **How to name a parent item?** Recommended: a required flag called after the parent, which takes a name or an ID: `--group`, `--model`, `--label-key`. A parent without a usable name has a flag that ends in `-id` and takes only an ID: `--scan-id`, `--skill-scan-id`, `--model-version-id`. Never a second argument.
2. **Labels.** Recommended: `scans label`, `scans unlabel`, `scans replace-labels`.
3. **Keep `install`?** Recommended: yes, last, and without `--fetch-uv`. Downloading a tool is not scm's work; name the missing `uv` in the error instead.
4. **Keep the HTML report?** Decided: no (D4 in the PRD).
5. **Upload skill archives?** Done in #188, as `supplychain scan`. It needs an HTTP PUT outside the SDK, which `upload.rs` makes.
6. **AgentGuard's null fingerprint.** Settled: fixed in scm-sdk 0.11.0 (its issue #12), which `scm` has since #164.
7. **Sensitive AgentGuard fields.** Recommended: leave them out of tables and JSON unless `--include-content` is given, and say on standard error that they were left out. This is safer than redacting, which looks like a missing value. **Done in #94.**
8. **Short name for `supplychain groups`.** Recommended: none.
9. **Confirm before a billed scan?** Recommended: no question, since `create` never asks. State the cost in the help and support `--dry-run`.
10. **Credentials inside model URIs.** Recommended: redact user info and query values in all output, keep the rest, and never send the redacted form back.
11. **Custom rules and version histories**, which the old CLI lacks. Recommended: custom rules as the last issue; no version histories until somebody asks.
12. **Export of groups.** Recommended: not offered until it can include rule states.

## 9. Suggested issues, in order

Each includes its registry entries, `old_wordings` rows, docs page, skill text and loopback tests.

1. **Shared implementation: parents and lists.** Gaps 1, 2, 3 and 4. No product command.
2. **Shared implementation: outcomes and secrets.** Gaps 5, 6 and 7.
3. **Done in #84,** with gaps 3 and 6: **`model-security rules` and `groups`.** Feature flag, connection, soft delete. Needs 1 and 2.
4. **Done in #85,** with gap 11: **`rule-instances`.** Needs 3.
5. **Done in #86: `scans`, `scan-evaluations`, `scan-violations`, `scan-files`.** Capped totals, no invented zeros, URI redaction. Needs 1.
6. **Done in #87: scan labels.** Three actions and two lists. Needs 5.
7. **Done in #88: `models`, `model-versions`, `model-version-files`.** Needs 1.
8. **Done in #89: `groups`, `group-members` and `rule-instances` of `supplychain`.** Needs 1 and 2.
9. **Done in #90: `skills` and `overrides`.** Needs 1.
10. **Done in #91: `skill-scans`** with evaluations, violations, `lookup` and `upload-url`. Needs 1 and 2.
11. **Done in #92: `pypi-auth`.** Needs 2.
12. **Done in #93: `install`.** Needs 11.
13. **Done in #94: AgentGuard in `supplychain`.** Scans, vulnerabilities, rules, stats. Needs 1 and the larger response limit.
14. **`custom-rules`** (optional, new). Needs 3.
15. **Done in #188: all of skills in `supplychain`,** with `scan` and `--workspace`.

Before a release, check against a real tenant, with the user's agreement: what PUT does with omitted fields (groups, rule instances), and how long a deleted group stays readable. Scan creation costs money. On 2026-12-27, all commands for models, and the changes of supply chain groups, members, rule instances and overrides, worked with one tenant. A second member for the same source, and a second override for the same fingerprint, are HTTP 409.

### UNKNOWN

- Whether PUT on groups, rule instances and custom rules keeps omitted fields, and whether `field_values` merges.
- Whether the service ever leaves out `field_values` of a rule instance. The spec does not require it, and `scm` then refuses a change (#85).
- Whether `GET /v1/evaluations/{id}` and `/v1/violations/{id}` accept those of skill scans.
- Whether scans of skills, or those that `lookup` makes, are billed. The spec speaks only of a daily limit, which `lookup` does not use (#91).
- Whether the ID of a scan is the `scan_uuid` of its upload. The spec calls it "a new scan ID", and prisma-airs-cli counts on it. `scm` names that ID only if the answer to `create` is lost, and else uses the one in the answer (#188).
- The page maximum for `rules` and both `rule-instances`. The spec states none; 100 is a choice.
- When a deleted group gets `is_tombstone`, and how long its ID finds it.
- Whether the service ever leaves out `editable_fields`, `constant_values` or `default_values` of a rule. The SDK shows them as empty then, also with `without_response_defaults`. In the live check, `scm` knew every name in the `default_values` of the 26 rules.
- What a member-group `UPDATE` operation does.
- Whether the supply-chain calls of Model Security that change something behave live as specified, and `lookup`. `supplychain scan` of a small skill did, with its upload (2026-12-24). The lists did in the live check: skill scans had the status `ANALYZING`, `COMPLETED` or `FAILED` and null in many fields, all of which `scm` read.
- Of a supply chain group: whether it can have two members for the same source and which one counts, whether the service refuses to delete the last member, whether it ever leaves out an empty list of members, and whether a change of one member counts in the version of the others (#89).
- Whether the PATCH of supply chain rule instances keeps `field_values` that are left out (#89 sends them whole).
- Of a skill override: whether it counts in every supply chain group, whether the name has to match beside the fingerprint, what `original_scan_uuid` does, and whether a second one for the same version is refused, or answered with the first (#90). The spec says nothing on these.
- Of `pypi-auth`: how long the address works, whether its index also has the packages that the vendor's own ones need, and whether a new address ends an older one (#92). The spec says only that it is a URL of the Google Artifact Registry with a token in it.
- Of `install`: whether the vendor's index has every package of the vendor that `model-security-client` needs, such as `airs-schemas` and `modelscan-pai`. If one is missing there, it comes from PyPI (#93). The name of the package, its extras and Python 3.11 or 3.12 are from the vendor's page "Install AI Model Security", read on 2026-12-22. PyPI has a placeholder with the name of the package.
- Whether AgentGuard sends other null fields that the SDK requires.
- Of AgentGuard, which nobody has seen through `scm` (#94): which role gives access, which words `status`, `eval_outcome` and `artifact_type` can have, whether `total_items` of the scans counts all of them, the largest page, what `isBackgroundRefresh` does (`scm` does not send it), which time `start_time` and `end_time` are about, and whether the vulnerabilities of a batch are those of its parts.
- What `total_items` is when `count_capped` is true. The SDK's documents say that it is incomplete, the vendor's nothing.
- Whether the service takes a filter for the `result` of a scanned file, and which language `labels_query` has.
- Of labels: whether a scan always comes with its `labels`, which the spec does not require, whether it can have more than 50 in all, whether keys that differ only in case are two, and whether a change shows at once (#87).
- Whether a violation or an evaluation can repeat the URI of the model.
- Whether the name of a model is unique, and whether it or a revision can be a URI.
- Which time of a model `start_time` and `end_time` are about, and which formats there are.
- Whether the files of a model version are those of every directory or only of the top one. The call has no path and no `recursive`.
