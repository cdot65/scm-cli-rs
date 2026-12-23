---
title: AI Red Teaming
description: How to manage the channels of the network broker, and list the attack categories and languages of Prisma AIRS AI Red Teaming.
---

# AI Red Teaming

`scm airs redteam` is for the AI Red Teaming of Prisma AIRS, which attacks an AI application to find its weak points. It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. The [command reference](commands/airs.md) has every flag.

Only channels, attack categories and languages work yet. Targets, prompt sets and scans are planned: until then, any other command of `scm airs redteam` is unknown.

:::note[Only the lists were tried with a real tenant]

These commands use the `apps` endpoint of the tenant, although the published API names another host. The lists worked there with one tenant. Commands that change something have not been tried yet.

:::

## Channels

Through a channel, AI Red Teaming reaches an application that is not open to the internet. A client in your network keeps it open.

```sh
scm airs redteam channels list
scm airs redteam channels list --status OFFLINE
scm airs redteam channels get <name>
scm airs redteam channels create --name dockyard --description "Chat of the dockyard" --dry-run
scm airs redteam channels update dockyard --description "Chat and search of the dockyard"
scm airs redteam channels export --to-file channels.yaml
scm airs redteam channels import --file channels.yaml --dry-run
scm airs redteam channels show-stats
```

:::warning[A channel cannot be deleted]

The service has no way to delete a channel, so one made by mistake stays. Try `create` with `--dry-run` first.

:::

- A channel has a name of at most 64 characters and a description. An emoji counts as two characters. Everything else, such as the status, comes from the service.
- To empty a description with `import`, write an empty text. `null` is refused for a channel that exists, and left out of a new one.
- `update` and `import` send only what is different. If two people change a channel at the same time, the last change wins.
- A file with a new value for a field that the service does not take is refused, so a typing error is not sent.
- If two channels have the same name, use the ID. `list --name <name>` shows both.
- `show-stats` counts all channels and those that are online. It also shows the server, the registry, the image and the chart that the client needs. A `-` means that the service did not say.
- The channels are those of the default workspace, if the service account may use it. There is no `--workspace` here yet, because nobody knows how the service wants another one to be named, and a channel of another workspace is not found.

## Attack categories

```sh
scm airs redteam categories list
scm airs redteam categories list --output json
```

A category is a kind of attack that a scan can try. Its sub-categories are only in the JSON output.

## Languages

```sh
scm airs redteam languages list
scm airs redteam languages list --plane management
```

This lists the languages that the tenant may use for scans. The service has a second list, for the part that manages targets and prompts, and `--plane management` shows that one. They were the same with one tenant that was tried. Whether they ever differ is not known.

The service also says whether more than one language is turned on for the tenant, and for which types of scan. `scm` does not show that yet.

Categories and languages belong to no workspace.
