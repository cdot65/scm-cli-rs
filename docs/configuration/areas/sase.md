# What only `sase` has (`scm sase deployment`, `mobile-agent`, `ztna`, `adem`, `insights`)

How to read this file. The SDK is `scm-sdk` 0.12.0, read at `origin/main` of `scm-sdk-rs`. Facts are cited as `path:line`, with these short forms:

- `dep` = `crates/scm-sdk/src/prisma_access/deployment.rs`, `mob` = `…/mobile_agent.rs`, `ztna` = `…/ztna.rs`, `adem` = `…/adem.rs`, `ins` = `…/insights.rs`, `mod` = `…/mod.rs`
- `cfg` = `crates/scm-sdk/src/scm_config.rs`
- `m-dep/` = `crates/scm-sdk/src/models/prisma_access_deployment/`, `m-mob/` = `…/prisma_access_mobile_agent/`
- `s-dep`, `s-mob`, `s-ztna`, `s-adem`, `s-ins` = the vendor's OpenAPI texts under `contracts/vendor/pan-dev/fdd6556/openapi-specs/`: `scm/config/sase/deployment/deployment-services.yaml`, `scm/config/sase/mobileagent/mobile-agent.yaml`, `access/ztna/latest_ztna_connector-v1.1.yaml`, `access/adem/New-ADEM-Spec.yaml`, `access/insights/3.0/paloaltonetworks-insights_30.yaml`. They are the vendor's claim, not something observed.
- `old:` = prisma-airs-cli. `ref` = its `docs-site/docs/reference/commands/strata.md`, `cmd` = `docs-site/docs/commands/strata.md`, `guide` = `docs-site/docs/getting-started/new-prisma-access-tenant.md`, `sdoc` = `docs/STRATA_CLI_DESIGN.md`, other paths under `src/` are its source.
- `DESIGN`, `AGENTS` and `crates/scm-cli/…` are of this repository.

"Old CLI" marks what only prisma-airs-cli says. UNKNOWN means that no source here establishes it. Nothing was tried against a tenant for this document. New names that are not in DESIGN are proposals.

## 1. Summary

| | `deployment` | `mobile-agent` | `ztna` | `adem` | `insights` |
|---|---|---|---|---|---|
| SDK feature | `prisma-access-deployment` | `prisma-access-mobile-agent` | `prisma-access-ztna` | `prisma-access-adem` | `prisma-access-insights` |
| Clients | 7, one for each resource | 13, one for each resource | `ZtnaClient` with 8 clients in it (`ztna:856-925`) | `AdemClient` | `AlertsClient` (`ins:298`) |
| Host | `strata`; `sase` for remote networks | `strata`; `sase` for `locations` and `enablement` | `sase` | `sase` | `strata` in the SDK, `sase` in the vendor's text (`s-ins:4173`) |
| Path | `/config/deployment/v1`, `/sse/config/v1` (`dep:53-60`) | `/config/mobile-agent/v1`, `/sse/config/v1/mobile-agent` (`mob:81-101`) | `/sse/connector/v2.0/api` | `/adem/telemetry/v2` | `/insights/v3.0/resource/query` (`ins:29`) |
| Paging | `offset`, `limit`, `total`; three have none | the same; four have none | `offset`, `limit`, `total` (`ztna:213-226`) | a text inside a parameter, seven calls only | none: at most 5000 rows (`ins:31`) |
| Kind | configuration | configuration | configuration that acts at once or not: UNKNOWN | reports, read only | reports, read only |
| Seen live by the SDK's author | reads (`docs/PRISMA_ACCESS.md:102`) | reads (the same) | never (`docs/PRISMA_ACCESS_ZTNA_ADEM.md:54-59`) | never (the same) | `alerts.list`, `get_statistics`, `get_timeline` (`docs/PRISMA_ACCESS.md:102`) |

- **Sign-in:** all use the tenant's OAuth client (`require_auth(Strata)`, for example `ztna:856-858`). No other credential.
- **Each client can be made by itself** with `new(client)`, so `scm` needs no `PrismaAccessClient` (`mod:132`). `Connection::client` gives it the client for the host (`crates/scm-cli/src/connection.rs:80`).
- **Containers:** only remote networks take one. Service connections always live in the folder `Service Connections` (`dep:55`, any other is refused at `dep:234-244`), and the mobile agent in `Mobile Users` (`mob:81`, `mob:109-119`). The SDK adds both. The rest has none.
- **Rulebase:** nothing here has one.
- **Two headers of a region:** insights needs `X-PANW-Region` in every request, and ZTNA takes `x-panw-region`. See decision 1.
- **The tenant's ID:** ADEM requires it as a header (`adem:317-322`) and insights takes it (`cfg:27-29`). The SDK's client gets it from the OAuth context, or `scm` gives it: `with_tenant_id`, `AlertsClient::new(client, region, tenant_id)`.
- **A tenant without the license** gets HTTP 424 or 401 from ZTNA and ADEM (`docs/PRISMA_ACCESS_ZTNA_ADEM.md:55-58`). An error must not read as a wrong password.
- **Candidate or running:** a change of `deployment` and `mobile-agent` changes the candidate configuration, and only a commit makes it act (`guide:69-72`, old CLI). Which folders a commit must name is in the area file of `commit`. Whether a change of ZTNA needs a commit is UNKNOWN.

## 2. Resources

"By" says how an item is identified. All lists of the first two tables page by `offset` and `limit` (1 to 5000, `cfg:357`), unless the notes say otherwise.

### `scm sase deployment …`

| Resource (old name is the same) | Verbs that the API can do | Container flag | By | SDK calls (`dep`) | Notes |
|---|---|---|---|---|---|
| `remote-networks` | list get create update replace delete export import | `--folder` (decision 3) | UUID, name | create 92, get 108, update 124, delete 142, list 154, list_all 172, fetch 190 | Host `sase`. Name at most 63 characters (`s-dep:2019`) |
| `service-connections` | the same | none, the folder is fixed | UUID, name | create 247, get 263, update 279, delete 297, list 309, list_all 328, fetch 347 | |
| `bandwidth-allocations` | the same | none | name only, which cannot be changed | create 392, update 408, get 424, fetch 442, delete 454, list 476, list_all 494 | The name is a compute region. The PUT has no ID in its path. `delete` needs the termination nodes too (section 5) |
| `internal-dns-servers` | the same | none | ID, name | create 633, get 649, update 665, delete 683, list 695, list_all 713, fetch 731 | |
| `bgp-routing` | get update replace export import, and `reset` | none | singleton | get 549, create 556, update 565, delete 591 | SDK `create` is the same PUT as `update`. SDK `delete` is a PUT of defaults |
| `shared-infrastructure-settings` | get update replace export import | none | singleton | get 838, update 852 | Six fields can be set, of which `scm` sends three (section 5, 14). The answer has a secret |
| `locations` | list get | none | `value` | list 775, fetch 785 | Read only, one answer without a page or a count. Name at `/display` |

### `scm sase mobile-agent …`

