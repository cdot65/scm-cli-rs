---
title: Shared configuration
description: How to look at and change the configuration that firewalls and Prisma Access share, in scm firewalls and scm sase.
---

# Shared configuration

Firewalls and Prisma Access share configuration, such as the objects that rules use. You reach it through `scm firewalls` and through `scm sase`: it is the same command, and what it touches does not depend on the domain. For objects, profiles and variables, the folder that you name decides. Folders, snippets, labels, quarantined devices and configuration jobs belong to the tenant. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. `--help` shows how to type each command in both domains. The command reference has every flag of [`objects`](commands/shared-objects.md), [`identity`](commands/shared-identity.md), [`setup`](commands/shared-setup.md), [`commit`](commands/shared-commit.md) and [`jobs`](commands/shared-jobs.md), once for both. [Devices](#devices) are only in [`scm firewalls`](commands/firewalls.md#scm-firewalls-setup-devices).

:::note[What works today]

| Resource | What it is | Commands |
|---|---|---|
| `objects addresses` | Addresses for rules and address groups | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `objects address-groups` | Groups of addresses, with members or a filter | the same |
| [`objects applications`](#applications-and-application-filters) | Applications for rules, the vendor's and your own | the same |
| [`objects application-filters`](#applications-and-application-filters) | Filters that choose applications by what they are | the same |
| `objects application-groups` | Groups of applications | the same |
| `objects dynamic-user-groups` | Groups of users, by their tags | the same |
| `objects external-dynamic-lists`, or `edl` | Lists of addresses, domains or URLs that are read from a server | the same |
| [`objects hip-objects`](#hip-objects-and-hip-profiles) | What a device has to be like, for HIP profiles | the same |
| `objects hip-profiles` | Which HIP objects a device has to fit, for rules | the same |
| `objects http-profiles` | Servers that logs are sent to over HTTP | the same |
| `objects log-forwarding-profiles` | Which logs go to which HTTP, syslog and other profiles | the same |
| `objects service-groups` | Groups of services | the same |
| `objects regions` | Regions for rules, with addresses and a place on the map | the same |
| `objects schedules` | The times at which a rule applies | the same |
| `objects services` | TCP and UDP ports, for rules and service groups | the same |
| `objects syslog-profiles` | Syslog servers that logs are sent to | the same |
| `objects tags` | Tags for other objects and rules | the same |
| `identity auth-profiles` | Authentication profiles: who may sign in, and how | the same |
| `identity kerberos-profiles` | Server profiles for Kerberos | the same |
| `identity ldap-profiles` | Server profiles for LDAP | the same |
| `identity radius-profiles` | Server profiles for RADIUS | the same |
| `identity saml-profiles` | Server profiles for SAML | the same |
| `identity tacacs-profiles` | Server profiles for TACACS+ | the same |
| [`security`](security.md), on a page of its own | [Security, decryption, application override and authentication rules](security-rules.md), URL categories, and profiles for URL access, file blocking, DNS security, spyware, vulnerabilities, WildFire and decryption | the same, and `move` for rules |
| `network` | Crypto profiles, IKE gateways, IPsec tunnels, QoS profiles and zones, on [a page of their own](network.md), with the interfaces and the [routing](network.md#routing-of-firewalls) that only `scm firewalls` has. [QoS rules, and in `scm firewalls` NAT and PBF rules](security-rules.md#qos-nat-and-pbf-rules) | the same, and `move` for QoS rules |
| `setup folders` | The folders that configuration lives in | the same |
| `setup labels` | Labels for folders, snippets and devices | the same |
| `setup variables` | Values with a name, for other configuration | the same |
| `setup snippets` | Snippets, whose configuration folders can use | the same, and `associate` and `disassociate` |
| `objects quarantined-devices` | Devices in quarantine, by their host IDs | `list`, `create`, `delete` |
| `setup devices`, only in `scm firewalls` | The firewalls themselves | `list`, `get`, `update` |
| `operations`, only in `scm firewalls` | Saved configurations of firewalls, and questions to live ones | [a page of their own](firewall-operations.md) |
| `commit` | Push the changes in folders to the firewalls and to Prisma Access | `commit` itself |
| `jobs` | What the service does with the configuration in the background, such as a push | `list`, `get`, `wait` |

Nearly all of these commands worked with one real tenant in December 2026, though not with every flag, and most of them in a snippet. The [quarantined devices](#quarantined-devices) failed there, and two lists in [`network`](network.md) are special. Pushes to [a firewall and to Prisma Access](#push-the-changes) were delivered.

`scm sase` also has [Prisma Access](prisma-access.md), [mobile users](mobile-agent.md), [ZTNA Connector](ztna.md) and [alerts and reports](insights.md).

:::

:::warning[A change is not live yet]

What you change here does nothing on a firewall or in Prisma Access before it is pushed. [`scm firewalls commit` and `scm sase commit`](#push-the-changes) do that. Each change says so. Only for [quarantined devices](#quarantined-devices) nobody knows whether they need a push.

:::

## Look at addresses and tags

```sh
scm firewalls objects addresses list --folder Texas
scm sase objects addresses list --folder Texas       # the same
scm firewalls objects tags get web --folder Texas
scm firewalls objects tags get 00000000-0000-4000-8000-000000000001
```

- **Say where to look,** with `--folder`, `--snippet` or `--device`. `scm` never assumes a folder. A command on one item needs none if you give its ID.
- `list` shows everything that the folder has, also what it inherits, and where each item is from. If an item names a snippet and a folder, it lives in the snippet, and the folder uses that snippet.
- A name is found only where the item lives. If the service also sends one of that name that lives somewhere else, the error says where. Otherwise it says that there is none, although another folder may have one. Check the name of the folder too: the service may give the same answer for a folder that does not exist. If two items there have the same name, the error lists both with their IDs.
- An item is shown as the service sends it. `--output json` has every field, also those that `scm` does not know.

## Change them

```sh
scm firewalls objects tags create --name web --color Green --folder Texas
scm firewalls objects addresses create --name www --fqdn www.example.com --tag web --tag prod --folder Texas
scm firewalls objects addresses update www --ip-netmask 192.0.2.10 --folder Texas --dry-run
scm firewalls objects addresses replace www --file www.yaml --folder Texas
scm firewalls objects addresses delete www --folder Texas
```

- **Folders below inherit an item,** so a change reaches them too. With a name, only an item that lives in the folder that you name is changed. With an ID alone, it is changed where it lives, and the message says where that is.
- **An address has exactly one of** `--ip-netmask`, `--ip-range`, `--ip-wildcard` and `--fqdn`. If you give another one to `update`, it takes the place of the old one.
- **`update` keeps the rest.** It reads the item and sends it back with your changes, also the fields that `scm` does not know. The last change wins: `scm` cannot notice that somebody else changed the item in the meantime.
- **`replace` sends only what the file has.** The service then forgets the rest: it did so for every kind of item that was looked at. That is also how to clear a field: a real tenant refused an empty text, as in `addresses update --description ""`.
- **`--tag` gives the whole list,** once for each tag. A comma in it is an error, and so is an empty name.
- **`--color` takes the names that `--help` lists.** In a file you can write another one.
- `--dry-run` shows what would change, and `delete` asks first unless you give `--force`.
- **`scm` does not check what an item names, but the service does.** It refused an item that names an address, a service, an application, a tag, a log setting, a group or a URL category that is not there (HTTP 400), and the deletion of an item that another one uses (HTTP 409). If an item gets another name, those that use it followed where it was looked at. For interfaces, nobody has looked. For the filter of a dynamic address group and `--match` of a HIP profile, nobody has looked.

**What `scm` does not change:** an item of a folder, snippet or device, such as an address or a tag, that comes without an ID or does not say where it lives. It is taken for one that the service made itself, such as those of the snippet `predefined-snippet`. `list` and `get` show it, and every change is refused with that reason. If you gave only an ID, name the folder too: in the folders `Remote Networks` and `Service Connections`, a real tenant said only in the list where a tunnel, an IKE gateway or a crypto profile lives, and `scm` looks there if you name the folder. [Quarantined devices](#quarantined-devices) never have an ID or a folder, so this is not about them.

To change an item of a snippet, name the snippet with `--snippet`. That changes it in every folder that uses the snippet, so `--folder` refuses it and says which snippet it is.

## Groups

Everything about addresses and tags on this page holds for groups too:

```sh
scm firewalls objects address-groups create --name web --member www --member shop --folder Texas
scm firewalls objects address-groups create --name prod --dynamic-filter "prod AND web" --folder Texas
scm firewalls objects address-groups update web --add-member blog --remove-member shop --folder Texas --dry-run
scm firewalls objects application-groups create --name mail --member smtp --member imap --folder Texas
scm firewalls objects service-groups create --name web-ports --member http --member https --folder Texas
scm firewalls objects dynamic-user-groups create --name risky --filter risky --folder Texas
```

- **An address group has either members or a filter,** `--member` or `--dynamic-filter`. If you give the other one to `update`, it takes the place of the old one.
- **`--member` gives the whole list,** once for each member. To change a long list, use `--add-member` and `--remove-member` of `update`: the other members stay, in their order, and a new one goes to the end. Both can be repeated and used together, but not with `--member`, and not for an address group with a filter.
- **A member that is there already, or one to remove that is not,** is no error. A message names it. If nothing else changes, nothing is sent.
- **The last change wins.** The service takes only the whole list, so if somebody else changes the group at the same moment, one of the two changes is lost.
- **`scm` does not check whether a member exists,** but the [service does](#change-them). Nobody knows yet whether it takes a group without members. Import addresses before the groups that have them, and a group before one that contains it.
- **If one group in a list has no ID,** `scm` cannot read it yet, and the whole list is an error. The error names this cause. The vendor's own items came without an ID for some other kinds of objects.

## Services, schedules and regions

They live in a folder, snippet or device, so everything about addresses and tags on this page holds for them too, also [files](#save-them-in-a-file) and `--retarget`. The vendor's own services and regions have no ID. `scm` only shows them: `export` leaves them out, and every change is refused.

### Services

```sh
scm firewalls objects services create --name web --tcp-port 80,443 --tag prod --folder Texas
scm firewalls objects services update web --udp-port 443 --folder Texas --dry-run
```

- **A service has exactly one of** `--tcp-port` and `--udp-port`. Each takes one text, which can have several ports and ranges, such as `80,443` or `8000-8080`. In a YAML file, put a single port in quotes: `port: "443"`.
- **If you give `update` the other one, everything about the old protocol goes,** also its source port, its timeouts and what `scm` does not know in it. A message names what goes with the old port, also with `--dry-run`. The report of `import` has it too. Nothing of it is taken over, so put it into a file for the new protocol if you still need it.
- **A file with a protocol that `scm` does not know,** such as `sctp`, is an error, unless the service has it there already.
- **The source port and the timeouts** have no flag. A file has them beside the port:

```yaml
name: web
protocol:
  tcp:
    port: 80,443
    source_port: 1024-65535
    override:
      timeout: 600
```

### Schedules

The times come from a file, for `create`, `replace` and `import`. `update` can only change the name.

```yaml
- name: office-hours
  folder: Texas
  schedule_type:
    recurring:
      weekly:
        monday: ["08:00-12:00", "13:00-17:00"]
        friday: ["08:00-12:00"]
- name: every-night
  folder: Texas
  schedule_type:
    recurring:
      daily: ["22:00-23:59"]
- name: maintenance
  folder: Texas
  schedule_type:
    non_recurring: ["2026/08/01@10:00-2026/08/02@06:00"]
```

- **A schedule has exactly one of** `non_recurring` and `recurring`, and `recurring` exactly one of `daily` and `weekly`. If a file for `import` has another one than the service, it takes the place of the old one. Any other word there is an error, unless the service has it already.
- **A day that the file for `import` leaves out keeps its times** if both are `weekly`. Use `replace` with the whole schedule to take a day out.
- `scm` does not check the form of the times.

### Regions

```sh
scm firewalls objects regions create --name dallas --address 192.0.2.0/24 --latitude 32.78 --longitude -96.8 --folder Texas
```

- **`--address` gives the whole list,** once for each address. A comma in it is an error.
- **A region has no description and no tags.** A real tenant dropped `description` without an error and refused `tag` with HTTP 400. So `scm` refuses both in a file, unless the service has the same there already.
- **`--latitude` and `--longitude` go together.** `update` takes one alone if the region has a location already.
- **`description` and `tag` have no flag,** because the vendor's documents do not have them. `scm` shows them if the service sends them, and sends them back. A file can have them, but nobody knows whether the service keeps them.
- **The service repeats regions:** a real tenant announced 568 and sent 318 different ones. `scm` lists each once. To be sure that none is missing, it asks for all in one answer, of at most 1000. If the service announces more than it sends, the list is an error. `--name` still finds one region.

## Applications and application filters

They live in a folder or a snippet, so everything about addresses and tags on this page holds for them too, also [files](#save-them-in-a-file) and `--retarget`. There is no `--device`, because the SDK does not take it here.

```sh
scm firewalls objects applications list --folder Texas --search payroll
scm firewalls objects applications list --folder Texas --name ssl --output json
scm firewalls objects applications create --name payroll --category business-systems --subcategory erp-crm \
  --technology client-server --risk 2 --port tcp/8443 --folder Texas --dry-run
scm firewalls objects application-filters create --name risky-media --category media --evasive true --folder Texas --dry-run
```

### A long list

The list of applications of a real tenant had more than 5000 entries, nearly all of the vendor.

- **Without a flag, `list` shows the first 100** and says that there may be more. `--limit 500` shows more, and `--all` every one. `scm` asks for 200 at a time, so `--all` makes about 30 requests.
- **`--name` is the quickest way to one application:** the service looks for it. It wants the whole name in the same capitals. If nothing has it, the list is empty. `list --name` also finds one that the folder inherits, such as the vendor's. `get` finds a name only where the item lives, and says so otherwise.
- **`--search` finds a part of what the table shows,** such as the name, the category or the subcategory. `scm` reads the list until it has as many as `--limit` says, so that can take as long as `--all`.
- **`export` leaves out what the vendor made,** so it is the way to see only your own. It reads the whole list too, and says how many it left out. The vendor's have no ID and live in the snippet `predefined-snippet` or `predefined`. `scm` only shows them, and refuses every change.
- **If `scm` cannot read a list,** the error names what is known to cause it, such as an application without a `risk`. An item without an ID is no such cause here, as it is for [groups](#groups).

### Names in a file

The service ignores a field with a wrong name, without an error. So `scm` sends only the fields that the service kept on one real tenant (2026-12-28), or that the vendor's documents have beside them, and any other field in a file is an error, also inside a `signature`. If the field is one of prisma-airs-cli, the error names the right one:

| | Flag | In a file | Not `…`, as in prisma-airs-cli |
|---|---|---|---|
| Applications | `--port` | `default.port` | `ports` |
| | `--evasive` | `evasive_behavior` | `evasive` |
| | `--excessive-bandwidth-use` | `consume_big_bandwidth` | `excessive_bandwidth_use` |
| | `--transfers-files` | `able_to_transfer_file` | `transfers_files` |
| | `--has-known-vulnerabilities` | `has_known_vulnerability` | `has_known_vulnerabilities` |
| | `--tunnels-other-apps` | `tunnel_other_application` | `tunnels_other_apps` |
| | `--pervasive` | `pervasive_use` | `pervasive` |
| | none | nothing takes their place | `no_certifications`, `tag` |
| Application filters | `--subcategory` | `subcategory` | `sub_category` |
| | `--tag` | `tagging.tag` | `tag` |

- **`--port` is one text for each protocol,** such as `tcp/443`, `tcp/80,8000-8080` or `udp/dynamic`. In a file, `default` can have `ident_by_ip_protocol`, `ident_by_icmp_type` or `ident_by_icmp6_type` in the place of `port`. It has only one of them, and another one takes its place.
- **Only a file has these fields of an application:** `timeout`, `tcp_timeout`, `udp_timeout`, `tcp_half_closed_timeout`, `tcp_time_wait_timeout`, `parent_app`, `signature`, `tunnel_applications`, `file_type_ident`, `virus_ident`, `data_ident`, `no_appid_caching` and `alg_disable_capability`, which names an application that is there.
- **Of a filter, only a file has** `risk`, a list of numbers from 1 to 5, and `tagging: {no_tag: true}`, which takes the place of the tags.
- **An item with a field that `scm` does not know is not changed:** `update` and `replace` are refused, and so is `import` if something differs. `list`, `get` and `export` show the field with `--output json`, and an unchanged export is `unchanged` for `import`. The question of `delete` says which fields `scm` could not make again.
- **A switch of a filter can only be true,** by the vendor's documents. `false` is an error, unless the service has it already. To turn a switch off, use `replace` with a file without it.

## Authentication and server profiles

They live in a folder, snippet or device, so everything about addresses and tags on this page holds for them too, also [files](#save-them-in-a-file) and `--retarget`. Import the server profiles before the authentication profiles that name them, because `scm` does not check whether they are there. If one profile in a list has no ID, the whole list is an error, as for [groups](#groups).

### Authentication profiles

```sh
scm firewalls identity auth-profiles create --file staff.yaml --folder Texas --dry-run
scm firewalls identity auth-profiles update staff --allow-list admins --allow-list staff --folder Texas
```

```yaml
name: staff
allow_list: [all]
method:
  saml_idp:
    server_profile: idp
    certificate_profile: idp-ca
lockout:
  failed_attempts: 5
  lockout_time: 30
```

- **`create` needs a file.** `update` has flags for `--allow-list`, `--user-domain`, `--failed-attempts` and `--lockout-time`. Everything else comes from a file, for `replace` or `import`.
- **`method` has at most one of** `local_database`, `saml_idp`, `ldap`, `radius`, `tacplus`, `kerberos` and `cloud`. If a file for `import` has another one than the service, it takes the place of the old one, and nothing of that stays. Any other word, such as `tacacs`, is an error, unless the service has it there already.
- **`--allow-list` gives the whole list,** once for each user or group. A comma in it is an error, so a name with one, such as `cn=staff,dc=example`, needs a file.
- **The keytab, `single_sign_on.kerberos_keytab`, is a secret.** It comes only from a file and is never shown. Nobody knows whether the service gives it back, so `scm` never sends back what came: each change that keeps `single_sign_on` needs the keytab again, in the file of `import` or `replace`, or null if there is none. `update` refuses such a profile. A file for `replace` without `single_sign_on`, or one for `replace` or `import` with `single_sign_on: null`, takes all of it out, the keytab too, without an error. Where single sign-on is new, also in a copy with `--retarget`, a file without the keytab is refused: an export can lack it. Put it in, or null if there is none.

### Kerberos and SAML

```sh
scm firewalls identity kerberos-profiles create --file kdc.yaml --folder Texas
scm firewalls identity saml-profiles create --name idp --certificate idp-cert --entity-id urn:example:idp \
  --sso-url https://idp.example.com/sso --sso-bindings post --folder Texas
```

```yaml
name: kdc
server:
  - name: kdc-1
    host: 192.0.2.1
    port: 88
```

- **The servers of a Kerberos profile come from a file,** which has the whole list. `update` changes only the name.
- **`--certificate` is the name of a certificate** that is there already, not the certificate itself.
- **`slo_url` has no flag,** only a place in a file, because the SDK does not name it.
- **What an address can hide is not shown:** a user name, a password and the values after a `?`, in `entity_id`, `sso_url` and `slo_url`. A flag refuses an address with them, so put it in a file. `update` keeps them. An export has a mark in their place, which `import` refuses until you put the values in. An entity ID that is no address, such as `staff@example.com`, is shown whole, and `--entity-id` takes it.

### LDAP, RADIUS and TACACS+

```sh
scm firewalls identity radius-profiles create --file nps.yaml --folder Texas
scm firewalls identity ldap-profiles update directory --timelimit 20 --bind-password-file bind.txt --folder Texas
```

```yaml
name: nps
protocol:
  PEAP_MSCHAPv2:
    radius_cert_profile: nps-ca
server:
  - name: nps-1
    ip_address: 192.0.2.1
    port: 1812
    secret: <the secret of this server>
```

- **The servers come from a file,** which has the whole list, so `create` needs a file. The address of a server is `ip_address` for RADIUS and `address` for LDAP and TACACS+.
- **The bind password and the secret of each server are never shown.** The service shows them as an encrypted text that begins with `-AQ==`, and `scm` sends that back if you say nothing of a secret. One real tenant kept the secret then, but nobody has checked with a push that a sign-in at a real server still works: try one after the first push. Null says that there is none. If the service shows anything else, the change needs the secret again.
- **A server goes by its name,** never by its place in the list. A new or renamed one needs its secret, and so does one with another address or port, so that no stored secret reaches another server. A new address or port in an LDAP profile needs the bind password, and so does another `ssl` or `verify_server_certificate`, because somebody could read the password on a less protected connection.
- **You cannot give the encrypted text yourself.** An export has a mark in their place, which `import` refuses until you take it out, or put in the secrets. Keep a file with secrets private.
- **A new profile needs them too,** or null where there is none: the secret of each server, and the bind password if there is a `bind_dn`. If the service leaves them out of its answers, an export has neither the secrets nor a mark, and `import --retarget` refuses to make a copy without them.
- **`update` of an LDAP profile** takes a new password with `--bind-password-stdin` or `--bind-password-file`. For a profile without a password, use `import` with `bind_password: null`.
- **`protocol` of RADIUS has exactly one of** `CHAP`, `EAP_TTLS_with_PAP`, `PAP`, `PEAP_MSCHAPv2` and `PEAP_with_GTC`, such as `PAP: {}`. If a file for `import` has another one than the service, nothing of the old one stays. For TACACS+ it is the text `CHAP` or `PAP`. `ldap_type` of LDAP is `active-directory`, `e-directory`, `sun` or `other`. Any other word is an error, unless the service has it there already.
- **A text that `scm` does not know is hidden,** because it could be a password or a key under another name. A change needs it again too, or null to remove it.

## External dynamic lists and HTTP profiles

They live in a folder, snippet or device, so everything about addresses and tags on this page holds for them too, also [files](#save-them-in-a-file) and `--retarget`. Both come from a file, for `create`, `replace` and `import`, and both can have secrets in it. Keep such a file private, or send it with `--file -`.

`scm` shows `[redacted]` in the place of each secret, also in an export. It never sends that mark back.

:::warning[Which secrets a change needs again]

**The password of a list or of a server stays if you say nothing of it.** The service shows it as an encrypted text, and `scm` sends that back, as for the [server profiles](#ldap-radius-and-tacacs). It is needed again if the `url` of the list, or the address, port, protocol or `tls_version` of the server, is another one, or the `certificate_profile` of either, also if a file for `replace` leaves that out. A server that is new or has another name needs it too. Do not leave out `auth` in a file for `replace`: that is refused.

**What is in the `format` of an HTTP profile is needed again with every change.** `scm` refuses it, unless the file for `replace` or `import` has all of these secrets, or null for one that is to go. `update` is then refused too, also for a new name.

**An HTTP profile cannot get another name:** the service answered `update --name` with HTTP 404, also for one without a secret.

:::

### External dynamic lists

```sh
scm firewalls objects edl create --file feed.yaml --folder Texas
scm firewalls objects edl get feed --folder Texas
```

```yaml
name: feed
type:
  ip:
    url: https://feeds.example.com/bad.txt
    auth:
      username: reader
      password: <password>
    recurring:
      daily:
        at: "03"
```

- **A list has exactly one kind** in `type`: `predefined_ip`, `predefined_url`, `ip`, `domain`, `url`, `imsi` or `imei`. Any other kind is an error, unless the service has it there already. If a file for `import` has another one than the service, it takes the place of the old one. If the old one had `auth`, the new one needs `auth` with a password, or `auth: null`.
- **All but the two predefined kinds need one interval** in `recurring`: `five_minute`, `hourly`, `daily`, `weekly` or `monthly`. Another one in a file takes the place of the old one too. The first two have nothing in them: `hourly: {}`.
- If a list signs in and the service does not show that at all, `scm` cannot know it. A change can then lose the password, so put `auth` in the file.
- **A list that signs in needs `certificate_profile` too,** beside `auth`, or the service refuses it (HTTP 400). Look at the name: the service took one of a profile that was not there.
- **`auth: null` says that the list signs in no more.** Null for the password alone is refused, and so is an empty text.
- **The password is always hidden.** Of the address in `url`, the user name, the password and the values after a `?` are. If its path has a part that looks like a key, all of it is hidden, which can also happen to a long name. If you repeat that part elsewhere, such as in `description`, it is shown there. Such an address goes back to the service as it is, and only a file can change it.
- **The vendor's own lists** have no ID. `scm` only shows them: `export` leaves them out, and every change is refused.

### HTTP profiles

```sh
scm firewalls objects http-profiles create --file logs.yaml --folder Texas
scm firewalls objects http-profiles replace logs --file logs.yaml --folder Texas
```

```yaml
name: logs
server:
  - name: collector
    address: logs.example.com
    protocol: HTTPS
    port: 443
format:
  traffic:
    headers:
      - name: Authorization
        value: <key>
```

- **Everything in `format` is hidden** but names and the value of the headers `Accept` and `Content-Type`: other headers, parameters, `payload` and `url_format`. Each can have the key of the service that takes the logs, and `scm` cannot tell. So all of them count as secrets, and a change of such a profile needs them again, with `replace` or `import`. So `update` works only for a profile without any.
- **`tag_registration: true` was refused** by a real tenant with HTTP 400, also with `create`. It took `false`.
- **To remove one,** put null in its place, or in that of the whole `format`. A header or a parameter with null as its `value` goes out of the list, and one with an empty text stays without a value. Leaving out a header that has a value is refused.
- **`description` cannot be set.** A real tenant dropped it without an error, so `scm` refuses it in a file, unless the service has the same one there already.
- **`username` and `password` have no flag,** because the vendor's documents do not have them. A file can have them, and a real tenant kept a password there. If one server signs in, each server in the file needs `password` or null, unless it has one that stays. An empty text is refused, also in a new profile. A server that you leave out goes with its password. An `address` with a key in its path is hidden like the `url` of a list.
- If a server signs in and the service shows neither its user name nor its password, `scm` cannot know that. A change can then lose them, so put them in the file.
- **One profile without an ID makes the whole list fail,** because `scm` cannot read it yet. The vendor's own may be like that. The error names it as a known cause.

## Syslog and log forwarding profiles

They live in a folder, snippet or device, so everything about addresses and tags on this page holds for them too, also [files](#save-them-in-a-file) and `--retarget`.

```sh
scm firewalls objects syslog-profiles create --file collectors.yaml --folder Texas
scm firewalls objects log-forwarding-profiles create --file forwarding.yaml --folder Texas
scm firewalls objects log-forwarding-profiles update to-collectors --description "All threats" --folder Texas
```

```yaml
# collectors.yaml
name: collectors
server:
  - name: one
    server: 192.0.2.10
    transport: UDP
    port: 514
    format: BSD
    facility: LOG_USER
```

```yaml
# forwarding.yaml
name: to-collectors
match_list:
  - name: threats
    log_type: threat
    filter: All Logs
    send_syslog: [collectors]
    send_to_panorama: true
```

- **The servers and the matches come from a file,** which has the whole list, for `create`, `replace` and `import`. So does the `format` of a syslog profile, with a text for each type of log. `update` changes only the name, and the `--description` of a log forwarding profile.
- **Import HTTP and syslog profiles before the log forwarding profiles** that name them in `send_http` and `send_syslog`. `scm` does not check whether they are there. It has no commands for the SNMP and email profiles in `send_snmptrap` and `send_email`.
- **`enhanced_application_logging`, and `quarantine` and `send_to_panorama` of a match, have no flag,** because the vendor's documents do not have them. `scm` shows them if the service sends them, and sends them back. A file can have them, and the service keeps them. **Always write `send_to_panorama` in a match:** the service sets it to `true` in a new one without it, and a later `replace` or `import` of the same file takes it away again.
- **Do not put a key in a `format`:** `scm` shows these texts. It hides only a field that is named like a secret, and a user name, a password and the values after a `?` in the address of a server.
- **Each syslog server needs all six fields** of the example in a file: `name`, `server`, `transport`, `port`, `format` and `facility`. Without one, `scm` refuses the file and does not say which is missing.
- **One syslog profile without an ID makes the whole list fail,** as for HTTP profiles. So does one with a server that lacks any of the six fields, which `get`, `update`, `replace` and `delete` cannot read either. The error of the list names both causes. Nobody knows whether the service ever sends such a profile. A log forwarding profile without one is the vendor's: `scm` only shows it.

## HIP objects and HIP profiles

A HIP object says what a device has to be like, from the host information that its GlobalProtect app reports. A HIP profile combines HIP objects, and a [security rule](security-rules.md) can name it. They live in a folder, snippet or device, so everything about addresses and tags on this page holds for them too. That includes [files](#save-them-in-a-file) and `--retarget`.

### HIP objects

```sh
scm firewalls objects hip-objects create --file encrypted.yaml --folder Texas --dry-run
scm firewalls objects hip-objects create --file encrypted.yaml --folder Texas
scm firewalls objects hip-objects update is-encrypted --description "All laptops" --folder Texas --dry-run
scm firewalls objects hip-objects export is-encrypted --folder Texas --to-file encrypted-now.yaml
scm firewalls objects hip-objects replace is-encrypted --file encrypted-now.yaml --folder Texas --dry-run
```

```yaml
# encrypted.yaml
name: is-encrypted
description: Laptops with an encrypted disk
host_info:
  criteria:
    os:
      contains:
        Microsoft: All
disk_encryption:
  criteria:
    is_installed: true
    encrypted_locations:
      - name: 'C:\'
        encryption_state:
          is: encrypted
```

- **To change the criteria,** save the HIP object with `export`, edit the file and give it to `replace` or `import`. The file has the whole HIP object: what it leaves out is gone. `update` changes only the name and the description.
- **Every command worked** with one real tenant on 2026-12-28. The HIP object stayed in its place.
- **Before a deletion,** `scm` does not check whether a HIP profile still names the HIP object, and nobody knows whether the service does.
- **The criteria come only from the file.** The categories are `host_info`, `network_info`, `patch_management`, `data_loss_prevention`, `firewall`, `anti_malware`, `disk_backup`, `disk_encryption`, `mobile_device`, `certificate` and `custom_checks`, each with its `criteria`.
- **A misspelled category is an error,** because the service could ignore it. Inside a category, `scm` sends a word that it does not know as it is, so look for typos there.
- **`severity` of missing patches and `has_malware` of a mobile device are objects with one entry.** The service refuses a number and a boolean there:

  ```yaml
  patch_management:
    criteria:
      missing_patches:
        check: has-any
        severity:
          greater_equal: 3
  mobile_device:
    criteria:
      applications:
        has_malware:
          no: {}
  ```

  `severity` has one of `greater_equal`, `greater_than`, `is`, `is_not`, `less_equal` and `less_than`, and `has_malware` has `no` or `yes`. With `yes`, `excludes` can list apps. With `scm`, `greater_equal`, `is` and `no` worked with one real tenant on 2026-12-29. The others were not tried with it.
- **`last_checkin_time` needs `within` or `not_within`,** such as `within: {days: 30}`.
- **One that `scm` cannot read makes the whole list fail,** and with it `export` and `import`. Known causes are one without an ID, as the vendor's own may be, a category without `criteria`, and a certificate attribute without a `value`. The error names them all. `scm` does not change or show such a HIP object, so it cannot lose anything: use the web interface for it.

### HIP profiles

```sh
scm firewalls objects hip-profiles create --name staff --match '"is-encrypted" and not "is-jailbroken"' --folder Texas
scm firewalls objects hip-profiles update staff --match '"is-encrypted"' --folder Texas --dry-run
```

- **`--match` is one text** with the names of HIP objects in double quotes, and `and`, `or` and `not`. Put single quotes around all of it, so that the shell keeps the double ones. In a YAML file it looks the same: `match: '"is-encrypted" and not "is-jailbroken"'`.
- **`scm` does not check the text,** or whether the HIP objects are there. Create them first.
- **One HIP profile without an ID makes the whole list fail,** as for [groups](#groups).

## Quarantined devices

```sh
scm firewalls objects quarantined-devices list --all --output json
scm firewalls objects quarantined-devices list --serial-number 0123456789
scm firewalls objects quarantined-devices create --name <host-id> --serial-number 0123456789 --dry-run
scm firewalls objects quarantined-devices delete <host-id>
```

- **The name of an entry is the host ID of the device.** The entries belong to the tenant, so there is no `--folder`. What the quarantine does to the access of a device is up to the rules of the tenant.
- **`delete` lets the device back in,** as far as those rules allow, and asks first. `--force` leaves out the question.
- **If several entries have one host ID, `scm` deletes none of them.** `list --name <host-id>` shows them with their serial numbers. The service takes only the host ID, and the vendor's documents do not say whether it then deletes one of them or all.
- **Whether a change is live at once or needs a [push](#push-the-changes) is not known.** Each change says so.
- **There is no `get`, `update`, `replace`, `export` or `import`:** the service only lists, adds and deletes entries, and they are a state and not a definition. `list --all --output json` has them all.
- **The service does not say how many entries there are,** so `scm` cannot notice if some are missing in its answer.
- **`list` and `create` failed on the one real tenant that was asked,** with HTTP 400, although the requests were those that the vendor documents. `delete` needs the list too. If you get that error, most likely the service itself fails. Try a change first with a made-up host ID, never with a real device.

## Save them in a file

```sh
scm firewalls objects addresses export --folder Texas --to-file addresses.yaml
scm firewalls objects addresses import --file addresses.yaml --dry-run
scm firewalls objects addresses import --file addresses.yaml
```

- **`export` writes only what lives in the folder,** snippet or device that you name. It leaves out what the folder inherits, also from a snippet, and the vendor's own items. A message says how many. So the file is not everything that applies in that folder. Another message says if `import` would refuse the file as it is, such as for a tag whose `comments` are not text, for a new variable whose `value` is empty, or for a new item without a field that it needs, and names the first such item. Correct it in the file, or `import` refuses the whole file, or that item if it is new.
- **`import` puts each item where the file says.** `--folder`, `--snippet` or `--device` is for items that say nothing. If an item names another place than the command, nothing is imported, unless you add [`--retarget`](#import-into-another-folder). The same goes for an item that names a snippet and a folder, as `list` shows some: give `--snippet` if you mean the snippet, or remove one of the two. `create --file` does the same.
- **It creates what is missing and updates what differs,** by name, and deletes nothing. [`--if-exists`](#leave-out-what-is-there-or-stop-at-it) leaves alone what is there. An inherited item of the same name does not count, and is not changed. Whether the service then takes a second item of that name is not known.
- Import tags before the addresses and services that use them. The service refuses one with an unknown tag.
- Backup files of prisma-airs-cli do not work. Make a new export.

### Leave out what is there, or stop at it

`import` changes an item that is there already and differs. If you only want to add what is missing, say so with `--if-exists`:

```sh
scm firewalls objects addresses import --file addresses.yaml --if-exists skip --dry-run
scm firewalls objects addresses import --file addresses.yaml --if-exists fail
```

| `--if-exists` | An item that is there already |
|---|---|
| `update` | Is changed if it differs. This is what happens without the flag |
| `skip` | Stays as it is, also if it differs. The report says `skipped`. Missing items are created |
| `fail` | Stops everything: nothing is imported, and the error names what is there, up to 20 items |

- **Every `import` that can create items has it,** not only that of shared configuration, and so does [`workflows deploy`](deploy.md#leave-out-what-is-there-or-stop-at-it).
- **An item counts as there** if one in the same folder, snippet or device has its name. With `--retarget`, that is the one you name. One that the folder only inherits does not count. Where items have no names, the ID counts.
- **`--dry-run` shows the same** as the import would do. With `fail` it ends with the same error.
- **If an import with `fail` stops half way,** correct the cause and go on with `--if-exists skip`. `fail` would stop at what the first run created.
- **Somebody can add an item while the import runs.** `scm` reads what is there once, before the first change. With `skip` and `fail` it never changes an item that comes later, but still asks the service for a new one. Most likely the service refuses the name, and the report says `failed`. Where names need not be unique, there can be two.

### Import into another folder

An export says in each item where it is from. `--retarget` puts every item into the folder, snippet or device that you name instead, whatever the file says:

```sh
scm firewalls objects tags import --file tags.yaml --folder Ohio --retarget --dry-run
scm firewalls objects tags import --file tags.yaml --folder Ohio --retarget
```

- **The report says for each item** where the file has it from (`From`) and where it goes (`To`). With `--output json` these are `from` and `to`.
- **Nothing changes in the old folder.** The IDs in the file do not count. An item of the same name that lives in the new folder is updated. If the folder only inherits one, that one stays as it is, and a new one is made.
- **Two items of one name,** such as from two folders, would be the same item in the new one. Nothing is imported then: rename one or remove it from the file.
- **`scm` does not check whether a tag is there.** An address keeps the names of its tags, so import the tags into the new folder first, unless it inherits them.

## Folders, snippets and labels

They belong to the tenant, so these commands take no `--folder`, `--snippet` or `--device`. The one exception is [attaching a snippet to a folder](#attach-a-snippet-to-a-folder):

```sh
scm firewalls setup folders list --all
scm firewalls setup labels create --name branch --description "Branch offices"
scm firewalls setup folders create --name Dallas --parent Texas --label branch
scm firewalls setup folders update Dallas --parent Ohio --dry-run
scm firewalls setup folders delete Dallas --dry-run
scm firewalls setup snippets create --name branch-dns --description "DNS of the branches"
scm firewalls setup snippets export --to-file snippets.yaml
```

- **`--parent` is the exact name of a folder that is there.** `scm` looks before it sends anything, also with `--dry-run`. A folder cannot go into itself or into one below it. The folder `Shared`, which some items name, was not in the list of the one tenant that was looked at, so `scm` puts no folder there.
- **A new `--parent` moves the folder with everything below it,** folders and firewalls. They then inherit from the new place and no longer from the old one, which can change the rules that apply to them. A message says so.
- **Before a folder is deleted,** the question and `--dry-run` say how many folders and firewalls are right below it, and warn if there is a folder among them. With `--force`, `scm` does not look. **The service does not delete a folder that has another folder below it,** although it answers as if it had. So `scm` looks for the folder afterwards, and exits 1 if it is still there: delete the folders below it first. Nobody has seen yet what the service does with firewalls below it, or with what lives in the folder.
- **Firewalls are in the list too,** with the type `on-prem`, a serial number or a model. No command here changes one, [`setup devices`](#devices) shows more of it and can change its display name, and `export` leaves them out, also out of the `children` of a folder. A folder of the type `cloud` is a part of Prisma Access, and `scm` never deletes it.
- **`--label` gives the whole list,** once for each label, for a folder and for a snippet.
- **The snippets of a folder** have no flag. `update` keeps them, [`setup snippets associate` and `disassociate`](#attach-a-snippet-to-a-folder) change one of them, and a file for `replace` or `import` can have the whole list.
- **In a file for `import`,** a new folder has to come before those in it. If a `parent` is not right, or a new folder has none, nothing is imported. Only the folder at the top has an empty `parent`, and its file keeps it.
- **A new folder directly below `All` may be refused.** On the one tenant where it was tried, the service answered HTTP 500, and made one below `ngfw-shared`.
- **A change of a snippet reaches every folder that has it,** and so does a deletion. Before a deletion, the question and `--dry-run` say so, and name the folders if the service sends them. `setup folders get` shows the snippets of a folder. On one real tenant, the service refused to delete a snippet that a folder still had, with HTTP 400: detach it first.
- **Only your own snippets can be changed.** The vendor's have the `type` `predefined` or `readonly`. `list` and `get` show them, `export` leaves them out and says how many, and every change is refused. The same goes for a `type` that `scm` does not know. A snippet without a `type` counts as yours. `create` and `import` make no new snippet from a definition with such a `type`: remove `type` to make one of your own.
- **The file of a snippet has only the snippet itself.** Export the addresses, tags, groups and variables in it with `--snippet`.

### Attach a snippet to a folder

```sh
scm firewalls setup snippets associate branch-dns --folder Texas --dry-run
scm firewalls setup snippets associate branch-dns --folder Texas
scm firewalls setup snippets disassociate branch-dns --folder Texas
```

Both take the snippet and the folder by name or ID, and show the folder as it is then.

- **The folder changes, not the snippet.** The names of its snippets are a list in the folder. So you can attach and detach the vendor's snippets too. The rest of the folder stays as it is.
- **It may reach everything below the folder.** Before the change, with `--dry-run` and after it, a message names the folders below and says how many firewalls there are.
- **A new snippet goes to the end of the list,** and the others keep their order. Nobody knows yet what the order means, so `scm` cannot say which snippet counts if two have the same setting.
- **`disassociate` asks first.** With the next push, the folder and everything below it can lose what is in the snippet. In a script, give `--force`. `associate` does not ask.
- **If there is nothing to do,** nothing is sent, and a message says so.
- **If the list has something that is no name,** `scm` changes nothing. If it finds that two snippets share a name, it changes nothing either, because the folder has only names. If you give the name, the service may answer with one of the two alone, and `scm` cannot notice the other.
- **It worked with a real tenant,** for a folder with nothing below it. `scm` reads the folder again afterwards, and exits 1 if it has other snippets than it sent, or has lost what was in another field. If another field only has something else in it, a message names it.

## Variables

They live in a folder, snippet or device, so everything above about [addresses and tags](#look-at-addresses-and-tags) holds for them too, also `--retarget`:

```sh
scm firewalls setup variables list --folder Texas
scm firewalls setup variables create --name '$dns' --type ip-netmask --value 192.0.2.53 --folder Texas
scm firewalls setup variables update '$dns' --value 192.0.2.54 --folder Texas --dry-run
scm firewalls setup variables export --folder Texas --to-file variables.yaml
scm firewalls setup variables import --file variables.yaml --folder Ohio --retarget --dry-run
```

- **Put the name in single quotes.** It begins with `$`, and a shell would otherwise read it as one of its own variables.
- **`--type` takes the types that `--help` lists.** In a file you can write another one.
- **`--value` is always a text,** also for a number. In a YAML file, put a number in quotes: `value: "8080"`.
- **A value is not hidden,** whatever it looks like. Do not put a secret there.
- **If the value of one variable is an object and no text,** `scm` cannot read it yet. The whole list is then an error, never a shorter list, and so are `export` and `import`. The error names this cause.
- **`used_in`, `overridden` and other fields that only the service sets** are shown and never sent. A file can have them.

## Devices

Only `scm firewalls` has them. They belong to the tenant, so there is no `--folder`:

```sh
scm firewalls setup devices list --all
scm firewalls setup devices get fw-dallas-1
scm firewalls setup devices list --all --output json
scm firewalls setup devices update fw-dallas-1 --display-name "Dallas 1" --dry-run
```

:::caution[Tried with one firewall only]

`list` and `get` could read one real firewall. If the list cannot be read, the error says so and names one possible cause. On 2026-12-29, `update` changed and cleared the description of that firewall, and nothing else of it changed. **Nobody has tried `--display-name` with a real firewall yet.**

:::

- **`update` changes only `--display-name` and `--description`.** The service also takes the folder, the labels and the snippets of a device, so `scm` sends them back as they are. Another folder would move the firewall, so there is no flag for it: use the web interface. If the service does not show the folder, `scm` refuses the change.
- **To clear the description,** use `--description=""`. Version 0.1.1 says that it did, but the service keeps the old text.
- **Nothing here can create or delete a device,** so there is no `export`, no `import` and no `replace`.
- **An auth code is never shown.** Of a licence you see the feature and the dates, with `--output json`. A field that `scm` does not know has `[redacted]` in its place, because it could be a secret.
- **`get` takes the name or the ID.** By one document of the vendor the ID is the serial number, and by another a UUID. For the one real firewall it was the serial number. `list` shows both the ID and the serial number.

## Push the changes

:::danger[scm cannot take a push back]

If a push went wrong, correct the configuration and push again. Strata Cloud Manager itself can go back to an earlier version, in its web interface: read what [Config Version Snapshots](https://docs.paloaltonetworks.com/strata-cloud-manager/navigation/configuration-scm/operations/config-snapshot) says about *Restore* and *Load*. *Restore* changes the running configuration at once, only on what the earlier push reached, and Strata Cloud Manager can then show it as out of sync. Nobody has tried it for this page.

A push changes live firewalls and Prisma Access. On one tenant, pushes of a folder with one firewall were delivered in December 2026, in about 3 minutes, and one of `Mobile Users` to Prisma Access in about 70 seconds. Both folders in one push were delivered too, each with a job of its own below the push. So were `Remote Networks`, in 95 seconds, and the three folders of Prisma Access together. One of `Service Connections` alone was committed, but [its delivery failed](#when-the-delivery-fails). Two pushes at the same time were delivered one after the other. That of a new folder without a firewall below it was [refused with HTTP 400](#when-a-push-is-refused). **Nobody has tried** `--admin all` or another administrator, or several firewalls in one push. Try it first with a folder that has only a test firewall, and look at the result in Strata Cloud Manager.

:::

```sh
scm firewalls commit --folder Texas --description "ticket 4711" --dry-run
scm firewalls commit --folder Texas --description "ticket 4711"
scm firewalls commit --folder Texas --description "ticket 4711" --no-wait
```

- **Start with `--dry-run`.** It only reads. It shows the tenant, the folders, the names of the folders below each and how many firewalls, whose changes go, the description, and the configuration jobs that have not ended. Without it, the command shows the same and asks. If anything in or below these folders is another one after your answer, nothing is pushed.
- **`scm` cannot show the changes themselves.** Look at them in the web interface of Strata Cloud Manager first.
- **The push may reach everything below the folder,** and for a folder of Prisma Access the users there. It cannot be for one item, one snippet or one firewall.
- **`--folder` is the exact name of a folder in `setup folders list`.** Repeat it for each, but give none twice. `scm` looks before it sends anything, also with `--force`. `Shared` was not in the list of the one tenant that was looked at, so it cannot be pushed there.
- **Only your own changes go,** those of the service account that `scm` signs in with. `--admin <who>` pushes those of somebody else instead; repeat it for each. `--admin all` pushes those of everybody, also what a colleague has not finished yet. The service took the client ID of a service account here on the one tenant where it was tried.
- **A push of Prisma Access may need three folders and everybody's changes.** By the guide of prisma-airs-cli, the first push of Prisma Access, and each that brings in mobile users or remote networks, needs the folders `Mobile Users`, `Remote Networks` and `Service Connections` together and `--admin all`. On one tenant, which had none of these in use, the three together were delivered without `--admin`, but not as its first push. So try it without first. Beware: `--admin all` also pushes what others have not finished yet, so ask them first.
- **Without a terminal it stops,** unless you give `--force`, which leaves out the question.
- **It waits until the push has ended,** and shows the job. The exit code is 0 only if the job and all below it ended with `OK`, as with [`jobs wait`](#follow-a-configuration-job). `--wait-timeout` sets the limit. `--no-wait` only starts the push and prints the ID of its job: that does not mean that it worked.
- **After an error, do not push again before you have looked.** The message says if nothing was pushed. If it says that the service may have pushed, look at `jobs list --all`: without `--all` the new job may be missing. If it names the job, use the command in it to wait for it. Ctrl-C stops only the waiting, not the push.

### When a push is refused

HTTP 400 with the code `API_I00013` means that the service found the configuration or the target of the push not valid. Most likely a folder has no firewall and no Prisma Access below it, so there is nothing to push to. That is not proven: the code is a general one, and it was seen only once, for the push of one such folder. `--dry-run` shows the folders and firewalls below each folder, but not which belong to Prisma Access: `no folder and no firewall below it` can also be a folder of Prisma Access, which is a valid target: a push of `Service Connections` was accepted. Nothing was pushed.

### When the delivery fails

A push has a job that commits the changes, and jobs below it that deliver them to the firewalls and to Prisma Access. If one of those fails, the changes are committed, but not live everywhere. The error names each job that failed, and the command that shows why:

```text
error: the job 1234 was committed, but not delivered by every job below it: 1235 (Service Connections) with the status PUSHFAIL and the result FAIL; `scm sase jobs get 1235 --tenant lab` shows why
```

1. Run that command. The reason should be in `errors` of the `details`. It is not in the error, because it can quote your configuration.
2. Remove the cause. It was seen twice, on one tenant: once there was no service connection, so there was nothing to deliver to, and once a firewall refused [a NAT rule](security-rules.md#zones-of-a-nat-rule). After that rule and its zone were deleted, a second push was delivered.
3. Look at the result in Strata Cloud Manager before you push again. Whether a second push delivers what is committed already is not known.

## If the service refuses a request

An error has the HTTP status. If the service also gives a reason that the vendor documents, or a code such as `E005`, they follow it:

```text
error: the service returned an error (HTTP 400): Object Not Present; its code is E005
```

`scm` leaves out any other text of the service, because it could quote your configuration. So an error without a reason does not mean that the service gave none. The form of these answers comes from the vendor's specification. The one real refusal that was looked at, [that of a push](#when-a-push-is-refused), has this form, but its text is not one that the vendor documents. So do not count on a reason.

## Follow a configuration job

A push starts a configuration job. You can look at the jobs and wait for one:

```sh
scm firewalls jobs list
scm firewalls jobs get 1234
scm firewalls jobs list --parent-id 1234       # the jobs directly below it
scm firewalls jobs wait 1234 --wait-timeout 1800
```

- **Both domains show the same jobs,** because a job does not say for which product it is. It has no name, only an ID.
- `get` shows the `details`, where the reason of a failure should be, in `errors`. `scm` hides in them what looks like a secret by its name.
- **`wait` succeeds only if the job and all jobs below it ended with `OK`.** It then shows the job. If one ended with anything else, the exit code is 1, and the message names it with its device and its result.
- **Exit code 1 can also mean that a job still runs,** or that the jobs below it could not be read. The message then says that this is no failure, or names the jobs below it that have failed already. Do not push again: it names the command that waits again. The same goes for Ctrl-C, which stops only the waiting, with exit code 130. Only if `scm` had not found the job yet, the message does not name that command.
- A read that fails for a moment does not end the waiting. The limit is 600 seconds in all unless you give `--wait-timeout`.

:::note[What is not known]

`scm` knows these words of the service: the status `FIN`, a job has ended, and only with the result `OK` that it ended well; the status `PUSHFAIL` and the result `FAIL`, it has failed. It shows every other word as it came, such as `PEND`, `ACT`, `XFMPEND` and `PUSHSENT`, and goes on waiting. The time zone of the times and the order of the list are not known. If the service adds a job below another one only after all others have ended, `wait` misses it.

:::

## If a list fails

A list is whole, or the command fails with exit code 1. It fails if the service does not say how many items there are, or sends fewer or more than it says. If only `--limit` ended the list, a message says so, and `--all` shows the rest.

There is one gap: if the service sends only the items, without a number beside them, `scm` takes them for all there are. By the vendor's documents, the list of [quarantined devices](#quarantined-devices) always comes like that. So do those of [route access lists and route prefix lists](network.md#routing-of-firewalls).
