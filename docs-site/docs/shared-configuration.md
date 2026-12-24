---
title: Shared configuration
description: How to look at and change the configuration that firewalls and Prisma Access share, in scm firewalls and scm sase.
---

# Shared configuration

Firewalls and Prisma Access share configuration, such as the objects that rules use. You reach it through `scm firewalls` and through `scm sase`: it is the same command, and the folder that you name decides what it touches, not the domain. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. `--help` shows how to type each command in both domains. The command reference has every flag of [`objects`](commands/shared-objects.md), once for both.

:::note[What works today]

| Resource | What it is | Commands |
|---|---|---|
| `objects addresses` | Addresses, which rules and address groups use | `list`, `get`, `create`, `update`, `replace`, `delete` |
| `objects tags` | Tags, which mark other objects and rules | the same |

Everything else in these two domains is planned, also `export` and `import` for these two. Nothing here was tried with a real tenant.

:::

:::warning[A change is not live yet]

What you change here does nothing on a firewall or in Prisma Access before it is pushed. `scm` cannot do that yet: push it in the web interface of Strata Cloud Manager. Each change says so.

:::

## Look at addresses and tags

```sh
scm firewalls objects addresses list --folder Texas
scm sase objects addresses list --folder Texas       # the same
scm firewalls objects tags get web --folder Texas
scm firewalls objects tags get 00000000-0000-4000-8000-000000000001
```

- **Say where to look,** with `--folder`, `--snippet` or `--device`. `scm` never assumes a folder. A command on one item needs none if you give its ID.
- `list` shows what the service sends for that folder, snippet or device, and where each item says that it lives.
- A name is found only where the item lives. If the service also sends one of that name that lives somewhere else, the error says where. Otherwise it says that there is none, although another folder may have one. If two items there have the same name, the error lists both with their IDs.
- An item is shown as the service sends it. `--output json` has every field, also those that `scm` does not know.

## Change them

```sh
scm firewalls objects tags create --name web --color Green --folder Texas
scm firewalls objects addresses create --name www --fqdn www.example.com --tag web --tag prod --folder Texas
scm firewalls objects addresses update www --ip-netmask 192.0.2.10 --folder Texas --dry-run
scm firewalls objects addresses replace www --file www.yaml --folder Texas
scm firewalls objects addresses delete www --folder Texas
```

- **Folders below inherit an item,** so a change reaches them too. With a name, only an item that lives in the folder that you name is changed. With an ID alone, it is changed where it lives, and the message says where that is.
- **An address has exactly one of** `--ip-netmask`, `--ip-range`, `--ip-wildcard` and `--fqdn`. If you give another one to `update`, it takes the place of the old one.
- **`update` keeps the rest.** It reads the item and sends it back with your changes, also the fields that `scm` does not know. The last change wins: `scm` cannot notice that somebody else changed the item in the meantime.
- **`replace` sends only what the file has.** Nobody has seen yet whether the service then forgets the other fields.
- **`--tag` gives the whole list,** once for each tag. A comma in it is an error, and so is an empty name.
- **`--color` takes the names that `--help` lists.** In a file you can write another one.
- `--dry-run` shows what would change, and `delete` asks first unless you give `--force`.

**What `scm` does not change:** an item that names no folder, snippet or device. It is taken for one that the service made itself. `list` and `get` show it, and every change is refused with that reason.

## If a list fails

A list is whole, or the command fails with exit code 1. It fails if the service does not say how many items there are, or sends fewer or more than it says. If only `--limit` ended the list, a message says so, and `--all` shows the rest.

There is one gap: if the service sends only the items, without a number beside them, `scm` takes them for all there are.
