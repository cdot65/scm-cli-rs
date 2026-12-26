# scm-cli-rs

`scm`: one command line for everything managed through Strata Cloud Manager, including Prisma AIRS, Prisma Access, firewalls, Prisma Access Browser and Enterprise DLP. Built on [scm-sdk-rs](https://git.cdot.io/cdot.io/scm-sdk-rs).

Early development. These commands work today:

| Command | What it is for |
|---|---|
| `scm tenant`, `scm doctor` | The credentials of your tenants on this machine, and whether they work |
| `scm workflows migrate-to-scm-cli` | Copy them from prisma-airs-cli |
| `scm workflows workspace-bootstrap` | Set up an AIRS workspace with its scope and roles |
| `scm workflows gateway-provider-onboard` | Let workspaces use models of an AI provider through the AI Gateway |
| `scm workflows deploy` | Import a folder of configuration files in the right order, and push the changes if asked |
| `scm iam` | Roles, service accounts, access policies and scopes |
| `scm airs workspaces` | The workspaces of Prisma AIRS |
| `scm airs gateway` | The AI Gateway: how it reaches models and MCP servers, what it checks, who may use it, what it counted, and a request to a model through it |
| `scm airs runtime` | Runtime security: profiles, topics, API keys, customer apps, and scans of prompts and responses |
| `scm airs redteam` | AI Red Teaming: targets, prompt sets, scans and their reports |
| `scm airs model-security` | AI model security: groups with their rules, and scans of models |
| `scm airs supplychain` | Security of AI skills: scans, groups with the rules, and what may pass |
| `scm firewalls objects`, `scm sase objects` | Addresses, services, applications and filters for them, schedules, regions, external dynamic lists, HIP objects and profiles, HTTP, syslog and log forwarding profiles, quarantined devices, tags and groups of firewalls and Prisma Access |
| `scm firewalls identity`, `scm sase identity` | How users sign in: authentication profiles, and server profiles for Kerberos, LDAP, RADIUS, SAML and TACACS+ |
| `scm firewalls security`, `scm sase security` | Security, decryption, application override and authentication rules and their order, URL categories, and profiles for URL access, file blocking, DNS security, spyware, vulnerabilities, WildFire and decryption |
| `scm firewalls network`, `scm sase network` | VPN tunnels, bandwidth and zones: IKE and IPsec crypto profiles, IKE gateways, IPsec tunnels, QoS profiles and rules, and zones, and in `scm firewalls` also NAT and PBF rules, interfaces, zone protection and routing. DNS proxies, interface management profiles, route maps, prefix lists and logical routers are only to look at and delete |
| `scm firewalls setup`, `scm sase setup` | Their folders, snippets, labels and variables |
| `scm firewalls setup devices` | The firewalls themselves, only to look at |
| `scm sase deployment` | Prisma Access itself: remote networks, service connections, locations, bandwidth, internal DNS servers, BGP routing and shared infrastructure settings |
| `scm sase mobile-agent` | Mobile users: how they sign in and connect, what goes through the tunnel, their locations and settings |
| `scm sase ztna` | ZTNA Connector: connectors and their groups, with upgrades, the applications, subnets and wildcards that they lead to, packet captures and tech support files of a connector, the license and the onboarding |
| `scm firewalls operations` | Saved configurations of firewalls, and questions to live ones |
| `scm firewalls commit`, `scm sase commit` | Push their changes. Pushes to one firewall were delivered, but none to Prisma Access yet |
| `scm sase insights` | Alerts of Prisma Access, and queries of your own |
| `scm sase adem` | Reports on the digital experience of users (ADEM): scores and measurements of agents, applications, the network and Zoom meetings |
| `scm firewalls jobs`, `scm sase jobs` | Configuration jobs: look at them, and wait until one has ended |

In `firewalls` and `sase`, [a few commands](docs/DESIGN.md#what-10-leaves-out) are held back, because the vendor's documents and the SDK disagree. The domains `dlp`, `browser`, `subscription` and `incidents` are planned: they stop with exit code 2 and say "not available yet".

**Most of `firewalls` and `sase` was only read with a real tenant.** On 2026-12-26, 122 of 130 lists worked there, 65 of them with items. The other 57 were empty, which shows only that the service takes the request. Most changes were never tried. On 2026-12-24, some commands for labels, snippets, variables, tags, addresses and folders below `ngfw-shared` worked with one tenant, and so did `commit --dry-run`. A new folder directly below `All` was refused with HTTP 500, and a push of a folder without a firewall with HTTP 400. On 2026-12-26, rules of all seven kinds and an LDAP profile were made, changed and deleted in a snippet that no folder had, enabled security rules and an enabled NAT rule were delivered to a firewall, and so were changes of those security rules. On 2026-12-25 two pushes to one firewall were delivered, and one to Prisma Access was committed, but not delivered. On the same day, that firewall answered [some questions](docs-site/docs/firewall-operations.md). [Shared configuration](docs-site/docs/shared-configuration.md) has the exact list. Much of `airs` was not tried either.

This is a clean-room project: it starts with no code or history from prisma-airs-cli.

## Build

You need Rust 1.89 or newer and a C compiler, which builds the cryptography library.

```sh
cargo build --release
target/release/scm --version
```

For a static Linux binary, also install a C compiler for musl (`musl-tools` on Debian and Ubuntu):

```sh
rustup target add x86_64-unknown-linux-musl
CC_x86_64_unknown_linux_musl=musl-gcc cargo build --release --package scm-cli --target x86_64-unknown-linux-musl
```

## Docs

The docs site is in [docs-site/](docs-site/) and is not published yet. The agent skill is in [skills/scm-cli/](skills/scm-cli/SKILL.md). To read the site locally, with Node.js and pnpm:

```sh
cd docs-site
pnpm install --frozen-lockfile
pnpm start
```

## Contribute

Start with [AGENTS.md](AGENTS.md): the invariants, the required checks and how issues are tracked. The behaviour is specified in [docs/DESIGN.md](docs/DESIGN.md), and the project's words are defined in [GLOSSARY.md](GLOSSARY.md).

## Licence

Apache-2.0. See [LICENSE](LICENSE).
