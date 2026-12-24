---
title: Shared configuration
description: How to look at the configuration that firewalls and Prisma Access share, in scm firewalls and scm sase.
---

# Shared configuration

Firewalls and Prisma Access share configuration, such as the objects that rules use. You reach it through `scm firewalls` and through `scm sase`: it is the same command, and the folder that you name decides what it touches, not the domain. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. `--help` shows how to type each command in both domains. The command reference has every flag of [`objects`](commands/shared-objects.md), once for both.

:::note[What works today]

| Resource | What it is | Commands |
|---|---|---|
| `objects tags` | Tags, which mark other objects and rules | `list`, `get` |

So `scm` can only look at tags. Everything else in these two domains is planned. Nothing here was tried with a real tenant.

:::

## Look at tags

```sh
scm firewalls objects tags list --folder Texas
scm sase objects tags list --folder Texas       # the same
scm firewalls objects tags get web --folder Texas
scm firewalls objects tags get 00000000-0000-4000-8000-000000000001
```

- **Say where to look,** with `--folder`, `--snippet` or `--device`. `scm` never assumes a folder. Only `get` with an ID needs none.
- `list` shows the tags that the service sends for that folder, snippet or device, and where each one says that it lives.
- `get` finds a name only where it lives. If the service also sends a tag of that name that lives somewhere else, the error says that there is one in another container, which is a folder, snippet or device. Otherwise it says that there is no such tag, although another folder may have one. If two tags there have the same name, the error lists both with their IDs.
- A tag is shown as the service sends it, also with a colour that the vendor's list does not have. `--output json` has every field, also those that `scm` does not know.

## If a list fails

A list is whole, or the command fails with exit code 1. It fails if the service does not say how many items there are, or sends fewer or more than it says. If only `--limit` ended the list, a message says so, and `--all` shows the rest.

There is one gap: if the service sends only the items, without a number beside them, `scm` takes them for all there are.
