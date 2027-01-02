# 2. How it works

This page follows one command from what was typed to the output and the exit code. Then it says which credential goes
to which host, where files are kept, how secrets stay hidden, what a debug trace has in it, and why a change of
configuration does nothing before a push. The last parts explain the command tree and what one description of a
resource makes. Which file holds which part is in [The code](05-the-code.md).

State: 2027-01-02. The output on this page comes from the real program. It talked to a small server on
the same machine that played the service, so the tenant `lab`, the folder `Texas` and the address `web-1` are made up.

## The way of one command

The example is `scm firewalls objects addresses list --folder Texas`.

```
 what was typed
      │
      ▼
 1 parsing ────────── wrong? ──────────────► exit 2, nothing was sent
      │
      ▼
 2 registered tenant  ~/.config/scm-cli/tenants/lab.toml
      │
      ▼
 3 session            Ctrl-C can now stop every request
      │
      ▼
 4 connection ─► client for one host
      │
      ▼
 5 guarded transport  learns each credential, writes the trace
      │   ├─ POST  token endpoint                                 sign-in, normally once for each run
      │   └─ GET   strata endpoint /config/objects/v1/addresses   the question
      ▼
 6 checks             is the list whole? where is a secret in it?
      │
      ▼
 7 redaction ─► 8 output ─► standard output: data    standard error: messages
      │
      ▼
 9 exit code
```

1. **Parsing.** The library clap reads the words against the command tree, which
   [`cli.rs`](../../crates/scm-cli/src/cli.rs) builds. Before that, `scm` looks for a command of its predecessor
   prisma-airs-cli and names the new one. An error never repeats what was typed, because any argument may be a secret:
   [`usage.rs`](../../crates/scm-cli/src/usage.rs) writes its own text in the place of clap's.
2. **The registered tenant.** [`Tenant::for_command`](../../crates/scm-cli/src/tenant/mod.rs) reads the file of the
   tenant that `--tenant` names, or else of the selected one. It checks every setting. From here on the client secret
   is known to the redaction.
3. **The session.** [`runtime::block_on`](../../crates/scm-cli/src/runtime.rs) starts the work and hands it a session.
   SIGINT (Ctrl-C) or SIGTERM cancels the session, and with it all requests that are under way.
4. **The connection.** [`Connection`](../../crates/scm-cli/src/connection.rs) makes an SDK client for one host. The
   SDK is the library `scm-sdk`, which knows the APIs. Nothing is sent yet.
5. **The guarded transport.** Every request of an SDK client goes through
   [`transport::guarded`](../../crates/scm-cli/src/transport.rs). It reads the credentials in the headers and makes them
   known to the redaction before it sends the request with them. A credential that cannot be hidden is not sent. The
   first request signs in: it trades the client ID and the client secret for an access token. All clients of the run
   share that token, and it is never saved.
6. **Checks.** The answer becomes JSON. The shared code asks for more pages until it has what was asked for, and fails
   if the list ends with fewer items than the service announced. If a limit ends it, a message says that there may be more. It also learns the
   secrets that the description of the resource names.
7. **Redaction.** [`redact.rs`](../../crates/scm-cli/src/redact.rs) puts `[redacted]` in the place of each known
   secret. Only after that are control characters made harmless, because escaping changes how a secret looks.
8. **Output.** [`output.rs`](../../crates/scm-cli/src/output.rs) writes the data to standard output. Messages and
   errors go to standard error.
