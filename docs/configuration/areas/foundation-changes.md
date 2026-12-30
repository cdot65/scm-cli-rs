# What the program itself needs for shared configuration

Reference for release step 3: shared configuration with the domains `firewalls` and `sase`. This is the work that belongs to no area: one tree in two domains, containers, rules, imports, size, old wordings and `workflows deploy`. The other files in this folder say what each area needs.

Read at: scm-cli-rs `4d6da41`, scm-sdk-rs `2ac17b4` (0.12.0), prisma-airs-cli `0173ae1`. The code was read, and the numbers in section 6 were measured with a test program. Nothing was tried against a service then. Section 10 has what a real tenant answered on 2026-12-24.

Path shorthand: `scm:` = `crates/scm-cli/src/`, `tests:` = `crates/scm-cli/tests/`, `cfg:` = `scm-sdk-rs/crates/scm-sdk/src/scm_config.rs`, `sdk:` = `scm-sdk-rs/crates/scm-sdk/src/`, `spec:` = `scm-sdk-rs/contracts/vendor/pan-dev/fdd6556/openapi-specs/scm/config/sase/`, `old:` = `prisma-airs-cli/`. "Old CLI only" marks what no other source says. Clean room: read `old:` for facts, never copy from it.

## 1. Summary

- **Most of it is there.** Containers, `--rulebase`, finding by name, export without inherited items and import by container are in the shared implementation. Sketches with the real SDK clients prove addresses and security rules (`crates/scm-cli-sdk-tests/src/bin/resource-sketches.rs:49-166`).
- **One tree in two domains needs no new idea.** A function returns the areas, and both domains call it. The grammar test already compares the two. Help and the reference show both spellings since issue A4 (section 2).
- **Four things were missing:** `move` with a second rule, an import into another container (done with A8), a rulebase that is checked like a container, and a guard for list answers that hide something.
- **100 more resources make the program about 32 MB bigger,** from 57 to 89 MB without symbols. Other build settings bring that to 53 to 67 MB (section 6). About 60 % of the growth is code that reads the SDK's types, so shorter descriptions do not help.
- **The old CLI has 715 commands under `strata`,** almost twice as many as the 401 in `docs/airs/old-commands.txt`. Most follow one rule, so the table for them should be made from a rule and not written by hand (section 7).
- **What the service does with inherited items** was an assumption, which no specification backs. A live read has shown it (section 10): it is as DESIGN and the code count on, but an item of a snippet names the folder too and does not live there.

## 2. One tree in two domains

### What is there

- `Area` is made to be shared: "one function that returns areas, called for `firewalls` and for `sase`" (`scm:resource/mod.rs:1932-1934`). An `Area` cannot be cloned, so each domain gets its own from the same function.
- `Area::run` builds the path from the name that was typed (`scm:resource/mod.rs:2021-2043`). So a hint in an error can name the domain that the user is in.
- `cli.rs` needs one line in `command()`, one arm in `dispatch()`, and one entry less in `NOT_AVAILABLE_YET` for each domain (`scm:cli.rs:30-112`).
- The grammar test already has the lists of what is not shared: `FIREWALLS_ONLY` and `SASE_ONLY` (`tests:grammar/registry.rs:53-84`). Everything else has to be in both, and the same (`tests:grammar/checker.rs:396-463`). For a command, "the same" is its whole definition with its help. For a group, it is the names and the help, but the help may differ if the group has parts of one product (`checker.rs:441-451`).

### How to build it

A new module `shared/`, beside `airs/`:

| Function | Returns | Used by |
|---|---|---|
| `shared::objects()`, `security()`, `identity()` | a whole area | both, as it is |
| `shared::network()` | the area with VPN, QoS and zones (C1 of the [PRD](../PRD.md)) | `sase` as it is; `firewalls` adds interfaces, routing, NAT and the rest with `.resource(…)` |
| `shared::setup()` | folders, snippets, labels, variables | `sase` as it is; `firewalls` adds `devices` |
| `shared::commit()`, `jobs()` | a command and a resource right under the domain | both |

`firewalls.rs` and `sase.rs` then have only their own parts and the calls of these functions. Both domains land in the same pull request, with one shared area. If only one landed, the grammar test would report each command that the other does not have (`checker.rs:425-430`). A missing domain is an error already (`checker.rs:399`), and a placeholder has no children to compare.

An area that is not finished has only the commands that work (DESIGN section 2), and both domains get each one at the same time.

### Help with both spellings

DESIGN section 2 asks for it. Done with issue A4, in `shared/spellings.rs`. No area is marked: whatever both domains have under the same name is shared, and the grammar test makes sure that it is the same. The proposal was:

- Each shared command and group ends its help with the same text in both domains:

  ```text
  The same command: `scm firewalls objects addresses list`, `scm sase objects addresses list`.
  The folder decides what it touches, not the domain.
  ```

