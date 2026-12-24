# Area: `scm airs runtime` (AIRS itself)

Covers profiles, topics, API keys, customer apps, deployment profiles, exception patterns, dashboard, sessions, scanning, scan results, and topic evaluation. Not covered here: `report` (dropped, D4 in the PRD), `history`, `jobs`, `schedules`, `receipts`, `sync` and MCP (another section), `runtime dlp` (later `scm dlp`), scopes (already `scm iam`).

Citation prefixes:

- `sdk:` = `scm-sdk-rs/crates/scm-sdk/src/`
- `generated/management.rs` = `sdk:models/generated/management.rs`; `management/…`, `scanner.rs` and `content.rs` are below `sdk:airs/management` and `sdk:airs/scan`
- `sdkdocs:` = `scm-sdk-rs/docs/`
- `spec:` = `scm-sdk-rs/contracts/airs-operations.json`, an extract of the vendor's OpenAPI file, cited by operation ID
- `cli:` = `scm-cli-rs/crates/scm-cli/src/`
- "Old CLI" = learned from prisma-airs-cli's docs or source. Facts marked "seen live" were recorded there from a real service. Nothing was called for this document.

## 1. Summary

There are two separate services with separate credentials.

| | Management (profiles, topics, keys, apps, dashboard, sessions) | Scanner (scan, async scan, results, reports) |
|---|---|---|
| SDK feature | `management` (also pulls in `dlp`) | `scan` |
| Client | `airs::management::ManagementClient` (`sdk:airs/management/mod.rs:188`) | `airs::scan::Scanner` (`sdk:airs/scan/scanner.rs:81`) |
| Host | `Service::Apps`, path `/aisec` (`sdkdocs:MANAGEMENT.md:9`). The vendor file names `api.sase…/aisec` instead; the SDK docs and the old CLI use apps | Own regional hosts, `https://service[-de\|-in\|-sg].api.aisecurity.paloaltonetworks.com` (`scanner.rs:15-34`). Not one of scm's endpoints |
| Authentication | OAuth, as `scm iam` | An AIRS API key (`x-pan-token` plus a body hash) and/or a bearer token (`sdk:auth.rs:707-785`). The tenant's OAuth credentials do not work |
| In scm today | `cli:connection.rs` can do it, with `connection::under(&client, "/aisec")` | Nothing: no tenant setting, no endpoint, no client |

- Enable each feature in `crates/scm-cli/Cargo.toml` only in the change that first calls it.
- `cli:airs/runtime/mod.rs` has the client, `connect`, since #49.
- **Workspace.** `profiles`, `topics`, `api_keys`, `customer_apps` and `exception_patterns` always send `x-workspace-id`; without a choice it is `workspace_default` (`management/mod.rs:59-62, 123-125, 200-212`). An ID is 1 to 256 bytes of visible ASCII (`:102-113`). Deployment profiles, dashboard and sessions never send it (`sdkdocs:MANAGEMENT.md:15-19`), so they must not offer `--workspace`. Scans do not take one either.
  - **Seen live** (one development tenant, read only, on 2026-12-22; profiles, topics, API keys and customer apps): the header takes the UUID of the Workspace Service. The default workspace answers only to `workspace_default`, not to its own UUID or slug. No header is the same as `workspace_default`. Any other value gets an empty list with HTTP 200 and no error.
  - **Done in #58:** `--workspace` on every command of these five resources but `customer-apps consumption`. `WORKSPACE` in `airs/runtime/mod.rs` is the one place that says what the header takes. `is_default` of the Workspace Service tells which workspace is the default one; the list of the gateway has it too, but only for active workspaces.
- The dashboard also sends the TSG ID as a header (`management/mod.rs:190`). The SDK does this.

## 2. Resources

All paths are below `scm airs runtime`. "Offset" means the API takes `offset` and `limit` and returns `next_offset` but no total.

