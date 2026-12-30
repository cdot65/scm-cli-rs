# Network, without its rules

Facts for release step 3, read on 2026-12-24. This file covers 27 resources: VPN, QoS profiles, zones, interfaces, DNS proxies and routing. The rules (`qos-rules`, `nat-rules`, `pbf-rules`) are in the area file of the rules.

**Sources.** Each fact names its place:

| Short form | What it is |
|---|---|
| `sdk:` | `scm-sdk-rs` at `origin/main` (2ac17b4) |
| `cfg:` | `sdk:crates/scm-sdk/src/scm_config.rs` |
| `net:` | `sdk:crates/scm-sdk/src/strata/network.rs` |
| `<name>.rs:` | A model in `sdk:crates/scm-sdk/src/models/strata_network/` |
| `spec:` | `sdk:contracts/vendor/pan-dev/fdd6556/openapi-specs/scm/config/sase/network/network-services.yaml` |
| `lr:` | `logical-routers/logical-routers-R3-v1.1.yaml` next to it |
| `vr:` | `vr-routing-profiles/vr-routing-profiles-R3-v1.1.yaml` next to it |
| `old:` | `docs-site/docs/reference/commands/strata.md` in prisma-airs-cli (0173ae1) |
| `oldsrc:` | A file in prisma-airs-cli |

**Only the old CLI says so** marks what no spec or SDK confirms. **UNKNOWN** marks what nobody has established. Nothing here was tried against the service.

## 1. Summary

| | |
|---|---|
| SDK feature | `strata-network` |
| Clients | 27 of the 30 in `strata/network.rs`, reached through `StrataClient` |
| Methods | All 27 have the same eight: `new`, `create`, `get`, `update`, `delete`, `list`, `list_all`, `fetch` (cfg:913-1025) |
| Host | `https://api.strata.paloaltonetworks.com` (cfg:15, spec:14-18) |
| Path | `/config/network/v1/<resource>`, and `/<id>` for one item |
| Sign-in | OAuth client credentials, sent as a bearer token (spec:8295). The token address in the spec is `/oauth2/access_token` (lr:251); the SDK uses `/am/oauth2/access_token` (cfg:19) |
| Paging | `limit` and `offset`. The answer has `data`, `offset`, `limit` and `total`. The service's default limit is 200; the SDK allows up to 5000 (cfg:33) |
| Container | `--folder`, `--snippet` or `--device`, for all 27 |
| Rulebase | None. The SDK refuses `position` for all 27 |
| Version of an item | None in the specs, so the last change wins (DESIGN section 3) |
| Order | None between items. The order inside a list, such as the entries of a route map, belongs to the item |

- The resources are alike in shape: five calls, the same container, the same paging, an ID and a name. One description per resource is enough for 26 of them. `logical-routers` differs by its size and its secrets.
- **The difficulty is not in the calls.** It is in the secrets (section 4), and in names and types of fields on which the SDK and the vendor's spec disagree (section 5.1).
- Only `ike-crypto-profiles` was ever created and deleted on a real tenant with the SDK, without a commit. The other resources were at most listed (sdk:docs/STRATA.md:121).

### Which domain

DESIGN section 2 (docs/DESIGN.md:18, 27) puts zones, interfaces, routing, NAT, PBF and DNS proxies under `firewalls` only, and shares "the VPN and QoS parts of network". Checked against the sources:

- **No source says that a resource is only for firewalls.** The specs have one API for all of them, in the vendor's folder `sase/network`, with the same container parameters and an old SASE host next to the current one (spec:14-18, lr:15-18). The SDK has one container rule for all 27 (net:110-660). So the line in DESIGN is a choice of ours, not a limit of the API.
- **VPN: right.** Service connections and remote networks of Prisma Access name an IPsec tunnel (`deployment/deployment-services.yaml`:2163, 2024, next to the folder `network` of the specs). The old guide makes the tunnels in the folders `Service Connections` and `Remote Networks` (oldsrc:docs-site/docs/getting-started/new-prisma-access-tenant.md:159-162, 262-266). That guide was never run on a real tenant (:14-20).
- **QoS: right for profiles.** A service connection and a site can name a QoS profile (`deployment-services.yaml`:2222-2227, 2474-2479).
- **Zones: doubtful.** The old guide says that Prisma Access already has the zones `trust` and `untrust`, and its security rules name them (new-prisma-access-tenant.md, "A security rule"). Only the old CLI says so. Who manages Prisma Access then needs at least `zones list`.
- **NAT: doubtful.** The spec says that `enabled_devices` of a NAT rule is "only available at container scope (Shared, Prisma Access, Mobile Users Container, All)" (spec:11047), so NAT rules can be in a Prisma Access folder. This is for the area of the rules to settle.
- **PBF: unclear.** The spec says only that `enabled_devices` is "not supported for the Prisma Access folder" (spec:14387). It says the same of QoS rules (spec:10007), which DESIGN shares.
- **Interfaces, DNS proxies, routing: no evidence either way.** The service takes interfaces of all kinds in the folder `Prisma Access` (2026-12-26). Whether they do anything there is UNKNOWN.
- **Not named in DESIGN at all:** `zone-protection-profiles`, `interface-management-profiles` and `dhcp-interfaces`. They follow zones and interfaces, so this file puts them under `firewalls`.

See decision D1.

## 2. Resources

For every row:

- **Old commands:** `list`, `get`, `create`, `update`, `delete`, `backup` and `load`, so 189 in all.
- **New verbs:** `list`, `get`, `create`, `update`, `replace`, `delete`, `export` and `import`.
- **What the API can do:** list, create, read, replace and delete. `update` and `replace` of `scm` are both the same PUT. No row has a move, a test or a bulk call.
- **Container:** `--folder`, `--snippet` or `--device`. The API takes a list without any of them, and so does the SDK. What such a list then has is UNKNOWN, so `scm` asks for a container.
- **Item:** by ID (a UUID) or by name. The API finds only by ID; `scm` looks up the name in the list of the container.

`Old` is the line of the old reference. `Spec` is the line of the path, then of the schema. `Model` is the type that `create` sends.

