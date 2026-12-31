# scm CLI

The language of the `scm` command line: one CLI for everything managed through Strata Cloud Manager, of which Prisma AIRS is one product.

## Language

### Structure

**Domain**:
A top-level area of the CLI, holding the operations for one product or one shared platform service. Each operation belongs to exactly one domain, except **shared configuration**, which is reached through every product domain that uses it.
_Avoid_: Module, plane, umbrella, category

**Product domain**:
A domain for something a customer can buy on its own.
_Avoid_: Product group

**Platform domain**:
A domain for a service that several products share.
_Avoid_: Common, core, shared services

**Resource**:
A kind of thing a domain manages, such as address objects, security rules or red team targets. Every resource is handled with the same verbs.
_Avoid_: Entity, object type, model

**Item**:
One of the things that a resource holds, such as one address.
_Avoid_: Object, instance, record

**Parent item**:
The one item of another resource that an item belongs to, such as the prompt set of a prompt. A flag names it.
_Avoid_: Owner, container (which is a folder, snippet or device)

**Definition**:
What an item is to be, written in a file.
_Avoid_: Spec, manifest, template, payload

**Singleton**:
A resource that always has exactly one item, such as a tenant-wide setting. Its commands take no item, and it cannot be created or deleted.
_Avoid_: Global setting, single resource

**Shared configuration**:
Configuration that both firewalls and Prisma Access use, such as objects, security rules and VPN tunnels. It has no domain of its own: the same command is reached through `firewalls` and through `sase`.
_Avoid_: Common config, global config, Strata config

**Container**:
The folder, snippet or device that an item of shared configuration lives in. An item lives in exactly one, and folders below it inherit it. If the service names a snippet and a folder for it, it lives in the snippet alone, and the folder only uses that snippet. One that names none, or has no ID, is taken for an item that the service made itself.
_Avoid_: Location (which is a place of Prisma Access), parent item (which belongs to another resource), scope (which also covers workspaces and regions)

**Snippet**:
A container that is not a place among the folders. Folders use it, and then have what is in it. It belongs to the tenant, and is the customer's own or the vendor's.
_Avoid_: Template, fragment

**Variable**:
A named value, such as an address or a port, that other configuration can use in its place. It lives in a container, and its name begins with `$`.
_Avoid_: Parameter, placeholder, environment variable (which belongs to a process)

**Label**:
A name that a customer can give to folders, snippets and devices. It is an item of its own.
_Avoid_: Tag (which is for objects and rules), scan label (which is for a model scan)

**Rulebase**:
Which of two lists a rule is in: `pre`, before the rules of the containers below, or `post`, after them. PBF rules have none.
_Avoid_: Position (which is the place of a rule in its list), policy

**Candidate configuration**:
The configuration of the firewalls and Prisma Access of a tenant with every change that was made, also those that nobody has pushed yet. A change in it does nothing on a firewall or in Prisma Access before a commit. Whether changes of ZTNA are part of it is not known.
_Avoid_: Draft, staged changes, running configuration (which is what works now)

**Draft (of the browser)**:
The configuration of Prisma Access Browser with every change that nobody has published yet. The whole tenant shares one. It is not the candidate configuration: a commit does not touch it, and publishing it does not push anything to a firewall.
_Avoid_: "Draft" alone where the candidate configuration could be meant

**Pending change**:
An item that differs between the draft of the browser and what is published.
_Avoid_: Uncommitted change, staged change

**Configuration job**:
What a commit starts in Strata Cloud Manager. It has an ID and no name, and can have jobs below it, which deliver what it committed to the firewalls and to Prisma Access. It has ended well only if those have too.
_Avoid_: Commit job, push job, task. "Job" alone only where the command says it, because a device job is something else.

**Device job**:
What a question to live firewalls starts, such as one for their routing tables. It changes nothing on them, and its ID is none of a configuration job.
_Avoid_: Configuration job, operation, task

**Saved configuration**:
A version of the configuration of one firewall that Strata Cloud Manager keeps, in `local-config`. It has an ID and a local version, which are not the same, and can have password hashes and keys in it.
_Avoid_: Backup, snapshot, export

**Workspace**:
A part of a tenant's Prisma AIRS that has its own configuration, keys and access. It has a UUID, a name that need not be unique, and a slug. One workspace of a tenant is the **default workspace**, which commands with an optional `--workspace` use without it.
_Avoid_: Project, environment

**Slug**:
The short word by which the AI Gateway knows a workspace, an AI provider, an integration, an MCP integration, an MCP server, a secret reference, a provider or a deployment. No other service knows that of a workspace.
_Avoid_: Handle, short name (which is another spelling of a command)

