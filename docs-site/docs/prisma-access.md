---
title: Prisma Access
description: How to look at and change the remote networks, service connections, locations, bandwidth, DNS servers and routing of Prisma Access with scm sase deployment.
---

# Prisma Access

`scm sase deployment` is about Prisma Access itself. Firewalls have none of it, so `scm firewalls` does not have these commands. What both share, such as addresses, is [shared configuration](shared-configuration.md). The [command reference](commands/sase.md#scm-sase-deployment) has every flag.

:::note[What works today]

| Resource | What it is | Commands |
|---|---|---|
| `locations` | The locations of Prisma Access | `list`, `get` |
| `bandwidth-allocations` | The bandwidth for remote networks in each compute region | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `internal-dns-servers` | DNS servers for your own domains | the same |
| `remote-networks` | Sites that reach Prisma Access through a tunnel | the same |
| `service-connections` | Tunnels from Prisma Access to your data centers | the same |
| `bgp-routing` | The BGP routing settings of the tenant | `get`, `update`, `replace`, `reset`, `export`, `import` |
| `shared-infrastructure-settings` | The subnets, the BGP number and other settings that Prisma Access uses for itself | `get`, `update`, `replace`, `export`, `import` |

The profiles and settings for mobile users have [a page of their own](mobile-agent.md). With one real tenant, DNS servers, remote networks and service connections were created, changed and deleted on 2026-12-26. **Of locations and bandwidth allocations, only the lists were read,** and nobody has tried `bgp-routing reset` or a change of settings of the whole tenant. Look at the result.

:::

:::warning[A change can cut off sites and users]

Most of this is for the whole tenant, so only `remote-networks` takes a `--folder`. Look with `--dry-run` first. Only `delete` and `reset` ask before they act, and say what they may take away; `--force` leaves out the question.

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

## Remote networks

```sh
scm sase deployment remote-networks list --folder "Remote Networks"
scm sase deployment remote-networks create --folder "Remote Networks" --name austin --location-region us-west-1 \
  --license-type FWAAS-AGGREGATE --spn-name us-sw-fig --ipsec-tunnel austin-1 --subnet 192.0.2.0/24 --dry-run
scm sase deployment remote-networks update austin --folder "Remote Networks" --subnet 192.0.2.0/25 --dry-run
```

- **`--folder` is needed for a name.** The vendor documents only the folder `Remote Networks`.
- **`--location-region` is the region of a location,** as `locations list` shows it. In a file it is `region`. Nobody knows yet what is right for a location whose ID is another text than its region.
- **`--spn-name` is a termination node** of the [bandwidth allocation](#bandwidth) for the compute region of that location. The vendor needs it with the license type `FWAAS-AGGREGATE`. Look at the name: the service also took one that does not exist.
- **It needs an IPsec tunnel,** or `ecmp_tunnels` with ECMP load balancing. `scm` does not check that, and not whether a tunnel is there either.
- **A change can cut off the site.** A message names what changes, also with `--dry-run`. `delete` asks, and names the subnets.
- A tenant that is licensed by sites cannot use remote networks, by the guide of prisma-airs-cli. Nobody has tried that with `scm`.

### Several tunnels

With `ecmp_load_balancing: enable`, the tunnels come from a file, for `create`, `replace` or `import`. The file has the whole list:

```yaml
name: austin
folder: Remote Networks
region: us-west-1
license_type: FWAAS-AGGREGATE
spn_name: us-sw-fig
ecmp_load_balancing: enable
ecmp_tunnels:
  - name: one
    ipsec_tunnel: austin-1
    protocol:
      bgp:
        enable: true
        peer_as: "65001"
        peer_ip_address: 198.51.100.1
        secret: null
```

This is the form of the vendor's documents. The SDK that `scm` uses has the fields of `bgp` directly in the tunnel. **The one real tenant that was asked refused a remote network with ECMP** with HTTP 400, and which form the service takes is not known. `scm` sends what the file has, and shows what the service has. Look at the result.

## Service connections

```sh
scm sase deployment service-connections list
scm sase deployment service-connections create --name dallas --location-region us-south-1 --ipsec-tunnel dallas-1 \
  --subnet 198.51.100.0/24 --dry-run
scm sase deployment service-connections update dallas --backup-sc houston --dry-run
```

- **There is no `--folder`.** All of them live in the folder `Service Connections`. A file can name it, and one with another folder is an error.
- **`--location-region`** is the same as for remote networks.
- **A change can cut off what is behind the service connection.** A message names what changes, and `delete` asks and names the subnets. `scm` does not look whether another one has it as its backup, `backup_SC` in a file.

## BGP and its secrets

BGP of a remote network or a service connection comes from a file, for `create`, `replace` or `import`:

```yaml
name: dallas
region: us-south-1
ipsec_tunnel: dallas-1
protocol:
  bgp:
    enable: true
    peer_as: "65001"
    peer_ip_address: 198.51.100.1
    local_ip_address: 198.51.100.2
    secret: <the secret>
bgp_peer:
  peer_ip_address: 198.51.100.5
  local_ip_address: 198.51.100.6
  secret: null
```

In a remote network, `bgp_peer` is inside `protocol`.

- **The secrets are never shown.** An export has the mark `[redacted]` in their place, or nothing if the service does not send them. `import` refuses the mark: put the secret in.
- **Every change that keeps BGP needs each secret again,** also one that is about something else, because nobody knows in which form the service sends them. `secret: null` says that there is none. An empty text does not: the service may show one in place of a secret that it has, so a change with it is refused.
- **`update` takes them from a file of their own:**

  ```sh
  scm sase deployment service-connections update dallas --subnet 198.51.100.0/25 \
    --bgp-secret-file bgp-secret --bgp-peer-secret-file peer-secret --dry-run
  ```

  There is also `--bgp-secret-stdin` and `--bgp-peer-secret-stdin`. If there is no secret, use `import` with a file that has null for it. The secrets of `ecmp_tunnels` always need a file with the whole list.
- **A new one needs a word on each secret,** also a copy in another folder: the secret, or null.
- **`replace` with a file that has no `protocol` takes BGP out,** and its secrets with it. The message names `protocol`.

One item without an ID would make the whole list of either fail. Nobody knows whether the service ever sends one.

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
scm sase deployment shared-infrastructure-settings update --infra-bgp-as 65001 --dry-run
```

- **Be careful with the infrastructure subnet.** Once it is in use, another one can need a request to Palo Alto Networks and a maintenance window. A change of it comes with a message.
- **Only the service sets** `ipv6`, `folder`, `api_key`, the loopback IPs and the two other IP addresses. A file can have them, and they are not sent.
- **The API key is never shown,** and `export` leaves it out.
- **`scm` changes only the subnets and the BGP number.** The service shows the address for egress IP notifications and the blocks of connectors in another form than the vendor documents for a change, and nobody knows which one it takes. If the settings have any of them, `scm` changes nothing at all, because they could be lost. Use the web interface.
- **The address for egress IP notifications can have a secret in it.** It is `result.url` in `egress_ip_notification_url`. `scm` hides a password, the values of the query, and the whole address if a part of its path looks like a key. It also hides `msg` and any other text beside it but `@status`, unless that says only `success` or `ok`. If the service sends the address alone, without `result`, `scm` hides all of it as soon as it has a secret. An export has the mark `[redacted]` there, which `import` refuses: remove `egress_ip_notification_url` from the file.
