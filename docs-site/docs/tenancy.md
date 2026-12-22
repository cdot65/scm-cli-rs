---
title: Tenants in the cloud
description: How to look at, create, change and delete tenants in Strata Cloud Manager.
---

# Tenants in the cloud

`scm tenancy` manages the tenants themselves, which are tenant service groups (TSGs) in Strata Cloud Manager. `scm tsg` and `scm tsgs` are short for it. Every flag is in the [command reference](commands/tenancy.md).

It is easy to confuse with `scm tenant`:

| | `scm tenancy` | `scm tenant` |
|---|---|---|
| Manages | Tenants in the cloud | [Registered tenants](tenants.md): credentials and settings on this machine |
| Makes and destroys with | `create` and `delete` | `add` and `remove` |
| The name is | The tenant's display name, which everybody sees | A name that you chose for this machine |

`--tenant` always takes the name of a registered tenant. It says which one to sign in with, not which tenant to change.

## Look

```sh
scm tenancy list                                   # every tenant that the service account can see
scm tenancy list --hierarchy --output json         # each tenant inside the one above it
scm tenancy get "Acme Europe"
scm tenancy ancestors 1000000012 --sort asc        # those above it, from the top
scm tenancy children 1000000012                    # those directly below it
```

A tenant goes by its display name or its TSG ID. If several have the same name, the command fails and lists their IDs.

With `--hierarchy`, the tenants below a tenant are in its field `children`, which only JSON output shows. `--name`, `--search` and `--limit` then look only at the tenants at the top.

## Create and change

```sh
scm tenancy create --name "Acme Europe" --parent-id 1000000012 --support-contact help@acme.example
scm tenancy update "Acme Europe" --vertical Finance --dry-run
```

`--parent-id` is the TSG ID of the tenant above the new one. It cannot change later.

`create` does not register the new tenant on this machine. To work in it, use [`scm tenant add`](tenants.md#add-one).

`export` and `import` work as for [every resource](command-grammar.md#files). To make a file for `import`, use `scm tenancy export`, not the output of `list --hierarchy`: `import` ignores what only the service sets, and also the tenants inside `children`.

## Delete

```sh
scm tenancy delete "Acme Europe" --dry-run
scm tenancy delete "Acme Europe"
```

The question names the tenant, its TSG ID and how many tenants are directly below it:

```text
Delete the tenant Acme Europe (ID 1000000013), which has 2 tenants directly below it? [y/N]:
```

If `scm` cannot find out what is below the tenant, it deletes nothing. `--force` skips the question, and then `scm` does not look at what is below. A registered tenant with the same TSG ID stays on this machine until you run `scm tenant remove`.

## If the service refuses

According to its documentation, the service takes `update`, `delete`, `ancestors` and `children` only from somebody who is signed in to that very tenant. A dry run of `delete` asks for the children, so it needs the same. If you get HTTP 403, register the tenant under its own TSG ID, with a service account that may manage it, and name it with `--tenant`:

```sh
scm tenant add acme-europe --tsg-id 1000000013 --client-id <id>
scm --tenant acme-europe tenancy delete 1000000013
```
