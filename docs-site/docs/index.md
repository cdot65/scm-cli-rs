---
title: What scm is
description: What the scm command line is for, and how much of it works today.
---

# What scm is

`scm` is one command line for everything managed through Strata Cloud Manager: Prisma AIRS, Prisma Access, firewalls, Prisma Access Browser, Enterprise DLP and the platform services they share. It is written in Rust on top of `scm-sdk`.

## Status

:::warning[Under construction]

`scm tenant` [registers tenants](tenants.md) on this machine, `scm workflows migrate-to-scm-cli` [copies them from prisma-airs-cli](migration.md#registered-tenants), and `scm doctor` [checks that they work](doctor.md). `scm iam` manages [identity and access](iam.md), and `scm airs workspaces` the [workspaces of Prisma AIRS](workspaces.md), which `scm airs gateway workspaces` shows as the AI Gateway has them. `scm airs gateway audit-logs` shows [who managed what in the gateway](gateway.md#audit-logs). `scm airs gateway egress-allowlist` manages [the domains that the gateway may call](gateway.md#egress-allowlist), `scm airs gateway integrations` [its accounts at AI providers](gateway.md#integrations), `scm airs gateway mcp-integrations` [the MCP servers that it can reach](gateway.md#mcp-integrations), `scm airs gateway mcp-servers` [their use in a workspace](gateway.md#mcp-servers), `scm airs gateway secret-references` [references to secrets in a vault that integrations can use](gateway.md#secret-references), `scm airs gateway providers` [what a workspace uses of the AI providers](gateway.md#providers), `scm airs gateway configs` [how it handles requests](gateway.md#configs), `scm airs gateway deployments` [the gateways that you run yourself](gateway.md#deployments), `scm airs gateway organisation` [its name](gateway.md#organisation), `scm airs gateway auth-settings` [who can sign in to it](gateway.md#auth-settings), `scm airs gateway plugins` [its plugins](gateway.md#plugins), `scm airs gateway guardrails` [what it checks in them](gateway.md#guardrails), `scm airs gateway admin-guardrails` [the same for the whole tenant](gateway.md#guardrails-of-the-whole-tenant), `scm airs gateway service-api-keys` and `user-api-keys` [the keys for it](gateway.md#api-keys), `scm airs gateway usage-limits` and `rate-limits` [how much a workspace may use](gateway.md#usage-limits-and-rate-limits), `scm airs gateway telemetry` shows [what it counted](gateway-telemetry.md), and `scm airs gateway inference` sends [a request to a model](gateway-inference.md). `scm airs runtime` has the first commands for [runtime security](runtime.md), and `scm airs model-security` those for [AI model security](model-security.md). `scm airs supplychain` shows [the scans of AI skills by AgentGuard](supplychain.md). `scm airs redteam` has a new form for every command that prisma-airs-cli has for [AI Red Teaming](redteam.md), except the HTML report of a whole environment. There is no `--workspace` yet, and the [migration page](migration.md#ai-red-teaming) lists what else differs. `scm` also prints its version and help, and names the new form when you type an old wording, or says why there is none. Nothing else works yet, and no packages are available.

:::

The rest of this site describes the design the work follows. Each page says what works and what is planned, and a plan can still change.

Domains arrive one group at a time, in 0.x previews:

1. The foundation: registered tenants, `doctor`, output and errors, and `iam`.
2. `airs`.
3. Shared configuration, with `firewalls` and `sase`.
4. `browser`, `dlp`, `subscription` and `incidents`.

Version 1.0 ships when scm-cli does everything prisma-airs-cli 9.x does, except for [a few things that it leaves out](migration.md#what-scm-leaves-out). Until then, keep using prisma-airs-cli.

## Try the build

With Rust 1.89 or newer and a C compiler, in a checkout of the [repository](https://git.cdot.io/cdot.io/scm-cli-rs):

```sh
cargo build --release
target/release/scm --version
```

## Next

- [Concepts](concepts.md): the words this site uses.
- [Command grammar](command-grammar.md): how commands will be put together.
- [Registered tenants](tenants.md): how to save the credentials of a tenant.
- [Check your setup](doctor.md): how to find out why `scm` cannot reach a tenant.
- [Identity and access](iam.md): roles, service accounts, access policies and scopes.
- [AIRS workspaces](workspaces.md): how to create and change them.
- [Runtime security](runtime.md): security profiles, custom topics, API keys, customer apps, applications that were scanned, sessions, scans of a prompt, a response or a file of prompts, results of earlier scans, deployment profiles and exception patterns.
- [AI Red Teaming](redteam.md): scans with their attacks and reports, channels of the network broker, prompt sets with their prompts and properties, targets, adapters, attack categories, languages, instances with their devices, and the agreement.
- [AI model security](model-security.md): security groups and supply chain groups, their rules and the settings of each, scans of models, scans of skills, models and skills that were scanned, overrides that let one pass, and the vendor's package index.
- [Supply chain](supplychain.md): the scans of AI skills by AgentGuard, what they found, the rules of the catalog and the numbers of the last 30 days.
- [Command reference](commands/index.md): every command there is, and which ones work.
- [Moving to scm](migration.md): what will change for users of prisma-airs-cli and `pan-scm-cli`.
- [Contributing](contributing.md): where to start in the repository.
