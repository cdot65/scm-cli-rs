---
name: scm-cli
description: Current status, tenant commands and safety rules of scm, the Rust command line for Strata Cloud Manager built in the scm-cli-rs repository. Only scm tenant works, which saves the credentials of tenants on this machine, and the workflow that copies them from prisma-airs-cli. Use when the user asks to run or install scm-cli, register, switch or copy tenants with it, or asks what it can do.
---

# scm-cli

**The CLI is under construction.** Today `scm tenant`, `scm workflows migrate-to-scm-cli`,
`--version` (or `-V`) and `--help` work.
Everything else exits 2: a domain says it is not available yet, and a prisma-airs-cli wording gets
the name of its new form. It cannot sign in, read or change anything in Strata Cloud Manager.

## Registered tenants

They are credentials saved on this machine. These commands contact no server, so they cannot tell
whether the credentials are right.

```sh
scm tenant list --output json
scm tenant get --output json            # the selected one; add a name for another
scm tenant add <name> --tsg-id <id> --client-id <id> --client-secret-file <path>
scm tenant update <name> --client-id <id>
scm tenant update <name> --reset sase-endpoint
scm tenant switch <name>
scm tenant path <name> --output json
scm tenant remove <name> --force        # only after the user agreed
```

- Let the user run `scm tenant add` without a secret flag in their own terminal: it asks for the
  secret and hides it. Otherwise use `--client-secret-file` or `--client-secret-stdin`.
- Never open a tenant file. It holds the secret as plain text. `get` shows the rest.
- The first tenant is selected when it is added. After that, only `switch` changes the selection.
- `--tenant <name>` uses another tenant for one command: `get` or `path` without a name.

### Copy them from prisma-airs-cli

```sh
scm workflows migrate-to-scm-cli --dry-run --output json   # show the user, then run it without --dry-run
```

- It only reads the old folder, `~/.config/airs-cli` or `--from <dir>`. Never open or change it yourself.
- A name that is registered already is skipped. `--force` replaces it: only after the user agreed.
- `not_copied` names settings that scm has no place for, such as scanner keys. Tell the user to keep
  the old folder because of them.
- If one tenant is refused, nothing is copied. The error says why and what to do.

## What to do

- For any other task, tell the user that scm-cli cannot do it yet. Do not make up a command, or
  present a planned one as working.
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
