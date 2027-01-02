# 3. Using scm

This page is for whoever types `scm` commands, by hand or in a script. It goes from the installation to a push, and ends with
ten everyday tasks. What to do after an error is in [When something fails](04-when-something-fails.md). Why the program
behaves like this is in [How it works](02-how-it-works.md).

State: 2027-01-02, the source on `main`, which can be newer than the last release, 0.1.5. The real program accepts every
command here as it is typed. The outputs come from a small made-up server on the same machine or from the documents, not
from a real tenant, and some are shortened. The names in them, such as `lab` and `Texas`, are made up too. What was
tried with a real tenant is in the [overview of the site](../../docs-site/docs/index.md#status) and in the help of many
commands.

## Before you start

| You need | For what |
|---|---|
| Rust 1.89 or newer and a C compiler | Only to [build it](#build-it) yourself |
| The TSG ID of a tenant | A *tenant* is one Strata Cloud Manager tenant, which is one tenant service group (TSG) |
| The client ID and client secret of a service account | A *service account* is a login for programs. `scm` signs in with it. It can do nothing before an access policy gives it a role: ask who manages the tenant |
| A scanner API key or token | Only for runtime scans of Prisma AIRS. The scanner does not take the service account |

## Install it

1. Look for another `scm` on your computer: `command -v scm`. prisma-airs-cli and the Python `pan-scm-cli` install a
   command with that name too. Keep only one, or put this one in a folder that is not
   in `PATH` and start it with its whole path.
2. Download the archive for your computer and `SHA256SUMS` from the
   [releases page](https://github.com/cdot65/scm-cli-rs/releases). You can also [build it](#build-it).
3. Check the archive, unpack it, and copy `scm` into a folder of your `PATH`. [Install scm](../../docs-site/docs/install.md)
   has the commands for Linux and macOS, and how to upgrade and remove it.
4. `scm --version` answers with the bare version, such as `0.1.5`. Another answer is another program.

This page can be ahead of your version. If your `scm` does not know a command or a flag from here, look at its `--help`
and into the [changelog](../../CHANGELOG.md).

## Build it

You need this only if you do not use an archive.

```sh
git clone https://github.com/cdot65/scm-cli-rs.git
cd scm-cli-rs
cargo build --release
target/release/scm --version
```

The answer is the version in `Cargo.toml`, which is higher than that of the newest release. `--version` takes no other argument. The program is one file, so you can copy it into a folder of
your `PATH`. If `~/.local/bin` is not there, run `mkdir -p ~/.local/bin` first:

```sh
install -m 755 target/release/scm ~/.local/bin/scm
```

There is no shell completion. No `completion` command exists, and the program writes no completion file. Use `--help`
at every level instead: `scm --help`, `scm firewalls --help`, `scm firewalls objects addresses create --help`. There is
no `help` command either.

**The name `airs`.** If the program is started under the name `airs`, for example through a symbolic link, it is already
inside `scm airs`. `airs runtime scan` is then the same as `scm airs runtime scan`. No package makes that link yet.

## Register a tenant

A *registered tenant* is the credentials and settings of one tenant, saved on this machine. `scm tenant` manages them
and never changes anything in the cloud.

1. Register it. `scm` asks for the client secret and does not show what you type:

   ```sh
   scm tenant add lab --tsg-id 1234567890 --client-id example@1234567890.iam.panserviceaccount.com
   ```

   ```text
   added and selected the tenant lab
   ```

2. Check it. This signs in and reads once, and changes nothing:

   ```sh
   scm doctor
   ```

   ```text
   Check:  token
   Status: ok
   Detail: https://auth.apps.paloaltonetworks.com/oauth2/access_token gave an access token
   ```

   There are five checks: `version`, `configuration`, `tenant`, `token` and `api`. All have to be `ok`.
   [What a failure means](04-when-something-fails.md#what-doctor-checks) is on the next page.

The first tenant that you add is *selected*: commands use it unless you name another.

```sh
scm tenant list --output table
scm tenant use lab                                                # select it
scm firewalls objects tags list --folder Texas --tenant prod      # another one, for this command only
scm tenant update lab --client-secret-prompt                      # a new secret
scm tenant remove lab                                             # asks first
```

```text
Name  Selected  TSG ID      Client ID                                     Region
lab   true      1234567890  example@1234567890.iam.panserviceaccount.com  -
prod  false     1234567891  example@1234567891.iam.panserviceaccount.com  -
```

- **`tenant update` and `tenant remove` cannot be undone.** They change only this machine, and have no `--dry-run`. The
  old secret is gone from here, and `scm` never shows it. Stop if you do not have the new secret, or the old one
  somewhere safe. After an `update`, run `scm doctor --tenant lab`: `token` and `api` have to be `ok`. After a wrong
  `remove`, use `tenant add` again, also with its region, its other keys and its endpoints if it had any. If it was the
  selected one, then run `scm tenant use lab`.
- **`tenant use` changes the choice for every shell of yours.** In a script, and before anything that changes a tenant,
  give `--tenant <name>`.
- **There is no flag for the secret itself,** because other users of the machine can see a command line. Use the
  question, `--client-secret-stdin` or `--client-secret-file <path>`.
- **`scm` reads no credentials from environment variables.** They are in `~/.config/scm-cli/tenants/<name>.toml`, or
  under `$XDG_CONFIG_HOME`. The file has the secret as plain text. Never commit or share it.
- **Folders need mode `0700` and files `0600`.** `scm` refuses anything more open and does not repair it.
- **A region** is needed for `scm incidents`, `scm sase insights` and `scm sase ztna`: `scm tenant update lab --region americas`. `scm`
  never guesses one.
- **Tenants of prisma-airs-cli** can be copied: `scm workflows migrate-to-scm-cli --dry-run`, then without `--dry-run`.

More: [Registered tenants](../../docs-site/docs/tenants.md).

## One grammar for everything

```text
scm <domain> <area> <resource> <verb> [<item>] [flags]
scm firewalls objects addresses get     www     --folder Texas
```

| Part | What it is | Examples |
|---|---|---|
| Domain | One product or one shared service | `firewalls` (or `ngfw`), `sase`, `airs`, `iam`, `tenant`, `workflows` |
| Area | A part of it | `objects` (or `obj`), `security` (or `sec`), `network` (or `net`), `setup`, `runtime` |
| Resource | A kind of thing | `addresses`, `rules`, `folders`, `external-dynamic-lists` (or `edl`) |
| Verb | What to do | `list`, `get`, `create` and so on |
| Item | One thing of that kind, by name or ID | `www` |

A small domain leaves parts out: `scm tenant list`, `scm iam roles list`, `scm firewalls commit`.

**`firewalls` and `sase` share most of their configuration.** `scm firewalls objects addresses` and
`scm sase objects addresses` are the same command. The folder decides what it touches, not the domain. Only
`scm firewalls` has `setup devices`, `operations` and parts of `network`. Only `scm sase` has `deployment`,
`mobile-agent`, `ztna`, `insights` and `adem`.

### The verbs

| Verb | What it does | Note |
|---|---|---|
| `list` (`ls`) | Shows the items | 100 at most, unless you give `--limit <n>` or `--all` |
| `get` | Shows one item | |
| `create` | Makes one, from flags or `--file` | Not both: with `--file`, the name is in the file too |
| `update` | Changes only what you give | Keeps the rest. The last change wins |
| `replace` | Puts a whole new definition in its place | What the file leaves out is gone |
| `delete` (`rm`) | Deletes one | Asks first |
| `export` | Writes items to a file or standard output | Only what lives in the folder, and no secrets |
| `import` | Creates what is missing, updates what differs, or leaves it with `--if-exists skip` | Finds items by name. Deletes no item, but a list in the file replaces the whole list |

Not every resource has all of them. Some have actions of their own in the same place, such as `move`, `scan` and `wait`.
On your own machine the words are `add` and `remove`, not `create` and `delete`.

### Flags that you meet everywhere

| Flag | What it does |
|---|---|
| `--folder`, `--snippet`, `--device` | Says where the item lives |
| `--file <path>` | Reads the definition. `-` is standard input |
| `--name`, `--search` | With `list`: the exact name, or a part of what is shown |
| `--dry-run` | Shows what would change, and changes nothing. It can still read from the service |
| `--force` | Leaves out the question |
| `--output pretty`, `table` or `json` | The form of the data |
| `--quiet` | Leaves out status messages. Errors stay |
| `--debug` | Writes a [trace](04-when-something-fails.md#make-and-read-a-debug-trace) |
| `--tenant <name>` | Uses this registered tenant once |

## Output

**Standard output has only data. Messages and errors go to standard error.** So a pipe never gets a message.

| Form | For whom |
|---|---|
| `pretty` (default) | People: a block for each item |
| `table` | People: a row for each item |
| `json` | Programs: every field, also those that `scm` does not know |

`pretty` and `table` leave fields out. A `list` in JSON is always an array, also with one item or none:

```sh
scm firewalls objects addresses list --folder Texas --all --output json
```

```json
[
  {
    "folder": "Texas",
    "fqdn": "www.example.com",
    "id": "00000000-0000-4000-8000-000000000007",
    "name": "www",
    "tag": [
      "web"
    ]
  }
]
```

A known secret is shown as `[redacted]`, in every form. If `--limit` cut the list, a message on standard error says so:
`showing 100 items; there may be more, which --all shows`. With `--quiet` you do not see it, so use `--all` in scripts.

## Folders, snippets and devices

An item of the shared configuration lives in exactly one *container*:

- **A folder** is a place in the tree of the tenant. Folders and firewalls below it *inherit* what is in it.
- **A snippet** is a set of configuration that is not in the tree. Folders *use* it. One snippet can be used by many
  folders, so a change reaches all of them.
- **A device** is one firewall.

```sh
scm firewalls setup folders list --all --output table
scm firewalls setup snippets list
scm firewalls setup devices list --all
```

You always have to say where to look. `scm` never assumes a folder.

### Inherited items

`list` shows also what a folder inherits. Look at the column `Folder`:

```text
Name    ID                                    Folder  Snippet  Device  Color  Comments
web     00000000-0000-4000-8000-000000000006  Texas   -        -       -      -
shared  00000000-0000-4000-8000-000000000008  All     -        -       -      -
```

Here `shared` lives in `All`, and `Texas` only inherits it. Every command on one item finds it by name only where it
lives:

```text
$ scm firewalls objects tags delete shared --folder Texas --force
error: no tag with that name or ID lives in the container given; there is one in the folder All, so name that container to act on it
```

That is on purpose. A change in `All` reaches every folder below it, so you have to say `All` yourself. With an ID you
need no folder, and the item is changed where it lives.

`export` leaves out what is inherited, and says how many items that were. The vendor's own items are only shown: every
change of them is refused.

### Attach a snippet

```sh
scm firewalls setup snippets associate branch-dns --folder Texas --dry-run
```

```text
dry run: would attach the snippet branch-dns to the folder Texas, with 2 folders (Austin, Dallas) and 1 firewall below it; nothing changed
```

`disassociate` takes it away and asks first.

## Change something

1. **Try it with `--dry-run`.** You see the item as it would be.

   ```sh
   scm firewalls objects addresses update www --ip-netmask 192.0.2.10 --folder Texas --dry-run
   ```

2. **Do it:** the same command without `--dry-run`.
3. **Push it** later with [`commit`](#commit-and-jobs), alone or together with other changes. After each change `scm`
   reminds you:

   ```text
   a change is not live before it is pushed, with `scm firewalls commit` or `scm sase commit`, which do the same
   ```

What you should know about changes:

- **A flag for a list gives the whole list.** `update --tag web` removes all other tags. Repeat the flag for each value.
  Groups also have `--add-member` and `--remove-member`.
- **You cannot empty a text with `update`,** except the description of a firewall (`setup devices update --description=""`). A real tenant refused `--description ""`
  ([source](../../docs-site/docs/shared-configuration.md#change-them)). Use `replace` with a file that
  does not have the field.
- **`scm` does not check whether a name in an item exists. The service does,** with HTTP 400. So create tags before
  addresses, and addresses before groups and rules.
- **An unknown field in a file is not always an error.** In a test, `import` of a tag with `colour` in place of `color`
  sent that field and said `updated`. Look at the result with `get --output json`. Some resources, such as
  `applications`, refuse an unknown field.
- **Most secrets stay if you say nothing of them,** such as the password of an LDAP profile or the pre-shared key of an
  IKE gateway. Some are needed again with each change: see [Items with a secret](#items-with-a-secret).
- **Two people at once:** for shared configuration, `scm` cannot notice that somebody changed the item a second before
  you.
- **Save the item before `update`, `replace` or `delete`:**
  `scm firewalls objects addresses export www --folder Texas --to-file www-before.yaml`. Stop if the dry run names another
  item or folder than you meant.
- **To go back,** do not push. Run `import --file www-before.yaml --dry-run`, then without `--dry-run`. This creates a
  deleted item again, with a new ID. A field that you added stays: take it out with `replace`. Secrets are not in the
  file, so you need them from somewhere else. Then look with `get --output json`.

### Items with a secret

The service never shows a secret in clear. What a change does with one depends on its kind:

| Secret | If you say nothing of it |
|---|---|
| LDAP bind password, RADIUS and TACACS+ servers, pre-shared key of an IKE gateway, BGP and OSPF authentication profiles, passcode and uninstall password of agent profiles, passwords of HTTP profiles, external dynamic lists and PPPoE, OSPF and OSPFv3 in a logical router | **It stays,** with `update`, `replace` and `import` |
| The same, but the address or the protection of the connection changes, such as `--ssl`, or the `spi` or algorithm of an OSPFv3 key | The change is refused, and nothing is sent. Give the secret again |
| A server or a key in a list that is new, or has a new name | It needs its own secret |
| Every other one, such as BGP of remote networks and service connections, post-quantum keys and keytabs | The change is refused until you give the secret |

To give a new one, put it into a file that only you can read, or into standard input:

```sh
scm firewalls identity ldap-profiles update corp --bind-password-file new.secret --folder Texas --dry-run
```

- **This is new since 0.1.0,** which asks for most secrets with each change.
- **Nobody has checked a sign-in with a real server after a push.** One real tenant kept the secrets. Try a sign-in after
  your first push of such an item.
- **An export never has a secret.** To copy an item to another folder, put its secrets into the file.
- **Always give the secret itself,** never the encrypted text, which begins with `-AQ==`. `scm` refuses that text for the
  secrets that stay, but does not look for it in the others.

## Export and import

```sh
scm firewalls objects addresses export --folder Texas --to-file addresses.yaml
scm firewalls objects addresses import --file addresses.yaml --dry-run
scm firewalls objects addresses import --file addresses.yaml
```

The file is YAML, or JSON with `--output json`. Only you can read it. Each item says where it is from:

```yaml
- folder: Texas
  id: 00000000-0000-4000-8000-000000000007
  ip_netmask: "192.0.2.10"
  name: www
  tag:
  - web
```

`import` reports each item as `created`, `updated`, `unchanged`, `skipped` or `failed`, and exits with 1 if one
failed. With `--dry-run` the words are `would create` and `would update`. The whole file is checked before the first change.

**To add only what is missing,** use `--if-exists skip`: an item that is there stays as it is and is `skipped`. With
`--if-exists fail`, nothing is imported if one is there. `workflows deploy` has the flag too
([source](../../docs-site/docs/shared-configuration.md#leave-out-what-is-there-or-stop-at-it)).

**To another folder** you need `--retarget`, because the file names the old one. **An item that lives there already and has
the same name is changed to what the file says.** So first export the items of the other folder to a file of their own.
Then run the command with `--dry-run`. Stop if you see `would update` for an item that you did not want to change. If it
went wrong, delete what was `created`, and import the saved file for what was `updated`
([source](../../docs-site/docs/shared-configuration.md#import-into-another-folder)):

```sh
scm firewalls objects addresses import --file addresses.yaml --folder Ohio --retarget --output table
```

```text
Item  From          To           Result   Detail
www   folder Texas  folder Ohio  created  -
```

**Secrets:** an export has `[redacted]` in their place, and `import` refuses the file until you put them in or remove
the field. Without the field, an item that is there already [can keep its secret](#items-with-a-secret). With a secret in
it, keep the file private.

## Rules

Rules are items of a folder too, with three differences.

**Each folder has two lists of rules.** The *rulebase* `pre` comes before the rules of the folders below, `post` after
them. Every command for security, decryption, authentication, application override, QoS and NAT rules needs
`--rulebase pre` or `--rulebase post`. PBF rules have no rulebase.

**The order counts.** A firewall uses the first rule that fits. The service chooses the place of a new rule, and neither
`create` nor `import` moves one. `move` does:

```sh
scm firewalls security rules list --folder Texas --rulebase pre --output table
scm firewalls security rules move allow-web --before deny-all --folder Texas --rulebase pre --dry-run
```

`move` takes exactly one of `--top`, `--bottom`, `--before <rule>` and `--after <rule>`, and asks nothing, because
another `move` can undo it. So note which rule stands before it now. If the list has places of snippets,
`--top` is not the very top: on one tenant the rule went before the last of four places, and three stayed above it. So
look at the list again afterwards. NAT and PBF rules have no `move`: change their order in the web interface.

**A snippet mixes both lists.** On a real tenant, the service gave the rules of `pre` and `post` of a snippet in one
list and did not say which is which. `scm` cannot tell them apart either, and says so.

At the start of a list you may see entries with a name but no settings. They are the places of attached
snippets. `scm` shows them and refuses to change them.

Nobody has tried rules with real traffic yet. More: [Security rules](../../docs-site/docs/security-rules.md).

## Commit and jobs

Every change goes into the *candidate configuration* first. A *commit* pushes it to the firewalls and to Prisma Access.
The web interface calls this a push.

> **`scm` cannot take a push back.** It takes whole folders, never one item, and can reach every firewall below them.

1. Look first. This only reads, and pushes nothing:

   ```sh
   scm firewalls commit --folder Texas --description "ticket 4711" --dry-run
   ```

   ```text
   a push to the tenant lab (TSG ID 1234567890)
   folder Texas, with 2 folders (Austin, Dallas) and 1 firewall below it
   changes: only those of the service account that scm signs in with, example@1234567890.iam.panserviceaccount.com
   description: ticket 4711
   configuration jobs that have not ended: none
   the push may reach every folder and firewall below, and for a folder of Prisma Access its users; scm cannot take it back
   scm cannot show the changes themselves, which are in the web interface of Strata Cloud Manager
   dry run: nothing was sent
   ```

2. Look at the changes themselves in the web interface. **Stop** if the dry run names a tenant, a folder or a number of
   firewalls that you did not expect, if a configuration job has not ended, or if you see a change that you do not know.
3. Run it without `--dry-run`, and answer `y`. In December 2026, a push to one firewall took about 3 minutes, and one of
   `Mobile Users` about 70 seconds ([source](../../docs-site/docs/shared-configuration.md#push-the-changes)).

   ```text
   the service accepted the push as the job 1234; `scm firewalls jobs wait 1234 --tenant lab` waits for it
   the job 1234 and the 1 job below it have ended with OK
   ```

**Whose changes go:** only those of the service account that `scm` uses. `--admin <who>` takes those of somebody else.
`--admin all` takes those of everybody, also half-finished ones.

Ask the others before you use `--admin all`.

**A wrong change is live?** `scm` cannot undo the push. Correct the configuration, look at it with `--dry-run`, and push
again. If that takes too long, the web interface can restore an earlier version, see [Config Version Snapshots](https://docs.paloaltonetworks.com/strata-cloud-manager/navigation/configuration-scm/operations/config-snapshot).
Nobody has tried that here. If the push ended with an error, read [Pushes and their jobs](04-when-something-fails.md#pushes-and-their-jobs)
first.

**Prisma Access may need more.** By the guide of prisma-airs-cli, the first push, and each that brings in mobile users or
remote networks, needs the folders `Mobile Users`, `Remote Networks` and `Service Connections` together and
`--admin all`. On our tenant the three were delivered together without `--admin all`, but not as its first push, and nobody
used any of them there. So try it without first ([source](../../docs-site/docs/shared-configuration.md#push-the-changes)).

**Not tried yet:** `--admin all`, another administrator, and several firewalls in one push.

A push starts a *configuration job*, with one job below it for each target. Exit code 0 means that all of them ended
with `OK`. With `--no-wait` it means only that the service accepted the push. Then wait for it with
`scm firewalls jobs wait <ID>`.

```sh
scm firewalls jobs list --all --output table     # without --all, a new job can be missing
scm firewalls jobs list --parent-id 1234
scm firewalls jobs get 1235                      # the reason of a failure is in Details
scm firewalls jobs wait 1234 --wait-timeout 1800
```

`commit` waits up to 600 seconds. `--wait-timeout` changes that, and `--no-wait` only prints the ID of the job. Ctrl-C
stops the waiting, not the push.

## Deploy a folder of files

`scm workflows deploy` imports many files in the right order: tags, addresses, groups, then profiles, zones and rules.
The name of a file is the name of its command:

```text
config/
├── objects/
│   ├── tags.yaml
│   └── addresses.yaml
└── security/
    └── rules.pre.yaml
```

```sh
scm workflows deploy --dir config --dry-run --output table
scm workflows deploy --dir config
scm workflows deploy --dir config --commit --commit-folder Texas --description "ticket 4711"
```

```text
File                     Item       Result        Detail
objects/tags.yaml        web        unchanged     -
objects/tags.yaml        prod       would create  -
objects/addresses.yaml   shop       would create  -
security/rules.pre.yaml  allow-web  unchanged     -
```

- **Nothing else may be in the folder,** not even a `README.md`.
- **It takes** `objects`, `identity`, `network`, `security`, `deployment` and `mobile-agent`. It does not take folders,
  snippets, labels, variables, or anything of `ztna`.
- **It deletes no item and orders no rules.** But a file of `mobile-agent locations` is the whole list: a location that is
  not in it goes away.
- **Without `--commit` nothing is pushed.** With it, everything in [Commit and jobs](#commit-and-jobs) holds: `scm`
  cannot take the push back. Run the same line with `--dry-run` first. Stop if it names a folder or an item that you did not
  expect. It pushes also if every item was `unchanged`.
- **A failure does not undo the items before it.** They stay in the candidate configuration, and nothing is pushed. After
  an error of the push itself, look at `scm firewalls jobs list --all` before you run it again.
- **The first file with a failure ends it.** Correct the cause and run the same command again. After
  `--if-exists fail`, use `--if-exists skip` the second time.

More: [Deploy a folder of files](../../docs-site/docs/deploy.md).

## Work with Prisma AIRS

`scm airs` has `runtime`, `gateway`, `redteam`, `supplychain` and `workspaces`. The grammar is the
same, but items belong to a workspace or to the tenant, not to a folder. They are not part of the candidate
configuration, so there is no commit.

A *runtime scan* asks whether a security profile allows a prompt or the response of a model:

```sh
scm tenant update lab --scanner-api-key-prompt      # once
scm airs runtime scan --profile strict "Which birds visit in winter?"
```

```text
Action:            allow
Category:          benign
Found in prompt:   {"injection":false}
Found in response: -
Profile:           strict
…
```

| What happened | Exit code | With `--fail-on-block` | Standard output |
|---|---|---|---|
| Allowed | 0 | 0 | The answer |
| Blocked | 0 | **1** | The answer |
| Failed, or no clear verdict | 1 | 1 | Nothing |

- **Use the name of the profile.** Its ID changes with every change of the profile.
- **Never give somebody else's prompt as an argument.** A prompt such as `--help` would be read as a flag, with exit
  code 0. Use `--prompt-file -`.
- **Each scan costs quota,** and `scm` never repeats one.

| For | Command |
|---|---|
| Many prompts from a CSV file | `scm airs runtime scan-batches start --profile strict --file prompts.csv --to-file results.json` |
| Earlier scans | `scm airs runtime scan-results search --days 7 --action block` |
| Security profiles | `scm airs runtime profiles list` |
| A new workspace with its scope and roles | `scm workflows workspace-bootstrap --workspace-name birds --dry-run` |

## Scripts and CI

Exit code `0` is success, `1` means that it could not be done, `2` that the command was typed wrongly or is not
available yet. The whole table is in [When something fails](04-when-something-fails.md#first-look).

Rules for a script:

1. Name the tenant with `--tenant`, always.
2. Read only standard output, with `--output json` and `--all`.
3. Give `--force` to what asks first, such as `delete`, `disassociate`, `commit` and `deploy --commit`. Without a
   terminal and without `--force` they stop with exit code 1, and nothing changes.
4. Take the exit code of `scm` itself. In a pipe, use `set -o pipefail`.
5. After a failed `create`, `delete` or `commit`, do not simply repeat it. Read
   [The answer was lost](04-when-something-fails.md#the-answer-was-lost) first.

A CI job that checks files and pushes nothing. `CLIENT_ID`, `CLIENT_SECRET` and `TSG_ID` are secrets of the CI system,
and `scm` gets them in a folder of its own:

```sh
set -euo pipefail
XDG_CONFIG_HOME=$(mktemp -d); export XDG_CONFIG_HOME
trap 'rm -rf "$XDG_CONFIG_HOME"' EXIT

printf '%s' "$CLIENT_SECRET" |
  scm tenant add ci --tsg-id "$TSG_ID" --client-id "$CLIENT_ID" --client-secret-stdin --quiet > /dev/null

scm doctor --tenant ci
scm workflows deploy --dir config --tenant ci --dry-run --output table
```

## Ten everyday tasks

Leave `--tenant` out if the right tenant is selected.

### 1. Find out where an address is defined

```sh
scm firewalls objects addresses list --folder Texas --name www --output table
```

The columns `Folder` and `Snippet` say where it lives.

### 2. Add a server and put it into a group

```sh
scm firewalls objects addresses create --name shop --fqdn shop.example.com --tag web --folder Texas
scm firewalls objects address-groups update web-servers --add-member shop --folder Texas --dry-run
scm firewalls objects address-groups update web-servers --add-member shop --folder Texas
```

### 3. Save the objects of a folder in Git

```sh
mkdir -p config/objects
for kind in tags addresses address-groups services; do
  scm firewalls objects "$kind" export --folder Texas --to-file "config/objects/$kind.yaml" --force || break
done
```

Look for `[redacted]` in files of other areas before you use them again.

### 4. Copy tags and addresses to another folder

Tags first, because the service refuses an address with an unknown tag. Run each command with `--dry-run` before, and look
for `would update`: that item is in `Ohio` already and would be changed. Afterwards push the folder `Ohio`.

```sh
scm firewalls objects tags import --file config/objects/tags.yaml --folder Ohio --retarget
scm firewalls objects addresses import --file config/objects/addresses.yaml --folder Ohio --retarget
```

### 5. Add a security rule above another one

Run each of the first two commands with `--dry-run` before. The last one shows the order that the service has. Then
push, and look at the firewall with `operations device rules`. One real firewall listed its rules in the same order,
also after a `move` and a push. Nobody has tried with traffic whether it uses them in that order.

```sh
scm firewalls security rules create --name allow-web --action allow --from trust --to untrust --source any \
  --source-user any --destination any --application ssl --application web-browsing --service application-default \
  --category any --folder Texas --rulebase pre
scm firewalls security rules move allow-web --before deny-all --folder Texas --rulebase pre
scm firewalls security rules list --folder Texas --rulebase pre --output table
```

### 6. Turn a rule off for a while

```sh
scm firewalls security rules update allow-web --disabled true --folder Texas --rulebase pre
```

Later `--disabled false`. Both need a push.

### 7. Push, and find out why it failed

```sh
scm firewalls commit --folder Texas --description "ticket 4711" --dry-run
scm firewalls commit --folder Texas --description "ticket 4711"
scm firewalls jobs get 1235        # the ID that the error names
```

### 8. See what is really on a firewall

```sh
scm firewalls operations device rules --device 007951000012345 --output json
```

This changes nothing, but starts a job on the firewall. The answer has no disabled rules, and did not have the NAT rule
that was tried. The serial number is in `scm firewalls setup devices list`.

### 9. Make a service account for a program

```sh
scm iam service-accounts create --name reporter --description "Weekly report" --secret-output reporter.secret
```

Nobody has tried `create` or `reset` of a service account with a real tenant yet. The service shows the client secret
only once. `--secret-output` writes it to a new file that only you can read. Run it with `--dry-run` first. It worked if
the exit code is 0 and the file is there. If the answer or the file was lost, do not create a second account. Look with
`scm iam service-accounts list`, then run `scm iam service-accounts reset reporter --secret-output new.secret`. The old
secret stops working then. The account can do nothing before an access policy gives it a role: see [Identity and
access](../../docs-site/docs/iam.md).

### 10. Let a script decide with a scan

```sh
if printf '%s' "$prompt" |
  scm airs runtime scan --profile strict --prompt-file - --fail-on-block --output json > verdict.json; then
  echo "allowed"
elif [ -s verdict.json ]; then
  echo "blocked"
else
  echo "nobody knows, so not allowed"
fi
```

## Where to look things up

| For | Where |
|---|---|
| Every flag | `--help`, or the [command reference](../../docs-site/docs/commands/) |
| The grammar in full | [Command grammar](../../docs-site/docs/command-grammar.md) |
| Objects, folders, commit, jobs | [Shared configuration](../../docs-site/docs/shared-configuration.md) |
| Prisma Access, mobile users | [Prisma Access](../../docs-site/docs/prisma-access.md), [Mobile users](../../docs-site/docs/mobile-agent.md) |
| Runtime security | [Runtime security](../../docs-site/docs/runtime.md) |
| The exact meaning of a word | [Glossary](../../GLOSSARY.md) |
| An old command of prisma-airs-cli | [Moving to scm](../../docs-site/docs/migration.md), or type it: the error names the new one |
