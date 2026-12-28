# Enterprise DLP (`scm dlp`)

How to read this file. Part 1 of it, `data-patterns` and `dictionaries` (#327), is built, and [DESIGN](../DESIGN.md#enterprise-dlp) describes what it does. The rest is a plan. One real tenant was read on 2026-12-28: `live.md` next to this file has what it answered, and that wins over the documents ("live" below). No write was tried. Short forms:

- `sdk-md` and `old-md` = working notes about the SDK (0.13.1) and the old CLI, which are not kept here.
- `sdk:` = `scm-sdk-0.13.1/src/dlp/`, `res:` = `crates/scm-cli/src/resource/`, `DESIGN` = `docs/DESIGN.md`.
- **NEW** = the shared implementation cannot do it yet. **UNKNOWN** = no source says it.

## 1. Commands

The domain is flat, as `iam` is: `scm dlp <resource> <verb>`. Host: `Service::Dlp`, which is there already (`crates/scm-cli/src/tenant/mod.rs:91,112`). SDK feature: `dlp`, turned on in issue 1. Sign-in: the OAuth client of the tenant. 11 resources, 57 commands.

| Resource | Verbs | SDK client and calls | Issue |
|---|---|---|---|
| `data-patterns` | list, get, create, update, replace, delete, export, import | `data_patterns()`: `list`, `get`, `create`, `patch`, `replace`, `delete` | 1 |
| `dictionaries` | list, get, create, update, replace, delete, export, import | `dictionaries()`: `list`, `get` (with keywords), `create`, `patch`, `replace` (create and replace are multipart), `delete` | 1 |
| `data-profiles` | list, get, create, update, replace, export, import | `data_profiles()`: `list`, `get`, `create`, `patch`, `replace`. The service cannot delete one | 2 |
| `document-types` | list, get, create, delete | `document_types()`: `list`, `get`, `create` (multipart), `delete`. No change yet, see section 3 | 2 |
| `edm-datasets` | list, get, delete | `edm_datasets()`: `list`, `get`, `delete` | 2 |
| `filtering-profiles` | list, get, update, replace | `data_filtering_profiles()`: `list`, `get`, `replace` for both changes | 3 |
| `endpoint-policies` | list, get, create, update, replace, delete | `endpoint_policies()`: `list`, `get`, `create`, `patch`, `replace`, `delete` | 3 |
| `peripherals` | list, get, create, update, replace, delete, export, import | `peripherals()`: `list`, `get`, `create`, `replace` for both changes, `delete` | 3 |
| `ocr` | list, get, update | `GET /v2/api/ocr` as a `RawRequest` for `list` and `get`, see section 2; `ocr()`: `update` | 3 |
| `incidents` | list, get, update, content | `incidents()`: `query` and `results` for `list`, `get`, `update`; `get` with snippets for `content` | 4 |
| `reports` | get, content | `GET /v1/public/report/{id}` as a `RawRequest`, see section 9 | 4 |

- `update` with a `patch` call is `.update`; with only a PUT it is `.replace`, which reads the item, changes it and sends all of it. Several resources give both calls, as `iam.rs` and `airs/gateway/egress_allowlist.rs` do.
- `content` is hand-written, on the pattern of `airs runtime sessions content` (`airs/runtime/sessions.rs:119-131`). It is the only verb of its own. Register it in `tests/grammar/registry.rs`.
- GLOSSARY.md:422 already says to keep these incidents apart from those of `scm incidents`. The help of both says it, with `.help_note`.

## 2. Identity

| Resource | Identity | Notes |
|---|---|---|
| Seven of the eight `/v2/api` lists | `Identity::id(IdForm::Hex24, "/id").named("/name")` with `.id_needs_no_list()`. **NEW, small:** the form `Hex24` | Live, the IDs of patterns, dictionaries, filtering profiles and document types are 24 hex digits; peripherals, policies and EDM datasets had no items, so check theirs. With `IdForm::Any` and a name, `scm` never asks for one ID: it reads the whole list first (`res:run.rs:2427-2429`), 24 requests for the 1187 patterns of the tenant, for every `get`, `update` and `delete`. A word of another form is still looked for in the list, also as an ID |
| `data-profiles` | `Identity::id(IdForm::Any, "/id").named("/name")` | IDs of 8 digits. The list is short (27) |
| `ocr` | `Identity::name("/service_name")`, with a list and no `.get` | Live, `GET /v2/api/ocr` without a filter answers a **bare list** of 7 services. The SDK's `get` wants one object (`sdk:ocr.rs:14-32`), so it fails on that; what it answers with the filter was not tried. Read the list with a `RawRequest` and find the service in it. `.answers_with_receipt` without a `get` call reads the list again (`res:receipt.rs`, `read_again`). The list has `airs`, which `update` of the SDK does not know (`models/dlp_api_v2.rs:4516-4529`): refuse a change of it in `.prepare`, with that reason |
| `incidents` | `Identity::id(IdForm::Uuid, …)`, no name | The ID is `/incident_id` in the list and `/id` in `get`. The read call puts it into `/incident_id` for both |
| `reports` | `Identity::id(IdForm::Any, "/report_id")`, no list | The ID is the `report_id` of an incident. Whether AIRS scan reports use the same ID: UNKNOWN |

- Every answer field is optional in the SDK, `id` too. An answer without an ID or with another one is refused by the shared rules.
- **Records that cannot be changed** use `.only_shows`: `is_parent_managed` is true, or `type` is not known to be the customer's. The customer's are `custom` and `file_property` for patterns, `custom` for dictionaries, profiles and document types. An unknown or missing `type` counts as not the customer's. `list` and `get` show them, every change refuses them, `export` leaves them out. Use one text for both cases: "one of Palo Alto Networks or of a parent tenant".
- `filtering-profiles`: live, `type` is `predefined` (26 of 27) or `custom` (1). The same rule holds: only `custom` can be changed, as in the old CLI (`src/dlp/mod.rs:241-289`, which refuses `predefined`). Whether the service would take a change of a predefined one is UNKNOWN.
- `document-types` had no `is_parent_managed` in any of 44 items: a missing one is not "true", so `type` decides.
- `endpoint-policies` and `peripherals` have neither field.
- **Deleted patterns.** Live, none of the 1187 listed patterns was `deleted` (`active`, `disabled`, `deprecated`), but nobody knows whether one was ever deleted there. The delete of a pattern archives it; `get` then has `status: deleted`. `.deleted_softly` wants a field that is `true` (`res:mod.rs:998-1008`). **NEW:** a form that compares a text, `.deleted_when("/status", "deleted")`. If `list` still sends deleted ones, a name that was used again would be ambiguous, so the lookup by name must skip them. Do not remove them inside the list call: the count would no longer fit the total.

## 3. Fields and flags

There is no `--set`, `--clear` or `--body` in scm: fields have flags, the rest comes with `--file`. (The other domains have no `--set` either; `patch`, `set` and `--body` are banned in `tests/grammar/registry.rs:47-50`.) `update` cannot remove a field, `replace` can.

| Resource | Flags (required for `create` in bold) | Only in `--file` | Read-only |
|---|---|---|---|
| `data-patterns` | **`--name`**, `--description`, `--type custom\|file_property` (custom if left out), `--technique` (`regex` if left out), `--confidence-level` (repeat), `--proximity-keyword` (repeat), `--proximity-distance`, `--delimiter`, `--regexes-file` | `matching_rules.metadata_criteria`, `tags`, regexes with another weight than 1 | `status`, `version`, `license_type`, `is_parent_managed`, `audit_metadata`, `tenant_id` |
| `dictionaries` | **`--name`**, **`--category`** (9 words), **`--region-name`**, **`--keywords-file`**, `--description`, `--case-sensitive` | `keywords` as a list | `type`, `dictionary_metadata`, `detection_*`, `tags`, `attributes`, `is_parent_managed`, `audit_metadata` |
| `data-profiles` | `--name`, `--description`, `--granular`, for `update` only | **`detection_rules`** | `type`, `profile_type`, `profile_status`, `version`, `tags`, `ai_onboarding`, `advance_data_patterns_rule_request`, `is_parent_managed`, `audit_metadata`, `tenant_id` |
| `document-types` | **`--name`**, **`--category`**, **`--technique document_fingerprint\|trainable_classifier`**, `--description`, `--sample-file`, `--positive-file`, `--negative-file`, all for `create` | none | `status`, `type`, `metadata`, `version`, `license_type`, `supported_confidence_levels`, `audit_metadata` |
| `filtering-profiles` | `--description`, `--data-profile-id`, `--direction`, `--log-severity`, `--scan-type`, `--file-based`, `--non-file-based`, `--file-type` (repeat), `--end-user-coaching`, `--euc-template-id` | `rule1`, `rule2`, `criteria_details`, `exception_rules`, `exclusions`, `is_granular_profile` | `name`, `type`, `version`, `is_parent_managed`, `audit_metadata`, `tenant_id` |
| `endpoint-policies` | `--name`, `--description`, `--severity`, `--enabled`, `--priority`, for `update` only | **`type`**, **`scope`**, **`response`**, `classifiers` | `audit_metadata` |
| `peripherals` | **`--name`**, **`--type usb\|printer\|network_share`**, `--description`, `--vendor-id`, `--product-id`, `--serial-number`, `--model-name`, `--manufacturer-name`, `--printer-type`, `--printer-name`, `--ip-address`, `--server-address`, `--directory-path` | none | `groups`, `version`, `audit_metadata` |
| `ocr` | `--enablement ENABLED\|DISABLED\|REQUESTED`, at `/ocr_enablement` | none | `service_name`, `ocr_enablement_banner`, `audit_metadata` |
| `incidents` | `--notes`, `--resolution-status`, `--priority`, `--tag`, `--assignee-email`, `--assignee-id`, `--assignee-display-name`, `--resolved-by` | none | everything else |

Rules behind the table:

- **A simple pattern needs no file:** `--regexes-file` is a `Field::from_file` at `/matching_rules/regexes`, a text file with one regex per line, each sent with weight 1. Live, all 86 regexes of the 57 custom patterns had weight 1. A repeated `--regex` does not fit: a `Field::texts` holds texts, and the service has objects there, so the comparison after the change would fail. `Field::from_file` can make a list of objects (`res:describe.rs:467-478`).
- **Confidence levels.** The service adds levels after a create (`old-md` section 3), and live all 57 custom patterns had both `high` and `low`. The comparison wants lists of the same length (`res:receipt.rs`, `compare`), so `create --confidence-level high` would be reported as a failure although it worked. `.settle_after` lets the service add levels, never lose one or keep one that a change left out.
- **A profile and an endpoint policy are created from a file only.** Their main parts are trees that no flag can say. A required `Field::only_in_file` does that by itself.
- **What the SDK does not check** is checked in `.prepare`, so that a dry run finds it: an empty `detection_rules`; `scope: {}` or `response: {}` of a new policy; names over the length of the SDK's schema; a proximity distance outside 2 to 1000. The 32 characters for a profile name are second-hand knowledge: leave that to the service.
- **Unknown body fields go through the SDK** without a word. The shared check of a file against the SDK's types covers only what a debug build tests. In `create`, a typing mistake at the top of a file is therefore sent. Compare the answer with what was sent (`.answers_with_receipt` for all of them): a field that did not arrive is then an error.
- **PATCH needs fields that did not change** (pattern `name`, `type`, `detection_config`; profile `name`, `profile_type`; policy the six required ones; dictionary `name`, `category`, `original_file_name`). Give the call a `Map` and complete it from the item in `.prepare`, as `airs/runtime/topics.rs` does.
- **PUT needs the whole object without nulls.** The service writes unset fields as null, and the requests refuse null. Take nulls out in `.prepare`. Unknown fields go along; what `Field::read_only` names does not. `tags` and `ai_onboarding` of a data profile came live and the SDK does not know them: they are not in the PUT, so give both `.untyped` and `Field::must_stay`, and a loss is an error.
- **The words of a filtering profile differ between answer and request.** Live, all 27 have `direction: c2s` and `log_severity: low`; the request takes only `BOTH`, `UPLOAD`, `DOWNLOAD` and `CRITICAL` to `INFORMATIONAL` (`gen:687`). To refuse every other word, as this plan first said, would refuse every change. So the read calls of `list` and `get` return the words of the request, which is what `.answers_with_receipt` asks for (`res:mod.rs:1990-1996`): the severity in capitals, and `c2s` as `UPLOAD`, `s2c` as `DOWNLOAD`, `both` as `BOTH`. The vendor's text names the two sets for the same field, in the order "both, c2s, or s2c" and `BOTH`, `UPLOAD`, … (`v2:4312-4319`); that they pair like this is a conclusion (client to server is an upload), not a statement. Any other word stays as it came, and a change is refused. The help and the docs say that the words are translated. **A release of `update` and `replace` waits for one test with a tenant** (section 14); without it, issue 3 ships `list` and `get` only.
- **A profile with a rule type that the SDK does not know** can be read, but not sent. Refuse with that reason.
- **`--region-name`** is not the common flag `--region`: it is a field of the dictionary. Its help says that the service wants the display name, such as `United States`, and that `us` or `GLOBAL` failed.
- **ID types.** `data_profile_id` in filtering profiles and endpoint policies is a number, but the ID of a profile is text. Live, the number of 26 of 27 filtering profiles was the ID of a listed data profile, so they are the same thing. Still use `Field::integer`: `.refers_to` puts a text into the field (`res:reference.rs:96`), and one number has no profile in the list. The help says that it is the ID that `data-profiles list` shows.
- **No `update` and no `replace` for document types.** Both calls need `original_file_name`. The answer has no such field, and `metadata` was null in all 44 that the tenant has (all predefined). So `update` could never send a true value. Look at a custom one, and add `update` if the name is there.

### Dictionaries

- `get` always asks for the keywords. Otherwise `export` would lose them, and a PUT would need them typed again. The list does not have them, and a change needs them, so `.list_is_not_enough_to_change()`.
- `keywords` is a list of texts in the item, checked in `.prepare`, because a `Field::from_file` has no type check of its own (`res:describe.rs:708`). `--keywords-file` is a `Field::from_file` at `/keywords`: a text file with one keyword per line, empty lines left out. It refuses a `.csv`, because the service takes the first row of a CSV as a header and loses that keyword.
- The call makes the upload: a `.txt` with one keyword per line, whatever the first upload was. The name is that of the existing file with the end `.txt`, or `keywords.txt` for a new one. A keyword with a line break is refused.
- **Two ways to change.** Without new keywords, `update` sends the PATCH, which cannot touch the keywords and which the old CLI ran live; it completes `name`, `category` and `original_file_name` (from `/dictionary_metadata/original_file_name`). `update --keywords-file`, `replace` and an `import` that changes keywords send the PUT with the upload. If the file name is empty, which was seen live, `update` takes the PUT too. Before a PUT that sends back keywords which the user did not give, compare the number of keywords read with `/dictionary_metadata/number_of_keywords` and stop if there are fewer: sending them back would delete the rest. Live, one predefined dictionary had 200 of 200.
- The PUT may answer with nothing (204), so `.answers_with_receipt` reads it again. `tags` and `attributes` are not in the request; whether a PUT clears them is UNKNOWN. Give both `Field::must_stay`, so that a loss is an error.
- Keywords can be more than the 8 MiB of an answer. `Connection::client_for_answers_of` (`connection.rs:86-94`) can raise that, but a description cannot ask for it. **NEW, small:** an answer limit for a resource. 32 MiB, as the old CLI had. An upload over 8 MiB stays an error of the SDK.

## 4. Lists

- The eight lists use `.list_by_page_checked(FirstPage::Zero, 50, …)` and single `list` calls. **Never the SDK's `list_pages`, `list_items` or `list_all`:** they can stop after one page without an error (`sdk:common.rs:107-142`).
- One helper `dlp/page.rs` turns an answer into items and `More`. It reads `totalElements`, or `total_elements` from `extensions`, and returns `More::Total`. Live, every list had a total, so a page without one is an error, as DESIGN has it for the shared configuration ("A list without a total is an error"). It never compares the number of rows with the size it asked for.
- If the page says a smaller `size` than was asked for, nothing is lost: the service then counts its pages in that size too. The shared code also finds a repeated page, a total that shrinks and too few items.
- **Every page needs a sort by something unique.** Live, the 24 pages of the patterns had only 692 different IDs of 1187 without a sort, and all of them with `name,asc` and with `id,asc`. Names were unique, but nothing says that they must be, and two that share one could swap over a page boundary: then the count is wrong and `list` fails each time. So send `sort=name,asc` and then `sort=id,asc` (the SDK takes several, `sdk:common.rs:76-99`). Live, all eight lists take the two together.
- **A page has at most 50 items,** also if more are asked for, and says so in `size` without an error (live). `total_elements` was right in every list, and all came in snake_case.
- Filters of the service: `filtering-profiles --status enabled|disabled`; `endpoint-policies --enabled true|false`; `peripherals --type` (repeat, sent with commas) and `--with-groups`. The `name` filter of filtering profiles is left out: `--search` does the same.
- The predefined records are in the list. `data-patterns`, `dictionaries`, `data-profiles`, `document-types` and `filtering-profiles` get `--type` as an `.own_filter` on `/type`, so `list --type custom` has only the customer's. That matters: live, 1130 of 1187 patterns are predefined, and the default limit of 100 shows almost none of the customer's. The help of `list` names the flag first. It reads all 24 pages. The old CLI hid them by default; here nothing is hidden without a word, and the help names the flag.
- `--limit`, `--all`, `--name` and `--search` come from the shared implementation. There is no `--offset`, because the API has page numbers.

### `incidents list`

- `POST` starts a query and gives a token; `GET` with the token reads the pages. `scm` hides that. The query is made with `.list_by_cursor`: the cursor is the token with the next offset. A client is made anew for each page, so the token cannot live there.
- **NEW, small:** `.list_by_cursor` has no `_checked` form, so its call cannot fail with an error of ours. It needs one.
- `PENDING` is not an empty list. `scm` waits with `wait::until_done`, asking `results` again, for 60 seconds, then fails and says that the service is not finished. No `--wait-timeout` in the first version.
- An empty page before `total_rows` is reached is an error.
- **`--cursor` goes on with an old query,** and the token decides the window and the filters. So a filter, `--start` or `--end` beside `--cursor` is a usage error, never ignored. The `--days` shown is then not looked at; the help says so.
- Live, `HOUR_24` and `DAY_30` answered `READY` at once, with no rows and `total_rows: 0`. No incident was ever seen, so all about their fields comes from documents.
- The window: `--days 1|7|30|90`, default 7 (`HOUR_24`, `DAY_7`, `DAY_30`, `DAY_90`). `--start` and `--end` give `CUSTOM`, sent in milliseconds; both are then needed, which the call checks. They win over the default of `--days`. The two go together in one description (`res:check.rs:80-88`, `res:command.rs:73-80`), and `flags::days(…).conflicts_with_all(["start", "end"])` refuses both typed, because a default is no conflict for `clap`. Nothing new is needed.
- Filters: `--status`, `--severity`, `--channel`, `--data-profile`, each repeatable, and joined with `AND`. The service has a text language for filters, and how to escape a quote is UNKNOWN: refuse a value with `'`. No raw `--filter`.
- `--severity` takes `critical`, `high`, `medium`, `low`, `informational`, and `scm` sends 5 to 1.
- `max_rows` is never sent. Whether the service then has a cap of its own is UNKNOWN: check with a tenant.

## 5. Columns of `list`

| Resource | `pretty` and `table` |
|---|---|
| `data-patterns` | name, ID, type, technique, status, version |
| `dictionaries` | name, ID, type, category, region, number of keywords |
| `data-profiles` | name, ID, type, profile type, status, version |
| `document-types` | name, ID, type, category, technique, status |
| `edm-datasets` | name, ID, index status, region |
| `filtering-profiles` | name, ID, data profile ID, direction, log severity, file based, non-file based |
| `endpoint-policies` | priority, name, ID, type, severity, enabled, action |
| `peripherals` | name, ID, type, model, serial number or address |
| `incidents` | ID, created, severity, status, priority, action, control point, data profile ID, report ID |

- Source, destination, users and assignees of an incident are only in JSON and in `get`. `--search` looks only at these columns.
- **The times of an incident.** The vendor's examples have microseconds, while queries use milliseconds. `Field::milliseconds` would show a year far away. **NEW, small:** `Field::microseconds`, after the unit was seen with a tenant. Until then show the number as it came.
- `edm-datasets get` shows column names of the customer's data, no values.

## 6. What asks first

| Command | Asks | What it says |
|---|---|---|
| Every `delete` | yes | Name and ID. For patterns: it is archived. For patterns, dictionaries, peripherals and EDM datasets: whether something still uses it is not known, so check first. An EDM dataset cannot be made again with `scm` |
| `ocr update` | yes | That it switches reading text in images for everything that uses this service in the tenant |
| `filtering-profiles update`, `replace` | yes | That it changes what every firewall and user behind this profile may send |
| `endpoint-policies update`, `replace` | yes | That it is for the endpoints in the scope of the policy, and whether it is enabled |
| `endpoint-policies create` | no | The file has to say `enabled`. The help recommends `enabled: false` and `--dry-run` first |
| `data-profiles create`, `import` | no | `.create_note`: nothing can delete a profile, and its name stays taken. `import` says it in its help |
| `incidents update` | no | One incident, and it can be changed back. No bulk form |

**NEW:** `.asks_before_change` works only for a singleton (`res:check.rs:413-416`). It must also work for an item, for `update` and `replace`, with `--force`. None of the three has an `import`. The check of the description has to refuse one for a resource with items, until somebody has said how it asks for a whole file. `ocr` needs it because its service name is an identity.

DESIGN section 3 ("A change that asks") and section 7 list each command that asks. Add these there.

## 7. Export and import

- `data-patterns`, `dictionaries` and `peripherals` have both. Patterns whose technique needs data of the tenant (EDM, fingerprint, classifier) can be exported, but are of no use elsewhere: `.export_note`.
- `data-profiles` has both. Its rules name patterns by ID and version, and those are different in another tenant. `.export_note` says that a file is for the same tenant unless the IDs are changed by hand. `scm` does not map them. Before a profile is made from a file, `.create_checked` does not look the patterns up in the first version; the service has to refuse a wrong ID (UNKNOWN whether it does; check before release, because a wrong profile cannot be deleted).
- `filtering-profiles` cannot be created, so there is no import. `endpoint-policies` gets `.without_export`: its file has numbers of profiles and names of users, and a wrong import hits people. `document-types`: the sample is never returned, so `.without_export`.
- `incidents export` of the service is something else, see section 11.

## 8. Dry run

`--dry-run` of the shared implementation: reads what is there, checks the body with the SDK's type, sends no write. It also refuses what section 3 lists. For a dictionary it says how many keywords would be sent, and never which.

## 9. Secrets and private data

No DLP type has a password or an API key.

| What | Where | What scm does |
|---|---|---|
| Matched content of an incident | an unknown field, if `includeSnippets` is true | `get` never asks for it. `.hides_unknown_fields()` hides every top field that is not named, because the service could send it anyway. Only `content` asks |
| Matched content of a report | `scanContentRawReport`, with `fetchSnippets` | `get` asks without snippets and shows `[hidden]` if the field is there. Only `content` shows it. The vendor masks the match, but the text left and right of it had whole card numbers in the vendor's own example |
| People, devices, addresses, links to files in an incident | `get`, JSON of `list` | Shown, because that is what was asked for, as in `scm incidents`. The help says so. `exposure_details` has links that may give access: `.address_at` for `public_url` and `cloud_url` |
| Keywords of a dictionary | `get`, `export`, answers of changes | In JSON and exports, not in `pretty` and `table`, which have the number. The help of `get` and `export` says so |
| Regexes, proximity keywords | patterns | Shown. Never in an error or a trace |
| Users and groups in scopes and exception rules | endpoint policies, filtering profiles | Shown; the help says so |
| `query_token` | cursor of `incidents list` | Shown as the cursor when the limit cut the list. It needs the sign-in too. `guess.rs` could hide it by its name: test it |
| Names in `audit_metadata` | everywhere | `.only_in_json` |

- **`incidents content <incident>`** and **`reports content <report-id>`** have `--show-content` and `--to-file <new file>` and exclude each other. Without either, the command says only whether the service has matched content, and that it was not shown. The file is new and `0600`. The name of the field for v4 snippets is UNKNOWN, so for incidents `content` compares: everything that the answer with snippets has and that no type of the SDK names is the content, and it is shown as JSON.
- `reports` uses a `RawRequest`, as `incidents.rs` does for its details, because the SDK insists on a text for `scanContentRawReport` and the vendor's examples have an object there. Use `Error::of_strata` for its error. Both forms are read.
- DESIGN section 7 "Private data" gets a line for each of these.

## 10. Errors

- **A dictionary** that the service refuses with 400 or 415 without a reason: add that `--region-name` has to be a display name.
- **A profile** with 409: the name may belong to a profile that was deleted in the web interface; take another one.
- **A profile change** with 500: an earlier live run had this too; the profile is likely unchanged, and `get` shows it. Do not say "unchanged" as a fact.
- **`incidents get`** answers with a list. No row: "there is no DLP incident with that ID". `PENDING`: wait as for the list. More than one: does not fit.
- **`incidents update`** can answer 200 with an error in the body: that is exit 1. The number in `success` is not used. Then read the incident again. `resolution_status` is not the name of the field in the answer (`status`), and a field that the service never returns fails the comparison (`res:mod.rs:1994-1996`), so `.settle_after` takes it out; say which words were sent. A word that the service does not take is its own to refuse, since the list of them is UNKNOWN.
- **403**: say that Enterprise DLP may not be licensed or allowed for this service account. Name no role.
- **`document-types create`**: the service goes on in the background. `.saved_note` says it for `inProgress`, with `get` to look; `failed` too. No waiting in the first version.

## 11. Old wording to new form

All start with `airs runtime dlp`, new ones with `scm dlp`. `MOVED` in `old_wordings.rs:563-566` has one row for the group now; each issue replaces its part. All 60 are here.

| Old | New |
|---|---|
| `patterns list`, `get`, `create`, `replace`, `delete` | `data-patterns` with the same verb |
| `patterns patch` | `data-patterns update` |
| `profiles list`, `get`, `create`, `replace` | `data-profiles` with the same verb |
| `profiles patch` | `data-profiles update` |
| `profiles delete` | None: the service cannot delete a data profile |
| `dictionaries list`, `get`, `create`, `replace`, `delete` | `dictionaries` with the same verb |
| `dictionaries patch` | `dictionaries update` |
| `filtering-profiles list`, `get`, `replace` | The same |
| `document-types list`, `get`, `create`, `delete` | The same |
| `document-types patch`, `document-types replace` | None: both need the name of the first file, which the service does not show. `document-types create` makes a new one |
| `edm-datasets list`, `get`, `delete` | The same |
| `endpoint-policies list`, `get`, `create`, `replace`, `delete` | The same |
| `endpoint-policies patch` | `endpoint-policies update` |
| `ocr get` without `--target-service` | `ocr list` |
| `ocr get --target-service`, `ocr update` | `ocr get <service>`, `ocr update <service>` |
| `peripherals list`, `get`, `create`, `replace`, `delete` | The same |
| `reports get` | `reports get`, and `reports content` for `--fetch-snippets` |
| `incidents query`, `incidents results` | `incidents list` |
| `incidents get` | `incidents get`, and `incidents content` for `--include-snippets` |
| `incidents update` | `incidents update <incident>`, one at a time |
| `incidents export` | `incidents list --all --output json` |
| `legacy-incidents list`, `get` | `incidents list`, `incidents get`. The IDs may be different |
| `legacy-incidents set-assignee`, `set-notes`, `set-resolution-status` | `incidents update` |
| `legacy-incidents delete-notes` | None: the current API does not say how to remove notes |
| `legacy-incidents list-assignees`, `get-assignee`, `save-assignee` | None: the vendor has deprecated them, and assignees now come from access policies |
| `backup` | `export` of `dictionaries`, `data-patterns` and `data-profiles` |
| `restore <file>` | `import --file` of the same three, in that order |

| Old flags | New form |
|---|---|
| `--body`, `--body-file`, `--config` | `--file` |
| `--set k=v` | The flag of the field, or `--file` with `replace` |
| `--clear k` | `replace --file` without the field |
| `--include-predefined` | None: they are in the list; `--type custom` leaves them out |
| `--sort`, `--max`, `--size`, `--page`, `--offset` | `--limit`, `--all` |
| `patterns --regex`, `--weighted-regex`, `--tag`, `--confidence-levels` | `--regexes-file`; `--file`; `--file`; `--confidence-level` |
| `profiles --pattern-id`, `--combinator`, `--confidence`, `--profile-type` | `--file` |
| `dictionaries --file` (keywords), `--metadata-file`, `--region`, `--classification` | `--keywords-file`, `--file`, `--region-name`, none |
| `dictionaries --keywords`, `--include-keywords` | None: `get --output json` has them; no list has them |
| `document-types --file`, `--positive`, `--negative` | `--sample-file`, `--positive-file`, `--negative-file` |
| `ocr --target-service` | The argument |
| `peripherals --peripheral-type` | `--type`, repeated |
| `incidents --time-range`, `--filter`, `--token`, `--page-size`, `--max-rows`, `--sort-by`, `--sort-order`, `--include-data-profiles` | `--days` or `--start` and `--end`; the filter flags; `--cursor`; `--limit`; the last three none |
| `backup --output-file`, `restore --dry-run` | `--to-file`, `--dry-run` |
| `backup --resources`, `--max-pages`, `--skip-unsupported`, `--file-format`; `restore --expect-tsg`, `--allow-other-tenant`, `--name-prefix`, `--on-conflict`, `--pattern-map`, `--skip-unresolved` | None: change the file |

`dictionaries --file` had another meaning, so its error needs words of its own: a keyword file after `create --file` is no definition. An old backup file is not read by `import`.

## 12. Left out, and why

| What | Why |
|---|---|
| Change of document types | The service does not show a field that both calls need |
| The filter `name=` of the lists | Live, it finds a part of a name without case. It is documented for filtering profiles only, and the SDK has it only there |
| All nine legacy incident calls | Deprecated by the vendor. Live, the list needs `region` (400 without it), and `/v2/api/incidents/assignee` answered 503. A plain `get` there can return matched content, with no switch against it. The current API has the same work but for `delete-notes` |
| The export link of incidents | It works without a login for 5 minutes and leads to a host of another company; fetching it needs a downloader and unpacking. `list --all` gives the same incidents. Add it if somebody has more than that can read |
| Bulk change of incidents | One wrong call hits many, and the meaning of the count in the answer is not clear |
| Delete of profiles; create of filtering profiles; upload of EDM data; groups of peripherals | The API has none (delete of a profile answered 501) |
| Mapping of pattern IDs between tenants | A workflow, not an everyday command. Only if asked for |
| Raw filter text, columns and sort of incidents | Their words are not documented |
| Waiting for document types | `get` shows the state |
| Reports as HTML | Out by the owner's rule |

## 13. Tests

Each runs the built binary against a server on this machine. Names are made up here, not taken from the old CLI.

1. **Lists:** 120 dictionaries, pages capped at 50 with `total_pages` and `total_elements`: `--all` shows 120. The same with camelCase; without any total (error), with a total that is too large (error), with a repeated page (error). Each request has both sorts. `get` of 24 hex digits makes one request and reads no list.
2. **Guards:** predefined, parent-managed and unknown `type`: `update`, `replace` and `delete` exit 1, also with `--dry-run` and `--force`, and no write arrives. `export` leaves them out with a message.
3. **PATCH:** `data-patterns update --description` sends the change and the required fields only, with the merge-patch content type. The same for profiles, policies and dictionaries. A dictionary update without keywords sends no upload.
4. **PUT:** nulls are not sent, unknown fields are; `c2s` and `low` are read as `UPLOAD` and `LOW` and sent like that; a strange `direction` stops before the request. A field lost after the change is exit 1.
5. **Dictionaries:** the parts of the upload byte by byte; the first keyword is there; fewer keywords than the count stops; 204 is followed by a read; `.csv` is refused; keywords are in JSON and never in `pretty`, status, errors or the trace.
6. **Deleted pattern:** `delete` says "archived"; a second delete and a change are refused; a new one with the same name is found.
7. **Questions:** each row of section 6: no terminal without `--force` exits 1 and sends nothing; `--dry-run` does not ask.
8. **Incidents:** `PENDING` twice and then rows; always `PENDING` (error, not an empty list); three pages; an empty page too early; `CUSTOM` in milliseconds; a value with a quote is refused; `--cursor` goes on.
9. **Private content:** an incident with an unknown field and a report with an object and with a text: `get` shows no part of it in any format, `content` says only that it is there, `--show-content` shows it, `--to-file` is `0600` and never overwrites. The trace has none of it.
10. **`incidents update`** with 200 and an `error`: exit 1.
11. **OCR:** a bare list of services; 204, then the list again. A service that is not in the list is an error (exit 1) that does not repeat the word. `airs` can be shown and not changed.
12. **Old wordings:** all 60 lines of `docs/airs/old-commands.txt:19-78` with their flags, in `tests/airs/old_commands/`.
13. The grammar test, the command reference, the guide and the skill, as AGENTS.md demands.

## 14. With a real tenant

Read-only first, in this order. Note only shapes, never values.

Known now, see `live.md`: all lists answer, paging, sizes, the sort of patterns, unknown pattern is 404, the shape of `ocr`. Still open, read-only:

1. Settled on 2026-12-28: all eight lists take both sorts together.
2. `get` of a custom dictionary and a custom document type: are the keywords there, does their number fit, is there `original_file_name`? The tenant had none.
3. `total_rows` over 1000, `PENDING`, and the unit of the dates, as soon as there is an incident. Then `incidents get` of one.
4. `reports get` of its `report_id`: text or object without snippets? Is there matched content even without snippets?
5. `content` last, with incidents that somebody made with test data: the name of the field.

Then writes, only what can be undone: one pattern, one dictionary and one peripheral: create, update, replace, export, import, delete. Whether `replace` keeps `tags` of a dictionary. One endpoint policy with `enabled: false` and a scope that hits nobody, if the tenant has endpoint DLP.
**Not without a person:** a data profile (it stays for ever), OCR, a filtering profile (the test of its words: `update --description` of a custom one, and see that `direction` is still `c2s`), an EDM dataset, an incident of a real person.

## 15. Issues

1. **`dlp data-patterns` and `dlp dictionaries`.** Done with #327. The SDK feature, the domain in `cli.rs`, `dlp/page.rs`, `.deleted_when`, `IdForm::Hex24`, the answer limit; their old wordings. Depends on nothing.
2. **`dlp data-profiles`, `document-types` and `edm-datasets`**, and the wordings of `backup` and `restore`. Depends on 1.
3. **`dlp filtering-profiles`, `endpoint-policies`, `peripherals` and `ocr`**, with the question before a change of an item. The change of a filtering profile comes only after its test with a tenant. Depends on 1.
4. **`dlp incidents` and `reports`**, with `.list_by_cursor_checked`, the times, `content`, and the wordings of the legacy incidents. Depends on 1.

## 16. Decisions

| # | Question | Recommendation | Needs a person |
|---|---|---|---|
| 1 | Build the deprecated legacy incidents? | No; point to the current ones | no |
| 2 | Build the export link of incidents? | Not now; `list --all --output json` | no |
| 3 | Hide predefined records in lists, as the old CLI did? | No; show them, with `--type custom` | no |
| 4 | Should `dictionaries get` show keywords? | In JSON and exports, with a sentence in the help; the other formats have the number | no |
| 5 | How to give the regexes of a simple pattern without a definition file? | `--regexes-file`, one per line, weight 1; other weights in `--file` | no |
| 6 | Ask before a change of an endpoint policy, a filtering profile and OCR? | Yes; it is live for many people | no |
| 7 | Map pattern IDs so that profiles can move to another tenant? | No; say it in the help | no |
| 8 | May a live test create a data profile that nobody can delete? | No, unless the owner agrees to one with a clear test name. Until then the help says that creating one was not tried with `scm` | yes |
| 9 | May a live test change one custom filtering profile? | Yes, one that the owner names, only its description, and put back afterwards. Without it, `filtering-profiles` can only list and get | yes |
| 10 | Leave out the change of document types? | Yes, until a custom one shows its file name | no |

## 17. What is missing here

- The framework was read, not tried. Whether `.own_filter` may be called `--type` next to a field of that name, and whether `Field::from_file` can sit at the place of a list that is `.only_in_json`, shows only in the build.
- The exact fields of `tags`, `metadata_criteria`, `scope` and `response` are in `rust-structs.txt`, not here.
- The skill and the pages of the guide are not written.

## Corrected by review

Checked against the source of the framework and the SDK, and against `live.md`, which the plan had not used. Nothing was built.

1. **OCR** is a list of services. The SDK's `get` without a filter cannot read it, so there is `ocr list`, read with a `RawRequest`.
2. **Filtering profiles:** the plan refused `c2s` and `low`, which all 27 have, so no change would ever have worked. The words are translated when read, and a change waits for a test with a tenant (new decision 9). Only `custom` ones can be changed.
3. **Document types:** `update` is gone, because the file name that it needs is never shown.
4. **Dictionaries:** a change of the description no longer uploads all keywords again; it uses the PATCH.
5. **Identity:** `IdForm::Any` would have read 24 pages for each command with the ID of a pattern. `IdForm::Hex24` is new, with one request.
6. **Paging:** a second sort by ID, because names need not be unique; a list without a total is an error.
7. **Patterns:** `--regexes-file` in place of `--regex`, which the framework cannot do; levels that the service adds are no failure.
8. **Data profiles:** `tags` and `ai_onboarding`, which the SDK does not know, must stay after a PUT.
9. **Incidents:** filters beside `--cursor` are refused; `--days` with `--start` and `--end` needs nothing new; `resolution_status` is taken out of the comparison.
10. **Count:** 57 as before: one more for `ocr`, one less for document types.

Not checked in this review: the types of endpoint policies, peripherals, EDM datasets, reports and incidents against real answers, because the tenant had none of them; `tags` and `scope` field by field; the two examples of the vendor for reports.
