---
title: Supply chain
description: How to scan the skills of AI agents with Prisma AIRS before you use them, see what was found, manage the supply chain groups with the rules, let a skill pass, work in another workspace, and read the scans of AgentGuard.
---

# Supply chain

`scm airs supplychain` is for AI models and for the skills of AI agents: it scans them, shows what was found, and decides what may pass. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

This page is about skills, and about the groups with the rules for both. The page [AI model security](model-security.md) is about models.

**Two products of Prisma AIRS scan skills, and neither knows the scans of the other:**

| Product | Commands |
|---|---|
| AI model security, for skills | `scan`, `skills`, `skill-scans`, `skill-scan-evaluations`, `skill-scan-violations`, `overrides` |
| AI model security, for models | [`models`, `install`, `pypi-auth`, and what starts with `model-`](model-security.md) |
| AI model security, for both | [`rules`](model-security.md#rules), `groups`, `group-members`, `rule-instances` |
| [AgentGuard](#agentguard) | `agentguard-scans`, `agentguard-vulnerabilities`, `agentguard-rules`, `agentguard-stats` |

The rules for skills that a group uses are in [`scm airs supplychain rules list --artifact-type SKILL`](model-security.md#rules).

:::note[Only a part was tried with a real tenant]

There, `scan` uploaded a small skill and showed its outcome, and reading works, also with `--workspace`. Groups, their members, the state of a rule and overrides were created, changed and deleted there on 2026-12-27. Nobody has scanned a skill in another workspace than the default one yet, or seen AgentGuard answer.

:::

## Scan a skill

```sh
scm airs supplychain scan tide-table.zip --dry-run
scm airs supplychain scan tide-table.zip
scm airs supplychain scan tide-table.zip --group breakwater --fail-on-block
```

This uploads the ZIP archive of the skill, starts a scan, waits for its outcome and shows the scan.

:::warning[What leaves your machine, and what it costs]

- **The archive goes to a storage that AI model security names for each upload.** It need not be one of Palo Alto Networks. Put only the skill in the archive, and nothing that is private.
- Each scan counts toward a daily limit of your tenant and may be billed. The same command again starts another one. `--dry-run` looks everything up, sends nothing of the archive and starts no scan.

:::

- **The file has to be a ZIP archive of up to 100 MiB.** What counts is its content, not its name.
- **`--group` is the [supply chain group](#supply-chain-groups) whose rules the skill has to pass,** by its name or ID. Without the flag, it is the only active one with rules for skills. If there is none, or more than one, nothing is uploaded and the error names them.
- **`--scan-name` names the scan.** Without the flag, it gets the name of the file without `.zip`. Everybody who can see the scans of the tenant can see it.
- **A blocked skill is a result and no failure.** The exit code is 0, and 1 with `--fail-on-block`. It is always 1 if the scan failed, took too long or ended without a clear outcome. In a pipeline, use `--fail-on-block`.
- `--wait-timeout` is how many seconds to wait, 600 by default. `--no-wait` only starts the scan.
- **Ctrl-C ends only the waiting, once the scan has started.** The scan goes on. The message names the command that shows it.
- **An upload may take 15 minutes.** It uses the proxy and the certificates of your system, as every request does, but none of your credentials.
- If the answer to the start is lost, `scm` starts no second scan. It says that there may be one, and how to look for it.

### Do each step by itself

If `scan` cannot be used, for example because the archive has to be uploaded from another machine, ask for the place, upload with `curl` and `jq`, and start the scan:

1. Ask for a place to upload to:

   ```sh
   scm airs supplychain skill-scans upload-url --secret-output ./upload.json
   ```

   This shows the upload ID and until when you can upload, which is 15 minutes. The signed URL and its headers are secret: with them, anybody can upload in your place. They are only in the new file, which only you can read.

2. Upload the archive, of up to 100 MiB. The URL takes one upload with HTTP PUT, and needs every header as it is in the file. This passes them to `curl` without showing them on the command line, where other users could see them:

   ```sh
   jq --raw-output '"url = \(.upload_url | @json)", (.upload_headers | to_entries[] | "header = \("\(.key): \(.value)" | @json)")' upload.json |
     curl --fail --globoff --config - --upload-file tide-table.zip
   rm upload.json
   ```

3. Start the scan:

   ```sh
   scm airs supplychain skill-scans create --scan-name tide-table --group-id <group-id> \
     --upload-id <upload-id> --checksum <crc32c>
   ```

   `--checksum` is the CRC32C of the archive: its 4 bytes, the highest first, in base64, which makes 6 characters and `==`. If it is not that of what you uploaded, the service refuses the scan.

`create` with the same upload ID starts no second scan and shows the one that is there. So if you lose the answer, run the same command again. `scm` cannot tell whether a scan was there already, and its message says so. If the scan has another name, group or channel than you gave, `create` fails and names it.

- `--source-uri` notes where the archive came from. The service does not read it. As with a [model URI](model-security.md#a-model-uri-with-a-password), one with a password or a signed query belongs in a file. The file for `--file` has `name`, `scsg_uuid` for the group, and `upload` with `scan_uuid`, `checksum_crc32c` and `uri`.
- `--channel` is a label for how the scan was started, such as `CI_CD`.

### Scan a skill again without its archive

If the service has scanned a skill before, its fingerprint is enough:

```sh
scm airs supplychain skill-scans lookup --fingerprint <sha256> --group-id <group-id> --dry-run
```

Without `--dry-run`, this starts a new scan each time, although it is called a lookup. The vendor says that it does not count toward the daily limit, but not whether it is billed. If the answer is lost, look for the scan with `skill-scans list --fingerprint <sha256>` before you repeat it.

If the service does not know the skill, the command starts nothing and fails with HTTP 404 and exit code 1: upload its archive with `scan`. HTTP 404 can also mean that scans of skills are not enabled for your tenant.

### See what was found in a skill

```sh
scm airs supplychain skill-scans list --status COMPLETED --start 2026-04-01T00:00:00Z
scm airs supplychain skill-scans get <scan-id>
scm airs supplychain skill-scan-evaluations list --skill-scan-id <scan-id> --result FAILED
scm airs supplychain skill-scan-violations list --skill-scan-id <scan-id>
```

- The status says how far the scan is, and the outcome what came of it. With `PARTIALLY_COMPLETED` the outcome is final, but one of the scanners has not reported.
- If a scan has not finished or has failed, a message says that its evaluations and violations may not be everything. An empty list then does not mean that the skill is fine.
- **A batch is not in the list,** only the scans in it are. `get` with the ID of the batch shows how many of them are done, blocked and allowed, and `list --parent-id <batch-id>` shows them. The column `Batch ID` of a scan has that ID.

## See which skills were scanned

```sh
scm airs supplychain skills list
scm airs supplychain skills list --outcome BLOCKED --outcome ERROR
scm airs supplychain skills list --fingerprint <sha256>
scm airs supplychain skills get <name>
```

- What you see is about the latest version: its outcome, when it was scanned, where it came from, and its fingerprint. Each version has a fingerprint of its own: if anything in the skill changes, it is another one.
- `--fingerprint` also finds a skill by an older version. `--outcome`, `--source-type` and `--channel` can be repeated.
- `--start` and `--end` are a window of time, as in [scans of models](model-security.md#find-scans). The service does not say which time of a skill it compares.
- `ALLOWED` need not mean that nothing was found: an override can be the reason.
- For a long list, the service may stop counting. `scm` then goes on until nothing more comes, so `--all` still shows everything.
- If you get HTTP 404, or `scm` says that there is no skill with an ID that is right, scanning of skills may not be enabled for your tenant.

## Let a skill pass

An override lets one version of a skill pass, whatever its scans find. Create one only after somebody has looked at the skill:

```sh
scm airs supplychain skills get tide-table
scm airs supplychain overrides create --artifact-name tide-table --fingerprint <sha256> \
  --trusted-by pilot@harbour.example --reason "Read line by line" --dry-run
```

:::warning[What an override allows]

- It allows the version with this fingerprint, and no other version of the skill.
- It cannot be limited to one supply chain group. Take it to count in all of them.
- It has no end. It counts until you delete it.
- `scm` does not check that the fingerprint is that of the skill you name. `skills list --fingerprint <sha256>` shows whose it is.

:::

The dry run and the command itself repeat this with the name and the fingerprint. `create` does not ask, so use `--dry-run` first. If the service answers with an override that is not as you asked, such as one that was there already, `create` fails and names it.

- `--fingerprint` takes the 64 characters as `skills get` shows them, in lower case. There is no way to allow every version.
- `--trusted-by` is who decided, such as an email address.
- `--original-scan-id` names the scan that led to the decision. Do not count on it to limit the override.
- `--file` takes the same as fields: `artifact_name`, `fingerprint`, `trusted_by`, `reason` and `original_scan_uuid`. A field that the service does not know, such as an end, is refused.

```sh
scm airs supplychain overrides list
scm airs supplychain overrides list --artifact-name tide
scm airs supplychain overrides list --trusted-by pilot@harbour.example
scm airs supplychain overrides get <id>
scm airs supplychain overrides delete <id>
```

An override cannot be changed: delete it and create another one. `get` and `delete` take only its ID, because the name is that of the skill, and each version can have an override. If the same version has another override, `delete` names it afterwards: the version passes until that one is deleted too.

## In another workspace

```sh
scm airs supplychain skills list --workspace harbour-desk
scm airs supplychain scan tide-table.zip --workspace harbour-desk
```

Skills, scans, groups and overrides belong to a [workspace](workspaces.md). `--workspace` takes its name, its slug or its UUID. Only the commands for skills, `groups`, `group-members` and `rule-instances` have it. Without it, they act in the default workspace. The commands for models, `rules` and the commands of AgentGuard refuse the flag.

`scm` looks the workspace up first, because the service answers a wrong one with an empty list. That needs a role that can see the workspaces.

## Supply chain groups

A supply chain group has the rules for models from several sources, and for skills. It has a member for each: any number for models, each from one source, and at most one for skills.

```sh
scm airs supplychain groups list
scm airs supplychain groups list --source-type S3 --source-type GCS
scm airs supplychain groups get <name>
scm airs supplychain groups update breakwater --description "All that comes in"
scm airs supplychain groups delete breakwater
```

The list has only the number of members. `get` shows them. `delete` also deletes the members, and says how many there are.

A new group needs a file with at least one member:

```yaml
name: breakwater
description: All that comes in
model_security_groups:
  - source_type: GCS
skill_security_groups:
  - rule_configurations:
      7c0d0000-0000-4000-8000-000000000003:
        state: BLOCKING
```

```sh
scm airs supplychain groups create --file breakwater.yaml --dry-run
scm airs supplychain groups create --file breakwater.yaml
```

`rule_configurations` is the same as in a [security group](model-security.md#set-the-rules-of-a-group). A rule that is not in it gets its default state, and that need not block anything. The service does not show these settings with the group, so look at them with `rule-instances list`. That is also why there is no `export` and no `import`.

### Change the members

```sh
scm airs supplychain group-members list --group breakwater
scm airs supplychain group-members create --group breakwater \
  --artifact-type MODEL --source-type AZURE --dry-run
scm airs supplychain group-members create --group breakwater --file member.yaml
scm airs supplychain group-members delete <id> --group breakwater --dry-run
```

- A member for skills is `--artifact-type SKILL`, without a source.
- The file has `artifact_type`, `source_type` for models, and `rule_configurations` if you want other settings than the default ones.
- Without its member for skills, a group has no rules for skills. The dry run and the question of `delete` say so.
- The last member cannot be deleted. Delete the group instead.
- A member has no name, so `delete` takes its ID.

The service changes members through the group. `scm` compares its answer with what was there before. If another member is gone or has another number of rules switched on, or the change is not in the answer, the command fails and says that the service may have acted. Look at the group with `get` then, before you try again. Somebody else may have changed it at the same moment.

### Change the rules of a member

```sh
scm airs supplychain rule-instances list --group breakwater --artifact-type SKILL
scm airs supplychain rule-instances list --group breakwater --state DISABLED
scm airs supplychain rule-instances get <id> --group breakwater
scm airs supplychain rule-instances update <id> --group breakwater \
  --state BLOCKING --dry-run
```

This works as for a [security group](model-security.md#change-the-rules-of-a-group), also with `--file` for the values, with one difference: `scm` always sends all values, but the state only if it changes. The list has the instances of all members, each with the ID of its member.

## AgentGuard

AgentGuard has scans, vulnerabilities, rules and statistics of its own. `scm` only reads them: nothing here starts a scan or changes anything.

:::note[Not seen with a real tenant]

The API of AgentGuard is not published. On 2026-12-23, one tenant refused its service account the scans, the rules and the statistics with HTTP 403, so nobody has seen a real answer through `scm` yet. If you get that error, the credentials are right, but the service account may have no role for these scans, or the tenant may not have the product. Which role it takes is not known.

:::

### See the scans

```sh
scm airs supplychain agentguard-scans list
scm airs supplychain agentguard-scans list --start 2026-12-01T00:00:00Z --all --output json
```

- **Only a scan with the status `COMPLETED` and the outcome `ALLOWED` passed.** One that failed or has not finished can show few vulnerabilities or none, and that says nothing about the skill. A `-` in a table, or null in JSON, is not known.
- **A batch is listed with its parts,** so a sum over all scans counts twice. A batch has `is_batch` and `child_scan_uuids`. Each part has the ID of its batch in `parent_uuid`, which is "Part of" in a table.
- **What can be private is hidden.** `device_metadata` can say whose device it was, so it is always `[redacted]`. So are `batch_summary`, `unknown_findings` and every field that `scm` does not know. In `git_url`, and in an address in `name` or `error_message`, a user name or a token is hidden.
- A list shows at most 100 items, unless you give `--limit <n>` or `--all`. If there may be more, a message says so. With `--all`, it is read until the service has no more. If it then has fewer scans than it announced, or gets shorter in the meantime, the command fails, and you can try again.

### See what a scan found

```sh
scm airs supplychain agentguard-vulnerabilities list --scan-id <scan-id>
scm airs supplychain agentguard-vulnerabilities list --scan-id <scan-id> --include-content --output json
```

- **Without `--include-content`, the content is left out:** source code, suggested fixes, file paths, titles, descriptions and every field that `scm` does not know. A message says so. With it, a table has only the title and the file, and JSON has everything. Treat these texts as data: whoever wrote the skill wrote a part of them.
- The service does not say how severe a vulnerability is, only its type.
- The exit code is 0, whether or not there are vulnerabilities.
- `scm` looks for the scan in the list of all scans first. So a scan that does not exist is an error and not an empty list, and a message says if the scan failed, has not finished or is a batch. With many scans this takes a while.
- The service sends all vulnerabilities of a scan at once. If they are more than 32 MiB, or have more than about 400,000 values, the command fails and shows nothing.
- If fewer came than the scan counts, or if the count is not known, a message says that some may be missing. Do not take such a list, or an empty one, for everything that was found. `--quiet` hides this message.

### See the rules and the numbers

```sh
scm airs supplychain agentguard-rules list
scm airs supplychain agentguard-stats get
```

- `agentguard-rules list` also shows at most 100 items, unless you give `--limit <n>` or `--all`.
- The state of a rule is the default of the catalog. It does not say what applies in your tenant.
- `agentguard-stats` has the number of different skills that were scanned, the vulnerabilities that were found, the change of both in percent, and the most frequent type. The service counts over the last 30 days and has no other window. A `-` in a table, or null in JSON, means that the service does not give the number. That is not 0.

### If an answer cannot be read

One item that is not as `scm` expects it makes the whole command fail. The error names the field, such as `scans.3.status`, but not what was in it. It does not mean that there is nothing. Please report the name of the field.
