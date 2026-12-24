# Architecture: the `airs` domain

How the domain in [PRD.md](PRD.md) fits the code that exists. [AGENTS.md](../../AGENTS.md) and [DESIGN.md](../DESIGN.md) stay the authority on rules and behaviour; [ADR 0006](../adr/0006-a-resource-is-described-by-its-sdk-calls.md) describes the shared resource implementation. Line numbers in the area files were right on 2026-12-22, at scm-cli-rs `f2ef278` and scm-sdk-rs 0.10.0. Look at the code before relying on one.

Settled decisions belong in DESIGN or a new ADR, not here. The domain is finished, and `docs/airs/` stays: a test reads `old-commands.txt` and `old-flags.txt`, DESIGN points to them, and [the prompt for shared configuration](../configuration/PROMPT.md) takes its rules from [PROMPT.md](PROMPT.md).

## 1. Where things go

```
scm (cli.rs)
└── airs                     src/airs/mod.rs          the domain's tree and its dispatch
    ├── workspaces           src/airs/workspaces.rs
    ├── runtime              src/airs/runtime/
    ├── redteam              src/airs/redteam/
    ├── model-security       src/airs/model_security/
    ├── supplychain          src/airs/supplychain/
    └── gateway              src/airs/gateway/
```

This layout is a proposal. `iam.rs` is the pattern for a file: resource descriptions first, then an `Area`, then the hand-written commands.

An everyday command is a `Resource`. Anything else is an action of a resource, or a command with its own code, given to `.hand_written` of its resource or `Area`. Section 3 of each area file says which is which.

## 2. Hosts and credentials

| Clients | Endpoint of the tenant | Path | Signs in with |
|---|---|---|---|
| Runtime management | `apps` | `/aisec` | OAuth |
| Gateway | `apps` | `/ai_gw/v2`, `/ai_gw/admin/v2` | OAuth |
| Red team | `apps` | `/ai-red-teaming/data-plane`, `/mgmt-plane`, `/data-plane/network-broker` | OAuth |
| Model security, also for skills in `supplychain` | `apps` | `/aims/data`, `/aims/mgmt` | OAuth |
| AgentGuard, in `supplychain` | `apps` | `/aiag/data`, `/aiag/mgmt` | OAuth |
| Workspace Service | `sase` | `/airs/workspace/v1` | OAuth |
| Scanner | **new** `scanner` | none | AIRS API key, token, or both |
| Inference | **new** `inference`, no default | none | gateway API key |

- `connection.rs` builds every client. A client may only reach the origin it was made for. `AIGatewayClient::new` also wants an IAM endpoint: give it one on `apps`, or it fails.
- The two new kinds of client get the same guarded transport, proxy check and session as the others. The OAuth sign-in is prepared only when a command needs it, so a scan works while the token endpoint does not.
- Turn on an SDK feature in the pull request that first calls it: `management`, `scan`, `gateway`, `red-team`, `model-security`, `agentguard`.

## 3. The tenant file

Optional, in `scm` since #68 ([ADR 0007](../adr/0007-a-registered-tenant-can-hold-more-credentials.md); details in [foundation-changes](areas/foundation-changes.md), sections 2 and 3):

```toml
scanner.api_key = "..."
scanner.api_token = "..."
inference.api_key = "..."

[endpoints]
scanner = "https://..."
inference = "https://..."
```