**Egress allowlist**:
The domains that the AI Gateway of a tenant may call. Each entry is named after its domain, which is a host and can have a port.
_Avoid_: Firewall rule, whitelist

**AI provider**:
A company or service whose models the AI Gateway can call, as its catalog has it.
_Avoid_: Provider alone, which is what a workspace uses of an integration

**Integration**:
An account at an AI provider with its credentials, which the AI Gateway keeps for a tenant.
_Avoid_: Connection, provider

**MCP integration**:
An MCP server outside that the AI Gateway can reach, with what it takes to sign in there. A workspace uses it through an MCP server of its own.
_Avoid_: MCP server alone, which is what a workspace uses of an MCP integration

**MCP server**:
The use of an MCP integration in one workspace, with its own users and its own choice of capabilities.
_Avoid_: MCP integration, which belongs to the whole tenant

**Secret reference**:
The name of a secret in a vault, with what the AI Gateway takes to sign in there. An integration can use it in the place of a key.
_Avoid_: Secret, vault

**Instance**:
In `scm subscription`, an application of the vendor that was set up for a tenant and uses a license, such as Prisma Access. In `scm airs redteam`, an instance of AI Red Teaming.
_Avoid_: Tenant, deployment, subscription

**Deployment**:
A gateway that the customer runs, and that belongs to the AI Gateway of the whole tenant. It has credentials of its own. Not a deployment profile, which is a license of runtime security.
_Avoid_: Instance, data plane

**Organisation**:
The tenant as the AI Gateway knows it. Only `scm airs gateway organisation` speaks of it, and everywhere else it is the tenant.
_Avoid_: Organization, account

**Auth settings**:
What decides who can sign in to the AI Gateway of a tenant: the settings of the identity provider, the domains and the SCIM token. Not how `scm` signs in.
_Avoid_: Login settings, SSO settings

**Plugin**:
What the AI Gateway keeps for a third party that it works with: the credentials, and the integration that they are for. It has an ID and no name. Nothing in `scm` itself is a plugin.
_Avoid_: Extension, add-on

**Capability**:
One tool, prompt, resource or template for resources that an MCP server offers. The AI Gateway finds them and can disable them.
_Avoid_: Function, feature

**Provider**:
What one workspace uses of an integration, with limits and an expiry of its own.
_Avoid_: Virtual key, AI provider

**Config**:
What the AI Gateway does with the requests that use it, such as which providers get them. It belongs to a workspace and has versions.
_Avoid_: Configuration (which is any setting), route

**Guardrail**:
What the AI Gateway checks in a request or an answer, and what it does if a check fails. It belongs to a workspace, unless it is an admin guardrail, and is either for models or for MCP tools. The guardrail inside a security profile of runtime security is another thing.
_Avoid_: Policy, filter

**Admin guardrail**:
A guardrail that is managed for the whole tenant, on the admin plane. It has the same checks and actions, and can still name one workspace.
_Avoid_: Org guardrail, organisation guardrail, global guardrail

**Guardrail check**:
One of the checks that a guardrail can have, such as a search for words. The catalog of them is the same for the whole tenant.
_Avoid_: Evaluator, plugin

**Telemetry**:
What the AI Gateway counted and measured in a workspace, for a window of time.
_Avoid_: Analytics, statistics, usage

**Metric**:
One kind of telemetry, such as the cost or the latency. Each is a **singleton**.
_Avoid_: Chart, graph, report

**Log record**:
What the AI Gateway keeps about one request, such as its model, its status and its cost.
_Avoid_: Log, transaction, trace (which is what `--debug` writes)

**Audit log entry**:
What the AI Gateway keeps about one request that manages it: who sent it, when, from where and to what. Some only read something.
_Avoid_: Audit record, log record (which is about a request to a model), event

**Dimension**:
What the requests in telemetry are grouped by, such as the model or the user.
_Avoid_: Group (which is one value of a dimension, with its numbers)

**Customer app**:
An application that is registered in Prisma AIRS, with the API keys that it uses.
_Avoid_: Application (which is what was scanned)

**Application**:
What the dashboard of runtime security knows under one name and one ID, because it was scanned. It need not be a customer app.
_Avoid_: Customer app

**Session**:
Scans that an application sent under one session ID. Two applications can use the same ID.
_Avoid_: Conversation

**Content**:
The prompt and the response of one scan, as the service has stored them. It is private.
_Avoid_: Payload, scan content, message

