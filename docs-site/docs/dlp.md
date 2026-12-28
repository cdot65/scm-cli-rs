---
title: Enterprise DLP
description: How to look at and change the data patterns, dictionaries, profiles, policies and incidents of Enterprise DLP with scm dlp.
---

# Enterprise DLP

`scm dlp` shows and changes what Enterprise DLP looks for:

- A **data pattern** says what a kind of sensitive data looks like, such as a regular expression for a badge number.
- A **dictionary** is a list of keywords.
- A **data profile** combines both into rules, and a **filtering profile** says for which traffic they count.
- An **endpoint policy** says what people may do with USB devices, printers and network shares.
- An **incident** is a match that Enterprise DLP found.

It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. Every flag is in the [command reference](commands/dlp.md).

:::note[Tried with one real tenant]

Every command below was tried there on 2026-12-28, with test items of its own. The exceptions are named where they are: the tenant has no incident, no report and no EDM dataset.

:::

## Look at them

```sh
scm dlp data-patterns list --type custom
scm dlp data-patterns get "badge number"
scm dlp dictionaries list --all --output json
```

- **`--type custom` leaves out those of Palo Alto Networks,** which can be most of the list. Without it, `list` shows them too, and stops after 100 items unless you give `--limit` or `--all`.
- What belongs to Palo Alto Networks or to a parent tenant can only be looked at. A change is refused, and `export` leaves it out and says so.
- With an ID in place of the name, `scm` reads only that item and not the whole list.

## Make a data pattern

Put the regular expressions in a file, one in each line. Each gets the weight 1.

```sh
scm dlp data-patterns create --name "badge number" --regexes-file regexes.txt \
  --proximity-keyword badge --proximity-distance 200 --dry-run
```

- The type is `custom` and the technique `regex` unless you say something else.
- The service always has the confidence levels `high` and `low`, whatever `--confidence-level` says.
- Other weights, `tags` and `metadata_criteria` need a definition in `--file`. `get --output json` shows the form.

## Make a dictionary

```sh
scm dlp dictionaries create --name projects --category Confidential \
  --region-name "United States" --keywords-file keywords.txt --dry-run
```

- `--keywords-file` is a text file with one keyword in each line. A CSV file is refused, because the service would take its first line for a heading and lose that keyword.
- One dictionary can have up to 399,000 keywords and an upload of 8 MiB. `scm` refuses more before it sends anything.
- The service takes a second dictionary with the same name. Then only an ID tells the two apart.
- `--region-name` is the name that the web interface shows. `us` and `GLOBAL` failed.
- In a definition for `--file`, `keywords` is a list of texts.

## Change one

```sh
scm dlp data-patterns update "badge number" --description "Badges of all sites"
scm dlp dictionaries update projects --keywords-file keywords.txt
```

- `update` changes only what you name. `--keywords-file` replaces all keywords. To take a field away, use `replace --file` with a definition that lacks it.
- A dictionary keeps its name: the service ignores another one, so `scm` has no flag for it. Make a new dictionary instead.
- After each change `scm` reads the item again. If something was lost or is not what you asked for, the exit code is 1, although the change was made.
- A dictionary can have a file name that the service does not show. Then `update` has to send all keywords back, and stops if it could not read all of them.
- If the service sends fewer keywords than it counts, `get` says so, and `export` stops. Do not use such an answer as a definition for `replace`: that would delete the rest. `scm` says how many keywords there are before and after a change, also with `--dry-run`.

## Delete one

`delete` asks first. `scm` cannot tell whether a data profile or something else still uses the item, so check that before.

The service archives a data pattern: `get` with its ID still shows it, with the status `deleted`. A new pattern can have the same name. It gets another name, with `_archived_` and the time in it, and stays in `list --type custom`. An archived one cannot be changed or deleted again.

## Copy them to another tenant

```sh
scm dlp dictionaries export --to-file dictionaries.yaml
scm dlp dictionaries import --file dictionaries.yaml --tenant other --dry-run
```

A pattern that finds data with a data set, a fingerprint or a classifier of one tenant is of no use in another one.

## Data profiles, document types and EDM datasets

A **data profile** combines data patterns and dictionaries into rules. Look at one that you have, and use it as the form of a new one:

```sh
scm dlp data-profiles list --type custom
scm dlp data-profiles get badges --output json
scm dlp data-profiles create --file profile.json --dry-run
scm dlp data-profiles update badges --description "Badges of all sites"
```

- **Nothing can delete a data profile,** and its name stays taken. Use `--dry-run` first. It cannot get another name either.
- The service makes a **filtering profile** with the same name for each new data profile.
- A definition needs `name` and `detection_rules`, with at least one rule.
- `scm` checks the rules that it knows. It sends a kind of rule that it does not know as it is in the file.
- `scm` does not send the `tags` and `ai_onboarding` of a file. A new profile does not get them, and a profile that you change keeps those that it has.
- `scm` changes only profiles of the type `advanced`, because a change can turn a `basic` one into an `advanced` one.
- The rules name data patterns by ID and version, which are others in another tenant. `import` does not change them, so put in the right ones before you use a file there.

A **document type** finds documents that are like a sample:

```sh
scm dlp document-types create --name blueprints --category Confidential \
  --technique document_fingerprint --sample-file plan.pdf --dry-run
```

