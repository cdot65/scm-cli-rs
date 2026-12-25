---
title: Shared configuration
description: How to look at and change the configuration that firewalls and Prisma Access share, in scm firewalls and scm sase.
---

# Shared configuration

Firewalls and Prisma Access share configuration, such as the objects that rules use. You reach it through `scm firewalls` and through `scm sase`: it is the same command, and the folder that you name decides what it touches, not the domain. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. `--help` shows how to type each command in both domains. The command reference has every flag of [`objects`](commands/shared-objects.md), once for both.

:::note[What works today]

| Resource | What it is | Commands |
|---|---|---|
| `objects addresses` | Addresses for rules and address groups | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `objects tags` | Tags for other objects and rules | the same |

Everything else in these two domains is planned. Reading was tried with a real tenant. No change was, so look at the result.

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
- `list` shows everything that the folder has, also what it inherits, and where each item is from. If an item names a snippet and a folder, it lives in the snippet, and the folder uses that snippet.
- A name is found only where the item lives. If the service also sends one of that name that lives somewhere else, the error says where. Otherwise it says that there is none, although another folder may have one. Check the name of the folder too: the service may give the same answer for a folder that does not exist. If two items there have the same name, the error lists both with their IDs.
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

**What `scm` does not change:** an item that has no ID, or names no folder, snippet or device. It is taken for one that the service made itself, such as those of the snippet `predefined-snippet`. `list` and `get` show it, and every change is refused with that reason.

To change an item of a snippet, name the snippet with `--snippet`. That changes it in every folder that uses the snippet, so `--folder` refuses it and says which snippet it is.

## Save them in a file

```sh
scm firewalls objects addresses export --folder Texas --to-file addresses.yaml
scm firewalls objects addresses import --file addresses.yaml --dry-run
scm firewalls objects addresses import --file addresses.yaml
```

- **`export` writes only what lives in the folder,** snippet or device that you name. It leaves out what the folder inherits, also from a snippet, and the vendor's own items. A message says how many. So the file is not everything that applies in that folder. Another message says if `import` would refuse the file as it is, such as for a tag whose `comments` are not text, and names the first such item. Correct it in the file, or nothing is imported.
- **`import` puts each item where the file says.** `--folder`, `--snippet` or `--device` is for items that say nothing. If an item names another place than the command, nothing is imported, unless you add [`--retarget`](#import-into-another-folder). The same goes for an item that names a snippet and a folder, as `list` shows some: give `--snippet` if you mean the snippet, or remove one of the two. `create --file` does the same.
- **It creates what is missing and updates what differs,** by name, and deletes nothing. An inherited item of the same name does not count, and is not changed. Whether the service then takes a second item of that name is not known.
- Import tags before the addresses that use them. Whether the service refuses an address with an unknown tag is not known.
- Backup files of prisma-airs-cli do not work. Make a new export.

### Import into another folder

An export says in each item where it is from. `--retarget` puts every item into the folder, snippet or device that you name instead, whatever the file says:

```sh
scm firewalls objects tags import --file tags.yaml --folder Ohio --retarget --dry-run
scm firewalls objects tags import --file tags.yaml --folder Ohio --retarget
```

- **The report says for each item** where the file has it from (`From`) and where it goes (`To`). With `--output json` these are `from` and `to`.
- **Nothing changes in the old folder.** The IDs in the file do not count. An item of the same name that lives in the new folder is updated. If the folder only inherits one, that one stays as it is, and a new one is made.
- **Two items of one name,** such as from two folders, would be the same item in the new one. Nothing is imported then: rename one or remove it from the file.
- **`scm` does not check whether a tag is there.** An address keeps the names of its tags, so import the tags into the new folder first, unless it inherits them.

## If a list fails

A list is whole, or the command fails with exit code 1. It fails if the service does not say how many items there are, or sends fewer or more than it says. If only `--limit` ended the list, a message says so, and `--all` shows the rest.

There is one gap: if the service sends only the items, without a number beside them, `scm` takes them for all there are.