| Old name | New name | Verbs that the API can do | By | SDK calls (`mob`) | Notes |
|---|---|---|---|---|---|
| `agent-profiles` | same | list get create update replace delete export import | name, fixed | create 153, update 169, list 183, list_all 202, fetch 221, delete 240 | Two secrets. An update answers with nothing (`s-mob:139`) |
| `agent-versions` | same | list get | the text itself | get 282, list 289, fetch 294 | Items are plain texts. SDK `get` is the whole answer, `list` its texts |
| `auth-settings` | same | list get create update replace delete export import, and `move` | name, fixed | create 336, get 357, update 371, delete 394, move_rule 413, list 438, list_all 457, fetch 476 | An update answers with nothing (`s-mob:294`). The order matters |
| `tunnel-profiles` | same | list get create update replace delete export import | name, fixed | create 927, update 940, list 953, list_all 972, fetch 991, delete 1010 | No call changes the order |
| `forwarding-profiles` | same | the same | UUID, name | macro `mob:495-657` (create 532, get 554, update 570, delete 588, list 600, list_all 619, fetch 638), client 659 | |
| `forwarding-destinations` | same | the same | UUID, name | the same macro, client 670 | |
| `forwarding-proxies` | same | the same | UUID, name | the same macro, client 681 | |
| `forwarding-source-apps` | same | the same | UUID, name | the same macro, client 692 | |
| `forwarding-user-locations` | same | the same | UUID, name | the same macro, client 703 | |
| `infrastructure-settings` | same | get create update replace delete. No `list`, `export` or `import` as they are elsewhere | name | create 801, update 816, list 831, fetch 873, delete 883 | The list needs a name (`s-mob:480`). Create and update answer with nothing (`s-mob:519`, `:547`) |
| `global-settings` | same | get update replace export import | singleton | get 740, update 753 | An update answers with nothing (`s-mob:457`) |
| `locations` | same | get replace export import | singleton | get 1077, list 1123 (the same call), update 1136 | Host `sase`. A PUT of the whole list. Can answer with several entries |
| `enablement` | same | get, and the action `enable` | singleton | get 1180, enable 1192 | Host `sase`. Cannot be undone |

None has a container flag. The items show `folder`, which is always `Mobile Users`.

### `scm sase ztna …`

All in the client of the region (decision 1). An item has a name and an ID at `/oid`, but a wildcard has it at `/id` (`s-ztna:763`, `ztna:744`).

| Old name | New name | Verbs that the API can do | SDK calls (`ztna`) | Notes |
|---|---|---|---|---|
| `connector-groups` | same | list get create update delete | list 999, create 1014, get 1029, update 1043, delete 1061 | Only the description and `pba_project_name` can be changed (section 5) |
| `connectors` | same | list get create update delete | list 1261, create 1276, get 1293, update 1303, delete 1321 | Only the description can be changed (section 5) |
| `applications` | same | list get create update delete export import | macro 1587-1735: list 1596, create 1611, get 1627, update 1641, delete 1659 | The vendor calls them FQDNs |
| `subnets` | same | the same, but only list, get and delete so far | the same macro | SDK and vendor differ about `ip_subnets` (section 5) |
| `wildcards` | same | the same | the same macro | |
| `connector-images` | same | list | list 1578 | Answer without a type in the SDK, a list of texts for the vendor (`s-ztna:2438-2460`) |
| `discovered-applications` | same | list | list 1749 | An item is a tenant's count with a list of applications in it (`s-ztna:1307-1350`), not one application |
| `tenant license` | `license` | get | license 943 | Singleton |
| `tenant status`, `start-onboarding`, `start-offboarding` | `onboarding` | get, and the actions `start` and `start-offboarding` | status 950, start_onboarding 959, start_offboarding 971 | Singleton. Status is `ok`, `not_found` or `delete_in_progress` (`s-ztna:200-208`) |
| `connectors pcaps` | `packet-captures` | list, and `start`, `stop`, `download` | list_pcaps 1455, create_pcap 1468, stop_pcap 1484, download_pcap 1499 | Belong to a connector: `--connector` |
| `connectors tech-support` | `tech-support-files` | the same | list_tech_support_files 1512, create_tech_support_file 1525, stop_tech_support_file 1538, download_tech_support_file 1553 | The same |

### `scm sase adem …`

Thirteen reports. Each is a singleton with `get`, as `airs gateway telemetry` has them (`crates/scm-cli/tests/grammar/registry.rs:255-272`). Required and allowed values are the vendor's.

| Resource (old command, without `get`) | SDK call (`adem`) | `--endpoint-type` | `--response-type` | Also |
|---|---|---|---|---|
| `agent-properties` | 337 | required: `muAgent`, `rnAgent` | required: `summary`, `timeseries` | `--filter` is **required** (`s-adem:67-73`); `--include` |
| `agent-metric` | 352 | required: `muAgent`, `rnAgent` | required: `timeseries`, `grouped-summary` | `--group` |
| `agent-score` | 367 | required: `muAgent`, `rnAgent` | required: all but `grouped-distribution` | `--include`, `--group`, `--result-filter`, `--pagination`, `--distribution-by` |
| `application-metric` | 382 | required: all four | required: `summary`, `timeseries` and both grouped | `--group`, `--pagination` |
| `application-score` | 397 | required: all four | required: all six | `--include`, `--group`, `--result-filter`, `--pagination` |
| `internet-metric` | 412 | required: all four | as `application-metric` | `--group`, `--pagination` |
| `nav-traffic` | 427 | none | as `application-metric` | `--group` |
| `route-hops` | 442 | required: all four | none | |
| `rum-metric` | 457 | none | required: all six | `--group`, `--include`, `--result-filter`, `--pagination` |
| `rum-score` | 472 | none | required: all six | as `rum-metric`, and `--distribution-by`, `--distribution-score` |
| `zoom-participant` | 487 | none | none | |
| `zoom-participant-score` | 502 | none | required: all but `grouped-distribution` | `--include`, `--group` |
| `zoom-qos` | 517 | none | required: all six | `--group`, `--include`, `--result-filter`, `--pagination` |

All take a filter and a window. The four endpoint types are `muAgent`, `rnAgent`, `muProbe` and `rnProbe`. The six response types are `summary`, `timeseries`, `distribution` and each of them after `grouped-`. Sources: `s-adem:16`, `:113`, `:210`, `:338`, `:447`, `:572`, `:681`, `:773`, `:856`, `:975`, `:1107`, `:1179`, `:1273`.

### `scm sase insights …`

| Old name | New name | Verbs | By | SDK calls (`ins`) | Notes |
|---|---|---|---|---|---|
| `alerts` | same | list get, and the actions `show-stats` and `trend` | `alert_id`, no name | list 363, get 428, get_statistics 446, get_timeline 482 | A POST that only reads |
| `alerts query` | `query`, a task of the area | none | | query 330, query_resource 344 | Any resource of Insights |

`alerts` is not in the vendor's text, which has 32 other resources (`s-ins:30-4066`). Only the SDK and the old CLI know it. An alert is not an incident of `scm incidents`: the two come from different APIs.

### Methods of the SDK that `scm` does not use

- `list_all` everywhere, `crud_fetch_by_name` through `fetch`, `get` of bandwidth allocations and of auth settings: see section 5.
- `BgpRoutingClient::create`: the same as `update`.
- `MobileUsersLocationsClient::list`: the same as `get`.
- The facade `PrismaAccessClient` with `with_sase_endpoint`, `with_sase_client`, `with_region`, `with_tenant_id`, its getters `client`, `sase_client`, `region`, `tenant_id`, one method for each client (`mod:200-348`) and the `_at` forms with a host of their own (`mod:212`, for remote networks, mobile users, ZTNA and ADEM). `Connection` does all of this.
- The builders and `with_…` methods of the options (`ztna:109-193`, `adem:86-163`, `ins:60-260`), which the calls use.

