---
title: Command grammar
description: The one grammar of every scm command.
---

# Command grammar

:::note[Mostly planned]

Only [`scm iam`](iam.md), [`scm airs workspaces` and `scm airs gateway workspaces`](workspaces.md), [`admin-guardrails`, `ai-providers`, `audit-logs`, `auth-settings`, `configs`, `deployments`, `egress-allowlist`, `guardrail-checks`, `guardrails`, `integrations`, `mcp-integrations`, `mcp-servers`, `organisation`, `plugins`, `providers`, `rate-limits`, `secret-references`, `service-api-keys`, `usage-limits` and `user-api-keys` of `scm airs gateway`](gateway.md), [`scm airs gateway telemetry`](gateway-telemetry.md), [`scm airs gateway inference`](gateway-inference.md), [`profiles`, `topics`, `api-keys`, `applications`, `customer-apps`, `deployment-profiles`, `exception-patterns`, `sessions`, `scan`, `scan-batches`, `scan-results` and `scan-reports` of `scm airs runtime`](runtime.md), [`targets`, `adapters`, `channels`, `prompt-sets`, `prompts`, `properties`, `categories`, `languages`, `scan`, `scans`, `instances`, `devices`, `registry-credentials` and `eula` of `scm airs redteam`](redteam.md), [`groups`, `rule-instances`, `rules`, `supply-chain-groups`, `supply-chain-group-members`, `supply-chain-rule-instances`, `artifacts`, `artifact-overrides`, `artifact-scans`, `artifact-scan-evaluations`, `artifact-scan-violations`, `scans`, `scan-evaluations`, `scan-violations`, `scan-files`, `scan-label-keys`, `scan-label-values`, `models`, `model-versions`, `model-version-files`, `pypi-auth` and `install` of `scm airs model-security`](model-security.md), [`scm airs supplychain`](supplychain.md), [`scm tenant`](tenants.md), [`scm doctor`](doctor.md) and [`scm workflows migrate-to-scm-cli`](migration.md#registered-tenants) work yet. The other commands on this page do not.

:::

Every product follows one grammar, so what you learn in one domain holds in the others:

```text
scm <domain> <area> <resource> <verb> [<item>] [flags]
```

A domain with a single resource has its verbs directly under it, as in `scm tenant list`.

For example, `scm firewalls objects addresses list` names the domain `firewalls`, the area `objects`, the resource `addresses` and the verb `list`.

## The item

The item is the first argument after the verb, given by name or by ID. If a name matches more than one item, the command fails and lists the matches. A resource that always has exactly one item, called a singleton, takes no item. `scm tenant get` and `scm tenant path` use the selected tenant if you name none.

## Verbs

Every resource uses the same verbs: `list`, `get`, `create`, `update`, `replace`, `delete`, `export` and `import`. [Concepts](concepts.md#verbs) says what each group does. Actions such as `scan`, `commit` and `wait` are verbs in the same position.

## Common flags

| Flag | Meaning |
|---|---|
| `--file <path>` | Read the input, such as a definition, from a file, or from standard input with `-` |
| `--name` | Filter a list by exact name; with `create` and `update`, the name that the item gets |
| `--search` | Filter a list by partial match |
| `--limit N` | Return at most N items in total (100 unless given) |
| `--all` | Return everything |
| `--days N` | Look back this many days. Each command takes other numbers and has its own default, and its help says which |
| `--start <time>`, `--end <time>` | Show only what is between these times, where a command offers it. A time needs an offset from UTC, such as `2026-03-01T08:00:00+01:00` |
| `--to-file <path>` | Write to this file instead of standard output. For [private data](runtime.md#content) it has to be a new file |
| `--wait-timeout <seconds>` | Stop if the service has not finished after this time. It goes on by itself |
| `--secret-output <path>` | Write a secret that the service makes and shows only once to this new file; commands that get one require it |
| `--updated-by <who>` | Tell the service who makes the change, where it asks; the client ID of the tenant unless given |
| `--workspace`, `--folder`, `--snippet`, `--device`, `--region` | Choose the scope. `--workspace` takes a [name, a UUID or a slug](#workspaces) |
| `--all-in-tenant` | Look at the whole tenant, not only at what the service account may use |
| `--rulebase pre` or `post` | Choose the rulebase; every command for rules needs it |
| `--validate` | Let the service test what it saves, where it can. The help of the command says what it contacts and sends |
| `--output pretty`, `table` or `json` | Choose the output format |
| `--tenant <name>` | Choose the registered tenant |
| `--quiet` | Print only data and errors |
| `--debug` | Write a [debug trace](#debug-traces) |

## Workspaces

`--workspace` takes the name of a workspace, its UUID or its slug, and `scm` looks up what the service wants. So far only [runtime security](runtime.md#workspaces) and the [telemetry](gateway-telemetry.md) and the [providers](gateway.md#providers) of the AI Gateway have it. Without it, the commands of runtime security act in the default workspace. Those of the AI Gateway need it. If a word fits more than one workspace, the command fails and lists them with their UUIDs. A UUID is always exact.

## Parent items

Some items belong to an item of another resource, as a prompt belongs to a prompt set. Their commands require a flag that is named after it and takes its name or its ID, such as `--group` of [`rule-instances`](model-security.md#change-the-rules-of-a-group). If the service has marked that item as deleted, you can still look at what belongs to it, and a message says so, but nothing can be changed. If the flag ends in `-id`, it takes only an ID, as in `scm airs model-security scan-violations list --scan-id <id>` ([what a scan found](model-security.md#see-what-a-scan-found)). These items have no `export` and no `import`.

## Files

`create`, `replace` and `import` read a definition in YAML or JSON. `export` writes YAML, or JSON with `--output json`.

- `update` keeps every field you do not give. For a few items it also takes `--file`, with only what should change: a list in the file replaces the whole list, and what the file leaves out stays. `replace` removes what the file leaves out.
- `export` creates a file that only you can read. It asks before it replaces an existing one.
- A secret is exported as `[redacted]`. Put in the secret or remove the field before you use the file, or the command refuses it. It also refuses a mask, such as `****`, in place of a secret.
- If the service would lose a secret that a file leaves out, the command refuses the file. Null says that there is no secret.
- Some services give an item a new ID with every change. The ID in a file is then ignored, and `import` finds the item by its name.
- `import` creates the items that are missing and updates the ones that differ. It checks the whole file first, reports each item, and exits 1 if any failed. Some mistakes show only when it is the turn of an item, after others were changed. `--dry-run` finds them first.
- A field that is in an item twice is an error.
- Put a name that looks like a number in quotes, such as `"1.10"`.

## Safety

- Secrets are read from standard input or a file, never from the command line, and never appear in output, traces or errors.
- Deletes and other destructive changes ask first, unless you give `--force`. Only `y` or `yes` goes on. Without a terminal to ask on, they fail. `--dry-run` changes nothing.
- When a command is unsure, it fails instead of guessing.

## Secrets

A command that needs a secret takes it from standard input, from a file, or from a prompt that does not show what you type. `scm airs runtime api-keys create` can also look up the secret that it needs, the auth code of a [deployment profile](runtime.md#api-keys). One line ending at the end is ignored. A secret needs at least 4 characters. The prompt takes one line, so give a key of several lines on standard input or in a file. Ctrl-Z does not work at the prompt; use Ctrl-C to stop.

Some services make a secret themselves and show it only once, such as the client secret of a new service account or the value of an API key. The command that asks for it requires `--secret-output <path>`. It creates that file, which only you can read, and never writes over an existing one. If the secret cannot be written after the service made it, the error says that it is lost. For [`artifact-scans upload-url`](model-security.md#scan-a-skill), the file is JSON, because one answer has several secrets. `import` does not create such items.

A field whose name looks like that of a secret, such as `api_key`, is hidden too, even if `scm` does not know it.

Wherever a known secret would appear in output, you see `[redacted]` instead, also with `--output json` and also when the service sent it in another encoding, such as base64.

## Debug traces

With `--debug`, a command writes a new file and prints its path on standard error:

```text
debug trace: /home/you/.local/state/scm-cli/traces/20261221T101530Z-4242.jsonl
```

Each line is a JSON object. The trace lists the requests the command made, with their method, host, path and status, and the exit code. It never holds a query string, a header or a body. Paths can still name your resources, so look at a trace before you share it.

- Only you can read the file. If it cannot be created, the command does not run.
- The folder is `$XDG_STATE_HOME/scm-cli/traces` if you set that variable. `scm` never deletes traces, so remove old ones yourself.
- `--quiet` hides the path, but the file is still written.

## Output and exit codes

Standard output carries data only. Status and errors go to standard error.

| Exit code | Meaning |
|---|---|
| `0` | Success |
| `1` | Operational error |
| `2` | Usage error |
| `129` | Stopped by SIGHUP, when the terminal closes |
| `130` | Stopped by SIGINT (Ctrl-C) |
| `131` | Stopped by SIGQUIT (Ctrl-\) |
| `143` | Stopped by SIGTERM |