- **The text has to be the same in both.** "Also: `scm sase …`" would differ between the two, and the grammar test compares the help (`checker.rs:450-451`, `:590-592`).
- A node does not know its path when it builds its command: `Node::build` takes nothing (`scm:resource/mod.rs:1902`, `:2031`). So the shared areas are marked, and a pass over the finished tree in `cli.rs` adds the text. It uses `with_note` as the other notes do (`scm:resource/command.rs:281-283`). No description says it.
- A check in the grammar test: every shared command names both, and no command of one product does.
- Errors and hints name only the domain that was typed.

### The reference

- Before issue A4, the generator (`crates/scm-cli-reference/src/main.rs`) wrote one page for each domain, with the `--help` of every command. The 64 resources of the test program give 585 help texts and 602 kB for one domain. All of `airs` was 522 kB then. Writing them twice would have broken ADR 0002, "describe each shared command once".
- Done with issue A4: `firewalls.md` and `sase.md` have their own commands and a link for each shared area. The commands of a shared area are in a page of their own, such as `shared-objects.md`. The others, such as `shared-security.md`, come with their areas. A heading has both spellings. The help text is that of `scm firewalls …`, and its last lines name the other.
- The generator has no list of its own. It compares the two domains. An area that also has parts of one product is an error there, until the first one lands: its help then belongs on the page of each domain, and the shared page begins with the resources.
- The sidebar is made from the folder (`docs-site/sidebars.js:24`), so it needs no change.
- The hand-written guides follow the same rule: one page for shared configuration, and one each for `firewalls` and `sase` with a link to it.

## 3. Containers

### What each command did before issue A7

By reading the code of then. "Lives in" compares the `folder`, `snippet` and `device` of the item with the flag (`scm:resource/run.rs:2788-2808`).

| Command | Container flag | An item that is only in a parent folder |
|---|---|---|
| `list` | Required (`run.rs:1413-1421`) | Shown, if the service sends it. The table has a column for each kind of container (`run.rs:2933-2937`), so one can see where it lives |
| `get`, `update`, `replace`, `delete` by name | Required, or a usage error (`run.rs:1424-1438`) | Not found: "lives in the container given; there is one in another container" (`run.rs:1855-1859`) |
| The same by UUID | Optional | Without a flag, the item is found where it lives and **changed there**, for every folder below. With a flag that names another container it is an error (`run.rs:1764-1771`) |
| `create` | Flag, or the field in the file, exactly one (`run.rs:2759-2786`) | A new item is made in the container given. Whether the service takes a name that is inherited is UNKNOWN |
| `update`, `replace` with another container in the file | | Refused: an item cannot move (`run.rs:2042-2100`) |
| `export` | Optional with a UUID, else required | Left out, with a message that says how many (`run.rs:1225-1230`) |
| `import` | Optional | Each item goes to the container that it names, or to the flag if it names none. Only items that live there count as being there (`scm:resource/import.rs:159-168`) |

This is what DESIGN section 3 asks for (`docs/DESIGN.md:66`, `:173`). `scm:resource/describe.rs:190-246` has the three kinds, and `.containers(kinds)` says which a resource takes. Applications and application filters take no device (`sdk:strata/objects.rs:94`, `:107`). A debug build finds a wrong kind: with `ContainerKind::ALL`, the test program stopped at application filters with "the SDK does not know the field `/device`".

### What to change

1. **The error names the container.** "There is one in another container" does not help if a tenant has forty folders. The item from the list has the name of its folder, so the error can say "it lives in the folder `Texas`". It repeats nothing that was typed, and the text goes through the usual redaction.
2. **An item that names no container.** It counted as living where one looked, so `export` would have written it and `import` would have tried to change it. [objects-and-identity.md](objects-and-identity.md) and [security-and-rules.md](security-and-rules.md) found the same. Done with A7, without an option: it is taken for the service's own, and so is an item without an ID, which is how the vendor's own really came (section 10).
3. **A list without its data.** The SDK reads an answer without `data` as an empty list (`cfg:388-389`), and an answer that is a bare array as a whole one (`cfg:788-796`). An empty list means "nothing is there" to `import`, which would then create everything again. The closure sees only the finished page, so it cannot tell a last, empty page from one without `data`. An answer without a `total` therefore has to be an error. That goes into the shared macro, once (section 6).
4. **Items of a parent, and references by ID, do not work in a container** (`scm:resource/check.rs:586-589`, `:305-318`). No resource of shared configuration needs it so far, because items name each other by name. Leave it.

### What not to take over

- **No default folder.** The old CLI had `strataDefaultFolder` (`old:docs/STRATA_CLI_DESIGN.md` 5.1). `scm` already reports it as not copied (`scm:tenant/old.rs:60`). DESIGN wants the flag.
- **`--exact-match`, `--exclude-folder`, `--exclude-snippet`, `--exclude-device`** are on 83 list commands of the old CLI and did nothing: the SDK keeps the values and never sends or applies them (`cfg:290-345`, `:348-381`). The migration page says that they had no effect. A flag that hides inherited items is decision 7 of [security-and-rules.md](security-and-rules.md).
- **Never use `fetch` of the SDK.** If no item of the page has the name, it returns the first one (`cfg:620-677`, `:1105-1161`). The shared code reads the list and compares by itself.