**Scan result**:
What the scanner has for one request of an earlier scan, with its action. One scan can have several.
_Avoid_: Scan log

**Scan batch**:
The prompts of one file that the scanner scans in the background. `scm` keeps on this machine what it needs to go on with one, until its results are written.
_Avoid_: Bulk scan, job, checkpoint

**Scan report**:
What each check found in one request of an earlier scan. It does not say whether the scan was allowed.
_Avoid_: Threat report, scan log

**Channel**:
A connection of the network broker, through which AI Red Teaming reaches an application that is not open to the internet. A client in the customer's network keeps it open.
_Avoid_: Network channel. Only the flag `--channel` of `airs supplychain` means another thing, how a scan was started, because the service calls it so.

**Prompt set**:
Prompts that a customer writes for red team scans, kept together under one name. It cannot be deleted, only archived, which takes it out of the everyday list.
_Avoid_: Custom attack, prompt list

**Property**:
A name, such as a department, for which each prompt of a prompt set can have a value. A set has at most two. Neither a property nor a value can be deleted.
_Avoid_: Label, tag, attribute

**Red team scan**:
One run of AI Red Teaming against a target. Its type is static, with the vendor's attacks, dynamic, which works toward goals in conversations, or custom, with prompts of the customer.
_Avoid_: Job, assessment. Without "red team" only where the command says it, because other areas have scans too.

**Attack**:
One prompt that a static or custom red team scan sent to its target. It is successful if the target gave in.

**Goal**:
What a dynamic red team scan tries to make its target do. Such a scan has goals where others have attacks. Also what one prompt of a prompt set is meant to achieve: the customer writes it, or the service makes it.

**Target**:
An AI application, agent or model that AI Red Teaming attacks, with how to reach it and how to sign in to it.
_Avoid_: Victim, endpoint

**Adapter**:
A script that carries the prompts of a red team scan to a target which AI Red Teaming cannot reach by itself, with its variables. The service runs it on a channel.
_Avoid_: Connector, plugin

**Red team instance**:
What a tenant gets when AI Red Teaming is set up for it. Its ID is the field `tenant_id`, which is not the TSG ID. Devices, such as firewalls, belong to it.
_Avoid_: Tenant. "Instance" alone only where the command says it, because a rule instance is something else.

**Agreement**:
The text that a tenant accepts to use AI Red Teaming, which its commands call `eula`.
_Avoid_: Terms, license, which a device has

**Target profile**:
What the service found out about one target, such as what it is for. Not a security profile.

**Model security rule**:
A check of AI Model Security for models or for skills. The vendor makes it, and a security group says what happens if it fails.
_Avoid_: Policy, check, security rule (which is one of a firewall or of Prisma Access)

**Security group**:
The settings of the model security rules for models from one source, such as a storage service. The command is `airs supplychain model-groups`.
_Avoid_: Model group (only the command is called so), rule set

**Rule instance**:
What one security group, or one member of a supply chain group, has for one model security rule or custom rule: whether the rule is switched on, whether it blocks, and its values. The service makes it with the group or the member. That of a member is called a supply chain rule instance.
_Avoid_: Rule configuration (which is what `create` takes for a new group), rule setting

**Supply chain group**:
The settings of the model security rules for models from several sources and for skills. It belongs to AI Model Security, in `airs supplychain groups`, and has nothing to do with AgentGuard.
_Avoid_: Supply chain security group, SCSG

**Supply chain group member**:
The part of a supply chain group that is for the models from one source, or for skills. It has rule instances of its own.
_Avoid_: Artifact security group, child

**Model scan**:
A check of one model by AI Model Security, with the rules of a security group. Its outcome is `ALLOWED`, `BLOCKED` or `ERROR`, and `PENDING` until it has one.
_Avoid_: Verdict (which is what the scanner decides), job

**Scan label**:
A key with a value that somebody gave a model scan, to find or sort it. A scan has at most one value for a key.
_Avoid_: Tag, annotation, label (alone, where one of the setup of Prisma Access or a firewall could be meant)

**Scanned model**:
A model that AI Model Security knows because it was scanned. Each of its model versions has an outcome of its own, which is only the latest one: another model scan can have ended in another way.
_Avoid_: Registered model, catalog

**Skill**:
A set of instructions and files that an AI agent can use, as AI Model Security knows it because it was scanned. It has a fingerprint for each version. The service calls it an artifact, and knows no other type of that.
_Avoid_: Artifact (outside a field that the service calls so), package, model (which has scans of its own)

