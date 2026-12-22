---
name: scm-cli
description: Current status and safety rules of scm, the Rust command line for Strata Cloud Manager built in the scm-cli-rs repository. The CLI is under construction and manages nothing yet. Use when the user asks to run or install scm-cli, or asks what it can do.
---

# scm-cli

**The CLI is under construction.** Today `scm` answers `--version` (or `-V`) and `--help`.
Everything else exits 2: a domain says it is not available yet, and a prisma-airs-cli wording gets
the name of its new form. It cannot sign in, read or change anything in Strata Cloud Manager.

## What to do

- Tell the user that scm-cli cannot do the task yet. Do not make up a command, or present a planned
  one as working.
- Check which program `scm` is before running it: prisma-airs-cli and the Python `pan-scm-cli` also
  install a command with that name. This CLI prints a bare version number that starts with `0.`:

  ```sh
  command -v scm
  scm --version
  ```

- Do not use `airs` to reach this CLI. It does not install that command; an `airs` on the machine is
  most likely prisma-airs-cli.
- There are no packages. In a checkout of the repository, with Rust 1.89 or newer:

  ```sh
  cargo build --release
  target/release/scm --version
  ```

- `scm --help` lists the domains and marks the ones that are not available yet. A new form named in an
  error may not work yet either.
- For planned behaviour, read `docs/DESIGN.md` in the repository, and say that it is a plan.

## Rules

They hold now and for every command added later.

- Never put a secret on the command line, in a prompt or in output.
- Never suggest or guess an IAM role name. Ask the user which role to use.
- Ask the user before any delete or other destructive change, and before using `--force`.
- If something is unclear, stop and ask instead of guessing.
- Exit codes: `0` ok, `1` operational error, `2` usage error, `130` for SIGINT, `143` for SIGTERM, `129` for SIGHUP, `131` for SIGQUIT.
- Standard output carries data only. Read status and errors from standard error.