## 4. Rules

### The rulebase

- `.rulebase` puts a required `--rulebase pre|post` on every command (`scm:resource/mod.rs:1385-1404`). A test holds that it is never assumed (`crates/scm-cli-sdk-tests/tests/sketches.rs:142`). The old CLI took `pre` if nobody said (old CLI only, `old:docs/STRATA_CLI_DESIGN.md` 4.1), so a script that never had the flag now stops. The error has to name the default of before.
- `scm` checks a container but not a rulebase. The vendor documents `position` for `list` and `create` only, and for `PUT` of NAT rules. Reading, changing and deleting a security rule take none (`spec:security/security-services.yaml:2526-2675`), but the SDK sends it with a change and a deletion. So `delete <UUID> --rulebase post` can hit a rule that is in `pre`. The rulebase has to be one thing that the shared code knows, like the container: compared with the item, in messages and questions, and in an export. Details and decisions 4 to 6 are in [security-and-rules.md](security-and-rules.md).
- Three clients differ: `QosRuleClient::create` cannot say the rulebase, NAT rules have no `move`, and PBF rules have neither. PBF rules therefore get no `--rulebase`.

### Moving a rule

The command is in [security-and-rules.md](security-and-rules.md) section 3: `move <item>` with exactly one of `--top`, `--bottom`, `--before <rule>` and `--after <rule>`. The program needs this for it:

- **An action with a second item.** An action gets the item that was found and the flags (`scm:resource/mod.rs:1736-1746`), and nothing to look for another one. The API wants the UUID of the other rule, "within the same container" (`spec:security/security-services.yaml:4809-4830`). Add an option for an action: this flag names another item of the same resource. The shared code finds it with `find_item` (`run.rs:1737`), in the same container and the same rulebase, before a dry run ends. The error starts with the flag, as that of a parent does.
- If the item was given by UUID without a container, the other rule is looked for in the container of the first.
- `move` goes into the list of actions in `tests:grammar/registry.rs:106`, with `Item::Required`.
- `mobile-agent auth-settings` of `sase` uses the same option, with names in the place of IDs ([sase.md](sase.md)).
- The sketch has `--end top|bottom` (`resource-sketches.rs:136-147`). `--end` is a common flag for a time, so this is not the form to ship.

## 5. Import into another container or tenant

### What happens today

| Part of the item | What `import` does |
|---|---|
| ID | Matches by name. The ID in the file only counts if several items share the name, and it is never sent for a new item (`import.rs:206-245`, `run.rs:2342-2376`). An ID that belongs to an item of another name in that container is an error (`import.rs:234-238`) |
| Container | The one in the item. A flag that says another one is an error for the whole file: "remove that field to use the one given" (`run.rs:2777-2780`). Since A8 it names `--retarget` |
| References | Sent as they are. Rules, groups and profiles name each other by **name**, so they need no translation. A search of the SDK's models of objects, security, identity and network for fields that end in `_id` found none that holds the UUID of another item. The request that moves a rule needs one. The area files have the details; the snippets of a folder may be an exception ([setup-and-operations.md](setup-and-operations.md)) |
| Rulebase | From the flag. The file does not say which one it was |
| Secrets | `[redacted]` in the file, which is refused (DESIGN section 3) |

**Between tenants** this works as it is, if the folders have the same names. A container that the target does not have is only found by the service, item by item. The service refuses many a reference to an item that is not there, and a device that it does not have (2026-12-26). For the name of a folder or a snippet nobody has looked.

**Between folders** it did not work before A8, which added `--retarget`: `export` always writes the `folder`, and `import --folder Other` then refuses every item. The user has to edit each one. In the old CLI the flag won and the field in the file was replaced (old CLI only, `old:src/strata/container.rs`, `apply_container_to_object`), so this was something that 9.x could do and `scm` could not.

**Decision F1:** `import --folder Other --retarget` puts every item into the container given, whatever the file says. Without `--retarget` the error stays, and names the flag. The dry run shows the container of each item before and after. The ID in the file is dropped as well, because it is that of the item in the old folder.

**Old backup files.** They have a key around the list, and inherited items in it (old CLI only, `old:src/strata/crud.rs`, `run_backup`). Without a container flag, `scm import` would take each item to the container that it names and so change the parent folder. With the flag it refuses them. The areas agree that such files are not taken, and that the error names the key.

### The order

- **In one file:** from the top to the bottom, and an item that fails does not stop the others (`import.rs:175-190`). A group that has another group of the same file in it fails if it comes first. A second import puts that right, because the rest is `unchanged` by then. The help should say so. Sorting by reference is not worth it: each resource names its members in another field.
- **Between resources:** an import knows only its own resource. The user, or `workflows deploy`, keeps the order:

