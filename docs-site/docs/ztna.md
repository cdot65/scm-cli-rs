---
title: ZTNA Connector
description: How to manage the connector groups of ZTNA Connector, get packet captures and tech support files of a connector, and see the license and the onboarding.
---

# ZTNA Connector

`scm sase ztna` manages ZTNA Connector, which connects Prisma Access with private applications. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. Every flag is in the [command reference](commands/sase.md#scm-sase-ztna).

:::warning[Not tried yet]

Nobody has tried any of these commands with a real tenant yet, neither to read nor to change something. They were tested only against a made-up service. Look at the result.

:::

scm has no commands yet for connectors, applications, subnets and wildcards themselves, or for upgrades.

## Set the region first

Each request goes to one region, such as `americas`, except those for [captures and tech support files](#packet-captures-and-tech-support-files). Set it once for a tenant, or give it to one command:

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

`--filter` shows only what has exactly this value in a field. It works once in a command, for all lists of connector groups and of what belongs to one. `filter-values` shows the fields of the groups, and the values that one of them has:

```sh
scm sase ztna connector-groups filter-values
scm sase ztna connector-groups filter-values --field pa_region
scm sase ztna connector-groups list --filter pa_region=us-east-1
```

## Captures, tech support files, license and onboarding

Nobody has tried these with a real tenant either.

### Packet captures and tech support files

Both belong to one connector. `--connector` takes its name or ID, which `connector-groups list-connectors` shows.

```sh
scm sase ztna packet-captures start --connector quay --interface tunnel --protocol TCP
scm sase ztna packet-captures list --connector quay
scm sase ztna packet-captures stop <id> --connector quay
scm sase ztna packet-captures download <id> --connector quay --to-file quay.pcap
scm sase ztna tech-support-files start --connector quay
scm sase ztna tech-support-files download <id> --connector quay --to-file quay-support
```

- **What a file has in it.** A capture has the traffic of users, and a tech support file the state of the connector, perhaps with secrets. So `download` needs `--to-file` and a name that is not taken. Only you can read the file, and a download that fails leaves none.
- **No port.** `packet-captures start` has `--interface`, `--host` and `--protocol`, but no `--port`, because the SDK and the vendor's document describe it in different ways. For the same reason, `message` in the answer can be a number or a text: scm shows either, and hides what may be a secret in it.
- **If the connector does not answer `CDBG_OK`,** scm shows the answer and exits 1.
- **`tech-support-files start`** gets no ID from the service. scm compares the list before and after, and exits 1 if it cannot tell which file is new.
- **No request to start or stop is sent twice.** If an answer is lost, look with `list` before you try again.
- **Only what is not in progress** can be downloaded, up to 512 MiB. If the service answers with a redirect or an address, scm does not follow it and exits 1.
- **The region** only finds the connector. The vendor's document has none for the files themselves, so it is not known whether these requests reach the right one.

### License

```sh
scm sase ztna license get
```

It shows how many applications and connectors the license allows, how many there are, and when it ends.

### Onboarding

```sh
scm sase ztna onboarding get
scm sase ztna onboarding start --dry-run
scm sase ztna onboarding start-offboarding --dry-run
```

`get` shows `ok`, `not_found` or `delete_in_progress`. A wrong region can look like `not_found`.

:::danger[Offboarding removes everything in ZTNA Connector]

`start-offboarding` takes the tenant out of ZTNA Connector. Every connector, connector group and application in it goes. The tenant itself stays. The command asks first, unless `--force` is given. Without a terminal and without `--force`, nothing is sent.

:::

Both commands look first, and send nothing if there is nothing to do or if scm does not know the state. The service only takes the request, which scm sends once. `onboarding get` shows what came of it.
