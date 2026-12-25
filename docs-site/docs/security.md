---
title: Security profiles
description: How to manage URL categories and the profiles for URL access, file blocking and DNS security, in scm firewalls and scm sase.
---

# Security profiles

The area `security`, or `sec`, has the [security rules](security-rules.md), on a page of their own, and what they use to check the traffic that they let pass. It is part of the [shared configuration](shared-configuration.md) of firewalls and Prisma Access, so `scm firewalls security` and `scm sase security` are the same commands. The [command reference](commands/shared-security.md) has every flag.

:::note[What works today]

| Resource | What it is | Commands |
|---|---|---|
| [`security rules`](security-rules.md) | The rules that decide what traffic may pass | `list`, `get`, `create`, `update`, `replace`, `delete`, `move`, `export`, `import` |
| `security url-categories` | Your own URL categories | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `security url-access` | Profiles for which web sites may be opened | the same |
| `security file-blocking` | Profiles for which files may pass | the same |
| `security dns-security` | Profiles for DNS requests to malicious domains | the same |

The other kinds of rules and profiles are planned. **Nobody has tried `security` with a real tenant yet,** neither to read nor to change something, so look at the result.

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

## If a list fails

One item without an ID makes the whole list an error, because `scm` cannot read it yet. The vendor's own items came without an ID for some [other kinds of configuration](shared-configuration.md#change-them), and nobody has looked at these. A DNS security profile with only one sinkhole address, or with an entry in `lists` that has no `action`, does the same. The error names these causes. `scm` cannot show, change or delete such a DNS security profile by its ID either. No list is ever shown in part.
