# Area: setup, commit, jobs and operations

Written against scm-cli-rs `4d6da41`, scm-sdk 0.12.0 (`2ac17b4`) and prisma-airs-cli `0173ae1`, before the area is built. Everything here was read, and nothing was tried on a tenant.

Path shorthand:

- `sdk:` = `scm-sdk-rs/crates/scm-sdk/src/`
- `setup.yaml`, `ops.yaml`, `ngfw-ops.yaml` = `sase/setup/config-setup_R3.yaml`, `sase/operations/operations.yaml` and `ngfw-operations/operations-R2-2026.yaml`, the vendor's specs. All are under `scm-sdk-rs/contracts/vendor/pan-dev/fdd6556/openapi-specs/scm/config/`
- `py:` = `scm-sdk-rs/contracts/vendor/pan-scm-sdk/0.15.1/`, what the SDK has of the Python SDK pan-scm-sdk
- `old:` = `prisma-airs-cli/`, and `guide` = its `docs-site/docs/getting-started/new-prisma-access-tenant.md`
- `scm:` = `scm-cli-rs/crates/scm-cli/src/`, and `registry.rs`, `checker.rs` = `scm-cli-rs/crates/scm-cli/tests/grammar/`

"Old CLI" marks a fact learned only from prisma-airs-cli. **UNKNOWN** marks what nobody established.

Two words that are easy to mix up: a **configuration job** is what a commit starts, and a **device job** is what a question to a firewall starts. They have different paths, IDs and answers. No command takes the ID of the other.

## 1. Summary

| | |
|---|---|
| SDK features | `strata-setup` and `strata-operations` (scm-sdk-rs `docs/STRATA.md:12-13`). scm enables neither yet |
| Setup clients | `DeviceClient`, `FolderClient`, `LabelClient`, `SnippetClient`, `VariableClient` (`sdk:strata/setup.rs:43`, `155`, `299`, `448`, `590`) |
| Operations clients | `OperationsClient` for commit and configuration jobs, `LocalConfigClient`, `DeviceOperationsClient` (`sdk:strata/operations.rs:43`, `:245`, `:303`) |
| Facade | `StrataClient` (`sdk:strata/mod.rs:148`). Each client also has `new(client)`, which refuses a sign-in that is not the Strata one (`sdk:strata/setup.rs:57`, `operations.rs:49`). Use `new`, as every `Resource` does |
| Host | `Service::Strata`, `https://api.strata.paloaltonetworks.com` (`scm:tenant/mod.rs:108`, DESIGN section 6) |
| Sign-in | OAuth with the credentials of the tenant. No header for region or tenant: `py:services.json` has `headers: []` for these services, and the SDK sends region and tenant only for incidents (`docs/STRATA.md:109`) |

| Part | Path | Paging |
|---|---|---|
| Setup | `/config/setup/v1/{devices,folders,labels,snippets,variables}` | limit and offset, an envelope with `total` (`setup.yaml:64-78`). At most 5000 per page in the SDK (`sdk:scm_config.rs:33`). Devices are special, see section 5 |
| Commit | `POST /config/operations/v1/config-versions/candidate:push` (`sdk:strata/operations.rs:27`) | none |
| Configuration jobs | `/config/operations/v1/jobs` (`:29`) | limit (1 to 5000) and offset, with `total` (`:99-126`) |
| Local configuration | `/operations/v1/local-config/{versions,download}` (`:31-33`) | none. The whole list comes at once |
| Device jobs | `POST /operations/v1/jobs/<question>`, `GET /operations/v1/device/jobs/{id}` (`:35-37`) | none. There is no list |

- **Container flags:** only variables live in a container, one of `--folder`, `--snippet` and `--device` (`setup.yaml:217-219`, `:1997-2037`). Folders, snippets, labels and devices belong to the tenant.
- **Rulebase:** nothing here has rules, so no command has `--rulebase`.
- **Where the commands are:** folders, snippets, labels, variables, `commit` and `jobs` are shared by `firewalls` and `sase` (DESIGN section 2). `setup devices` and `operations` are only in `firewalls` (`registry.rs:53-55`).
- **How sure the paths are:** commit and configuration jobs are in **no** vendor spec that the SDK has. They come only from the Python SDK (`py:services.json:2-24`, `core_client_operations`). The local configuration and the device jobs are in `ngfw-ops.yaml` and `ops.yaml`.
- **Live evidence in the SDK:** listing, and create to delete of a tag, an address, an IKE crypto profile, a security rule and a NAT rule (`docs/STRATA.md:121`). There is none for a change of setup, for a commit or for a device job.

## 2. Resources

Under `scm firewalls` and `scm sase`, except where the table says firewalls only. All are `Resource`s with `.list_by_offset`, `.get`, `.create`, `.replace` and `.delete`, as far as the API has them.

| Old | New | The API can | Container | Item by | Notes |
|---|---|---|---|---|---|
| `strata setup folders` | `setup folders` | list, get, create, PUT, delete | none | ID, name | Needs `name` and `parent`. The list also has devices, as entries of type `on-prem` (`setup.yaml:2039-2100`) |
| `strata setup snippets` | `setup snippets` | list, get, create, PUT, delete | none | ID, name | Predefined ones have `type: predefined` or `readonly` (`sdk:models/strata_setup/snippet.rs:301`). Plus `associate` and `disassociate`, section 3 |
| `strata setup labels` | `setup labels` | list, get, create, PUT, delete | none | ID, name | Only `name` and `description` |
| `strata setup variables` | `setup variables` | list, get, create, PUT, delete | `--folder`, `--snippet`, `--device` | ID, name in a container | 18 types, section 5 |
| `strata setup devices` | `firewalls setup devices` | list, get, PUT | none | ID, name | Nobody can create or delete one here. `ip_address`, licences and versions are read only |
| `strata jobs`, `strata operations jobs` | `jobs` | list, get | none | ID only | No name, no change, no cancel. Plus `wait` |
| `strata operations local-config` | `firewalls operations local-config` | list | `--device`, required | `id` of the version | No `get`: nothing reads one version but the download. Plus `download` |

Verbs in `scm`:

- **Folders, snippets, labels, variables:** `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import`. `update` reads the item and sends all of it, because the change is a PUT.
- **Devices:** `list`, `get`, `update`, `replace`. No `import`, because it could create nothing, and so no `export` either (DESIGN section 3: only together). See decision 8.
- **Jobs:** `list`, `get`, `wait`.
- **Local configuration:** `list`, `download`.

