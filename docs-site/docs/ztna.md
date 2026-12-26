---
title: ZTNA Connector
description: How to manage the connector groups, connectors, applications, subnets and wildcards of ZTNA Connector, quiesce and upgrade a connector, get packet captures and tech support files of a connector, and see the license and the onboarding.
---

# ZTNA Connector

`scm sase ztna` manages ZTNA Connector, which connects Prisma Access with private applications. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. Every flag is in the [command reference](commands/sase.md#scm-sase-ztna).

:::warning[Not seen working yet]

Nobody has seen any of these commands work with a real tenant yet. The only one that was asked refused every list with HTTP 424, most likely because it has no license. They were tested only against a made-up service. Look at the result.

:::

## Set the region first

Almost every command needs a region, such as `americas`. Set it once for a tenant, or give it to one command:

```sh
scm tenant update lab --region americas
scm sase ztna connector-groups list --region europe
```

Without either, the command stops with exit code 1 before it asks anything. Only `connector-images list` needs no region. The requests for the [plan of an upgrade](#upgrade-a-connector-or-a-connector-group) and for [captures and tech support files](#packet-captures-and-tech-support-files) name none either, but scm needs one to find the connector or the group. scm never guesses a region. A wrong one can look like one where nothing is, so the message for an empty list names it.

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

## Connectors

A connector is a machine of yours that connects Prisma Access with private applications. It belongs to one connector group.

```sh
scm sase ztna connectors list --all
scm sase ztna connectors create --name Pier --connector-group Harbour --description "The east pier"
scm sase ztna connectors update Pier --description "The west pier" --dry-run
scm sase ztna connectors export --to-file connectors.yaml
scm sase ztna connectors delete Pier
```

They work like connector groups: scm finds a new connector by its name, does nothing if two have the same name, and `delete` is only requested. Only the description can change. In a file, `group` is the ID of the connector group, which another tenant does not have.

### Quiesce a connector

```sh
scm sase ztna connectors show-state Pier
scm sase ztna connectors quiesce Pier
scm sase ztna connectors activate Pier
```

`quiesce` takes traffic away from the connector, so it asks first. `--force` leaves out the question. Without a terminal and without `--force`, nothing is sent. What happens to open sessions is not known. `activate` lets the connector work again.

The service only says that it took the request, so look with `show-state` afterwards. The vendor does not document which modes there are. scm sends the words that prisma-airs-cli names, `QUIESCE` and `ACTIVE`, and `show-state` shows what the service answers.

### Upgrade a connector or a connector group

```sh
scm sase ztna connector-images list
scm sase ztna connectors schedule-upgrade Pier --image <image> --download-at 2027-03-01T20:00:00Z --upgrade-at 2027-03-02T02:00:00+02:00
scm sase ztna connectors show-upgrade Pier
scm sase ztna connectors cancel-upgrade Pier
```

`connector-groups` has the same three commands. `schedule-upgrade` of a group also has `--rolling`, which needs version 6.1.0 or later on the connectors, and with it `--drain-timeout <seconds>`.

- **Without a time, the service starts at once.** Without `--upgrade-at` it upgrades at once, and without `--download-at` it downloads the image at once. scm then asks first. With both times it does not ask, and says when, as you typed it and in UTC. `--force` leaves out the question.
- **A time needs its time zone,** such as `Z` or `+02:00`. One that is over is an error, and so is `--download-at` without a later `--upgrade-at`.
- **A plan that is there is replaced as a whole.** What you leave out is not taken from the old one. The message names the old plan, with its drain timeout if it has one.
- **`cancel-upgrade`** asks first. It is only requested too, so look with `show-upgrade` afterwards.
- **The region is not in every request.** The vendor documents none for the list of images and for the plan, so scm sends none there, and `connector-images` has no `--region`. Whether the service then acts in the right region is not known.

scm never repeats one of these requests. If the answer is lost, look with `show-state` or `show-upgrade` before you try again.

## What belongs to a group

```sh
scm sase ztna connector-groups list-connectors Harbour
scm sase ztna connector-groups list-applications Harbour
scm sase ztna connector-groups list-subnets Harbour
scm sase ztna connector-groups list-wildcards Harbour --output json
scm sase ztna connector-groups list-applications Harbour --search crane
```

`--search` shows only those with this text in a column of the table. scm applies it itself, so it reads the list until it has as many as `--limit` says.

## Applications, subnets and wildcards

An application is one or more FQDNs that a connector group leads to, a wildcard is an FQDN with a `*`, and a subnet is a range of IP addresses.

```sh
scm sase ztna applications create --name Crane --group Harbour --group Quay --fqdn crane.example.com --tcp-port 443 --app-enabled true
scm sase ztna applications update Crane --group Harbour --dry-run
scm sase ztna wildcards create --name Cranes --group Harbour --fqdn '*.example.com' --app-enabled true
scm sase ztna wildcards export --to-file wildcards.yaml
scm sase ztna wildcards import --file wildcards.yaml --dry-run
scm sase ztna subnets list --all --output json
```

- **A new application or wildcard is off** unless you give `--app-enabled true`. ICMP is allowed unless you give `--icmp-allowed false`, and without a port the service takes TCP 443. The message of `create` says which of these it is. `update`, `replace` and `import` say it too, whatever you change, if the item is then off or lacks such a field.
- **`--group` takes a name or an ID.** Repeat it for more groups. In `update` it is the whole list: a group that you do not name goes. If a group is not there, or two have the name, scm changes nothing. A file has them in the list `group`, also by name or ID.
- **Several FQDNs** need a file for `create`, with an entry in `spec` for each. Ports are texts, so put them in quotes. An FQDN without a port is the same as one with `tcp_port: "443"`:

  ```yaml
  name: Crane
  group: [Harbour]
  app_enabled: true
  spec:
    - fqdn: crane.example.com
      tcp_port: "443,8000-9000"
    - fqdn: winch.example.com
      udp_port: "53"
      probe_type: icmp_ping
  ```

- **The FQDN cannot change later,** because the vendor calls it read-only. A file with another one is refused. The ports and the probe of an application change with `replace` or `import`, and those of a wildcard also with `update`.
- **Create and delete** work as for [connector groups](#connector-groups): scm finds the new one by its name and never repeats the request, and a deletion is only requested. If two have the same name, use the ID.

### Subnets are only to look at and delete

`subnets` has `list`, `get`, `delete` and `filter-values`. The vendor's documents and the SDK of scm disagree about `ip_subnets`: one text or a list. scm shows it as it comes. `create`, `update`, `replace` and `import` are held back until somebody has seen a real subnet, because each of them would have to send this field. Use the web interface for them. `export` is held back too, because no command would take its file: `scm sase ztna subnets list --all --output json` has the data. scm cannot make a deleted subnet again.

### Discovered applications

```sh
scm sase ztna discovered-applications list --all --output json
```

Each item is one tenant with the applications that the service found for it, and not one application. So `--limit` counts tenants.

## Filter a list

`--filter` shows only what has exactly this value in a field. It works once in a command, for all lists of connector groups, of connectors and of what belongs to a group. `filter-values` shows the fields that a resource can filter by, and the values that one of them has:

```sh
scm sase ztna connector-groups filter-values
scm sase ztna connector-groups filter-values --field pa_region
scm sase ztna connector-groups list --filter pa_region=us-east-1
```

## Captures, tech support files, license and onboarding

Nobody has seen these work with a real tenant either.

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