| Old command | New command, after `scm <domain>` | Domain today | SDK | Spec | Model | Notes |
|---|---|---|---|---|---|---|
| `strata network ike-crypto-profiles` (old:14812) | `network ike-crypto-profiles` | shared | `ike_crypto_profiles()` (net:110) | 1089/9122 | ike_crypto_profile.rs:382 | The only one that somebody created and deleted live (sdk:docs/STRATA.md:121) |
| `strata network ike-gateways` (old:15032) | `network ike-gateways` | shared | `ike_gateways()` (net:123) | 1250/9300 | ike_gateway.rs:826 | Secrets. Names the crypto profiles by name |
| `strata network ipsec-crypto-profiles` (old:15338) | `network ipsec-crypto-profiles` | shared | `ipsec_crypto_profiles()` (net:136) | 1460/9547 | ipsec_crypto_profile.rs:548 | ESP or AH. The container is at spec:9727-9760 |
| `strata network ipsec-tunnels` (old:15595) | `network ipsec-tunnels` | shared | `ipsec_tunnels()` (net:149) | 1621/9761 | ipsec_tunnel.rs:289 | Names gateways and a crypto profile by name |
| `strata network qos-profiles` (old:16549) | `network qos-profiles` | shared | `qos_profiles()` (net:188) | 1975/10135 | qos_profile.rs:144 | `qos-rules` is in the area file of the rules |
| `strata network zones` (old:15871) | `network zones` | decide (D1) | `security_zones()` (net:162) | 2136/10291 | security_zone.rs:519 | The SDK calls it `security_zones`; the path is `/zones` |
| `strata network zone-protection-profiles` (old:16179) | `network zone-protection-profiles` | firewalls | `zone_protection_profiles()` (net:175) | 2297/10399 | zone_protection_profile.rs:2081 | Named by zones |
| `strata network dns-proxies` (old:16997) | `network dns-proxies` | firewalls | `dns_proxies()` (net:236) | 7247/17540 | dns_proxy.rs:391 | Two spellings of its fields (5.1) |
| `strata network aggregate-interfaces` (old:17963) | `network aggregate-interfaces` | firewalls | `aggregate_interfaces()` (net:426) | 2623/11256 | aggregate_interface.rs:876 |  |
| `strata network ethernet-interfaces` (old:18455) | `network ethernet-interfaces` | firewalls | `ethernet_interfaces()` (net:439) | 2784/11598 | ethernet_interface.rs:1735 | Secret: the PPPoE password. The spec lists the read-only `id` as required |
| `strata network layer2-subinterfaces` (old:19075) | `network layer2-subinterfaces` | firewalls | `layer2_subinterfaces()` (net:452) | 2945/11899 | layer2_subinterface.rs:156 | `vlan_tag` is required |
| `strata network layer3-subinterfaces` (old:19278) | `network layer3-subinterfaces` | firewalls | `layer3_subinterfaces()` (net:465) | 3106/11961 | layer3_subinterface.rs:720 |  |
| `strata network loopback-interfaces` (old:19500) | `network loopback-interfaces` | firewalls | `loopback_interfaces()` (net:478) | 3267/12056 | loopback_interface.rs:430 | The name must start with `$` (5.6) |
| `strata network tunnel-interfaces` (old:19718) | `network tunnel-interfaces` | firewalls | `tunnel_interfaces()` (net:491) | 3589/12167 | tunnel_interface.rs:254 | `ipsec-tunnels` may name one (`tunnel_interface`, in the spec only) |
| `strata network vlan-interfaces` (old:19929) | `network vlan-interfaces` | firewalls | `vlan_interfaces()` (net:504) | 3750/12278 | vlan_interface.rs:731 |  |
| `strata network dhcp-interfaces` (old:18189) | `network dhcp-interfaces` | firewalls | `dhcp_interfaces()` (net:517) | 7086/17283 | dhcp_interface.rs:336 | A DHCP server or relay on an interface. Its name is that of the interface |
| `strata network interface-management-profiles` (old:18799) | `network interface-management-profiles` | firewalls | `interface_management_profiles()` (net:530) | 3428/12393 | interface_management_profile.rs:270 | Two spellings of its fields (5.1) |
| `strata network logical-routers` (old:20151) | `network logical-routers` | firewalls | `logical_routers()` (net:543) | lr:25/2492 | logical_router.rs:5959 | Secrets deep inside. Types in dispute (5.1). By far the largest item |
| `strata network bgp-address-family-profiles` (old:20411) | `network bgp-address-family-profiles` | firewalls | `bgp_address_family_profiles()` (net:556) | 3911/12481 | bgp_address_family_profile.rs:909 |  |
| `strata network bgp-auth-profiles` (old:20685) | `network bgp-auth-profiles` | firewalls | `bgp_auth_profiles()` (net:569) | 4072/12698 | bgp_auth_profile.rs:126 | Secret |
| `strata network bgp-filtering-profiles` (old:20889) | `network bgp-filtering-profiles` | firewalls | `bgp_filtering_profiles()` (net:582) | 4233/12749 | bgp_filtering_profile.rs:494 |  |
| `strata network bgp-redistribution-profiles` (old:21105) | `network bgp-redistribution-profiles` | firewalls | `bgp_redistribution_profiles()` (net:595) | 4394/12865 | bgp_redistribution_profile.rs:197 | `ipv4` is required |
| `strata network bgp-route-maps` (old:21310) | `network bgp-route-maps` | firewalls | `bgp_route_maps()` (net:608) | 4716/13814 | bgp_route_map.rs:126 | The name of an entry is a number. Types in dispute (5.1) |
| `strata network bgp-route-map-redistributions` (old:21511) | `network bgp-route-map-redistributions` | firewalls | `bgp_route_map_redistributions()` (net:621) | 4555/12961 | bgp_route_map_redistribution.rs:2868 | SDK and spec nest it differently (5.1) |
| `strata network ospf-auth-profiles` (old:21761) | `network ospf-auth-profiles` | firewalls | `ospf_auth_profiles()` (net:634) | 5038/14162 | ospf_auth_profile.rs:137 | Secrets: a password, or a list of MD5 keys |
| `strata network route-access-lists` (old:21979) | `network route-access-lists` | firewalls | `route_access_lists()` (net:647) | 5360/14433 | route_access_list.rs:137 |  |
| `strata network route-prefix-lists` (old:22183) | `network route-prefix-lists` | firewalls | `route_prefix_lists()` (net:660) | 5843/14759 | route_prefix_list.rs:137 | SDK and spec nest it differently (5.1) |

- The area keeps its short name `net` (DESIGN section 3, docs/DESIGN.md:54).
- The old CLI also took the singular of each name, and `security-zones`, `security-zone` and `zone` for `zones` (old:15846). `scm` has none of them.

**How each SDK method is used**

| Method | In `scm` |
|---|---|
| `list` | `list`, and to find a name for every other command. Use `list_by_offset(200)` |
| `get` | `get` by ID, and the read before each change |
| `create` | `create`, `import` |
| `update` | `update`, `replace`, `import` |
| `delete` | `delete` |
| `new` | Through the accessor of `StrataClient` |
| `list_all` | **Not used.** It stops at a short page even if `total` says that there is more (cfg:818ff) |
| `fetch` | **Not used.** If the service answers with a list in which nothing has the name, it returns the first item, which is another one (cfg:664) |

## 3. Actions and hand-written commands

- **None is needed for parity.** The old CLI has no action in this area, and neither has the SDK.
- **`ike-gateways:generate-ppk`** exists in the spec (spec:1412-1458), but not in the SDK or the old CLI. It takes a `folder` and a `length` (32 by default, at most 128) and answers with `key`, `length` and `generated_at`. The key is a new secret, so the command would need `--secret-output`. See D7.
- **What the vendor has and neither the SDK nor the old CLI:**
  - match lists for config, GlobalProtect, HIP, IP-tag, system and User-ID (spec:123-1088)
  - `link-tags` (spec:4877), `route-community-lists` (:5521), `route-path-access-lists` (:5682)
  - `auto-vpn-clusters`, `-monitor`, `-push`, `-settings` (:6004-6224)
  - five kinds of SD-WAN profiles and rules (:6281-6925)
  - `remote-networks-license-info` (:7408), `lldp-profiles` (:7444), network packet broker profiles and rules (:7605, :7761), `gre-tunnels` (:7917), `gp-tunnel-settings` (:8078)
  - virtual-router profiles for BGP, OSPF and OSPFv3 authentication, BFD and redistribution (vr:39-1007)

  `scm` reaches services only through the SDK, so these wait for it (D7).