| Step | Resources | Needed by |
|---|---|---|
| 1 | tags, schedules, regions, addresses, services, external dynamic lists, applications, application filters | groups, rules |
| 2 | address, service, application and dynamic user groups; HIP objects, then HIP profiles | rules |
| 3 | server profiles: LDAP, RADIUS, SAML, TACACS+, Kerberos, HTTP, syslog | the next step |
| 4 | authentication profiles, log forwarding profiles, automatic tag actions | gateways, zones, rules |
| 5 | network profiles: interface management, IKE and IPsec crypto, zone protection, QoS; BGP and OSPF profiles, route lists, then route maps, then redistributions | interfaces, routers |
| 6 | interfaces, first the ones that others are part of | tunnels, zones |
| 7 | IKE gateways, then IPsec tunnels, zones, DNS proxies, logical routers | rules |
| 8 | URL categories, then the other security profiles | security rules |
| 9 | QoS, NAT, PBF, security, decryption, application override and authentication rules | |

  This is a proposal, made from the order of the old CLI (`old:src/commands/workflows/strata_deploy.rs`, `DeployResource`). What is new: the old one leaves out HIP objects and profiles, HTTP and syslog profiles, log forwarding profiles and automatic tag actions; it loads QoS, NAT and PBF rules before the security profiles; and it has three Prisma Access settings after the authentication profiles. On 2026-12-26, 12 files of `objects`, `network` and `security` were created in this order in one run with one real tenant; not every resource was tried. The service checks many references when an item is saved (2026-12-26), so the order matters.
- **For rules** an import changes no order. See section 5.5 of [security-and-rules.md](security-and-rules.md).

## 6. Size, time and how to describe 100 resources

### What was measured

A test program outside the repository links `scm-cli` of `4d6da41` and SDK 0.12.0, and adds the 64 clients that the SDK makes with its two macros in objects, security, identity and network: 60 without a rulebase and 4 with one. Each has 8 fields and every everyday command, and the 4 have `move`. Rust 1.99.1, Linux with glibc, 32 threads. "100" is a straight line from 64. The rest of the resources is not built from the macros and may cost more or less.

| Release build, without symbols | Today | With 64 | Each | With 100 | With 64, gzip |
|---|---|---|---|---|---|
| As it is (`opt-level` 3) | 56.9 MB | 77.6 MB | 0.32 MB | 89 MB | 24.5 MB |
| Thin LTO, 1 codegen unit | 45.9 MB | 65.1 MB | 0.30 MB | 76 MB | 22.8 MB |
| `opt-level = "s"` | 45.1 MB | 59.4 MB | 0.22 MB | 67 MB | 18.4 MB |
| `opt-level = "s"`, fat LTO, 1 codegen unit | 32.7 MB | 45.6 MB | 0.20 MB | 53 MB | 17.1 MB |

- `Cargo.toml` has no `[profile.release]`, so a release also has its symbols: 74.4 MB today, 102.4 MB with the 64.
- **Where the growth is:** 12.4 of 19.6 MB of new code reads the SDK's types from JSON. The SDK's calls have 2.2 MB, writing JSON 1.9 MB, and `scm_cli::resource` for 64 types 1.4 MB. The descriptions themselves have 0.2 MB. So another way to describe a resource saves almost nothing.
- **A second domain costs no size.** The same functions are called twice.

| Time | Today | With 64 |
|---|---|---|
| Release build of everything | 170 s | not measured by itself |
| Release build with the other crates already built | | 207 s for the SDK, `scm-cli` and the program |
| Release build of everything, both programs, two builds at the same time with 16 jobs each | | 274 s as it is and 209 s with `s`; then 709 s with thin LTO and 536 s with `s` and fat LTO |
| `scm --help`, release | 2.3 ms | 5.4 ms in one domain, 9.4 ms in both |
| `scm --help`, debug | 115 ms | 181 ms in one domain, 243 ms in both |
| Debug binary | 632 MB | 853 MB |

- The start of a release is no problem.
- **The start of a debug build is one,** because every test that runs `scm` pays for it. A debug build checks each description each time that it makes the tree (`scm:resource/mod.rs:1902-1913`), about 1 ms for each resource and domain. With 100 resources in the tree, each run takes two to three times as long as today. The table of old commands alone would run about 1400 processes more (section 7).
- The time of the whole test suite was not measured. The CI jobs stop after 30 minutes (`.forgejo/workflows/ci.yml:27`), and how much of that they use now was not looked up.

### What to change

1. **Check a shared description once in each process,** not once for each domain. The second domain can skip it, because it comes from the same function. That takes back about half of the growth.
2. **Set a release profile** (decision F2). `strip = "symbols"` and `opt-level = "s"` cost no build time: that build was the faster of the two that ran together. A panic still names its file and line, because `scm` takes them from the panic itself (`scm:lib.rs:90-98`).
3. **Watch the size in CI.** `scripts/ci/check-static-binary.sh` can print it. A limit is not needed yet.
4. **Turn on an SDK feature only with its first use,** as AGENTS.md says. `strata-objects`, `strata-security`, `strata-identity` and `strata-network` are separate.

