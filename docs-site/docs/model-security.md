---
title: AI model security
description: How to scan models and skills with Prisma AIRS AI model security, see which were scanned, manage its security groups and supply chain groups with their rules, list the rules for models and skills, and let a skill pass that was found bad.
---

# AI model security

`scm airs model-security` is for the part of Prisma AIRS that checks AI models and skills of agents before you use them. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

Only security groups, supply chain groups, the rule instances of both, rules, scans and their labels, models, artifacts, artifact scans, artifact overrides and the address of the package index work yet. The rest is planned: until then, any other command of `scm airs model-security` is unknown.

:::note[Only lists were tried with a real tenant]

These commands use the `apps` endpoint of the tenant, although the published API names another host. On 2026-12-22, the lists that `scm` had then worked there with one tenant. Commands that change or start something have not been tried yet.

:::

AI model security has [supply chain groups](#supply-chain-groups) of its own. They have nothing to do with [`scm airs supplychain`](supplychain.md), which is another product with scans of its own. Both products deal with skills, but what you see here are only the scans of AI model security.

## Rules

```sh
scm airs model-security rules list
scm airs model-security rules list --artifact-type SKILL
scm airs model-security rules list --source-type GITLAB
scm airs model-security rules get <name>
```

A rule is one check, for models or for skills. The list has both kinds. Palo Alto Networks makes the rules, so you can only look at them. `get` also shows what to do if a model fails the rule, and which settings a group can change.

An empty list or object for those settings can also mean that the service did not say.

## Security groups

A security group is for models from one source. It has a state for each rule: switched off (`DISABLED`), or switched on, as `ALLOWING` or `BLOCKING`.

```sh
scm airs model-security groups list
scm airs model-security groups list --source-type S3 --source-type GCS
scm airs model-security groups list --enabled-rule <rule-id>
scm airs model-security groups get <name>
scm airs model-security groups create --name lighthouse --source-type S3 --dry-run
scm airs model-security groups update lighthouse --description "Models of the harbour team"
scm airs model-security groups delete lighthouse
```

- `--source-type` and `--enabled-rule` can be repeated. The second takes the ID of a rule, which `rules list` shows.
- `update` changes the name and the description. It sends both each time, so if two people change a group at the same time, the last change wins.
- If two groups have the same name, use the ID.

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
scm airs model-security groups create --file lighthouse.yaml --dry-run
scm airs model-security groups create --file lighthouse.yaml
```

Each rule is named by its ID. A rule can also have `field_values`, for the settings that `rules get` lists. Each is a list of texts:

```yaml
    state: BLOCKING
    field_values:
      approved_formats: [safetensors]
```

The names can be `approved_formats`, `approved_locations`, `approved_licenses`, `approved_org_models`, `denied_org_models` and `deny_orgs`. A field, a setting, a state or an ID that cannot be right is refused before anything is sent.

The service does not show these settings with the group. A file with exported groups would lack them, so there is no `export` and no `import`. `rule-instances` shows them.

### Change the rules of a group

For each rule, a group has a rule instance with the state and the values. The service makes them with the group, so you can only look at them and change them:

```sh
scm airs model-security rule-instances list --group lighthouse
scm airs model-security rule-instances list --group lighthouse --state DISABLED
scm airs model-security rule-instances list --group lighthouse --rule-id <rule-id>
scm airs model-security rule-instances list --group lighthouse --custom true
scm airs model-security rule-instances get <id> --group lighthouse
scm airs model-security rule-instances update <id> --group lighthouse --state BLOCKING --dry-run
```

`--group` takes the name or the ID of the group. A rule instance has no name of its own, so `get` and `update` take its ID, which `list` shows with the name of the rule. `--search` finds that name too. `--custom true` shows only the custom rules of your organisation, and `--custom false` only the others.

To change the values, give a file with those that should be different:

```yaml
field_values:
  approved_locations: [north-pier, south-pier]
  deny_orgs: []
```

```sh
scm airs model-security rule-instances update <id> --group lighthouse --file values.yaml --dry-run
scm airs model-security rule-instances update <id> --group lighthouse --file values.yaml
```

- A list in the file takes the place of the whole list. `[]` empties it.
- A list that the file does not name stays as it is, and so does the state. A file can have a `state` too.
- The names are those above, and `rules get` shows which ones a rule takes. A name or a value that cannot be right is refused before anything is changed.
- `scm` sends the state and all values each time, so if two people change the same rule instance at the same time, the last change wins. If the service does not say what they are now, or has something there that `scm` does not know, nothing is changed.

### Delete a group

`delete` asks first, and then requests the deletion. The group leaves the list, but `get` with its ID can still show it, and says so once the service has marked it as deleted. A group with that mark cannot be changed or deleted again, and neither can its rule instances be changed.

## Supply chain groups

A supply chain group has the rules for models from several sources, and for skills. It has a member for each: any number for models, each from one source, and at most one for skills.

```sh
scm airs model-security supply-chain-groups list
scm airs model-security supply-chain-groups list --source-type S3 --source-type GCS
scm airs model-security supply-chain-groups get <name>
scm airs model-security supply-chain-groups update breakwater --description "All that comes in"
scm airs model-security supply-chain-groups delete breakwater
```

The list has only the number of members. `get` shows them. `delete` also deletes the members, and says how many there are.

A new group needs a file with at least one member:

```yaml
name: breakwater
description: All that comes in
model_security_groups:
  - source_type: GCS
skill_security_groups:
  - rule_configurations:
      7c0d0000-0000-4000-8000-000000000003:
        state: BLOCKING
```

```sh
scm airs model-security supply-chain-groups create --file breakwater.yaml --dry-run
scm airs model-security supply-chain-groups create --file breakwater.yaml
```

`rule_configurations` is the same as in a [security group](#set-the-rules-of-a-group). A rule that is not in it gets its default state, and that need not block anything. The service does not show these settings with the group, so look at them with `supply-chain-rule-instances list`. That is also why there is no `export` and no `import`.

### Change the members

```sh
scm airs model-security supply-chain-group-members list --supply-chain-group breakwater
scm airs model-security supply-chain-group-members create --supply-chain-group breakwater \
  --artifact-type MODEL --source-type AZURE --dry-run
scm airs model-security supply-chain-group-members create --supply-chain-group breakwater --file member.yaml
scm airs model-security supply-chain-group-members delete <id> --supply-chain-group breakwater --dry-run
```

- A member for skills is `--artifact-type SKILL`, without a source.
- The file has `artifact_type`, `source_type` for models, and `rule_configurations` if you want other settings than the default ones.
- Without its member for skills, a group has no rules for skills. The dry run and the question of `delete` say so.
- The last member cannot be deleted. Delete the group instead.
- A member has no name, so `delete` takes its ID.

The service changes members through the group. `scm` compares its answer with what was there before. If another member is gone or has another number of rules switched on, or the change is not in the answer, the command fails and says that the service may have acted. Look at the group with `get` then, before you try again. Somebody else may have changed it at the same moment.

### Change the rules of a member

```sh
scm airs model-security supply-chain-rule-instances list --supply-chain-group breakwater --artifact-type SKILL
scm airs model-security supply-chain-rule-instances list --supply-chain-group breakwater --state DISABLED
scm airs model-security supply-chain-rule-instances get <id> --supply-chain-group breakwater
scm airs model-security supply-chain-rule-instances update <id> --supply-chain-group breakwater \
  --state BLOCKING --dry-run
```

This works as for a [security group](#change-the-rules-of-a-group), also with `--file` for the values, with one difference: `scm` always sends all values, but the state only if it changes. The list has the instances of all members, each with the ID of its member.

## Scan a model

:::warning[A scan can be billed]

Each `scans create` starts a new scan, also if you run the same command again. `--dry-run` shows what would be sent and starts none.

:::

```sh
scm airs model-security scans create --model-uri s3://harbour/buoy.safetensors --group-id <group-id> --dry-run
scm airs model-security scans create --model-uri s3://harbour/buoy.safetensors --group-id <group-id>
scm airs model-security scans get <scan-id>
```

`--group-id` is the ID of the [security group](#security-groups) whose rules apply. `create --help` has the other flags, such as `--ignore-pattern`.

The service scans in the background. `create` shows the new scan with its ID, and the outcome is `PENDING` until `get` shows another:

| Outcome | Meaning |
|---|---|
| `ALLOWED` | The model may be used, as the group says |
| `BLOCKED` | The rules of the group do not let the model through |
| `ERROR` | The scan failed, so nothing is known about the model. `get` shows why |
| `PENDING` | Not finished |

A command that worked exits with 0, whatever the outcome is. Read the outcome in a script. An allowed model can still have failed a rule that is set to `ALLOWING`, so look at the number of failed rules too. A number that is `-`, or missing in JSON, was not sent by the service. It is not 0.

If the answer of the service is lost, nobody knows whether the scan was started. The error then says so. Look for it with `scans list` before you start another one.

### A model URI with a password

A model URI can have a user name, a password or a signed query. Other users of your machine can see a command line, so `--model-uri` refuses such a URI. Put it in a file that only you can read, or send it to standard input:

```yaml
model_uri: https://<user>:<password>@models.example.com/buoy.onnx
security_group_uuid: 7c0d0000-0000-4000-8000-000000000003
```

```sh
scm airs model-security scans create --file buoy.yaml
```

`scm` shows `[redacted]` in place of those parts everywhere, also in JSON and in a [debug trace](command-grammar.md#debug-traces). If another text in the output repeats the user name, the password, or a value of the query that looks like a secret, it is hidden there too, even inside an ID or a field name. If a text repeats the whole URI, no secret part of it is shown. But a value of the query that is short, or an ordinary word, number or date, is shown where it stands alone. A URI that you copy from the output cannot be used for a new scan: `scm` refuses it. Do not put a secret in the path of a URI, because `scm` cannot recognise it there.

To be safe, `--model-uri` also refuses anything after a `?` or `#`, and an `@` anywhere. Use a file for `hf://harbour/buoy@main` too.

### Find scans

```sh
scm airs model-security scans list --outcome BLOCKED --outcome ERROR
scm airs model-security scans list --source-type S3 --start 2026-03-01T00:00:00Z
scm airs model-security scans list --group-id <group-id> --all
```

- The other filters are `--end`, `--supply-chain-group-id`, `--model-id`, `--model-version-id` and `--labels-query`. Those that end in `-id` take no names.
- `--model-id` leaves out the scans that failed before the service knew which model it was. [`models` and `model-versions`](#see-which-models-were-scanned) show the IDs.
- If there are very many scans, the service stops counting. `--all` still reads every one of them.

### Label scans

A label is a key with a value, such as `deck=upper`, that you give a scan to find or sort it later.

```sh
scm airs model-security scans label <scan-id> --label deck=upper --label crew=7
scm airs model-security scans unlabel <scan-id> --key crew --dry-run
scm airs model-security scans replace-labels <scan-id> --label deck=lower --dry-run
```

- `label` adds labels. If the scan has the key already, its value is overwritten, without a question.
- `unlabel` removes the labels with these keys. It fails if the scan has none of them.
- `replace-labels` removes every label that you do not give. To remove all of them, use `unlabel` with each key.

The last two ask first and name the labels that go. In a script, look at `--dry-run` and then use `--force`. `label` has `--dry-run` too, which shows the value that would be overwritten.

Each command then reads the scan again and shows every label with its value now and before, and what became of it: `added`, `changed`, `removed`, `kept`, or `not there` for a key that you wanted to remove. If the scan does not show what you asked for, the command fails, and somebody else may have changed the labels at the same time. The service does not protect one change from another: the last one wins. `scans get` shows the labels too.

A key has up to 128 characters and a value up to 256: letters, digits, `-` and `_`. One command takes up to 50 labels. If a key starts with `-`, put an equals sign after the flag, as in `--label=-deck=upper` or `--key=-deck`. With a space, `scm` reads it as another flag.

:::warning[No secrets in labels]

Whoever can see the scan can see its labels, and `scm` does not hide them.

:::

To see which labels are in use on any scan:

```sh
scm airs model-security scan-label-keys list
scm airs model-security scan-label-values list --label-key deck
```

`scans list --labels-query <query>` asks the service for scans with certain labels. The vendor does not document what a query looks like.

### See what a scan found

```sh
scm airs model-security scan-evaluations list --scan-id <scan-id> --result FAILED
scm airs model-security scan-violations list --scan-id <scan-id>
scm airs model-security scan-files list --scan-id <scan-id> --recursive
```

- `scan-evaluations` are the results of the rules, and `scan-violations` what was found in which file. `get <id>` shows one with its details, such as what to do about it.
- `scan-files list` shows only what is directly in the top directory of the model, or in the one that `--path` names. `--recursive` also shows what is below.
- If the scan has not finished or has failed, a message says that the list may not have everything. An empty list then does not mean that the model is fine.

## See which models were scanned

```sh
scm airs model-security models list
scm airs model-security models list --outcome BLOCKED --format onnx
scm airs model-security models list --scanned-before 2026-01-01T00:00:00Z
scm airs model-security models get <name-or-id>
```

The service adds a model when it is scanned. You can only look at models: no command changes or deletes one.

:::warning[The outcome is only the latest one]

`Latest outcome` is the outcome of the latest version of the model, and only the latest one. An earlier scan, one of an older version, or one with the rules of another security group can have ended in another way. To see them all, list the scans:

```sh
scm airs model-security scans list --model-id <model-id> --all
scm airs model-security scans list --model-version-id <version-id> --all
```

`--model-id` leaves out [scans that failed early](#find-scans).

:::

- Several models can have the same name. `get` then fails and lists them with their IDs. Use the ID.
- `--outcome`, `--format`, `--source-type` and `--scanned-before` look at the latest version. The first three can be repeated.
- `--start` and `--end` are passed to the service, which does not document whether they are about when a model was added or when it changed.
- If a name or a revision is a URI, its user name, password and query are hidden, as in [the URI of a scan](#a-model-uri-with-a-password). `--search` does not find what is hidden. A name such as `buoy@2` is no URI and is shown whole.

### Versions and their files

```sh
scm airs model-security model-versions list --model <name-or-id>
scm airs model-security model-versions get <version-id>
scm airs model-security model-version-files list --model-version-id <version-id>
```

- A version shows its revision, its latest outcome and how many rules failed. As with scans, a number that is `-`, or missing in JSON, was not sent by the service.
- The result of a file is that of its latest scan, whose ID is in the same row. `scan-violations list --scan-id <scan-id>` shows what that scan found.
- If the latest scan of the version has not finished or has failed, a message says that the list of files may not have everything. An empty list then does not mean that the version is fine.

## Artifacts

An artifact is a skill of an agent that AI model security has scanned.

```sh
scm airs model-security artifacts list
scm airs model-security artifacts list --outcome BLOCKED --outcome ERROR
scm airs model-security artifacts list --fingerprint <sha256>
scm airs model-security artifacts get <name>
```

- What you see is about the latest version: its outcome, when it was scanned, where it came from, and its fingerprint. Each version has a fingerprint of its own: if anything in the skill changes, it is another one.
- `--fingerprint` also finds an artifact by an older version. `--outcome`, `--source-type` and `--channel` can be repeated.
- `--start` and `--end` are a window of time, as in [scans](#find-scans). The service does not say which time of an artifact it compares.
- `ALLOWED` need not mean that nothing was found: an override can be the reason.
- For a long list, the service may stop counting. `scm` then goes on until nothing more comes, so `--all` still shows everything.
- If you get HTTP 404, or `scm` says that there is no artifact with an ID that is right, scanning of skills may not be enabled for your tenant.

## Scan a skill

A skill is scanned from a zip archive that you upload. `scm` asks for the place and starts the scan. The upload between the two is up to you, for example with `curl` and `jq`.

1. Ask for a place to upload to:

   ```sh
   scm airs model-security artifact-scans upload-url --secret-output ./upload.json
   ```

   This shows the upload ID and until when you can upload, which is 15 minutes. The signed URL and its headers are secret: with them, anybody can upload in your place. They are only in the new file, which only you can read.

2. Upload the archive, of up to 100 MB. The URL takes one upload with HTTP PUT, and needs every header as it is in the file. This passes them to `curl` without showing them on the command line, where other users could see them:

   ```sh
   jq --raw-output '"url = \(.upload_url | @json)", (.upload_headers | to_entries[] | "header = \("\(.key): \(.value)" | @json)")' upload.json |
     curl --fail --globoff --config - --upload-file tide-table.zip
   rm upload.json
   ```

3. Start the scan:

   ```sh
   scm airs model-security artifact-scans create --scan-name tide-table --supply-chain-group-id <group-id> \
     --upload-id <upload-id> --checksum <crc32c>
   ```

   `--checksum` is the CRC32C of the archive: its 4 bytes, the highest first, in base64, which makes 6 characters and `==`. If it is not that of what you uploaded, the service refuses the scan.

:::warning[What a scan costs]

Each `create` counts toward a daily limit of your tenant and may be billed. `--dry-run` starts none.

:::

`create` with the same upload ID starts no second scan and shows the one that is there. So if you lose the answer, run the same command again. `scm` cannot tell whether a scan was there already, and its message says so. If the scan has another name, group or channel than you gave, `create` fails and names it.

- `--source-uri` notes where the archive came from. The service does not read it. As with a [model URI](#a-model-uri-with-a-password), one with a password or a signed query belongs in a file. The file for `--file` has `name`, `scsg_uuid` for the group, and `upload` with `scan_uuid`, `checksum_crc32c` and `uri`.
- `--channel` is a label for how the scan was started, such as `CI_CD`.

### Scan a skill again without its archive

If the service has scanned a skill before, its fingerprint is enough:

```sh
scm airs model-security artifact-scans lookup --fingerprint <sha256> --supply-chain-group-id <group-id> --dry-run
```

Without `--dry-run`, this starts a new scan each time, although it is called a lookup. The vendor says that it does not count toward the daily limit, but not whether it is billed. If the answer is lost, look for the scan with `artifact-scans list --fingerprint <sha256>` before you repeat it.

If the service does not know the skill, the command starts nothing and fails with HTTP 404 and exit code 1: upload the archive as above. HTTP 404 can also mean that scans of skills are not enabled for your tenant.

### See what was found in a skill

```sh
scm airs model-security artifact-scans list --status COMPLETED --start 2026-04-01T00:00:00Z
scm airs model-security artifact-scans get <scan-id>
scm airs model-security artifact-scan-evaluations list --artifact-scan-id <scan-id> --result FAILED
scm airs model-security artifact-scan-violations list --artifact-scan-id <scan-id>
```

- The status says how far the scan is, and the outcome what came of it. With `PARTIALLY_COMPLETED` the outcome is final, but one of the scanners has not reported.
- If a scan has not finished or has failed, a message says that its evaluations and violations may not be everything. An empty list then does not mean that the skill is fine.
- **A batch is not in the list,** only the scans in it are. `get` with the ID of the batch shows how many of them are done, blocked and allowed, and `list --parent-id <batch-id>` shows them. The column `Batch ID` of a scan has that ID.

## Let a skill pass

An artifact override lets one version of a skill pass, whatever its scans find. Create one only after somebody has looked at the skill:

```sh
scm airs model-security artifacts get tide-table
scm airs model-security artifact-overrides create --artifact-name tide-table --fingerprint <sha256> \
  --trusted-by pilot@harbour.example --reason "Read line by line" --dry-run
```

:::warning[What an override allows]

- It allows the version with this fingerprint, and no other version of the skill.
- It cannot be limited to one supply chain group. Take it to count in all of them.
- It has no end. It counts until you delete it.
- `scm` does not check that the fingerprint is that of the skill you name. `artifacts list --fingerprint <sha256>` shows whose it is.

:::

The dry run and the command itself repeat this with the name and the fingerprint. `create` does not ask, so use `--dry-run` first. If the service answers with an override that is not as you asked, such as one that was there already, `create` fails and names it.

- `--fingerprint` takes the 64 characters as `artifacts get` shows them, in lower case. There is no way to allow every version.
- `--trusted-by` is who decided, such as an email address.
- `--original-scan-id` names the scan that led to the decision. Do not count on it to limit the override.
- `--file` takes the same as fields: `artifact_name`, `fingerprint`, `trusted_by`, `reason` and `original_scan_uuid`. A field that the service does not know, such as an end, is refused.

```sh
scm airs model-security artifact-overrides list
scm airs model-security artifact-overrides list --artifact-name tide
scm airs model-security artifact-overrides list --trusted-by pilot@harbour.example
scm airs model-security artifact-overrides get <id>
scm airs model-security artifact-overrides delete <id>
```

An override cannot be changed: delete it and create another one. `get` and `delete` take only its ID, because the name is that of the skill, and each version can have an override. If the same version has another override, `delete` names it afterwards: the version passes until that one is deleted too.

## Install the vendor's package

`model-security-client` is the vendor's Python package that scans models. To install it with [uv](https://docs.astral.sh/uv/), which has to be in your PATH:

```sh
scm airs model-security install --dry-run
scm airs model-security install --dir ./scanner --extras aws --extras gcp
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
scm airs model-security pypi-auth --secret-output ./index.txt
rm -rf ./scanner/.venv
UV_INDEX="model-security=$(cat index.txt)" uv sync --project ./scanner --upgrade --no-build
rm index.txt
```

## Use the vendor's package index

The vendor has a Python package index of its own for its packages, such as `model-security-client`. Each address for it works only for a time and has a token in it:

```sh
scm airs model-security pypi-auth --secret-output ./index.txt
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
