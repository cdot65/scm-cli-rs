---
title: Security rules
description: How to look at security, decryption, application override and authentication rules, change them and move them, in scm firewalls and scm sase.
---

# Security rules

`security rules` has the rules that decide what traffic may pass. They are part of the [shared configuration](shared-configuration.md) of firewalls and Prisma Access, so `scm firewalls security rules` and `scm sase security rules` are the same commands. The profiles that a rule uses are on the page about [security profiles](security.md), and the [command reference](commands/shared-security.md) has every flag. [Decryption, application override and authentication rules](#other-kinds-of-rules) work the same way, and the end of this page says what is different.

:::warning[Not tried yet]

**Nobody has tried any of these rules with a real tenant,** neither to read nor to change something. That holds for `move` too. Look with `--dry-run` first, and at the result in the web interface before you [push](shared-configuration.md#push-the-changes).

:::

Everything here lives in a folder, snippet or device, so the page on shared configuration holds for it too: how to [look](shared-configuration.md#look-at-addresses-and-tags), [change](shared-configuration.md#change-them), [save in a file](shared-configuration.md#save-them-in-a-file) and [import into another folder](shared-configuration.md#import-into-another-folder).

## Say which rulebase

A folder has two lists of rules. Those in the rulebase `pre` come before the rules of the folders below it, and those in `post` after them. **Every command needs `--rulebase pre` or `--rulebase post`,** also with an ID.

```sh
scm firewalls security rules list --folder Texas --rulebase pre
scm firewalls security rules get allow-web --folder Texas --rulebase pre
```

- **`scm` never looks in the other one.** If you give an ID, `scm` also looks for it in the list of the rulebase that you named, because the service finds a rule by its ID in either. If it is not there, nothing happens and the error says so. A rule that names no folder, snippet or device is in no list that `scm` could look in: `get` shows it and says that its rulebase was not checked, and no command changes it.
- **Every message, question and dry run names the rulebase.**
- **The list has the order of the service.** Whether that is the order in which a firewall uses the rules was not tried.

## Create and change a rule

```sh
scm firewalls security rules create --name allow-web --action allow --from trust --to untrust --source any --source-user any --destination any --application ssl --application web-browsing --service application-default --category any --folder Texas --rulebase pre --dry-run
scm firewalls security rules update allow-web --disabled true --folder Texas --rulebase pre
```

- **The vendor's documents ask for all the flags of that `create`.** `scm` insists only on the name, and leaves the rest to the service.
- **The service chooses the place of a new rule,** and nobody has seen which. Look with `list`, and [move it](#move-a-rule).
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

- **The other rule** can be given by its name or ID. It has to be in the same container and rulebase, so an inherited one is an error. `scm` finds it before it moves anything, also with `--dry-run`.
- **It asks no question,** because another `move` can undo it. It says what it is about to do, and sends one request that it never repeats.
- **A rule stays in its rulebase.** To have it in the other one, create it there and delete the old one.

## Files

```sh
scm firewalls security rules export --folder Texas --rulebase pre --to-file texas-pre.yaml
scm firewalls security rules import --file texas-pre.yaml --folder Ohio --retarget --rulebase pre --dry-run
```

- **Each rule in an export says its rulebase,** in the field `rulebase`. A file with another one than `--rulebase` is an error, also with `--retarget`, and nothing is imported.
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