| Resource | Verbs | SDK calls | Identity | Scope | Paging | Change call |
|---|---|---|---|---|---|---|
| `profiles` | list, get, create, update, delete, export, import; actions `revisions`, `prune` | `profiles()`: list with `latest: true` (`management/profiles.rs:119`), create `:103`, update `:223`, delete `:242`, force delete `:258` | ID `/profile_id` (UUID, **changes with every update**), name `/profile_name` | `--workspace` optional | Offset | PUT of the whole definition; see below |
| `topics` | list, get, create, update, delete, export, import; actions `apply`, `revert`, `eval` | `topics()`: list `management/topics.rs:104`, latest only `:120`, create `:88`, update `:263`, delete `:282`, force delete `:298` | ID `/topic_id`, name `/topic_name` | `--workspace` optional | Offset. All revisions come back; `scm` picks the latest of each ID | PUT of the whole definition; see below |
| `api-keys` | list, get, create, delete; action `regenerate` | `api_keys()`: list `management/api_keys.rs:84`, create `:68`, delete `:143`, regenerate `:160` | ID `/api_key_id`, name `/api_key_name` | `--workspace` optional | Offset | None, so no update, replace, export or import |
| `customer-apps` | list, get, update, delete; action `consumption` | `customer_apps()`: list `management/customer_apps.rs:79`, get `:68`, update `:138`, delete `:156` | ID **`/customer_appId`** (exact spelling), name `/app_name` | `--workspace` optional | Offset | PUT with the whole app; see below |
| `deployment-profiles` | list, get | `deployment_profiles()` (`management/inventory.rs:10-38`) | No ID; name `/dp_name` | None | One answer | None |
| `exception-patterns` | create only | `exception_patterns()` create (`management/exception_patterns.rs:42`) | ID `/pattern_id`, `/label` as its name | `--workspace` optional | No list exists | None |
| `applications` | list; hand-written `get`, `violations`, `ranking`, `trend` | `dashboard()`: overview `management/dashboard.rs:632`, others `:350`, `:376`, `:408`, `:442`, `:476` | `/id` **and** `/name` | None | Skip and limit with a total, sometimes missing | None (read-only) |
| `sessions` | list; hand-written `get`, `transaction`, `content`, `chart` | `dashboard()`: overview `:528`, session `:554`, transaction `:580`, content `:606`, chart `:502` | `/session_id`, `/application_id`, `/application_name` together | None | Skip and limit with a total | None (read-only) |

Notes per resource:

**applications**
- Done in #56, with `consumption`. The SDK takes 1, 7, 30 and 60 days for the overview, 7, 30 and 60 for the two calls about one application, and any whole number from 1 for the ranking and the trend.
- The SDK fills in nothing in these answers: a list that is missing is an error, and every number but those of the ranking may be missing.
- Whether an ID can have two names is UNKNOWN. The list keeps each pair of ID and name (`Identity::told_apart_by`), so an ID can be ambiguous. Sessions need the same with three fields.

**sessions**
- Done in #57. The SDK takes any whole number of days from 1 for the list, one session, one transaction and the chart, and sends 1, 30, 30 and 1 if none is given. The content of a scan has no window.
- `content` needs only the scan ID and the sub-request, and no session.
- The scans of a session come in pages too, with a total that may be missing. `get` reads them all.
- The SDK requires the pagination in both lists, so one without it is an error, but not the total in it.

**profiles**
- Definition: `profile_name`, `active`, `policy` (required, large and nested), plus fields the service sets (`generated/management.rs:1879` request, `:10666` answer). Unknown fields survive in both.
- Do not declare `.get`. The SDK's `get` and `get_by_name` read every page and report a missing profile as a validation error, not HTTP 404 (`management/profiles.rs:176-222`). scm recognises "missing" only by 404. Let the shared code find items through the list.
- Request `latest: true`. Without it every old revision is listed, and one name matches many items.
- Done in #53, and `revisions` and `prune` in #54. An import that would lose the layout of the policy is refused.
- Declare the policy as `Field::only_in_file`. Check it in `.prepare` with the SDK's request parser, so a dry run finds a bad policy. The profile type refuses a sample without saying why, so `check.rs` cannot verify its pointers (ADR 0006).

**topics**
- Fields: `topic_name`, `description`, `examples` (required), `active` (`generated/management.rs:1686, 2129`). The type for a request takes one without a description or examples. The vendor file requires both.
- Limits, in UTF-8 bytes (old CLI): name 100, description 250, 2 to 5 examples of 250 each, 1000 for name, description and examples together. Checked in `.prepare`, and only what a change touches.
- **Do not use the SDK's lists of latest revisions** (`management/topics.rs`). `latest_only` keeps the highest revision of each *name*, so the old name of a topic that was renamed stays as an item of its own, and the first of two topics with one name and an equal revision hides the other. `list_latest_by_id`, new in 0.11.0, goes by the ID, and with `without_response_defaults()` it refuses a page without `custom_topics`. But it has the limits of section 5, 12, does not notice a page that comes twice under another offset, and returns a topic without an ID as it is. Its `limit` counts in the result, and what is over it is only told by `next_offset`. So it would not be simpler (#164).
- Do not feed raw pages to the shared code: it drops items with an ID it has seen, so it would keep the *first* revision, not the highest.
- Done in #52: the list call reads each page itself and returns the highest revision of each ID in one answer.
- The type for an update needs the name, so a debug build takes `.update` with it for a `replace`. The call takes a `Map`, and `.prepare` completes the body and checks it against the type.

