---
title: Security rules
description: How to look at security, decryption, application override and authentication rules, change them and move them, in scm firewalls and scm sase, and QoS, NAT and PBF rules.
---

# Security rules

`security rules` has the rules that decide what traffic may pass. They are part of the [shared configuration](shared-configuration.md) of firewalls and Prisma Access, so `scm firewalls security rules` and `scm sase security rules` are the same commands. The profiles that a rule uses are on the page about [security profiles](security.md), and the [command reference](commands/shared-security.md) has every flag. [Decryption, application override and authentication rules](#other-kinds-of-rules) work the same way, and the end of this page says what is different.

:::warning[Hardly tried on firewalls]

**On 2026-12-26, changing security rules worked with one real tenant,** in the rulebase `pre` of a snippet that no folder had: `create`, `update`, `move` with `--before` and `--bottom`, `delete`, `export` and `import`. In a folder with a firewall, `create`, `delete`, `update` and `move` with `--before` worked too, only for rules between documentation addresses. All pushes were delivered. For rules that the firewall had, its answer showed a new address and a new order after the next push, and not before. A rule changed with `--disabled true` was then [no longer in the answer](firewall-operations.md#ask-live-firewalls). For security rules, nobody has tried `replace`, `move` with `--top` or `--after`, `move` with `--bottom` in a folder, or the rulebase `post`.

On the same day, every command of the other kinds of rules on this page worked in such a snippet, though not with every flag: application override rules in `post`, PBF rules, which have no rulebase, and the others in `pre`. Those that have `move` were moved only with `--top` and `--after`.

Nobody has tried a rule that matches traffic, a move past the places of snippets, or the other kinds of rules in a folder, but for [one NAT rule](#zones-of-a-nat-rule), which was made and deleted, but not changed. Look with `--dry-run` first, and at the result in the web interface before you [push](shared-configuration.md#push-the-changes).

:::

Everything here lives in a folder, snippet or device, so the page on shared configuration holds for it too: how to [look](shared-configuration.md#look-at-addresses-and-tags), [change](shared-configuration.md#change-them), [save in a file](shared-configuration.md#save-them-in-a-file) and [import into another folder](shared-configuration.md#import-into-another-folder).

## Say which rulebase

A folder has two lists of rules. Those in the rulebase `pre` come before the rules of the folders below it, and those in `post` after them. **Every command needs `--rulebase pre` or `--rulebase post`,** also with an ID.

```sh
scm firewalls security rules list --folder Texas --rulebase pre
scm firewalls security rules get allow-web --folder Texas --rulebase pre
```

- **`scm` never looks in the other one.** If you give an ID, `scm` also looks for it in the list of the rulebase that you named, because the service finds a rule by its ID in either. If it is not there, nothing happens and the error says so. A rule that names no folder, snippet or device is in no list that `scm` could look in: `get` shows it and says that its rulebase was not checked, and no command changes it.
- **Every message, question and dry run names the rulebase,** but not for a rule that is in a snippet.
- **The list has the order of the service,** and shows a `move` at once. One real firewall [listed](firewall-operations.md#ask-live-firewalls) three security rules in the same order, and in the new order after a `move --before` and a push. Whether a firewall also uses the rules in that order was not tried with traffic.

### In a snippet

**In a snippet, `--rulebase` only decides where a new rule goes.** On one real tenant, the service gave the rules of both rulebases there in one list, whatever it was asked for, and nothing in a rule said in which one it is. So `scm` cannot know it either:

- **`list --snippet` shows the rules of both,** and says so.
- **Every other command finds a rule of either,** by its name and by its ID. It says so before it asks or changes anything, and no message names the rulebase of the rule. Look in the web interface if it matters.
- **`move --before` and `--after`** say that `scm` cannot see whether both rules are in one rulebase. Nobody knows what the service does if they are not.
- **An export has no field `rulebase`,** and a message says so. That of a whole snippet has the rules of both rulebases. `import` puts a new rule into the rulebase that `--rulebase` names. To import into another container, first sort the rules of `pre` and `post` into two files yourself.

A name can be there only once in both rulebases of a snippet together. In a folder, the service keeps the two lists apart. For a device, nobody has tried it.

## Entries that are no rules

On one real tenant, each list of the rulebase `pre` of the two folders that were looked at began with entries that have an ID, a name and a folder, but no settings. All had the name of a snippet, so they are probably the places of attached snippets in the order of the rules. This holds for every kind of rule on this page. The list of a new snippet had none. Nobody knows what the service does if one is changed or deleted, and it could affect everything that the snippet brings.

- **`list` and `get` show them,** and a message says how many there are.
- **`scm` changes, deletes and moves none of them,** also with an ID or `--force`, and moves no rule to the place before or after one. But `move --top` and `move --bottom` can move a rule of yours past them, and nobody knows what the service does then.
- **`export` of a folder, snippet or device leaves them out** and says how many. `export` of one alone is an error. A file that has one, such as an older export, is refused by `import` and [`workflows deploy`](deploy.md) before anything changes: take the entry out of the file. If a rule has the same name as one, the file needs the ID of the rule.

A rule with only one setting, such as an `action`, is an ordinary rule.

## Create and change a rule

```sh
scm firewalls security rules create --name allow-web --action allow --from trust --to untrust --source any --source-user any --destination any --application ssl --application web-browsing --service application-default --category any --folder Texas --rulebase pre --dry-run
scm firewalls security rules update allow-web --disabled true --folder Texas --rulebase pre
```

- **The vendor's documents ask for all the flags of that `create`.** `scm` insists only on the name, and leaves the rest to the service.
- **The service chooses the place of a new rule.** In a snippet, a second one came after the first, for every kind on this page. In a folder, a new security rule and a new NAT rule came last, after the places of snippets. For the other kinds, nobody has looked in a folder. Look with `list`, and [move it](#move-a-rule).
- **The service can add settings.** On that tenant, a new rule got `log_setting: Cortex Data Lake`, `log_end: true` and `policy_type: Security`, so `get` shows more than you gave.
- **A flag for a list gives the whole list,** once for each value and without a comma. Only `--source-user` takes a comma, because the name of a user in a directory has some: `cn=staff,dc=shop,dc=example`. No flag empties a list: use `replace` or `import`.
- **`scm` does not check whether something that a rule names exists,** such as an address or a profile group.

**An internet rule** has other fields and `policy_type: Internet`. It comes from a file, for `create`, `replace` or `import`:

```yaml
name: surf
policy_type: Internet
action: allow
from: [trust]
source: [any]
block_url_category: [games]
allow_url_category:
  - name: news
    credential_enforcement: enabled
```

`enabled_devices` and `tenant_restrictions` of an ordinary rule come only from a file too. `get` and `--dry-run` show all these fields if the rule has them.

## Move a rule

The order of the rules decides which one a firewall uses. `move` takes exactly one of these flags:

```sh
scm firewalls security rules move allow-web --top --folder Texas --rulebase pre --dry-run
scm firewalls security rules move allow-web --bottom --folder Texas --rulebase pre
scm firewalls security rules move allow-web --before deny-all --folder Texas --rulebase pre
scm firewalls security rules move allow-web --after allow-dns --folder Texas --rulebase pre
```

- **The other rule** can be given by its name or ID. It has to be in the same container and rulebase, so an inherited one is an error. In a snippet, `scm` [cannot see the rulebase](#in-a-snippet). `scm` finds it before it moves anything, also with `--dry-run`.
- **It asks no question,** because another `move` can undo it. It says what it is about to do, and sends one request that it never repeats.
- **A rule stays in its rulebase.** To have it in the other one, create it there and delete the old one.

## Files

```sh
scm firewalls security rules export --folder Texas --rulebase pre --to-file texas-pre.yaml
scm firewalls security rules import --file texas-pre.yaml --folder Ohio --retarget --rulebase pre --dry-run
```

- **Each rule in an export says its rulebase,** in the field `rulebase`, unless it is [in a snippet](#in-a-snippet). A file with another one than `--rulebase` is an error, also with `--retarget`, and nothing is imported.
- **`import` moves no rule.** It creates what is missing and updates what differs. The order in the file has no effect, and a message says so. To get that order, use `move`.
- **An export is not the whole policy.** The rules that the folder inherits, and those of the other rulebase, apply as well.

A rule without an ID makes the whole list an error, because `scm` cannot read one. The vendor's own items came without an ID for [other kinds of configuration](shared-configuration.md#change-them). Nobody knows whether the vendor's default rules are in the list.

## Other kinds of rules

All that this page says about the rulebase, `move` and files holds for these too:

| Resource | What it has | Needed for a new one |
|---|---|---|
| `security decryption-rules` | What traffic is decrypted | `--action decrypt` or `no-decrypt`, `--from`, `--to`, `--source`, `--source-user`, `--destination`, `--service` and `--category`, say the vendor's documents |
| `security app-override-rules` | What application some traffic is taken for | `--application`, `--port` and `--protocol tcp` or `udp`. `scm` cannot send a rule without them |
| `security auth-rules` | Who has to sign in for some traffic | `--from`, `--to`, `--source`, `--destination` and `--service`, say the vendor's documents |

```sh
scm firewalls security decryption-rules create --name no-bank --action no-decrypt --from trust --to untrust --source any --source-user any --destination any --service any --category financial-services --folder Texas --rulebase pre --dry-run
scm firewalls security app-override-rules create --name shop --application shop-app --port 8000-8080 --protocol tcp --from trust --to dmz --folder Texas --rulebase pre --dry-run
scm firewalls security auth-rules create --name staff --authentication-enforcement sign-in --from trust --to dmz --source any --destination any --service any --folder Texas --rulebase pre --dry-run
scm firewalls security decryption-rules move no-bank --top --folder Texas --rulebase pre --dry-run
```

`enabled_devices` of all three comes only from a file. The vendor's documents say that it can only be set while the rule is disabled, and not in the folder of Prisma Access. An application override rule that the service has without an application, a port or a protocol is shown, but no command changes its fields before it has all three. `export` writes it too, and says that `import` cannot make a new rule from that file.

### The type of a decryption rule

No flag sets the `type`. It comes from a file:

```yaml
name: web
action: decrypt
from: [trust]
to: [untrust]
source: [any]
source_user: [any]
destination: [any]
service: [any]
category: [any]
type:
  ssl_forward_proxy: {}
```

:::warning[Inbound inspection]

**`scm` cannot read a decryption rule for inbound inspection yet,** if the service sends it as the vendor's documents say. Then `list`, `export` and `import` of its folder and rulebase are an error, and so is every command with an ID. The error names this cause. No list is ever shown without that rule.

- **Look at such rules, and change them, in the web interface.**
- **Another rule** can still be shown, changed, moved and deleted by its name and folder.
- **A file with `ssl_inbound_inspection` as an object is refused,** because `scm` cannot send it. `scm` takes only one text there, and nobody knows whether the service does.

:::

### The time of an authentication rule

`--auth-timeout` is the field `timeout`, from 1 to 1440. The vendor's documents say that these are seconds, and prisma-airs-cli said minutes. Nobody has checked, so look in the web interface what the service made of it.

## QoS, NAT and PBF rules

| Resource | What it decides | Where | Rulebase | `move` |
|---|---|---|---|---|
| `network qos-rules` | Which class the traffic gets, whose bandwidth is in a [QoS profile](network.md#qos-profiles) | `scm firewalls`, `scm sase` | Yes, but a new rule only in `pre` | Yes |
| `network nat-rules` | Which addresses and ports are translated | `scm firewalls` | Yes | No |
| `network pbf-rules` | Which traffic goes past the routing table, and where to | `scm firewalls` | None | No |

They have the same everyday commands as security rules, and what this page says of those holds for them too, but for these differences. The reference has their flags: [QoS rules](commands/shared-network.md), [NAT and PBF rules](commands/firewalls.md#scm-firewalls-network).

:::warning[Look before you change them]

**With a real tenant, only disabled rules in a snippet that no folder had were changed,** and one NAT rule in a folder [was delivered to a firewall](#zones-of-a-nat-rule). NAT rules had a translation only with `dynamic_ip_and_port` and an address, and PBF rules only with `discard`. A change of a NAT or PBF rule can cut off or misdirect traffic once it is pushed. Only `delete` asks, so look with `--dry-run` first.

:::

```sh
scm firewalls network qos-rules create --name voice --class 1 --folder Texas --rulebase pre
scm firewalls network qos-rules move voice --top --folder Texas --rulebase pre
scm firewalls network nat-rules create --file nat.yaml --folder Texas --rulebase pre --dry-run
scm firewalls network nat-rules update out --disabled true --folder Texas --rulebase pre
scm firewalls network pbf-rules create --file pbf.yaml --folder Texas --dry-run
```

- **`scm` cannot create a QoS rule in the rulebase `post` yet.** The service would put it into `pre`, so `create --rulebase post` is an error. An `import` into `post` changes the rules that are there, but if the file has a new one, it changes nothing at all. Create such a rule in the web interface.
- **The order of NAT and PBF rules can only be changed in the web interface.** There is no call for it. `import` moves no rule here either, and says so.
- **`dscp_tos` of a QoS rule comes only from a file.** Each code point has one type: `ef`, `af`, `cs`, `tos` or `custom`.
- **`enabled_devices`** of all three comes only from a file too. By the vendor's documents it can only be set while the rule is disabled, and for QoS and PBF rules not in the folder `Prisma Access`, for NAT rules only in that one and a few like it. `scm` leaves that to the service.

### Zones of a NAT rule

Name a zone in `from` and in `to`, and one that has a kind, such as a zone with layer 3 interfaces. On 2026-12-26, this came of an enabled rule, for addresses without traffic, in a folder with one real firewall:

- **`any` in both was refused** with HTTP 400, although the vendor's documents have that as an example. Whether one `any` works is not known.
- **A zone with nothing but a name was not enough.** The service took the rule and committed it, but the delivery failed: the firewall said that a zone "of type unknown" does not fit in a NAT rule. `commit` names the [job](shared-configuration.md#push-the-changes) that shows such a reason.
- **What was committed stays,** also if its delivery failed. After the rule and the zone were deleted, a second push was delivered. Nobody has tried to correct the rule instead.
- **With two layer 3 zones, each with an interface, the push was delivered.** So was the push after the rule was deleted. `firewalls operations device rules` [did not show the rule](firewall-operations.md#ask-live-firewalls), and nobody looked at the firewall itself. To see whether a NAT rule is there, look in the web interface of the firewall.

### Translations of a NAT rule

They come from a file, for `create`, `replace` or `import`. A rule for traffic to the internet, which gets the address of an interface:

```yaml
name: out
from: [trust]
to: [untrust]
source: [any]
destination: [any]
service: any
source_translation:
  dynamic_ip_and_port:
    interface_address:
      interface: ethernet1/1
```

`source_translation` has one of these three:

```yaml
source_translation:
  dynamic_ip_and_port:
    translated_address: [192.0.2.10]
# or
source_translation:
  dynamic_ip:
    translated_address: [192.0.2.0/28]
# or
source_translation:
  static_ip:
    translated_address: 192.0.2.20
    bi_directional: "yes"
```

`interface_address` can also have `ip` or `floating_ip`. For the destination there is one of these two:

```yaml
destination_translation:
  translated_address: web-01
  translated_port: 8443
  dns_rewrite:
    direction: reverse
# or
dynamic_destination_translation:
  translated_address: web.example.com
  translated_port: 8443
  distribution: round-robin
```

- **One kind takes the place of the other.** Give only the new one in the file for `import`. A message says what goes, also with `--dry-run`: `` `source_translation.static_ip` takes the place of `source_translation.dynamic_ip` ``. Two at once are an error, and so is one that `scm` does not know.
- **`scm` cannot set the fallback of `dynamic_ip` yet,** because the vendor's documents and the SDK have different names for it. If a rule has one, `scm` shows it, and `update` and an `import` that leaves it out keep it. `scm` does not change it or make a new rule with it. Use the web interface. The same holds for `type` in `dynamic_ip_and_port`. **Three things remove it:** null in a file, a file for `replace` without it, and another kind of translation. `scm` cannot put it back then. A message says so, also with `--dry-run`.
- **One rule that the SDK cannot read makes the whole list an error,** such as one with a translation without its `translated_address`. The error names the known causes.

### Where a PBF rule sends traffic

`from` and `action` come from a file as well:

```yaml
name: backup
from:
  zone: [trust]
source: [any]
destination: [any]
application: [any]
service: [any]
action:
  forward:
    egress_interface: ethernet1/2
    nexthop:
      ip_address: 192.0.2.1
```

`from` has `zone` or `interface`, `action` has `forward`, `discard: {}` or `no_pbf: {}`, and `nexthop` has `ip_address` or `fqdn`. Here too one takes the place of the other, and a message says so. `forward` can also have `monitor`, and the rule `enforce_symmetric_return`. `scm` does not set `destination_application`, which the vendor's documents do not have. If a rule has it, `update` and an `import` that leaves it out keep it. Null in a file, or a file for `replace` without it, removes it, and `scm` cannot put it back. A message says so, also with `--dry-run`.
