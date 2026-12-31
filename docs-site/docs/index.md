---
title: What scm is
description: What the scm command line is for, and how much of it works today.
---

# What scm is

`scm` is one command line for everything managed through Strata Cloud Manager: Prisma AIRS, Prisma Access, firewalls, Prisma Access Browser, Enterprise DLP and the platform services they share. It is written in Rust on top of `scm-sdk`. It is no product of Palo Alto Networks.

## The presentation

[Setup, commands and source code as slides](pathname:///guide/index.html), with cases to try. Each part is also a file of its own. Save it, and it works without a network:

- [Set up the CLI](pathname:///guide/setup.html): install `scm`, register a tenant, and read a first list.
- [Command reference](pathname:///guide/commands.html): every resource, everyday tasks, and what an error means.
- [Source code architecture](pathname:///guide/architecture.html): the way of a command through the code, and how to change it.

## Status

:::warning[Early preview]

The newest version is 0.1.4, an early preview. [Install scm](install.md) says where the archives are, and what to do if [another program called `scm`](install.md#another-scm) is there already. Begin with a test tenant and `--dry-run`: `scm` cannot undo a push or `scm browser publish`.

This site describes the newest state of the source, which can be ahead of the last release. If your `scm` does not know a command or a flag that you find here, look into the [changelog](https://github.com/cdot65/scm-cli-rs/blob/main/CHANGELOG.md): it says what each version brought. `scm <command> --help` shows what yours has.

These commands work:

| Command | What it is for |
|---|---|
| [`scm tenant`](tenants.md), [`scm doctor`](doctor.md) | The credentials of your tenants on this machine, and whether they work |
| [`scm workflows migrate-to-scm-cli`](migration.md#registered-tenants) | Copy them from prisma-airs-cli |
| [`scm iam`](iam.md) | Identity and access |
| [`scm subscription`](subscription.md) | Licenses, and the instances that use them, only to look at |
| [`scm airs workspaces`](workspaces.md) | The workspaces of Prisma AIRS |
| [`scm workflows workspace-bootstrap`](workspaces.md#set-one-up-in-one-go) | Set up a workspace with its scope and roles |
| [`scm workflows gateway-provider-onboard`](gateway.md#onboard-an-ai-provider-in-one-go) | Let workspaces use models of an AI provider |
| [`scm workflows deploy`](deploy.md) | Import a folder of configuration files in the right order, and push the changes if asked |
| [`scm airs gateway`](gateway.md) | The AI Gateway, with its [telemetry](gateway-telemetry.md) and [requests to models](gateway-inference.md) |
| [`scm airs runtime`](runtime.md) | Runtime security |
| [`scm airs redteam`](redteam.md) | AI Red Teaming |
| [`scm airs supplychain`](supplychain.md) | Security of [AI models](model-security.md) and [AI skills](supplychain.md): scans, groups with the rules, overrides, and the scans by AgentGuard |
| [`scm firewalls objects`, `scm sase objects`](shared-configuration.md) | Addresses, services, applications and filters for them, schedules, regions, external dynamic lists, HIP objects and profiles, HTTP, syslog and log forwarding profiles, quarantined devices, tags and groups of firewalls and Prisma Access |
| [`scm firewalls identity`, `scm sase identity`](shared-configuration.md#authentication-and-server-profiles) | How users sign in: authentication profiles, and server profiles for Kerberos, LDAP, RADIUS, SAML and TACACS+ |
| [`scm firewalls security`, `scm sase security`](security.md) | Security, decryption, application override and authentication rules and their order, URL categories, and profiles for URL access, file blocking, DNS security, spyware, vulnerabilities, WildFire and decryption |
| [`scm firewalls network`, `scm sase network`](network.md) | VPN tunnels, bandwidth and zones: IKE and IPsec crypto profiles, IKE gateways, IPsec tunnels, QoS profiles and rules, and zones, and in `scm firewalls` also NAT and PBF rules, interfaces, zone protection and routing, with [route maps and logical routers](network.md#route-maps-and-logical-routers) |
| [`scm firewalls setup`, `scm sase setup`](shared-configuration.md#folders-snippets-and-labels) | Their folders, snippets, labels and variables |
| [`scm firewalls setup devices`](shared-configuration.md#devices) | The firewalls themselves. Only the display name and the description can change; the display name was never tried |
| [`scm sase deployment`](prisma-access.md) | Prisma Access itself: remote networks, service connections, locations, bandwidth, internal DNS servers, BGP routing and shared infrastructure settings |
| [`scm sase mobile-agent`](mobile-agent.md) | Mobile users: how they sign in and connect, what goes through the tunnel, their locations and settings |
| [`scm sase ztna`](ztna.md) | ZTNA Connector: connectors and their groups, with upgrades, the applications, subnets and wildcards that they lead to, packet captures and tech support files of a connector, the license and the onboarding |
| [`scm firewalls operations`](firewall-operations.md) | Saved configurations of firewalls, and questions to live ones |
| [`scm firewalls commit`, `scm sase commit`](shared-configuration.md#push-the-changes) | Push their changes to firewalls and Prisma Access |
| [`scm firewalls jobs`, `scm sase jobs`](shared-configuration.md#follow-a-configuration-job) | Configuration jobs: look at them, and wait until one has ended |
| [`scm sase insights`](insights.md) | Alerts of Prisma Access, and queries of your own |
| [`scm sase adem`](insights.md#digital-experience) | Reports on the digital experience of users (ADEM): scores and measurements of agents, applications, the network and Zoom meetings |
| [`scm incidents`](incidents.md) | Incidents of all products, only to look at |
| [`scm dlp`](dlp.md) | Enterprise DLP: data patterns, dictionaries, data profiles, document types, EDM datasets, filtering profiles, endpoint policies, peripherals, OCR, incidents and reports |
| [`scm browser`](browser.md) | Prisma Access Browser: users, devices, applications, policies, requests, files, and the draft with `publish` and `discard` |

There is no package for npm or Homebrew yet.

**Nearly every command of `scm firewalls` and `scm sase` was tried with one real tenant in December 2026,** though not with every flag, and most of them in a snippet. Pushes of every kind of rule to a firewall were delivered, also while the rules were enabled, and so were pushes of `Mobile Users`, of `Remote Networks` and of all of Prisma Access. The service refused a new folder directly below `All` with HTTP 500, and a push of a folder without a firewall with HTTP 400. Not tried: a rule that matches traffic, ZTNA Connector, turning on mobile users, and changes of the settings of the whole tenant. That firewall answered [questions](firewall-operations.md). [Shared configuration](shared-configuration.md) says more. Much of `scm airs` was not tried either, and its pages say so. The README has [one list of what was never tried](https://github.com/cdot65/scm-cli-rs#never-tried-with-a-real-tenant).

If you type an old wording, `scm` names the new form, or says why there is none.

:::

Each page of this site says what works, what is held back, and what nobody has tried.

The domains were built in this order, and the first preview has all of them:

1. The foundation: registered tenants, `doctor`, output and errors, and `iam`.
2. `airs`.
3. Shared configuration, with `firewalls` and `sase`.
4. `browser`, `dlp`, `subscription` and `incidents`.

Version 1.0 ships when scm-cli does everything prisma-airs-cli 9.x does, except for [a few things that it leaves out](migration.md#what-scm-leaves-out). Until then, keep using prisma-airs-cli.

## Try the build

To use `scm`, [install an archive](install.md). To build it yourself, with Rust 1.89 or newer and a C compiler, from the [repository](https://github.com/cdot65/scm-cli-rs):

```sh
git clone https://github.com/cdot65/scm-cli-rs.git
cd scm-cli-rs
cargo build --release
target/release/scm --version
```

## Next

- [Install scm](install.md): how to download, check, upgrade and remove it.
- [Concepts](concepts.md): the words this site uses.
- [Command grammar](command-grammar.md): how commands are put together.
- [Registered tenants](tenants.md): how to save the credentials of a tenant.
- [Check your setup](doctor.md): how to find out why `scm` cannot reach a tenant.
- [Identity and access](iam.md): roles, service accounts, access policies and scopes.
- [AIRS workspaces](workspaces.md): how to create and change them.
- [AI Gateway](gateway.md): how to set it up, from the first integration to a key for an application, and how to manage it.
- [AI Gateway telemetry](gateway-telemetry.md): what it counted, and the records of single requests.
- [AI Gateway inference](gateway-inference.md): one request to a model through it.
- [Runtime security](runtime.md): security profiles, custom topics, API keys, customer apps, applications that were scanned, sessions, scans of a prompt, a response or a file of prompts, results of earlier scans, deployment profiles and exception patterns.
- [AI Red Teaming](redteam.md): scans with their attacks and reports, channels of the network broker, prompt sets with their prompts and properties, targets, adapters, attack categories, languages, instances with their devices, and the agreement.
- [AI model security](model-security.md): security groups, their rules and the settings of each, scans of models, models that were scanned, and the vendor's package index.
- [Supply chain](supplychain.md): scans of AI skills, what they found, the supply chain groups with the rules, overrides that let a skill pass, and what AgentGuard has.
- [Shared configuration](shared-configuration.md): what firewalls and Prisma Access share: objects, how users sign in, folders, snippets, labels, variables, pushes and configuration jobs. Also the devices, which only `scm firewalls` has.
- [Security rules](security-rules.md): the rules that decide what traffic may pass, their two rulebases and their order, and the rules for decryption, application override and authentication. Also QoS, NAT and PBF rules.
- [Security profiles](security.md): the part of the shared configuration with URL categories and the profiles for URL access, file blocking, DNS security, spyware, vulnerabilities, WildFire and decryption.
- [Alerts and reports](insights.md): the alerts of Prisma Access, queries of your own, and reports on the digital experience.
- [Prisma Access](prisma-access.md): its remote networks, service connections, locations, bandwidth, internal DNS servers, BGP routing and shared infrastructure settings.
- [Network](network.md): crypto profiles, IKE gateways, IPsec tunnels, QoS profiles and zones, which firewalls and Prisma Access share, and what only `scm firewalls` has: interfaces, protection of zones, DNS proxies, BGP and OSPF authentication profiles, and routing.
- [Mobile users](mobile-agent.md): how they sign in and connect, and which of their traffic goes through the tunnel.
- [ZTNA Connector](ztna.md): connectors and their groups, with upgrades, what belongs to them, packet captures and tech support files of a connector, the license and the onboarding.
- [Enterprise DLP](dlp.md): data patterns, dictionaries, data profiles, document types, EDM datasets, filtering profiles, endpoint policies, peripherals, OCR, incidents and reports.
- [Prisma Access Browser](browser.md): its users, devices, applications, policies, requests of users and pending changes.
- [Command reference](commands/index.md): every command there is.
- [Moving to scm](migration.md): what will change for users of prisma-airs-cli and `pan-scm-cli`.
- [Firewall operations](firewall-operations.md): saved configurations of firewalls, and questions to live ones.
- [Deploy a folder of files](deploy.md): many imports in the right order, and a push after them.
- [Contributing](contributing.md): where to start in the repository.
