---
title: Security profiles
description: How to manage URL categories and the profiles for URL access, file blocking, DNS security, threats and decryption, in scm firewalls and scm sase.
---

# Security profiles

The area `security`, or `sec`, has the [security rules](security-rules.md), on a page of their own, and what they use to check the traffic that they let pass. It is part of the [shared configuration](shared-configuration.md) of firewalls and Prisma Access, so `scm firewalls security` and `scm sase security` are the same commands. The [command reference](commands/shared-security.md) has every flag.

:::note[What works today]

| Resource | What it is | Commands |
|---|---|---|
| [`security rules`](security-rules.md) | The rules that decide what traffic may pass | `list`, `get`, `create`, `update`, `replace`, `delete`, `move`, `export`, `import` |
| [`security decryption-rules`, `security app-override-rules`, `security auth-rules`](security-rules.md#other-kinds-of-rules) | The rules for decryption, for the application of some traffic and for signing in | the same |
| `security url-categories` | Your own URL categories | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `security url-access` | Profiles for which web sites may be opened | the same |
| `security file-blocking` | Profiles for which files may pass | the same |
| `security dns-security` | Profiles for DNS requests to malicious domains | the same |
| `security anti-spyware` | Profiles for traffic of spyware | the same |
| `security vulnerability-protection` | Profiles for attacks on known vulnerabilities | the same |
| `security wildfire-antivirus` | Profiles for files that WildFire checks for malware | the same |
| `security decryption-profiles` | Profiles for decrypted and other TLS connections | the same |

[Rules](security-rules.md) have a page of their own. `scm` has no command for the profile groups that a rule can name. **With a real tenant, only the four kinds of [rules](security-rules.md) were changed.** Of the rest of `security`, only the lists were read, so look at the result of a change.

:::

Everything here lives in a folder, snippet or device, so the page on shared configuration holds for it too: how to [look](shared-configuration.md#look-at-addresses-and-tags), [change](shared-configuration.md#change-them), [save in a file](shared-configuration.md#save-them-in-a-file) and [import into another folder](shared-configuration.md#import-into-another-folder). A change is not live before it is [pushed](shared-configuration.md#push-the-changes).

`scm` does not check whether a category or an application that you name exists. Import your URL categories before the URL access profiles that name them.

## URL categories

```sh
scm firewalls security url-categories create --name shops --type "URL List" --entry shop.example/ --entry "*.shop.example/" --folder Texas
scm firewalls security url-categories create --name spare-time --type "Category Match" --entry games --entry shopping --folder Texas
```

- **`--type` says what the entries are:** URLs, or the names of other categories. The vendor's documents say that a new category without it has URLs.
- **`--entry` gives the whole list,** once for each entry, and takes no comma. An entry with a comma goes in a file, where the field is `list`.

## URL access profiles

```sh
scm firewalls security url-access create --name staff --alert news --block malware --block phishing --folder Texas
scm firewalls security url-access update staff --safe-search-enforcement true --folder Texas --dry-run
```

- **Each action has a list of categories:** `--allow`, `--alert`, `--block`, `--continue` and `--redirect`. A flag gives the whole list, once for each category and without a comma.
- **A flag changes only its own list.** To move a category to another action, take it out of the old list too: give both flags. `scm` does not notice a category that is in two lists, and nobody knows what the service does with it.
- **No flag empties a list.** For that, use `replace` with a file that leaves the list out, or `import` with an empty list.
- **`credential_enforcement` comes from a file.** It says what happens when somebody types a company password into a web site, and has no password itself. If an `import` has another `mode` in it, that takes the place of the old one:

```yaml
name: staff
block: [malware, phishing]
credential_enforcement:
  mode:
    ip_user: {}
  block: [phishing]
  log_severity: medium
```

## File blocking profiles

The rules come from a file, which has the whole list. `update` changes only the name and the `--description`.

```sh
scm firewalls security file-blocking create --file no-programs.yaml --folder Texas
```

```yaml
# no-programs.yaml
name: no-programs
rules:
  - name: programs
    action: block
    application: [any]
    direction: both
    file_type: [exe, dll]
```

The vendor's documents want all five fields in each rule. `scm` checks only that there is a `name`.

## DNS security profiles

```sh
scm firewalls security dns-security create --file dns.yaml --folder Texas
scm firewalls security dns-security update dns --sinkhole-ipv4 127.0.0.1 --folder Texas
```

```yaml
# dns.yaml
name: dns
botnet_domains:
  dns_security_categories:
    - name: pan-dns-sec-malware
      action: sinkhole
      log_level: high
      packet_capture: disable
  lists:
    - name: blocked-domains
      action:
        block: {}
  sinkhole:
    ipv4_address: pan-sinkhole-default-ip
    ipv6_address: ::1
  whitelist:
    - name: shop.example
      description: Ours
```

- **A sinkhole needs both addresses,** `--sinkhole-ipv4` and `--sinkhole-ipv6`. `update` takes one of them if the profile has the other. The flags take only the addresses in the vendor's documents, and a file can have another one.
- **The categories, `lists` and the `whitelist` come from a file,** which has each list as a whole. Each entry of `lists` needs an `action`.

## Profiles for threats

An anti-spyware, a vulnerability protection and a WildFire antivirus profile each have a list of rules, and exceptions for single threats. These come from a file.

```sh
scm firewalls security anti-spyware create --file spyware.yaml --folder Texas
scm firewalls security vulnerability-protection create --file attacks.yaml --folder Texas
scm firewalls security wildfire-antivirus create --file files.yaml --folder Texas
```

```yaml
# spyware.yaml
name: spyware
cloud_inline_analysis: true
mica_engine_spyware_enabled:
  - name: HTTP Command and Control detector
    inline_policy_action: reset-both
rules:
  - name: serious
    severity: [critical, high]
    category: any
    threat_name: any
    packet_capture: single-packet
    action:
      reset_both: {}
threat_exception:
  - name: "10001"
    packet_capture: disable
    action:
      alert: {}
    exempt_ip:
      - name: 192.0.2.1
```

```yaml
# attacks.yaml
name: attacks
rules:
  - name: serious
    severity: [critical, high]
    host: any
    category: any
    cve: [any]
    vendor_id: [any]
    action:
      block_ip:
        track_by: source
        duration: 300
```

```yaml
# files.yaml
name: files
rules:
  - name: all
    application: [any]
    file_type: [any]
    direction: both
    analysis: public-cloud
```

- **A file has each list as a whole.** A rule or an exception that is not in it is gone after `replace` or `import`. To change one, `export` the profile, change the file, and look at `import --dry-run` first.
- **An `action` has exactly one kind:** `default`, `allow`, `alert`, `drop`, `reset_client`, `reset_server`, `reset_both` or `block_ip`, each with an object, such as `drop: {}`. Anything else is an error, because a misspelled action could let a threat through. If the service already has another one in the same list, it can stay. The vendor's documents have no `default` for the rules of an anti-spyware profile. The service refused `default` for an exception, and also for a rule of `vulnerability-protection`.
- **`scm` does not notice a rule without an `action`.** The vendor's documents allow it and do not say what then happens.
- **What each entry needs:**

| Profile | A rule | An exception for a threat |
|---|---|---|
| `anti-spyware` | `name`, `severity`, `category` | `name`, `packet_capture` |
| `vulnerability-protection` | `name`, `severity`, `host`; the service also refused one without `category`, `cve` or `vendor_id` | `name`; `time_attribute` needs `interval`, `threshold` and `track_by` |
| `wildfire-antivirus` | `name`, `direction` | `name`; one in `mlav_exception` needs `name` and `filename` |

Each entry in `mica_engine_spyware_enabled`, and in the `exempt_ip` of an exception, needs `name`.

- **`create` of `vulnerability-protection` and `wildfire-antivirus` takes only a file,** which needs `rules`. An empty list is allowed for a new profile. In a change of an `anti-spyware` or `vulnerability-protection` profile, the service refused an empty list.
- **Another name** for an `anti-spyware` or `vulnerability-protection` profile that is there was refused by the service.
- **The `notes` of an exception** of `vulnerability-protection` are taken, but the service does not send them back.
- **These have flags:** `--description` for all three, `--packet-capture` for `wildfire-antivirus`, and `--cloud-inline-analysis`, `--inline-exception-edl-url` and `--inline-exception-ip-address` for `anti-spyware`. The last two give the whole list, once for each value and without a comma. A password in an address there is hidden, and only a file can give it.
- **`override_id`, `override_loc` and `override_type`** of a WildFire antivirus profile are shown if the service sends them. No change sends them.

## Decryption profiles

```sh
scm firewalls security decryption-profiles create --file tls.yaml --folder Texas
scm firewalls security decryption-profiles update tls --min-version tls1-3 --max-version max --folder Texas --dry-run
```

```yaml
# tls.yaml
name: tls
ssl_protocol_settings:
  min_version: tls1-2
  max_version: max
  enc_algo_rc4: false
  enc_algo_3des: false
  auth_algo_md5: false
  auth_algo_sha1: false
ssl_forward_proxy:
  block_expired_certificate: true
  block_untrusted_issuer: true
ssl_inbound_proxy:
  block_unsupported_version: true
ssl_no_proxy:
  block_expired_certificate: true
```

- **Only the versions have flags,** `--min-version` and `--max-version`. The other settings come from a file.
- **Look at what is left out.** By the vendor's documents, a new profile without a word on them allows versions from `tls1-0` to `tls1-2` and every algorithm, also RC4 and MD5, and none of the checks in the three `ssl_…_proxy` objects is on. `get` leaves out a setting that the service did not send.
- **`import` keeps the settings that the file does not name,** and `replace` takes them out.

## If a list fails

One item without an ID makes the whole list an error, because `scm` cannot read it yet. The vendor's own items came without an ID for some [other kinds of configuration](shared-configuration.md#change-them), and nobody has looked at these. A DNS security profile with only one sinkhole address, or with an entry in `lists` that has no `action`, does the same. So does a profile for threats that lacks `rules`, except in `anti-spyware`, or whose entries lack what the table above names, and a decryption profile with a setting that is null. The error names these causes. `scm` cannot show, change or delete such a profile by its ID either. No list is ever shown in part.
