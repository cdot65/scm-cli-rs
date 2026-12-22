---
title: Registered tenants
description: How to save the credentials of a tenant on this machine, and choose which one scm uses.
---

# Registered tenants

A registered tenant is the credentials and settings saved on this machine for one tenant. `scm tenant` manages them. It never changes anything in the cloud, and it does not check the credentials with Strata Cloud Manager; [`scm doctor`](doctor.md) does. `scm` has no command that creates, changes or deletes a tenant itself. Every flag is in the [command reference](commands/tenant.md).

If you use prisma-airs-cli, you can [copy its tenants](migration.md#registered-tenants) instead of adding each one.

## Add one

You need the ID of the tenant service group (TSG), and the client ID and client secret of a service account:

```sh
scm tenant add lab --tsg-id 1234567890 --client-id example@1234567890.iam.panserviceaccount.com
```

`scm` asks for the client secret and does not show what you type. In a script, use `--client-secret-stdin` or `--client-secret-file <path>`. There is no flag that takes the secret itself, because other programs can see the command line.

A name has 1 to 64 lower-case letters, digits, `-` and `_`. It starts with a letter or digit, has at least one character that is not a digit, and is not a device name such as `con`.

## Choose which one is used

The first tenant you add is selected. To select another one:

```sh
scm tenant use lab
```

To use another one for a single command, add `--tenant <name>`. `scm tenant list` marks the selected tenant. If you remove it, no tenant is selected until you run `use`; `scm` never picks one for you.

## Look, change and remove

```sh
scm tenant get                                  # the selected one, without its secret
scm tenant update lab --client-secret-prompt    # asks for a new secret
scm tenant update lab --client-id new-id        # changes nothing else
scm tenant remove lab                           # asks first
```

You can also give the TSG ID in place of the name, if only one registered tenant has it. `scm tenant rm` is short for `remove`, which needs `--force` when there is no terminal to ask on.

## Endpoints

You need these only if your tenant does not use the default addresses. `add` and `update` take one flag for each, and `scm tenant update lab --reset sase-endpoint` goes back to the default.

| Flag | Default |
|---|---|
| `--token-endpoint` | `https://auth.apps.paloaltonetworks.com/oauth2/access_token` |
| `--apps-endpoint` | `https://api.apps.paloaltonetworks.com` |
| `--sase-endpoint` | `https://api.sase.paloaltonetworks.com` |
| `--strata-endpoint` | `https://api.strata.paloaltonetworks.com` |
| `--dlp-endpoint` | `https://api.dlp.paloaltonetworks.com` |

An endpoint must use `https`, unless it is on this machine, and has no user name, query or fragment.

## The files

Each tenant is a file, `~/.config/scm-cli/tenants/<name>.toml`, or under `$XDG_CONFIG_HOME` if that is set to an absolute path. `scm tenant path` shows it. The file holds the client secret as plain text, so do not share it or commit it.

```toml
name = "lab"
tsg_id = "1234567890"
client_id = "example@1234567890.iam.panserviceaccount.com"
client_secret = "..."

[endpoints]
sase = "https://api.example.com"
```

- `scm` takes credentials and endpoints from these files only, never from environment variables.
- You can edit a file yourself, but `scm` refuses one with a setting it does not know. `scm tenant update` does not keep comments.
- If `scm` says that it cannot read `selected-tenant`, run `scm tenant use <name>`, which writes it again.
- The folders must have mode `0700` and the files `0600`, belong to you, and not be symbolic links. If `scm` refuses one, the error names it.