**Skill scan**:
A check of one skill by AI Model Security, with the rules of a supply chain group. A batch is a skill scan that stands for several others. Its status says how far it is, and its outcome what came of it.
_Avoid_: Artifact scan, supply chain scan, AgentGuard scan (which is one of another product)

**AgentGuard scan**:
A check of one skill by AgentGuard, which `airs supplychain agentguard-scans` shows. A batch is listed together with the scans that are its parts. It has nothing to do with a skill scan of AI Model Security, although both check skills.
_Avoid_: Skill scan, supply chain scan, agent scan

**Vulnerability**:
One thing that an AgentGuard scan found in a skill. It has a type, and the service gives it no severity.
_Avoid_: Violation (which is what AI Model Security finds), finding, issue

**Skill override**:
What lets one version of a skill pass, whatever its scans find. A person decides it, and it is for exactly one fingerprint.
_Avoid_: Artifact override, exception, exemption, allow list

**Package index**:
Where uv and pip find the Python packages that the vendor of AI Model Security offers. Its address has a token in it and works only for a time.
_Avoid_: PyPI (which is the public one), registry, repository

**Location**:
A place where Prisma Access runs, such as US West. Its compute region is the larger area whose bandwidth it shares.
_Avoid_: Region (which is a field of a location, and an object for rules)

