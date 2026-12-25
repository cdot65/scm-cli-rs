---
title: ZTNA Connector
description: How to look at the connector groups of ZTNA Connector and what belongs to them, and to create, change and delete a group.
---

# ZTNA Connector

`scm sase ztna` manages ZTNA Connector, which connects Prisma Access with private applications. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. Every flag is in the [command reference](commands/sase.md#scm-sase-ztna).

:::warning[Not tried yet]

Nobody has tried any of these commands with a real tenant yet, neither to read nor to change something. They were tested only against a made-up service. Look at the result.

:::

So far there are only connector groups. scm has no commands yet for connectors, applications, subnets and wildcards themselves, for upgrades, or for the license.

## Set the region first

Each request goes to one region, such as `americas`. Set it once for a tenant, or give it to one command:

```sh
scm tenant update lab --region americas
scm sase ztna connector-groups list --region europe
```

Without either, the command stops with exit code 1 before it asks anything. scm never guesses a region. A wrong one can look like one where nothing is, so the message for an empty list names it.

A tenant without the license for ZTNA Connector can get HTTP 401 or 424, as if the credentials were wrong.

## Connector groups

A connector group has the connectors that lead to its applications, subnets and wildcards.

```sh
scm sase ztna connector-groups list --all
scm sase ztna connector-groups get Harbour --output json
scm sase ztna connector-groups create --name Harbour --description "The harbour" --autoscale true
scm sase ztna connector-groups update Harbour --description "The quay" --dry-run
scm sase ztna connector-groups export --to-file groups.yaml
scm sase ztna connector-groups import --file groups.yaml --dry-run
scm sase ztna connector-groups delete Harbour
```

- **Create.** The service does not say which ID the new group has. scm reads the list before and after, and finds the group by its name. If it cannot tell which one is new, or if the answer is lost, the command exits 1. The group may be there all the same: look with `list --name <name>` before you try again.
- **Change.** Only the description and `pba_project_name` can change. scm reads the group again after a change, and fails if the service did not take it.
- **Delete.** The service only takes the request, and `list` shows whether the group is still there. The question says what the group has. What happens to that is not known.
- **Two groups can have the same name.** scm then does nothing and lists their IDs. Use the ID.
- **Only `list` shows the status:** the region of Prisma Access, the software, and in JSON how many connectors, applications, subnets and wildcards there are.
- **An export** has the ID and what `create` takes, and nothing of the status.

Whether a change acts at once or needs a push is not known. Each change says so.

`token_secret` and `token_active` are always hidden, and scm never sends them. Whether a connector needs one of them to start is not known. If it does, look for it in the web interface.

## What belongs to a group

```sh
scm sase ztna connector-groups list-connectors Harbour
scm sase ztna connector-groups list-applications Harbour
scm sase ztna connector-groups list-subnets Harbour
scm sase ztna connector-groups list-wildcards Harbour --output json
```

## Filter a list

`--filter` shows only what has exactly this value in a field. It works once in a command, for all lists on this page. `filter-values` shows the fields of the groups, and the values that one of them has:

```sh
scm sase ztna connector-groups filter-values
scm sase ztna connector-groups filter-values --field pa_region
scm sase ztna connector-groups list --filter pa_region=us-east-1
```
