---
title: Runtime security
description: How to manage custom topics and customer apps of Prisma AIRS, look at deployment profiles and create exception patterns.
---

# Runtime security

`scm airs runtime` manages the runtime security of Prisma AIRS. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

Only custom topics, customer apps, deployment profiles and exception patterns work yet. Security profiles, putting a topic in a profile, API keys, applications, sessions and scans are planned: until then, any other command of `scm airs runtime` is unknown.

## Custom topics

A custom topic describes something that people may write about, with a few example prompts. Security profiles refer to topics.

```sh
scm airs runtime topics list
scm airs runtime topics get <name>
scm airs runtime topics create --name Beekeeping --description "Keeping bees at home" \
  --example "Which hive is best for a small garden?" --example "When do bees swarm?" --dry-run
scm airs runtime topics update Beekeeping --active false --dry-run
scm airs runtime topics export --to-file topics.yaml
scm airs runtime topics import --file topics.yaml --dry-run
scm airs runtime topics delete Beekeeping
```

:::note[A change does not reach the profiles]

Each change makes a new revision of the topic. A profile stays on the revision that it has.

:::

- `list`, `get` and `export` show only the latest revision of each topic. If two topics have the same name, use the ID.
- `--example` can be repeated. With `update`, the examples that you give take the place of all that the topic has.
- `create` always asks for a new topic. To change one that exists, use `update`, or `import` with a file. `import` changes the topic of that name, or creates it if there is none.
- `update` and `import` read the topic first and send all of it, so what you leave out stays. If somebody else changes it at the same moment, the last change wins.
- The service may refuse to delete a topic that a profile still uses, also in an old revision of the profile. The error then has HTTP 409. What becomes of the older revisions of a deleted topic has not been tried yet, so look with `get` afterwards.
- The topics are those of the workspace that the service calls `workspace_default`. There is no `--workspace` here yet.

`scm` refuses a topic that is over one of these limits before it sends anything. They count bytes, and a letter such as `é` has two:

| What | Limit |
|---|---|
| Name | 100 bytes |
| Description | 250 bytes |
| Examples | 2 to 5, each of 250 bytes |
| All of these together | 1000 bytes |

An example must not be blank. If a topic is over a limit already, `scm` leaves that alone as long as you change only something else, such as `--active`. A new name, description or examples must bring all of them together to 1000 bytes or less.

## Customer apps

```sh
scm airs runtime customer-apps list
scm airs runtime customer-apps get <name>
scm airs runtime customer-apps update <name> --environment <text> --dry-run
scm airs runtime customer-apps delete <name> --dry-run
```

- No call that creates one is known, so there is no `create`, and no `export` or `import`.
- `update` changes `--name`, `--cloud-provider`, `--environment`, `--model-name` and `--ai-agent-framework`. It sends the rest of the app as it is, because nobody knows whether the service would clear what is left out. For the same reason there is no `replace`.
- **Who makes the change:** the service wants an email address. `scm` sends the client ID of the tenant, or what you give with `--updated-by`. Whether the service accepts a client ID has not been tried yet. `--dry-run` shows what would be sent.
- The service deletes an app by its name. If two apps have the same name, `scm` deletes neither, also if you give an ID.
- `get` shows the API keys that use an app. What happens to them when the app is deleted is not known, so the question says how many there are. The auth code of each is `[redacted]` in all output.
- These commands act on the customer apps of the workspace that the service calls `workspace_default`. There is no `--workspace` here yet.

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
