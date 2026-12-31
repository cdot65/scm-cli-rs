---
title: Deploy a folder of files
description: How to import a folder of configuration files in the right order with scm workflows deploy, and push the changes if you want.
---

# Deploy a folder of files

`scm workflows deploy` runs `import` for every file of a folder, in the order in which one names the other: tags before addresses, addresses before groups, zones before rules. With `--commit` it then pushes the changes. It was `airs workflows strata-deploy`, and [its flags have changed](migration.md#deploy-a-folder-of-files).

:::note[Tried with one real tenant]

In December 2026, files of every area were deployed, most of them to a snippet, and files of `objects` and `security` to a folder with one firewall and `--commit`. The push was delivered. Not tried: `--commit` for mobile users, remote networks or service connections, and `--if-exists` other than with `--dry-run`. `--retarget` worked with an address and a group. From single commands it is known that a [push](shared-configuration.md#push-the-changes) of these three folders together was delivered, that a push of a folder without a firewall was refused with HTTP 400, and a change of a folder directly below `All` with HTTP 500. Start with `--dry-run`, and with a folder that has only a test firewall.

:::

## The folder

A file is what `export` writes, and it has the name of its command:

```text
config/
├── objects/
│   ├── tags.yaml
│   ├── addresses.yaml
│   └── address-groups.yaml
├── network/
│   └── zones.yaml
└── security/
    ├── rules.pre.yaml
    └── rules.post.yaml
```

```sh
mkdir -p config/objects config/security
scm firewalls objects addresses export --folder Texas > config/objects/addresses.yaml
scm firewalls security rules export --folder Texas --rulebase pre > config/security/rules.pre.yaml
```

- **Rules have one file for each rulebase,** with `.pre` or `.post` in the name. That is so for each resource whose commands have `--rulebase`. An export of a snippet [has the rules of both](security-rules.md#in-a-snippet), so sort them into the two files first.
- **JSON works too,** as `addresses.json`. One resource, or one rulebase of it, has one file.
- **Nothing else can be in the folder.** A name that fits no resource with `import` is an error, and so is a note or a hidden file. A link may not lead out of the folder.
- **It takes** `objects`, `identity`, `network`, `security`, `deployment` and `mobile-agent`. Folders, snippets, variables and labels of `setup` are not taken, because everything else is in them and a mistake can move firewalls. `ztna` is not taken either: nobody knows whether it needs a push, and it needs a region. Use their own `import`.
- **Files of prisma-airs-cli are not taken.** They can have items that a folder only inherits, so export again with `scm`.
- **An export has no secrets.** The check refuses the marks in their place: put the secrets in again. For an item that is there already, [some secrets](shared-configuration.md#ldap-radius-and-tacacs) stay if you take the mark out. They are never in the report, an error or a [trace](command-grammar.md#debug-traces).

## Try it, then do it

```sh
scm workflows deploy --dir config --dry-run
scm workflows deploy --dir config
```

1. All files are read and checked. Nothing is sent before that.
2. The service is asked what is there. If something is wrong with any item, it stops here, and nothing has changed. `--dry-run` stops here too, and shows what would happen to each item.
3. If something has to be confirmed, there is one question, before the first change. That is so with `--commit`, and if a [location of the mobile users](mobile-agent.md) would go away. `--force` leaves it out. Without a terminal and without `--force`, nothing changes.
4. The files are imported one after the other. What is there is read again right before each file, so something that changed after step 2 counts too. What differs is updated, what is missing is created, and nothing is deleted.

**`--dry-run` cannot know everything.** A file can name what an earlier one would only create, and `scm` does not look whether a name is there at all.

**Rules are not put in order.** The service chooses the place of a new rule. `move` changes it, as [Security rules](security-rules.md) says.

If the folder has `mobile-agent/auth-settings.yaml` or `mobile-agent/locations.yaml` and mobile users are off for the tenant, nothing changes and the error says how to turn them on.

## Where the items go

Each item goes into the folder, snippet or device that it names, so one run can change several. `--folder`, `--snippet` or `--device` is for items that name none. An item that names another one is then an error. `--retarget` puts all of them into the one that you give:

```sh
scm workflows deploy --dir config --folder Austin --retarget --dry-run
```

Settings of the whole tenant, and items that can only be in one folder, stay where they are.

## Leave out what is there, or stop at it

What is there and differs is updated. `--if-exists` changes that, as for [a single `import`](shared-configuration.md#leave-out-what-is-there-or-stop-at-it):

```sh
scm workflows deploy --dir config --if-exists skip --dry-run
scm workflows deploy --dir config --if-exists fail
```

- **`skip` only adds what is missing.** The report says `skipped` for the rest.
- **`fail` changes nothing if one item of any file is there.** It looks at all files first, and the error names what it found in each.
- **Settings that are always there,** such as `deployment/bgp-routing.yaml`, count as there: `skip` leaves them as they are, and `fail` refuses the folder. The old command changed them all the same.
- **If somebody adds such an item after the look,** `fail` stops at that file. The files before it are imported by then. Go on with `--if-exists skip`, also after any other failure: `fail` would stop at what the first run created.

## If something fails

The other items of that file are still tried, unless the next would fail in the same way: no sign-in, no connection, too many requests or a service that is not available. No later file is started, because it may name what is missing. Nothing is pushed, the exit code is 1, and the report has a line for every item: what was done, what `failed`, and what was `not tried`. No request is sent twice.

Look for the cause, and run the same command again. What is done is then `unchanged`, but an item with a secret can be updated again, because `scm` cannot always compare it. If you used `--if-exists fail`, take `--if-exists skip` this time. What is done is then `skipped`.

## Push the changes

Without `--commit` nothing is pushed, and the last message has the `commit` command to type. With it, name each folder to push and say what the push is for:

```sh
scm workflows deploy --dir config --commit --commit-folder Texas --description "ticket 4711" --dry-run
scm workflows deploy --dir config --commit --commit-folder Texas --description "ticket 4711"
```

- **It is the push of [`scm firewalls commit`](shared-configuration.md#push-the-changes),** with the same checks, the same text before the question, and the same `--admin`, `--no-wait` and `--wait-timeout`. Read there what a push may reach. `scm` cannot take it back.
- **It comes also if every item was `unchanged`,** because an earlier run may have stopped before its push.
- **A push of mobile users may need more:** by the guide of prisma-airs-cli, the folders `Mobile Users`, `Remote Networks` and `Service Connections` together and `--admin all`. That also pushes what others have not finished yet. One tenant without mobile users took the three folders without it. The dry run, the question and, with `--force` or without a push, a message say so, and `scm` adds none of it by itself.
- **Standard output has only the report of the import.** The job of the push is in the messages.
- **After an error of the push, do not run it again before you have looked.** The message says whether something may have been pushed, and how to look.
