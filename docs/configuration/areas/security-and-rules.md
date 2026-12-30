# Security, and every rule with an order

Scope: the area `security` (rules, decryption, app override and authentication rules, and all profiles), and from `network` the rules with an order: QoS, NAT and PBF rules, with the QoS profiles. The other parts of `network`, and `objects`, `identity`, `setup`, `commit` and `jobs`, are in other files.

Citations:

- `sc` is `scm-sdk-rs/crates/scm-sdk/src/scm_config.rs`, `sec` is `.../src/strata/security.rs`, `net` is `.../src/strata/network.rs`, `m/` is `.../src/models/`. All on `origin/main`, which is 0.12.0.
- `S`, `N` and `I` are the vendor specifications `security-services.yaml`, `network-services.yaml` and `identity-services.yaml` under `scm-sdk-rs/contracts/vendor/pan-dev/fdd6556/openapi-specs/scm/config/sase/`.
- `old/` is `prisma-airs-cli/`. `ref` is `old/docs-site/docs/reference/commands/strata.md`. **Old CLI only** means that nothing else says it.
- `run.rs`, `import.rs`, `mod.rs` and `guess.rs` are in `crates/scm-cli/src/resource/`. `sketch` was `crates/scm-cli-sdk-tests/src/bin/resource-sketches.rs`, until D3 brought `security rules`.

Everything comes from reading code and specifications. Nothing was run for this document. **UNKNOWN** means that nobody established it. What a specification says is what the vendor promises, not what somebody saw.

The SDK's docs say that somebody listed Strata resources, and made, moved and deleted a security rule and made and deleted a NAT rule, on a real tenant without a commit (`scm-sdk-rs/docs/STRATA.md:121`). They do not say what the answers had in them. All else in this area has only offline tests.

## 1. Summary

- **Features:** `strata-security` (12 clients) and `strata-network` (30 clients, 4 of them here) in `scm-sdk-rs/crates/scm-sdk/Cargo.toml`.
- **Clients:** each has `new(client)`, and `new` insists on Strata sign-in (`net:268`-`271`). There are four kinds:

| Kind | Clients | Calls |
|---|---|---|
| Rulebase macro (`sc:1166`) | `SecurityRuleClient` (`sec:58`), `DecryptionRuleClient` (`sec:70`), `AppOverrideRuleClient` (`sec:82`), `AuthenticationRuleClient` (`sec:94`) | `create`, `update` and `delete` take a rulebase; `move_rule` |
| CRUD macro (`sc:884`) | 8 clients in `security` (`sec:106`-`197`), `QosProfileClient` (`net:188`), `PbfRuleClient` (`net:413`) | No rulebase, no move |
| CRUD macro and a move | `QosRuleClient` (`net:201`) | Only `list` can take a rulebase; `move_rule` (`net:216`) |
| By hand | `NatRuleClient` (`net:254`) | `create`, `update` and `fetch` take a rulebase, `list` has it in its options, `delete` does not take one. No move |

- **Host:** `https://api.strata.paloaltonetworks.com` (`sc:15`), `Service::Strata`. The clients bring the whole path.
- **Paths:** `/config/security/v1/…`, and `/config/network/v1/…` for the four of `network`. **Authentication rules are under `/config/identity/v1/authentication-rules`** (`sec:94`, `I:59`). They stay in the area `security`, as in the old CLI.
- **Sign-in:** OAuth bearer, as for all of Strata.
- **Paging:** `limit` (default 200, at most 5000, `sc:33`) and `offset`, with a `total` in the answer (`S:2540`, `sc:388`). Use `.list_by_offset(200, …)` with the total, as `sketch` does, and never `list_all` (section 5.6).
- **Container:** one of `--folder`, `--snippet` and `--device`, for every client here. The list needs one. So does `create`. An ID needs none (`docs/DESIGN.md:66`).
- **Rulebase:** `pre` or `post`. The specification has it as the query `position`, required, with the default `pre` (`S:3782`-`3792`, `N:8276`-`8285`, `I:3193`-`3203`). Who takes it:

| Rule | List | Create | Get by ID | Change | Delete | Move |
|---|---|---|---|---|---|---|
| Security, decryption, app override, authentication | Yes (`S:2536`) | Yes (`S:2567`) | No (`S:2600`) | Not in the specification (`S:2626`), but the SDK sends it (`sc:1082`) | Not in the specification (`S:2660`), but the SDK sends it (`sc:1100`) | In the body, required (`S:4820`-`4830`) |
| QoS | Yes (`N:1792`) | Yes (`N:1837`), but the **SDK cannot send it** | No | No (`N:1896`) | No (`N:1930`) | In the body, required (`N:10124`-`10134`) |
| NAT | Yes (`N:2473`) | Yes (`N:2513`) | No | Yes (`N:2573`) | No | **There is no move** |
| PBF | **There is no rulebase** (`N:5199`) | No | No | No | No | **There is no move** |

- **Shared or not:** all of `security`, `qos-rules` and `qos-profiles` are in `firewalls` and `sase`. `nat-rules` and `pbf-rules` are only in `firewalls` (`docs/DESIGN.md:18`-`27`, `crates/scm-cli/tests/grammar/registry.rs:53`-`80`).

## 2. Resources

The names are those of `strata`, as `registry.rs:51`-`52` says. `{d}` is `firewalls` or `sase`. "All" is `list`, `get`, `create`, `update`, `replace`, `delete`, `export` and `import`. Each takes a name (with a container) or a UUID.