9. **The exit code**, see [below](#exit-codes).

The server saw two requests for this command:

```
POST /t                                                          basic authentication, grant_type=client_credentials
GET  /config/objects/v1/addresses?folder=Texas&limit=100&offset=0          bearer token
```

`limit=100` is the default of `--limit`. If a list stops at the limit, a message says so.

### Where it can stop early

| What was typed | What comes back | Exit | Requests |
|---|---|---|---|
| `scm firewalls objects adresses list` | ``error: unknown command`` and ``did you mean `address-groups` or `addresses`?`` | 2 | None |
| `scm firewalls objects addresses list` | ``error: `<--folder <FOLDER>\|--snippet <SNIPPET>\|--device <DEVICE>>` is required`` | 2 | None |
| `scm strata objects addresses list` | The new spelling of the old command | 2 | None |
| The example, with no tenant registered | `error: no tenant is registered; add one with`, and then two commands | 1 | None |
| The example, and the service answers HTTP 403 | `error: the service accepted the credentials, but they are not allowed to do this (HTTP 403)` | 1 | Four |

The last row has four requests and not two. After HTTP 401, and after most answers with HTTP 403, the SDK signs in
again and repeats the question once, in case the token was the problem. It does so only for a read.

### A change takes the same way

`create`, `update`, `replace` and `delete` differ in three points.

- **With `--dry-run` nothing changes.** `create` for an address checks everything and then sends no request at all.
  Other commands read first, because they need to know what is there.
- **A deletion asks first.** Without a terminal to ask on, it does nothing:

  ```
  error: this needs a confirmation and there is no terminal to ask on; use `--force` to do it without one
  ```

- **A change is sent once.** If no clear answer comes, the error ends with
  `; the service may already have acted on it`. Then look before you try again.

### Time limits

| What | Limit | Where it comes from |
|---|---|---|
| Making a connection | 10 s | [DESIGN section 6](../DESIGN.md#reaching-the-services) |
| Getting an access token | 30 s | The same |
| One operation, with its sign-in and repeats | 60 s | `OPERATION_TIME` in [`connection.rs`](../../crates/scm-cli/src/connection.rs) |
| Repeats of a read after HTTP 429, 502, 503 or 504, or a lost connection | 2 at most | The default of the SDK: `max_retries` in `src/config.rs` of [scm-sdk](https://github.com/cdot65/scm-sdk-rs) 0.14.0. A change is not repeated |
| Stopping after the first signal | 3 s, then the program ends | `GRACE` in [`runtime.rs`](../../crates/scm-cli/src/runtime.rs) |
| Waiting for a job of the service | 600 s | The default of `--wait-timeout`. The pauses grow from 1 to 30 s, see [`wait.rs`](../../crates/scm-cli/src/wait.rs) |
| Uploading an archive, or downloading a saved configuration, or a packet capture or tech support file of ZTNA Connector | 15 min | `UPLOAD_TIME` in [`upload.rs`](../../crates/scm-cli/src/upload.rs), and `DOWNLOAD_TIME` in [`local_config.rs`](../../crates/scm-cli/src/firewalls/operations/local_config.rs) and [`diagnostic_files.rs`](../../crates/scm-cli/src/sase/ztna/diagnostic_files.rs) |

Requests to a model (`scm airs gateway inference`) have a limit of their own, `--timeout`.

## Output

| `--output` | What it prints |
|---|---|
| `pretty` (default) | A block for each item, with a line for each field |
| `table` | A row for each item |
| `json` | The data itself, with every field and sorted keys. An array for a list, an object for one item |

`pretty` and `table` leave out fields that a list seldom needs, and cut a text after 2000 characters. JSON leaves out
nothing. In a script use `--output json`, and read the exit code.

In this example the made-up server repeated the access token in a description:

```
$ scm firewalls objects addresses list --folder Texas --output json
[
  {
    "description": "[redacted] leaked",
    "folder": "Texas",
    "id": "00000000-0000-4000-8000-000000000001",
    "ip_netmask": "192.0.2.10/32",
    "name": "web-1"
  }
]
```

Nobody ever typed that token or saw it. The guarded transport had learned it when it was sent.

### Exit codes

| Code | Meaning | Example |
|---|---|---|
| 0 | It worked | |
| 1 | The command was understood and could not be carried out | HTTP 403, no tenant, no confirmation |
| 2 | The command was typed wrongly, or does not exist yet | An unknown flag |
| 129, 130, 131, 143 | A signal ended it: SIGHUP, SIGINT (Ctrl-C), SIGQUIT, SIGTERM | 128 plus the number of the signal |

Errors are always text on standard error, also with `--output json`. Standard output is then empty, but for a few
commands that print a report and then fail, such as `scm doctor` and `import`. The whole list is in
[DESIGN section 7](../DESIGN.md#7-requirements-carried-over). What to do about an error is in
[When something fails](04-when-something-fails.md).

## Credentials and hosts

A **registered tenant** is the credentials and settings for one tenant, saved on this machine. It is the only source of
credentials and endpoints. No environment variable is read for them. An **endpoint** is the address of a host.

| Endpoint | Default | Which credential it gets | Used by |
|---|---|---|---|
| `token` | `https://auth.apps.paloaltonetworks.com/oauth2/access_token` | Client ID and client secret | The sign-in. `iam user-info` asks the same host, with the access token |
| `apps` | `https://api.apps.paloaltonetworks.com` | Access token | `airs`, but for scans, inference and `workspaces` |
| `sase` | `https://api.sase.paloaltonetworks.com` | Access token | `iam`, `subscription`, `browser`, `doctor`, `airs workspaces`, and `sase adem`, `ztna` and a part of `mobile-agent` and `deployment` |
| `strata` | `https://api.strata.paloaltonetworks.com` | Access token | `firewalls`, `incidents`, the shared configuration under `sase`, `sase insights` and the rest of `sase` |
| `dlp` | `https://api.dlp.paloaltonetworks.com` | Access token | `dlp` |
| `scanner` | `https://service.api.aisecurity.paloaltonetworks.com`, the host in the US | Scanner API key, token or both | `airs runtime` `scan`, `scan-batches`, `scan-results`, `scan-reports`, `topics eval` |
| `inference` | None. Each customer has a gateway of its own | Inference API key | `airs gateway inference` |

The last two do not accept the client secret, so their keys are optional settings of the same tenant
([ADR 0007](../adr/0007-a-registered-tenant-can-hold-more-credentials.md)). These rules hold for all of them:

- **A client sends its credential to its own endpoint and nowhere else.** The scanner never sees the client secret or
  the inference key.
- **No redirect is followed**, so no host can pass a credential on to another one.
- **An endpoint is `https`.** `http` works only for this machine, and never through a proxy, which could read along.
- **Scans work while the sign-in is down**, because the client of the scanner never signs in.
- **One request goes to a host that no setting names:** `airs supplychain scan` uploads an archive to the address that
  the service signed for it. That request has no credential, see [`upload.rs`](../../crates/scm-cli/src/upload.rs).

Without a key for the scanner, `scm airs runtime scan` stops before any request and names the flags that set one.

Some services also want a **region** with each request: `incidents`, `sase insights`, and nearly all of `sase ztna`. It comes from
the tenant or from `--region`. `scm` never guesses it, because a wrong region can look like a tenant without data.

## Where files are kept

```
~/.config/scm-cli/                 mode 0700      or $XDG_CONFIG_HOME/scm-cli
├── selected-tenant                the name of the selected tenant
├── lock                           held while a program changes something
└── tenants/                       mode 0700
    └── lab.toml                   mode 0600, with the secrets in it

~/.local/state/scm-cli/            mode 0700      or $XDG_STATE_HOME/scm-cli
├── traces/                        one file for each run with --debug
└── scan-batches/<ID>/             what a scan of many prompts needs to go on
```

- **The secrets lie in the tenant file as plain text.** Only its mode protects them. Never copy it into a ticket or a
  repository.
- `scm` refuses a folder or a file of its own that is open to others, belongs to somebody else or is a symbolic link.
  It does not repair the mode, because somebody may have read the file already. The error ends like this:

  ```
  tenants/lab.toml: must belong to you and be closed to others (mode 0600)
  ```

- A file changes in one step: `scm` writes a hidden file and then renames it. So a crash leaves the old file or the
  new one, never half of one.
- `scm tenant path` prints where the file is. `scm tenant get` shows the settings with `[redacted]` for each secret.
- An unknown setting in the file is an error, not something to skip.

The format with every setting is in [DESIGN section 6](../DESIGN.md#files).

## Rules for secrets

1. **A secret is never an argument.** Other users of a machine can see the command line of every program. A secret
   comes from standard input (`--client-secret-stdin`), a file (`--client-secret-file`), a prompt that shows nothing,
   or inside a definition with `--file`.
2. **From the moment `scm` has it, no output shows it.** That covers data, messages, errors and traces. The redaction
   also finds it escaped in JSON, in a URL and in base64, up to two layers deep.
3. **A secret that a service sends is hidden too.** The description of the resource names the field. If it does not, a
   guess by the name of the field helps, such as `clientSecret` or `private_key`. The guess is a safety net and can
   miss ([`guess.rs`](../../crates/scm-cli/src/resource/guess.rs)).
4. **A secret that a service shows only once goes to a new file.** Such a command needs `--secret-output <PATH>`. The
   file has mode `0600`, and an existing file is never overwritten.
5. **A secret has at least 4 characters.** A shorter one is refused, because it could not be hidden.
6. **A stored secret goes back only to where it came from.** Strata Cloud Manager shows some secrets as an encrypted text.
   If a change says nothing of one, `scm` sends that text back, so that the item keeps its secret. It does so only for
   this very item, and only if the address and the protection of the connection stay the same.
   [Which secrets](09-mistakes-and-open-points.md#encrypted-secrets-309), and what nobody has checked.

Private data is another matter. A prompt or the name of a user is no secret, so nothing hides it everywhere. Each
command shows it only if a flag asks for it, or if it is what was asked for. See
[DESIGN section 7](../DESIGN.md#private-data).

The redaction has limits. It does not find a secret in hexadecimal, in compressed data or divided over two fields.
Read what you are about to paste somewhere else.

## Debug traces

`--debug` writes one new file for each run and prints its path. It says which requests were made, and never what was in
them. This is the trace of the example, without the field `time` of each line and the port of the made-up server:

```
{"command":"scm firewalls objects addresses list","event":"start","version":"0.1.0"}
{"body_bytes":55,"event":"request","host":"127.0.0.1","method":"POST","operation":"oauth.token","path":"/t","request":1}
{"event":"response","milliseconds":0,"request":1,"status":200}
{"body_bytes":0,"event":"request","host":"127.0.0.1","method":"GET","operation":"strata.objects.addresses.list",
 "path":"/config/objects/v1/addresses","request":2}
{"event":"response","milliseconds":0,"request":2,"status":200}
{"event":"end","exit_code":0}
```

| In the trace | Never in the trace |
|---|---|
| The command, without its arguments | Arguments |
| Method, host, port and path | The query, such as `folder=Texas` |
| The number of bytes that were sent | Headers and bodies |
| HTTP status and duration | What the service said, and messages to the user |

- A path can have the ID of an item in it, and the host is that of your tenant file. So look at a trace before you
  share it.
- `failure` stands for a request without an answer, `cancelled` for one that was given up.
- A file without `end` belongs to a program that was killed.
- `scm` never deletes traces. If it cannot write one, the command does not run.
- A mistake that `scm` finds while it reads the command line, such as an unknown flag, writes none. Neither does a
  command that is not available yet. A mistake that the command itself finds later, such as the same folder twice after
  `commit`, has exit code 2 too, but writes a trace.

## A change is not live before a push

This holds for the shared configuration and for nearly everything else under `firewalls` and `sase`. `iam`, `airs`
and `dlp` have no push, so a change there holds at once. `browser` has a draft and a `publish` of its own.

`scm firewalls objects addresses create` changes the **candidate configuration**. That is the configuration of the
tenant with every change that somebody made, also those that nobody has pushed yet. No firewall knows about it. In
`sase deployment` and `sase mobile-agent`, the message after a change names only `scm sase commit`. For `sase ztna` and
`objects quarantined-devices` it says that nobody knows whether a push is needed. Nearly every other such change ends
with this message:

```
a change is not live before it is pushed, with `scm firewalls commit` or `scm sase commit`, which do the same
```

```
 create, update, delete ──► candidate configuration ──► commit --folder Texas
                                                              │
                                                              ▼
                                                    configuration job   commits
                                                     ├── job below it   delivers to firewall A
                                                     ├── job below it   delivers to firewall B
                                                     └── job below it   delivers to Prisma Access
```

- **`commit` pushes whole folders.** It cannot push one item, one snippet or one firewall, and it may reach everything
  below the folder. `--folder` and `--description` are required.
- **By default it pushes only the changes of the service account** that `scm` signs in with. `--admin all` pushes those
  of everybody, also what a colleague has not finished.
- **`scm` cannot take a push back.** So run it with `--dry-run` first. That shows the tenant, the folders with what is below
  them, whose changes, and the jobs that have not ended. It cannot show the changes themselves: they are only in the web
  interface of Strata Cloud Manager.
- **The answer is a configuration job.** It commits, and jobs below it deliver to the firewalls and to Prisma Access.
  `commit` waits until all of them have ended.
- **Only the status `FIN` with the result `OK` is a good end**, for the job and for each one below it. If a delivery
  fails, the changes are committed all the same.
- **Ctrl-C ends the waiting and not the push.** Do not push again. Go on with `scm firewalls jobs wait <ID>`, which the
  message names.

What was tried with a real tenant and what was not is in the help of `scm sase commit` and in
[DESIGN, Commit](../DESIGN.md#commit). Whether changes of `sase ztna` need a push is not known.

## The command tree

A command is `scm <domain> <area> <resource> <verb>`, such as `scm firewalls objects addresses list`.
[Page 10](10-supported-commands.md) lists every one.

| Domain | What it is for | State |
|---|---|---|
| `airs` | Prisma AIRS: runtime security, AI Gateway, red teaming, model security, supply chain | Works |
| `firewalls`, also `ngfw` | Firewalls | Works |
| `sase` | Prisma Access | Works |
| `iam` | Who may do what in a tenant | Works |
| `incidents` | What is wrong, in any product but Enterprise DLP | Works, only to look at |
| `tenant`, `doctor`, `workflows` | `scm` itself and tasks of several steps | Work |
| `subscription` | Licenses, and the instances that use them | Works, only to look at |
| `dlp` | Enterprise DLP | Works |
| `browser` | Prisma Access Browser | Works |

There are 1769 commands to type that work, counted by walking through `--help` on 2026-12-29: 596 under `sase`, 580
under `firewalls`, 358 under `airs`, 40 under `iam`, 57 under `dlp`, 122 under `browser`, 2 each under `incidents` and `subscription`, and 12 others. `sase` and `firewalls` have 382 of them in common, so
1387 are different ones.

**Why these domains.** A product domain is something that a customer can buy by itself. People who work only with
firewalls should find everything in `firewalls`. But firewalls and Prisma Access share much of their configuration:
address objects, security rules, VPN tunnels, folders. That is the **shared configuration**. It is reached through both
domains and is the same command in both ([ADR 0002](../adr/0002-shared-configuration-in-each-product-domain.md)).

| Only `firewalls` | Both | Only `sase` |
|---|---|---|
| Interfaces, routing, NAT and PBF rules in `network` | `objects`, `security`, `identity` | `deployment`: remote networks, service connections |
| `setup devices` | The other parts of `setup` | `mobile-agent` |
| `operations`: questions to live firewalls | VPN, QoS and zones in `network` | `ztna`, `insights`, `adem` |
| | `jobs`, `commit` | |

**The folder decides what a command touches, not the domain.** `scm sase commit --folder Texas` pushes to firewalls if
there are firewalls below `Texas`. If a part belongs to one product only, the other domain says so:

```
$ scm sase setup devices list
error: only `scm firewalls` has this: use `scm firewalls setup devices`
```

### The shortcut `airs`

`scm` and `airs` are the same program. If it is started through a file or a link with the exact name `airs`, it is
already inside the domain `airs` ([ADR 0001](../adr/0001-airs-enters-the-airs-domain.md)).

| Typed | Means |
|---|---|
| `airs runtime profiles list` | `scm airs runtime profiles list` |
| `airs tenant list` | `scm tenant list`. The same goes for `iam`, `doctor`, `workflows` and `dlp` |
| `airs firewalls list` | An error with exit 2 that names `scm firewalls` |

[`shortcut.rs`](../../crates/scm-cli/src/shortcut.rs) turns what was typed into the `scm` command before anything runs,
so the two can never behave differently. The plan is that packages install only `scm` until prisma-airs-cli is retired,
because that also installs a program `airs`. An [archive](08-sdk-and-releases.md#releases) has only `scm`. To try the shortcut, make a link to `scm` with the
name `airs`.

## What one description makes

Nobody writes `list`, `get` or `import` for a new resource. Somebody writes a **description**, and one shared
implementation makes the commands from it
([ADR 0006](../adr/0006-a-resource-is-described-by-its-sdk-calls.md)). A description has three kinds of things: names,
fields, and the SDK calls. The one for addresses is a file of 37 lines,
[`addresses.rs`](../../crates/scm-cli/src/shared/objects/addresses.rs). Shortened:

```rust
Resource::new(
    Names { name: "addresses", one: "address", about: "Addresses for rules and address groups" },
    Identity::id(IdForm::Uuid, "/id").named("/name"),
    Service::Strata,
    AddressClient::new,
)
.fields([
    kind("ip-netmask", "An IP address, or a network such as 192.0.2.0/24"),
    kind("fqdn", "A domain name"),
    Field::text("description", "What it is for"),
])
```

Two macros add the calls. That makes eight commands, `list`, `get`, `create`, `update`, `replace`, `delete`, `export`
and `import`, in each of the two domains.

| In the description | What comes from it |
|---|---|
| A `list` call | `list`, with `--name`, `--search`, `--limit` and `--all`. Also `get`, and finding an item by its name |
| A `create` call | `create`, with a flag for each field, or `--file` |
| A `replace` call, for an API that takes the whole item | `update` and `replace` |
| An `update` call, for an API that takes only the changes | `update` |
| A `delete` call | `delete`, with its question and `--force` |
| `list`, `create` and one of the two calls for a change | `export` and `import`, but not for items that belong to a parent item |
| The kinds of container | `--folder`, `--snippet` and `--device` |
| A field such as `Field::text("description", …)` | The flag `--description`, its help, and the line in the output |
| `one_of("kind")` | A new address has exactly one of `--ip-netmask`, `--ip-range`, `--ip-wildcard` and `--fqdn` |
| `Field::secret`, `.secret_at` | The value is hidden, and is no ordinary flag |
| `Service::Strata` | Which host it asks |

**A command exists only if there is a call behind it.** So no list of commands can disagree with what works. The
command reference on the docs site is written from the same tree. Only what an everyday command cannot do is written by
hand, such as `commit`, `scan` and the workflows.

How to write a description is in [Making a change](06-making-a-change.md). Next: [Using scm](03-using-scm.md).
