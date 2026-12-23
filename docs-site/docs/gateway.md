---
title: AI Gateway
description: How to manage the domains that the AI Gateway of Prisma AIRS may call, and what an error of the gateway means.
---

# AI Gateway

`scm airs gateway` works on the AI Gateway of Prisma AIRS. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

Only the egress allowlist and the [workspaces as the gateway has them](workspaces.md#as-the-ai-gateway-has-them) work yet. Any other command of `scm airs gateway` is unknown.

## Egress allowlist

The egress allowlist has the domains that the gateway may call, such as the host of a model that you run yourself. It belongs to the whole tenant, so these commands have no `--workspace`.

```sh
scm airs gateway egress-allowlist list
scm airs gateway egress-allowlist create --name models.example --description "Our own models" --dry-run
scm airs gateway egress-allowlist update models.example --description "Models of the lab"
scm airs gateway egress-allowlist delete models.example --dry-run
scm airs gateway egress-allowlist export --to-file egress.yaml
```

- **The name of an entry is its domain,** which is called `domain` in a file and in JSON. Give the domain alone. `scm` refuses a scheme, a port and a path. If an entry has such a domain already, change it with `update` or `import`, because `replace` refuses it.
- **A domain can be there twice.** Then the commands want the ID of the entry, which the error shows.
- **To remove a description,** give an empty one: `--description ""`.
- The vendor's documents do not say what a wildcard means, or whether capitals matter. `scm` sends both as you typed them.
- **Before you delete an entry,** look whether an integration of the gateway still needs the domain. Nobody says what happens to it then, and `scm` cannot look for you.

## What a change shows

The gateway answers a change with little more than an ID. So `scm` reads the entry again, and shows what the gateway has now.

- If that fails, the command exits with 1, and the error starts with what was done, such as `the service created …`. Look at the entry with `get`. Do not repeat the command.
- If a field is not what you asked for, or if one has changed that you did not name, the command exits with 1 and names the field. That also holds for a new entry: it is there, so do not create it again. An `import` then stops, and its report says which entries were not tried.

## When the gateway refuses

An error with HTTP 403 and the code `AB03` can mean that the service account lacks a grant. For what belongs to a workspace, that grant is on the workspace. For what belongs to the whole tenant, such as the egress allowlist, it is at the tenant's root. The gateway has other reasons for this code too, and any other HTTP 403 says nothing about grants. [Identity and access](iam.md) shows how to look at the access policies.
