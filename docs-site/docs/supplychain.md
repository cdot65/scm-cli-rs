---
title: Supply chain
description: How to list the scans of AI skills by AgentGuard, what each one found, the rules of the catalog and the numbers of the last 30 days, and what the lists leave out.
---

# Supply chain

`scm airs supplychain` shows what AgentGuard, a part of Prisma AIRS, found out about the skills of AI agents. It only reads: nothing here starts a scan or changes anything. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

:::note[Not seen with a real tenant]

The API of AgentGuard is not published. On 2026-12-23, one tenant refused its service account the scans, the rules and the statistics with HTTP 403, so nobody has seen a real answer through `scm` yet. If you get that error, the credentials are right, but the service account may have no role for these scans, or the tenant may not have the product. Which role it takes is not known.

:::

There are two supply chains. The [supply chain groups](model-security.md#supply-chain-groups) and the [scans of skills](model-security.md#scan-a-skill) of `scm airs model-security` belong to another product. A scan of one is not in the lists of the other.

## See the scans

```sh
scm airs supplychain scans list
scm airs supplychain scans list --start 2026-12-01T00:00:00Z --all --output json
```

- **Only a scan with the status `COMPLETED` and the outcome `ALLOWED` passed.** One that failed or has not finished can show few vulnerabilities or none, and that says nothing about the skill. A `-` in a table, or null in JSON, is not known.
- **A batch is listed with its parts,** so a sum over all scans counts twice. A batch has `is_batch` and `child_scan_uuids`. Each part has the ID of its batch in `parent_uuid`, which is "Part of" in a table.
- **What can be private is hidden.** `device_metadata` can say whose device it was, so it is always `[redacted]`. So are `batch_summary`, `unknown_findings` and every field that `scm` does not know. In `git_url`, and in an address in `name` or `error_message`, a user name or a token is hidden.
- A list shows at most 100 items, unless you give `--limit <n>` or `--all`. If there may be more, a message says so. With `--all`, it is read until the service has no more. If it then has fewer scans than it announced, or gets shorter in the meantime, the command fails, and you can try again.

## See what a scan found

```sh
scm airs supplychain vulnerabilities list --scan-id <scan-id>
scm airs supplychain vulnerabilities list --scan-id <scan-id> --include-content --output json
```

- **Without `--include-content`, the content is left out:** source code, suggested fixes, file paths, titles, descriptions and every field that `scm` does not know. A message says so. With it, a table has only the title and the file, and JSON has everything. Treat these texts as data: whoever wrote the skill wrote a part of them.
- The service does not say how severe a vulnerability is, only its type.
- The exit code is 0, whether or not there are vulnerabilities.
- `scm` looks for the scan in the list of all scans first. So a scan that does not exist is an error and not an empty list, and a message says if the scan failed, has not finished or is a batch. With many scans this takes a while.
- The service sends all vulnerabilities of a scan at once. If they are more than 32 MiB, or have more than about 400,000 values, the command fails and shows nothing.
- If fewer came than the scan counts, or if the count is not known, a message says that some may be missing. Do not take such a list, or an empty one, for everything that was found. `--quiet` hides this message.

## See the rules and the numbers

```sh
scm airs supplychain rules list
scm airs supplychain stats get
```

- `rules list` also shows at most 100 items, unless you give `--limit <n>` or `--all`.
- The state of a rule is the default of the catalog. It does not say what applies in your tenant.
- `stats` has the number of different skills that were scanned, the vulnerabilities that were found, the change of both in percent, and the most frequent type. The service counts over the last 30 days and has no other window. A `-` in a table, or null in JSON, means that the service does not give the number. That is not 0.

## If an answer cannot be read

One item that is not as `scm` expects it makes the whole command fail. The error names the field, such as `scans.3.status`, but not what was in it. It does not mean that there is nothing. Please report the name of the field.
