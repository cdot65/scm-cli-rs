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
scm tenant get                                  # the selected one, without its secrets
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

## The region

[Incidents](incidents.md), [alerts and reports of Prisma Access](insights.md) and [ZTNA Connector](ztna.md) need a region, such as `americas`. Only [a few requests](ztna.md#set-the-region-first) of ZTNA Connector go without one. The setting is optional, and has no default:

```sh
scm tenant update lab --region americas
scm tenant update lab --reset region        # removes it
```

`--region` of a command that needs one takes its place for that command. Without either, the command stops before it asks anything. scm never guesses a region, and does not check that it is the right one: a wrong region can look like a tenant without alerts. `scm tenant list` and `get` show it.

## Settings for scanning and inference

The scanner settings are for [scans of a prompt or a response](runtime.md#scan-a-prompt-or-a-response), for [those of many prompts](runtime.md#scan-many-prompts), for [looking up](runtime.md#look-up-earlier-scans) and [searching for](runtime.md#search-for-scans) earlier ones and for [measuring a topic](runtime.md#measure-a-topic).

The inference settings are only for [requests to a model through your AI Gateway](gateway-inference.md). There is no default endpoint: give the address of your gateway, which usually ends in `/v1`.

These two services do not accept the client ID and secret of a service account. The runtime scanner needs an API key, a token or both, and inference an API key of the AI Gateway. All of these settings are optional, and `scm` keeps each tenant's own.

| Setting | Flags of `add` and `update` | For `--reset` |
|---|---|---|
| Scanner API key | `--scanner-api-key-prompt`, `-file <path>` or `-stdin` | `scanner-api-key` |
| Scanner API token | `--scanner-api-token-prompt`, `-file <path>` or `-stdin` | `scanner-api-token` |
| Inference API key | `--inference-api-key-prompt`, `-file <path>` or `-stdin` | `inference-api-key` |
| Scanner endpoint | `--scanner-endpoint <url>`. The default is `https://service.api.aisecurity.paloaltonetworks.com`, in the US | `scanner-endpoint` |
| Inference endpoint | `--inference-endpoint <url>`. It has no default | `inference-endpoint` |

```sh
scm tenant update lab --scanner-api-key-prompt     # asks for the key and does not show it
scm tenant update lab --reset scanner-api-key      # removes it, without a question
```

- `add` asks for one of these only if you use its `-prompt` flag.
- One command can read only one secret from standard input. Use files for more. `add` also needs the client secret, so give it with `--client-secret-file` if you use one of these `-stdin` flags.
- A key or token has only visible ASCII characters and no spaces. Those of the scanner have at most 2048.
- `scm tenant get` shows `[redacted]` for one that is set, and `-` for one that is not, which is `null` in JSON.

You can also set them [in the file](#the-files).

## The files

Each tenant is a file, `~/.config/scm-cli/tenants/<name>.toml`, or under `$XDG_CONFIG_HOME` if that is set to an absolute path. `scm tenant path` shows it. The file holds the client secret, and the other keys if you set them, as plain text, so do not share it or commit it.

```toml
name = "lab"
tsg_id = "1234567890"
client_id = "example@1234567890.iam.panserviceaccount.com"
client_secret = "..."
region = "americas"                     # optional

# Optional, for the AIRS runtime scanner and AI Gateway inference. To set one, remove the `#` in front
# of it and put the value in place of the placeholder, `<` and `>` included.
# scanner.api_key = "<scanner API key>"
# scanner.api_token = "<scanner API token>"
# inference.api_key = "<inference API key>"

[endpoints]
sase = "https://api.example.com"
# scanner = "<scanner endpoint>"
# inference = "<inference endpoint>"
```

- `scm` takes credentials and endpoints from these files only, never from environment variables.
- You can edit a file yourself, but `scm` refuses one with a setting it does not know, or with a placeholder that was not replaced. The error names the setting, never its value.
- **`scm tenant update` does not keep comments of yours.** It keeps every setting, but it writes the whole file again. A setting that you turned into a comment is lost too, with its value.
- Files from before the settings for scanning and inference stay valid. The next `update` adds the lines that begin with `#`. An older `scm` refuses a file in which one of these settings, or `region`, is set.
- If `scm` says that it cannot read `selected-tenant`, run `scm tenant use <name>`, which writes it again.
- The folders must have mode `0700` and the files `0600`, belong to you, and not be symbolic links. If `scm` refuses one, the error names it.
