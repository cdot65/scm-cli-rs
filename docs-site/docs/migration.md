---
title: Moving to scm
description: What will change for users of prisma-airs-cli and pan-scm-cli.
---

# Moving to scm

:::note[What works today]

`scm tenant`, `scm doctor`, `scm iam`, [`scm incidents`](incidents.md), [`scm subscription`](subscription.md), [`scm dlp`](dlp.md), [`scm browser`](browser.md), all [workflows](commands/workflows.md) and every area of `scm airs`, `scm firewalls` and `scm sase` work, but for [a few commands](#what-scm-leaves-out). [What was tried with a real tenant](index.md#status) is on the first page.

:::

An old wording of prisma-airs-cli still works, or it stops with exit code 2 and an error that names the new form, or says why there is none. If the new command does not work yet, the error says so. [A few flags](#same-flag-other-meaning) still work but mean something else, and no error can tell you. `pan-scm-cli` wordings such as `scm show …` stop the same way. Both errors link to this page.

The table shows the new forms as `scm` commands. Started under the name `airs`, which [no package installs yet](concepts.md#the-airs-shortcut), the program names the ones it reaches that way instead, such as `airs dlp`.

## From prisma-airs-cli

| prisma-airs-cli | scm |
|---|---|
| `airs strata …`, also typed as `scm strata …` | `scm firewalls …` or `scm sase …`, [group by group](#firewalls-and-prisma-access) |
| `airs runtime dlp patterns list`, `get`, `create`, `delete` | `scm dlp data-patterns` with the same verb, with [other flags](#enterprise-dlp) |
| `airs runtime dlp patterns replace` | `scm dlp data-patterns replace`, with [other flags](#enterprise-dlp) |
| `airs runtime dlp patterns patch` | `scm dlp data-patterns update`, with [other flags](#enterprise-dlp) |
| `airs runtime dlp dictionaries list`, `get`, `create`, `delete` | `scm dlp dictionaries` with the same verb, with [other flags](#enterprise-dlp) |
| `airs runtime dlp dictionaries replace` | `scm dlp dictionaries replace`, with [other flags](#enterprise-dlp) |
| `airs runtime dlp dictionaries patch` | `scm dlp dictionaries update`, with [other flags](#enterprise-dlp) |
| `airs runtime dlp backup` | `scm dlp data-patterns export`, `scm dlp dictionaries export` and `scm dlp data-profiles export`, with [other flags](#enterprise-dlp) |
| `airs runtime dlp restore` | `scm dlp dictionaries import --file`, `scm dlp data-patterns import --file` and then `scm dlp data-profiles import --file`, with [other flags](#enterprise-dlp). No `import` reads a backup of prisma-airs-cli |
| `airs runtime dlp profiles delete` | Dropped: the service cannot delete a data profile |
| `airs runtime dlp profiles list`, `get`, `create` | `scm dlp data-profiles` with the same verb, with [other flags](#enterprise-dlp) |
| `airs runtime dlp profiles patch` | `scm dlp data-profiles update`, with [other flags](#enterprise-dlp) |
| `airs runtime dlp profiles replace` | `scm dlp data-profiles replace`, with [other flags](#enterprise-dlp) |
| `airs runtime dlp filtering-profiles list`, `get` | `scm dlp filtering-profiles` with the same verb, with [other flags](#enterprise-dlp) |
| `airs runtime dlp filtering-profiles replace` | `scm dlp filtering-profiles update` with flags, or `scm dlp filtering-profiles replace --file`, with [other flags](#enterprise-dlp) |
| `airs runtime dlp document-types patch`, `replace` | Dropped: a change needs the name of the first file, which the service does not always show. A new document type can take its place |
| `airs runtime dlp document-types`, the other commands | `scm dlp document-types` with the same verb, with [other flags](#enterprise-dlp) |
| `airs runtime dlp edm-datasets` | `scm dlp edm-datasets` with the same verb, with [other flags](#enterprise-dlp) |
| `airs runtime dlp endpoint-policies patch` | `scm dlp endpoint-policies update`, with [other flags](#enterprise-dlp) |
| `airs runtime dlp endpoint-policies`, the other commands | `scm dlp endpoint-policies` with the same verb, with [other flags](#enterprise-dlp) |
| `airs runtime dlp ocr` | `scm dlp ocr` with the same verb, with [other flags](#enterprise-dlp) |
| `airs runtime dlp peripherals` | `scm dlp peripherals` with the same verb, with [other flags](#enterprise-dlp) |
| `airs runtime dlp reports get` | `scm dlp reports get`, and `scm dlp reports content` for what was matched |
| `airs runtime dlp legacy-incidents list-assignees`, `get-assignee`, `save-assignee` | Dropped: the vendor has deprecated these requests, and assignees now come from access policies |
| `airs runtime dlp legacy-incidents delete-notes` | Dropped: the service does not say how to remove notes |
| `airs runtime dlp incidents query`, `results`, `export` | `scm dlp incidents list`, with [other flags](#enterprise-dlp) |
| `airs runtime dlp incidents get` | `scm dlp incidents get`, and `scm dlp incidents content` for what was matched |
| `airs runtime dlp incidents update` | `scm dlp incidents update`, with [other flags](#enterprise-dlp) |
| `airs runtime dlp legacy-incidents list`, `get` | `scm dlp incidents list`, `get`. An incident may have another ID there |
| `airs runtime dlp legacy-incidents set-assignee`, `set-notes`, `set-resolution-status` | `scm dlp incidents update`, with [other flags](#enterprise-dlp) |
| `airs runtime profiles list`, `get`, `create`, `update`, `delete` | The same, with [other flags](#runtime-security) |
| `airs runtime profiles backup`, `restore` | `scm airs runtime profiles export`, `import`, with [other flags](#runtime-security) |
| `airs runtime profiles cleanup` | `scm airs runtime profiles prune`, with [other flags](#runtime-security) |
| `airs runtime profiles list --all-versions`, `get --all-versions` or `--revision` | `scm airs runtime profiles revisions` |
| `airs runtime topics list`, `get`, `create`, `update`, `delete` | The same, with [other flags](#runtime-security). `create` no longer changes a topic that exists |
| `airs runtime topics apply`, `revert` | The same, with [other flags](#runtime-security) |
| `airs runtime topics eval` | The same, with [other flags](#runtime-security) and another file |
| `airs runtime topics sample` | None: the help of `scm airs runtime topics eval` has an example of the file, and [so does this site](runtime.md#measure-a-topic) |
| `airs runtime api-keys list`, `create`, `regenerate`, `delete` | The same, and `get`, with [other flags](#runtime-security) |
| `airs runtime customer-apps list`, `get`, `update`, `delete`, `consumption` | The same, with [other flags](#runtime-security) |
| `airs runtime dashboard applications`, `apps-list` | `scm airs runtime applications list`, with [other flags](#runtime-security) |
| `airs runtime dashboard application` | `scm airs runtime applications get <name or ID>`, with [other flags](#runtime-security) |
| `airs runtime dashboard application-violations` | `scm airs runtime applications violations <name or ID>`, with [other flags](#runtime-security) |
| `airs runtime dashboard top-applications` | `scm airs runtime applications ranking`, with [other flags](#runtime-security) |
| `airs runtime dashboard violations-trend` | `scm airs runtime applications trend`, with [other flags](#runtime-security) |
| `airs runtime sessions list`, `get`, `transaction`, `chart` | The same, with [other flags](#runtime-security) |
| `airs runtime sessions scan-content` | `scm airs runtime sessions content`, with [other flags](#runtime-security) |
| `airs runtime scan` | The same, with [other flags](#runtime-security) |
| `airs runtime scan-logs query` | `scm airs runtime scan-results search`, with [other flags](#runtime-security) |
| `airs runtime bulk-scan` | `scm airs runtime scan-batches start`, with [other flags](#runtime-security) |
| `airs runtime resume-poll` | `scm airs runtime scan-batches resume <ID>`, with [other flags](#runtime-security) |
| `airs runtime scan-logs results` | `scm airs runtime scan-results lookup`, with [other flags](#runtime-security) |
| `airs runtime scan-logs reports` | `scm airs runtime scan-reports lookup`, with [other flags](#runtime-security) |
| `airs runtime report` | Dropped: `scm` makes no HTML report of the whole environment. `scm airs runtime applications list` and `scan-results search` have the data |
| `airs runtime deployment-profiles list` | The same, and `get`. The [auth code is hidden](#runtime-security) |
| `airs runtime exception-patterns create` | The same, with [other flags](#runtime-security) |
| `airs redteam targets list`, `get`, `delete`, `profile`, `error-logs`, `metadata` | The same, with [differences](#ai-red-teaming) |
| `airs redteam targets templates` and `init` | `scm airs redteam targets starter-file --provider <provider>`, with [other flags](#ai-red-teaming) |
| `airs redteam targets backup` | `scm airs redteam targets export`, [without the secrets](#ai-red-teaming) |
| `airs redteam targets restore` | `scm airs redteam targets import`, [after you put in the secrets](#ai-red-teaming) |
| `airs redteam targets create`, `update`, `update-profile` | The same, with [other flags](#ai-red-teaming). `update` no longer takes a file |
| `airs redteam targets probe`, `validate-auth` | The same, with [other flags](#ai-red-teaming) |
| `airs redteam adapter` | `scm airs redteam adapters` with the same verb, with [other flags](#ai-red-teaming) |
| `airs redteam network-broker channels list`, `get`, `create`, `update` | `scm airs redteam channels` with the same verb, with [other flags](#ai-red-teaming) |
| `airs redteam network-broker stats` | `scm airs redteam channels show-stats` |
| `airs redteam prompt-sets list`, `get`, `create`, `update`, `archive`, `upload` | `scm airs redteam prompt-sets` with the same verb, with [other flags](#ai-red-teaming) |
| `airs redteam prompt-sets archive --unarchive` | `scm airs redteam prompt-sets unarchive` |
| `airs redteam prompt-sets download` | `scm airs redteam prompt-sets template`, with [other flags](#ai-red-teaming) |
| `airs redteam prompts list`, `get`, `update`, `delete` | `scm airs redteam prompts` with the same verb and `--prompt-set`, with [other flags](#ai-red-teaming) |
| `airs redteam prompts add` | `scm airs redteam prompts create --prompt-set <set>` |
| `airs redteam properties list`, `create`, `values` | `scm airs redteam properties` with the same verb, with [other flags](#ai-red-teaming) |
| `airs redteam properties add-value` | `scm airs redteam properties create-value`, with [other flags](#ai-red-teaming) |
| `airs redteam categories` | `scm airs redteam categories list` |
| `airs redteam languages` | `scm airs redteam languages list`, and `--plane management` for `--management` |
| `airs redteam scan` | The same, with [other flags](#ai-red-teaming) |
| `airs redteam list` | `scm airs redteam scans list`, with [other flags](#ai-red-teaming) |
| `airs redteam status` | `scm airs redteam scans get` |
| `airs redteam abort` | `scm airs redteam scans abort` |
| `airs redteam report <id>` | `scm airs redteam scans report`, and [`scans attacks`](#ai-red-teaming) for `--attacks` |
| `airs redteam dashboard` | None: `scm` makes no HTML report of the whole environment. For one scan, `scm airs redteam scans report` |
| `airs redteam instances` | `scm airs redteam instances` with the same verb, and [a file](#ai-red-teaming) for `create` and `update` |
| `airs redteam devices` | `scm airs redteam devices` with the same verb and [`--instance-id`](#ai-red-teaming) |
| `airs redteam registry-credentials` | `scm airs redteam registry-credentials create --secret-output <new-file>` |
| `airs redteam eula status` / `content` / `accept` | `scm airs redteam eula get` / `content` / `accept`, with [other flags](#ai-red-teaming) |
| `airs model-security groups list`, `get`, `create`, `update`, `delete` | `scm airs supplychain model-groups` with the same verb, with [other flags](#ai-model-security) |
| `airs model-security rule-instances list`, `get`, `update` | `scm airs supplychain model-rule-instances` with the same verb and `--model-group <group>`, with [other flags](#ai-model-security) |
| `airs model-security rules list`, `get` | `scm airs supplychain rules list`, `get`, with [other flags](#ai-model-security) |
| `airs model-security scans list`, `get`, `create` | `scm airs supplychain model-scans` with the same verb, with [other flags](#ai-model-security) |
| `airs model-security scans evaluations`, `violations`, `files` | `scm airs supplychain model-scan-evaluations`, `model-scan-violations`, `model-scan-files` with `list --model-scan-id <ID>`, with [other flags](#ai-model-security) |
| `airs model-security scans evaluation`, `violation` | `scm airs supplychain model-scan-evaluations get <ID>`, `model-scan-violations get <ID>` |
| `airs model-security labels add`, `set`, `delete` | `scm airs supplychain model-scans label`, `replace-labels`, `unlabel`, with [other flags](#ai-model-security) |
| `airs model-security labels keys` | `scm airs supplychain model-scan-label-keys list`, with [other flags](#ai-model-security) |
| `airs model-security labels values <key>` | `scm airs supplychain model-scan-label-values list --label-key <key>`, with [other flags](#ai-model-security) |
| `airs model-security supply-chain-groups list`, `get`, `create`, `update`, `delete` | `scm airs supplychain groups` with the same verb, with [other flags](#skills-and-supply-chain-groups) |
| `airs model-security supply-chain-groups rule-instances list`, `get`, `update` | `scm airs supplychain rule-instances` with `--group <group>`, with [other flags](#skills-and-supply-chain-groups) |
| `airs model-security models list`, `get` | `scm airs supplychain models list`, `get`, with [other flags](#ai-model-security) |
| `airs model-security models versions`, `version` | `scm airs supplychain model-versions list --model <name-or-ID>`, `model-versions get <ID>`, with [other flags](#ai-model-security) |
| `airs model-security models files` | `scm airs supplychain model-version-files list --model-version-id <ID>`, with [other flags](#ai-model-security) |
| `airs model-security artifacts list`, `get` | `scm airs supplychain skills list`, `get`, with [other flags](#skills-and-supply-chain-groups) |
| `airs model-security artifact-overrides list`, `get`, `create`, `delete` | `scm airs supplychain overrides` with the same verb, with [other flags](#skills-and-supply-chain-groups) |
| `airs model-security artifact-scans list`, `get`, `create`, `lookup`, `upload-url` | `scm airs supplychain skill-scans` with the same verb, with [other flags](#skills-and-supply-chain-groups) |
| `airs model-security artifact-scans evaluations`, `violations` | `scm airs supplychain skill-scan-evaluations`, `skill-scan-violations` with `list --skill-scan-id <ID>`, with [other flags](#skills-and-supply-chain-groups) |
| `airs model-security pypi-auth` | `scm airs supplychain pypi-auth`, with [another flag](#ai-model-security) |
| `airs model-security install` | `scm airs supplychain install`, [without `--fetch-uv`](#ai-model-security) |
| `airs supplychain rules list`, about the rules of AgentGuard | The same command is now about the rules of AI model security. Those of AgentGuard are in `scm airs supplychain agentguard-rules list`, with other flags, as for the scans in the next row. `--max` and `--offset` are an error that says so |
| `airs supplychain scans list` | `scm airs supplychain agentguard-scans list`, with other flags: `--limit <n>` was the size of a page, 10 by default, and is now the number of items in all, 100 by default. `--all` has [no limit](supplychain.md#see-the-scans), and `--limit <n>` replaces `--max <n>` |
| `airs supplychain scans vulnerabilities <ID>` | `scm airs supplychain agentguard-vulnerabilities list --scan-id <ID>`, also with `--include-content` |
| `airs supplychain stats` | `scm airs supplychain agentguard-stats get`, without `--time-period`: the service has only one window |
| `airs supplychain report` | Dropped: `scm` makes no HTML report of the whole environment. `scm airs supplychain agentguard-stats get` and `agentguard-scans list` have the data |
| `airs agentguard`, the earlier name of `airs supplychain` | The new form of the same command of `airs supplychain` |
| `airs supplychain skills scan <zip>` | `scm airs supplychain scan <zip>`, with [other flags](#skills-and-supply-chain-groups) |
| `airs supplychain skills list`, `get`, about the scans | The same commands are now about the skills. The scans are in `scm airs supplychain skill-scans list`, `get`, with [other flags](#skills-and-supply-chain-groups) |
| `airs supplychain skills evaluations`, `violations` | `scm airs supplychain skill-scan-evaluations`, `skill-scan-violations` with `list --skill-scan-id <ID>`, with [other flags](#skills-and-supply-chain-groups) |
| `airs supplychain skills lookup` | `scm airs supplychain skill-scans lookup`, with [other flags](#skills-and-supply-chain-groups) |
| `airs supplychain skills inventory list`, `get` | `scm airs supplychain skills list`, `get`, with [other flags](#skills-and-supply-chain-groups) |
| `airs supplychain groups list`, `get`, `create`, `update`, `delete` | The same, with [other flags](#skills-and-supply-chain-groups) |
| `airs supplychain groups rule-instances list`, `get`, `update` | `scm airs supplychain rule-instances` with `--group <group>`, with [other flags](#skills-and-supply-chain-groups) |
| `airs supplychain overrides list`, `get`, `create`, `delete` | The same, with [other flags](#skills-and-supply-chain-groups) |
| `airs scopes …`, `airs gateway scopes …` | `scm iam scopes …`, with [other flags](#scopes-and-access-policies) |
| `airs scopes access-policies …` | `scm iam access-policies …`, with [other flags](#scopes-and-access-policies) |
| `scm airs iam …`, `scm airs workflows …`, `scm airs tenant …` | The same without `airs`. Started as `airs`, the program still has all three |
| `airs browser users list`, `get`, `suspend`, `resume`, `force-reauth` | `scm browser users` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser user-groups list`, `get`, `create`, `update`, `delete` | `scm browser user-groups` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser user-groups members` | `scm browser user-groups get`, with [other flags](#prisma-access-browser) |
| `airs browser devices list`, `get`, `suspend`, `resume`, `force-reauth`, `archive`, `delete` | `scm browser devices` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser devices restore` | `scm browser devices unarchive`, with [other flags](#prisma-access-browser) |
| `airs browser device-groups list`, `get`, `create`, `delete` | `scm browser device-groups` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser device-groups update` | `scm browser device-groups replace`, with [other flags](#prisma-access-browser) |
| `airs browser device-groups patch` | `scm browser device-groups update`, with [other flags](#prisma-access-browser) |
| `airs browser applications list`, `get`, `create`, `delete` | `scm browser applications` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser applications patch` | `scm browser applications update`, with [other flags](#prisma-access-browser) |
| `airs browser applications bulk-create` | `scm browser applications import --file`, with [other flags](#prisma-access-browser) |
| `airs browser applications bulk-delete` | `scm browser applications delete`, one at a time, with [other flags](#prisma-access-browser) |
| `airs browser applications categories` | `scm browser application-categories list` |
| `airs browser applications plugins list`, `get`, `create`, `delete` | `scm browser application-plugins` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser applications plugins update` | `scm browser application-plugins replace`, with [other flags](#prisma-access-browser) |
| `airs browser application-groups list`, `get`, `create`, `delete` | `scm browser application-groups` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser application-groups patch` | `scm browser application-groups update`, with [other flags](#prisma-access-browser) |
| `airs browser application-tags list`, `get`, `create`, `update`, `delete` | `scm browser application-tags` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser application-tags bulk-update` | `scm browser applications update`, one at a time, with [other flags](#prisma-access-browser) |
| `airs browser assets upload-background-image` | `scm browser assets create --kind background-image`, with [other flags](#prisma-access-browser) |
| `airs browser assets upload-browser-icon` | `scm browser assets create --kind browser-icon`, with [other flags](#prisma-access-browser) |
| `airs browser assets upload-company-logo` | `scm browser assets create --kind company-logo`, with [other flags](#prisma-access-browser) |
| `airs browser assets upload-eula` | `scm browser assets create --kind eula`, with [other flags](#prisma-access-browser) |
| `airs browser assets upload-pac-file` | `scm browser assets create --kind pac-file`, with [other flags](#prisma-access-browser) |
| `airs browser assets upload-web-app-icon` | `scm browser assets create --kind web-app-icon`, with [other flags](#prisma-access-browser) |
| `airs browser user-requests list`, `get`, `revoke` | `scm browser user-requests` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser user-requests action` | `scm browser user-requests approve` or `scm browser user-requests decline`, with [other flags](#prisma-access-browser) |
| `airs browser evidences recordings list` | `scm browser recordings list`, with [other flags](#prisma-access-browser) |
| `airs browser evidences recordings download` | None yet, because nobody has seen how the service hands out the file; `scm browser recordings list` says what there is |
| `airs browser evidences screenshots list` | `scm browser screenshots list`, with [other flags](#prisma-access-browser) |
| `airs browser evidences screenshots download` | None yet, because nobody has seen how the service hands out the file; `scm browser screenshots list` says what there is |
| `airs browser integrations cloud-storage list`, `get`, `create`, `update`, `delete` | `scm browser cloud-storage` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser integrations idp-application-sync list`, `get` | `scm browser idp-application-sync` with the same verb |
| `airs browser config pending-changes` | `scm browser pending-changes list`, with [other flags](#prisma-access-browser) |
| `airs browser config publish`, `airs browser config partial-publish` | `scm browser publish`, and `scm browser publish --change` for a part, with [other flags](#prisma-access-browser) |
| `airs browser config discard` | `scm browser discard` |
| `airs browser config export-terraform` | `scm browser export-terraform`, with [other flags](#prisma-access-browser) |
| `airs browser policy access-and-data overview` | `scm browser policy access-and-data-rules list` and `scm browser policy access-and-data-sections list`, with [other flags](#prisma-access-browser) |
| `airs browser policy access-and-data positions patch` | `scm browser policy access-and-data-rules move` or `scm browser policy access-and-data-sections move`, with [other flags](#prisma-access-browser) |
| `airs browser policy access-and-data positions replace` | Dropped: a rule or a section moves one at a time, with `scm browser policy access-and-data-rules move` or `scm browser policy access-and-data-sections move` |
| `airs browser policy access-and-data rules create`, `get`, `delete` | `scm browser policy access-and-data-rules` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser policy access-and-data rules patch` | `scm browser policy access-and-data-rules update`, with [other flags](#prisma-access-browser) |
| `airs browser policy access-and-data sections create`, `get`, `update`, `delete` | `scm browser policy access-and-data-sections` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser policy access-and-data sections patch` | `scm browser policy access-and-data-sections update` for the name, `scm browser policy access-and-data-sections move` for the place, with [other flags](#prisma-access-browser) |
| `airs browser policy customization overview` | `scm browser policy customization-rules list` and `scm browser policy customization-sections list`, with [other flags](#prisma-access-browser) |
| `airs browser policy customization positions patch` | `scm browser policy customization-rules move` or `scm browser policy customization-sections move`, with [other flags](#prisma-access-browser) |
| `airs browser policy customization positions replace` | Dropped: a rule or a section moves one at a time, with `scm browser policy customization-rules move` or `scm browser policy customization-sections move` |
| `airs browser policy customization rules create`, `get`, `delete` | `scm browser policy customization-rules` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser policy customization rules patch` | `scm browser policy customization-rules update`, with [other flags](#prisma-access-browser) |
| `airs browser policy customization sections create`, `get`, `update`, `delete` | `scm browser policy customization-sections` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser policy customization sections patch` | `scm browser policy customization-sections update` for the name, `scm browser policy customization-sections move` for the place, with [other flags](#prisma-access-browser) |
| `airs browser policy security overview` | `scm browser policy security-rules list` and `scm browser policy security-sections list`, with [other flags](#prisma-access-browser) |
| `airs browser policy security positions patch` | `scm browser policy security-rules move` or `scm browser policy security-sections move`, with [other flags](#prisma-access-browser) |
| `airs browser policy security positions replace` | Dropped: a rule or a section moves one at a time, with `scm browser policy security-rules move` or `scm browser policy security-sections move` |
| `airs browser policy security rules create`, `get`, `delete` | `scm browser policy security-rules` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser policy security rules patch` | `scm browser policy security-rules update`, with [other flags](#prisma-access-browser) |
| `airs browser policy security sections create`, `get`, `update`, `delete` | `scm browser policy security-sections` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser policy security sections patch` | `scm browser policy security-sections update` for the name, `scm browser policy security-sections move` for the place, with [other flags](#prisma-access-browser) |
| `airs browser policy sign-in overview` | `scm browser policy sign-in-rules list` and `scm browser policy sign-in-sections list`, with [other flags](#prisma-access-browser) |
| `airs browser policy sign-in positions patch` | `scm browser policy sign-in-rules move` or `scm browser policy sign-in-sections move`, with [other flags](#prisma-access-browser) |
| `airs browser policy sign-in positions replace` | Dropped: a rule or a section moves one at a time, with `scm browser policy sign-in-rules move` or `scm browser policy sign-in-sections move` |
| `airs browser policy sign-in rules create`, `get`, `delete` | `scm browser policy sign-in-rules` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser policy sign-in rules patch` | `scm browser policy sign-in-rules update`, with [other flags](#prisma-access-browser) |
| `airs browser policy sign-in sections create`, `get`, `update`, `delete` | `scm browser policy sign-in-sections` with the same verb, with [other flags](#prisma-access-browser) |
| `airs browser policy sign-in sections patch` | `scm browser policy sign-in-sections update` for the name, `scm browser policy sign-in-sections move` for the place, with [other flags](#prisma-access-browser) |
| `airs browser …`, also `prisma-browser` and `seb` | `scm browser …`, also `scm seb …` |
| `airs subscription instances list`, `licenses list` | [`scm subscription`](subscription.md) `instances list`, `licenses list`, with the same flags |
| `airs subscription instances create-free`, `onboard` | None: `scm` does not manage tenants in the cloud, and nothing can undo these requests |
| `subscriptions`, `instance` and `license`, the short names of these groups | Their whole name |
| `airs workspaces list`, `get`, `create`, `update` | The same, with [other flags](#workspaces) |
| `airs workspaces archive`, and its alias `delete` | None: the service cannot delete a workspace |
| `airs gateway egress-allowlist list`, `get`, `create`, `update`, `delete` | The same, with [other flags](#egress-allowlist-of-the-ai-gateway) |
| `airs gateway integrations list`, `get`, `create`, `update`, `delete` | The same, with [other flags](#integrations-of-the-ai-gateway) |
| `airs gateway integrations providers` | `scm airs gateway ai-providers list` |
| `airs gateway integrations models list`, `set` | `scm airs gateway integrations list-models`, `set-models`, with [other flags](#integrations-of-the-ai-gateway) |
| `airs gateway integrations workspaces list`, `set` | `scm airs gateway integrations list-workspaces`, `set-workspaces`, with [other flags](#integrations-of-the-ai-gateway) |
| `airs gateway mcp integrations list`, `get`, `create`, `update`, `delete` | `scm airs gateway mcp-integrations …`, with [other flags](#mcp-integrations-of-the-ai-gateway) |
| `airs gateway mcp integrations capabilities list`, `set` | `scm airs gateway mcp-integrations list-capabilities`, `set-capabilities`, with [other flags](#mcp-integrations-of-the-ai-gateway) |
| `airs gateway mcp integrations metadata` | `scm airs gateway mcp-integrations show-metadata` |
| `airs gateway mcp integrations workspaces list`, `set` | `scm airs gateway mcp-integrations list-workspaces`, `set-workspaces`, with [other flags](#mcp-integrations-of-the-ai-gateway) |
| `airs gateway configs list`, `get`, `create`, `update`, `delete` | The same, with [other flags](#configs-of-the-ai-gateway) |
| `airs gateway configs versions` | `scm airs gateway configs list-versions` |
| `airs gateway deployments list`, `get`, `create`, `update`, `ping` | The same, with [other flags](#deployments-of-the-ai-gateway) |
| `airs gateway organisations self get`, `update` | `scm airs gateway organisation get`, `update`, with `--file` for `--set` and `--set-string`, and without `--force`: it does not ask |
| `airs gateway organisations info` | `scm airs gateway organisation get`, without the settings, which can have secrets |
| `airs gateway organisations auth-settings get`, `update` | `scm airs gateway auth-settings get`, `update`, with [other flags](#sign-in-to-the-ai-gateway) |
| `airs gateway plugins list`, `create` | The same. `create` takes only `--file`, with `integration_id` and `credentials` in the file. So `--integration-id`, `--credential`, `--set`, `--set-string` and `--organisation-id` are gone |
| `airs gateway deployments archive` | `scm airs gateway deployments delete`, which archives too, without `--organisation-id` |
| `airs gateway guardrails list`, `get`, `create`, `update`, `delete` | The same, with [other flags](#guardrails-of-the-ai-gateway) |
| `airs gateway guardrails catalog` | `scm airs gateway guardrail-checks list` |
| `airs gateway admin-guardrails list`, `get`, `create`, `update`, `delete` | The same, with [other flags](#guardrails-of-the-whole-tenant) |
| `airs gateway admin-guardrails mcp-servers list`, `sync`, `upsert` | `scm airs gateway admin-guardrails list-mcp-servers`, `sync-mcp-servers`, `set-mcp-server`, with [other flags](#guardrails-of-the-whole-tenant) |
| `airs gateway providers list`, `get`, `create`, `update`, `delete` | The same, with [other flags](#providers-of-the-ai-gateway) |
| `airs gateway api-keys service list`, `get`, `create`, `update`, `delete`, `rotate` | `scm airs gateway service-api-keys` with the same verb and [other flags](#api-keys-of-the-ai-gateway) |
| `airs gateway api-keys user list`, `get`, `create`, `update`, `delete`, `rotate` | `scm airs gateway user-api-keys` with the same verb and [other flags](#api-keys-of-the-ai-gateway) |
| `airs gateway audit-logs list` | [The same](gateway.md#audit-logs), with [other flags](#audit-logs-of-the-ai-gateway) |
| `airs gateway workspaces list`, `get` | The same, with [other flags](#workspaces-of-the-ai-gateway) |
| `airs gateway workspaces create`, `update` | `scm airs workspaces create`, `update`: Strata Cloud Manager manages the workspaces, and the gateway refuses to change them |
| `airs gateway workspaces archive`, and its alias `delete` | None: nothing can delete a workspace. [`scm airs workspaces`](workspaces.md) manages them |
| `airs gateway telemetry cost`, `requests`, `latency`, `tokens`, `errors`, `users`, `user-trends`, `error-trends`, `error-category-trends`, `grouped-errors`, `rescued-retries`, `filter-boundaries` | [`scm airs gateway telemetry <metric> get`](gateway-telemetry.md), with the same name and [other flags](#ai-gateway-telemetry). `cost` is in cents |
| `airs gateway telemetry cache summary`, `cache trend` | `scm airs gateway telemetry cache-summary get`, `cache-hit-trend get` |
| `airs gateway telemetry feedback distribution`, `models`, `trend`, `weighted` | `scm airs gateway telemetry feedback-score-distribution get`, `feedback-models get`, `feedback-trend get`, `feedback-weighted get` |
| `airs gateway telemetry group-by <dimension>` | [`scm airs gateway telemetry groups list --by <dimension>`](gateway-telemetry.md#groups), with [other flags](#ai-gateway-telemetry) |
| `airs gateway telemetry logs list` | [The same](gateway-telemetry.md#log-records), with [other flags](#ai-gateway-telemetry) |
| `airs gateway report`, and its alias `dashboard` | Dropped: `scm` makes no HTML report of the whole environment. [`scm airs gateway telemetry`](gateway-telemetry.md) has the numbers |
| `airs gateway inference chat`, `responses`, `messages`, `count-tokens`, `embeddings`, `decisions` | The same, with [other flags](#ai-gateway-inference) |
| `airs tenancy …`, `airs tsg …`, `airs tsgs …` | None, see [below](#what-scm-leaves-out) |
| `airs mcp …`, and `airs runtime` with `history`, `jobs`, `schedules`, `receipts` or `sync` | None, see [below](#what-scm-leaves-out) |
| `airs tenant create`, `airs tenant delete` | `scm tenant add`, `scm tenant remove` |
| `airs tenant read` | `scm tenant get` |
| `airs tenant set`, `airs tenant unset` | `scm tenant update` |
| `airs tenant switch` | `scm tenant use` |
| `airs workflows workspace-bootstrap` | The same, with [other flags](#set-up-a-workspace) |
| `airs workflows gateway-provider-onboard`, `gateway-model-onboard` | `scm workflows gateway-provider-onboard`, with [other flags](#onboard-an-ai-provider) |
| `airs workflows strata-deploy` | `scm workflows deploy`, with [other flags and other files](#deploy-a-folder-of-files) |

The short names of groups are gone: `scope`, `workspace`, `workflow`, `scopes policies`, `gateway workspace` and `model-security scsg`. `ls` for `list` and `rm` for `delete` still work.

AIRS commands that name an item, update something or use files change to the [common grammar](command-grammar.md).

### Same flag, other meaning

Look for these in your scripts. They are not always an error:

| prisma-airs-cli | scm |
|---|---|
| `list --limit <n>`, the size of a page | The number of items in all, without `--all` |
| `list --search <text>`, which the service often applied | `scm` applies it to the columns of the table |
| `airs redteam scan --wait-timeout <minutes>` | Seconds |
| `airs gateway inference … --timeout <milliseconds>` | Seconds, at most 3600 |
| `airs workspaces list --name <text>`, a part of the name | The whole name. `--search` finds a part |
| `airs workspaces list --all`, also the archived ones of the gateway | [All of the Workspace Service](#workspaces) |
| `airs gateway workspaces list --all`, the active and the archived ones of the whole tenant | [Only the active ones that the service account may use](#workspaces-of-the-ai-gateway). `--all-in-tenant` and `--status archived` show the others |
| `airs workspaces create`, which also made the scope and bound the workspace | [Only the workspace](#workspaces) |
| `airs workflows workspace-bootstrap`, which gave the service account a role by itself | [Only with `--assign-self`](#set-up-a-workspace) |
| `airs gateway configs update --workspace`, which moved the config | [Where the config is](#configs-of-the-ai-gateway) |
| `airs strata commit`, which neither asked nor waited | `scm firewalls commit` [asks first and then waits](shared-configuration.md#push-the-changes). `--force` leaves out the question, and `--no-wait` the waiting. Repeat `--folder` and `--admin` for each: a comma no longer divides them |
| `airs strata jobs wait`, which looked at one job only | `scm firewalls jobs wait` also waits for [the jobs below it](shared-configuration.md#follow-a-configuration-job), and exits 1 if one of them failed |
| `airs strata jobs list --parent-id`, which filtered one page only | Looks at the whole list |
| `airs strata operations device …`, which only started a job without `--wait` | [Waits for the answers](firewall-operations.md#ask-live-firewalls) and exits 1 unless every firewall gave one. `--no-wait` leaves that out. Repeat `--device` for each: a comma no longer divides them |
| `airs strata operations local-config download`, which wrote to standard output without a file | [Writes only to a new file](firewall-operations.md#saved-configurations), and takes only the ID of a version |
| `airs runtime topics delete --force`, which also took the topic out of the profiles | Only leaves out the question |
| `airs runtime topics create --name <name>`, which also changed a topic that was there | [Always asks for a new topic](#runtime-security) |
| `airs runtime profiles delete --force`, which also took the profile out of the policies that used it | Only leaves out the question |
| `airs supplychain rules list`, the rules of AgentGuard | The rules of AI model security. `agentguard-rules` has the others |
| `airs supplychain skills list` and `get`, which were about scans of skills | About the skills themselves. `skill-scans` has the scans |

### What scm leaves out

These parts of prisma-airs-cli get no new form in version 1.0:

- the MCP service: `airs mcp`, and `history`, `jobs`, `schedules`, `receipts` and `sync` of `airs runtime`. Keep using prisma-airs-cli for it.
- the HTML reports of a whole environment: `report` of runtime, gateway and supply chain, and `airs redteam report` without a job
- named scanners (`--scanner`): a registered tenant has one scanner
- windows in hours for the dashboard, sessions and scan logs. The shortest is one day.
- tenants in the cloud: scm does not list, create, change or delete them. `scm tenancy`, `scm tsg` and `scm tsgs`, which early builds of scm had, stop with an error too. [`scm tenant`](tenants.md) manages the registered tenants on this machine.
- the default folder of a tenant, `strataDefaultFolder`: scm never assumes a folder
- files that prisma-airs-cli wrote for `airs strata`: its backups, and the folders for `airs workflows strata-deploy`. Export again with scm.
- flags of `airs strata` that add or remove a part of an item, such as `--add-tag`. Only the groups of addresses, applications and services have some: [`--add-member` and `--remove-member`](shared-configuration.md#groups).
- `backup` of `airs strata setup devices`, because an import could not create a device. `scm firewalls setup devices list --all --output json` has the data, with the secrets hidden.
- `backup` of `airs strata objects quarantined-devices`, because they are a state and not a definition. `scm firewalls objects quarantined-devices list --all --output json` has the data.
- `backup` of `airs strata mobile-agent infrastructure-settings`, because the service shows these settings only one at a time, by name. `scm sase mobile-agent infrastructure-settings get <name> --output json` shows one.
- filters of your own for incidents, `--filter-rule` and `--file` of `airs strata incidents search`. [`scm incidents list`](incidents.md) has only `--status`, `--severity` and `--product`.

These commands of `airs strata` have no new form yet, and may not get one:

- all of `objects auto-tag-actions`, because the vendor documents other calls for them than the SDK has.
- `create` and `update` of [`ztna subnets`](ztna.md#subnets-are-only-to-look-at-and-delete), because the vendor's documents and the SDK disagree about their fields.

### Firewalls and Prisma Access

`airs strata` is now two domains: `scm firewalls` and `scm sase`. What both need is in both, and it is the same command there. All of it works but for [a few commands](#what-scm-leaves-out). [VPN, QoS and zones](network.md) are in both, and the rest of `network`, `setup devices` and `operations` only in `scm firewalls`, as the table below says.

Give `--tag` once for each tag, `--allow-list` once for each user or group, `--label` once for each label, and `--member`, `--add-member` and `--remove-member` once for each member: a comma no longer divides them. The error for an old command names the new form and says if it is still to come, or it says why there is none.

`backup` is now `export`, and `load` is now `import`. All other commands keep their names, unless the table says something else. The other names of a group, such as `obj`, `address` or `security-zones`, stop with the same error. Only the [short names of `scm`](command-grammar.md) stay.

| Under `airs strata` | Now | In |
|---|---|---|
| `setup folders`, `setup labels`, `setup variables`, `setup snippets` | The same | `scm firewalls`, `scm sase` |
| `setup devices` | The same; none for `backup`, because an import could not create a device. `list --all --output json` has the data | `scm firewalls` |
| `commit`, `operations commit` | `commit` | `scm firewalls`, `scm sase` |
| `jobs`, `operations jobs` | `jobs` | `scm firewalls`, `scm sase` |
| `operations device` | The same; `jobs get` or `jobs wait` for `job-status` | `scm firewalls` |
| `operations local-config` | The same | `scm firewalls` |
| `objects addresses`, `objects address-groups`, `objects applications`, `objects application-filters`, `objects application-groups`, `objects dynamic-user-groups`, `objects external-dynamic-lists`, `objects hip-objects`, `objects hip-profiles`, `objects http-profiles`, `objects log-forwarding-profiles`, `objects regions`, `objects schedules`, `objects services`, `objects service-groups`, `objects syslog-profiles`, `objects tags` | The same | `scm firewalls`, `scm sase` |
| `objects quarantined-devices` | The same; none for `backup`, because they are a state and not a definition. `list --all --output json` has the data | `scm firewalls`, `scm sase` |
| `objects auto-tag-actions` | None yet, because the vendor documents other calls than the SDK has | `scm firewalls`, `scm sase` |
| `identity auth-profiles`, `identity kerberos-profiles`, `identity ldap-profiles`, `identity radius-profiles`, `identity saml-profiles`, `identity tacacs-profiles` | The same | `scm firewalls`, `scm sase` |
| `security rules`, `security decryption-rules`, `security app-override-rules`, `security auth-rules`, `security anti-spyware`, `security decryption-profiles`, `security dns-security`, `security file-blocking`, `security url-access`, `security url-categories`, `security vulnerability-protection`, `security wildfire-antivirus` | The same | `scm firewalls`, `scm sase` |
| `network ike-crypto-profiles`, `network ike-gateways`, `network ipsec-crypto-profiles`, `network ipsec-tunnels`, `network qos-profiles`, `network qos-rules`, `network zones` | The same | `scm firewalls`, `scm sase` |
| `network nat-rules`, `network pbf-rules`, `network zone-protection-profiles`, `network aggregate-interfaces`, `network ethernet-interfaces`, `network layer2-subinterfaces`, `network layer3-subinterfaces`, `network loopback-interfaces`, `network tunnel-interfaces`, `network vlan-interfaces`, `network dhcp-interfaces`, `network bgp-address-family-profiles`, `network bgp-auth-profiles`, `network bgp-filtering-profiles`, `network bgp-redistribution-profiles`, `network ospf-auth-profiles`, `network route-access-lists`, `network route-prefix-lists`, `network bgp-route-maps`, `network bgp-route-map-redistributions`, `network logical-routers`, `network dns-proxies`, `network interface-management-profiles` | The same | `scm firewalls` |
| `deployment remote-networks`, `deployment service-connections`, `deployment bandwidth-allocations`, `deployment bgp-routing`, `deployment internal-dns-servers`, `deployment locations`, `deployment shared-infrastructure-settings` | The same | `scm sase` |
| `mobile-agent agent-profiles`, `mobile-agent agent-versions`, `mobile-agent auth-settings`, `mobile-agent enablement`, `mobile-agent forwarding-destinations`, `mobile-agent forwarding-profiles`, `mobile-agent forwarding-proxies`, `mobile-agent forwarding-source-apps`, `mobile-agent forwarding-user-locations`, `mobile-agent global-settings`, `mobile-agent tunnel-profiles` | The same | `scm sase` |
| `mobile-agent infrastructure-settings` | The same; `get` for `list`; `create` or `replace` for `load`; none for `backup`, because the service shows these settings only one at a time, by name. `get` shows them | `scm sase` |
| `mobile-agent locations` | The same; `replace` for `update` | `scm sase` |
| `ztna subnets` | The same, but some of it [may be left out](#what-scm-leaves-out); `filter-values` for `filters` | `scm sase` |
| `ztna applications`, `ztna wildcards`, `ztna connectors`, `ztna connector-images`, `ztna discovered-applications` | The same; `filter-values` for `filters` | `scm sase` |
| `ztna connector-groups` | The same; `filter-values` for `filters`; `list-<name>` for `connectors`, `applications`, `subnets`, `wildcards` | `scm sase` |
| `ztna connectors quiesce` | `ztna connectors`; `show-state` for `get`; `quiesce` or `activate` for `set` | `scm sase` |
| `ztna connectors scheduled-upgrade` | `ztna connectors`; `schedule-upgrade` for `create`, `update`; `show-upgrade` for `get`, `status`; `cancel-upgrade` for `delete` | `scm sase` |
| `ztna connector-groups scheduled-upgrade` | `ztna connector-groups`; `schedule-upgrade` for `create`, `update`; `show-upgrade` for `get`, `status`; `cancel-upgrade` for `delete` | `scm sase` |
| `ztna connectors pcaps` | `ztna packet-captures`; `start` for `create` | `scm sase` |
| `ztna connectors tech-support` | `ztna tech-support-files`; `start` for `create` | `scm sase` |
| `ztna tenant` | `ztna`; `license get` for `license`; `onboarding get` for `status`; `onboarding start` for `start-onboarding`; `onboarding start-offboarding` for `start-offboarding` | `scm sase` |
| `insights alerts` | The same; `show-stats` for `stats`; `trend` for `timeline` | `scm sase` |
| `insights alerts query` | `insights query` | `scm sase` |
| `adem` | The same; `<name> get` for each report, such as `agent-score` | `scm sase` |
| `incidents` | The same; `list` for `search` | `scm` |

These flags changed for all of `airs strata`:

| Old flag | Of | Now |
|---|---|---|
| `--position` | Every command that had it | `--rulebase`, which is always required. It was `pre` if left out |
| `--file` | `backup` | `--to-file` |
| `--format` | `backup` | `--output json`, or nothing for YAML |
| `--file` | `update` | `--file` of `replace` or `import`, where the resource has them |
| `--host-id` | `list`, `create` | `--name` |
| `--on-conflict` | `load` | [`--if-exists`](shared-configuration.md#leave-out-what-is-there-or-stop-at-it), with `fail` for `error`, which was the default. Without the flag, an item that is there and differs is changed. |
| `--exact-match`, `--exclude-folder`, `--exclude-snippet`, `--exclude-device` | `list` | None: they had no effect |
| `--destination`, `--destination-rule`, `--where`, `--anchor` | `move` | `--top`, `--bottom`, `--before` or `--after` |
| `--set`, `--set-string` | `create`, `update` | None: use the flag of the field, or a file |
| `--clear` | `create` | None: leave the field out |
| `--clear-spn-names` | `update` | None: put an empty `spn_name_list` in the file of `replace`. Without the list, the nodes stay |
| `--clear`, `--clear-…` | `update` | None: leave the field out of the file of `replace`, where the resource has it |
| `--add-snippet`, `--remove-snippet` | `update` | None: for a folder, use [`setup snippets associate` or `disassociate`](shared-configuration.md#attach-a-snippet-to-a-folder). A file has the whole list |
| `--add-…`, `--remove-…` | `update` | None: the flag of the field, or a file, has the whole list. `--add-member` and `--remove-member` of address, application and service groups are still there, but take one name each time, without a comma, and are an error for an address group with a filter: `--member` makes it one with members |
| `--timeout` | `wait`, `commit`, `job-status`, `route-table`, `fib-table`, `dns-proxy`, `interfaces`, `rules`, `bgp-policy-export`, `logging-service-status` | `--wait-timeout`, 600 seconds unless given |
| `--poll-interval` | `wait`, `commit`, `job-status`, `route-table`, `fib-table`, `dns-proxy`, `interfaces`, `rules`, `bgp-policy-export`, `logging-service-status` | None: the pauses grow from 1 to 30 seconds |
| `--wait` | `commit`, `route-table`, `fib-table`, `dns-proxy`, `interfaces`, `rules`, `bgp-policy-export`, `logging-service-status` | None: it now waits, unless `--no-wait` is given |
| `--wait` | `job-status` | `jobs wait`, a command of its own |
| `--config-version`, `--local-version` | `download` | The first argument, which is the ID of the version and not its local version |
| `--output-file` | `download` | `--to-file` |
| `--force` | `download` | None: no file is ever overwritten |

`--folder`, `--snippet` and `--device` of `load` took the place of what the file said. With `import`, that needs [`--retarget`](shared-configuration.md#import-into-another-folder) beside them.

What to do about a conflict is no longer a question for `load` of `deployment shared-infrastructure-settings` and `mobile-agent locations`: these settings are always there, so `import` always changes them and has no flag for it. Look first with a dry run.

The error for a command that had `--position` names `--rulebase` also if you did not type the flag.

This table is not about `ztna connectors scheduled-upgrade` and `ztna connector-groups scheduled-upgrade` (their flags are below, at `ztna`), `insights alerts query` (at `insights`) and `load` of `mobile-agent infrastructure-settings`, because their new forms work in another way. The flags of single resources are below too.

For [`setup devices`](shared-configuration.md#devices), `update` has only `--display-name` and `--description`. `--folder`, `--label`, `--snippet`, `--hostname` and `--device-only` are gone: another folder moves the firewall, and the service does not take the last two. Nobody has tried `--display-name` with a real firewall yet.

For `setup folders`, these are gone too: `--type`, `--model`, `--serial-number` and `--device-only`, which describe a firewall, and `--snippet`, whose list only the file of `replace` or `import` can have. scm changes no entry that is a firewall, and `export` leaves it out.

For `objects services`, `--protocol tcp --port 443` is now `--tcp-port 443`, and `--udp-port` is the same for UDP. `--timeout`, `--halfclose-timeout` and `--timewait-timeout` are now only in a file, in `override` of [`protocol.tcp` or `protocol.udp`](shared-configuration.md#services). `objects schedules` has no flags for times any more: `--non-recurring`, `--daily` and those for the days, such as `--monday`, are now [fields of a file](shared-configuration.md#schedules), so `create` takes only a file. `--description` and `--tag` of `objects regions` are now only in a file too, because the vendor's documents do not have them.

For `objects applications`, the flags keep their names, but for two that are gone: `--tag`, which the service refuses, and `--no-certifications`, which it ignores. Give `--port` once for each protocol, such as `--port tcp/80,443 --port udp/53`: a comma divides only the ports of one. In a file, the ports and the switches [have other names than in an old backup](shared-configuration.md#names-in-a-file). For `objects application-filters`, `--sub-category` is now `--subcategory`, and `sub_category` and `tag` of an old backup are now `subcategory` and `tagging.tag`. `--risk` is a list in a file, the other flags keep their names, and one for a list is given once for each value. Both lost `--device`, which the SDK refuses.

For `identity auth-profiles`, `--allow-list`, `--user-domain`, `--failed-attempts` and `--lockout-time` are still flags of `update`. All others, such as `--method`, `--server-profile` and `--single-sign-on`, are now [fields of a file](shared-configuration.md#authentication-profiles), and `create` takes only a file. `--server` of `identity kerberos-profiles` is a field of a file too, so its `create` takes only a file. The flags of `identity saml-profiles` keep their names. In `identity ldap-profiles`, `radius-profiles` and `tacacs-profiles`, `--server`, and `--protocol` and `--protocol-spec` of RADIUS, are fields of a file too, so `create` takes only a file, and `--timeout` is now `--server-timeout`. `--bind-password` and `--bind-password-prompt` are gone: use `--bind-password-stdin` or `--bind-password-file`. `--server-secret` of `radius-profiles` and `tacacs-profiles`, also with `-stdin`, `-file` or `-prompt`, set one secret for all servers and is gone. Now [each server has its own in the file](shared-configuration.md#ldap-radius-and-tacacs).

For [`security rules`](security-rules.md), give each flag for a list, such as `--from`, once for each value: a comma no longer divides them, and `--source-user` takes one as a part of the name. `move` no longer has a default for the rulebase, and [its flags](security-rules.md#move-a-rule) say the place in one word. The same holds for [`security decryption-rules`, `security app-override-rules` and `security auth-rules`](security-rules.md#other-kinds-of-rules). `--type` and `--ssl-inbound-certificate` of `decryption-rules` are now the field `type` of a file. `--timeout` of `auth-rules` is now `--auth-timeout`.

For [`network qos-rules`, `nat-rules` and `pbf-rules`](security-rules.md#qos-nat-and-pbf-rules), give each flag for a list, such as `--source`, once for each value too. `--action-class` of `qos-rules` is now `--class`, and `--action` and `--dscp-tos` are fields of a file. `create` had no flag for the rulebase and always used `pre`: now `--rulebase pre` is needed, and `post` is an error. The flags for a translation of `nat-rules` are fields of a file: `--source-translation`, `--source-translation-type`, `--source-translated-address`, `--source-interface`, `--source-interface-ip`, `--bi-directional`, `--destination-translation`, `--destination-translated-address`, `--destination-translated-port` and `--dns-rewrite-direction`. So are these of `pbf-rules`: `--from-zone`, `--from-interface`, `--action`, `--egress-interface`, `--nexthop-ip`, `--nexthop-fqdn`, `--monitor`, `--symmetric-return` and `--symmetric-return-nexthop`. `--destination-application` is gone, because the vendor's documents do not have it. The other flags keep their names.

For the rest of [`security`](security.md), these flags are now fields of a file: `--rule` of `file-blocking`, `--credential-enforcement` of `url-access`, `--dns-security-category`, `--list`, `--whitelist` and `--botnet-domains` of `dns-security`, `--rule`, `--threat-exception` and `--mica-engine` of `anti-spyware`, `--rule` and `--threat-exception` of `vulnerability-protection`, `--rule`, `--mlav-exception` and `--threat-exception` of `wildfire-antivirus`, and `--ssl-forward-proxy`, `--ssl-inbound-proxy`, `--ssl-no-proxy` and `--ssl-protocol-settings` of `decryption-profiles`. The page about security profiles has a file for each. The others keep their names, but for `vulnerability-protection` and `wildfire-antivirus`, `create` takes only a file. `--type` of `url-categories` takes only `"URL List"` and `"Category Match"`, and no longer `url-list` or `category-match`. Give `--entry`, `--inline-exception-edl-url`, `--inline-exception-ip-address`, and the flags for categories such as `--block`, once for each value: a comma no longer divides them.

For `network ike-crypto-profiles` and `network ipsec-crypto-profiles`, the flags keep their names, but give `--hash`, `--encryption`, `--dh-group`, `--esp-encryption` and `--esp-authentication` once for each algorithm or group: a comma is an error. `--ah-authentication` is now only in a file, as `ah`. For `network ipsec-tunnels`, `--ike-gateway`, `--proxy-id` and `--proxy-id-v6` are fields of [a file](network.md#ipsec-tunnels) too, so `create` takes only a file. The other flags are still there for `update`. `--aggregate-bandwidth` and `--class-bandwidth-type` of `network qos-profiles` are now [fields of a file](network.md#qos-profiles).

For `network ike-gateways`, these flags are now fields of [a file](network.md#ike-gateways): `--certificate-auth`, `--peer-dynamic`, `--ikev1-dpd` and `--ikev2-dpd`. For `network ospf-auth-profiles`, so are `--md5`, `--md5-key`, `--md5-key-stdin`, `--md5-key-file` and `--md5-key-prompt`. The other flags keep their names, but no secret is typed on the command line or asked for: `--pre-shared-key` of `network ike-gateways`, `--secret` of `network bgp-auth-profiles` and `--password` of `network ospf-auth-profiles`, each also with `-prompt`, are gone. Use the same name with `-stdin` or `-file`. An old `backup` of these three has whatever the service sent for the keys, without hiding any, so keep such a file as you would a key.

For [`network zones`](network.md#zones-and-interfaces), give `--layer3`, `--layer2`, `--virtual-wire`, `--tap`, `--external` and each `--user-acl-…` and `--device-acl-…` once for each name: a comma is an error. `--tunnel` is now `network.tunnel` in a file, and `--dos-profile` and `--dos-log-setting` are fields of a file too, because the vendor's documents do not have them. For `layer2-subinterfaces`, `layer3-subinterfaces`, `loopback-interfaces`, `tunnel-interfaces` and `vlan-interfaces`, `--ip`, `--arp`, `--dhcp-client`, `--ddns-config` and `--ipv6-address` are fields of a file, and so are `--flood`, `--scan`, `--scan-white-list`, `--l2-sec-group-tag-protection`, `--non-ip-protocol` and `--ipv6` of `network zone-protection-profiles`. The other flags keep their names. Zone protection profiles and interfaces are only in `scm firewalls`.

For [`network dns-proxies`](network.md#interface-management-profiles-and-dns-proxies), `--domain-server` and `--static-entry` are now fields of a file, and `--default-primary` is always needed. `--default-inheritance` now takes only the name of the interface, `ethernet1/1` and not `source=ethernet1/1` or JSON, which are an error. For `network interface-management-profiles`, `--permitted-ip` is now a field of a file. The other flags of both keep their names. An old `backup` of either has names with hyphens, such as `permitted-ip`, which are an error: write them with underscores, and each permitted address as an object with a `name`.

For the [routing of firewalls](network.md#routing-of-firewalls):

- `bgp-filtering-profiles` keeps its flags for IPv4 unicast: `--inbound-route-map`, `--outbound-route-map`, `--inbound-prefix-list`, `--outbound-prefix-list`, `--inbound-filter-list`, `--outbound-filter-list` and `--unsuppress-map`. `--ipv4-unicast`, `--ipv4-multicast` and `--multicast-inherit` are now fields of a file.
- `bgp-address-family-profiles` and `bgp-redistribution-profiles` have no flags for their fields any more, such as `--next-hop` or `--connected`: they come from a file.
- `--description` of `route-access-lists` and `route-prefix-lists` is still there for `update`. For a prefix list, `create` takes only a file, because a list needs an entry. `--entry` is now a field of a file, which has the whole list. An old `backup` of `route-prefix-lists` has the entries in `ipv4.ipv4_entry`: they are now in `type.ipv4.ipv4_entry`.
- `--entry` of `bgp-route-maps` is now a field of a file, `route_map`. `bgp-route-map-redistributions` lost `--bgp-to-ospf`, `--bgp-to-rib`, `--ospf-to-bgp`, `--ospf-to-rib`, `--connected-static-to-bgp`, `--connected-static-to-ospf` and `--connected-static-to-rib`, so `create` takes only a file, which has an object for the source with one for the target in it.
- `logical-routers` keeps `--routing-stack`. `--vrf`, `--default-vrf-interface`, `--static-route`, `--bgp`, `--ospf` and `--ecmp` are now fields of a file, in `vrf`.
- An old `backup` of these three can have fields that the service ignores, which are an error now: look first with `--dry-run`. One of a logical router has whatever the service sent for the keys, without hiding any.

For [`network ethernet-interfaces`, `aggregate-interfaces` and `dhcp-interfaces`](network.md#ethernet-and-aggregate-interfaces):

- `--mode` is gone. The object says it: `layer2`, `layer3` or `tap` in a file, or a flag that belongs to one layer, such as `--vlan-tag` or `--mtu`.
- `--ip`, `--arp`, `--dhcp-client`, `--ddns-config`, `--ipv6`, `--poe`, `--adjust-tcp-mss`, `--lacp`, `--reserved` and `--server-option` are fields of a file. So are `--slot`, `--untagged-sub-interface`, `--bonjour-enable` and `--ndp-proxy-enabled`, because the vendor's documents do not have them.
- `--pppoe-password` and `--pppoe-password-prompt` are gone: use `--pppoe-password-stdin` or `--pppoe-password-file`. `--pppoe-username` is new, and the rest of `--pppoe` is a field of a file. An old `backup` has whatever the service sent for the password, without hiding it.
- Give `--ip-pool` and `--relay-server` once for each: a comma is an error.
- The other flags keep their names.

`objects external-dynamic-lists`, or `edl`, and `objects http-profiles` but for `--tag-registration` have no flags for their fields any more. All but the `--description` of an HTTP profile come from [a file](shared-configuration.md#external-dynamic-lists-and-http-profiles). That is also where the secrets go that `--auth-password` and `--server-password` took on the command line. `--server-password` set one password for every server; the file has one for each. The other old names, such as `http-server-profiles` and `edls`, are gone.

`--description` of `objects http-profiles` and `objects regions` and `--tag` of `objects regions` have no place in a file either: the service drops the description without an error and refuses the tag. Take both out of an old file.

`objects syslog-profiles` and all but `--description` of `objects log-forwarding-profiles` have no flags for their fields any more either, such as `--server`, `--format-traffic` or `--match-list`: they come from [a file](shared-configuration.md#syslog-and-log-forwarding-profiles), which has the whole list.

The criteria of `objects hip-objects` are now fields of [a file](shared-configuration.md#hip-objects), so `create` takes only a file, and `--host-info`, `--network-info`, `--patch-management`, `--disk-encryption`, `--mobile-device`, `--certificate` and `--custom-checks` are gone. `update` has `--name` and `--description`. `objects hip-profiles` keeps `--match` and `--description`.

For `objects quarantined-devices`, `--host-id` is now `--name`, and `--serial-number` keeps its name. `delete` takes no device whose host ID has [several entries](shared-configuration.md#quarantined-devices).

The flags of `setup snippets` and `setup variables` keep their names. `disassociate` now asks first, so a script needs `--force`. scm changes only [your own snippets](shared-configuration.md#folders-snippets-and-labels), and `export` leaves out the others. `--type` of a variable takes only the types that `--help` lists; a file can have another one.

For [`insights`](insights.md), a region is always needed: `--region`, or [`region` of the registered tenant](tenants.md#the-region). It was `americas` if left out. For `insights alerts list`, `--start-time` and `--end-time` are now `--start` and `--end`, `--max-results` is `--limit`, and `--folder` is `--in-folder`. Without a window it now shows the last 30 days. Repeat `--severity` and `--status` instead of commas. For `show-stats` and `trend`, `--time-range` is now `--days`, and `--exclude-notifications false` is `--with-notifications`. For `trend`, `--status` is now `--state`, and `--all-statuses` is `--state all`. `insights query` takes a file: `--property`, `--filter`, `--count` and `--histogram` are its fields `properties`, `filter`, `count` and `histogram`, and `--set`, `--set-string` and `--clear` are gone.

For [`incidents`](incidents.md), a region is always needed too, from `--region` or the registered tenant. `--severity`, `--status` and `--product` keep their names, but repeat them instead of commas. `--order-by` is now `--sort-by`, with `--descending`. `--page-size` is `--limit`, and `--page-number` is gone: `--all` reads every page. `--filter-rule` and `--file`, for filters of your own, are gone too.

For [`adem`](insights.md#digital-experience):

- Each report is now `<name> get`, and has only the flags that the vendor documents for it, with a choice of the values. `--endpoint-type`, `--response-type` and, for `agent-properties`, `--filter` are required where the vendor requires them.
- `--timerange last_7_days` is now `--days 7`. A window in hours needs `--start` and `--end`, which take a time such as `2026-03-01T00:00:00Z` and no longer seconds. Without a window it now shows the last day.
- `--group` is now `--group-by`. Repeat it, and `--include`, for more than one.
- `--pagination` is now `--page`, `--page-limit`, `--sort-by` and `--descending`.
- Where the vendor does not document one of these for a report, it is gone there: `--endpoint-type`, `--response-type`, `--include`, `--group`, `--pagination`, `--result-filter`, `--distribution-by` and `--distribution-score`. The help of each report has the ones that are left.
- `--truncate-timerange` needs a value, `true` or `false`.
- `--sub-tenant`, `--result-filter`, `--distribution-by` and `--distribution-score` keep their names where they are left. The last two need `--response-type distribution` or `grouped-distribution`.
- `--tenant-id` is gone: the [registered tenant](tenants.md) says it, and `--tenant` chooses another one. `--request-id` is gone too.

For `deployment`:

- `bandwidth-allocations delete --name <region> --spn-name <node>` is now `delete <region>`, which names [all nodes that the allocation has](prisma-access.md#bandwidth). `--name` of `get` and `update` is their argument too. Give `--spn-name` once for each node, without a comma.
- Give `--domain-name` of `internal-dns-servers` and `--outbound-route` of `bgp-routing` once for each entry too. A comma in one is an error.
- `--routing-preference` of `bgp-routing` is now [a field of a file](prisma-access.md#bgp-routing). `reset` shows with `--dry-run` what it would do.
- `--region` of `remote-networks` and `service-connections` is now `--location-region`, and `--subnets a,b` is `--subnet a --subnet b`. `remote-networks` takes only `--folder`, and no `--snippet` or `--device`.
- `--bgp` and `--bgp-peer` of `remote-networks` and `service-connections`, and `--ecmp-tunnel` of `remote-networks`, are now [fields of a file](prisma-access.md#bgp-and-its-secrets). `--bgp-secret`, `--bgp-peer-secret` and the two with `-prompt` are gone: `update` has `--bgp-secret-stdin`, `--bgp-secret-file`, `--bgp-peer-secret-stdin` and `--bgp-peer-secret-file`, and for `create` the secrets are in the file. The other flags keep their names, but `--add-…`, `--remove-…`, `--clear-…` and `--set` are gone, as the table above says.
- `--connector-block`, `--application-block` and `--egress-ip-notification-url` of `shared-infrastructure-settings` are gone, because nobody knows [in which form the service takes them](prisma-access.md#shared-infrastructure-settings). Use the web interface.
- `--region`, `--aggregate-region` and `--continent` of `locations list` are now `--search <text>`, which looks at all columns. `get` takes the exact name or ID: capitals count.

For `mobile-agent`, the longer names such as `forwarding-profile-destinations` are gone, as everywhere. These flags changed:

- `forwarding-profiles`: `--type`, `--type-config`, `--pac-upload`, `--forwarding-rule` and `--block-rule` are now [fields of a file](mobile-agent.md#forwarding-profiles), below `type`.
- `forwarding-destinations`: `--fqdn` and `--ip-address` are now the fields `fqdn` and `ip_addresses`.
- `forwarding-user-locations`: `--internal-host-detection` and `--ip-address` are now [fields of a file](mobile-agent.md#what-the-rules-name), so `create` takes only a file.
- `forwarding-proxies`: `--proxy-1`, `--proxy-2`, `--connectivity-preference` and `--prisma-access-location` are now the fields `proxy_1`, `proxy_2`, `connectivity_preference` and `prisma_access_locations`.
- `tunnel-profiles`: `--authentication-override`, `--include-domain`, `--exclude-domain` and `--split-tunneling` are now [fields of a file](mobile-agent.md#tunnel-profiles). `--name` of `get`, `update` and `delete` is their argument, and no change can give a profile another name.
- Give `--application` of `forwarding-source-apps`, and `--os`, `--source-user`, `--source-ip`, `--source-region`, `--access-route`, `--exclude-access-route`, `--include-application` and `--exclude-application` of `tunnel-profiles` once for each value. A comma in one is an error. A file can have a value with a comma, such as the full name of an LDAP group.
- `agent-versions get` takes the exact version: capitals count.
- `agent-profiles`: `--passcode` and `--uninstall-password` are gone, and so are the two with `-prompt`. The ones with `-stdin` and `-file` are still there, and [a change that names neither keeps both](mobile-agent.md#agent-profiles). `--certificate` takes the name of the certificate profile and `--client-certificate` that of a local certificate. `--agent-ui`, `--authentication-override`, `--custom-checks`, `--gateways`, `--gp-app-config`, `--hip-collection`, `--internal-host-detection`, `--internal-host-detection-v6` and `--machine-account-exists-with-serialno` are fields of a file. Give `--os`, `--source-user` and `--third-party-vpn-client` once for each value.
- `auth-settings`: `move --destination before --destination-rule <name>` is now [`move --before <name>`](mobile-agent.md#authentication-settings), and the same for the other places. `create` always needs `--os` and `--user-credential-or-client-cert-required`.
- `global-settings`: `--manual-gateway-region` is now the field `manual_gateway` of a file.
- `infrastructure-settings`: `--ip-pool`, `--static-ip-pool`, `--dns-server`, `--enable-wins` and `--wins-server` are now [fields of a file](mobile-agent.md#settings-for-all-mobile-users), so `create` takes only a file. `list --name <name>` is now `get <name>`. For `backup` and `load`, use `get <name> --output json`, and `create` or `replace` with `--file`. `--on-conflict` of `load` is gone: `create` and `replace` say which of the two is meant.
- `locations`: `update` with `--region`, `--add-region`, `--remove-region`, `--add-location`, `--remove-location` or `--clear-regions` is now [`export`, a change of the file, and `replace`](mobile-agent.md#locations-of-mobile-users).
- All other flags keep their names.

For [`ztna`](ztna.md):

- `airs strata ztna` also took `--region` before the command. It now goes after the whole command. Every command but `connector-images list` needs a region: `--region`, or [`region` of the registered tenant](tenants.md#the-region).
- `<oid>` is now the name or the ID.
- `--filters '{"field":"pa_region","filter":"us-east-1"}'` is now `--filter pa_region=us-east-1`, only once. A filter with `search` has no new form: use `--search`, which scm applies to the columns of the table. `--sort` is gone.
- `list-connectors`, `list-applications`, `list-subnets` and `list-wildcards` of `connector-groups` keep `--search`, which scm applies in the same way.
- `connector-groups`: `--autoscale`, `--preserve-user-id` and `--ngfw` take `true` or `false`, and only `create` has them. `--name` is gone from `update` too, because the vendor lets nobody change these. `--description` and `--pba-project-name` keep their names. `replace`, `export` and `import` are new.
- `applications`: `--spec` is gone. For `create`, put several FQDNs into `spec` of a file. In the place of `update --spec`, use `replace` or `import` with a file, which can change the ports and probes but not the FQDNs, because the vendor lets nobody change them. `create` still has `--fqdn`, `--tcp-port`, `--udp-port`, `--probe-type` and `--probe-port` for one. `--group` takes names too and can be repeated. `--name`, `--description`, `--app-enabled`, `--icmp-allowed` and `--use-dc-ip` stay. `replace`, `export` and `import` are new.
- `wildcards`: `--group` takes names too and can be repeated. `--name`, `--description`, `--app-enabled`, `--icmp-allowed`, `--use-dc-ip` and `--enable-policy` stay. `--fqdn` is only in `create`, because the vendor lets nobody change it. `--tcp-port`, `--udp-port`, `--probe-type` and `--probe-port` are new, and so are `replace`, `export` and `import`.
- `subnets` has no `create` and no `update` yet, and so none of their flags, such as `--ip-subnet`. `list --all --output json` has the data.
- `connectors`: `--group` is now `--connector-group`, which takes a name or an ID, and only `create` has it. `--name` is gone from `update`. `replace`, `export` and `import` are new.
- `connectors quiesce set --mode QUIESCE` is now [`connectors quiesce`](ztna.md#quiesce-a-connector), which asks first, and `--mode ACTIVE` is `connectors activate`.
- `connectors scheduled-upgrade` and `connector-groups scheduled-upgrade`: `--image-id` is now `--image`, `--scheduled-download` is `--download-at`, `--scheduled-upgrade` is `--upgrade-at` and `--rolling-upgrade` is `--rolling`, without a value. `--drain-timeout` keeps its name and needs `--rolling`. `--file`, `--set`, `--set-string` and `--clear` are gone. `update` changed a plan, and [`schedule-upgrade`](ztna.md#upgrade-a-connector-or-a-connector-group) replaces it as a whole.
- `connector-images list` has no `--region`, because no request for it has one.
- `filters` is now `filter-values`, whose `--field` and `--search` keep their names.
- `connectors pcaps` and `connectors tech-support`: the connector now follows `--connector`, and `--output-file` is now `--to-file`, which takes only a new file. `--interface`, `--host` and `--protocol` keep their names. `--port` is gone, because the SDK and the vendor's document [describe it in different ways](ztna.md#packet-captures-and-tech-support-files).
- `tenant start-offboarding` is now `onboarding start-offboarding`, which [asks first](ztna.md#onboarding) unless `--force` is given.

### Workspaces

[`scm airs workspaces`](workspaces.md) uses the Workspace Service only, so `--plane` is gone. So are the flags for the settings that the AI Gateway keeps for a workspace. `get` takes a name or a UUID, but no slug. [`scm airs gateway workspaces`](workspaces.md#as-the-ai-gateway-has-them) shows the slug and those settings. It reads the data plane, and the admin plane with `--all-in-tenant`.

| prisma-airs-cli | scm |
|---|---|
| `list --exact-name <name>` | `list --name <name>` |
| `list --name <text>`, which finds a part of a name | `list --search <text>`, which also looks at the other columns of the table |
| `list --limit <n>`, the size of a page | `list --limit <n>`, the number of workspaces in all |
| `list --all` | [`scm airs gateway workspaces list --all --all-in-tenant`](#workspaces-of-the-ai-gateway). `scm airs workspaces list --all` now means every workspace that this service has, without a limit |
| `list --status` | `scm airs gateway workspaces list --status active` or `archived` |
| `create`, which also made the scope and bound the workspace to it | `create --scope-name <scope>`, which does neither. [`scm workflows workspace-bootstrap`](workspaces.md#set-one-up-in-one-go) does all of it |
| `create --existing-scope` | None: the scope always has to exist. `scm iam scopes bind` then binds the workspace to it |
| `create --icon`, `--users`, `--defaults`, `--metadata`, `--usage-limits`, `--rate-limits` | None |
| `update --clear-description` | `replace` with a file that has no description |
| `update --icon`, `--defaults`, `--metadata`, `--usage-limits`, `--rate-limits` | None |
| `update --force` | None: `update` does not ask |

### Scopes and access policies

| prisma-airs-cli | [scm](iam.md) |
|---|---|
| `scopes bind` and `unbind` with `--workspace <workspace>` | `scopes bind` and `unbind` with `--workspace-id <UUID>` |
| `access-policies list --scope <scope>` | `access-policies list --search <scope>`, which looks for a part of any column of the table |
| `access-policies create --scope <scope>` | `access-policies create --resource prn:<TSG ID>::::<scope>`, or `scopes assign <scope>` |
| `access-policies create --tenant-root` | `access-policies create --resource prn:<TSG ID>::::` |

### Deploy a folder of files

[`scm workflows deploy`](deploy.md) runs `import` for each file of a folder. It does not take a folder of prisma-airs-cli: its files have other names, a key around the list, and maybe items that a folder only inherits. Export again with `scm`, into files such as `objects/addresses.yaml`.

| prisma-airs-cli | scm |
|---|---|
| `--dir <folder>` | The same, with [other names of files](deploy.md#the-folder) |
| `--file <resource>=<path>` | None: put the file into the folder. For a single file, use `import --file` of its resource |
| `--folder`, `--snippet`, `--device` | The same, but only for items that name none. With `--retarget`, for all |
| `--position pre` or `post` | None: the name of the file says it, such as `security/rules.pre.yaml` or `security/rules.post.yaml` |
| `--on-conflict` | [`--if-exists`](deploy.md#leave-out-what-is-there-or-stop-at-it), with `fail` for `error`, which was the default. Without the flag, what is there and differs is updated |
| `--commit` | The same, and it now needs `--commit-folder` and `--description` |
| `--commit-folder <a>,<b>` | `--commit-folder <a> --commit-folder <b>` |
| `--description <text>` | The same, and needed with `--commit` |
| `--admin <a>,<b>` | `--admin <a> --admin <b>` |
| `--wait` | None: it waits, unless `--no-wait` is there |
| `--timeout <seconds>` | `--wait-timeout <seconds>`, 600 if left out |
| `--poll-interval` | None: `scm` chooses how often it looks |
| `--dry-run` | The same, but it now also reads what the tenant has |

### Set up a workspace

[`scm workflows workspace-bootstrap`](workspaces.md#set-one-up-in-one-go) shows the result of each step, and prints the commands that finish the rest.

| prisma-airs-cli | scm |
|---|---|
| `--name <name>` | `--workspace-name <name>` |
| `--self-role <role>` | `--assign-self <role>` |
| `--no-assign-self` | None: nobody gets a role unless you give `--assign` or `--assign-self` |
| `--workspace <id>` | None: finish a workspace that is there with `scm iam scopes bind` and `scm iam scopes assign` |
| `--skip-bind` | None: a new workspace is always bound. For roles alone, use `scm iam scopes assign` |

### Onboard an AI provider

[`scm workflows gateway-provider-onboard`](gateway.md#onboard-an-ai-provider-in-one-go) keeps the global access of an existing integration unless you give `--global-access`. The name `gateway-model-onboard` is gone.

| prisma-airs-cli | scm |
|---|---|
| `--name <name>` | `--integration-name <name>` |
| `--workspace <workspace>` | `--bind-workspace <workspace>` |
| `--ai-provider-id <id>` | `--ai-provider <ai-provider>`, which takes a name, an ID or a slug |

### Workspaces of the AI Gateway

`scm airs gateway workspaces list` accepts `--all` too, but it no longer adds the archived workspaces or those that the service account may not use.

| prisma-airs-cli | scm |
|---|---|
| `list --all` | `list --all --all-in-tenant`, and the same again with `--status archived` for the archived ones |
| `list` without `--all` | `list --all`. Without `--all`, `list` stops after 100 workspaces and says so |
| `--plane admin` | `--all-in-tenant` |
| `--plane data` | None: it is the default |

### Files for the AI Gateway

In prisma-airs-cli, `--file` could be combined with flags for single fields, which took precedence. `scm airs gateway` refuses the two together: give `--file` without those flags, and put what they say into the file. Flags for what a file cannot say, such as `--workspace` and `--secret-output`, still go with it.

### Egress allowlist of the AI Gateway

[`scm airs gateway egress-allowlist`](gateway.md#egress-allowlist) also has `replace`, `export` and `import`.

| prisma-airs-cli | scm |
|---|---|
| `create --domain <domain>`, `update --domain <domain>` | `create --name <domain>`, `update --name <domain>` |
| `update --clear-description` | `update --description ""` |
| `list --current-page`, `--page-size` | `list --limit <n>`, or `list --all` |
| `update --file <path>` | `import --file <path>`, or `replace --file <path>` with a whole entry |
| `--set`, `--set-string` | `create --file <path>`, `import --file <path>`, or a flag for each field |

### AI Gateway telemetry

`cost`, `requests`, `latency`, `tokens` and the groups still take filters, but most flags have a new name. A flag that took a list with commas now takes one value: repeat it for more. `--trace-id` and the flags for the window are the same.

| prisma-airs-cli | [scm](gateway-telemetry.md) |
|---|---|
| `--ai-org-models <pair>,<pair>` | `--model <pair>`, once for each. A pair is still the provider and the model with two underscores between them |
| `--api-key-ids <id>,<id>` | `--api-key-id <id>`, once for each |
| `--status-codes <code>,<code>` | `--status-code <code>`, once for each |
| `--metadata <json>`, an object | `--metadata <key>=<value>`, once for each key |
| `--cost-min <cents>`, `--cost-max <cents>` | `--min-cost <cents>`, `--max-cost <cents>` |
| `--total-units-min <n>`, `--total-units-max <n>` | `--min-tokens <n>`, `--max-tokens <n>` |
| `cost`, which showed dollars unless `--output` was `json` or `table` | `cost get`, which shows **cents** with every `--output`: divide by 100 for dollars |
| `cost --output json`, with fields such as `totalCents` and `totalUsd` | `cost get --output json`, the answer of the service: `total` and `avg` under `data`, in cents |
| `group-by ai_service`, `api_key`, `status_code`, `users` | `groups list --by ai-service`, `api-key`, `status-code`, `user`. `model` and `provider` are the same |
| `group-by --columns <name>,<name>` | `groups list --column <name>`, once for each, with `-` in the place of `_` |
| `logs list --page-size <n>`, `--current-page <n>` | `logs list --limit <n>`, the number of records in all, or `logs list --all` |
| `group-by` and `logs list` with `--output json`, the whole answer | An array with only the groups or the records. Totals and an exceeded quota are messages on standard error |
| `group-by users` and `logs list`, which showed the user | Hidden without `--show-user`. Metadata values, request addresses and feedback of a record are always hidden |

### Audit logs of the AI Gateway

| prisma-airs-cli | [scm](gateway.md#audit-logs) |
|---|---|
| `list --days <n>`, or no window for the last 7 days | `list --start <time> --end <time>`. Both are required, and each needs its offset from UTC |
| `list --reveal-sensitive` | None: `scm` never shows the bodies, headers and query parameters of requests |

### Integrations of the AI Gateway

[`scm airs gateway integrations`](gateway.md#integrations) also has `export`, `import` and `delete-models`.

| prisma-airs-cli | scm |
|---|---|
| `create --ai-provider-id <id>` | `create --ai-provider <name, slug or ID>` |
| `create --key <key>`, `update --key <key>` | `--key-file <path>` or `--key-stdin`: a key on the command line can be read by others |
| `--base-url`, `--configurations`, `--header`, `--secret-mappings`, `--tag` of `create` and `update`, and `update --clear-tags` | [`--file`](gateway.md#integrations) with these fields: `configurations.custom_host`, `configurations`, `configurations.custom_headers`, `secret_mappings` and `tags`. For `--clear-tags`, the file has `tags: null`; `tags: {}` changes nothing |
| `create`, which can also make a default provider | `create --create-default-provider true`. Without it, `scm` asks the service not to |
| `list --workspace <id>` | `list --in-workspace <name, slug or ID>` |
| `list --current-page`, `--page-size` | `list --limit <n>`, or `list --all` |
| `workspaces set`, which removes every workspace that is not named | `set-workspaces`, which **keeps** them. To remove them, add `--remove-others` |
| `workspaces set --preserve-existing` | None: that is so without a flag |
| `workspaces set --workspace-binding` | `set-workspaces --enable <workspace>` or `--disable <workspace>`, or `--file` for limits |
| `workspaces set` without `--global-access` | `set-workspaces` leaves global access as it is |
| `models set --model` | `set-models --file` |
| `--organisation-id` | None: it is the tenant of the login |
| `--set`, `--set-string` | `--file` |
| `update --force` | None: `update` does not ask |

### MCP integrations of the AI Gateway

[`scm airs gateway mcp-integrations`](gateway.md#mcp-integrations) also has `export` and `import`.

| prisma-airs-cli | scm |
|---|---|
| `--configurations`, `--secret-mappings`, `--tag`, `--set`, `--set-string` of `create` and `update`, and `update --clear-tags` | [`--file`](gateway.md#mcp-integrations) with the fields `configurations`, `secret_mappings` and `tags`. For `--clear-tags`, the file has `tags: null` |
| `list --workspace <id>` | `list --in-workspace <name, slug or ID>` |
| `list --current-page`, `--page-size` | `list --limit <n>`, or `list --all` |
| `capabilities set --capability`, `--set`, `--set-string` | [`set-capabilities --file`](gateway.md#choose-what-the-gateway-lets-through) |
| `workspaces set`, which removes every workspace that is not named | `set-workspaces`, which **keeps** them. To remove them, add `--remove-others` |
| `workspaces set --preserve-existing` | None: that is so without a flag |
| `workspaces set --workspace-binding` | `set-workspaces --enable <workspace>` or `--disable <workspace>`, or `--file` |
| `workspaces set --set`, `--set-string` | `set-workspaces --file` |
| `--organisation-id` | None: it is the tenant of the login |
| `update --force` | None: `update` does not ask |

### Providers of the AI Gateway

[`scm airs gateway providers`](gateway.md#providers) also has `export` and `import`.

| prisma-airs-cli | scm |
|---|---|
| `create --integration-id <id>` | `create --integration <name, slug or ID>` |
| `create --ai-provider-id <id>` | None: `scm` takes it from the integration |
| `--rate-limit <json>`, `--usage-limit <json>`, `--set`, `--set-string` | [`--file`](gateway.md#limits-of-a-provider), with `rate_limits` and `usage_limits` |
| `update --reset-usage` | None: `scm` cannot start the usage of a provider again |
| `get`, `update`, `delete` without `--workspace` | `--workspace <name, slug or ID>`, which every command needs |
| `update --force` | None: `update` does not ask |

### AI Gateway inference

| prisma-airs-cli | [scm](gateway-inference.md) |
|---|---|
| `--endpoint <url>` | `scm tenant update <name> --inference-endpoint <url>`, once |
| `--timeout <milliseconds>`, one minute by default | `--timeout <seconds>`, ten minutes by default and at most 3600: divide by 1000 |
| `--model`, which could come from the configuration | `--model` is required, unless `--file` has the whole request |
| `--file` with `--model` or another flag | `--file` alone, with the model in the file |
| `messages <prompt>` without `--max-tokens` | `--max-tokens` is required |
| `decisions --state <text> --questions <json>` | `decisions --file <path>`, with `model`, `state` and `questions` |
| `--stream` with a format other than `pretty` | [`--stream`](gateway-inference.md#an-answer-in-parts) of `chat` and `responses`, only with `--output pretty`. A file with `stream: true` needs the flag too |

### Configs of the AI Gateway

[`scm airs gateway configs`](gateway.md#configs) also has `export` and `import`. `config` is an object everywhere, also in what `get` shows, and [its secrets are hidden](gateway.md#secrets-in-a-config).

| prisma-airs-cli | scm |
|---|---|
| `--workspace <id>` | `--workspace <name, slug or ID>`. Every command needs it |
| `versions <id>` | `list-versions <name, slug or ID>` |
| `create --name <name>` | `create --file <path>`, with `name` and `config` in the file |
| `update --file <path>`, `update --status <status>` | `import --file <path>`, with `config` and `status` in the file |
| `update --workspace <id>`, which moved the config | None: `--workspace` now says where the config is. `export` it, `import` it to the other workspace and delete the old one |
| `--set`, `--set-string` | `create --file <path>`, `import --file <path>` |

### Deployments of the AI Gateway

[`scm airs gateway deployments`](gateway.md#deployments) also has `export` and `import`. The credentials that the service shows once go to a file, never to the output.

| prisma-airs-cli | scm |
|---|---|
| `create --organisation-id`, `archive --organisation-id` | None: it is the tenant of the login |
| `--auth-settings <json>`, `--deployment-config <json>`, `--set`, `--set-string` | `--file <path>`, with `auth_settings` and `deployment_config` in the file. Addresses and workspaces also have flags |
| `update --rotate-auth true` | [`rotate-credentials <name, slug or ID> --secret-output <new file>`](gateway.md#give-a-deployment-new-credentials) |
| `update --status archived` | `delete` |
| `update --override-existing` | None: nobody says what it does |
| `update --force` | None: `update` does not ask |

### Sign-in to the AI Gateway

[`scm airs gateway auth-settings`](gateway.md#auth-settings) also has `export` and `import`. `update` and `import` ask first, so a script needs `--force`.

| prisma-airs-cli | scm |
|---|---|
| `--tsg-id` | None: it is the tenant of the login |
| `--domains` | `--domain <domain>`, once for each |
| `--scim-token <token>` | `--scim-token-file <path>` or `--scim-token-stdin` |
| `--auth-settings <json>`, `--set`, `--set-string` | `--file <path>`, with `auth_settings` in the file. The client secret also has `--client-secret-file` |

### Guardrails of the AI Gateway

[`scm airs gateway guardrails`](gateway.md#guardrails) also has `export` and `import`, and it can say at which MCP servers a guardrail looks: `list-mcp-servers`, `sync-mcp-servers` and `set-mcp-server`. [What can be a secret in a check](gateway.md#secrets-in-a-guardrail) is hidden.

| prisma-airs-cli | scm |
|---|---|
| `--workspace <id>` | `--workspace <name, slug or ID>`. Every command needs it |
| `create --checks <json>`, `create --actions <json>` | `create --file <path>`, with `checks` and `actions` in the file |
| `update --checks <json>`, `update --actions <json>`, `update --file <path>` | `import --file <path>`. `update` only changes the name |
| `--set`, `--set-string` | `create --file <path>`, `import --file <path>` |

### API keys of the AI Gateway

`airs gateway api-keys service` is [`scm airs gateway service-api-keys`](gateway.md#api-keys), and `api-keys user` is `user-api-keys`. Both also have `export`, `import` and `reset-usage`.

| prisma-airs-cli | scm |
|---|---|
| No workspace for `get`, `update`, `delete` and `rotate` | Every command needs `--workspace <name, slug or ID>`, and refuses a key of another one |
| `--scopes`, `--alert-emails`, each with a list | `--scope`, `--alert-email`, once for each |
| `create --organisation-id`, `create --type` | None: it is the tenant of the login, and the command says the type |
| `create --set`, `create --set-string` | `create --file <path>` |
| `update --file`, `--set`, `--set-string` | `import --file <path>` |
| `update --reset-usage true` | `reset-usage <name or ID>` |
| `update --force` | None: `update` does not ask |
| `rotate --transition-ms 1800000` | `rotate --transition 30m`. A number without a unit is refused |

### Guardrails of the whole tenant

[`scm airs gateway admin-guardrails`](gateway.md#guardrails-of-the-whole-tenant) also has `export` and `import`.

| prisma-airs-cli | scm |
|---|---|
| `list --workspace <id>` | `list --in-workspace <name, slug or ID>` |
| `list --current-page`, `--page-size` | `list --limit <n>`, or `list --all` |
| `create --checks <json>`, `create --actions <json>` | `create --file <path>`, with `checks` and `actions` in the file |
| `create --workspace <id>` | `create --file <path>`, with `workspace_id` in the file |
| `create --organisation <id>` | None: it is the tenant of the login |
| `update --checks <json>`, `update --actions <json>`, `update --file <path>` | `import --file <path>`. `update` only changes the name |
| `update --workspace <id>` | None: a guardrail stays in its workspace. [`scm airs gateway guardrails`](#guardrails-of-the-ai-gateway) has those of one workspace |
| `mcp-servers upsert <guardrail> <server>`, with a file | `set-mcp-server <guardrail> --mcp-server <ID>`, with `--run-on` and `--capability-id` |
| `mcp-servers sync --file <path>`, with an object of servers | `sync-mcp-servers --file <path>`, with [a list](gateway.md#mcp-servers-of-a-guardrail) as `list-mcp-servers --output json` shows it |
| `--set`, `--set-string` | `--file <path>` |

### Runtime security

| prisma-airs-cli | [scm](runtime.md) |
|---|---|
| `profiles create --config <path>` | `profiles create --file <path>` |
| `profiles create` with `--name`, `--no-active` or a flag for the policy, and `profiles update` with `--config` or a flag for the policy: `--prompt-injection`, `--toxic-content`, `--contextual-grounding`, `--malicious-code`, `--url-action`, `--allow-url-categories`, `--block-url-categories`, `--alert-url-categories`, `--agent-security`, `--dlp-action`, `--dlp-profiles`, `--db-security-create`, `--db-security-read`, `--db-security-update`, `--db-security-delete`, `--inline-timeout-action`, `--max-inline-latency`, `--mask-data-inline`, `--mask-data-in-storage`, `--enable-full-conversation-inspection`, `--no-mask-data-inline`, `--no-mask-data-in-storage`, `--no-enable-full-conversation-inspection`, `--direction` or `--ai-profile-index` | `profiles create --file <path>`, and `profiles import --file <path>` for one that is there. [How to change a policy](runtime.md#change-the-policy) |
| `profiles update --active` or `--no-active` | `profiles update --active true` or `--active false` |
| `profiles delete --force --updated-by <email>` | `profiles delete --force`, which only means that `scm` does not ask |
| `profiles backup [<name>] --output-file <path> --file-format json` | `profiles export [<name or ID>] --to-file <path> --output json` |
| `profiles backup --all`, `--max-pages` | None: `export` takes every profile unless you name one |
| `profiles restore <path>` | `profiles import --file <path>`, with a file of `profiles export`. It changes the profiles that are there, unless you add `--if-exists skip` or `fail`, so look at `--dry-run` first |
| `profiles restore --on-conflict` | `profiles import --if-exists`, with `fail` for `error`. There is nothing for `verify` |
| `profiles restore` with `--force`, `--expect-tsg` or `--allow-other-tenant` | None: `import` does not ask, and takes a file from any tenant |
| `profiles restore` with `--name-prefix`, `--dlp-map`, `--on-missing-dlp` or `--max-pages` | None: change the names and the DLP profiles in the file |
| `profiles list --all-versions` | `profiles revisions <name>`, for one profile at a time |
| `profiles get --all-versions` or `--revision <n>` | `profiles revisions <name> --output json`, which shows every revision with its policy |
| `profiles cleanup` | `profiles prune` for all profiles, or `profiles prune <name>` for one. It has no `--updated-by`, and `--force` only means that `scm` does not ask |
| `topics create` for a name that exists, which changed that topic | `topics import --file <path>`, which changes the topic of that name or creates it. `topics update` changes only one that exists. `create` always asks the service for a new topic |
| `topics create --examples <a> <b>` | `topics create --example <a> --example <b>` |
| `topics update <id> --config <path>` | `topics update <name or ID>` with a flag for each field, or `topics import --file <path>` |
| `topics delete --force`, which also took the topic out of the profiles | None. `--force` now only means that `scm` does not ask |
| `topics delete --updated-by` | None |
| `topics list --offset <n>` | None. `--all` or a higher `--limit` shows the rest |
| `topics list --all-versions`, `topics get --all-versions` or `--revision` | None: only the latest revision is shown |
| `topics` with `--output json` | The names of the API, such as `topic_name` for `topicName` |
| `topics apply --name <name>`, `topics revert --name <name>` | `topics apply <name or ID>`, `topics revert <name or ID>`. `--intent` is now required |
| `topics apply` or `revert` with `--ai-profile-index <n>` | None. `apply` refuses a policy with more than one entry, and `revert` takes the topic out of all of them |
| `topics revert --direction <direction>` | None. `revert` takes the topic out of every direction |
| `topics revert`, which succeeded if the service kept the topic | [The exit code is 1](runtime.md#take-a-topic-out-again), and the error says that the profile was changed |
| `topics apply` and `revert` with `--output json` | [Other fields](runtime.md#take-a-topic-out-again), such as `topic_id` for `topicId`. In place of `deleted` and `kept` there is `topic_result` |
| `topics eval --prompts <path> --topic <name>` | `topics eval <name or ID> --file <path>` |
| The columns `expected` (`true` or `false`) and `intent` of that file | `expected` alone, with `block` or `allow`: what the topic should do. There is no `intent`, because the profile says what it does with the topic. With the intent `block`, `true` becomes `block` and `false` becomes `allow`. With the intent `allow` it is the other way round: `true` becomes `allow` and `false` becomes `block` |
| `topics eval`, which stopped without numbers if a scan failed | The others go on. The report says how many failed, and the exit code is 1 |
| `topics eval` with `--output json` | [Other fields](runtime.md#measure-a-topic): the metrics are not under `metrics`, `tpr` is `recall` and `tnr` is `specificity`. `false_positives` and `false_negatives` are numbers, not lists of prompts. A metric without anything to count is null, not 0. There is no `coverage`, and no prompt: `problems` has the numbers of the rows |
| `topics eval` without `--rate`, which had no limit | At most 2 scans in a second, unless `--rate` says otherwise |
| `topics eval --concurrency <n>`, from 1 to 32 and 5 without it | From 1 to 20, and 2 without it |
| `api-keys create --config <path>` | `api-keys create --file <path>`, or a flag for each field. `dp_name` can take the place of `auth_code` |
| `api-keys create` or `regenerate` with `--key-file <path>` | `--secret-output <path>` |
| `api-keys regenerate <id> --interval <n> --unit <unit>` | `api-keys regenerate <name or ID> --rotation-interval <n> --rotation-unit <unit>`. Without both, the key keeps its rotation |
| `api-keys` with `--output json` | The names of the API, such as `api_key_id` for `id` and `api_key_last8` for `last8`. There is no `keyFile` |
| `api-keys delete <name> --updated-by <email>` | The same, also by ID. Without `--updated-by`, `scm` sends the client ID of the tenant |
| `customer-apps update <id> --config <path>` | `customer-apps update <name or ID>` with a flag for each field to change. The other fields stay |
| `customer-apps update --force` | None: `update` does not ask |
| `customer-apps delete <name> --updated-by <email>` | The same. Without `--updated-by`, `scm` sends the client ID of the tenant |
| `customer-apps consumption --time-interval <n>` | `customer-apps consumption --days <n>` |
| `dashboard … --interval <n> --unit days` | `applications … --days <n>`. Windows in hours are gone: the shortest is `--days 1`, where the command takes it |
| `dashboard applications` without `--interval`, which looked back 1 day | `applications list --days 1`. Without `--days` it looks back 30 days |
| `dashboard application` and `application-violations` with `--app-id <id>` and `--app-name <name>` | `applications get <name or ID>` and `violations <name or ID>`. `scm` looks up the other one |
| `sessions … --interval <n> --unit days` | `sessions … --days <n>`. Windows in hours are gone |
| `sessions get` or `transaction` with `--session-id`, `--app-id` and `--app-name` | `sessions get <ID>` or `transaction <ID>`. `scm` looks up the application. `--app-id` is needed only for an ambiguous session or one of more than 60 days ago, which also needs a larger `--days`. Without `--days` both look back 60 days. There is no `--app-name` |
| `sessions get --limit <n>`, `--offset <n>` | None: `get` shows every scan of the session |
| `sessions scan-content --output-file <path>` | `sessions content --to-file <path>`. Without it and without `--show-content`, the command says how much content there is |
| `sessions transaction` | The same, but the user ID and the IP address are `[hidden]` without `--show-user` |
| `scan --response <text>` | `scan --response-file <path>`, or `-` for standard input. `--prompt-file` does the same for the prompt |
| `scan --scanner <name>` | None: each registered tenant has [one scanner](tenants.md#settings-for-scanning-and-inference) |
| `scan --record-history` | None: it belongs to the MCP service |
| `scan` with `--output json` | The names of the API, such as `scan_id` for `scanId` and `prompt_detected` for `detections`. There is no `triggered` and no `result`: read `action` |
| `scan` with an answer that is not clear | An error with exit code 1 and [nothing on standard output](runtime.md#scan-a-prompt-or-a-response) |
| `scan-logs query --interval <n> --unit hours` | [`scan-results search --days <n>`](runtime.md#search-for-scans). The shortest window is one day |
| `scan-logs query --filter threat` or `benign` | `scan-results search --action block` or `allow`. They go by the action of the scanner |
| `scan-logs query` with `--app-id`, `--offset`, `--all`, `--max-pages`, `--max-events`, `--max-requests`, `--concurrency` or `--timeout` | `--app-name` takes the name of the application, and a high `--limit` shows everything. There is no offset, and nothing is shown if a request fails |
| `bulk-scan --output-file <path>` | `scan-batches start --to-file <path>`. The input is [CSV with the one column `prompt`](runtime.md#scan-many-prompts), and the results are JSON in the new file that `--to-file` names, without the prompts |
| `bulk-scan` and `resume-poll` with `--scanner` or `--record-history` | None, as for `scan` |
| `resume-poll <file> --output-file <path>` | `scan-batches resume <ID> --to-file <path>`, which also sends the prompts that were not sent yet. A batch that prisma-airs-cli started cannot go on in `scm` |
| `scan-logs results` and `reports` with `--scanner`, `--max-requests`, `--concurrency` or `--timeout` | None: a tenant has one scanner, and `scm` chooses the rest |
| `scan-logs results` and `reports` | `scan-results lookup` and `scan-reports lookup`, with `--scan-id` and `--report-id` as before. If an ID has nothing, they [show nothing](runtime.md#look-up-earlier-scans) and exit 1. Snippets are `[hidden]` |
| `list` of any kind with `--all --max <n>` | `list --limit <n>` |
| `list --limit <n>`, the size of a page | `list --limit <n>`, the number of items in all |
| `--workspace <id>` before the command, as in `runtime --workspace <id> topics list` | `--workspace` after the whole command. Only commands of `api-keys`, `customer-apps` (without `consumption`), `exception-patterns`, `profiles` and `topics` have it |
| `deployment-profiles list`, which prints the auth codes | `deployment-profiles list`, which shows `[redacted]` instead. JSON has the names of the API, such as `dp_name` for `name` |
| `exception-patterns create --config <path>` | `exception-patterns create --file <path>` |
| `--workspace <id>` of `topics`, `api-keys`, `customer-apps` and `exception-patterns` | [`--workspace <name>`](runtime.md#workspaces), or a UUID or slug. For `workspace_default`, leave it out. `profiles` has it too |

### Enterprise DLP

These are the flags of `airs runtime dlp`.

| prisma-airs-cli | [scm](dlp.md) |
|---|---|
| `--body <json>`, `--body-file <path>`, `--config <path>` | `--file <path>`, with a definition in YAML or JSON |
| `patch --set <key>=<value>` | `update` with the flag of the field, or `replace --file <path>` |
| `patch --clear <key>` | `replace --file <path>` with a definition that lacks the field |
| `list --include-predefined` | None: `list` always shows them. `--type custom` leaves them out |
| `list --sort <field>` | None: the list is sorted by the name |
| `list --max <n>`, `--size <n>` | `list --limit <n>` |
| `list --page <n>`, `--offset <n>` | None: `--limit` and `--all` show the rest |
| `replace --force` for `patterns`, `dictionaries`, `profiles` and `peripherals` | None: `replace` does not ask there. It does for `filtering-profiles` and `endpoint-policies` |
| `patterns create` or `replace` with `--regex <regex>` | `data-patterns create --regexes-file <path>`, a file with one regular expression in each line. Each gets the weight 1 |
| `patterns create` or `replace` with `--weighted-regex` or `--tag` | `--file <path>` |
| `patterns create` or `replace` with `--confidence-levels <list>` | `--confidence-level <level>`, once for each |
| `dictionaries create` or `replace` with `--file <path>`, a file of keywords | `--keywords-file <path>`, a text file with one keyword in each line and not a CSV file. `--file` now takes a definition of the whole dictionary |
| `dictionaries create` or `replace` with `--metadata-file <path>` | `--file <path>`, and the keywords are in that file too |
| `dictionaries create` or `replace` with `--region <region>` | `--region-name <name>`, such as `United States` |
| `dictionaries create` or `replace` with `--classification` | None: the service has no such field |
| `dictionaries` with `--keywords` or `--include-keywords` | None: `get --output json` always has them, and `list` never does |
| `backup --output-file <path> --file-format json` | `export --to-file <path> --output json` |
| `backup` with `--resources`, `--max-pages` or `--skip-unsupported` | None: each resource has a file of its own, and `export` says what it leaves out |
| `restore --on-conflict` | `import --if-exists`, with `fail` for `error`. There is nothing for `verify` and `reconcile`. Without the flag, `import` changes what is there, so look at `--dry-run` first |
| `restore` with `--force`, `--expect-tsg` or `--allow-other-tenant` | None: `import` does not ask, and takes a file from any tenant |
| `restore` with `--name-prefix`, `--pattern-map`, `--skip-unresolved` or `--max-pages` | None: change the names in the file, and in one of data profiles the IDs and versions of the patterns |
| `profiles create` or `replace` with `--name`, `--description` or `--granular` | `--file <path>`, with the whole profile |
| `profiles create` or `replace` with `--pattern-id`, `--combinator` or `--confidence` | `--file <path>`, with `detection_rules` |
| `profiles create` or `replace` with `--profile-type` | None: the service sets it |
| `filtering-profiles replace` with the flag of a field | `filtering-profiles update` with the same flag. `--file-based`, `--non-file-based` and `--end-user-coaching` now take `true` or `false` |
| `filtering-profiles replace --granular` | `filtering-profiles replace --file <path>` |
| `document-types create --file <path>`, a document | `--sample-file <path>`. `--file` now takes a definition |
| `document-types create` with `--positive <path>` and `--negative <path>` | `--positive-file <path>` and `--negative-file <path>` |
| `peripherals list --peripheral-type <types>` | `--type <type>`, once for each |
| `ocr` with `--target-service <name>` | The name of the service as the item, as in `ocr get ngfw` |
| `ocr update` with `--body`, `--body-file` or `--config` | `--enablement <value>` |

### Prisma Access Browser

These are the flags of `airs browser`, which is now [`scm browser`](browser.md).

| prisma-airs-cli | [scm](browser.md) |
|---|---|
| `users list --email` | `--name`, which wants the whole address, because the address is the name of a user |
| `users list --name` | `--search`, which also finds other texts of a user |
| `users list` with `--include-deleted` or `--group-id` | `--with-deleted`, `--user-group-id` |
| `devices list --hostname` | `--name` |
| `--name` of any other list, which found a part of a name | `--name` wants the whole name, and `--search` finds a part |
| `--limit` and `--cursor` of a list, which gave one page and nothing about the next | The same. A message now says which `--cursor` goes on. Give the filters again with it. And `--all` reads everything |
| `applications list --by-type` | `--type` |
| `applications list` with `--tag-id`, `--tag-name` or `--include-catalog-attributes` | None: a list in JSON has the tags of each application |
| `applications get`, `patch` and `delete` with `--type` | None: the ID is enough |
| `applications bulk-create --type` | The field `type` of each item in the file |
| `user-requests list --request-type` | `--type` |
| `user-requests action --action` | `approve` and `decline` are commands |
| `user-requests action --bypass-timeframe` | `--duration` of `approve` |
| `user-requests action` with `--reason` or `--bypass-app-scope` | None |
| `user-requests revoke --file` | `--comment` |
| `applications plugins create <id> --file` | `application-plugins create --file`, with `applicationId` in the file |
| `integrations cloud-storage update --file` | The flags of the fields. The client secret or the key is needed every time |
| `suspend`, `force-reauth`, `user-requests action --action decline` and `revoke`, which did not ask | They ask first; `--force` does not |
| `evidences recordings list` and `evidences screenshots list` with `--user-id`, `--start-time`, `--end-time` | `--user`, which takes the email address or the ID of `users list`, `--start`, `--end` |
| `config pending-changes` with `--entity-type` or `--last-updated-by` | `--type`, `--changed-by` |
| `config partial-publish --entity-id` | `--change` |
| `config export-terraform --output-file` | `--to-file` |
| `config export-terraform --include-baseline-rules false` | `--without-baseline-rules` |
| `policy … overview --id` | The rule after `get` |
| `policy … overview` with `--control`, `--user`, `--user-group`, `--device-group`, `--application` or `--application-group` | None: `scm browser policy security-rules get --output json` has all that a rule says |
| `policy … sections delete --delete-rules` | None: the rules stay |
| `--id` of `suspend`, `resume`, `force-reauth`, `archive`, `restore`, `delete` and `bulk-delete` | The item after the command, one at a time |
| `user-groups create --user-id` | `--user` |
| `policy … rules patch --file` | The same: `--file` of `update` |
| `policy … sections update --file` and `sections patch --file` | `--name`; `move` for the place |
| `--file` of another command that changes something | `--file` of `import`, or of `replace` for `device-groups` |
| `--description` of `device-groups`, `application-tags` and `sections` | None: the service has none there |
| `--set`, `--set-string` and `--clear` | The flag of the field, or a file |
| `assets … --content-type` | None |
| `--config-version active` of `list`, `get` and `overview` | `--published`, for what lives in the draft: `application-groups`, `application-tags`, `applications`, `device-groups` and `policy` |
| `--config-version draft` | None: the draft is the default |
| `--config-version` with the ID of a version, or of another command | None |
| `--sort`, `--order`, `--include-total-count` and `--param` | None |

### AI Red Teaming

| prisma-airs-cli | [scm](redteam.md) |
|---|---|
| `targets` with an ID | The same, also by name |
| `targets error-logs`, without `--limit` as many as the service gives by itself | At most 100, or `--limit` |
| `targets init <provider> --output-file <file>`, or `targets templates` for all providers | `targets starter-file --provider <provider>`, with `--to-file <file>`; without it, on standard output |
| `targets create --config <file>` | `targets create --file <file>`. The service tests the target only with `--validate` |
| `targets update <id> --config <file>` | `targets update <name-or-id>` with flags, or `targets import --file <file>`, which finds the target by the name in the file |
| `targets update-profile <id> --config <file>` | `targets update-profile <name-or-id> --file <file>`. What the file leaves out stays |
| `targets probe --config <file>` | `targets probe --file <file>`, with the file of `targets create`. Exit 1 if a part of the test failed |
| `targets validate-auth --auth-type <type> --config <file>` | `targets validate-auth --file <file>`, whose file has `auth_type` and `auth_config` |
| `targets validate-auth --target-id <id>` | `targets validate-auth <name-or-id>`, without a file |
| `targets backup --output-dir <dir> --name <name>`, a file in a form of its own, and `--file-format <format>` | `targets export [<name-or-id>] --to-file <file>`, YAML, or JSON with `--output json`, with the fields of the API. Every secret is `[redacted]` |
| `targets restore --file <backup>` | `targets import --file <file>`, with a file of `targets export` in which you have put the secrets |
| `targets restore`, which left a target that is there as it was unless `--overwrite` was given | `targets import --if-exists skip` leaves it too. Without the flag, it becomes what is in the file. Look at `--dry-run` first |
| `targets restore --force`, `--allow-other-tenant` | None: `import` does not ask, and takes a file from any tenant |
| `targets error-logs --offset`, `--search` | None: the service cannot do either |
| `adapter` with an ID | `adapters`, also by name |
| `adapter create` and `update` with `--script-b64` | `--script-file`, or `script_b64` in a file. An unchanged adapter is not sent, and its script does not run |
| `adapter create` and `update` with `--variables <json>` | `--variables-file`. A list that leaves out a secret variable is refused, unless its entry has [`remove: true`](redteam.md#adapters) |
| `adapter create`, `update` and `validate` with `--channel <id>` | `--channel-id <id>` |
| `adapter list --search <text>`, which the service applied | `adapters list --search <text>`, which `scm` applies to the columns of the table |
| `adapter validate --adapter <id>` | `adapters validate <name-or-id>`. What the script wrote is `[hidden]` without `--show-outputs` |
| `network-broker channels list --status <a> <b>` | `channels list --status <status>`, one status at a time |
| `network-broker channels list --search <text>`, which the service applied | `channels list --search <text>`, which `scm` applies to the columns of the table |
| `network-broker channels get` or `update <id>` | The same under `channels`, also by name |
| `channels`, `stats` and `languages` with `--output json` | The names of the API, such as `last_online_at` |
| `prompt-sets list` and `properties list` with `--offset <n>` | None. `--all` or a higher `--limit` shows the rest |
| `prompt-sets download <id> --output-file <file>` | `prompt-sets template <name-or-id> --to-file <file>` |
| `prompt-sets upload <id> <file>` | `prompt-sets upload <name-or-id> --file <file>`, which asks first unless `--force` is given |
| `prompts <verb> <set-id> [<prompt-id>]` | `prompts <verb> [<prompt-id>] --prompt-set <name-or-id>` |
| `prompts list`, which showed 50 prompts | `prompts list`, which shows 100. `--limit` and `--all` change that |
| `properties list` and `values` with `--output json` | A list of objects, with `name` or `value` |
| `properties add-value --name <name> --value <value>` | `properties create-value <name> --value <value>` |
| `languages`, which also showed whether more than one language is turned on, and for which types of scan | `languages list` shows only the languages |
| `scan --name <name>` | `scan --scan-name <name>` |
| `scan` without `--type`, a static scan | `scan --type STATIC`. `--type` is required |
| `scan --categories <json>` | `scan --category <category>` or `--category <category>/<sub-category>`, once for each |
| `scan --prompt-sets <id>,<id>` | `scan --prompt-set <name-or-id>`, once for each |
| `scan --goals <file>` | `scan --goal <text>`, once for each |
| `scan`, which waited for up to 24 hours | `scan` waits for 10 minutes, or for `--wait-timeout <seconds>`. `scans wait` goes on |
| `scan --wait-timeout <minutes>` | `scan --wait-timeout <seconds>`: multiply by 60. The old number is accepted, and then the waiting ends too early while the scan goes on |
| `list --target <id>` | `scans list --target-id <id>` |
| `list`, which showed 10 scans | `scans list`, which shows 100. `--limit` and `--all` change that |
| `status`, `abort` or `report <id>` | The same under `scans`, also by name |
| `abort` | `scans abort` says only that the service was asked. `scans get` shows whether the scan has stopped |
| `report <id> --attacks --severity <severity> --limit <n>` | `scans attacks <scan> --severity <severity> --limit <n>`. `--severity` is an error for a scan that is not static, and without `--limit` it shows 100 attacks and not 20 |
| `report <id> --output json` | `scans report <scan> --output json`, an object with `scan` and `report` |
| `report` without an ID, the HTML report of the environment | None |
| `instances create` and `update` with `--tsg-id`, `--tenant-id`, `--app-id` or `--region` | The same with `--file`. `update` refuses a file without the fields that the service does not return, and names them |
| `devices create` and `update <instance> --config <file>` | The same with `--instance-id <instance> --file <file>`; `update` takes one device, by its serial number |
| `devices delete <instance> --serial-numbers <list>` | `devices delete <serial-number> --instance-id <instance>`, one at a time |
| `devices` with a device that failed | A row for each device, and exit 1 |
| `eula accept --confirm` | `eula accept --force`, which still shows the text |
| `list` of any kind with `--all`, which stopped after 10000 items or `--max <n>` | `list --all`, which has no limit, or `list --limit <n>` |
| `--workspace <scope name>`, before or after the command | `--workspace <workspace>` after the command, with the name, the slug or the UUID of the workspace, and not its scope name. `categories`, `languages`, `instances`, `devices`, `registry-credentials`, `eula`, `targets metadata` and `targets starter-file` have none, because what they are about belongs to [no workspace](redteam.md#in-another-workspace) |

### AI model security

These commands were in `airs model-security`, and are now in `scm airs supplychain`. Those about scans and security groups have `model-` before their name, because the area has scans of skills and supply chain groups too. The table leaves out the first words.

| prisma-airs-cli | [scm](model-security.md) |
|---|---|
| `groups list --source-types <a>,<b> --enabled-rules <a>,<b>` | `model-groups list`, with `--source-type` and `--enabled-rule` once for each value |
| `groups create --config <path>` | `model-groups create --file <path>` |
| `groups` and `rules` with an ID | `model-groups` and `rules`, also by name |
| `groups delete` | `model-groups delete`. It says that the deletion was requested, because the group can still be read by its ID |
| `rule-instances list <group>`, `get <group> <id>` | `model-rule-instances list --model-group <group>`, `get <id> --model-group <group>`. The group can also be given by its name |
| `rule-instances list --security-rule-uuid <id>` | `model-rule-instances list --rule-id <id>` |
| `rule-instances update <group> <id> --config <path>` | `model-rule-instances update <id> --model-group <group> --file <path>`. Lists that the file does not name stay as they are |
| `rules list`, which showed the rules for models | `rules list` also shows those for skills. `--artifact-type MODEL` leaves them out |
| `pypi-auth`, with or without `--url-file <path>` | `pypi-auth --secret-output <path>`. The address is only in that file |
| `install --fetch-uv` | None. `scm` does not download `uv`, so install it yourself |
| `list` of any kind with `--all --max <n>` | `list --limit <n>` |
| `list --limit <n>`, the size of a page | `list --limit <n>`, the number of items in all |
| `rules list --offset <n>` | None. `--all` or a higher `--limit` shows the rest |
| `--search <text>`, which the service applied | `--search <text>`, which `scm` applies to the columns of the table |
| `--sort-field`, `--sort-dir`, `--sort-order` | None |
| `scans create --config <path>` | `model-scans create --file <path>`, or a flag for each field |
| `labels add` and `labels set` with `--labels <json>` | `model-scans label` and `model-scans replace-labels` with `--label <key>=<value>`, repeated for each label |
| `labels delete --keys <keys>` | `model-scans unlabel --key <key>`, repeated for each key. It fails if none of them is there |
| `scans list` with `--eval-outcome`, `--model-uuid`, `--model-version` or `--supply-chain-group` | `model-scans list` with `--outcome`, `--model-id`, `--model-version-id` or `--supply-chain-group-id`, and [more filters](model-security.md#find-scans). One with several values is repeated |
| `scans list --scan-origin <origin>` | None. `model-scans list --all --output json` has `scan_origin` for each scan, to filter yourself |
| `scans files --result <result>` | None. `model-scan-files list --all --output json` has `result` for each file |
| `models` with an ID | The same, also by name |
| `models list --search-query <text>` | `models get <name>`, or `--search <text>` for a part of a name |
| `scans` with a user name, a password or a signed query in the model URI | Hidden in all output. `create` takes such a URI only in a file |

### Skills and supply chain groups

prisma-airs-cli had these commands in `model-security`, and from 9.9.0 on in `supplychain` too. Now they are only in `supplychain`, and so is everything else of `model-security`.

| prisma-airs-cli | [scm](supplychain.md) |
|---|---|
| `supplychain --workspace <scope name> <command>` | `supplychain <command> --workspace <workspace>`, with the name, the slug or the UUID of the workspace, and not its scope name |
| `supplychain skills scan <zip>` with `--name <name>` or `--timeout <seconds>` | `supplychain scan <zip>` with `--scan-name <name>` or `--wait-timeout <seconds>` |
| Groups and skills with an ID | The same, also by name. The short name `scsg` is gone |
| `create` of a group with `--config <path>`, or with `--name` and `--description` | `groups create --file <path>`. The members are always in the file |
| `update` of a group with `--config <path>` | `groups update --name` and `--description` for the group, and `group-members create` and `delete` for each member |
| `rule-instances list <group> --security-rule-uuid <id>` | `rule-instances list --group <group> --rule-id <id>` |
| `rule-instances list <group> --is-custom <boolean>` | `rule-instances list --group <group> --custom <boolean>` |
| `rule-instances update <group> --config <path>` | `rule-instances update <id> --group <group> --file <path>`, once for each instance |
| `--artifact-type`, except for rule instances | None: the service knows no artifacts but skills |
| `create` of an override with `--decision ALLOW` | None: an override can only allow |
| `create` of an override or a scan with `--config <path>` | `--file <path>`, or a flag for each field |
| `create` of an override with `--original-scan-uuid <id>` | `overrides create --original-scan-id <id>` |
| `list` of overrides with `--query <text>` | `overrides list --search <text>`, or `--artifact-name` or `--trusted-by` |
| `list` of scans with `--status` or `--parent-uuid <id>` | `skill-scans list` with `--status` or `--parent-id <id>` |
| `lookup` with `--config <path>` or `--scsg-uuid <id>` | `skill-scans lookup` with `--fingerprint`, `--group-id <id>` and `--channel` |
| `evaluations <id> --rule-instance-uuid <id>` | `skill-scan-evaluations list --skill-scan-id <id> --rule-instance-id <id>` |
| `upload-url`, which showed the URL | `skill-scans upload-url --secret-output <path>`. The URL and its headers are only in that file |
| `list` of any kind with `--all --max <n>` | `list --limit <n>` |
| `list --limit <n>`, the size of a page | `list --limit <n>`, the number of items in all |
| `--search <text>`, which the service applied | `--search <text>`, which `scm` applies to the columns of the table |
| `--sort-field`, `--sort-dir`, `--sort-order` | None |

### Registered tenants

scm keeps [registered tenants](tenants.md) in a folder of its own, `~/.config/scm-cli`. Copy those of prisma-airs-cli once:

```sh
scm workflows migrate-to-scm-cli --dry-run    # shows what it would do
scm workflows migrate-to-scm-cli
scm doctor                                    # checks that the selected tenant works
```

It reads `~/.config/airs-cli`, or `airs-cli` under `$XDG_CONFIG_HOME`. If you moved that folder with `AIRS_CLI_CONFIG_DIR`, name it with `--from <dir>`. The old folder is only read, so prisma-airs-cli goes on working as before. Later changes in one CLI do not reach the other.

- **The settings for one scanner and for inference are copied too:** `airsApiKey`, `airsApiToken`, `airsApiEndpoint`, `gatewayInferenceApiKey` and `gatewayInferenceEndpoint`. [`scan`, `scan-batches`, `scan-results`, `scan-reports` and `topics eval` of `scm airs runtime` use those of the scanner](tenants.md#settings-for-scanning-and-inference), and [`scm airs gateway inference`](gateway-inference.md) those for inference.
- **The region is copied too:** `strataRegion` is now [`region`](tenants.md#the-region). If it was not set, prisma-airs-cli used `americas` without a word. scm does not: a command that needs a region then asks you to set one.
- **A name that is already registered keeps what it has**, so you can run it again without losing settings. If its TSG ID is the same, it gets the scanner and inference settings and the region that it lacks, which is of use if you copied your tenants before scm had them. The output calls this `fill`. Its file is written anew, so comments that you added to it are lost. If there is nothing to add, it is skipped.
- **A key is never paired with another endpoint than before.** If a registered tenant and the old one use different scanner endpoints, or a key in scm would get an endpoint of the old tenant that it was not used with, the scanner settings are not filled. The same goes for inference. A message names what the tenant does not get.
- **`--force` replaces registered tenants as a whole**, without asking. Settings that you changed or added in scm are then lost, keys included, and so are comments in their files. Run it with `--dry-run` first: `Lost` in the output, and a message, name every setting whose value would be gone.
- **Names may change.** scm allows only lower-case letters, digits, `-` and `_`, so `My-Lab` becomes `my-lab`. Each change is shown.
- **The tenant selected in prisma-airs-cli** is selected in scm too, unless one is selected already. The first tenant you register with `scm tenant add` is selected automatically, so it stays selected. A message then names both, and the `scm tenant use` command that changes it.

:::warning[Keep the old folder]

scm has no place for some settings: named scanners (`scanners`), `strataBearerToken`, the MCP connections (`mcp`), and preferences such as `defaultOutput`. `Not copied` in the output names them for each tenant, never with a value. If you delete the old folder, they are gone.

`Not copied` also names a scanner or inference setting if a registered tenant did not get it, because it has another value of its own, uses another endpoint, has another TSG ID or cannot be read, or because an old value is not valid. A message says which it is. A setting that scm does not know at all is not named, but the message to keep the old folder counts it. To use the old value, give it to [`scm tenant update`](tenants.md#settings-for-scanning-and-inference) yourself.

:::

#### If it stops

If there is a problem with any tenant that would be copied or replaced, nothing is copied, and the error says what is wrong with which. A tenant that is already registered does not stop the others: without `--force` it is skipped, and a message gives the reason. Correct that and run the workflow again to fill it.

| Problem | What to do |
|---|---|
| A file or folder is open to others | Close it, for example with `chmod 600 <file>` |
| `mgmtClientId` or another setting is missing or not valid | Correct it with `airs tenant set`, or register the tenant with `scm tenant add` and run the workflow again, which then leaves it as it is, or only adds scanner and inference settings. If the error shows a new name, as in `My-Lab -> my-lab`, register it under that one |
| An endpoint does not fit | scm has [one endpoint for each host](tenants.md#endpoints), and prisma-airs-cli has one for each service. They are copied only if they mean exactly the same. Otherwise, register the tenant in the same way, with the endpoints you need |
| Two names would become the same, or one cannot become valid, such as `123` | Copy the old folder to a private place, change the names there in `config.toml` and of the files in `tenants`, and use `--from`. Delete that copy afterwards: it holds your secrets |

### Both CLIs on one machine

prisma-airs-cli also installs a command named `scm`. Until its version 10.0 removes that command, the first one in your `PATH` runs. Keep only one of them, or put this one in a folder of its own: [Is there another scm already?](install.md#another-scm)

The Python `pan-scm-cli` installs a command `scm` too, and the same holds for it.

### How long prisma-airs-cli stays

It keeps shipping. After scm-cli 1.0 it is maintained for a couple of major releases, so you can move at your own pace.

## From pan-scm-cli

The Python `pan-scm-cli` puts the verb first (`scm show …`, `scm set …`). In scm the verb comes after the resource, as described in [Command grammar](command-grammar.md).

`pan-scm-cli` is retired when scm-cli 1.0 ships. Its Best Practice Assessment commands are not carried over.