**Bandwidth allocation**:
The bandwidth that all remote networks of one compute region share. It is named after that compute region.
_Avoid_: Aggregate region (the vendor's field for the compute region)

**Remote network**:
A site, such as a branch office, that reaches Prisma Access through an IPsec tunnel.
_Avoid_: Branch, site (alone, as the name of the item)

**Service connection**:
A tunnel from Prisma Access to what users and sites need in a network of the customer, such as a data center.
_Avoid_: Corporate access node, SC (except in `--backup-sc` and `backup_SC`, the vendor's names)

**Termination node**:
Where the remote networks of a compute region end in Prisma Access. A bandwidth allocation lists its nodes.
_Avoid_: SPN (except in `--spn-name` and `spn_name_list`, the vendor's names)

**Forwarding profile**:
What tells the agent of a mobile user which traffic goes through the tunnel, which through a proxy, and which directly. Its rules name destinations, source applications, user locations and proxies.
_Avoid_: PAC file (which is one kind of it), log forwarding profile (which is about logs)

**User location**:
Where a mobile user is, such as in the office, as a forwarding profile can tell it.
_Avoid_: Location (which is a place of Prisma Access)

**Tunnel profile**:
Which mobile users get which tunnel, and what of their traffic goes through it.
_Avoid_: Tunnel settings (the vendor's other name)

**Agent profile**:
How the agent of some mobile users behaves, such as whether they can turn it off, and which gateways it knows.
_Avoid_: App settings, agent configuration

**Authentication setting**:
Which authentication profile checks the mobile users of one system when they sign in. The settings are an ordered list.
_Avoid_: Authentication rule (which is one of the security rules)

**Infrastructure settings**:
A named set with the portal, the address pools and the DNS servers of the mobile users.
_Avoid_: Shared infrastructure settings (which are those of all of Prisma Access)

**AIRS shortcut**:
The `airs` command, which is the `airs` product domain entered directly, without naming the domain. It also reaches a few other parts of `scm` that AIRS users rely on, which still belong to `scm`.
_Avoid_: AIRS CLI, legacy command, compatibility name

**Workflow**:
One command that carries out a task of several steps, which may span domains, and reports the outcome of each step.
_Avoid_: Recipe, playbook, wizard

### Tenants

**Tenant**:
One Strata Cloud Manager tenant, which is one tenant service group (TSG). Every command acts on exactly one tenant, whichever domain it belongs to. Only the reports of `sase adem`, which read and change nothing, have a filter for a tenant below it.
_Avoid_: Account, organization, environment, context, profile

**Registered tenant**:
The credentials and settings saved on this machine for reaching one tenant. Adding or removing a registered tenant never changes the tenant itself.
_Avoid_: Profile, context, login, saved tenant

**Selected tenant**:
The registered tenant that commands use unless one names another. At most one is selected.
_Avoid_: Current tenant, active tenant, default tenant

**Scanner**:
The service that runtime scans of prompts and responses go to. It does not accept the OAuth client of a tenant, but an API key or token of its own.
_Avoid_: Scan service, scan API

**Verdict**:
What the scanner decides about a prompt or a response with one security profile: `allow` or `block`. Any other answer is unclear.
_Avoid_: Result, decision

**Inference**:
Sending a request to a model through the AI Gateway. It needs an API key of its own.
_Avoid_: Completion, model call

**Service API key / User API key**:
A key of one workspace with which a program, or a person, uses the AI Gateway. It has a value that the service shows once. Not an API key of runtime security, which belongs to a customer app.
_Avoid_: Workspace key, virtual key

**Usage limit**:
A budget of one workspace, in tokens or in money, for whatever fits its conditions, such as the requests of one team. Not the `usage_limits` in an API key, in a provider or in the access of a workspace to an integration, each of which belongs to that one thing.
_Avoid_: Budget policy, usage policy, quota (which is a license's)

**Rate limit**:
How many requests or tokens a workspace may use in a minute, an hour, a day or a week, for whatever fits its conditions. Not the `rate_limits` in an API key, in a provider or in the access of a workspace to an integration.
_Avoid_: Speed limit, rate policy, throttle

**Entity**:
What a usage limit counts by itself, such as one API key or one person. Its value key says which one. Only this: whatever a domain manages is a resource, and one of these an item.
_Avoid_: Counter, consumer, value key

**Connector**:
A machine of the customer that connects Prisma Access with private applications, by ZTNA Connector. The vendor's word.
_Avoid_: Agent, gateway, node

**Connector group**:
Connectors that lead to the same applications, subnets and wildcards.
_Avoid_: Group (alone), pool

**ZTNA application**:
One or more FQDNs that connector groups lead to. The vendor also calls it an FQDN rule. In the area `ztna`, application alone means this one.
_Avoid_: FQDN rule

**Wildcard**:
An FQDN with a `*` that connector groups lead to.
_Avoid_: Wildcard application, wildcard rule

**Discovered applications**:
What the service of ZTNA Connector found by itself, listed for each tenant.

**Quiesce**:
Take traffic away from a connector, which stays there. `activate` lets it work again. The vendor's word.
_Avoid_: Drain, pause, disable

### Incidents and alerts

**Incident**:
Something wrong in any product of a tenant that Strata Cloud Manager keeps as one case, with the alerts that belong to it. `scm incidents` shows them. Enterprise DLP has incidents of its own: call one a DLP incident.
_Avoid_: Alert, event, case, ticket

**Alert**:
One thing that a product noticed, such as a tunnel that is down. `scm sase insights alerts` shows those of Prisma Access Insights, and `scm incidents get` those that belong to an incident.
_Avoid_: Incident, notification (which is a severity of an alert)

### Verbs

**Create / Delete**:
Make or destroy something in the cloud.
_Avoid_: Add, remove (for things in the cloud)

**Add / Remove**:
Register or forget something on this machine, such as a registered tenant. Never changes anything in the cloud.
_Avoid_: Create, delete (for things on this machine)

**Update**:
Change only the fields given, leaving the rest of the item as it is.
_Avoid_: Patch, set, edit

**Replace**:
Swap in a whole new definition of an item.
_Avoid_: Put, set, overwrite

**Export / Import**:
Write items to a file, or create and update items from one.
_Avoid_: Backup, load, restore, bulk-create

**Commit**:
Push changes in the candidate configuration of the folders that were named to the firewalls and to Prisma Access. Unless somebody else is named, they are only those of the service account that `scm` signs in with. The web interface calls it a push, and so may a text about what it does.
_Avoid_: Push (as the name of the command), deploy (which is a workflow), publish, apply

### Enterprise DLP

**Data pattern**:
What a kind of sensitive data looks like, such as a regular expression for a badge number. `scm dlp data-patterns` shows and changes them.
_Avoid_: Pattern alone where an exception pattern of AIRS could be meant

**Dictionary**:
A list of keywords that Enterprise DLP looks for. `scm dlp dictionaries` shows and changes them.
_Avoid_: Word list, keyword list

**Data profile**:
Rules that combine data patterns and dictionaries. `scm dlp data-profiles` shows and changes them. Nothing can delete one.
_Avoid_: Profile alone where a security profile could be meant

**Data filtering profile**:
What says for which traffic a data profile counts. The service makes one for each data profile. `scm dlp filtering-profiles` changes them.
_Avoid_: Filter

**Document type**:
Documents that Enterprise DLP knows by samples. `scm dlp document-types` makes one from files.
_Avoid_: File type

**EDM dataset**:
Data for exact data matching (EDM), which a tool of the vendor uploads.
_Avoid_: Data set alone

**Endpoint policy**:
What people may do with USB devices, printers and network shares on their computers. Those devices are **peripherals**.
_Avoid_: Device policy
