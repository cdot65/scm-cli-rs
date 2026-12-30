# Area: `scm browser` (Prisma Access Browser)

This is the plan, and all of it is built (#331 to #334). DESIGN says what the commands do, and [live.md](live.md) what a real tenant answered. Both win where they differ from this. Written on 2026-12-28 against the worktree `dlp` of scm-cli-rs and scm-sdk 0.13.1.

Short names for sources:

- `sdk.md`, `old.md` = working notes about the SDK and the old CLI, which are not kept here.
- `spec` = `scm-sdk-rs/contracts/vendor/pan-dev/fdd6556/openapi-specs/prisma-browser/PrismaAccess-Browser-Management-latest.yaml`
- `clients` = `scm-sdk-0.13.1/src/prisma_browser/clients.rs`
- `run.rs`, `reference.rs`, `describe.rs`, `mod.rs` = `scm-cli-rs/crates/scm-cli/src/resource/`
- **[SEEN]** = one real tenant answered so on 2026-12-28, see [live.md](live.md). Only reads were tried.
- **[SPEC]** = only the vendor's file says it. **UNKNOWN** = nobody established it.

## 1. Summary

| | |
|---|---|
| Commands | 122 in 24 resources and 3 commands of the domain itself (`publish`, `discard`, `export-terraform`) |
| SDK feature | `prisma-browser`. Turn it on in issue 1 |
| Client | `PrismaBrowserClient::new(client)` (`clients:56`) with `Service::Sase`. The paths begin with `/seb-api/v1`, so `connection::under` is not needed |
| Sign-in | OAuth of the tenant. No tenant ID is sent, the token has it (`clients:36-43`) |
| Short name | `seb`, which is in DESIGN section 3 already |
| Paging | Opaque cursor: `.list_by_cursor`, 1000 on a page |
| Draft | Users, devices and requests act at once. Everything that configures goes to one draft of the whole tenant, and `scm browser publish` makes it live |

Five facts that shape the design:

1. **The tenant has 75909 applications, nearly all of them the vendor's catalog** [SEEN]. 1000 of them are 770 KB, so the whole list is about 76 requests and 58 MB. No command may read it all to find one name or to export.
2. **A cursor also comes on the last page** [SEEN]. Only `pageInfo.hasNextPage` says whether there is more. A list call that hands on every cursor would ask once too often.
3. **What is read is not what is written.** Rules, application groups and applications come with objects (`{id, name}`) and are written with IDs.
4. **Four creates lose the new ID** in the SDK: applications, bulk create, application groups, tags (`clients:591, 664, 791, 873`).
5. **`publish` and `discard` take the whole draft, also what others changed** (`spec`, "Publish Draft" and "Discard Draft").

**The grammar has no `--set`.** The task for this file names `--set` "as in the other domains", but they have none: DESIGN section 5 maps each old `--set` to `--file`. This design follows DESIGN.

## 2. Commands

### 2.1 Resources

All are under `scm browser`. "R" = `list`, `get`.

| Resource | Verbs | SDK calls | Issue |
|---|---|---|---|
| `users` | R; `suspend` `resume` `force-reauth` | `users()` `list` `get`; the same names | 1; 4 |
| `user-groups` | R; `create` `update` `delete` `export` `import` | `user_groups()` `list` `get` `list_members`; `create`, `update` (PUT of membership changes), `delete` | 1; 2 |
| `devices` | R; `suspend` `resume` `force-reauth` `archive` `unarchive` `delete` | `devices()` `list` `get`; the same names, `restore` for `unarchive` | 1; 4 |
| `device-groups` | R; `create` `update` `replace` `delete` `export` `import` | `device_groups()` `list` `get`; `create`, `patch`, `update` (PUT), `delete` | 1; 2 |
| `applications` | R; `create` `update` `delete` `export` `import` | `applications()` `list` `list_by_type` `get`; `RawRequest` for create, `patch_by_type`, `delete` | 1; 2 |
| `application-categories` | `list` | `applications().categories` | 1 |
| `application-groups` | R; `create` `update` `delete` `export` `import` | `application_groups()` `list` `get`; `RawRequest` for create, `patch`, `delete` | 1; 2 |
| `application-tags` | R; `create` `update` `delete` `export` `import` | `application_tags()` `list` `get`; `RawRequest` for create, `update` (PUT), `delete` | 1; 2 |
| `application-plugins` | R; `create` `replace` `delete` | `applications()` `list_plugins` `get_app_plugins`; `create_…`, `update_…` (PUT), `delete_…` | 4 |
| `policy <plane>-rules`, four of them | R; `create` `update` `delete` `move` | the plane's `overview` `get_rule`; `create_rule` `patch_rule` `delete_rule` `patch_positions` | 1; 3 |
| `policy <plane>-sections`, four of them | R; `create` `update` `delete` `move` | the plane's `overview` `get_section`; `create_section` `update_section` (PUT) `delete_section` `patch_positions` | 1; 3 |
| `assets` | `create` | the six `upload_…` of `assets()` | 3 |
| `user-requests` | R; `approve` `decline` `revoke` | `user_requests()` `list` `get`; `action`, `revoke` | 1; 4 |
| `screenshots`, `recordings` | `list` | `evidences()` `list_screenshots`, `list_recordings` | 1 |
| `cloud-storage` | R; `create` `update` `delete` | `integrations()` `…_cloud_storage` | 1; 4 |
| `idp-application-sync` | R | `integrations()` `…_idp_application_sync` | 1 |
| `pending-changes` | `list` | `configuration().pending_changes` | 1 |

`<plane>` is `access-and-data`, `customization`, `security` or `sign-in`, so `scm browser policy security-rules list`. `policy` is the only area. The four planes come from one function that takes the plane, like `shared/`. No plane has a short name in this version.

Count: issue 1 has 40 commands, issue 2 has 28, issue 3 has 33, issue 4 has 21.

### 2.2 Actions and hand-written commands

| Command | Flags | Kind |
|---|---|---|
| `users suspend`, `force-reauth <user>` | `--force`, `--dry-run` | `.action`, `.only_requested`: the answer is only a message (`sdk.md` section 4), and `users get` shows the status |
| `users resume <user>` | `--dry-run` | the same |
| `devices suspend`, `force-reauth`, `archive <device>` | `--force`, `--dry-run` | `.action`. The answer lists the IDs it acted on: fail if this one is not there |
| `devices resume`, `unarchive <device>` | `--dry-run` | the same. `unarchive` because `prompt-sets` has it for the same thing; the service says "restore" |
| `policy …-rules move <rule>` | one of `--top`, `--bottom`, `--before`, `--after`; `--section-id`; `--dry-run` | `.action` with `move_to_place` of `shared/calls.rs` |
| `policy …-sections move <section>` | one of the four; `--dry-run` | the same |
| `user-requests approve <request>` | `--duration` (required), `--comment`, `--dry-run` | `.action` |
| `user-requests decline <request>` | `--comment`, `--dry-run` | `.action` |
| `user-requests revoke <request>` | `--comment`, `--force`, `--dry-run` | `.action` |
| `assets create` | `--kind`, `--file`, `--dry-run` | Hand-written: a file goes up, an ID comes back |
| `publish` | `--change` (repeatable), `--description`, `--draft-update-time`, `--force`, `--dry-run` | Hand-written, of the domain |
| `discard` | `--force`, `--dry-run` | Hand-written, of the domain |
| `export-terraform` | `--resource-type`, `--without-baseline-rules`, `--to-file` | Hand-written, only reads |

- **Each action takes one item**, though the API takes up to 10000. A script can loop, and a slip then hits one person.
- **`publish` is not called `commit`.** `commit` pushes to firewalls and Prisma Access and needs folders; the service calls this one publish. GLOSSARY avoids "draft" and "publish" for the candidate configuration, so add an entry "Draft (of the browser)" that sets the two apart.
- `--duration` takes the vendor's words: `Once 10m 1h 4h 9h 12h 24h 3d 7d 14d 30d 60d 90d` (`spec`, `RequestAction`, line 18740). It is required, because nobody documents what the service does without it.
- `--kind` of `assets` is `background-image`, `browser-icon`, `company-logo`, `eula`, `pac-file` or `web-app-icon`.

**What `publish` does.** It reads every page of the pending changes and stops with a message and exit 0 if there are none. The question and the dry run say: the tenant, how many changes were created, updated and deleted, at most 20 of them by kind and name, how many come from somebody else than this service account if that can be told, and that all users of the browser get them. Then it sends the `draftUpdateTime` that it read, so a change made during the question gives `DRAFT_CHANGED` and nothing is published. `--draft-update-time` takes the time that a dry run printed, for a script that reviews first and publishes later. With `--change <id>` it calls `partial_publish` for those IDs; that call has no such guard, so the two flags exclude each other, and an ID that is not pending is refused before the request.

**The list must be of one draft.** If `draftUpdateTime` differs between two pages, `scm` reads again once and then stops with an error. `discard` and `publish --change` have no guard of the service, so `scm` reads the pending changes again after the question and does nothing if the time has moved. A change in the moment between that and the request is still lost or published; help says so. With `--force`, nothing is asked, but the changes are listed in a message first.

## 3. Identity

- **The ID is always the key.** It has 29 characters, `^0[A-Z]{2}[0-9A-Z]{26}$` (`spec:18594`), and every ID that was looked at has that form [SEEN]. So `scm` can tell it from a name. This needs `IdForm::Pulid` (section 12, N1).
- **An unknown ID gives HTTP 400, not 404** [SEEN, `live.md`]. `read_one` takes only 404 for "not there" (`run.rs`, `read_one`), so without a change (N6) a mistyped ID shows a bare HTTP 400, and an ID that is a name is never looked for as a name.
- **The name** is `/email` for users (names of people are not unique, and people type the address), `/hostname` for devices, `/displayName` for cloud storage, and `/name` elsewhere. Two items with one name are an error that lists both, as everywhere. Whether the service allows two is UNKNOWN for most kinds (`sdk.md` section 10).
- `user-requests`, `screenshots` and `recordings` have only an ID. Whether the last two have the 29-character form is UNKNOWN: use `IdForm::Any`.
- `application-plugins` have the ID of their application (`/applicationId`), and the flag `--application` takes its name or ID. The `id` of the plugin itself is of no use in any call.
- `cloud-storage` and `idp-application-sync`: the vendor gives no form for the ID. `IdForm::Any`; the lists are short.
- `application-categories` have only a name.

**Finding an application.** With `IdForm::Pulid`, `run.rs:2425-2460` gives the call the name that was typed. The call passes it on as `name`. That filter finds parts of names: `github` gave 4 applications in one page [SEEN], and `scm` then takes the exact one. Whether it ignores capitals is UNKNOWN; a name in other capitals is simply not found. Pass the name on **only** for applications, where it was seen. The other lists are short enough, and a filter that is narrower than it says would make a name look missing.

## 4. Lists

All but four use `.list_by_cursor(1000, …)`, with `--limit`, `--all` and `--cursor`. Whole lists: categories, plugins, cloud storage, IDP sync.

Rules for the shared call that reads a page:

- The call of `.list_by_cursor` can only fail with an error of the SDK, and an empty cursor counts as the end (`api.rs:668-683`). The errors below need N7.
- Return the cursor only if `hasNextPage` is true. If it is true and the cursor is missing or empty, that is an error, not the end.
- `cursor` can be text, empty text, null or missing [SEEN: all four].
- `data` has to be there. An empty answer body reads as `{}` in the SDK, and must not look like an empty list.
- `totalCount` comes only on the first page. `.list_by_cursor` has no place for it, so an incomplete list is noticed only by its cursor. Leave it so.

| Resource | Filters of `list`, passed to the service |
|---|---|
| `users` | `--status` (`active`, `suspended`), `--user-group-id` (a flag that takes only an ID ends in `-id`, DESIGN section 3), `--with-deleted` |
| `devices` | `--os-type`, `--user-name` |
| `device-groups` | `--platform` |
| `applications` | `--type`, `--classification` (repeatable; the call joins them with commas), `--url` |
| `policy …-rules` | `--mode`; `--action` for sign-in |
| `user-requests` | `--type`, `--status`, `--user-id` |
| `screenshots`, `recordings` | `--user`, `--start`, `--end`, all required |
| `pending-changes` | `--type` (repeatable), `--changed-by` (an email, a service account or `me`) |

- **There is no `--sort` and no `--param`.** The other filters of the vendor can come when somebody needs them.
- **`applications list` shows the vendor's catalog too**, since that is what the service has. Help says so and names `--type custom`. Types: `custom`, `private`, `non-web`, `catalog`, `localdesktopcustom`, `localdesktopcatalog` (`spec`, `BaseApplication`). The SDK's enum lacks two of them and has two wrong ones, so send the text itself (`Other(…)`).
- **Rules and sections come from one list.** Each resource keeps its own `type` (`Rule` or `Section`) and passes over the other. A third type is an error. The real tenant wrote `Rule` with a capital [SEEN]; compare without case. The four overviews of the real tenant had rules only [SEEN], so a section was not seen.
- **`--user` of the evidence lists** is `.parent_only_to_list` with `users`. The service wants the *external* ID of the user (`spec:7247`), which the item that was found has as `/externalId`. Without one the command stops. The list of parents gives the call only the ID, see N4. `.start_and_end` makes both flags optional (`command.rs:75`), but the service answers 400 without them, so see N8.
- Recordings can be up to an hour late (`spec:7337`). Say so if `--end` is within the last hour.
- **Reads show the draft**, which is the service's default. Help says so. `--published` of `list` and `get` shows what is published (section 17, D3).

## 5. Fields and flags

What is not named here is shown in JSON only, or is `Field::only_in_file`. IDs come by themselves.

| Resource | Columns of `list` | Flags of `create` and `update` | Only in a file |
|---|---|---|---|
| `users` | email, name, status, provider, last seen | - | - |
| `user-groups` | name, provider | `--name`, `--user` (repeatable); `update` has `--add-user`, `--remove-user` | - |
| `devices` | hostname, status, OS type, OS version, last seen | - | - |
| `device-groups` | name, platform, updated | `--name`; `--platform` (only `create`) | `attributes` |
| `applications` | name, type, category, classification | `--name`, `--type` (only `create`), `--description`, `--classification`, `--category`, `--tag`, `--url`; private: `--primary-url`, `--route-to-prisma`, `--cidr`, `--domain-suffix`; non-web: `--address`, `--protocol`, `--port` | `executables`, `strict_mode` of a URL, `iconId`, the RDS fields |
| `application-groups` | name, description | `--name`, `--description`, `--application` (repeatable, also `--add-…`, `--remove-…`) | - |
| `application-tags` | name | `--name` | - |
| `policy …-rules` | position, name, mode, section, default rule | `--name`, `--description`, `--mode`; sign-in also `--action` | `scope`, `controls`, `applications`, `access`, `dataControls`, `dlp`, `loginControls`, `tracking` |
| `policy …-sections` | position, name | `--name` | - |
| `user-requests` | type, status, URL, created | - | - |
| `screenshots`, `recordings` | time, device ID, duration | - | - |
| `cloud-storage` | name, type, status | `--name` and `--type` (only `create`), `--microsoft-tenant-id`, `--microsoft-client-id`, `--client-secret-stdin/-file`, `--google-email`, `--service-account-key-stdin/-file` | - |
| `idp-application-sync` | type, status | - | - |
| `pending-changes` | kind, name, operation, changed by | - | - |

- `device-groups`: values of `--platform` are `Desktop Browser`, `Mobile Browser`, `Browser Extension`, `Chromebook`. Use `.file_takes_any()`.
- `users`: the provider of the real tenant is `scm`, which the vendor does not list, and an account that is not deleted has `deletedTime` `0001-01-01T00:00:00Z` [SEEN]. So show words as they come and never decide by a list of known ones. `deletedTime` is only in JSON.
- `--mode` is `active` or `disabled`, and `monitor` too for access-and-data.
- For customization, security and access-and-data, `create` needs `--file` (`.create_needs_file`). Sign-in needs `--name`, `--mode` and `--action`.
- Limits to check before the request, with the field named: name 300 (access-and-data 350) and description 300 characters for rules, 127 for tags, 255 for the description of `publish`, 30 for a cloud storage name, and the sizes and endings of assets (`sdk.md`, "Assets").

## 6. How changes are sent

- **`applications`: `.update` with PATCH.** The body also needs `type`, which `.prepare` takes from the item. For `urls` and `cidrs` `.prepare` makes `{add, remove}` out of the new list and the item; the result that `scm` compares afterwards stays the whole list. The reason: a URL is written as `{url, strict_mode}` and read as a plain text, so sending the whole list would reset `strict_mode` of every URL. `create` takes both forms in a file, and sends `[{url, strict_mode}]`. The item that is read has plain texts, so `.settle_after` has to bring what was asked for to plain texts, or every `create` would end with "not what was asked for" and exit 1. A message says that the service does not show `strict_mode`.
- **Applications of the vendor** (`catalog`, `localdesktopcatalog`): `update` may change only `classification` and tags; any other field is refused with its name before the request. `delete` is refused, and so is `export` of a single one, because `import` could not take the file. `.only_shows` is wrong here, because it would refuse every change.
- **`applications create`** sends the request of the SDK's own call as a `RawRequest`, so that the ID in the answer is not lost, and then reads the item (`.answers_with_receipt`). The same for application groups and tags. For tags the call must add the header `x-prisma-browser-preview: application-tags` itself, because only the SDK's method does so by itself. When the SDK returns the ID, these three go back to it.
- **`user-groups`:** `get` also reads the members, and shows them as `userIds`, the form of `create`. `update` works out who comes and who goes and sends only that, as `{userId, action}`. Groups with the provider `sso` belong to the directory: `.only_shows`, so no change touches them. Any other provider is let through, as the words cannot be trusted.
- **`device-groups`:** `update --name` is the PATCH. `replace` is the PUT, which turns off every attribute that the file leaves out; help says so. `import` changes a group with the PATCH, because the framework uses `update` wherever there is one (`run.rs`, `send`), so it leaves alone what the file leaves out. In a PATCH, `.prepare` sends each attribute that differs as a whole, because nobody knows whether the service merges inside one.
- **Rules: `.update` with PATCH and `.update_from_file()`.** For `controls`, `dataControls`, `loginControls`, `applications`, `access` and `scope`, send the whole object as it will be and not only the one control that differs. Nobody documents whether PATCH keeps the controls that are not named, and the whole object is right in either case. The read after the change (`.answers_with_receipt`) then finds a loss.
- **Two forms of one value.** The call of `get` turns what the service sent into the form that is written: `[{id, name, …}]` to `[id]`, `tags` to `tagIDs`, `dlp.profile` to `dlp.profileId`. It drops the empty lists beside `isAny: true`, which the vendor does not allow there (`spec:18187`). `.settle` alone is too late: `--add-…`, the references and the comparison after a change all work on what `get` returned, and the framework asks for it there (`mod.rs`, `answers_with_receipt`). So a file can be what `get` printed. The names that belong to the IDs must not be lost for the reader: `get` puts them into a `Field::read_only` of its own, such as `application_names`, which no change sends. `.settle` still brings a file in the form of the service to the written one.
- **Order.** `move` sends one move with `patch_positions`, the form that was tried live (`sdk.md` section 8). `--before` and `--after` take the section of the other rule. `--section-id` goes with `--top` or `--bottom` and takes an ID only: `.names_another` finds only items of the same resource, and a dry run could not check a name. `sections list` shows the IDs. A default rule cannot be moved, and nothing goes after it: refuse both.
- **A new rule goes to the top**, before all others (`spec:17937`). `.create_note` says it, and names `move`.
- **Every change of the draft ends with one `.done_note`** (not users, devices, requests, cloud storage or assets; for plugins it is UNKNOWN, because no kind of pending change names them, `spec:13706-13730`): "This is in the draft of the browser configuration. Users get it with `scm browser publish`, which publishes the whole draft."
- Two requests that change one policy at the same time can give 409 (`spec:3544`). `scm` sends one at a time and does not repeat one.

## 7. What is asked before it happens

| Asks, or needs `--force` | Why |
|---|---|
| `publish`, `discard` | Hits every user of the tenant, or the work of every administrator. `discard` cannot be undone |
| every `delete` | As everywhere. `devices delete` is at once and for good. The others are in the draft |
| `users suspend`, `force-reauth`; `devices suspend`, `force-reauth`, `archive` | Takes access from a person who may be working |
| `user-requests revoke` | Takes access away |

Not asked: `resume`, `unarchive`, `approve` (one person, for a stated time, and `revoke` undoes it), `decline`, `move`, `create`, `update`, `replace`.

- `discard` shows the same text as `publish`, and that the changes of external dynamic lists stay.
- **Refusals hold with `--force` too.** The call of `.delete_warning_checked` is not made then (`run.rs:1204-1222`), so `.delete_checked` has to refuse the same: a default rule, a suspended device, an application of the vendor.
- `devices delete` checks that the answer names the device in `deletedDeviceIds`.
- `devices delete` refuses a suspended device before the question, and names `resume` (`spec:831`).
- `users suspend` says that the browser extension and mobile devices still work (`spec:321`).
- `sections delete` says that the rules in it stay. `scm` never sends `deleteRules`.
- A default rule (`isBaseline`) is never deleted: refuse before the question.

## 8. Secrets and private data

**Secrets**

| Where | How |
|---|---|
| `/microsoft/clientSecret`, `/google/serviceAccountKey` of `cloud-storage` | `Field::secret` with `WhenUnchanged::Refuse`: every change needs all credentials again (`spec:6478`) |
| `/dataControls/customHttpHeader/customHeaderValue`, `/controls/customHttpHeader/customHeaderValue` of rules | `.secret_at` with `SendBack`. The name does not look like a secret, so `guess.rs` would show it |
| `/plugin/events/*/headers/*/content` of `application-plugins` | the same |
| `downloadUrl` of an evidence | Not used in this version |

`guess.rs` may also hide what is no secret, such as fields with `password` in their name. Candidates for `.public_at`: `osPassword` in device groups, `devicePassword` in devices, `password_policy` and `http_security_headers` in catalog attributes, `legacyPasswordManager`, `mobilePasswordSaving` and `passkey` in security rules. Test each with an answer.

**Private data.** All of these are shown without a flag, because they are what was asked for, and help says so: names, email addresses, devices with serial number, MAC and IP address, the pages people asked for, who changed what. `pretty` and `table` leave out serial numbers, MAC and IP addresses. None of it goes into an error, a message or a trace. The text of `publish` and `discard` is an exception: it names the changed items, on the terminal, because the user has to see them.

- The API has no field with matched DLP content. A screenshot can show some.
- `screenshots list` and `recordings list` show only when and on which device something was recorded, never the picture.

## 9. Dry run

- As everywhere: it finds the items, checks the body and sends nothing. For actions it prints the text of the question.
- For `publish` and `discard` it prints the pending changes and the draft time, and exits 0 also if there are none.
- A dry run of a draft change cannot tell what the service would refuse, such as an unknown DLP profile.
- `assets create --dry-run` checks the size and the ending of the file.

## 10. Errors

`Error::service_code()` has the vendor's code. Add these meanings in `error::explain`, only for this service:

| Code or status | What `scm` says |
|---|---|
| 409 `DRAFT_CHANGED` | Somebody changed the draft in the meantime. Nothing was published. Look again |
| 409 `PUBLISH_IN_PROGRESS` | Somebody else is publishing or discarding. Nothing was done. Try later |
| 409 `CONFLICT` of `publish`, `discard` | There is nothing to publish or discard. After `scm` saw changes: somebody else was first |
| 409 of `publish --change` | Another change has to go along. List the IDs from `details.errors[].ids`, if the SDK gives access to them; else name `pending-changes list` |
| 409 `PROVIDER_IN_USE` | A rule still uses this cloud storage |
| 409 of a change of a rule or section | Another change was running. Nothing was changed. Try again |
| 422 of `cloud-storage create`, `update` | The provider did not accept the credentials. Nothing was saved |
| 501 of `publish`, `discard`, `pending-changes` | This tenant has no draft |
| 501 of a rule | This tenant cannot leave out users or groups from a rule (`spec:8258`). Name `excludedUsers` and `excludedUserGroups` |
| 404 of `publish --change` | One of them is not pending any more. Nothing was published |
| 400 of `publish` | Show the service's text: it can be a limit of the tenant (`spec:3044`) |
| 409 of `application-tags delete` | An application still has the tag (`spec:2275`) |
| 403 of a rule | Show the service's text too: it can name a control that this tenant does not have (`spec:4536`) |
| 500 `RESPONSE_TOO_LARGE` of `export-terraform` | Use `--resource-type` |
| 403 | As everywhere. `discard` needs an administrator of the whole tenant (`spec:3110`). Name no role, also if the service does |
| Lost answer of `publish` | It may have happened. `pending-changes list` shows what is left. Do not send it again before looking |

What a tenant without Prisma Browser answers is UNKNOWN.

## 11. Old wording to new form

`old_wordings.rs:1293` sends all of `airs browser` to `browser`. That stays right for what kept its name. The rest needs a table as `strata` has. Old other names count too: `prisma-browser`, `seb`; `user`, `user-group`, `device`, `device-group`, `apps`, `app-groups`, `app-tags`, `asset`, `requests`, `evidence`, `integration`, `configuration`, `policies`, `rule`, `section`, `access`, `signin`, `ls`, `rm`.

| Old, after `airs browser` | New, after `scm browser` |
|---|---|
| `users list`, `get` | the same; `--include-deleted` is `--with-deleted`, `--group-id` is `--user-group-id`. `--email` is `--name`, because the address is the name here; the old `--name`, the name of the person, is `--search` |
| `users suspend`, `resume`, `force-reauth --id …` | the same with the user as the item, one at a time |
| `user-groups list`, `get`, `delete` | the same |
| `user-groups create --user-id` | `user-groups create --user` |
| `user-groups update` | the same; `--add-user` and `--remove-user` stay |
| `user-groups members <id>` | `user-groups get <item>` |
| `devices list`, `get` | the same; `--hostname` is `--name` |
| `devices suspend`, `resume`, `force-reauth`, `archive`, `delete --id …` | the same with the device as the item, one at a time |
| `devices restore --id …` | `devices unarchive <item>` |
| `device-groups list`, `get`, `create`, `delete` | the same |
| `device-groups update` | `device-groups replace --file` |
| `device-groups patch` | `device-groups update`, or `replace --file` for the attributes |
| `applications list` with `--type` or `--by-type` | `applications list --type`. `--tag-id`, `--tag-name` and `--include-catalog-attributes` have no new form |
| `applications get`, `delete` with `--type` | the same without `--type` |
| `applications create` | the same |
| `applications patch` | `applications update` without `--type` |
| `applications bulk-create --type --file` | `applications import --file`, with the type in each item |
| `applications bulk-delete --id …` | `applications delete <item>`, one at a time |
| `applications categories` | `application-categories list` |
| `applications plugins list` / `get <app-id>` | `application-plugins list` / `get <app-id>` |
| `applications plugins create <app-id>` | `application-plugins create --file`, with `applicationId` in the file |
| `applications plugins update <app-id>` | `application-plugins replace <app-id> --file` |
| `applications plugins delete <app-id>` | `application-plugins delete <app-id>` |
| `application-groups list`, `get`, `create`, `delete` | the same |
| `application-groups patch` | `application-groups update` |
| `application-tags list`, `get`, `create`, `update`, `delete` | the same |
| `application-tags bulk-update` | `applications update <item>` with `--add-tag`, `--remove-tag`, `--classification`, one at a time |
| `assets upload-background-image`, `upload-browser-icon`, `upload-company-logo`, `upload-eula`, `upload-pac-file`, `upload-web-app-icon` | `assets create --kind <the rest of the name>` |
| `user-requests list`, `get` | the same; `--request-type` is `--type` |
| `user-requests action --action approve` / `decline` | `user-requests approve` / `decline`; `--bypass-timeframe` is `--duration` |
| `user-requests revoke` | the same |
| `evidences recordings list`, `evidences screenshots list` | `recordings list`, `screenshots list`; `--user-id` is `--user`, `--start-time` is `--start`, `--end-time` is `--end` |
| `evidences recordings download`, `evidences screenshots download` | None for now (section 13, D1) |
| `integrations cloud-storage list`, `get`, `create`, `update`, `delete` | `cloud-storage` with the same verb |
| `integrations idp-application-sync list`, `get` | `idp-application-sync` with the same verb |
| `config pending-changes` | `pending-changes list`; `--entity-type` is `--type`, `--last-updated-by` is `--changed-by` |
| `config publish` | `publish` |
| `config partial-publish --entity-id` | `publish --change` |
| `config discard` | `discard` |
| `config export-terraform` | `export-terraform`; `--output-file` is `--to-file`, `--include-baseline-rules false` is `--without-baseline-rules` |
| `policy <plane> overview` | `policy <plane>-rules list` and `policy <plane>-sections list`. `--name`, `--mode` stay; `--id` is `get <item>`. `--control`, `--user`, `--user-group`, `--device-group`, `--application` and `--application-group` have no new form |
| `policy <plane> rules create`, `get`, `delete` | `policy <plane>-rules` with the same verb |
| `policy <plane> rules patch` | `policy <plane>-rules update` |
| `policy <plane> sections create`, `get`, `delete` | `policy <plane>-sections` with the same verb |
| `policy <plane> sections update` | `policy <plane>-sections update` |
| `policy <plane> sections patch` | `policy <plane>-sections update` for the name, `move` for the place |
| `policy <plane> positions patch` | `policy <plane>-rules move`, `policy <plane>-sections move` |
| `policy <plane> positions replace` | None: several `move` |

`docs/airs/old-commands.txt` and `old-flags.txt` have no line for `browser` at all, so no test types these commands today. Issue 1 adds the 123 commands with their flags to both, a file in `tests/airs/old_commands/`, and the migration page.

Also say on that page, because no error can: `--name` of a list found a part and now wants the whole name, and `--limit` was one page.

Old flags everywhere: `--set`, `--set-string`, `--clear` go into `--file`. `--sort`, `--order`, `--include-total-count` and `--param` have no new form. `--config-version active` is `--published` of `list` and `get`, and the draft is the default. `--delete-rules`, `--content-type`, `--reason` and `--bypass-app-scope` neither.

## 12. The framework: what is there and what is new

There already: `.list_by_cursor`, `.parent_only_to_list`, `.start_and_end` (but see N7 and N8), `.refers_to` and `.refers_to_several`, `.one_by_one`, `.answers_with_receipt`, `.settle`, `.prepare`, `.update_from_file`, `.only_shows`, `.done_note`, `.only_requested`, `.export_note`, `move_to_place`, `Connection::client_for_answers_of`.

| | New | Why, and how small |
|---|---|---|
| N1 | `IdForm::Pulid` in `describe.rs:178` with its `fits` | With `IdForm::Any` a name is looked for in the whole list, because it could be an ID (`run.rs:2450`): 76 requests for one application. A few lines and tests. Check every `match` on `IdForm` |
| N2 | A reference that asks for one item by its name or ID instead of reading the whole list | `.refers_to_several` reads the other list once in full, without the name (`reference.rs`, `settle_list`; `run.rs:2168`, `read_once`). Right for tags, wrong for the applications of an application group. One switch on the reference. Needed in issue 2 |
| N3 | `export` of a part of a list | The list call can do it alone: `query.wants_all()` with no `query.name` means export or import, so it reads the four own types with `list_by_type` and leaves out the catalog. The four lists are one list for the framework, so the cursor that the call returns has to say the type too, and a type without items must not end the list. N2 has to come first: `read_once` asks without a name as well, and would then never find an application of the vendor. `.finds_only` cannot say this, because a name does find the catalog. The help comes from `.export_note`. `import` reads the whole list in the same way (`import.rs:289`), so a catalog application in a file would look new: refuse the two catalog types in a file, with a message that names `update` |
| N4 | The item of the parent, not only its ID, for the evidence lists | `select` of `.parent_only_to_list` gets a text (`mod.rs:1066`). If that is the ID, the call reads the user once more with `users().get` for `externalId`. That needs nothing new and costs one request. Do that |
| N6 | "400 means there is no such item", one switch that `read_one` reads, for a word that has the form of an ID | See section 3. Only for this domain, because elsewhere a 400 is a mistake in the request. Issue 1 |
| N7 | `.list_by_cursor_checked`, as the lists by offset and by page have | For the errors of section 4. Issue 1 |
| N8 | `.start_and_end` with both required | A missing time is then a usage error and not HTTP 400. Issue 1 |
| N9 | `--add-…` and `--remove-…` that take names of a `.refers_to_several` | `update` looks up the list that was given first and applies the single texts afterwards, as they were typed (`run.rs:1085-1086`). So `user-groups update --add-user a@b.c` would send the address as an ID, and `--remove-user a@b.c` would say "not in" and remove nobody. No resource has both today. Look the single texts up too. Issue 2 |
| N5 | `domain` commands with no resource | `publish`, `discard`, `export-terraform` go to `.hand_written` of the `Area`. Nothing new |

The grammar registry gets the actions `suspend`, `force-reauth`, `approve`, `decline`, `revoke` (all with an item), `publish`, `discard`, `export-terraform` (none). `resume`, `archive`, `unarchive` and `move` are there. `assets create` is a hand-written `create`, as `airs redteam devices create` is.

Each resource with `import` needs a word in `workflows/deploy/order.rs`: the domain is left out, because `workflows deploy` is about shared configuration in folders.

## 13. What is left out, and why

- **`export` and `import` of rules and sections.** A file cannot bring back the order, the section of a rule or the IDs of users, so an import would make another policy than was exported. DESIGN leaves out a verb that misleads. `get --output json` has the data.
- **`export` and `import` of plugins and cloud storage:** hidden secrets, few items.
- **Bulk calls** of applications and tags, `positions replace`, several IDs in one action: a loop does it, one at a time.
- **`deleteRules`** when a section is deleted: too much for one word.
- **`adminBypassApplicationScope`:** only some requests take it, and `entireRule` is the default (`spec:18770`). `approve` says in its help that it holds for all applications of the rule.
- **Downloads of evidences** (D1), sorting, total counts, and most filters.
- **The API for managed service providers**, as in the SDK.
- **HTML reports, tenants of the cloud:** never.

## 14. Tests

Through the built binary and the `Fixture`, with made-up data.

1. A list in two pages, where the last page has a cursor and `hasNextPage: false`: exactly two requests. `hasNextPage: true` without a cursor: exit 1. An answer without `data`: exit 1.
2. `applications get github`: one request with `name=github`, the exact one of several is shown. By ID: never a request without a filter.
3. `applications export`: no request without a type, and no catalog entry in the file.
4. `applications create`, `application-groups create`, `application-tags create`: the ID of the answer is read. Tags have the preview header.
5. `applications update --add-url`: the body has only `{add}`, and no other URL.
6. `user-groups update --remove-user <email>`: one entry with `remove` and the ID. `--add-user <email>`: the ID. A group from `sso` is refused with no request that writes.
7. For each plane: the path of `list` and of one change; sections do not show up among rules.
8. `get --output json` of a rule, fed back with `update --file`: nothing is sent. The same with one control changed: the whole `controls`, with IDs for users and groups.
9. The value of a custom header is `[redacted]` in `get`, in the dry run and in an error, and goes back unchanged with a change of another control.
10. `publish`: empty draft, exit 0 and no POST; the time that was read is in the body; `DRAFT_CHANGED`; an answer that is lost; no terminal without `--force`, exit 1 (`prompt.rs`, `confirm_after`); two pages with different draft times; `--dry-run` sends nothing.
11. `discard` asks and shows the changes of others. A draft that changed during the question: no POST.
12. `devices delete` of a suspended device, `delete` of a default rule and of a catalog application: refused, with `--force` too.
13. `screenshots list --user <email>`: the request has the external ID.
14. A client secret is in no output, trace or error. `update` without it is refused.
15. `assets create` with a file that is too large or has another ending: no request. The request has the file name.
16. The old wordings: every line of section 11, as `tests/airs/old_commands/` does.
17. An ID that the service answers with 400: "there is no …", exit 1, and no write. An `update` of an application group keeps the other applications. An application group that names a catalog application by name finds it with one request.
18. The grammar test, and `cargo run --package scm-cli-reference` leaves nothing to commit.

In the output of `export-terraform`, `--output json` wraps the text as `{"terraform": "…"}`, as the old CLI did; otherwise it is the text itself. `--to-file` follows the rules of `export`. The old `--resource-type` could be repeated; the vendor takes one. `assets create --file -` is refused, because the service judges by the name of the file.

`tests/usage.rs` and `tests/shortcut.rs` use `browser` as an example of what is still to come. Change them in issue 1.

## 15. To check with a real tenant

**Only reading.** The tenant that was looked at has 2 users, 3 application groups, one default rule in each plane and two more in access-and-data, and no device, device group, user group, tag, request, integration, plugin or evidence [SEEN]. So these are open:

1. `applications list --type custom` and the three other types: the path `/applications/type/{type}`. The saved requests used a path without `type/`, and gave HTTP 400 [SEEN, `live.md`].
2. The `name` filter with other capitals, and with a space.
3. One real device, user request, evidence and cloud storage: are the fields those of the vendor?
4. Is `evidenceId` the ID that the download wants?
5. Settled: an unknown filter is refused, `applications?search=…` gave HTTP 400 [SEEN, `live.md`]. So every filter name has to be the vendor's.
6. `export-terraform`, its size and what is in it.

**Changes in the draft, cleaned up one by one with `delete`, never with `discard`** while others may work there:

7. PATCH of a rule with one control: do the others stay? Null for a control?
8. PATCH of a device group with one attribute.
9. A user group, its `provider`, and one with a name that is taken.
10. A URL with `strict_mode`, and whether `{add}` leaves it alone.
11. A section with a rule: the form of both in the overview, `move`, and `delete` of the section.

**Only with the owner's word, on a tenant for tests:** `publish`, `publish --change`, `discard`, and every action on a user, device or request. Neither way to publish and no user or device action was ever run live (`sdk.md` section 8).

## 16. Issues, in order

1. **`browser`: everything that only reads** (40 commands). The SDK feature, N1, N6, N7, N8, the lists of old commands and flags, the shared page call, every `list` and `get` but those of the plugins, private data in help, the old wordings for all of section 11 with "still to come" for the rest, docs and skill. Depends on nothing.
2. **`browser`: groups, applications and tags, `publish` and `discard`** (28). N9, then N2, then N3. `publish` belongs here, because before it a change would lead nowhere. Depends on 1.
3. **`browser`: policy rules and sections, `assets`** (33). The two forms of a rule, `move`, custom headers. Depends on 2.
4. **`browser`: users, devices, requests, cloud storage, plugins, `export-terraform`** (21). Depends on 1; after 3 only to avoid conflicts in the shared files.

Issue 1 is wide but flat. If it gets too large, the policy lists can go to issue 3.

## 17. Decisions

| | Question | Recommendation | Needs a person |
|---|---|---|---|
| D1 | Should `scm` download screenshots and recordings? | Not yet. Nobody has seen a download, the ID it wants is UNKNOWN, and `scm` would need a new way to fetch a signed address without its token. Later: only to a new file of `--to-file` | no |
| D2 | `publish` or `commit`? | `publish`, the word of the service. `commit` needs folders and means something else | no |
| D3 | A flag for the live version? | Yes, since 0.1.3 (#364): `--published` of `list` and `get`, for application groups, tags, applications, device groups, rules and sections. The first version had none, because it needed a flag on `get`. Not for `export`, because nothing in the file would say that `import` takes the items back to what was published. Not for an ID of an older version, because nobody knows where one comes from. [live.md](live.md) has what was tried | no |
| D4 | `export` and `import` of rules? | Leave them out until order and sections can come back too | no |
| D5 | Should the SDK return the new IDs? | Yes, as an issue for scm-sdk-rs. `scm` does not wait for it | no |
| D6 | Several users or devices in one action? | No, one at a time | no |
| D7 | Who may run `publish` and the actions on people once on a test tenant? | The owner names a tenant and a time. Until then help and docs say "not tried with a real tenant". It does not hold up the build | yes |

## 18. Corrected by review

Checked on 2026-12-28 against the SDK, the vendor's file, the framework and `live.md`. The number of commands stays 122. No command was run.

Wrong and corrected:

1. An unknown ID gives 400, and the framework knows only 404 (sections 3, 12 N6).
2. `--add-user`, `--add-application` and `--add-tag` with names do not work in the framework as it is, and the `--remove-…` flags would do nothing (N9).
3. Changing the form of a value only in `.settle` is too late for these flags and for the check after a change. It belongs in `get` (section 6).
4. `import` of device groups is a PATCH and not a PUT (section 6).
5. `applications create` would have reported a fault after every success, because of the two forms of a URL (section 6).
6. `--force` skipped the refusals for default rules and suspended devices (section 7).
7. `discard` and `publish --change` could take changes that nobody had seen. They read the draft again after the question (section 2.2).
8. HTTP 501 of a rule is about excluded users and not about the draft (section 10).
9. Without a terminal the exit code is 1, not 2 (section 14).
10. `.list_by_cursor` cannot report the errors that section 4 asks for, and `.start_and_end` does not require its flags (N7, N8).
11. `--user-group` with an ID is `--user-group-id`, and `--section` is `--section-id`.
12. The files of old commands do not have `browser`, and several old flags had no answer (section 11).
13. Applications of the vendor could be deleted or exported alone (section 6).

Not checked: every line reference of the design, the inner form of each control and attribute, whether a secret hides in one of them, and the `spec` limits of every field. Whether the ID of a local user group stays the same while it is only in the draft is UNKNOWN (`spec:1057` hints at two kinds of ID); try it with the first user group. Of the new parts N1 to N9, none was built or tried.