**api-keys**
- Create requires `auth_code`, `cust_app`, `api_key_name`, `rotation_time_interval`, `rotation_time_unit`, `created_by` and `revoked`; `dp_name`, `cust_env`, `cust_cloud_provider` and `cust_ai_agent_framework` are optional (`generated/management.rs:668`). Set `revoked: false` in `.prepare`; no flag.
- Done in #51. The auth code is given or looked up by the name of the deployment profile (`.looked_up`), and `dp_name` is then sent too. The look-up does not use `unactivated`, see UNKNOWN.
- `regenerate` takes the rotation as required (`generated/management.rs`, `ApiKeyRegenerateRequest`), although the vendor's text calls it optional. `scm` sends what the key has unless told. The vendor's file does not say when the old value stops working. `scm` says at once, as section 3 does.
- The SDK refuses a list in which an optional field is null. Whether the service sends that is UNKNOWN.
- Delete takes the **name**, regenerate takes the **ID**. Take both from the item that was found. If two keys share a name, refuse the delete: the service could remove either.
- The vendor file says deleting a key also deletes its customer app (`spec:DeleteAPIKey`, answer 200). Seen live (one development tenant, 2026-12-24), for an app that had only that key. Say so with `.delete_warning`.

**customer-apps**
- `get` and `delete` take the name; the update takes the ID. A list row carries `api_keys_dp_info` (key name, deployment profile, auth code), which the get type does not declare (`generated/management.rs:873, 2413, 2879`). Mark it read-only so it is never sent back.
- Done in #50, and `consumption` in #56. `scm` sets `updated_by` in the PUT too, because the one that the app has names whoever changed it before.
- The SDK refuses a list in which `model_name` or `ai_agent_framework` is null. Whether the service sends that is UNKNOWN.
- The list may have a null `created_by` or `status`, but the SDK's type for the PUT refuses one. `scm` leaves such a null out of the PUT. Whether the service sends one is UNKNOWN.
- Simplest description: ID `/customer_appId`, named `/app_name`, list only, no `.get`.
- `cloud_provider` and `environment` are required. There is no create call. The service makes an app when a new API key names one in `cust_app` that is not there (seen live, 2026-12-24). The shared code offers `export` and `import` only where `create` exists (`cli:resource/mod.rs:16`), so this resource has neither.

**deployment-profiles**
- `--unactivated` is an API filter. The vendor describes it as profiles available and not activated, plus activated ones without apps or keys (`spec:GetDeploymentProfilesByTsgId`). The same file says that the call without it gets all of them, but the SDK's frozen TypeScript contract calls the option "Include unactivated deployment profiles", as if they were left out otherwise.
- Done in #49. Two with one name are both listed, and `get` calls the name ambiguous.

**exception-patterns**
- `label`, `pattern`, `match_type`, optional `description` and `performed_by` (`management/exception_pattern_models.rs:27-37`). A blank value is refused locally. Do not restrict `match_type` to a list: only `exact` is known.
- `performed_by` is optional and stays an ordinary field with its own flag, `--performed-by`. Whether it should become `--updated-by`, with the client ID as the default, is open.
- Help must say that scm cannot list or delete a pattern afterwards.