- The files go to Palo Alto Networks, up to 8 MiB together, and nothing shows them again. For `--technique trainable_classifier`, give `--positive-file` and `--negative-file`.
- The service can take a while to learn from the files. `get` shows the status.
- A document type cannot be changed later. `delete` it and make a new one.
- The service takes a second document type with the same name. Then only an ID tells the two apart.

An **EDM dataset** has data for exact matching. A tool of Palo Alto Networks uploads it. `scm dlp edm-datasets` has only `list`, `get` and `delete`, and cannot make a dataset again. No tenant with a dataset was seen yet.

## Filtering profiles, endpoint policies, peripherals and OCR

These decide what people may send and which devices they can use. Look at `--dry-run` first.

```sh
scm dlp filtering-profiles list --type custom
scm dlp filtering-profiles update "branch uploads" --description "Uploads of all branches" --dry-run
scm dlp endpoint-policies create --file policy.yaml --dry-run
scm dlp peripherals create --name "blue stick" --type usb --vendor-id 0a1b --product-id 2c3d
scm dlp ocr list
scm dlp ocr update ngfw --enablement ENABLED --dry-run
```

- **`update` and `replace` ask first** for a filtering profile, an endpoint policy and OCR, because one change reaches many people. `--force` does not ask, and a script needs it. A peripheral does not ask.
- **`update` keeps what you do not name,** and `replace` takes away what the file leaves out, such as the rules of a filtering profile.
- **A filtering profile** can be changed, but not created or deleted, and it keeps its name. Only one of the type `custom` can be changed. The service calls the directions `c2s`, `s2c` and `both`: `scm` shows and takes `UPLOAD`, `DOWNLOAD` and `BOTH`.
- The service adds an exclusion of its own, `DLP App Exclusion`, to a filtering profile. `scm` does not call that a failure.
- **An endpoint policy** needs a file with `name`, `type`, `severity`, `enabled`, `scope` and `response`. Begin with `enabled: false`. A `scope` or a `response` with nothing in it, or with only empty lists, is refused. The names of users and groups in a scope are shown, so take care who sees the output.
- **The place in the order** is set when a policy is made: `priority: 1` puts it first and moves the others down. It cannot be changed later.
- **A peripheral** is a USB device, a printer or a network share. A printer needs `--printer-type usb` or `network`, and a network share `--server-address`. No command can change the groups that it is in. `export` and `import` copy peripherals.
- **OCR** reads the text in images. Each service has its own setting, and its name is the item, such as `ngfw`. That of `airs` can only be looked at.

This is the smallest endpoint policy that a real tenant took. Each of `usbs`, `printers` and `network_shares` needs both `any` and `none`:

```yaml
name: block all USB devices
type: endpoint_peripheral_control
severity: low
enabled: false
scope:
  users: {any: true}
  peripherals:
    usbs: {any: true, none: false}
    printers: {any: false, none: true}
    network_shares: {any: false, none: true}
response:
  action: block
```

The type `endpoint_data_in_motion` also needs `classifiers`, such as `{data_profile_id: 10000007, file_types: {any: true}}`.

## Keywords are private

The keywords of a dictionary can say what a company works on. They are only in `--output json` and in the file of `export`. `pretty` and `table` show how many there are, and no message names one. Take care who gets the file.

## Look at incidents and reports

:::caution[Not tried with a real incident]

The tenant with which `scm` was tried has no incident. Only the empty list was seen. The rest of this section comes from the documents of the vendor.

:::

```sh
scm dlp incidents list --days 30 --status New --severity critical --severity high
scm dlp incidents get <incident-id>
scm dlp incidents update <incident-id> --resolution-status under_investigation --notes "Asked the team"
scm dlp reports get <report-id>
```

- These are the incidents of Enterprise DLP. [`scm incidents`](incidents.md) has those of the other products.
- `list` shows the last 7 days. `--days` takes 1, 7, 30 or 90, and `--start` with `--end` any other window.
- `--status`, `--severity`, `--channel` and `--data-profile-id` can be repeated. An incident has to pass each kind.
- If the limit ends the list, a message has the `--cursor` that goes on with it. That one decides the window and the filters, so no other flag for them goes with it.
- Severities are numbers in the output, from 5 for critical to 1 for informational. Times are shown as the service sends them.
- `update` changes one incident. The service does not return the resolution status and the ID and display name of an assignee under these names, so `scm` says that it cannot check them.
- The ID of a report is the `report_id` of an incident. There is no list of reports. With `--output json`, `reports get` also has the patterns with their counts, if the service sends them.

### What was matched

`list` and `get` never show it. Where a field could have it, they show `[hidden]`.

```sh
scm dlp incidents content <incident-id>
scm dlp incidents content <incident-id> --to-file content.json
scm dlp reports content <report-id> --show-content
```

Without a flag, `content` says only whether there is any. `--to-file` writes it to a new file that only you can read. It can have card numbers and other private data in it, also if the service masks the match itself.

An incident names people, devices and files too. Take care who gets the output.

## If it does not work

- **HTTP 403** can mean that Enterprise DLP is not licensed for the tenant, or not allowed for the service account.
- **HTTP 400 for an endpoint policy** often means that `any` or `none` is missing in its scope.
- **HTTP 400 or 415 for a dictionary** can mean that `--region-name` is not a name that the service knows.
- **"nobody knows whether the list is complete"** means that the service did not say how many items there are. A command with the ID of one item still works.
