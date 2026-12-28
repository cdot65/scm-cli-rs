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
| `scm subscription` | Licenses, and the instances that use them, only to look at |
| `scm airs workspaces` | The workspaces of Prisma AIRS |
| `scm airs gateway` | The AI Gateway: how it reaches models and MCP servers, what it checks, who may use it, what it counted, and a request to a model through it |
| `scm airs runtime` | Runtime security: profiles, topics, API keys, customer apps, and scans of prompts and responses |
| `scm airs redteam` | AI Red Teaming: targets, prompt sets, scans and their reports |
| `scm airs supplychain` | Security of AI models and skills: scans, groups with the rules, and what may pass |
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
| `scm firewalls commit`, `scm sase commit` | Push their changes. Pushes to one firewall were delivered, and one of `Mobile Users` to Prisma Access |
| `scm sase insights` | Alerts of Prisma Access, and queries of your own |
| `scm sase adem` | Reports on the digital experience of users (ADEM): scores and measurements of agents, applications, the network and Zoom meetings |
| `scm incidents` | Incidents of all products, only to look at |
| `scm dlp` | Enterprise DLP: data patterns, dictionaries, data profiles, document types, EDM datasets, filtering profiles, endpoint policies, peripherals, OCR, incidents and reports |
| `scm browser` | Prisma Access Browser: users, devices, applications, policies, requests and pending changes, so far only to look at, and not yet tried with a real tenant |
| `scm firewalls jobs`, `scm sase jobs` | Configuration jobs: look at them, and wait until one has ended |

In `firewalls` and `sase`, [a few commands](docs/DESIGN.md#what-10-leaves-out) are held back, because the vendor's documents and the SDK disagree. `browser` has only `list` and `get` so far.

**Nearly every command of `firewalls` and `sase` was tried with one real tenant in December 2026,** though not with every flag, and most of them in a snippet. Pushes of every kind of rule to a firewall were delivered, but only security and NAT rules while they were enabled, and so was one of `Mobile Users` to Prisma Access. The service refused a new folder directly below `All` with HTTP 500, and a push of a folder without a firewall with HTTP 400. Not tried: a rule that matches traffic, ZTNA Connector, turning on mobile users, and changes of the settings of the whole tenant. That firewall answered [questions](docs-site/docs/firewall-operations.md). [Shared configuration](docs-site/docs/shared-configuration.md) says more. Much of `airs` was not tried.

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

New here? The [guide for new teammates](docs/guide/README.md) shows how to use `scm`, how it works, how to change it, and what to do when something fails.

Start with [AGENTS.md](AGENTS.md): the invariants, the required checks and how issues are tracked. The behaviour is specified in [docs/DESIGN.md](docs/DESIGN.md), and the project's words are defined in [GLOSSARY.md](GLOSSARY.md).

## Licence

Apache-2.0. See [LICENSE](LICENSE).