| Old command (`airs strata …`) | New command | Verbs | Flags | Client | Notes |
|---|---|---|---|---|---|
| `security rules` (`ref:5671`) | `scm {d} security rules` | All, `move` | Container, `--rulebase` | `SecurityRuleClient` | Two kinds of rule in one resource (5.4) |
| `security decryption-rules` (`ref:6101`) | `scm {d} security decryption-rules` | All, `move` | Container, `--rulebase` | `DecryptionRuleClient` | The SDK cannot read a rule for inbound inspection (5.3) |
| `security app-override-rules` (`ref:6521`) | `scm {d} security app-override-rules` | All, `move` | Container, `--rulebase` | `AppOverrideRuleClient` | Needs `application`, `port`, `protocol` |
| `security auth-rules` (`ref:6875`) | `scm {d} security auth-rules` | All, `move` | Container, `--rulebase` | `AuthenticationRuleClient` | Another service: `identity` |
| `security anti-spyware` (`ref:7299`) | `scm {d} security anti-spyware` | All | Container | `AntiSpywareProfileClient` | Rules and exceptions only in a file |
| `security decryption-profiles` (`ref:7581`) | `scm {d} security decryption-profiles` | All | Container | `DecryptionProfileClient` | Most settings only in a file |
| `security dns-security` (`ref:7793`) | `scm {d} security dns-security` | All | Container | `DnsSecurityProfileClient` | |
| `security file-blocking` (`ref:8047`) | `scm {d} security file-blocking` | All | Container | `FileBlockingProfileClient` | |
| `security url-access` (`ref:8251`) | `scm {d} security url-access` | All | Container | `UrlAccessProfileClient` | Five lists of categories, one for each action |
| `security url-categories` (`ref:8573`) | `scm {d} security url-categories` | All | Container | `UrlCategoriesClient` | |
| `security vulnerability-protection` (`ref:8779`) | `scm {d} security vulnerability-protection` | All | Container | `VulnerabilityProtectionProfileClient` | |
| `security wildfire-antivirus` (`ref:8988`) | `scm {d} security wildfire-antivirus` | All | Container | `WildfireAntivirusProfileClient` | |
| `network qos-rules` (`ref:16726`) | `scm {d} network qos-rules` | All, `move` | Container, `--rulebase` | `QosRuleClient` | A new rule goes to `pre`, always (5.1) |
| `network qos-profiles` (`ref:16524`) | `scm {d} network qos-profiles` | All | Container | `QosProfileClient` | |
| `network nat-rules` (`ref:17272`) | `scm firewalls network nat-rules` | All | Container, `--rulebase` | `NatRuleClient` | The API cannot change the order |
| `network pbf-rules` (`ref:17618`) | `scm firewalls network pbf-rules` | All | Container | `PbfRuleClient` | No rulebase, and the API cannot change the order |

### What each has as a flag

A flag for every field that is a text, a number, a yes or no, or a list of texts. The rest has a place in a file only. A flag for a list is repeated, once for each value.

| Resource | Needed for a new one | Other flags | Only in a file |
|---|---|---|---|
| `rules` | `--name`, `--action`, `--from`, `--to`, `--source`, `--source-user`, `--destination`, `--service`, `--application`, `--category` (`S:6714`-`6735`). The SDK needs only the name | `--description`, `--disabled`, `--source-hip`, `--destination-hip`, `--profile-group` (at `/profile_setting/group`), `--schedule`, `--log-setting`, `--log-start`, `--log-end`, `--negate-source`, `--negate-destination`, `--tag` | `enabled_devices`, `tenant_restrictions`, `policy_type`, and all of an internet rule |
| `decryption-rules` | `--name`, `--action decrypt\|no-decrypt`, `--from`, `--to`, `--source`, `--destination`, `--source-user`, `--service`, `--category` (`S:5225`) | `--profile`, `--log-setting`, `--log-success`, `--log-fail`, both `hip`, both `negate`, `--description`, `--disabled`, `--tag` | `type` (one of two objects), `enabled_devices` |
| `app-override-rules` | `--name`, `--application`, `--port` (a text, such as a range), `--protocol tcp\|udp`. The specification needs only the name (`S:4692`-`4695`), the SDK all four | `--from`, `--to`, `--source`, `--destination`, `--group-tag`, both `negate`, `--description`, `--disabled`, `--tag` | `enabled_devices` |
| `auth-rules` | `--name`, `--from`, `--to`, `--source`, `--destination`, `--service` (`I:3522`) | `--authentication-enforcement`, `--auth-timeout` (see 5.7), `--source-user`, both `hip`, `--hip-profiles`, `--category`, `--group-tag`, `--log-setting`, `--log-authentication-timeout`, both `negate`, `--description`, `--disabled`, `--tag` | `enabled_devices` |
| `qos-rules` | `--name`, `--class` (at `/action/class`) (`N:10076`-`10078`) | `--description`, `--schedule`, `--disabled` | `dscp_tos`, `enabled_devices` |
| `qos-profiles` | `--name` (at most 31 characters) | `--egress-max`, `--egress-guaranteed` (in `/aggregate_bandwidth`) | `class_bandwidth_type` (one of `mbps` and `percentage`, `N:10135`) |
| `nat-rules` | `--name`, `--from`, `--to`, `--source`, `--destination`, `--service` (one text) (`N:11011`) | `--nat-type`, `--to-interface`, `--active-active-device-binding`, `--description`, `--disabled`, `--tag` | `source_translation`, `destination_translation`, `dynamic_destination_translation`, `enabled_devices` |
| `pbf-rules` | `--name` (the SDK needs it, the specification does not, `N:14244`) | `--source`, `--source-user`, `--destination`, `--application`, `--service`, `--schedule`, `--description`, `--disabled`, `--tag` | `from` (`zone` or `interface`), `action` (`forward`, `discard` or `no_pbf`), `enforce_symmetric_return`, `enabled_devices` |
| `url-categories` | `--name` | `--type "URL List"\|"Category Match"`, `--entry` (at `/list`), `--description` | |
| `url-access` | `--name` | `--description`, `--allow`, `--alert`, `--block`, `--continue`, `--redirect`, `--mlav-category-exception`, and the seven yes or no settings | `credential_enforcement` |
| `anti-spyware` | `--name` | `--description`, `--cloud-inline-analysis`, `--inline-exception-edl-url`, `--inline-exception-ip-address` | `rules`, `threat_exception`, `mica_engine_spyware_enabled` |
| `vulnerability-protection`, `file-blocking` | `--name` | `--description` | `rules`, `threat_exception` |
| `wildfire-antivirus` | `--name` | `--description`, `--packet-capture` | `rules`, `mlav_exception`, `threat_exception` |
| `dns-security` | `--name` | `--description`, `--sinkhole-ipv4`, `--sinkhole-ipv6` (the service wants both, or the SDK cannot read it, 5.3) | The rest of `botnet_domains` |
| `decryption-profiles` | `--name` | `--min-version`, `--max-version` (in `/ssl_protocol_settings`) | The four objects with settings |

