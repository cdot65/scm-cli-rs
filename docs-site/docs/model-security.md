---
title: AI model security
description: How to manage the security groups of Prisma AIRS AI model security and their rules, and list the rules for models and skills.
---

# AI model security

`scm airs model-security` is for the part of Prisma AIRS that checks AI models before you use them. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

Only security groups, their rule instances and rules work yet. Scans, models and the rest are planned: until then, any other command of `scm airs model-security` is unknown.

:::note[Not tried with a real tenant yet]

These commands use the `apps` endpoint of the tenant. The published API names another host, so it is possible that they do not work yet. HTTP 403 or 404 can be a sign of that.

:::

AI model security has supply chain groups of its own, which are still to come. They have nothing to do with `scm airs supplychain`, which is for the skills of agents.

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
