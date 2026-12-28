---
title: Licenses and instances
description: How to see the licenses of a tenant, and the instances that use them, with scm subscription.
---

# Licenses and instances

`scm subscription` shows which licenses were claimed for a tenant, and which instances use them. An **instance** is an application, such as Prisma Access, that was set up for a tenant. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/subscription.md) has every flag.

:::note[Tried with one real tenant]

On 2026-12-27, `instances list` showed 17 instances there. `licenses list` was empty, so nobody has seen a real license yet.

:::

```sh
scm subscription licenses list
scm subscription instances list
```

Both commands only read.

## Licenses

A row has the ID, the application, when the license was claimed, and what it is: the type, the size, how much of it is left, and when it ends. Several applications can have a license with the same ID, and `list` shows each of them, also two that are the same.

```sh
scm subscription licenses list --license-id <id>
```

`--license-id` is a filter of the service.

## Instances

```sh
scm subscription instances list --with-children
scm subscription instances list --search logging --output json
```

- `--with-children` also shows the instances of the tenants below. `TSG ID` says whose instance it is.
- Several instances can have the same name, and some may have no ID. `list` shows each of them.

## Is the list complete?

The service sends one list and does not say how many items there are. So `scm` cannot notice if some are missing. If `--limit` ended the list, which it does after 100 items, a message says so. `--all` shows everything that the service sent.

## What the output has in it

`--output json` has every field, also one that `scm` does not know.

- **Secrets are hidden,** such as the auth code of an instance and a key for WildFire. So is every text whose name looks like that of a secret. In `extra`, `developer_defined_fields` and `runtime_attributes`, which can have anything in them, `scm` also hides texts that can have a secret inside, such as JSON or an address with a login. It cannot notice a secret under a name that says nothing, so look at the output before you pass it on.
- **Private data is shown:** the names and IDs of support accounts, serial numbers, and who made an instance or claimed a license. Take care who gets the output. `pretty` and `table` leave out the names and the serial numbers.

## What scm does not do

There is no command to make a free instance, or to give a license to a tenant below. Nothing can undo that, and `scm` does not manage tenants in the cloud. Use the web interface for it.
