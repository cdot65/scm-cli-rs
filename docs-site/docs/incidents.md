---
title: Incidents
description: How to look at the incidents of all products of a tenant with scm incidents, filter and sort them, and what an empty or old list can mean.
---

# Incidents

`scm incidents` shows what Strata Cloud Manager has found wrong in a tenant, in any product. It changes nothing. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. Every flag is in the [command reference](commands/incidents.md).

:::note[Tried with one real tenant]

Both commands worked there on 2026-12-27, with 59 incidents of firewalls and of posture checks. A list of more than one page was not seen.

:::

| Command | What it does |
|---|---|
| `list` | Shows the incidents, the last changed first |
| `get` | Shows one incident by its ID, with its description, its alerts and what to do |

An incident is not an [alert of Prisma Access](insights.md), which `scm sase insights alerts` shows, and not an incident of Enterprise DLP. The three come from different services.

## Set the region first

Each request needs a region, such as `americas`. Set it once for a tenant, or give it to one command:

```sh
scm tenant update lab --region americas
scm incidents list --region europe
```

Without either, the command stops with exit code 1 before it asks anything. A wrong region can look like a tenant without incidents, so the message for an empty list names it.

## Look at incidents

```sh
scm incidents list                                                  # the 100 that changed last
scm incidents list --status Raised --severity Critical --severity High
scm incidents list --product "Prisma Access" --product NGFW --all --output json
scm incidents list --sort-by updated_time --limit 20                # the 20 that changed longest ago
scm incidents get <id> --output json
```

- **The filters** `--status`, `--severity` and `--product` can each be repeated. You can type `critical` for `Critical`, and so for `High`, `Warning`, `Informational`, `Raised`, `Cleared`, `NGFW`, `Posture` and `Prisma Access`. Any other word is sent as you type it. The service answers a word that it does not know, also with other capital letters, with an empty list.
- **The order** comes from the service. `--sort-by` takes the name of a field as JSON output has it. `updated_time`, `raised_time` and `severity` worked, and an unknown field is an error (HTTP 400). It sorts from low to high, unless you add `--descending`.
- **A list is never shown as whole if it is not.** The service says how many incidents there are. If the limit ends the list, a message says that there may be more. If fewer came than the service counted, the command stops with an error.
- **Old incidents are missing.** The service looks back about 180 days, and scm cannot change that.
- **Times** are in UTC in `pretty` and `table`. JSON has them in milliseconds since 1970, as the service sends them.
- An incident names what it is about, which can be sites, addresses and people. Take care who gets the output. A text whose name looks like that of a secret is `[redacted]`, also inside a text that is whole JSON. JSON output has every other field, also one that scm does not know.