## 4. Secrets

**Settled by live checks on 2026-12-28 and 2026-12-29 (#309):** the pre-shared key of an IKE gateway, the secret of a BGP and the password and MD5 keys of an OSPF authentication profile, and the PPPoE password come back as an encrypted text beginning with `-AQ==`, and the service takes that back for the same secret. `scm` sends it back for these. The secrets inside a logical router behave the same, and `scm` sends them back too: the MD5 key, the `password` of OSPF, and of OSPFv3 `ah.sha1.key`, `esp.authentication.sha1.key` and `esp.encryption.key`. The keys of its other algorithms were not tried, and are treated alike. No sign-in with a neighbour was tried. For post-quantum keys and dynamic DNS it is still not known. The rest of this section is what was known before.

**What the service sends back was UNKNOWN for every secret of this area.** The specs mark some with `format: password` and say nothing about the answer. Only the virtual-router profiles, which are not in the SDK, say "Returned encrypted" (vr:1236, 1462).

| Resource | Place | In the spec | Known to the SDK as a field | Hidden by its name alone |
|---|---|---|---|---|
| `ike-gateways` | `/authentication/pre_shared_key/key` | spec:9338, `format: password` | Yes, and required in an answer (ike_gateway.rs:1956) | Yes |
| `ike-gateways` | `/protocol/ikev2/pq_ppk/keys/*/key`, a post-quantum key | spec:9436, "PPK secret value (hex-encoded)" | **No** | **No** |
| `ethernet-interfaces` | `/layer3/pppoe/password` | spec:11736 | Yes, and required in an answer (ethernet_interface.rs:1053) | Yes |
| `bgp-auth-profiles` | `/secret` | spec:12711 | Yes | Yes |
| `ospf-auth-profiles` | `/password` | spec:14182 | Yes | Yes |
| `ospf-auth-profiles` | `/md5/*/key` | spec:14206, `format: password` | Yes | **No** |
| `logical-routers` | `/vrf/*/ospf/auth_profile/*/password` | lr:1477 | Yes (logical_router.rs:6951) | Yes |
| `logical-routers` | `/vrf/*/ospf/auth_profile/*/md5/*/key` | lr:1487 | Yes | **No** |
| `logical-routers` | `/vrf/*/ospfv3/auth_profile/*/esp/authentication/*/key` | lr:1782-1807 | **No**, all of `ospfv3` is open | Not reliably |
| `logical-routers` | `/vrf/*/ospfv3/auth_profile/*/esp/encryption/key` | lr:1816 | **No** | Not reliably |
| `logical-routers` | `/vrf/*/ospfv3/auth_profile/*/ah/**` | lr:1820, free properties, "same algorithm options as ESP authentication" | **No** | Not reliably |
| Interfaces with `ddns_config` (aggregate, ethernet, layer 3 sub, VLAN) | `…/ddns_config/ddns_vendor_config` | spec:11594, a text described only as "DDNS vendor" | Yes | No. Whether it can hold a credential is UNKNOWN |

- "Hidden by its name alone" is what `crates/scm-cli/src/resource/guess.rs` does without a description. `key` says nothing, so the field around it counts, and `md5` or `keys` says nothing of a secret either. **Each place in this table therefore needs its own rule** (`secret_at`), and a test.
- **Other `authentication` fields in a logical router** are texts that seem to name a profile (lr:967, 1501, 1660, 1943, 2262). The spec does not say so. `auth_profile` of RIP is "Reference to a rip-auth-profile name" (lr:1911), so it is no secret. A schema for RIP secrets is in the file (lr:373), but no path uses it.
- **Encrypted is not masked.** If the service sends back an encrypted text, it does not look like a mask, so `scm` would send it back with an `update`. Whether the service then keeps the key or stores the encrypted text as the new key is UNKNOWN. The second would cut a VPN without an error.
- **If the service leaves the key out,** the SDK cannot read the gateway, and with it the whole page: `key` and `password` are required in the types of the answers. `list` would then fail for every gateway in the folder.
- **Short secrets:** `scm` refuses a secret with fewer than 4 characters (docs/DESIGN.md:1413). The specs have no least length.
- **Old exports** hold what the service sent, with no hiding at all (oldsrc:src/strata/bulk.rs:71). The migration page should say that such a file may have pre-shared keys in it.

**Rule until a live check has settled it:** hide every place in the table, and do not send back what the service returned for it, but for the four above. An `update` of such an item then insists on the secret (D2).

## 5. Quirks that lose data or mislead

### 5.1 The SDK and the spec disagree on names and types

This is the largest risk of the area. Two things can go wrong if the service does as the spec says:

- **Another name:** the typed fields of the SDK are empty, and a change with a flag adds a second field with a name that the service does not know.
- **Another type:** the SDK cannot read the item, and with it the whole page of the list.

**Names**

| Resource | SDK and old CLI | Vendor's spec |
|---|---|---|
| `dns-proxies` | `domain-servers`, `static-entries`, `tcp-queries`, `udp-queries`, `cache-edns`, `max-ttl`, `time-to-live` (dns_proxy.rs:18-34, 217-221, 312) | The same with underscores (spec:17540ff). Its own list of required fields says `domain-name`, and the field is `domain_name` |
| `interface-management-profiles` | `http-ocsp`, `permitted-ip`, `response-pages`, `userid-service`, `userid-syslog-listener-ssl`, `-udp` (interface_management_profile.rs:18-42), and `snmp` | The same with underscores (spec:12393ff), and no `snmp` |
| `route-prefix-lists` | `ipv4` at the top (route_prefix_list.rs:137) | `type.ipv4.ipv4_entry` (spec:14759ff) |
| `bgp-route-map-redistributions` | `ipv4` inside the `match` and `set` of some targets | Not there (spec:12961ff) |

**Types**

| Resource | Field | SDK and old CLI | Vendor's spec |
|---|---|---|---|
| `interface-management-profiles` | The permitted addresses | A list of texts (interface_management_profile.rs:25) | A list of objects with a `name` (spec:12436) |
| `bgp-route-maps` | `match.ipv4.address`, `next_hop`, `route_source` | A text (bgp_route_map.rs:551-555) | An object, with an access list and a prefix list |
| `bgp-route-maps` | `set.aspath_prepend`, `aspath_exclude` | A text (bgp_route_map.rs:772-774) | A list |
| `bgp-route-map-redistributions` | The same fields of `match`, and `aspath_prepend` | A text (bgp_route_map_redistribution.rs:206-210, 2108, 2640) | An object, and a list |
| `logical-routers` | `hold_time` and `keep_alive_interval` of a BGP peer | A text (logical_router.rs:1821-1827) | A whole number |
| `logical-routers` | The key ID in `ospf.auth_profile[].md5[].name` | A text (logical_router.rs:8088) | A whole number (lr:1484) |

These two tables come from comparing the SDK's types with the schemas by a script. It compared names and kinds of values, not the allowed words or numbers.

**Settled for the most part on 2026-12-28** (scm-sdk-rs #35): the specification is right in all that raw requests tried. The SDK has its names and types since 0.14.0, and all six can be changed (#351). The tables show the SDK before that. Until then this was open:

Which form the service takes is UNKNOWN. The old CLI sends the hyphens (oldsrc:src/commands/strata/network/core.rs:2154, 2256), but nobody recorded that it works. A read settles both tables, if the tenant has such items. For the types, the SDK itself cannot be the reader, because it would only say that it cannot decode the answer.

### 5.2 Fields that only one side has

The SDK keeps a field that it does not know and sends it again, so an `update` does not lose it. But nobody checks it, and its secrets are not marked.

- **Only in the spec:**
  - IKE and IPsec: `ake` of both crypto profiles; `ipv6`, `local_address`, `pq_ppk`, `pq_kem` and `ikev2_fragment` of a gateway; `ipv6` and `tunnel_interface` of a tunnel
  - interfaces: `netflow_profile`, `vlan_object` and `aggregate_group`; `ipv6` of a tunnel interface; `anycast`, `prefix` and `interface_id` in the IPv6 of a loopback; `server.option.user_defined` of DHCP
  - BGP: `description`, `exist_map` and `non_exist_map` of a filtering profile; `description` and the IPv4 matches of a route map
  - logical routers: `description` (which the service drops without an error, seen on 2026-12-29, so `scm` refuses it), `snippet_location`, `override`, and many fields of a `vrf`
- **Only in the SDK:** `dos_profile` and `dos_log_setting` of a zone; `slot`, and in `layer3` `adjust_tcp_mss`, `bonjour`, `ipv6`, `lldp`, `ndp_proxy` and `untagged_sub_interface` of an Ethernet interface; `routing_stack` of a logical router.
- **Open objects in the SDK,** where a wrong key is found only by the service: the lifetimes of IPsec, the bandwidths of QoS, `ipv6` of zone protection, and `ospfv3` and `multicast` of a logical router.
- **No difference in names or types:** `bgp-address-family-profiles`, `bgp-auth-profiles`, `bgp-redistribution-profiles`, `ospf-auth-profiles`, `route-access-lists`.

### 5.3 A change sends the whole item

- There is only PUT, and its body has the schema of POST. The SDK sends what it gets, without `id` (cfg:551).
- **Whether PUT forgets what is left out** is not in any spec. It does for every kind that was looked at (2026-12-26). `scm` reads the item and sends all of it, so an `update` is safe either way.
- Items have no version, so two changes at once lose one of them. That is worst for `logical-routers`: a static route and a BGP peer are parts of one item.
- **Lists are replaced as a whole.** `--ip` in `update` gives the new list. The old `--add-ip` added one. Somebody who types the new flag by habit loses the other addresses. See section 6.

### 5.4 Read-only fields

- `id` everywhere. The spec of `ethernet-interfaces` lists it as required all the same (spec:11598), and so do the SDK's types for `update`.
- `folder`, `snippet` and `device` are `readOnly` in the spec of logical routers (lr:2600ff), although `create` needs one. Whether an item can move to another container is UNKNOWN. `scm` does not offer it.
- The spec does not say what `override` and `snippet_location` of a logical router mean. UNKNOWN.

### 5.5 Fields that exclude each other

| Resource | At most one of |
|---|---|
| All | `folder`, `snippet`, `device` |
| `ike-crypto-profiles`, `ipsec-crypto-profiles` | A lifetime in `seconds`, `minutes`, `hours` or `days`; for IPsec also a size in `kb`, `mb`, `gb` or `tb` |
| `ipsec-crypto-profiles` | `esp`, `ah` |
| `ike-gateways` | `pre_shared_key`, `certificate`; `ip`, `fqdn`, `dynamic` of the peer |
| `ipsec-tunnels` | The protocol of a proxy ID: `number`, `tcp`, `udp` |
| `qos-profiles` | `mbps`, `percentage` |
| `zones` | `tap`, `virtual_wire`, `layer2`, `layer3`, `tunnel`, `external` |
| `zone-protection-profiles` | SYN flood: `red`, `syn_cookies`; the action of a scan; `ipv4`, `ipv6` of a white list entry |
| Interfaces | `tap`, `layer2`, `layer3`; in layer 3 a fixed address, DHCP or PPPoE; `vlan_tag`, `vlan_object` |
| `dhcp-interfaces` | `server`, `relay`; `unlimited`, `timeout` of a lease |
| `ospf-auth-profiles` | `password`, `md5` |
| BGP and redistribution profiles | The kind of next hop, private AS, community and action of a prefix limit; the target of a redistribution |

- An `update` with a flag for one form must remove the others, or the item has two. `Field::one_of` does it for the fields that the description names. So each form must be named, also one that only a file can say, such as `tunnel` of a zone (section 7).
- **An empty part can stay behind.** `scm` removes a field, not the object around it (`crates/scm-cli/src/resource/item.rs`, `remove`). After a change from a pre-shared key to a certificate, `pre_shared_key: {}` would stay, and the SDK then refuses the item.

### 5.6 Names and references

- **References are names, not IDs:** crypto profiles, gateways, interface management profiles, zone protection profiles, route maps, prefix lists. `refers_to` of the shared implementation finds only IDs. The service refuses a filtering profile that names a route map or an access list that is not there (2026-12-26). For the others here nobody has looked. For what follows a rename, see [objects](objects-and-identity.md), section 10.
- **An interface is named by a variable.** The name of a loopback interface must match `^\$[a-zA-Z\d\-_\. ]+$`, and `default_value` is the real one, such as `loopback.123` (spec:12056ff). Tunnel and VLAN interfaces have the same `default_value`, but no pattern for the name. In a shell `$` needs single quotes: `get '$loop'`. Without them the shell sends an empty text or another one. Examples and the skill must use quotes.
- `ike-gateways` and `ipsec-tunnels` allow 63 characters in a name, `qos-profiles` 31, `dns-proxies` 31.

### 5.7 Inherited and predefined items

- The lists of QoS, NAT and PBF rules also have entries that are the places of snippets: [security-and-rules](security-and-rules.md), 5.6.
- An item says in which container it is. A list of a folder also has what the folder inherits: seen for objects of a real tenant ([foundation-changes](foundation-changes.md), section 10). For this area nobody has looked, and no spec says it.
- The old `backup` wrote inherited items too, and its `load` then made copies of them in the folder. `export` leaves them out. Only the old CLI's code shows this (oldsrc:src/strata/bulk.rs).
- Which predefined items there are, such as crypto profiles called `default`, in which container they show, and whether they can be changed is UNKNOWN.

### 5.8 Paging that can end early

- **A bare list is taken for everything.** If the service answers with a plain list, or with one item instead of a list, the SDK reports its length as `total` (cfg:772ff). `scm` cannot tell a cut answer from a whole one.
- `total` is optional in the SDK. Without it, `list_by_offset` reads on until a page is empty. That is not safe here: the SDK reads an answer without `data` as an empty page too (cfg:388). So all of shared configuration has one rule: an answer without a `total` is an error ([ARCHITECTURE](../ARCHITECTURE.md), section 4). Every list of objects of a real tenant had one. Here two came as a bare list (section 10).
- **One item that the SDK cannot read breaks the whole list,** because the page is decoded at once. Fields required in answers, besides the secrets of section 4: `authentication`, `protocol` and `peer_address` of a gateway, `lifetime` of an IPsec profile, `vlan_tag` of a layer 2 subinterface, `default.primary` of a DNS proxy, `relay.ip.server` of DHCP, and the name of a route map entry.

### 5.9 Nothing is live until a commit

`create`, `update` and `delete` change only the candidate configuration. The message after a change should say so, in the same words as for objects and rules.

## 6. Old to new commands

All old commands begin with `airs strata network`, or `airs strata net`. All new ones begin with `scm firewalls network`, and for the shared ones also with `scm sase network`.

### Every resource

| Old | New |
|---|---|
| `<resource> list` | The same |
| `<resource> get <item>` | The same |
| `<resource> create` | The same |
| `<resource> update <item>` | The same, or `replace <item> --file` |
| `<resource> delete <item>` | The same |
| `<resource> backup` | `<resource> export` |
| `<resource> load` | `<resource> import` |

This holds for all 27: `ike-crypto-profiles`, `ike-gateways`, `ipsec-crypto-profiles`, `ipsec-tunnels`, `qos-profiles`, `zones`, `zone-protection-profiles`, `dns-proxies`, `aggregate-interfaces`, `ethernet-interfaces`, `layer2-subinterfaces`, `layer3-subinterfaces`, `loopback-interfaces`, `tunnel-interfaces`, `vlan-interfaces`, `dhcp-interfaces`, `interface-management-profiles`, `logical-routers`, `bgp-address-family-profiles`, `bgp-auth-profiles`, `bgp-filtering-profiles`, `bgp-redistribution-profiles`, `bgp-route-maps`, `bgp-route-map-redistributions`, `ospf-auth-profiles`, `route-access-lists`, `route-prefix-lists`.

### Flags that every resource had

| Old flag | New | What is different |
|---|---|---|
| `--folder`, `--snippet`, `--device` | The same | `strataDefaultFolder` of a tenant filled in a folder. Whether `scm` has a default is for all of shared configuration to settle |
| `list --limit <n>` | `--limit <n>` | The old one is the size of a page, 1 to 5000. The new one is how many items you get, 100 by default |
| `list --all` | `--all` | |
| `list --offset <n>` | `--offset <n>` | Counts the items that pass the filters |
| `list --name <text>` | `--name <text>` | The whole name. The old one went to the service; how that compares is UNKNOWN. For a part of a name use `--search` |
| `list --exact-match` | None | It was to leave out inherited items (old:14831) and did nothing: the SDK never sends it (cfg:348). It was not about `--name` |
| `list --exclude-folder`, `--exclude-snippet`, `--exclude-device` | None | They did nothing either, for the same reason |
| `create --file` with flags | `--file` or flags | Not both. Put into the file what the flags said |
| `update --file` | `replace --file`, or `import` | The old `update` laid the top level of the file over the item. `replace` forgets what the file leaves out |
| `--set`, `--set-string` | None | A flag of its own, or a file |
| `--clear <path>`, `--clear-<field>` | None | `replace` with a file that leaves the field out |
| `--add-<field>`, `--remove-<field>` | None | The field's own flag gives the **whole** new list. For one more or one less, use `export`, change the file, then `replace` |
| `delete --force` | The same | |
| `backup --file` | `export --to-file` | `export` leaves out what the container inherits, and hides secrets |
| `backup --format yaml\|json` | `--output json` | YAML is the default |
| `backup --force` | `export --force` | |
| `load --file` | `import --file` | An old file has its items in an object such as `ike_gateways:`. `import` takes a list (D6) |
| `load --dry-run` | `import --dry-run` | Reads what is there and says what would happen |
| `load --on-conflict error\|skip\|update` | `import --if-exists fail\|skip\|update` (#363) | Without the flag, `import` updates what differs and leaves alone what is equal. The old default was to stop at the first item that was there |

Changes also have `--dry-run` now, which the old CLI had only for `load`.

### Flags of each resource

- **Stays a flag:** as proposed; the final names follow the fields.
- **Only in a file:** objects, lists of objects, and what 5.1 leaves open.
- **Update only:** the old flags that only `update` had. All of them are gone; see the table above.
- `--ip` stands for a list of objects with a `name` (StaticIpEntry in the SDK), for every interface.
- `--name` is in all of them, for `create` and `update`. The lines are those of `create` and `update` in the old reference.

| Resource | Stays a flag | Only in a file | Update only, all gone | Notes |
|---|---|---|---|---|
| `ike-crypto-profiles` (old:14859, 14890) | `--dh-group` `--encryption` `--hash` `--authentication-multiple` `--lifetime-seconds` `--lifetime-minutes` `--lifetime-hours` `--lifetime-days` | none | `--add-dh-group` `--remove-dh-group` `--add-encryption` `--remove-encryption` `--add-hash` `--remove-hash` `--clear-authentication-multiple` `--clear-lifetime` |  |
| `ike-gateways` (old:15079, 15155) | `--pre-shared-key-stdin` `--pre-shared-key-file` `--peer-ip` `--peer-fqdn` `--ike-version` `--ikev1-crypto-profile` `--ikev2-crypto-profile` `--local-id-type` `--local-id` `--peer-id-type` `--peer-id` `--nat-traversal` `--passive-mode` `--fragmentation` | `--certificate-auth` `--peer-dynamic` `--ikev1-dpd` `--ikev2-dpd` | `--clear-local-id` `--clear-peer-id` | `--pre-shared-key` and `--pre-shared-key-prompt` are gone |
| `ipsec-crypto-profiles` (old:15385, 15420) | `--esp-encryption` `--esp-authentication` `--dh-group` `--lifetime-seconds` `--lifetime-minutes` `--lifetime-hours` `--lifetime-days` `--lifesize-kb` `--lifesize-mb` `--lifesize-gb` `--lifesize-tb` | `--ah-authentication` | `--add-esp-encryption` `--remove-esp-encryption` `--add-esp-authentication` `--remove-esp-authentication` `--clear-dh-group` `--clear-lifesize` | AH takes the place of all of ESP, which flags cannot say |
| `ipsec-tunnels` (old:15642, 15698) | `--ike-gateway` `--ipsec-crypto-profile` `--anti-replay` `--copy-tos` `--enable-gre-encapsulation` `--monitor-destination-ip` `--monitor-enable` `--monitor-proxy-id` | `--proxy-id` `--proxy-id-v6` | `--add-proxy-id` `--remove-proxy-id` `--clear-proxy-ids` `--add-proxy-id-v6` `--remove-proxy-id-v6` `--clear-proxy-ids-v6` `--clear-tunnel-monitor` | `--ike-gateway` makes the list `auto_key.ike_gateway` of objects with a `name`, so it needs code of its own or a file |
| `qos-profiles` (old:16596, 16621) | none | `--aggregate-bandwidth` `--class-bandwidth-type` | `--clear-aggregate-bandwidth` `--clear-class-bandwidth-type` | The SDK leaves both open, so a wrong key in a file is only found by the service |
| `zones` (old:15918, 15988) | `--layer3` `--layer2` `--virtual-wire` `--tap` `--external` `--zone-protection-profile` `--packet-buffer-protection` `--log-setting` `--enable-user-identification` `--enable-device-identification` `--dos-profile` `--dos-log-setting` `--user-acl-include` `--user-acl-exclude` `--device-acl-include` `--device-acl-exclude` | `--tunnel` | `--add-layer3` `--remove-layer3` `--clear-layer3` `--add-layer2` `--remove-layer2` `--clear-layer2` `--clear-zone-protection-profile` `--clear-log-setting` `--clear-dos-profile` | `network.tunnel` is an empty object |
| `zone-protection-profiles` (old:16226, 16328) | `--description` `--asymmetric-path` `--mptcp-option-strip` `--reject-non-syn-tcp` `--discard-icmp-embedded-error` `--fragmented-traffic-discard` `--icmp-frag-discard` `--icmp-large-packet-discard` `--icmp-ping-zero-id-discard` `--loose-source-routing-discard` `--malformed-option-discard` `--mismatched-overlapping-tcp-segment-discard` `--record-route-discard` `--security-discard` `--spoofed-ip-discard` `--stream-id-discard` `--strict-ip-check` `--strict-source-routing-discard` `--suppress-icmp-needfrag` `--suppress-icmp-timeexceeded` `--tcp-fast-open-and-data-strip` `--tcp-handshake-discard` `--tcp-syn-with-data-discard` `--tcp-synack-with-data-discard` `--tcp-timestamp-strip` `--timestamp-discard` `--unknown-option-discard` | `--flood` `--scan` `--scan-white-list` `--l2-sec-group-tag-protection` `--non-ip-protocol` `--ipv6` | `--clear-description` `--clear-flood` `--add-scan` `--remove-scan` `--clear-scans` `--add-scan-white-list` `--remove-scan-white-list` `--clear-scan-white-list` |  |
| `dns-proxies` (old:17044, 17110) | `--enabled` `--interface` `--default-primary` `--default-secondary` `--cache-enabled` | `--default-inheritance` `--cache-edns` `--cache-max-ttl-enabled` `--cache-max-ttl` `--domain-server` `--static-entry` `--tcp-queries-enabled` `--tcp-max-pending-requests` `--udp-attempts` `--udp-interval` | `--add-interface` `--remove-interface` `--clear-interfaces` `--add-domain-server` `--remove-domain-server` `--clear-domain-servers` `--add-static-entry` `--remove-static-entry` `--clear-static-entries` | Built with #351. The two lists of objects come from a file |
| `aggregate-interfaces` (old:18010, 18044) | `--comment` `--default-value` `--ip` `--mtu` `--management-profile` `--vlan-tag` | `--mode` `--lacp` `--arp` `--dhcp-client` `--ddns-config` | `--clear-comment` `--add-ip` `--remove-ip` `--clear-ips` `--clear-management-profile` `--add-arp` `--remove-arp` `--clear-arp` | `--mode` is said by the object that the file has |
| `ethernet-interfaces` (old:18502, 18590) | `--comment` `--default-value` `--link-speed` `--link-duplex` `--link-state` `--slot` `--ip` `--mtu` `--management-profile` `--vlan-tag` `--lldp-enable` `--untagged-sub-interface` `--bonjour-enable` `--ndp-proxy-enabled` `--pppoe-password-stdin` `--pppoe-password-file` | `--mode` `--arp` `--dhcp-client` `--ddns-config` `--ipv6` `--poe` `--adjust-tcp-mss` `--pppoe` | `--clear-comment` `--add-ip` `--remove-ip` `--clear-ips` `--clear-management-profile` `--add-arp` `--remove-arp` `--clear-arp` `--clear-pppoe` | `--pppoe-password` and `--pppoe-password-prompt` are gone. The password also needs `--pppoe-username`, which is new |
| `layer2-subinterfaces` (old:19122, 19148) | `--vlan-tag` `--parent-interface` `--comment` | none | `--clear-comment` |  |
| `layer3-subinterfaces` (old:19325, 19357) | `--parent-interface` `--tag` `--comment` `--ip` `--mtu` `--management-profile` | `--arp` `--dhcp-client` `--ddns-config` | `--clear-comment` `--add-ip` `--remove-ip` `--clear-ips` `--clear-management-profile` `--add-arp` `--remove-arp` `--clear-arp` |  |
| `loopback-interfaces` (old:19547, 19577) | `--comment` `--default-value` `--ip` `--mtu` `--management-profile` `--ipv6-enabled` | `--ipv6-address` | `--clear-comment` `--add-ip` `--remove-ip` `--clear-ips` `--clear-management-profile` `--add-ipv6-address` `--remove-ipv6-address` `--clear-ipv6` |  |
| `tunnel-interfaces` (old:19765, 19793) | `--comment` `--default-value` `--ip` `--mtu` `--management-profile` | none | `--clear-comment` `--add-ip` `--remove-ip` `--clear-ips` `--clear-management-profile` |  |
| `vlan-interfaces` (old:19976, 20008) | `--comment` `--default-value` `--vlan-tag` `--ip` `--mtu` `--management-profile` | `--arp` `--dhcp-client` `--ddns-config` | `--clear-comment` `--add-ip` `--remove-ip` `--clear-ips` `--clear-management-profile` `--add-arp` `--remove-arp` `--clear-arp` |  |
| `dhcp-interfaces` (old:18236, 18286) | `--server-mode` `--ip-pool` `--probe-ip` `--relay-server` `--relay-enabled` | `--reserved` `--server-option` | `--add-ip-pool` `--remove-ip-pool` `--clear-ip-pools` `--add-reserved` `--remove-reserved` `--clear-reserved` `--add-relay-server` `--remove-relay-server` | Server or relay, not both |
| `interface-management-profiles` (old:18846, 18906) | `--http` `--https` `--ping` `--ssh` `--telnet` `--snmp` | `--http-ocsp` `--response-pages` `--userid-service` `--userid-syslog-listener-ssl` `--userid-syslog-listener-udp` `--permitted-ip` | `--add-permitted-ip` `--remove-permitted-ip` `--clear-permitted-ips` | Built with #351. The permitted addresses are objects, so they come from a file. The spec does not have `snmp`, but the service keeps it |
| `logical-routers` (old:20198, 20248) | `--routing-stack` | `--vrf` `--default-vrf-interface` `--static-route` `--bgp` `--ospf` `--ecmp` | `--add-vrf` `--remove-vrf` `--clear-vrfs` `--add-default-vrf-interface` `--remove-default-vrf-interface` `--add-static-route` `--remove-static-route` | The old `update` lacks `--default-vrf-interface` and `--static-route`, and has `--add-` and `--remove-` forms for them |
| `bgp-address-family-profiles` (old:20458, 20520) | none | `--ipv4-unicast` `--ipv4-multicast` `--enable` `--as-override` `--default-originate` `--default-originate-map` `--route-reflector-client` `--soft-reconfig` `--next-hop` `--remove-private-as` `--send-community` `--maximum-prefix-num` `--maximum-prefix-threshold` | none | The old short flags touch only `ipv4.unicast` |
| `bgp-auth-profiles` (old:20732, 20759) | `--secret-stdin` `--secret-file` | none | none | `--secret` and `--secret-prompt` are gone |
| `bgp-filtering-profiles` (old:20936, 20969) | `--inbound-route-map` `--outbound-route-map` `--inbound-prefix-list` `--outbound-prefix-list` `--inbound-filter-list` `--outbound-filter-list` `--unsuppress-map` | `--ipv4-unicast` `--ipv4-multicast` `--multicast-inherit` | none | The flags touch only `ipv4.unicast`, and help must say so |
| `bgp-redistribution-profiles` (old:21152, 21178) | none | `--connected` `--static-routes` `--ospf` | `--clear-connected` `--clear-static-routes` `--clear-ospf` |  |
| `bgp-route-maps` (old:21357, 21381) | none | `--entry` | `--add-entry` `--remove-entry` `--clear-entries` | Two types in dispute (5.1) |
| `bgp-route-map-redistributions` (old:21558, 21608) | none | `--bgp-to-ospf` `--bgp-to-rib` `--connected-static-to-bgp` `--connected-static-to-ospf` `--connected-static-to-rib` `--ospf-to-bgp` `--ospf-to-rib` | none |  |
| `ospf-auth-profiles` (old:21808, 21840) | `--password-stdin` `--password-file` | `--md5` `--md5-key-stdin` `--md5-key-file` | `--clear-password` `--add-md5` `--remove-md5` `--clear-md5` | `--password`, `--password-prompt`, `--md5-key` and `--md5-key-prompt` are gone. The file then has the keys in clear |
| `route-access-lists` (old:22026, 22051) | `--description` | `--entry` | `--clear-description` `--add-entry` `--remove-entry` `--clear-entries` |  |
| `route-prefix-lists` (old:22230, 22255) | `--description` | `--entry` | `--clear-description` `--add-entry` `--remove-entry` `--clear-entries` |  |

### Secrets on the command line

`--pre-shared-key`, `--pppoe-password`, `--secret`, `--password` and `--md5-key` took the secret itself, with a warning. `scm` does not, because other users can see it. `--…-stdin` and `--…-file` are there instead. The `--…-prompt` forms are gone: in this area `scm` asks for nothing but a confirmation.

### Other old commands

`airs workflows strata-deploy` also writes these resources. It becomes `scm workflows deploy`, which is not part of this area.

## 7. What the shared implementation cannot express

| What | Needed for | Proposal |
|---|---|---|
| One description under two domains | VPN, QoS profiles, and more after D1 | A function that both domains call, as ADR 0005 has it. Not specific to this area |
| A form that only a file can say, in a group with fields that have flags | `tunnel` of a zone, `ah`, `dynamic`, `certificate` | `only_in_file` with `one_of`. By reading the code (`drop_others` in `resource/run.rs`) this works, but no resource does it yet, so prove it with a test |
| Removing the empty object around a field that was dropped | `pre_shared_key: {}` (5.5) | When `one_of` drops a field, drop its parent too if that is empty |
| A flag for a list of objects that only have a `name` | `--ip` of every interface, `--ike-gateway`, and perhaps `--permitted-ip` | `[{name: a}, {name: b}]` from a list of texts. Useful for objects and rules as well. Else these go into a file |
| A secret of which nobody knows whether it can be sent back | All of section 4 | `WhenUnchanged::Refuse` does this. `SendBackEncrypted` for those that a live check settled (#309) |
| Two pairs of flags that only make sense together | `--local-id-type` with `--local-id`, `--peer-id-type` with `--peer-id` | A check in `prepare` |
| References by name | 5.6 | Leave them to the service at first. A look-up needs the container and what it inherits |
| Hiding what is under an open object | `ospfv3`, `pq_ppk` | `secret_at` with `*` and `**` may be enough, because it works on JSON. To be proven by a test |

Nothing else needs a command written by hand. `shared/objects/addresses.rs` and `shared/security/rules.rs` in `crates/scm-cli/src` already have such calls, from the macros in `shared/calls.rs`, such as `rule_calls!` and `move_call!`.

## 8. Decisions needed

**For the maintainer**

| | Question | Recommended | Why |
|---|---|---|---|
| D1 | Which resources are also under `sase`? | VPN and QoS profiles, as DESIGN says, **and `zones`**. The rest stays under `firewalls`, and `scm sase network <resource>` names the `firewalls` form in its error | A Prisma Access tenant has zones, and its rules name them. For the rest nobody knows a use. Adding a resource to `sase` later breaks nothing; taking one away does. The other way is all of `network` in both, which the API allows |
| D2 | What does `update` do with a secret before a live check? | It insists on the secret for each item that has one, and does not send back what the service returned | A stored mask or encrypted text would cut a VPN or a routing session at the next commit. It is a nuisance, but an error, not an outage. Relax it for each secret as soon as a check proves it. **Done on 2026-12-29 (#309, #351)** for the pre-shared key, BGP, OSPF, PPPoE and the secrets of a logical router: their encrypted text goes back if nothing is said of the secret, and never to a new address of the other side. Nobody has checked a tunnel or a session after a push |
| D3 | Do the six resources of 5.1 ship before somebody has read a real item? | No: `dns-proxies`, `interface-management-profiles`, `route-prefix-lists`, `bgp-route-maps`, `bgp-route-map-redistributions` and `logical-routers` come last, after one read of each | Their names or types are in dispute, so a change could write nonsense and a list could fail. If no tenant has such items, ship only `list`, `get` and `delete`, and say so. No `export`, because DESIGN section 3 has it only together with `import` (docs/DESIGN.md:60); `list --all --output json` gives the data. Where the SDK cannot read the answer, not even these work |
| D4 | Is `ddns_vendor_config` a secret? | Treat it as one until a check shows what it holds | A text of 255 characters for a DDNS vendor can well hold a token. Hiding a harmless text costs less |

**Defaults that hold unless the maintainer objects**

| | Question | Default | Why |
|---|---|---|---|
| D5 | Which fields get flags? | Single values and lists of texts. Objects and lists of objects only in a file, as in section 6 | As in the `airs` domain. The old `k=v,…` texts were a second language for JSON |
| D6 | Does `import` take an old backup with `ike_gateways:` around the list? | No. The migration page says how to take the list out | One rule for all of shared configuration, so the foundation's document has the last word |
| D7 | `generate-ppk` and the vendor's other endpoints? | Not in 1.0 | Not in the SDK, and the old CLI does not have them |
| D8 | Sub-commands for parts of a logical router, such as one static route? | No. `export`, change, `replace` | The old CLI has none. A dry run shows what changes |

## 9. Suggested issues

Each is about one pull request, in this order. All wait for the foundation: containers, the Strata client and the two domains.

1. **SDK: make the answers readable.** Secrets optional in answers, `fetch` never returns another item, the list filters are sent or removed, a bare list says that its total is unknown. In scm-sdk-rs.
2. **SDK: settle the names and types of 5.1** and add `pq_ppk`, `ospfv3` and the other fields of 5.2. In scm-sdk-rs, after live checks 3 and 4.
3. **The area `network` and `ike-crypto-profiles`.** One description under both domains, the wording for old commands, tests with a local server. The first one, because it has no secret and was tried live.
4. **`ipsec-crypto-profiles`, `ipsec-tunnels` and `qos-profiles`.** With lists of names, if the foundation takes them.
5. **`ike-gateways`.** Pre-shared key from standard input or a file, the certificate form, the post-quantum keys hidden. With a security review.
6. **`zones` and `zone-protection-profiles`.** With the group of forms from section 7.
7. **Simple interfaces:** `layer2-subinterfaces`, `layer3-subinterfaces`, `loopback-interfaces`, `tunnel-interfaces`, `vlan-interfaces`. With the quoting of `$`.
8. **`ethernet-interfaces` and `aggregate-interfaces`.** With the PPPoE password.
9. **`dhcp-interfaces`, `interface-management-profiles` and `dns-proxies`.** The last two after live check 3.
10. **`bgp-auth-profiles` and `ospf-auth-profiles`.** Small, but all about secrets.
11. **BGP profiles and lists:** `bgp-address-family-profiles`, `bgp-filtering-profiles`, `bgp-redistribution-profiles` and `route-access-lists`; then `bgp-route-maps`, `bgp-route-map-redistributions` and `route-prefix-lists`, after live check 3.
12. **`logical-routers`.** After live checks 3 and 4. With every secret of section 4 in a test, also in fields that the SDK does not know.
13. **Docs, skill and migration table** for the area, if they did not come with each issue.

## 10. Live checks

Never print a secret: compare it with what was sent, and note only "the same", "masked", "encrypted" or "missing". Use items made for the test, and keep what they hold out of this repository.

**Read on 2026-12-26** (#270, one development tenant): the lists of all 27 but three can be read, for `firewalls` in one firewall folder and for `sase` in `Prisma Access`. Empty, so only the request is proven: IKE gateways, IPsec tunnels, BGP and OSPF authentication profiles, DNS proxies and others.

- `qos-profiles`: HTTP 400, `"folder" must be one of [Remote Networks, Service Connections]`. Both work, and so does a snippet.
- `route-access-lists` and `route-prefix-lists`: HTTP 500 with `limit` and `offset`. Without them a bare list, for prefix lists seen only empty. Whether it can be cut off is UNKNOWN.

On the same day, QoS, NAT and PBF rules were made, changed and deleted, as [security and rules](security-and-rules.md), section 10, says. A zone with nothing but a name was made and deleted in a snippet and in a folder. A firewall refused a NAT rule with that zone, and took one with two layer 3 zones.

**Tried on 2026-12-26** (#308): every command of what is not held back, in a snippet. DESIGN has what the service refused. The most that it takes: a pre-shared key of 255 characters, an OSPF password of 8 and an OSPF MD5 key of 16. A BGP secret of 64 is refused. A device that is not there is HTTP 400.

How a secret comes back (4) and the names of the fields (3) are still open.

**On 2026-12-28,** with raw requests in a snippet: the vendor's document was right in all that was tried of the six resources that were held back (3), and scm-sdk-rs #35 has each field. All six can be changed since then (#351). **On 2026-12-29,** every command of interface management profiles, DNS proxies and route prefix lists worked in a snippet, and what they sent was kept, `snmp` included. Those of BGP route maps worked too, and so did those of redistributions from `ospf` and `connected_static` to `bgp` and from `bgp` to `ospf` and `rib`; all seven ways were tried with raw requests. A logical router with a BGP peer and OSPF was created, changed with `update --routing-stack` and `replace`, and deleted, and one with a static route was exported and imported. The service drops its `description` without an error. Nothing of this was pushed. The service refuses a DNS proxy without `default.primary`, a `cache` or `tcp_queries` without `enabled`, more than 256 pending requests, a prefix list without an entry, and an interface for `inheritance` that is not there. It drops a misspelled field without an error. The first two tries of a BGP peer in a logical router were HTTP 400, on 2026-12-28; the one with `connection_options` on 2026-12-29 worked. Names with hyphens are dropped without an error in interface management profiles and DNS proxies. The secrets of IKE gateways, of BGP and OSPF authentication profiles and of OSPF in a logical router come back encrypted, and the service takes that text back as the same secret (4, 11). A PUT without the `secret` of BGP or the `password` of OSPF removes it. A PPPoE interface was not tried.

**Only reading**

1. `list` of each of the 27 resources in a firewall folder and in a Prisma Access folder. Does the service answer? This also settles the open part of D1.
2. The form of an answer: an object with `total`, or a bare list? The same with `--limit 1`, and with an offset past the end.
3. The names and types of the fields in one item each of `dns-proxies`, `interface-management-profiles`, `route-prefix-lists`, `bgp-route-maps`, `bgp-route-map-redistributions` and `logical-routers` (5.1). Look at the raw answer, for example in the network view of the web interface's browser, not through the SDK.
4. An IKE gateway, a PPPoE interface, a BGP and an OSPF authentication profile and a logical router with OSPF: how does the secret come back (section 4)? Does the SDK read the page?
5. A folder below another: which items does the list have, and what does `folder` of an inherited one say? Are there predefined items?
6. A list without a container, and one with `name` for a part of a name.
7. The names of loopback, tunnel and VLAN interfaces: do they begin with `$`?

**With `--dry-run`, which sends no change**

8. `create`, `update`, `replace` and `import` for each resource, with flags and with an export of an item that is there. An export that goes back in unchanged must say that nothing changes.

**Changing something: in a folder made for it, without a commit**

9. `create`, `get`, `update` and `delete` of each resource, first those without secrets.
10. PUT without a field that the item has, such as `comment`. Is it gone?
11. A PUT that leaves out a secret, and one that sends back what the service returned. Whether the key still works cannot be seen without a commit and a peer, so agree on this check with the maintainer first. **Until it is done, D2 stays.**
12. Delete a crypto profile that a gateway uses: 409, or gone? Rename one: does the gateway follow?
13. `create` in a snippet and for a device.
14. An interface, a DNS proxy and a logical router in a Prisma Access folder: refused or saved?
15. The secret rules of the service: its least and greatest length, and which characters it takes.
