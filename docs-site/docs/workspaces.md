---
title: AIRS workspaces
description: How to list, create and change Prisma AIRS workspaces, and see their slugs and AI Gateway settings.
---

# AIRS workspaces

`scm airs workspaces` manages the workspaces of Prisma AIRS. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

```sh
scm airs workspaces list
scm airs workspaces get web
scm airs workspaces update web --description "The web shop"
scm airs workspaces export --to-file workspaces.yaml
```

A workspace is named by its name or its UUID. The commands are `list`, `get`, `create`, `update`, `replace`, `export` and `import`. Each one that changes something has `--dry-run`.

## Set one up in one go

`scm workflows workspace-bootstrap` makes a scope and a workspace, binds them, and gives roles on the scope:

```sh
scm workflows workspace-bootstrap --workspace-name "Web shop" --scope-name web_shop \
  --assign alice@example.com:<role> --dry-run
```

Leave `--dry-run` out to do it. A workspace cannot be deleted, so look at the steps first. The dry run also checks that the workspace is new and that the roles exist.

- **`--assign PRINCIPAL:ROLE`** gives a role, and can be repeated. The principal is the email address of a user or the client ID of a service account. The role is a name, or `<name>:<TSG ID>` for a custom role. The principal may have colons, because the role is taken from the end.
- **`--assign-self ROLE`** gives a role to the service account that `scm` uses. Without it, that account gets none. If nobody gets a role, only those with a role at the root of the tenant can use the workspace.
- **`--scope-name`** names the scope. Without it, the name comes from that of the workspace and ends in random characters, so a dry run cannot show it.
- **`--existing-scope`** uses a scope that is there. It keeps its other bindings, and whoever has a role on it can then use the new workspace too.

The report has a row for each step:

| Result | Meaning |
|---|---|
| `done` | It was made |
| `there already` | It was there before |
| `failed` | The service refused it, or it was made and deleted again |
| `not known` | The answer was lost, so it may be there |
| `not tried` | An earlier step stopped the workflow |

If a step is not `done` or `there already`, the command exits with 1, or after Ctrl-C with 130. If something was made or may be there, the error has the exact commands that finish or undo it. If one of them gives a role and fails with HTTP 409, that role is there already. If nothing was left behind, the error says so: start the workflow again when the cause is gone.

When a workspace is refused, the scope that was made for it is deleted again. A scope that was there before never is.

A workspace with the same name is refused before anything changes, and the error has the commands that finish the one that is there. If its scope is gone, the first of them makes it again.

A new workspace can be `pending` for a while, and the AI Gateway may list it only later. The command does not wait. Do not change the same scope from two places at once, because one of the changes can be lost.

Only dry runs of this workflow were tried with a real tenant.

## Create one

:::warning[A workspace cannot be deleted]

The service has no way to delete a workspace, so one made by mistake stays. Try `create` with `--dry-run` first.

:::

A workspace belongs to an IAM scope, which has to exist first. Creating the workspace alone does not bind it to that scope, and until you do that, the roles on the scope do not cover it:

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

## As the AI Gateway has them

The AI Gateway keeps settings of its own for each workspace, and gives it a slug, a short word that the other services do not know. `scm airs gateway workspaces` shows both:

```sh
scm airs gateway workspaces list
scm airs gateway workspaces list --status archived
scm airs gateway workspaces get web --output json
```

- It changes nothing, because Strata Cloud Manager manages the workspaces. Use `scm airs workspaces` for that.
- A workspace is named by its name, its UUID or its slug.
- `list` shows only active workspaces unless you give `--status archived`. `get` looks for a name or a slug among the active ones.
- Both show what the service account may use. `--all-in-tenant` looks at the whole tenant, which needs more access.
- The settings, defaults and limits are in the JSON output of `get`. A text whose name looks like that of a secret is `[redacted]`.
- If the service does not send the whole list, the command fails instead of showing a part, whatever `--limit` is.