Whether a PUT clears fields that are left out is UNKNOWN. Follow AGENTS.md: use `.update` with the whole item sent from `.prepare`, and offer no `replace` until a live check (D5 in the PRD) shows that omitted fields are cleared. Then switch to `.replace`. Until then a field without a flag, such as the policy, is changed with `import`. `update` takes `--file` only with `.update_from_file` (#85), which is for a resource without `import`.

## 3. Actions and hand-written commands

`get` always takes the item as its first argument, also when hand-written. Looking up several scans or reports is not a `get`: use the action `lookup`. It is registered once for the whole tree as `Item::No`; model-security uses it in the same way.

| Command | Flags | Why it is not an everyday command |
|---|---|---|
| `profiles revisions <item>` | `--workspace` | Lists old revisions of one profile, which `list` hides. Not an `.item_list_by_offset`: the API lists the revisions of all profiles, so `--offset` would count those of others. Done in #54 as an `.action` that reads every page |
| `profiles prune [<item>]` | `--workspace --dry-run --force` | Deletes many old revisions, one call each; needs a report per revision and must go on after a 409. Done in #54 |
| `api-keys regenerate <item>` | `--rotation-interval --rotation-unit --updated-by --secret-output --force --dry-run` | Replaces a live credential; the old key stops at once. Fits `.action` with `.shown_once` |
| `topics apply <item>` | `--profile --intent block\|allow --direction --workspace --dry-run` | Changes a *profile*: read it, edit its topic list, PUT it. Adding a topic must keep all others. Done in #55 |
| `topics revert <item>` | `--profile --workspace --dry-run --force` | Removes the topic from the profile, then deletes it. Two calls; the second often fails with 409 (section 5). No `--direction`: a topic that stays in one direction cannot be deleted. Done in #55 |
| `topics eval <item>` | `--profile --file --rate --concurrency` | Sends one scan per row and computes metrics. Needs the scanner. Done in #72 |
| `customer-apps consumption [<item>]` | `--days 7\|30\|60` | Joins three dashboard calls: 1 + 2 per app |
| `applications get <item>` / `violations <item>` | `--days` | The API needs both ID and name, and a time window. The item is either one; look up the other in the overview list. An ambiguous name is an error |
| `applications ranking` / `trend` | `--days`; `ranking` also `--limit` | Statistics, not items |
| `sessions get <item>` | `--app-id --days` | The session ID is the item. The API also needs the application's ID and name: look them up in the session list, or by `--app-id`. Its answer has the ID at `/id`, not `/session_id` (`generated/management.rs:4406`) |
| `sessions transaction <item>` | the same plus `--scan-id --scan-sub-req-id` | Five identifiers |
| `sessions content` | `--scan-id --scan-sub-req-id --show-content --to-file` | Returns stored prompts and responses. Show them only when asked |
| `sessions chart` | `--days` | Statistics |
| `scan` | `--profile --prompt-file --response-file --session-id --fail-on-block`; prompt as an argument, or from standard input with `--prompt-file -` | Action already registered. Different service and credentials. Done in #70 |
| `scan-batches start` | `--profile --file --to-file --session-id --batch-size` | Asynchronous job with state on this machine. Done in #73, with `--wait-timeout` |
| `scan-batches resume <item>` | `--to-file --file --wait-timeout` | Continues that state. Done in #73. `--file` is needed if some prompts were not sent, because the state has none |
| `scan-results lookup`, `scan-reports lookup` | repeatable `--scan-id` (at most 5 per request), `--report-id` (at most 5 per request; the old CLI stops at 10) | Look-ups by several IDs with unordered, repeated rows; no list exists. Done in #71, without a limit on the number of IDs. `results_of` in `airs/runtime/scan_lookup.rs` gives the results of any number of scans, each with its verdict, to other commands |
| `scan-results search` | `--days --app-name --action --limit` | Finds sessions on the dashboard, then asks the scanner for each result. Needs both credentials. Done in #74: `--action` is the verdict of the scanner, because the dashboard has none, and `--limit` counts scans |

- **`bulk-scan` cannot keep its name.** The grammar test bans every command that starts with `bulk-`, and also `backup` (`crates/scm-cli/tests/grammar/registry.rs`). `scan-batches` took its place in #73.
- New verbs (`revisions`, `prune`, `regenerate`, `apply`, `revert`, `eval`, `consumption` and so on) must be registered in that file. A name has one meaning for the item in the whole tree.
- Dashboard windows differ per call. Application and violation breakdown accept 7, 30 or 60 days only; the defaults of the others are in `sdkdocs:MANAGEMENT.md:37-50`. Do not offer one shared set of values. `--days` is the window flag of every area: turn it into the API's interval and unit, and refuse a number that the call does not accept.
- Scan limits: 2 MiB per text and 100 MiB of context; async takes 1 to 20 items (`sdk:airs/scan/content.rs:74-79, 188-216`; `scanner.rs:172-197`).

## 4. Secrets

| Secret | Where | Direction | Shown once? | If left out of a change |
|---|---|---|---|---|
| API key value | `/api_key` in the answer of api-keys create and regenerate (`generated/management.rs:298`) | Out | Yes. Declare `.shown_once` for both; `--secret-output` | No change call exists. A list row may carry it: also declare it with `.secret_at` |
| Auth code (licence activation code) | `/auth_code` in api-keys and deployment-profiles; `/api_keys_dp_info/*/auth_code` in customer-apps | In for api-keys create, out elsewhere | No | Never part of a change. `api_keys_dp_info` must be stripped from the customer-app PUT. **`guess.rs` does not recognise `auth_code`, so it is shown unless declared** |
| Scanner API key | Tenant file (new setting) | In | No | An update without it keeps it |
| Scanner bearer token | Tenant file (new setting) | In | No | The same |
| OAuth access token | Already handled by the connection | | | |

- `api_key_last8` is not a secret and useful in `list`. `dlp_tenant_id` is an identifier.
- Not secrets, but private: prompts, responses, scan content, and `user_id` and `user_ip` in session transactions. They must not appear in errors or traces. Offer files and standard input for prompts, because arguments are visible to other users of the machine.

## 5. Quirks that lose data or mislead

**Profiles**
1. Every update creates a new revision with a **new `profile_id`** (old CLI, seen live). A saved ID goes stale. Print the new ID after a change and recommend names in help.
2. For that reason `replace --file` with an older export would be refused, once it is offered: the shared code compared the ID in the file with the item's. Since #53 it ignores an ID that changes, in `import` too.
3. Old revisions stay. Deleting a profile removes only the latest one, and then **the previous revision becomes the latest** (old CLI). The question and the final message must say so, or `delete` looks done when the profile is still there.
4. Old revisions keep their references to topics, so deleting a topic after removing it from a profile usually fails with 409 until the old revisions are pruned.
5. No check for changes made in the meantime. `revision` exists, but no conditional write is documented. The last change wins.
6. Reads never return `dlp_tenant_id`; an update without it answers `"none"` (seen live). The effect on the stored binding is UNKNOWN.
7. There are two policy layouts: an older one with `model-configuration`, and one per content type. The newer needs all four of `prompt`, `response`, `tool-call` and `tool-response` (they may be empty objects, but not all of them), and refuses some protections in some directions (seen live). The service adds defaults, so what is read back differs from what was sent. Never convert one layout to the other silently.
8. A topic in a profile is pinned to a topic **revision**. Updating the topic does not change the profile until `apply` runs again.
9. The API's force delete skips safety checks (`spec:ForceDeleteAIProfile`). scm's `--force` only means "do not ask". Never connect the two.

**Topics in a profile** (old CLI, seen live, but for the first and the last)

- In both layouts, a set of protections has `model-protection`, a list of `{name, action, topic-list, …}` (`generated/management.rs:8852`). An entry of `topic-list` is `{action, topic}`, and `topic` has `{topic_name, topic_id, revision}`, sometimes with a `severity`.
- The entry has the name `topic-guardrails`. The vendor's file and the SDK do not name it. The service took a new one with `options: []` in each of the four directions.
- A list without topics comes back as null.
- After a topic to block was put in, the entry has the action `allow`. The old CLI sets the opposite of the intent. That this action is for texts about none of the topics is a guess.
- Taking a topic out worked in each direction, and deleting it then gave 409 each time.
- The 409 has a list of the profiles and revisions that use the topic (`spec:DeleteCustomTopic`), but the SDK does not pass it on. `scm` looks in the lists of the profiles instead.

**Lists**

10. No list has a total. Return the service's `next_offset` as `More::NextOffset`, never as `More::Yes`. The shared code goes on at that offset, and 0 or none ends the list. A value that is not a whole number is an error, as in `customer_apps.rs`.
11. By default the SDK turns a missing `ai_profiles`, `custom_topics` or `examples` into an empty list (`sdkdocs:RESPONSE_DEFAULTS.md`). Use `RequestOptions::without_response_defaults()` (`sdk:config.rs:406`) and fail when the list is missing, as `iam.rs` does. For keys and apps a missing list is visible; make it an error too. Since 0.11.0 the SDK's own walks refuse such a page for topics. For profiles, keys and apps they still take it for an empty one, so read single pages there.
12. `latest_only` and `list_latest_by_id` for topics fail rather than return part of the list if they reach 10,000 items, 64 MiB or 1,000 pages (`sdkdocs:MANAGEMENT.md:29`), or 60 seconds for all pages. `scm` uses neither (section 2, topics) and has none of these limits; each request has 60 seconds of its own.

**Deletes**

13. A delete answer of any JSON shape with status 2xx counts as success (`generated/management.rs:976, 2604, 6955, 7335`). No asynchronous delete is documented. The message in the answer is free text; do not parse it.

**Dashboard**

14. The old scan-log call (`management/inventory.rs:59-158`) can answer 200 with an empty body. That means "no evidence", never "no activity" (`sdkdocs:MANAGEMENT.md:60`). Do not use it.
15. An application name there comes from the metadata of the scans. It need not be a registered customer app, and one name can have several IDs. Refuse an ambiguous name.
16. A session page can be shorter than asked for without being the last. Follow the total. If it is missing, use `More::Unknown`.
17. The answer has `sub_scan_req_id`, the query wants `scan_sub_req_id`. Zero is a valid value, not "missing".

**Scanning**

18. Only the action `allow` with no error, timeout or failure means allowed. The SDK does not map unknown actions to anything (`sdkdocs:SCANNING.md:39-42`). Everything unclear must fail.
19. Undeclared fields of scan content are dropped by the SDK type (`content.rs:6-7`). If scm accepts content from a file, refuse unknown fields.
20. Scans are not repeated automatically. If an answer is lost, the scan may have happened. A batch must save "about to send" before each request and never send that part again. A refused connection is also reported as unknown.
21. One async scan ID returns several rows, in any order. Match them by `req_id`, and never by position. The published API gives `complete` and `pending` as examples of `status`, and no full list. `completed` and `failed` are known only from the old CLI. `scm` takes `complete` and `completed` for finished.
22. The schema of the published API requires `timeout`, `error` and `errors` in each `result`, but its own example of finished results (`ExampleAsyncScanResults`) leaves them out. Since 0.11.0 the SDK reads such a result, and one that is null or empty. It is `unclear`: a missing flag is not `false`. Seen live (one development tenant, 2026-12-24): both finished results of a batch, one allowed and one blocked, had `timeout: false`, `error: false` and `errors: []`. A result with content but without `action`, `category` or its IDs, or with null for a flag, still fails the whole answer, and so does a field that is sent twice.

## 6. Old to new commands

New forms leave out `scm airs runtime`. All 46 old commands are here.

| Old (`airs runtime …`) | New | Notes |
|---|---|---|
| `profiles list` | `profiles list` | `--all-versions` becomes `profiles revisions <item>` |
| `profiles get` | `profiles get <item>` | `--revision`, `--all-versions` become `profiles revisions` |
| `profiles create` | `profiles create --file` | About 25 policy flags dropped at first (decision 6) |
| `profiles update` | `profiles update <item>` | The same. The policy: `profiles import --file` |
| `profiles delete` | `profiles delete <item>` | |
| `profiles cleanup` | `profiles prune [<item>]` | |
| `profiles backup` | `profiles export` | Topics: `topics export` |
| `profiles restore` | `topics import`, then `profiles import` | Remapping to another tenant: decision 7 |
| `topics list` | `topics list` | |
| `topics get` | `topics get <item>` | `--revision` dropped at first; low use |
| `topics create` | `topics create` | No longer updates an existing topic; use `import` for that |
| `topics update` | `topics update <item>` | |
| `topics delete` | `topics delete <item>` | |
| `topics apply` | `topics apply <item> --profile` | |
| `topics revert` | `topics revert <item> --profile` | |
| `topics eval` | `topics eval <item> --profile --file` | `--prompts` becomes `--file` |
| `topics sample` | Dropped | The help of `topics eval` and the docs site have an example |
| `api-keys list` | `api-keys list` | |
| `api-keys create` | `api-keys create` | `--config` becomes `--file`, `--key-file` becomes `--secret-output` |
| `api-keys regenerate` | `api-keys regenerate <item>` | |
| `api-keys delete` | `api-keys delete <item>` | |
| `customer-apps list` | `customer-apps list` | |
| `customer-apps get` | `customer-apps get <item>` | |
| `customer-apps update` | `customer-apps update <item>` | Now also by name |
| `customer-apps delete` | `customer-apps delete <item>` | |
| `customer-apps consumption` | `customer-apps consumption [<item>]` | |
| `deployment-profiles list` | `deployment-profiles list` | |
| `exception-patterns create` | `exception-patterns create` | |
| `dashboard applications` | `applications list` | |
| `dashboard application` | `applications get <item>` | |
| `dashboard application-violations` | `applications violations <item>` | |
| `dashboard top-applications` | `applications ranking` | |
| `dashboard violations-trend` | `applications trend` | |
| `dashboard apps-list` | `applications list` | Dropped as a separate command if the overview has the same apps (UNKNOWN; check first) |
| `sessions list` | `sessions list` | |
| `sessions get` | `sessions get <item>` | |
| `sessions transaction` | `sessions transaction <item>` | |
| `sessions scan-content` | `sessions content` | |
| `sessions chart` | `sessions chart` | |
| `scan` | `scan` | `--scanner` (decision 2) and `--record-history` (part of the MCP service) are dropped |
| `bulk-scan` | `scan-batches start` | Name banned by the grammar |
| `resume-poll` | `scan-batches resume <item>` | |
| `scan-logs query` | `scan-results search` | |
| `scan-logs results` | `scan-results lookup --scan-id` | |
| `scan-logs reports` | `scan-reports lookup --report-id` | |
| `report` | Dropped | Decision 12 |

For the dashboard, `sessions` and `scan-logs query`, `--interval N --unit days` becomes `--days N` (`--time-interval` too, in `consumption`). Windows in hours are dropped; the shortest is `--days 1`.

`airs runtime dlp …` is already mapped to `scm dlp …` in DESIGN section 5. A command that moved needs an entry in `old_wordings.rs`, and so does each flag that changed. `tests/airs/old_commands/runtime.txt` types all of them (#184).

## 7. What the shared implementation cannot do today

1. **Who made the change.** Done in #50: `.updated_by`, `.updated_by_at` and `.deleted_by_name`. Deleting a key or an app needs `updated_by`, creating a key needs `created_by`. Delete closures get only the item. An everyday verb cannot have an extra flag, and `.prepare` does not see the tenant.
2. **An ID that changes with each update.** `Identity` assumes it is stable; `replace` refuses a file with the previous ID (`run.rs:867`). Done in #53: `Identity::id_changes` makes the ID in a file informative only.
3. **Revisions.** No way to say "several items share a name, take the highest revision". Done for topics (#52) by returning only the latest from the list closure.
4. **Items with more than one identifier.** `applications get`, `sessions get` and `sessions transaction` stay hand-written.
5. **`get` needs HTTP 404 for "missing"**, and the answer must carry the same ID field. Hence no `.get` for profiles, topics and sessions.
6. **Filters with a default.** Done for the time window in #56: `.days` and `query.days()`. `.filters` still has none.
7. **A second credential and host.** Done in #68 and #70: `connection::scanner`. `doctor` does not change: it does not check the scanner.
8. **A field that is a secret when given to `create` and hidden when read.** `Field::secret` covers this; confirm that `auth_code` works where no change call exists.
9. **A message after a delete** (the previous revision is now the latest). `.delete_warning` covers the question, not the result. Done in #53: `.delete_note`.
10. **Actions that change another resource** (`topics apply` changes a profile). `.action` finds the topic, but the profile has to be found by hand. Since #56, `Resource::on_items` finds an item of any resource for a hand-written command, and since #72 `Resource::find` finds items of several with one connection.

## 8. Decisions for the product owner

1. **Where do scanner credentials live?** Decided: D2 in the PRD and [ADR 0007](../../adr/0007-a-registered-tenant-can-hold-more-credentials.md). In the tenant file, as optional settings for API key, token and scan endpoint, set by `tenant add`/`update` through standard input, file or prompt. `migrate-to-scm-cli` then copies them. This changes DESIGN section 6.
2. **Named scanners per application (`--scanner`)?** Decided: no (D3 in the PRD). One scanner per registered tenant.
3. **What is sent as `updated_by` and `created_by`?** The vendor file calls it an email address. Default to the tenant's `client_id`, with `--updated-by` to override. Whether the service accepts a client ID that is not a person is UNKNOWN; test once.
4. **Is the auth code a secret?** Yes: hide it in output and take it from a file or standard input. Better still, let `api-keys create --deployment-profile <name>` look it up, so nobody has to see it.
5. **What does deleting a profile do?** Delete the latest revision only, as the API does, and say plainly which revision becomes the latest. Offer `prune` for old ones. Do not delete all revisions silently.
6. **Policy flags on profiles?** Files only at first. Add a few flags later if they are missed; two policy layouts make flags risky.
7. **Restore into another tenant** (DLP profile mapping, name prefixes, conflict rules)? Not in `import`. Refuse a policy whose topics or DLP profiles do not exist, and consider a workflow later.
8. **The API's force delete?** Leave it out at first. If needed, name it `--detach`, never `--force`.
9. **Exit code when a scan is blocked?** 0: the command worked, and the verdict is in the output. Failed or unclear scans exit 1. Consider `--fail-on-block` (exit 1) for pipelines.
10. **New name for `bulk-scan`?** `scan-batches start` and `resume`.
11. **`dashboard` as a group?** Drop it for `applications` and `sessions`, because the grammar wants resources.
12. **How much of `report` to port?** Decided: none (D4 in the PRD).

## 9. Suggested issues

Each is one pull request and includes tests against the local fixture server, grammar registration, old wordings, DESIGN, docs site, skill and the generated command reference.

1. **Start `scm airs runtime`** with the `management` feature, `/aisec` client, `deployment-profiles` and `exception-patterns`. Smallest useful piece.
2. **Name who made a change** (gap 1) and `customer-apps`. Needs decision 3.
3. **`api-keys`** with one-time secrets and `regenerate`. Needs 2 and decision 4.
4. **`topics`** everyday verbs. Needs 1.
5. **IDs that change** (gap 2) and `profiles` everyday verbs. Needs 1.
6. **`profiles revisions` and `prune`.** Needs 5.
7. **`topics apply` and `revert`.** Needs 4 and 5.
8. **`applications`** and `customer-apps consumption`. Needs 1 and 2.
9. **`sessions`.** Needs 1.
10. **Scanner credentials**: tenant settings, connection, migration. Independent of 1 to 9.
11. **`scan`.** Needs 10.
12. **`scan-results lookup` and `scan-reports lookup`.** Needs 10.
13. **`topics eval`.** Needs 4 and 11.
14. **`scan-batches start` and `resume`.** Needs 11 and 12. The riskiest one: write the crash and resubmission tests first.
15. **`scan-results search`.** Needs 9 and 12.

## UNKNOWN

- What the action of `topic-guardrails` itself means, and what the scanner does with a topic to allow if that action is `allow`. `topics apply` takes it for the action for texts that are about none of the topics.
- Whether the service takes `topic: null` in a change. It sends that itself, so `scm` sends it back, and `topics revert` writes it for a list that lost its last topic. Taking out the whole entry was seen to work.
- Whether the revision of a profile always goes up by one. It did in the old CLI's live run. `topics apply` and `revert` take any other step for a change by somebody else.

- Whether the scanner blocks a prompt that is about none of the topics that a profile allows, and what its answer then says. `topics eval` takes it that the verdict is `block` with `topic_violation`.
- Whether `topic_violation` is always there, and whether the answer names the blocked topics as the profile spells them. Where it does not, `topics eval` counts the row as unclear and never guesses.
- How many scans in a second the scanner takes, and whether its HTTP 429 says how long to wait. `topics eval` stops at the first one.
- Whether the scanner takes the ID of a profile that was changed after it was looked up.
- Which layout counts if an entry of a policy has topics in the older one and anything in the newer one. `topics eval` refuses such a profile.
- Whether `topic_id` stays the same across revisions. The old CLI assumes it does, and so does `scm` since #52: otherwise every revision would be a topic of its own. The name of a changed topic would be ambiguous, and after a rename the old name would still find the old revision, on which `update` and `delete` would act. Needs a live check (D5 in the PRD).
- Whether deleting a topic removes all its revisions, or only the latest as for profiles.
- Whether an update addressed to an old revision's `profile_id` is accepted.
- Whether creating a topic with a name that exists is refused.
- Whether updating a profile without `dlp_tenant_id` clears the binding.
- What renaming a profile does to its older revisions: whether they keep the old name and are then listed as a profile of their own. If they keep it and none is called the latest, `prune` without an item refuses, and nothing in `scm` deletes them.
- Whether `latest=true` goes by the name or by something that the answers do not show. If two profiles share a name and only one revision is called the latest, `prune` cannot tell them apart unless two revisions have the same number.
- Whether creating a profile with a name that is taken is refused.
- Whether a PUT clears fields left out, for profiles, topics and customer apps.
- Whether `updated_by` is checked.
- Which units of time a rotation takes, and what an interval of 0 would mean.
- Whether an API key keeps its ID when it is regenerated.
- Whether deleting an API key deletes a customer app that other keys use too.
- Why the service refused a new API key with HTTP 400 (live, 2026-12-24): it had no cloud provider, and named a customer app that had a key already. One of the two, or both, can be the reason.
- Whether deployment profile names and API key names are unique.
- Whether `unactivated` narrows the list of deployment profiles or adds to it. In a live check (one development tenant, read only, on 2026-12-22) both lists had the same two, one `init` and one `activated`, so the list without it can have one that is not activated.
- The largest page the offset lists accept. The SDK's default is 100.
- Which `match_type` values exist besides `exact`, and whether patterns can be listed or deleted in another way.
- Whether a token from the SDK's `oauth()` calls (`sdk:airs/management/oauth_management.rs:57-107`) works for scanning. If so, scanning might need no saved scanner key.
- Which numbers of days the service takes for `applications ranking` and `trend`. The SDK takes any from 1.
- Whether the ranking has every application with violations or only the top ones, and how many. Its answer has no total and no paging. Help says that some may be missing.
- Whether the window of the overview decides which applications are listed. `scm` assumes that it does, and looks for an application in the last 60 days.
- Which numbers of days the service takes for sessions, and which is the longest. `scm` looks for a session in the last 60 days.
- Whether the window of a request about one session leaves out its older scans. `scm` takes it that it does, and asks for 60 days without `--days`.
- Whether the total of a session counts its scans. `scm` takes it so, and `get` fails if fewer come.
- Whether two applications can have a session with the same ID. `scm` takes it that they can.
- Which other fields than the prompt and the response the content of a scan can have.
- Whether the scanner ever sends a finished result without `timeout`, `error` or `errors`, as the example of the published API does, and what that would mean. The ones that were seen had all three (section 5, 22). Also whether it sends a null or empty `result` for a pending scan.
- Whether the dashboard lists every scan in a session, also one that was sent without a session ID, and in which order it lists sessions and scans. `scan-results search` promises neither.
- Whether the dashboard ever lists a session without the name of its application, such as for scans that sent none. It cannot be asked about such a session, so `scan-results search` fails without `--app-name`, and says that the flag helps.
- How long the scanner keeps a result. `scan-results search` shows a scan without one as `unclear`.
- Whether the scanner knows a scan at once after it gave its ID, or answers HTTP 404 for a while. `scan-batches` ends the waiting at a 404, and `resume` asks again.
- How long the scanner keeps the results of a batch. `resume` can only get what is still there.
- Whether `dashboard apps-list` and `dashboard applications` return the same apps.
- Whether `exception-patterns` takes the same form of `x-workspace-id` as the others (section 1), what the statuses of a workspace mean here (one that was `broken` still showed its profile), and what the service does with a change in one that is not the default. The live check only read.
