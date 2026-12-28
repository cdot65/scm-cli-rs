---
title: AI model security
description: How to scan models with Prisma AIRS AI model security, see which were scanned, manage its security groups with their rules, and list the rules for models and skills.
---

# AI model security

Prisma AIRS checks AI models before you use them. The commands for that are in `scm airs supplychain`, beside those for [the skills of AI agents](supplychain.md). They use the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

There is a new form for every command that prisma-airs-cli has for this. The [migration page](migration.md#ai-model-security) lists what differs.

:::note[Tried with one real tenant]

On 2026-12-27, every command on this page worked with one tenant: a scan of a small public model from Hugging Face with its results and labels, a security group and its rules, and `install`. Files with more settings, models from other sources and scans that find malware were not tried. The commands use the `apps` endpoint of the tenant, although the published API names another host.

:::

| What | Commands |
|---|---|
| [Rules](#rules), for models and skills | `rules` |
| [Security groups](#security-groups), each for models from one source | `model-groups`, `model-rule-instances` |
| [Scans of models](#scan-a-model) | `model-scans`, `model-scan-evaluations`, `model-scan-violations`, `model-scan-files`, `model-scan-label-keys`, `model-scan-label-values` |
| [Models that were scanned](#see-which-models-were-scanned) | `models`, `model-versions`, `model-version-files` |
| [The vendor's Python package](#install-the-vendors-package) | `install`, `pypi-auth` |

`groups` and `rule-instances` are something else: they are for [supply chain groups](supplychain.md#supply-chain-groups), which have rules for models from several sources and for skills. None of the commands on this page has `--workspace`, but those for supply chain groups do.

## Rules

```sh
scm airs supplychain rules list
scm airs supplychain rules list --artifact-type SKILL
scm airs supplychain rules list --source-type GITLAB
scm airs supplychain rules get <name>
```

A rule is one check, for models or for skills. The list has both kinds. Palo Alto Networks makes the rules, so you can only look at them. `get` also shows what to do if a model fails the rule, and which settings a group can change.

An empty list or object for those settings can also mean that the service did not say.

## Security groups

A security group is for models from one source. It has a state for each rule: switched off (`DISABLED`), or switched on, as `ALLOWING` or `BLOCKING`.

```sh
scm airs supplychain model-groups list
scm airs supplychain model-groups list --source-type S3 --source-type GCS
scm airs supplychain model-groups list --enabled-rule <rule-id>
scm airs supplychain model-groups get <name>
scm airs supplychain model-groups create --name lighthouse --source-type S3 --dry-run
scm airs supplychain model-groups update lighthouse --description "Models of the harbour team"
scm airs supplychain model-groups delete lighthouse
```

- `--source-type` and `--enabled-rule` can be repeated. The second takes the ID of a rule, which `rules list` shows.
- `update` changes the name and the description. It sends both each time, so if two people change a group at the same time, the last change wins.
- If two groups have the same name, use the ID.

:::warning[A security group is a part of a supply chain group]

If you create a security group here, the service also makes a [supply chain group](supplychain.md#supply-chain-groups) with the same name, which has rules for skills. `model-groups delete` does not delete that one. To delete both, use `scm airs supplychain groups delete <name>`.

The list here also has the members for models of every supply chain group.

:::

### Set the rules of a group

A new group gets the default settings of the rules, unless you create it with a file that says otherwise:

```yaml
name: lighthouse
source_type: S3
description: Models of the harbour team
rule_configurations:
  7c0d0000-0000-4000-8000-000000000001:
    state: BLOCKING
  7c0d0000-0000-4000-8000-000000000002:
    state: DISABLED
```

```sh
scm airs supplychain model-groups create --file lighthouse.yaml --dry-run
scm airs supplychain model-groups create --file lighthouse.yaml
```

Each rule is named by its ID. A rule can also have `field_values`, for the settings that `rules get` lists. Each is a list of texts:

```yaml
    state: BLOCKING
    field_values:
      approved_formats: [safetensors]
```

The names can be `approved_formats`, `approved_locations`, `approved_licenses`, `approved_org_models`, `denied_org_models` and `deny_orgs`. A field, a setting, a state or an ID that cannot be right is refused before anything is sent.

The service does not show these settings with the group. A file with exported groups would lack them, so there is no `export` and no `import`. `model-rule-instances` shows them.

### Change the rules of a group

For each rule, a group has a rule instance with the state and the values. The service makes them with the group, so you can only look at them and change them:

```sh
scm airs supplychain model-rule-instances list --model-group lighthouse
scm airs supplychain model-rule-instances list --model-group lighthouse --state DISABLED
scm airs supplychain model-rule-instances list --model-group lighthouse --rule-id <rule-id>
scm airs supplychain model-rule-instances list --model-group lighthouse --custom true
scm airs supplychain model-rule-instances get <id> --model-group lighthouse
scm airs supplychain model-rule-instances update <id> --model-group lighthouse --state BLOCKING --dry-run
```

`--model-group` takes the name or the ID of the group. A rule instance has no name of its own, so `get` and `update` take its ID, which `list` shows with the name of the rule. `--search` finds that name too. `--custom true` shows only the custom rules of your organisation, and `--custom false` only the others.

To change the values, give a file with those that should be different:

```yaml
field_values:
  approved_locations: [north-pier, south-pier]
  deny_orgs: []
```

```sh
scm airs supplychain model-rule-instances update <id> --model-group lighthouse --file values.yaml --dry-run
scm airs supplychain model-rule-instances update <id> --model-group lighthouse --file values.yaml
```

- A list in the file takes the place of the whole list. `[]` empties it.
- A list that the file does not name stays as it is, and so does the state. A file can have a `state` too.
- The names are those above, and `rules get` shows which ones a rule takes. A name or a value that cannot be right is refused before anything is changed.
- `scm` sends the state and all values each time, so if two people change the same rule instance at the same time, the last change wins. If the service does not say what they are now, or has something there that `scm` does not know, nothing is changed.

### Delete a group

`delete` asks first, and then requests the deletion. The group leaves the list, but `get` with its ID can still show it, and says so once the service has marked it as deleted. A group with that mark cannot be changed or deleted again, and neither can its rule instances be changed.

## Scan a model

:::warning[A scan can be billed]

Each `model-scans create` starts a new scan, also if you run the same command again. `--dry-run` shows what would be sent and starts none.

:::

```sh
scm airs supplychain model-scans create --model-uri s3://harbour/buoy.safetensors --model-group-id <group-id> --dry-run
scm airs supplychain model-scans create --model-uri s3://harbour/buoy.safetensors --model-group-id <group-id>
scm airs supplychain model-scans get <scan-id>
```

`--model-group-id` is the ID of the [security group](#security-groups) whose rules apply. `create --help` has the other flags, such as `--ignore-pattern`.

The service scans in the background. `create` shows the new scan with its ID, and the outcome is `PENDING` until `get` shows another:

| Outcome | Meaning |
|---|---|
| `ALLOWED` | The model may be used, as the group says |
| `BLOCKED` | The rules of the group do not let the model through |
| `ERROR` | The scan failed, so nothing is known about the model. `get` shows why |
| `PENDING` | Not finished |

A command that worked exits with 0, whatever the outcome is. Read the outcome in a script. An allowed model can still have failed a rule that is set to `ALLOWING`, so look at the number of failed rules too. A number that is `-`, or missing in JSON, was not sent by the service. It is not 0.

If the answer of the service is lost, nobody knows whether the scan was started. The error then says so. Look for it with `model-scans list` before you start another one.

### A model URI with a password

A model URI can have a user name, a password or a signed query. Other users of your machine can see a command line, so `--model-uri` refuses such a URI. Put it in a file that only you can read, or send it to standard input:

```yaml
model_uri: https://<user>:<password>@models.example.com/buoy.onnx
security_group_uuid: 7c0d0000-0000-4000-8000-000000000003
```

```sh
scm airs supplychain model-scans create --file buoy.yaml
```

`scm` shows `[redacted]` in place of those parts everywhere, also in JSON and in a [debug trace](command-grammar.md#debug-traces). If another text in the output repeats the user name, the password, or a value of the query that looks like a secret, it is hidden there too, even inside an ID or a field name. If a text repeats the whole URI, no secret part of it is shown. But a value of the query that is short, or an ordinary word, number or date, is shown where it stands alone. A URI that you copy from the output cannot be used for a new scan: `scm` refuses it. Do not put a secret in the path of a URI, because `scm` cannot recognise it there.

To be safe, `--model-uri` also refuses anything after a `?` or `#`, and an `@` anywhere. Use a file for `hf://harbour/buoy@main` too.

### Find scans

```sh
scm airs supplychain model-scans list --outcome BLOCKED --outcome ERROR
scm airs supplychain model-scans list --source-type S3 --start 2026-03-01T00:00:00Z
scm airs supplychain model-scans list --model-group-id <group-id> --all
```

- The other filters are `--end`, `--supply-chain-group-id`, `--model-id`, `--model-version-id` and `--labels-query`. Those that end in `-id` take no names.
- `--model-id` leaves out the scans that failed before the service knew which model it was. [`models` and `model-versions`](#see-which-models-were-scanned) show the IDs.
- If there are very many scans, the service stops counting. `--all` still reads every one of them.

### Label scans

A label is a key with a value, such as `deck=upper`, that you give a scan to find or sort it later.

```sh
scm airs supplychain model-scans label <scan-id> --label deck=upper --label crew=7
scm airs supplychain model-scans unlabel <scan-id> --key crew --dry-run
scm airs supplychain model-scans replace-labels <scan-id> --label deck=lower --dry-run
```

- `label` adds labels. If the scan has the key already, its value is overwritten, without a question.
- `unlabel` removes the labels with these keys. It fails if the scan has none of them.
- `replace-labels` removes every label that you do not give. To remove all of them, use `unlabel` with each key.

The last two ask first and name the labels that go. In a script, look at `--dry-run` and then use `--force`. `label` has `--dry-run` too, which shows the value that would be overwritten.

Each command then reads the scan again and shows every label with its value now and before, and what became of it: `added`, `changed`, `removed`, `kept`, or `not there` for a key that you wanted to remove. If the scan does not show what you asked for, the command fails, and somebody else may have changed the labels at the same time. The service does not protect one change from another: the last one wins. `model-scans get` shows the labels too.

A key has up to 128 characters and a value up to 256: letters, digits, `-` and `_`. One command takes up to 50 labels. If a key starts with `-`, put an equals sign after the flag, as in `--label=-deck=upper` or `--key=-deck`. With a space, `scm` reads it as another flag.

:::warning[No secrets in labels]

Whoever can see the scan can see its labels, and `scm` does not hide them.

:::

To see which labels are in use on any scan:

```sh
scm airs supplychain model-scan-label-keys list
scm airs supplychain model-scan-label-values list --label-key deck
```

`model-scans list --labels-query <query>` asks the service for scans with certain labels. The vendor does not document what a query looks like.

### See what a scan found

```sh
scm airs supplychain model-scan-evaluations list --model-scan-id <scan-id> --result FAILED
scm airs supplychain model-scan-violations list --model-scan-id <scan-id>
scm airs supplychain model-scan-files list --model-scan-id <scan-id> --recursive
```

- `model-scan-evaluations` are the results of the rules, and `model-scan-violations` what was found in which file. `get <id>` shows one with its details, such as what to do about it.
- `model-scan-files list` shows only what is directly in the top directory of the model, or in the one that `--path` names. `--recursive` also shows what is below.
- If the scan has not finished or has failed, a message says that the list may not have everything. An empty list then does not mean that the model is fine.

## See which models were scanned

```sh
scm airs supplychain models list
scm airs supplychain models list --outcome BLOCKED --format onnx
scm airs supplychain models list --scanned-before 2026-01-01T00:00:00Z
scm airs supplychain models get <name-or-id>
```

The service adds a model when it is scanned. You can only look at models: no command changes or deletes one.

:::warning[The outcome is only the latest one]

`Latest outcome` is the outcome of the latest version of the model, and only the latest one. An earlier scan, one of an older version, or one with the rules of another security group can have ended in another way. To see them all, list the scans:

```sh
scm airs supplychain model-scans list --model-id <model-id> --all
scm airs supplychain model-scans list --model-version-id <version-id> --all
```

`--model-id` leaves out [scans that failed early](#find-scans).

:::

- Several models can have the same name. `get` then fails and lists them with their IDs. Use the ID.
- `--outcome`, `--format`, `--source-type` and `--scanned-before` look at the latest version. The first three can be repeated.
- `--start` and `--end` are passed to the service, which does not document whether they are about when a model was added or when it changed.
- If a name or a revision is a URI, its user name, password and query are hidden, as in [the URI of a scan](#a-model-uri-with-a-password). `--search` does not find what is hidden. A name such as `buoy@2` is no URI and is shown whole.

### Versions and their files

```sh
scm airs supplychain model-versions list --model <name-or-id>
scm airs supplychain model-versions get <version-id>
scm airs supplychain model-version-files list --model-version-id <version-id>
```

- A version shows its revision, its latest outcome and how many rules failed. As with scans, a number that is `-`, or missing in JSON, was not sent by the service.
- The result of a file is that of its latest scan, whose ID is in the same row. `model-scan-violations list --model-scan-id <scan-id>` shows what that scan found.
- If the latest scan of the version has not finished or has failed, a message says that the list of files may not have everything. An empty list then does not mean that the version is fine.

## Install the vendor's package

`model-security-client` is the vendor's Python package that scans models. To install it with [uv](https://docs.astral.sh/uv/), which has to be in your PATH:

```sh
scm airs supplychain install --dry-run
scm airs supplychain install --dir ./scanner --extras aws --extras gcp
```

- The folder has to be new. Without `--dir` it is `model-security`. In it are a project for uv, its `uv.lock` and the Python environment `.venv`. Activate that with `source ./scanner/.venv/bin/activate`.
- `--extras` says where your models are: `aws`, `gcp`, `azure`, `artifactory`, `gitlab` or `all`, which is the default.
- The vendor asks for Python 3.11 or 3.12. If this machine has neither, uv downloads one, unless you set `UV_PYTHON_DOWNLOADS=never`.
- `scm` asks for an address of the vendor's package index and gives it to uv in its environment. The credential is on no command line and in no file.
- The package comes only from the vendor's index, never from PyPI, which has one of the same name. uv takes the other packages from PyPI if the vendor's index does not have them.
- Your own settings for where uv and pip find packages do not apply, such as `UV_DEFAULT_INDEX`, and neither do files such as `uv.toml`. If you need them, for example because PyPI is blocked and you have a mirror, use the vendor's index [yourself](#use-the-vendors-package-index).
- Of your variables for uv, only these apply: `UV_CACHE_DIR`, `UV_PYTHON_DOWNLOADS`, `UV_PYTHON_INSTALL_DIR`, `UV_HTTP_TIMEOUT`, `UV_NATIVE_TLS` and `UV_SYSTEM_CERTS`.
- Packages that would have to be built from their source are refused, because their code could read the credential.
- If uv fails, its message is shown and the folder stays. Delete it before you try again.

The project works without a credential as it is. To change what is in it, uv needs a new address for the index, under the name `model-security`. Delete the environment first. uv would start its Python, which can run code of the packages in it, and that code could read the credential:

```sh
scm airs supplychain pypi-auth --secret-output ./index.txt
rm -rf ./scanner/.venv
UV_INDEX="model-security=$(cat index.txt)" uv sync --project ./scanner --upgrade --no-build
rm index.txt
```

## Use the vendor's package index

The vendor has a Python package index of its own for its packages, such as `model-security-client`. Each address for it works only for a time and has a token in it:

```sh
scm airs supplychain pypi-auth --secret-output ./index.txt
```

This shows when the address expires, in UTC. The address itself is only in the new file, which only you can read. Whoever has it can use the index in your place.

uv and pip read the address from the environment. So it is not on a command line, where other users could see it:

```sh
UV_INDEX="$(cat index.txt)" uv pip install model-security-client
rm index.txt
```

- uv looks in this index first. It takes what is not there from PyPI, or from your own default index.
- For pip, use `PIP_INDEX_URL="$(cat index.txt)" pip install --only-binary :all: model-security-client`. Keep `--only-binary :all:`: to build a package from its source, pip can start another pip with the address on its command line. With the option, pip takes only packages that are already built, and stops if there is none. pip also looks only in this index, and stops if it needs a package that is not there. Do not use `PIP_EXTRA_INDEX_URL`: pip could then take a package of the same name from PyPI.
- If the time is null, the service did not send one that `scm` understands. The address can still work.
- When the address has expired, run `pypi-auth` again with a new file.
