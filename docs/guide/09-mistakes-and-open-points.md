# 9. Mistakes and open points

Most of `scm` is tested well, against a server that the tests start themselves. Only a part was tried with a real
tenant, and there was only one. This page says which part, what went wrong on the way, and what is open. It was written
on 2026-12-27 from the history in git and the documents, and brought up to date on 2027-01-02. That tests failed on the
old CI machine is in none of them. The open issues were compared with Forgejo on 2027-01-02.
Days and times of commits are those of the owner (UTC-6), as on [page 1](01-what-happened.md#the-timeline).

## What to remember

- **A green test does not mean that the service agrees.** The test servers answer what we believed. The live
  checks found faults that all tests had passed.
- **"Nobody knows" is a result.** The help and the docs say it where it is true. Do not delete such a sentence without a
  real answer.
- **All live results come from one development tenant,** most of them from one folder or snippet and one firewall.
  Yours can behave differently.

## What went wrong

### Found with the real tenant

All of these were in `main`, with green tests. A **push** sends the changed configuration to firewalls or to Prisma Access.

| What happened | Why | What `scm` does now | Fixed in |
|---|---|---|---|
| `scm` waited until its time limit for a push that had already failed, and said that it had not failed | A failed delivery ends with the status `PUSHFAIL` and the result `FAIL`, and not with `FIN` | Only `FIN` with `OK` is a good end | `a4a7be11` |
| The same for a question to a firewall | The real state is `fail`. The vendor's document says `failed` | Both end the waiting | `59448b27` |
| Changes of anti-spyware and vulnerability profiles failed | The service refuses the folder or snippet in the body. For vulnerability profiles it wants it in the query. Without that it answers with the new values **and changes nothing** | Each is sent as the service wants it | `421d49bd` |
| A message named the wrong rulebase for a rule in a snippet | There the service gives the rules of `pre` and `post` in one list, and no field tells them apart | `scm` names none and says why | `2ffedf55` |
| An item in `Remote Networks` or `Service Connections` was taken for one of the vendor's, and every change was refused | The answer for one ID leaves out the folder | `scm` takes the folder from the list | `17aeafe7` |
| Items of `sase deployment` were not found by their name | Asked for a name, the service answers with the item alone and no list | That form is read too | `6c230abe` |
| Agent and tunnel profiles could not be changed | The service answers with a list of one, which the SDK cannot read | `scm` reads it | `4b24dcea` |
| The addresses of a user location were lost without an error | The vendor's document has them below `choice`. The service drops that and has them at the top | They are sent at the top | `2f6b8abf` |
| Settings of the shared infrastructure could not be read | The real answer has another form than the document | It is shown. A change is refused if it could lose something | `923e2d78` |
| Entries with the names of snippets stood among the rules | They are the places of attached snippets | They are shown, and every change of one is refused | `7f4eb14c` |
| `setup folders delete` said "deleted", and the folder was still there (#348) | The service answers HTTP 200 for a folder with another one below it, and deletes nothing | `scm` looks afterwards, and warns before | `b822dccc` |
| Fields of applications and filters were lost without an error (#349) | The service drops a name that it does not know, and the SDK had such names | `scm` sends the names of the service, and refuses any other | `d8ebd775` |
| The description of a region, an HTTP profile or a logical router was lost without an error (#350, #351) | The SDK has the field, the service has not | It is refused | `19d65b19`, and `334f74f7` for the logical router |
| `scm` refused `snmp` of a management profile, and its help allowed a prefix list without entries | Both were believed from documents. The service keeps the one and refuses the other | Both are right now, and were tried again | `6a0c5b77` |
| A session of runtime security could not be shown (#337) | The service sends `null` for a latency, and the SDK knew only a missing one | It is read | `2f32d17a` |
| The first real changes in the AI Gateway showed several faults (#187) | The service leaves out what nobody set, and adds fields by itself | `scm` compares before and after, and knows both | `e3faaf73` |
| `scm` refused `10.0.0.5:8080` on the egress allowlist of the AI Gateway, so an MCP server at a private address could not be used (#381) | Nobody knew if the service takes a port, and `scm` refused it. A real change then showed that it does, and the vendor's page says that a private address needs one | A host or an IPv4 address can have a port. A private address without one gets a message | `cead75c2` |

**What to learn:** the vendor's document, the SDK and the service can say three different things. Only the service
counts. And an answer with the new values is no proof of a change: read the item again.

### Found by tests and reviews

[PROMPT.md](../airs/PROMPT.md#what-the-last-session-learned) says of the foundation: each issue had real defects that its
own tests missed, "mostly about lost data and secrets". Examples from git:

| What | Fixed in |
|---|---|
| A change could lose the secrets of a gateway deployment | `cabafbe0` (#180) |
| Secrets of MCP integrations and servers could be lost or shown | `b0fd4f2f` (#181) |
| A tenant was not found while another `scm` changed it | `f17a6358` (#98) |
| The first sketch of a list with `next_offset` took 0 for "more follows". For this service it is the end | `69cef4de` (#42) |
| A stored LDAP password could have gone to a new pair of address and port without being asked for. A review for security found it before the merge | `06aaf521` (#354) |
| An import with an unknown kind, such as `protocol: {sctp: …}` over a service with `udp`, sent both kinds | `1cf53df7` |

### In the tests and in CI

**CI** is what runs all checks for each pull request.

| What | Why | What was done |
|---|---|---|
| The test harness could wait for itself when it ended a child process | A fault in the harness | `6df08fc9` (#174) |
| Children of the harness got open files that were not theirs | Same | `70c12219` (#163) |
| Three tests with a time limit failed on a busy machine | They measured the clock on the wall. 2.6 seconds of work took 11.5 on two cores | They now measure the time of the processor, `8eaf4d88` |
| Two tests failed together, now and then (#382) | One ended its server to have an address where nothing answers. The server of the other got the port, and with it the request | `ClosedPort` keeps the port, `eb0f7776` |
| A test waited 30 seconds for a program that a signal should have ended (#382) | The tests were started in the background of a script, where a shell lets every program ignore SIGINT. The issue supposed that the signal was lost on a busy machine, and that was wrong | The harness gives a program the default for SIGINT and SIGTERM, `a7b8520c` |
| Every program that the tests started on the Mac hung before its `main`, from the evening of 12-24 | macOS could not log what the sandbox refused, and never came back | The sandbox refuses the same, but without the log, `135f0494` |
| The Linux job was stopped after 30 minutes, although nothing was wrong | The tests had grown with each area | A limit of 60 minutes, `7f0cba8c`. Then jobs side by side, `bb50a59e`, and a faster program in the tests, `45c1e64f` |
| **Tests failed twice on the old CI machine `pve`. Nobody ever found out why** | **Not known** | CI moved to the owner's workstation, `bafe7260` (#317) |

The move to the workstation is no repair. Since then two runs of `main` failed on a commit that had passed just before:
`tests` on 2026-12-29 and `macos` on 2026-12-30 (#387). The port that two tests got may have been the reason each time:
the test that gave it up was already there. Nobody can say, because the names of the tests that failed were not written
down. So if a test fails once without a reason, do not just start it again: note its name and what it said.
[Page 7](07-testing-and-ci.md#a-test-that-fails-only-sometimes) has the reasons that were found, and how to look for them.

### In the way of working

| What happened | Better |
|---|---|
| The first documents came from reading only. They wrote down what the vendor's documents say, and part of it was wrong | Mark what nobody has seen as unknown. Try it early with a read that changes nothing |
| Two days of building came before most commands of `firewalls` and `sase` met a real tenant. Eight fixes followed in one evening | Try the first resource of each new kind before you describe ten more like it |
| `scm tenancy` was built, and removed seven hours later | Ask whether a domain is wanted before building it |
| Sentences like "nobody has tried this" stand in many places. The live tests of 12-26 made many of them wrong at once: `07ea5cb3` changed 113 files | After a live check, search for the old sentence in all places. Five more were found and corrected while these pages were written |

## What `scm` cannot do

| What | Why | What to do instead |
|---|---|---|
| Install with npm or Homebrew | Both are planned | [Take an archive](03-using-scm.md#install-it), or build it |
| Undo a push | The SDK has no call for it | Look first: `commit --dry-run`. In the web interface, [Config Version Snapshots](https://docs.paloaltonetworks.com/strata-cloud-manager/navigation/configuration-scm/operations/config-snapshot) can restore an earlier version. Nobody has tried that here |
| Show what exactly a push will change | `scm` cannot get that | The web interface. The dry run shows the folders, whose changes, and the running jobs |
| Push one item, one snippet or one firewall | A push takes whole folders | A test folder with one firewall |
| Delete a workspace | The service has no call for it | Use `--dry-run` before you create one |
| Manage tenants in the cloud | Decision D7 | The web interface |
| Put rules in the order of a file | `import` moves none (C5) | `move`, for the kinds of rule that have it. NAT and PBF rules cannot be moved |
| Keep every secret during a change | It keeps those that the service was seen to take back, see [encrypted secrets](#encrypted-secrets-309). BGP of Prisma Access, for example, is not among them | Keep the secret in a private file |
| Run the MCP service, whole HTML reports or named scanners | [Left out of 1.0](../DESIGN.md#what-10-leaves-out) | prisma-airs-cli |

## What is held back

**Held back** means: the vendor's documents and the SDK disagree, so `scm` leaves the command out instead of guessing
(C8). The [whole list](../DESIGN.md#what-10-leaves-out) is in the design.

| Resource | What is missing | What it waits for |
|---|---|---|
| `objects auto-tag-actions` | All of it | The right calls in the SDK (scm-sdk-rs #34), then a live check (#235) |
| `sase ztna subnets` | `create`, `update`, `replace`, `import` and `export` | A tenant with ZTNA Connector (#273, scm-sdk-rs #41) |

The program tells you:

```text
$ scm sase ztna subnets
error: a command is required
  commands: list, ls, get, delete, rm, filter-values
```

## What was tried with a real tenant

| Part | Worked | Not tried, or refused |
|---|---|---|
| `firewalls` and `sase`, everyday commands | Nearly all, on 2026-12-26, most of them in a snippet. Not with every flag. All of HIP objects, applications and application filters again on 2026-12-28, with their new fields | `quarantined-devices`: `list` and `create` were HTTP 400. |
| Lists of `firewalls` and `sase` | 122 of 130, 65 of them with items | The 8 that failed are in #270: `objects regions`, `objects quarantined-devices` and `network qos-profiles` in both domains, and `network route-access-lists` and `route-prefix-lists`. All but `quarantined-devices` (HTTP 400) worked later that day, but of all folders `qos-profiles` takes only `Remote Networks` and `Service Connections`. Not among the 130: the 9 lists of ZTNA, all HTTP 424, and `mobile-agent locations`, which has no `list`: its `get` was HTTP 500 |
| `firewalls network`: `dns-proxies`, `interface-management-profiles`, `route-prefix-lists` | Every command, on 2026-12-29, in a snippet | A push. An interface that is there, for a DNS proxy |
| `firewalls network`: `bgp-route-maps`, `bgp-route-map-redistributions`, `logical-routers` | On 2026-12-29, in a snippet: every command of route maps; every command of redistributions, in four of seven ways; every command of a router with BGP and OSPF, but `export` and `import` of one with a static route | A push. Three ways of a redistribution but with raw requests. A sign-in with a neighbour (#351) |
| `firewalls setup devices` | `list`, `get`, and `update` of the description, with one firewall | `update` of the display name |
| `commit` | A folder with one firewall, `Mobile Users`, `Remote Networks`, the three folders of Prisma Access together, and two pushes at once | `--admin all`, another administrator, several firewalls. `Service Connections` alone was committed, but not delivered. A folder without a firewall was HTTP 400 |
| Rules on a real firewall | All kinds, enabled. Only security rules were seen in the firewall's own answer | **A rule that matches traffic** |
| `workflows deploy` | Files of every area, and one push to a firewall | A push of Prisma Access. `--if-exists`, but for dry runs |
| `sase deployment`, `mobile-agent` | DNS servers, remote networks, service connections, most profiles | Locations and bandwidth allocations, but for their lists. Turning on mobile users, `bgp-routing reset`, any setting of the whole tenant |
| `sase ztna` | **Nothing.** Every list was HTTP 424, most likely for want of a license | Everything (#273) |
| `sase adem` | 12 of 13 reports answered, without data | `route-hops` was always HTTP 400 |
| `sase insights` | `query`, and `alerts` but `get`. The tenant had no alerts | `alerts get` |
| `incidents` | `list` with each filter and `get`, with 59 incidents (2026-12-27) | A list of more than one page |
| `dlp` | Every command but those in the next column, with test items (2026-12-28) | `get`, `update` and `content` of an incident, and `get` and `content` of a report: the tenant has none. `get` and `delete` of an EDM dataset |
| `browser` | Every command but those in the next column, with test items (2026-12-28). `--published` (2026-12-30) | `--published` of an item that differs between the draft and what is published, and `get --published` of a tag, a device group or a section that is published. `get` and the actions of a device, and of a user request; `get`, `update` and `delete` of cloud storage; `get` of an IdP application sync. The tenant has none of these |
| `firewalls operations` | `interfaces`, `rules`, `dns-proxy`, `logging-service-status`, and `local-config` | The questions about routing gave no data, because the firewall has advanced routing. Several firewalls at once |
| `doctor`, `iam`, the migration of tenants | `doctor`, `iam roles list` and the migration | [PROMPT.md](../airs/PROMPT.md) names no other command of `iam` |
| `subscription` | `instances list`, with 17 instances (2026-12-27) | `licenses list` was empty, so a real license |
| `airs runtime` | `scan`, `scan-batches start`, topics, API keys | Many single points, on [its page](../../docs-site/docs/runtime.md) |
| `airs gateway` | Reading, telemetry, and some changes of integrations, providers, guardrails, API keys and configs | **Requests to a model (`inference`, #271).** Limits, sign-in settings, plugins, and changes of MCP servers and deployments |
| `airs redteam` | Some lists, also of other workspaces (2026-12-30), and reading prompt sets. In another workspace, a prompt set was created, changed and archived | **Any scan (#271),** and every other change |
| `airs supplychain` | Every command for models, with a scan of one small public model. `scan` of a small skill. Groups, their members, rules and overrides (2026-12-27) | Models from other sources than Hugging Face. **AgentGuard (#271):** the service account got HTTP 403, so nobody has seen a real answer |
| `workflows workspace-bootstrap`, `gateway-provider-onboard` | At most dry runs | Real runs |

Sources: the 122 of 130 lists are in the head of the [PRD](../configuration/PRD.md). The pushes are in
[Shared configuration](../../docs-site/docs/shared-configuration.md#push-the-changes), `deploy` in
[Deploy a folder of files](../../docs-site/docs/deploy.md), ADEM and alerts in
[Alerts and reports](../../docs-site/docs/insights.md), and ZTNA in [ZTNA Connector](../../docs-site/docs/ztna.md). Each
page of the [docs site](../../docs-site/docs/index.md) says it for its own commands.

### If you try something with a real tenant

The first rule is D5 and C12 in the two PRDs. The others are how the live checks were planned in
[the area files](../configuration/areas/foundation-changes.md#10-unknown) and the PRD:

1. Ask the owner first, with the exact commands.
2. Use the development tenant, and there a snippet or a folder of your own, with names that begin with `scm-cli-test`.
3. Run each change with `--dry-run` first.
4. Never push with `--admin all`, and not while somebody else works on the tenant.
5. Remove what you made.
6. Write down what you saw, with the date, and never a name, an address or an ID of the tenant.

## What is open

| Issue | What is open | What you can do |
|---|---|---|
| #347 | The first public release. The repository and the docs site are public. Archives of 0.1.5 are on GitHub, and prisma-airs-cli 9.11.0 warns about its command `scm`. npm and Homebrew are not decided | Is for the maintainer |
| #271 | Requests to models, red team scans and AgentGuard were never run on a real tenant. Red team scans use quota | Needs the owner, and for AgentGuard a role that nobody knows |
| #273 | ZTNA Connector: no tenant to try it on | Needs a tenant with the license |
| #338 | `dlp`: a real incident, a report and an EDM dataset | Needs traffic or a scan that breaks a DLP rule |
| #341 | `browser`: a real device, a user request, cloud storage and an IdP application sync | Needs somebody who signs in with Prisma Browser |
| #270 | The rest of the live checks of shared configuration and Prisma Access: traffic, mobile users, settings of the whole tenant | Needs a tenant where that harms nobody |
| #220 | Live checks of `setup`, `jobs` and `commit`: the display name of a device, `--admin all`, several firewalls | Needs a second firewall, and the owner's word for `all` |
| #234 | The list of quarantined devices, which the service refused. The rest is answered | Needs a tenant where quarantine works |
| None known | BGP route maps, their redistributions and logical routers were changed only in a snippet that nothing used. #351 is closed | A push to a firewall that may lose its network |
| #235 | Automatic tag actions. On 2026-12-28 the service refused every call with HTTP 403, also those that only read | Waits for the SDK, and for a service account that may do it |
| None known | Whether a sign-in works after a push, if `scm` sent the encrypted secret back. #309 is closed | Try one after your first push of such an item: [below](#encrypted-secrets-309) |
| #387 | Why two CI runs of `main` failed on 2026-12-29 and 12-30, and tests on `pve` before that. #317 only moved CI away from it | Read the logs of the two runs in Forgejo, if they are still there |

All steps of the release plan are built. The newest version, 0.1.5, is [out](08-sdk-and-releases.md#releases) for everybody,
and it has the commands that nobody has tried too. The [README](../../README.md#never-tried-with-a-real-tenant) and the
[changelog](../../CHANGELOG.md) list them for the users in short. If one of them is tried, correct both.

### Encrypted secrets (#309)

Strata Cloud Manager gives some secrets back as another text, encrypted, which begins with `-AQ==`. The owner decided on
2026-12-29: **if you say nothing of such a secret, `scm` sends that text back,** and the item keeps its secret. So a
new description needs no password. This is new in 0.1.1. How to use it is on
[page 3](03-using-scm.md#items-with-a-secret).

| Secret | Tried on |
|---|---|
| `passcode` and `uninstall_password` of an agent profile | 2026-12-26 |
| `bind_password` of an LDAP profile, `secret` of RADIUS and TACACS+ servers | 2026-12-28 |
| Pre-shared key of an IKE gateway, `secret` of BGP, password and MD5 keys of OSPF authentication profiles | 2026-12-28 |
| Password of a server of an HTTP profile, of an external dynamic list, and for PPPoE of an Ethernet interface | 2026-12-29 |
| In a logical router: the password and MD5 keys of OSPF, and the keys of OSPFv3 for `ah.sha1`, `esp.authentication.sha1` and `esp.encryption`. `scm` treats the keys of other algorithms alike, but nobody has tried them | 2026-12-29 |

**How that was shown:** the same clear secret always gives the same encrypted text. After a change with the encrypted
text it was still the same, so the service had not taken it for a new password. On 2026-12-29 `scm` itself then changed
an item of every kind without its secret, and each kept it. Of the secrets of a logical router, that was only the MD5
key: the others were tried with raw requests. **Nobody has checked a sign-in with a
real server after a push.** Try one after your first push of such an item.

What holds:

- Only the text that the service has for this very item at that moment goes back. You cannot give one yourself, and an
  export has `[redacted]` in its place.
- In a list, a server or key keeps its secret by its name, not by its place. A new or renamed one needs its own.
- A server with another address needs the secret again, so that a stored one never goes to somebody else's server. So
  does one with another certificate profile, and an LDAP profile with another setting for TLS. A key of OSPFv3 needs it
  again with another `spi` or algorithm.
- If the service shows anything else, such as a mask, the change needs the secret again.
- Every other secret is still needed with each change: post-quantum keys, dynamic DNS, the keytab for single sign-on, BGP
  of remote networks and service connections, and what is in the `format` of an HTTP profile.

**Do not extend that to another secret on your own.** Try it on a real tenant first: a change that leaves out the secret
of LDAP, BGP, OSPF (`password`), HTTP or PPPoE removes it, without an error.
