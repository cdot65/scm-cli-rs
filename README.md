# scm-cli-rs

`scm` is one command line for everything managed through Strata Cloud Manager: Prisma AIRS, Prisma Access, firewalls, Prisma Access Browser and Enterprise DLP. It is built on [scm-sdk-rs](https://git.cdot.io/cdot.io/scm-sdk-rs).

> **This is an early preview,** version 0.1.0, for a few people. It was tried with only one real tenant, and [parts of it with none](#never-tried-with-a-real-tenant). Begin with a test tenant and `--dry-run`: **nothing can undo a push or `scm browser publish`.**
>
> **This is no product of Palo Alto Networks,** and Palo Alto Networks gives no support for it.

## Another program is called `scm` too

- **prisma-airs-cli** (npm and Homebrew, up to 9.x) installs `airs` and `scm`.
- **`pan-scm-cli`** (Python) installs `scm`.

The shell starts the first `scm` that it finds in `PATH`. To see which one that is:

```sh
command -v scm
scm --version
```

This program answers with the bare number `0.1.0`. A number such as `9.10.0`, or another answer, is another program. Keep only one of them, or put this one in a folder of its own and start it with its whole path. Their commands are different: [Moving to scm](https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/docs-site/docs/migration.md) has the new form of the old ones.

## Install

The archives are on the [releases page](https://git.cdot.io/cdot.io/scm-cli-rs/releases). You need an account on that server with access to this repository. You can also [build `scm`](#build).

| Your computer | `uname -sm` prints | Archive |
|---|---|---|
| Linux, Intel or AMD | `Linux x86_64` | `scm-cli-<version>-x86_64-unknown-linux-musl.tar.gz` |
| Linux, ARM | `Linux aarch64` | `scm-cli-<version>-aarch64-unknown-linux-musl.tar.gz` |
| Mac with Apple Silicon | `Darwin arm64` | `scm-cli-<version>-aarch64-apple-darwin.tar.gz`, signed and notarised. A release without it has no program for macOS |

There is none for Macs with Intel or for Windows. The Linux programs need no other library.

1. Sign in, and download the archive and `SHA256SUMS` into the same folder. If on a Mac there is only a `.tar` file or a folder, Safari has probably unpacked the archive. Turn off its setting to open "safe" files after downloading, or use another browser, and download it again.
2. In that folder, name the archive that you have:

   ```sh
   name=scm-cli-0.1.0-x86_64-unknown-linux-musl
   ```

3. Check it. The answer has to be the name of the archive and `OK`. If it is not, do not use the file. On Linux:

   ```sh
   grep "$name.tar.gz" SHA256SUMS | sha256sum -c
   ```

   On macOS:

   ```sh
   grep "$name.tar.gz" SHA256SUMS | shasum -a 256 -c
   ```

4. Unpack it, and put `scm` into a folder of your `PATH`. If another `scm` is in that folder already, this writes over it, so take another folder then:

   ```sh
   tar -xzf "$name.tar.gz"
   mkdir -p ~/.local/bin
   install -m 755 "$name/scm" ~/.local/bin/scm
   ```

5. Check that the shell finds this one:

   ```sh
   command -v scm
   scm --version
   ```

   If it finds none, as on most Macs, add `export PATH="$HOME/.local/bin:$PATH"` to `~/.zshrc` or `~/.bashrc`, whichever your shell reads, and open a new terminal.

**Upgrade:** do the same with the new archive. Your registered tenants stay. [The changelog](https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/CHANGELOG.md) says what is new.

**Remove:** delete the program, `rm ~/.local/bin/scm`. Two folders stay until you delete them: `~/.config/scm-cli` has your registered tenants **with their secrets as plain text**, and `~/.local/state/scm-cli` has the traces of `--debug`, and what `scm airs runtime scan-batches resume` needs for a batch that is not finished.

[Install scm](https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/docs-site/docs/install.md) has more, such as what to do if the wrong program answers.

## First steps

You need the ID of the tenant service group (TSG), and the client ID and client secret of a service account. `scm` asks for the secret and does not show it.

```sh
scm tenant add lab --tsg-id 1234567890 --client-id example@1234567890.iam.panserviceaccount.com
scm doctor
scm firewalls setup folders list
```

`scm doctor` signs in and reads once. All five checks have to be `ok`. Before you have registered a tenant, it fails and says so. None of these commands changes anything in the cloud.

If you use prisma-airs-cli, `scm workflows migrate-to-scm-cli --dry-run` shows which tenants it can copy from there.

## What it can do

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
| `scm firewalls commit`, `scm sase commit` | Push their changes to firewalls and Prisma Access |
| `scm sase insights` | Alerts of Prisma Access, and queries of your own |
| `scm sase adem` | Reports on the digital experience of users (ADEM): scores and measurements of agents, applications, the network and Zoom meetings |
| `scm incidents` | Incidents of all products, only to look at |
| `scm dlp` | Enterprise DLP: data patterns, dictionaries, data profiles, document types, EDM datasets, filtering profiles, endpoint policies, peripherals, OCR, incidents and reports |
| `scm browser` | Prisma Access Browser: users, devices, applications, policies, requests, files, and the draft with `publish` and `discard` |
| `scm firewalls jobs`, `scm sase jobs` | Configuration jobs: look at them, and wait until one has ended |

In `firewalls` and `sase`, [a few commands](https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/docs/DESIGN.md#what-10-leaves-out) are held back, because the vendor's documents and the SDK disagree.

Nearly every command of `firewalls` and `sase`, and most of `dlp` and `browser`, worked with one real tenant in December 2026, though not with every flag. Pushes to one firewall were delivered, and one of `Mobile Users` to Prisma Access. [The guide](https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/docs/guide/09-mistakes-and-open-points.md#what-was-tried-with-a-real-tenant) has the whole table.

## Never tried with a real tenant

These commands have only talked to test servers, so they can fail or do something that nobody expects. **Begin with a test tenant, and run each change with `--dry-run` first. A push and `scm browser publish` cannot be undone.**

| Domain | Never tried | Issue |
|---|---|---|
| `firewalls`, `sase` | A rule that matches traffic. Enabled rules of other kinds than security and NAT. A push of `Remote Networks`, with `--admin all`, or to several firewalls. Turning on mobile users. Changes of locations, of bandwidth and of the settings of the whole tenant. `sase deployment bgp-routing reset`, which can cut off sites and users | [#270](https://git.cdot.io/cdot.io/scm-cli-rs/issues/270) |
| `firewalls`, `sase`, also | With `scm` itself: changes, export and import of HIP objects, and the ports, most switches, timeouts, signatures, subcategories and tags of applications and their filters. The service took them in requests of their own | [#234](https://git.cdot.io/cdot.io/scm-cli-rs/issues/234) |
| `sase insights` | `alerts get`: the tenant had no alerts | |
| `sase ztna` | Everything. The tenant had no ZTNA Connector, and every list was refused | [#273](https://git.cdot.io/cdot.io/scm-cli-rs/issues/273) |
| `airs` | Requests to a model (`gateway inference`), red team scans, and AgentGuard, which refused the service account | [#271](https://git.cdot.io/cdot.io/scm-cli-rs/issues/271) |
| `airs`, also | Every change in `redteam`. In `gateway`, changes of limits, sign-in settings, plugins, MCP servers and deployments. Scans of models that are not from Hugging Face. Many single points of `runtime` | |
| `dlp` | `get`, `update` and `content` of an incident, `get` and `content` of a report, `get` and `delete` of an EDM dataset | [#338](https://git.cdot.io/cdot.io/scm-cli-rs/issues/338) |
| `browser` | `get` and the actions of a device and of a user request, `get`, `update` and `delete` of cloud storage, `get` of an IdP application sync | [#341](https://git.cdot.io/cdot.io/scm-cli-rs/issues/341) |
| `iam` | Everything but `roles list` | |
| `subscription` | `licenses list` with a real license: the list was empty | |
| `workflows` | `workspace-bootstrap` and `gateway-provider-onboard`, but for dry runs. `deploy` with a push to Prisma Access, and `deploy --retarget` without `--dry-run` | |

This list is short. [The guide](https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/docs/guide/09-mistakes-and-open-points.md#what-was-tried-with-a-real-tenant) has more, and so has the help of many commands.

## Build

You do not need this if you installed an archive. To build `scm` yourself, you need Rust 1.89 or newer and a C compiler, which builds the cryptography library.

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

This is a clean-room project: it starts with no code or history from prisma-airs-cli. Start with [AGENTS.md](AGENTS.md): the invariants, the required checks and how issues are tracked. The behaviour is specified in [docs/DESIGN.md](docs/DESIGN.md), and the project's words are defined in [GLOSSARY.md](GLOSSARY.md).

## Licence

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE). The licences of everything that is in the program are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