### In the vendor's text, but not in the SDK

- Application defaults: `POST /config/deployment/v1/enable` (`s-dep:230`). A new tenant needs them, and normally the web interface makes them.
- Service connection groups (`s-dep:758`), traffic steering rules (`s-dep:974`), sites (`s-dep:1135`), `POST /remote-networks:query` (`s-dep:1292`) and `POST /sites:query` (`s-dep:1377`).

The old CLI has none of them either, so 1.0 does not need them (DESIGN section 9).

## 3. Actions and hand-written commands

| Command | What it does | How to build it |
|---|---|---|
| `deployment bgp-routing reset` | A PUT of defaults that the SDK has written down: default routing, no asymmetric routing, no outbound routes, the rest false (`dep:591-603`) | Action of a singleton. Asks, has `--force` and `--dry-run`. Reads again afterwards, because the SDK returns nothing. The verb is registered |
| `mobile-agent auth-settings move <item>` with exactly one of `--top`, `--bottom`, `--before <ITEM>` and `--after <ITEM>` | Changes the place of an entry. The first that fits decides how a user signs in | Action. Same flags as `move` of the rules: the area file of security decides them. Reads the list afterwards and says the new place |
| `mobile-agent enablement enable` | Turns on Mobile Users. Neither the API nor the CLI can turn it off (`guide:278-283`, old CLI) | Action. Looks first and sends nothing if it is on. Asks, has `--force` and `--dry-run`. If the answer is empty it reads again, and says "requested" while it is still off |
| `ztna onboarding start` | Starts the onboarding. HTTP 202 without a body (`s-ztna:1519`) | Action, only requested. `onboarding get` shows the state |
| `ztna onboarding start-offboarding` | "Marks the tenant for deletion and triggers the cleanup" (`s-ztna:1531-1532`): all connectors, groups and applications | Action, only requested. Asks, has `--force` and `--dry-run`. The question says that everything in ZTNA Connector goes, and not the tenant itself |
| `ztna connectors quiesce <item>`, `activate <item>`, `show-state <item>` | Sets the mode of a connector, `QUIESCE` or `ACTIVE`, and shows it. The two words are only in the old CLI (`ref:23240`): for the vendor the mode is any text (`s-ztna:970-976`). What a quiesced connector does with open and new sessions is UNKNOWN. SDK get_quiesce 1348, set_quiesce 1363 | Actions. `quiesce` asks, because nobody knows whether users lose access. The answer is 204 without a body (`s-ztna:2133`) |
| `ztna connectors` and `connector-groups schedule-upgrade <item> --image <ID> --download-at <TIME> --upgrade-at <TIME>` | Makes the plan, or changes the one that is there. SDK create and update: groups 1174 and 1203, connectors 1382 and 1411. For a group also `--rolling` and `--drain-timeout` | Action. It looks for a plan first and takes POST or PUT. **Asks if a time is left out**, because the service then upgrades at once (`s-ztna:866-879`, `:983-996`) |
| `… show-upgrade <item>` | The plan and its state in one: get 1190 and status 1232, connectors 1398 and 1440 | Action |
| `… cancel-upgrade <item>` | Removes the plan: 1219, connectors 1427 | Action. HTTP 202: only requested. Asks |
| `ztna connector-groups list-connectors <item>`, `list-applications`, `list-subnets`, `list-wildcards` | What belongs to a group: 1110, 1126, 1142, 1158 | `.item_list_by_offset`, as `list-mcp-servers` of the gateway |
| `ztna <resource> filter-values [--field <NAME>] [--search <TEXT>]` | The fields that can filter, or the values of one: groups 1071, connectors 1331, applications, subnets and wildcards 1669, discovered applications 1764 | Hand-written, no item |
| `ztna packet-captures start --connector <ITEM> --interface <I>` | Starts a capture at a customer's connector. Interfaces: `internal`, `external`, `tunnel`; protocols TCP, UDP, ICMP, ARP (`s-ztna:1059-1075`) | Hand-written or a parent with a `create`. Asks nothing: it changes no configuration. Says how to stop it |
| `… stop <item> --connector`, `… download <item> --connector --to-file <PATH>` | Ends a capture, saves its file | `download` writes a **new** file with mode 0600, never standard output. The file has the traffic of users |
| `ztna tech-support-files start`, `stop`, `download` | The same. `start` answers with nothing, not even an ID | `start` lists afterwards. If more than one is new, it says that it cannot tell which |
| `insights alerts show-stats [--days N] [--group-by F] [--with-notifications]` | How many alerts there are for each severity or other field | Hand-written. Default 30 days (`ins:199-207`) |
| `insights alerts trend [--days N] [--interval hour\|day] [--state S]` | The same over time | Hand-written. Default 7 days, by hour, state `Raised` (`ins:241-249`). Another state counts by `updated_time` and not by `raised_time` (`ins:491`): help says it |
| `insights query --resource <PATH> --file <FILE>` | Sends a query to any resource. The body has `properties`, `filter`, `count` and `histogram` (`ins:33-48`) | Task. Prints the rows, and in JSON the header too |

New verbs for the grammar test: `move`, `enable`, `start-offboarding`, `quiesce`, `activate`, `show-state`, `schedule-upgrade`, `show-upgrade`, `cancel-upgrade`, `list-applications`, `list-subnets`, `list-wildcards`, `list-connectors`, `filter-values`, `stop`, `download`. `start`, `reset`, `show-stats` and `trend` are registered (`crates/scm-cli/tests/grammar/registry.rs:106-231`). `stop` and `download` take an item. No resource here may be called like one of them.

## 4. Secrets

What the service sends back was never established for any configuration secret here. The vendor marks some as `format: password`, which says nothing about answers.

