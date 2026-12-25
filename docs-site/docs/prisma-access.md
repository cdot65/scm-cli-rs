---
title: Prisma Access
description: How to look at and change the locations, bandwidth, DNS servers and routing of Prisma Access with scm sase deployment.
---

# Prisma Access

`scm sase deployment` is about Prisma Access itself. Firewalls have none of it, so `scm firewalls` does not have these commands. What both share, such as addresses, is [shared configuration](shared-configuration.md). The [command reference](commands/sase.md#scm-sase-deployment) has every flag.

:::note[What works today]

| Resource | What it is | Commands |
|---|---|---|
| `locations` | The locations of Prisma Access | `list`, `get` |
| `bandwidth-allocations` | The bandwidth for remote networks in each compute region | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `internal-dns-servers` | DNS servers for your own domains | the same |
| `bgp-routing` | The BGP routing settings of the tenant | `get`, `update`, `replace`, `reset`, `export`, `import` |
| `shared-infrastructure-settings` | The subnets, the BGP number and other settings that Prisma Access uses for itself | `get`, `update`, `replace`, `export`, `import` |

Remote networks, service connections and the settings for mobile users are planned. **Nobody has tried any of this with a real tenant,** neither to read nor to change something. Look at the result.

:::

:::warning[A change can cut off sites and users]

All of this is for the whole tenant, so no command takes a `--folder`. Look with `--dry-run` first. Only `delete` and `reset` ask before they act, and say what they may take away; `--force` leaves out the question.

What you change does nothing before it is pushed, with [`scm sase commit`](shared-configuration.md#push-the-changes). Each change says so.

:::

## Locations

```sh
scm sase deployment locations list --all
scm sase deployment locations list --search europe
scm sase deployment locations get "US West"
```

`get` takes the name or the ID of a location, such as `us-west-1`, which JSON has as `display` and `value`. The table also shows its region, its compute region and its continent. In JSON the compute region is `aggregate_region`. The service does not say how many locations there are, so `scm` cannot notice if some are missing.

## Bandwidth

```sh
scm sase deployment bandwidth-allocations list
scm sase deployment bandwidth-allocations create --name us-southwest --allocated-bandwidth 500 --dry-run
scm sase deployment bandwidth-allocations update us-southwest --allocated-bandwidth 800 --dry-run
scm sase deployment bandwidth-allocations delete us-southwest --dry-run
```

- **The name is a compute region** and cannot be changed. An allocation has no ID.
- **Remote networks use its termination nodes,** `spn_name_list` in a file. `--spn-name` gives one and can be repeated: together they are the whole list. A change that takes one away names it in a message, also with `--dry-run`. If a file does not have the list, the nodes stay.
- **`delete` names every termination node of the allocation,** in the question and in the request, because the service wants them. Nobody knows yet whether that deletes the whole allocation or only these nodes. Look with `list` afterwards.
- **`scm` cannot delete an allocation without termination nodes.** Use the web interface for that.

## Internal DNS servers

```sh
scm sase deployment internal-dns-servers create --name branch --domain-name corp.example \
  --domain-name lab.example --primary 192.0.2.1 --secondary 192.0.2.2 --dry-run
scm sase deployment internal-dns-servers update branch --secondary 192.0.2.3
```

`--domain-name` can be repeated, and `update` takes the whole list. One server without an ID would make the whole list fail. Nobody knows whether the service ever sends one.

## BGP routing

```sh
scm sase deployment bgp-routing export --to-file bgp.yaml
scm sase deployment bgp-routing update --outbound-route 192.0.2.0/24 --dry-run
scm sase deployment bgp-routing reset --dry-run
```

The routing preference comes from a file, for `replace` or `import`. It is exactly one of these two:

```yaml
routing_preference:
  default: {}
```

```yaml
routing_preference:
  hot_potato_routing: {}
```

`reset` sends default routing, `no-asymmetric-routing`, no outbound routes, and false for the rest. `scm` has these values from its SDK. Nobody knows whether a new tenant has the same, so keep an export first. `import` brings it back.

## Shared infrastructure settings

```sh
scm sase deployment shared-infrastructure-settings get
scm sase deployment shared-infrastructure-settings update --connector-block 198.51.100.0/25 --dry-run
```

- **Be careful with the infrastructure subnet.** Once it is in use, another one can need a request to Palo Alto Networks and a maintenance window. A change of it comes with a message.
- **Only the service sets** `ipv6`, `folder`, `api_key`, the loopback IPs and the two other IP addresses. A file can have them, and they are not sent.
- **The API key is never shown,** and `export` leaves it out.
- **`--egress-ip-notification-url` can have a secret in it.** `scm` hides a password, the values of the query, and the whole address if a part of its path looks like a key. A flag refuses such an address, so put it in a file. An export has the mark `[redacted]` in its place, which `import` refuses: put the address in again, or remove the line to keep the one that is there.
- `--connector-block` and `--application-block` can be repeated, and are the whole list. Each list takes at most 100 blocks.