The table of `list` should have the order as it came, with the name, the action, the container and whether the rule is disabled. A rule that the container inherits is then visible by its folder.

### Every public method of the SDK

| Method | Used by | Not used, and why |
|---|---|---|
| `new` | All 16 | |
| `list` | `list`, `export`, `import`, finding by name | |
| `get` | `get`, `update`, `replace`, `delete`, finding by ID | |
| `create`, `update`, `delete` | The verbs of that name. `update` serves `replace` too | |
| `move_rule` (5 clients) | `move` | |
| `list_all` | | It can stop early (5.6) |
| `fetch` | | It can return another item (5.6) |

The accessors of `StrataClients` (`strata/mod.rs:426`-`494`, `572`-`596`) are not needed: `scm` makes each client from its connection.

## 3. Actions and hand-written commands

There is one action, `move`, for `rules`, `decryption-rules`, `app-override-rules`, `auth-rules` and `qos-rules`. Nothing else here is written by hand.

**The call:** `POST …/{id}:move` with `destination` (`top`, `bottom`, `before`, `after`), `rulebase`, and `destination_rule`, the UUID of another rule in the same container, only for `before` and `after` (`S:4809`-`4830`, `I:3657`-`3679`). The answer says nothing that is of use, and the SDK returns `()` (`sc:878`).

**The command:**

```
scm {d} security rules move <item> --folder <F> --rulebase pre --top
scm {d} security rules move <item> --folder <F> --rulebase pre --before <rule>
```

- Exactly one of `--top`, `--bottom`, `--before <rule>` and `--after <rule>` (decision 3). `--to` would be shorter, but it is a zone in the same resources.
- `<rule>` takes a name or a UUID. It is found as the item is: in the same container and rulebase, and not among inherited rules. The old CLI did the same with the first rule that the service sent, if none had the name (5.6).
- A rule before or after itself is a usage error before anything is sent.
- The SDK lets a request go without a rulebase (`sc:164`, `sc:221`), though the service needs one. Always call `.with_rulebase`.
- `--dry-run` finds both rules and says what would move where. It needs section 7, point 1.
- `move` asks nothing: it can be undone with another `move`. The message says where the rule was before, by the name of the rule that it came after. Whether that is right depends on the order of the list (5.5).
- An inherited rule cannot be moved: the item is not found there, and the error names the reason (`run.rs:1857`).
- Say `Shows::Item` with `()`. `scm` then prints only the message (`mod.rs:1734`, `run.rs:1144`).
- The item can also be given by UUID, without a container. Then the container and the names come from the rule that was read.

**`move` for NAT and PBF rules:** none. No specification has the call (`N:2458`-`2640`, `N:5199`-`5400`). The SDK has a model for it, `NatRuleMoveModel` (`m/strata_network/nat_rules.rs:1458`), and no method. The help of both resources says that the order can only be changed in the web interface. Whether the service has a call that nobody wrote down is UNKNOWN.

**Default rules:** the specifications do not name them. The words "default rule", "intrazone" and "interzone" are in none of the three. The SDK and the old CLI have nothing for them either. Whether `list` shows the two rules at the end of a rulebase, with an ID or without, and in `post` or in both, is UNKNOWN. There is no command for them until a live check shows what comes.

## 4. Secrets

**No field of the 16 resources holds a secret,** by the specifications and by the models of the SDK. So no command here needs `--…-file`, `--…-stdin` or a prompt, and an export has no `[redacted]`.

| Field | In | Secret? | What to do |
|---|---|---|---|
| `credential_enforcement` of `url-access` | Requests and answers | No. It says how to detect that somebody types a password | Nothing. `guess.rs:265` already says that the name is none. Its `mode` has a part `domain_credentials`, whose name looks like a secret. In the specification it is an object (`S:7162`), and only texts are hidden, so nothing is lost. Test it |
| `inline_exception_edl_url` of `anti-spyware` | Both | Names of lists, or addresses. An address could have a user and a password in it. UNKNOWN whether the service takes such | Ordinary, but the shared check of addresses should see it |
| `type.ssl_inbound_inspection` of a decryption rule | Both | Names of certificates (`S:5354`-`5363`), no key | Nothing |
| `source_user`, `description`, addresses | Both | Private, not secret | No tenant data in tests or docs |
| `password` of a URL admin override | Request (`S:7429`) and, by the specification, the **answer of the list in the clear or masked: UNKNOWN** (`S:7370`-`7373`) | Yes | The SDK has no client, so `scm` has no command. If one comes, it needs `Field::secret`, and a live check first |

## 5. Quirks that lose data or mislead

### 5.1 The rulebase

