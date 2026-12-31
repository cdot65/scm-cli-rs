---
title: AI Gateway
description: How to set up and manage the AI Gateway of Prisma AIRS with scm, from the first integration with an AI provider to a key for an application, and what an error of the gateway means.
---

# AI Gateway

The AI Gateway of Prisma AIRS stands between your applications and the AI models and MCP servers that they use. `scm airs gateway` manages it. This page has three parts: [the way to the first request](#from-nothing-to-the-first-request), [what is the same everywhere](#what-is-the-same-everywhere), and then each resource by itself. The [command reference](commands/airs.md) has every flag.

:::note[Only a few changes were tried with a real tenant]

There, `scm` made, changed and deleted integrations, providers, guardrails and API keys, and made and deleted a config. Most other changes were not tried. The vendor's documents leave many questions open. Where this page says that nobody says or knows something, be careful, and look at the result.

:::

## Before you start

1. **A registered tenant.** [Save its credentials](tenants.md) with `scm tenant add`, and [check them](doctor.md) with `scm doctor`. The commands use the tenant that is selected, or the one that `--tenant` names.
2. **Access.** The service account needs a grant on each workspace that it is to work in. For what belongs to the whole tenant, it needs a grant at the root of the tenant. [Identity and access](iam.md) shows how to look at grants and give them. If one is missing, the gateway [refuses the command](#when-the-gateway-refuses).
3. **A workspace.** Look which ones the gateway has:

    ```sh
    scm airs gateway workspaces list
    ```

    If there is none for you, [create one](workspaces.md#create-one). Nothing can delete a workspace again.

## From nothing to the first request

In this example, the applications of the workspace `web` are to use a model of an AI provider. Try each command that changes something with `--dry-run` first.

The short way for steps 1 to 3 is one command, [`scm workflows gateway-provider-onboard`](#onboard-an-ai-provider-in-one-go).

1. **Make an integration,** an account at an AI provider, with the key that the provider gave you in a file:

    ```sh
    scm airs gateway ai-providers list
    scm airs gateway integrations create --name "Search models" --slug search-models --ai-provider openai --key-file key.txt
    ```

    For a model on a host of your own, put its domain on the [egress allowlist](#egress-allowlist) first. The address of the host goes in [a file](#integrations).

2. **Let the workspace use it:**

    ```sh
    scm airs gateway integrations set-workspaces search-models --enable web
    ```

3. **Make a [provider](#providers),** which is what one workspace uses of an integration:

    ```sh
    scm airs gateway providers create --workspace web --name "Search models" --slug search --integration search-models
    ```

4. **Say how requests are handled and checked,** if you need that: with a [config](#configs) and a [guardrail](#guardrails).

5. **Make an API key** for the application. The key is only in the new file, and nobody can show it again:

    ```sh
    scm airs gateway service-api-keys create --workspace web --name night-jobs --scope completions.write --secret-output night-jobs.key
    ```

6. **Send a request** with that key. Two things come from you:
    - The address of your gateway, in the place of `https://gateway.example/v1`. `scm` does not know it: ask whoever set the gateway up.
    - [The name of the model](gateway-inference.md#the-name-of-a-model): the slug of the provider from step 3 and that of a model, as in `@search/small`. `scm airs gateway integrations list-models search-models` shows the models.

    Each request can be billed:

    ```sh
    scm tenant update lab --inference-api-key-file night-jobs.key --inference-endpoint https://gateway.example/v1
    printf 'Name three rivers in Peru.' | scm airs gateway inference chat --model @search/small --prompt-file -
    ```

7. **Look at what the gateway counted.** [Telemetry](gateway-telemetry.md) has the costs, the errors and the single requests too:

    ```sh
    scm airs gateway telemetry requests get --workspace web
    ```

For tools in the place of models, make an [MCP integration](#mcp-integrations), let the workspace use it, and make an [MCP server](#mcp-servers).

## Onboard an AI provider in one go

`scm workflows gateway-provider-onboard` allows the host, makes an integration, chooses its models, lets workspaces use it, and looks whether each workspace has a provider for it:

```sh
scm workflows gateway-provider-onboard --ai-provider openai --integration-name "Lab models" --slug lab-models \
  --base-url https://models.example/v1 --bind-workspace web --model small --key-file key.txt --dry-run
```

Without `--dry-run` it makes the changes. It looks up everything that it can before the first one, and asks for the key only then, if neither `--key-file` nor `--key-stdin` gives it.

- **`--base-url`** is for models that are not at the AI provider itself. It becomes `custom_host` of the integration, and its host goes on the [egress allowlist](#egress-allowlist), in lower case and without the port. Without `--base-url` there is no host to allow.
    - An entry with a wildcard does not count, because the workflow looks only for the name itself. The report of a dry run names it.
    - Put an IPv4 address on the [egress allowlist](#egress-allowlist) yourself, a private one with its port, and add `--skip-egress-allowlist`.
    - An address with a password, a query or a key in it is refused. Put its host on the [egress allowlist](#egress-allowlist) first, make the integration [from a file](#integrations), and go on with `--existing-integration`, which does not look at the allowlist.
- **`--model`** enables a model. All others of the catalog are switched off, and so are those that the AI provider adds later. `--keep-catalog-models` leaves them as they are. Custom models that you do not name stay as they are. If you name one that is disabled, and the service does not show its `configurations`, the workflow stops before it changes anything: enable that model yourself with [`set-models --file`](#choose-its-models). A model that the integration does not have is never added by itself: the error has the command for that.
- **`--bind-workspace`** takes a name, a slug or a UUID. Repeat it for more workspaces. If one fails, the others still get their access.
- **`--global-access true`** lets every workspace that is created later use the integration. A new integration does not have that unless you ask for it.
- **The provider in each workspace** is what requests name. The workflow asks the service for one with the slug of the integration, and nobody knows yet whether the service always makes it. If there is none afterwards, that step is `failed`, and the error has the command that makes one.

**For an integration that is there,** name it with `--existing-integration`, in the place of the flags that describe a new one:

```sh
scm workflows gateway-provider-onboard --existing-integration lab-models --bind-workspace lab --model small --dry-run
```

Its other workspaces and its global access stay. If the change switches off models that are in use now, it names them and asks first. `--force` skips that question.

The report has a row for each step. Unless each is `done` or `there already`, the command exits with 1, and the error says what is there, with the commands that finish it. What was made stays, and a second run with `--existing-integration` does only the rest.

The workflow sends nothing to a model. At the end it prints a command that does. That command needs an [API key](#api-keys) of the workspace, and each request can be billed.

## What is the same everywhere

These belong to one workspace. Each of their commands needs `--workspace`, with a name, a slug or a UUID:

| Resource | What it is |
|---|---|
| [`providers`](#providers) | What the workspace uses of an integration |
| [`configs`](#configs) | How the gateway handles requests |
| [`guardrails`](#guardrails) | What the gateway checks |
| [`service-api-keys`, `user-api-keys`](#api-keys) | The keys of programs and of people |
| [`usage-limits`, `rate-limits`](#usage-limits-and-rate-limits) | How much may be used |
| [`mcp-servers`](#mcp-servers) | What the workspace uses of an MCP integration |
| [`telemetry`](gateway-telemetry.md) | What the gateway counted |

These belong to the whole tenant:

| Resource | What it is |
|---|---|
| [`egress-allowlist`](#egress-allowlist) | The domains that the gateway may call |
| [`integrations`, `ai-providers`](#integrations) | Accounts at AI providers, and the catalog of these |
| [`mcp-integrations`](#mcp-integrations) | The MCP servers outside that the gateway can reach |
| [`secret-references`](#secret-references) | Names of secrets in a vault |
| [`admin-guardrails`](#guardrails-of-the-whole-tenant), [`guardrail-checks`](#guardrails) | Guardrails for every workspace, and the catalog of checks |
| [`deployments`](#deployments) | The gateways that you run yourself |
| [`organisation`](#organisation), [`auth-settings`](#auth-settings), [`plugins`](#plugins) | Its name, who can sign in, and credentials of third parties |
| [`audit-logs`](#audit-logs) | Who managed what |
| [`workspaces`](workspaces.md#as-the-ai-gateway-has-them) | The workspaces as the gateway has them |

[`inference`](gateway-inference.md) sends requests to the gateway itself, with an API key of its own.

- **Names.** Commands on an item take its name or its ID, and its slug if it has one. A plugin has only an ID. If two items have the same name, the error shows their IDs: use one of them.
- **Dry runs.** With `--dry-run`, every change shows what it would do and changes nothing.
- **Secrets are never shown.** Output has `[redacted]` in their place or leaves them out. So does an export, and the part about each resource says what is missing there. `import` refuses a file with `[redacted]` until you put the values in, but it cannot always tell that something was left out.
- **What a change leaves out.** Nobody says whether the service keeps it. One integration kept its key, and that is all that is known. So `scm` sends back all that it can read. If a change could still lose something, `scm` refuses it, or warns you and looks afterwards.
- **Secrets that are shown once** go to the new file of `--secret-output`, which only you can read.

### Before you delete something

`delete` asks first. `--force` skips the question. Most of the time, `scm` cannot see whether something is still in use, and nobody says what happens then: the service may refuse the deletion, or whatever uses it may stop working. So look yourself:

| Before you delete | Look at |
|---|---|
| An egress allowlist entry | Integrations, MCP integrations, configs, guardrails and secret references with an address at that host |
| An integration | Providers and configs that use it |
| A custom model | Configs that use it |
| A secret reference | `secret_mappings` of integrations, MCP integrations and providers. Lists leave that out, so use `get` |
| A provider | Configs, API keys and applications that name its slug |
| A config | API keys that have it as their default, and requests that name it. The question says if it is the default config of the workspace. No command can bring it back |
| A guardrail | Configs that name it. The vendor says that the service refuses the deletion while a default of a workspace or of the tenant names it. Its mappings to MCP servers go with it. One of the whole tenant can be in use in every workspace |
| An API key | Whatever uses it, because that stops working. To exchange a key, [`rotate`](#give-a-key-a-new-value) it |
| A usage limit or a rate limit | Whatever it was for can then be used without it. `list --status archived` may show it afterwards |
| An MCP integration | MCP servers of workspaces that use it |
| An MCP server | Guardrails that name it, and who is connected to it |
| A deployment | [What becomes of it](#before-you-delete-a-deployment) is not certain |

Nothing can delete a workspace or a plugin.

### What a change shows

The gateway answers a change with little more than an ID. So `scm` reads the item again, and shows what the gateway has now.

- If that fails, the command exits with 1, and the error starts with what was done, such as `the service created …`. Look at the item with `get`. Do not repeat the command.
- If a field is not what you asked for, or if one has changed that you did not name, the command exits with 1 and names the field. What the gateway adds by itself does not count, unless it is a setting such as `allow_all_workspaces` that could open something. That also holds for a new item: it is there, so do not create it again. An `import` then stops, and its report says which items were not tried. The status of a provider is no such field, because it follows from the limits and the expiry.

### When the gateway refuses

An error with HTTP 403 and the code `AB03` can mean that the service account lacks a grant. For what belongs to a workspace, that grant is on the workspace. For what belongs to the whole tenant, such as the egress allowlist, it is at the tenant's root. The gateway has other reasons for this code too, and any other HTTP 403 says nothing about grants. [Identity and access](iam.md) shows how to look at the access policies.

HTTP 403 with `AB03` for `providers create` can also mean that the workspace may not use the integration. `integrations list-workspaces` shows which workspaces may, and [`integrations set-workspaces`](#choose-who-may-use-it) changes that.

HTTP 400 with the code `AB01` for a config most likely means that a target names a provider that is not in the workspace. `providers list --workspace <name>` shows those that are. By the vendor's documentation, a `custom_host` that is not on the [egress allowlist](#egress-allowlist) is refused too. For an integration, the code [means something else](#when-an-integration-is-refused).

For any other refusal, the error has only the code, if the gateway sent one like these. If `scm` cannot read an answer, the error names the field that does not fit, if that is known. After such an error, look before you repeat a change. A command that only reads has changed nothing.

## Egress allowlist

The egress allowlist has the domains that the gateway may call, such as the host of a model or an MCP server that you run yourself. The service looks at it when you save an address, so put the host on the list first. The vendor describes [the rules](https://portkey.ai/docs/aigw/product/administration/egress-allowlist).

```sh
scm airs gateway egress-allowlist list
scm airs gateway egress-allowlist create --name models.example --description "Our own models" --dry-run
scm airs gateway egress-allowlist create --name 10.0.0.5:8080 --description "MCP server of the lab"
scm airs gateway egress-allowlist update models.example --description "Models of the lab"
scm airs gateway egress-allowlist delete models.example --dry-run
scm airs gateway egress-allowlist export --to-file egress.yaml
```

- **The name of an entry is its domain,** which is called `domain` in a file and in JSON. Give the name of a host or an IPv4 address, with a port if it needs one. `scm` refuses a scheme, a path and a user name, and an IPv6 address, because nobody knows its form. If an entry has such a domain already, change it with `update` or `import`, because `replace` refuses it.
- **A private IP address needs its port,** such as `10.0.0.5:8080`, and the entry is for that port only. If the address of the server has no port, it is 443 for `https` and 80 for `http`. By the vendor's documentation, the service refuses an entry without the port, and an old one matches nothing.
- **The name of a host covers every port.** So does a public IP address.
- **A wildcard** such as `*.models.example` covers `models.example` and all names below it. It takes no port, and `models.example` alone does not cover `api.models.example`.
- **To remove a description,** give an empty one: `--description ""`.
- **The list says only what can be saved,** not what the gateway can reach. By the vendor's documentation, a gateway that you run yourself also needs [a private host in its setting `TRUSTED_CUSTOM_HOSTS`](https://portkey.ai/docs/aigw/self-hosting/private-network-access), and the one that the vendor runs reaches no private address at all.
- **After a deletion,** what is saved stays as it is, but an address with this host cannot be saved again, unless another entry covers it.

### When a server gets another address

The entry comes first. Otherwise the service refuses the new address of the integration with [HTTP 400 and the code `AB01`](#when-an-integration-is-refused), and so does the web interface:

```sh
scm airs gateway egress-allowlist update 10.0.0.5:8080 --name 10.0.0.6:8080 --dry-run
scm airs gateway egress-allowlist update 10.0.0.5:8080 --name 10.0.0.6:8080
scm airs gateway mcp-integrations update lab-tools --url http://10.0.0.6:8080/mcp
```

If something else still needs the old address, make a new entry with `create`, and delete the old one later.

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

- **To keep the key in a vault,** name a [secret reference](#secret-references) in `secret_mappings` instead.
- **`slug`, the AI provider and the workspace** cannot change later.
- **To remove something with `update --file`,** give null for it. `tags: null` removes all tags. Null for one tag, one header in `custom_headers` or one other setting in `configurations` removes only that. What the file leaves out stays, so `tags: {}` changes nothing. This takes away the tag `team` and keeps the others:

```yaml
tags:
  team: null
```

- **The service can make a default provider for a new integration.** That is not an AI provider, but what a workspace uses of an integration. `scm` asks the service not to make one, unless you give `--create-default-provider true`.

### What happens to secrets in a change

`scm` sends back all that it can read of the integration, and is careful with the rest:

- **The key stays.** A change that does not name it cannot send it, because nobody can read it. A real gateway kept the key then. To be sure, `scm` compares `masked_key` before and after. If that is not the same, the command exits with 1 and says that `key` may be lost: give it again with `--key-file`. If an integration has no `masked_key`, there is no sign of it.
- **A secret in `configurations` that the service does not show stops the change,** also one that names only the description. `scm` notices a mask, a header without its value, and a way to sign in or an ID, such as `aws_access_key_id`, without its secret. Write a file with that secret, and use `update --file`. What the file leaves out stays as it is:

```yaml
description: For the search team
configurations:
  aws_secret_access_key: put-the-secret-here
```

If the integration has no such secret, write null for it.

- `scm` hides every setting in `configurations` that it does not know to be harmless. `secret_mappings` only has names in a vault, which are shown.

An export has no key. To import into another tenant, also put in the key and the IDs of that tenant: `ai_provider_id`, `workspace_id` and those in `secret_mappings`.

### When an integration is refused

HTTP 400 with the code `AB01` for a new or changed integration has three known causes: its host is not on the [egress allowlist](#egress-allowlist), where a private IP address needs its port, no credential was given, or the host is unsafe or cannot be resolved.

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
- **If nobody has set global access yet,** as for a new integration, `list-workspaces` says so. That is not the same as off, and the JSON has null.
    - A change leaves it alone until you give `--global-access true` or `false`, or a value in the file. You can send back a file with the null in it.
    - The service then leaves it unset. That is not proven for an MCP integration, so `scm` looks afterwards. If it is off, a message says so. If it is on, or has limits, the command exits with 1. To turn it off, use `--global-access false`.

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

### Edit a list and send it

The file of `set-workspaces` and `set-models` has the form of the matching list. So you can save the list, edit it and send it. What you take out of the file stays as it is:

```sh
scm airs gateway integrations list-workspaces search-models --output json > access.json
scm airs gateway integrations set-workspaces search-models --file access.json --dry-run
```

In a file, `usage_limits: null` or `rate_limits: null` takes a limit away. The service moves `next_usage_reset_at` of a limit on by itself. If you send an old list, `scm` takes the old time for a change that you want, so save the list again first.

### What these changes check

`scm` asks first if something that is enabled gets disabled, removed or other limits, and if a custom model is deleted. The question names up to 20 changes, and first what is taken away. If some of that has no room, it says how many. `--dry-run` names all of them and shows the list as it would be.

Each command sends one request. Before it, `scm` looks whether somebody else changed the list, and then changes nothing. Afterwards it reads the list again. If anything is not as it should be, the command exits with 1 and names it. That can also be a field that `scm` does not know and cannot send. If nothing would change, nothing is sent.

## Secret references

A secret reference has the name of a secret in AWS Secrets Manager, Azure Key Vault or HashiCorp Vault, and what the gateway needs to sign in there. An integration can use it in the place of a key, so that the key never passes through `scm`.

```sh
scm airs gateway secret-references list --manager-type aws_sm
scm airs gateway secret-references create --file reference.yaml --dry-run
scm airs gateway secret-references update model-keys --secret-path lab/models-2 --dry-run
scm airs gateway secret-references delete model-keys --dry-run
```

A new one needs a file, because the sign-in is a secret:

```yaml
name: Model keys
slug: model-keys
manager_type: aws_sm
secret_path: lab/models
secret_key: openai
auth_config:
  aws_auth_type: assumedRole
  aws_role_arn: arn:aws:iam::123456789012:role/gateway
  aws_region: eu-central-1
allowed_workspaces: [web]
```

- **`manager_type`** is `aws_sm`, `azure_kv` or `hashicorp_vault`. It cannot change later, and neither can `slug`. `scm airs gateway secret-references create --help` lists what `auth_config` needs for each way to sign in.
- **`secret_path`** is the name of the secret in the vault, and **`secret_key`** that of one value in it. They are names, so `scm` shows and exports them.
- **`auth_config`** is never shown. JSON output has `[redacted]` in its place, `pretty` and `table` leave it out, and so does an export. To import into another tenant, put it into the file, and also the workspaces of that tenant.
- **`list` leaves out** the description, the path and who can use the reference. `get` shows the first two and whether every workspace can use it. If only some can, it names them only if the service does, and no known answer has them.
- `scm` does not look whether the secret is there.

### Use one in an integration

Name the reference in the file of an [integration](#integrations) or an [MCP integration](#mcp-integrations):

```yaml
name: Lab models
slug: lab-models
ai_provider_id: 11111111-2222-4333-8444-555555555555
secret_mappings:
  - target_field: key
    secret_reference_id: 22222222-3333-4444-8555-666666666666
```

`target_field` is the field that gets the value, and `secret_reference_id` is the ID that `list` shows. `secret_key` can be there too, for a secret with several values.

### Change the sign-in or the workspaces

`scm` sends back all that it can read, and refuses a change that could lose the rest:

- **If the service shows only a mask in `auth_config`,** also a change of the description needs the sign-in again. Use `update --file` with `auth_config`. What the service shows, such as the region, can stay out of the file. For another way to sign in, the file needs all of `auth_config`. A way or a setting that `create` would refuse is refused here too, unless the service itself shows it.
- **If not every workspace can use the reference,** the service need not show which ones can. Then every change has to name them again.

```sh
scm airs gateway secret-references update model-keys --allowed-workspace web --allowed-workspace lab --dry-run
scm airs gateway secret-references update model-keys --allow-all-workspaces true --dry-run
```

`--allowed-workspace` takes a name, a slug or a UUID. The workspaces that you give take the place of all that could use it before, and `scm` says who that was, also with `--dry-run`.

If every workspace can use a reference, `allowed_workspaces: []` in a file ends that, and then none can. If only some can, `scm` refuses `[]`: the service has no request that takes the reference away from all of them. Name at least one that may use it, or delete the reference.

## Providers

A provider is what one workspace uses of an [integration](#integrations), with limits and an expiry of its own.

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

## Configs

A config says how the gateway handles requests: which providers get them, when it tries again and what it caches.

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

- **`update` only changes the name.** The config and the `status` are changed with `import`, which finds the config by its name. So the file always needs the name, and also the ID if several configs share it.
- **What the file leaves out stays, and null takes a setting away:** `retry: null` removes `retry`. A list is the exception: the one in the file takes the place of the whole list, so write down all targets. To take an entry out of a list, leave it out: null in a list is refused. In a new config, a setting with null is left out.
- **The service makes the slug.**
- **`status` cannot be set for a new config.** The vendor does not say which values there are. If the file has another than `active`, `create` and `import` refuse to make a new config from it.
- **`scm` checks only what the vendor describes in a config** before it sends it. The service may refuse more.

### Secrets in a config

A config can have secrets anywhere: an `api_key`, a header, a service account. So `scm` hides every text in it, with every `--output`, except the values of `mode`, `model` and `provider`, and those of `name`, `default` and `then` unless they look like a key. So you can see which target a condition leads to, but not what it compares, nor the guardrails. A `virtual_key` is hidden too, because no document says whether it is a name or the key itself. Numbers and names of settings are shown.

- **A change sends the whole config back,** with the secrets that `scm` read.
- **If the service shows only a mask,** such as `ab****yz`, no change is possible until `import` has a file with the real value.
- **If a target in your file lacks something hidden** that a target in the config has, `import` refuses the file and names it. Put it in, or null if this target has none.
- **An export names providers.** They have to exist in the workspace that you import it to, and `scm` does not look.
- If the service sends a config that `scm` cannot read as an object, the command fails and does not show it.

### Versions of a config

`list-versions` shows every version that the service has of one config, in the order in which it sends them. JSON has the config of each. An old version can still have the secrets of that time, and they are hidden in the same way. The vendor does not say what makes a new version. `scm` sends nothing if nothing changes.

## Guardrails

A guardrail says what the gateway checks in a request or in its answer, and what it does if a check fails. `guardrails` has those of a workspace, and [`admin-guardrails`](#guardrails-of-the-whole-tenant) those of the whole tenant. `guardrail-checks` shows what there is to check. That catalog belongs to the whole tenant, so it has no `--workspace`, and the service account needs access at the root of the tenant to read it.

```sh
scm airs gateway guardrail-checks list
scm airs gateway guardrail-checks get default.contains --output json
scm airs gateway guardrails list --workspace web
scm airs gateway guardrails get breakwater --workspace web
scm airs gateway guardrails create --workspace web --file guardrail.yaml --dry-run
scm airs gateway guardrails update breakwater --workspace web --name "Outer breakwater"
scm airs gateway guardrails import --workspace web --file guardrail.yaml --dry-run
scm airs gateway guardrails delete breakwater --workspace web --dry-run
```

The file for `create` and for `import` has the name, the checks and the actions. The `id` of a check is the one that `guardrail-checks list` shows, and `get` shows its parameters:

```yaml
name: Breakwater
checks:
  - id: default.contains
    name: No code names
    parameters:
      operator: none
      words: [albatross, petrel]
actions:
  deny: true
```

- **The target cannot change later.** It is `llm`, for requests to models, unless you say `mcp_tools`, for calls of the tools of MCP servers. One for models needs `checks` and `actions`, so it needs a file. One for MCP tools does not: `create --name Lock --target mcp_tools` is enough.
- **`update` only changes the name.** Checks and actions are changed with `import`, which finds the guardrail by its name. So the file always needs the name, and also the ID if several guardrails share it.
- **The list of checks in the file is the whole list.** A check that is not in it is removed. To keep the checks as they are, leave out `checks`. To turn one off, give it `is_enabled: false`. The service takes no empty list, so the last check cannot be removed.
- **What the file leaves out of `actions` stays.** `on_success: null` or `on_fail: null` takes the feedback away. `deny` and `async` are true or false. The service leaves them out if nobody has set them, and then they are off.
- **The service reports `sequential` and `soft_deny_200` in the actions,** but the vendor does not say whether a change takes them. If one is on, `scm` sends it back with every change, and fails if it is off afterwards. To turn it off, set it to false or null. One that is off already is not sent.
- **`scm` refuses a field that it does not know,** in the actions if the guardrail does not have it already, and in a check always, because it cannot send it.
- **The service makes the slug.**

### Secrets in a guardrail

A check can have secrets in its parameters, such as the headers of a webhook or the credentials of another service. `scm` shows the ID and the name of each check, whether it is enabled, all numbers and booleans, and the parameters that the vendor describes as something harmless for this check, such as words, models, categories, profiles and a regular expression. Every other text is `[redacted]`. So is a word, an expression or an address in which something looks like a key: 16 or more letters, digits, `-` or `_` in a row, with at least one letter and one digit. That also hides a word such as `internal-codename-2026`. In the path of an address, 8 such characters with a digit are enough, or 20 without one.

- **A change sends all checks and actions back,** with the secrets that `scm` read.
- **If a check in your file lacks something hidden** that this check has in the guardrail, `import` refuses the file and names it. Put it in, or null if it is to go. In a list, such as `words`, this holds for each hidden entry: put them all in, or null for the whole list. To take out a single one that you do not know, import null first and then the new list. `scm` knows a check by its `id` and its `name`. If you give it another name, it is taken for any check with the same `id` that is no longer there.
- **`import` also takes an export without `checks`.** Then you need not put the hidden texts in, and the checks stay as they are.

### MCP servers of a guardrail

A guardrail with the target `mcp_tools` checks nothing until it has an MCP server:

```sh
scm airs gateway guardrails list-mcp-servers lock --workspace web
scm airs gateway guardrails set-mcp-server lock --workspace web --mcp-server search-tools --run-on input
scm airs gateway guardrails list-mcp-servers lock --workspace web --output json > servers.json
scm airs gateway guardrails sync-mcp-servers lock --workspace web --file servers.json --dry-run
```

- **`set-mcp-server` adds one server or changes how the guardrail looks at it.** The others stay as they are, and so does what no flag names. A new server is checked in both directions, `input` and `output`, and with all of its tools.
- **`sync-mcp-servers` replaces the whole list.** A server that is not in the file is removed, and `[]` removes all. The service does not say how many there are, so one that it left out of the list would go too, and `scm` says so.
- **A server** is named by its name, slug or ID, also in the file. `scm` does not look whether an ID exists.
- **`capability_ids`** are the tools. An empty list means every tool of the server, which is also what `--all-capabilities` sets.
- **It asks first** if a server is removed, or if the guardrail then looks at fewer tools or only in one direction. What is taken away comes first.
- Before and after its one request, `scm` reads the list again, as for [the lists of an integration](#what-these-changes-check).

### Guardrails of the whole tenant

`admin-guardrails` manages the guardrails of the whole tenant. Use `guardrails` if you work in one workspace: a grant on that workspace is enough. Use `admin-guardrails` for a guardrail that is not for one workspace alone: the service account then needs a grant at the root of the tenant.

```sh
scm airs gateway admin-guardrails list
scm airs gateway admin-guardrails list --in-workspace web
scm airs gateway admin-guardrails get "Harbour rules" --output json
scm airs gateway admin-guardrails create --file guardrail.yaml --dry-run
scm airs gateway admin-guardrails list-mcp-servers "Tool rules"
```

The file, the checks, the actions and [the rules for secrets](#secrets-in-a-guardrail) are the same. This is different:

- **There is no `--workspace`.** `list --in-workspace` asks the service for the guardrails of one workspace. The vendor does not say whether that leaves out those that are for every workspace, nor whether a guardrail of one kind shows up in the list of the other. On the one tenant where `scm` looked, none did, and the service refused `--in-workspace` with HTTP 403 although `list` alone worked. Then use `guardrails list --workspace`.
- **A new one is for the whole tenant,** unless the file has the ID of a workspace as `workspace_id`. That cannot change later.
- **A new one may not check anything yet.** The vendor says that the guardrails in the settings of the tenant, in Strata Cloud Manager, check every request. Look there whether yours is among them.
- **`list` does not show** the checks, the actions and the MCP servers. `get` and `export` do.
- **If the list cannot be read,** a command with the ID of a guardrail still works, but `import` does not. So you cannot change checks and actions then.
- **A file of `guardrails` has a `workspace_id`,** and `admin-guardrails import` creates what is new for that workspace. Set it to null for the whole tenant. Run the import with `--dry-run` first: if it says `would create` for a guardrail that is there already, it would make a second one. The other way round, `guardrails import` takes the workspace from `--workspace`.
- **An MCP server is named only by its ID,** because it belongs to a workspace and the guardrail does not say which. `sync-mcp-servers` removes every server that is not in the file, whichever workspace it belongs to.

## API keys

A program or a person needs an API key of the gateway to send requests to models. `service-api-keys` has the keys of programs, and `user-api-keys` those of people. Both have the same commands.

```sh
scm airs gateway service-api-keys list --workspace web
scm airs gateway service-api-keys create --workspace web --name night-jobs --scope completions.write --secret-output night-jobs.key
scm airs gateway user-api-keys create --workspace web --name ana --user-id <uuid> --scope completions.write --secret-output ana.key
scm airs gateway service-api-keys update night-jobs --workspace web --expires-at 2027-06-30T00:00:00Z --dry-run
scm airs gateway service-api-keys rotate night-jobs --workspace web --transition 2h --secret-output night-jobs-2.key
scm airs gateway service-api-keys reset-usage night-jobs --workspace web --dry-run
scm airs gateway service-api-keys delete night-jobs --workspace web --dry-run
```

- **The key is only in the file of `--secret-output`,** which is new and which only you can read. The service shows it once, and `scm` never prints it. If the file cannot be made, nothing is sent.
- **If the key is lost,** because the answer did not come or the disk is full, the error says so. Look with `list` whether the key is there, and give it another value with `rotate`.
- **`masked_key`** tells one key from another. It is not the key.
- **Scopes** say what a key may do. Known ones are `agents.invoke`, `completions.write`, `logs.write`, `mcp.invoke` and `prompts.render`. There may be others, so `scm` passes on what you type. Everybody who has the key gets what you add. `--scope` can be repeated, and takes the place of all scopes that the key has.
- **`list` shows `status` and `expires_at`,** because a key that is expired or `exhausted` stays in the list.

### Limits and defaults

These need a file, for `create --file` and for `import`:

```yaml
name: night-jobs
scopes: [completions.write]
usage_limits:
  type: tokens
  credit_limit: 200000
  alert_threshold: 150000
  periodic_reset: monthly
rate_limits:
  - {type: requests, unit: rpm, value: 60}
alert_emails: [ops@example.com]
defaults:
  config_id: <id>
  metadata: {team: search}
```

- **`import` changes keys that are there** and creates none, because one file could not take the keys of many. What the file leaves out stays, null takes a setting away, and a list takes the place of the whole list.
- **Units:** `type: tokens` counts tokens. For `type: cost`, no document says whether `credit_limit` is in cents or dollars, so try it with a small one. A rate limit is for `requests` or `tokens`, and its unit is `rps`, `rpm`, `rph`, `rpd` or `rpw`: per second, minute, hour, day or week.
- **`next_usage_reset_at` and `next_rotation_at`** say what happens next. The service moves them on by itself. It also lets you set them, but `scm` cannot do that yet: it shows them, and refuses a file with a time that the key does not have. Remove the field then. A time that is over, as in an old export, does no harm if the period is beside it.
- **`config_id`** has to be that of a config in the same workspace. `scm` does not look.
- **`metadata`** is shown as it is, so do not put anything private in it. Only a text that looks like a key is hidden.
- **A key with `allowed_ips`** cannot be changed with `scm`, which cannot send that limit back. Change it in Strata Cloud Manager. `rotate` and `delete` still work.
- **`rotation_policy`** may not be shown by the service. Then `scm` cannot tell whether it took it, and exits with 1. If a key has one that you cannot see, look at it in Strata Cloud Manager after a change.

### Give a key a new value

`rotate` asks first, and makes a new value. The old one keeps working for the time of `--transition`, so that you can put the new one everywhere. Give the unit: `30m`, `2h` or `7d`, and at least 30 minutes. A number alone is refused. Without the flag, the service chooses how long. The output says until when the old value works, in UTC, or that the service did not say it.

If the answer is lost, the old value may stop working soon, and nobody has the new one: run `rotate` again. Otherwise, wait with another `rotate` until the time is over. Nobody says what happens to an old value that still works then. Limits, scopes and the expiry stay as they are.

### Count the usage from zero again

`reset-usage` tells the service to do so once. It asks first, because a key whose limit was used up then works again. The service takes it only as a change of the key, so `scm` sends back all that it shows of the key, and looks afterwards whether that is still there. As with every change, a `rotation_policy` or `defaults.allow_config_override` that you cannot see could get lost.

## Usage limits and rate limits

A usage limit is a budget of a workspace, in tokens or in money. A rate limit says how many requests or tokens it may use in a minute, an hour, a day or a week. Both have conditions, and are for whatever fits them, such as the requests of one team.

An API key, a provider and the access of a workspace to an integration can have `usage_limits` and `rate_limits` of their own. Those belong to that one thing, and you set them there. Nobody says which counts first if several fit.

```sh
scm airs gateway usage-limits list --workspace web
scm airs gateway usage-limits create --workspace web --file budget.yaml --dry-run
scm airs gateway usage-limits update "Ferry budget" --workspace web --credit-limit 300000.5
scm airs gateway usage-limits delete "Ferry budget" --workspace web --dry-run
scm airs gateway rate-limits create --workspace web --file pace.yaml
scm airs gateway rate-limits update "Harbour pace" --workspace web --value 90
scm airs gateway rate-limits export --workspace web --to-file pace.yaml
```

A new limit needs a file. This is a budget:

```yaml
name: Ferry budget
type: tokens
credit_limit: 250000
alert_threshold: 200000
periodic_reset: monthly
conditions:
  - {key: metadata.team, value: ferries}
group_by:
  - {key: api_key}
```

And this is a rate limit:

```yaml
name: Harbour pace
type: requests
unit: rpm
value: 60
target: llm
conditions:
  - {key: model, value: [model-a, model-b]}
group_by:
  - {key: metadata.crew}
```

- **`conditions`** say what the limit is for. A `value` can be a list, of which one is enough, and `excludes` takes something out. Nobody says whether all conditions have to fit or one is enough. Known keys are `api_key`, `virtual_key`, `provider`, `config`, `prompt`, `model`, `workspace_id` and `metadata.<name>`, and for MCP servers `mcp_server` and `mcp_tool`. For `api_key`, give the ID of a key and never the key itself. `scm` does not look whether what you name is there.
- **`*` is every value.** If no condition leaves anything out, the limit is for everything in the workspace. `scm` says so, also with `--dry-run`, so look there first. Name the workspace by its UUID in a condition for `workspace_id`: with anything else, `scm` says that it cannot tell which one is meant.
- **`group_by`** says what is counted by itself. With `api_key`, every key has the whole limit for itself.
- **Cents or dollars:** for `type: cost`, no document says which of them `credit_limit` is in. The costs in [telemetry](gateway-telemetry.md) are in cents. Try it with a small one.
- **Numbers** can have decimals, such as `12.5`. A flag takes neither an exponent nor a comma, and at most 15 digits.
- **The count starts from zero again** each month or week with `periodic_reset`, or after a number of days with `periodic_reset_days`. Without either, it never does by itself. `update --periodic-reset-days` takes the place of `periodic_reset`, and the other way round. A new limit cannot have `periodic_reset_days` or a `description`: set them with `update` afterwards.
- **`type`, `group_by` and `target` cannot change later.** Make a new limit and delete the old one.
- **`update --file`** takes what a flag cannot say, and only what should change. The list of `conditions` takes the place of the whole list, and null takes a threshold or a period away.
- **To use an export in another workspace,** look at its conditions first: they have the IDs of the workspace that it comes from. A limit that is only for another workspace is refused. A new limit takes no `description` and no `periodic_reset_days`, so remove them from the file too. For a usage limit, set them afterwards with `update`. A rate limit takes no description at all.

### See who has used how much

```sh
scm airs gateway usage-limits list-entities "Ferry budget" --workspace web --status exhausted
scm airs gateway usage-limits reset-entity "Ferry budget" --workspace web --entity <ID> --dry-run
```

An entity is whatever the limit counts by itself: one API key, or one person. `list-entities` shows its ID, its value key, which says what it is, what it has used, in the unit of `credit_limit`, and its status. The value key can have a name or an email address in it, so be careful where you paste it.

`reset-entity` starts to count one entity from zero again. It asks first, and names the entity by its ID, with what it has used. Its value key is `[hidden]` there. What was used is then forgotten, and an entity that had used up the limit can most likely go on. Afterwards `scm` looks whether the usage is lower. If the answer is lost, look with `list-entities` before you try again.

### Before you change a limit

- **A lower `credit_limit`** probably stops whoever has used more at once.
- **A higher one:** nobody says whether whoever has used up the limit can go on at once. Look with `list-entities --status exhausted`.

## MCP integrations

An MCP integration is an MCP server outside that the gateway can reach, with what it takes to sign in there. A workspace uses it through an [MCP server](#mcp-servers) of its own.

```sh
scm airs gateway mcp-integrations list
scm airs gateway mcp-integrations create --name "Ticket tools" --slug tickets --url https://tickets.example/mcp --auth-type none --transport http --dry-run
scm airs gateway mcp-integrations update tickets --description "Tools of the help desk"
scm airs gateway mcp-integrations show-metadata tickets
scm airs gateway mcp-integrations delete tickets --dry-run
```

- **`--auth-type`** says how the gateway signs in at the server: `none`, `headers` or `oauth_auto`. **`--transport`** is `http` or `sse`. `scm` sends any other text as it is, because the service itself reports more.
- **`headers` needs a file,** because a header is mostly a secret. Without a header or a name in `secret_mappings`, `scm` refuses it. `none` and `oauth_auto` do not:

```yaml
name: Ticket tools
slug: tickets
url: https://tickets.example/mcp
auth_type: headers
transport: http
configurations:
  custom_headers:
    X-Desk-Key: put-the-key-here
```

- **With `workspace_id` in the file,** the integration belongs to that workspace alone. Neither that nor `slug` can change later.
- **An address with a key in it** belongs in a file too. If the path of an address looks as if it had one, `scm` shows `[redacted]` in its place, and `--url` does not take it. That can also be a harmless word with 8 or more characters and a digit, such as `tickets-2024`.
- **To remove something with `update --file`,** give null for it, as for [integrations](#integrations).
- The meaning of `AB01` is the same [as for integrations](#when-an-integration-is-refused).

A change sends all that `scm` can read back. It is refused if it could lose a secret that the service does not show: a mask, a header without its value, headers that are missing although `auth_type` is `headers`, or an OAuth client without its secret. Put the secret in a file and use `update --file`. If the OAuth client has no secret, or a header has no value, say so with null:

```yaml
description: Tools of the help desk
configurations:
  client_secret: null
```

The error names the place. A tenant can have the settings of an OAuth client in an object of their own, and then the secret or the null belongs there too:

```yaml
configurations:
  oauth_client_credentials:
    client_secret: null
```

Null for `custom_headers`, or for `headers` if your tenant calls them so, says that there are no headers. If you use the name that your tenant does not use, `scm` refuses the change and names the other one.

In `configurations`, `scm` shows the names of headers, the IDs of OAuth clients and the addresses of the identity provider, and hides everything else.

### Choose which workspaces may use it

`list-workspaces` and `set-workspaces` work [as for integrations](#choose-who-may-use-it), but there are no limits and no default provider:

```sh
scm airs gateway mcp-integrations list-workspaces tickets
scm airs gateway mcp-integrations set-workspaces tickets --enable web --dry-run
scm airs gateway mcp-integrations set-workspaces tickets --global-access false --dry-run
```

Global access that nobody has set yet works in the same way too.

### Choose what the gateway lets through

The gateway asks the server what it offers: tools, prompts, resources, and templates for resources. These are its capabilities. Save the list, change `enabled`, and send it:

```sh
scm airs gateway mcp-integrations list-capabilities tickets --output json > capabilities.json
scm airs gateway mcp-integrations set-capabilities tickets --file capabilities.json --dry-run
```

A file can also have only what is to change:

```yaml
- type: tool
  name: close-ticket
  enabled: false
```

- **Only what is different is sent.** What is not in the file stays as it is. If something gets disabled, `scm` asks first.
- **You cannot add or remove one.** The server says what it offers. A template for resources cannot be changed. If a server has two of one type with the same name, neither can be.
- **If the service counts more than it lists,** `scm` says so. It may leave out those that are disabled, and `scm` cannot enable one that it does not see.
- **More than 100 do not work yet.** `scm` cannot ask for the rest, so both commands fail with both numbers. They also fail if the service does not say how many there are.
- `scm` reads the list before and after, [as for the lists of an integration](#what-these-changes-check).

`show-metadata` shows the name and the version of the server, and when the gateway last asked it. If the gateway has never reached the server, that can fail. `list --output json` may then show more under `metadata`.

**Do not trust these texts.** Whoever runs the server chooses the names, descriptions and instructions. `scm` hides what looks like a secret in them, such as a word with 16 or more letters and digits.

## MCP servers

An MCP server is the use of one [MCP integration](#mcp-integrations) in one workspace.

```sh
scm airs gateway mcp-servers list --workspace web
scm airs gateway mcp-servers create --workspace web --name "Help desk" --integration tickets --dry-run
scm airs gateway mcp-servers test "Help desk" --workspace web
scm airs gateway mcp-servers update "Help desk" --workspace web --description "Tickets of the web shop"
scm airs gateway mcp-servers export --workspace web --to-file servers.yaml
scm airs gateway mcp-servers delete "Help desk" --workspace web --dry-run
```

- **The workspace has to be allowed to use the integration.** `mcp-integrations list-workspaces` shows that, and `mcp-integrations set-workspaces` changes it. If it is not, `create` fails with the code `AB03`, and the error names the command.
- **`--integration`** takes the name, the slug or the ID. For a name or a slug, `scm` looks at the integrations of the tenant, which your service account may not be allowed to. The ID always works. In a file, `mcp_integration_id` has it.
- **`slug` and the integration cannot change later.** Tags are only in a file.
- **The settings of the integration are hidden** as a whole. `mcp-integrations get` shows what is open in them.
- **`test`** lets the gateway contact the server outside. The exit code is 1 unless the service says that it worked. The report is shown then too. `scm` hides the secrets of the integration in it, if your service account may read the integration. If that fails for another reason, such as an error of the service, `scm` does not start the test, and `list-capabilities` and `set-capabilities` fail too.

### Choose what a workspace may use of a server

`list-capabilities` and `set-capabilities` work [as for MCP integrations](#choose-what-the-gateway-lets-through), but only for this workspace, and with more than 100 too:

```sh
scm airs gateway mcp-servers list-capabilities "Help desk" --workspace web --output json > capabilities.json
scm airs gateway mcp-servers set-capabilities "Help desk" --workspace web --file capabilities.json --dry-run
```

`integration_enabled` says whether the integration lets it through. Nobody says whether one that is disabled there can be used here. If you enable such a one, `scm` tells you.

### Choose who may use a server

```sh
scm airs gateway mcp-servers list-users "Help desk" --workspace web --output json > users.json
scm airs gateway mcp-servers set-users "Help desk" --workspace web --file users.json --dry-run
```

The list has the default and the users. A file can also have only what is to change:

```yaml
default_user_access: deny
user_access:
  - user_id: 7d1f3c52-0b64-4e0a-9a35-2f6c8e41b790
    enabled: true
```

- **`default_user_access`** is `allow` or `deny`. It is for everybody without a setting of their own, for whom `has_override` is false.
- **Only `user_id` and `enabled` count.** So you can use an older list again, or that of another server. If `enabled` is null, the user keeps the setting.
- **Who is not in the file keeps their setting.** Nothing can take a setting away again, so that somebody follows the default.
- **If you change the default,** leave out of the file whoever is to follow it. Whoever is in the file with another access gets a setting of their own.
- **If the service does not say who has a setting of their own,** a message says that a change could lose some. If `scm` sees afterwards that one is gone, the command exits with 1.
- **If somebody loses access,** `scm` asks first. Nobody says whether their connections end then. To be sure, use `disconnect`.
- **The list has the names of people.** Be careful where you save it. In messages, `scm` uses only their IDs.

### Look at connections and end them

```sh
scm airs gateway mcp-servers list-connections "Help desk" --workspace web
scm airs gateway mcp-servers disconnect "Help desk" --workspace web --user 7d1f3c52-0b64-4e0a-9a35-2f6c8e41b790 --dry-run
scm airs gateway mcp-servers disconnect "Help desk" --workspace web --all-users --dry-run
```

`disconnect` needs `--user` or `--all-users`. It says how many connections end, and asks first. Whoever is disconnected can sign in again: to keep somebody out, use `set-users` first. Afterwards `scm` looks whether the connections are gone.

- **`--all-users`** is about every user in the list. `scm` sends one request for each, and stops if one fails. The error then says how many were done.
- **The list may not have everybody.** The vendor's documents say that some credentials get only their own connections, and nothing about the kind that `scm` uses.
- **A connection with `connected: false`** counts as ended. `disconnect` leaves it alone, so it can stay in the list.

## Deployments

A deployment is a gateway that you run yourself.

```sh
scm airs gateway deployments list
scm airs gateway deployments create --name harbor --type production --gateway-base-url https://gw.example.com --allowed-workspace web --secret-output harbor.json
scm airs gateway deployments update harbor --allowed-workspace web --allowed-workspace search --dry-run
scm airs gateway deployments ping harbor
scm airs gateway deployments rotate-credentials harbor --secret-output harbor-2.json
scm airs gateway deployments delete harbor --dry-run
```

- **The credentials are only in the file of `--secret-output`,** which is new and which only you can read. The service shows them once, and `scm` never prints them. If the file cannot be made, nothing is sent. It is JSON:

    ```json
    {
      "id": "…",
      "client_auth": "…",
      "credentials": { "username": "…", "password": "…" }
    }
    ```

- **`credentials`** comes only if your tenant has registry credentials, as the vendor's documents say. If the password does not come, or the service masks it, a message says so, and the command does not fail. A password that is masked in part, such as `ab****yz`, is not in the file.
- **If `client_auth` is lost,** because the answer did not come, the service masked it or the disk is full, the error says so. Look with `list` whether the deployment is there, and use `rotate-credentials`.
- **`ping`** shows what the service says about both directions, and exits with 1 unless the status is `healthy`.
- **The first active deployment** of a tenant always becomes the default one, as the vendor's documents say.
- **Other settings** need a file: `deployment_config`, `tags`, and the rest of `auth_settings`. What the file leaves out stays, and null takes a tag, all tags or `deployment_config` away.
- **`export` and `import`:** the file has no credentials, so `import` changes deployments that are there and creates none.

### Choose which workspaces a deployment serves

`--allowed-workspace` takes the name, the slug or the UUID of a workspace, once for each. A file can have the same in `auth_settings.workspaces_allowed`. The list takes the place of the whole list: `scm` names each workspace that the change takes away, also with `--dry-run`, and looks afterwards whether it is gone. The AI Gateway lists only active workspaces that your service account may use. You can name any other one, such as an archived one, only if the deployment has it already, and only by its UUID or by the slug that `get` shows.

**A deployment without a list serves every workspace,** as the vendor's documents say, also a new one that you create without `--allowed-workspace`. So `scm` refuses a change that would leave the list empty.

`update --allow-all-workspaces true` lets every workspace in. `create` does not take it. You cannot give it together with a list. A list that is there already stays and is sent too: `scm` says so, and nobody says which of the two counts.

`auth_settings.jwt_sub_workspace_mapping` lets in every subject and workspace that it names, whatever the lists say. To take one of them away, set its entry in the mapping to null in the same file.

### What stops a change of a deployment

`scm` sends back all that it can, reads the deployment again, and exits with 1 if something is different that you did not name. If the deployment has a limit that `scm` cannot send back, such as `allowed_ips`, it refuses the change and new credentials too. It does the same if the deployment uses the private link proxy and shows no `private_link_endpoint`: the vendor's documents say that `gateway_base_url` is then not the real address, which the change could overwrite. The same goes for a deployment with an empty `workspaces_allowed` that names some in `workspaces` and does not have `allow_all_workspaces`: it is not clear whom it serves. Use Strata Cloud Manager then.

Nobody says what becomes of the default deployment when you make another one the default, so look at both afterwards.

### Give a deployment new credentials

`rotate-credentials` asks first, and makes a new `client_auth`. The vendor's documents say nothing of the password: if the service sends one, it is in the file too. Nobody says how long the old ones still work, so be ready to give the gateway the new ones at once. If the answer is lost, the old ones may have stopped: run the command again.

### Before you delete a deployment

`delete` archives the deployment and does not erase it. `list` may still show it. Nobody says whether the gateway can still connect then, or whether the deployment can come back. If there is a new one of the same name, use the ID.

## Organisation

The organisation is your tenant as the AI Gateway knows it. There is exactly one, so these commands take no name.

```sh
scm airs gateway organisation get
scm airs gateway organisation update --name "Harbour works"
```

- **Only the name can change.** `scm` looks afterwards whether everything else is as before. A file for `update` or `import` with another `id`, `disable_portkey_gateway` or `settings`, or with a field that `scm` does not know, is refused. What the service sets by itself, such as `subscription`, `benefits` and the times, is ignored there.
- **The settings of the organisation are never shown,** because they can have secrets. Output has `[redacted]` in their place, and an export leaves them out.
- **A part can be missing,** such as `subscription`: it comes from a second request, which the service may refuse to your service account. If that request fails in another way, the command fails too.

## Auth settings

They decide who can sign in to the AI Gateway of the whole tenant: `auth_settings` has what the gateway needs of your identity provider, `domains` lists the domains whose people can sign in, and with `scim_token` the identity provider manages the accounts.

**A wrong value can lock people out, and `scm` too.** Then no command can undo it. So look at a dry run first, and have somebody at hand who can still sign in to Strata Cloud Manager.

```sh
scm airs gateway auth-settings get
scm airs gateway auth-settings update --domain harbour.example --domain pier.example --dry-run
scm airs gateway auth-settings update --domain harbour.example --domain pier.example
scm airs gateway auth-settings update --scim-token-file new-token
```

- **`update` and `import` ask first** and name what changes. No other `update` does. `--force` does not ask, and without a terminal nothing works without it.
- **The domains that you give take the place of the whole list.** Nobody says what a list without a domain means, everybody or nobody.
- **Secrets are never shown.** A new one comes from a file or from standard input, never from a flag.
- **Everything else in `auth_settings`** needs a file. What the file leaves out stays:

    ```yaml
    auth_settings:
      issuer: https://login.harbour.example
    ```

- **If the answer is lost, or if `scm` cannot read the settings afterwards,** people may be locked out already. The error says so. Do not repeat the command before you know.

### When a change of the auth settings is refused

`scm` sends everything back, and refuses a change if the service shows only a mask or nothing for `domains`, `auth_settings`, `scim_token` or the client secret. The same holds for a secret deeper in `auth_settings`, such as a password, that comes as a mask or as null. The error names what is missing. Give that value too, or say in a file that there is none:

```yaml
domains: [harbour.example, pier.example]
scim_token: null
auth_settings:
  client_secret: null
```

An empty text means the same as null. For `domains`, `auth_settings`, `scim_token` and the client secret, either is an error if the service has something there, also if it shows only a mask, because no request can take it away.

**For a secret deeper in `auth_settings`, null or an empty text is sent as it is and can erase the secret,** also if the service shows a mask. Write it only if there should be none.

An export leaves out `domains`, `auth_settings` and each secret that the service shows as null or empty. So `import` stops a change until you add them to the file, or say with null that there is none.

### When a change of the auth settings is not what you asked for

After a change, `scm` reads the settings again. It exits with 1 if something is another value or gone, or if the service did not take a new setting. It cannot tell whether a new secret was saved if the service shows a mask, or never showed that secret. The same goes for a new text that looks like a key, such as a client ID: if the service does not show it afterwards, that is no error. So look with `get`, and test the sign-in after you change one.

## Plugins

A plugin has the credentials of a third party that the gateway works with. It has no name, only an ID.

```sh
scm airs gateway plugins list
scm airs gateway plugins get 7d0c5a52-93f1-4e0b-8a53-5f1f0f0e6b11
scm airs gateway plugins create --file plugin.yaml --dry-run
```

```yaml
integration_id: 2b8e6c0e-41a7-4a5e-9f57-0d1b6a7c3e21
credentials:
  api_key: …
```

**Nothing can delete or change a plugin afterwards.** So `scm` refuses a second one for the same integration, and also if it cannot tell for which integration a plugin is. If the answer to `create` is lost, look with `list` before you try again. The credentials are never shown.

## Audit logs

`audit-logs list` shows who managed what in the gateway of the whole tenant: each request to its administration, also those that only read something.

```sh
scm airs gateway audit-logs list --start 2026-04-01T00:00:00Z --end 2026-04-02T00:00:00Z
scm airs gateway audit-logs list --start 2026-04-01T08:00:00+02:00 --end 2026-04-01T18:00:00+02:00 --method DELETE --output json
```

- **`--start` and `--end`** are both required. A time needs an offset from UTC. Nobody knows how far back the entries go.
- **The output has data about people:** user IDs, which can be email addresses, network addresses and countries. Take care who gets it.
- **The bodies, headers and query parameters of requests are never shown,** because they can have secrets in them. `[redacted]` in `request_body`, `request_headers` or `query_params` says that there was something, and no flag shows it. A field that `scm` does not know is hidden in the same way, and so are the query of an address and what looks like a key in it. That can also be a long name or slug with a digit; the slugs that the service makes, such as `ws-harbou-4f2a9c`, stay.
- **`--user-id`, `--method` and `--action`** choose entries. A request with the method `GET` only read something. `scm` reads every entry of the window for that, and says how many there were. The service leaves the action of most entries empty, so `--action` finds few.
- **`--limit`** is the number of entries to show, 100 unless given, and `--all` shows every one. They come in the order of the service, which need not be the newest first.

`pretty` and `table` show the most important fields. `--output json` also has the IDs of the request, the workspace and the tenant.

### When entries are missing

`scm` reads the list page by page, and fails instead of showing a part of it as the whole. If the error says that an item may be missing, the list changed while `scm` read it: try again, or use an `--end` that is over. If it says that an answer was too large, use a shorter window. With `--limit`, a message says that there may be more entries, and `--quiet` hides it.
