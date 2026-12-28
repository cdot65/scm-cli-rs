---
title: Alerts and reports
description: How to look at the alerts of Prisma Access, count them, and send a query of your own to Prisma Access Insights, and how to get the reports on the digital experience of users (ADEM).
---

# Alerts and reports

`scm sase insights` reads what Prisma Access Insights knows about a tenant, and [`scm sase adem`](#digital-experience) what Autonomous Digital Experience Management (ADEM) measured. They change nothing. They use the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. Every flag is in the [command reference](commands/sase.md#scm-sase-insights). An alert here is not one of the [incidents](incidents.md) of `scm incidents`: they come from another service, for all products.

:::note[Tried without data]

`insights query` and `insights alerts` with `list`, `show-stats` and `trend` worked with one real tenant, which had no alerts. `alerts get` was not tried. All reports of `adem` but `route-hops` gave an answer there, without data.

:::

| Command | What it does |
|---|---|
| `alerts list` | Shows the alerts that changed in a window |
| `alerts get` | Shows one alert, by its ID |
| `alerts show-stats` | Counts alerts by severity, state or category |
| `alerts trend` | Counts alerts for each hour or day |
| `query` | Sends a query of your own |

## Set the region first

Each request needs a region, such as `americas`. Set it once for a tenant, or give it to one command:

```sh
scm tenant update lab --region americas
scm sase insights alerts list --region europe
```

Without either, the command stops with exit code 1 before it asks anything. scm never guesses a region, and does not know which ones there are. A wrong one can look like a tenant without alerts, so the message for an empty list names it.

## Look at alerts

```sh
scm sase insights alerts list                                       # the last 30 days
scm sase insights alerts list --days 7 --severity Critical --severity High --status Raised
scm sase insights alerts list --start 2026-03-01T00:00:00Z --end 2026-03-02T00:00:00Z --all --output json
scm sase insights alerts get <id> --output json
```

- **The window** goes by the last change of an alert, not by when it was raised. `--start` and `--end` take the place of `--days`. scm sends whole seconds; whether the service counts in them is not known.
- **The filters** `--severity`, `--status`, `--category` and `--in-folder` are sent as you type them. If the service does not know a word, or wants other capital letters, the list may be empty. `--severity` and `--status` can be repeated.
- **There may be more.** The service sends at most 5000 alerts, maybe only 1000, and does not say if there are more. If some may be missing, `--all` and `--search` stop with an error instead of a list with a gap. `--limit` shows as many alerts as it asks for, with a message that there may be more. If fewer came, scm asks a second time, for 5000, and stops with the same error if some may still be missing. Use a shorter window or a filter.
- An alert names what it is about, which can be sites, addresses and people. Take care who gets the output. A text whose name looks like that of a secret is `[redacted]`, also inside a text that is whole JSON. Every other field is shown, also one that scm does not know.

## Count alerts

```sh
scm sase insights alerts show-stats                                 # by severity, the last 30 days
scm sase insights alerts show-stats --group-by category --days 7
scm sase insights alerts trend                                      # raised alerts for each hour of the last 7 days
scm sase insights alerts trend --state all --interval day --days 30
```

Both leave out alerts of the severity `Notification`, unless you give `--with-notifications`. `show-stats` goes by the last change of an alert. `trend` goes by when it was raised for the state `Raised`, and by the last change for any other state and for `all`. The columns of `trend` have the names that the service sends. If some rows may be missing, both stop with an error: use fewer days, or `--interval day` for `trend`.

## Send a query of your own

```sh
scm sase insights query --resource sites/site_count --file query.json --output json
```

```json title="query.json"
{
  "filter": {
    "rules": [{ "property": "node_type", "operator": "in", "values": [48] }]
  }
}
```

- `--resource` is the part of the path after `/insights/v3.0/resource/query/`. The [vendor's documents of Prisma Access Insights 3.0](https://pan.dev/access/api/insights/) have the resources, and the filters that each needs.
- The file is JSON or YAML, and `-` reads it from standard input. It can have `properties`, `filter`, `count` (1 to 5000) and `histogram`. Any other field is an error, because it may be a misspelled filter.
- `--output json` has the whole answer, with `header` and `data`. The other formats show the rows of `data`.
- If as many rows come as `count` allows, a message says that there may be more.
- A text whose name looks like that of a secret is `[redacted]`, also inside a text that is whole JSON. The rows can name people.

## Digital experience

`scm sase adem` has 13 reports of ADEM, each with `get`. It needs no region. The one real tenant that was asked always refused `route-hops` with HTTP 400.

```sh
scm sase adem agent-score get --endpoint-type muAgent --response-type summary          # the last day
scm sase adem application-score get --endpoint-type muAgent --response-type grouped-summary --group-by Entity.user --days 7
scm sase adem agent-properties get --endpoint-type muAgent --response-type summary --filter <filter> --output json
scm sase adem route-hops get --endpoint-type rnAgent --start 2026-03-01T00:00:00Z --end 2026-03-01T06:00:00Z
```

| Report | What it shows | It needs |
|---|---|---|
| `agent-properties` | Devices with an agent, and who uses them | `--endpoint-type`, `--response-type`, `--filter` |
| `agent-metric`, `agent-score` | Measurements and scores of agents | `--endpoint-type`, `--response-type` |
| `application-metric`, `application-score` | Measurements and scores of applications | `--endpoint-type`, `--response-type` |
| `internet-metric` | Measurements of the way through the internet | `--endpoint-type`, `--response-type` |
| `route-hops` | Hops on the way to a target, inside and outside the tunnel | `--endpoint-type` |
| `nav-traffic` | Bytes and packets that were sent and received | `--response-type` |
| `rum-metric`, `rum-score` | Measurements and scores of what real users did | `--response-type` |
| `zoom-participant` | Who took part in Zoom meetings | |
| `zoom-participant-score`, `zoom-qos` | Scores of those who took part, and the quality of the meetings | `--response-type` |

- **The window** is the last day, unless `--days`, or `--start` and `--end`, say something else. Without `--start`, `--days` counts back from `--end`. Without `--end`, the window ends now. scm sends whole seconds.
- **`--endpoint-type`** says what measured it: agents or probes, of mobile users (`muAgent`, `muProbe`) or of remote networks (`rnAgent`, `rnProbe`).
- **`--response-type`** is the form of the report: `summary`, `timeseries` or `distribution`, or one of these after `grouped-` for groups. Not every report has all six. `--help` shows which it has.
- **`--filter`, `--result-filter`, `--group-by` and `--include`** are sent as you type them. The [vendor's documents](https://pan.dev/access/api/adem/adem-data-api/) have examples. A text in a filter needs double quotes, or the service answers HTTP 400: `--filter 'Entity.user=="nobody"'`.
- **`--output json`** has the whole answer. The other formats have a row for each point in time, group or hop, and their columns have the names of the service. What `--include` adds to a time series has no row, and neither have counts for all groups together. A message says so if the answer has such counts.
- **There may be more.** Seven reports have pages: `--page-limit` with `--page`, whose first page is 0. The vendor does not say how an answer tells that there is more. A message says so if you asked for a page, or if the numbers in the answer look like it. An empty page does not mean that the window has no data.
- **People:** `agent-properties` has the name of the user, that of the computer, its public address and its place. `zoom-participant` has names, email addresses, network addresses and the subjects of meetings. Other reports can name people too, for example with `--group-by Entity.user`. Take care who gets the output. None of it is in an error or a debug trace.
- **HTTP 401 or 424** can mean that the tenant has no license for ADEM.

### A tenant below yours

`--sub-tenant <TSG ID>` shows the report of a tenant below the registered one. Only these reports have the flag, because they only read. Every other command acts on the registered tenant alone.

```sh
scm sase adem agent-score get --endpoint-type muAgent --response-type summary --sub-tenant <TSG ID>
```

A message says which tenant was asked for, and so do errors and the debug trace. scm cannot see whether that tenant is below yours, or whether the service heeded the flag: `tenantServiceGroup` in the JSON says whose report it is.
