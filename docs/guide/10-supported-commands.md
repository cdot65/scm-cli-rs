<!-- Written by `cargo run --package scm-cli-reference`. Do not edit. -->

# 10. Supported commands

Everything that `scm` can do today, by domain and area. A program writes this page from the command tree, and a test
fails if it is out of date. For the flags of a command, add `--help` to it, or open the reference under its table.

| Domain | What it is for | Commands |
|---|---|---|
| `scm iam` | Identity and access management | 40 |
| `scm incidents` | Incidents | 2 |
| `scm subscription` | Licenses, and the instances that use them | 2 |
| `scm tenant` | Registered tenants on this machine | 7 |
| `scm doctor` | Check that this machine can use the selected tenant | 1 |
| `scm workflows` | Tasks of several steps | 4 |
| `scm airs` | Prisma AIRS | 358 |
| `scm sase` | Prisma Access | 596 |
| `scm firewalls` | Firewalls. Short: `ngfw` | 580 |
| `scm dlp` | Enterprise DLP | 57 |
| `scm browser` | Prisma Access Browser. Short: `seb` | 122 |

These are 1769 commands. 382 of them are the same in `scm firewalls` and `scm sase`, so 1387 are different
ones.

"Supported" means that the command works against a server in the tests. [Page 9](09-mistakes-and-open-points.md#what-was-tried-with-a-real-tenant)
says what was tried with a real tenant.

## In both `scm firewalls` and `scm sase`

Type `sase` in place of `firewalls` if you like: it is the same command. The folder decides what it touches.

### Shared `identity`

| Command | What it is | Verbs |
|---|---|---|
| `scm firewalls identity auth-profiles` | Authentication profiles for signing in users | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls identity kerberos-profiles` | Server profiles for Kerberos | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls identity ldap-profiles` | Server profiles for LDAP | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls identity radius-profiles` | Server profiles for RADIUS | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls identity saml-profiles` | Server profiles for SAML | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls identity tacacs-profiles` | Server profiles for TACACS+ | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |

[All flags](../../docs-site/docs/commands/shared-identity.md)

### Shared `network`

| Command | What it is | Verbs |
|---|---|---|
| `scm firewalls network ike-crypto-profiles` | IKE crypto profiles for the first phase of a VPN tunnel | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network ike-gateways` | IKE gateways for VPN tunnels | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network ipsec-crypto-profiles` | IPsec crypto profiles for the second phase of a VPN tunnel | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network ipsec-tunnels` | IPsec tunnels to other sites | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network qos-profiles` | QoS profiles for sharing out bandwidth | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network qos-rules` | QoS rules, which put traffic into classes | `list`, `get`, `create`, `update`, `replace`, `delete`, `move`, `export`, `import` |
| `scm firewalls network zones` | Zones for rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |

[All flags](../../docs-site/docs/commands/shared-network.md)

### Shared `objects`

| Command | What it is | Verbs |
|---|---|---|
| `scm firewalls objects address-groups` | Address groups for rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects addresses` | Addresses for rules and address groups | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects application-filters` | Application filters for rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects application-groups` | Application groups for rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects applications` | Applications for rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects dynamic-user-groups` | Dynamic user groups for rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects external-dynamic-lists` | External dynamic lists for rules. Short: `edl` | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects hip-objects` | HIP objects for HIP profiles | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects hip-profiles` | HIP profiles for rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects http-profiles` | HTTP profiles for sending logs | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects log-forwarding-profiles` | Log forwarding profiles for rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects quarantined-devices` | Quarantined devices | `list`, `create`, `delete` |
| `scm firewalls objects regions` | Regions for rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects schedules` | Schedules for rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects service-groups` | Service groups for rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects services` | Services for rules and service groups | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects syslog-profiles` | Syslog profiles for sending logs | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls objects tags` | Tags for other objects and rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |

[All flags](../../docs-site/docs/commands/shared-objects.md)

### Shared `security`

| Command | What it is | Verbs |
|---|---|---|
| `scm firewalls security anti-spyware` | Profiles for traffic of spyware | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls security decryption-profiles` | Profiles for decrypted and other TLS connections | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls security app-override-rules` | Application override rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `move`, `export`, `import` |
| `scm firewalls security auth-rules` | Authentication rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `move`, `export`, `import` |
| `scm firewalls security decryption-rules` | Decryption rules | `list`, `get`, `create`, `update`, `replace`, `delete`, `move`, `export`, `import` |
| `scm firewalls security dns-security` | Profiles for DNS requests to malicious domains | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls security file-blocking` | Profiles for which files may pass | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls security rules` | Security rules, which decide what traffic may pass | `list`, `get`, `create`, `update`, `replace`, `delete`, `move`, `export`, `import` |
| `scm firewalls security url-access` | Profiles for which web sites may be opened | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls security url-categories` | Your own URL categories for rules and URL access profiles | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls security vulnerability-protection` | Profiles for attacks on known vulnerabilities | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls security wildfire-antivirus` | Profiles for files that WildFire checks for malware | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |

[All flags](../../docs-site/docs/commands/shared-security.md)

### Shared `setup`

| Command | What it is | Verbs |
|---|---|---|
| `scm firewalls setup folders` | Folders for configuration | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls setup snippets` | Snippets of configuration | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import`, `associate`, `disassociate` |
| `scm firewalls setup labels` | Labels for folders, snippets and devices | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls setup variables` | Variables for other configuration | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |

[All flags](../../docs-site/docs/commands/shared-setup.md)

### Shared `jobs`

| Command | What it is | Verbs |
|---|---|---|
| `scm firewalls jobs` | Configuration jobs, such as a push | `list`, `get`, `wait` |

[All flags](../../docs-site/docs/commands/shared-jobs.md)

### Shared `commit`

| Command | What it is | Verbs |
|---|---|---|
| `scm firewalls commit` | Push the changes in folders to the firewalls and to Prisma Access, and wait until that has ended | none, it is one command |

[All flags](../../docs-site/docs/commands/shared-commit.md)

## All of `scm iam`

| Command | What it is | Verbs |
|---|---|---|
| `scm iam roles` | Built-in roles | `list`, `get` |
| `scm iam custom-roles` | Custom roles | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm iam permissions` | Permissions | `list`, `get` |
| `scm iam permission-sets` | Permission sets | `list`, `get` |
| `scm iam users` | User accounts for single sign-on | `create`, `verify` |
| `scm iam service-accounts` | Service accounts | `list`, `get`, `create`, `update`, `delete`, `reset`, `export`, `import` |
| `scm iam access-policies` | Access policies, each of which gives somebody a role | `list`, `get`, `create`, `delete` |
| `scm iam scopes` | Scopes | `list`, `get`, `create`, `update`, `replace`, `delete`, `assign`, `bind`, `unbind`, `export`, `import` |
| `scm iam user-info` | What the sign-in service knows about the credentials in use | `get` |

[All flags](../../docs-site/docs/commands/iam.md)

## All of `scm incidents`

| Command | What it is | Verbs |
|---|---|---|
| `scm incidents` | Incidents | `list`, `get` |

[All flags](../../docs-site/docs/commands/incidents.md)

## All of `scm subscription`

| Command | What it is | Verbs |
|---|---|---|
| `scm subscription instances` | Instances of applications that use a license | `list` |
| `scm subscription licenses` | Licenses that were claimed for the tenant | `list` |

[All flags](../../docs-site/docs/commands/subscription.md)

## All of `scm tenant`

| Command | What it is | Verbs |
|---|---|---|
| `scm tenant` | Registered tenants on this machine | `list`, `get`, `add`, `update`, `remove`, `use`, `path` |

[All flags](../../docs-site/docs/commands/tenant.md)

## All of `scm doctor`

| Command | What it is | Verbs |
|---|---|---|
| `scm doctor` | Check that this machine can use the selected tenant | none, it is one command |

[All flags](../../docs-site/docs/commands/doctor.md)

## All of `scm workflows`

| Command | What it is | Verbs |
|---|---|---|
| `scm workflows` | Tasks of several steps | `workspace-bootstrap`, `gateway-provider-onboard`, `deploy`, `migrate-to-scm-cli` |

[All flags](../../docs-site/docs/commands/workflows.md)

## All of `scm airs`

### `scm airs runtime`

| Command | What it is | Verbs |
|---|---|---|
| `scm airs runtime` | Runtime security | `scan` |
| `scm airs runtime api-keys` | API keys | `list`, `get`, `create`, `delete`, `regenerate` |
| `scm airs runtime applications` | Applications that were scanned, which need not be registered customer apps | `list`, `get`, `violations`, `ranking`, `trend` |
| `scm airs runtime customer-apps` | Customer apps | `list`, `get`, `update`, `delete`, `consumption` |
| `scm airs runtime deployment-profiles` | Deployment profiles | `list`, `get` |
| `scm airs runtime exception-patterns` | Exception patterns | `create` |
| `scm airs runtime profiles` | Security profiles | `list`, `get`, `create`, `update`, `delete`, `revisions`, `export`, `import`, `prune` |
| `scm airs runtime sessions` | Sessions in which prompts and responses were scanned | `list`, `get`, `transaction`, `content`, `chart` |
| `scm airs runtime topics` | Custom topics | `list`, `get`, `create`, `update`, `delete`, `export`, `import`, `apply`, `revert`, `eval` |
| `scm airs runtime scan-batches` | Scans of many prompts in the background | `start`, `resume` |
| `scm airs runtime scan-results` | Results of earlier scans | `lookup`, `search` |
| `scm airs runtime scan-reports` | Reports on what the checks of earlier scans found | `lookup` |

[All flags](../../docs-site/docs/commands/airs.md)

### `scm airs gateway`

| Command | What it is | Verbs |
|---|---|---|
| `scm airs gateway telemetry cost` | Cost of the requests, in cents | `get` |
| `scm airs gateway telemetry requests` | Number of requests | `get` |
| `scm airs gateway telemetry latency` | Latency of the requests, in milliseconds | `get` |
| `scm airs gateway telemetry tokens` | Number of tokens | `get` |
| `scm airs gateway telemetry errors` | Number of errors | `get` |
| `scm airs gateway telemetry users` | Number of users | `get` |
| `scm airs gateway telemetry user-trends` | Requests of each user, on average | `get` |
| `scm airs gateway telemetry error-trends` | Share of errors, in percent | `get` |
| `scm airs gateway telemetry error-category-trends` | Errors by status code | `get` |
| `scm airs gateway telemetry grouped-errors` | Errors by time and status code | `get` |
| `scm airs gateway telemetry rescued-retries` | Requests that a retry or a fallback rescued | `get` |
| `scm airs gateway telemetry cache-summary` | Use of the cache | `get` |
| `scm airs gateway telemetry cache-hit-trend` | Hits of the cache and what they saved | `get` |
| `scm airs gateway telemetry feedback-trend` | Amount of feedback | `get` |
| `scm airs gateway telemetry feedback-weighted` | Average weighted feedback | `get` |
| `scm airs gateway telemetry feedback-score-distribution` | Feedback by score | `get` |
| `scm airs gateway telemetry feedback-models` | Feedback by model | `get` |
| `scm airs gateway telemetry filter-boundaries` | Values that occur, for the filters of other metrics | `get` |
| `scm airs gateway telemetry logs` | Log records, one for each request | `list` |
| `scm airs gateway telemetry groups` | Requests in groups, such as those to each model | `list` |
| `scm airs gateway inference` | Requests to a model through the AI Gateway | `chat`, `responses`, `messages`, `count-tokens`, `embeddings`, `decisions` |
| `scm airs gateway audit-logs` | Who managed what in the AI Gateway | `list` |
| `scm airs gateway admin-guardrails` | Guardrails of the whole tenant | `list`, `get`, `create`, `update`, `delete`, `export`, `import`, `list-mcp-servers`, `sync-mcp-servers`, `set-mcp-server` |
| `scm airs gateway ai-providers` | AI providers | `list`, `get` |
| `scm airs gateway auth-settings` | Who can sign in to the AI Gateway | `get`, `update`, `export`, `import` |
| `scm airs gateway configs` | Configs of the AI Gateway | `list`, `get`, `create`, `update`, `delete`, `list-versions`, `export`, `import` |
| `scm airs gateway deployments` | Gateways that you run yourself | `list`, `get`, `create`, `update`, `delete`, `rotate-credentials`, `export`, `import`, `ping` |
| `scm airs gateway egress-allowlist` | Egress allowlist entries, the domains that the AI Gateway may call | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm airs gateway guardrail-checks` | Checks that a guardrail can have | `list`, `get` |
| `scm airs gateway guardrails` | Guardrails of the AI Gateway | `list`, `get`, `create`, `update`, `delete`, `export`, `import`, `list-mcp-servers`, `sync-mcp-servers`, `set-mcp-server` |
| `scm airs gateway integrations` | Integrations | `list`, `get`, `create`, `update`, `delete`, `export`, `import`, `list-models`, `set-models`, `delete-models`, `list-workspaces`, `set-workspaces` |
| `scm airs gateway mcp-integrations` | MCP integrations | `list`, `get`, `create`, `update`, `delete`, `show-metadata`, `export`, `import`, `list-capabilities`, `set-capabilities`, `list-workspaces`, `set-workspaces` |
| `scm airs gateway mcp-servers` | MCP servers of a workspace | `list`, `get`, `create`, `update`, `delete`, `export`, `import`, `test`, `list-capabilities`, `set-capabilities`, `list-users`, `set-users`, `list-connections`, `disconnect` |
| `scm airs gateway organisation` | The tenant as the AI Gateway knows it | `get`, `update`, `export`, `import` |
| `scm airs gateway plugins` | Plugins of the gateway, which nothing can delete | `list`, `get`, `create` |
| `scm airs gateway providers` | Providers | `list`, `get`, `create`, `update`, `delete`, `export`, `import` |
| `scm airs gateway rate-limits` | Rate limits of a workspace | `list`, `get`, `create`, `update`, `delete`, `export`, `import` |
| `scm airs gateway secret-references` | Secret references to vaults of AWS, Azure and HashiCorp | `list`, `get`, `create`, `update`, `delete`, `export`, `import` |
| `scm airs gateway service-api-keys` | API keys of the AI Gateway for programs | `list`, `get`, `create`, `update`, `delete`, `rotate`, `reset-usage`, `export`, `import` |
| `scm airs gateway usage-limits` | Usage limits of a workspace | `list`, `get`, `create`, `update`, `delete`, `export`, `import`, `list-entities`, `reset-entity` |
| `scm airs gateway user-api-keys` | API keys of the AI Gateway for people | `list`, `get`, `create`, `update`, `delete`, `rotate`, `reset-usage`, `export`, `import` |
| `scm airs gateway workspaces` | Workspaces | `list`, `get` |

[All flags](../../docs-site/docs/commands/airs.md)

### `scm airs redteam`

| Command | What it is | Verbs |
|---|---|---|
| `scm airs redteam` | AI Red Teaming | `scan` |
| `scm airs redteam targets` | Targets of attacks | `list`, `get`, `create`, `update`, `delete`, `export`, `import`, `profile`, `update-profile`, `probe`, `validate-auth`, `error-logs`, `metadata`, `starter-file` |
| `scm airs redteam adapters` | Adapters of targets | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import`, `validate` |
| `scm airs redteam channels` | Channels of the network broker | `list`, `get`, `create`, `update`, `export`, `import`, `show-stats` |
| `scm airs redteam prompt-sets` | Prompt sets of your own for red team scans | `list`, `get`, `create`, `update`, `archive`, `unarchive`, `export`, `import`, `template`, `upload` |
| `scm airs redteam prompts` | Prompts of a prompt set | `list`, `get`, `create`, `update`, `delete` |
| `scm airs redteam properties` | Properties that prompts can have a value for | `list`, `create`, `values`, `create-value` |
| `scm airs redteam categories` | Attack categories | `list` |
| `scm airs redteam languages` | Languages that the tenant may use | `list` |
| `scm airs redteam scans` | Scans that attack a target | `list`, `get`, `abort`, `attacks`, `report`, `wait` |
| `scm airs redteam instances` | Instances of AI Red Teaming, which the service finds only by their tenant ID | `get`, `create`, `update`, `delete` |
| `scm airs redteam devices` | Devices of an instance of AI Red Teaming | `create`, `update`, `delete` |
| `scm airs redteam registry-credentials` | Token for the container registry of AI Red Teaming | `create` |
| `scm airs redteam eula` | Agreement that a tenant accepts to use AI Red Teaming | `get`, `content`, `accept` |

[All flags](../../docs-site/docs/commands/airs.md)

### `scm airs supplychain`

| Command | What it is | Verbs |
|---|---|---|
| `scm airs supplychain` | Security of AI models and skills: their scans, the groups with the rules, and what may pass | `scan`, `pypi-auth`, `install` |
| `scm airs supplychain skills` | Skills that were scanned, each with the outcome for its latest version | `list`, `get` |
| `scm airs supplychain skill-scans` | Scans of skills, which can be billed | `list`, `get`, `create`, `lookup`, `upload-url` |
| `scm airs supplychain skill-scan-evaluations` | What each rule said in a scan of a skill | `list` |
| `scm airs supplychain skill-scan-violations` | What a scan found in a skill that breaks a rule | `list` |
| `scm airs supplychain overrides` | Skill overrides, each of which allows one version of a skill whatever its scans find | `list`, `get`, `create`, `delete` |
| `scm airs supplychain groups` | Supply chain groups, each with the rules for models from several sources and for skills | `list`, `get`, `create`, `update`, `delete` |
| `scm airs supplychain group-members` | Members of a supply chain group, each with the rules for models from one source or for skills | `list`, `create`, `delete` |
| `scm airs supplychain rule-instances` | Supply chain rule instances, each with the settings of one rule for a member of the group | `list`, `get`, `update` |
| `scm airs supplychain rules` | Rules for models and for skills, which the vendor makes | `list`, `get` |
| `scm airs supplychain models` | Scanned models, each with the latest outcome of its latest version | `list`, `get` |
| `scm airs supplychain model-versions` | Versions of a scanned model, each with its latest outcome | `list`, `get` |
| `scm airs supplychain model-version-files` | Files of a model version, each with the result of its latest scan | `list` |
| `scm airs supplychain model-scans` | Scans of models, which can be billed | `list`, `get`, `create`, `label`, `unlabel`, `replace-labels` |
| `scm airs supplychain model-scan-evaluations` | What each rule said in a scan of a model | `list`, `get` |
| `scm airs supplychain model-scan-violations` | What a scan found in a model that breaks a rule | `list`, `get` |
| `scm airs supplychain model-scan-files` | Files and directories of a scanned model | `list` |
| `scm airs supplychain model-scan-label-keys` | Keys of the labels that scans of models have | `list` |
| `scm airs supplychain model-scan-label-values` | Values that scans of models have for one label key | `list` |
| `scm airs supplychain model-groups` | Security groups for models, each with the rules for one source | `list`, `get`, `create`, `update`, `delete` |
| `scm airs supplychain model-rule-instances` | Rule instances for models, each with the settings of one rule in a security group | `list`, `get`, `update` |
| `scm airs supplychain agentguard-scans` | Scans of AI skills by AgentGuard | `list` |
| `scm airs supplychain agentguard-vulnerabilities` | What AgentGuard found in a skill | `list` |
| `scm airs supplychain agentguard-rules` | The catalog of rules of AgentGuard | `list` |
| `scm airs supplychain agentguard-stats` | Numbers of AgentGuard of the last 30 days | `get` |

[All flags](../../docs-site/docs/commands/airs.md)

### `scm airs workspaces`

| Command | What it is | Verbs |
|---|---|---|
| `scm airs workspaces` | Workspaces | `list`, `get`, `create`, `update`, `replace`, `export`, `import` |

[All flags](../../docs-site/docs/commands/airs.md)

## Only in `scm sase`

### `scm sase adem`

| Command | What it is | Verbs |
|---|---|---|
| `scm sase adem agent-properties` | Devices with an agent, and who uses them | `get` |
| `scm sase adem agent-metric` | Measurements of agents | `get` |
| `scm sase adem agent-score` | Scores of agents | `get` |
| `scm sase adem application-metric` | Measurements of applications | `get` |
| `scm sase adem application-score` | Scores of applications | `get` |
| `scm sase adem internet-metric` | Measurements of the way through the internet | `get` |
| `scm sase adem nav-traffic` | Bytes and packets that were sent and received | `get` |
| `scm sase adem route-hops` | Hops on the way to a target, inside and outside the tunnel | `get` |
| `scm sase adem rum-metric` | Measurements of what real users did (RUM) | `get` |
| `scm sase adem rum-score` | Scores of what real users did (RUM) | `get` |
| `scm sase adem zoom-participant` | Who took part in Zoom meetings | `get` |
| `scm sase adem zoom-participant-score` | Scores of those who took part in Zoom meetings | `get` |
| `scm sase adem zoom-qos` | Quality of Zoom meetings | `get` |

[All flags](../../docs-site/docs/commands/sase.md)

### `scm sase deployment`

| Command | What it is | Verbs |
|---|---|---|
| `scm sase deployment bandwidth-allocations` | Bandwidth allocations for remote networks, by compute region | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm sase deployment bgp-routing` | BGP routing of Prisma Access, for the whole tenant | `get`, `update`, `replace`, `reset`, `export`, `import` |
| `scm sase deployment internal-dns-servers` | Internal DNS servers, for domains of your own | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm sase deployment locations` | Locations of Prisma Access | `list`, `get` |
| `scm sase deployment remote-networks` | Remote networks | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm sase deployment service-connections` | Service connections | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm sase deployment shared-infrastructure-settings` | Addresses and BGP number that Prisma Access uses for itself | `get`, `update`, `replace`, `export`, `import` |

[All flags](../../docs-site/docs/commands/sase.md)

### `scm sase insights`

| Command | What it is | Verbs |
|---|---|---|
| `scm sase insights` | Alerts and reports of Prisma Access | `query` |
| `scm sase insights alerts` | Alerts of Prisma Access | `list`, `get`, `show-stats`, `trend` |

[All flags](../../docs-site/docs/commands/sase.md)

### `scm sase mobile-agent`

| Command | What it is | Verbs |
|---|---|---|
| `scm sase mobile-agent agent-profiles` | Agent profiles for mobile users | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm sase mobile-agent agent-versions` | Versions of the GlobalProtect agent | `list`, `get` |
| `scm sase mobile-agent auth-settings` | Authentication settings for mobile users | `list`, `get`, `create`, `update`, `replace`, `delete`, `move`, `export`, `import` |
| `scm sase mobile-agent enablement` | Whether mobile users are turned on for the tenant | `get`, `enable` |
| `scm sase mobile-agent forwarding-destinations` | Destinations for the rules of forwarding profiles | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm sase mobile-agent forwarding-profiles` | Forwarding profiles for mobile users | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm sase mobile-agent forwarding-proxies` | Regional and custom proxies for the rules of forwarding profiles | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm sase mobile-agent forwarding-source-apps` | Source applications for the rules of forwarding profiles | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm sase mobile-agent forwarding-user-locations` | User locations for the rules of forwarding profiles | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm sase mobile-agent global-settings` | Global settings for all mobile users of the tenant | `get`, `update`, `replace`, `export`, `import` |
| `scm sase mobile-agent infrastructure-settings` | Infrastructure settings for mobile users | `get`, `create`, `update`, `replace`, `delete` |
| `scm sase mobile-agent locations` | Locations to which the mobile users of the tenant can connect | `get`, `replace`, `export`, `import` |
| `scm sase mobile-agent tunnel-profiles` | Tunnel profiles for mobile users | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |

[All flags](../../docs-site/docs/commands/sase.md)

### `scm sase ztna`

| Command | What it is | Verbs |
|---|---|---|
| `scm sase ztna applications` | Applications | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import`, `filter-values` |
| `scm sase ztna connector-groups` | Connector groups | `list`, `get`, `create`, `update`, `replace`, `delete`, `show-upgrade`, `list-connectors`, `list-applications`, `list-subnets`, `list-wildcards`, `export`, `import`, `schedule-upgrade`, `cancel-upgrade`, `filter-values` |
| `scm sase ztna connectors` | Connectors | `list`, `get`, `create`, `update`, `replace`, `delete`, `quiesce`, `activate`, `show-state`, `show-upgrade`, `export`, `import`, `schedule-upgrade`, `cancel-upgrade`, `filter-values` |
| `scm sase ztna connector-images` | Versions of the software of connectors | `list` |
| `scm sase ztna discovered-applications` | Applications that the service found by itself | `list`, `filter-values` |
| `scm sase ztna subnets` | Subnets | `list`, `get`, `delete`, `filter-values` |
| `scm sase ztna wildcards` | Wildcards | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import`, `filter-values` |
| `scm sase ztna packet-captures` | Packet captures of a connector | `list`, `start`, `stop`, `download` |
| `scm sase ztna tech-support-files` | Tech support files of a connector | `list`, `stop`, `start`, `download` |
| `scm sase ztna license` | The license for ZTNA Connector, and how much of it is used | `get` |
| `scm sase ztna onboarding` | Whether the tenant is in ZTNA Connector | `get`, `start`, `start-offboarding` |

[All flags](../../docs-site/docs/commands/sase.md)

## Only in `scm firewalls`

### `scm firewalls network`

| Command | What it is | Verbs |
|---|---|---|
| `scm firewalls network bgp-auth-profiles` | BGP authentication profiles | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network nat-rules` | NAT rules, which translate addresses and ports | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network ospf-auth-profiles` | OSPF authentication profiles | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network pbf-rules` | PBF rules, which forward traffic past the routing table | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network ethernet-interfaces` | Ethernet interfaces | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network aggregate-interfaces` | Aggregate interfaces, which join several Ethernet interfaces | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network dhcp-interfaces` | DHCP servers and relays on interfaces | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network interface-management-profiles` | Which services a firewall offers on an interface, and to whom | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network dns-proxies` | DNS proxies on the interfaces of a firewall | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network layer2-subinterfaces` | Layer 2 subinterfaces | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network layer3-subinterfaces` | Layer 3 subinterfaces | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network loopback-interfaces` | Loopback interfaces | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network tunnel-interfaces` | Tunnel interfaces for VPN tunnels | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network vlan-interfaces` | VLAN interfaces | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network zone-protection-profiles` | Zone protection profiles against floods and scans | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network bgp-address-family-profiles` | Profiles for what BGP peers tell each other | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network bgp-filtering-profiles` | Profiles for which routes BGP takes and passes on | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network bgp-redistribution-profiles` | Profiles for which static, OSPF and connected routes BGP passes on | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network bgp-route-map-redistributions` | Maps for routes that go from one protocol to another | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network bgp-route-maps` | Maps that choose and change BGP routes | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network logical-routers` | Logical routers with their routes, BGP and OSPF | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network route-access-lists` | Lists of addresses whose routes are taken or refused | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm firewalls network route-prefix-lists` | Lists of networks that a route may lead to | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |

[All flags](../../docs-site/docs/commands/firewalls.md)

### `scm firewalls setup`

| Command | What it is | Verbs |
|---|---|---|
| `scm firewalls setup devices` | Firewalls that belong to the tenant | `list`, `get`, `update` |

[All flags](../../docs-site/docs/commands/firewalls.md)

### `scm firewalls operations`

| Command | What it is | Verbs |
|---|---|---|
| `scm firewalls operations device` | Questions to live firewalls, and their jobs | `route-table`, `fib-table`, `dns-proxy`, `interfaces`, `rules`, `bgp-policy-export`, `logging-service-status` |
| `scm firewalls operations device jobs` | Device jobs, which questions to firewalls start | `get`, `wait` |
| `scm firewalls operations local-config` | Saved configurations of a firewall | `list`, `download` |

[All flags](../../docs-site/docs/commands/firewalls.md)

## All of `scm dlp`

| Command | What it is | Verbs |
|---|---|---|
| `scm dlp data-patterns` | Data patterns | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm dlp dictionaries` | Dictionaries of keywords | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm dlp data-profiles` | Data profiles | `list`, `get`, `create`, `update`, `replace`, `export`, `import` |
| `scm dlp document-types` | Document types | `list`, `get`, `create`, `delete` |
| `scm dlp edm-datasets` | EDM datasets | `list`, `get`, `delete` |
| `scm dlp filtering-profiles` | Data filtering profiles | `list`, `get`, `update`, `replace` |
| `scm dlp endpoint-policies` | Endpoint policies | `list`, `get`, `create`, `update`, `replace`, `delete` |
| `scm dlp peripherals` | Peripherals | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `scm dlp ocr` | OCR settings | `list`, `get`, `update` |
| `scm dlp incidents` | Incidents of Enterprise DLP | `list`, `get`, `update`, `content` |
| `scm dlp reports` | Reports of what a scan found | `get`, `content` |

[All flags](../../docs-site/docs/commands/dlp.md)

## All of `scm browser`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser` | Prisma Access Browser. Short: `seb` | `publish`, `discard`, `export-terraform` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser users`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser users` | Users | `list`, `get`, `suspend`, `resume`, `force-reauth` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser user-groups`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser user-groups` | User groups | `list`, `get`, `create`, `update`, `delete`, `export`, `import` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser devices`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser devices` | Devices | `list`, `get`, `delete`, `suspend`, `resume`, `force-reauth`, `archive`, `unarchive` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser device-groups`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser device-groups` | Device groups | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser applications`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser applications` | Applications | `list`, `get`, `create`, `update`, `delete`, `export`, `import` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser application-categories`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser application-categories` | Categories of applications | `list` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser application-groups`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser application-groups` | Application groups | `list`, `get`, `create`, `update`, `delete`, `export`, `import` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser application-tags`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser application-tags` | Tags of applications | `list`, `get`, `create`, `update`, `delete`, `export`, `import` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser policy`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser policy access-and-data-rules` | Rules of the policy for access to applications and their data | `list`, `get`, `create`, `update`, `delete`, `move` |
| `scm browser policy access-and-data-sections` | Sections of the policy for access to applications and their data | `list`, `get`, `create`, `update`, `delete`, `move` |
| `scm browser policy customization-rules` | Rules of the policy for how the browser looks and behaves | `list`, `get`, `create`, `update`, `delete`, `move` |
| `scm browser policy customization-sections` | Sections of the policy for how the browser looks and behaves | `list`, `get`, `create`, `update`, `delete`, `move` |
| `scm browser policy security-rules` | Rules of the policy for the security of the browser itself | `list`, `get`, `create`, `update`, `delete`, `move` |
| `scm browser policy security-sections` | Sections of the policy for the security of the browser itself | `list`, `get`, `create`, `update`, `delete`, `move` |
| `scm browser policy sign-in-rules` | Rules of the policy for who may sign in to the browser | `list`, `get`, `create`, `update`, `delete`, `move` |
| `scm browser policy sign-in-sections` | Sections of the policy for who may sign in to the browser | `list`, `get`, `create`, `update`, `delete`, `move` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser assets`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser assets` | Files for the rules on how the browser looks and behaves | `create` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser application-plugins`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser application-plugins` | Plugins with which the browser recognizes sign-ins to an application | `list`, `get`, `create`, `replace`, `delete` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser user-requests`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser user-requests` | Requests of users for access | `list`, `get`, `approve`, `decline`, `revoke` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser screenshots`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser screenshots` | Screenshots that the browser took of what a user did | `list` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser recordings`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser recordings` | Recordings that the browser made of what a user did | `list` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser cloud-storage`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser cloud-storage` | Cloud storage where the browser can save files | `list`, `get`, `create`, `update`, `delete` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser idp-application-sync`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser idp-application-sync` | Identity providers from which the browser takes applications | `list`, `get` |

[All flags](../../docs-site/docs/commands/browser.md)

### `scm browser pending-changes`

| Command | What it is | Verbs |
|---|---|---|
| `scm browser pending-changes` | Changes in the draft that are not published | `list` |

[All flags](../../docs-site/docs/commands/browser.md)
