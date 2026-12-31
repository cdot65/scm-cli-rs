# Changelog

What is new in each version of `scm`, for the people who use it. The text of a section is also the text of its release. A number such as `#309` is that of an issue in the tracker of the maintainer, which is not public.

<!-- The date: when the release is cut, the maintainer adds it to the heading, as in "## 0.1.0 (2027-01-31)", in the commit that gets the tag. docs/RELEASING.md has the other steps. The links are whole addresses, because the text also stands on the release page. The number of an issue is code, because GitHub would make a link to another one from it. -->

## 0.1.5 (2026-12-31)

- **`airs gateway egress-allowlist` takes a port,** such as `10.0.0.5:8080` or `models.example:443`, with `create`, `update`, `replace` and `import` (`#381`). Earlier versions refused every port, although the service takes one and [needs it for a private IP address](https://portkey.ai/docs/aigw/product/administration/egress-allowlist). A dry run says so if you leave it out there. `scm` now refuses what ends in a number and is no IPv4 address, such as `10.0.0.555`.
- HTTP 400 with the code `AB01` is explained for `update` of `integrations` and `mcp-integrations` too, and not only for `create`: the error names the known causes, such as a new host that is not on the egress allowlist yet. [What to do when a server gets another address](https://cdot65.github.io/scm-cli-rs/gateway#when-a-server-gets-another-address)

## 0.1.4 (2026-12-31)

- `commit` says that `scm` cannot take a push back, and no longer that nothing can: by the vendor's documentation, the web interface of Strata Cloud Manager can [restore an earlier version](https://docs.paloaltonetworks.com/strata-cloud-manager/navigation/configuration-scm/operations/config-snapshot). Nobody has tried that for `scm`.
- `browser publish` says how to go back: change the items back and publish again. It said that nothing can take a publish back, but the vendor documents that a published change is [reversed by publishing a new version](https://pan.dev/prisma-browser/guide/direct-actions/).
- The docs have [a presentation](https://cdot65.github.io/scm-cli-rs/guide/) in three parts: setup, command reference and source code architecture.

## 0.1.3 (2026-12-30)

- **`--if-exists skip` or `fail` for every `import` that can create items, and for `workflows deploy`** (`#363`). `skip` leaves an item that is there as it is and creates the rest, and `fail` imports nothing at all if one is there. Without the flag, all is as before: what is there and differs is changed. With a real tenant it was tried with application tags of the browser and a prompt set, and with `workflows deploy` only as a dry run.
- **`airs redteam` has `--workspace`** (`#365`), with the name, the slug or the UUID of a workspace, on every command for targets, adapters, channels, prompt sets, prompts, properties and scans, except `targets metadata` and `targets starter-file`. Without it, they act in the default workspace as before, and their messages now say so. In another workspace with a real tenant, reading was tried, and creating, changing, exporting and archiving a prompt set. Other changes and scans were not.
- **`scm browser` can show what is published, and not only the draft** (`#364`): `--published` of `list` and `get` of application groups, application tags, applications, device groups, and the rules and sections of the policies. A message says so, and `"published": true` in the JSON of each item. Only these commands have it, so no change starts from the published version. [What was tried with a real tenant](https://cdot65.github.io/scm-cli-rs/browser#the-draft)

## 0.1.2 (2026-12-29)

- `firewalls setup devices update --description=""` clears the description of a firewall. 0.1.1 said that it did, but the service kept the old one. The change of a description was now tried with a real firewall, that of the display name not.

## 0.1.1 (2026-12-29)

### What is new

- **A change no longer needs every secret again** (`#309`). If you say nothing of one of these, the item keeps it: the bind password of LDAP profiles, the secrets of RADIUS and TACACS+ servers, the pre-shared key of IKE gateways, the secrets of BGP and OSPF authentication profiles, the passcode and uninstall password of agent profiles, the passwords of HTTP profiles, external dynamic lists and PPPoE, and the secrets of OSPF and OSPFv3 in logical routers (`#351`). **Nobody has checked a sign-in with a real server after a push.** Try one after your first. Another address, or another protection of the connection such as `ssl`, still needs the secret again, and so does another `spi` or algorithm of an OSPFv3 key. So does every change of an item with another kind of secret, such as remote networks with BGP and IKE gateways with post-quantum keys.
- `scm` refuses a `description` of regions, HTTP profiles and logical routers in a file, because the service drops it without an error, and a `tag` of regions, which the service refuses (`#350`, `#351`).
- **New commands to change things:** HIP objects (`#349`), and in `firewalls network` interface management profiles, DNS proxies, route prefix lists, BGP route maps, their redistributions and logical routers (`#351`). All have `create`, `update`, `replace`, `export` and `import`. They worked with one real tenant in a snippet, but nothing of them was pushed to a firewall. A change of a logical router can take a firewall off the network once it is pushed.
- `firewalls setup devices update` changes the display name and the description of a firewall (`#351`). Nobody has tried it with a real one.
- HIP objects take `severity` of missing patches, such as `{"greater_equal": 3}`, `has_malware` of a mobile device, and an encrypted location without a state (`#351`).
- **Applications and application filters take all fields of the service,** such as ports, timeouts, signatures and tags. In a file they have the service's names, and `scm` refuses any other. `--tag` and `--no-certifications` of applications are gone, and `--sub-category` of filters is now `--subcategory` (`#349`).
- `setup folders delete` no longer says "deleted" for a folder that is still there, because another one is below it (`#348`).
- The docs are a site now: <https://cdot65.github.io/scm-cli-rs/>. Errors about old commands link to it.
- Pushes of `Remote Networks`, of all of Prisma Access at once and of every kind of enabled rule were delivered on one real tenant.

## 0.1.0 (2026-12-28)

The first preview of `scm`, one command line for everything managed through Strata Cloud Manager. It is no product of Palo Alto Networks.

**Begin with a test tenant, and run each change with `--dry-run` first. Nothing can undo a push or `scm browser publish`.**

[How to install, check, upgrade and remove it](https://github.com/cdot65/scm-cli-rs#install)

### What it can do

- **`tenant`, `doctor`:** save the credentials of your tenants on this machine, and check that they work.
- **`firewalls`, `sase`:** objects, identity, security, network and setup, with export and import of files, and `commit` to push the changes. For firewalls also saved configurations and questions to live ones. For Prisma Access also remote networks, service connections, mobile users, ZTNA Connector, alerts and reports.
- **`airs`:** workspaces, the AI Gateway, runtime security, AI Red Teaming, and the security of models and skills.
- **`dlp`:** data patterns, dictionaries, data profiles, document types, EDM datasets, filtering profiles, endpoint policies, peripherals, OCR, incidents and reports.
- **`browser`:** users, devices, applications, policies, requests and files of Prisma Access Browser, and the draft with `publish` and `discard`.
- **`iam`, `subscription`, `incidents`:** roles, service accounts, access policies and scopes. Licenses and incidents are only to look at.
- **`workflows`:** copy the tenants of prisma-airs-cli, set up a workspace or an AI provider, and import a folder of files in the right order.

Type an old command of prisma-airs-cli, and `scm` names the new one, or says why there is none.

### Supported systems

- Linux on x86-64 and on ARM (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`), without other libraries.
- macOS on Apple Silicon (`aarch64-apple-darwin`), signed and notarised. If this release has no such archive, it has no program for macOS.
- Not Macs with Intel, and not Windows.

### Another program is called scm

prisma-airs-cli (up to 9.x) and the Python `pan-scm-cli` install a command `scm` too. `command -v scm` and `scm --version` show which one runs: this one answers `0.1.0`. Keep only one, or put this one in a folder of its own.

### Never tried with a real tenant

One tenant was used for all tries. Never tried there:

- **`firewalls`, `sase`** (`#270`): a rule that matches traffic, enabled rules of other kinds than security and NAT, a push of `Remote Networks`, with `--admin all` or to several firewalls, turning on mobile users, settings of the whole tenant, and `sase deployment bgp-routing reset`.
- **`sase ztna`** (`#273`): everything.
- **`airs`** (`#271`): requests to a model, red team scans and AgentGuard.
- **`dlp`** (`#338`): a real incident, a report, and one EDM dataset.
- **`browser`** (`#341`): a real device, a user request, cloud storage that works, and an IdP application sync.

The [README](https://github.com/cdot65/scm-cli-rs#never-tried-with-a-real-tenant) has a longer list, and [the guide](https://github.com/cdot65/scm-cli-rs/blob/main/docs/guide/09-mistakes-and-open-points.md#what-was-tried-with-a-real-tenant) the whole table.

### Known problems

- `scm` cannot show what exactly a push will change. Look in the web interface first.
- [A few commands](https://github.com/cdot65/scm-cli-rs/blob/main/docs/DESIGN.md#what-10-leaves-out) of `firewalls` and `sase` are held back, because the vendor's documents and the SDK disagree. DNS proxies and logical routers, for example, can only be listed, shown and deleted.
- The service refused `quarantined-devices` with HTTP 400, `sase adem route-hops` with HTTP 400, and `sase mobile-agent locations` with HTTP 500.
- Most items with a secret need it again for each change, also if you change only the description (`#309`).
- There is no shell completion. Use `--help` at every level.
