# scm CLI design

Status: proposed, awaiting confirmation (2026-12-21). Words are defined in [GLOSSARY.md](../GLOSSARY.md); the decisions that are hard to reverse are recorded in [docs/adr](adr/).

## 1. What it is

`scm` is one command line for everything managed through Strata Cloud Manager: Prisma AIRS, Prisma Access, firewalls, Prisma Access Browser, Enterprise DLP and the platform services they share. It is built from scratch on [scm-sdk-rs](https://git.cdot.io/cdot.io/scm-sdk-rs), with no code or history from prisma-airs-cli ([ADR 0004](adr/0004-clean-room-rebuild.md)).

- prisma-airs-cli keeps shipping. After scm-cli 1.0 it is maintained for a couple of major releases while people move.
- The Python `pan-scm-cli` is retired when scm-cli 1.0 ships. Its Best Practice Assessment commands are not carried over.

## 2. Command tree

```
scm
├── airs        runtime, gateway, redteam, model-security, supplychain, workspaces, mcp
├── sase        deployment, mobile-agent, ztna, adem, insights          + shared configuration
├── firewalls   setup devices, operations, network (zones, interfaces,  + shared configuration
│  (ngfw)        routing, NAT, PBF, DNS proxies)
├── browser     Prisma Access Browser
├── dlp         Enterprise DLP
├── iam  tenancy  subscription  incidents          platform domains
└── tenant  doctor  workflows                      the CLI itself
```

- **Product domains** (`airs`, `sase`, `firewalls`, `browser`, `dlp`) hold what a customer can buy on its own. **Platform domains** (`iam`, `tenancy`, `subscription`, `incidents`) hold services several products share.
- **Shared configuration** (objects, security, identity, the VPN and QoS parts of network, setup folders/snippets/labels/variables, commit, jobs) is the same command under both `firewalls` and `sase`. The folder a command names decides what it touches, not the domain it was typed under ([ADR 0002](adr/0002-shared-configuration-in-each-product-domain.md)). Help and docs describe each shared command once and show both spellings.
- **Workflows** all live in `scm workflows`: `workspace-bootstrap`, `gateway-provider-onboard`, `deploy` (was `strata-deploy`) and `migrate-to-scm-cli`.

## 3. Command grammar

One grammar for every product ([ADR 0003](adr/0003-one-command-grammar-across-products.md)):

- **Shape:** `scm <domain> <area> <resource> <verb> [<item>] [flags]`.
- **The item** is the first argument and may be a name or an ID. A name that matches more than one item fails with exit 1 and lists the matches. A singleton, a resource that always has exactly one item, takes no item: `get` and `update` act on the one there is.
- **Verbs:** `list`, `get`, `create`, `update` (only the fields given), `replace` (a whole definition from `--file`), `delete`, `export`, `import`. Things on this machine use `add` and `remove`. Actions such as `scan`, `commit` and `wait` are verbs in the same position.
- **Common flags** are defined once and mean the same everywhere:
  - `--file <path|->` for any input definition (`-` reads standard input).
  - `--name` filters a list by exact name; `--search` by partial match.
  - `--limit N` is a total (default 100); `--all` fetches everything; `--offset` or `--cursor` only where the API offers them.
  - Scope: `--workspace`, `--folder`, `--snippet`, `--device`, `--region`, written after the command.
  - Global: `--output pretty|table|json`, `--quiet`, `--debug`, `--tenant <name>`, written before or after the command.
- **Output:** `json` is the data itself, with every field and sorted keys: an array for a list, an object for one item. `table` prints a row per item. `pretty`, the default, prints a block per item.
- **Short names** stay where they help (`ls`, `rm`, `obj`, `sec`, `net`, `seb`), and `firewalls` also answers to `ngfw`.
- **Everyday commands** come from one shared implementation driven by a description of each resource; only actions and workflows are hand-written ([ADR 0005](adr/0005-one-implementation-for-everyday-commands.md)).
- **A test walks the whole command tree** and fails on any command that breaks these rules. Actions, singletons and short names are lists in that test, so adding one is a visible change.

## 4. The `airs` shortcut

Started as `airs`, the program is already inside the airs domain ([ADR 0001](adr/0001-airs-enters-the-airs-domain.md)):

- `airs runtime profiles list` is `scm airs runtime profiles list`.
- `airs dlp`, `airs tenant`, `airs doctor`, `airs iam` and `airs workflows` run the `scm` commands silently and are listed in `airs --help` under "From scm".
- Any other domain under `airs` stops with exit 2 and names the `scm` command, with `--help` too. A second `airs`, as in `airs airs runtime`, stops with exit 2 and says to leave it out. A name that is neither an area of `airs` nor a domain is an ordinary usage error.
- Global flags and `--version` work the same as with `scm`. Usage lines and errors spell each command as it is typed under the name the program was started with: `airs …` for what `airs` reaches, `scm …` for the rest.
- Only the exact base name `airs` in the program's first argument starts the shortcut. Any other name is `scm`: `AIRS`, `airs.exe`, a name that is not UTF-8, an empty name or none at all.
- An area of `airs` never has the name or short name of a domain, because `airs <name>` would then mean two things. The grammar test checks it.
- The shortcut is built and tested from the start, but packages install only `scm` until prisma-airs-cli is retired. Anyone can try it earlier through a link named `airs`.

## 5. Moving from prisma-airs-cli

Nothing old keeps working silently. An old wording stops with exit 2 and an error that names its new form. The Python CLI's verb-first wording (`scm show …`, `scm set …`) gets one message that links to the migration guide. The error names the new form even before its domain is available. The table shows new forms as `scm` commands. Started as `airs`, the error names the forms that `airs` reaches that way, such as `airs dlp`, `airs iam scopes` and `airs tenant add`. The Python CLI was never called `airs`, so its wordings are ordinary usage errors there.

| prisma-airs-cli | scm |
|---|---|
| `scm strata objects addresses list` | `scm firewalls objects addresses list` or `scm sase objects addresses list` |
| `scm strata network zones list` | `scm firewalls network zones list` |
| `scm strata deployment remote-networks list` | `scm sase deployment remote-networks list` |
| `scm strata incidents …` | `scm incidents …` |
| `scm strata operations commit` / `jobs` | `scm firewalls commit` / `scm sase commit` (duplicates dropped) |
| `airs runtime dlp …` | `scm dlp …` |
| `airs scopes …` | `scm iam scopes …` |
| `airs browser …`, `airs tenancy …`, `airs subscription …` | `scm browser …`, `scm tenancy …`, `scm subscription …` |
| `airs tenant create` / `delete` | `scm tenant add` / `remove` |
| `airs workflows strata-deploy` | `scm workflows deploy` |
| AIRS item, update and file commands | the common grammar in section 3 |

## 6. Tenants and local files

- A **tenant** is one Strata Cloud Manager tenant service group (TSG). Every command acts on exactly one.
- A **registered tenant** is the credentials and settings saved on this machine for one tenant. They live only in `~/.config/scm-cli` (or `$XDG_CONFIG_HOME/scm-cli`). Tenant files are the only source of credentials and endpoints; nothing is read from environment variables.
- `scm tenant add` and `remove` manage registered tenants. `scm tenancy create` and `delete` manage tenants in the cloud.
- `scm workflows migrate-to-scm-cli [--from <dir>]` copies tenants from `~/.config/airs-cli` once. Nothing else reads that folder. The error shown when no tenant is registered mentions the workflow.

## 7. Requirements carried over

These are requirements prisma-airs-cli learned the hard way, written fresh here:

- Secrets never appear on the command line (`*-stdin`, `*-file`, `--file -`), in output, in debug traces or in error messages. Sensitive values are redacted, and API models are never printed with debug formatting.
- Deletes and other destructive changes prompt unless `--force`. `--dry-run` changes nothing. When unsure, commands fail rather than guess.
- Usage errors never repeat what was typed, because any argument may be a secret. They name only known commands, flags and accepted values.
- Exit codes: `0` ok, `1` operational error, `2` usage error, `130` and `143` for signals. Standard output carries data only; status and errors go to standard error.
- Errors are text on standard error whatever `--output` says. With `--output json`, a failed command leaves standard output empty, and scripts read the exit code. `--help` and `--version` print text on standard output with exit 0. There is no `help` command: `scm help` is a usage error that names `scm --help`.
- A closed standard output pipe (`scm … | head`) is not an error. Any other failed write to standard output exits 1.
- `pretty` and `table` output, status and errors show control characters from API data as visible escapes, such as `\u{1b}`, so data cannot control the terminal. Characters that reorder text or show nothing, such as bidirectional controls and tag characters, are shown the same way.
- SIGINT and SIGTERM cancel requests in flight. A second signal, or three seconds without the command stopping, ends the program at once. So does the first signal when no request can be in flight, such as at a prompt or while output is written.
- Tests never contact a host other than the local machine.
- No `unsafe`, and no `unwrap()` or `expect()` outside tests.
- The agent skill `scm-cli` keeps `SKILL.md` to 100 lines or fewer and never suggests IAM role names.

## 8. Names and packages

| What | Name |
|---|---|
| Repository | `cdot.io/scm-cli-rs`, private until the first 0.x preview, then mirrored to `cdot65/scm-cli-rs` with its docs site |
| Crates | `scm-cli`; any published library crates are named `scm-cli-*` |
| npm | `@cdot65/scm-cli` |
| Homebrew | tap `cdot65/scm-cli`, formula `scm-cli` |
| Agent skill | `scm-cli` |
| Installed commands | `scm` only, until prisma-airs-cli is retired; then `airs` as well |
| SDK | `scm-sdk`, pinned to an exact version |

prisma-airs-cli also installs a `scm` command. A 9.x release warns that it is going away, and prisma-airs-cli 10.0 removes it so both packages can be installed side by side. Until then, only one of the two can be installed at a time.

## 9. Release plan

0.x previews add domains one at a time:

1. The foundation: `tenant`, `doctor`, output and errors, the grammar test, `iam` and `tenancy`.
2. `airs`.
3. Shared configuration, with `firewalls` and `sase`.
4. `browser`, `dlp`, `subscription` and `incidents`.

1.0 ships when scm-cli does everything prisma-airs-cli 9.x does. prisma-airs-cli's migration window starts then, and `airs` joins the scm-cli packages when it ends.

## 10. Outside this design

- Best Practice Assessments (from the Python CLI) may return as a later feature.
- The Prisma AIRS Harness renames its own `airs` command before scm-cli installs `airs`.
- The future Desktop app keeps credentials in the operating system's key vault and does not read either config folder.
- Work in prisma-airs-cli: the `scm` deprecation warning in 9.x and its removal in 10.0.
