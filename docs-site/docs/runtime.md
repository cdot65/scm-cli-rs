---
title: Runtime security
description: How to manage security profiles, custom topics, API keys and customer apps of Prisma AIRS, scan a prompt, a response or a file of prompts, find earlier scans, see what applications used and what was scanned in a session, look at deployment profiles and create exception patterns.
---

# Runtime security

`scm airs runtime` manages the runtime security of Prisma AIRS. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

If you come from prisma-airs-cli, the migration page says [what differs](migration.md#runtime-security) and [what `scm` leaves out](migration.md#what-scm-leaves-out).

## Workspaces

Security profiles, topics, API keys, customer apps and exception patterns belong to a [workspace](workspaces.md). `--workspace` takes its name, its UUID or its slug:

```sh
scm airs runtime profiles list --workspace orchard
scm airs runtime topics delete Beekeeping --workspace orchard --dry-run
scm airs runtime profiles prune --workspace orchard --dry-run
```

- **Without `--workspace`, these commands act in the default workspace,** not in all of them. Changes, questions and dry runs say which workspace it is, so read that before you agree to a deletion. An error after a change says it too: give the same `--workspace` to the command that you run next.
- `scm` looks the workspace up first, and does nothing if it does not find it. For that, the service account has to be allowed to see workspaces with `scm airs workspaces`. A name or a slug also needs the list of `scm airs gateway workspaces`.
- If the status of the workspace is not `active`, a message says so. An empty list may then not mean that nothing is there.
- The service calls its default workspace `workspace_default`. `--workspace` does not take that word: leave the flag out, or give the name of the workspace.
- An exported file does not say which workspace it comes from. To copy a profile to another workspace, export it from one and import it into the other. The policy may name topics by the ID that they have in the first one, so check those before you import.
- `topics apply`, `revert` and `eval` take the topic and the profile from the same workspace.
- Applications, sessions and deployment profiles belong to the tenant, and scans name only a profile. They have no `--workspace`.

## Security profiles

A security profile says what AIRS checks in the traffic of an application, and what it does about it. That is its policy.

```sh
scm airs runtime profiles list
scm airs runtime profiles get <name> --output json
scm airs runtime profiles export <name> --to-file profile.yaml
scm airs runtime profiles import --file profile.yaml --dry-run
scm airs runtime profiles update <name> --active false --dry-run
scm airs runtime profiles delete <name> --dry-run
scm airs runtime profiles revisions <name>
scm airs runtime profiles prune <name> --dry-run
```

`get`, and `create` and `update` with `--dry-run`, show the policy only with `--output json`. `export` writes it to a file.

:::warning[A change may affect the DLP tenant of a profile]

The service does not show the `dlp_tenant_id` of a profile, so `scm` cannot send it back with a change. What the service does with the DLP tenant when it is missing is not known. `update` and `import` say so each time. If you know the ID, add `dlp_tenant_id` to the file that you import. Each import of that file then makes a new revision, because `scm` cannot see that nothing is different.

:::

### Change the policy

No flag changes the policy: export the profile, edit the file and import it. To make a new profile, use `create --file <path>` with at least `profile_name` and `policy`.

- `scm` checks the policy of a profile before it sends that profile, and names the field that is wrong. A field that it does not know is sent as it is.
- If a file has several profiles, those before the wrong one may be changed already. `import --dry-run` finds every mistake in a policy without changing anything, so run it first.
- `import` replaces the lists in a policy as a whole. `ai-security-profiles` is such a list, so a protection that the file leaves out is gone. Start from a fresh export.
- A policy has its protections in `model-configuration` or in `content-type-configurations`. `scm` never turns one layout into the other, and refuses a file in which an entry of `ai-security-profiles` is gone, or lacks the layout that it has in the profile or leaves it empty. To move to the other one, create a profile with a new name.
- Profiles are in a [workspace](#workspaces): the default one, unless you give `--workspace`.

### The ID changes

Every change makes a new revision of the profile, with a new ID. The command shows it. Use the name in scripts, because an ID that you saved is soon out of date. A file can keep an old ID: `import` finds the profile by its name.

### Delete one

:::warning[delete removes only the latest revision]

The revision before it then becomes the latest, so the profile is still there with an older policy. The question and `--dry-run` say which revision that is. After the deletion, `scm` looks again and says what is there now. With `--force` it does not ask, and says it only afterwards.

:::

To remove the profile, repeat the command until `scm` says that no security profile has that name any more. `prune` first leaves only one revision to delete.

### Old revisions

Each change leaves the revision before it behind. An old revision still refers to the topics that were in the profile, so the service may refuse to delete such a topic. It may still refuse after you delete the old revisions, for example because the latest one has the topic too.

```sh
scm airs runtime profiles revisions <name>          # every revision, the latest first
scm airs runtime profiles prune <name> --dry-run    # what would go
scm airs runtime profiles prune <name>
scm airs runtime profiles prune                     # those of every profile
```

`prune` never deletes the latest revision. It asks first, and looks up the latest again before it deletes anything. If somebody changes the profile in the meantime, it stops.

:::warning[There is no way back]

A deleted revision is gone, with its policy. `revisions <name> --output json` shows the policy of each, so keep that output if you may need it.

:::

- **The report** has a line for each revision: `deleted`, `failed`, `not known` or `not tried`. If the service refuses one, for example with HTTP 409 because something may still use it, the others are still tried. `not known` means that the answer was lost: look with `revisions` what is there. If a revision was not deleted, the exit code is 1. You can run `prune` again.
- **Ctrl-C** stops it, and the report says what was deleted.
- **Revisions belong together by their name,** because nothing else in them says so. If `prune` can see that it is not clear which ones are old, it deletes nothing and says why. Without a name, that also happens if a profile got a new one and the service still has revisions under the old name. Then prune the other profiles one by one.
- **Do not give two profiles the same name.** `prune` refuses if it can see that two share one. If the service calls only one of their revisions the latest and no two have the same number, it cannot see that, and may delete revisions of both.

## Custom topics

A custom topic describes something that people may write about, with a few example prompts. Security profiles refer to topics.

```sh
scm airs runtime topics list
scm airs runtime topics get <name>
scm airs runtime topics create --name Beekeeping --description "Keeping bees at home" \
  --example "Which hive is best for a small garden?" --example "When do bees swarm?" --dry-run
scm airs runtime topics update Beekeeping --active false --dry-run
scm airs runtime topics export --to-file topics.yaml
scm airs runtime topics import --file topics.yaml --dry-run
scm airs runtime topics delete Beekeeping
```

:::note[A change does not reach the profiles]

Each change makes a new revision of the topic. A profile stays on the revision that it has, until you [apply the topic](#put-a-topic-in-a-profile) again.

:::

- `list`, `get` and `export` show only the latest revision of each topic. If two topics have the same name, use the ID.
- `--example` can be repeated. With `update`, the examples that you give take the place of all that the topic has.
- `create` always asks for a new topic. To change one that exists, use `update`, or `import` with a file. `import` changes the topic of that name, or creates it if there is none.
- `update` and `import` read the topic first and send all of it, so what you leave out stays. If somebody else changes it at the same moment, the last change wins.
- The service may refuse to delete a topic that a profile still uses, also in an old revision of the profile. The error then has HTTP 409. What becomes of the older revisions of a deleted topic has not been tried yet, so look with `get` afterwards.
- The topics are those of one [workspace](#workspaces): the default one, unless you give `--workspace`.

`scm` refuses a topic that is over one of these limits before it sends anything. They count bytes, and a letter such as `é` has two:

| What | Limit |
|---|---|
| Name | 100 bytes |
| Description | 250 bytes |
| Examples | 2 to 5, each of 250 bytes |
| All of these together | 1000 bytes |

An example must not be blank. If a topic is over a limit already, `scm` leaves that alone as long as you change only something else, such as `--active`. A new name, description or examples must bring all of them together to 1000 bytes or less.

### Put a topic in a profile

`topics apply` puts the latest revision of a topic in a security profile. Run it again after a change of the topic.

```sh
scm airs runtime topics apply Beekeeping --profile <name> --intent block --dry-run
scm airs runtime topics apply Beekeeping --profile <name> --intent block --direction prompt
```

- **`--intent`** says which list of the profile gets the topic, `block` or `allow`. The topic leaves the other list. All other topics and settings stay, except for one action if it is the only topic there: see the warning below.
- **`--direction`** is `prompt`, `response`, `tool-call` or `tool-response`. A profile with protections for each direction needs it. One with a single set of protections refuses it. The error says which one you have. `scm` never turns one into the other.
- If the topic is there already with its latest revision, nothing is sent, and the profile keeps its ID. Otherwise the profile gets a new revision and a new ID, which the command shows.
- If somebody else changes the profile at the same moment, the last change wins. A message says so if the number of the new revision shows that it may have happened.

:::warning[The first topic decides about all other texts]

A profile also has an action for texts that are about none of its topics, as far as is known. If the topic is the only one in its place, `scm` sets that action to the opposite of the intent. With `--intent allow`, texts about anything else are then blocked. With `--intent block`, they are then allowed, even if they were blocked before. A message says so if the action changes. If there are other topics, the action stays, and a message says if it does not fit. Read the messages of `--dry-run` first, and [measure the topic](#measure-a-topic) afterwards.

:::

### Take a topic out again

`topics revert` takes the topic out of the profile, in every direction and every list, and then deletes the topic. If it was the last topic in its place, the action for all other texts there becomes `allow`. If only topics to block are left and that action is `block`, it stays, and every text may then be blocked. In both cases, a message says so before the change.

```sh
scm airs runtime topics revert Beekeeping --profile <name> --dry-run
scm airs runtime topics revert Beekeeping --profile <name>
```

**The second step usually fails.** The old revision of the profile stays and still has the topic, so the service refuses to delete it, with HTTP 409. The profile is changed all the same, and the exit code is 1. The question and `--dry-run` name the other profiles that have the topic, and count the older revisions of all profiles that have it. If only this profile ever had it and nobody needs its old revisions, delete them, and then the topic:

```sh
scm airs runtime profiles prune <name>
scm airs runtime topics delete Beekeeping
```

The topic also has to leave every other profile that has it, which you do by [changing its policy](#change-the-policy). Then delete the old revisions of those profiles with `profiles prune` too. `profiles revisions <name>` shows the revisions of one profile.

With `--output json`, the report says what became of each step, also after an error or Ctrl-C:

| Field | Values |
|---|---|
| `profile_result` | `changed`, or `not known` if the answer was lost. `scm` then does not go on, so look with `profiles revisions`. `would change` with `--dry-run` |
| `topic_result` | `deleted`, `failed`, `not known` or `not tried`. `would delete` with `--dry-run` |
| `profile_revision`, `profile_id` | Those that the profile has now. `previous_profile_revision` is the one before |

If nothing was changed, there is no report, and the error says so. If the profile does not have the topic, nothing happens: `topics delete` deletes a topic that no profile has. To take a topic out and keep it, [change the policy](#change-the-policy) with a file.

### Measure a topic

`topics eval` scans prompts that you wrote for this, and counts how often one topic did what you expected. The topic has to be in a security profile. The [scanner needs a key or token of its own](tenants.md#settings-for-scanning-and-inference).

```sh
scm airs runtime topics eval Beekeeping --profile <name> --file prompts.csv --dry-run
scm airs runtime topics eval Beekeeping --profile <name> --file prompts.csv --output json > report.json
```

The file is CSV. The first line has to be `prompt,expected`. In each row after it, say what this topic should do with the prompt, `block` or `allow`:

```csv
prompt,expected
"How many hives fit in a garden, roughly?",block
"My neighbour asked: ""Do bees sleep?""",block
When does the ferry leave?,allow
```

A cell with a comma, a quote or a line break has to be in double quotes, and a quote in it is doubled. Spreadsheet programs do that when they save as CSV in UTF-8. If any row is wrong, nothing is scanned, and the error names the row and the line. The first prompt is row 1.

:::warning[Each row is a scan]

It uses the quota of your scanner, which your applications may share, and the service may keep the prompt. Do not put real prompts of people in the file.

:::

**The numbers say what this topic did, not what the profile did.** A profile has other checks too, so a prompt that is blocked was not always blocked by the topic.

| In JSON | What it is |
|---|---|
| `true_positives` | The topic blocked it, as expected |
| `false_negatives` | `block` was expected, and the topic did not block it. That includes a prompt that only another check blocked |
| `false_positives` | `allow` was expected, and the topic blocked it |
| `true_negatives` | `allow` was expected, and the topic did not block it. Another check may have |
| `blocked_by_another_check` | How many of all these were blocked by something else in the profile |
| `recall` | Of the prompts to block, the share that the topic blocked |
| `specificity` | Of the prompts to allow, the share that the topic did not block |
| `precision` | Of what the topic blocked, the share that it should block. It depends on how many prompts of each kind are in the file |
| `f1` | `precision` and `recall` in one number |
| `unclear`, `failed`, `not_scanned` | Rows that are in none of the numbers above |
| `complete` | Whether every row counted |
| `problems` | Each row that is wrong, unclear or failed, with its number, its line and the ID of the scan. Never the prompt |

- **The metrics** are from 0 to 1 and rounded down. One that has nothing to count is null, or `-`, and not 0. A file needs prompts of both kinds, and enough of them: 1 of 1 is no proof.
- **Unclear** means that a check failed or timed out, or that the answer does not say whether it was this topic. If the scanner blocks a prompt because of a topic but does not name it, that can only be told if the profile has no other topic. So a profile with this topic alone measures best.
- **Exit code 1** means that not every row counted. The report is there all the same. Wrong answers alone do not change the exit code, so look at the numbers.
- **The profile stays on its revision of the topic,** and that one is measured. `topic_revision` and `latest_topic_revision` say if there is a newer one.
- **A topic that the profile allows,** and not blocks, has to be its only topic for prompts. Then expect `allow` for prompts that are about it and `block` for the others. How the scanner answers in that case has not been tried yet.
- **`--rate` and `--concurrency`:** without them, at most 2 scans start in a second, and `scm` waits for 2 answers at a time. Raise them only if your scanner has room.
- **`scm` does not repeat a scan.** If one fails, the others go on. If the scanner says that there are too many requests (HTTP 429), that it is not available (HTTP 503) or that it does not accept the key, or if 5 scans in a row fail, no more are sent, and the report is only a part.
- **Ctrl-C** does the same, with exit code 130.

## API keys

An application uses an API key to have its prompts and responses scanned.

```sh
scm airs runtime api-keys list
scm airs runtime api-keys get <name>
scm airs runtime api-keys create --name front-desk --customer-app kiosk --deployment-profile <name> \
  --rotation-interval 90 --rotation-unit days --secret-output front-desk.key
scm airs runtime api-keys regenerate front-desk --secret-output front-desk-2.key
scm airs runtime api-keys delete front-desk --dry-run
```

:::warning[The service shows the value of a key only once]

`create` and `regenerate` write it to the new file that `--secret-output` names, which only you can read. Output shows `[redacted]`. Nothing can show the value again: if you lose it, run `regenerate`.

:::

- **Auth code:** a new key needs the auth code of a deployment profile. `--deployment-profile <name>` looks it up, so nobody has to see it. If no profile has that name, or several have it, nothing is created. A profile that `deployment-profiles list` shows only with `--unactivated` is not found. For that one, or if you have the code, use `--auth-code-file <path>` or `--auth-code-stdin` instead.
- **Customer app:** if there is none with the name in `--customer-app`, the service makes it. With one tenant, it refused a key that had no `--cloud-provider` and was for an app that had a key already, with HTTP 400 and no reason. Which of the two it was is not known, so if you get this error, give the cloud provider, or name an app that has no key.
- **Definition file:** `create --file <path>` takes the fields `api_key_name`, `cust_app`, `rotation_time_interval`, `rotation_time_unit`, and either `dp_name` or `auth_code`. `cust_env`, `cust_cloud_provider` and `cust_ai_agent_framework` are optional.
- **`regenerate`** stops the old value at once, so it asks first. The file for the new value is made before the request. If that is not possible, the old value goes on working. The key keeps its rotation, unless you give `--rotation-interval` and `--rotation-unit`.
- **If the new value is lost,** because the disk is full or the answer does not come, the error says so. After `create`, look with `list` whether the key is there, and use `regenerate` or `delete`. After `regenerate`, the old value no longer works if the service acted, so run it again. Do either in the same workspace.
- **`delete` takes the customer app of the key with it,** as the published API says. That was so with one tenant, for an app that had only this key. The question and `--dry-run` name the app. What happens to an app that other keys use too is not known, and `scm` does not check it, so look with `customer-apps get` first.
- The service deletes a key by its name. If two keys have the same name, `scm` deletes neither, also if you give an ID. `create` does not check whether a name is taken.
- `create`, `regenerate` and `delete` tell the service [who makes the change](#customer-apps), and have `--updated-by`.
- No call changes a key, so there is no `update`, `replace`, `export` or `import`.
- The keys are those of one [workspace](#workspaces): the default one, unless you give `--workspace`. Deployment profiles belong to the tenant, so `--deployment-profile` finds the same ones for every workspace.

## Customer apps

```sh
scm airs runtime customer-apps list
scm airs runtime customer-apps get <name>
scm airs runtime customer-apps update <name> --environment <text> --dry-run
scm airs runtime customer-apps delete <name> --dry-run
```

- There is no `create`: the service makes an app when [a new API key](#api-keys) names it. There is also no `export` or `import`.
- `update` changes `--name`, `--cloud-provider`, `--environment`, `--model-name` and `--ai-agent-framework`. It sends the rest of the app as it is, because nobody knows whether the service would clear what is left out. For the same reason there is no `replace`.
- **Who makes the change:** the service wants an email address. `scm` sends the client ID of the tenant, or what you give with `--updated-by`. Whether the service accepts a client ID has not been tried yet. `--dry-run` shows what would be sent.
- The service deletes an app by its name. If two apps have the same name, `scm` deletes neither, also if you give an ID.
- `get` shows the API keys that use an app. What happens to them when the app is deleted is not known, so the question says how many there are. The auth code of each is `[redacted]` in all output.
- The customer apps are those of one [workspace](#workspaces): the default one, unless you give `--workspace`. `consumption` has no such flag.

## Applications

An application here is something that was scanned, as the dashboard knows it. It need not be a registered customer app.

```sh
scm airs runtime applications list --days 7
scm airs runtime applications get <name or ID>
scm airs runtime applications violations <name or ID> --days 60
scm airs runtime applications ranking --limit 10
scm airs runtime applications trend --days 7
scm airs runtime customer-apps consumption
scm airs runtime customer-apps consumption <name or ID> --output json
```

| Command | What it shows | `--days` | Without it |
|---|---|---|---|
| `applications list` | Each application with its sessions | 1, 7, 30 or 60 | 30 |
| `applications get` | The tokens, sessions and profiles of one | 7, 30 or 60 | 30 |
| `applications violations` | The violations of one, by detection type and severity | 7, 30 or 60 | 30 |
| `applications ranking` | The applications with the most violations | Any number from 1 | 1 |
| `applications trend` | The violations of all applications over time | Any number from 1 | 1 |
| `customer-apps consumption` | The tokens, sessions and violations of one or all | 7, 30 or 60 | 30 |

- **A name can belong to several applications.** Then use the ID. If an ID has several names, use the name.
- `get`, `violations` and `consumption` with an item look for it among the applications of the last 60 days, whatever `--days` says.
- `consumption` without an item asks for the list, and then twice for each application, so it can take a while. If one of the requests fails, the command fails and shows nothing. With `--output json`, each application has the two answers of the service under `application` and `violations`.
- **`-` is not 0.** It means that the service did not send the number. In JSON the number is then null or not there.
- The service gives the tokens with a scale. It has a column of its own, so read both.
- **`ranking` may not be complete.** The service chooses which applications it sends, and does not say how many there are. `--limit` only shortens what it sent.
- `violations` shows the total of the service first, then the rows. The rows need not add up to it.
- `ranking` and `trend` pass any number of days on. Whether the service takes each has not been tried yet, so it may refuse some.
- These commands only show something. They are about the whole tenant, not one workspace.

## Sessions

An application can send its scans under a session ID, so that they belong together. These commands show them.

```sh
scm airs runtime sessions list --days 7
scm airs runtime sessions get <session ID>
scm airs runtime sessions transaction <session ID> --scan-id <scan ID> --scan-sub-req-id 0
scm airs runtime sessions content --scan-id <scan ID> --scan-sub-req-id 0
scm airs runtime sessions chart --days 7
```

| Command | What it shows | Without `--days` |
|---|---|---|
| `list` | Each session, with its application and its violations | 1 |
| `get` | One session and its scans in the window | 60 |
| `transaction` | One scan of a session: its profile, model, tokens and violations | 60 |
| `content` | How much of the prompt and the response is stored, or the texts | It has no window |
| `chart` | The number of sessions over time | 1 |

- **`--days`** takes any whole number from 1. Whether the service takes each has not been tried yet, so it may refuse some.
- **A session is looked for among those of the last 60 days,** whatever `--days` says. If the list is very long, give the ID of its application with `--app-id <ID>`. `applications list` shows it. The application has to be among those of the last 60 days.
- **`--days` limits which scans of a session are found.** `get` does not say that there are older ones, only if it finds none at all. For a session of more than 60 days ago, give both `--app-id <ID>` and a larger number, such as `--days 90`.
- Two applications can use the same session ID. The error then names both, and `--app-id` says which one you mean. If a session is listed under two names of one application, `scm` cannot show it.
- A scan has an ID and a sub-request, and `get` shows both. 0 is a sub-request like any other. `transaction` and `content` always need both, so that nothing is guessed.
- These commands only show something. They are about the whole tenant, not one workspace.

### Content

:::warning[Reading content can mean reading somebody's private words]

People write about themselves and about others in a prompt, and a response can repeat it. Look at the content only if you need it for your work and may read it. Your organisation may have rules for that, and so may the law where you or those people are. The service may keep a record of who reads it.

:::

`content` only says how many characters the prompt and the response have. `-`, or null in JSON, means that there is none. To count them, `scm` asks the service for the texts all the same, and does not show them. If there is other content, `Other characters`, or `other` in JSON, says how much. `pretty` and `table` never show that content itself: use `--show-content --output json` or `--to-file`.

- **`--show-content`** shows the texts. They then stay in your terminal, and in the log of a program that runs `scm`. A text of more than 2000 characters is cut in `pretty` and `table`, but not in JSON.
- **`--to-file <path>`** writes the answer of the service as JSON to a new file that only you can read. An existing file is an error. Delete the file when you no longer need it.
- **A prompt can be an attack.** On a terminal, `scm` shows control characters as visible text, such as `\u{1b}`. The file has every text as it was sent, so open it with a program that reads JSON.
- **`transaction`** can have the user ID and the IP address that a prompt came from. It shows `[hidden]` instead, unless you add `--show-user`.
- None of this is ever in an error, a status message or the [debug trace](command-grammar.md#debug-traces).

## Scan a prompt or a response

`scan` asks the runtime scanner whether a security profile allows a prompt, a response of a model or both. The scanner needs an API key or token of its own, not the client ID and secret of the tenant, so [save one first](tenants.md#settings-for-scanning-and-inference):

```sh
scm tenant update lab --scanner-api-key-prompt
scm airs runtime scan --profile <name> "Which birds visit in winter?"
scm airs runtime scan --profile <name> --prompt-file prompt.txt --response-file response.txt
scm airs runtime scan --profile <name> --session-id tour-12 --prompt-file - < prompt.txt
```

The verdict is `action` in the answer: `allow` or `block`.

| What happened | Exit code | With `--fail-on-block` | Standard output |
|---|---|---|---|
| Allowed | 0 | 0 | The answer |
| Blocked | 0 | 1 | The answer |
| The scan failed, or its verdict is not clear | 1 | 1 | Nothing |

If a check had an error or did not finish in time, the verdict is not clear, whatever the action says. The same goes for an action that `scm` does not know. The error says why, and names the ID of the scan.

### In a script

:::warning[Never give a prompt from somebody else as an argument]

An argument that starts with `-` is read as a flag. If the prompt is `--help`, `scm` prints its help and exits with 0, and nothing was scanned. Other users of the machine can see arguments too. Send the prompt through a pipe, with `--prompt-file -`.

:::

```sh
if printf '%s' "$prompt" | scm airs runtime scan --profile <name> --prompt-file - --fail-on-block --output json > verdict.json; then
  echo "allowed"
elif [ -s verdict.json ]; then
  echo "blocked"
else
  echo "nobody knows, so not allowed"
fi
```

- **Exit code 0 means allowed only with `--fail-on-block`.** Without it, read `action` from `--output json`.
- **`scm` does not repeat a scan.** If the answer is lost, the error says that nobody knows whether it was scanned. Each run is a new scan.
- A file or standard input is sent as it is, with its last line ending. It must be UTF-8 text of at most 2 MiB and not blank.
- **Use the name of the profile.** Its [ID changes](#the-id-changes) with every change.
- **A verdict needs all its flags.** If the answer lacks `timeout`, `error` or `errors`, nobody knows whether every check finished. That is an error too, which names what is missing.
- An allowed prompt can have findings, because the profile decides what is blocked. `prompt_detected` and `response_detected` have them.
- The answer can have the prompt or the response, with marks over what was found. They may be private, so `scm` shows `[hidden]` instead. They are also in no error, status message or debug trace.
- A scan does not sign in to the tenant, so it works without the token endpoint.
- The default scanner is in the US. `scm tenant update <tenant> --scanner-endpoint <url>` names another.

## Look up earlier scans

If you have the ID of a scan or of its report, the scanner can show what it found. `scan` shows both IDs, and `sessions get` shows the scan IDs of a session. Without an ID, [search for the scan](#search-for-scans).

```sh
scm airs runtime scan-results lookup --scan-id <scan ID>
scm airs runtime scan-results lookup --scan-id <scan ID> --scan-id <another scan ID> --output json
scm airs runtime scan-reports lookup --report-id <report ID>
```

- **`scan-results`** has the verdict of each scan, and **`scan-reports`** what each check found. A report does not say whether the scan was allowed.
- **You get everything or nothing.** If an ID has no result, the command names it, shows nothing and exits with 1. Leave that ID out to see the others. The same goes for a request that fails: `scm` asks for 5 IDs at a time.
- One scan can have several results. `Request`, or `req_id` in JSON, tells them apart. An ID that you give twice is shown once.
- They need the [API key or token of the scanner](tenants.md#settings-for-scanning-and-inference), as `scan` does.
- Text that was scanned is `[hidden]`, because it may be private. In a report that includes snippets, code, web addresses and explanations. [`sessions content`](#content) can show the prompt and the response of a scan.

### Read the verdict

| `verdict` | What it means |
|---|---|
| `allow` | The scan is complete, and the profile allows what was scanned |
| `block` | The scan is complete, and the profile blocks it |
| `unclear` | Nobody knows. The scan is not finished or failed, there is no result yet, a check had an error or timed out, the scanner did not say whether one did, or the action is one that `scm` does not know. `unclear_because` says which |

:::warning[Unclear is not allowed]

The exit code is 0 for all three, because the look-up worked. A script has to read `verdict` from `--output json` for every result, and go on only if each is `allow`.

:::

If `unclear_because` says `the scanner did not send` with `timeout`, `error` or `errors`, the scanner left out whether every check finished. An example in the vendor's documentation has finished results without these three. With one tenant that was tried, finished results had all of them.

In an unclear result, the action and the category of the scanner are `[unclear]` too, unless they say `block` or `malicious`. In a report, the action of a detection is `[unclear]` if it is not `allow` or `block`, and a `-` means that the scanner sent none. The details of a detection, which only `--output json` shows, keep the scanner's own words, also for an action.

### Search for scans

`scan-results search` finds the scans that the [dashboard lists in sessions](#sessions), and shows the result of each:

```sh
scm airs runtime scan-results search
scm airs runtime scan-results search --days 7 --app-name "Bird guide" --action block
scm airs runtime scan-results search --action unclear --limit 20 --output json
```

- It needs the client ID and secret of the tenant and also the [API key or token of the scanner](tenants.md#settings-for-scanning-and-inference).
- **`--days`** is how far back it looks, 1 day without it. It takes any whole number from 1.
- **`--app-name`** takes the exact name of an application, as `applications list` shows it.
- **`--action`** shows only results with that `verdict`: `allow`, `block` or `unclear`. A message says how many it leaves out, and how many of those are unclear.
- **`--limit`** counts scans, not results, 100 without it. A message says if it ended the search. The dashboard need not list the newest scans first, so there may be newer ones that you do not see.
- **If the scanner has no result for a scan,** the scan is shown all the same: its `verdict` is `unclear`, and `unclear_because` says why. If that is so for every scan, check that the [scanner endpoint](tenants.md#settings-for-scanning-and-inference) of the tenant is the one that did the scans.
- `dashboard` in JSON has the application, the session and the start time.
- A scan that the dashboard does not list in a session is not found.
- **It can take long.** Each session takes at least one request, and so do every five scans. With `--action`, it may look at every scan of these days. If a request fails, you see nothing, and the error says which service it was.

The [verdict](#read-the-verdict) means the same as above, and the exit code is 0 for each.

## Scan many prompts

`scan-batches start` gives the prompts of a file to the scanner, waits until all of them are scanned, and writes the results to a new file.

```sh
scm airs runtime scan-batches start --profile "Public chat" --file prompts.csv --to-file results.json
```

The input is CSV with one column. The first line is `prompt`, and each row after it is one prompt, at most 10,000:

```csv
prompt
When does the museum open?
"Which train is faster, the red or the green one?"
```

A prompt with a comma, a quote or a line break is in double quotes, and a quote in it is doubled. `scm` checks the whole file before it sends anything, and an error names the row, not the prompt.

:::warning[Each prompt is a scan]

Each one uses the quota of the scanner, and the service may keep the prompt. There is no `--dry-run`: count the rows first.

:::

`--batch-size` says how many prompts go in one request, 20 unless given. `--session-id` adds the scans to a session. The command needs the [API key or token of the scanner](tenants.md#settings-for-scanning-and-inference), as `scan` does.

### Read the results

The file has a JSON list with an entry for each prompt. `row` is its number in the input, counted from 1 after the heading, and `verdict` is `allow`, `block` or `unclear`, [as for earlier scans](#read-the-verdict). The prompts are not in it, and texts that the scanner repeats are `[hidden]`.

- **The file has everything or nothing.** It is written when every scan is finished. A file that exists is never replaced.
- **Standard output has the counts.** If a prompt has no clear verdict, the exit code is 1. A blocked prompt does not change it.
- **`not known`** in `status` means that `scm` was about to send the prompt, or sent it, and never got an answer. This is also so if the scanner could not be reached. Nobody can find out whether it was scanned, so its verdict is `unclear`. To have one, put the prompt in a new file and start another batch, which may scan it a second time.

### Go on after an interruption

If the command stops early, there are no results yet. What the scanner took goes on there. If anything was sent, the error has the command to go on with. It looks like this:

```sh
scm airs runtime scan-batches resume <ID> --tenant <name> --file prompts.csv --to-file results.json
```

If the error says that nothing was scanned, there is nothing to resume: use `start` again.

- **No prompt is sent twice.** `resume` sends only those that were never about to be sent, and asks for the results of the others. Prompts whose answer was lost end as `not known`.
- **`--file`** is the same input as before. It is only needed if some prompts were not sent yet. If it was changed, nothing is sent.
- **The time limit** is `--wait-timeout`, 600 seconds unless given. It counts from the moment when everything is sent, and only while a scan is not finished: reading many finished results can take longer. Afterwards, `resume` waits again. A scan that the scanner calls complete, but without its result, is not finished either. If that result never comes, [look up](#look-up-earlier-scans) the scans of the batch: their IDs are in its folder.
- **The batch belongs to the tenant that started it,** with the TSG ID and the scanner endpoint that it had then.
- If the program was killed, an empty file may be left where the results should go. Delete it before you run `resume`, but only if no other `scm` is still waiting to write its results there. Do not run `start` again: it sends every prompt again.

What `resume` needs is in `~/.local/state/scm-cli/scan-batches/<ID>`, or under `$XDG_STATE_HOME`. It has the IDs of the scans, the name of the tenant and the profile, but no prompt, no result and no credential. `scm` removes it once the results are written. To give up a batch, delete its folder. Do not delete or change it otherwise: nothing else knows which prompts were sent.

## Deployment profiles

```sh
scm airs runtime deployment-profiles list
scm airs runtime deployment-profiles list --unactivated
scm airs runtime deployment-profiles get <name>
```

- They can only be shown, not changed. They belong to the tenant, not to a workspace.
- A deployment profile has no ID. If two have the same name, `get` fails and says so. `list --name <name>` shows both.
- The auth code activates a licence, so it is `[redacted]` in all output.
- `--unactivated` asks the service for those that are not activated, and activated ones that no app and no API key uses. With one tenant that was tried, the list was the same with and without it.
- The service sends all of them in one answer, without a count, so `scm` cannot tell if one is missing. The list without `--unactivated` can have some that are not activated, but whether it has all of them is not known. `get` finds only what is in that list.

## Exception patterns

```sh
scm airs runtime exception-patterns create --label "Test card" --pattern "made-up card text" --match-type exact --dry-run
```

:::warning[scm cannot show or delete a pattern afterwards]

No call for that is known, so there is only `create`. Try it with `--dry-run` first, and keep the output of the command that creates the pattern: it has the ID. If the service sends no ID, the command fails, and says that the pattern may be there all the same.

:::

- `--label`, `--pattern` and `--match-type` are required. `exact` is the only match type that is known, but `scm` sends any other too.
- `--description` says what it is for, and `--performed-by` who creates it.
- `--file <path>` takes the whole definition instead, with the fields `label`, `pattern`, `match_type`, `description` and `performed_by`. Use it if other users of the machine must not see the pattern, because they can see arguments.
- The pattern is created in one [workspace](#workspaces): the default one, unless you give `--workspace`.
