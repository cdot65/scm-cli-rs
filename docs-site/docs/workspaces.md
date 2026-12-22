---
title: AIRS workspaces
description: How to list, create and change Prisma AIRS workspaces with scm airs workspaces.
---

# AIRS workspaces

`scm airs workspaces` manages the workspaces of Prisma AIRS. It is the only area of `airs` that works yet. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

```sh
scm airs workspaces list
scm airs workspaces get web
scm airs workspaces update web --description "The web shop"
scm airs workspaces export --to-file workspaces.yaml
```

A workspace is named by its name or its UUID. The commands are `list`, `get`, `create`, `update`, `replace`, `export` and `import`. Each one that changes something has `--dry-run`.

## Create one

:::warning[A workspace cannot be deleted]

The service has no way to delete a workspace, so one made by mistake stays. Try `create` with `--dry-run` first.

:::

A workspace belongs to an IAM scope, which has to exist first. Creating the workspace does not bind it to that scope, and until you do that, the roles on the scope do not cover it:

```sh
scm iam scopes create --name billing --description "Billing workloads"
scm airs workspaces create --name web --scope-name billing
scm iam scopes bind billing --workspace-id <uuid>
```

The UUID is in the output of `create`. The status can be `pending` at first; `get` shows how it goes on. [Identity and access](iam.md#give-access-to-a-workspace) says how to give somebody a role on the scope.

## Change one

- `update` changes the name or the description and keeps the other. The scope can never change.
- `replace` takes the whole definition from a file. If the file leaves the description out, or has null for it, the workspace has none afterwards. That is also the way to remove a description.
- If two people change a workspace at the same time, the last change wins.

A name has at most 128 characters, a description 500, and the name of a scope 64.
