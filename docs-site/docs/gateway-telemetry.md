---
title: AI Gateway telemetry
description: How to see what the AI Gateway of Prisma AIRS counted in a workspace, such as costs, requests, latency, tokens, errors, use of the cache and feedback.
---

# AI Gateway telemetry

`scm airs gateway telemetry` shows what the AI Gateway counted in one [workspace](workspaces.md) and one window of time. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

```sh
scm airs gateway telemetry cost get --workspace web
scm airs gateway telemetry latency get --workspace web --days 30 --output table
```

`--workspace` is required. It takes a [name, a UUID or a slug](command-grammar.md#workspaces). The gateway wants the slug and lists only active workspaces, so an archived one has no telemetry here.

Whether a service account needs a permission of its own for telemetry is not known. After HTTP 403, check first that it may use this workspace in the AI Gateway: `scm airs gateway workspaces list` has to show it.

[`groups list`](#groups) shows numbers for each model, user or status code, and [`logs list`](#log-records) the single requests.

## Metrics

Each metric has only `get`.

| Metric | What it shows | [Filters](#filters) |
|---|---|---|
| `cost` | Cost in cents | yes |
| `requests` | Requests, also apart for LLM, MCP and A2A where the service counts them | yes |
| `latency` | Average latency and the percentiles p50, p90 and p99, in milliseconds | yes |
| `tokens` | Tokens, also apart for requests and responses | yes |
| `errors` | Errors | no |
| `error-trends` | Share of errors, in percent | no |
| `error-category-trends` | Errors by status code | no |
| `grouped-errors` | Errors by time and status code | no |
| `rescued-retries` | Requests that a retry or a fallback rescued | no |
| `users` | Users | no |
| `user-trends` | Requests of each user, on average | no |
| `cache-summary` | Hits of the cache, its latency in milliseconds and the speedup | no |
| `cache-hit-trend` | Hits of the cache over time, and the savings up to each time, in cents | no |
| `feedback-trend` | Amount of feedback | no |
| `feedback-weighted` | Average weighted feedback | no |
| `feedback-score-distribution` | Feedback by score | no |
| `feedback-models` | Feedback by model | no |
| `filter-boundaries` | [Values that occur](#values-for-the-filters), to use in filters | no |

## Read the numbers

- **Costs and savings are in cents,** not in dollars, and latencies in milliseconds. The headings say so. JSON has the same numbers under the names of the service.
- **No data is not zero.** It is null in JSON and `-` in `pretty` and `table`. For example, a window without requests has no average latency.
- **A quota can be exceeded.** The numbers may then be too low. A message on standard error says so with every `--output`. `--quiet` leaves the message out, so a script with `--quiet` should read `isQuotaExceeded` under `data` in JSON.
- **Errors are not the same as failed requests.** The service can also count requests with a status of 2xx.
- **A few units are not documented:** those of the hit rate, the speedup of the cache and the weighted feedback. `scm` shows the numbers as they come. For the hit rate, only the similar API of the product behind the gateway says percent. It is not simply the share of all requests that hit the cache.
- **Some cells are lists in JSON.** In `pretty` and `table`, the points of `grouped-errors` and `rescued-retries` have the list as the service sends it. In `grouped-errors` that is each status code with its number of errors. What the lists of `rescued-retries` contain is not documented, so use the totals above them.

`pretty` and `table` show the totals first, then the points. `--output json` is the whole answer of the service, also with fields that `scm` does not know.

## The window

Without a flag, the window is the last 7 days.

```sh
scm airs gateway telemetry requests get --workspace web --days 1
scm airs gateway telemetry requests get --workspace web --start 2026-03-01T00:00:00Z --end 2026-03-08T00:00:00Z
```

- `--days` counts back from `--end`, or from now without it. It takes a whole number from 1.
- `--start` alone means from then until now. It does not go together with `--days`.
- A time needs an offset from UTC, and `scm` sends all times in UTC.
- **The service has only the last 365 days.** It would leave out what is older without saying so, or show zero. So `scm` refuses a window that starts earlier, with exit code 2.

## Filters

`cost`, `requests`, `latency` and `tokens` can count only some requests:

```sh
scm airs gateway telemetry cost get --workspace web --model lighthouse__pilot-large --status-code 200 --status-code 446
scm airs gateway telemetry tokens get --workspace web --metadata berth=7 --min-cost 0.25
```

- `--model` is the provider and the model with two underscores between them.
- `--api-key-id` is the UUID of an API key of the gateway. Never type the key itself.
- `--metadata` is `KEY=VALUE`. Everything after the first `=` is the value.
- `--min-cost` and `--max-cost` are in cents and can have decimals. `--min-tokens` and `--max-tokens` are whole numbers.
- Repeat `--model`, `--status-code`, `--api-key-id` and `--metadata` for more than one. A metadata key can be there only once.

No other metric takes a filter, so there these flags are an error. [Groups](#groups) take all of them.

## Values for the filters

`filter-boundaries` shows which models, status codes, environments and metadata keys occur in the window, and the lowest and highest cost and number of tokens.

```sh
scm airs gateway telemetry filter-boundaries get --workspace web
```

Its answer also has lists of API keys and virtual keys. No document says whether they contain IDs or the keys themselves, so `scm` hides them with every `--output` and says so. The same goes for any field that it does not know.

## Groups

`groups list` counts the requests of a window for each value of one dimension.

```sh
scm airs gateway telemetry groups list --workspace web --by model --column cost --column total-tokens
scm airs gateway telemetry groups list --workspace web --by user --show-user --days 30
```

- **`--by`** is `ai-service`, `model`, `api-key`, `provider`, `status-code` or `user`.
- **`--column`** asks for `cost`, `avg-latency`, `avg-tokens`, `total-tokens`, `success-rate` or `last-seen`. Repeat it for more. Without it, the service chooses. `--by user` always has only the number of requests and the cost, so `--column` is an error there.
- All [filters](#filters) work with every dimension, and [the window](#the-window) is the same as for a metric.
- Costs are in cents and latencies in milliseconds. The unit of the success rate is not documented, but a real tenant sent values from 0 to 100, as percent would.
- **Some groups may be missing.** The service sends all groups in one answer, with a total. `scm` takes that for the number of groups, although the vendor does not document it. If it sent fewer, a message on standard error has both numbers, and the exit code is still 0. No command can show the others, so there is no `--limit` either. Do not use `--quiet` in a script that needs all groups. A shorter window or a filter may help.
- **`--by user` hides the user** unless you add `--show-user`, because it may be private.
- **`--by api-key` shows only IDs.** Anything there that is no UUID may be the key itself and is hidden.

The vendor does not document which field has the name of a group, except for users. `scm` knows the names that a real tenant sent. If it does not find one, a message says so. `--output json` then has all fields, but for API keys and users those that `scm` does not know are hidden. In the other groups, `scm` hides a user and what may be a key, and says so.

## Log records

`logs list` shows a record of each request.

```sh
scm airs gateway telemetry logs list --workspace web --days 1 --status-code 446
scm airs gateway telemetry logs list --workspace web --trace-id tide-41 --output json
```

- `--trace-id` and `--status-code` are its only filters, and each takes one value.
- `--limit` is the number of records in all, 100 unless given. `--all` shows every record in the window.
- There is no `get` for one record.
- **The list can change while `scm` reads it.** All pages have the same window, but a request that was still running can get its record late. If the numbers do not add up, the command fails and shows nothing. Try again, or use an `--end` a few minutes ago.
- **Private data is hidden.** `--show-user` shows who sent a request. Metadata values, the address of the request and feedback are always hidden, and so is any text in a field that `scm` does not know. A message says what was hidden.
- An exceeded quota can mean that records are missing. It is a message on standard error, which `--quiet` leaves out.

`pretty` and `table` show the time, the provider, the model, the status code, the tokens, the cost in cents and the trace ID. `--output json` has all fields.

As for metrics, `scm` refuses a window that starts more than 365 days ago. For groups and log records, nobody has looked yet whether the service really has nothing older.