### How to describe them

**A small macro for the calls, and a builder for the rest.** ADR 0006 allows exactly this and rejects the alternatives (a data file, a macro with its own syntax, a trait for each client). The sketch `strata_calls!` (`resource-sketches.rs:49-64`) becomes a part of `shared/`, with these changes:

- Two forms: one for the CRUD clients and one for the rulebase clients, which also adds `.rulebase` and `move`.
- It takes the kinds of container, because two clients take no device.
- It goes through one function for the page, which refuses an answer with neither items nor a total (section 3).
- It says how to read an answer that the SDK's types refuse, if that is needed ([security-and-rules.md](security-and-rules.md), 5.3).

The compiler still checks each client's types. A function that is generic over the client is not possible without a trait of our own: the SDK makes separate types with the same methods and no trait in common (`cfg:884-1044`, `:1166-1360`).

In the test program a resource needs one line beside its fields. What stays by hand is what is different: names, fields, secrets, notes and the odd clients. HIP objects, quarantined devices, NAT rules, everything in `setup` and everything only in `sase` are written by hand in the SDK too, so check each before the macro is used for it.

A test should walk every shared resource and hold what they have in common: the container flags, `--rulebase` only for rules, `export` together with `import`. Each secret still needs a test of its own (ADR 0006).

## 7. Old wordings

### The old `strata` commands

The reference of the old CLI has 715 commands that do something in 114 groups (`old:docs-site/docs/reference/commands/strata.md`, counted by script): network 211, objects 130, security 88, mobile-agent 74, ztna 61, identity 42, deployment 37, setup 34, and 38 others. Leaving out the flags that every command has, they have 6386 pairs of a command and a flag, with 986 different flags. They were typed as `airs strata …` and `scm strata …`.

What `scm` says now (`scm:old_wordings.rs:439-467`), tried with the program of today:

| Typed | The error names | Good enough? |
|---|---|---|
| `strata objects addresses backup` | `scm firewalls objects` or `scm sase objects` | No: `backup` is `export` now, and `--file` is `--to-file` |
| `strata network nat-rules list` | `scm firewalls` or `scm sase` | No: only `firewalls` has it |
| `strata mobile-agent locations list` | `scm firewalls` or `scm sase` | No: only `sase` has it |
| `strata commit` | `scm firewalls` or `scm sase` | No: only the long form `strata operations commit` has an entry. The old CLI has both |

**Proposal: a rule and a short table, not 715 entries.**

1. The words after `strata` name an old group. A table with one row for each group, about 114, says the new name of the resource and which domains have it. The old short names (`address`, `edl`, `auth-rule`, and many more) are in the same row.
2. The verb goes through one list for all: `backup` is `export`, `load` is `import`, and `ls` and `rm` stay.
3. The error then names the whole new command in each domain that has it.
4. Flags that are the same everywhere have one entry for all of `strata`, as `FLAGS_OF_MOVED_EVERYWHERE` has them (`scm:old_wordings.rs:317`):

