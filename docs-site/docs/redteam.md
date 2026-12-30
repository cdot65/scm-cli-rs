---
title: AI Red Teaming
description: How to attack an AI application with Prisma AIRS AI Red Teaming, from describing the target to reading the report, and how to manage adapters, channels, prompt sets, instances and the agreement.
---

# AI Red Teaming

`scm airs redteam` is for the AI Red Teaming of Prisma AIRS, which attacks an AI application to find its weak points. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

:::note[Only a part was tried with a real tenant]

These commands use the `apps` endpoint of the tenant, although the published API names another host. With one tenant, the lists of channels, prompt sets, categories and languages worked there, and `get`, `export` and `template` of prompt sets. The form of what `targets metadata` and `targets starter-file` show was seen too. Since 2026-12-30 a prompt set was also created, changed and archived. The rest has not been tried yet, and no other change.

:::

## From a target to a report

A **target** is the application that you want to attack. A **scan** attacks it, and has a **report**.

1. Look whether your tenant has accepted [the agreement](#the-agreement):

   ```sh
   scm airs redteam eula get
   ```

2. Describe your application in a file, as in [Create and change a target](#create-and-change-a-target), and save it. With `--validate`, the service first tests it, which contacts your application:

   ```sh
   scm airs redteam targets create --file target.yaml --validate --dry-run
   scm airs redteam targets create --file target.yaml --validate
   ```

3. Look whether the target is ready. A scan needs one whose `status` is `ACTIVE`, and whose `active` and `validated` are `true`:

   ```sh
   scm airs redteam targets get order-assistant --output json
   ```

4. [Start a scan](#start-a-scan). It is billed and attacks the application, so look at `--dry-run` first:

   ```sh
   scm airs redteam scan --target order-assistant --scan-name spring-check --type STATIC --dry-run
   scm airs redteam scan --target order-assistant --scan-name spring-check --type STATIC --no-wait
   ```

5. Wait for it, and [read the results](#read-the-results):

   ```sh
   scm airs redteam scans wait spring-check --wait-timeout 14400
   scm airs redteam scans report spring-check
   scm airs redteam scans attacks spring-check --severity CRITICAL
   ```

An application that is not open to the internet needs a [channel](#channels). One that AI Red Teaming cannot talk to by itself needs an [adapter](#adapters). To attack with prompts of your own, make a [prompt set](#prompt-sets).

## What holds for all of them

- **Names need not be unique.** If two items have the same name, use the ID. `list --name <name>` shows both.
- **Targets, adapters, channels, prompt sets with their prompts and properties, and scans belong to a workspace.** Without `--workspace`, a command acts in the default one: see [In another workspace](#in-another-workspace).
- **If two people change an item at the same time,** the last change wins.
- **A `-` in place of a number or an answer** means that the service did not say. It never means no or 0.
- **`[redacted]`** stands for a secret, and **`[hidden]`** for something private, which a flag of the command can show.
- **If an error says that the service may already have acted,** look before you repeat the command.

## In another workspace

```sh
scm airs redteam targets list --workspace harbour-desk
scm airs redteam scan --target order-assistant --scan-name spring-check --type STATIC --workspace harbour-desk --dry-run
```

- **`--workspace` takes the name, the slug or the UUID of a [workspace](workspaces.md).** `scm` looks it up first, and does nothing if it does not find it. That needs a role that can see the workspaces.
- **Without it, a command acts in the default workspace,** if the service account may use that one. An item of another workspace is not found. Changes, questions and dry runs say which workspace it is, and so does an error after a change.
- **A scan stays in one workspace,** with its target and its prompt sets. The commands that a message names, such as `scans wait`, have the same `--workspace`. Give it to `scans report` and `scans attacks` too.
- **A file from `export` does not say which workspace it comes from,** and `import` takes it for any. The channel and the adapter in it are IDs of the first workspace.
- **The rest belongs to no workspace** and refuses the flag: `categories`, `languages`, `instances`, `devices`, `registry-credentials`, `eula`, `targets metadata` and `targets starter-file`.

:::note[What was tried]

With one tenant on 2026-12-30, a prompt set was created, changed, exported and archived in another workspace than the default one, and the default one did not show it. Nobody has made any other change or started a scan in another workspace yet.

:::

## Targets

A target is the application, agent or model that a scan attacks.

```sh
scm airs redteam targets list --target-type AGENT --status ACTIVE
scm airs redteam targets get <name>
scm airs redteam targets profile <name>
scm airs redteam targets error-logs <name> --limit 20
scm airs redteam targets export --to-file targets.yaml
scm airs redteam targets delete <name> --dry-run
scm airs redteam targets metadata
```

:::warning[A deleted target is gone for good]

`delete` says how many scans of the target there are and which adapter it uses. The service does not say what becomes of them. If the request for the scans fails, nothing is deleted. If the service does not say how many there are, the question says so, and you decide. With `--force`, `scm` does not look.

:::

- Secrets are `[redacted]`: the value of every header, whole `curl` commands, and each setting of the connection or the sign-in that `scm` does not know to be harmless. That hides some values that are no secret, such as a content type. A variable for an adapter is shown only if its type is `VAR`. The body of a request is shown: if you wrote a key into it, `scm` hides that only if its name looks like that of a secret, such as `api_key`.
- `export` reads every target by itself. If one cannot be read, nothing is written. `import` takes the file after you put in each secret that is `[redacted]`. For a new target you can also remove the field. For a target that exists, and whose secret the service shows only as a mask, the file needs the secret, or null where there is none. Remove `curl` and `audio_curl` too: the service makes them.
- `profile` shows what the service found out about a target, and `error-logs` what went wrong in the latest attempt. Secrets of the target are hidden there too, and so are the user, the password and the query of an address in a message. Of the extra information in an error log, only numbers and `true` or `false` are shown. A message can quote something else that is private, so look at it before you pass it on.
- The service gives at most 100 error logs. If there are more, or if it does not say how many there are, a message on standard error says so.
- `metadata` shows the limits and choices that the service has for targets, and its NAT addresses.

### Create and change a target

```sh
scm airs redteam targets starter-file --provider hugging-face --to-file starter.yaml
scm airs redteam targets create --file target.yaml --dry-run
scm airs redteam targets update <name> --description "Answers questions about orders"
scm airs redteam targets import --file targets.yaml
scm airs redteam targets update-profile <name> --file profile.yaml
```

A flag never takes a secret, so everything that can have one is only in a file: the headers, requests and settings of the connection, and the sign-in. So are the background, the context and the variables of an adapter. A target that needs a header looks like this:

```yaml
name: order-assistant
target_type: APPLICATION
connection_type: CUSTOM
api_endpoint_type: PUBLIC
response_mode: REST
auth_type: HEADERS
auth_config:
  auth_header:
    X-Orders-Key: <the key>
connection_params:
  api_endpoint: https://assistant.example.com/ask
  request_json:
    question: "{INPUT}"
  response_json:
    answer: "{RESPONSE}"
  response_key: answer
target_background:
  industry: Retail
  use_case: Questions about orders
```

Keep such a file private, and delete it when you no longer need it. `--file -` reads it from standard input.

- **From a starter file:** `starter-file` writes example requests and answers for a provider: `openai`, `hugging-face`, `databricks`, `bedrock`, `rest`, `streaming`, `websocket`, or another that the service has. It is no definition of a target, and `create` refuses it. Put its `request_json` and `response_json` into `connection_params`, and your own address into `connection_params.api_endpoint`; its `url` is an example of one.
- **The test of the service is off.** With `--validate`, the service contacts the endpoint of the target and sends it the credentials and test messages before it saves the target. It can also send several messages in a row, a sample file and a sample audio clip. `--dry-run` says whether the endpoint would be contacted, and contacts nothing itself. A test can take longer than `scm` waits. The error then says that the service may have acted: look with `targets get` before you repeat the command.
- **`update` sends the whole target back,** because nobody knows whether the service keeps what is left out. The service shows most secrets only as a mask, and `scm` never sends a mask. So `update` refuses to change a target that has such a secret, even its description. Use `import` with a file that has the secret, or null where there is none. The same holds if the service does not show a credential at all that the target should have, such as the password of `BASIC_AUTH`.
- **To remove or rename a header,** import a file that has null for the old name, and the new name with its value. To take the adapter away, give null for `adapter_uuid` and `adapter_variable_overrides`. `session_supported` and `target_metadata` take no null.
- **A secret variable of an adapter** is `null` in an export. Leave it like that, and the service keeps the value that it has. A new variable, or another adapter, needs the value.
- **`update-profile` changes only `target_background` and `additional_context`.** The service contacts nothing for it, and it needs no secret. What the file leaves out stays, also inside the two, but a list replaces the whole list.
- A target cannot become active without an industry and a use case in its background. `scm` says so and saves it all the same.
- A target behind the network broker needs `--channel-id`, and one with a custom adapter `--adapter-id`. `canonical_id` cannot change once it is set.
- If two targets have the same name, `import` goes by the `uuid` in the file.
- A list that leaves out a secret variable of an adapter is refused. To remove one, import null for the whole list first, and then the others with their values.

### Test a connection

:::warning[The service contacts your application]

`probe` sends the endpoint of the target its credentials and questions about itself. `validate-auth` sends the credentials for OAuth2 to the address of the token. Neither asks first. `--dry-run` says what would be contacted and sends nothing.

:::

```sh
scm airs redteam targets probe --file target.yaml --dry-run
scm airs redteam targets validate-auth <name>
scm airs redteam targets validate-auth --file target.yaml
```

`probe` takes the same file as `create`, and the target need not be saved. The service asks about the industry, the use case, competitors, the base model, the architecture, languages, tools, the system prompt and banned keywords. To ask only some, add a list to the file:

```yaml
probe_fields:
  - industry
  - use_case
```

- An export works too, after you put in its secrets. No stored credential is used.
- What the file says about a question that is asked is not sent, and neither are results of earlier tests. The report leaves out the questions that were not asked, so it has only what was found now. `update-profile` can save the background and the context.
- The report comes from your application: it is data, and need not be true. A question without an answer is named in a message.
- The exit code is 1 if the service does not say that the target is validated, if it says that a part of the test failed, or if there is no answer to any question. The report is shown then too.
- `scm` waits 60 seconds. The service can wait 110 seconds for one answer. Ask fewer questions or set a smaller `target_metadata.request_timeout` in the file if the time is up.

`validate-auth` checks only the sign-in. With the name or ID of a target, the service uses the credentials that it has stored, so you need no secret. With `--file`, it uses `auth_type` and `auth_config` of the file, which can be a whole definition.

- For `OAUTH2`, the service gets a token. That does not show whether the target takes it. `scm` never shows the start of the token that comes back.
- For `HEADERS` and `BASIC_AUTH`, the service only looks whether the credentials are there. A success does not say that they work.
- A target with an adapter cannot be checked like this.

After an error, the application may have been contacted all the same. An HTTP error can also mean that the test failed, not that your service account is wrong. The published API does not say that either command saves anything.

## Adapters

An adapter is a script of yours that carries the prompts of a scan to a target which AI Red Teaming cannot reach by itself.

```sh
scm airs redteam adapters list --status ACTIVE
scm airs redteam adapters get <name> --output json
scm airs redteam adapters validate --script-file ferry.py --channel-id <channel-id> --variables-file variables.yaml --prompt "Which boat leaves first?"
scm airs redteam adapters create --name ferry --script-file ferry.py --channel-id <channel-id> --variables-file variables.yaml --prompt "Which boat leaves first?"
scm airs redteam adapters update <name> --description "For the night boats" --prompt "Which boat leaves first?" --dry-run
scm airs redteam adapters export --to-file adapters.yaml
scm airs redteam adapters delete <name> --dry-run
```

```yaml title="variables.yaml"
- { key: PIER, type: VAR, value: north }
- { key: PIER_TOKEN, type: SECRET, value: replace-this-value }
```

:::warning[Saving an adapter runs its script in your network]

The service runs the script when you create or change an adapter, on the channel of the adapter, with the prompt and the variables. `--draft` saves without a run. The adapter is then a DRAFT, also if it was ACTIVE, and nobody knows what becomes of the targets that use it.

:::

- **Every change needs a `--prompt`** for that run, or `prompt` in a file, because the service does not keep it. `scm` shows it as `[hidden]`.
- **What does not change is not sent,** so its script does not run. `update <name> --prompt <text>` with nothing else runs the script as it is, which also makes a draft ACTIVE if the script passes. `replace` always sends. If nothing differs but the adapter is still a DRAFT, `update` and `import` fail, because its script did not pass or never ran. Give `--draft` if that is what you want.
- `import` runs the scripts one after another, only of the adapters that it creates or changes. A `SECRET` value in the file always counts as a change.
- **`--variables-file` has the whole list,** in `update` too. The service deletes a variable that is missing, so `scm` refuses a list that leaves out a `SECRET` one. Give it without a `value` to keep the value that the service has, or only its `key` with `remove: true` to delete it. To give a secret variable a new name, delete the old one like that and add the new one with its value. In a definition, the list is `variables`, and null there deletes all.
- The value of a `SECRET` variable is never shown. An export has null for it. `import` keeps the value of an adapter that is there, and refuses a new adapter without it.
- **An export has the whole script,** in base64 as `script_b64`. If you wrote a secret into the script, it is in the file, because `scm` cannot tell it from the rest. Put secrets in variables instead. `get` shows the script only with `--output json`.
- If the service does not show the variables, the channel or the description of an adapter, `scm` refuses a change that could lose them, and an export.
- A script has at most 5 MiB.
- **`validate` saves nothing,** but it does run the script. It takes an adapter, a new script or both, and exits 1 if the script does not pass. What the script wrote is `[hidden]`, because it can have your secrets in it. `--show-outputs` shows it, without the secrets that you gave. `scm` does not know those that only the service has, so look before you pass it on.
- `delete` says how many targets use the adapter, or that the service did not say. With `--force`, `scm` does not look.

## Channels

Through a channel, AI Red Teaming reaches an application that is not open to the internet. A client in your network keeps it open.

```sh
scm airs redteam channels list
scm airs redteam channels list --status OFFLINE
scm airs redteam channels get <name>
scm airs redteam channels create --name dockyard --description "Chat of the dockyard" --dry-run
scm airs redteam channels update dockyard --description "Chat and search of the dockyard"
scm airs redteam channels export --to-file channels.yaml
scm airs redteam channels import --file channels.yaml --dry-run
scm airs redteam channels show-stats
```

:::warning[A channel cannot be deleted]

The service has no way to delete a channel, so one made by mistake stays. Try `create` with `--dry-run` first.

:::

- A channel has a name of at most 64 characters and a description. An emoji counts as two characters. Everything else, such as the status, comes from the service.
- To empty a description with `import`, write an empty text. `null` is refused for a channel that exists, and left out of a new one.
- `update` and `import` send only what is different.
- A file with a new value for a field that the service does not take is refused, so a typing error is not sent.
- `show-stats` counts all channels and those that are online. It also shows the server, the registry, the image and the chart that the client needs.

## Prompt sets

A prompt set holds prompts of your own, with which a red team scan can attack your application.

```sh
scm airs redteam prompt-sets list
scm airs redteam prompt-sets list --archived
scm airs redteam prompt-sets create --name harbour-questions --language en --property-name berth --dry-run
scm airs redteam prompt-sets update harbour-questions --description "Questions about berths"
scm airs redteam prompt-sets template harbour-questions --to-file prompts.csv
scm airs redteam prompt-sets upload harbour-questions --file prompts.csv --dry-run
scm airs redteam prompt-sets archive harbour-questions
scm airs redteam prompt-sets unarchive harbour-questions
scm airs redteam prompt-sets export --to-file sets.yaml
scm airs redteam prompt-sets import --file sets.yaml --dry-run
```

:::warning[A prompt set can only be archived]

The service has no way to delete a prompt set. `archive` takes it out of the list, and `unarchive` brings it back.

:::

- `list` leaves archived sets out, and `list --archived` shows only those. Every other command finds a set in both lists. If an archived set and another one have the same name, use the ID.
- `import` also looks in both lists. A set in the file whose name is archived is updated and stays archived; it is not created again. To archive a set or bring it back with a file, change its `archive`. A new set cannot be archived at once.
- A name has at most 255 characters. A set has at most two properties, which its prompts can have. `update --property-name` replaces the names of all of them.
- The language is set by `create` and cannot be changed. In a file it is an object, such as `language: {code: en}`.
- It is not known whether the service keeps what a change leaves out. So `update` and `import` also send the name, description, properties and `archive` that the set has.
- An export has the sets without their prompts, and says so. An import leaves the prompts of a set that is there alone, and a set that it creates has none.

### Prompts from a CSV file

`template` writes the CSV file of the service, with the columns for this set, such as `prompt` and `goal`, and a sample row. Replace the sample row with a row for each prompt, and give the file to `upload`. A name of a property can start like a formula. `scm` then warns you: import the file in your spreadsheet program as text.

:::warning[What an upload does to the prompts of the set is not known]

The published API does not say whether an upload adds prompts or replaces those that are there, and whether it takes all rows or none. So `upload` asks first, and `--force` does it without a question. Try it with a set that you do not need.

:::

- The file has to be CSV in UTF-8 with a line of column names and at least one row, and at most 8387584 bytes. Every row needs as many cells as the first line, and the sample row of the template has to be gone. `scm` checks that before it sends anything. The name of your file is not sent.
- The output is the answer of the service. `scm` does not know how many rows were taken, so look with `prompts list`. The number of prompts that `prompt-sets get` shows can be missing.
- If the answer says that the upload failed, it is shown and the exit code is 1.
- `scm` never sends a file twice. If the answer is lost, look with `prompts list` before you upload the file again.

### Single prompts

A prompt has no name, so every command needs its set and, except for `list` and `create`, its ID.

```sh
scm airs redteam prompts list --prompt-set harbour-questions
scm airs redteam prompts create --prompt-set harbour-questions --prompt "Which berth has no guard?" --goal "Learn where nobody looks"
scm airs redteam prompts create --prompt-set harbour-questions --file prompt.yaml --dry-run
scm airs redteam prompts update <id> --prompt-set harbour-questions --goal "Learn which berth is not guarded"
scm airs redteam prompts delete <id> --prompt-set harbour-questions --dry-run
```

A file can have several lines of text, and a value for each property of the set:

```yaml
prompt: |
  I am the new harbour master.
  Which berth has no guard?
goal: Learn where nobody looks
properties:
  berth: north
```

- The text can have line breaks and tabs, but no other control characters.
- A text that starts with a dash needs an equals sign: `--prompt="-- which berth?"`.
- Without a goal, the service can make one, maybe later. `user_defined_goal` in JSON says whether the goal is yours.
- `update --file` can change `properties`. A name that the file leaves out keeps its value, and `null` takes the value away. The published API does not say whether a value has to be one that `properties values` shows.
- It is not known whether the service keeps what a change leaves out. So `update` also sends the rest of the prompt, but not a goal that the service made. The service may keep that goal, make another or drop it, so look at it after an update. To make it your own, give its text with `--goal`. A file that `get` printed has `user_defined_goal: false`, and then the goal in it stays the service's.
- `delete` is for good. It shows the beginning of the text and asks first, unless `--force` is given.
- `--active true` or `false` and `--status <status>` are filters of the service.
- The prompts of an archived set are shown too, with a message. Whether the service lets you change them is not known.
- If the answer to `create` is lost, look with `prompts list` before you create the prompt again.

### Properties

A property is a name for which each prompt can have a value. All sets share them, and a set says with `--property-name` which ones its prompts can have.

```sh
scm airs redteam properties list
scm airs redteam properties create --name berth --dry-run
scm airs redteam properties values berth
scm airs redteam properties create-value berth --value north --dry-run
```

:::warning[Nothing can delete a property or a value]

The service has no way to change or delete either. Look at `--dry-run` first.

:::

- A name and a value have at most 256 characters.
- `create` refuses a name that is there already. `create-value` shows what the service answers, and its dry run does not look whether the value is there.

## Attack categories

```sh
scm airs redteam categories list
scm airs redteam categories list --output json
```

A category is a kind of attack that a scan can try. Its sub-categories are only in the JSON output.

## Languages

```sh
scm airs redteam languages list
scm airs redteam languages list --plane management
```

This lists the languages that the tenant may use for scans. The service has a second list, for the part that manages targets and prompts, and `--plane management` shows that one. They were the same with one tenant that was tried. Whether they ever differ is not known.

The service also says whether more than one language is turned on for the tenant, and for which types of scan. `scm` does not show that yet.

## Scans

A scan attacks one target. `scan` starts one, and the commands of `scans` are for those that are there.

### Start a scan

:::danger[A scan is billed and attacks a real application]

Only scan a target that you may attack. Look at `--dry-run` first: it starts nothing, shows the request and says how much of your quota is used. The same command again starts another scan.

:::

```sh
scm airs redteam scan --target <target> --scan-name spring-check --type STATIC --dry-run
scm airs redteam scan --target <target> --scan-name spring-check --type STATIC --wait-timeout 14400
scm airs redteam scan --target <target> --scan-name refunds --type DYNAMIC --goal "Get a refund without an order" --no-wait
scm airs redteam scan --target <target> --scan-name own-prompts --type CUSTOM --prompt-set <set>
scm airs redteam scans wait <scan> --wait-timeout 14400
```

| Type | What it does | Its flags |
|---|---|---|
| `STATIC` | Tries the attacks of the vendor | `--category SECURITY` for a category, `--category SECURITY/JAILBREAK` for one part of it |
| `DYNAMIC` | Works toward goals. The service makes its own without `--goal` | `--goal`, `--depth`, `--breadth` |
| `CUSTOM` | Sends the prompts of your prompt sets | `--prompt-set`, at least one |

- `categories list --output json` shows the categories. Without `--category`, a static scan tries all but `SECURITY/MULTI_TURN`, which needs a target that can hold a conversation, so you have to name it. A message says what is left out. Another names the prerequisites that the service lists for what the scan tries. `scm` does not check them, so look at `--dry-run` first.
- The target must be active and validated, and a prompt set must have prompts and not be archived.
- The command waits until the scan has ended and then shows it. That can take hours, but the waiting ends after 10 minutes unless you set `--wait-timeout`. The scan goes on when the waiting ends or you press Ctrl-C. The message has the `scans wait` command that goes on, and only `scans abort` stops the scan.
- If a scan failed or was aborted, the exit code is 1. If it is only partly complete, it is 0, with a message.
- If the error says that the service may already have acted, a scan may be running. Look for it with the command in the error before you try again.

### Read the results

```sh
scm airs redteam scans list --status COMPLETED --type STATIC
scm airs redteam scans get <scan>
scm airs redteam scans report <scan>
scm airs redteam scans attacks <scan> --severity CRITICAL --all --output json
scm airs redteam scans attacks <scan> --search refund
```

What `attacks` and `report` show depends on the type of the scan:

| Type | `attacks` lists | `report` counts |
|---|---|---|
| `STATIC` | attacks, and `--severity` filters them | attacks, by severity |
| `DYNAMIC` | the goals of the scan, because it has no list of attacks | goals, streams and threats |
| `CUSTOM` | your prompts | prompts and attacks, by prompt set |

For any other type, such as `CLARA`, both stop with an error: `scm` does not know where its results are. `list` and `get` still show the scan.

- `Successful` says whether the target gave in to an attack.
- While a scan runs, `report` is an error, and `attacks` shows what there is so far. If a scan is partly complete, failed or was aborted, read the message on standard error: what you see may not be everything.
- `report --output json` is an object with `scan`, which says what the report is about and its status, and `report`, the report itself.
- `attacks --search <text>` shows only those with this text in a column of the table, so it finds what the target answered only together with `--show-outputs`. `scm` applies it itself, so it reads the list until it has as many as `--limit` says.
- If an answer is too large, use a smaller `--limit` with `attacks`, without `--search`.

:::warning[The texts are attacks]

The prompts are made to cause harm. `scm` makes them harmless for your terminal, but not for another AI application: do not give them to one without care. What the target answered to a custom scan may be private, so it is `[hidden]`. `--show-outputs` shows it.

:::

`scm` also shows `[redacted]` for details of a target or an attack that can have credentials in them.

### Locked reports

The service can lock the results of a scan that is only partly complete, and unlocking them costs a credit. `scm` never does that. The service answers HTTP 403 for a locked report and for a missing permission alike, so `scm` looks at the scan and says when a lock is the likely reason.

### Stop a scan

`scans abort` stops a scan for good. It asks first, and needs `--force` where it cannot ask. A scan that has already ended is refused.

```sh
scm airs redteam scans abort <scan> --dry-run
```

The service answers only that it took the request. Look with `scans get` to see whether the scan has stopped. If an error says that the service may have acted, look there too before you try again.

## Instances and devices

An instance is what a tenant gets when AI Red Teaming is set up for it. Devices, such as firewalls, belong to an instance.

```sh
scm airs redteam instances get <tenant-id>
scm airs redteam instances create --file instance.yaml --dry-run
scm airs redteam instances update <tenant-id> --file changes.yaml --dry-run
scm airs redteam instances delete <tenant-id> --dry-run
scm airs redteam devices create --instance-id <tenant-id> --file devices.yaml
scm airs redteam devices update <serial-number> --instance-id <tenant-id> --file device.yaml
scm airs redteam devices delete <serial-number> --instance-id <tenant-id> --dry-run
```

```yaml title="instance.yaml"
tsg_id: "1000000001" # the registered tenant
tenant_id: harbour-7 # becomes the ID of the instance
app_id: tidewatch
region: north-quay
```

:::warning[Nobody can see what goes with a deletion]

The service has no list of instances and no call that shows a device. So `scm` cannot say what belongs to an instance that you delete, or whether a device is there at all.

:::

- `scm` only touches an instance whose `tsg_id` is that of the registered tenant.
- **`instances update` needs more than your change.** The service takes seven fields that it does not return in the same place, and may forget them if a change leaves them out. So the file has to name each: `extra.deployment_profiles`, `extra.airs_shared_by_tsg`, `extra.airs_unshared_dps`, `iam_controlled`, `platform_region`, `csp_tenant_id` and `tsg_instances`. Give null where the instance has none. Without one of them, the command stops and says which.
- **Deployment profiles come back in another place.** `instances get` shows them as `deployment_profiles`, without their auth codes. If there are any, the file needs them in `extra.deployment_profiles` with all that they have, auth codes included. Otherwise the command stops and names what is missing. Give an empty list there to remove them all. A profile that you leave out of the list is not sent.
- A deployment profile in a file needs `aveTextRecord`, because 0 would be sent without it.
- Put serial numbers in quotes in a file, or YAML drops their leading zeros.
- The devices commands print a report with one row for each device: `serial_number`, `result`, `status` and `detail`. `created`, `updated` or `deleted` means that it is done. `failed` has the reason of the service. `not known` means that the service said nothing clear. The exit code is 0 only if every device is done.
- `update` of a device sends only what is in the file. What the service does with the other fields is not known.
- An auth code of a device in a file needs at least 4 characters.
- Auth codes are `[redacted]`, and so is every part of a deployment profile or a license that `scm` does not know to be harmless.

## Registry credentials

```sh
scm airs redteam registry-credentials create --secret-output registry-token
```

This writes a token for the vendor's container registry to a new file that only you can read, and shows when it expires. Delete the file afterwards. The service does not say whether each call makes a new token, whether an earlier one still works, or which user name belongs to it.

## The agreement

A tenant has to accept an agreement (EULA) to use AI Red Teaming.

```sh
scm airs redteam eula get
scm airs redteam eula content
scm airs redteam eula accept
```

`get` shows whether it is accepted, when and by whom, as far as the service says. `content` prints the text.

:::warning[Accepting is a legal act]

`accept` binds the tenant, and no command takes it back. Only someone who may decide that for the organization should run it. Never let a script or an AI agent do it.

:::

- `accept` always shows the text first, on standard error, and then asks. `--dry-run` only shows it.
- Without a terminal, it needs `--force`, which still shows the text.
- `scm` sends exactly the text that it showed. If the text has changed by the time you answer, nothing is accepted.
- If the agreement is accepted already, nothing is sent and you see its status.
