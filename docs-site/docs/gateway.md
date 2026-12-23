---
title: AI Gateway
description: How to manage the domains that the AI Gateway of Prisma AIRS may call, its integrations with AI providers, the providers of a workspace and its configs, and what an error of the gateway means.
---

# AI Gateway

`scm airs gateway` works on the AI Gateway of Prisma AIRS. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

Only the egress allowlist, the integrations, the catalog of AI providers, the [providers](#providers) and [configs](#configs) of a workspace, [telemetry](gateway-telemetry.md), [inference](gateway-inference.md) and the [workspaces as the gateway has them](workspaces.md#as-the-ai-gateway-has-them) work yet. Any other command of `scm airs gateway` is unknown.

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

## Integrations

An integration is an account at an AI provider, with the credentials that the gateway uses there. `ai-providers` shows what an integration can be made for.

```sh
scm airs gateway ai-providers list
scm airs gateway integrations list
scm airs gateway integrations list --in-workspace web --tag team=search
scm airs gateway integrations create --name "Search models" --slug search-models --ai-provider openai --key-file key.txt --dry-run
scm airs gateway integrations update search-models --description "For the search team"
scm airs gateway integrations update search-models --key-file new-key.txt
scm airs gateway integrations delete search-models --dry-run
```

- **`--ai-provider`** takes the name, the slug or the ID of the AI provider. Slugs differ from tenant to tenant, so look with `ai-providers list`. If two AI providers match, give the ID.
- **Give a key in a file or on standard input.** `scm` never shows it, and neither does the service: `masked_key` is only a sign of it.
- **Everything else comes with `--file`:** `configurations`, `secret_mappings`, `tags`, `pricing_adjustments`, and `workspace_id` for a new integration. A file for `create` has `ai_provider_id`, the ID, in the place of `--ai-provider`:

```yaml
name: Lab models
slug: lab-models
ai_provider_id: 11111111-2222-4333-8444-555555555555
key: put-the-key-here
configurations:
  custom_host: https://models.example/v1
tags:
  team: lab
```

- **`slug`, the AI provider and the workspace** cannot change later.
- **To remove something with `update --file`,** give null for it. `tags: null` removes all tags. Null for one tag, one header in `custom_headers` or one other setting in `configurations` removes only that. What the file leaves out stays, so `tags: {}` changes nothing. This takes away the tag `team` and keeps the others:

```yaml
tags:
  team: null
```

- **The service can make a default provider for a new integration.** That is not an AI provider, but what a workspace uses of an integration. `scm` asks the service not to make one, unless you give `--create-default-provider true`.

### What happens to secrets in a change

The vendor does not say whether a change keeps what it leaves out. So `scm` sends all that it can read of the integration, and is careful with the rest:

- **The key is not proven to stay.** A change that does not name it cannot send it, because nobody can read it. `scm` compares `masked_key` before and after. If that is not the same, the command exits with 1 and says that `key` may be lost: give it again with `--key-file`. If an integration has no `masked_key`, there is no sign of it.
- **A secret in `configurations` that the service does not show stops the change,** also one that names only the description. `scm` notices a mask, and a way to sign in or an ID, such as `aws_access_key_id`, without its secret. Write a file with that secret, and use `update --file`. What the file leaves out stays as it is:

```yaml
description: For the search team
configurations:
  aws_secret_access_key: put-the-secret-here
```

- `scm` hides every setting in `configurations` that it does not know to be harmless. `secret_mappings` only has names in a vault, which are shown.

An export has `[redacted]` in the place of each secret, and no key. `import` refuses the file until you put the secrets in. For another tenant, also put in the key and the IDs of that tenant: `ai_provider_id`, `workspace_id` and those in `secret_mappings`.

### When an integration is refused

HTTP 400 with the code `AB01` for a new integration has three known causes: its host is not on the [egress allowlist](#egress-allowlist), no credential was given, or the host is unsafe or cannot be resolved.

### Before you delete an integration

Look whether providers, which are what workspaces use of an integration, or configs still use it. Nobody says what happens to them then, and `scm` cannot look for you.

### Choose who may use it

`list-workspaces` shows which workspaces may use an integration, and `set-workspaces` changes that:

```sh
scm airs gateway integrations list-workspaces search-models
scm airs gateway integrations set-workspaces search-models --enable web --disable lab --dry-run
scm airs gateway integrations set-workspaces search-models --global-access true
scm airs gateway integrations set-workspaces search-models --enable web --remove-others --dry-run
```

- **Only the workspaces that you name change.** Name them by name, UUID or slug. Every other keeps its access. With `--remove-others`, every other is removed with its limits.
- **Global access** is what a workspace gets that is created later. Without `--global-access` it stays as it is.
- **Limits stay,** also those of a workspace that you disable. To change them, use a file.
- **Without a default provider,** a workspace may not be able to use the integration yet. `scm` asks the service for one only with `--create-default-provider true`. The service does not show whether it made one. Nobody says what becomes of the providers of a workspace that loses its access.
- **If the service has no global access for the integration,** both commands stop with an error that names `global_workspace_access`. That is so while nobody has set it. Set it once in Strata Cloud Manager.

### Choose its models

`list-models` shows the models of an integration, `set-models` changes them, and `delete-models` deletes custom ones:

```sh
scm airs gateway integrations list-models search-models
scm airs gateway integrations set-models search-models --file models.yaml --dry-run
scm airs gateway integrations set-models search-models --allow-all-models false
scm airs gateway integrations delete-models search-models --model our-ranker --dry-run
```

The file has only the models to change, and of each only what is to change. The `slug` says which model it is. This disables one model and adds a custom one:

```yaml
models:
  - slug: old-embedder
    enabled: false
  - slug: our-ranker
    enabled: true
    is_custom: true
    base_model_slug: old-embedder
```

- **`allow_all_models`** says whether a model that the AI provider adds later is enabled by itself.
- **A custom model may have `configurations`,** such as its host and headers, that the service does not show. Nobody knows whether a change of the model keeps them. `scm` says so, and you can put them in the file. If the service does not show them afterwards either, `scm` says that it could not check them.
- **Before you delete a model,** look whether a config still uses it. Nobody says what happens to it then.

### Edit a list and send it

The file of `set-workspaces` and `set-models` has the form of the matching list. So you can save the list, edit it and send it. What you take out of the file stays as it is:

```sh
scm airs gateway integrations list-workspaces search-models --output json > access.json
scm airs gateway integrations set-workspaces search-models --file access.json --dry-run
```

In a file, `usage_limits: null` or `rate_limits: null` takes a limit away. The service moves `next_usage_reset_at` of a limit on by itself. If you send an old list, `scm` takes the old time for a change that you want, so save the list again first.

### What these changes check

`scm` asks first if something that is enabled gets disabled, removed or other limits, and if a custom model is deleted. The question names up to 20 changes, and first what is taken away. If some of that has no room, it says how many. `--dry-run` names all of them and shows the list as it would be.

Each command sends one request. Before it, `scm` looks whether somebody else changed the list, and then changes nothing. Afterwards it reads the list again. If anything is not as it should be, the command exits with 1 and names it. If nothing would change, nothing is sent.

## Providers

A provider is what one workspace uses of an [integration](#integrations), with limits and an expiry of its own. Every command needs `--workspace`, with a name, a slug or an ID.

```sh
scm airs gateway providers list --workspace web
scm airs gateway providers create --workspace web --name "Search models" --slug search --integration search-models --dry-run
scm airs gateway providers update search --workspace web --expires-at 2027-03-31T00:00:00Z
scm airs gateway providers update search --workspace web --file limits.yaml --dry-run
scm airs gateway providers export --workspace web --to-file providers.yaml
scm airs gateway providers delete search --workspace web --dry-run
```

- **The workspace has to be allowed to use the integration.** `integrations list-workspaces` shows that.
- **`--integration`** takes the name, the slug or the ID. In a file, `integration_id` has the ID. The AI provider and the credentials come from the integration.
- **`slug` and the integration cannot change later.**
- **Two providers can have the same slug or name.** Then the commands want the ID, which the error shows.
- **An empty text removes the note or the expiry:** `--note ""` or `--expires-at ""`. A time needs its offset, such as `Z` for UTC.
- **`list` also shows providers that are expired or exhausted.** The status says which.

### Limits of a provider

Limits are only in a file, for `create`, `update` and `import`:

```yaml
rate_limits:
  type: requests
  unit: rpm
  value: 120
usage_limits:
  type: cost
  credit_limit: 250
  periodic_reset: monthly
```

- **What the file leaves out stays,** also inside a limit. `rate_limits: null` takes the limit away.
- **The service takes one limit of each kind.** If a provider has several, `scm` shows them as a list and refuses every change, because the others could get lost. Change such a provider in Strata Cloud Manager.
- **A limit can have a part that `scm` does not know.** It shows it as `[redacted]`, and refuses every change that keeps the limit, because the part could get lost.
- **`scm` cannot set the usage back to zero.** It refuses a file with `reset_usage`.

### Credentials in a provider

`scm` hides `key`, `model_config`, `credentials`, `configurations` and every field that it does not know, also inside a limit or an entry of `secret_mappings`. No command can send them, and the vendor does not say whether a change keeps them. Every change tells you so. Afterwards, `scm` compares `masked_api_key`, `secret_mappings` and `tags`, and looks whether the others are still there. If not, the command exits with 1 and names what is different. Then do not change other providers, and look at this one in Strata Cloud Manager.

An export has none of the hidden fields and parts, and no `next_usage_reset_at`. So before you import a limit elsewhere, look with `get` whether it has a part that is `[redacted]`. You can import it into another workspace of the same tenant. For another tenant, put in the `integration_id` of that tenant.

### When the list is not whole

The gateway can say that there are more providers than it sends. `scm` cannot ask for the rest, so `list`, `export`, `import` and a command with a name or a slug fail, and the error has both numbers. A command with the ID of a provider still works. They also fail if the list has a provider of another workspace.

### Before you delete a provider

Look whether a config, an API key or an application still names the provider by its slug. Nobody says what happens to them then, and `scm` cannot look for you.

## Configs

A config says how the gateway handles requests: which providers get them, when it tries again and what it caches. It belongs to a workspace, so every command needs `--workspace`, with a name, a slug or an ID.

```sh
scm airs gateway configs list --workspace web
scm airs gateway configs get tideway --workspace web
scm airs gateway configs create --workspace web --file config.yaml --dry-run
scm airs gateway configs update tideway --workspace web --name "Night traffic"
scm airs gateway configs import --workspace web --file config.yaml --dry-run
scm airs gateway configs list-versions tideway --workspace web
scm airs gateway configs delete tideway --workspace web --dry-run
```

The file for `create` and for `import` has the name and the config, always as an object:

```yaml
name: Tideway
config:
  strategy:
    mode: fallback
  retry:
    attempts: 2
    on_status_codes: [429, 503]
  targets:
    - provider: lab-models
    - provider: spare-models
```

- **`update` only changes the name.** The config and the `status` are changed with `import`, which finds the config by its ID or its name.
- **What the file leaves out stays, and null takes a setting away:** `retry: null` removes `retry`. A list is the exception: the one in the file takes the place of the whole list, so write down all targets. To take an entry out of a list, leave it out: null in a list is refused. In a new config, a setting with null is left out.
- **Two configs can have the same name.** Then the commands want the slug or the ID, which the error shows. The service makes the slug.
- **`status` cannot be set for a new config.** The vendor does not say which values there are. If the file has another than `active`, `create` and `import` refuse to make a new config from it.
- **`scm` checks only what the vendor describes in a config** before it sends it. The service may refuse more.

### Secrets in a config

A config can have secrets anywhere: an `api_key`, a header, a service account. So `scm` hides every text in it, with every `--output`, except the values of `mode`, `model` and `provider`, and those of `name`, `default` and `then` unless they look like a key. So you can see which target a condition leads to, but not what it compares, nor the guardrails. A `virtual_key` is hidden too, because no document says whether it is a name or the key itself. Numbers and names of settings are shown.

- **A change sends the whole config back,** with the secrets that `scm` read, because the vendor does not say whether the service keeps what is left out.
- **If the service shows only a mask,** such as `ab****yz`, no change is possible until `import` has a file with the real value.
- **If a target in your file lacks something hidden** that a target in the config has, `import` refuses the file and names it. Put it in, or null if this target has none.
- **An export has `[redacted]`** in the place of each hidden text. `import` refuses the file until you put the real values in. The providers that it names have to exist in the workspace that you import it to, and `scm` does not look.
- If the service sends a config that `scm` cannot read as an object, the command fails and does not show it.

### Versions of a config

`list-versions` shows every version that the service has of one config, in the order in which it sends them. JSON has the config of each. An old version can still have the secrets of that time, and they are hidden in the same way. The vendor does not say what makes a new version. `scm` sends nothing if nothing changes.

### Before you delete a config

An API key can have a config as its default, and a request can name one. Nobody says whether the service then refuses the deletion, or what happens to them. The question also says if this is the default config of the workspace, because nobody says what takes its place. `scm` cannot look for you, and no command can bring a config back.

## What a change shows

The gateway answers a change with little more than an ID. So `scm` reads the entry, the integration, the provider or the config again, and shows what the gateway has now.

- If that fails, the command exits with 1, and the error starts with what was done, such as `the service created …`. Look at the entry with `get`. Do not repeat the command.
- If a field is not what you asked for, or if one has changed that you did not name, the command exits with 1 and names the field. That also holds for a new entry: it is there, so do not create it again. An `import` then stops, and its report says which entries were not tried. The status of a provider is no such field, because it follows from the limits and the expiry.

## When the gateway refuses

An error with HTTP 403 and the code `AB03` can mean that the service account lacks a grant. For what belongs to a workspace, that grant is on the workspace. For what belongs to the whole tenant, such as the egress allowlist, it is at the tenant's root. The gateway has other reasons for this code too, and any other HTTP 403 says nothing about grants. [Identity and access](iam.md) shows how to look at the access policies.