| Old flag | Commands | Now |
|---|---|---|
| `--position` | 41 | `--rulebase`, and required |
| `--file` of `backup` | about 87 | `--to-file` |
| `--format` of `backup` | about 87 | `--output json`, or YAML without it |
| `--on-conflict` | 83 | `--if-exists` (#363), with `fail` for `error`. Without it, `import` updates what differs |
| `--exact-match`, `--exclude-…` | 83 | None. They had no effect |
| `--set`, `--set-string`, `--clear` | 187 | None. A flag of the field, or `export`, edit, and `replace` |
| `--destination`, `--destination-rule` | the `move` commands | The flags of `move` |

5. `--add-…`, `--remove-…` and `--clear-…` are many. A rule for the start of the word covers them. The area files say what takes their place.

The matching reads only the words before the first flag that is not global (`scm:old_wordings.rs:2954-2984`). All old commands have the command first, so that is enough.

### Verb-first wordings of the Python CLI

- `scm show`, `set`, `delete`, `load` and `backup` get one error that explains the new order and links to the guide (`scm:old_wordings.rs:2729-2730`, `:2893-2902`). DESIGN settles that there is one message (`docs/DESIGN.md:197`).
- It works today for `show objects address`, `set objects address` and `load objects address`. Nothing has to change. When the domains land, the example in the text can be a real one: `scm firewalls objects addresses list --folder Texas`.
- Whether the Python CLI has other verbs, such as `move`, `commit` or `test`, was not established here. If it has, they belong in the list.

### The tests

`tests:airs/old_commands.rs` runs a process for each row, as `scm airs` and as `airs`, compares the error with the migration page, and fails if a command or flag of the lists is in no table. For `strata`:

- Add `docs/configuration/old-commands.txt` and `old-flags.txt`, written from the old reference in the form of those for `airs`. They list facts, namely words and flags, and no text of the old help.
- **Make the expected answers from the table of groups,** and write rows by hand only for what is not in the rule. Otherwise it is about 715 rows of the same.
- **Test all of them inside one process, and only some as a process.** 715 commands under two names at 243 ms each are almost six minutes of processor time in a debug build. `find` takes the tree and the words (`scm:old_wordings.rs:2734`), so a unit test can build the tree once.
- The migration page gets one table of groups and one of common flags for `strata`, not a line for each command. The test compares with those.
- The lists for `airs` are read by a test (`tests:airs/old_commands.rs:114`, `:276`, `:297`). If a plan folder is ever deleted, they have to move first.

## 8. `workflows deploy`

It was `workflows strata-deploy`. DESIGN has only the name (`docs/DESIGN.md:29`, `:356`), and today it is a placeholder (`scm:workflows.rs:24`).

**What the old one did** (old CLI only, `old:docs/STRATA_CLI_DESIGN.md` 4.6 and 4.7, `old:src/commands/workflows/strata_deploy.rs`): it took a folder of files, one for each of 63 kinds, checked all of them, loaded them in a fixed order into one container, stopped at the first file that failed, and pushed with `--commit` if asked. By default it refused if an item was there already (`--on-conflict error`).

**Proposal:**

```text
scm workflows deploy --dir <PATH> [--folder <FOLDER> | --snippet <SNIPPET> | --device <DEVICE>] [--retarget]
    [--commit --commit-folder <FOLDER>... --description <TEXT> [--admin <WHO>]...
        [--no-wait | --wait-timeout <SECONDS>]] [--dry-run] [--force]
```

- **It is `import` for many files.** It uses the same code, the same checks and the same words in the report. So it changes only what differs, and running it again after an error is the way to go on. The old one had to work out a command for the rest.
- **A folder in the form that `export` writes.** A file is named like its command: `objects/addresses.yaml` goes to `objects addresses`. Rules have two: `security/rules.pre.yaml` and `security/rules.post.yaml`. A file that fits no resource is an error before anything is sent.
- **Containers come from the files,** as with `import`. One run can change several folders. A container flag is for items that name none, and with `--retarget`, as in F1, for all. It does not count for a resource without a container or with a fixed one.
- **All files are checked before the first change,** and every container that they name is read once. Then the steps of section 5 follow. Inside a file, a failed item does not stop the others. After a file with a failure, no later file is started, because it may refer to what is missing. The report says `not tried` for the rest.
- **`--dry-run` reads the tenant and changes nothing.** The old one made no request. The new one says for each item what would happen, as `import --dry-run` does. It cannot see that a reference is missing.
- **The commit is that of `commit`,** one function for both: it shows the same text, follows the job and gives the ID before it waits ([setup-and-operations.md](setup-and-operations.md), section 3). It has the same `--admin`, `--no-wait` and `--wait-timeout`, with the same defaults. So without `--admin` only the changes of the service account go (C2). Each of these flags without `--commit` is a usage error.
- **The folders to push are always typed,** with `--commit-folder`. In `commit` that flag is `--folder`, because there a folder can mean nothing else. Here `--folder` already says where items go.
- **A push of mobile users needs more.** By the old guide it wants the changes of all administrators and three folders at once (C2). If the files have `auth-settings` or the locations of mobile users, the question and the dry run say so and name `--admin all`. `scm` does not add it by itself.
- **All questions come before the first change:** that of the push, and that of the locations if one goes away (C10). `--force` leaves out both. So a script without a terminal that forgot `--force` has changed nothing.
- **It pushes also if every item was `unchanged`,** because an earlier run may have stopped before its push. If an item failed, it does not push.
- **After an error in the commit** it names `scm firewalls jobs` and never pushes again by itself.
- **Which resources:** everything in shared configuration and in `firewalls network` that has an `import`. Not `setup`: folders and snippets are the ground on which the rest stands, and a mistake there moves devices. The Prisma Access settings of the old one (`shared-infrastructure-settings`, `auth-settings`, `mobile-users-locations`) come last, when `sase` has them, because 1.0 has to do what 9.x does. As in the old one, a run with one of the last two first looks whether Mobile Users is enabled, and stops before any change if not. A resource without `import`, as C8 may leave some, cannot be in the folder.

**Old to new flags.** The old ones are in `old-flags.txt:695` and `old:docs-site/docs/reference/commands/workflows.md:61-108`.

| Old flag | New | Why |
|---|---|---|
| `--dir` | The same | With the names of files and folders above. The old names, such as `addresses.yaml` right in the folder, are an error that says where the file goes |
| `--file <resource=path>` | None: put the file into the folder | One way to say which file is for what. A single file is `import --file` |
| `--folder`, `--snippet`, `--device` | The same, for items that name no container, or with `--retarget` | The old flag won over the file without a word (F1). `strataDefaultFolder` is gone |
| `--position pre\|post` | None: `rules.pre.yaml` and `rules.post.yaml` | One run can have both, and no rulebase is assumed. It was `pre` if left out |
| `--on-conflict error\|skip\|update` | `--if-exists fail\|skip\|update` (#363) | `update` is the default. It was `error` |
| `--commit` | The same | |
| `--commit-folder` | The same, now required with `--commit`, and once for each folder | The old one worked the folders out if none was given. It also split at commas |
| `--description` | The same, now required with `--commit` | The old one sent a text of its own (`old:src/commands/workflows/strata_deploy.rs:444-447`) |
| `--admin` | The same, once for each | It split at commas. Without it, the service account goes, as before, but never `all` |
| `--wait` | None: it waits. `--no-wait` is new | C3 |
| `--timeout` | `--wait-timeout`, 600 seconds and not 300 | `--timeout` is the time for one request everywhere (DESIGN section 3) |
| `--poll-interval` | None | `scm` chooses its pauses, as for every job |
| `--dry-run` | The same, but it now reads the tenant | It made no request |
| none | `--force`, `--retarget` | New |

**What the program needs for it:** `import` is a command of one resource that reads its flags from clap. It has to be split, so that a workflow can check a file, then run it, and get the rows of the report. `workflows/steps.rs` shows the steps. A table in the workflow has the order, and a test fails if a shared resource with `import` is neither in it nor in a list of exceptions.

## 9. Decisions needed

Only what no document settles. The areas have decisions of their own.

| # | Question | Recommendation | Why |
|---|---|---|---|
| F1 | How does an import go into another folder than the file says? | A flag `--retarget` beside `--folder`, `--snippet` or `--device`. Without it, the error of today, which then names the flag | In the old CLI the flag always won. Silently, that puts the items of one folder into another by mistake. Without any way, everybody edits files by hand |
| F2 | May a release be built for size? | Yes: `strip = "symbols"` and `opt-level = "s"` now. LTO only if the size still matters, after a try on the CI runner | From 102 to 59 MB with 64 more resources, and no longer build. Fat LTO saves another 14 MB, and took more than twice as long. `scm` waits for the network, so speed matters little |
| F3 | Is `workflows deploy` an `import` of many files? | Yes, as in section 8: no `--on-conflict`, containers from the files, `--dry-run` reads the tenant | One set of rules to learn, and running it again is safe. What was lost at first, a run that refuses because something is there already, came back as `--if-exists fail` (#363) |
| F4 | Does `deploy` push? | Only with `--commit`, and then `--commit-folder` and `--description` are required. `--admin` and the flags for waiting are those of `commit` | The old one worked the folders out from what was loaded. A push reaches live firewalls, and no folder is ever assumed |
| F5 | Does the first pull request of the step wait for the live read of section 10? | Yes, for `export` and `import`. `list`, `get` and `create` can come first | Every rule about inherited items rests on it. If the service marks them in another way, an export has the items of the parent in it, and an import changes the parent |

Defaults that hold unless the maintainer objects: one reference page for each shared area (section 2); `strata` wordings by rule (section 7); the error that names the other container (section 3).

## 10. UNKNOWN

A few reads and one round of changes answer most of these. Ask the maintainer each time, with the exact commands (D5 in `docs/airs/PRD.md`).

**Reads**

Reads 1 to 5 were made on 2026-12-24 (issue A6), with about 150 `GET` requests to one development tenant: 7 kinds of objects in 8 folders, `All` and `Prisma Access` among them, and the lists of setup. Read 6 is still open.

1. Does the list of a folder have the items that it inherits? Does each say its own `folder` or `snippet`? **Yes to both,** and no item was without a container. An item that comes from a snippet names two in a list: the snippet, and the folder that the snippet is attached to. `get` by ID of the same item names only the snippet, in 7 of 7 cases. So it lives in the snippet, and a change by name with `--folder` would have changed the snippet for every folder that uses it.
   - Some items below `Prisma Access` name the folder `Shared`, which is not in the list of folders. Each of them came with a snippet. Whether an item that is made in `Prisma Access` comes back with `Shared` is UNKNOWN.
2. What do predefined items name as their container, if anything? **The snippet `predefined-snippet`, with the folder `All`, or the snippet `predefined`, without a folder. They have no `id`,** and nothing else came without one. Seen for services, applications, regions and external dynamic lists. There is also a snippet `default`, whose items have an ID. Whether they can be changed is UNKNOWN. The vendor's specification of snippets has a `type` of `predefined`, `custom` or `readonly`.
3. What does `?name=` answer for a name that is missing, that is inherited, or that is part of another name? **One object and no list if the name fits,** for an inherited item too. It wants the whole name in the same capitals. **A name that is not there is HTTP 404.** The SDK takes a single object as a page of one (`cfg:772-815`). Whether a container that does not exist answers in the same way is UNKNOWN.
4. Is there a `total` in every list answer? **Yes,** and `limit`, `offset` and `data` too. `total` is that of the whole list, whatever the limit. An offset past the end gives an empty `data` and the same total. A `limit` of 200 is taken, and a list of 5630 applications said that it goes on after the first 200, which are all that was read of it.
5. Is a device a name or a serial number in `--device`? **Still UNKNOWN,** because the tenant has no device.
6. Does a rule say its rulebase?

Also seen: `/config/setup/v1/variables` without a container is HTTP 400, `firewalls` and `sase` gave equal answers for `objects tags`, and no list had a name twice.

**The SDK cannot read every item without an `id`.** In 0.13.0 these types of an answer need one, so a single item without it makes the whole list fail:

- objects: addresses, address groups, application groups, dynamic user groups, HIP objects, HIP profiles, HTTP server profiles, schedules, service groups, syslog server profiles
- everything in security, identity and network, and in setup folders, snippets, labels, variables and devices

It is optional for applications, application filters, automatic tag actions, external dynamic lists, log forwarding profiles, regions, services and tags. The four kinds that came without an `id` are among these. On 2026-12-26 no list of one tenant failed for that reason (#270). `scm` does not work around it.

**Changes, on names that begin with `scm-cli-test`, never committed, and removed again**

7. Can an item have the name of one that is inherited? Which one counts then?
8. Does the service refuse a reference to a missing item when it is saved, or only at the commit?
9. Does a `PUT` forget a field that is left out?
10. Where does a new rule go, and is the list in the order of the rules?
11. What does a `PUT` or `DELETE` do with the wrong `position`?

Also unknown: how long the CI jobs take now and how much more they would take, and what the size is for the resources that the SDK writes by hand.

## 11. Contradictions

- **ADR 0002** says that `strata` is replaced by `firewalls` or `sase` and "the rest of the command stays the same" (line 14). DESIGN itself changes more: `strata operations commit` is `firewalls commit`, `strata incidents` is a domain (`docs/DESIGN.md:220-224`), `backup` is `export`, and `--position` is `--rulebase`. Correct the ADR: the names of the areas and resources stay. *Done with A1.*
- **GLOSSARY** says that an item lives in exactly one container (line 46). DESIGN said that one with two names lives in both, and the code did so. *A6 showed that the glossary was right for a folder and a snippet: it lives in the snippet. Corrected with A7.*
- **DESIGN section 2** says that help shows both spellings. It does since issue A4.
- **The SDK and the vendor** differ on `position` for a change and a deletion of a security rule (section 4). The SDK's documents say that somebody moved and deleted a rule on a real tenant, so the service at least takes it.

## 12. What to ask of the SDK

One issue for each in scm-sdk-rs (D10 in `docs/airs/PRD.md`). Nothing here waits for them, except a QoS rule in `post`.

1. An answer without `data` is an empty list (`cfg:388-389`). It should be an error.
2. An answer that is a bare array gets its own length as `total` (`cfg:788-796`), so a list that was cut off looks whole.
3. `exact_match` and the `exclude_…` options do nothing (`cfg:290-381`). Apply them or remove them.
4. `fetch` returns the first item if none has the name (`cfg:620-677`, `:1105-1161`).
5. `QosRuleClient::create` cannot send the rulebase, which the vendor requires (`spec:network/network-services.yaml:1835`).
6. `list_jobs` with a parent ID filters one page and writes the rest as `total` (`sdk:strata/operations.rs:121-124`).
7. A move without a rulebase is sent, although the service requires it (`cfg:136-279`).
8. An item without an `id` makes a list fail for most resources (section 10). It should be optional in every type of an answer.
9. Code size: 0.2 to 0.3 MB for each resource, most of it to read the types. Sharing the parts that the create, update and answer types have in common could help.

## 13. Suggested issues, in order

Each is about one pull request. The first five come before any area.

1. **Release profile** for size, and the size in the output of CI (F2).
2. **The two domains,** with `shared/`, the macro for the calls, the guard for lists, and one resource: `objects tags`, which has few fields and which others refer to. The sketch of addresses goes when addresses ship.
3. **Both spellings** in help, in the grammar test and in the reference with its shared pages. Together with 2 if it stays small.
4. **Check a shared description once in each process.**
5. **Live reads 1 to 6** of section 10, then the option for items that belong to the service, and the error that names the container.
6. **`--retarget`** for `import` (F1). Done with A8.
7. **The rulebase as a thing that the shared code knows,** and an action that names a second item, then `move`. Before the first rules.
8. **`commit` and `jobs`** ([setup-and-operations.md](setup-and-operations.md)).
9. **Old wordings of `strata` by rule,** with the lists and the test. The table of groups grows with each area.
10. **Splitting `import`,** then **`workflows deploy`,** after the last area that it has.
11. **Documents:** ADR 0002, GLOSSARY, DESIGN sections 2, 3 and 5, one guide for shared configuration, and the skill.
