---
title: Identity and access
description: How to manage roles, service accounts, access policies and scopes with scm iam.
---

# Identity and access

`scm iam` manages who may do what in a tenant. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/iam.md) has every flag.

| Resource | What it is | Commands besides `list` and `get` |
|---|---|---|
| `roles` | Built-in roles | |
| `custom-roles` | Roles of your own | `create`, `update`, `replace`, `delete`, `export`, `import` |
| `permissions`, `permission-sets` | What a custom role can contain | |
| `service-accounts` | Accounts for programs | `create`, `update`, `delete`, `reset`, `export`, `import` |
| `access-policies` | Each gives one principal one role on one resource | `create`, `delete` |
| `scopes` | Parts of a tenant that a role can be limited to | `create`, `update`, `replace`, `delete`, `assign`, `bind`, `unbind`, `export`, `import` |
| `users` | Accounts for single sign-on | Only `create` and `verify`, which [may not work](#users) |
| `user-info` | Whom the credentials in use belong to | Only `get` |

Every command that changes something has `--dry-run`. `delete`, `unbind` and `reset` ask first, unless you give `--force`.

## Give access to a workspace

A scope says which workspaces a role is for. For a new workspace, [one command](workspaces.md#set-one-up-in-one-go) does everything. For one that is there, create the scope, bind the workspace, and assign a role:

```sh
scm iam scopes create --name billing --description "Billing workloads"
scm iam scopes bind billing --workspace-id 00000000-0000-4000-8000-000000000001
scm iam roles list
scm iam scopes assign billing --principal alice@example.com --role <role>
```

- The name of a scope or a custom role has only letters, digits, `_`, `.` and `-`, and does not start with `.` or `-`. It cannot change later.
- `--workspace-id` is the UUID of the workspace, not its name or slug. [`scm airs workspaces list`](workspaces.md) shows it. For something that is not a workspace, use `--resource-type` with `--resource-id`.
- The principal is the email address of a user or the client ID of a service account.
- The role is the name of a built-in role, or `<name>:<TSG ID>` for a custom role.
- `assign` creates an access policy. To see who has access or take it away, use `access-policies`:

```sh
scm iam access-policies list --principal alice@example.com
scm iam access-policies delete <id>
scm iam scopes unbind billing --workspace-id 00000000-0000-4000-8000-000000000001
```

`unbind` is an error if the scope has no such binding. Upper and lower case do not matter in a UUID. If a scope has the same workspace in both, `unbind` refuses and tells you to use `replace`.

To give a role on a whole tenant, use `scm iam access-policies create` with `--resource prn:<TSG ID>::::`.

## Service accounts

IAM makes the client secret of a service account and shows it only once, so `create` and `reset` need a new file for it:

```sh
scm iam service-accounts create --name ci --description "Build pipeline" --secret-output ./ci.secret
scm iam service-accounts reset ci --secret-output ./ci-new.secret
```

Only you can read that file. After a `reset`, the old secret stops working. The name of an account cannot change later.

## Users

IAM lists no users, so `users` has only `create`, and `verify`, which tells whether an email address has an account:

```sh
scm iam users verify --email alice@example.com
scm iam users create --email alice@example.com --firstname Alice --lastname Example --dry-run
```

:::warning[These two may not work]

The published API has single sign-on users, but the service has answered 404 (`page not found`) when it was asked about an address without an account. The SDK that `scm` uses [notes this](https://git.cdot.io/cdot.io/scm-sdk-rs/src/branch/main/docs/IAM.md). So HTTP 404 from `users verify` does not tell you that there is no account, and `users create` may fail in the same way.

:::

## Scopes with fields that scm does not know

`scm` can send the name, the description and the resources of a scope, and of each resource its type, ID and metadata. If IAM returns another field, a change would lose it. So `update`, `import`, `bind` and `unbind` stop and change nothing, and a file with such a field is refused. To go on without it, use `scm iam scopes replace <name> --file <path>` with a file that leaves it out.

## Filters

`permissions list` takes `--service`, `--resource` and `--action`, and `access-policies list` takes `--principal` and `--role`. The service applies them, so they work together with `--search` and `--limit`.
