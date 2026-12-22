---
title: Command grammar
description: The one grammar planned for every scm command.
---

# Command grammar

:::note[Planned]

None of the commands on this page work yet.

:::

Every product follows one grammar, so what you learn in one domain holds in the others:

```text
scm <domain> <area> <resource> <verb> [<item>] [flags]
```

For example, `scm firewalls objects addresses list` names the domain `firewalls`, the area `objects`, the resource `addresses` and the verb `list`.

## The item

The item is the first argument after the verb, given by name or by ID. If a name matches more than one item, the command fails and lists the matches. A resource that always has exactly one item, called a singleton, takes no item.

## Verbs

Every resource uses the same verbs: `list`, `get`, `create`, `update`, `replace`, `delete`, `export` and `import`. [Concepts](concepts.md#verbs) says what each group does. Actions such as `scan`, `commit` and `wait` are verbs in the same position.

## Common flags

| Flag | Meaning |
|---|---|
| `--file <path>` | Read the input definition from a file, or from standard input with `-` |
| `--name` | Filter a list by exact name |
| `--search` | Filter a list by partial match |
| `--limit N` | Return at most N items in total (100 unless given) |
| `--all` | Return everything |
| `--workspace`, `--folder`, `--snippet`, `--device`, `--region` | Choose the scope |
| `--output pretty`, `table` or `json` | Choose the output format |
| `--tenant <name>` | Choose the registered tenant |
| `--quiet`, `--debug` | Say less, or trace what happens |

## Safety

- Secrets are read from standard input or a file, never from the command line, and never appear in output, traces or errors.
- Deletes and other destructive changes ask first, unless you give `--force`. `--dry-run` changes nothing.
- When a command is unsure, it fails instead of guessing.

## Output and exit codes

Standard output carries data only. Status and errors go to standard error.

| Exit code | Meaning |
|---|---|
| `0` | Success |
| `1` | Operational error |
| `2` | Usage error |
| `130` | Stopped by SIGINT (Ctrl-C) |
| `143` | Stopped by SIGTERM |
