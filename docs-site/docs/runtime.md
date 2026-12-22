---
title: Runtime security
description: How to look at Prisma AIRS deployment profiles and create exception patterns.
---

# Runtime security

`scm airs runtime` manages the runtime security of Prisma AIRS. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

Only deployment profiles and exception patterns work yet. Security profiles, topics, API keys, customer apps, applications, sessions and scans are planned: until then, any other command of `scm airs runtime` is unknown.

## Deployment profiles

```sh
scm airs runtime deployment-profiles list
scm airs runtime deployment-profiles list --unactivated
scm airs runtime deployment-profiles get <name>
```

- They can only be shown, not changed. They belong to the tenant, not to a workspace.
- A deployment profile has no ID. If two have the same name, `get` fails and says so. `list --name <name>` shows both.
- The auth code activates a licence, so it is `[redacted]` in all output.
- `--unactivated` asks the service for those that are not activated, and activated ones that no app and no API key uses. Whether the list then has only those, or has them as well as the others, has not been tried yet.
- The service sends all of them in one answer, without a count, so `scm` cannot tell if one is missing. A list without `--unactivated` may leave out some that are not activated. That would also hide them from `get`.

## Exception patterns

```sh
scm airs runtime exception-patterns create --label "Test card" --pattern "made-up card text" --match-type exact --dry-run
```

:::warning[scm cannot show or delete a pattern afterwards]

No call for that is known, so there is only `create`. Try it with `--dry-run` first, and keep the output of the command that creates the pattern: it has the ID. If the service sends no ID, the command fails, and says that the pattern may be there all the same.

:::

- `--label`, `--pattern` and `--match-type` are required. `exact` is the only match type that is known, but `scm` sends any other too.
- `--description` says what it is for, and `--performed-by` who creates it.
- `--file <path>` takes the whole definition instead, with the fields `label`, `pattern`, `match_type`, `description` and `performed_by`. Use it if other users of the machine must not see the pattern, because they can see arguments.
- The pattern is created in the workspace that the service calls `workspace_default`. There is no `--workspace` here yet.
