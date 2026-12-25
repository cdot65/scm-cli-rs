---
title: Network
description: How to manage crypto profiles, IKE gateways, IPsec tunnels, QoS profiles, zones and simple interfaces of firewalls and Prisma Access, and BGP and OSPF authentication profiles, with scm.
---

# Network

`network`, or `net`, has what a VPN tunnel is made of, how bandwidth is shared out, zones and interfaces. All but the interfaces and the zone protection profiles is [shared configuration](shared-configuration.md): `scm firewalls network` and `scm sase network` are the same commands, but for the two that only `scm firewalls` has, and the folder that you name decides what they touch. The [command reference](commands/shared-network.md) has every flag, and [that of `scm firewalls`](commands/firewalls.md#scm-firewalls-network) those of the interfaces and zone protection profiles.

:::note[What works today]

| Resource | What it is | Commands |
|---|---|---|
| `network ike-crypto-profiles` | The algorithms for the first phase of a tunnel | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `network ipsec-crypto-profiles` | The algorithms for the second phase | the same |
| `network ike-gateways` | The other ends of the tunnels, and how both sides sign in | the same |
| `network ipsec-tunnels` | IPsec tunnels to other sites | the same |
| `network qos-profiles` | How much bandwidth each class of traffic gets | the same |
| `network zones` | Zones for rules | the same |
| `network zone-protection-profiles` | Protection of a zone against floods and scans, only in `scm firewalls` | the same |
| `network layer2-subinterfaces`, `layer3-subinterfaces`, `loopback-interfaces`, `tunnel-interfaces`, `vlan-interfaces` | Simple interfaces, only in `scm firewalls` | the same |
| `network bgp-auth-profiles`, only in `scm firewalls` | The secret that BGP neighbours share | the same |
| `network ospf-auth-profiles`, only in `scm firewalls` | The password or the MD5 keys for OSPF | the same |

Everything else in `network` is planned.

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

## IKE gateways

```sh
scm firewalls network ike-gateways create --name branch-gateway --pre-shared-key-file key.txt \
  --peer-ip 192.0.2.1 --ike-version ikev2 --ikev2-crypto-profile strong --folder Texas
scm firewalls network ike-gateways update branch-gateway --passive-mode true --pre-shared-key-file key.txt --folder Texas
```

- **A gateway has a pre-shared key or a certificate.** The certificate comes from a file, as `authentication.certificate`. The one takes the place of the other, and nothing of the old one stays, so look at `--dry-run` first.
- **It has one address of the other side:** `--peer-ip`, `--peer-fqdn`, or `peer_address.dynamic: {}` in a file.
- **It needs `protocol`,** which is the version, a crypto profile or both. `--peer-id` needs `--peer-id-type`, and `--local-id` needs `--local-id-type`.
- **Dead peer detection comes from a file,** as `protocol.ikev1.dpd` and `protocol.ikev2.dpd`. So do `ipv6`, `local_address`, and `pq_ppk`, `pq_kem` and `ikev2_fragment` of `protocol.ikev2`, which the SDK does not name.
- **`scm` does not check whether the crypto profiles and certificates are there.**
- **If the service leaves out the pre-shared key,** `scm` cannot read the gateway yet, nor a list that has it. The error says so. After a change it also says that the gateway may be saved all the same: look in the web interface. If the service shows a gateway but not how it signs in, a change needs the pre-shared key again, or a file with the certificate.

### Keys

These rules hold for IKE gateways and for the two kinds of authentication profiles below:

- **No key ever shows.** Output and an `export` have `[redacted]` in its place, also for any text that `scm` does not know.
- **Each change needs every key again,** because nobody knows in which form the service sends them. A flag that ends in `-stdin` or `-file` gives the pre-shared key, the secret or the password. The command line itself never takes one.
- **Post-quantum keys and MD5 keys come only from a file,** so `update` refuses an item that has one, unless a password takes the place of the MD5 keys. Use `replace` or `import` with a file that has them all:

  ```yaml
  protocol:
    ikev2:
      pq_ppk:
        enabled: true
        keys:
          - name: first
            key: "<the key>"
  ```

  Keep the quotes: without them, YAML reads a key such as `12e4` as a number, which is refused.

- **`import` takes an export only after you put in the keys.** The service may also leave them out. Then the file has none, and imports as unchanged, but a change or a copy in another folder is refused.
- **`null` says that there is none.** An empty text says nothing. A pre-shared key cannot be null.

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
- **`scm` does not check whether what a tunnel names is there:** its IKE gateways, its IPsec crypto profile and the proxy ID of its monitoring. Create them first.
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

## Zones and interfaces

`zones` is in both domains. Zone protection profiles and interfaces are only in `scm firewalls`, and `scm sase` names the command there.

:::warning[A change can cut off traffic]

A change to a zone, an interface or a zone protection profile can cut off traffic as soon as it is pushed. Look first with `--dry-run`. `delete` asks, and nothing asks before a change.

:::

```sh
scm firewalls network zones create --name office --layer3 ethernet1/1 --layer3 '$wan' --folder Texas
scm firewalls network zones update office --zone-protection-profile strict --folder Texas
scm firewalls network zone-protection-profiles create --name strict --spoofed-ip-discard true --folder Texas
scm firewalls network layer2-subinterfaces create --name '$lan.100' --vlan-tag 100 --parent-interface '$lan' --folder Texas
scm firewalls network loopback-interfaces update '$loop' --mtu 1400 --folder Texas --dry-run
```

- **Put a name with `$` in single quotes.** The name of an interface can begin with `$`, and a shell takes `$lan` for a variable: it makes `.100` of `$lan.100`, without a word. The name of a new loopback interface has to begin with `$`, so there `scm` notices.
- **`scm` does not check names.** It does not look whether the interfaces and profiles that you name are there, or what still names an item that you rename or delete.

### Zones

- **A zone has one kind of interfaces:** `--layer3`, `--layer2`, `--virtual-wire`, `--tap` or `--external`, or `tunnel` in a file. Another kind takes the place of the old one.
- **A flag has the whole list.** `--layer3 ethernet1/2` alone takes every other interface out of the zone. A message names what leaves it.
- **A field in `network` that `scm` does not know is an error,** unless the service has it in the zone already.
- **`dos_profile` and `dos_log_setting` have no flag,** only a place in a file, because the vendor's documents do not have them.

A zone for VPN tunnels comes from a file:

```yaml
name: vpn
folder: Texas
network:
  tunnel: {}
```

### Zone protection profiles

```yaml
name: strict
folder: Texas
mptcp_option_strip: "no"
flood:
  tcp_syn:
    enable: true
    syn_cookies:
      alarm_rate: 10000
      activate_rate: 0
      maximal_rate: 1000000
scan:
  - name: "8001"
    action:
      alert: {}
    interval: 2
    threshold: 100
```

- **Every simple field has a flag.** `flood`, `scan`, `scan_white_list`, `ipv6`, `non_ip_protocol` and `l2_sec_group_tag_protection` come from a file, which has each whole list.
- **One at a time:** `red` or `syn_cookies` against SYN floods, one action for a scan, and `ipv4` or `ipv6` in the white list. More than one is an error, and so is an action that `scm` does not know, unless the service has it in that entry. An `import` with `red` takes out `syn_cookies`, and the other way round, and the report says so.
- **`scm` does not notice any other misspelled field** in what comes from a file, such as `tcp_sin` in `flood`. At best the service finds it, so look at the result.

### Interfaces

```yaml
name: $lan.100
folder: Texas
tag: 100
parent_interface: $lan
ip:
  - name: 192.0.2.1/24
```

- **Addresses come from a file,** as `ip`, a list of objects with a `name`, and so do `ipv6`, `arp`, `dhcp_client` and `ddns_config`. An `update` with flags keeps them, but refuses an interface with `ddns_config`.
- **A layer 3 subinterface or a VLAN interface has `ip` or `dhcp_client`.** An `import` with the one takes out the other, and the report names the addresses that go.
- **A VLAN tag is a text** in `vlan_tag` of layer 2 subinterfaces and VLAN interfaces, so write `"100"` in a file, and a number in `tag` of layer 3 subinterfaces. A VLAN interface has `vlan_tag` or `vlan_object`.
- **`ddns_vendor_config` counts as a secret,** because nobody knows what is in it. It is never shown, and an export has `[redacted]` in its place. Each change of an interface with `ddns_config` needs it again, so `update` refuses such an interface. Use `replace` or `import` with a file that has it, or null where there is none. A file for `replace` without `ddns_config` is an error. `ddns_config: null` takes dynamic DNS out.
- **`netflow_profile`, `vlan_object`, `ipv6` of a tunnel interface and `interface_id` in the `ipv6` of a loopback interface have no flag,** because the SDK does not name them.
- **A layer 2 subinterface without `vlan_tag` makes its whole list an error,** as one without an ID does.

## BGP and OSPF authentication profiles

Only `scm firewalls` has these two. The rules for [keys](#keys) hold for them.

```sh
scm firewalls network bgp-auth-profiles create --name core --secret-file secret.txt --folder Texas
scm firewalls network ospf-auth-profiles create --name core --password-file password.txt --folder Texas
scm firewalls network ospf-auth-profiles import --file ospf.yaml
```

```yaml
- name: core
  folder: Texas
  md5:
    - name: 1
      key: <the key>
      preferred: true
```

- **An OSPF profile has a password or MD5 keys.** The one takes the place of the other. MD5 keys come from a file, which has the whole list, and `name` is the number of the key.
- **A profile without any secret** comes from a file with `secret: null` or `password: null`.