- Existing files stay valid. An older `scm` refuses a file that uses the new settings.
- A setting that is not set is written as a comment with a placeholder. Each such line works alone when its `#` is removed.
- `migrate-to-scm-cli` copies them (#69). For a tenant that is already registered it adds only what is missing, and only if the TSG ID is the same and no credential gets another endpoint than before. Tenants that were migrated before #68 need that: their scanner and inference settings were reported as `not_copied`.
- The old folder may still hold the only copy of what `not_copied` names, so never tell anyone to delete it.
- In code, `EndpointKey` in `tenant/mod.rs` has the two endpoints, and `Service` does not, so `Connection::client` cannot send the OAuth token to them.

## 4. What the shared implementation needs

Several areas found the same gaps. Build each once, in the order the milestones need them.

| Gap | Needed by | Direction |
|---|---|---|
| `--workspace` by name | every area with workspaces | Done in #39: `.workspace` gets a `WorkspaceForm`, and `resource/workspace.rs` looks up a name, UUID or slug. The gateway wants a UUID, telemetry a slug, runtime management a UUID, or `workspace_default` for the default one (#58). `Call::of` finds items of another resource in the same run |
| A next offset from the service | runtime | Done in #37: `More::NextOffset`; 0 or none is the end, and one that does not advance is an error |
| Parent items | red team, model security | Done in #40: `.parent` and `.parent_only_to_list`, with a flag of the resource's own. `--prompt-set` cannot be a common flag, because `redteam scan` repeats it. Items with a parent have no `export` and no `import` |
| Lists that belong to one item | red team, model security | Done in #40: `.item_list_by_offset`, an action with the paging flags of `list`. Since #113 the item decides the ID and the columns of the entries (`Entries`), and both that and the call can fail with an error of ours. Only for offsets, because no planned list of an item has a cursor. The revisions of a runtime profile do not fit: the API lists those of all profiles, so `revisions` is an `.action` (#54) |
| Switching off `get`, `export`, `import` | telemetry logs, model security groups | Done in #40: `.without_get` and `.without_export`. An export that leaves out rule states would reset them on import |
| Who makes a change | runtime | Done in #50: `.updated_by` and `.updated_by_at` give a command `--updated-by`, with the client ID of the tenant as the default |
| A secret of a new item that another resource has | runtime API keys | Done in #51: `.looked_up`. The other resource must have a name and no ID |
| What is left when a secret that is shown once is lost | runtime API keys | Done in #51: `.if_lost`, for `create` or an action |
| A window of days, and commands of their own about items | runtime, gateway usage, red team | Done in #56: `flags::days` and `flags::any_days`, `.days` for a `list`, and `Resource::on_items` for a hand-written command |
| An item by the ID in a flag, a list in pages inside an item, and a new file for private data | runtime | Done in #57: `Resource::on_item_with_id`, `resource::read_while` and `resource::NewFile`. Since #74 a command can stop reading the list when it has enough |
| Items of several resources with one sign-in, for a hand-written command that also needs another client | runtime | Done in #72: `Resource::find` |
| Waiting for a job of a service | runtime, red team, model security | Done in #73: `wait::until_done` and `flags::wait_timeout`, also for red team scans since #114. The caller says what is still missing, and adds to an error how to go on |
| Flags of one verb that are not fields | red team | Such as `--validate`. #112 adds `.draft` for a service that runs code when it saves |
| A field whose value is a file, and one that is needed for each change and never returned | red team | Done in #112: `Field::from_file` and `.never_returned` |
| Hand-written commands inside an `Area` | all | Done in #36: `.hand_written` of an `Area` or a `Resource`, and `Area::placeholder` |
| An ID that changes with every update | runtime profiles | Done in #53: `Identity::id_changes`. A file is matched by name alone. `.change_note` and `.delete_note` came with it |
| A write that answers with a receipt instead of the item | gateway | Done in #124: `.answers_with_receipt` reads the item again with `get`, shows that, and fails if a change lost a field (`resource/receipt.rs`). A one-time secret in the receipt is saved first |
| A body that needs the ID of the tenant or of the workspace | gateway | Done in #124: `.prepare_with` gets the client value too, also for a dry run and an `import`. The client value of the gateway is `Gateway` in `airs/gateway/mod.rs` |
| The ID of an item of another resource in a new one | gateway | Done in #125: `.refers_to` finds it by name, slug or ID (`resource/reference.rs`). #133 added `.takes_id_unseen` |
| A secret that the service never shows, and a sign of it | gateway | Done in #125: `.fingerprint` compares the sign after a change that did not send the secret |
| A list of the tenant's items filtered by a workspace | gateway | Done in #125: `.list_in_workspace` adds `--in-workspace`, and `flags::tag` is the filter `--tag` |
| Several one-time secrets in one answer | gateway deployments, model security | Done in #91: one JSON file through `--secret-output`, whose text the command makes. Since #134, `.shown_once` does it for a resource |
| A secret only if its sibling says so | red team adapters | Done in #109: `.secret_unless`, which gets the object that has the value. `is_plain_variable` in `airs/redteam/mod.rs` is for adapters and targets |
| Items that the API lists apart, such as archived ones | red team | Done in #107: `Query::wants_all` tells `.list_parts_by_offset` to read every list when `scm` looks for an item, exports or imports |
| A filter with several values | model security, red team | Done in #84: a flag of `.filters` with `ArgAction::Append` can be repeated, and `Query::filter_values` reads it |
| A delete that is only requested | model security | Done in #84: `.deleted_softly` with the place of the mark |
| Secrets inside an address | model security: scans, artifact scans, `pypi-auth` | Done in #86: `.address_at`, and `redact::address` and `redact::learn_address` for a hand-written command. #92 adds `redact::learn_encoded` for one part |
| An action that is only requested | red team | Done in #113: `.only_requested`, as `.deleted_softly` for a delete |
| An order that the service takes only in a change | gateway API keys, and later providers | Done in #131: `.sends_item` gives such an action the checks and the `.change_note` of a change. `.action_note` is a message from the answer, after a secret is saved |
| A total that is a cap | model security: scans, artifact scans, artifacts | Done in #86: `More::AtLeast` |
| A window between two times | model security, gateway usage | Done in #86: `flags::start` and `flags::end`, `.start_and_end` and `Query::start_and_end`. Since #139 `gateway/telemetry_query.rs` has the window of telemetry, with `--days`, and since #136 also that of the audit logs, without it |
| A `create` that must not be done twice | model security, red team | Done in #86: `.if_lost` also without a secret |
| Parts of an item that may be incomplete | model security, red team | Done in #86: `.parent_note` of the parent. Since #113 also for the lists of one item |
| `--secret-output` for a command without an item | model security | Done in #91: `resource::SecretFile` with `flags::secret_output`, which `.shown_once` uses too |
| A change from a file where `replace` is not offered | gateway, runtime, red team, model security | Done in #85: `.update_from_file` gives `update` the flag `--file`, with only the changes. Where there is an `import`, that can stand in |
| A column for what is in one of two places | model security, for the instances of a rule in groups and in supply chain groups | Done in #85: `.or_at` of a `Field::read_only` |
| A change that has to be compared with what was there | model security, for the members of supply chain groups | Done in #89: `.create_checked`, `.update_checked` and `.delete_checked`, with `.check_new` and `.delete_warning_checked` for a dry run |
| Workspaces in a field of an item | gateway secret references and deployments | Done in #137: `.workspaces_at` takes names and slugs, and `.difference_note` says who loses access |
| Limits and time for each resource | supply chain, inference, waiting | Larger answers, longer waits. Done in #141 for inference: `connection::inference` and `flags::timeout`. Done in #94 for one call of the supply chain: `Connection::client_for_answers_of` |
| A workspace that an SDK client cannot name | supply chain | Done in #188: `WorkspaceForm::ScopeName` with `Connection::client_in_workspace` |
| An upload to a signed address | supply chain | Done in #188: `upload.rs`, outside the SDK and without credentials |
| Decimal numbers | gateway usage and rate limits | Done in #138: `Field::number`. Its flag refuses a number that would change on its way, and 5.0 is no change of 5 |
| Text output, and text that arrives in parts | inference | Must hide a secret that is split over two parts. Done: `terminal::escape_lines` for a whole answer (#141), and `redact::Parts` with `output::write_part` for one in parts (#142) |

Section 7 of each area file has the evidence. Before adding an option, check that a second resource needs it. If not, keep it in the domain.

## 5. What every pull request touches

The full table is in [foundation-changes](areas/foundation-changes.md), section 9. In short: the command tree, `old_wordings.rs`, `tests/grammar/registry.rs`, the SDK features in `Cargo.toml`, DESIGN, a page in `docs-site/` with its place in `sidebars.js`, the generated reference, and the skill, which has 99 of its 100 lines, so something has to go before anything is added.

The grammar test registers an action name once for the whole tree, so a name means the same everywhere: its item is required, optional or not allowed (`Item` in `registry.rs`). No area or resource can have the name of an action. Search all area files for a name before registering it.

Every area of `airs` has landed, so `tests/usage.rs` has no list of planned ones any more. `airs` itself is available since `workspaces` (#38), `gateway` since `gateway workspaces` (#39), `runtime` since #49, `redteam` since #82, all of it since #116, `model-security` since #84, and `supplychain` since #94.

## 6. Testing

- Every test talks to a `Fixture` on `127.0.0.1` through the harness.
- The tests of an area are a module of `crates/scm-cli/tests/airs`, as `workspaces.rs` is. Those of `runtime`, `redteam`, `model-security` and `supplychain` have a folder there, with a file for each resource.
- For each resource: one `list`, one change, each secret, each version, each filter. The shared implementation has its own tests.
- For each new credential: a test that no other host receives it.
- For scans and inference: a lost answer, an interruption, and an unclear verdict.
- Live checks only under D5. Never put real tenant data in a fixture, a test, an issue or a commit.
