# Objects and identity

Scope: the areas `objects` (19 resources) and `identity` (6 kinds of profile) of shared configuration, under both `scm firewalls` and `scm sase` (ADR 0002). Rules, security profiles, network, setup and commit are in other files here.

Citations:

- `sdk/` is `scm-sdk-rs/crates/scm-sdk/src/` at `origin/main` (version 0.12.0). `m/` is `sdk/models/strata_objects/`, `mi/` is `sdk/models/strata_identity/`.
- `O` is the vendor's specification `scm-sdk-rs/contracts/vendor/pan-dev/fdd6556/openapi-specs/scm/config/sase/objects/objects_R3.yaml`, `I` is `.../sase/identity/identity-services.yaml`.
- `R` is the old CLI's reference, `prisma-airs-cli/docs-site/docs/reference/commands/strata.md`. `old/` is `prisma-airs-cli/src/`.
- `res/` is `crates/scm-cli/src/resource/` of this repository.

Everything here comes from reading; nothing was run. **Old CLI only** marks what only the old CLI shows. **UNKNOWN** marks what nobody established.

## 1. Summary

- **Features:** `strata-objects` and `strata-identity` (`scm-sdk-rs/crates/scm-sdk/Cargo.toml:71`, `:73`). `scm-cli` has neither yet.
- **Clients:** one per resource, made with `new(client)`. The facade `StrataClient` has an accessor for each (`sdk/strata/mod.rs:312`-`420`, `:500`-`530`). `scm` can use the single clients, as the address sketch does (`crates/scm-cli-sdk-tests/src/bin/resource-sketches.rs:84`).
- **Host:** `https://api.strata.paloaltonetworks.com` (`sdk/scm_config.rs:15`), which is `Service::Strata`. Paths: `/config/objects/v1/<resource>` and `/config/identity/v1/<resource>`. The specifications also name a legacy host (`O:14`-`18`); the SDK does not use it.
- **Sign-in:** OAuth client credentials, sent as a bearer token (`O:3518`-`3544`). Nothing else.
- **Paging:** `limit` and `offset`, 200 unless given (`O:3447`-`3462`). The answer has `data`, `limit`, `offset`, `total` (`O:78`-`98`). The SDK takes a limit of 1 to 5000 (`sdk/scm_config.rs:33`, `:357`). What the service takes is **UNKNOWN**. Quarantined devices have no pages.
- **Container flags:** `--folder`, `--snippet` or `--device`, for every resource but quarantined devices. The SDK refuses `--device` for `applications` and `application-filters` (`sdk/strata/objects.rs:94`, `:107`).
- **Rulebase flag:** none in these areas.
- **Shape:** 23 of the 25 resources are plain. `auto-tag-actions` and `quarantined-devices` are not.

Public methods of the SDK:

| Clients | Methods | What `scm` uses |
|---|---|---|
| 18 of objects and 6 of identity | `new`, `create`, `get`, `update`, `delete`, `list`, `list_all`, `fetch` | All but `list_all` and `fetch` (section 5) |
| `QuarantinedDevicesClient` (`sdk/strata/objects.rs:390`-`450`) | `new`, `create`, `list`, `delete` | All |

## 2. Resources

"Standard" is `list get create update replace delete export import`. "F S D" is `--folder`, `--snippet`, `--device`. All standard resources have a UUID at `/id` and a name at `/name`, so an item is found by either; a name needs a container flag (`docs/DESIGN.md:66`). The new command starts with `scm firewalls` or `scm sase`; the old one with `airs strata`.

The names stay as they were, because ADR 0002 says that only `strata` changes. The API's own names differ for `http-profiles` and `syslog-profiles` and for all of identity.

### 2.1 Objects

| Old command | New command | Client | Verbs | Container | Notes |
|---|---|---|---|---|---|
| `objects addresses` | `objects addresses` | `AddressClient` | standard | F S D | Exactly one of `ip_netmask`, `ip_range`, `ip_wildcard`, `fqdn` (`O:3839`, which says `anyOf`; `m/address.rs:192`) |
| `objects address-groups` | the same | `AddressGroupClient` | standard | F S D | `static`, a list of names, or `dynamic.filter` (`O:3997`, `m/address_group.rs:168`) |
| `objects applications` | the same | `ApplicationClient` | standard | F S | Custom ones and, when listed, predefined ones. Field names are disputed: section 5.4 |
| `objects application-filters` | the same | `ApplicationFiltersClient` | standard | F S | Field names are disputed too. `true` is the only valid value of its switches (`O:4505`-`4534`) |
| `objects application-groups` | the same | `ApplicationGroupClient` | standard | F S D | `members` is required (`m/application_group.rs:126`) |
| `objects auto-tag-actions` | the same, later | `AutoTagActionsClient` | disputed: section 5.3 | SDK: F S D. Specification: none for `list` | No ID in the specification (`O:4685`) |
| `objects dynamic-user-groups` | the same | `DynamicUserGroupClient` | standard | F S D | `filter` is required (`m/dynamic_user_group.rs:156`) |
| `objects external-dynamic-lists` | the same | `ExternalDynamicListsClient` | standard | F S D | `type` has one of seven keys (`O:4902`). A password: section 4 |
| `objects hip-objects` | the same | `HipObjectClient` | standard | F S D | Deep criteria, only in a file. `update` differs: section 5.3 |
| `objects hip-profiles` | the same | `HipProfileClient` | standard | F S D | `match` is a required expression (`O:7006`) |
| `objects http-profiles` | the same | `HttpServerProfileClient` | standard | F S D | API: `http-server-profiles`. Secrets: section 4 |
| `objects log-forwarding-profiles` | the same | `LogForwardingProfileClient` | standard | F S D | `match_list` names HTTP and syslog profiles (`O:7193`) |
| `objects quarantined-devices` | the same | `QuarantinedDevicesClient` | `list create delete` | none | Found by host ID. Section 3 |
| `objects regions` | the same | `RegionClient` | standard | F S D | Addresses and a location (`O:7381`) |
| `objects schedules` | the same | `ScheduleClient` | standard | F S D | One of `non_recurring` and `recurring`, and that one of `daily` and `weekly` (`O:7454`) |
| `objects services` | the same | `ServiceClient` | standard | F S D | One of `protocol.tcp` and `protocol.udp` (`O:7598`) |
| `objects service-groups` | the same | `ServiceGroupClient` | standard | F S D | `members` (`O:7722`) |
| `objects syslog-profiles` | the same | `SyslogServerProfileClient` | standard | F S D | API: `syslog-server-profiles`. A list of servers and a format per log type (`O:7793`) |
| `objects tags` | the same | `TagClient` | standard | F S D | `color` is one of a fixed list of names (`O:7934`). `comments` may be text or an object in an answer (`m/tag.rs:438`) |