| Field | Where | In | What the service sends back |
|---|---|---|---|
| `protocol.bgp.secret` | `remote-networks` | request, answer (`m-dep/remote_networks.rs:119`, `s-dep:2139`) | UNKNOWN |
| `protocol.bgp_peer.secret` | `remote-networks` | request, answer (`m-dep/remote_networks.rs:281`, `s-dep:2067`) | UNKNOWN |
| `ecmp_tunnels[].secret`, and `ecmp_tunnels[].protocol.bgp.secret` in the vendor's form | `remote-networks` | request, answer (`m-dep/remote_networks.rs:386`, `s-dep:2091-2095`) | UNKNOWN |
| `protocol.bgp.secret`, `bgp_peer.secret` | `service-connections` | request, answer (`s-dep:2217`, `:2184`) | UNKNOWN |
| `api_key` | `shared-infrastructure-settings` | answer only (`s-dep:2291`) | UNKNOWN. The old CLI treats it as a secret in clear and hides it itself (`cmd:165`) |
| `egress_ip_notification_url` | `shared-infrastructure-settings` | request, answer | An address. Can have a user name and password in it (`sdoc:157`, old CLI) |
| `agent_ui.passcode` (64 characters), `agent_ui.uninstall_password` (32) | `agent-profiles` | request, answer (`s-mob:1991-2002`) | Each that there is, encrypted, beginning with `-AQ==` (seen on 2026-12-26, issue 305). A PUT with that text keeps it, so `scm` sends it back if nothing is said of the secret (#309) |
| `token_secret` | the status of connectors and connector groups in their lists (`s-ztna:274`, `:446`) | answer only | UNKNOWN. The old CLI treats it as a secret in clear and hides it (`src/commands/strata/ztna.rs:4-6`). Its use is not described |
| `token_active` | the same (`s-ztna:272`, `:444`) | answer only | The same. Its meaning is UNKNOWN, so it is hidden too |
| what an image can say of itself | `connector-images` | answer without a type (`ztna:1578`) | UNKNOWN. The vendor documents a list of texts. `scm` shows those, and refuses any other answer without showing it |
| texts in packet captures and tech support files | `download` | a file | Private data and perhaps secrets. Only to a new private file |

- `token_secret` ends in `secret`, so `scm` would hide it anyway, but `token_active` would not be found by its name: name both. `token_state` is public (`src/commands/strata/ztna.rs:5`).
- **Whether a user needs the token to start a connector** is UNKNOWN, and the name suggests it. The old CLI never shows it. See decision 6.
- `cookie_encrypt_decrypt_cert` of agent and tunnel profiles is the name of a certificate, not a secret.
- **Private data, no secrets:** `agent-properties` has the user name, the computer, its public address and its place (`s-adem:1668-1834`). `zoom-participant` has the name, email address, MAC address and subject of the meeting (`s-adem:2767-2905`). Alerts have `primary_impacted_objects` and `resource_context`, which can name users and sites. Static address pools name users and groups. The filters that a user types can name a person. They are a query, and a query is never in the trace (AGENTS).

## 5. Quirks that lose data or mislead

**In all configuration here**

1. **Every update is a PUT,** and no source says that the service keeps what is left out. Send the whole item. If the SDK's type for the change lacks a field that the item has, refuse, as DESIGN section 3 says.
2. **The BGP secrets** can come back in clear, masked, encrypted or not at all: UNKNOWN. So they have `WhenUnchanged::Refuse`: a change of such an item asks for the secret again. A live check may allow more, as it did for the passcode and the uninstall password of an agent profile (#309).
3. **Never use `fetch` to find an item.** If the answer has items but none with the name, the SDK returns the first one (`cfg:657-667`). `get` of bandwidth allocations goes the same way (`dep:424`). Page with `list` and compare.
4. **Never use `list_all`.** It ends at a page that is shorter than asked for and does not compare with the total (`cfg:728-769`). The shared list does.
5. **An invented total.** Where the service answers with a bare list or one object, the SDK gives the number of items as the total (`cfg:772-815`). A cut list then looks whole. Mobile users locations do the same (`mob:1086-1118`).
6. **`exact_match` and `exclude_…` of the SDK's options are never sent** (`cfg:348-381`). So the old flags, which the old CLI gives to those options (`src/strata/list_query.rs:125-129`), change nothing. `scm` does not take them over.

**Deployment**

7. **Remote networks with several tunnels.** The vendor puts BGP under `ecmp_tunnels[].protocol.bgp` and requires it (`s-dep:2084-2099`). The SDK has the same fields directly in the tunnel (`m-dep/remote_networks.rs:365-390`), and no `protocol`, `rn_ipv6`, `same_as_primary` or IPv6 address as a named field. They survive only as unknown fields. Which form the service takes is UNKNOWN, so nothing about `ecmp_tunnels` gets a flag.
8. **What a remote network needs depends on other fields:** `ipsec_tunnel` without several tunnels, `ecmp_tunnels` with them, `spn_name` with `license_type` `FWAAS-AGGREGATE` (`s-dep:2024-2082`). `license_type` is required by the vendor and optional in the SDK. A tenant licensed by sites cannot use this resource at all (`guide:118-122`, old CLI).
9. **`region` of a remote network is not the scope `--region`.** It is the `region` of a location, and the bandwidth allocation takes `aggregate_region` as its name (`guide:115-116`, old CLI). Whether `region` or `value` is right where they differ is UNKNOWN (`guide:505`).
10. **`delete` of a bandwidth allocation** wants the name and a list of termination nodes, and refuses an empty list (`dep:454`, `dep:512-521`). Whether it removes those nodes or the whole allocation is UNKNOWN. An allocation without nodes cannot be deleted through the SDK.
11. **`spn_name_list` of an allocation** is made by the service, perhaps only after a commit (`guide:254-256`, `:506`). A PUT that leaves it out could remove nodes that remote networks use. Send what the item has.
12. **BGP routing:** `routing_preference` is one of two objects, `{"default": {}}` or `{"hot_potato_routing": {}}` (`s-dep:1916-1928`). Never send both.
13. **Defaults of `reset` are the SDK's,** not the service's. Whether they are what a new tenant has is UNKNOWN. Help says which values they are.
14. **Shared infrastructure settings:** the answer has 12 fields and a PUT takes six (`s-dep:2265-2330`). `ipv6` can be read but not set. The two lists of blocks have hyphens in their names, unlike all others, and take at most 100 entries (`dep:62`). **A real tenant answers in another form** (seen on 2026-12-26, issue 307, and scm-sdk-rs issue 54): four lists of blocks, with underscores and two of them for IPv6, and `egress_ip_notification_url` as an object with `msg`, `@status` and `result`, which has `total-count` and `url`. Which form a PUT takes is UNKNOWN, so `scm` sends only the three fields that both name in the same way.
15. **A wrong infrastructure subnet is hard to undo:** a later change needs a request to the vendor and a maintenance window (`guide:62-65`, old CLI).
    **Asked for a name, `internal-dns-servers`, `remote-networks` and `service-connections` answer with the item alone,** without `data` and `total` (seen on 2026-12-26, issue 304). The SDK makes an empty page of that and keeps the fields beside it (scm-sdk-rs issue 51), so `page` in `sase/deployment/mod.rs` takes the item from there. Without a name, a list without a total stays an error.

**Mobile agent**

16. **Seven writes can answer with nothing:** update of `agent-profiles`, `auth-settings`, `global-settings`, `infrastructure-settings` and `locations`, create of `infrastructure-settings`, and `enable`. Use `.answers_with_receipt`, so that `scm` reads again and compares.
    **`agent-profiles` and `tunnel-profiles` answer a POST and a PUT with a list of one** (seen on 2026-12-26, issue 305), which the SDK cannot read (scm-sdk-rs issue 52). So `scm` sends these itself. The service also adds `agent_ui` with a `welcome_page` to every profile.
17. **`infrastructure-settings` cannot be listed.** Without the right name nothing can be found, and an empty answer does not say what names there are. So no `list`, `export` or `import` in the usual sense.
18. **`auth-settings` is an ordered list,** and the old guide puts a new entry for `Any` before all others (`guide:315-321`). That the first entry that fits wins is likely but not written down. A new entry went to the end of the list, under a name that the service made up: it ignores the one that it gets (seen on 2026-12-26, issue 305). An import does not put entries in order. Help and a message after `create` say so.
19. **`user_credential_or_client_cert_required`** is required by the vendor (`s-mob:2413-2416`), optional in the SDK, and nobody explains it (`guide:507-508`).
20. **`locations`** is replaced as a whole. The names of the regions, such as `americas`, are not documented (`guide:504`). An empty list selects no location at all, and the old CLI asks before that (`cmd:189`). If the service answers with several entries, the old CLI gives up (`src/commands/strata/mobile_users_bulk.rs:5-10`).
21. **`global-settings.manual_gateway`** wants the locations of the infrastructure settings (`s-mob:2439`), in a field `deployment` that no text describes.
22. **Several oneOf:** a forwarding profile is one of `pac_file`, `global_protect_proxy` and `ztna_agent` (`s-mob:2827-2830`), a user location has either internal host detection or addresses (`s-mob:3104`, but at the top of the item and with the addresses as texts, not below `choice`, which the service drops without a word: seen on 2026-12-26, issue 306, and scm-sdk-rs issue 53), a gateway is a name or an address (`s-mob:2117`), WINS is `yes` or `no`, a cookie lives for days, hours or minutes. These go in a file. Two of them at once are refused before a request.
23. **Static address pools** have `location_groups`, `devices`, `lease_period` and `grace_period` (`s-mob:2781-2799`) that the SDK does not name. They survive as unknown fields.
24. **`agent-versions`** are texts in the SDK (`m-mob/agent_versions.rs:106`), although it also has a type with a date and a recommendation (`:11`). If the service sends objects, the call fails.

**ZTNA**

25. **Creates and changes answer with nothing, not even an ID** (`ztna:1014`, `:1043`, `:1276`, `:1611`, `:1641`). `scm` has to find the new item by its name. Names may not be unique, so it looks for the name first, and after the create takes the one with the ID that was not there before.
26. **Much cannot be changed, and nothing says so.** The vendor marks as read-only in a change: name, autoscale, user ID and NGFW of a group (`s-ztna:209-262`), name and group of a connector (`s-ztna:396-420`), the FQDN of an application (`s-ztna:569`) and of a wildcard (`s-ztna:760-763`). The old CLI had flags for them (`ref:22562`, `ref:22995`). Whether the service refuses or ignores such a change is UNKNOWN. So they are `only_on_create`, and `.answers_with_receipt` finds what was ignored.
27. **A change of a group can send back its token:** the old CLI put the whole item, as the service gave it, into the PUT (`src/commands/strata/ztna.rs:1102-1152`), and the SDK's type keeps unknown fields such as `token_secret`. `scm` sends only the fields of the vendor's type.
28. **`ip_subnets` is one text in the vendor's document** (`s-ztna:688-690`, `:1202-1204`) and a list in the SDK (`ztna:697`, `:713`). If the vendor is right, every list and every create of subnets fails. The same with `message` of a packet capture: a number for the vendor (`s-ztna:1086-1088`), a text in the SDK (`ztna:605`), and `port`: a text for the vendor, a number in the SDK (`ztna:576`).
29. **`group` of an application, subnet or wildcard can be several IDs with commas between them** (`s-ztna:559`). The flag is repeated instead, and takes names.
30. **Deletions are only requested:** HTTP 202 for each of them (`s-ztna:1683`, `:2055`, `:2570`, `:2725`, `:2880`). `scm` must not say that the item is gone.
31. **Creates have defaults that surprise:** `app_enabled` is false, `icmp_allowed` is true, and an application without a port gets TCP 443 (`s-ztna:570-622`). Help says so, and the message of `create` says that a new application is off.
32. **The region goes missing in 17 calls:** upgrades, packet captures, tech support and images do not send it (`ztna:1182-1225`, `:1390-1433`, `:1461-1562`, `:1578`). The vendor does not list the header there either. Whether they then act in the right region is UNKNOWN.
33. **`limit` can be 0,** and no maximum is stated (`s-ztna:67-76`). The page's `limit` and `offset` can be missing in the SDK's type (`ztna:213-226`). Ask for 100.
34. **Wildcards** have ports and a probe in the vendor's document (`s-ztna:764-797`), and the SDK does not name them (`ztna:742-785`). They survive as unknown fields.

**ADEM and Insights**

35. **ADEM's window** is in seconds since 1970 (`start`, `end`, at most 2147483648, `s-adem:37-50`) or a word such as `last_7_days`. Only examples of the words are known. What the service takes without any of them is UNKNOWN.
36. **Paging inside a text:** `page==0;limit==10;sortBy==…` (`s-adem:1090`). Whether an answer says that there is more is UNKNOWN, so `scm` cannot promise that a report is whole. A status message says so when a page was asked for.
37. **A required filter** (`agent-properties`), endpoint type and response type were optional flags in the old CLI, which then sent a request that the vendor says is wrong.
38. **`alerts list` can be cut without a sign.** There is no total and no offset, and the SDK asks for 100 rows without another number (`ins:418`). Ask for one row more than `--limit`, at most 5000. If all 5000 come, `--all` is an error: a part is never shown as the whole.
39. **`start_time` has two meanings:** below 365 it is a number of days, otherwise seconds since 1970 (`ins:383-400`). `scm` has `--days`, and `--start` and `--end` in RFC 3339, and turns them into one of the two. The end is always seconds. Whether alerts have seconds or milliseconds is UNKNOWN: the old CLI passes on what is typed.
40. **The window goes by the last change** of an alert and not by when it was raised (`ins:383-411`).
41. **The host of Insights** is `sase` for the vendor and `strata` for the SDK. `strata` has answered (`docs/PRISMA_ACCESS.md:102`). The vendor calls the region header of the `sites` resources `PANW-Region` (`s-ins:3457`), and the SDK always sends `X-PANW-Region`.
42. **An error after a report may say that the service "may have acted".** `scm` knows a read by the name of the call. It does not know `prisma_access.insights.query`, the 13 names under `prisma_access.adem.`, nor `status`, `license`, `filters`, `download`, `applications`, `connectors`, `subnets` and `wildcards` under `prisma_access.ztna.` (`crates/scm-cli/src/error.rs:211-240`).

**Inherited and predefined items:** no source here speaks of any for `deployment` and `mobile-agent`. An alert, a location, an agent version and an image are made by the service. Whether a new tenant has a default entry in `auth-settings` or `agent-profiles`, and whether it can be deleted, is UNKNOWN.

## 6. Old to new commands

All old commands start with `airs strata` or `scm strata`, new ones with `scm sase`. The old areas had short names: `dep`, `mobile`, `gp`, `insight`, `alert`. Each resource also answered to its singular form and to other spellings (`sdoc:306-342`), such as `network-locations`, `shared-infra`, `bgp`, `mobile-users-locations`, `mobile-users-enable`, `forwarding-profile-destinations`, `authentication-settings`, `apps`, `groups`, `images`, `discovered-apps` and `tech-support-files`. None of them is kept. The error for each names the new form.

### Verbs, everywhere in `deployment` and `mobile-agent`

| Old | New |
|---|---|
| `list`, `get`, `create`, `update`, `delete` | The same |
| `backup --file <PATH> --format yaml\|json` | `export --to-file <PATH>`, with `--output json` for JSON |
| `load --file <PATH> --on-conflict error\|skip\|update` | `import --file <PATH> --if-exists fail\|skip\|update` (#363). Without the flag, it changes an item that is there |
| `create --file` with flags beside it | One of the two |
| `update --file` | `replace --file` for a whole item, `import --file` for the changes |
| `--set`, `--set-string`, `--clear`, all `--clear-…`, `--add-…`, `--remove-…` | None: `export`, edit, and `replace --file` |
| `list --limit` with `--offset` and `--all` | `--limit` is a total |
| `list --exact-match`, `--exclude-folder`, `--exclude-snippet`, `--exclude-device` | None: the SDK never sent them (`cfg:348-381`). They were about inherited items, not about `--name`, which is always exact now |
| `--dry-run` on a few commands | On every command that changes something |

### `deployment`

| Old | New |
|---|---|
| `remote-networks list\|get\|create\|update\|delete\|backup\|load` | `deployment remote-networks list\|get\|create\|update\|delete\|export\|import`, and `replace` |
| … `--snippet`, `--device` | None (decision 3) |
| … `--region <R>` | `--location-region <R>` (decision 2) |
| … `--ecmp-tunnel`, `--bgp`, `--bgp-peer` with `key=value` lists | In the file |
| … `--subnets a,b`; `--ecmp-load-balancing`, `--ipsec-tunnel`, `--secondary-ipsec-tunnel`, `--license-type`, `--spn-name`, `--description`, `--name` | `--subnet`, once for each; the others stay |
| … `--bgp-secret <S>`, `--bgp-secret-prompt`, the same for `--bgp-peer-secret` | `--bgp-secret-stdin` and `--bgp-secret-file`, `--bgp-peer-secret-stdin` and `--bgp-peer-secret-file`. No prompt: `create` asks only for a secret that every new item needs (`crates/scm-cli/src/resource/run.rs:1501-1512`), and this one is optional. Never on the command line. `--bgp-peer-secret-prompt` goes too |
| `service-connections` with the seven verbs | The same resource. `--region` as above, `--subnets` → `--subnet`, `--qos-enable` and `--qos-profile`, `--backup-sc`, `--nat-pool`, `--no-export-community`, `--source-nat`, `--onboarding-type` stay; `--bgp` and `--bgp-peer` in the file |
| `bandwidth-allocations list\|get\|create\|update\|backup\|load` | The same. `--spn-name a,b` is repeated. `--qos-enabled`, `--qos-customized`, `--qos-guaranteed-ratio`, `--qos-profile` and `--allocated-bandwidth` stay |
| `bandwidth-allocations delete --name <R> --spn-name <S>` | `bandwidth-allocations delete <R>` (decision 4) |
| `bgp-routing get\|update\|reset` | The same, and `replace`, `export`, `import`. `--outbound-route` stays, `--accept-route-over-sc`, `--add-host-route-to-ike-peer` and `--withdraw-static-route` take true or false, `--routing-preference default\|hot-potato-routing`, `--backbone-routing` |
| `internal-dns-servers` with the seven verbs | The same. `--primary` and `--secondary` stay, `--domain-name` is repeated |
| `locations list --continent --region --aggregate-region` | `locations list --search <TEXT>`. `--region` would mean another thing now. The three were applied by the CLI, not by the service |
| `locations get <value>` | The same, and it finds an exact text. The old one ignored case |
| `shared-infrastructure-settings get\|update\|backup\|load` | `get\|update\|export\|import`, and `replace`. `--infrastructure-subnet`, `--infrastructure-subnet-ipv6`, `--infra-bgp-as` stay. `--egress-ip-notification-url`, `--connector-block` and `--application-block` are gone (section 5, 14) |

### `mobile-agent`

| Old | New |
|---|---|
| `agent-profiles` with the seven verbs | The same. Flags stay for `--name`, `--os`, `--source-user`, `--save-user-credentials`, `--third-party-vpn-client`, `--certificate`, `--client-certificate`. In the file: `--agent-ui`, `--authentication-override`, `--custom-checks`, `--gateways`, `--gp-app-config`, `--hip-collection`, `--internal-host-detection`, `--internal-host-detection-v6`, `--machine-account-exists-with-serialno` |
| … `--passcode`, `--uninstall-password`, each also `-prompt` | `--passcode-stdin`, `--passcode-file`, `--uninstall-password-stdin`, `--uninstall-password-file`. No prompt, because both are optional. `--passcode-prompt` and `--uninstall-password-prompt` go |
| `agent-versions list\|get` | The same |
| `auth-settings` with the seven verbs | The same, `--os`, `--authentication-profile`, `--user-credential-or-client-cert-required` stay. An authentication profile is given by name, not looked up |
| `auth-settings move --destination <P> --destination-rule <R>` (also `--where`, `--anchor`) | `auth-settings move <item>` with the flags of `move` of the security rules |
| `global-settings get\|update` | The same, and `replace`, `export`, `import`. `--agent-version` stays, `--manual-gateway-region` in the file |
| `infrastructure-settings list --name <N>` | `infrastructure-settings get <N>` (decision 5) |
| `infrastructure-settings backup --name <N>`, `load` | `get <N> --output json`, then `create --file` or `replace <N> --file` |
| `infrastructure-settings get\|create\|update\|delete` | The same. Flags stay for `--portal-default-domain`, `--portal-custom-domain`, `--ipv6`, `--udp-attempts`, `--udp-interval`. In the file: `--ip-pool`, `--static-ip-pool`, `--dns-server`, `--enable-wins`, `--wins-server` |
| `forwarding-profiles`, `forwarding-destinations`, `forwarding-proxies`, `forwarding-source-apps`, `forwarding-user-locations`, each with the seven verbs | The same. `--name`, `--description`, `--definition-method`, `--pac-upload`, `--fallback-option`, `--location-preference`, `--application`, `--type` of proxies stay. In the file: `--type` and `--type-config` of profiles, `--forwarding-rule`, `--block-rule`, `--fqdn`, `--ip-address`, `--connectivity-preference`, `--prisma-access-location`, `--proxy-1`, `--proxy-2`, `--internal-host-detection` |
| `tunnel-profiles` with the seven verbs | The same. `--os`, `--source-user`, `--source-ip`, `--source-region`, `--access-route`, `--exclude-access-route`, `--include-application`, `--exclude-application` stay, each repeated, and so do `--no-direct-access-to-local-network` and `--retrieve-framed-ip-address`. In the file: `--authentication-override`, `--include-domain`, `--exclude-domain`, `--split-tunneling` |
| `locations get` (`list`) | `locations get` |
| `locations update --region\|--add-region\|--remove-region\|--add-location\|--remove-location\|--clear-regions` | `locations export`, edit, `locations replace --file` |
| `locations backup`, `load` | `locations export`, `import` |
| `enablement get` (`status`), `enable` | The same |

### `ztna`

| Old | New |
|---|---|
| `ztna --region <R>` before the command | `--region` after the whole command |
| `<oid>` everywhere, `--group <oid>` | A name or an ID. The flag of `connectors` is `--connector-group`. Of applications and wildcards it stays `--group`, which can be repeated |
| `applications\|subnets\|wildcards list\|get\|create\|update\|delete` | The same, and `replace`, `export`, `import`. Of subnets only `list`, `get` and `delete` (decision C8) |
| `applications create --spec`, or `--fqdn` with `--tcp-port`, `--udp-port`, `--probe-type`, `--probe-port` | The flags for one FQDN stay on `create`. Several need the file. `--description`, `--app-enabled`, `--icmp-allowed` and `--use-dc-ip` stay, and `--enable-policy` of wildcards |
| `subnets create --ip-subnet` | The same |
| `… update --name` of applications, subnets and wildcards; `wildcards update --fqdn` | The first stays, the second is gone: the vendor calls it read-only |
| `connector-groups\|connectors list\|get\|create\|update\|delete` | The same |
| `connector-groups update --name\|--autoscale\|--preserve-user-id\|--ngfw`, `connectors update --name\|--group` | None: the vendor calls these read-only. `--autoscale`, `--preserve-user-id`, `--ngfw`, `--pba-project-name` stay on `create` |
| `connector-groups connectors\|applications\|subnets\|wildcards <oid>` | `connector-groups list-connectors\|list-applications\|list-subnets\|list-wildcards <item>` |
| `… filters --field --search` of the six resources | `… filter-values --field --search` |
| `list --filters <JSON>`, `--sort` | `--filter <FIELD=VALUE>`, only once, because the vendor does not say how several go into one request. None for `--sort`: `scm` does not sort |
| `list --search` | The same word, applied by `scm` to the columns of the table and not by the service |
| `connectors quiesce get\|set --mode` | `connectors show-state`, `quiesce`, `activate` |
| `connectors\|connector-groups scheduled-upgrade create\|update` | `… schedule-upgrade`, with `--image-id` → `--image`, `--scheduled-download` → `--download-at`, `--scheduled-upgrade` → `--upgrade-at`, `--rolling-upgrade` → `--rolling`, `--drain-timeout` |
| `… scheduled-upgrade get\|status` | `… show-upgrade` |
| `… scheduled-upgrade delete` | `… cancel-upgrade` |
| `connectors pcaps list\|create\|stop\|download` | `packet-captures list\|start\|stop\|download --connector <ITEM>`, `--output-file` → `--to-file`. `--interface`, `--host` and `--protocol` stay. `--port` is held back (decision C8) |
| `connectors tech-support list\|create\|stop\|download` | `tech-support-files list\|start\|stop\|download --connector <ITEM>`, the same |
| `connector-images list` | The same, without `--region`: no request for it has one |
| `discovered-applications list\|filters` | `list`, `filter-values` |
| `tenant license` | `license get` |
| `tenant status\|start-onboarding\|start-offboarding` | `onboarding get\|start\|start-offboarding` |

### `adem` and `insights`

| Old | New |
|---|---|
| `adem agent-metric`, `agent-properties`, `agent-score`, `application-metric`, `application-score`, `internet-metric`, `nav-traffic`, `route-hops`, `rum-metric`, `rum-score`, `zoom-participant`, `zoom-participant-score`, `zoom-qos` | The same word with `get` after it |
| … `--timerange last_7_days` | `--days 7`. Windows in hours are gone (DESIGN section 5), or `--start` and `--end` |
| … `--start`, `--end` in seconds | RFC 3339 |
| … `--tenant-id` | None: the registered tenant says it. `--tenant` chooses another one |
| … `--sub-tenant` | `--sub-tenant` (decision 7) |
| … `--request-id` | None: only for tracing at the vendor, and `--debug` traces |
| … `--truncate-timerange`, `--filter`, `--result-filter`, `--include`, `--group`, `--pagination`, `--distribution-by`, `--distribution-score`, `--endpoint-type`, `--response-type` on every command | Only where the API has them (section 2), with a choice of the values. Required where the API requires them. `--group` → `--group-by`; `--pagination` → `--page`, `--page-limit`, `--sort-by`, `--descending` |
| `insights alerts list --start-time --end-time --max-results` | `--days`, `--start`, `--end`, `--limit`. `--severity`, `--status` and `--category` stay; the first two are repeated and took commas |
| `insights alerts list --folder` | `--in-folder`: it filters, and is no scope |
| `insights alerts get <id>` | The same |
| `insights alerts stats` (`statistics`) `--time-range` | `insights alerts show-stats --days` |
| … `--exclude-notifications false` | `--with-notifications` |
| `insights alerts timeline --time-range --status --all-statuses` | `insights alerts trend --days --state <S>`, with `all` for every state |
| `insights alerts query --resource --property --filter --count --histogram` | `insights query --resource --file` |
| `--region` everywhere, default `strataRegion` or `americas` | `--region`, without a guess (decision 1) |

`airs workflows strata-deploy` loads shared infrastructure settings, auth settings and mobile users locations, and stops if Mobile Users is off (`cmd:240-260`). It belongs to `workflows deploy`, which calls the resources of this file.

## 7. What the shared implementation cannot express

1. **A region from the tenant.** `.region(need, …)` makes a flag (`crates/scm-cli/src/resource/mod.rs:1383`). Nothing gives it a default from the registered tenant.
2. **A field called `region`.** `--region` is a common flag, so `Field::text("region", …)` is refused (`crates/scm-cli/src/resource/check.rs:166`). Rename the flag with `.at("/region")`. This works today.
3. **A new item without an ID in the answer.** `.answers_with_receipt` takes the ID from the receipt. For ZTNA it has to find the item by its name, and to know that it is new. Done with H1: `.finds_new_by_name`.
4. **A deletion that is only requested and leaves no mark.** `.deleted_softly` needs a field that says so. ZTNA needs an option that only changes the message. Done with H1: `.deletion_only_requested`.
5. **A resource that can be read only by name.** `infrastructure-settings` has no list, but `get`, `update` and `delete` have to look. `.id_is_given` or a list that gets the typed name could do it. A singular `get` by a name that is found nowhere is an error as usual.
6. **A filter that takes several IDs in one text** (`group` of ZTNA applications). `.refers_to` gives one ID. Join and split in `.prepare` and in the calls. Done with H3: `.refers_to_several` finds the names, and `WithGroups` in `sase/ztna/with_groups.rs` joins and splits.
7. **A report with choices that depend on each other,** such as `--distribution-by` only with `distribution`. Hand-written, with one table for the 13 commands. The telemetry of the gateway shows how.
8. **A binary file as an answer.** Done with H4, with 512 MiB. `NewFile` writes it, and `Connection::client_for_answers_of` allows more than the 8 MiB that are usual (`crates/scm-sdk/src/config.rs:290`). The SDK holds the whole file in memory.
9. **A window in seconds.** `.start_and_end()` gives RFC 3339 texts in UTC. Alerts and ADEM need whole seconds.
10. **A list without a total and with a maximum.** `More::Unknown` reads on until a page is empty, which an API without an offset cannot do. The list call has to compare with what it asked for, and fail.
11. **Items of a parent that make no `create`:** `start` for captures is registered as an action without an item. With `.parent` it has to take the flag of the parent. Done with H4, written by hand: `sase/ztna/diagnostic_files.rs`.

Everything else fits: names that cannot change (`name_is_fixed`), a singleton with `export` and `import`, fields that only a file has, secrets, receipts, actions, item lists.

## 8. Decisions needed

1. **Where does the region come from?** The old CLI used `americas` if nobody said one. A wrong region can look like a tenant without alerts. *Recommended:* an optional setting `region` of the registered tenant, for which `workflows migrate-to-scm-cli` takes `strataRegion`, and `--region` for one command. Without both, `insights` and `ztna` fail and name the setting. Changes DESIGN section 6. `scm incidents` needs the same answer.
2. **What is the flag for the field `region` of remote networks and service connections?** *Recommended:* `--location-region`, with help that says where it comes from (`locations list`, column `region`).
3. **Which containers do remote networks take?** The SDK and the old CLI take a folder, a snippet or a device. The vendor's document only the folder `Remote Networks` (`s-dep:1545-1554`). *Recommended:* `--folder` alone, required as elsewhere.
4. **What does `delete` of a bandwidth allocation send?** *Recommended:* all termination nodes that the item has, and the question lists them. No flag for some of them until a live check says what that does. An allocation without nodes is an error that names the web interface.
5. **Are `infrastructure-settings` without `list`, `export` and `import` right?** *Recommended:* yes. A list that needs the name is no list, and DESIGN leaves out a verb that would mislead. Look once in a live check whether the service also answers without a name. The SDK would then need a change.
6. **May `scm` give out the token of a connector?** First somebody has to find out whether a connector needs it to start. *Recommended:* if it does, yes, but later and only with `connectors save-token <item> --secret-output <PATH>`. Until then help names the web interface.
7. **Does ADEM keep `--sub-tenant`?** A command acts on exactly one tenant (DESIGN section 6), and this reads another one. *Recommended:* keep it on ADEM only, as a filter, because 1.0 has to do what the old CLI does. Say in help that it is a tenant below the registered one.
8. **Do mobile users locations ask before they take one away?** DESIGN says that `replace` and `import` never ask, with one exception. *Recommended:* add this as the second exception, but only if a location goes, because what that does to the users there is not known, and AGENTS wants a question before a destructive change. If not, a dry run and a message have to name the locations.
9. **What do ADEM and alerts show of people?** *Recommended:* the data is what the command is for, so it is shown on standard output, never in errors, traces or status messages. Help of `agent-properties` and `zoom-participant` says that it has names, addresses and email addresses.
10. **Which reports does `insights query` allow?** *Recommended:* any path, as in the old CLI, with the rows as they come and unknown fields hidden if they look like secrets. The 32 documented resources get no commands of their own in 1.0.
11. **Glossary.** New words: remote network, service connection, bandwidth allocation, compute region (the vendor's `aggregate_region`), termination node (`spn_name`), location, connector, connector group. "Location" is a word to avoid for a container, and "deployment" already means a gateway of a customer. *Recommended:* enter them, with a note that `sase deployment` is the name of an area.

## 9. Suggested issues

Each is about one pull request. 1 and 2 come first. The rest of an area can go in any order after the shared configuration has its commit.

1. **Region of a tenant:** the setting, `--region`, the migration of `strataRegion`, DESIGN section 6 (decision 1).
2. **The area `sase deployment` with what is simple:** `locations`, `internal-dns-servers`. The feature `prisma-access-deployment`, the calls for one page, the old wordings of the area.
3. **`bandwidth-allocations`,** with its deletion.
4. **`shared-infrastructure-settings` and `bgp-routing`:** the two singletons, `reset`.
5. **`service-connections`:** two BGP secrets, `Refuse`.
6. **`remote-networks`:** the host `sase`, the folder, the secrets in the list of tunnels. `ecmp_tunnels` only in a file, after live check 6 (section 5, 7).
7. **`mobile-agent`, part 1:** `agent-versions`, `forwarding-destinations`, `forwarding-source-apps`, `forwarding-user-locations`, `forwarding-proxies`.
8. **`forwarding-profiles` and `tunnel-profiles`.**
9. **`agent-profiles`:** two secrets, empty answers.
10. **`auth-settings`** with `move`.
11. **`global-settings` and `infrastructure-settings`.**
12. **`mobile-agent locations` and `enablement`:** the host `sase`, the question.
13. **SDK, before ZTNA:** the types of `ip_subnets`, `message` and `port`, the missing fields.
14. **`ztna` part 1:** receipts without an ID, deletions that are only requested, `connector-groups` with its lists, `filter-values`.
15. **`ztna` part 2:** `connectors` with `quiesce`, `connector-images`.
16. **`ztna` part 3:** `applications`, `subnets`, `wildcards`, `discovered-applications`.
17. **`ztna` part 4:** the upgrades of connectors and groups.
18. **`ztna` part 5:** `packet-captures`, `tech-support-files`.
19. **`ztna` part 6:** `license`, `onboarding`.
20. **`insights alerts`** with `show-stats` and `trend`, and the names of calls that only read.
21. **`insights query`.**
22. **`adem`,** all 13 from one table.
23. **Skill, site and the old wordings** of the five areas, checked against `old-commands`.

## 10. Live checks

One development tenant. Ask before each step of the second and third part. Write down only what holds for every tenant: no names, addresses or IDs.

**Read on 2026-12-26** (#270): every list of `deployment` and `mobile-agent` works. Locations had 114 items; remote networks and service connections were empty. Agent profiles, authentication settings and tunnel profiles have no `id`. `insights alerts list` answered in `americas`, without an alert. Every list of ZTNA was HTTP 424, most likely for want of a license. 

**Tried on 2026-12-26** (#308): DNS servers, remote networks, service connections and most of `mobile-agent` were created, changed and deleted. DESIGN has what the service refused. `bgp-routing get` works, `mobile-agent locations` is HTTP 500. A remote network can name a termination node that is not there. With ECMP it is HTTP 400, so read 6 is open. The passcode and the uninstall password of an agent profile come back encrypted, and the service takes that text back. `insights query` works on `strata`. ADEM answers without data, but for `route-hops` (HTTP 400).

**Read only**

1. Each list and singleton of `deployment` and `mobile-agent`: does it come, with a total, as a page, a bare list or an object?
2. The same list with a `limit` below the number of items: are the pages whole and the total steady?
3. `locations list`: where do `region` and `value` differ?
4. An item with a BGP secret, and an agent profile with a passcode: is the secret there in clear, masked, encrypted or missing? Look only at its form, never print it.
5. `shared-infrastructure-settings get`: is `api_key` in clear?
6. A remote network with several tunnels: `protocol.bgp`, or the fields in the tunnel?
7. `infrastructure-settings` without a name, with a raw request: a list or an error?
8. `mobile-agent locations get`: one object or several, and which names do the regions have? `enablement get`.
9. `agent-versions`: texts or objects?
10. `insights alerts list` with one more than the limit; with `--start` in seconds and in milliseconds; in a wrong region: an error or nothing?
11. `insights query` for one documented resource: does `strata` serve it as well as `sase`?
12. ZTNA: `license`, `onboarding get`, each list, with and without a region. Is `ip_subnets` a text or a list? Is `token_secret` in the lists and in `get`?
13. ADEM: one report with `--days 1` for each response type. What does an unlicensed tenant answer? What does the answer say about its pages?

**Dry run**

14. `create`, `update`, `replace`, `delete` and `import` of each resource with `--dry-run`: nothing is sent, the request is what the file says, no secret is shown.
15. `enable`, `reset`, `start-offboarding`, `quiesce`, `schedule-upgrade` and `cancel-upgrade` with `--dry-run`.

**Changes, on names that begin with `scm-cli-test`, and removed again**

16. An internal DNS server: create, update without `secondary` (does the PUT clear it?), delete.
17. A forwarding destination and a tunnel profile: the same with `description` and `os`.
18. An agent profile with a passcode: change `os` without the passcode. Is the passcode still there? Then a file with a mask: refused by `scm`.
19. Two auth settings: create, move, list. Where does a new one go?
20. An empty change of the shared infrastructure settings: the block lists, one block added and removed. Never the subnet.
21. ZTNA, only if the tenant has it: a group, a connector in it, a change of the name (refused or ignored?), a subnet, a deletion and how long it takes until the item is gone. Does the web interface want a push afterwards?
22. A packet capture of one connector: start, stop, download.
23. **Only on a tenant that may be thrown away:** a service connection with a BGP secret and a changed subnet; a bandwidth allocation, its termination nodes before and after a commit, its deletion with one of two nodes; `bgp-routing reset`; `enablement enable`; the onboarding of ZTNA and its end.
