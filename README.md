# scm-cli-rs

`scm`: one command line for everything managed through Strata Cloud Manager, including Prisma AIRS, Prisma Access, firewalls, Prisma Access Browser and Enterprise DLP. Built on [scm-sdk-rs](https://git.cdot.io/cdot.io/scm-sdk-rs).

Early development: the command tree, global flags and error handling are in place. `scm tenant` keeps the credentials of your tenants on this machine, `scm workflows migrate-to-scm-cli` copies them from prisma-airs-cli, and `scm doctor` checks that they work. `scm iam` manages roles, service accounts, access policies and scopes, and `scm airs workspaces` the workspaces of Prisma AIRS. `scm airs gateway` shows them as the AI Gateway has them, manages the domains that it may call, its integrations with AI providers and with MCP servers, references to secrets in a vault that these can use, the providers and the MCP servers of a workspace, its configs, its guardrails, its API keys and its usage and rate limits, the guardrails of the whole tenant, its plugins, who can sign in to the gateway, and the gateways that you run yourself, shows what it counted in a workspace, the log records of single requests and who managed what, and sends a request to a model through it. `scm airs runtime` manages security profiles, custom topics, API keys and customer apps, shows deployment profiles, the applications that were scanned and their sessions, creates exception patterns, scans a prompt, a response or a file of prompts, shows the results and reports of earlier scans, and measures how well a custom topic works. `scm airs redteam` is for AI Red Teaming: it manages and tests the targets, manages and tries out the adapters that reach them, manages the channels of the network broker and the prompt sets with their prompts and properties, lists the attack categories and languages, starts scans and waits for them, shows them with their attacks and reports, aborts one, manages instances and their devices, gets the credentials for the registry, and shows and accepts the agreement. `scm airs model-security` manages the security groups and supply chain groups of AI model security and the settings of their rules, lists the rules, scans models and skills, labels the scans of models, shows the models and the skills that were scanned, manages the overrides that let a skill pass, and gets the address of the vendor's package index. `scm airs supplychain` shows the scans of AI skills by AgentGuard, what they found, its rules and its numbers. Everything else stops with exit 2: most of it answers "not available yet", and the rest of `scm airs gateway`, `scm airs model-security` and `scm airs runtime` "unknown command". This is a clean-room project: it starts with no code or history from prisma-airs-cli.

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
