---
title: Network
description: How to manage crypto profiles, IKE gateways, IPsec tunnels, QoS profiles, zones and interfaces of firewalls and Prisma Access, and the routing of firewalls, with scm.
---

# Network

`network`, or `net`, has what a VPN tunnel is made of, how bandwidth is shared out, zones, interfaces and the routing of firewalls. All but the interfaces, what belongs to them, zone protection profiles, DNS proxies and [routing](#routing-of-firewalls) is [shared configuration](shared-configuration.md): `scm firewalls network` and `scm sase network` are the same commands, and the folder that you name decides what they touch. The [command reference](commands/shared-network.md) has every flag, and [that of `scm firewalls`](commands/firewalls.md#scm-firewalls-network) those of what only it has.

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
| `network ethernet-interfaces`, `aggregate-interfaces`, `dhcp-interfaces` | Ethernet interfaces, several of them joined, and DHCP on an interface, only in `scm firewalls` | the same |
| `network bgp-auth-profiles`, only in `scm firewalls` | The secret that BGP neighbours share | the same |
| `network ospf-auth-profiles`, only in `scm firewalls` | The password or the MD5 keys for OSPF | the same |
| [`network interface-management-profiles`, `dns-proxies`](#interface-management-profiles-and-dns-proxies), only in `scm firewalls` | Which services a firewall offers on an interface, and DNS proxies | the same |

`scm firewalls network` also has [the routing of firewalls](#routing-of-firewalls). QoS rules, and in `scm firewalls` NAT and PBF rules, are on the page about [rules](security-rules.md#qos-nat-and-pbf-rules).

:::

:::note[Tried with one real tenant]

Every command of what can be created here worked in a snippet, though not with every flag. The exceptions are a few commands of [redistributions and logical routers](#route-maps-and-logical-routers).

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
- **A change that says nothing of a key keeps it.** The service shows pre-shared keys and the secrets of BGP and OSPF as an encrypted text that begins with `-AQ==`, and `scm` sends that back. One real tenant kept the secret then, but nobody has checked with a push and a real peer that a tunnel or a session still comes up: look after the first one. If the service shows anything else, the change needs the key again. So does an IKE gateway with another address of the other side.
- **You cannot give the encrypted text yourself.** A flag that ends in `-stdin` or `-file` gives the pre-shared key, the secret or the password. The command line itself never takes one.
- **Post-quantum keys and MD5 keys come only from a file.** An MD5 key in it goes by its `name`: one that you leave without its `key` keeps it, and a new one needs it. Each change of a gateway with post-quantum keys needs all of these again, so `update` refuses it. Use `replace` or `import` with a file that has them all:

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
- **A tunnel that a remote network used can be deleted only a few seconds after that network.** If the service refuses, try again.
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

- **Use the folder `Remote Networks` or `Service Connections`,** or a snippet. A real tenant listed the profiles only for these, and answered HTTP 400 for another folder. `scm` sends any folder, and the error then names the two.
- **The bandwidths come from a file,** for `create`, `replace` or `import`. `update` changes only the name.
- **The classes have their bandwidth in `mbps` or in `percentage`.** An `import` with the other one leaves nothing of the old one. The file has the whole list of classes.
- **`scm` does not check what is inside,** because the SDK does not name those fields. A wrong word is found only by the service.

## Zones and interfaces

`zones` is in both domains. Zone protection profiles and interfaces are only in `scm firewalls`, and `scm sase` names the command there.

:::warning[A change can cut off traffic]

A change to a zone, an interface or a zone protection profile can cut off traffic as soon as it is pushed, also the firewall's own way to the management service. Look first with `--dry-run`. `delete` asks, and nothing asks before a change.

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

- **A zone has one kind of interfaces:** `--layer3`, `--layer2`, `--virtual-wire`, `--tap` or `--external`, or `tunnel` in a file. Another kind takes the place of the old one. The service takes a zone without a kind too, but [a firewall refused a NAT rule with one](security-rules.md#zones-of-a-nat-rule).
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
- **`list_type` in `non_ip_protocol` does not come back:** the service takes it and does not show it.
- **`scm` does not notice any other misspelled field** in what comes from a file, such as `tcp_sin` in `flood`. At best the service finds it, so look at the result.

### Interfaces

These rules are about the subinterfaces and the loopback, tunnel and VLAN interfaces.

```yaml
name: $lan.100
folder: Texas
tag: 100
parent_interface: $lan
ip:
  - name: 192.0.2.1/24
```

- **Addresses come from a file,** as `ip`, a list of objects with a `name`, and so do `ipv6`, `arp`, `dhcp_client` and `ddns_config`. An `update` with flags keeps them, but refuses an interface with `ddns_config`.
- **A layer 3 subinterface or a VLAN interface has `ip` or `dhcp_client`.** An `import` with the one takes out the other. A message names the addresses that go, also if a new `ip` leaves out only some. The report of `import` has it as `detail`.
- **A VLAN tag is a text** in `vlan_tag` of layer 2 subinterfaces and VLAN interfaces, so write `"100"` in a file, and a number in `tag` of layer 3 subinterfaces. A VLAN interface has `vlan_tag` or `vlan_object`.
- **`ddns_vendor_config` counts as a secret,** because nobody knows what is in it. It is never shown, and an export has `[redacted]` in its place. Each change of an interface with `ddns_config` needs it again, so `update` refuses such an interface. Use `replace` or `import` with a file that has it, or null where there is none. A file for `replace` without `ddns_config` is an error. `ddns_config: null` takes dynamic DNS out.
- **`netflow_profile`, `vlan_object`, `ipv6` of a tunnel interface and `interface_id` in the `ipv6` of a loopback interface have no flag,** because the SDK does not name them.
- **A layer 2 subinterface without `vlan_tag` makes its whole list an error,** as one without an ID does.

### Ethernet and aggregate interfaces

```sh
scm firewalls network ethernet-interfaces create --name '$lan' --default-value ethernet1/2 --mtu 1500 --folder Texas
scm firewalls network ethernet-interfaces update '$wan' --pppoe-username office --pppoe-password-file password.txt --folder Texas
scm firewalls network aggregate-interfaces import --file bundles.yaml --dry-run
```

```yaml
- name: $bundle
  folder: Texas
  default_value: ae1
  layer3:
    ip:
      - name: 192.0.2.1/24
    lacp:
      enable: true
      mode: active
- name: $trunk
  folder: Texas
  layer2:
    vlan_tag: "100"
```

- **An interface has one kind:** `layer2` or `layer3`, and an Ethernet interface also `tap` or `aggregate_group`, the name of the aggregate interface that it is a part of. `--vlan-tag` and `--lldp-enable` belong to layer 2, and `--mtu`, `--management-profile` and the flags for PPPoE to layer 3.
- **Only a file changes the kind.** `update` refuses a flag for a layer that the interface does not have, because everything in the old one would go. `import` and `replace` do it, and a message says what goes.
- **Layer 3 has one of `ip`, `dhcp_client` and, for an Ethernet interface, `pppoe`.** The one takes the place of the other.
- **A message says what a change takes out:** an address, DHCP, PPPoE or a whole layer, with the addresses in it. The report of `import` and its `--dry-run` have it as `detail`.
- **The rules for `$`, `arp`, `vlan_object` and `ddns_config` are those of the other [interfaces](#interfaces).** Here they are inside `layer2` or `layer3`.
- **What has no flag comes from a file:** the addresses, DHCP, LACP, ARP entries, `poe`, `netflow_profile`, and `slot`, `adjust_tcp_mss`, `bonjour`, `ipv6`, `ndp_proxy`, `untagged_sub_interface` and the `lldp` of layer 3, which the vendor's documents do not have. `scm` does not notice a misspelled field there.

**The password for PPPoE is a secret,** and the rules for [keys](#keys) hold for it:

- It never shows, also not under a name that `scm` does not know in `pppoe`, and an export has `[redacted]` in its place. Take that line out before an import, or put the password in for a new interface.
- A change that says nothing of it keeps it, as long as the interface keeps PPPoE. A file for `replace` without `pppoe` takes PPPoE out with its password, and a message says so. `--pppoe-password-stdin`, `--pppoe-password-file` or a file gives another one. It cannot be null.
- If the service leaves it out, `scm` cannot read the interface yet, nor a list that has it. The error says so. After a change it also says that the interface may be saved all the same: look in the web interface.

### DHCP interfaces

```sh
scm firewalls network dhcp-interfaces create --name '$lan' --server-mode auto --ip-pool 192.0.2.10-192.0.2.99 --folder Texas
scm firewalls network dhcp-interfaces create --name '$branch' --relay-server 192.0.2.3 --relay-enabled true --folder Texas
```

```yaml
- name: $lan
  folder: Texas
  server:
    mode: auto
    ip_pool:
      - 192.0.2.10-192.0.2.99
    reserved:
      - name: 192.0.2.20
        mac: 00:00:5e:00:53:01
    option:
      gateway: 192.0.2.1
      lease:
        timeout: 720
```

- **The name is that of the interface.** `scm` does not check whether it is there.
- **It is a server or a relay.** Only a file puts the one in the place of the other, and a message says what goes. A lease is `unlimited: {}` or a `timeout` in minutes.
- **`--ip-pool` and `--relay-server` have the whole list.** Give the flag once for each. A message names what a change takes out, also if a file for `replace` leaves out the whole pool or all reserved addresses.
- **Reserved addresses and the options of the server come from a file.** `scm` does not check what is in them, such as `user_defined`, which the SDK does not name.
- **A relay needs at least one server.** The vendor's documents ask for `enabled` too, and `scm` does not. To turn a relay off, use `replace` with a file: a real tenant refused `update --relay-enabled false` with HTTP 400.

### Interface management profiles and DNS proxies

```sh
scm firewalls network interface-management-profiles create --file office.yaml --folder Texas
scm firewalls network interface-management-profiles update office --ssh false --folder Texas --dry-run
scm firewalls network dns-proxies create --name office --interface '$lan' --default-primary 192.0.2.3 --folder Texas
```

Every command worked with one real tenant on 2026-12-29, in a snippet and without a push. The service kept every field but `--interface` and `--default-inheritance`, which were not tried with an interface that is there. It drops a name that it does not know, such as one with hyphens, without an error.

- **In a file, every name has underscores,** such as `http_ocsp` and `domain_servers`. Any field that `scm` does not know is an error, also inside another one, and the error names the right one if there is one. An old backup has hyphens, so change them first. An item that already has such a field is not changed. `get` shows it with `--output json`.
- **The addresses that may use the services come only from a file.** Without `permitted_ip`, the profile limits nobody. Each address is an object with a `name`, in a list, and any other form is an error:

  ```yaml
  name: office
  https: true
  ssh: true
  ping: true
  permitted_ip:
    - name: 192.0.2.0/24
  ```

- **A changed or deleted management profile can cut you off.** An interface may then no longer answer to HTTPS, SSH or ping, which can be the way to the firewall itself. `scm` does not check which interfaces name a profile.
- **A DNS proxy needs `--default-primary`,** an address or `inherited`. Then `--default-inheritance` names the interface from which the servers come, such as `ethernet1/1`. `cache`, `cache.max_ttl` and `tcp_queries` each need `enabled`, so give `--cache-enabled` with `--cache-edns`, `--cache-max-ttl-enabled` with `--cache-max-ttl`, and `--tcp-queries-enabled` with `--tcp-max-pending-requests`.
- **The servers for single domains and the static entries come from a file,** which has each whole list:

  ```yaml
  name: office
  interface: [$lan]
  default:
    primary: 192.0.2.3
  domain_servers:
    - name: own
      domain_name: [example.com]
      primary: 192.0.2.4
  static_entries:
    - name: www
      domain: www.example.com
      address: [192.0.2.5]
  ```
- **If the service has another form than the SDK for a field that both name alike,** `scm` cannot read the item, nor a list that has it. The error names that cause.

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

## Routing of firewalls

These are only in `scm firewalls`. `scm sase network bgp-filtering-profiles` and the like are errors that name the right command. The [command reference](commands/firewalls.md) has every flag.

| Resource | What it is | Commands |
|---|---|---|
| `network bgp-address-family-profiles` | What BGP peers tell each other | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `network bgp-filtering-profiles` | Which routes BGP takes and passes on | the same |
| `network bgp-redistribution-profiles` | Which static, OSPF and connected routes BGP passes on | the same |
| `network route-access-lists` | Addresses whose routes are taken or refused | the same |
| `network route-prefix-lists` | Networks that a route may lead to | the same |
| `network bgp-route-maps` | Maps that choose and change BGP routes | the same |
| `network bgp-route-map-redistributions` | Maps for routes that go from one protocol to another | the same |
| `network logical-routers` | Logical routers with their routes, BGP and OSPF | the same |

```sh
scm firewalls network bgp-filtering-profiles create --name edge --inbound-route-map from-peers --folder Texas
scm firewalls network route-access-lists create --file offices.yaml --folder Texas
scm firewalls network logical-routers export default --folder Texas --to-file router.yaml
```

The lists of `route-access-lists` and `route-prefix-lists` come in one answer: a real tenant answered HTTP 500 when it was asked for a page. That answer does not say how many items there are, so **`scm` cannot notice if some are missing.** With `scm`, that of `route-prefix-lists` was only seen empty.

### BGP profiles, access lists and prefix lists

- **An address family profile comes from a file,** with its settings in `ipv4.unicast` and `ipv4.multicast`. Some are one of several objects, most of them empty, such as `next_hop: {self: {}}`. The new one takes the place of the old one, two at once are an error, and so is one that `scm` does not know, unless the profile has it already. These are `allowas_in`, `next_hop`, `remove_private_AS`, `send_community`, and `action` in `maximum_prefix`.
- **The flags of a filtering profile are only for IPv4 unicast.** Its description, `distribute_list` and `conditional_advertisement`, and all of `ipv4.multicast` come from a file. Multicast has filters of its own or `inherit: true`, not both. An `import` with the one takes out the other, and a message says if filters are gone.
- **An address family, a redistribution, a BGP authentication or an OSPF authentication profile cannot get another name:** the service answered `update --name` with HTTP 404.
- **A redistribution profile needs `ipv4`,** which comes from a file:

  ```yaml
  name: into-bgp
  ipv4:
    unicast:
      static:
        enable: true
        metric: 10
      connected:
        enable: true
  ```

- **The entries of an access list** come from a file, which has the whole list. The name of an entry is its number:

  ```yaml
  name: offices
  type:
    ipv4:
      ipv4_entry:
        - name: 10
          action: permit
          source_address:
            entry:
              address: 192.0.2.0
              wildcard: 0.0.0.255
  ```

  This is the form that the service takes. It refuses `address` and `wildcard` side by side without `entry`. For every address, `source_address` is `address: any`.
- **The entries of a prefix list** come from a file too, in `type.ipv4.ipv4_entry`. Their `name` is a whole number:

  ```yaml
  name: offices
  type:
    ipv4:
      ipv4_entry:
        - name: 10
          action: permit
          prefix:
            entry:
              network: 192.0.2.0/24
              less_than_or_equal: 28
        - name: 20
          action: deny
          prefix:
            network: any
  ```

  An old backup has `ipv4` at the top, which the service refuses. `scm` says so before it sends anything, and refuses every other field that it does not know. **A list needs at least one entry,** so `create` needs a file. Every command worked with one real tenant on 2026-12-29, in a snippet and without a push.
- **`scm` does not check whether the route maps and lists that a profile names are there.** The service refuses a filtering profile with one that is not.

### Route maps and logical routers

:::caution[Not tried on a firewall]

On 2026-12-29, these worked with one real tenant, in a snippet that nothing used. Nothing was pushed to a firewall.

- **Route maps:** every command.
- **Redistributions:** every command but `update`, from OSPF and connected or static routes to BGP, and from BGP to OSPF and `rib`. The three other ways were tried only with raw requests.
- **Logical routers:** `create`, `update --routing-stack`, `replace` and `delete`, for a router with a BGP peer and OSPF. `export` and `import` were not tried.

Begin in a snippet, with `--dry-run`.

:::

Flags set only the description of a route map or a redistribution, and `--routing-stack` of a router. All else comes from a file, and a list in it takes the place of the whole old one. The service drops a field that it does not know without an error, so **`scm` refuses each field that it does not know at that place,** also deep inside. It does not change an item that has such a field already.

**The entries of a route map** are in `route_map`. Their `name` is a whole number, and says the order:

```yaml
name: from-branches
route_map:
  - name: 10
    action: permit
    match:
      ipv4:
        address:
          prefix_list: branches
    set:
      local_preference: 200
      aspath_prepend: [65001, 65001]
```

**A redistribution** has one source, `bgp`, `ospf` or `connected_static`, and in it one target, `bgp`, `ospf` or `rib`:

```yaml
name: static-into-bgp
connected_static:
  bgp:
    route_map:
      - name: 10
        action: permit
        match:
          ipv4:
            address:
              prefix_list: branches
        set:
          aspath_prepend: [65001]
```

- **Routes from OSPF have `address` and `next_hop` directly in `match`,** without `ipv4` around them. The service drops `ipv4` there without an error, so `scm` refuses it. For the target `rib`, `set` has only `source_address`.
- **The numbers of `aspath_prepend` can come back as texts.** `65001` and `"65001"` are no difference for `scm`, so an `import` of an export is `unchanged`.
- **Another source or target takes the place of the old one,** with all its entries, and a message says so.

**A logical router** has everything in `vrf`:

```yaml
name: default
routing_stack: advanced
vrf:
  - name: default
    interface: ["$inside", "$outside"]
    routing_table:
      ip:
        static_route:
          - name: out
            destination: 0.0.0.0/0
            nexthop:
              ip_address: 192.0.2.1
```

:::danger[A router can cut off the firewall]

A change or a deletion of a router, or a new one with the same interface, can take the firewall off the network once it is pushed, and with it the firewall's own way to the management service. A change does not ask. Save the router with `export` first, and look at `--dry-run`: a message names the VRFs, interfaces, static routes, protocols, BGP peers, areas and everything else with entries or fields of its own that the change takes out. It does not name a single setting that goes or changes.

:::

- **To change one route,** use `export`, edit the file, and give it to `replace`.
- **A router has no `description`.** The service drops it without an error, so `scm` has no flag for it and refuses it in a file. Those of the entries inside, such as a route aggregation of BGP, are not meant.
- **The service adds `routing_stack` by itself.** If the file of `replace` does not have it, the router keeps its own.
- **`hold_time` and `keep_alive_interval` of a BGP peer** are whole numbers.
- **A password or an MD5 key of OSPF and a key of OSPFv3 stay if you say nothing of them.** The service shows each as an encrypted text, and `scm` sends that back. It finds a secret by the names of its profile and VRF, and an MD5 key also by its own.
  - One real tenant kept each secret then, but nobody has tried a sign-in with a neighbour: look at the neighbours after the first push. Of the keys in `ah` and `esp.authentication`, only those of `sha1` were tried.
  - A key of OSPFv3 is needed again if its profile has another `spi`, or if its algorithm is another one. A profile with another name needs its secret too.
  - A new router needs all its secrets in the file, or null where there is none.
- **Output has `[redacted]` for every secret.** It also has that for whatever is called `key`, and for each text in settings for signing in that `scm` does not know to be harmless.
- **`delete` asks first.** It does not check what still names the item.
- **An item without an ID,** such as one of the vendor's, makes the whole list an error.
