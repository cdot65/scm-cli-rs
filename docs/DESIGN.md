# scm CLI design

Status: accepted (2026-12-21). Step 1 of the release plan is finished. Words are defined in [GLOSSARY.md](../GLOSSARY.md); the decisions that are hard to reverse are recorded in [docs/adr](adr/).

## 1. What it is

`scm` is one command line for everything managed through Strata Cloud Manager: Prisma AIRS, Prisma Access, firewalls, Prisma Access Browser, Enterprise DLP and the platform services they share. It is built from scratch on [scm-sdk-rs](https://git.cdot.io/cdot.io/scm-sdk-rs), with no code or history from prisma-airs-cli ([ADR 0004](adr/0004-clean-room-rebuild.md)).

- prisma-airs-cli keeps shipping. After scm-cli 1.0 it is maintained for a couple of major releases while people move.
- The Python `pan-scm-cli` is retired when scm-cli 1.0 ships. Its Best Practice Assessment commands are not carried over.

## 2. Command tree

```
scm
├── airs        runtime, gateway, redteam, model-security, supplychain, workspaces
├── sase        deployment, mobile-agent, ztna, adem, insights          + shared configuration
├── firewalls   setup devices, operations, network (zones, interfaces,  + shared configuration
│  (ngfw)        routing, NAT, PBF, DNS proxies)
├── browser     Prisma Access Browser
├── dlp         Enterprise DLP
├── iam  subscription  incidents                   platform domains
└── tenant  doctor  workflows                      the CLI itself
```

- **Product domains** (`airs`, `sase`, `firewalls`, `browser`, `dlp`) hold what a customer can buy on its own. **Platform domains** (`iam`, `subscription`, `incidents`) hold services several products share.
- **Shared configuration** (objects, security, identity, the VPN and QoS parts of network, setup folders/snippets/labels/variables, commit, jobs) is the same command under both `firewalls` and `sase`. The folder a command names decides what it touches, not the domain it was typed under ([ADR 0002](adr/0002-shared-configuration-in-each-product-domain.md)). Help and docs describe each shared command once and show both spellings.
- **What is still to come** is in the tree and marked in help: a domain, an area of `airs` or a workflow. Any command in it stops with exit 2 and says that it is not available yet. An area that works in part has only the commands that work, so the rest of `airs gateway`, `airs model-security` and `airs runtime` is an unknown command for now.
- **Workflows** all live in `scm workflows`: `workspace-bootstrap`, `gateway-provider-onboard`, `deploy` (was `strata-deploy`) and `migrate-to-scm-cli`.

## 3. Command grammar

One grammar for every product ([ADR 0003](adr/0003-one-command-grammar-across-products.md)):

- **Shape:** `scm <domain> <area> <resource> <verb> [<item>] [flags]`. A domain with a single resource leaves out the area and the resource: `scm tenant list`.
- **The item** is the first argument and may be a name or an ID. A name that matches more than one item fails with exit 1 and lists the matches. A singleton, a resource that always has exactly one item, takes no item: `get` and `update` act on the one there is. Only registered tenants have a selected item, so `scm tenant get` and `path` may leave the item out.
- **Verbs:** `list`, `get`, `create`, `update` (only the fields given), `replace` (a whole definition from `--file`), `delete`, `export`, `import`. Things on this machine use `add` and `remove`. Actions such as `scan`, `commit`, `wait` and, for registered tenants, `use` and `path` are verbs in the same position.
- **Common flags** are defined once and mean the same everywhere:
  - `--file <path|->` for any input, such as a definition (`-` reads standard input).
  - `--name` filters a list by exact name; `--search` by partial match. On `create` and `update`, `--name` is the name that the item gets.
  - `--limit N` is a total (default 100); `--all` fetches everything; `--offset` or `--cursor` only where the API offers them.
  - `--days N` is how far back a command looks, for an API that takes such a window. Each API takes other numbers. Help says which, and the default of the command, and any other number is a usage error that lists them too.
  - `--start` and `--end` show what is between two times, for an API that takes such a window. Each needs a date, a time and an offset from UTC (RFC 3339), and `scm` sends both in UTC. A start after the end is a usage error, because the service could answer with nothing.
  - Scope: `--workspace`, `--folder`, `--snippet`, `--device`, `--region`, written after the command. Rules also need `--rulebase pre|post`. It is never assumed.
  - A flag that is named after a parent item, such as `--prompt-set`, says which one the items belong to. It is not a common flag: each resource that needs one has its own.
  - `--all-in-tenant` looks at the whole tenant, where a service otherwise answers with what the service account may use. It needs more access.
  - `--to-file <path>` is the file that `export` writes, standard output unless given. For private data, such as the content of a scan, it has to be a new file.
  - `--wait-timeout <seconds>` is how long a command waits for the service to finish what it does in the background.
  - `--secret-output <path>` is the new file for a secret that the service makes and shows only once. Each command that gets such a secret requires it.
  - `--updated-by <who>` tells a service that asks for it who makes the change, on `create` too. Only commands whose API asks have it.
  - Global: `--output pretty|table|json`, `--quiet`, `--debug`, `--tenant <name>`, written before or after the command.
- **Output:** `json` is the data itself, with every field and sorted keys: an array for a list, an object for one item. `table` prints a row per item. `pretty`, the default, prints a block per item. These two leave out what is too much to read there, and cut a text after 2000 characters, with a note of how many more there are.
- **Short names** stay where they help (`ls`, `rm`, `obj`, `sec`, `net`, `seb`). `rm` stands for `delete` and for `remove`, and `firewalls` also answers to `ngfw`.
- **Everyday commands** come from one shared implementation driven by a description of each resource; only what actions and workflows do is hand-written ([ADR 0005](adr/0005-one-implementation-for-everyday-commands.md), [ADR 0006](adr/0006-a-resource-is-described-by-its-sdk-calls.md)).
- **A test walks the whole command tree** and fails on any command that breaks these rules. Actions, singletons and short names are lists in that test, so adding one is a visible change.

### Everyday commands

These rules hold for every resource that the shared implementation makes. `scm iam` has the first ones. A resource has the verbs its API can do, and `export` and `import` only together. A verb that would mislead is left out: `get` where there is nothing but a list, and `export` and `import` where a file would lack something that an import then loses, such as the states of the rules in a group. Prompt sets are the exception: their export lacks the prompts, and says so ([AI Red Teaming](#ai-red-teaming)).

**Finding an item**

- Every page is read before a name counts as unique or missing. The errors list up to 20 matches with their IDs, and never repeat what was typed. Where a name is all that an item has, the error says how many share it, and `list --name` shows them.
- A word that is the ID of one item and the name of another is an error too.
- Where items live in a container (a folder, snippet or device), a name needs one of those flags. An ID does not, if its form tells it from a name. An item that the container only inherits does not count: the error says to name the container it lives in. An item for which the service names two containers, such as a folder and a snippet, lives in both.
- Where an API sends an ID more than once, and only the ID and another field together say which item is meant, `list` shows each, and an ID that several of them have is ambiguous like a name. An application and a session of `airs runtime` are such items.
- An item that is listed only in a window of days is looked for in the longest one that the API has, whatever `--days` says, so that a short window makes no name look unique or missing. If no longest one is known, the help of the command says which one it is.
- If the service answers a request for one ID with another item, or without an ID, nothing is done to it.
- A command stays with the tenant it started with, also if somebody selects another one while it asks a question.

**Finding a workspace**

A workspace has a UUID, a name that need not be unique, and a slug that the AI Gateway gives it. `--workspace` takes any of them, and `scm` turns it into the one that the API of the command wants.

- The UUID and the name come from the Workspace Service on the `sase` endpoint, and the slug from the AI Gateway's list on `apps`. The UUID joins the two.
- This happens once for each command and before any other request, also for a dry run. A UUID needs no lookup where the API wants a UUID.
- A UUID always means the workspace with that ID. Any other word can be a name or a slug, so both services are asked. If they have more than one workspace for it, that is an error that lists them with their UUIDs. If one of them does not answer, nothing is guessed: a UUID may still work.
- For the default workspace, some services take neither the UUID nor the slug, but only a word of their own. The Workspace Service then says which workspace is the default one, so a UUID needs a lookup too, and one that is found only by its slug is read there as well. The Workspace Service needs a permission of its own.
- Nothing that was not found is passed on, because a service may answer an unknown workspace with an empty list and no error. If the lookup fails, so does the command.
- Commands with an optional `--workspace` act in the default workspace without it. Their help, messages, questions and dry runs name the workspace, because it is easy to delete something in the wrong one. So does an error after a change that was made or may have been made, because its advice is only right for that workspace. An exported file does not say which workspace it comes from, and `import` takes it for any.
- The gateway lists only active workspaces that the service account may use. A command that needs the slug of another one fails, and the error for an unknown workspace names this limit.

**Items that belong to a parent item**

Some items belong to one item of another resource, their parent, as a prompt belongs to a prompt set. Their commands require a flag that is named after the parent and takes its name or ID. If the parent has no usable name, the flag ends in `-id` and takes only an ID. The first is `--group` of `airs model-security rule-instances`. The findings of a [model scan](#model-security) are such items too.

- The parent is found like any item, once for each command and before the first request that needs it, also for a dry run. It is looked for in the workspace, the region and the other scopes that the command was given, if the parent has them too.
- An error about the parent starts with the flag and names its kind, and never repeats what was typed.
- If the service has marked the parent as deleted, only `get` and the lists still work, and a status message says so. Any other command is refused, also as a dry run, because a change to what belongs to it may do nothing.
- What a definition says about its parent is never sent. Where a request needs the ID of the parent, `scm` puts in the one that the flag names, before a dry run checks the definition.
- Where the list of parents leaves some out, such as archived ones, a name does not find those, and the help of the flag says so.
- Where the API needs the parent only for its list, only `list` has the flag, and the other commands take the ID of the item.
- Such items have no `export` and no `import`, because a file does not say which parent it is for. So an import never puts them in another one. `create` with a file puts the new item in the parent that the flag names.

A list that belongs to one item can also be a verb of its own, such as the attacks of a scan. It takes the item, has `--limit`, `--all` and `--offset`, and follows the rules of `list` below: a part is never shown as the whole. If the item is not finished or failed, a message says that the list may not be everything.

**`list`**

- It asks for no more than the limit needs. Filters are applied by `scm`, so `--name` and `--search` may read many pages. `--search` ignores case and looks at the fields that `table` shows, never at a secret. `--offset` counts the items that pass the filter. An API's own filters, such as the service of a permission or the role of an access policy, are flags of that `list` only, with names that are not those of common flags. The service applies them, and an empty value is an error. Where the service takes several values, the flag can be repeated, once for each, and its help says so. It never takes a list with commas. The service also applies `--days`, on every page, and the other flags count and filter what is in that window. No other command uses these filters, so a filter never makes a name look unique or missing.
- If the limit ended the list, a status message says so, with the next `--cursor` if there is one.
- A service that sends the same page or cursor twice, or fewer items than it announced on any page, is an error. So is a list whose total becomes smaller while it is read, because an item may then be missing. An item that comes twice counts once. Without an ID, only an item that is exactly like one of an earlier page came twice: others that share a name may be different items, and `list` shows each. One whose name was on an earlier page may also be the same item, changed in the meantime, so it does not count towards the number that the service announced: the list then fails rather than hide that an item may be missing. A part of a list is never shown as the whole. The groups of [telemetry](#ai-gateway) are an exception: they are shown with a message and exit 0, because nothing can ask for the others.
- If the service says at which offset the next page starts, `scm` goes on there. An offset of 0, or none, ends the list, and one that does not advance is an error.
- A service may stop counting at some number and say so. That number is then never taken for the total: `scm` reads on until a page is empty, also if the number is missing, or a later page has the same number and does not say it again. A list that ends before that number is an error.
- If a list comes in one answer that says that there are more items, nothing can ask for them, so that is an error too, whatever `--limit` is.

**`create`, `update` and `replace`**

- They print the item. Where a new item does more than its name says, such as an override that lets something pass, the message and the dry run of `create` say what. A dry run also refuses what `scm` would not send, such as a file with a value of the wrong type. Fields have flags, and `create` also takes `--file`, but not both. Every field has a place in a file, also those without a flag.
- A text that an item needs, and the name of a new one, must not be empty, have spaces around it or have control characters, whether it comes from a flag or a file. An `import` leaves such a text alone where the item has the same already. Any other text may be empty, unless the service or the SDK refuses that. A secret that a new item needs must not be empty. The text of a prompt for red team scans is an exception: it may have line breaks, tabs and spaces around it, but it must not be empty or only spaces, or have other control characters.
- What an API lets only `create` set, such as the name of a service account, has no flag in `update`. A file with another value for it is an error, and `replace` keeps it if the file leaves it out, also where `create` requires it. A change does not send it, unless it is a secret.
- `update` reads the item, changes the fields given and keeps the rest, also fields and values that `scm` does not know. If the API takes only changes, only those are sent; if nobody says whether it keeps the rest, what the item has in the other fields goes along. If nothing would change, nothing is sent. It cannot remove a field; `replace` can.
- `update` has flags, and takes `--file` instead only where a flag cannot say a field and neither `replace` nor `import` is there. The file has only what should change: what it leaves out stays, also inside an object, and a list takes the place of the whole list. A file for another item, or with another version, is an error. What only the service sets is ignored, so the file can be what `get` printed.
- `replace` forgets what the file leaves out. A file for another item, or for another container, is an error.
- Where items have a version, a change that somebody else made in the meantime is an error and nothing changes. That includes a file with an older version in it. Without a version, the last change wins.
- Some APIs do not return a secret and lose it if it is left out. Then `update`, `replace` and `import` insist on it, for each header or server that has one. In a file, null says that there is none.
- An API may return a secret in a list of servers. A file that leaves it out is refused, unless there is a server exactly like that already.
- Where the SDK would leave out a field that a file or an existing item has, the command refuses the change, also with `--dry-run`, instead of losing the field.
- A change is sent once. If the answer is lost, the error says that the service may have acted on it.
- **Some services answer with a receipt,** such as an ID and a version, and not with the item. `scm` then reads the item again and shows that. After `create` it goes by the ID in the receipt, and after a change by the one that the item had.
  - If the item cannot be read, is not there or is another one, or if the receipt of `create` has no ID, the command exits 1. The error says first that the item was created or changed. Nothing goes to standard output. A secret that is shown once is in its file by then.
  - `scm` then compares the item with what was asked for, and after a change also with what it was. If a field is not what was asked for, or not what it was, although nobody named it, the command exits 1 and names the field. What only the service sets, such as a time, does not count, nor does what it adds to a new item, also inside an object that was sent, and of a secret that the item had before only whether there still is one. Of a new secret nothing is said, because the service may never return it. Null, an empty text and a field that is not there count as the same.
  - `import` does all this too. Such an item is `failed` in the report, and the detail says that it was created or changed. If a field was not right, it stops, because the next item could have the same problem.
  - A dry run sends nothing, so it reads nothing again. If a body needs the ID of the tenant or of the workspace, a dry run has it too. What a file says there is never sent.

**Who makes a change**

Some services want to be told who makes a change, as an email address in a field such as `updated_by`. `scm` sends the client ID of the tenant, because that is who signs in, or what `--updated-by` says. It must not be empty or have spaces around it.

- A dry run and the question show it, and `create` and `update` show it in the item. What a file or the item says about it is never sent.
- To give only `--updated-by` changes nothing, so `update` refuses that.
- Nobody knows yet whether the services accept a client ID there.
- An exception pattern is different: its `performed_by` is optional, so it is an ordinary field with the flag `--performed-by`. `scm` sends it only if it is given.

**Secrets that are shown once**

Some services make a secret themselves, such as the client secret of a new service account, and show it only in that answer. The description of the resource says so, for `create` or for an action. A hand-written command without an item uses the same writer.

- The command then requires `--secret-output <path>` and writes the secret to that file, as it is and without a line ending. Output shows `[redacted]`, and a status message names the file.
- The file is new and has mode `0600`. A name that is taken, also by a symbolic link, is an error. So is `-`. The folder has to exist, and may be a link.
- The file is created before the request is sent, so a path that does not work costs nothing. If the request fails, the empty file is removed. A program that is killed may leave it.
- If the service made the item but the secret cannot be written, or is not in the answer, the command exits 1. The error names the item and says that its secret is lost. If nobody knows whether the service acted, the error says that a secret it made is lost. For an API key, either error also says what is left: a new key is there without its value, and the old value of a regenerated one has stopped working.
- If one answer has several secrets, the file is one JSON object with all of them and what is needed to use them. So the signed URL of `artifact-scans upload-url` is there next to the headers that go with it.
- `--dry-run` needs no file and writes none.
- `import` changes such items but creates none: one that is not there yet fails, and the others go on.
- Any other secret that the service makes itself is `[redacted]`, with a status message.

**Secrets that `scm` looks up**

A new item may need a secret that an item of another resource has, as an API key needs the auth code of a deployment profile. `create` then takes it from standard input or a file, or takes the name of that other item and looks the secret up. A definition has one of the two as well.

- The look-up comes before anything is sent and before `--secret-output` makes its file, also for a dry run. A name that is missing or that several have is an error, and so is an item whose secret is missing or masked. If the name finds only some of the items, the help of the flag says so.
- The secret is `[redacted]` in all output, also in that of the dry run.

**Secrets that nobody declared**

A description names the secrets of a resource, but it may have a mistake, and a service may add a field. So a text is also hidden, in output, exports and traces, if the name of its field looks like that of a secret. Where only what is beside a value says whether it is a secret, or where the fields depend on something that `scm` may not know, the description names what is public, and the rest is hidden.

Where the list of a resource leaves out fields, `export` reads each item by itself. If one that was listed cannot be read, also because somebody deleted it in the meantime, `export` fails and writes nothing, because the file would look complete.

- The name ends in a word such as `secret`, `password`, `passphrase`, `token` or `credentials`, is one such as `psk`, or names a key that is not public, such as `private_key`, `api_key` or `pre_shared_key`. `clientSecret`, `password_hash` and `X-Api-Key` count too. `token_url`, `secret_name`, `public_key` and `key_id` do not.
- A field called `key`, `value`, `data`, `text` or `content` counts as the field around it, as in `pre_shared_key.key`.
- A description can say that such a field is public.
- As with a declared secret, a file with `[redacted]` or a mask in it is refused. A flag for a secret takes any text. The value that the service gave goes back unchanged with an `update`, but a mask, such as `****` or `sk-****12`, never does, also in a field that the change does not touch but sends along: the change is refused until the secret is given or set to null. `replace` refuses a file that leaves the secret out.
- **Limit:** a secret in a field whose name says nothing, such as `key` at the top of an item, and one that is not text, are not recognised.

**`delete`** finds the item first, and its question names it with its ID and container. Where a resource has something else to know before it is gone, such as what is deleted with it, the question and `--dry-run` say that too. If it cannot be told, nothing is deleted. `--force` does not ask, so it does not look. Where the service deletes by name although items have an ID, an item that shares its name with another, or has none, is not deleted, because the service could delete the wrong one. Where something can take the place of what was deleted, such as an earlier revision, the command looks afterwards and says what is there now. If it cannot find out, it says that nobody knows. The exit code is 0 all the same, because the item is deleted. Where the service takes a deletion only as a request, and marks the item as deleted while its ID still finds it, `delete` and its `--dry-run` say that the deletion is requested, never that the item is gone, and the help says so too. `get` then says on standard error that the item is marked as deleted. Such an item is not deleted again and not changed, also not by `import`: that is an error. An action on one item, such as `move`, finds it in the same way. It asks first if it has `--force`. Where its flags say what it acts on, the question and `--dry-run` say that too. It prints what the service answers: the item, a list of items as `list` shows them, or something else with its own columns. If the service answers with anything else, the command says that the action is done, and exits 1.

**`export` and `import`**

- `export` writes one item, or a list of all that live in the container. The format is YAML, or JSON with `--output json`. Inherited items are left out, with a status message.
- The file has mode `0600`. An existing file is replaced only after a prompt or with `--force`, in one step, and only if it is an ordinary file.
- A secret is exported as `[redacted]`, and no command takes a file with that in it. Put in the secret, or remove the field.
- `import` matches items by name, or by ID where there are no names. It creates what is missing, updates what differs as `update` does, and leaves alone what is equal. An unknown ID is an error, not a new item. Items that share a name, in the file or in the service, are matched by their IDs, and one that has no match then fails. So does one whose name is shared and all that it has.
- The whole file is checked before anything is sent: that it can be read, its secrets, names and containers, and the types of the fields. What depends on the item that is there, or on what the service takes, is checked for each item just before its own request, so the items before it may be changed by then. `--dry-run` finds that too. After the check of the file, an item that fails does not stop the others, unless the next would fail in the same way: no sign-in, no connection, too many requests or a service that is not available. The report has every item: `created`, `updated`, `unchanged`, `failed` or `not tried`. If any failed, the exit code is 1.
- **An ID that changes with every change to the item:** a file says nothing with it, because it may be that of an earlier form. `replace` and `import` ignore it, so an older export can be imported again, and `import` goes by the name alone. Two items of one name, in the file or in the service, are then an error. Every change shows the new ID, or says that the service did not send it, and help recommends the name.
- `import` does not ask, because it deletes nothing. `--dry-run` reads what is there and says what would happen to each item.

**Definition files** are YAML 1.2 or JSON, of at most 64 MiB. Anchors, aliases and merge keys work. A field that is there twice is an error. The name and the container have to be text, because YAML reads `1.10` as the number 1.1; an ID may also be a whole number. `import` takes several documents, each an item or a list; the other commands take one item. An error names the line and column, and quotes nothing. `--file -` refuses a terminal.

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

Nothing old keeps working silently. An old wording stops with exit 2 and an error that names its new form, or says why there is none. The Python CLI's verb-first wording (`scm show …`, `scm set …`) gets one message that links to the migration guide. The error names the new form even before its domain is available. If the domain works but the new form does not exist yet, the error says that it is still to come. The error for a command of `airs redteam` that has moved also says what became of each old flag that was typed with it and has another name now, or is gone. For a command that is still there, the error names one such flag at a time. The table shows new forms as `scm` commands. Started as `airs`, the error names the forms that `airs` reaches that way, such as `airs dlp`, `airs iam scopes` and `airs tenant add`. The Python CLI was never called `airs`, so its wordings are ordinary usage errors there.

| prisma-airs-cli | scm |
|---|---|
| `scm strata objects addresses list` | `scm firewalls objects addresses list` or `scm sase objects addresses list` |
| `scm strata network zones list` | `scm firewalls network zones list` |
| `scm strata deployment remote-networks list` | `scm sase deployment remote-networks list` |
| `scm strata incidents …` | `scm incidents …` |
| `scm strata operations commit` / `jobs` | `scm firewalls commit` / `scm sase commit` (duplicates dropped) |
| `airs runtime dlp …` | `scm dlp …` |
| `airs runtime dashboard applications` / `apps-list` | `scm airs runtime applications list` |
| `airs runtime dashboard application` / `application-violations` | `scm airs runtime applications get` / `violations` |
| `airs runtime dashboard top-applications` / `violations-trend` | `scm airs runtime applications ranking` / `trend` |
| `airs runtime profiles cleanup` | `scm airs runtime profiles prune` |
| `airs runtime profiles list --all-versions`, `get --all-versions` or `--revision` | `scm airs runtime profiles revisions <item>` |
| `airs runtime sessions scan-content` | `scm airs runtime sessions content` |
| `airs runtime topics apply --name <name>` / `revert --name <name>` | `scm airs runtime topics apply <item>` / `revert <item>` |
| `airs runtime topics eval --prompts <path> --topic <name>` | `scm airs runtime topics eval <item> --file <path>` |
| `airs runtime topics sample` | None: the help of `scm airs runtime topics eval` has an example |
| `airs runtime scan --response <text>` | `scm airs runtime scan --response-file <path>` |
| `airs runtime scan --scanner` / `--record-history` | None: a registered tenant has one scanner, and `scm` does not include the MCP service |
| `airs runtime scan-logs query` | `scm airs runtime scan-results search` |
| `airs runtime bulk-scan` / `resume-poll` | `scm airs runtime scan-batches start` / `resume` |
| `airs runtime scan-logs results` / `reports` | `scm airs runtime scan-results lookup` / `scan-reports lookup` |
| `airs redteam targets templates` / `init` | `scm airs redteam targets starter-file` |
| `airs redteam targets probe --config` | `scm airs redteam targets probe --file` |
| `airs redteam targets validate-auth --auth-type --config` / with `--target-id` | `scm airs redteam targets validate-auth --file`, whose file has the `auth_type` too / `validate-auth <item>` |
| `airs redteam targets backup` / `restore` | `scm airs redteam targets export` / `import` |
| `airs redteam targets create`, `update` or `update-profile` with `--config` | `scm airs redteam targets create --file`, `import --file` or `update-profile --file` |
| `airs redteam adapter …` | `scm airs redteam adapters …`; the adapter of `validate` is its item |
| `airs redteam network-broker channels …` / `stats` | `scm airs redteam channels …` / `show-stats` |
| `airs redteam prompt-sets download` / `archive --unarchive` | `scm airs redteam prompt-sets template` / `unarchive` |
| `airs redteam prompts add` / `properties add-value` | `scm airs redteam prompts create` / `properties create-value` |
| `airs redteam categories` / `languages`, without a verb | `scm airs redteam categories list` / `languages list` |
| `airs redteam languages --management` | `scm airs redteam languages list --plane management` |
| `airs redteam scan`, with `--name`, `--categories`, `--prompt-sets` or `--goals` | `scm airs redteam scan`, with `--scan-name`, `--category`, `--prompt-set` or `--goal`. `--wait-timeout` is the exception to the rule above: it had minutes and has seconds, and no error can tell, because the flag itself is valid |
| `airs redteam list` / `status` / `abort` | `scm airs redteam scans list` / `get` / `abort` |
| `airs redteam report <id>` / with `--attacks` | `scm airs redteam scans report <item>` / `attacks <item>` |
| `airs redteam dashboard` | None: `scm` makes no HTML report of the whole environment. For one scan, `scm airs redteam scans report <item>` |
| `airs redteam instances create` / `update`, with a flag for each field | `scm airs redteam instances create --file` / `update --file` |
| `airs redteam devices create` / `update --config` | `scm airs redteam devices create --file` / `update --file`, with `--instance-id` |
| `airs redteam devices delete --serial-numbers` | `scm airs redteam devices delete <item> --instance-id`, one at a time |
| `airs redteam registry-credentials`, without a verb | `scm airs redteam registry-credentials create --secret-output` |
| `airs redteam eula status` | `scm airs redteam eula get` |
| `airs redteam … list --all --max <n>` | `scm airs redteam … list --limit <n>` |
| `airs redteam … --workspace` | None: nobody knows yet how the service names a workspace, and without the flag it uses the default one |
| `airs gateway egress-allowlist create` / `update`, with `--domain` or `--clear-description` | `scm airs gateway egress-allowlist create` / `update`, with `--name` or `--description ""` |
| `airs gateway integrations providers` | `scm airs gateway ai-providers list` |
| `airs gateway integrations list --workspace` | `scm airs gateway integrations list --in-workspace` |
| `airs gateway integrations create` / `update`, with `--key` | The same with `--key-file` or `--key-stdin` |
| `airs gateway integrations create --ai-provider-id` | `scm airs gateway integrations create --ai-provider` |
| `airs gateway integrations create` / `update`, with `--base-url`, `--configurations`, `--header`, `--secret-mappings`, `--tag` or `--clear-tags` | The same with `--file` |
| `airs scopes …`, `airs gateway scopes …` | `scm iam scopes …` |
| `airs scopes access-policies …` | `scm iam access-policies …` |
| `scm airs iam …` (`airs iam …` still works) | `scm iam …` |
| `airs browser …`, `airs subscription …` | `scm browser …`, `scm subscription …` |
| `airs workspaces archive` / `delete` | None: the service cannot delete a workspace |
| `airs gateway workspaces create` / `update` | None: Strata Cloud Manager manages the workspaces, and the gateway refuses to change them. The error names `scm airs workspaces create` / `update` |
| `airs gateway workspaces archive` / `delete` | None: nothing can delete a workspace. The error names `scm airs workspaces` |
| `airs gateway telemetry <metric>`, without a verb | `scm airs gateway telemetry <metric> get` |
| `airs gateway telemetry cache summary` / `trend` | `scm airs gateway telemetry cache-summary get` / `cache-hit-trend get` |
| `airs gateway telemetry feedback distribution` / `models` / `trend` / `weighted` | `scm airs gateway telemetry feedback-score-distribution get` / `feedback-models get` / `feedback-trend get` / `feedback-weighted get` |
| `airs gateway telemetry group-by <dimension>` | `scm airs gateway telemetry groups list --by <dimension>`. `ai_service`, `api_key`, `status_code` and `users` are now `ai-service`, `api-key`, `status-code` and `user` |
| `airs gateway telemetry logs list --page-size` / `--current-page` | `scm airs gateway telemetry logs list --limit` / `--all` |
| `airs tenancy …`, `airs tsg …`, `airs tsgs …` | None: `scm` does not manage tenants in the cloud. The error names `scm tenant`, for registered tenants |
| `airs mcp …`, and `airs runtime history …`, `jobs …`, `schedules …`, `receipts …` and `sync …` | None: `scm` does not include the commands of the MCP service. The error names prisma-airs-cli, which remains its client |
| `airs tenant create` / `delete` | `scm tenant add` / `remove` |
| `airs tenant read` | `scm tenant get` |
| `airs tenant set` / `unset` | `scm tenant update` |
| `airs tenant switch`, also `scm tenant switch` in earlier builds of `scm` | `scm tenant use` |
| `airs workflows strata-deploy` | `scm workflows deploy` |
| AIRS item, update and file commands | the common grammar in section 3 |

### What 1.0 leaves out

prisma-airs-cli 9.x has these, and `scm` 1.0 will not:

- **The MCP service:** `airs mcp`, and `history`, `jobs`, `schedules`, `receipts` and `sync` of `airs runtime`. prisma-airs-cli remains its client.
- **The HTML reports of a whole environment:** `report` of runtime, gateway and supply chain, and `airs redteam report` without a job.
- **Named scanners:** `--scanner` and the `[scanners]` tables. This is decided again before 1.0.
- **Windows in hours** of the dashboard, session and scan log commands. The shortest is one day.
- **Tenants in the cloud:** `scm` never creates, updates or deletes one, and has no command to look at them. Early builds of `scm` had `scm tenancy`, with the short names `tsg` and `tsgs`. It stops with the same error as the old wording.

## 6. Tenants and local files

- A **tenant** is one Strata Cloud Manager tenant service group (TSG). Every command acts on exactly one.
- A **registered tenant** is the credentials and settings saved on this machine for one tenant. They live only in `~/.config/scm-cli` (or `$XDG_CONFIG_HOME/scm-cli`). Tenant files are the only source of credentials and endpoints; nothing is read from environment variables.
- `scm tenant add` and `remove` manage registered tenants. They are the only tenants that `scm` manages.
- The **selected tenant** is the registered tenant that commands use. `--tenant <name>` uses another one for one command.
- `scm workflows migrate-to-scm-cli` copies the tenants of prisma-airs-cli once, as described below. Nothing else reads its folder. The error shown when no tenant is registered names the workflow and `scm tenant add`.

### Commands

| Command | What it does |
|---|---|
| `list` | Lists the registered tenants and marks the selected one |
| `get [<item>]` | Shows one without its secrets, with the endpoints it uses |
| `add <name>` | Registers one. The client secret comes from `--client-secret-stdin`, `--client-secret-file` or a hidden prompt. It never asks for an optional credential unless a `*-prompt` flag says so. A name that is taken is an error |
| `update <item>` | Changes only the settings given. `--client-secret-prompt` asks for a new secret. `--reset <setting>` sets an endpoint back to its default, or removes an optional credential, without a question |
| `remove <item>` | Forgets one, after a prompt unless `--force` |
| `use <item>` | Selects one, if its file is valid |
| `path [<item>]` | Shows where its file is, even if the file is broken |

- The item is a name or a TSG ID. A TSG ID that several registered tenants have is an error that lists them. `--tenant` takes a name only.
- `get` and `path` without an item use the tenant that `--tenant` names, or else the selected one. A command that names a tenant refuses `--tenant` with exit 2. `list` ignores it.
- Adding the first tenant selects it. After that, only `use` selects one. Removing the selected tenant leaves none selected, and a command that needs one fails until `use` or `--tenant` names it. If the file of the selected tenant was deleted by hand, a new tenant of that name is not selected either.
- If `selected-tenant` cannot be read, `list`, `get`, `add`, `update` and `remove` fail before they change anything, and name `use`, which writes it again. It does not matter while no tenant is registered.
- An error about a tenant that is not registered lists the registered names, never the one that was typed.
- `add`, `update` and `use` print the tenant as `get` does. `remove` prints no data.
- `add` and `update` take each optional credential with three flags: `--scanner-api-key-stdin`, `-file` and `-prompt`, and the same for `--scanner-api-token` and `--inference-api-key`. Only one flag of a run can read standard input, and none can together with a prompt. So `add` takes one of these `-stdin` flags only with `--client-secret-file`.
- A credential is shown as `[redacted]`. One that is not set is `null` in JSON and `-` in the other formats, and so is the inference endpoint.

### Files

```
scm-cli/                  mode 0700
├── selected-tenant       the name of the selected tenant and a line ending
├── lock                  held by a program while it changes something
└── tenants/              mode 0700
    └── <name>.toml       one for each registered tenant, mode 0600
```

A relative or empty `XDG_CONFIG_HOME` counts as not set. Without it and without `HOME`, commands fail.

```toml
name = "lab"
tsg_id = "1234567890"
client_id = "example@1234567890.iam.panserviceaccount.com"
client_secret = "..."

# Optional, for the AIRS runtime scanner and AI Gateway inference. To set one, remove the `#` in front
# of it and put the value in place of the placeholder, `<` and `>` included.
scanner.api_key = "..."
# scanner.api_token = "<scanner API token>"
# inference.api_key = "<inference API key>"

[endpoints]
sase = "https://api.example.com"
# scanner = "<scanner endpoint>"
# inference = "<inference endpoint>"
```

| Setting | Rule |
|---|---|
| `name` | The name of the file: 1 to 64 lower-case letters, digits, `-` and `_`, starting with a letter or digit. Not only digits, which would look like a TSG ID, and not a device name such as `con` or `com1` |
| `tsg_id` | A string of 1 to 32 digits |
| `client_id` | 1 to 1024 bytes, without control characters or white space around it |
| `client_secret` | A secret as in section 7, without control characters |
| `scanner.api_key`, `scanner.api_token` | Optional. A secret of at most 2048 visible ASCII characters, without white space |
| `inference.api_key` | Optional. A secret as in section 7 of visible ASCII characters, without white space |
| `endpoints` | Optional, and so is each endpoint in it. Only endpoints that were set are settings in the file |

The endpoints are what an SDK client needs, one for each host. Each service adds its own path to the host's endpoint. `token` is a whole URL.

| Endpoint | Used for | Default |
|---|---|---|
| `token` | Access tokens. `scm iam user-info` uses the same host, with a path of its own | `https://auth.apps.paloaltonetworks.com/oauth2/access_token` |
| `apps` | AIRS management, AI Gateway, AI Red Team, Model Security, supply chain | `https://api.apps.paloaltonetworks.com` |
| `sase` | IAM, the list of tenants that `scm doctor` asks for, subscriptions, the Workspace Service of AIRS, Prisma Access Browser, SASE configuration | `https://api.sase.paloaltonetworks.com` |
| `strata` | Strata Cloud Manager configuration and insights | `https://api.strata.paloaltonetworks.com` |
| `dlp` | Enterprise DLP | `https://api.dlp.paloaltonetworks.com` |
| `scanner` | Runtime scans | `https://service.api.aisecurity.paloaltonetworks.com`, the host in the US |
| `inference` | AI Gateway inference (planned) | None |

- An endpoint is an `https` URL without user info, query or fragment, of at most 2048 bytes in its encoded form, which is what is saved. `http` is accepted only for `localhost` and loopback addresses.
- A file with an unknown setting, a missing one or an invalid value is refused. The error names the file and the setting, or the line if it is not TOML, but never a value or an unknown name. `list` fails if any file is refused. `path` and `remove` do not read the file.
- `scm` refuses a folder or file of its own that is a symbolic link, belongs to someone else or is open to others. It does not repair the mode. The `scm-cli` folder's parent may be a link.
- In `tenants`, hidden files and files that do not end in `.toml` are ignored. A `.toml` file whose name is not a tenant name is an error. So is one that ends in capitals, such as `.TOML`, because a file system that ignores case takes it for the file of that tenant.
- `scm` writes a hidden file first and then renames it, so a crash leaves the old file or the whole new one. A hidden file that was left may hold a secret, so the next command that changes registered tenants, `remove` included, deletes it first. `update` writes the whole file. It keeps every setting, but comments that the user wrote are lost, and so is a setting that the user made a comment. Its help says so.
- Writers wait for the lock for up to 10 seconds. It is never held during a prompt. Reading takes no lock and creates nothing, so it works on a read-only disk. A listing of the folder can lack a file that another `scm` replaces at that moment. So `scm` lists until two listings are the same, and looks for the file of a tenant that is named or selected before it says that there is none.
- `add` writes the tenant before the selection, and `remove` clears the selection before the tenant. A crash in between leaves a registered tenant that is not selected, never a selection that a later tenant of the same name would take over.

The **optional credentials** are for two services that do not accept the OAuth client ([ADR 0007](adr/0007-a-registered-tenant-can-hold-more-credentials.md)). `scan`, `scan-batches`, `scan-results`, `scan-reports` and `topics eval` of `scm airs runtime` use those of the scanner. No command uses the inference key or its endpoint yet.

- Each of these five settings that is not set is a comment with a placeholder. Without its `#`, such a line sets what it names and nothing else, whatever else the file has. So `scm` writes the credentials with their full names above `[endpoints]`, and always writes the `[endpoints]` line. A file may also have them in tables, `[scanner]` and `[inference]`.
- A value that starts with `<` is refused as a placeholder, and so is a credential that ends with `>`. The error names the setting. If a credential only has its brackets left on, what is between them is hidden too, unless it is only a part of such a name, as in `<api_key>`.
- Files from before these settings stay valid, and get the comments with the next `update`. An older `scm` refuses a file that sets one of them, but not one that only has the comments.

### Reaching the services

- Every command that calls an API builds its SDK clients in one place, from the registered tenant alone. A client sends credentials only to the endpoint it was made for, and gets its access token from `token`. One access token serves every client of a run and is never saved.
- The client of the runtime scanner has only the API key and the token of the scanner, and sends both if both are set. It never signs in, so a scan works while the `token` endpoint does not. A tenant with neither is an error before any request, which names the flags of `tenant update`.
- HTTPS uses rustls and the root certificates of the system. `SSL_CERT_FILE` and `SSL_CERT_DIR` name others, except on macOS, which always uses its Keychain. Without any, a command that needs a service fails. The usual proxy variables, such as `HTTPS_PROXY` and `NO_PROXY`, apply. None of these is a source of credentials or endpoints.
- An `http` endpoint is never reached through a proxy, which could read the credentials. If the proxy settings apply to one, the command fails before it sends anything there, and says what to add to `NO_PROXY`.
- `scm` follows no redirect. It gives up after 10 seconds without a connection, 30 seconds without an access token, and 60 seconds for one operation with its retries. Only reads are tried again.
- An error names the kind of failure and the HTTP status, never text from the answer. HTTP 401 means that the service did not accept the credentials, and 403 that it knows them but does not allow the request.

### `scm doctor`

It checks that this machine can use the selected tenant, or the one that `--tenant` names. It repairs and creates nothing, and contacts only the `token` and `sase` endpoints of the tenant.

| Check | Passes when |
|---|---|
| `version` | Always. It shows the version, and does not look for a newer one |
| `configuration` | The `scm-cli` folder exists, and it and every file of ours in it belong to the user and are closed to others. A failure lists each one that is not. If there is no folder, it names `scm tenant add` and the workflow below |
| `tenant` | There is a tenant to use and its file is valid |
| `token` | The token endpoint gives an access token |
| `api` | `GET /tenancy/v1/tenant_service_groups` on the `sase` endpoint is answered with a list, which may be empty |

- The API request lists the tenants that the service account can see. It asks about the account itself, so it needs no product and should need no access beyond being able to sign in.
- The output is a list with `name`, `status` and `detail` for each check, always all five in this order. The status is `ok`, `failed`, or `skipped` if a check it needs failed. `tenant` is skipped only if the tenant cannot be used and `configuration` failed: a problem with another tenant's file does not stop the rest.
- Exit 1 if any check failed. The report is still the data, so it is on standard output, and standard error names the failed checks.
- `token` and `api` make one request each and wait up to 15 seconds for the answer. A signal ends the command without a report.

### Copying tenants from prisma-airs-cli

`scm workflows migrate-to-scm-cli [--from <dir>] [--force] [--dry-run]` reads `$XDG_CONFIG_HOME/airs-cli` or `~/.config/airs-cli`, or the folder that `--from` names. `AIRS_CLI_CONFIG_DIR`, which can move the old folder, is not used.

- **The old folder is only read:** no lock, no temporary file, no change of mode. `scm`'s own folder cannot be the old folder, inside it or around it. If that cannot be told, because its path has a `..` after a folder that does not exist, the command fails.
- **All or nothing:** every tenant that would be copied or replaced is checked before the first is written. If one is refused, nothing is copied, exit 1, and the error gives the reason for each, and its new name if that differs. The way on is to correct it in prisma-airs-cli, or to register it under the new name with `scm tenant add`: a name that is already registered never stops the others.
- **A registered name** gets the scanner and inference settings that it lacks (`fill`), but only if its TSG ID is that of the old tenant, both in `config.toml` and in the tenant's file. Tenants that were copied before `scm` had these settings need that. Nothing else in the old file matters for it.
  - A setting that `scm` has stays, even if the old one differs. A message then names it, without a value.
  - No credential is paired with an endpoint that it was not used with. The scanner and inference are looked at separately, and an endpoint that is not set counts as its default. If both sides use the same endpoint, the missing credentials are added. If not, the old settings are added only if `scm` has set no endpoint for that service and has no credential for it but the old ones. Otherwise that service gets nothing, and a message names what it lacks.
  - The other settings stay. The file is written anew as `tenant update` does it, so comments that the user added are lost. The help and a message say so.
  - If one of the missing settings is not valid in the old file, the tenant gets none, and a message says why. If there is nothing to add, the TSG ID differs, or a file cannot be read, it is skipped with a message that gives the reason. The message names `--force` as a way on only if the old tenant is valid, because `--force` refuses it otherwise.
- **`--force`** replaces a registered tenant as a whole, without a prompt, and adds nothing of the old registration: what only `scm` has, secrets included, is lost, and so are comments. Before the first write, and in a dry run, a message names each setting whose value will be gone. So does `lost` in the data, also with `--quiet`. It is `null` if the registered file cannot be read, and the message says that.
- **Names** that do not fit the rule above are changed: lower case, `-` for each run of other characters, no `-` at the ends. Each change is shown as `old name -> new name`. If two tenants would get the same name, or one has no valid name, nothing is copied and the error names them. This rule is an assumption that the maintainer may change.
- **The selection:** the tenant that is selected in prisma-airs-cli becomes the selected one only if none is selected yet. If it was skipped, it is selected only if the registered tenant of that name has the same TSG ID. If another one stays selected, a message names both and the `use` command.
- **Settings that are not copied:** `scm` has no place for some, such as the MCP connections (`mcp`) and named scanners (`scanners`). The output names them for each tenant in `not_copied`, skipped ones included. There it also names each scanner or inference setting whose old value `scm` does not have afterwards, such as one that differs. A setting that `scm` does not know, in the old file of a registered tenant, is not in the list, because its name may be anything. If there is any of these, a message says to keep the old folder. It is `null` for a skipped tenant whose file cannot be read. Tenant files that prisma-airs-cli does not list are not copied, and a message names them.
- **Secrets:** all files are read first, and every secret in them is hidden from then on, those that are not copied included. That covers the user name, password, query and fragment of an address, also ordinary words in them. MCP connections should have no secret, so in them every text is hidden that is not a known public setting. In such a text, and in the values of an address, each word of 8 or more characters is hidden by itself too, such as the token in a header line.
  - **Limit:** in MCP connections, numbers, the names of settings and the path of an address are not hidden. `scm` never prints them from there.
- **A dry run** makes the same checks, prints the same data and names what would be filled and lost, and creates nothing.
- **After copying,** if a tenant is selected, a message names `doctor`, because the workflow does not check that the credentials work.
- **After an interruption** some tenants may be copied and none selected. Running it again leaves those as they are, copies the rest and then selects.

The data is a list with `old_name`, `name`, `tsg_id`, `action` (`copy`, `replace`, `fill` or `skip`), `selected`, `filled`, `lost` and `not_copied`. `filled` and `lost` have the names of settings in a tenant file, such as `scanner.api_key`, and `not_copied` those of prisma-airs-cli. `--tenant` is a usage error.

The old files must be as prisma-airs-cli itself wants them: folders that belong to the user and that nobody else can write to, files with mode `0600` of at most 1 MiB, and no symbolic links, except that the old folder may be reached through one. The TSG ID in a tenant's file must be the one in `config.toml`. An unknown setting is refused.

prisma-airs-cli has an endpoint for each service, and `scm` one for each host. An old endpoint is copied only if the one of `scm` gives every service in its row the URL it had. A service whose endpoint is not set had its default. Otherwise the tenant is refused.

| Endpoint | Old settings, and the path that `scm` adds |
|---|---|
| `token` | `mgmtTokenEndpoint`; `strataTokenEndpoint`, if set, must be the same |
| `apps` | `mgmtEndpoint` and `mgmtDashboardEndpoint` (`/aisec`), `redTeamDataEndpoint` (`/ai-red-teaming/data-plane`), `redTeamMgmtEndpoint` (`/ai-red-teaming/mgmt-plane`), `redTeamNetworkBrokerEndpoint` (`/ai-red-teaming/data-plane/network-broker`), `modelSecDataEndpoint` (`/aims/data`), `modelSecMgmtEndpoint` (`/aims/mgmt`), `supplychainDataEndpoint` (`/aiag/data`), `supplychainMgmtEndpoint` (`/aiag/mgmt`), `gatewayDataEndpoint` (`/ai_gw/v2`), `gatewayAdminEndpoint` (`/ai_gw/admin/v2`) |
| `sase` | `workspaceServiceEndpoint` (`/airs/workspace/v1`), `iamEndpoint` (`/iam/v1`), whose old default on the host of `apps` counts as the default here, `strataEndpoint`, which prisma-airs-cli also uses for the browser and remote networks once it is set |
| `strata` | `strataEndpoint` |
| `dlp` | `dlpEndpoint` |
| `scanner` | `airsApiEndpoint` |
| `inference` | `gatewayInferenceEndpoint` |

The optional credentials come from `airsApiKey` (`scanner.api_key`), `airsApiToken` (`scanner.api_token`) and `gatewayInferenceApiKey` (`inference.api_key`). The rules of a tenant file apply, so a value that is blank or has white space around it is not valid. An endpoint that is the default of `scm` gets no entry.

### IAM

`scm iam` calls `/iam/v1` on the `sase` endpoint, which is where the published IAM API is. The host of `apps` serves the same.

- **Scopes** are found by name. `assign` gives a principal a role on one scope of the command's own tenant, by creating an access policy; for another resource there is `access-policies create`. `bind` and `unbind` take `--workspace-id`, or `--resource-type` with `--resource-id`. A workspace is bound by its UUID. The flag is not `--workspace`, which chooses the workspace a command runs in.
- `unbind` fails if the scope has no such binding, so nobody takes a typo for access that is gone. A workspace UUID is compared without regard to case, and sent as the scope spells it, or in lower case if it is new there. If a scope has the same UUID in several spellings, `unbind` refuses and names `replace`, because it could only remove one.
- **Lists** come in one answer. One with fewer items than its `count`, or without items at all, is an error. If `--limit` is reached, `list` shows that many and says that there may be more.
- A blank value for a flag of an action, a filter or `verify` is a usage error, also with `--dry-run`.
- The SDK sends only `name`, `description` and `resources` of a scope, and of each resource its type, ID and metadata. If a scope or a file has any other field, `create`, `update`, `replace`, `import`, `bind` and `unbind` stop before they send anything. `replace` with a file that leaves the field out goes on, and the field is lost knowingly. Each resource of a scope needs a type and an ID.
- The name of a new **scope** or **custom role** has only letters, digits, `_`, `.` and `-`, and does not start with `.` or `-`. The SDK sends no other for a custom role. It would create such a scope, but then refuse to read, change or delete it.
- **Service accounts:** the API does not say whether a change keeps a field that is left out. So `update` always sends both that can change, the contact address and the description, unless one is empty. If the account has a contact address that the SDK does not send, such as one that ends with a space, the update fails, also as a dry run, until it gets a new one.
- **Users** can only be created and verified, because IAM lists none. `verify` fails if the answer does not say whether the account exists. The SDK's notes (`docs/IAM.md`) say that the service answered 404 on both hosts when asked about an unknown address, so these two commands may not work. The site says so.
- Help, errors and documents name no role.

### AIRS workspaces

`scm airs workspaces` calls the Workspace Service, `/airs/workspace/v1` on the `sase` endpoint. It has `list`, `get`, `create`, `update`, `replace`, `export` and `import`.

- **There is no `delete`,** because the service has none. A workspace made by mistake stays.
- **`create` is one request.** The scope has to exist, and the service does not bind the new workspace to it. The help says so and names `scm iam scopes bind`. The answer may have the status `pending`.
- **Names:** `--name` and the search for an item ask the service for that exact name. The service's own `name` filter finds parts of names, so `scm` never uses it. A list with fewer workspaces than its total is an error.
- **A change** sends the whole workspace without its scope, which only `create` can set. `replace` sends null for a description that the file leaves out. A new workspace cannot have null there, so `create` and `import` leave it out.
- `scm` checks the longest name (128 characters), description (500) and scope name (64) itself, so that a dry run refuses a longer one too.

### Runtime security

`scm airs runtime` has only `profiles`, `topics`, `api-keys`, `applications`, `customer-apps`, `deployment-profiles`, `exception-patterns`, `sessions`, the action `scan`, `scan-batches`, `scan-results` and `scan-reports` so far. All but the last four call the management API, `/aisec` on the `apps` endpoint. `topics eval` and `scan-results search` call both services.

- **Workspaces:** the service has security profiles, topics, API keys, customer apps and exception patterns in a workspace, and takes its ID in the header `x-workspace-id`. In a live check (one development tenant, read only, on 2026-12-22), profiles, topics, API keys and customer apps took the UUID of a workspace. The default one answered only to the word `workspace_default`, and not to its own UUID or slug. For any other value the service answered with an empty list, HTTP 200 and no error. Exception patterns were not tried, because they can only be created; `scm` sends them the same header.
  - **`--workspace` is optional** on all commands of these resources, `profiles revisions`, `profiles prune` and `topics apply`, `revert` and `eval` included, but not on `customer-apps consumption`, which asks the dashboard of the tenant. Without it, `scm` names `workspace_default`. With it, `scm` [looks the workspace up](#everyday-commands) and sends its UUID, or `workspace_default` if it is the default one. Every request of the command names the same workspace.
  - The status of the workspace does not matter: in the live check, one that the Workspace Service calls `broken` still had its profile. If the status is not `active`, a message says so, because what a status means for these commands is not known, and an empty list could be wrong.
  - `workspace_default` is no name of a workspace, so `--workspace` does not take it. The error says to leave the flag out.
  - Deployment profiles, applications and sessions belong to the tenant, and their requests name no workspace, and neither does the lookup of a deployment profile for a new API key. `topics apply`, `revert` and `eval` take the topic and the profile from the same workspace. The scanner has no workspace, and gets the ID of that profile.
- **`profiles` are the security profiles.** They have `list`, `get`, `create`, `update`, `delete`, `export` and `import`, and `revisions` and `prune` for old revisions. Every change makes a new revision with an ID of its own, and the older ones stay. Every other command shows only the latest of each.
- **The policy of a profile** comes only from a file, so `create` needs `--file`, and `import` changes the policy. `scm` checks it with the schema of the SDK before it sends the profile, also in a dry run, and names the field that is wrong. In an `import` of several profiles, those before it may be changed already. Fields that nobody knows yet are sent as they are.
- **A policy has one of two layouts,** `model-configuration` or `content-type-configurations`. `scm` never turns one into the other. Each entry of `ai-security-profiles` has its own. `scm` refuses a change from a file in which an entry is gone, or lacks the layout that it has in the profile or leaves it empty, because the protections in it would be gone. It tells the entries apart by `model-type`, or by their place if that is missing or there twice.
- **A change sends the whole profile,** with the fields that `scm` does not know, because nobody says what the service does with one that is left out. There is no `replace` for the same reason.
- **The DLP tenant of a profile** (`dlp_tenant_id`) is in no answer that shows a profile, so a change cannot send it back. What a change without it does is not known. The help of `update` and `import` says so, and so does every change and its dry run. A file can give it. `get` shows it only in JSON, if an answer has it, because a row without a value would look as if there were none. The profile then never looks the same as the file, so each such import makes a new revision.
- **`delete` removes only the latest revision,** and the one before becomes the latest. The help says so, and the question and the dry run say which one that is. Afterwards `scm` looks again and says what is there. Revisions belong together by their name, because nothing else in them says so. The API also has a delete that skips its safety checks. `scm` does not offer it: `--force` only means that it does not ask.
- **`profiles revisions` lists every revision of one profile,** the latest first. The service lists those of all profiles, so `scm` reads every page and shows the ones with the name of this profile. There are no paging flags, because an offset would count the revisions of others. If two profiles share a name, it shows the revisions of both, and the help says so. A list without the revision that the service has just called the latest is an error.
- **`profiles prune` deletes the old revisions** of one profile, or of all without an item, and never the latest. They matter because an old revision still refers to topics, so the service may refuse to delete such a topic. The help promises no more than that: it may still refuse afterwards.
  - **What goes is settled before the question,** which says how many revisions there are and what stays. The service's list of the latest revisions and its list of all have to agree: exactly one revision of the name is called the latest, and it is the highest. Every revision needs an ID and a whole number, no two may share either, and an old one may not be the latest of another profile. If any of this is not so, nothing is deleted, of no profile. That includes revisions of a name that has no latest one, as may be left from before a change of the name. The other profiles can then be pruned one by one.
  - **The latest revision is looked up again** before the first deletion, for every profile, and before each further one, for the profile at hand. If it changed, `prune` stops. The oldest revision goes first, so that one which the service would put in the place of a deleted latest goes last. A change in the moment between that look and the deletion cannot be seen, because the API has no conditional delete.
  - **Limit:** two profiles that share a name are not told apart if the service calls only one revision the latest and no two have the same number. Then nothing in the answers shows that there are two, and revisions of both may be deleted. The help says so.
  - **The report** on standard output has every revision: `deleted`, `failed`, `not known` or `not tried`, or `would delete` for a dry run. After a refusal that is about one revision, such as HTTP 409, the others are still tried. A lost answer, a failed sign-in or too many requests end it. If anything was not deleted, the exit code is 1. After Ctrl-C the report comes too, with exit 130.
- **`topics` shows the latest revision of each.** The service lists all revisions, in no order that it promises. `scm` reads all pages and takes the highest revision of each ID. It does not go by the name, as the SDK's own latest-only list does: a topic that got a new name would be there twice, and one that has the old name of another could be missing. So two topics of one name are both listed, and the name is ambiguous. This takes for granted that a topic keeps its ID, which has not been tried. If it does not, a changed topic is listed more than once. Its name is then ambiguous, but after a change of the name the old one still finds the old revision, and `update` and `delete` would act on that. A live check has to settle it (D5 in the [PRD](airs/PRD.md)).
- **An answer about topics that lacks something is an error:** the list itself, on any page, the ID of a topic, or the examples of a latest revision. The SDK would fill in an empty list. So is a next offset that does not advance, an empty page that says that there are more, and a page with only revisions that earlier pages had.
- **A change of a topic** is a PUT of the whole topic, and nobody knows whether the service keeps what is left out. So `update` and `import` send everything that the topic has, also fields that `scm` does not know, except what the service sets. There is no `replace`. The service makes a new revision, and a profile stays on the one it has until `topics apply`. The help of `update` says so.
- **Limits of a topic,** in bytes of UTF-8: 100 for the name, 250 for the description, 2 to 5 examples of 250 each, and 1000 for all of that together. `scm` checks them itself, also for a dry run, and refuses a blank example. Whether the service would take one is not known. What a topic has already may be over a limit, because the service took it: a field over its own limit is left alone if it does not change. But a change of the name, the description or the examples has to bring all of them together to 1000 bytes or less, so on a topic that stays over that only other fields can be changed, such as `active`.
- **`create` for a topic is one request,** without a look at those that are there. Whether the service takes a second topic of the same name is not known.
- **`api-keys` has `list`, `get`, `create`, `delete` and the action `regenerate`.** No call changes a key, so there is no `update` and no `replace`, and no `export` or `import`. The list says at which offset the next page starts, as that of customer apps does.
- **The value of an API key** is a [secret that is shown once](#everyday-commands), by `create` and `regenerate`. If a list has it too, it is `[redacted]`. The last 8 characters, which the service gives for telling keys apart, are shown.
- **A new API key** needs an auth code, which is a secret. `--auth-code-stdin` or `--auth-code-file` gives it, or `--deployment-profile` names the profile to take it from. `scm` then sends the name of the profile too. The list that it looks in is that of `deployment-profiles list` without `--unactivated`, and the error for an unknown profile says so. A new key is never revoked, and the rotation interval is a whole number from 1 to 2147483647. The units that the service takes are not known, so `scm` takes any. `create` is one request, without a look at the keys that are there.
- **`regenerate` gives a key a new value, and the old one stops working at once.** So it asks first, and makes the file for the new value before it sends anything: if that fails, the old value goes on working. The service wants to be told the rotation, so `scm` sends the one that the key has, or `--rotation-interval` and `--rotation-unit`, which only go together. If the key has none, both are needed.
- **The service deletes an API key by its name, and its customer app with it,** as the published API says. The question and a dry run name the app. Whether other keys use it is not looked at.
- **`customer-apps` has `list`, `get`, `update`, `delete` and `consumption`.** No call that creates one is known, so there is no `create`, and no `export` or `import`. The list says at which offset the next page starts, and gives no total. An answer without the list is an error.
- **A change of a customer app** goes by its ID and sends the whole app, also fields that `scm` does not know. Only a null in `created_by` or `status` is left out, because the SDK does not take it. Nobody knows whether the service clears what is left out, so there is no `replace`. The API keys of the app are not sent, because the service sets them. Each has the auth code of its deployment profile, which is a secret.
- **The service deletes a customer app by its name.** `update` and `delete` say [who makes the change](#everyday-commands). Nobody knows what happens to the API keys of a deleted app, so the question and a dry run say how many use it.
- **`applications` is what the dashboard knows,** and only shows it. An application comes from what was scanned, so it need not be a registered customer app. One name can have several IDs, and nobody says that an ID has only one name, so the two together are the application.
- **`applications list`** goes on after a short page until it has the total. If the service gives none, it reads until a page is empty. A total that is lower than what came already is an error.
- **`applications get`, `violations` and `customer-apps consumption <item>`** find the application in the list of the last 60 days, because the service wants its ID, its name and a window. An answer about another application is an error.
- **The windows** are those that the SDK takes: 1, 7, 30 or 60 days for the list, and 7, 30 or 60 for one application. All of these commands use 30 without the flag. `ranking` and `trend` take any number from 1 and use 1. Whether the service takes each of those has not been tried.
- **`ranking`** sorts by the number of violations, because nobody says in which order the service sends the applications. `--limit` then keeps the first. The service chooses which applications it sends, and gives no total, so it may leave some out. Help and the site say so, and the status message of a limit counts only what the service sent.
- **`applications violations`** shows the total of the service before the rows, also as `table`, because the rows need not add up to it. It is data, so `--quiet` keeps it.
- **`customer-apps consumption` joins three calls:** the list, and two for each application. Without an item it shows every application in the window of `--days`. If one call fails, or the list has an application that cannot be asked about, the command fails and shows nothing.
- **A number that the service did not send** is null or missing in JSON and `-` elsewhere, never 0. The service gives the tokens with a scale, which is always shown beside the number.
- **`sessions` only shows what was scanned,** as the dashboard knows it. `list` follows the total as `applications list` does. It takes any number of days from 1, because the SDK does, and uses 1 without the flag, as `chart` does. `get` and `transaction` use 60, the window in which they look for the session, so that one that was found is not shown without its older scans. Whether the service leaves out the scans before the window has not been tried.
- **A session has an ID and no name.** The service also wants the ID and the name of its application, so `sessions get` and `transaction` find the session in the list of the last 60 days. That is the longest window of the list of applications; the longest one of this list is not known. An ID that sessions of two applications have is an error that names both. With `--app-id` the session is not looked for: the application is, by its ID, among those of the last 60 days. That is the way to an older session, together with a `--days` that goes back far enough. A session that is listed under two names of one application is an error with and without `--app-id`, because no flag takes the name.
- **`sessions get`** reads every page of the scans that the session has in the window of `--days`, and shows them all or fails. If there are none, a status message says so and names the window. Scans have an ID and the number of a sub-request, and 0 is a number like any other. `transaction` and `content` therefore require both, and there is no default.
- **An answer about another session or scan** than the one asked for is an error. So is a scan in the answer of `get` that names another session or application ID.
- **Prompts, responses, user IDs and IP addresses are private** ([section 7](#private-data)). `sessions content` says how many characters the prompt and the response have, null if there is none. `--show-content` shows those texts. Other content is counted together, as `other` in JSON, and only if there is any. `pretty` and `table` never show it, and say so with `--show-content`; JSON and the file have it. `--to-file` writes the whole answer as JSON to a new file, which is made before the request, and nothing to standard output; if there is no content, that is an error and there is no file. The two do not go together. `sessions transaction` shows `[hidden]` for a user ID or an IP address, unless `--show-user` asks for them. A field with one of these names is hidden wherever it is in an answer about sessions, and `content` leaves out fields that `scm` does not know unless it is told to show them.
- **`deployment-profiles` only shows them,** with `list` and `get`. They have no ID, so a name that two of them have is an error in `get`. The auth code activates a licence and is a secret.
- **The list of deployment profiles comes in one answer,** without a count, so `scm` cannot tell if one is missing. The site says so. An answer without the list is an error. `--unactivated` is passed on to the service. The vendor describes it as the profiles that are not activated, and activated ones without apps or keys. In a live check (one development tenant, read only, on 2026-12-22) both lists had the same two profiles, one with the status `init` and one `activated`. So the list without it can have one that is not activated. Whether the flag ever leaves out or adds any was not seen.
- **`exception-patterns` has only `create`,** because no call that lists or deletes one is known. The help says so. `scm` takes any match type, because only `exact` is known. A blank label, pattern, match type or `--performed-by` is refused, also in a dry run. An answer without the ID of the pattern is an error that says that the service may have acted, because nothing can look the pattern up.

#### Scans

`scm airs runtime scan [<prompt>] --profile <name or ID>` sends one prompt, response or both to the runtime scanner, on the `scanner` endpoint, and shows its answer. People put it in front of a model, so nothing may look allowed unless the scanner clearly said so.

| What happened | Exit code | With `--fail-on-block` | Standard output |
|---|---|---|---|
| Allowed | 0 | 0 | The answer, with the action `allow` |
| Blocked | 0 | 1 | The answer, with the action `block` |
| No clear verdict, or the scan failed | 1 | 1 | Nothing |

- **A verdict is clear** only if the action is exactly `allow` or `block`, and the answer has no error, no timeout, no entry in `errors` and not the category `error` or `timeout`. An answer that names another profile or session than the one asked for is not clear either. A `block` with one of these problems is an error too. The error on standard error says which problem it is, and the ID of the scan. The answer is not shown, because a script could take an `allow` in it for the verdict.
- **Known limit:** if the scanner sends the same field twice in one answer, `scm` sees only the last one, because the SDK drops the others when it reads the answer. An answer with both `block` and `allow` can therefore look allowed. The check for it belongs in the SDK, which decodes the answer.
- **An `allow` can have findings,** because the profile says what is blocked. `scm` shows them and goes by the action.
- **A scan is sent once,** whatever the answer. If the answer is lost, cannot be read or is an HTTP status from 500, or if Ctrl-C comes first, the error says that nobody knows whether it was scanned.
- **The text** comes from the argument, `--prompt-file` or `--response-file`, where `-` is standard input. Nothing is read from there unless a flag says so, and `-` as the prompt is a usage error, so that a script never scans something else than it meant. It is sent as it is, with its last line ending. Blank text, text that is not UTF-8 and more than 2 MiB are refused. The limit counts the bytes of each text, whatever is in it, and not the longer form that some characters have in JSON.
- **A script should use `--prompt-file -`.** Other users of the machine can see arguments. And an argument that starts with `-` is read as a flag: a prompt of `--help` would print the help and exit 0. Help, the site and the skill say so.
- **`--profile`** with the form of a UUID is sent as an ID, anything else as a name. `scm` does not look it up, because that would need the OAuth client. Help recommends the name, because the ID changes with every change of the profile.
- **What was scanned is private.** The answer can have it with marks over what was found (`prompt_masked_data`, `response_masked_data`). `scm` shows `[hidden]` in its place, and in fields that are named after such a text, and says so in a status message. No flag shows it.
- HTTP 401 and 403 both mean here that the scanner did not accept its key or token. The published API answers with 403 to an unknown key.

#### Results and reports of earlier scans

`scm airs runtime scan-results lookup --scan-id <id>` shows the results of scans, and `scan-reports lookup --report-id <id>` what each check found. Both flags can be repeated. They ask the scanner, with its credentials alone, as `scan` does. They only read, so a request is tried again as any other read is.

- **All or nothing.** The scanner takes at most 5 IDs in a request, so `scm` asks for more in groups, one after the other. If a request fails, or an ID has no row, the command exits 1 and shows nothing. The error names each ID without a row. A row that the SDK cannot read, such as one with an empty `result`, fails its request too. A report ID that does not have the form of one is named by its place, because it may be something else that was pasted.
- **Rows are matched by their IDs,** never by their position. They are shown in the order of the flags, and those of one ID in the order of the scanner, each with the number of its request (`req_id`). An ID that is given twice is asked for once. A row about an ID that its request did not have is an error. So is one without an ID, and a result whose two scan IDs differ. An empty scan ID inside the result counts as missing, because the row around it still names the scan.
- **Every result has a `verdict`,** which `scm` adds: `allow` or `block` if the status is `complete` or `completed` and the verdict is clear by the rules for `scan`, and otherwise `unclear`. `unclear_because` then says why. In an unclear result the action and the category are `[unclear]`, in JSON too, so that nobody reads an `allow` there. Only `block` and `malicious` stay, because it is still true that something was found. A status message counts the unclear ones.
- **The exit code is 0 whatever the verdicts are,** because the look-up worked. An unclear result is data here, and not an error as in `scan`: somebody who looks up a scan wants to know that it is not finished or that a check failed.
- **A report has no verdict of its own.** `pretty` and `table` have a row for each detection, and one row with `-` for a report without any. The action of a detection is `allow` or `block`; `scm` shows any other as `[unclear]`, in JSON too. An action inside the details of a detection, which only JSON has, stays as the scanner sent it.
- **What was scanned is private.** `[hidden]` stands for the masked texts, and in reports also for snippets, code, web addresses and explanations. A status message says so. No flag shows them.

#### Finding earlier scans

`scm airs runtime scan-results search` finds the scans in the sessions of the last days, and shows the scanner's result of each. The dashboard knows which scans there were, and the scanner what came of them, so it needs both the OAuth client and a credential of the scanner. A tenant without the second is an error before any request; the first is a required setting of every registered tenant. Each host gets only its own.

- **What it covers:** the scans that the dashboard lists in a session. `--days` is the window of the list of sessions and that of the scans in each, 1 day without the flag. The same limits apply as for [`sessions`](#runtime-security): whether the service leaves out scans before the window has not been tried. There is an older call for scans, which can answer with nothing where there are some. `scm` does not use it.
- **Rows** are those of `lookup`, with the same `verdict`, and `dashboard` beside them: the ID and the name of the application, the ID of the session and the start time. A scan that the dashboard lists more than once, such as for each sub-request, is asked for once and has what the first entry says. The order is that of the dashboard, which nobody promises to be the newest first, and the help says so.
- **A scan without a result stays in the list,** as `unclear`, with the reason in `unclear_because`, and a status message counts them. In `lookup` that is an error, because somebody named the scan and expects its result. Here nobody did: the list says which scans there were, and an old one whose result is gone must neither hide the others nor be missing.
- **`--action` goes by the `verdict`** and takes `allow`, `block` or `unclear`. The dashboard has only its own words for violations, which say nothing about the action. It leaves out results, not scans, and a status message counts them, says how many are `unclear` or without a result, and says if a scan that is shown has others. `--app-name` compares the exact name, as `--name` of a list does. Several applications can have it.
- **`--limit` counts scans,** after both filters, so that no scan is cut in half: one with several results has a row for each. A status message says if the limit ended the search. Whether there is more is not looked up, and it says that too.
- **Requests:** at least one for each session, and one for every five scans. `scm` asks for full pages and for no page that the limit does not need. With `--action` nobody knows how many scans it takes, so each session is read to its end, and the search goes on, five scans at a time, until there are enough or the window ends.
- **A list that changes between two of its pages is an error,** as in every list, and on a busy tenant sessions come and go all the time. So nothing else is asked between the pages. `scm` first lists as many sessions as `--limit` counts scans, in full pages. If they do not have enough scans, it lists all sessions of the window, from the start, and goes on with those it has not read yet.
- **All or nothing.** If a request to either service fails, or an answer does not add up as in `sessions get` or `lookup`, the command exits 1 and shows nothing. The error names the service. A session without the name of its application is such an error too, because the dashboard cannot be asked about it, and to pass over it could hide a blocked scan. The error names `--app-name`, which passes over the sessions of all other applications. A result that the SDK cannot read fails the search too.
- **What was scanned is private,** as in `lookup`. Of a session, only the fields above are shown.

#### Many prompts in the background

`scm airs runtime scan-batches start --profile <name or ID> --file <path> --to-file <path>` gives the prompts of a file to the scanner, which scans them in the background, waits, and writes the results to a new file. `scan-batches resume <item> --to-file <path>` goes on after an interruption. Both use the credentials of the scanner alone. A request holds 1 to 20 prompts (`--batch-size`, 20 unless given), and the next one is sent only after the answer to the one before.

**No prompt is sent twice.** Each prompt is a scan that uses quota, and the service has no way to recognise one that comes again. So `scm` keeps a state on this machine, and saves it twice for each request:

| Moment | What the state says about the request | What `resume` does |
|---|---|---|
| Before it is sent | Nothing | Sends it |
| Just before it is sent | It is about to be sent | Never sends it again. Its prompts are `not known` |
| After its answer | The ID of the scan | Asks for the results |
| The scanner refused it (HTTP 4xx, but not 408), or the SDK says that it was not sent, such as a request that it refuses itself | Nothing again | Sends it |

- Each save is on the disk before `scm` goes on. If one fails, as on a full disk, nothing more is sent. If the one after an answer fails, the error has the ID of the scan, because the state does not.
- **A connection that cannot be made counts as a lost answer.** The SDK does not tell it apart from one that broke after the request went out. So if the scanner cannot be reached, the prompts of that one request are `not known`.
- If an answer is lost, `scm` stops. A service that does not answer would otherwise cost every request that is left. `resume` goes on with those after it.
- `not known` is final. Nobody can find out whether these prompts were scanned, because nothing has the ID of their scan.

**The state** is `$XDG_STATE_HOME/scm-cli/scan-batches/<ID>/state.json`, or under `~/.local/state`, beside the debug traces and with the same rules: folders with mode `0700`, files with `0600`, no symbolic links, nothing that belongs to someone else.

- **It has** its version, the name and TSG ID of the registered tenant, the endpoint of the scanner, the profile, the session ID, the number of prompts, the batch size, a digest of the input file, and for each request that was begun the ID of its scan, or null.
- **It has no** prompt, result or credential. So `resume` needs `--file` with the same input if there are prompts to send, and does without it if there are none. The digest shows whether the file changed, which is an error. It finds accidents. It is no protection against somebody who can write to the files of the user.
- **The ID** of a batch is the time of its start in UTC and the process ID, as in the name of a trace. `start` says it before the first request.
- **It belongs to one registered tenant.** If the name, the TSG ID or the scanner endpoint is another one, `resume` stops before any request. The error names the tenant. So a scan ID never goes to another host than the one that gave it, nor with the credentials of another tenant.
- **One program at a time:** a lock beside the state is held from start to end, and a second `resume` is refused at once.
- **How it goes away:** `scm` removes it as soon as the results are in the file that `--to-file` names, or if a run ends before anything was sent. Otherwise it stays, however old it is, because it has the only copy of the scan IDs. To give up a batch, delete its folder. No command does that yet.
- A state that is missing, damaged or from a newer `scm` is an error that says what to do, and nothing is sent. For an ID that is not there, it lists those that are.

**Waiting** has a time limit, `--wait-timeout` in seconds, 600 unless given. It starts when everything is sent. `scm` asks at once, and then after pauses that grow from 1 to 30 seconds. The limit counts only while a scan is not finished. It does not cut off a question, which may take a minute longer, nor the reading of finished scans, one after the other: `resume` reads all of them again, so a large batch would stop at the same place each time. At the limit, and after Ctrl-C (exit 130), the error has the exact command to go on with, and the state stays. The scanner goes on by itself.

- A scan is finished if each of its prompts has a result with the status `complete`, `completed` or `failed`. The first two also need the result itself. Results are matched by the number of the prompt (`req_id`), never by their place.
- **An answer that cannot be read does not end the waiting,** and does not count as finished. The SDK refuses an answer in which a `result` is null or empty, and a scan that is not finished may have that. The same goes for a scan without a row, a number that nobody sent, too many requests, HTTP 5xx and a lost connection. At the limit, the error says what the last reason was. HTTP 401, 403 and other refusals end the waiting at once.

**The results** are JSON, a list with an entry for each prompt in the order of the file, with its number in `row`. They are written only when every scan is finished, whole or not at all. A file that is there already is never replaced. `scm` makes it empty at the start, so that a path that does not work costs no scan, and removes it if it stops, but never another file that has the name by then. Only a program that is killed leaves it. The error of the next run says so, and that another `scm` may still need the file. That of `start` also names `resume` and the batches on this machine, because `start` would send every prompt again.

- Each entry has the `verdict` of [a look-up](#results-and-reports-of-earlier-scans): `allow`, `block` or `unclear`, with the reason in `unclear_because`. A result about another profile or session is `unclear`, and so is a prompt with several results that differ.
- A prompt whose request was lost is `unclear` too, with the status `not known` and no scan ID.
- The prompts are not in it, and what the scanner repeats of them is `[hidden]`. `row` says which prompt it is.
- Standard output has the counts: allowed, blocked, unclear and not known. If any prompt is unclear or not known, the exit code is 1. A blocked one does not change it.

**The input** is CSV as for [`topics eval`](#how-well-a-topic-works), but with the one column `prompt`, and at most 10,000 prompts. All of it is checked before anything is sent, and so is the size of each request.

#### A topic in a profile

`scm airs runtime topics apply <item> --profile <name or ID> --intent block|allow [--direction <direction>]` puts a topic in a security profile. `topics revert <item> --profile <name or ID>` takes it out and then deletes the topic. Both change the profile, so it gets a new revision and a new ID.

- **Where the topics are:** each part of a policy has a list `model-protection`. One entry of it, the guardrail `topic-guardrails`, has lists of topics, each with the action `block` or `allow`. A topic there has an ID, a name and a revision. The older layout has one part, `model-configuration`, which does not tell directions apart. The newer one has a part for each direction: `prompt`, `response`, `tool-call` and `tool-response`.
- **`apply` makes the topic be there once,** in the list of the intent, with its latest revision and its name of now. An earlier revision is replaced in its place. A topic in the other list moves, with the other fields that it has there, and one that is there several times stays once. If it is like that already, nothing is sent. The message says what the profile had.
- **The layout never changes.** The newer one needs `--direction`, and the older one refuses it. `apply` also refuses, with the reason: a policy without an entry in `ai-security-profiles` or with more than one, an unknown `content-type-mode`, a direction that is not there, topics in both layouts or in two guardrails of one part, and another topic of the same name, because the scanner answers with names only.
- **The action of the guardrail** is, as far as is known, for a text that is about none of its topics. The vendor's documents do not say it. If the topic is new in its list and there is no other one, the guardrail gets the opposite of the intent, `allow` for `block` and `block` for `allow`. If that changes the action, a message says before the change, and in the dry run, what it was, what it becomes and whether other texts are then blocked or allowed. If there are other topics, or the topic was in its list already, the action stays, and a message says if it does not fit. A part without a guardrail gets one.
- **`revert` takes the topic out of every direction and every list,** in both layouts, because it cannot be deleted while one has it. So it has no `--direction`. It goes by the ID: a topic that only has the same name stays, and the error names its ID. If the last topic of a guardrail goes, its action becomes `allow`, because `block` without a topic could stop everything. If only topics to block are left and the action is `block`, every text may be blocked. `revert` then keeps the action, because it still counts for the other topics, and says so before the question, in the dry run and with `--force`. A list without topics gets null, as the service writes it. If the profile does not have the topic, nothing is deleted.
- **Everything else is sent as it was read,** as for every change of a profile: the order, fields that `scm` does not know, and secrets. A mask is refused, and the schema of the SDK checks the profile, also in a dry run.
- **Changes by others:** the service has no change that depends on a revision. The profile is the last thing that `scm` reads before the change, and after the question `revert` compares it with what it asked about. The messages say which revision it was and which it is now. If the number did not go up by one, a message says that somebody else may have changed the profile in between.
- **The answer to `apply` is checked.** If it shows the policy, that has to have the topic with the revision that was sent, in the list and the direction that were asked for, and in no other list there. Otherwise it is an error with exit code 1 that names the place. An answer without the policy is taken as it is.
- **The deletion usually fails.** The revision before the change stays and still has the topic, and the service then refuses with HTTP 409. The question and the dry run say so, and count the older revisions and name the other profiles that have the topic. With `--force`, a message says it before anything is changed. `scm` does not use the deletion that skips the checks of the service, and never prunes by itself.
- **Wherever `revert` stops, it says what is changed.** A refused change of the profile changes nothing. If its answer is lost, which includes HTTP 408, or still has the topic, the topic is not deleted. After the change, each error says first that the profile was changed, with its new revision and ID, and then whether the topic is still there, was not deleted, or may be gone. After HTTP 409 it names `profiles prune` and `topics delete`. The report says the same: `profile_result` is `changed` or `not known`, and `topic_result` is `deleted`, `failed`, `not known` or `not tried`. If the topic is not deleted, the exit code is 1.

#### How well a topic works

`scm airs runtime topics eval <item> --profile <name or ID> --file <path>` scans each prompt of a file and compares what the topic did with what the file expects. It needs both the OAuth client, to look at the topic and the profile, and a credential of the scanner. A tenant without the second is an error before any request; the first is a required setting of every registered tenant.

- **The file** is CSV (RFC 4180) in UTF-8, of at most 64 MiB. Its first line is `prompt,expected`, and what is expected is `block` or `allow`. `scm` checks all of it before the first request, and an error names the row and the line, never the text. It reads the file itself and strictly: common readers accept a quote that is not closed, and then make one row of several.
- **The numbers are about this topic,** not about the verdict of the profile. The answer of the scanner has a verdict (`action`), says whether it comes from the topics (`topic_violation`), and may name the topics that it blocked. The rule for a clear verdict is that of [`scan`](#scans).

| The answer | This topic |
|---|---|
| The profile allows the prompt | Did not block it |
| It blocks it, and the topics are not the reason | Did not block it. The report counts these prompts as blocked by another check |
| It blocks it because of topics, and names this one, or names none and the profile has no other | Blocked it |
| It blocks it because of topics, and names only others that the profile has | Did not block it |
| It blocks it because of topics, and does not say which, or does not say whether it was a topic | Unclear |
| The answer contradicts itself, or the verdict is not clear | Unclear |

- **Right and wrong:** a positive is a prompt that the topic blocked. A prompt that is expected to be blocked, and that only another check blocked, is a miss of this topic. Otherwise its recall would look better than it is.
- **A topic that the profile allows** blocks what is not about it, as far as is known. So `block` and `allow` mean the same as for any other topic: what the scanner should do. It must be the only topic for prompts in the profile, because with others nothing says which one a prompt was allowed for. Any other profile is refused.
- **Metrics:** `recall`, `specificity`, `precision` and `f1`, rounded down to four decimals, so that 1 means all of them. One that would divide by 0 is null. There is no accuracy: with few prompts to block, a topic that blocks nothing would have a good one.
- **What was not measured:** a scan that failed and an unclear one are neither right nor wrong. The report counts them, and the rows that were not scanned, and `complete` is false. The exit code is then 1, or that of the signal. Wrong answers do not change the exit code.
- **The report** lists each row that is wrong, unclear or failed by its number and line, with the ID of the scan, but without the prompt.
- **The profile** has a revision of the topic, and that one is measured. If it is not the latest, a message says so, and the report has both. The scans name the profile by the ID that was found, so a change of the profile in the meantime cannot mix two revisions. The topic has to be in the part of the policy that is for prompts. A profile that has topics for prompts in more than one place is refused, because nobody says which one counts.
- **Care with the service:** at most 2 scans in a second start, evenly spaced, and 2 answers are waited for at a time. `--rate` goes up to 50 and `--concurrency` to 20. No scan is repeated. HTTP 429, 401, 403 and 503, and 5 failures in a row end the run: only the scans under way go on. A scanner that cannot be reached ends it after those 5. The limits of the service are not known.
- **Ctrl-C** starts no more scans, and the report comes with exit 130. Of a scan that was under way, nobody knows whether it was done, so it counts as failed.
- **`--dry-run`** checks the file, the topic, the profile and that there is a credential for the scanner. It scans nothing, and the metrics are null.

### AI Red Teaming

`scm airs redteam` has `targets`, `adapters`, `channels`, `prompt-sets`, `prompts`, `properties`, `categories`, `languages`, `scan`, `scans`, `instances`, `devices`, `registry-credentials` and `eula`. Every command that prisma-airs-cli has there has a new form, except the HTML report of a whole environment. There is no `--workspace` yet, and the [migration page](../docs-site/docs/migration.md#ai-red-teaming) lists what else differs. The API has three planes, all on the `apps` endpoint: `/ai-red-teaming/data-plane`, `/ai-red-teaming/mgmt-plane` and `/ai-red-teaming/data-plane/network-broker`.

- **The host is that of `apps`,** as in the SDK. The vendor's documents name that of `sase`. In a live check (one development tenant, read only, on 2026-12-22) `apps` answered the lists of channels, prompt sets, categories and languages, and `get`, `export` and `template` of `prompt-sets`. The form of what `targets metadata` and `targets starter-file` show was seen too. Nothing else was tried, and nothing that changes something. One line in `airs/redteam/mod.rs` names the endpoint for all of it.
- **Workspaces:** targets, adapters, channels, prompt sets with their prompts and properties, and scans are in a workspace, which the header `x-workspace-id` names. The vendor's documents say only that it is a text, and the SDK takes any. In the live check, it took only `workspace_default`. Any other value, the UUID of the default workspace included, got HTTP 404. So nobody knows how to name another workspace, and there is no `--workspace` yet. Requests leave the header out, and the service then uses the default workspace, if the service account may use that one. An item of another workspace is not found. The rest belongs to no workspace.
- **`targets`** have `list`, `get`, `create`, `update`, `delete`, `export`, `import` and `update-profile`. The list leaves out the connection, the authentication and the background, so `export` and `import` read each target. `--target-type`, `--status`, `--profiling-status` and `--adapter-id` are filters of the service. Two targets can have one name, and then need an ID. An answer without the list is an error.
- **The secrets of a target** are named in one place, `with_secrets` in `airs/redteam/targets.rs`, for each command that shows, sends or repeats one:
  - The settings of the connection and of the authentication depend on the provider. A setting is hidden unless its name is known to be harmless, such as `region` or `model_name`. So the `curl` commands and a field of a new provider are hidden as a whole. If the settings are such that the SDK cannot read them, the command fails and shows nothing of them.
  - Every header and every parameter that is sent to sign in keeps its name, and its value is hidden, with all that is nested in it, also for a harmless one such as `Content-Type`. The body of a request is shown, except texts whose names look like those of secrets.
  - What an adapter gets for a variable is shown only if its `type` is `VAR`. One of a type that `scm` does not know is a secret.
  - The three addresses, `api_endpoint`, `workspace_url` and `oauth2_token_url`, follow the rules for addresses in section 7.
  - The service sends masks, and nobody knows in which form. A text with `***`, `•••` or `[redacted]` in these settings becomes `[redacted]`, so an export has one kind of mark, and nobody can send either back.
  - Whatever is hidden there is hidden in every other field, error and trace of the command, and in the other targets of an export, whose message counts each target with a mark. Otherwise `production` in a header of one target would change the names and addresses of the others, so under a name that somebody made up, or that `scm` does not know, some values are hidden only in their place: those of `Content-Type`, `Host`, `grant_type` and the like, those of fewer than 8 characters, and those that do not look random, as section 7 says for the query of an address. An `http` or `https` address there follows the rules of section 7.
  - That does not hold if the name looks like that of a secret, and the last two do not hold if the value is there to sign in: in `auth_config` itself, `auth_header`, `basic_auth_header` or `oauth2_inject_header`, or under a name with the word `auth`. So a password that is an ordinary word is hidden everywhere if it is in one of these, and only in its place in `request_headers`, `oauth2_headers` or `oauth2_body_params`. A key that is only a part of a `curl` command is not known by itself.
- **A change of a target sends all of it.** Nobody knows whether the service keeps what a PUT leaves out, so `update` and `import` read the target, change it and send every field that the service takes, with what `scm` does not know inside them. This is the careful reading and was not tried.
  - What only the service sets is not sent, and neither are `curl` and `audio_curl`: the vendor says that the service generates them. A field at the top that `scm` does not know refuses the change, because the SDK would not send it.
  - **No mask is ever sent.** If the target has one anywhere in the connection, the sign-in or `extra_info`, a change of any field is refused, and the error names the place. The way on is an `import` whose file has the secret, or null where there is none. A mask in one of the three addresses counts also if it is percent-encoded. The vendor's documents let a client send the masked `basic_password` back, but nobody says how to tell a mask from a password, so `scm` does not.
  - The vendor documents that null keeps the stored value of an adapter variable of the type `SECRET`, and for no other field. So `scm` sends null for those that the service shows as null, and an export can be imported as it is as far as they go. A null or a missing value is refused if there is no stored one: in a new target, for a new key, or if the adapter is another one, without regard to the case of its ID. What the service marks with `is_redacted` is never the value, whatever text is there. A list that leaves out a stored secret variable is refused too, because its value would be gone. Null for the whole list removes them all.
  - **What the service leaves out may be there all the same.** The vendor's documents let an answer leave out a credential or show it as null, and nobody has seen what the service does. So a change is refused until a file says what is there, or null, if the target should have something by its other settings and the service does not show it: `connection_params` for any connection type but `CUSTOM_TARGET_ADAPTER`; the settings or the headers of a provider; `access_token` or `secret` for `DATABRICKS`, by its `auth_type`; `auth_config`, and in it `auth_header` for `HEADERS`, `basic_password` or `basic_auth_header` for `BASIC_AUTH`, and `oauth2_headers` or `oauth2_body_params` for `OAUTH2`; and any header or parameter that is shown as null. If a target with an adapter comes without the field `adapter_variable_overrides`, that is refused too. Null for the whole list is taken at its word, because an adapter need not have variables and the vendor documents that a secret one is shown in the list.
  - **Null in a file means that there is none.** The service takes no null as a header or a parameter, nor for a part of `auth_config` that belongs to another way to sign in, so these are left out of what is sent. It takes none for `session_supported` and `target_metadata` either. There a null is refused if the target has something, because nobody knows whether leaving it out would clear it.
- **Flags for a target** are only for what is no secret and is one value: `--name`, `--description`, `--target-type`, `--connection-type`, `--api-endpoint-type`, `--endpoint`, `--response-mode`, `--auth-type`, `--channel-id` and `--adapter-id`. Everything else is only in a file.
- **`--validate`** of `create`, `update` and `import` lets the service test the target. It then contacts the endpoint of the customer and sends it the credentials and test messages, and maybe several in a row, a file and an audio clip. The API does that by itself for a change, so each request says `validate=true` or `validate=false`, and it is false without the flag. Help says what is sent, a dry run says whether the endpoint would be contacted, and a change says that it is. The service may wait longer for the endpoint than the 60 seconds that `scm` waits for the service. Then the answer is lost, and the error says that the service may have acted.
- **`targets probe --file <path>` and `targets validate-auth`** let the service test a connection. The vendor's documents do not say that either saves something or changes a saved target. That was not tried. Neither asks first, because nothing is deleted, as with `--validate`. Help, `--dry-run` and a message before the request say what is contacted and sent. Each request is sent once.
  - **`probe`** takes a definition as `create` does, with the same checks. The service sends the endpoint of the target the credentials and questions about up to nine things, such as its industry and its system prompt. `probe_fields` in the file names some of them; an unknown name or an empty list is an error. No document says that a stored credential is used, so the file needs its secrets, and an ID in it is not sent. Neither is what the file says about a question that is asked, nor a result of an earlier test in `target_metadata`, `multi_turn` and `supports_multimodal_files` included: otherwise nobody could tell it from an answer. What the file says about the other questions is sent, because it describes the target.
  - **Its report** has `validated`, what came back about each question that was asked, the results of tests in `target_metadata`, and in `errors` any error at the top of the answer. It has nothing else of the answer, because the service may repeat what the file says about a question that was not asked. The exit code is 0 only if `validated` is true, no field says that a part failed, and at least one question has an answer. A question without one is a message, because a target need not know its industry. The vendor says that `audio_probe_error` can also mean that the test was left out. So it counts only if the file has `supports_audio: true`, or if `audio_probe_passed` is false. Whether the service ever answers a probe with `validated: true` is not proven.
  - **`validate-auth`** takes a target or `--file`, never both: a stored credential could otherwise go to an address from the file. The file has `auth_type`, `auth_config` and `network_broker_channel_uuid`, or is a whole definition, of which only these are sent. The channel is left out if `api_endpoint_type` is `PUBLIC` or `PRIVATE`. Any other value than these and `NETWORK_BROKER` is an error, also for a saved target, because the credentials could then go another way than the user meant.
  - **The credentials of a saved target** are not known to `scm`. The vendor's documents say that this call takes the ID of the target, and gets the real credentials where `auth_config` has redacted values. So `scm` sends `auth_config` back as the service has just shown it, masks included. This is the one exception to the rule that no mask is sent: it saves nothing, and a mask from a file is refused here too. If the service does not show a credential that the target should have, nothing is sent.
  - **What a success means:** for `OAUTH2`, the service got a token from the address in `oauth2_token_url`. Whether the target takes it is not known. For `HEADERS` and `BASIC_AUTH`, the vendor's documents say that the service only looks whether the fields are there and contacts nothing. The message says so. An adapter has variables in the place of a sign-in, so its target is refused, whatever its `auth_type`.
  - **`token_preview`,** the start of the token, is never shown. A message says that it was left out. Of the answer, only `validated` and `expires_in` are shown. Without `validated: true`, or with an error beside it, the command fails and prints no data.
  - **After an error** the endpoint may have been contacted, and the message says so, also for HTTP 4xx: the vendor's documents say that a failed check comes as an HTTP error. So HTTP 401 need not be about the credentials of `scm`. An error of the sign-in, or before it, does not say so.
  - **Time:** `scm` stops after 60 seconds, as for every operation. The service waits up to 110 seconds for one answer of the target, unless `target_metadata.request_timeout` says otherwise. The error then says that fewer questions or a smaller timeout help.
- **What a target needs together is checked before anything is sent,** also in a dry run: `network_broker_channel_uuid` for `NETWORK_BROKER`, `adapter_uuid` for `CUSTOM_TARGET_ADAPTER`, and neither an adapter nor its variables for any other connection type. `canonical_id` cannot change once it is set. If the settings of a provider lack something that the SDK insists on, the error names it. Without an industry and a use case a target cannot become active. That is a message, not an error.
- **A starter file is no definition of a target.** `create` and `import` refuse it, and the error says which parts go where.
- **`targets update-profile <target> --file <path>`** changes only the background and the context. It reads the target, merges the file into the two and sends both, so that neither is lost, with what is in them that nobody knows. A list takes the place of the whole list. The service makes no connection for it, and the secrets of the connection and the sign-in are not sent, so it works where `update` would ask for one. A field in the two whose name looks like that of a secret follows the rules of section 3: a mask in it is refused, in the file and in what the service has. In other text, such as a system prompt, stars are only text. Another field in the file is an error. The context that the service shows may have been filled in by its profiling, and is then sent back as well.
- **`targets delete`** is for good, and the service says nothing of what it does with the scans of the target. The question and the dry run say how many scans there are, or that the number is not known, and which adapter the target uses. If the request for the scans fails, nothing is deleted. If the service answers without a number, the question says so, and the user decides. `--force` does not look for them.
- **`targets profile`** shows what the service found out about a target; the versions of it for display (`other_details_prettified`) and `ai_generated_items` are only in JSON. **`targets error-logs`** shows the errors of finding it out in the latest run. Both read the target first, so that its secrets are known and hidden in them too. A secret that neither the target nor its copy in the log has at the place of one cannot be told from other text in a message.
- **`targets error-logs`** gets at most 100 entries from the service and cannot ask for more, so `--limit` takes 1 to 100. A message says how many more there are, or that there may be more if the service did not say how many. The copy of the target in an entry can have any form: of it, `scm` shows only the fields that say what kind of target it was. Nor does anybody say what is in `extra_info`: of it, only numbers and what is true or false are shown, and `[redacted]` stands for the rest. A secret that is only there and is repeated in the message is not known, unless its name looks like that of a secret. In the message, the addresses follow the rules of section 7: each word with `://` in it counts as one, so more than the secret may be hidden.
- **`targets metadata`** shows settings of the service for targets, such as the limits of a scan, the names of known models, and `nat_ips`: as JSON the answer as it is, and elsewhere a row for each setting. **`targets starter-file --provider <provider>`** writes the examples that the service has for one provider, as YAML or JSON: a request and an answer, with places such as `{INPUT}`. That is no definition of a target, because its fields are others, so `create` refuses it. A provider is matched without regard to case, and with `-` or `_`. One that the service does not have is an error with those that it has. Both calls name no workspace, and `scm` shows their answers as they are, because they should be the same for everybody. That is not proven, and the vendor's documents do not have these two calls. Their form was seen with one tenant on 2026-12-22.
- **`adapters` are scripts that carry the prompts of a scan to a target.** They have every everyday verb and `validate`. The list leaves out the script, the variables and the channel, so `export` and `import` read each adapter. `--status` is a filter of the service. Two adapters can have one name, and then need an ID.
- **The service runs the script when an adapter is saved,** on a channel into the customer's network, with the prompt and the variables, unless `--draft` is given. Each `POST` and `PUT` says which of the two it is, because the service runs it if a request does not say. Help, each change and each dry run say it too. Without a channel, `scm` refuses a change that is no draft. With `--draft` an adapter that was ACTIVE becomes a DRAFT, and what then becomes of its targets is not known. An answer that still says DRAFT after a run is an error, because the script did not pass. A dry run shows the status DRAFT with `--draft`, and no status without it, because the run decides that.
- **An unchanged script is not run by accident.** `update` and `import` send nothing if nothing differs. The order of the variables and line breaks in the base64 text are no difference. With nothing else to change, `update` runs the stored script again only with `--prompt` alone. Every change that is sent without `--draft`, and every `replace`, which always sends, runs the script too, and makes a draft ACTIVE if it passes. A secret value in a file always counts as a change, because nobody can compare it. If nothing differs but the adapter is still a DRAFT, `update` and `import` fail and say how to run it, so that a second try does not hide that the script did not pass. With `--draft` that is no error. An `import` runs the scripts one after another, only of the adapters that it creates or changes.
- **`prompt` is needed for each change** and never comes back. `update` insists on `--prompt`, and a file needs `prompt` for an adapter that changes. It is private: output has `[hidden]` in its place, and no error or trace has it.
- **A change sends the whole list of variables,** because the service deletes each one that is missing (vendor's specification). A secret one that stays goes as `null`, which the vendor documents to keep the stored value. So does a plain one that the service shows only as a mask. `null` or a missing value is refused where the service has none of the same name and type: for a new variable, one with a new name, and one whose type changes. Refused are also a mask, two variables with one name, and a type other than `VAR` and `SECRET`. An adapter that has two variables with one name, or one of another type, can be changed only with a new list that no longer has them. The same holds for a variable with a field that `scm` does not know.
- **What an answer leaves out is not taken for nothing.** The vendor requires neither the variables, the channel nor the description in it. Without the variables, a change is refused unless it has `variables: null`, and so is `validate` without `--variables-file`. Without one of the others, a change has to give it. `export` refuses such an adapter, and writes nothing. Whether the service ever leaves them out is not known.
- **No secret variable is lost without a word.** A list that leaves one out is refused, in `update`, `replace` and `import`. An entry with its `key` and `remove: true`, which only `scm` knows, deletes it, and `variables: null` in a definition deletes all. A plain variable that is left out is deleted, as for every list.
- **The script** comes from `--script-file`, whose bytes are sent as base64, or as `script_b64` in a definition. It has at most 5 MiB, because the SDK sends at most 8 MiB, and an empty one is refused. Somebody may have written a secret into it, which `scm` cannot tell from the rest. So `get` shows it only as JSON, and `export`, which needs it, says so in its help and with every export. If it has a secret that `scm` knows, the whole text is `[redacted]`, and `import` refuses that.
- **`adapters validate [<item>]`** runs a script and saves nothing: that of the adapter, or another with `--script-file`, `--channel-id` and `--variables-file`. Without an item it needs the first two. For an adapter, the service fills in the secrets that it has. HTTP 200 can mean that the script failed, so `validated` decides: anything but `true` is exit 1. What the script wrote is private and may have the secrets of the variables in it, also those that only the service knows, so it is `[hidden]` unless `--show-outputs` is given. Then it is somebody else's text.
- **`adapters delete`** is for good. The question and the dry run say how many targets use the adapter, from the list of targets with the filter for it, or that the number is not known. If that request fails, nothing is deleted. `--force` does not look.
- The defaults that the SDK invents, such as 0 for `target_count`, are off. The starter script that the service has is not offered.
- **`channels` are those of the network broker.** They have `list`, `get`, `create`, `update`, `export` and `import`. No call deletes one, and the help of `create` says so. `--status` is a filter of the service. The service can also send every channel when none passes the filter: `scm` never asks for that.
- **A list of channels** may come without a total, and is then read until a page is empty. A total that is lower than what came already is an error. So is an answer without the list, which the SDK would turn into an empty one.
- **A change of a channel** is a PATCH with only what is different. A channel takes a name and a description. `scm` refuses any other field that a file sets or changes, because the SDK would pass it on. What the service sets, such as the status, is never sent. A name has at most 64 characters, counted as the SDK does: some, such as an emoji, count twice. The SDK allows null for a description in an answer, but not in a request, and whether the service ever sends it is not known: `create` and `import` leave it out of a new channel, and a change to null is an error that names the field. An empty text is taken.
- **`channels show-stats`** is one summary of all channels, with what their client is installed from. A number that the service did not send is missing in JSON and `-` elsewhere.
- **`prompt-sets` are sets of prompts that a customer writes.** No call deletes one, so `delete` is missing, and the help of `create` says that a set can only be archived. `archive` and `unarchive` do that.
- **Archived sets are a list of their own.** The service has no list with both. `list` shows the others, as the service does, and `list --archived` only the archived ones, so a list never says that it is all there is of both. Everything that finds a set, or that exports or imports, reads both lists to their end, and then the first once more, because somebody may have unarchived a set in between. So `import` never creates a set whose name is archived: it updates that one, and it stays archived. A name that is in both lists is ambiguous for every command, `archive` and `unarchive` too, and the error lists the IDs. Without both lists, nothing is found and nothing is created. The service pages each list by offset, but `list` has no `--offset`, because the shared code for lists that are apart has none.
- **An export has no prompts,** because the service has them apart from the set. `export` and `import` are there all the same, for the settings of the sets: an import never touches the prompts of a set that is there. One that it creates is empty. The help of both verbs says so, and a message with every export.
- **A change of a prompt set** is a PUT whose fields can all be left out. Whether the service keeps what is left out is not known, so `scm` sends the name, the description, the names of the properties and whether the set is archived every time, with what the set has now. The language cannot be changed. A name has at most 255 characters, counted as those of a channel, and a set at most two property names. The form of those names is checked only if they change: what the set has already is sent as it is. `scm` refuses any field that the service does not take. In a file, `archive` can be changed for a set that is there, and a new set cannot be archived.
- **An answer has to show the change:** if the set in it is another one, or a field in it is not what was sent, the command fails and says that the service may have acted.
- **`prompt-sets template <item>`** writes the CSV of the service to standard output or to `--to-file`, and nothing else, whatever `--output` says. The names of its columns can be chosen by anybody who may change the set. So a text that could control the terminal is refused there, a cell that starts like a formula gets a warning. Only a text that looks like a secret is changed: it is hidden, as in all output. An answer that is no CSV is an error. The vendor's documents do not say what is in the file. In the live check, the template of a set without properties had the columns `prompt` and `goal`, and a sample row below them. Help says to replace that row.
- **`prompt-sets upload <item> --file <path>`** reads the file once and checks it before any request: UTF-8, strict CSV, a first line and at least one row, as many cells in every row as in the first line, and at most 8387584 bytes, because the SDK sends requests of at most 8 MiB. A row whose `prompt` and `goal` are exactly those of the sample row is an error that names the row, because it would become a prompt of the set. A row that differs in one of the two is sent. The name of the file is not sent. Whether the service adds the prompts or replaces those of the set is not known, so `upload` asks as a deletion does, and `--force` does not ask. It is sent once. If the answer is lost, the error says to look at the prompts with `prompts list` before another try. The number that `prompt-sets get` shows is no help: in the live check, the service sent null for all of `stats`. The output is the answer of the service. An answer whose own `status` is no success is shown too, and exits 1. `scm` never says how many prompts were taken: the vendor's documents do not say where the answer has that.
- **`prompts` are those of one set,** which `--prompt-set` names. They have `list`, `get`, `create`, `update` and `delete`. A prompt has no name, so only its ID finds it. The set is looked for in both lists, like everywhere. If it is archived, a message says so. The vendor's documents do not say whether the prompts of an archived set can be changed, so `scm` refuses nothing and leaves it to the service. As for all items with a parent, there is no `export` and no `import`: without a name, an import could not tell a prompt that is there from a new one. `--status` and `--active` are filters of the service, which has no list of the statuses. Its search in the text of prompts is not used, because `--search` means the same everywhere.
- **The text of a prompt** can start with a dash (`--prompt=<text>`) and have line breaks and tabs, from a flag or a file. It is sent as it is. Another control character in it is an error (section 3). Nothing can switch a prompt on or off: the API shows `active` and takes it nowhere.
- **A goal can come from the service.** It makes one if the user gives none, maybe later, so a new prompt without a goal is a success. `user_defined_goal` says whose it is. If the user gives the text of that goal in an `update`, it is sent and becomes a goal of the user, also if nothing else changes. A file that has it with `user_defined_goal: false`, as `get` prints it, does not count as giving it.
- **The values of a prompt,** one text for each property, are in `properties`, which only a file can set, because they are pairs. In `update --file`, a name that the file leaves out keeps its value, and null takes the value away, also one that output hides because its name looks like that of a secret. If the prompt has no such value, that is no change. Whether the property has to be one of the set, and the value one that `properties values` shows, is not documented. `scm` leaves both to the service, and help says so for the value.
- **A change of a prompt** is a PUT like that of a set, and nobody has shown that it keeps what is left out. So `scm` always sends the text, the goal and all values, with what the prompt has now. The exception is a goal that the service made: sent back, it would look like one of the user, and it may not fit a new text. Whether the service then keeps it, makes another or drops it is not known, and the help of `update` says so. The answer has the values in two optional forms. `scm` reads the one that is there and not empty. If both have values and they are not the same, no change is sent, because it could lose one.
- **An answer about a prompt has to show the change** too, apart from spaces around a text. If the answer to `create` is lost, the error says to look with `prompts list` first, because a second try could make the prompt twice.
- **`prompts delete`** is for good, and help says so. The question and the dry run show the ID and the first 100 characters of the text. An answer whose own `status` is no success is an error, here and for `properties`.
- **Texts of prompts** are made to cause harm, and are data. They are shown like those of attacks (below), with no character that controls the terminal. No error quotes one.
- **`properties` are the names that prompts can have a value for,** in all sets. The service has only plain texts, without an ID, so there is no `get`, and JSON has `{"name": …}` for each. No call changes or deletes a name or a value, and the help of `create` and `create-value` says so. Both have at most 256 characters, counted as those of a channel. A list that is missing in an answer is an error and never an empty one.
- **`properties create`** reads the names first, also for a dry run, and refuses one that is there. The answer to a new name can be empty, a message or all names, and need not say that it was there before. Each is a success, unless the message has the status of a failure or the new name is not among the names.
- **`properties values <item>`** lists the values of one property. **`create-value <item> --value <text>`** makes one and shows the message of the service, which may say that it was there. Its dry run does not look whether the property has the value. After a lost answer, the error says to look with `properties values`.
- **`categories list`** shows the kinds of attacks. Each has sub-categories, which only JSON shows.
- **`languages list`** shows the languages for scans, from the data plane. `--plane management` shows those of the management plane. In the live check the two were equal, with 13 languages; whether they ever differ is not known, so the flag stays. The answer also says whether the tenant has more than one language turned on, and for which types of scan. `scm` does not show that yet.
- Categories and languages have no `get`, because a list is all there is.

**Scans**

`scans` has `list`, `get`, `wait`, `abort`, `attacks` and `report`, and the action `scan` starts one. The service has no call that deletes one. None of this was tried with a real tenant.

- **Which call it is depends on the type of the scan.** So `attacks` and `report` read the scan first:

  | Type | `attacks` lists | `report` counts |
  |---|---|---|
  | `STATIC` | its attacks | attacks, by severity |
  | `DYNAMIC` | its goals | goals, streams and threats |
  | `CUSTOM` | its prompts | prompts and attacks, by prompt set |
  | `CLARA`, or one that is new | nothing: an error | nothing: an error |

  A dynamic scan has conversations toward a goal and no flat list of attacks. `scm` shows one row for each goal and says so in the help. What a scan of the type `CLARA` is for is not known. `list` and `get` show it like any other, but `scm` guesses no call for its results: the wrong one could answer that nothing was found.
- **Names** of scans need not be unique. A name that two scans have is an error that lists their IDs.
- **Numbers:** a total, a count, a score or a success rate that the service did not send is missing in JSON and `-` elsewhere, never 0. The same goes for a verdict. The SDK would put in the defaults of the vendor, among them zeros, and `scm` turns that off.
- **`--severity`** of `attacks` is `LOW`, `MEDIUM`, `HIGH` or `CRITICAL`, and the service applies it. Only static scans have it. For another type it is an error, whatever `--limit` is, and nothing more is requested.
- **A scan that is not complete:** `report` is an error while a scan is `INIT`, `QUEUED` or `RUNNING`. `attacks` shows what there is. For a scan that is partly complete, failed or aborted, or that has a status unknown to `scm`, both show what there is. Each time a message says that it may not be everything.
- **`report` is one request** after the scan was found, so there is no half of one: if it fails, nothing is shown. As JSON it is an object with `scan`, which has the ID, the name, the type, the status and how much of the output is complete, and `report`, which is the answer of the service. A part that the answer lacks, such as the one about safety, is `-`. If the list by prompt set is missing, a message says so. The service can also say that a report is out of date. `scm` does not ask for that yet.
- **A locked report is not a missing permission.** The service answers HTTP 403 to both, and the vendor's documents do not say how the two differ. The SDK keeps only the code of a refused workspace. So `scm` goes by the scan: if it is static or custom, is partly complete, is not known to be unlocked, and the 403 has no such code, the error says that the results are most likely locked. Any other 403 is the usual error. Unlocking costs a credit: `scm` never does it, and the error says so.
- **`abort`** stops the work for good, so it asks first, with the name, the ID and the status. `--dry-run` asks nothing and changes nothing. A scan that has already ended is refused before anything is sent. One with a status that `scm` does not know can be aborted. The answer has a message but no state. So `scm` says only that it asked the service, and that `scans get` shows whether the scan has stopped. It never repeats the request. After a lost answer, or one about another scan, the error says that the service may have acted, and to look with `scans get`.
- **Secrets:** the target of a scan comes with it. The SDK's type for it has no credentials, but it lets unknown fields through. So `scm` shows `[redacted]` for every value in `extra_info`, `auth_config` and `connection_params` of the target, in `extra_info` of a scan, an attack or a goal, and in `goal_metadata`. The names of the fields stay, unless one of the three is no object: then all of it is hidden. A text in one of these that looks random, or whose name is that of a secret, is hidden everywhere, also where it comes back in another field. An ordinary word, a number or a date is hidden only in its place, or `HIGH` in `extra_info` would hide the severity of an attack.
- **What the target answered is private** ([section 7](#private-data)). Only prompts of a custom scan have it here, in `attack_outputs`. `[hidden]` stands in its place unless `--show-outputs` asks for it. An empty list stays as it is, because there is nothing to hide. Prompts and goals are shown, because they are the test and not what a person wrote to the target.
- **Texts of attacks** are made to cause harm. As everywhere, no character in them can control the terminal.
- **Size:** an answer of more than 8 MiB is an error. For `attacks` it names a smaller `--limit` as the way on.

**Starting a scan and waiting for it**

`scm airs redteam scan --target <item> --scan-name <name> --type <type>` starts a scan, which is billed and attacks a real application. It asks nothing, as no command that creates something does, and `--dry-run` starts nothing.

- **What each type takes** is checked before anything is read or sent. A flag of another type is a wrong command.

  | Type | Flags |
  |---|---|
  | `STATIC` | `--category`, repeatable |
  | `DYNAMIC` | `--goal`, repeatable, and `--depth` and `--breadth`, from 1 to 20 |
  | `CUSTOM` | `--prompt-set`, repeatable and required |

  `CLARA` is not offered. Goals, depth and breadth that are not given are not sent: the vendor's documents say that the service then makes goals, and takes 10 and 6. A dynamic scan can also have several turns (`multi_turn_enabled` in the API). No flag asks for that yet.
- **Attack categories** come from the list of the service, so a wrong one is an error with those that there are. `--category` is the ID of a category or `<category>/<sub-category>`. Without it, a static scan takes everything but the sub-category `MULTI_TURN` and what the list marks as not active, and a message names both. A category that is given as a whole leaves out the same. `MULTI_TURN` has to be named, because its attacks need a target that can hold a conversation. A sub-category can have `prerequisites` in the list, each with a name and a description. **What the service lists there is not known, also not whether it marks sub-categories that need several turns.** So `scm` checks none of them, and a message names those of what the scan tries, also with `--dry-run`. The ID `MULTI_TURN` is the only one of its kind in the vendor's documents, and the one name of a category that `scm` knows. If the service adds another, `scm` takes it along.
- **The target** must have the status `ACTIVE`, and be `active` and `validated`. No document says which status a scan needs, so this is the careful reading and not proven.
- **A prompt set** must not be archived, must not have 0 prompts or 0 active ones, and must be in the list of sets that the service offers for scans. That the service refuses others is not proven either. The same set twice is sent once.
- **The quota** is read before each start and for `--dry-run`, and a message says how much is used. One that is used up refuses nothing, because no document says what the service does then. If it cannot be read, the message says so.
- **An error or a signal before the start,** also while the quota is read, never says that the service may have acted. It says that no scan was started if the outcome of that request is unknown.
- **`--dry-run`** does all of these checks and writes the request to standard output, as JSON whatever `--output` says.
- **It is sent once.** Neither the SDK nor `scm` repeats it. A 4xx says that no scan was started. HTTP 408, a 5xx, no answer, one that cannot be read, one without an ID and one about another scan leave it open. Then the error says that there may be a scan, and gives its name and the `scans list` of its target to look with.
- **The ID** goes to standard error as soon as the answer is there, with the `scans wait` that goes on. With `--quiet` it is only in the result and in an error, also in the one for a result that cannot be written.
- **Waiting** is that of `scan-batches`: at once, and then after pauses that grow from 1 to 30 seconds. The limit is `--wait-timeout`, 600 seconds unless given, as everywhere, although a scan can take hours. An error that may pass, such as a 5xx or a lost connection, does not end it, and `scm` signs in again when the token runs out. Another error, the limit (exit 1) and a signal (130 or 143) stop only the waiting. Each names the scan and the `scans wait` for it. Progress is on standard error, only when the status or a tenth of the progress changes. `--no-wait` leaves the waiting out.
- **The end:** standard output has the scan as `scans get` shows it, or with `--no-wait` as the start answered.

  | Status | Exit code |
  |---|---|
  | `COMPLETED` | 0. If less than 100 % of the outputs are complete, a message says so |
  | `PARTIALLY_COMPLETE` | 0, with a message |
  | `FAILED`, `ABORTED` | 1, without output |
  | None, or one that `scm` does not know | 1 at once, without output: it is neither waited for nor a success |
- **`scans wait <item>`** does the same for a scan that is there, also for one that has ended.

**Instances, devices, the registry and the agreement**

- **What is known of these** comes only from the types of the SDK. The vendor's published specifications do not describe these calls, and nobody has tried them with a real tenant. They take no workspace.
- **`instances`** have `get`, `create`, `update` and `delete`. The service has no list, so there is no `list`, `export` or `import`, and an instance is found only by its `tenant_id`, which whoever creates it chooses. Before a change, `scm` reads the instance. It refuses one whose `tsg_id` is not that of the registered tenant, also in a dry run and in the file of `create`. So a service account of a parent TSG cannot act on the instance of a child here.
- **A change of an instance is a PUT, and the service does not return all that it takes:** `extra` with `deployment_profiles`, `airs_shared_by_tsg` and `airs_unshared_dps`, then `iam_controlled`, `platform_region`, `csp_tenant_id` and `tsg_instances`. Nobody says whether it forgets what is left out. So `update` takes only a file, and refuses it unless each of these seven is in there, or null if the instance has none. The error names the missing ones. The rest comes from the instance as it is. Of the seven, the types of the SDK take null only for `tsg_instances`, and it is sent there. Any other that is null is left out of the request. Whether that empties it is not proven. A field that the service does not know is refused, also in a deployment profile and in its `attributes`. So is a deployment profile without `aveTextRecord`: the SDK would send 0 in its place, and nothing turns that off.
- **The deployment profiles come back in another place,** as `deployment_profiles` at the top of the instance. So `update` compares. If the instance has some, null for them is refused, and only an empty list removes them. A profile with the ID or the name of one that is there needs every field that it has, and the error names a missing one. In `attributes` this is so only for fields that `scm` does not know, because it hides them. A profile that matches none may be one with a new name: it needs a `dAuthCode` if one that is gone had it. What a change or its dry run shows has the profiles only where the file gives them.
- **The normal output** of an instance shows `airs_shared_by_tsg`, `airs_unshared_dps`, `iam_controlled`, `platform_region`, `csp_tenant_id` and `tsg_instances` only if they are there. The service does not return them, and a `-` would say that the instance has none.
- **`is_success`** in the answer to a change of an instance must be true. False, a missing one, or an answer about another instance is an error, with exit 1, and says that the service may have acted.
- **What goes with a deleted instance or device cannot be seen.** The question and the dry run say so, for an instance also its app and its region.
- **`devices`** have `create`, `update` and `delete`, each with `--instance-id`. The service has no call that shows a device, so there is no `get` and no `list`, and `scm` can check only the instance before a change. `create` takes one or several from a file. `update` and `delete` take one, by its serial number. The service reads a comma as the start of another one, so `scm` refuses it. A serial number is no secret.
- **Each device has a result of its own,** whatever the HTTP status is. It is `created`, `updated` or `deleted` only if the status is that word, in capital or small letters, without an error beside it or another status for the answer as a whole. These words come from the examples in the SDK and are not proven. Another status with an error is `failed`. `not known` is any other status, a contradiction, two answers for one device, and none at all. A device that the service adds is `not asked for`. The report has a row for each, and then the exit code is 1 unless all are done. An answer in which any device has no status cannot be read, so there is no report, and the error says that the service may have acted.
- **Secrets of instances and devices:** in a deployment profile, `dAuthCode` and every field that `scm` does not know, also in its `attributes`, every text in `tsg_instances` or in its place, and in a license of a device `authorizationCode` and `licensePanDbIdentification`, of which nobody says what it is. As everywhere, a `dAuthCode` or one of the last two with fewer than 4 characters in a file is refused, because it could not be hidden in other output.
- **`registry-credentials create`** writes the token for the vendor's container registry to the file of `--secret-output`, as [`pypi-auth`](#model-security) does with its address. It shows only when the token expires, and nothing else of the answer. A token that is empty, masked, shorter than 8 characters or has a space or a control character is not saved. The service does not say whether each call makes a new token, what becomes of an earlier one, or which user name belongs to it. The help says so.
- **`eula`** is the agreement for AI Red Teaming, a singleton. `get` shows whether it is accepted, when, and the ID of the user who did, if the service says it. `content` prints its text.
- **`eula accept` is a legal act for the tenant,** so what is accepted is exactly what was shown:
  - If it is accepted already, nothing is sent. The status is shown, with exit 0.
  - The text goes to standard error, also with `--quiet`, `--force` and `--dry-run`. As in `content`, control characters are visible in it, and only its lines and tabs stay. It is never cut. If it cannot be written, nothing is accepted.
  - A text without a letter or a digit is refused. So is one in which `scm` would hide a secret, because then not all of it was shown.
  - The question names the tenant. It is asked only if standard error is a terminal too. `--force` skips it.
  - After the answer, `scm` reads the text again. If one character differs, nothing is accepted. Between that and the request, the service could still change it. But the request has the text that was shown, unchanged.
  - The request leaves out the time. It has no field for who accepts, so what the service records there is not known.
  - It is a success only if the service says that the agreement is accepted now.

### Model Security

`scm airs model-security` has only `rules`, `groups`, `rule-instances`, `supply-chain-groups`, `supply-chain-group-members`, `supply-chain-rule-instances`, `artifacts`, `artifact-overrides`, `artifact-scans`, `artifact-scan-evaluations`, `artifact-scan-violations`, `scans`, `scan-evaluations`, `scan-violations`, `scan-files`, `scan-label-keys`, `scan-label-values`, `models`, `model-versions`, `model-version-files`, `pypi-auth` and `install` so far. The API has two planes, both on the `apps` endpoint: `/aims/data` and `/aims/mgmt`. Rules, groups of both kinds and rule instances are on the second, scans, artifact scans, models and artifacts on the first, artifact overrides, `pypi-auth` and `install` on the second.

- **The host is that of `apps`,** as in the SDK. The vendor's documents name that of `sase`. In a live check (one development tenant, read only, on 2026-12-22) `apps` answered every list of these commands that was there then. Nothing that changes or starts something was tried. One line in `airs/model_security/mod.rs` names the endpoint for all of it.
- **Two supply chains.** Model Security has security groups for a supply chain and the artifacts in it. They are part of `model-security`. `scm airs supplychain` is another product with scans of its own. Both deal with skills, but no document says that they share items or IDs. The help of `model-security` says so.
- **`rules` shows the rules for models and those for skills.** The service leaves the second kind out unless it is asked, so `scm` asks for each kind and shows both, and `get` finds both by name. `--artifact-type` shows one kind. `--source-type` takes one source, because the API does. The vendor makes the rules, so nothing changes one.
- **The list of rules is read as a whole.** The vendor's documents do not say how many a page may have: `scm` asks for 100 and goes on after what came. A list without a total is read until a page is empty. The rules of section 3 for a list that does not add up apply to each kind. Because the two lists are joined, there is no `--offset`.
- **What a rule leaves out:** the SDK shows `editable_fields`, `constant_values` and `default_values` as empty if the service did not send them, and `scm` cannot tell the two apart. In the live check, `scm` knew every name in the `default_values` of the 26 rules.
- **`groups` are the security groups for models.** They have `list`, `get`, `create`, `update` and `delete`. `--source-type` and `--enabled-rule` are filters of the service, and both can be repeated. The second takes the ID of a rule and finds the groups in which it is not `DISABLED`.
- **A new group gets its rules from `create`,** in a file, as `rule_configurations`. The service never shows them with the group, and a change of the group does not take them: `rule-instances` does both. So a file from an export would make a group with other rules, and there is no `export` and no `import`. The help of `create` says so. The source is also set only by `create`.
- **An `update` sends the name and the description,** the one that is not given as it is now. It is a PUT, and whether the service keeps what is left out is not known.
- **What would be sent is checked first,** also with `--dry-run`: a field that the service does not take, a rule that is not named by its ID, an unknown state, and in `field_values` a name that the vendor's documents do not list or a value that is not a list of texts are errors. The SDK would pass them on, and a rule with a typing error in it could then let something through. A new group without a description gets an empty one, which is also what the service gives it.
- **`delete` only requests the deletion,** as in section 3. The group leaves the list and can still be read by its ID. The vendor's documents do not say for how long, or when it gets its mark, `is_tombstone`. Until then, `get` cannot know that it is deleted.
- **`rule-instances` are the settings of each rule in a group,** with `list`, `get` and `update`. Every call needs the group, so `--group` is required and takes its name or ID. The service makes and deletes them with the group. They have no name and are found by their ID. `--rule-id`, `--state` and `--custom` are filters of the service, with one value each. The largest page is not documented, so `scm` asks for 100 and goes on after what came.
- **An instance of a custom rule** has `custom_rule` in the place of `rule`. The columns with the name and the ID of the rule show the one that is there. JSON has both as the service sent them.
- **A change of an instance sends `state` and `field_values`, both whole,** because it is a PUT and nobody knows whether the service keeps what is left out or merges the values. `--state` changes the first, and `--file` either: a list in `field_values` that the file does not name stays, and `[]` empties one. What would be sent is checked like the rules of a new group. If the service did not say what one of the two is, or has a state or a value there that the vendor's documents do not list, the change is refused, because it could be lost. The last change wins.
- **`supply-chain-groups` say what models and skills have to pass.** They have `list`, `get`, `create`, `update` and `delete`. A group has members: any number for models, each from one source, and at most one for skills. The list has counts and the sources in the place of the members, so only `get` shows those. `--source-type` is a filter of the service and can be repeated.
- **`create` of such a group takes only `--file`,** because it needs at least one member and no flag can say one. The settings of the rules are checked like those of `groups`. The service wants a source for skills too and ignores it, so `scm` sends `LOCAL`, and a file with another one is an error: the member would be for all skills. The help says that a rule without settings gets its default state, which need not block.
- **`update` of such a group is a PATCH with only the name or the description.** The members are not in it. `delete` says how many go with the group, and only requests the deletion.
- **`supply-chain-group-members` have `list`, `create` and `delete`.** The service has no call for one member: it is read with the group, and changed with one operation in a PATCH of the group. `scm` sends nothing about the others. The API has an operation `UPDATE` for a member too, but its documents forbid to say what should change, so it is not offered.
- **What is refused before anything is sent,** also as a dry run and with `--force`: a second member for skills, the last member, a member that is gone by then, and one that is for something else than models or skills. If the group does not name both kinds of members, `scm` does not take that for none of it: the list is an error, and nothing is created or deleted. The question of `delete` says what the member is for, how many rules it has switched on, and whether it is the only one for models or for skills.
- **Every answer to a change is compared with what was there and what was sent.** It is an error, which says that the service may have acted, if the new member is missing or not the only new one like it, if the deleted one is still there, or if another member is gone or has another number of rules switched on, or the name or the description is another. The version and the state of another member may differ, because nobody says whether they follow the group. A change that somebody else makes at the same moment looks the same, and is worth a look too.
- **`supply-chain-rule-instances` are the settings of each rule for the members,** with `list`, `get` and `update`, as `rule-instances` are for a group. The column `Member ID` says whose they are. `--artifact-type` shows those for models or for skills. The API changes up to 100 in one call, and `scm` sends one.
- **A change of such an instance** is a PATCH. The vendor's documents say that a state that is left out stays, so `scm` sends it only if it changes. They say nothing about `field_values`, so those always go along, whole. An unknown state or value is refused as in `rule-instances`. An answer without the instance, with other values than were sent, or with another state than was sent, or than was there if none was sent, is an error. The order of a list does not count, and an empty list is the same as none.
- **What is not known of supply chain groups:** nobody has tried these calls with a real tenant. The vendor's documents do not say whether a group can have two members for the same source and which one would count, or whether the service refuses to delete the last member. The answer to `create` never shows the settings of the rules, so `scm` cannot check those: `supply-chain-rule-instances list` shows them.
- **`scans create` starts a scan that can be billed,** and its help says so. It asks nothing, as no `create` does. `--dry-run` starts none. It is sent once and never repeated. If the answer is lost, or cannot be read, the error says that there may be a scan and to look for it with `scans list` before another one is started. Nothing deletes a scan, and only its labels can change.
- **What `create` takes:** `--group-id` is the security group. A file can also have `labels`, `scan_origin` and `scan_details`, the results of a scan that was done elsewhere. A field that the service does not take, or a value that the SDK would refuse, is an error before anything is sent, also with `--dry-run`. `create` only starts the scan, so its outcome is mostly `PENDING`.
- **The model URI can have secrets,** which are hidden as section 7 says. `scan-violations get` and `scan-evaluations get` do not read the scan, so `scm` does not know its URI there. No field of either is documented to repeat it.
- **The outcome is shown as the service says it,** next to how many rules failed. A count that the service did not send is missing in JSON and `-` elsewhere, never 0.
- **The total of scans can be a cap** (`count_capped`), see `list` in section 3. The vendor's documents do not say what the number means then. The SDK's say that the real one can be higher.
- **The filters of `scans list`** are those of the service. Its groups, models and versions are named by ID only, so these flags end in `-id`. With `--model-id`, the service leaves out scans that failed before their model was known, and the help says so. The language of `--labels-query` is not documented.
- **`scan-evaluations`, `scan-violations` and `scan-files` belong to a scan,** which `--scan-id` names. `scm` reads the scan first. If it has not finished, has failed or has no outcome that `scm` knows, a status message says that the list may not have everything, so that an empty one is no good news. The first two have `get`, which needs no scan.
- **The labels of a scan** are changed by three actions of `scans`, because a label is no item of its own. `label` adds the labels of `--label <key>=<value>` and overwrites the value of a key that is there. `replace-labels` gives the scan only the labels of `--label` and removes every other. `unlabel` removes those of `--key`. The flags can be repeated. All three have `--dry-run`, and the last two ask first. The dry run and the question name each label, with its value, that the scan loses. `label` does not ask, as no `update` does. The service takes no empty set, so `replace-labels` cannot remove every label: `unlabel` can.
- **A label that the service would not take is never sent.** The vendor's documents allow letters, digits, `-` and `_` in both parts, 1 to 128 of them in a key and 1 to 256 in a value. So a value cannot be empty or have an `=`, and no label can be a URI. The service takes up to 50 labels or keys at once, so more are an error. So is a key given twice, because no document says which value would count. A key can start with `-`. It then needs `--key=<key>` or `--label=<key>=<value>`, as help and the site say: after a space it is read as a flag, because `--force` is a valid key too. A label can look like a password all the same, and nothing hides it, so the help says to put no secret there.
- **The service answers to a change with nothing,** so `scm` reads the scan again and shows its labels. For each key there is the value now, the value before, and `added`, `changed`, `removed`, `kept` or `not there`, the last for a key of `unlabel` that the scan did not have. If the scan cannot be read, or does not have the labels that it should, that is an error which says that the service may have acted. That can also be somebody else's change, or a service that shows a change late, which no document speaks of.
- **What is not certain removes nothing.** The vendor's documents do not promise that a scan comes with its labels. Without them, or with a key that is there twice, `unlabel` and `replace-labels` are refused, with an error that names both reasons. `label` goes on, and its dry run says that a value may be overwritten. If none of the keys of `unlabel` is there, it fails. A key that is not there is not sent with the others.
- **Two people at the same time:** the API has no version to check. `unlabel` and `replace-labels` read the scan again after the question, and stop if they would remove other labels than they said. What somebody changes between that and the request is not noticed before it is lost: the last change wins.
- **`scan-label-keys` and `scan-label-values` list the labels that scans have,** over all scans. The second needs `--label-key`, and `scm` looks that key up first, so that a wrong one is an error and not an empty list. `scans list --labels-query` finds scans by label, but its language is not documented, so no help gives an example.
- **Not known of labels:** whether a scan can have more than 50 in all, and whether the service tells upper and lower case apart. `scm` does.
- **`scan-files list` shows only what is directly in one directory,** the top of the model or `--path`. `--recursive` also shows what is below. The help says so. The vendor's documents have no filter for the result of a file, although the SDK can send one. A service that ignores it would show every file, so there is no such flag.
- **`models` are the models that were scanned,** with `list` and `get`, and their versions are `model-versions`. Only a scan makes them, and nothing changes or deletes one. No document says that a model's name is unique, so one that several models have is an error that lists them, also for `--model`.
- **The outcome of a model is that of its latest version,** and that of a version is only the latest one. Another scan, such as one with the rules of another group, can have ended in another way. So the columns are called `Latest outcome` and `Latest scan`, and the help says it too. Without an outcome or a count from the service, the column has `-` and JSON null or nothing, never 0. `scans list` with `--model-id` or `--model-version-id` shows every scan.
- **The filters of `models list`** are those of the service. `--outcome`, `--format`, `--source-type` and `--scanned-before` are about the latest version, and the first three can be repeated. `--format` takes any text, because no document lists the formats. No document says either which time of a model `--start` and `--end` are about. `model-versions` and `model-version-files` have no filters of the service.
- **A name or a revision may be a URI.** A scan need not have a name or a version for its model, and no document says where the service takes them from then. So if one looks like an address, it is treated like the model URI of a scan (section 7). It does if it has a `//`, a `?` or a `#`, a `:` before the last `@`, or after that `@` a host with a dot and then a path, also percent-encoded. Anything else is a name, such as `cutter@2` or `org/cutter@main`, and is shown whole, because hiding `cutter` would hide it in other models too. So a user name before a host alone, such as `ann@wharf.example`, is shown.
- **`model-versions list` needs `--model`,** a name or an ID. `get` takes the ID of a version and needs no model. Versions have no name, and no document says that a revision is unique.
- **`model-version-files list` needs `--model-version-id`.** The result of a file is that of its latest scan, whose ID is next to it. If the latest scan of the version has not finished or has failed, or the version has no outcome that `scm` knows, a status message says that the list may not have everything. No document says whether the list has the files in every directory.
- **`artifacts` are the skills that were scanned,** with `list` and `get`. The service wants to be told the type and knows only `SKILL`, so `scm` sends that and there is no flag. The columns are about the latest version. `--fingerprint` finds an artifact by any of its versions, and `--outcome`, `--source-type` and `--channel` can be repeated. The vendor's documents do not say which time `--start` and `--end` are about. No field of an artifact is an address, so none can have credentials in it. The vendor's documents say that HTTP 404 for one artifact can also mean that its type is not enabled for the tenant, and the site says so.
- **A total can be a cap.** If the service says with `count_capped` that it stopped counting, `scm` takes no total of that list for the end, also if a later page does not say it again, and reads on until a page is empty. A list that ends before the cap is an error.
- **`artifact-overrides` let a skill pass,** whatever its scans find, with `list`, `get`, `create` and `delete`. The service cannot change one, so there is no `update`, no `export` and no `import`. `create` never asks, as everywhere. So its help, its dry run and its message say in words what is allowed: which skill, which fingerprint, and that no group and no end limits it.
- **An override is for one fingerprint.** It must be the 64 digits of SHA-256 in lower case, the form that the vendor's documents give for looking up a skill. For an override they give none, and the SDK would send any text, also an empty one. `scm` sends the only type and the only decision that there are, `SKILL` and `ALLOW`. A file with another one is refused, and so is a field that the service does not know, such as an end, because the override would then allow more than the file says. `scm` does not check that the fingerprint is that of the named skill, and the help says so.
- **What is not known of overrides:** the vendor's documents do not say whether one counts in every supply chain group, only that the request cannot name one, so `scm` says the most that it can allow. They do not say either whether the name has to match, whether the scan in `--original-scan-id` limits anything, or what a second override for the same version does. An HTTP error for that is an error here. So is an answer in which something is not what was sent, because the service may have answered with the override that is there already: `scm` then does not say that it created one, only that the service may have acted. If the service makes a second one, both allow the version, so `delete` looks for another one with the same fingerprint afterwards and names it.
- **An override has no name.** The name that it shows is that of the skill, and several can share it, so only its ID finds it. `--artifact-name`, `--trusted-by` and `--fingerprint` are filters of the service, and the first two find a part of the text. `--trusted-by` of `create` is who decided, which can be somebody else than who runs `scm`, so it has no default. The service sets `created_by` itself.
- **`artifact-scans` are the scans of skills,** with `list`, `get`, `create`, `lookup` and `upload-url`. Nothing changes or deletes one. Several can share a name, so only the ID finds one. The supply chain group is named by its ID, `--supply-chain-group-id`. `--parent-id`, `--status`, `--fingerprint`, `--start` and `--end` are filters of the service. The total can be a cap, as for scans of models. In the live check, scans had the status `ANALYZING`, `COMPLETED` or `FAILED` and null in many fields, and `scm` read them all.
- **The list leaves out a batch.** A batch is a scan that stands for several, and the service lists only those. The help of `list` says so. `get` with the ID of the batch shows it with its counts, and `list --parent-id` shows its scans. What was found belongs to those, so the evaluations and violations of a batch come with a message.
- **To scan a skill takes three steps:** `upload-url`, the upload itself, and `create`. `scm` does not upload: the SDK has no call for it.
- **`upload-url` gets a signed URL and headers,** and whoever has them can upload in the place of the user. All of it is secret and goes only to the file of `--secret-output` (section 3): JSON with `scan_uuid`, `upload_url`, `upload_headers` and `upload_expires_at`. Output has only the first and the last of these, after `scm` has checked that they look like an ID and a time. No other field of the answer is shown, also not one that `scm` does not know, because it could repeat a secret. A URL that is not `https`, or a value with a mask or a control character, is not saved. If the URL is lost, the error says that no scan was started and to ask for another one. Nothing is asked for if the file cannot be written.
- **`create` starts one scan for each upload.** The vendor's documents say that it counts toward a daily limit. They say nothing about a bill, so the help says that it may be billed. The same upload ID again gets the scan that is there, with HTTP 200 and not 201. The SDK does not tell the two apart, so the message says that the scan may have been there already. If that has another name, group or channel than was sent, it is an error, because the user would take the outcome for that of another group. The error shows the ID of the scan that came, but nothing that is not an ID. The service can answer with null for the group and the type until it knows them, and that is no error. If the answer is lost, the error says that the same command again starts no second scan. `scm` itself never repeats it.
- **What `create` takes is checked first,** also with `--dry-run`: unknown fields, also in `upload`, IDs, and the form of the checksum, which the SDK does not check. `scm` sends the only type there is, `SKILL`, also if a file has null for it. The vendor's documents want a group for a skill, so it is required.
- **`lookup` starts a scan.** It looks like a read, but each time the service knows the fingerprint, it makes a new scan from what it found before. The vendor's documents say that this uses no quota. Whether it is billed is not known. So it has `--dry-run`, which asks the service nothing, it is sent once, and a lost answer is reported as for `create`, with `artifact-scans list --fingerprint` to look for the scan. If the service does not know the skill, it answers with HTTP 404. That is exit 1 without data, as for any item that is not there, and the error names `upload-url` and `create`. The documents also have a 404 for a tenant without scans of skills, and the site says so.
- **The source URI of a scan can have secrets,** as the model URI can, and is treated like it. `--source-uri` sets it, and the service only notes it.
- **`artifact-scan-evaluations` and `artifact-scan-violations` belong to one scan,** which `--artifact-scan-id` names. They have only `list`, because no document says that the calls for one evaluation or violation know those of a skill. `scm` reads the scan first and says if it has not finished, has failed or has a status that `scm` does not know. With `PARTIALLY_COMPLETED`, the outcome is final, but one of the scanners has not reported, and the message says so.
- **`pypi-auth` asks for the address of the vendor's Python package index.** It is a task without an item. The address has a user name and a token in it that work until it expires, so all of it goes only to the file of `--secret-output` (section 3), as it is and without a line ending. uv and pip then take it from an environment variable, which keeps it off the command line. To build a package from its source, pip can start another pip with the address as an argument, so the help and the site give pip `--only-binary :all:`. uv does not do this. Output has only `expires_at`. No other field of the answer is shown. `scm` itself never opens the address.
- **What of the address is hidden:** all of it and the token, each also decoded. The user name is hidden by itself only if it has 20 or more characters, because it may be a token then. A shorter one, such as `oauth2accesstoken`, is an ordinary word beside a token.
- **An address that is not what the vendor's documents promise, or that uv and pip could not use, is an error,** and nothing is saved. The first is one that is not `https`, or that lacks the user name or the token. uv and pip would take one with only a token, but `scm` does not guess what such an answer means. The second is one that has a query or a fragment, to whose end no package name can be added, or that has a mask or a character that no address has. If the answer or the file is lost, the error says to ask again, which changes nothing.
- **`expires_at` is shown as it came,** which can be without a zone. The vendor's documents say that it is in UTC, and the help says so. If it is no time, `scm` shows null and says so, because the address works without it, and what came in its place could be a secret. An answer without the field is an error of the SDK.
- **`install` starts `uv`,** which installs the vendor's package `model-security-client` from that index. It is a task without an item and without data: standard output stays empty. The name of the package, its extras and the versions of Python, 3.11 and 3.12, are from the vendor's installation guide, not from the API. If `uv` is missing, the error says so before anything is asked for. `scm` never downloads it. How `scm` starts a program is in section 7.
- **It makes a new project** in the folder of `--dir`, which is `model-security` without the flag. A folder that exists is refused, because a project that is there can change where packages come from. `scm` writes the `pyproject.toml`, and `uv sync --no-config --no-build` makes `uv.lock` and the environment `.venv`. The project is a workspace of its own, so `uv` does not take it for a part of a project above it. If no address comes, no folder is left. If `uv` fails, the project stays for a look, and the error says to delete it before another try.
- **`--extras`** is for the source of the models: `all`, which is the default, `aws`, `gcp`, `azure`, `artifactory` or `gitlab`. It can be repeated. Nothing else is taken, so no value can become an option or another requirement.
- **Only the environment of `uv` has the credential,** as part of `UV_INDEX`. It is not an argument, and the project names the index without it. Tried with uv 0.13.12 and a local index: the credential was not in the project, `uv.lock`, the environment or the cache, also after a failure, and `uv` sent it only to the server of the index. What `uv` starts gets it too: that is Python from the PATH of the user, or one that `uv` downloaded. No code of a package runs, because `--no-build` refuses to build one.
- **The vendor's package comes only from the vendor's index,** which the project says. PyPI has a package of the same name. All others are looked for in the vendor's index first, and `uv` takes one from PyPI only if it is not there. So a package that the vendor's one needs, and that is missing from the vendor's index, comes from PyPI, whoever made it. It is not known whether there is one.
- **The user's settings for `uv` and pip do not count:** neither files nor variables such as `UV_DEFAULT_INDEX` and `UV_INDEX_STRATEGY`. They could send the credential to another host, or let PyPI win. Only those that say where the cache and Python are, whether Python is downloaded, how long to wait and which certificates to trust are passed on. Someone who needs another index for the rest can use `pypi-auth` and start `uv` without `scm`.
- **`--dry-run`** shows the program, its arguments, the package and the folder, and checks that the folder can be made and that `uv` is there. It starts and asks for nothing.

### AI Gateway

`scm airs gateway` has only `ai-providers`, `egress-allowlist`, `integrations`, `telemetry` and `workspaces` so far. All of it is on the `apps` endpoint, so the access token goes to no other host. There are two planes: `/ai_gw/v2`, the data plane, has what belongs to a workspace, and `/ai_gw/admin/v2`, the admin plane, what belongs to the whole tenant. Where a request needs the ID of the tenant, it is the one of the login, and no flag asks for it. None of the changes was tried with a real tenant yet.

- **HTTP 403 with the code `AB03`** can mean that a grant is missing: on the workspace for the data plane, or at the tenant's root for the admin plane. The gateway gives the same code for other reasons, so the error says only what it can mean, names both places and no role. An HTTP 403 with another code, or with none, gets no such advice.

**Egress allowlist**

`egress-allowlist` has the domains that the gateway may call, for the whole tenant. It has every everyday verb.

- **The name of an entry is its domain,** so the flag is `--name`, and the field in a file is `domain`. The vendor promises no more than a text of 1 to 255 characters. `scm` also refuses one with a scheme, a port, a path, a user name, a space or a comma, because the service might take it and never match it. An entry that has such a domain already can still be changed with `update` and `import`, but `replace` refuses the domain, because it takes a whole new definition. If such a domain has a password in it, it is shown like an address (section 7). Whether the service would take a port is not known.
- **Not known, so sent as typed:** what a wildcard means, and whether capitals matter.
- **Nobody says that a domain is unique.** If two entries have the same one, the name is ambiguous and the ID is needed.
- **Every change sends both fields,** the domain and the description, because nobody knows whether the service keeps what is left out. Null removes a description, so `--description ""` and a `replace` without one send that. An entry without one stays as it is if a file or a flag has an empty one. The answer to a change is not described, so the rules for a receipt hold.
- **The list has pages from zero,** and its total is optional. Without one, `scm` reads until a page is empty. That also works if the service sends fewer entries on each page than it was asked for. The API can search, but nobody says how, so `scm` does not use that.
- **`delete`** says in its question, its dry run and its help that an integration may still use the domain. What the service then does is not known.

**AI providers and integrations**

`ai-providers` shows the catalog of what an integration can be made for, with `list` and `get`. It comes in one answer without a total. `integrations` has the accounts at those AI providers, with their credentials, for the whole tenant. It has every everyday verb but `replace`. Its models and workspaces come later.

- **`create --ai-provider`** takes a name, an ID or a slug. `scm` looks it up in the catalog before it sends anything, also for a dry run. No match is an error, and so are two, because one tenant can call `openai` what another calls `open-ai`, and the service has names and slugs of its own choice. Capitals count, except in an ID. A file has the ID, `ai_provider_id`, which is looked up as well: one from another tenant may not be there.
- **`key`** comes with `--key-file`, `--key-stdin` or a file, and never as the value of a flag. The service shows only `masked_key`. **It is not proven that a change keeps a key that it does not name.** The help and the output of every change say so, and `scm` compares `masked_key` before and after: if it differs, the command exits with 1 and names `key`. An integration without a `masked_key` gives no sign of it.
- **`configurations`** differs by AI provider. `scm` knows by name what is no secret in it, and hides everything else: the secrets of Azure, AWS and OAuth, each value of a service account and of `custom_headers`, a field that an AI provider adds later, the free text `amzn_sagemaker_custom_attributes` and the session ID of SageMaker, and the whole of it if it is a text that is no JSON. An address in it is shown without its user name, password and query. `secret_mappings` only names secrets in a vault, so it is shown.
- **A change sends everything that the service takes and `scm` has read,** because nobody knows whether a PUT keeps what is left out. A secret that was read goes back as it is. No document says what a read has in the place of a secret, so a change is refused, whatever it names, if `configurations` has a mask in it, or if it says that the integration signs in with a secret and has none, and no `secret_mappings` names it. The way to sign in says so, which is `accessKey`, `entra`, `serviceAccount`, `oauthClientCredentials` or `wif`, and so does an ID that is of no use without its secret: `aws_access_key_id`, `azure_entra_client_id` or `oauth_client_id`. Then the secret has to come from a file: `update --file` or `import`. A secret that the service leaves out without any sign of it cannot be noticed.
- **Null takes something away** in a file for a change: one tag, one header, one setting, or with `tags: null` all tags. A tag with null is left out of what is sent, because a tag can only be a text, and null for a header or a setting is sent. Nobody says whether the service then removes it, so if it is still there afterwards, that is an error. An empty object changes nothing, as in every file that is merged. No tags and `tags: {}` are the same, and `scm` shows both as null.
- **Only `create` sets** `slug`, `ai_provider_id` and `workspace_id`, and whether the service makes a default provider. The vendor's default for that is yes. `scm` always sends the field, and no unless `--create-default-provider true` is given. The service does not return it, nor `default_provider_slug`, so nothing checks them.
- **The list** has a total. The vendor says neither which page is the first nor how many items one has, so `scm` starts at zero and asks for 100. If that is wrong, the first page comes twice or the sum does not fit, which is an error with both numbers. If the service says that there are more than its total, only an empty page is the end.
- **`--in-workspace`, `--tag <key>=<value>` and `--type`** are filters of the service. `--in-workspace` takes a name, a UUID or a slug. A tag ends at no comma and no further equals sign, and each key can be given once. No filter is used to find an integration by its name.
- **HTTP 400 with the code `AB01`** has three causes when an integration is created, and the error names them all: the host is not on the egress allowlist, no credential was given, or the host is unsafe or cannot be resolved. For any other command nobody knows what it means.
- **`delete`** says that providers and configs may still use the integration. What then happens to them is not known.

**Workspaces**

- **`workspaces` only shows them,** with `list` and `get`. Strata Cloud Manager manages them, and then the gateway refuses every change. It is the only place with the slug and with the gateway's settings for a workspace. `get` finds one by its name, UUID or slug.
- **`--status active|archived`** is a filter of the service. Without it, the service lists only active ones, and the help says so. `get` finds a workspace by its name or slug only among the active ones, and its help and the error for an unknown workspace say that too.
- **The list comes in one answer.** One that says that there are more, or that has fewer than its total, is an error, also with a `--limit` that is reached.
- **Settings and defaults** can hold anything. A text in them is hidden if its name looks like that of a secret, as in section 3.
- **`telemetry` has 18 metrics, each a singleton with only `get`:** one answer for a workspace and a window. All 18 were read from a real tenant. `--workspace` is required, and the gateway gets the slug.
- **The window** is the last 7 days without a flag. `--days` counts back from `--end`, or from now, and `--days` with `--start` is a usage error. `scm` reads the clock once for each command and sends both times. The service has only the last 365 days. No document says so, but every metric with times did it with a real tenant: a longer window was cut without a word, and one that ended before gave zero. So a window that starts earlier is a usage error, before anything is sent.
- **Filters exist only for `cost`, `requests`, `latency` and `tokens`.** On any other metric they are unknown flags: its call takes none, and the numbers would look filtered. They are checked before anything is sent.
- **Numbers are shown as they come:** money in cents and latency in milliseconds, which headings and help say. Null is null in JSON and `-` elsewhere, never 0. The rates of `error-trends` are in percent, as the TypeScript SDK describes them for this route and the numbers of a real tenant confirm. No document gives the unit of the hit rate, the speedup of the cache or the weighted feedback in this API, so nothing is said about them but that; for the hit rate, only the similar API of the upstream product says percent. With a real tenant it was above 1, so it is no fraction, but it was not the cache hits as a percentage of all requests either. The points of `grouped-errors` and `rescued-retries` have lists, which `pretty` and `table` show in JSON as the service sends them. What the lists of `rescued-retries` contain is not documented either.
- **An exceeded quota** makes numbers too low, with HTTP 200. That is always a status message, so `--quiet` leaves it out. `pretty` and `table` therefore have it as a column too, and JSON has the field of the service.
- **An answer that says `success: false`** is an error, whatever its HTTP status, and nothing of it is shown.
- **`filter-boundaries` always hides the API keys and virtual keys,** because no document says whether they are IDs or the keys themselves. Any field there that `scm` does not know is hidden too. What looks like a key is then hidden everywhere in the output; an ordinary word is not, because it may be the name of an environment as well.
- **HTTP 403** says that the service account may have no access to this workspace, or with the code `AB03` what is said of it above. Whether telemetry needs a permission of its own is not known.

**Log records and groups of telemetry**

`telemetry logs list` and `telemetry groups list --by <dimension>` have the workspace, the window, the message about a quota and the errors of the metrics. As lists they print an array as JSON, so an exceeded quota is only a status message there. Both were read once on a real tenant, in December 2026. There, the log records and the groups added up to the number of requests that the metrics show.

- **A window that starts more than 365 days ago is a usage error here too.** Only the metrics were seen to cut it. Nobody has looked at these two, and the error and the help say so.
- **Log records have pages from zero,** of 50 records, because the largest page is not documented. All pages have the same two times. That does not freeze the list: the service promises no snapshot, and a request that is still running can get a record with an earlier time. The rules for a [`list`](#everyday-commands) see to that. A record that comes twice is shown once, and a list that becomes shorter, or ends with fewer or more records than its total, is an error and shows nothing. What `capturedTotal` counts is not documented, so `scm` does not use it.
- **`logs list` takes only `--trace-id` and one `--status-code`.** Its call has no other filter, so the others of the metrics are unknown flags. There is no `get`, because the telemetry client of the SDK has no call for one record.
- **What a record shows:** `pretty` and `table` have the time, the provider, the model, the status code, the tokens, the cost in cents and the trace ID. JSON has all fields. The SDK knows no field with a prompt, an answer, a header or an IP address, but it lets unknown ones through.
  - The user is `[hidden]` ([section 7](#private-data)) unless `--show-user` asks for it.
  - Metadata values, the address of the request and feedback are always `[hidden]`. A user can be in the metadata too, an address can have anything in its path, and people write feedback. The names of the metadata are shown.
  - An API key ID or licence ID that is no UUID is `[redacted]`, because it may be the key.
  - A text, a list or an object in a field that `scm` does not know is `[redacted]`. It may be a prompt or a key. Numbers and what is true or false are shown. `cost_unit` is not in the SDK, but the service sends it, and a unit is nothing private, so it is shown.
  - A status message says what was hidden.
- **Groups come in one answer with a total, but without pages.** What the total counts is not documented; `scm` takes it for the number of groups. If there are fewer groups than the total, `scm` shows them, says both numbers in a status message and exits 0. This is an exception to the rule that a cut list is an error, because an error would make the command useless. `--quiet` leaves the message out, and the array does not say it, which the help says. For the same reason there is no `--limit`: the service takes none, and a second number of groups that are not shown would only confuse. More groups than the total are an error.
- **Six dimensions:** `ai-service`, `model`, `api-key`, `provider`, `status-code` and `user`. All take the filters of the metrics. `--column` chooses what the service counts, and a repeated one counts once; without it, the service does, and `pretty` and `table` have a column for each that came. `--by user` has only the number of requests and the cost, so `--column` is a usage error there.
- **Which field names a group is documented only for users.** On a real tenant these were `ai_service`, `model`, `api_key`, `provider` and `status_code`, and `scm` knows a few likely ones beside them. If a group has none of them, a message says so, and JSON has all fields. A user in a field `_user` is still `[hidden]` there, and what may be an API key or a virtual key is `[redacted]`. A message says so. Nobody has seen the service send either in such a group.
- **`--by api-key` shows only what is a UUID,** as the filter `--api-key-id` takes it and as a real tenant had it. Anything else may be a key and is `[redacted]`, and what looks like one is then hidden everywhere. **`--by user` shows `[hidden]`** without `--show-user`. In both, a field that `scm` does not know is treated as in a log record.
- **The unit of the success rate is not documented,** so the heading has none. On a real tenant the values went from 0 to 100, as percent would.

## 7. Requirements carried over

These are requirements prisma-airs-cli learned the hard way, written fresh here:

- Secrets never appear on the command line (`*-stdin`, `*-file`, `--file -`), in output, in debug traces or in error messages. Sensitive values are redacted, and API models are never printed with debug formatting.
- Deletes and other destructive changes prompt unless `--force`. `--dry-run` changes nothing. When unsure, commands fail rather than guess.
- The prompt is one shared question on the terminal, which names what will be gone. Only `y` or `yes` goes on; anything else exits 1 and changes nothing. If standard input is not a terminal, the command does not read an answer from it: it exits 1 and suggests `--force`.
- Usage errors never repeat what was typed, because any argument may be a secret. They name only known commands, flags and accepted values.
- Exit codes: `0` ok, `1` operational error, `2` usage error, `130`, `143`, `129` and `131` for SIGINT, SIGTERM, SIGHUP and SIGQUIT. Standard output carries data only; status and errors go to standard error.
- Errors are text on standard error whatever `--output` says. With `--output json`, a failed command leaves standard output empty, and scripts read the exit code. Ten commands print a report and then fail: `scm doctor`, `airs redteam targets probe`, whose report has what the target answered, `airs redteam adapters validate`, `airs redteam prompt-sets upload`, whose report is the answer of the service, `airs redteam devices`, whose report has a result for each device, `scan-batches`, whose report counts the prompts without a clear verdict, and `import`, `prune`, `topics eval` and `topics revert`, whose report also says what was done before a failure or an interruption. `scan --fail-on-block` prints the answer for a prompt that was blocked, and then exits 1. `--help` and `--version` print text on standard output with exit 0. There is no `help` command: `scm help` is a usage error that names `scm --help`.
- A closed standard output pipe (`scm … | head`) is not an error. Any other failed write to standard output exits 1.
- `pretty` and `table` output, status and errors show control characters from API data as visible escapes, such as `\u{1b}`, so data cannot control the terminal. Characters that reorder text or show nothing, such as bidirectional controls and tag characters, are shown the same way. In JSON they are escaped as JSON does it, such as `\u009b`, so the data stays the same.
- SIGINT and SIGTERM cancel requests in flight. A second signal, or three seconds without the command stopping, ends the program at once. So does the first signal when no request can be in flight, such as at a prompt or while output is written.
- SIGHUP and SIGQUIT (Ctrl-\) end the program at once by their default action, and `nohup` works. From the first prompt on they are treated as SIGINT and SIGTERM are, because the terminal has to be given back. The same is so once `scm` has started another program, which would go on without it.
- A panic is a bug in `scm`. It exits 1 and says where it happened, but not the panic's message, which may quote any value.
- Tests never contact a host other than the local machine.
- No `unsafe`, and no `unwrap()` or `expect()` outside tests.
- The agent skill `scm-cli` keeps `SKILL.md` to 100 lines or fewer and never suggests IAM role names.

### Taking in secrets

- A `*-stdin` or `*-file` flag reads everything and removes one line ending at the end, nothing else. `*-stdin` refuses a terminal, which would show the secret while it is typed. Two `*-stdin` flags in one run are a usage error. Where a command takes several secrets, an error names the flag, or the secret if it was asked for.
- A hidden prompt asks on the terminal and shows nothing that is typed. It needs standard input to be a terminal; otherwise the command fails and names the other two ways. SIGINT, SIGTERM, SIGHUP and SIGQUIT at the prompt end the program. However the prompt ends, the terminal gets its settings back, and what was typed but not read is dropped, so the shell neither shows it nor runs it.
- A prompt takes one line of fewer than 4095 bytes; a longer one is refused. If more follows, as when a whole key is pasted, the command fails instead of using the first line. The suspend key (Ctrl-Z, and on macOS Ctrl-Y too) does not work at a prompt, because the shell would show what is typed after `fg`; a line that contains it is refused. A program that was stopped in another way hides the typing again when it goes on, and repeats the question. What was typed before such a stop is not part of the answer; on Linux it goes to the shell.
- A secret is UTF-8 text of at most 16 KiB with at least 4 characters that are not white space. An error about a secret file does not name the path, which may be the secret typed after the wrong flag.

### Hiding secrets

`scm` knows every secret it takes in or reads from its own files, and every credential the SDK sends, access tokens included. From then on it shows `[redacted]` instead, in data (also with `--output json`), status, errors, what an interrupted command reports, and debug traces.

| Case | What happens |
|---|---|
| Escaped in JSON, in a URL or form, or for the terminal | Hidden, up to two layers deep, such as JSON inside a JSON string |
| Base64, as in basic authentication | Hidden together with the rest of the base64 text around it. If a header that is a secret, or has a name that the customer chose, says `Basic`, the user name with the password, and the password alone, are hidden decoded too. A document in base64, such as a JSON key file, counts as one of the two layers. If it is wrapped, the lines around the secret can stay |
| Several lines | Hidden as a whole, and so is each line of 8 or more characters. The `-----BEGIN` and `-----END` lines of a key are not secret |
| Wrapped over lines, or with other white space | Hidden if the secret has 8 or more characters. A shorter one is found only as it is, because ordinary words would match |
| White space at the start or end | Hidden without that white space too |
| 4 to 7 characters | Hidden everywhere, inside longer words too, even where that is a coincidence |
| Fewer than 4 characters | Refused when it is taken in: it cannot be hidden, and the gaps would show it |
| Overlapping secrets | Everything that belongs to any of them is hidden |
| A JSON number or key | A number that contains a secret becomes the string `[redacted]`. Keys that would become equal get a number, so none is lost. JSON rounds a number that has more than 64 bits or a fraction. A secret that is such a number is still found in that form, if it has 4 or more characters, but not a longer number that contains it |

**An address** can have a secret in it: a user name, a password or a signed query. Where the description of a resource names one, such as the URI of a scanned model:

- What is shown keeps the scheme, the host, the path and the names in the query. `[redacted]` stands for everything between the scheme and the last `@`, for each value in the query and for the fragment, also if they have fewer than 4 characters, are percent-encoded (up to four times; an address that is encoded more often is hidden as a whole) or come without a scheme. This rather hides too much: `hf://org/model@main` becomes `hf://[redacted]@main`.
- A user name and a password are also known secrets, so they are hidden in every other field, error and trace of that command, field names in JSON included. An ordinary word that is one of them is then hidden there too.
- A value in the query and the fragment are known secrets only if they can be a credential: if the name says so, such as `sig` or `token`, or if they look random. That is 8 or more characters with a letter and a digit, or 20 or more characters, and no number, date or time. Otherwise a value such as `https`, `3600` or `model` would change addresses, IDs and field names of other items. A UUID looks random, so if a query has the ID of an item, that ID is hidden everywhere.
- If one of the parts is not a known secret, because it is ordinary or has fewer than 4 characters, the address as a whole is one. So where another text repeats the address, all of it is hidden there. Such a part alone is shown in another text.
- A flag refuses an address with any of these parts, because other users can see a command line. A file can have it. A file with `[redacted]` or a mask in an address is refused, so the hidden form is never sent.
- A secret in the path, or in the name of a value, cannot be told from other text and is shown. A `&` before the first `?` or `#` belongs to the path.

JSON output stays valid, because values are redacted before they are written as text. Other forms are not recognised: more than two layers of encoding, hexadecimal, HTML entities, base64 wrapped into lines of fewer characters than the shortest known secret has in base64 (11 at most), compressed or encrypted text, a part of a one-line secret, and a secret divided over several fields. A secret inside a larger document, such as a key in a JSON file, has to be made known by the command that reads it.

### Starting another program

Only `scm airs model-security install` does this, with `uv`.

- The program is looked up in PATH. Relative and empty entries do not count, because they stand for the current folder or one below it, where anybody may have put a file. A message says which program is started, with its full path and arguments.
- A secret is never an argument, because other users can see those. The program gets it in its environment, which only the same user and root can read.
- It gets no other variable than PATH without the relative entries, the home and temporary folders, the user, the language, the proxies, the certificates and the few that the command names. So the only secret of the user that it gets is one in the address of a proxy, which it needs. That password is hidden in what it writes, or the user name if there is no password. It has no standard input.
- It may start in another folder than `scm`. So a relative path in a variable is passed on as an absolute one, which starts at the folder of `scm`. The `XDG_` variables stay as they are, because a relative path in them does not count.
- What it writes, to either stream, goes to standard error while it runs, also with `--quiet`, which is passed on to it. Secrets are hidden and control characters are shown as for every message. For that, `scm` shows only whole lines, and waits with one that may end inside a secret. If only the first one to three characters of a secret could be at its end, it is shown, because ordinary lines end like that too, and `scm` waits with the next one if the secret goes on there. A line of more than 1 MiB is hidden.
- It runs in a process group of its own. The first signal to `scm` goes to that whole group, and `scm` waits for the program. After three seconds, or at a second signal, it is killed. SIGQUIT is passed on as SIGTERM, because the program could leave its memory in a file, with the secret. The exit code of `scm` is that of the signal. Ctrl-Z stops only `scm`.
- When the program ends, whatever is left of its group is killed. If it fails, is killed or cannot start, `scm` exits 1 and says which of these it was. Its own exit code is only in the message.
- If `scm` itself is killed with SIGKILL, the program goes on.

### Private data

What people wrote and who they are is not a secret, so `scm` cannot hide it everywhere as it hides those. But it must be treated with care: the prompts and responses of scans, the user ID and IP address in them, what a target answered to a red team scan, what the script of an adapter wrote, and in the telemetry of the AI Gateway the user, the metadata, the address and the feedback of a request.

- It is shown only if a flag of that command asks for it. Otherwise the command says that there is some, also in JSON. `scan`, `scan-batches`, `scan-results` and `scan-reports` have no such flag, and in `airs gateway telemetry` only the user has one.
- It is never in an error, a status message or a debug trace.
- A file for it is new and has mode `0600`. It has the texts as they are, with everything in them that a terminal must not get, and also a secret that `scm` would hide in output.

### Debug traces

`--debug` writes a new file for each run and prints its path as a status message, so `--quiet` hides the path but not the file.

- The file is `$XDG_STATE_HOME/scm-cli/traces/<UTC time>-<process ID>.jsonl`, or under `~/.local/state` when that variable is not set to an absolute path. It is not in the configuration folder, which holds credentials. `scm` never deletes traces.
- The file has mode `0600` from the moment it exists, and the `scm-cli` and `traces` folders `0700`. `scm` never overwrites a file or follows a symbolic link there, and refuses a folder that belongs to someone else or is open to others.
- Each line is a JSON object with `event` and `time`. `start` names the command without its arguments, always as the `scm` command, so `airs runtime …` is `scm airs runtime …`, `request` has the method, host, port, path and size, `response` the HTTP status, `failure` the kind of error, `cancelled` a request that was given up, and `end` the exit code. Query strings, headers, bodies and messages to the user are never written.
- If the trace cannot be created, the command does not run and exits 1. The error names the file or folder at fault. If writing fails later, the command carries on with its own exit code, and an error on standard error says that the trace is incomplete, with `--quiet` too.
- A usage error found while reading the command line writes no trace, and neither does a command that is not available yet. A program that is killed leaves a trace without `end`.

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

1. The foundation: `tenant`, `doctor`, output and errors, the grammar test and `iam`.
2. `airs`.
3. Shared configuration, with `firewalls` and `sase`.
4. `browser`, `dlp`, `subscription` and `incidents`.

1.0 ships when scm-cli does everything prisma-airs-cli 9.x does, except what [section 5](#what-10-leaves-out) leaves out. prisma-airs-cli's migration window starts then, and `airs` joins the scm-cli packages when it ends.

## 10. Outside this design

- Best Practice Assessments (from the Python CLI) may return as a later feature.
- The Prisma AIRS Harness renames its own `airs` command before scm-cli installs `airs`.
- The future Desktop app keeps credentials in the operating system's key vault and does not read either config folder.
- Work in prisma-airs-cli: the `scm` deprecation warning in 9.x and its removal in 10.0.
