---
title: Contributing
description: How to report a problem or a vulnerability, and where to start in the scm-cli-rs repository.
---

# Contributing

The [repository on GitHub](https://github.com/cdot65/scm-cli-rs) is a mirror with the whole source and its history. The work happens on a private server of the maintainer, and a program copies it to GitHub. Numbers such as `#309` in the source and in commits are issues on that server, not on GitHub.

## Report a problem

Open an [issue on GitHub](https://github.com/cdot65/scm-cli-rs/issues). It helps to have:

- the command as you typed it, and what you expected
- the error line and the exit code
- the output of `scm --version`, and your system

Issues are public. Take out secrets, and names, IDs and addresses of your tenant. A [trace](command-grammar.md#debug-traces) of `--debug` has the requests without their contents, but read it before you attach it.

## Report a vulnerability

Do not open an issue for it. [Report it privately](https://github.com/cdot65/scm-cli-rs/security/advisories/new) on GitHub, which needs an account there: only the maintainer sees the report. Do not put a working secret into it.

## Change something

A pull request on GitHub cannot be merged, because the mirror would undo it. Open an issue first and describe the change.

Read these before changing anything:

- [AGENTS.md](https://github.com/cdot65/scm-cli-rs/blob/main/AGENTS.md): the invariants, the required checks and how changes are made. It applies to people and coding agents alike.
- [docs/DESIGN.md](https://github.com/cdot65/scm-cli-rs/blob/main/docs/DESIGN.md): what the CLI does. Change it in the same pull request as the behaviour.
- [GLOSSARY.md](https://github.com/cdot65/scm-cli-rs/blob/main/GLOSSARY.md): the words to use, and the ones to avoid.
- [Decision records](https://github.com/cdot65/scm-cli-rs/tree/main/docs/adr): decisions that are hard to reverse.

scm-cli is a clean-room project: no code, tests, CI or docs come from prisma-airs-cli.

## This site

The site lives in `docs-site/`. It needs Node.js and the pnpm version named in `docs-site/package.json`:

```sh
cd docs-site
pnpm install --frozen-lockfile
pnpm start
```

The [presentation](pathname:///guide/index.html) is made from `docs/guide/presentation.html`. `docs-site/scripts/presentation.mjs` copies it and makes a file for each of its three parts, each time the site is built. A link to a slide that is not there stops the build.

The [command reference](commands/index.md) is generated, so do not edit `docs-site/docs/commands/`. After changing a command, a flag or help text, run this from the repository root and commit the result:

```sh
cargo run --package scm-cli-reference
```

The tests fail while the committed pages are out of date. To run only the ones that check them:

```sh
cargo test --package scm-cli-reference --locked
```

Before opening a pull request, run the [required checks](https://github.com/cdot65/scm-cli-rs/blob/main/AGENTS.md#required-checks). A plain `cargo test` is not one of them: it tests every crate together, which can hide a missing SDK feature.

`pnpm build` is what CI runs. It fails on a broken link or anchor. Each change of `main` is then published here.