Identity: `Identity::id(IdForm::Uuid, "/id").named("/name")` for folders, snippets, labels and variables (`setup.yaml:1958`, `:2050`). For devices the sources disagree: `setup.yaml` says UUID, and the Python SDK says that the ID is the serial number (`py:schemas/setup.json:1548`). Until that is known, devices take `IdForm::Any`, so a word that is the ID of one and the name of another is an error, and nothing is guessed. Jobs have numbers such as `1586` as their ID (`py:schemas/operations.json:71`), so `IdForm::Any` and no name.

Fields:

| Resource | Can be set | Read only |
|---|---|---|
| `folders` | `name`, `parent` (both required), `description`, `display_name`, `labels`, `snippets`, `type`, `model`, `serial_number`, `device_only` (`sdk:models/strata_setup/folder.rs:192-214`) | `id`. The spec also has `cluster_folder`, `cluster_type` and `children`, which the SDK does not know (`setup.yaml:2039-2100`) |
| `snippets` | `name` (required), `description`, `labels`, `enable_prefix` (`snippet.rs:197-207`) | `id`, `type`, `display_name`, `folders`, `shared_in`, `created_in`, `last_update` (`:347-371`) |
| `labels` | `name` (required), `description` (`label.rs:93-99`) | `id` |
| `variables` | `name`, `type`, `value` (all required), `description`, and one of `folder`, `snippet`, `device` (`variable.rs:156-172`) | `id`, `overridden`, `labels`, `parent`, `snippets`, `model`, `serial_number`, `device_only` (`:301-333`) |
| `devices` | `display_name`, `folder`, `description`, `labels`, `snippets` (`setup.yaml:2146-2167`, `device.rs:1325-1339`) | everything else, about 40 fields (`device.rs:664-766`) |

`type`, `model`, `serial_number` and `device_only` of a folder describe a firewall, not a folder. `model` and `serial_number` are only for entries of type `on-prem` (`setup.yaml:2039-2100`). They get no flag. In a file they are accepted, because the API takes them.

Public SDK methods, and what becomes of each:

| Client | Method (`sdk:strata/setup.rs`) | Used by |
|---|---|---|
| `DeviceClient` | `get` 69, `update` 84, `list` 104 | the resource |
| | `list_all` 122, `fetch` 140 | nothing, section 5 |
| `FolderClient` | `create` 179, `get` 195, `update` 213, `delete` 231, `list` 243 | the resource; `get` and `update` also `associate` |
| | `list_all` 261, `fetch` 279 | nothing |
| `LabelClient` | `create` 323, `get` 339, `update` 357, `delete` 377, `list` 389 | the resource |
| | `list_all` 407, `fetch` 425 | nothing |
| `SnippetClient` | `create` 472, `get` 488, `update` 504, `delete` 522, `list` 534 | the resource |
| | `list_all` 552, `fetch` 570 | nothing |
| `VariableClient` | `create` 614, `get` 630, `update` 646, `delete` 664, `list` 676 | the resource |
| | `list_all` 694, `fetch` 712 | nothing |

| Client | Method (`sdk:strata/operations.rs`) | Used by |
|---|---|---|
| `OperationsClient` | `commit` 67 | `commit` |
| | `list_jobs` 99, `get_job_status` 129 | `jobs`, and waiting |
| | `commit_and_wait` 80, `wait_for_job` 145 | nothing, section 3 |
| `LocalConfigClient` | `list_versions` 255, `download` 271 | `operations local-config` |
| `DeviceOperationsClient` | `route_table` 395, `fib_table` 427, `dns_proxy` 459, `device_interfaces` 491, `device_rules` 523, `bgp_policy_export` 555, `logging_service_status` 588 | one command each |
| | `get_job_status` 344 | `operations device jobs`, and waiting |
| | `wait_for_job` 358, and the seven `…_and_wait` at 410, 442, 474, 506, 538, 570, 603 | nothing, section 3 |
| `StrataClient` | `operations`, `commit`, `commit_and_wait`, `list_jobs`, `get_job_status`, `wait_for_job`, `local_config`, `device_operations`, `devices`, `folders`, `labels`, `snippets`, `variables` (`sdk:strata/mod.rs:191-296`) | nothing: they are the calls above again |

Every client also has `client()`, which gives the `Client` that it was made with.

## 3. Actions and hand-written commands

### `commit`

`scm firewalls commit` and `scm sase commit`, one command of the domain itself with no item (`registry.rs:108` has it already):

```
scm sase commit --folder <FOLDER> [--folder <FOLDER>]... --description <TEXT>
    [--admin <WHO>]... [--no-wait | --wait-timeout <SECONDS>] [--dry-run] [--force]
```

**What the request can name.** Three things, and nothing else (`sdk:models/strata_operations/candidate_push.rs:11-19`, `py:schemas/operations.json:10-60`):

| Field | What it is | Rule |
|---|---|---|
| `folders` | Names of folders whose changes are pushed | at least one, none empty |
| `admin` | Whose changes are pushed. The Python SDK calls them email addresses of administrators | at least one, none empty |
| `description` | A text for the record | 1 to 255 characters, no control characters |

It cannot name a snippet, a device, one item, a version, or an answer to "what would this do". There is no field for a test run. So "push only this rule" and "push only to this firewall" do not exist, and help has to say so.

**What it does without a name.**

- **No folder:** the SDK refuses the request before it is sent (`sdk:strata/operations.rs:187-213`). `scm` makes `--folder` required, so it is a usage error. What the service does with an empty list is UNKNOWN, and `scm` never finds out. No folder is ever assumed: not the only one, not the default folder of the old CLI (`strataDefaultFolder`), and there is no `--all`.
- **No admin:** the SDK refuses that too. The old CLI sent the client ID of the tenant, or `all` if it had none (Old CLI, `old:src/commands/strata/operations.rs:292-298`). Its guide says that the client ID pushes only the changes of that service account, and `all` those of everybody, also changes that others have waiting. It says as well that this was not tried (`guide:188-192`, `:495-496`). Decision 1.
- **No description:** a usage error, as in the old CLI.

**What a push reaches.**

