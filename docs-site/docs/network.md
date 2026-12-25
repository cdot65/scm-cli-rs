---
title: Network
description: How to manage crypto profiles, IPsec tunnels and QoS profiles of firewalls and Prisma Access with scm.
---

# Network

`network`, or `net`, has what a VPN tunnel is made of, and how bandwidth is shared out. It is [shared configuration](shared-configuration.md): `scm firewalls network` and `scm sase network` are the same commands, and the folder that you name decides what they touch. The [command reference](commands/shared-network.md) has every flag.

:::note[What works today]

| Resource | What it is | Commands |
|---|---|---|
| `network ike-crypto-profiles` | The algorithms for the first phase of a tunnel | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `network ipsec-crypto-profiles` | The algorithms for the second phase | the same |
| `network ipsec-tunnels` | IPsec tunnels to other sites | the same |
| `network qos-profiles` | How much bandwidth each class of traffic gets | the same |

Everything else in `network` is planned, also the IKE gateways that a tunnel names.

:::

:::warning[Nobody has tried it]

Nobody has tried `network` with a real tenant yet, neither to read nor to change something. Look at the result.

:::

They live in a folder, snippet or device, so everything about addresses and tags in [shared configuration](shared-configuration.md) holds for them too, also [files](shared-configuration.md#save-them-in-a-file) and `--retarget`. No change is live before [a push](shared-configuration.md#push-the-changes). If one item in a list has no ID, the whole list is an error, as for [groups](shared-configuration.md#groups). The vendor's own items could be like that.

## Crypto profiles

```sh
scm firewalls network ike-crypto-profiles create --name strong --hash sha384 --encryption aes-256-cbc \
  --dh-group group20 --lifetime-hours 8 --folder Texas
scm firewalls network ipsec-crypto-profiles create --name strong --esp-encryption aes-256-gcm \
  --esp-authentication sha256 --dh-group group20 --lifetime-hours 1 --folder Texas
scm firewalls network ike-crypto-profiles update strong --lifetime-minutes 90 --folder Texas --dry-run
```

- **A list is given whole,** with the flag once for each algorithm or group. A comma is an error. `scm` does not check the words in a list. The help has those of the vendor's documents, which name none for `--esp-authentication`.
- **A lifetime has one unit,** and so has the `--lifesize-…` of an IPsec crypto profile, after which a key is replaced too. Another unit takes the place of the old one. In a file, a unit that `scm` does not know is an error, unless the profile has it already. An IPsec crypto profile needs a lifetime.
- **An IPsec crypto profile has ESP or AH.** ESP needs `--esp-encryption` and `--esp-authentication`. AH comes from a file, for `create`, `replace` or `import`:

  ```yaml
  name: only-signed
  ah:
    authentication:
      - sha256
  lifetime:
    hours: 1
  ```

  The one takes the place of the other, and nothing of the old one stays. A message names what else goes with it.
- **`ake` has no flag,** only a place in a file, because the SDK does not name it.

## IPsec tunnels

```sh
scm firewalls network ipsec-tunnels create --file branch.yaml --folder Texas
scm firewalls network ipsec-tunnels update branch --monitor-destination-ip 192.0.2.1 --monitor-enable true --folder Texas
```

```yaml
name: branch
auto_key:
  ike_gateway:
    - name: branch-gateway
  ipsec_crypto_profile: strong
  proxy_id:
    - name: web
      local: 192.0.2.0/24
      remote: 198.51.100.0/24
      protocol:
        tcp:
          remote_port: 443
```

- **`create` needs a file.** The gateways and the proxy IDs come only from a file, which has each whole list. `update` has flags for the rest.
- **`scm` does not check whether what a tunnel names is there:** its IKE gateways, its IPsec crypto profile and the proxy ID of its monitoring. Create them first. `scm` has no command for IKE gateways yet.
- **A proxy ID has one protocol:** `number`, `tcp` or `udp`. More than one is an error.
- **Monitoring needs an address,** `tunnel_monitor.destination_ip`.
- **`ipv6` and `tunnel_interface` have no flag,** only a place in a file, because the SDK does not name them.

## QoS profiles

```yaml
name: branch
aggregate_bandwidth:
  egress_max: 100
class_bandwidth_type:
  mbps:
    class:
      - name: class1
        priority: real-time
        class_bandwidth:
          egress_max: 50
          egress_guaranteed: 10
```

- **The bandwidths come from a file,** for `create`, `replace` or `import`. `update` changes only the name.
- **The classes have their bandwidth in `mbps` or in `percentage`.** An `import` with the other one leaves nothing of the old one. The file has the whole list of classes.
- **`scm` does not check what is inside,** because the SDK does not name those fields. A wrong word is found only by the service.
