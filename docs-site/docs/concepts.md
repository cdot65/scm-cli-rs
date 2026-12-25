---
title: Concepts
description: The words used in scm's commands, help and docs.
---

# Concepts

These are the words `scm` uses in commands, help and docs. The [glossary](https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/GLOSSARY.md) in the repository is the full list.

## Structure

**Domain**: a top-level area of the CLI, with the operations for one product or one shared platform service.

- A **product domain** is for something a customer can buy on its own: `airs`, `sase`, `firewalls`, `browser` and `dlp`.
- A **platform domain** is for a service that several products share: `iam`, `subscription` and `incidents`.

**Resource**: a kind of thing a domain manages, such as address objects, security rules or red team targets. Every resource is handled with the same verbs.

**Workflow**: one command that carries out a task of several steps and reports the outcome of each step.

### Shared configuration

Firewalls and Prisma Access share configuration such as objects, security rules and VPN tunnels. It has no domain of its own: the same command is reached through `firewalls` and through `sase`. The folder a command names decides what it touches, not the domain it was typed under. Folders, snippets, labels, quarantined devices and configuration jobs themselves belong to the tenant. [Only addresses, services, schedules, regions, external dynamic lists, HIP objects and profiles, HTTP, syslog and log forwarding profiles, quarantined devices, tags, groups, authentication profiles, server profiles for signing in, crypto profiles, IKE gateways, IPsec tunnels, QoS profiles, zones, folders, snippets, labels, variables, pushes and configuration jobs](shared-configuration.md), [URL categories and security profiles](security.md), and [rules](security-rules.md) for security, decryption, authentication, application override and QoS work so far. An area can also have a part that only one domain has, such as [`setup devices`](shared-configuration.md#devices) and [the interfaces](network.md#zones-and-interfaces) and [routing](network.md#routing-of-firewalls) in `scm firewalls`. The other domain then says where it is.

### The AIRS shortcut

Started under the name `airs`, the program is already inside the `airs` domain, so `airs runtime profiles list` means `scm airs runtime profiles list`. It also reaches `dlp`, `tenant`, `doctor`, `iam` and `workflows`, which are the same commands as in `scm`. For any other domain it stops and names the `scm` command. Packages will install only `scm` until prisma-airs-cli is retired.

## Tenants

**Tenant**: one Strata Cloud Manager tenant, which is one tenant service group (TSG). Every command acts on exactly one tenant. Only the reports of [`scm sase adem`](insights.md#a-tenant-below-yours) can look at a tenant below it.

**Registered tenant**: the credentials and settings saved on this machine for reaching one tenant. Adding or removing one never changes the tenant itself. [Registered tenants](tenants.md) shows how. `scm` manages only these, not the tenants in the cloud.

**Selected tenant**: the registered tenant that commands use unless `--tenant` names another.

## Verbs

| Verb | What it does |
|---|---|
| create, delete | Make or destroy something in the cloud |
| add, remove | Register or forget something on this machine |
| update | Change only the fields given |
| replace | Swap in a whole new definition of an item |
| export, import | Write items to a file, or create and update items from one |