- It changes real firewalls and Prisma Access. A change in a folder is applied to what is below it by inheritance, so a push of a folder high up can reach every firewall under it. Whether naming a folder pushes the changes made **in** the folders below as well is UNKNOWN.
- Prisma Access: the first push, and each one that brings in mobile users or remote networks, needs the folders `Mobile Users`, `Remote Networks` and `Service Connections` together and the changes of all administrators. A change in the folder `Prisma Access` applies to these three, so all three are pushed (Old CLI, `guide:185-194`, which links the vendor's page).
- `Shared` is not in the vendor's public list of folders that can be pushed. Whether it can is UNKNOWN (`guide:497-501`).
- Snippets have no push of their own. A change in a snippet reaches the folders that have the snippet. Which folders have to be named then is UNKNOWN; the safe reading is every folder that has it.

**What a dry run can show.** No API in the SDK or in a vendor file shows the changes that wait, compares two versions, or tests a push. So the dry run does not say what would change, and its message says that this is missing and where it can be seen: in Strata Cloud Manager. It does what can be done:

1. It reads the folders, and refuses a name that is not there or that several have. It sends the exact name as the service has it. This is worth a request, because nobody knows what a push of an unknown folder does.
2. It shows the tenant, the folders, the admins and the description.
3. For each folder it names the folders below it, by following `parent`, and counts the firewalls in them, from the entries of type `on-prem`. It says "may reach", never "will change".
4. It shows configuration jobs that are not finished. Of two pushes of one folder at the same time, the service took both and delivered one after the other (2026-12-28).

It says what a dry run says everywhere: nothing was sent. It never prints "no changes".

**Asking.** `commit` asks before it sends, with the same text as the dry run, and `--force` leaves out the question. Without a terminal and without `--force` it stops, like every command that asks (`scm:prompt.rs:190`). The old CLI never asked. Decision 3.

**After the push.** The answer has `success`, `job_id` and `message` (`candidate_push.rs:104-112`).

1. `scm` prints the job ID as a status message before it waits, with the command that waits for it. So the ID is there also if the program is killed.
2. If `success` is false, or there is no job ID, the exit code is 1. The message of the service is not shown (DESIGN section 6), see decision 6.
3. Then it follows the job, unless `--no-wait` is given.

Never use `commit_and_wait` of the SDK: if the waiting fails, it returns only the error, and the job ID is lost (`sdk:strata/operations.rs:87-92`).

**How a job is followed.** `wait::until_done` (`scm:wait.rs:26`) with `get_job_status`:

- The answer is `{"data": [...]}` with one entry. `scm` takes the entry whose `id` is the one asked for. No such entry is an error. The SDK takes the first entry, whatever it is, and goes on asking if there is none (`operations.rs:163-168`).
- `status_str` is `FIN` when the job is finished (`operations.rs:165`). `result_str` then has to be `OK`; anything else is exit 1 (Old CLI, `guide:196-198`, `old:src/commands/strata/push.rs:218-233`). A missing result is exit 1 too. A delivery that failed never becomes `FIN`: it has the status `PUSHFAIL` and the result `FAIL` (seen on the dev tenant, 2026-12-25), and either of the two is a failure. `PEND` and `ACT` were seen before the end, and `XFMPEND` and `PUSHSENT` for a delivery to a firewall. All other words are UNKNOWN, so `scm` never reads a meaning into one: it shows the word.
- The old CLI counted a finished answer without an entry as a success (`push.rs:224-231`). `scm` must not.
- One read that fails must not end the waiting for a job that runs for minutes. The SDK tries a read again by itself; after that, `scm` ends with exit 1 and names the job and the command to go on.
- A commit has child jobs: a job has `parent_id` and `device_name` (`sdk:models/strata_operations/jobs.rs:117-145`). They are most likely one for each firewall or service. A parent that is `OK` can have a child that failed or still runs (seen 2026-12-25): the parent commits, and the child delivers. So after the parent has ended with `OK`, `scm` reads the list of jobs, takes those with its `parent_id`, and waits for them too, within what is left of the same `--wait-timeout`:

  | What it finds | Exit | What it says |
  |---|---|---|
  | No child, or all ended with `OK` | 0 | The push is finished |
  | A child failed | 1, when all have ended or the time is over | The ID, the device and the result of each that failed |
  | A child still runs when the time is over | 1, as for the job itself | That the push has **not** failed, which children still run, and `jobs wait` to go on. Do not push again |
  | The list cannot be read | 1 | That the job itself ended with `OK` and the children were not checked, and `jobs list --parent-id` |

  A child that appears only after the parent has ended would be missed. Whether that happens is UNKNOWN; read 5 and push 17 look at the times.
- **How far back the list is read:** a child should not be older than its parent, but nobody has shown that. If it holds, jobs that started before the parent are of no interest. Both have `start_ts` (`sdk:models/strata_operations/jobs.rs:137`, `:504`), a text in the form `YYYY-MM-DD HH:MM:SS` without a time zone (seen 2026-12-25). Which time zone it is, and the order of the list, are UNKNOWN. Until read 5 has settled the rest, `scm` reads all pages. After that, if the newest come first, it stops at the first job that is older than the parent.

**How a lost answer is recognised.** It cannot be, with certainty:

- The request has no key of its own that the service gives back, and the answer that got lost had the only job ID.
- The SDK never sends a push again, and marks the error as `RemoteOutcome::Unknown` (`docs/STRATA.md:117`). `scm` adds "the service may have acted on it" by itself, because the name `strata.operations.commit` is not one that only reads (`scm:error.rs:201-233`).
- An error before the request was sent, and a clear refusal, mean that nothing was pushed: HTTP 307, 308, 400, 401, 403 to 406, 409 to 411, 413 to 415, 422, 429 and 431. Every other 3xx and 4xx, such as 301, 302, 303, 408 and 499, HTTP 5xx, a timeout and a broken connection mean that nobody knows. A 2xx answer that cannot be read means that it was accepted, without a job ID (Old CLI, `old:src/commands/strata/push.rs:250-268`).
- What helps is `jobs list --all`. `scm` can narrow it down: jobs that started after the request was sent, with this `description` or this `uname`. Whether a job has the description of the commit in `description`, and the client ID in `uname`, is UNKNOWN. So the error names `jobs list --all`, because the first 100 jobs need not have the new one, and says not to push again before looking. It never says that a job **is** the one.
- To make it easier, help recommends a description that is unique, such as a ticket number. A live check decides whether `scm` can compare it by itself.

A second push of the same changes is most likely harmless, because there is nothing left to push, but nobody has shown that. It may also push what somebody else changed in the meantime.

### `jobs`

`scm firewalls jobs` and `scm sase jobs`, the same list: a configuration job does not say for which product it is.

- **`list`** has `--limit`, `--all`, `--offset` and `--search`, and `--parent-id` as a filter that `scm` applies itself. Not with the parameter of the SDK: that one filters a single page and writes the number that is left into `total`, so a part looks like the whole (`sdk:strata/operations.rs:121-124`). `--name` finds nothing in a job, so jobs are described by ID alone.
- **`get <job>`** shows one. `details` is a text with JSON in it, with `errors`, `warnings` and `info` (`sdk:models/strata_operations/jobs.rs:11-21`, `:464`). This is where the reason of a failed push is. Decision 6.
- **`wait <job>`** as above, with `--wait-timeout`. Exit 0 only for `FIN` and `OK`, for the job and its children.
- Nothing can cancel a job. No API for it is known.

### `setup snippets associate` and `disassociate`

`scm sase setup snippets associate <snippet> --folder <folder>`. There is no call for it: the list of snippets is a field of the **folder** (`sdk:strata/setup.rs:445-446`). The Python SDK has `associate_folder` and `disassociate_folder` (`py:services.json:3807-3810`). The vendored files do not say what they send.

1. Find the snippet and the folder. Both must be found by exact name or ID.
2. Read the folder with `get`, add or remove the snippet in `snippets`, and send the whole folder with a PUT.
3. If the folder already is as asked, send nothing and say so.
4. Read the folder again and compare.

**Name or ID in the list: UNKNOWN.** The old CLI writes names (`old:src/commands/strata/setup.rs:1152-1200`), and the Python SDK calls them IDs (`py:schemas/setup.json:2141`). `scm` can tell from the folder: if its list has something, it uses the same form. If the list is empty, it needs the live check. The order of the list may matter for which snippet wins; `associate` adds at the end and keeps the rest in place. Whether the order means anything is UNKNOWN.

`disassociate` takes configuration away from every firewall below the folder at the next push, so it asks and has `--force`. Both have `--dry-run`. Both words are new in `registry.rs`.

It is hand-written, or an action that uses `Resource::find` for the folder: an action gets one item, and what changes here is the other one.

### `operations local-config`

Only `firewalls`.

- **`list --device <serial>`** shows the versions that a firewall had. The answer for a serial that does not exist is an empty list, as for one without versions (`ngfw-ops.yaml:61-64`). So an empty list gets a message that says both. `md5` is not filled in at the moment (`ops.yaml:1545-1551`).
- **`download <version> --device <serial> --to-file <path>`** writes the XML. `<version>` is the `id` of the list, a number, and not `local_version` (`ngfw-ops.yaml:134-147`). `--to-file` is required, the file is new and has mode 0600 (`NewFile::for_data`, `scm:resource/file.rs:292`), and nothing goes to standard output: it is the configuration of a firewall, see section 4. The bytes are written as they came. The old CLI replaced what is not UTF-8.
- Before the download, `scm` looks for the ID in the list, so that a `local_version` such as `100` typed by mistake is an error and not the file of another version.
- The largest answer that the SDK takes by default may be too small for a big configuration. `Connection::client_for_answers_of` (`scm:connection.rs:85`) raises the limit. How big these files get is UNKNOWN.
- `strata.operations.local_config.download` only reads, but its name does not say so. Add it to `READ` in `scm:error.rs:223`, or a lost answer says that the service may have acted.

### `operations device`

Only `firewalls`. Seven questions to 1 to 5 firewalls that are connected. They change nothing on a firewall, but each starts a device job.

| New, under `firewalls operations device` | Asks for | `POST /operations/v1/jobs/…` |
|---|---|---|
| `route-table` | the routing table | `route-table` |
| `fib-table` | the forwarding table | `fib-table` |
| `dns-proxy` | the state of the DNS proxy | `dns-proxy` |
| `interfaces` | the interfaces | `device-interfaces` |
| `rules` | the rules on the device | `device-rules` |
| `bgp-policy-export` | what BGP exports | `bgp-policy-export` |
| `logging-service-status` | whether it reaches the logging service | `logging-service-forwarding-status` |

- Each takes `--device <serial>` up to five times, `--no-wait` and `--wait-timeout`. A serial has 14 or 15 digits (`sdk:strata/operations.rs:216-235`), and the vendor wants each once. The SDK does not check that, so `scm` does.
- `jobs get <job>` and `jobs wait <job>` in the same group follow one later. They take the place of `job-status`, with and without `--wait`.
- **Finished** is `complete` or `failed` (`operations.rs:373`), or `fail`, which a real job had. The other states are `pending` and `in_progress` (`ops.yaml:1394-1449`). Each device has a state of its own, so a job that is `complete` can have a device that failed. Exit 0 only if the job is complete, every serial that was asked has a result, and all of them are complete.
- **A lost answer** cannot be found again, because there is no list of device jobs. That does no harm: asking again changes nothing. The error says so.
- **The first look at a job that was just started** could not be read by the SDK (seen four times, 2026-12-25). The guess is a missing `progress`, `request` or field of a result, or `results` as null (`device_operations.rs`).
- They are typically finished in 5 to 30 seconds (`ngfw-ops.yaml:328-329`); four real ones took 2 to 3 (2026-12-25). Answers can be large (`ops.yaml:855-894`), so raise the limit here too.
- What a firewall says about itself, `details.result`, has no type (`sdk:models/strata_operations/device_operations.rs:15`). `json` shows it whole. `pretty` and `table` show the device, the state and the message, and say that JSON has the rest.
- **Missing in the SDK:** `advanced: true` for `route-table` and `fib-table`, for firewalls with advanced routing (`ngfw-ops.yaml:285-289`, `:461-465`).

The action `download` is new in `registry.rs`. The seven questions are registered by their paths, as tasks, and not as actions: an action has one meaning in the whole tree, and a resource cannot have its name (`checker.rs:257-268`). An action `rules` would forbid `security rules`.

## 4. Secrets

| Field | Where | In requests | What the service sends back | What `scm` does |
|---|---|---|---|---|
| `available_licenses[].authcode`, `installed_licenses[].authcode` | devices, answer only (`setup.yaml:2320`, `:2342`, `device.rs:446`) | never | UNKNOWN: in clear or masked | `.secret_at` for both. An auth code activates licences. Never send a licence back in a change |
| `value` of a variable | variables | in clear | in clear, as far as the types say (`setup.yaml:1988-1997`) | Shown. No type of variable is a password (`:1965-1986`). A text that somebody put there anyway cannot be told apart |
| `details`, `summary`, `description`, `opaque_str` | configuration jobs | none | free text; what is in it is UNKNOWN | Decision 6 |
| `session_id` | one configuration job (`jobs.rs:502`) | none | UNKNOWN | Hide it: it may be the session of an administrator |
| `uname`, `owner` | configuration jobs | none | the name or email address of an administrator | Shown: this is what the list is for, as in `audit-logs` (DESIGN section 7) |
| the whole XML | `local-config download` | none | The one that was looked at had hashes of passwords in `phash`, and no encrypted secret and no private key. Others may have them | Private data: only to a new file |
| `details.result` | device jobs | none | tables of the firewall: addresses, neighbours, rules | Shown, because it is what was asked for. Fields that are named like a secret are hidden by the general rule |
| `description` of a commit | commit | in clear | in the list of jobs, perhaps | Help says not to put a secret there |

Folders, snippets and labels have no secret.

## 5. Quirks that lose data or mislead

**Changes**

- **Every change is a PUT.** The vendor says only "Update an existing …". Whether the service keeps what is left out is UNKNOWN for all five. Take the safe reading: `.replace`, so `update` reads the item and sends everything. `replace` then may or may not forget what the file leaves out; its help must not promise that it does before a live check.
- **No version.** Nothing in the answers changes with each edit, so the last change wins (DESIGN section 3). This matters most for `snippets` of a folder, which `folders update`, `associate` and somebody in the web interface all write.
- **Read-only fields go back with the old CLI** for devices: it sent the whole device, with its licences (`old:src/commands/strata/setup.rs:358-415`). `scm` sends only the five fields that the spec takes.
- **`display_name` of a device has two spellings.** The spec has `display_name` (`setup.yaml:2146-2167`), and the SDK reads and sends `displayName` (`device.rs:690`, `:1329`). If the service uses the first, `scm` would read no name, and a change could be ignored or refused. The same is true for `is_connected`, `connected_since`, `available_licensess` (spelled like that) and `installed_licenses`. UNKNOWN which is right.
- **A device is also a folder.** `folders list` has an entry of type `on-prem` for a firewall. `folders delete` or `update` on one of these does something that is UNKNOWN. Until that is known, refuse both for `on-prem` and name `setup devices` in the error, and refuse to delete an entry of type `cloud`, which is a part of Prisma Access.
- **Moving a folder or a device** (`parent`, `folder`) changes what it inherits, which means all of its rules at the next push. `difference_note` has to say it.

**Fields that the SDK does not take**

- **`value` of a variable** can be a text or an object (`setup.yaml:1988-1997`), and is a text in the SDK (`variable.rs:331`). One variable with an object makes the whole list unreadable, for every variable in the container. The error names the place. SDK gap 2.
- **`value` has the default `"None"`** in the spec. `scm` requires a value and never sends that word by itself.
- The 18 types (`setup.yaml:1965-1986`) are a plain text in the SDK (`variable.rs`). Use `Field::choice` with the list of the spec, so that a mistake is found before the request.
- **The container of a new variable** is a query parameter and a field of the body in the spec (`setup.yaml:258-267`). The SDK sends only the body. UNKNOWN whether that is enough; the old CLI did the same.
- `cluster_folder`, `cluster_type` and `children` of a folder are kept as unknown fields. `children` can hold the whole tree. Name them `.untyped`, show them only in JSON, and never send them back.

**Inherited and predefined**

- A folder has the variables of the folders above it. Whether the list shows them is UNKNOWN; the flag `--exact-match` of the old CLI suggests it. `scm` finds by name only what lives in the container itself (`scm:resource/run.rs:2802`), and its export leaves out the rest and says so.
- `overridden` says that a variable is overridden. Which side of it the entry is, the one that overrides or the one that is overridden, is UNKNOWN.
- Predefined and read-only snippets, and the root folders, are in the lists. Whether the service refuses a change is UNKNOWN. `import` must leave them alone if they are equal, and an export of all snippets has them. Leave out of the export what has `type` `predefined` or `readonly`, and say how many.
- `parent` of a folder is a **name**, not an ID, and empty for a root folder (`py:schemas/setup.json:2032`). So a file from another tenant fits, if the parent is there. An import has to create the parent first.

**Deleting**

- HTTP 409 can mean that something still uses the item (`reference_not_zero`), or that a name is taken (`name_not_unique`, `object_not_unique`; `ngfw-ops.yaml:1132-1144`, the same in `setup.yaml`). `scm` shows neither text. The message for 409 should name both causes.
- A folder that has another folder below it is not deleted, although the service answers HTTP 200 (seen 2026-12-28). `scm` reads it again after the deletion. Whether one with firewalls or rules can be deleted is UNKNOWN. `scm` counts the folders below it and what is in `children`, and says it in the question.

**Lists**

- **`list_all` of the SDK can end early.** It stops at a page with fewer items than it asked for, also if `total` says that there are more (`sdk:scm_config.rs:818-858`). Never use it. `.list_by_offset` with `total` finds out.
- **A missing `data` is an empty list** (`scm_config.rs:384-399`). An answer with `total: 5` and no `data` is an error of the shared list. One with neither is "no items". `without_response_defaults` (`scm:connection.rs:253`) does not help: it is only for the answers that the SDK checks against a contract (`sdk:config.rs:397-428`), and the page of these calls has its default in the type itself. So an answer without a `total` is an error, one rule for all of shared configuration ([ARCHITECTURE](../ARCHITECTURE.md), section 4).
- **`fetch` can return another item.** If no name fits, it returns the first one of the answer (`scm_config.rs:661-665`). The old CLI used it for folders, labels, snippets and variables. So a name that did not fit could reach another item (`old:src/commands/strata/setup.rs:1664-1760`). `scm` never uses it.
- **Filters that do nothing.** `exact_match` and the three `exclude_…` lists of `ListOptions` never reach the request (`scm_config.rs:347-381`). The old CLI had four flags for them, without an effect.
- **The devices list** has a parameter `pagination`, "by default false" (`setup.yaml:695`), that the SDK cannot send. So the answer may be all devices at once, whatever limit and offset say. If `scm` then asks for a second page, it gets the first again, which DESIGN makes an error. If the first page has as many items as `total`, there is no second request. UNKNOWN what happens above 200 devices.
- An update or a `get` of a device, and an update of a label, can come as a list with one entry. The SDK takes the first (`scm_config.rs:586-600`). The shared check that the ID is the right one finds a wrong one.
- `name` as a filter: exact or partial is UNKNOWN. The shared list filters again, so a partial match does no harm.

**Jobs**

- `FIN` is not success. `FIN` with `OK` is. A job that failed need not become `FIN`: `PUSHFAIL`.
- `total` of a list that the SDK filtered by parent is wrong (section 3).
- Every field of a job in a list is required in the SDK, also `uname` and `start_ts` (`jobs.rs:115-147`). One job without one of them makes the list unreadable, and with it the only way to find a lost commit.

## 6. Old to new commands

`X` stands for `firewalls` or `sase`. Where only one is right, it is named. The old names in the singular (`device`, `folder`, `label`, `snippet`, `variable`; `old:src/cli/strata/setup.rs:21-37`) get the same errors, and so does `ops` for `operations` (`old:src/cli/strata/mod.rs:49-50`).

| Old | New |
|---|---|
| `strata setup folders list`, `get`, `create`, `update`, `delete` | `X setup folders` with the same verb |
| `strata setup labels list`, `get`, `create`, `update`, `delete` | `X setup labels` … |
| `strata setup snippets list`, `get`, `create`, `update`, `delete` | `X setup snippets` … |
| `strata setup variables list`, `get`, `create`, `update`, `delete` | `X setup variables` … |
| `strata setup snippets associate <snippet> --folder`, `disassociate` | `X setup snippets associate`, `disassociate` |
| `strata setup devices list`, `get`, `update` | `firewalls setup devices` … |
| `strata setup devices backup` | none (decision 8); `firewalls setup devices list --all --output json` has the data, with the auth codes hidden |
| `strata setup {folders,labels,snippets,variables} backup` | `X setup … export` |
| `strata setup {folders,labels,snippets,variables} load` | `X setup … import` |
| `strata commit`, `strata operations commit` | `X commit` |
| `strata jobs list`, `get`, `wait`; `strata operations jobs list`, `get`, `wait` | `X jobs list`, `get`, `wait` |
| `strata operations local-config list`, `download` | `firewalls operations local-config list`, `download` |
| `strata operations device route-table`, `fib-table`, `dns-proxy`, `bgp-policy-export`, `logging-service-status` | `firewalls operations device` with the same word |
| `strata operations device interfaces` and `device-interfaces` | `firewalls operations device interfaces` |
| `strata operations device rules` and `device-rules` | `firewalls operations device rules` |
| `strata operations device logging-service-forwarding-status` | `firewalls operations device logging-service-status` |
| `strata operations device job-status <id>` | `firewalls operations device jobs get <id>` |
| `strata operations device job-status <id> --wait` | `firewalls operations device jobs wait <id>` |

The duplicates that DESIGN section 5 drops are `strata operations commit` and `strata operations jobs`. `scm:old_wordings.rs:460-467` has these two. `strata commit` and `strata jobs`, the short forms, are only reached by the entry for `strata` as a whole. They need entries of their own, and so do `setup devices` and `operations`, which are not in `sase`.

Flags:

| Old flag | Where | New |
|---|---|---|
| `--limit`, `--offset`, `--all` | lists | the same. The limit was 1 to 5000 and is any number; `--limit` with `--all` is a usage error |
| `--name` | lists | the same, always the whole name |
| `--exact-match` | lists | none. It did nothing |
| `--exclude-folder`, `--exclude-snippet`, `--exclude-device` | lists | none. They did nothing |
| `--file` with `--set`, `--set-string`, `--clear` | create, update | `create --file`, or flags. `replace --file` for the rest. `--set` and `--clear` are gone |
| `--clear-description` | update of folders, labels, snippets, variables, devices | `--description ""`, if the service takes it (UNKNOWN), or `replace --file` |
| `--clear-labels`, `--clear-snippets` | update of folders, snippets, devices | `replace --file` |
| `--label`, `--snippet` | update: replaced the list | `--label` the same. For `--snippet`, decision 4 |
| `--add-label`, `--remove-label`, `--add-snippet`, `--remove-snippet` | update | `snippets associate` and `disassociate` for the snippets of a folder. For the others, `--label` with the whole list |
| lists with commas | `--label`, `--snippet`, `--folder`, `--admin`, `--device` | repeat the flag. A folder with a comma in its name was `\,` and is now typed as it is |
| `--type`, `--model`, `--serial-number`, `--device-only` | folders | only in `--file` |
| `--hostname`, `--device-only` | devices update | none. The service takes neither (`setup.yaml:2146-2167`) |
| `--folder` | devices update: the folder to move it to | decision 4 |
| `--display-name`, `--description`, `--parent` | folders, devices | the same |
| `--enable-prefix true\|false` | snippets | the same |
| `--type`, `--value` | variables | the same. A wrong type is now found before the request |
| `--folder`, `--snippet`, `--device` | variables | the same. Never assumed: `strataDefaultFolder` has no successor |
| `--format yaml\|json` | backup | YAML, or `--output json` |
| `--file`, `--force` | backup | `--to-file` and `--force`. A file that is there is replaced only after a question or with `--force` (DESIGN section 3) |
| `--dry-run` | load | the same, and new for create, update, replace, delete, associate, disassociate and commit |
| `--on-conflict error\|skip\|update` | load | `--if-exists fail\|skip\|update` of `import` (#363). Without it, `import` creates what is missing and updates what differs. **The old default was `error`**: a name that was there stopped the whole load |
| `--force` | delete | the same |
| `--admin` | commit | the same, once for each. See decision 1 for what happens without it |
| `--wait` | commit, device questions | none: they wait. `--no-wait` is new |
| `--timeout` | commit (300 s), jobs wait, device questions (120 s) | `--wait-timeout`, 600 seconds |
| `--poll-interval` | commit, jobs wait, device questions | none |
| `--parent-id` | jobs list | the same, and now looks at all jobs and not at one page |
| `--config-version`, `--local-version` | local-config download | the first argument, which is the `id` of the version. The second spelling was misleading: the field `local_version` is never right |
| `--output-file` | local-config download | `--to-file`, now required. Standard output was the default |
| `--force` | local-config download | none. A file is never overwritten |

Changes that no error can tell, for the list in DESIGN section 5:

- `commit` waits, and asks. A script without a terminal needs `--force`.
- `jobs get` and `wait` in `scm` fail for an answer without an entry. The old ones succeeded.
- `local-config download <version>` is only for the `id`.

## 7. What the shared implementation cannot express

| What | Why | Direction |
|---|---|---|
| `--folder` more than once in `commit`, `--device` up to five times | A common flag has to be exactly as `scm::flags` defines it, and that takes one value (`checker.rs:216-246`, `:548-564`) | Let `flags` define `folders()` and `devices()`, the same name and value with an append action, and let the checker allow them for the commands named in a list. A visible agreement, as for `--days` |
| `--folder` and `--snippet` as fields of an item (the folder of a device, the snippets of a folder or a device) | A field cannot have the name of a common flag (`scm:resource/check.rs`, "is a common flag") | Decision 4 |
| A field that is a name of another item, and may change: `parent` of a folder, `folder` of a device, `labels` | `refers_to` is only for a text that only `create` sets, and gives an ID (`check.rs:288-318`) | `prepare_with` for `parent`: refuse a name that is not there. Leave labels to the service |
| `associate`: the item that is named is not the one that changes | An action gets its own item and sends its own changes | Hand-written, with `find` for both. `Resource::changed` for the folder, so that no field is lost |
| Refusing a change to a device entry in `folders`, or to a predefined snippet | `prepare` gets the item for `update` only, and `delete` has `delete_checked` | `delete_checked` and `prepare`. For `replace`, `prepare` may have to get the current item |
| An export that leaves out predefined items | `check_export` refuses, and `settle_export` changes one item. Neither leaves one out | A small addition, such as `.export_only(fn(&Value) -> bool)`. Objects and security profiles will need it as well |
| A list of versions that needs a device, whose items have `serial` and no `device` | `.containers(&[ContainerKind::Device])` fits `list` and `get` only. Since A7, an item that names no container is taken for one that the service made itself (`made_by_service` in `scm:resource/run.rs`), so an action such as `download` would refuse every version | A required `--device` that is no container of the item, or a version that gets its `device` from the flag when it is read. A check of the serial has to come before the request |
| Waiting for one job and its children | It is no everyday command | One hand-written function for `commit`, `jobs wait` and later `workflows deploy` |

Needs nothing new: containers of variables, paging with offsets, jobs without a name, `--to-file` for the XML, the larger answers, waiting.

## 8. Decisions needed

Each has the answer that this file assumes.

1. **What does `commit` send as `admin` without `--admin`?** Recommended: the client ID of the tenant, as before, and the question and the dry run name it. It is the narrowest choice, the same as for `--updated-by`. `--admin all` has to be typed, and then the question says that it also pushes what others have not finished. If the live check shows that the service does not take a client ID, make `--admin` required. Never fall back to `all`.
2. **Does `commit` wait by default?** Recommended: yes, with `--no-wait` and `--wait-timeout`, like `airs redteam scan`. A push that failed is then exit 1, and nobody takes "accepted" for "done". The same for the device questions.
3. **Does `commit` ask first?** Recommended: yes, with `--force` for scripts. It is the only command here that changes live firewalls, and nothing can take it back.
4. **What are the flags for the folder of a device, and for the snippets of a folder or a device?** `--folder` and `--snippet` are common flags that say where a command acts. Recommended: `--move-to <FOLDER>` for `devices update`, no flag for the snippets, and `snippets associate` with `--folder` for folders. The snippets of a device only in `replace --file`.
5. **May `--folder` and `--device` be repeated in `commit` and in the device questions?** Recommended: yes. ADR 0002 already writes `scm sase commit --folder Texas`, and a new name such as `--push-folder` helps nobody. It needs the change of the checker in section 7.
6. **Is the text of a job shown?** DESIGN section 6 says that an error never has text from an answer. But the reason why a push failed is only in `details` of the job. Recommended: `jobs get` shows `details`, `summary` and `description` as data, with what looks like a secret hidden. The error of `commit` and `wait` has only the words of status and result, and names `jobs get`. The `message` of a push that was not accepted is not shown as an error; its HTTP status and code are.
7. **What is left out of the first release?** The vendor's setup API also has categories, snapshots, sharing with other tenants, trusts, and audit logs of snippets (`setup.yaml:791-1507`). Neither the SDK nor the old CLI has them. Recommended: leave them out, and open one issue in scm-sdk-rs.
8. **Do devices get `export`?** Recommended: no. `import` could not create a device, and a file with the folders of all firewalls can move them all. `list --all --output json` is a record. The migration page says so.
9. **Are the child jobs checked after a commit?** Recommended: yes, as in section 3: `scm` waits for them too, and a child that failed is another error than one that still runs. The live check says whether it is needed.
10. **Where do the questions to firewalls live?** Recommended: `firewalls operations device <question>`, as before, because ADR 0002 says that only `strata` changes. `job-status` becomes `jobs get` and `jobs wait`, as the grammar has it.

Settled by documents, so not asked: devices and operations only in `firewalls` (`registry.rs:53-55`); no folder is assumed, and no filter of folders by product (ADR 0002); `export` and `import` (ADR 0003); no lists with commas, private data only in a new file (DESIGN sections 3 and 7); live checks only after asking (`docs/airs/PRD.md`, D5).

New words for GLOSSARY: **candidate configuration** (what was changed and not pushed yet), **commit** (the command that pushes it; the web interface says "push"), **job** (configuration job and device job), **snippet**, **label** of configuration next to "scan label", and **local configuration** (what somebody changed on the firewall itself). They need an entry before the first pull request, because help uses them.

## 9. Suggested issues

In this order. Each is one pull request, with tests, DESIGN, the docs site and the skill.

1. **Turn on `strata-setup` in `firewalls` and `sase`, with `labels`.** The smallest resource: it proves that one description serves both domains, and the test for shared configuration.
2. **`setup folders`,** with the entries that are devices, `parent`, and the notes for a move and a delete.
3. **`setup snippets`,** with an export without the predefined ones.
4. **`snippets associate` and `disassociate`.** After 2 and 3, and after live check 4.
5. **`setup variables`,** with containers. Needs an answer to SDK gap 2, or a note in help.
6. **`firewalls setup devices`.** Live check 2 showed the names of the specification. `update` came with scm-sdk 0.14.0 (#351), for the display name and the description. The description of one real firewall was changed and cleared on 2026-12-29. Nobody has tried the display name.
7. **`jobs list`, `get` and `wait`,** with the function that waits. Before the commit, because every error of a commit names them.
8. **Flags that repeat:** `--folder` and `--device` in `flags`, and the checker. It needs none of the others, and 9 and 11 need it.
9. **`commit`,** with the question, the dry run, the children and the lost answer. Reviewed for security, and tried on the dev tenant.
10. **`operations local-config list` and `download`.**
11. **The seven questions to firewalls,** and `operations device jobs`.
12. **The old wordings** of `strata setup`, `commit`, `jobs` and `operations`, with each old flag. Best with each part; this one checks that none is missing.

Issues for scm-sdk-rs: the list below.

### SDK gaps

1. `advanced` of `route-table` and `fib-table` cannot be sent (`sdk:strata/operations.rs:311-328`).
2. `value` of a variable is a text, and can be an object (`setup.yaml:1988-1997`). One object makes a whole list unreadable.
3. `fetch` returns the first item if no name fits (`sdk:scm_config.rs:661-665`).
4. `list_all` ends at a short page although `total` says more (`scm_config.rs:818-858`).
5. `exact_match` and `exclude_…` of `ListOptions` are never sent (`scm_config.rs:347-381`).
6. `list_jobs` filters one page by parent and overwrites `total` (`operations.rs:121-124`).
7. `commit_and_wait` loses the job ID if the waiting fails (`operations.rs:87-92`).
8. `wait_for_job` looks at the first entry, not at the one with the ID, and waits on if there is none (`operations.rs:163-168`).
9. Devices: `displayName` and others against `display_name` in the spec (`device.rs:690`, `setup.yaml:2146-2340`).
10. Devices: no way to send `pagination` (`setup.yaml:695`).
11. Folders: `cluster_folder`, `cluster_type` and `children` are not typed.
12. The same serial twice is not refused (`operations.rs:224-235`).
13. Variables: the container of a new one is not sent as a query parameter (`setup.yaml:258-267`).
14. The setup calls for categories, snapshots, sharing, trusts and audit logs are missing (`setup.yaml:791-1507`).
15. Nothing shows the changes that wait, compares versions or tests a push. Nobody has found an API for it, so this is a question to the vendor and not only to the SDK.

## 10. Live checks

Ask the maintainer before each, with the exact commands. Start with a tenant that has at least one firewall and one snippet, and keep all names and serials out of the notes.

**What the dev tenant answered** (2026-12-24, only reading; it had Prisma Access and no firewall then):

- **Folders:** the types are `container` and `cloud`. So `on-prem` is still only from the specification. With `name`, the answer is a list of one item, and HTTP 404 if none has the name.
- **`snippets` of a folder has the names** of snippets, not their IDs (read 4).
- **Snippets:** all have an ID, also those of the vendor. Their `type` is `predefined` or `readonly`. One snippet had no `type`, so a missing one counts as the customer's own. With `name`, the answer is the item alone, or HTTP 404.
- **Labels:** with `name`, the answer is HTTP 200 and no list, also if none has the name. So `scm` does not ask for one.
- **Variables:** inherited ones are in the list, with the folder and the snippet that they are from. They have a field `used_in`, which the SDK may not know. The only value seen is a text. One folder answered HTTP 400, and nobody knows why.
- **Jobs:** the list was empty then. The first jobs were seen on 2026-12-25 (read 5, in part): section 3 has their words. `details` of a failed delivery has the reason in `errors`.
- **Part of a `name`** finds nothing (read 6).

**With a firewall** (2026-12-25; one PA-VM, directly in `ngfw-shared`):

- **A push** of one tag and one of its deletion, with the client ID as admin (17, in part): both delivered. The job below the push went through `XFMPEND` and `PUSHSENT` to `FIN` with `OK`, and `scm` waited for it: about 35 seconds for the commit, 3 minutes and 6 seconds in all.
- **Saved configurations** (read 7, in part): each has `id`, `serial`, `local_version`, `xfmed_version` and `timestamp`.
- **Questions** (9, in part): `interfaces`, `rules` and `logging-service-status` have their data in `details.result.result`: an object, but for `rules` a list with one object for each rule. On 2026-12-26 that list had enabled security rules after their push, in their order, and one no longer after it was disabled and pushed. It never had a NAT rule. Each object has the name of the rule as its only key, and no description in it. `route-table` had only `details.msg`.

**On 2026-12-26** (#308), `devices get` worked, a push of `Mobile Users` was delivered to Prisma Access, one of two folders was delivered with a job for each, and the service took its own client ID as `--admin`.

Read 2 is open but for `get`, and the rest of 5, 7 and 9: a serial number that does not exist and a firewall that is not connected. Read 8 and the other questions were done on 2026-12-26 with a firewall that has advanced routing. The state of a failed device job is `fail`, not `failed` as in the vendor's specification. The XML of 11 KB had password hashes, and no private key and no encrypted secret.

**On 2026-12-28** (#220), with everything deleted again:

- **A folder with another one below it is not deleted,** although the service answers HTTP 200 (11). `scm` looks afterwards (#348).
- **PUT without `description`:** a label and a snippet lose it, a folder keeps it (10).
- **Snippets:** `associate` works by name and by ID, and the folder names them in that order (12). One that is attached cannot be deleted: HTTP 400.
- **Variables:** 17 types work in a folder; `link-tag` with the value `x` is HTTP 400. An empty text removes the description, and the folder below shows the variable with the folder that it is from (3, 13).
- **Fields of a device** have underscores, such as `display_name` and `serial_number` (2, in part). A change was not tried (14).
- **Pushes:** without changes (16), two at the same time, which were delivered one after the other (18), `Remote Networks`, and all three folders of Prisma Access without `--admin all`. Open: 19.

**Only reading**

1. `setup folders list --all`, `labels`, `snippets`: are there entries of type `on-prem` and `cloud`? Are predefined snippets in the list? Does `total` fit?
2. `setup devices list --output json`: is it `display_name` or `displayName`? Is `id` a UUID or the serial? Is the auth code in clear? What do limit 1 and offset 1 do?
3. `setup variables list --folder` for a folder with a parent that has variables: are they shown, and with which `folder` and `overridden`? Is there a `value` that is no text?
4. `setup folders get` for one with a snippet: names or IDs in `snippets`?
5. `jobs list`, then `get` for a push that worked, and for one that failed: the words in `status_str` and `result_str`, what `details` has, whether `description` and `uname` are those of the push, and whether there are children. Do they end before their parent? Which time zone has `start_ts`, and do the newest jobs come first?
6. Can one ask for a `name` that is only a part?
7. `operations local-config list` for a firewall, and for a serial that does not exist.
8. `operations local-config download` to a file. Look at it on the machine only: its size, and in which form it has passwords and keys.

**Starts a job, changes no configuration**

9. Each question to one firewall that is connected, and one to a firewall that is not: the state of the job and of the device.

**Changes the candidate configuration, no push. Undo each**

10. Create a label, change it, delete it. Then a PUT without `description`: is it kept? This answers "PUT replaces" for one resource, so repeat it for a folder, a snippet and a variable.
11. Create a folder below a test folder, with a label. Delete the parent first: is it refused?
12. Create two snippets, associate both with the test folder by name, and by ID. Read the order. Disassociate one: does the other stay?
13. Create a variable in the test folder, of each kind of value that is easy to undo. Set its description to an empty text.
14. Change the description of a test firewall, and put it back. Do the folder, the labels and the snippets stay?

**Pushes. One at a time, on a folder with nothing but a test firewall, or none**

15. `commit --dry-run`, and compare its list with the web interface.
16. A push without changes, with the client ID as admin: does the service take it? What does the job say?
17. A push of one label or description in the test folder. Does the job have the description of the push? Are there children, and do they still run when the parent has ended?
18. Two pushes at once: is the second refused or does it wait?
19. A push of a folder that has changes only in a folder below it: are those pushed?

**Not to be tried:** `--admin all`, `Shared`, the folders of Prisma Access, and a push that must fail, unless the maintainer wants to know and nobody else works on the tenant.
