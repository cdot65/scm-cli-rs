# scm-cli-rs

`scm`: one command line for everything managed through Strata Cloud Manager, including Prisma AIRS, Prisma Access, firewalls, Prisma Access Browser and Enterprise DLP. Built on [scm-sdk-rs](https://git.cdot.io/cdot.io/scm-sdk-rs).

Early development: the command tree, global flags and error handling are in place, but every domain still answers "not available yet" with exit 2. This is a clean-room project: it starts with no code or history from prisma-airs-cli.

## Build

You need Rust 1.89 or newer.

```sh
cargo build --release
target/release/scm --version
```

For a static Linux binary:

```sh
rustup target add x86_64-unknown-linux-musl
cargo build --release --package scm-cli --target x86_64-unknown-linux-musl
```

## Contribute

Start with [AGENTS.md](AGENTS.md): the invariants, the required checks and how issues are tracked. The behaviour is specified in [docs/DESIGN.md](docs/DESIGN.md), and the project's words are defined in [GLOSSARY.md](GLOSSARY.md).

## Licence

Apache-2.0. See [LICENSE](LICENSE).
