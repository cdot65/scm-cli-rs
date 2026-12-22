---
title: Contributing
description: Where to start in the scm-cli-rs repository.
---

# Contributing

The [repository](https://git.cdot.io/cdot.io/scm-cli-rs) is private for now, so the links on this page need an account with access.

Read these before changing anything:

- [AGENTS.md](https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/AGENTS.md): the invariants, the required checks and how changes are made. It applies to people and coding agents alike.
- [docs/DESIGN.md](https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/docs/DESIGN.md): what the CLI does. Change it in the same pull request as the behaviour.
- [GLOSSARY.md](https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/GLOSSARY.md): the words to use, and the ones to avoid.
- [Decision records](https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/docs/adr): decisions that are hard to reverse.

scm-cli is a clean-room project: no code, tests, CI or docs come from prisma-airs-cli.

## This site

The site lives in `docs-site/`. It needs Node.js and the pnpm version named in `docs-site/package.json`:

```sh
cd docs-site
pnpm install --frozen-lockfile
pnpm start
```

The [command reference](commands/index.md) is generated, so do not edit `docs-site/docs/commands/`. After changing a command, a flag or help text, run this from the repository root and commit the result:

```sh
cargo run --package scm-cli-reference
```

The tests fail while the committed pages are out of date. To run only the ones that check them:

```sh
cargo test --package scm-cli-reference --locked
```

Before opening a pull request, run the [required checks](https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/AGENTS.md#required-checks). A plain `cargo test` is not one of them: it tests every crate together, which can hide a missing SDK feature.

`pnpm build` is what CI runs. It fails on a broken link or anchor. Nothing publishes the site yet.
