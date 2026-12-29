# PRD: shared configuration, `firewalls` and `sase`

Release step 3 in [DESIGN section 9](../DESIGN.md). Written 2026-12-24. The maintainer decided C1 to C12 in section 7 on the same day. Everything else is a default that holds unless the maintainer objects. All milestones are built (2026-12-25); [what is open](#what-is-open) is in section 8.

Read with [ARCHITECTURE.md](ARCHITECTURE.md) (what changes in the code) and [areas/](areas/) (the facts for each area, with their sources). The area files came from reading only. Since then, issue A6 has read lists and items of a real tenant: [foundation-changes](areas/foundation-changes.md), section 10. On 2026-12-26, 122 of 130 lists worked on that tenant, 65 of them with items (#270, #286). On the same day nearly every command was tried ([what is open](#what-is-open)).

## 1. Problem

People who run firewalls and Prisma Access with Strata Cloud Manager use the commands under `strata` of prisma-airs-cli. There are 715 of them, almost twice as many as the 401 of step 2. They have three kinds of fault:

- **They can hit the wrong item.** The old CLI finds an item with a call of the SDK that returns the first item of the answer if none has the name ([security-and-rules](areas/security-and-rules.md), 5.6). An `update` or a `delete` in a folder also reaches an item that the folder only inherits, and so changes the folder above.
- **They say less than they should.** `commit` neither asks nor waits. Four flags on 83 list commands have never done anything. A list without `--all` ends after one page and does not say so.
- **Firewalls and Prisma Access are mixed in one tree,** although most people have only one of the two.

`scm` had the grammar, the shared implementation and the rules for folders, but `firewalls` and `sase` were only placeholders when this was written.

## 2. Goal

Everything that prisma-airs-cli 9.10.0 does under `strata` can be done with `scm firewalls …` or `scm sase …`, in the common grammar, except what section 5 leaves out and what C8 may hold back.

It is done when:

- every line of [old-commands.txt](old-commands.txt) has a working new form or a recorded reason for being dropped;
- each old wording exits 2 and names its new form in each domain that has it, or says why there is none;
- the grammar test passes with no exception to its rules, and every shared command is the same in both domains;
- no command changes or deletes an item that lives in another container than the one that was named, and a test holds that for the shared implementation;
- no secret listed in the area files can reach output, a trace or an error, and a test proves it for each;
- the live checks that a milestone waits for (section 8) and those that only read have been made, or the site says what was not tried, and what they showed is in DESIGN;
- the docs site, the skill and DESIGN describe what works, and nothing that does not.

## 3. Users

- **Firewall administrator:** manages objects, rules, zones, interfaces and routing in folders, and pushes them to firewalls. Wants to see first what a change or a push reaches.
- **Prisma Access administrator:** sets up service connections, remote networks and mobile users, with the same objects and rules.
- **A pipeline** that keeps the configuration in files: exports, compares, imports and pushes, and reads the exit code.
- **Network operations:** looks at alerts, digital experience reports and the state of single firewalls, and changes nothing.
- **An agent** using the `scm-cli` skill: needs predictable commands, JSON, and errors that say what to do next.

## 4. Scope

| Area | Under | What it covers | Reference |
|---|---|---|---|
| `objects` | both | Addresses, services, applications, their groups, tags, external dynamic lists, HIP, log forwarding, and more: 19 resources | [objects-and-identity](areas/objects-and-identity.md) |
| `identity` | both | Authentication profiles and five kinds of server profile | same |
| `security` | both | Security, decryption, application override and authentication rules, and eight kinds of profile | [security-and-rules](areas/security-and-rules.md) |
| `network` | both: VPN, QoS and zones (C1). `firewalls`: the rest | 30 resources: tunnels, zones, interfaces, routing, DNS proxies, NAT, PBF and QoS | [network](areas/network.md); its rules in [security-and-rules](areas/security-and-rules.md) |
| `setup` | both. Devices only in `firewalls` | Folders, snippets, labels, variables, devices | [setup-and-operations](areas/setup-and-operations.md) |
| `commit`, `jobs` | both | Pushing the candidate configuration, and the jobs that do it | same |
| `operations` | `firewalls` | The local configuration of a firewall, and seven questions to live firewalls | same |
| `deployment`, `mobile-agent` | `sase` | Remote networks, service connections, bandwidth, locations, and the mobile users | [sase](areas/sase.md) |
| `ztna`, `insights`, `adem` | `sase` | ZTNA connectors, alerts, digital experience reports | same |
| `workflows deploy` | | A folder of files, imported in the right order and pushed if asked | [foundation-changes](areas/foundation-changes.md), section 8 |

## 5. Out of scope

- **`strata incidents`:** is now the domain `scm incidents`, built in release step 4. Its two old commands are in the lists, and their errors name `scm incidents list` and `scm incidents get`.
- **What neither the SDK nor the old CLI has:** certificates and certificate profiles, local users, profile groups, decryption exclusions, DoS protection, SD-WAN, GRE tunnels, snippet snapshots and sharing, sites and traffic steering. Section 9 has the first ones to ask the SDK for.
- **Showing what waits to be pushed,** comparing versions, undoing a push and cancelling a job. No API for it was found ([setup-and-operations](areas/setup-and-operations.md), section 3).
- **Changing the order of NAT and PBF rules.** Neither the SDK nor the vendor's specification has a call for it.
- **The default folder** of a tenant (`strataDefaultFolder`). A folder is never assumed.
- **Commands for one part of a large item,** such as one static route of a logical router. `export`, edit, `replace`.
- **The token of a ZTNA connector.** Help points to the web interface until somebody finds out whether a connector needs it to start.
- Publishing packages, cutting a release and making the repository public. The maintainer does these.

## 6. Requirements

DESIGN sections 3, 6 and 7 apply to every command. On top of them:

1. **Stay in the container.** A change by name acts only on what lives in the container that was named. An error about an item that lives elsewhere names that container. An item that names a snippet lives there alone, also if a folder comes with it. Where a resource has containers, an item that names none, or has no ID, is taken for one that the service itself made: it is shown, and never changed, deleted or exported.
2. **Never assume a folder or a rulebase.** That holds for `commit` too, where a folder says what is pushed.
3. **Say that nothing is live yet.** Every change of the candidate configuration ends with the same sentence, which names `commit` as soon as that is there. Whether a change of ZTNA needs a push is not known, so its commands do not say it.
4. **A push says what it may reach.** The question and the dry run of `commit` name the tenant, the folders and those below, whose changes go, and how many firewalls are below. They say "may reach", and that `scm` cannot show the changes themselves.
5. **A push that was not finished well is a failure.** Unless `--no-wait` is given, only a job that ended with `OK`, with all the jobs below it, exits 0. `scm` waits for those below too, and tells one that failed from one that still runs. The ID of the job is printed before the waiting starts. A lost answer is not sent again.
6. **A page of a list that does not say how many items there are is an error,** because the SDK shows a missing list as an empty one, and an `import` would then create everything again. The few APIs that never give a count, such as those of alerts, locations and the versions of a local configuration, have rules of their own in the area files.
7. **Never use `fetch` or `list_all` of the SDK.** The first can return another item, the second can stop early.
8. **Ask for a secret again** until a live check has shown for that field that the service keeps it, returns it in clear, or takes its encrypted text back for the same secret. Another encrypted text that is sent back could become the new key, and a tunnel would only fail at the next push. For twelve fields with a secret, and for those of OSPF and OSPFv3 in a logical router, the check was made, and `scm` sends their encrypted text back (#309, decided on 2026-12-29, and #351). Of the keys of `ah` and `esp.authentication`, only those of `sha1` were tried. Nobody has checked a sign-in with a real server after a push.
9. **Say the order that a list of rules has, and what an import did not do to it** (C5).
10. **What a firewall or a user report says about people** is shown on standard output, because it is what the command is for. It is never in an error, a trace or a status message. The configuration of a firewall goes only into a new file.

## 7. Decisions

### Decided by the maintainer

**All twelve are decided as recommended, on 2026-12-24.** Two answers add something:

- **C8:** what the SDK and the specification disagree about is written down as issues in scm-sdk-rs, to be looked at again: #34 to #47, listed in section 9.
- **C12:** the dev tenant has Prisma Access, and since 2026-12-25 one firewall. A push to it and some questions to it were tried on that day. Devices and the other questions followed on 2026-12-26. Each check still needs the maintainer's yes to the exact commands.

"Shared" means that a command is there under `scm firewalls` and under `scm sase`.

| # | Question | Decision | Why |
|---|---|---|---|
| C1 | Do people who manage Prisma Access also get `zones`? DESIGN gives them only to `firewalls`, with the interfaces, routing and NAT rules. | Yes, share `zones`. Everything else stays as DESIGN has it, NAT rules too, and `scm sase network interfaces` and the like name the `firewalls` form. | Security rules name zones, and the old guide says that Prisma Access has the zones `trust` and `untrust`. The API itself treats all of this alike, so it is our choice. Sharing more later breaks nothing, and taking something away does. Who needs a NAT rule in a Prisma Access folder can already type `scm firewalls`. |
| C2 | A push needs to say whose changes it takes along. What does `commit` send if nobody says it? | The service account that `scm` signs in with, so only its own changes. Everybody's changes only with `--admin all`, typed each time. | `all` also pushes what a colleague has not finished, and `scm` cannot show what that is. The old CLI sent the service account too. One case needs `all`: by the old guide, the first push of Prisma Access, and each that brings in mobile users or remote networks, wants the changes of everybody and three folders at once. Help says so. The service took the service account on the one tenant where it was tried (2026-12-25, #240). It took the same client ID with `--admin` too. On 2026-12-28 it took all three folders of Prisma Access without `all`, on a tenant that had none of these in use. Nobody has tried `all`. |
| C3 | Does `commit` ask before it pushes, and wait until the push has ended? The old one did neither, unless told to wait. | Both. `--force` leaves out the question, for scripts, and `--no-wait` the waiting. | It changes live firewalls, and nothing can take it back. The first answer only says that the push was accepted, so a script that does not wait takes a failed push for a good one. Old scripts stop until they get `--force`. |
| C4 | `export` writes into each item the folder that it is from. How does somebody import that file into another folder? | With the flag `--retarget` beside `--folder`. Without it, naming another folder than the file is an error that explains the flag. | In the old CLI the folder of the command always won, so a wrong folder went through without a word. With no way at all, everybody would edit the files by hand. |
| C5 | The order of rules decides what a firewall allows. Does `import` put rules in the order of the file? | Not in this release. It creates and changes rules, moves none, and says so in its report and its dry run. `move` changes the order. | Only snippets with one rule show where the service puts a new one, and none that a list has the real order, and NAT and PBF rules cannot be moved at all. A wrong promise is worse here than none. A flag for it can follow the live checks. |
| C6 | Do files that prisma-airs-cli wrote still work: its backups, and the folders for `workflows strata-deploy`? | No. The error says what to change: take the list out of the key around it. The migration page recommends a new export with `scm`. | Old backups also have the items that a folder only inherits, and may have keys in clear. Importing one unread would copy or change things in the folder above. The price is work for everybody who has such files. |
| C7 | An address group can have hundreds of members, and `update --member` gives the whole list. Do groups get flags to add and remove one member? | Yes, `--add-member` and `--remove-member`, for the groups of addresses, applications and services only. All other lists are given as a whole. | Whoever types the whole list to add one member can lose another, and that changes what a rule matches. The old CLI had such flags on most lists: 171 to add and 172 to remove. Taking over all of them would double the flags of `update`. |
| C8 | The SDK and the vendor's specification contradict each other about many resources. For seven of them `scm` cannot change anything without a guess: automatic tag actions, DNS proxies, interface management profiles, route prefix lists, BGP route maps and their redistributions, and logical routers. Do these ship before somebody has seen a real one? | No. They come last in their area, after one look at a real item. If no tenant at hand has one, they get only `list`, `get` and `delete`. Automatic tag actions get no command until the SDK has the right calls. [The table below](#what-c8-covers) says how the others ship. | A change could write fields that the service does not know, without an error. For logical routers that is the routing of a firewall. The price is that 1.0 may lack something that 9.x has: for the six, `create`, `update`, `backup` and `load`. `list --all --output json` still gives the data. |
| C9 | Alerts and ZTNA need a region with their requests. Where does it come from? | A new, optional setting `region` of the registered tenant. The migration fills it from the old `strataRegion`, and `--region` changes it for one command. With neither, the command stops and names the setting. | The old CLI took `americas` if nobody said one. A wrong region may look like a tenant without alerts. This adds a setting to the tenant file, which an older `scm` then refuses. |
| C10 | `replace` and `import` never ask, because a dry run shows what they do. May the locations of the mobile users be an exception, if a location goes away? | Yes, only then, with `--force` to leave out the question. | Users there may lose their connection, and nobody knows what exactly happens. DESIGN has one such exception today, the sign-in settings of the AI Gateway. The old CLI asked only if no location was left. |
| C11 | The digital experience reports (ADEM) could look at a tenant below the registered one, with `--sub-tenant`. DESIGN says that a command acts on exactly one tenant. Does the flag stay? | Yes, only for these reports, described as a filter. | They only read, and 1.0 has to do what 9.x does. Without the flag, whoever manages many tenants has to register each one. |
| C12 | Do three permissions of step 2 also hold here: live checks on the dev tenant, also those that change something in a test folder or push it, each time after asking with the exact commands (D5), merging a pull request when it is reviewed and green (D6), and an issue in scm-sdk-rs for each gap (D10)? And does that tenant have a firewall and Prisma Access? | Yes to all three. If the tenant lacks one of the two, name another one, or say that these parts ship as "not tried". | `export` and `import` wait for the first live read (section 8, A6). The first real push is the one check that no reading can replace. |

### What C8 covers

A resource is one of the seven if the calls themselves are in dispute, or something that a change cannot leave out: the main fields of the item, or, for logical routers, the types of timers and key IDs in an item that always goes back whole. Everywhere else, the part in dispute can be left to a file, or one check settles it before the resource is merged.

| Resource | In dispute | How it ships |
|---|---|---|
| Automatic tag actions | Which calls there are, and whether an item has an ID | Not before the SDK is changed and check L9 is made ([objects-and-identity](areas/objects-and-identity.md), 5.3) |
| DNS proxies, interface management profiles, route prefix lists | Names of main fields | Settled with raw requests (2026-12-28): the specification is right, and `scm` sends its names (#351). It changes no item with an unknown field. Only `snmp` of a management profile is a name of the SDK that the service keeps |
| BGP route maps, their redistributions, logical routers | Names or types of main fields | Settled with raw requests (2026-12-28 and 2026-12-29): the specification is right, and the SDK has its forms since 0.14.0. All verbs (#351). They worked with a real tenant in a snippet (2026-12-29), but `update` of a redistribution and `export` and `import` of a router were not tried, and nothing was pushed |
| Applications, application filters | Names of many fields | Settled by check L6 (2026-12-28): the specification is right, and `scm` sends its names. It refuses those that only the SDK has, and changes no item with an unknown field. No `--device`, which the SDK refuses ([objects-and-identity](areas/objects-and-identity.md), 5.3 and 5.4) |
| HIP objects | Whether a change names the container in the query or in the body. Four groups of fields are only in the specification | Settled by check L7 (2026-12-28): the service takes both. All verbs, with the criteria only in a file. `severity` and `has_malware` are objects, as the SDK has them since 0.14.0 |
| Services, regions, SAML, HTTP and log forwarding profiles | Some fields that only one side has | With the rest. Those fields have no flag and go in a file |
| Devices | `displayName` or `display_name`, and other names | Settled by read 2 of [setup-and-operations](areas/setup-and-operations.md), section 10: the names of the specification. `list`, `get`, and `update` of the display name and the description, which nobody has tried |
| Variables | The value can be an object, and the SDK reads only a text | With the rest. If one is an object, the list is an error that says so, until the SDK is changed |
| Decryption rules for inbound inspection | A text or an object | With the other rules, read without the SDK's types ([security-and-rules](areas/security-and-rules.md), 5.3) |
| NAT rules | The fallback address, and a translation that only the specification has | With the rest, translations only in a file (the same, 5.4) |
| Remote networks with several tunnels | Where BGP is in `ecmp_tunnels` | That part only in a file, after read 6 of [sase](areas/sase.md), section 10. A real tenant refused one with HTTP 400, and the site says so |
| ZTNA subnets and packet captures | The types of `ip_subnets`, `message` and `port` | After the SDK is changed, which milestone H starts with |

Smaller differences are in section 5 of each area file. A field that `scm` does not know is kept and sent back, except for applications and application filters, as the table says.

### Defaults

C1 to C12 always mean the first table of this section. An area file numbers its own decisions; cite those with the file name. Follow its recommendation, and raise one with the maintainer only if the work shows it to be wrong. Where an area file and this list differ, this list holds:

- **Names stay** those of `strata`, for areas and resources. The only short names are those of DESIGN, and `edl` for `external-dynamic-lists`.
- **`move`** has exactly one of `--top`, `--bottom`, `--before <rule>` and `--after <rule>`, for four kinds of rule in `security`, for QoS rules, and for `mobile-agent auth-settings`.
- **`--rulebase` is required** on every command of a kind of rule that has one, an ID included. PBF rules have none. Before a change by ID, `scm` looks whether the rule is in the rulebase that was named. An export says the rulebase in each rule, and `import` refuses another one. `--retarget` does not change that.
- **A QoS rule cannot be created in `post`** until the SDK can send it. That is an error, never a rule in `pre`.
- **Fields:** a flag for a single value or a list of texts. An object with fields of its own, or one of several such objects, only in a file. The one exception is the port of a service.
- **A comma in a repeated flag** is an error for zones, addresses, applications, services and tags, because the old CLI split there.
- **Items that the service made** are recognised in one way for all resources: they name no container, or have no ID.
- **The PUT of a change** is described with `.replace`, because `scm` sends the whole item either way. Help does not promise that `replace` removes a field before a live check has shown it.
- **The text of a job,** which has the reason of a failed push, is data of `jobs get`. The error of `commit` has only the words of status and result, and names that command. So DESIGN section 6 holds.
- **Devices** have no `export` and no `import`, because nothing can create one, and such a file could move every firewall.
- **`workflows deploy`** is `import` for many files, with the same rules and report. It pushes only with `--commit`, and then the folders and a description have to be typed. The push takes `--admin`, `--no-wait` and `--wait-timeout` as `commit` does. All questions come before the first change. It takes no setup resources.
- **A release is built for size** (`strip = "symbols"`, `opt-level = "s"`). Link-time optimisation only if that is not enough.
- **Remote networks** take only `--folder`, and their field `region` has the flag `--location-region`.
- **`insights query`** takes any path. The documented Insights resources get no commands of their own.

## 8. Order of work

Each milestone leaves `main` releasable. Create Forgejo issues for one milestone at a time, because what is learned changes the next. The numbers of issues are those of section 9 in the area file (section 13 in foundation-changes), and those of live checks are from section 10.

"Live checks first" names what an issue waits for. All need C12, and **write** marks those that change something. An issue that waits holds up only itself, not its milestone. A check that needs a command which is not merged yet is made with a build of that branch. If no tenant at hand can show the answer, C8 says how its resources ship, and everything else ships as not tried.

| Milestone | Contents | Needs | Live checks first |
|---|---|---|---|
| **A. Groundwork** | See below | C1, C4, C12 | The reads of A6, for `export` and `import` |
| **B. Setup and commit** | `setup-and-operations` issues 1 to 9: labels, folders, snippets, variables, devices, `jobs`, `commit`. From here on a change can be pushed with `scm` | A, C2, C3 | Read 2 for `devices` (issue 6), read 4 for `associate` (issue 4). For `commit` (issue 9) read 5, and **write**: the pushes 16 and 17 |
| **C. Objects and identity** | `objects-and-identity` issues 1 to 11, without what A has. Automatic tag actions (issue 13) last | A, C7, C8. The SDK for issue 13 | **Write**: L7 for HIP objects (issue 5), L6 for the disputed fields of applications and their filters (issue 6, which ships before it without them), L9 for issue 13 |
| **D. Security and rules** | `security-and-rules` issues 1 to 13. First the rulebase as a thing that the shared code knows, then `rules`, then `move`. Profiles can go beside it | A, C5 | None. Read 6 of foundation-changes with the first rule; it can make a request needless |
| **E. Network** | `network` issues 3 to 12. Whichever of D and E comes first opens the area `network`, because QoS, NAT and PBF rules are in it, and only one of them makes `qos-profiles`. VPN first, then zones and interfaces, then routing. The disputed resources last | A, C8. The SDK (issue 2) for a disputed resource, if the service does as the specification says | Read 3 for the disputed ones (issues 9, 11 and 12), and read 4 for logical routers (issue 12) |
| **F. Prisma Access** | `sase` issues 2 to 12: `deployment`, then `mobile-agent`. Service connections and remote networks name tunnels of E | B, E for tunnels, D for `move`, C10 | Read 6 for several tunnels of a remote network (issue 6) |
| **G. Seeing what happens** | `setup-and-operations` issues 10 and 11, and `sase` issues 1, 20, 21 and 22: `operations`, alerts, ADEM | A, C9, C11. Issue 8 of `setup-and-operations`, flags that repeat, which is in B | None |
| **H. ZTNA** | `sase` issues 13 to 19 | `sase` issue 1 of G for the region, C9, and the SDK (issue 13) | None. What no tenant can show ships as not tried |
| **I. `workflows deploy`** | Splitting `import`, then the workflow | B to F, C6 | None |
| **J. Parity** | One test types every command of `old-commands.txt` with its flags. The remaining live checks, the skill, the guide | all | All that are left |

C, D, E and G do not depend on each other, with two exceptions: D and E share the area `network`, and whichever of them first needs a gap of [ARCHITECTURE](ARCHITECTURE.md), section 4, builds it. If the maintainer needs one sooner, change the order. If G goes before B, build issue 8 of `setup-and-operations` first: the questions to firewalls take `--device` more than once, and that issue needs nothing else of B. An area adds its rows to the table of old wordings and its tests when it lands, as in step 2.

### What is open

Everything in the table is built, but for the held-back resources. A live check has not stopped a milestone: what waits for one ships as not tried, or is held back.

| Open | Issue | What it holds up |
|---|---|---|
| Live checks of `setup` and `jobs` (B) | #220 | Nothing in the code. `setup devices update` is built and was never tried with a real firewall |
| Live checks of objects and identity (C) | #234 | Nothing in the code. The disputed fields and the change of a HIP object were tried with raw requests on 2026-12-28 and are built (#349, #351) |
| The rest of the shared configuration, Prisma Access and the reports (D to G, I) | #270 | Nothing in the code. Nearly every command was tried on 2026-12-26 (#308). More followed on 2026-12-28. Not tried: a rule that matches traffic, `--admin all`, several firewalls in one push, turning on mobile users, `bgp-routing reset` and changes of settings of the whole tenant |
| ZTNA Connector (H) | #273, scm-sdk-rs #41 | The same, and `create` and `update` of its subnets |
| Parts of a push and of the questions to firewalls that nobody has tried | #220 | Nothing in the code. `--admin all` and other administrators, and several firewalls |
| Automatic tag actions | #235 | The whole resource. It waits for scm-sdk-rs #34 and check L9 |
| The other resources of [C8](#what-c8-covers) | #351 | Nothing in the code. All six worked with a real tenant in a snippet. Not tried: `update` of a redistribution, three of its seven ways but with raw requests, `export` and `import` of a logical router, a push of BGP route maps, their redistributions and logical routers, and a sign-in with a neighbour |

What was tried on 2026-12-24, on one tenant that had no firewall then: labels, snippets, variables, tags, addresses, folders below `ngfw-shared`, `commit --dry-run` and `jobs list`. A folder directly below `All` was refused with HTTP 500, and `commit` with HTTP 400.

On 2026-12-25, with one firewall: two pushes of its folder were delivered (#240), and `operations local-config list` and the questions `interfaces`, `rules` and `logging-service-status` worked. `route-table` came without data (#284).

On 2026-12-26, nearly every other command (#308). DESIGN has what it showed.

### Milestone A

When it is finished, `scm firewalls objects` and `scm sase objects` have tags and addresses with every everyday command, and every old `strata` wording gets the right error. The issues, in order:

**A1. Record the decisions.** *Docs only.*
Write the answers to C1 to C12 into this file. Change what section 10 lists in DESIGN, ADR 0002 and GLOSSARY, as far as it is decided and does not describe a command as working. Point AGENTS.md to `docs/configuration/` as the work in progress.
*Done when* no two of these documents contradict each other, and the glossary has: candidate configuration, commit, configuration job, device job, snippet, label, rulebase.

**A2. Build releases for size.**
`Cargo.toml` has no `[profile.release]`. Measured with 64 more resources, the program grows from 74 to 102 MB as it is built now, and is 59 MB with `strip = "symbols"` and `opt-level = "s"` (foundation-changes, section 6). Add that profile, and let `scripts/ci/check-static-binary.sh` and `check-macos-binary.sh` print the size.
*Done when* CI is green on all jobs, the size is in their output, and a panic of a release build still names its file and line.

**A3. Open the domains `firewalls` and `sase` with `objects tags`, read only.** *Needs A1.*
Add the module `shared/` with a function that returns the area `objects`, and `firewalls.rs` and `sase.rs`, which call it. Both land together, because the grammar test compares them. Turn on the SDK feature `strata-objects`. Turn `strata_calls!` of `resource-sketches.rs` into one macro for the reading calls, with `containers` as an argument. All its lists go through one function that refuses an answer without a `total`. `tags` has `list` and `get`, with `--folder`, `--snippet` or `--device`. An area that has no command yet is not in the tree, as DESIGN section 2 says of areas. Take the two domains out of `NOT_AVAILABLE_YET` in `cli.rs`.
*Done when* `tags list` and `get` give the same answer under both domains, tests cover a list in pages, one without a total, one that is cut off, a name that lives in another folder and a name that two items have, and the site, DESIGN and the skill have the first commands.

**A4. Show both spellings of a shared command.** *Needs A3.*
Help of each shared command and group ends with the same text in both domains: both spellings, and that the folder decides what it touches, or only that the domain does not where not every command takes a folder. A pass over the finished tree adds it, not each description. The reference generator writes each shared area once, as `shared-objects.md` and so on, and the pages of the two domains link to it. It finds out what is shared from the tree or the mark, not from a list of its own.
*Done when* the grammar test fails for a shared command that does not name both, and for a command of one product that does, and no help text is in the reference twice.

**A5. Check a shared description once in each run.** *Needs A3.*
A debug build checks every description each time that it makes the command tree. With 64 resources in both domains, `scm --help` took 243 ms instead of 115 ms, and each test that starts `scm` pays that. The second domain comes from the same function, so its check can be left out.
*Done when* a mistake in a shared description still fails a test, a test shows that it is looked for once, and the pull request has the time before and after, for `scm --help` and for the whole test suite.

**A6. Look at what a real tenant sends.** *Live check, needs A3 and C12. No code.*
Everything about inherited and predefined items rests on an assumption: no specification says how they are marked. Ask the maintainer with the exact commands, which only read. Find out: does the list of a folder have what it inherits, and does each item say its own container? Which items name no container, or have no ID? Is there always a `total`? What does the service answer for a name that is missing, inherited, or only a part of a name? Is `--device` a name or a serial number? Where `scm` cannot show it, such as whether an answer was a bare list, use a small program outside the repository that prints only the shape of the answer.
*Done when* foundation-changes section 10 has the answers to its reads 1 to 5, without any name, address or ID of the tenant, and DESIGN section 3 says what holds. Read 6 needs a rule and comes with milestone D.
*Done* on 2026-12-24, with 8 folders of the dev tenant.

**A7. Tags and addresses with every command.** *Needs A6 for `export` and `import`.*
Add `create`, `update`, `replace`, `delete`, `export` and `import` to the macro and to `tags`, and the resource `addresses`, of which an item has exactly one of four values. An item that the service made, as A6 showed, or that names no container, is shown, but `update`, `replace`, `delete`, `export` and `import` do not touch it, and say why. The error for an item that lives elsewhere names that container. After each change, one sentence says that nothing is live before a push. Until milestone B has `commit`, it points to the web interface. Remove the sketch of addresses. If A6 has not been done yet, ship without `export` and `import`.
*Done when* tests show that an inherited item, and one without a container, is neither changed, deleted nor exported, that an import into a folder with an inherited item of the same name does not change the folder above, and that changing an address from one kind to another leaves nothing of the old one.

**A8. Import into another folder.** *Needs A7 and C4.*
Add `--retarget` to `import`, for every resource with a container. It needs `--folder`, `--snippet` or `--device`, puts each item there whatever the file says, and drops the ID in the file. Without it, a file that names another container is an error, as today, and the error names the flag. The dry run shows for each item the container in the file and the new one.
*Done when* an export of one folder can be imported into another without editing it, the first folder is unchanged, and a file with items of several folders is covered by a test.
*Done.* The version in the file is dropped as well, if it is that of an item in another container.

**A9. Answer every old `strata` wording.** *Needs A3.*
Today `strata objects addresses backup` names only the area, `strata network nat-rules` also names `sase`, which will not have it, and the short forms `strata commit` and `strata jobs` have no entry. Do not write 715 entries: one table has a row for each of the 114 groups with its old short names, its new name and the domains that have it, and one list turns the verbs (`backup` into `export`, `load` into `import`). An error may name a form that is still to come, but it has to say so. Flags that are the same everywhere, such as `--position`, `--on-conflict`, `--set`, `--exact-match` and the `--add-…` family, have one entry each for all of `strata`. The migration page gets one table of groups and one of flags.
*Done when* a test inside one process types every line of [old-commands.txt](old-commands.txt), also with the other names, and compares the error with the table and the page. A few run as real processes under both names. The flags of single resources come with their areas, and milestone J checks [old-flags.txt](old-flags.txt) whole.

## 9. Risks

| Risk | What to do |
|---|---|
| A change lands in the folder above, and with the next push on every firewall below. | Requirement 1, the tests of A7, and live check A6 before `export` and `import`. |
| The service behaves differently from what the SDK and the vendor's files say. The SDK's author tried only lists, and creating and deleting five kinds of item, without a push. | Each area file lists its unknowns and its live checks. Take the safe reading, say so in DESIGN, and settle it under C12. |
| The first real push breaks something, because no reading shows what it does. | Only on a folder with nothing in it or with a test firewall, while nobody else works on the tenant, and not with `--admin all` ([setup-and-operations](areas/setup-and-operations.md), section 10). |
| A changed VPN or routing key only shows itself after a push, when the tunnel is down. | Requirement 8. Only what a live check has shown to stay goes back by itself. Whether a tunnel then still comes up was not checked. |
| One item that the SDK cannot read makes the whole list fail. Decryption rules for inbound inspection will do that if the service follows its specification. | An error that says so, never a shorter list. Issues for the SDK, and reading without its types where a real item needs it. |
| The program and the test suite grow with about 100 resources. | A2 and A5. Watch the time of the CI jobs: `tests` stops after 60 minutes, `lint`, `msrv`, `macos` and `musl` after 30. |
| Nobody has a tenant with ZTNA, ADEM or a certain interface. | Ship it as not tried, and say that on the site, as step 2 did. |
| The shared implementation grows an option for each odd resource. | Two resources need it, or it stays in the domain's own code. |

The gaps in the SDK, with their issues in cdot.io/scm-sdk-rs. None stops milestone A or B. Automatic tag actions and ZTNA wait for theirs, and perhaps the disputed resources of E.

| Gap | Issue | Matters to |
|---|---|---|
| `fetch` returns the first item if none has the name, and `list_all` stops at a short page | #37 | everything. `scm` uses neither |
| An answer without `data` is an empty list, and a bare list gets its own length as `total` | #37 | everything. `scm` can notice only the first |
| `exact_match` and the `exclude_…` options are never sent | #37 | nobody any more |
| `QosRuleClient::create` cannot send the rulebase | #38 | D |
| `ssl_inbound_inspection` of a decryption rule is a text, not an object, and types for answers insist on fields that may be missing | #38 | D |
| Automatic tag actions use calls that the specification does not have | #34 | C |
| Names and types of six network resources differ from the specification. Post-quantum keys and OSPFv3 settings are not typed | #35 | E |
| The secret of an IKE gateway and of PPPoE is required in answers | #42 | E |
| The value of a variable can be an object and is read as a text | #40 | B |
| Devices use `displayName` where the specification has `display_name` | #40 | B |
| `list_jobs` with a parent filters one page only, and `commit_and_wait` loses the ID of the job | #39 | B. `scm` uses neither |
| `advanced` of the routing questions to firewalls cannot be sent | #39 | G |
| `ip_subnets`, `message` and `port` of ZTNA have other types than in the specification, and 17 calls do not send the region | #41 | H |
| BGP of remote networks with several tunnels is in another place than in the specification | #41 | F |
| No clients for certificates and profile groups, which other items name | #43 | after 1.0 |
| About 0.2 to 0.3 MB of program for each resource, most of it to read types | #44 | A |
| One item without an ID makes the whole list fail | #45 | everything |
| The error format of Strata was not read, so a refusal had no reason. Fixed in 0.13.1, which `scm` has since #278: the code and a documented message are read. The one real refusal that was read, on 2026-12-25, has this form | #46 | everything, above all the push in #240 |
| Listing saved configurations makes an empty list of an answer without content | #47 | nothing: `scm` asks without that client |
| Applications, HIP objects and other objects: calls and fields that differ from the specification | #36 | C |

## 10. What has to change in DESIGN, the ADRs and other documents

A1 (#199) wrote what is decided and hangs on no live check. The rest goes with the behaviour, and the last column says with which. All of these commands are built now, and their rules are in their sections of DESIGN.

| Where | Today | What it has to say | State |
|---|---|---|---|
| ADR 0002, last consequence | Only `strata` is replaced, "the rest of the command stays the same" | The names of areas and resources stay. Verbs and flags follow the common grammar, and not every resource is in both domains | Done |
| DESIGN 2, tree and shared configuration | Zones only in `firewalls`; zone protection, interface management and DHCP are not named | C1, and the three under `firewalls` | Done |
| DESIGN 3, common flags | "Rules also need `--rulebase`" | Not PBF rules, which have none | Done |
| DESIGN 3, common flags | `--folder` and `--device` say where a command acts, and take one value | In `commit` a folder is what is pushed, and in the questions to firewalls a device is whom to ask. Both can be repeated there | Done |
| DESIGN 3, `commit` | Nothing about whose changes go | C2 | Done with B6, in section 10 |
| DESIGN 3, short names | No `edl` | Add it | Done |
| DESIGN 3, finding an item | An item without a container is not mentioned, and the code counts it as living where one looks | It is the service's own (requirement 1) | Done with A7: an item without a container, or without an ID |
| DESIGN 3, "A name needs one of those flags" | Holds for every item with a container | Not where the service has one fixed folder, as for service connections and the mobile agent | Done with F, in the sections of Prisma Access and of mobile users |
| DESIGN 3, `--start` and `--end` | Sent in UTC as RFC 3339 | ADEM and alerts take whole seconds. What the user types stays the same | Done with G1 and G3 |
| DESIGN 3, export and import | Nothing about order, rulebase or another container | C4, C5 and the rulebase in an export | C4 done with A8, order and rulebase with D3 |
| DESIGN 3, "A change that asks" | The auth settings of the gateway are the only exception | C10. `commit`, an action, asks as well (C3) | Done, `commit` with B6 and the rest with F4 |
| DESIGN 5 | Names `commit` and `jobs` in one row, without the short forms and without the new form of `jobs`. Says that `workflows deploy` is not available yet | The table of groups, the flags of `workflows deploy`, and what no error can tell: `commit` waits and asks, `--limit` is a total, a list flag of `update` gives the whole list | Done: the table of groups, on the migration page, and the flags that all of `strata` had. The flags of `workflows deploy` and of single resources, and what no error can tell, are on the migration page too |
| DESIGN 5, what 1.0 leaves out | Nothing of `strata` | Section 5 above, and the files of C6 | Done: what 9.x has, also the two backups that get no `export`. The rest of section 5 was never in it |
| DESIGN 6 | No region. A command acts on exactly one tenant | C9 and C11. GLOSSARY says the same of a tenant | Done with G |
| DESIGN 7 | A list of the commands that print a report and then fail | Those of this step that do, such as `jobs wait` for a job that failed | Done. `commit` and `jobs wait` print nothing then. `workflows deploy` and the captures of ZTNA print a report |
| GLOSSARY, container | An item lives in exactly one | One that names a snippet and a folder lives in the snippet alone, as A6 showed | Done with A7. A1 had written that it lives in both |
| GLOSSARY | No words for this domain. "Deployment" is a gateway of a customer, "Location" a word to avoid for a container | The words of A1. With their areas: remote network, service connection, bandwidth allocation, compute region, termination node, location, connector, connector group, local configuration. `sase deployment` is only the name of an area | Done. A local configuration is there as saved configuration, and a compute region in the entry of the bandwidth allocation |
| `tests/grammar/registry.rs` | `network zones` only in `firewalls` | C1 | Done with E. The old wording of zones names both domains since A9 |