- **A QoS rule can only be made in `pre`.** The service takes `position` with `POST` (`N:1837`), and `QosRuleClient::create` has no way to send it (`net:199`-`210`, `sc:884`). The default is `pre`. Without care, `create --rulebase post` would make a rule in `pre` and say that all is well. Refuse it until the SDK can (decision 4). The old CLI had no `--position` for `create`, so it had the same limit without a word (`ref:16800`).
- **An ID does not say the rulebase.** `get` takes no rulebase, so `scm … rules delete <uuid> --rulebase post` finds a rule that is in `pre`. What the service does with a wrong `position` in a `PUT` or `DELETE` is UNKNOWN. It may ignore it, refuse it, or put the rule into the other rulebase. The models have a field `rulebase` in the answer (`m/strata_security/security_rules.rs:1110`), and the specification has none, so whether it comes is UNKNOWN. So: before a change by ID, look for the ID in the list of the rulebase given, in the container that the rule names. If it is not there, stop (decision 5).
- **The body can have a `rulebase` too** (`m/strata_security/security_rules.rs:554`, `:1505`). A file with one that is not the one of the flag must be an error, as for a container. A `rulebase` that the service sent is the same as the flag or an error.
- **The SDK takes `pre` if nobody says** (`sc:1300`, `sc:1322`, `net:352`). `scm` always says it.
- **A list shows one rulebase,** but in a snippet the service gives both at once, and no field tells them apart (a real tenant, 2026-12-26, #302). Nothing lists both at once elsewhere. A message says which one it was, so that nobody takes half of the rules for all.

### 5.2 What a change sends

- Every change is a `PUT` with the whole item. The specification uses the same schema for `POST` and `PUT` (`S:2632`, `S:2639`). The SDK's types for a change insist on `id` and `name`, and more for some: `application`, `port` and `protocol` of an app override rule (`m/strata_security/app_override_rules.rs:1085`). The SDK takes the `id` out of the body (`sc:1077`).
- **The service forgets a description that is left out,** for every kind that was looked at (2026-12-26).
- Fields that the SDK does not know come and go in `extensions`, so an `update` keeps them.
- **`device` in the answer can be something else than a text.** The models of the four `security` rules allow a map or a text there (`m/strata_security/security_rules.rs:1057`, `:1084`), and the types for a change allow only a text (`:1481`). If the service sends `device: {}` for a rule in a folder, every `update` fails before it is sent. `.prepare` has to drop a `device` that is no text. Whether it comes is UNKNOWN.
- Which fields the service sets itself, except `id`, is UNKNOWN. The specification marks only `id` as `readOnly`. `m/strata_security/wildfire_antivirus_profiles.rs:531` has `override_id`, `override_loc` and `override_type` in the answer, which look like that and are in no specification. Make them `Field::read_only`.
- There is no version, so the last change wins (`docs/DESIGN.md:115`). For a rule that means: the state of two hours ago can come back without a word. The help of `update` says it.

### 5.3 One item can break the whole list

The SDK reads a page as a whole. One item that does not fit its types makes the list fail, and then `get` by name, `export` and `import` too. The cases that the code allows:

| What the service would have to send | Where the SDK fails | What the specification says |
|---|---|---|
| A decryption rule for inbound inspection: an object with `certificates` | `m/strata_security/decryption_rules.rs:1341` wants a text | An object (`S:5354`-`5363`). If the service sends what the specification says, this fails for sure |
| An item without `id`, such as a predefined profile or a default rule | Every type for an answer needs `id` | `id` is required only for NAT rules (`N:11013`) |
| A vulnerability or WildFire profile without `rules` | `m/strata_security/vulnerability_protection_profiles.rs:875`, `m/strata_security/wildfire_antivirus_profiles.rs:531` | Optional |
| A vulnerability rule without `host`, `name` or `severity` | `…vulnerability_protection_profiles.rs:1035` | |
| An exception for a threat without `packet_capture` | `m/strata_security/anti_spyware_profiles.rs:1645` | |
| A sinkhole with only an IPv4 or only an IPv6 address | `m/strata_security/dns_security_profiles.rs:1207` | |
| An entry in `lists` of a DNS security profile without `action` | `ListEntryBaseModel` in the same file | Requires only `name` (`S:5449`-`5486`) |
| A NAT rule with a `dynamic_ip` or `static_ip` without `translated_address` | `m/strata_network/nat_rules.rs:451`, `:2204` | |
| Null in `tag`, `from`, `disabled` and other fields of a rule | `crates/scm-sdk/src/data.rs:63`-`72` | Says nothing about null |

A failed list must never show the items that could be read. The error says that the SDK could not read the answer. For the AI Gateway, `scm` reads such an answer once more without the types (`docs/airs/areas/gateway-resources.md`, section 8). The same is needed here (section 7, point 3), and an issue for the SDK for each type.

### 5.4 One of several

- **A security rule is one of two kinds.** `security-rule-type` is the ordinary one, with zones, applications and services (`S:6714`), `internet-rule-type` has its own fields, such as `security_settings`, `block_url_category` and `default_profile_settings` (`S:6799`). `policy_type` tells them apart and is `Security` if left out (`S:6606`). The SDK types only the first kind. The fields of the second survive as unknown ones. Flags are for the first kind. `create` with flags always sends the ordinary kind. An internet rule comes from a file.
- **PBF `from`** is `zone` or `interface`. **PBF `action`** is `forward`, `discard` or `no_pbf`, and inside `forward` the `nexthop` is `ip_address` or `fqdn` (`N:14244`).
- **NAT translation:** `source_translation` is `dynamic_ip_and_port`, `dynamic_ip` or `static_ip` (`N:11106`-`11162`). `destination_translation` and `dynamic_destination_translation` exclude each other (`N:11180`, `N:11201`). The SDK does not know the second, and its `dynamic_ip` has `fallback_address` and others side by side (`m/strata_network/nat_rules.rs:451`) where the specification has one object `fallback` (`N:11140`). Which one the service takes is UNKNOWN. A file is sent as it is.
- **QoS class bandwidth** is `mbps` or `percentage`.
- An `update` that changes from one to the other has to drop the first. `update` cannot remove a field, so these are only in a file, for `replace` and `import`. `import` merges an item that is there as `update` does. A file that has the other one of the two must then replace the object, not merge it. Test that for each.

### 5.5 Order

- **The order of the list:** no document says that the service lists rules in the order in which it applies them. The specification says only "Retrieve a list of …" (`S:396`). UNKNOWN. If it is not so, nobody can see the order through this API, and `move` works blind.
- **Where a new rule goes** is UNKNOWN but for two cases: no specification says that it goes to the end. In a snippet with one rule, a second one came after it, for all seven kinds (2026-12-26). In a folder, a new security rule came last, after the places of snippets (2026-12-26). After `create`, the message says "it is at the end that the service chose; `move` puts it elsewhere". A rule that allows can stand behind one that denies, and then does nothing. A rule that denies too much can stand in front.
- **`export`** writes the items as the service listed them (`run.rs:1170`-`1177`), so the file has the order if the list has it.
- **`import`** goes through the file from the top (`import.rs:3`, `import.rs:175`). It makes what is missing and changes what is there. It **moves nothing** and **deletes nothing**. So:
  - Into an empty container, the order is that of the file, if a new rule goes to the end.
  - Into a container with rules, the new ones land together at one end, whatever their place in the file.
  - If one item fails, those after it still go in (`import.rs:4`), so a gap in the policy can come without a stop.
  - A file with the same rules in another order is `unchanged` for all, and the order stays wrong without a word.
- So an import must say what it did not do. Decision 2 is about whether it should do more.
- **An export has one rulebase.** The file does not say which, if the service does not send `rulebase`. An import with the other `--rulebase` would then make all rules again on the other side, under the same names. Whether the service refuses that is UNKNOWN. Write `rulebase` into each item of an export of rules, and check it at the import (decision 6).

### 5.6 Lists and finding

- **The list of rules has entries that are no rules** (seen 2026-12-26 in both folders that were looked at, for all seven kinds, only in `pre`). They stand at the start, have only `id`, `name`, `folder` and, for security rules, `policy_type`, and all have the name of a snippet. The SDK drops nothing, and `get` by ID answers the same. The seven kinds have the same names with other IDs. They are the places of attached snippets in the order of the rules (2026-12-28, section 10). What a change, a move or a deletion of one does is UNKNOWN. A move next to one is HTTP 400. `scm` shows them, says what they probably are, and refuses the rest (`with_places_of_snippets` in `shared/calls.rs`, #287). A snippet that a user made shows up in the same way (2026-12-28).
- **`fetch` can return the wrong rule.** If the service sends a page in which no item has the name, the SDK returns the first item (`sc:664`, `sc:1148`). A `delete` would then hit another rule. The old CLI finds every rule and profile by name in this way (`old/src/strata/rulebase.rs:168`). `scm` compares the name itself (`run.rs:1775`-`1778`).
- **`list_all` can stop early.** It ends at a page with fewer items than it asked for (`sc:728`, `sc:818`). If the service sends fewer than the limit, items are missing without a word. `scm` compares with `total` and fails instead.
- **An answer without `data` is an empty list** in the SDK (`sc:389`), and one with a bare array is taken for the whole (`sc:788`). `scm` has to refuse the first: an empty export would look like an empty policy. If `total` is missing as well, that is an error.
- **`exact_match` and the three `exclude_…` options do nothing.** `ListOptions` has them (`sc:284`), and nothing sends or applies them (`sc:348`-`381`). The old CLI has a flag for each (`old/src/strata/list_query.rs:27`-`38`) that hands it to the SDK and does nothing itself, so **the old flags never had an effect**.
- **Inherited items are in the list.** That is how the old CLI and `run.rs:2800` describe it. The specification does not say it, but it was so for objects of a real tenant, those of a snippet that is attached to the folder too ([foundation-changes](foundation-changes.md), section 10). For rules and profiles nobody has looked.
- **An item that names no container, or has no ID, is taken for the service's own** since A7: shown, and never changed or exported. The vendor's own objects came without an ID and with `snippet: predefined-snippet` or `predefined`. Whether predefined profiles and default rules come like that is UNKNOWN. If they do, the SDK cannot read their list, because its types need an `id`. That is the first live check.
- **An inherited rule still applies.** `export` leaves it out with a message. So an exported folder is not the whole policy of that folder, and the help of `export` says so.
- **Whether a rule can be overridden in a lower container** is UNKNOWN for this API. Only the `override_…` fields of WildFire profiles point to it.

### 5.7 Smaller ones

- **`timeout` of an authentication rule:** the specification says seconds (`I:3634`, 1 to 1440), and the old CLI said minutes (`ref:6950`). Which one is right is UNKNOWN. The help must not name a unit until then. `--timeout` is the name of a common flag with another meaning (`docs/DESIGN.md:49`), so the field needs another name: `--auth-timeout`.
- **`enabled_devices`** can only be set while the rule is disabled, and not in the folder "Prisma Access", also called "Shared" (`S:6627`-`6632`). For NAT it says the opposite: only at Shared, Prisma Access, Mobile Users Container and All (`N:11042`-`11047`).
- **Names:** an app override rule has at most 63 characters of a small set (`S:4692`), a QoS profile 31. Containers have at most 64 (`N:10085`). The SDK allows 256 (`sc:454`). Let the service say it.
- **A QoS rule has no zones, addresses or applications** in the specification (`N:9981`-`10078`) and in the SDK. Whether the service has them is UNKNOWN. If it sends them, they are kept as unknown fields.
- **`profile_setting.group` names a profile group,** and the SDK has no client for those. A security rule can use a group that `scm` cannot show or make.
- **Nothing is live before a commit.** All of this changes the candidate configuration. The message of a change should say it, once for the whole domain. That is for the file about commit.

## 6. Old to new commands

Every command starts with `airs strata` and becomes `scm firewalls` or `scm sase`; NAT and PBF only `scm firewalls`. The old aliases, such as `security-rules`, `authentication-rules`, `qos-policy-rules` or `nat-rule` (`old/src/cli/strata/security/mod.rs:27`-`60`, `old/src/cli/strata/network/mod.rs:51`-`63`), get the same error as the main name.

| Old | New |
|---|---|
| `<resource> list` (all 16) | `list` |
| `<resource> get <name-or-id>` (all 16) | `get <item>` |
| `<resource> create` (all 16) | `create` |
| `<resource> update <name-or-id>` (all 16) | `update <item>`, or `replace <item> --file` to remove something |
| `<resource> delete <name-or-id>` (all 16) | `delete <item>` |
| `<resource> backup` (all 16) | `export` |
| `<resource> load` (all 16) | `import` |
| `security rules move`, `security decryption-rules move`, `security app-override-rules move`, `security auth-rules move`, `network qos-rules move` | `move <item>` |

| Old flag | New | What changes |
|---|---|---|
| `--position pre\|post` | `--rulebase pre\|post` | **It was `pre` if left out, and is now required** (`ref:5697`). `qos-rules` had it for `list` and `move` only, and now has it for all |
| No `--folder`: the folder of the tenant file | `--folder` is needed for a name | The old `strataDefaultFolder` (`old/docs/STRATA_CLI_DESIGN.md`, section 5.1). `docs/DESIGN.md:44`: never assumed |
| `--limit` | `--limit` | It was a page of 1 to 5000. It is the number of items in all, 100 if left out |
| No `--limit` and no `--all` | The same | It showed one page without a word that there was more. Now 100 and a message |
| `--exact-match` | Gone | It had no effect (5.6). The list shows the container. Decision 7 |
| `--exclude-folder`, `--exclude-snippet`, `--exclude-device` | Gone | They had no effect either (5.6) |
| `--destination top\|bottom` (`move`) | `--top`, `--bottom` | |
| `--destination before\|after --destination-rule <rule>` | `--before <rule>`, `--after <rule>` | |
| `--set`, `--set-string`, `--clear` | `replace --file` | Gone |
| `--add-…`, `--remove-…` | Gone: give the whole list, or `export`, change and `import` | Decision 8 |
| `--clear-…` | `replace --file` without the field | `update` cannot remove a field (`docs/DESIGN.md:112`) |
| `--file` together with flags (`create`, `update`) | `create --file` alone, `replace --file`, `import --file` | An error says to put the flags into the file |
| `--output` of `backup` | Global | It did nothing there |
| `--file <path>` of `backup` | `--to-file <path>` | |
| `--format yaml\|json` of `backup` | `--output json`, or YAML if left out | |
| `--on-conflict error\|skip\|update` of `load` | `--if-exists fail\|skip\|update` of `import` (#363) | `error` was the default and stopped before anything was sent if one name was there (`old/src/strata/rulebase.rs:575`-`588`). Without the flag, `import` updates what differs |
| `--dry-run` of `load` | `--dry-run` | Now also for `create`, `update`, `replace`, `delete` and `move` |
| `--force` of `delete` | `--force` | The same |
| `rules --action` | `--action` | The same values |
| `decryption-rules --type`, `--ssl-inbound-certificate` | `type` in a file | Old: one certificate as a text. The specification has a list (5.3) |
| `auth-rules --timeout <minutes>` | `--auth-timeout` | 5.7 |
| `qos-rules --action-class` / `--action <spec>` | `--class` / a file | |
| `qos-rules --dscp-tos`, `qos-profiles --class-bandwidth-type` | A file | Specs of the form `k=v,…` or JSON in a flag are gone |
| `qos-profiles --aggregate-bandwidth <spec>` | `--egress-max`, `--egress-guaranteed` | |
| `nat-rules --source-translation-type`, `--source-translated-address`, `--source-interface`, `--source-interface-ip`, `--bi-directional`, `--source-translation`, `--destination-translated-address`, `--destination-translated-port`, `--dns-rewrite-direction`, `--destination-translation` | A file | Decision 9 |
| `pbf-rules --from-zone`, `--from-interface`, `--action`, `--egress-interface`, `--nexthop-ip`, `--nexthop-fqdn`, `--monitor`, `--symmetric-return`, `--symmetric-return-nexthop`, `--destination-application` | A file | The last one is in no specification |
| `anti-spyware --mica-engine`, `--rule`, `--threat-exception` | A file | |
| `decryption-profiles --ssl-forward-proxy`, `--ssl-inbound-proxy`, `--ssl-no-proxy`, `--ssl-protocol-settings` | A file | `--min-version` and `--max-version` stay |
| `dns-security --dns-security-category`, `--list`, `--whitelist`, `--botnet-domains` | A file | Both `--sinkhole-…` stay |
| `file-blocking --rule`, `vulnerability-protection --rule` / `--threat-exception`, `wildfire-antivirus --rule` / `--mlav-exception` / `--threat-exception`, `url-access --credential-enforcement` | A file | |
| `url-categories --type url-list` | `--type "URL List"` | Only the words of the API |
| Lists with commas (`--source a,b`) | `--source a --source b` | Two values with a comma between them were one flag. **An old command would now send one address `a,b`.** The service would most likely refuse it, but nobody checked. Refuse a comma where the API has none: decision 10 |

What changes without a flag:

- **An inherited item by name.** The old CLI took it from the list of the folder, and `update` or `delete` then acted on the item of the parent, for every folder below (`old/src/strata/rulebase.rs:138`-`186`). `update` also wrote the folder of the flag into the body. `scm` refuses, and names the reason.
- **An old backup file** has the items in an object under the name of the resource (`old/src/strata/bulk.rs:144`-`167`). `import` takes an item or a list. Such a file is an error, and the error must say to take the list out. The old file also has the inherited items, whose `folder` is another one, so `import --folder` refuses the whole file. Both are for the shared part, not for each area.
- **`load --on-conflict update` of an inherited name** changed the item in the parent. `import` makes a new one in the container instead. Whether the service lets two containers have the same name is UNKNOWN.

`docs/airs/old-commands.txt` has only the commands of AIRS. Step 3 needs the same list for `strata`, and the test that types each of them.

## 7. What the shared implementation cannot express

1. **An action that names a second item.** `move --before <rule>` has to find another item of the same resource, in the same container and rulebase, by name or ID, before the dry run ends. A `.plan` gets only the item and the flags and cannot ask the service (`mod.rs:1793`-`1797`). An action could look for it by itself, but then the dry run finds nothing, and the messages for "not found" and "two of them" are written again. Needed: an action can name a flag that takes another item of the same resource, and gets both.
2. **`--rulebase` is all or nothing.** `.rulebase` puts it on every command (`mod.rs:1403`). That is what `docs/DESIGN.md:44` wants. It does not check that an item found by ID is in that rulebase (5.1), does not refuse `post` for one verb (QoS `create`), and does not put the rulebase into messages, questions or an export. Needed: one place that knows the rulebase as it knows the container.
3. **Reading without the types** when the SDK cannot decode an answer (5.3). `RawRequest::read` is there. The AI Gateway has it in its own code. Here it belongs in the small macro for all Strata clients, so that all 16 get it.
4. **What an `import` does with the order** (5.5). At least a message after an import of rules, in the report and in the dry run: "3 new rules are at the end that the service chose; no rule was moved".
5. **Items that nobody can change,** such as predefined profiles, if the service lists them without a container. Needed only if the live check shows it: a function that says of an item that it is the service's own.
6. **A default for a missing `data`:** the SDK hides it (5.6). Only the SDK can tell.

What fits already: containers, offsets with a total, a `PUT` of the whole item, fields that are only in a file, `move` with `()`. `sketch` shows `rules` with both. Its `move` has only `--end top|bottom`, and `--end` is the common flag for a time (`docs/DESIGN.md:43`), so the sketch must not become the command.

**`.replace` or `.update`:** `sketch` uses `.replace`. `AGENTS.md:68` says to use `.update` if nobody knows whether the API forgets a field. It does for every kind that was looked at (section 10), so use `.replace`.

## 8. Decisions needed

| # | Question | Recommendation |
|---|---|---|
| 1 | Does `sase` get NAT and PBF rules? | No, as `docs/DESIGN.md:18` and `registry.rs:71`-`73` say. The specification allows NAT rules at "Prisma Access" and "Mobile Users Container" (`N:11047`), so ask once whether anybody needs them. The folder decides anyway, and `scm firewalls` reaches those too |
| 2 | Does `import` put rules in order? | Not in the first release. It says that it moved nothing. A later flag, `--in-order`, moves each rule of the file behind the one before it. That takes one request for each rule, is not possible for NAT and PBF, and waits for the live checks 3 and 11 |
| 3 | Flags of `move` | `--top`, `--bottom`, `--before <rule>`, `--after <rule>`, exactly one. No pair of flags that depend on each other. `--to` is a zone and `--end` is a time |
| 4 | `qos-rules create` and `import` with `--rulebase post` | An error that says that `scm` cannot make it there yet. `--rulebase` stays required, so nobody has to unlearn a default. Ask the SDK for the argument |
| 5 | An ID with the wrong `--rulebase` | Look the ID up in the list of that rulebase and refuse the change if it is not there. One more request, for a change by ID only. Drop it if check 8 shows that the service sends the rulebase |
| 6 | Does an export of rules say the rulebase? | Yes, as a field `rulebase` in each item. `import` refuses an item with another one. It is not sent if the service does not take it |
| 7 | Is there a flag to hide inherited items in a `list`? | One shared flag for all of the shared configuration, `--own`, applied by `scm`. The old flag had no effect, so nobody misses it: it can wait. The table shows the container |
| 8 | Is there something for `--add-tag` and `--remove-tag`? | No, as in the other domains. If it is asked for, it belongs to the shared part, for every list of texts. Two people who change one long list are the case for it. For the members of groups, [objects-and-identity.md](objects-and-identity.md) asks for such flags (C7 in the [PRD](../PRD.md)). Rules and profiles do not get them |
| 9 | Flags for the translation of a NAT rule and the action of a PBF rule? | No. They are one of several objects, and `update` could not switch between them. The docs page has a file for each usual case |
| 10 | A comma in a repeated flag | An error for the lists of names here (zones, addresses, applications, services, tags), that says to repeat the flag. Not for `--source-user`, because a distinguished name has commas |
| 11 | Internet rules | In the same resource, from a file. No flags. The help says it |
| 12 | Which new clients does `scm` ask for first? | Profile groups: a security rule names one. Then the decryption exclusions and settings. The others in section 9 only when somebody asks |
| 13 | What does `scm` do with default rules and predefined items? | Show them if the service sends them, never export, change or delete them. How to know them depends on check 2 |
| 14 | `.replace` or `.update` for Strata | `.replace`, checked with check 9 before the first release |

## 9. Suggested issues

Each adds its old wordings, grammar entries, docs page and tests: one list, one change, each filter, `--dry-run`. The first three are needed before any rule.

1. **Area `security` with `url-categories`.** Feature `strata-security`, the macro for equal clients, one function that makes the area for both domains. The smallest resource shows that all works. If the area `objects` comes first, take its macro.
2. **Shared: an answer that the SDK cannot read, and one without `data`** (section 7, points 3 and 6). Also for the other areas.
3. **Shared: the rulebase** as part of finding, messages and export (section 7, point 2; decisions 5 and 6). Tested with the resource probe.
4. **`security rules`** without `move`. Both kinds of rule. Round trip of unknown fields. `device` that is no text.
5. **Shared: an action with a second item, and `move` for `rules`** (section 7, point 1). `move` in the list of actions of `registry.rs`.
6. **`decryption-rules`, `app-override-rules` and `auth-rules`** with `move`. Done with D4. Inbound inspection is an error that says so, and not read from raw answers, as [ARCHITECTURE](../ARCHITECTURE.md), section 4, has it until a real tenant needs it.
7. **Order at `import`:** the message after an import and in its dry run (section 7, point 4), and the help of `export` and `import` of all rules.
8. **`url-access`, `file-blocking` and `dns-security`.**
9. **`anti-spyware`, `vulnerability-protection` and `wildfire-antivirus`.** Lists of objects with a name inside.
10. **`decryption-profiles`** and **`qos-profiles`**.
11. **`qos-rules`** with `move` and without `create` in `post`.
12. **`nat-rules`**, only in `firewalls`. Files for the usual translations on the docs page.
13. **`pbf-rules`**, only in `firewalls`, without a rulebase.
14. **Old wordings for the whole area,** with a list of the commands and flags of `strata`, and the migration page. Can go with each issue instead, if the shared test comes first.

**For scm-sdk-rs**, one issue each:

- `QosRuleClient::create` needs the rulebase (`N:1837`).
- `ssl_inbound_inspection` of a decryption rule is an object with `certificates`.
- `fetch` must not fall back to the first item (`sc:664`, `sc:1148`).
- `exact_match` and `exclude_…` do nothing (`sc:284`): apply or remove them.
- `ListPage` hides that `data` is missing (`sc:389`).
- Types for answers insist on what the specification has as optional (5.3).
- `RuleMoveRequest` can go without a rulebase (`sc:164`), and `position` goes with `PUT` and `DELETE`, where the specification has none (`sc:1082`, `sc:1100`).
- Untyped fields: `enabled_devices`, `tenant_restrictions`, `policy_type` in requests, all of an internet rule, `disabled` of a QoS rule, `dynamic_destination_translation` and `fallback` of a NAT rule.
- `NatRuleMoveModel` without a call: remove it, or say where the call is.
- New clients, of which the specification has the paths: profile groups (`S:2365`), decryption exclusions (`S:917`), SSL decryption settings (`S:1432`), data filtering profiles (`S:583`), data objects (`S:750`), DoS protection profiles (`S:1721`) and rules (`S:1882`), HTTP header profiles (`S:2204`), anti-spyware signatures (`S:230`), vulnerability signatures (`S:3325`), URL filtering categories, read only (`S:3027`), URL admin override (`S:3073`), SaaS tenant restrictions (`S:3646`).

## 10. Live checks

Each needs the maintainer's word, each time, and a test tenant. Nothing here needs a commit. Write down only what kind of answer came, never names or addresses.

**Read on 2026-12-26** (#270): the SDK reads every list of this area, the rules in `pre` and `post`, but that of `qos-profiles` only for two folders ([network](network.md), section 10).

**Changed on the same day** (#270), two disabled security rules in the rulebase `pre` of a snippet that no folder had: `create`, `update`, `move --before`, `move --bottom`, `delete`, `export` and `import` worked. The list showed the new order after each `move`. `import --dry-run` of the export found both rules unchanged, and an `import` made a deleted rule again. The second rule came after the first. The service added `log_setting: Cortex Data Lake`, `log_end: true` and `policy_type: Security`. That list had no places of snippets.

**The other six kinds on the same day,** two disabled rules each, in such a snippet: every command worked, in `pre`, for application override rules in `post`, and `move` with `--top` and `--after`. `replace` with a file without a description removed it (9). The second rule came after the first (10). An `import --dry-run` of the export found nothing to change. An authentication rule got `authentication_enforcement: default-no-captive-portal`, and a PBF rule `source_user: [any]`. Not tried: `move` with `--before` and `--bottom`, the other rulebase, other flags, a decryption rule with `decrypt` or of another type than `ssl_forward_proxy`, an authentication rule with a profile, other translations than `dynamic_ip_and_port`, other PBF actions than `discard`, and anything in a folder or for a firewall.

**On a firewall, on the same day,** one security rule in the rulebase `pre` of a folder with 4 places of snippets and one firewall, first disabled and then enabled, for traffic between two documentation addresses: `create` and `delete` worked. The rule came last, after the places, whose order did not change. All four pushes were delivered. `firewalls operations device rules` had the enabled rule after its push, and not the disabled one.

**Changes of rules that the firewall had, on the same day,** in the same folder and rulebase: three enabled rules, each for traffic between two documentation addresses, were made and pushed. `device rules` had all three in their order. Then `update --destination` of the first, `move --before` of the second to the place before the first, and `update --disabled true` of the third worked. The places of snippets did not change. Before the second push the firewall still had the old rules. After it, it had the new address and the new order, and the disabled rule was not in the answer. All three pushes, with that of the deletion, were delivered. Not tried: `replace` and the other forms of `move` for such a rule, moves past the places, the rulebase `post`, a rule that matches traffic, and such changes of the other kinds of rules.

**A NAT rule in the same folder, on the same day,** enabled, with `dynamic_ip_and_port`: `from: [any]` with `to: [any]` got HTTP 400, against the example in the specification. With a zone in both the service took it, last in the list. The zone had only a name, and the push was committed, but not delivered: "from zone … of type unknown and to zone … of type unknown are incompatible in nat rule". After the rule and the zone were deleted, a second push was delivered. With two layer 3 zones, each with an interface, the push of the same rule was delivered, and so was that of its deletion. `device rules` did not have the rule, and its answer had the same size before, during and after, so it most likely has only security rules. Not known: which `any` is refused. Not tried: NAT with traffic, other translations, and a change of a NAT rule that a firewall has.

So 9, 10 and 11 are answered in part: 9 for the description of these six kinds, 10 for all seven in a snippet and for security and NAT rules in a folder, and 11 with two forms of `move` for each kind that has it, `--before` for security rules also in a folder.

**Tried in the evening of the same day** (#308): every command of the profiles and URL categories in a snippet. On a firewall, each push delivered: security rules in `pre` and `post`, with `replace` and every form of `move`; changes of NAT rules, where correcting a refused rule was enough for the next push; and the other five kinds, only disabled. A PUT forgets what is left out, for every kind that was looked at (9). The same name in `pre` and `post` of one container is refused. A URL category needs `type`, and one in two lists of a URL access profile is HTTP 409. Not tried: a rule that matches traffic, these other kinds enabled, and moves past the places.

**On 2026-12-28** (#270): one push with an enabled rule of every kind was delivered. What the firewall listed then could not be read. In a new folder, each attached snippet had an entry among the rules, so these are the places of snippets. `move --top` put a rule before the last of four places; a move next to a place is HTTP 400. For NAT, `from: [any]` is taken and `to: [any]` is HTTP 400. A rule cannot have the name of one in the folder above, in `pre` (14). A PUT with the wrong `position` is taken and changes no side (13). A move next to a rule of another folder is HTTP 400 (12). Without `position` the list was as long as that of `pre`, with no test rule in `post` (6, in part).

**Read only**

1. `list` of all 16 resources in one folder. Does the SDK read each? Which type fails, and on what?
2. Are there items without `id`, without a container, or with a container that nobody made? Are the default rules in the list, in which rulebase, and at which place? Are predefined profiles there?
3. Is the order of `rules list` the order in the web interface? For `pre` and `post`, and for a folder that inherits. Where do the inherited rules stand?
4. Is `total` there, and the same on every page? Is a page ever shorter than the limit with more to come? Use a small `limit`.
5. Does `name` in the query find the whole name, or a part of it? What comes for a name that is not there?
6. Does a `list` without `position` fail, or is it `pre`?
7. Which form does `device` have for a rule in a folder? A decryption rule for inbound inspection? The `fallback` of a NAT rule? Has a QoS rule more fields than the specification?
8. Does `get` say the rulebase?

**Changes, with a dry run first, in a folder that is made for it, on disabled rules with a name that is easy to find, and deleted after**

9. Make a security rule with a description. Change it with a `PUT` that leaves the description out. Is it gone? That is the check for `.replace`. The same once for a profile, a NAT rule, and an authentication rule, because it is another service.
10. Where does a new rule go, the top or the end? For each kind of rule.
11. `move` in all four forms, and read the list after each. For a QoS rule and an authentication rule too, which answers 201 and not 200 (`I:239`-`241`).
12. `move` with a rule of another container, of the other rulebase, or an inherited one: what is the error?
13. `PUT` and `DELETE` with the wrong `position`. Only on a rule of the check itself. Does the rule change sides?
14. The same name twice: in `pre` and `post`, in a folder and in its parent.
15. `timeout` of an authentication rule: which unit does the web interface show?
16. `DELETE` of an inherited rule from the folder below, on a rule of the check itself. What does the service say?
17. Delete a profile that a rule uses. Is the answer a 409 with the name of the rule?
