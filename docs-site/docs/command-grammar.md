---
title: Command grammar
description: The one grammar of every scm command.
---

# Command grammar

:::note[What works today]

[`scm iam`](iam.md), [`scm tenant`](tenants.md), [`scm doctor`](doctor.md), [`scm workflows migrate-to-scm-cli`](migration.md#registered-tenants), [`scm workflows workspace-bootstrap`](workspaces.md#set-one-up-in-one-go), [`scm workflows gateway-provider-onboard`](gateway.md#onboard-an-ai-provider-in-one-go), [`scm workflows deploy`](deploy.md) and every area of `scm airs` work: [`workspaces`](workspaces.md), [`gateway`](gateway.md), [`runtime`](runtime.md), [`redteam`](redteam.md), [`model-security`](model-security.md) and [`supplychain`](supplychain.md). In `scm firewalls` and `scm sase`, only [`objects addresses`, `objects address-groups`, `objects applications`, `objects application-filters`, `objects application-groups`, `objects dynamic-user-groups`, `objects external-dynamic-lists`, `objects hip-objects`, `objects hip-profiles`, `objects http-profiles`, `objects log-forwarding-profiles`, `objects quarantined-devices`, `objects service-groups`, `objects regions`, `objects schedules`, `objects services`, `objects syslog-profiles`, `objects tags`, `identity auth-profiles`, `identity kerberos-profiles`, `identity ldap-profiles`, `identity radius-profiles`, `identity saml-profiles`, `identity tacacs-profiles`, `setup folders`, `setup snippets`, `setup labels`, `setup variables`, `commit` and `jobs`](shared-configuration.md) and [`security anti-spyware`, `security decryption-profiles`, `security dns-security`, `security file-blocking`, `security url-access`, `security url-categories`, `security vulnerability-protection`, `security wildfire-antivirus`](security.md), [`security rules`, `security decryption-rules`, `security app-override-rules`, `security auth-rules`](security-rules.md), [`network qos-rules`](security-rules.md#qos-nat-and-pbf-rules) and [`network ike-crypto-profiles`, `network ike-gateways`, `network ipsec-crypto-profiles`, `network ipsec-tunnels`, `network qos-profiles`, `network zones`](network.md) work, and in `scm firewalls` also [`network nat-rules`, `network pbf-rules`](security-rules.md#qos-nat-and-pbf-rules), [`network bgp-auth-profiles`, `network ospf-auth-profiles`](network.md#bgp-and-ospf-authentication-profiles), [`network zone-protection-profiles`, `network layer2-subinterfaces`, `network layer3-subinterfaces`, `network loopback-interfaces`, `network tunnel-interfaces`, `network vlan-interfaces`, `network ethernet-interfaces`, `network aggregate-interfaces`, `network dhcp-interfaces`](network.md#zones-and-interfaces), [the routing part of `network`](network.md#routing-of-firewalls), and [`network interface-management-profiles`, `network dns-proxies`](network.md#interface-management-profiles-and-dns-proxies) with `list`, `get` and `delete`, [`operations`](firewall-operations.md) and, only to look at, [`setup devices`](shared-configuration.md#devices). In `scm sase`, [`insights`](insights.md), [`adem`](insights.md#digital-experience), [`deployment`](prisma-access.md), [`mobile-agent`](mobile-agent.md) and a part of [`ztna`](ztna.md) work too. The other domains on this page are planned. `--help` marks them as not available yet.

:::

Every product follows one grammar, so what you learn in one domain holds in the others:

```text
scm <domain> <area> <resource> <verb> [<item>] [flags]
```

A domain with a single resource has its verbs directly under it, as in `scm tenant list`.

For example, `scm firewalls objects tags list` names the domain `firewalls`, the area `objects`, the resource `tags` and the verb `list`.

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
| `--retarget` | Let `import` put every item into the `--folder`, `--snippet` or `--device` given, [whatever the file says](shared-configuration.md#import-into-another-folder) |
| `--all-in-tenant` | Look at the whole tenant, not only at what the service account may use |
| `--rulebase pre` or `post` | Choose the [rulebase](security-rules.md#say-which-rulebase); every command for rules that have one needs it |
| `--validate` | Let the service test what it saves, where it can. The help of the command says what it contacts and sends |
| `--output pretty`, `table` or `json` | Choose the output format |
| `--tenant <name>` | Choose the registered tenant |
| `--quiet` | Print only data and errors |
| `--debug` | Write a [debug trace](#debug-traces) |

## Workspaces

`--workspace` takes the name of a workspace, its UUID or its slug, and `scm` looks up what the service wants. [Runtime security](runtime.md#workspaces) has it, and so does [what belongs to a workspace](gateway.md#what-is-the-same-everywhere) in the AI Gateway and [what is about skills](supplychain.md#in-another-workspace) in AI model security. Without it, the commands of runtime security and those about skills act in the default workspace. Those of the AI Gateway need it. If a word fits more than one workspace, the command fails and lists them with their UUIDs. A UUID is always exact.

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
- Deletes, [pushes](shared-configuration.md#push-the-changes) and other destructive changes ask first, unless you give `--force`. Only `y` or `yes` goes on. Without a terminal to ask on, they fail. `--dry-run` changes nothing.
- When a command is unsure, it fails instead of guessing.

## Secrets

A command that needs a secret takes it from standard input, from a file, or from a prompt that does not show what you type. `scm airs runtime api-keys create` can also look up the secret that it needs, the auth code of a [deployment profile](runtime.md#api-keys). One line ending at the end is ignored. A secret needs at least 4 characters. The prompt takes one line, so give a key of several lines on standard input or in a file. Ctrl-Z does not work at the prompt; use Ctrl-C to stop.

Some services make a secret themselves and show it only once, such as the client secret of a new service account or the value of an API key. The command that asks for it requires `--secret-output <path>`. It creates that file, which only you can read, and never writes over an existing one. If the secret cannot be written after the service made it, the error says that it is lost. For [`skill-scans upload-url`](supplychain.md#do-each-step-by-itself), the file is JSON, because one answer has several secrets. `import` does not create such items.

A field whose name looks like that of a secret, such as `api_key`, is hidden too, even if `scm` does not know it.

Wherever a known secret would appear in output, you see `[redacted]` instead, also with `--output json` and also when the service sent it in another encoding, such as base64.

## Debug traces

With `--debug`, a command writes a new file and prints its path on standard error:

```text
debug trace: /home/you/.local/state/scm-cli/traces/20261221T101530Z-4242.jsonl
```

Each line is a JSON object. The trace lists the requests the command made, with their method, host, path and status, and the exit code. The upload of [`airs supplychain scan`](supplychain.md#scan-a-skill) is there only with its size and its status, because its address is secret. The trace never holds a query string, a header or a body. Paths can still name your resources, so look at a trace before you share it.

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
