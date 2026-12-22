---
title: Moving to scm
description: What will change for users of prisma-airs-cli and pan-scm-cli.
---

# Moving to scm

:::note[Nothing to move to yet]

This page is a stub. Of the new commands below, only `scm tenant` works ([command reference](commands/index.md)), so keep using your current CLI. The full guide is written as the commands arrive.

:::

No old wording keeps working silently. The prisma-airs-cli wordings in the table below stop with exit code 2 and an error that names the new form, even before the new command works. `pan-scm-cli` wordings such as `scm show …` stop the same way. Both errors link to this page.

The table shows the new forms as `scm` commands. Started under the name `airs`, which [no package installs yet](concepts.md#the-airs-shortcut), the program names the ones it reaches that way instead, such as `airs dlp`.

## From prisma-airs-cli

| prisma-airs-cli | scm (planned, except `scm tenant`) |
|---|---|
| `scm strata objects addresses list` | `scm firewalls objects addresses list` or `scm sase objects addresses list` |
| `scm strata network zones list` | `scm firewalls network zones list` |
| `scm strata deployment remote-networks list` | `scm sase deployment remote-networks list` |
| `scm strata incidents …` | `scm incidents …` |
| `scm strata operations commit` | `scm firewalls commit` or `scm sase commit` |
| `airs runtime dlp …` | `scm dlp …` |
| `airs scopes …` | `scm iam scopes …` |
| `airs browser …`, `airs tenancy …`, `airs subscription …` | `scm browser …`, `scm tenancy …`, `scm subscription …` |
| `airs tenant create`, `airs tenant delete` | `scm tenant add`, `scm tenant remove` |
| `airs tenant read` | `scm tenant get` |
| `airs tenant set`, `airs tenant unset` | `scm tenant update` |
| `airs workflows strata-deploy` | `scm workflows deploy` |

AIRS commands that name an item, update something or use files change to the [common grammar](command-grammar.md).

### Registered tenants

scm keeps [registered tenants](tenants.md) in `~/.config/scm-cli` and does not read `~/.config/airs-cli`. For now, register each tenant with `scm tenant add`. A planned workflow, `scm workflows migrate-to-scm-cli`, will copy them once.

### Both CLIs on one machine

prisma-airs-cli also installs a command named `scm`. Until its version 10.0 removes that command, only one of the two packages can be installed at a time.

### How long prisma-airs-cli stays

It keeps shipping. After scm-cli 1.0 it is maintained for a couple of major releases, so you can move at your own pace.

## From pan-scm-cli

The Python `pan-scm-cli` puts the verb first (`scm show …`, `scm set …`). In scm the verb comes after the resource, as described in [Command grammar](command-grammar.md).

`pan-scm-cli` is retired when scm-cli 1.0 ships. Its Best Practice Assessment commands are not carried over.