### 2.2 Identity

| Old command | New command | Client | Verbs | Container | Notes |
|---|---|---|---|---|---|
| `identity auth-profiles` | the same | `AuthenticationProfileClient` | standard | F S D | API: `authentication-profiles`. `method` has one of seven keys (`I:3748`). A keytab: section 4 |
| `identity kerberos-profiles` | the same | `KerberosServerProfileClient` | standard | F S D | API: `kerberos-server-profiles`. Servers with `name`, `host`, `port` (`I:4463`). No secret |
| `identity ldap-profiles` | the same | `LdapServerProfileClient` | standard | F S D | API: `ldap-server-profiles` (`I:4145`). `bind_password` |
| `identity radius-profiles` | the same | `RadiusServerProfileClient` | standard | F S D | API: `radius-server-profiles` (`I:4252`). A secret per server. `protocol` has one of five keys |
| `identity saml-profiles` | the same | `SamlServerProfileClient` | standard | F S D | API: `saml-server-profiles` (`I:4052`). The SDK does not know `slo_url` (`I:4095`) |
| `identity tacacs-profiles` | the same | `TacacsServerProfileClient` | standard | F S D | API: `tacacs-server-profiles` (`I:4379`). A secret per server |

### 2.3 What gets a flag

Everything has a place in a file (`docs/DESIGN.md`, "Everyday commands"). Flags are for what is one value or a list of names:

| Resource | Flags besides `--name` |
|---|---|
| `addresses` | `--ip-netmask`, `--ip-range`, `--ip-wildcard`, `--fqdn` (one group, required), `--description`, `--tag` |
| `address-groups` | `--member` and `--dynamic-filter` (one group, required), `--description`, `--tag` |
| `applications` | `--category`, `--subcategory`, `--technology`, `--risk`, `--description`, `--prone-to-misuse`, `--used-by-malware`, `--port`, `--evasive`, `--excessive-bandwidth-use`, `--transfers-files`, `--has-known-vulnerabilities`, `--tunnels-other-apps`, `--pervasive`. The rest only in a file (5.4) |
| `application-filters` | `--category`, `--subcategory`, `--tag`, `--technology`, `--exclude`, `--saas-certification`, `--saas-risk` and ten switches: `--evasive`, `--excessive-bandwidth-use`, `--has-known-vulnerabilities`, `--is-saas`, `--new-appid`, `--pervasive`, `--prone-to-misuse`, `--transfers-files`, `--tunnels-other-apps`, `--used-by-malware`. `risk` is a list of numbers, so only in a file |
| `application-groups` | `--member` |
| `dynamic-user-groups` | `--filter`, `--description`, `--tag` |
| `external-dynamic-lists` | none; `create` needs `--file` |
| `hip-objects` | `--description`; `create` needs `--file` |
| `hip-profiles` | `--match`, `--description` |
| `http-profiles` | `--tag-registration`; `create` needs `--file` |
| `log-forwarding-profiles` | `--description`; `create` needs `--file` |
| `regions` | `--address`, `--latitude`, `--longitude`. `description` and `tag` are only in the SDK. The service drops the one and refuses the other, so `scm` refuses both (#350) |
| `schedules` | none; `create` needs `--file` |
| `services` | `--tcp-port` and `--udp-port` (one group, required; needs section 7 item 1), `--description`, `--tag` |
| `service-groups` | `--member`, `--tag` |
| `syslog-profiles` | none; `create` needs `--file` |
| `tags` | `--color`, `--comments` |
| `auth-profiles` | `--allow-list`, `--user-domain`, `--failed-attempts`, `--lockout-time`; `create` needs `--file` |
| `kerberos-profiles` | none; `create` needs `--file` |
| `radius-profiles` | `--server-timeout`, `--retries`; `create` needs `--file`. Of little use while section 4 item 2 holds |
| `tacacs-profiles` | `--protocol`, `--server-timeout`, `--use-single-connection`; `create` needs `--file`. The same |
| `ldap-profiles` | `--base`, `--bind-dn`, `--bind-password-stdin`, `--bind-password-file`, `--bind-timelimit`, `--ldap-type`, `--retry-interval`, `--timelimit`, `--ssl`, `--verify-server-certificate`; `create` needs `--file`, for the servers |
| `saml-profiles` | `--certificate`, `--entity-id`, `--sso-url`, `--sso-bindings`, `--slo-bindings`, `--max-clock-skew`, `--validate-idp-certificate`, `--want-auth-requests-signed` |

`--timeout` is a common flag, the time for one request (`crates/scm-cli/src/flags.rs:183`), and the grammar test takes no other meaning (`crates/scm-cli/tests/grammar/checker.rs:630`). So the field `timeout` of a server profile has the flag `--server-timeout`.

`create` takes flags or a file, not both. So the password of a new LDAP profile is in the file, and the two password flags are for `update`.

## 3. Actions and hand-written commands

There are no actions and no hand-written commands here: no path of the two areas is anything but a collection or an item. The certificates of the identity specification have an `:export` (`I:2184`), but the SDK has no client for them.

**`quarantined-devices`** fits the shared implementation as a resource without an ID:

- `Identity::name("/host_id")`. `create --name <host ID>` with `--serial-number`, as `airs gateway egress-allowlist` has `--name` for a domain (`docs/DESIGN.md:284`). A field cannot have a flag for the name unless `create` is the only call (`res/mod.rs:1086`), so `--host-id` is not possible.
- `list` has `--name`, for the host ID, and `--serial-number`. `scm` sends neither to the API and compares by itself: asked for a name, the service answers for other objects with the item alone or with HTTP 404, and here the whole list comes at once anyway. It is a bare list without a total (`O:2390`), so nobody can tell whether it is whole.
- No `get`: there is nothing but a list (`O:2378`).
- No `export` and `import`: nothing can change such an entry, and the list is a state, not a definition. `list --all --output json` replaces the old `backup`.
- `delete` goes by the host ID alone (`O:2438`). Whether two entries can share a host ID, with different serial numbers, is **UNKNOWN**. If they do, the shared code deletes none, because the specification does not say whether the call deletes one or all. `list --name <host ID>` shows their serial numbers.
- The question of `delete` says that it lets the device back in, as far as the rules of the tenant allow, and the message of `create` that it is in it. What that means for its access is up to the rules of the tenant, so the text claims no more.
- Whether a change needs a push is **UNKNOWN**: the specification has no word about it. The message after a change says so.

## 4. Secrets

No specification says what the service sends back. None has `writeOnly` or shows a mask. `format: password` only says how to show a field. The SDK types all of them as plain text, not as a secret. The old CLI hides them in its own output (`old/strata/render.rs:221`) and says nothing about what came in.

| Resource | Field | In a request | In an answer | Source |
|---|---|---|---|---|
| `external-dynamic-lists` | `type.<kind>.auth.password`, for `ip`, `domain`, `url`, `imsi`, `imei`. `username` and `password` go together | in clear | encrypted, beginning with `-AQ==`. The service takes it back (2026-12-29) | `O:5006`, `:5152`, `:5302`, `:5449`, `:5596`; `m/external_dynamic_lists.rs:248` |
| `external-dynamic-lists` | `type.<kind>.url`, which can hold a user name, a password or a token | in clear | **UNKNOWN** | `O:4902` |
| `http-profiles` | `server[].password`, with `username` | in clear | encrypted, beginning with `-AQ==`. The service takes it back (2026-12-29) | only the SDK: `m/http_server_profiles.rs:929`. Not in `O:7063` |
| `http-profiles` | `format.<log type>.headers[].value` and `params[].value`, such as an `Authorization` header; also `payload` and `url_format` | in clear | in clear (2026-12-26) | `O:7304` |
| `auth-profiles` | `single_sign_on.kerberos_keytab`, up to 8192 characters | encoding **UNKNOWN** | **UNKNOWN** | `I:3890`. The SDK has a free map (`mi/authentication_profiles.rs:729`) |
| `ldap-profiles` | `bind_password`, up to 121 characters | in clear | encrypted (below). The service takes it back (2026-12-28) | `I:4168`; `mi/ldap_server_profiles.rs:388` |
| `radius-profiles` | `server[].secret` | in clear | encrypted. The service takes it back (2026-12-28) | `I:4329`; `mi/radius_server_profiles.rs:140` |
| `tacacs-profiles` | `server[].secret` | in clear | encrypted. The service takes it back (2026-12-28) | `I:4416`; `mi/tacacs_server_profiles.rs:62` |
| `saml-profiles` | `sso_url`, `slo_url`: no secret as a rule, but an address | in clear | **UNKNOWN** | `I:4052`-`4095` |

`certificate`, `certificate_profile` and `server_profile` are names of other items, not secrets. Name them with `.public_at` where the guess of `scm` is wrong. Kerberos server profiles, syslog profiles and all other objects have no secret.

**Seen on 2026-12-26** (#270): after `create` and after `update`, `bind_password` came back as a text of 77 characters that starts with `-`. That is neither the password nor a mask. On 2026-12-28 the service took it for the same password (#309).

What the descriptions do:

1. Every field above is declared: `.secret_at` for those in lists, `Field::secret` for `bind_password`, `.address_at` for addresses. The guess by name (`res/guess.rs`) finds `password`, `secret` and `kerberos_keytab`, but not the `value` of a header.
2. `WhenUnchanged::SendBackEncrypted` for the passwords and secrets of servers and lists (#309): the encrypted text of this very item goes back if nothing is said of the secret. It is for the entry of the same name and never for a new address or a connection that is protected in another way, such as without TLS. Nobody has checked a sign-in with a real server after a push.
3. `WhenUnchanged::Refuse` for the keytab, the formats of HTTP profiles and every text that `scm` does not know. Then nothing that the service sent goes back: each change needs the secret again, or null for "there is none" (`res/run.rs:3134`). That is safe whatever the service does, and tedious.
4. `SendBack` only after a live check has shown that the secret comes in clear.
5. The old flags that took a secret as an argument, `--auth-password`, `--server-password`, `--bind-password` and `--server-secret`, are gone (`docs/DESIGN.md`, "Taking in secrets").

## 5. Quirks that lose data or mislead

### 5.1 All resources

1. **Does `PUT` replace everything? Yes,** for every kind that was looked at (2026-12-26). The specification has one schema for `POST` and `PUT` and only says "Update an existing ..." (`O:166`-`199`). The SDK sends the body without `id` to `PUT /{id}`. Use `.replace` in the descriptions: `scm` then sends the whole item.
2. **No version, no ETag.** The last change wins. Say so in the help of the groups, where two people often change one list.
3. **Inherited items are in the list.** The old CLI's help implies it (R:1509, `--exact-match`: "exclude inherited"), and so do the rules for containers. A real tenant showed it (2026-12-24, [foundation-changes](foundation-changes.md), section 10): each item says where it is from, and one that comes from a snippet also names the folder that the snippet is attached to. `scm` compares the `folder`, `snippet` or `device` of the item with the flag. The old `load` matched names against that whole list, so `--on-conflict update` could change an item of a parent folder, and it put the container of the command into the item (`old/strata/crud.rs:382`-`460`).
4. **Items without a container.** The SDK allows an answer without any of the three, and without an ID for `applications`, `application-filters`, `auto-tag-actions`, `external-dynamic-lists`, `log-forwarding-profiles`, `regions`, `services` and `tags` (`m/application.rs:656`, `m/application_filters.rs:651`, `m/auto_tag_actions.rs:538`, `m/external_dynamic_lists.rs:933`, `m/log_forwarding_profile.rs:317`, `m/regions.rs:419`, `m/service.rs:484`, `m/tag.rs:448`). The predefined ones came without an ID and with the snippet `predefined-snippet` or `predefined`, and none came without a container. `scm` takes both for the service's own, and never exports or changes them. Section 8, decision 1.
5. **A list that is not one.** The SDK reads an answer without `data` as an empty list (`sdk/scm_config.rs:391`). `scm` must refuse an answer without `total`, because an empty list makes `import` create what is there already.
6. **`list_all` can end early.** It stops at the first page that is shorter than it asked for, even if `total` says that more is there (`sdk/scm_config.rs:756`, `:847`). If the service caps a page below the 200, items are lost in silence. So `scm` reads pages with `list` and its own reader, which checks the total.
7. **A plain array counts as everything.** The SDK then makes the total from the length (`sdk/scm_config.rs:788`-`799`). `scm` cannot tell that from a real total. It can see that `limit` and `offset` are missing, and should then treat the list as whole only if it did not fill the page.
8. **`fetch` can return the wrong item.** If no item has the exact name, it returns the first one of the answer (`sdk/scm_config.rs:664`). The old CLI finds items with it (`old/strata/crud.rs:106`), so its `update` and `delete` by name could act on another item. `scm` never calls it.
9. **The `name` filter wants the whole name in the same capitals,** and finds inherited items too. It answers with one object, or with HTTP 404 if nothing has the name (seen 2026-12-24). `scm` still compares the name itself.
10. **The exclude options do nothing.** `exact_match`, `exclude_folders`, `exclude_snippets` and `exclude_devices` are in the SDK's `ListOptions` (`sdk/scm_config.rs:290`) but never sent (`:348`-`380`). So the old flags of these names never had an effect.
11. **A name that is taken, and an item that is in use,** are answers with status 409 (`O:3619`-`3631`): "Name Not Unique" and "Reference Not Zero". An item in use cannot be deleted (2026-12-26).
12. **References follow a changed name** (2026-12-26), although members, rules and profiles refer to objects by name.
13. **Nothing takes effect until a commit.** The message after a change should say so, once for the whole domain; that belongs to the foundation.

### 5.2 One of several keys

In `services`, `external-dynamic-lists`, `schedules`, `auth-profiles` and `radius-profiles` the *name of a key* says what the item is: `protocol: {tcp: {...}}`. A plain merge of a file with `udp` into an item with `tcp` gives both keys, which is no valid item. `Field::one_of` prevents it, but only for the field that it points to (`res/run.rs:2333`). So each description needs one field per key, such as `Field::only_in_file("udp").at("/protocol/udp").one_of("protocol")`, with a test that `import` changes the kind and leaves nothing of the old one. The groups:

| Resource | Keys |
|---|---|
| `services` | `protocol.tcp`, `protocol.udp` |
| `external-dynamic-lists` | `type.predefined_ip`, `predefined_url`, `ip`, `domain`, `url`, `imsi`, `imei`; inside each, `recurring.five_minute`, `hourly`, `daily`, `weekly`, `monthly` |
| `schedules` | `schedule_type.non_recurring`, `recurring`; inside that `daily`, `weekly` |
| `auth-profiles` | `method.local_database`, `saml_idp`, `ldap`, `radius`, `tacplus`, `kerberos`, `cloud` (`cloud` needs a feature of the tenant, `I:3748`) |
| `radius-profiles` | `protocol.CHAP`, `PAP`, `EAP_TTLS_with_PAP`, `PEAP_MSCHAPv2`, `PEAP_with_GTC` |
| `addresses`, `address-groups` | at the top of the item, so `one_of` is enough |

In all but the last row, a kind that no field names is refused, unless the service has it (issue #237). The shared implementation sees from the pointers of the group that it applies.

### 5.3 Where the SDK and the specification disagree about calls

| Resource | Specification | SDK | What it means |
|---|---|---|---|
| `auto-tag-actions` | Only the collection: `GET ?name&offset&limit`, `POST`, `PUT` without an ID, `DELETE ?name=` (`O:1097`-`1224`). No `id` in the schema, no container for `GET` (`O:4685`) | `GET`, `PUT` and `DELETE /{id}`, and a container for `list` | One of them is wrong. If the specification is right, `get`, `update` and `delete` always fail. `log_type` is both required and read only (`O:4696`), so what `create` does with it is **UNKNOWN** |
| `hip-objects` | `PUT /{id}` with the container in the body (`O:1839`) | `folder`, `snippet` and `device` go to the query and out of the body (`sdk/strata/objects.rs:231`-`260`) | Both work, and the item stays where it is (seen 2026-12-28) |
| `applications`, `application-filters` | `device` is allowed | refused before sending | `--device` cannot work until the SDK changes |

### 5.4 Where they disagree about fields

An unknown field survives in both directions, because the SDK keeps it as an extension. So a file with either spelling is sent. For applications, application filters and HIP objects, the specification was right in every case (seen 2026-12-28, with raw requests). The service drops the names of the SDK without an error, but refuses `tag` with HTTP 400. For the others, what it does with a wrong one is **UNKNOWN**: it may ignore it, and the item then lacks the setting without an error.

| Resource | SDK | Specification |
|---|---|---|
| `applications` | `ports`, `evasive`, `excessive_bandwidth_use`, `transfers_files`, `has_known_vulnerabilities`, `tunnels_other_apps`, `pervasive`, `no_certifications` (`m/application.rs:312`-`344`) | `default.port`, `evasive_behavior`, `consume_big_bandwidth`, `able_to_transfer_file`, `has_known_vulnerability`, `tunnel_other_application`, `pervasive_use` (`O:4216`-`4232`), and timeouts, `parent_app`, `signature` |
| `application-filters` | `sub_category`, `tag` (`m/application_filters.rs:356`) | `subcategory`, `tagging` (`O:4487`) |
| `services` | no `source_port` | `source_port` for both protocols (`O:7629`, `:7666`) |
| `hip-objects` | no such fields | `data_loss_prevention`, `firewall`, `anti_malware`, `disk_backup` (`O:6151`, `:6188`, `:6225`, `:6470`) |
| `http-profiles` | `username`, `password`, `description` | none of them (`O:7063`) |
| `log-forwarding-profiles` | `enhanced_application_logging`, `quarantine`, `send_to_panorama` | none of them, but `send_snmptrap`, `send_email` (`O:7193`-`7270`). `action_desc` is in both |
| `regions` | `description`, `tag` | none of them (`O:7381`) |
| `saml-profiles` | no `slo_url` | `slo_url` (`I:4095`) |
| `syslog-profiles` | each server needs `name`, `server`, `transport`, `port`, `format` and `facility` (`m/syslog_server_profiles.rs:520`) | none of the six is required (`O:7861`-`7899`) |

Issue #228 shipped `applications` and `application-filters` with only the fields that both name in the same way. Since #349, `SENT` in `crates/scm-cli/src/shared/objects/` has what the service takes, and the error for a wrong name gives the right one. An item with an unknown field is still not changed. `missing_patches.severity` and `has_malware` of a HIP object have to be objects, which the SDK can send and read since 0.14.0 (#351).

A syslog profile with a server that lacks one of the six cannot be read, and makes its whole list an error. A file must have all six.

The specification's fields need `.untyped` only where the description names their pointer, such as that of a flag. For the fields that only the SDK has, no flag before a live check.

### 5.5 Single resources

- **Read-only fields:** `id` everywhere. `external-dynamic-lists` also answers with `display_name`, `override_id`, `override_loc`, `override_type` (`m/external_dynamic_lists.rs:923`). `applications` answers with many facts about predefined ones. An application has a field `container` that is another application, not a folder.
- **`applications.risk`** comes as a number or as text with a number for predefined ones. This was seen live by the SDK's authors (`scm-sdk-rs/docs/STRATA.md:120`).
- **`applications.tag`** in an answer may be a map or a list; a request takes a list (`m/application.rs:699`, `:1185`). Sending a map back would fail, so `update` of such an item is refused until a check shows what it means.
- **`application-filters`:** only `true` is valid for the switches. So `false` in a file is wrong, and to switch one off the field has to go: that needs `replace`, and `update` cannot do it.
- **Lists of a group are whole.** `--member` gives all members. The old `--add-member` read, changed and sent the whole list too, so it was not safer against another person's change.
- **`external-dynamic-lists`:** the description is inside `type.<kind>`, not at the top.
- **`tags`:** a colour outside the list is refused by the service, if at all; `scm` takes the names from the specification as a choice. Whether the list is current is **UNKNOWN**, so a file may have any.

## 6. Old to new commands

`X` is one of the 24 resources with standard verbs, in the tables of section 2. The first word, `airs strata`, becomes `scm firewalls` or `scm sase`. `scm strata` was another spelling of `airs strata`.

| Old command | New command |
|---|---|
| `airs strata objects X list` / `identity X list` | `scm firewalls objects X list` / `identity X list` |
| `... X get <name or ID>` | `... X get <item>` |
| `... X create` | `... X create`, with flags **or** `--file` |
| `... X update <name or ID>` | `... X update <item>` with flags, or `import --file` / `replace <item> --file` |
| `... X delete <name or ID>` | `... X delete <item>` |
| `... X backup` | `... X export` |
| `... X load --file` | `... X import --file` |
| none | `... X replace <item> --file` |
| `airs strata objects quarantined-devices list` | `scm firewalls objects quarantined-devices list` |
| `airs strata objects quarantined-devices create --host-id <id>` | `... create --name <id>` |
| `airs strata objects quarantined-devices delete <host ID>` | the same |
| `airs strata objects quarantined-devices backup` | `... list --all --output json` |
| `airs strata objects auto-tag-actions ...` (all seven) | None until section 8, decision 2. The error for the old wording says so |

The old CLI had 172 commands here: 24 times seven, and four for quarantined devices. Where each is in its reference:

| Resource | R line | Resource | R line | Resource | R line |
|---|---|---|---|---|---|
| `addresses` | 1484 | `hip-profiles` | 3594 | `syslog-profiles` | 5196 |
| `address-groups` | 1696 | `http-profiles` | 3795 | `tags` | 5434 |
| `applications` | 1907 | `log-forwarding-profiles` | 4008 | `auth-profiles` | 9233 |
| `application-filters` | 2207 | `quarantined-devices` | 4250 | `kerberos-profiles` | 9549 |
| `application-groups` | 2533 | `regions` | 4347 | `ldap-profiles` | 9750 |
| `auto-tag-actions` | 2734 | `schedules` | 4561 | `radius-profiles` | 10036 |
| `dynamic-user-groups` | 2946 | `services` | 4775 | `saml-profiles` | 10254 |
| `external-dynamic-lists` | 3152 | `service-groups` | 4990 | `tacacs-profiles` | 10510 |
| `hip-objects` | 3381 | | | | |

**Other spellings.** The old CLI took the singular of every resource (`address`, `tag`), `edl` and `edls`, and the API's names (`http-server-profiles`, `authentication-profiles` and so on; R:1442-1480, R:9204-9232). `scm` has one name each. The error for another one names it.

**Flags of every resource**

| Old | New |
|---|---|
| `--folder`, `--snippet`, `--device` | The same. Never assumed: the setting `strataDefaultFolder` is gone. An ID needs none |
| `list --limit <n>`: one page, 1 to 5000 | A total, 100 unless given |
| `list --offset`, `--all` | The same. `--offset` counts what passes the filters |
| `list --name`: filter of the service | The exact name. `--search` finds a part |
| `list --exact-match`, `--exclude-folder`, `--exclude-snippet`, `--exclude-device` | None. They had no effect. The table shows where an item lives, and `export` has only what lives in the container |
| `create` / `update --file` together with other flags | One or the other on `create`. `update` has no `--file`: `import` or `replace` |
| `create` / `update --set`, `--set-string` | `--file` |
| `update --clear <path>` and every `--clear-...` | `replace --file` without the field. A list or a text that may be empty: the flag with an empty value |
| `update --add-...`, `--remove-...` | The flag with the whole list, or `import`. For members see section 8, decision 3 |
| A list with commas, `--tag prod,web` | Once for each: `--tag prod --tag web` |
| `backup --file <path>` | `export --to-file <path>`. In `scm`, `--file` is always input |
| `backup --format yaml\|json` | YAML, or `--output json` |
| `backup --force`, `delete --force` | The same |
| `backup`: inherited items too | Only what lives in the container |
| `load --on-conflict error` (the old default), `skip`, `update` | `--if-exists` (#363), with `fail` for `error`. Without it, `import` updates what differs |
| `load --dry-run` | The same. New for `create`, `update`, `replace`, `delete` |
| A backup file, with a key such as `address_groups:` around the list | A list without the key: section 8, decision 5 |

**Flags of single resources** (an update flag for a list also had `--add-`, `--remove-` and `--clear-` forms)

| Resource | Old flags that stay | Old flags that go to `--file` | Changed or gone |
|---|---|---|---|
| `addresses` | `--ip-netmask`, `--ip-range`, `--ip-wildcard`, `--fqdn`, `--description`, `--tag` | | |
| `address-groups` | `--member`, `--dynamic-filter`, `--description`, `--tag` | | |
| `applications` | `--category`, `--subcategory`, `--technology`, `--risk`, `--description`, `--prone-to-misuse`, `--used-by-malware`, `--port`, `--evasive`, `--excessive-bandwidth-use`, `--has-known-vulnerabilities`, `--pervasive`, `--transfers-files`, `--tunnels-other-apps` | | Gone: `--tag`, `--no-certifications` |
| `application-filters` | `--category`, `--subcategory`, `--technology`, `--exclude`, `--saas-certification`, `--saas-risk`, `--tag` and the ten switches of section 2.3 | `--risk` | `--sub-category` → `--subcategory` |
| `application-groups` | `--member` | | |
| `auto-tag-actions` | | | All: `--log-type`, `--filter`, `--description`, `--quarantine`, `--send-to-panorama`, `--action` |
| `dynamic-user-groups` | `--filter`, `--description`, `--tag` | | |
| `external-dynamic-lists` | | `--type`, `--url`, `--description`, `--certificate-profile`, `--expand-domain`, `--exception`, `--recurring`, `--at`, `--day-of-week`, `--day-of-month`, `--auth-username` | `--auth-password`, `--auth-password-stdin`, `--auth-password-file`: in the file, or `--file -` |
| `hip-objects` | `--description` | `--host-info`, `--network-info`, `--patch-management`, `--disk-encryption`, `--mobile-device`, `--certificate`, `--custom-checks` | |
| `hip-profiles` | `--match`, `--description` | | |
| `http-profiles` | `--tag-registration` | `--server`, `--format-spec` | `--server-password`, `-stdin`, `-file` set one password for **all** servers: now one for each, in the file. Gone: `--description`, which the service drops (#350) |
| `log-forwarding-profiles` | `--description` | `--match-list`, `--enhanced-application-logging` | |
| `quarantined-devices` | `--serial-number` | | `--host-id` is `--name` |
| `regions` | `--address`, `--latitude`, `--longitude` | | Gone: `--description`, which the service drops, and `--tag`, which it refuses (#350) |
| `schedules` | | `--non-recurring`, `--daily`, `--monday` to `--sunday` | |
| `services` | `--description`, `--tag` | `--timeout`, `--halfclose-timeout`, `--timewait-timeout` | `--protocol tcp --port 443` is `--tcp-port 443` |
| `service-groups` | `--member`, `--tag` | | |
| `syslog-profiles` | | `--server`, the 17 flags `--format-<log type>`, `--escape-character`, `--escaped-characters` | |
| `tags` | `--color`, `--comments` | | |
| `auth-profiles` | `--allow-list`, `--user-domain`, `--failed-attempts`, `--lockout-time` | `--username-modifier`, `--method`, `--method-spec`, `--server-profile`, `--realm`, `--login-attribute`, `--passwd-exp-days`, `--checkgroup`, `--certificate-profile`, `--enable-single-logout`, `--request-signing-certificate`, `--attribute-name-username`, `--attribute-name-usergroup`, `--multi-factor-auth`, `--single-sign-on` | `--single-sign-on` could show a keytab in the list of processes |
| `kerberos-profiles` | | `--server` | |
| `ldap-profiles` | `--ldap-type`, `--base`, `--bind-dn`, `--bind-timelimit`, `--retry-interval`, `--timelimit`, `--ssl`, `--verify-server-certificate`, `--bind-password-stdin`, `--bind-password-file` | `--server` | `--bind-password` and `--bind-password-prompt` are gone |
| `radius-profiles` | `--retries` | `--server`, `--protocol`, `--protocol-spec` | `--timeout` is `--server-timeout`. `--server-secret`, `-stdin`, `-file`, `-prompt` set one secret for all servers: now one for each, in the file |
| `saml-profiles` | `--certificate`, `--entity-id`, `--sso-url`, `--sso-bindings`, `--slo-bindings`, `--max-clock-skew`, `--validate-idp-certificate`, `--want-auth-requests-signed` | | |
| `tacacs-profiles` | `--protocol`, `--use-single-connection` | `--server` | As `radius-profiles` |

**Wording errors.** `old_wordings.rs` has `strata` and `strata objects`. It needs `strata identity`, `backup`, `load`, `--on-conflict`, `--exact-match`, `--exclude-*`, `--set`, `--clear*` and the flags in the last column.

## 7. What the shared implementation cannot express

1. **A flag inside one of several keys.** `drop_others` removes only the pointer of the other field, so `--tcp-port` on a UDP service leaves an empty `udp` beside `tcp`. Wanted: a field in a group can name the object that goes with it, such as `/protocol/udp`. Without it, `--tcp-port` and `--udp-port` cannot exist. Done with C2: `Field::in_object`.
2. **An item without a container was taken for one that lives there** (section 5.1 item 4). Done with A7: it is the service's own, and so is one without an ID. `list` and `get` show it, and `export`, `import`, `update` and `delete` refuse it with a message.
3. **An answer that has no total.** `list_by_offset` takes the total as an option. For these APIs a missing total has to be an error, or the reader goes on until a page is empty. The closure can do that; a small shared helper for all Strata resources should. The other area files follow the same rule.
4. **Two domains for one description.** The same area under `firewalls` and `sase` is the foundation's work. Errors and hints must name the domain that was typed.
5. **A secret in a list that an ID or a name could match.** The shared code only takes a server that is exactly like the one that is there (`docs/DESIGN.md:117`). That is safe, but changing the port of a RADIUS server means giving its secret again. Since #309 a server keeps its encrypted secret if its name, address and port are the same, so another port still needs it.
6. **Adding to a list or removing from it.** Not there: decision 3.
7. **A whole number in a list,** such as `risk` of an application filter, has no flag. A file is enough.
8. **A small macro for the calls.** The 23 equal clients need the same six closures. The sketch's `strata_calls!` does that, and belongs in the foundation.

## 8. Decisions needed

Not listed because a document settles it: the names of the commands (ADR 0002), no default folder (`docs/DESIGN.md`, section 3), `import` that always changes what differs, a file or flags but not both, no secret as an argument, `--name` for the host ID.

1. **What is an item that names no container?** Recommended: predefined. Show it, never export or change it. A wrong guess here hides an own item from `export`, which the message of left-out items shows; the other wrong guess writes the vendor's items into a file and tries to change them. L2 showed no item without a container; the predefined ones lack the ID.
2. **`auto-tag-actions`: ship with the rest or wait?** Recommended: wait. The vendor and the SDK describe different calls. Open an SDK issue, check with L9, and leave the resource out until then: an area that works in part has only the commands that work (`docs/DESIGN.md`, section 2).
3. **Do groups get `--add-member` and `--remove-member`?** Recommended: yes, as an option of a list field in the shared implementation, for `address-groups`, `application-groups` and `service-groups` only. A group can have hundreds of members, and typing all of them to add one invites the loss of one, which changes what a rule matches. Everywhere else the whole list, as in the rest of `scm`.
4. **Which fields that depend on a kind get flags?** Recommended: only the port of a service. `external-dynamic-lists`, `schedules`, HIP objects, `auth-profiles` and all lists of servers are made from a file. The old CLI had many flags for them, most of which only fit one kind.
5. **Does `import` take old backup files, with a key around the list?** Recommended: no, but the error names the key and says to remove it. An old backup also has inherited items in it, which live in another container, so nobody should import one unread.
6. **Do the resources without an SDK client belong to 1.0?** Certificates and certificate profiles, SCEP, OCSP, TLS service profiles, trusted certificate authorities, local users and groups, MFA servers, authentication sequences and portals, redistribution (`I:252`-`3147`), and `advanced-device-objects` and `device-context-segments` (`O:224`, `:1225`). Recommended: no. The old CLI had none of them. Name them under "What 1.0 leaves out", and ask for certificates first, because SAML and TLS settings refer to them.
7. **Does `edl` stay as a short name?** Recommended: yes, as the only one here. The full name is long, and EDL is the usual abbreviation. The singular forms go.

## 9. Suggested issues

Each is about one pull request. All need the foundation: the two domains, the areas, `strata_calls!` and the checked list.

| # | Issue | Needs |
|---|---|---|
| 1 | Shared implementation: groups that go with an object (section 7 item 1) and items without a container (item 2) | foundation |
| 2 | `objects`: `addresses` and `tags`, with both features turned on and the sketch removed | 1 |
| 3 | `objects`: `address-groups`, `application-groups`, `service-groups`, `dynamic-user-groups`, with decision 3 | 2 |
| 4 | `objects`: `services`, `schedules` and `regions` | 1, 2 |
| 5 | `objects`: `hip-objects` and `hip-profiles` | 2, L7 |
| 6 | `objects`: `applications` and `application-filters` | 2. L6 only for the fields in dispute (5.4) |
| 7 | `objects`: `syslog-profiles` and `log-forwarding-profiles` | 2 |
| 8 | `objects`: `external-dynamic-lists` and `http-profiles`, with their secrets | 1 |
| 9 | `objects`: `quarantined-devices` | foundation |
| 10 | `identity`: `kerberos-profiles`, `saml-profiles` and `auth-profiles` | 1 |
| 11 | `identity`: `ldap-profiles`, `radius-profiles` and `tacacs-profiles`, with their secrets. All secrets as `Refuse`; a later change relaxes that for what L8 shows | 1 |
| 12 | Old wordings, `docs/DESIGN.md` section 5 and the user guide for both areas | 2 to 11 |
| 13 | `objects`: `auto-tag-actions` | an SDK release, L9 |

Issues for the SDK:

- `ListOptions`: send `exact_match` and the exclude options, or remove them.
- `fetch`: return nothing instead of the first item if no name fits.
- A list answer without `data` is an error.
- `list_all`: go by `total`, not by a short page.
- `auto-tag-actions`: the calls of the specification.
- `device` for applications and application filters.
- Missing fields: `slo_url`, `source_port`, the four HIP categories, `send_snmptrap`, `send_email`, and the application fields of the specification.
- Syslog servers: read one that lacks a field, as the specification allows.
- Clients for the resources of decision 6.

## 10. Live checks

L2 and L3 are answered, but for application filters and for what happens with a name in two containers: [foundation-changes](foundation-changes.md), section 10.

On a test tenant, in a folder that is made for it and used by nothing. Nothing is committed. Write down only the shape of an answer: no names, IDs or addresses.

**Read on 2026-12-26** (#270): every list of both areas works, but for two.

- `regions`: the service announced 568 items and sent 318 different ones. The other 250 are exact repeats, across pages of 200 and also within one answer with `limit=1000`. So its total counts repeats, and nothing was missing.
- `quarantined-devices`: HTTP 400, "Could not initiate the job for device quarantine because of invalid response from server", for the request of the specification. With `limit` and `offset`, or with `folder`, HTTP 400 because they are not allowed. The form of the list is UNKNOWN.

All sign-in profiles but the authentication profile were empty, so the lists did not show how secrets come back. For the bind password of an LDAP profile, a check on the same day did (section 4). For the others it is still open. The 5630 applications were read to the end.

**Tried on 2026-12-26** (#308): every command of both areas, in a snippet, but for quarantined devices, whose `create` is HTTP 400 too. L4, L5 and L11 are answered:

- A PUT forgets what is left out. An empty text for `description` of an address is HTTP 400.
- A missing address, service, application, tag, log setting, group or URL category is refused with HTTP 400 when the item is saved, and the deletion of an item in use with HTTP 409. References follow a new name. The filter of a dynamic address group and `match` of a HIP profile were not checked.
- A switch of an application filter goes off by leaving it out.
- `tag_registration: true` of an HTTP profile is refused. An external dynamic list with a user name and a password needs `certificate_profile`. A SAML profile needs a certificate that is there.
- The most that the service takes: a RADIUS or TACACS+ secret of 64 characters and an LDAP bind password of 121.

**On 2026-12-28** (#234):

- **L1:** `total` is there, a limit of 1 and of 5000 is taken, and an empty folder has `data: []`. Tried with seven resources of all areas.
- **L3:** `name` finds only the whole name in the same case; else HTTP 404. An item with the name of one in a folder above also has `override_id`, `override_loc` and `override_type`.
- **L6 and L7:** built with #349, and then tried with `scm`: every command of HIP objects, applications and application filters.
- **L8:** LDAP, RADIUS and TACACS+ secrets come back encrypted, and the service takes that text back as the same secret (#309). Without its `bind_password`, an LDAP profile loses it.
- **L9:** every call for auto-tag actions is HTTP 403, also reading.
- The service drops `description` of an HTTP profile and of a region without an error.

**Read only**

- **L1.** `list` of every resource with a limit of 1 and of 5000: is `total` there, is the page as long as asked, does an empty folder answer with `data: []`?
- **L2.** `list` of `applications`, `services`, `tags`, `regions` and `external-dynamic-lists` in a folder below another. Which items lack an ID, which lack a container, and what do inherited and predefined ones say in `folder` and `snippet`? Does `total` count them?
- **L3.** The `name` filter with a whole name, a part, other case, and the name of an inherited item.
- **L6, first half.** `get` of one custom and one predefined application, and of a filter: which field names come?

**Dry run**

- `export` of each resource, then `import --dry-run` of that file: every item has to be `unchanged`. This finds fields that change on the way.
- `create`, `update`, `replace` and `delete` with `--dry-run` for each resource.

**These change something in the test folder**

- **L4.** Create an address with a description and a tag, then `replace` it with a file without them. Are they gone? Then `delete` it.
- **L5.** Put an address into a group and try to delete the address (409 expected). Rename the address: what does the group say?
- **L6, second half.** With a build of the branch of issue 6: create an application with the specification's field names and one with the SDK's, and read both back.
- **L7.** Update a HIP object, with a build of the branch of issue 5, because nothing else in `scm` can. Does the service take the container in the query, and is it still in the same folder after that?
- **L8.** For each kind of secret in section 4, with a made-up value: create, read back (clear, mask, encrypted or missing?), change another field without the secret, and read again. Whether the stored secret is still the right one shows only on a device that uses it. **Done but for that on 2026-12-29** (#309).
- **L9.** Create an auto-tag action, then list it with and without a folder. Does it have an ID? Does `GET /{id}` or `DELETE ?name=` work?
- **L10.** Quarantine a made-up host ID, twice with different serial numbers: one entry or two? Then delete it. Never a real device.
- **L11.** Application filter: switch one on, send `false`, and leave it out. What stays?
- **L12.** Delete everything that was made, and `list` to see that it is gone.
