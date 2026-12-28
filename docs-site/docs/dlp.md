---
title: Enterprise DLP
description: How to list, create, change, copy and delete the data patterns and dictionaries of Enterprise DLP with scm dlp.
---

# Enterprise DLP

`scm dlp` shows and changes what Enterprise DLP looks for:

- A **data pattern** says what a kind of sensitive data looks like, such as a regular expression for a badge number.
- A **dictionary** is a list of keywords.

It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. Every flag is in the [command reference](commands/dlp.md). Data profiles, incidents and the other parts of Enterprise DLP are still to come.

:::note[Tried with one real tenant]

Every command below was tried there on 2026-12-28, with test items of its own.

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
- A dictionary keeps its name: the service ignores another one, so `scm` refuses it. Make a new dictionary instead.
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

## Keywords are private

The keywords of a dictionary can say what a company works on. They are only in `--output json` and in the file of `export`. `pretty` and `table` show how many there are, and no message names one. Take care who gets the file.

## If it does not work

- **HTTP 403** can mean that Enterprise DLP is not licensed for the tenant, or not allowed for the service account.
- **HTTP 400 or 415 for a dictionary** can mean that `--region-name` is not a name that the service knows.
- **"nobody knows whether the list is complete"** means that the service did not say how many items there are. A command with the ID of one item still works.
