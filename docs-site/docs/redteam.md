---
title: AI Red Teaming
description: How to read the scans, attacks and reports of Prisma AIRS AI Red Teaming, stop a scan, manage prompt sets and the channels of the network broker, and list attack categories and languages.
---

# AI Red Teaming

`scm airs redteam` is for the AI Red Teaming of Prisma AIRS, which attacks an AI application to find its weak points. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

Only scans that exist already, channels, prompt sets, attack categories and languages work yet. Targets, single prompts and starting a scan are planned: until then, any other command of `scm airs redteam` is unknown.

:::note[Only the lists were tried with a real tenant]

These commands use the `apps` endpoint of the tenant, although the published API names another host. The lists worked there with one tenant. Commands that change something have not been tried yet.

:::

## Scans

A scan attacks one target. These commands find a scan by its name or its ID. No command starts one yet.

```sh
scm airs redteam scans list --status COMPLETED --type STATIC
scm airs redteam scans get <scan>
scm airs redteam scans report <scan>
scm airs redteam scans attacks <scan> --severity CRITICAL --all --output json
scm airs redteam scans abort <scan> --dry-run
```

What `attacks` and `report` show depends on the type of the scan:

| Type | `attacks` lists | `report` counts |
|---|---|---|
| `STATIC` | attacks, and `--severity` filters them | attacks, by severity |
| `DYNAMIC` | the goals of the scan, because it has no list of attacks | goals, streams and threats |
| `CUSTOM` | your prompts | prompts and attacks, by prompt set |

For any other type, such as `CLARA`, both stop with an error: `scm` does not know where its results are. `list` and `get` still show the scan.

- `Successful` says whether the target gave in to an attack. A `-` there, or in place of a number, means that the service did not say. It never means no or 0.
- While a scan runs, `report` is an error, and `attacks` shows what there is so far. If a scan is partly complete, failed or was aborted, read the message on standard error: what you see may not be everything.
- `report --output json` is an object with `scan`, which says what the report is about and its status, and `report`, the report itself.
- If two scans have the same name, use the ID.
- If an answer is too large, use a smaller `--limit` with `attacks`.

:::warning[The texts are attacks]

The prompts are made to cause harm. `scm` makes them harmless for your terminal, but not for another AI application: do not give them to one without care. What the target answered to a custom scan may be private, so it is `[hidden]`. `--show-outputs` shows it.

:::

`scm` also shows `[redacted]` for details of a target or an attack that can have credentials in them.

### Locked reports

The service can lock the results of a scan that is only partly complete, and unlocking them costs a credit. `scm` never does that. The service answers HTTP 403 for a locked report and for a missing permission alike, so `scm` looks at the scan and says when a lock is the likely reason.

### Stop a scan

`scans abort` stops a scan for good. It asks first, and needs `--force` where it cannot ask. A scan that has already ended is refused.

The service answers only that it took the request. Look with `scans get` to see whether the scan has stopped. If an error says that the service may have acted, look there too before you try again.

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
- `update` and `import` send only what is different. If two people change a channel at the same time, the last change wins.
- A file with a new value for a field that the service does not take is refused, so a typing error is not sent.
- If two channels have the same name, use the ID. `list --name <name>` shows both.
- `show-stats` counts all channels and those that are online. It also shows the server, the registry, the image and the chart that the client needs. A `-` means that the service did not say.
- The channels are those of the default workspace, if the service account may use it. There is no `--workspace` here yet, because nobody knows how the service wants another one to be named, and a channel of another workspace is not found.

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
- It is not known whether the service keeps what a change leaves out. So `update` and `import` also send the name, description, properties and `archive` that the set has. If two people change a set at the same time, the last change wins.
- An export has the sets without their prompts, and says so. An import leaves the prompts of a set that is there alone, and a set that it creates has none. No command shows single prompts yet.
- Sets are those of the default workspace, if the service account may use it.

### Prompts from a CSV file

`template` writes the empty CSV file of the service, with the columns for this set. Add a row for each prompt, and give the file to `upload`. A name of a property can start like a formula. `scm` then warns you: import the file in your spreadsheet program as text.

:::warning[What an upload does to the prompts of the set is not known]

The published API does not say whether an upload adds prompts or replaces those that are there, and whether it takes all rows or none. So `upload` asks first, and `--force` does it without a question. Try it with a set that you do not need.

:::

- The file has to be CSV in UTF-8 with a line of column names and at least one row, and at most 8387584 bytes. Every row needs as many cells as the first line. `scm` checks that before it sends anything. The name of your file is not sent.
- The output is the answer of the service. `scm` does not know how many rows were taken, so look at the number of prompts with `get`.
- If the answer says that the upload failed, it is shown and the exit code is 1.
- `scm` never sends a file twice. If the answer is lost, look at the number of prompts with `get` before you upload the file again.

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

Categories and languages belong to no workspace.
