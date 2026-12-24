# Working on scm-cli-rs

`scm` is one command line for everything managed through Strata Cloud Manager, built on [scm-sdk-rs](https://git.cdot.io/cdot.io/scm-sdk-rs).

Read before changing anything:

- [docs/DESIGN.md](docs/DESIGN.md): what the CLI does. Change it in the same pull request as the behaviour.
- [GLOSSARY.md](GLOSSARY.md): the project's words. Use them in code, help text, docs and issues, and avoid the ones it lists as avoided.
- [docs/adr/](docs/adr/): decisions that are hard to reverse. Raise a conflict with one instead of working around it.

The work in progress is shared configuration, with the domains `firewalls` and `sase`. [docs/configuration/PRD.md](docs/configuration/PRD.md) says what it has to do and in which order, [docs/configuration/ARCHITECTURE.md](docs/configuration/ARCHITECTURE.md) how it fits the code, and [docs/configuration/PROMPT.md](docs/configuration/PROMPT.md) how to start a session on it.

The `airs` domain is done. Its documents are in [docs/airs/](docs/airs/).

## Clean room

No code, tests, CI or docs come from prisma-airs-cli ([ADR 0004](docs/adr/0004-clean-room-rebuild.md)). You may read it to learn how an API behaves, then write your own version against `scm-sdk`.

## Invariants

These are the requirements in DESIGN section 7. Every change keeps them.

- Secrets never appear on the command line, in output, in debug traces or in error messages. Take them through `*-stdin`, `*-file` or `--file -`.
- Hold every secret in a `scm_cli::secret::Secret`, which hides it in all output from then on, and never use debug formatting (`{:?}`, `dbg!`) in shipped code.
- Deletes and other destructive changes prompt unless `--force` is given. `--dry-run` changes nothing.
- When unsure, fail rather than guess.
- Exit codes: `0` ok, `1` operational error, `2` usage error, `130` for SIGINT, `143` for SIGTERM, `129` for SIGHUP and `131` for SIGQUIT.
- Standard output carries data only. Status and errors go to standard error.
- Tests never contact a host other than the local machine.
- No `unsafe`, and no `unwrap()` or `expect()` outside tests.
- The `scm-cli` agent skill keeps `SKILL.md` to 100 lines or fewer and never suggests IAM role names.

## Making a change

1. Write a failing test, then the code. Test what a user sees by running the built binary through the test harness, as `crates/scm-cli/tests/version.rs` does.
2. Update the docs in the same change: DESIGN, the site in `docs-site/` and the skill in `skills/scm-cli/`. Never describe a planned command as working. After changing a command, a flag or help text, run `cargo run --package scm-cli-reference` and commit the pages it writes; never edit `docs-site/docs/commands/` by hand. The tests fail while they are out of date.
3. Run the required checks.

`scm-sdk` is pinned to an exact version in the root `Cargo.toml`, with default features off. Turn on an SDK feature only in the change that first calls it. Commit `Cargo.lock`.

`crates/scm-cli` is a library with a thin `main.rs`:

- `cli.rs` holds the command tree, which `scm_cli::command()` returns. A domain that lands replaces its placeholder there. `workflows.rs` does the same for each workflow, and `airs/mod.rs` for each area of `airs`. `firewalls.rs` and `sase.rs` mount the areas of `shared/`, where each area has a folder with a file for each resource. `shared/spellings.rs` adds both spellings to the help of whatever both domains have, so no description says them. `sase.rs` marks the shared ones with `.checked_elsewhere()`: checking a description takes most of the time in which a debug build starts, so `scm` checks these only for `firewalls`, and a test in `shared/mod.rs` for both. A workflow that changes a service shows its steps with `workflows/steps.rs`, and writes the commands that go on with `workflows/commands.rs`.
- `flags.rs` defines the item argument and the common flags. Take them from there; never write another copy.
- Commands write through `output.rs`, never with `println!`, and do network work inside `runtime::block_on` with the `Session` it gives them.
- `resource/` makes the everyday commands of a resource from its description. See [Describing a resource](#describing-a-resource).
- `secret.rs` takes in secrets: `Secret::from_stdin`, `from_file` and `from_prompt`, or `Secret::new` for a value read from our own files. Make the `Secret` before anything else can fail or print. A key inside a larger document needs a `Secret` of its own.
- A command in a message that repeats a name or another text gets it from `shell.rs`, so that a shell takes it as it is.
- `connection.rs` builds every SDK client. Inside `runtime::block_on`, make one `Connection` from the tenant and the `Session`, and take a client from it for each host; never use `Client::builder` in a command. `connection::scanner` makes the client of the runtime scanner, which has credentials of its own and never signs in, and `connection::inference` that of AI Gateway inference. `connection::under` adds a path that an SDK client expects in its endpoint. Turn a `scm_sdk::Error` into ours with `?`, or use `error::explain` to add to it.
- `transport::guarded`, which `connection.rs` puts around the SDK's transport, hides the credentials of each request, access tokens included, and writes the request to the debug trace. `transport::InWorkspace` adds the header `x-workspace-id` for an API whose SDK client cannot: use `Connection::client_in_workspace`.
- `upload.rs` sends a file to an address that a service signed, which is the only request that no SDK client makes. Never give it a credential, and never show the address or the answer (DESIGN section 6).
- `doctor.rs` is `scm doctor`. A check never repairs anything, and one that needs a failed check is skipped.
- `tenant/` holds registered tenants. A command that calls an API starts with `Tenant::for_command`, which gives it the tenant with its settings checked and its secret hidden. Never read credentials or endpoints from anywhere else. `store.rs` is the only code that touches the files, and `file.rs` knows their format. `credential.rs` has the optional credentials, each for one service: never send one, or the OAuth client, to the host of another ([ADR 0007](docs/adr/0007-a-registered-tenant-can-hold-more-credentials.md)). `old.rs` reads the folder of prisma-airs-cli, for `migrate.rs` only, and never writes there.
- `private.rs` opens and writes files that only the user may read. Use it for any file of ours.
- `wait.rs` waits for a job of a service, with the time limit of `--wait-timeout` and growing pauses. Use it for every such job, and add to its error how to go on. `shared/jobs.rs` does so for a configuration job and those below it: whatever starts one calls `Follower::follow`.
- `shared/below.rs` finds what is below a folder, at any depth. `commit` and `snippets associate` and `disassociate` take what they may reach from there. The question of `folders delete` counts only what is right below, in `shared/setup/folders.rs`.
- `child.rs` starts another program (DESIGN section 7). Never use `std::process::Command` elsewhere. Name each variable that the program gets beside the common ones, those with a path apart from the others, and never put a secret in an argument. A test uses a `/bin/sh` script in its place, as `tests/airs/model_security/install.rs` does.
- A command that deletes or removes something calls `confirm` with a question that names it and the value of `--force`. Look for the thing first, and hold no lock during the question.
- `redact.rs` finds the secrets and `trace.rs` writes the trace. Redact before `terminal::escape`, and redact JSON as values, not as text. A text that arrives in parts goes through `redact::Parts`, because a secret can be divided. Never add a header, a query string, a body or a message to the trace.
- Never print clap's own error text, because it repeats arguments. `usage.rs` rewrites it.
- `old_wordings.rs` maps prisma-airs-cli wordings to new ones, and gives the reason for a command that was dropped. A domain adds its entries when it lands. `tests/airs/old_commands/` types every old command with its flags. The commands of `strata` are in `old_wordings/strata.rs`, where a group has one row and a command has none: it finds in the tree what is still to come. An area that lands changes nothing there but the flags of its resources, and what turned out to be different from the plan. The few examples in `tests/usage.rs` and `tests/shortcut.rs` run the real program, so change those that say that its commands are still to come.
- `shortcut.rs` makes the root of `airs` from the `scm` tree and turns what was typed into the `scm` command it stands for, so a domain never handles the shortcut itself. An error of ours that names a command spells it with `Program::spell`.
- `crates/scm-cli-probe` is a test-only program for behaviour no shipped command has yet; its tests are in the same crate. `shortcut-probe`, next to it, stands in for `scm` with a `tenant` and an `airs` domain that have test commands, `resource-probe` is `scm` with made-up resources, and `whole-scm` is `scm` as it is, for tests of its prompts. Never add a hidden test command to `scm`.
- `tests/debug_formatting.rs` reads the source of every shipped crate and fails on debug formatting. Outside tests, implement `Display` or name the safe fields. A new crate that is not shipped goes in its list.
- `crates/scm-cli-reference` is a development tool, not shipped, that writes the command reference. It asks `scm_cli::is_available` which commands work. What `firewalls` and `sase` share gets one page for each area, such as `shared-objects.md`. It takes that from the tree, and stops at an area that also has parts of one product: the change that brings the first one teaches it how to split the area.

### Describing a resource

Every list, get, create, update, replace, delete, export and import comes from a `scm_cli::resource::Resource` ([ADR 0006](docs/adr/0006-a-resource-is-described-by-its-sdk-calls.md)). Its documentation has an example, `iam.rs` has shipped ones, `crates/scm-cli-sdk-tests/src/bin/resource-sketches.rs` has some for SDK clients that no domain uses yet, and `resource-probe` uses every option but `.list_with_total`, `.list_with_total_checked`, `.list_by_offset_checked`, `.list_by_page_checked`, `.list_parts_by_offset`, `.rulebase`, `.all_in_tenant`, `.with_slug`, `.create_needs_file`, `.known_later`, `.export_note`, `.check_export`, `.list_is_not_enough_to_change`, `.not_in_list`, `.multiline`, `.never_returned`, `.refers_to`, `.takes_from_reference`, `.takes_id_unseen`, `.fingerprint`, `.hides_unknown_fields`, `.hides_unknown_parts`, `Field::must_stay`, `.id_needs_no_list`, `.settle_export`, `.settle_after`, `.list_in_workspace`, `Field::from_file`, `.draft`, `.help_note`, `.replace_checked`, `.saved_note`, `.settle`, `.untyped`, `.get_checked`, `.id_is_given`, `.sends_item`, `.action_note`, `.secret_text_unless`, `.saved_beside`, `.shown_if_sent`, `.workspaces_at`, `Field::without_commas`, `Field::file_takes_any`, `.only_shows`, `.check_among_all`, `.change_help`, `.own_filter`, `.delete_warning_among_all` and `.validate`.

- Read the SDK client first: how it lists, what `get` and `update` take, and what the API does with a field that is left out. Use `.replace` if it forgets the field and `.update` if it keeps it. The wrong one loses data. If nobody says which, use `.update` and send what the item has in the other fields too, with `keep_texts` in `.prepare`, as the service accounts in `iam.rs` do. If the SDK's type for the change then needs the whole item, give the call a `Map` and check the completed body against the type in `.prepare`, as `airs/runtime/topics.rs` does. `airs/runtime/customer_apps.rs` shows the same where the type for the change is that of the item.
- Name every secret in the item, with `Field::secret` or `.secret_at`, and look up what the API does when it is left out (`WhenUnchanged`). `resource/guess.rs` also hides a text whose name looks like that of a secret, but it is a safety net: it can miss, and does not know what the API does. A typo in a pointer is not always noticed, so test each secret, and each version, with an answer of the service.
- If only something beside a value says whether it is a secret, such as the `type` of a variable, or if a field can have anything in it, such as the settings of a provider, use `.secret_unless`. Say what is public, never what is secret, so that something new is hidden. Never hide it in a call. `airs/redteam/targets.rs` shows both. If the whole place says it, as in a list whose entries each have settings of their own, use `.secret_text_unless`, and refuse a change that loses a secret in `.settle`: `airs/gateway/guardrails.rs`.
- If an address can have a secret in it, such as the user name or the signed query of a download, add `.address_at` with its pointer. Only those parts are then hidden, a flag refuses them, and the hidden form is never sent (DESIGN section 7). Never cut an address yourself. If some of these addresses are a secret as a whole, such as those with a key in the path, add `.secret_unless` with the same pointer: a flag then refuses them too. If the text can also be a name such as `cutter@2`, use `.address_or_name_at`.
- If a field looks like a secret and is none, add `.public_at`. Look up what is in it first.
- If the service wants to be told who makes a change, add `.updated_by` with the command, for `delete` and an action, whose call then reads `found.updated_by`. For `create` and `update` add `.updated_by_at` with the pointer in the body, which is also a `Field::read_only`. The command gets `--updated-by`, and the tenant's client ID is the default. Never ask for it with a flag of your own. The one exception is `performed_by` of an exception pattern, which is optional and an ordinary field.
- If the call of `delete` only asks for the deletion, and `get` still finds the item with a mark, add `.deleted_softly` with the pointer of that mark. `scm` then never says that the item is gone.
- If the answer to an action says only that the service took the request, add `.only_requested` with the action and how to see what came of it. `scm` then never says that it is done.
- If an action is an order that the service takes only in a change, such as `reset-usage` of an API key of the gateway, add `.sends_item`. `scm` then checks the item as for a change, also for a dry run, and says the `.change_note`.
- If a field has a list of workspaces, add `.workspaces_at` with the form that the API takes, UUIDs or slugs: the user then names them as after `--workspace`. If it takes slugs, a UUID that the gateway does not list stays, so refuse it in `.settle`, as `airs/gateway/deployments.rs` does. `scm` itself refuses any other word that the gateway does not list, unless the item shows that slug in the field or in `workspaces`. If a change can take something away that the user should know of first, such as access, add `.difference_note`. `airs/gateway/secret_references.rs` has both, with UUIDs.
- If the answer to an action has something to say in a message, add `.action_note`. Never write a message in the call of an action: nobody may read it, and a secret that is shown once would wait for that.
- If the call of `delete` takes the name although items have an ID, add `.deleted_by_name`: `scm` then refuses an item that shares its name.
- If the service makes a secret and shows it only in the answer to `create` or to an action, add `.shown_once` with that command and the pointer in its answer. For several secrets in one answer, add it once for each: the file is then JSON, and `.saved_beside` puts what they need beside them, such as a user name (`airs/gateway/deployments.rs`). If one of them need not come, use `.shown_if_sent` for it: the command then does not fail without it. The command then requires `--secret-output` (DESIGN section 3). Never print such a secret or write it yourself. If its loss leaves something that the user has to know, such as an old secret that no longer works, say it with `.if_lost`. That also works for a `create` that costs something or does harm if it is done twice: say how to look for what it may have made. A hand-written command has the flag `flags::secret_output` and gives the answer to `SecretFile`, as `airs/supplychain/upload_url.rs` does.
- If a new item needs a secret that an item of another resource has, add `.looked_up` with the description of that resource, as `airs/runtime/api_keys.rs` does. `create` then takes the secret or the name of that item. Never look such a secret up in a call: a dry run would not notice a wrong name.
- Read the SDK's type for a change too. What it does not take, only `create` can set: use `Field::only_on_create`, and `Identity::name_is_fixed` for the name. Neither is sent with a change, unless the field is a secret. Not every type tells, so a debug build may not notice.
- The SDK checks some values only when it sends the request, and its error does not say which. The shared implementation refuses a blank name and a blank `Field::text` that is `.required()`, and in both control characters. Add `.multiline()` if the text can have line breaks and tabs, as a prompt can. Check the others in `.prepare`, so that a dry run refuses them too and the error names the field.
- If comparing the fields does not show what a change does, because the service has a value in two forms or says apart from a text who made it, add `.settle`, as `airs/redteam/prompts.rs` and, for an empty text that the service has as null, `airs/gateway/egress_allowlist.rs` do.
- Give `.version` if items have a revision or an etag that the API checks.
- If the SDK's type for a change drops fields that it does not know, refuse them with `.prepare`. An action that sends the whole item again needs the same check, in its `.plan`.
- If a field has settings for signing in, with a secret anywhere in them, take the rules for masks, null and what is missing from `airs/gateway/sign_in.rs`: `unmask_names` in the read and `is_other` in `.settle_after`. `airs/gateway/auth_settings.rs` and `secret_references.rs` use them.
- If a number can have decimals, such as an amount, use `Field::number` and not `Field::integer`.
- A field that a flag cannot say, such as a list of objects, is a `Field::only_in_file`. If it is `.required()`, `create` takes nothing but `--file`. If one of several is needed, `.create_needs_file` says the same. If neither `replace` nor `import` can change it, add `.update_from_file()`, which gives `update` the flag `--file`, and say in `.update_note` what to put in the file. If the value is a file of its own, such as a script, use `Field::from_file`, which reads it for a flag.
- Use `.list_leaves_out_fields()` if `get` returns more than `list`, or `export` loses the difference. If `.prepare` or `.settle` needs what the list leaves out, use `.list_is_not_enough_to_change()` instead, as targets and adapters do. If the list has a field in a form of its own, use `.not_in_list` with its pointer, and never take it out in the call: a secret in it would then not be known.
- If a debug build says that the SDK does not know a field, look for a typo. If the service really has it, add `.untyped`.
- A resource can have nothing but `create`. Only then can the name be a `Field`, for a flag such as `--email`. If its items have an ID, `scm` takes an answer without one for an error, because nothing can look the item up. A call such as `verify`, which takes no existing item, is a command for `.hand_written`.
- Give the API's own filters of a list to `.filters`, each a `clap` flag, and pass each on in the list call with `query.filter("role")`. If the API takes several values, use `ArgAction::Append`, say in the help that the flag can be repeated, and read it with `query.filter_values`. Test each one: a filter that is not passed on shows everything. Only `list` ever has them, so finding an item, `export` and `import` see every item. If the API cannot filter, or the SDK would filter only a page, use `.own_filter`: `scm` then applies the flag to the whole list.
- If an API lists what is in a window of days, give `list` the flag with `.days(flags::days(&["7", "30"], "30"))`, or with `flags::any_days` if the API takes any number. Look up which numbers each call takes, and never share them or the default between commands that make different calls. Read it with `query.days()`. That is nothing when `scm` looks for an item: ask for the longest window then. Never make it one of the `.filters`, or give a window another name.
- If an API lists what is between two times, add `.start_and_end()` and read `--start` and `--end` with `query.start_and_end()`. A filter that takes one time is a `flags::time`, sent with `flags::in_utc`.
- If the parts of an item can be incomplete, as those of a scan that is still running, give the resource that is their parent a `.parent_note`. Their lists then say it, and so does each `.item_list_by_offset` of that resource.
- If an API sends an ID more than once and its calls want another field too, such as the name of an application, add `Identity::told_apart_by`. If its items have no name, the help of each command on one has to say what to do if several have the same ID, because the error refers to it. Such a resource has no `.get`.
- If a list that comes in one answer also says how many items there are, use `.list_with_total`, so that a part of it is an error. If it says only that there are more, return `More::Yes`, which is an error there whatever the limit is. An SDK's `items()` may turn an answer without items into an empty list: make that an error too, as `iam.rs` does. Where the number also counts items inside others, or for the list of an action, compare them yourself.
- If the API lists the items of each type apart, and `list` should show all of them, use `.list_parts_by_offset`, as `airs/model_security/rules.rs` does. Never read the pages in a `.list` call of your own.
- If a list says at which offset the next page starts, return it as `More::NextOffset`, never as `More::Yes`: `scm` then goes on where the service says, and knows that 0 is the end.
- If a list says that its total is a cap, return it as `More::AtLeast`, never as a total. Do so if the total is missing too, because later pages may not say it again.
- A resource whose items have a name beside their ID needs a list call to find them by it. Without one, leave out `.named`.
- If a name is all that an item has, use `Identity::name`. If nobody says that the name is unique, leave out `.get`: a list shows that two share it, and `get` then calls it ambiguous.
- If the user should know more than its name before an item is deleted, such as what goes with it, add `.delete_warning`. If it is the same for every item, `.delete_help` says it in the help too.
- If two resources are easy to mistake for each other, such as the two kinds of guardrail, say in the help of both when to use which, with `.help_note`. If they share their rules, give both one description and only the calls apart, as `airs/gateway/guardrails.rs` and `admin_guardrails.rs` do.
- If something is still to do after each change, add `.done_note`: it is the last message of every change, action, deletion, import and dry run.
- If a repeated flag takes the names of other items of shared configuration, add `Field::without_commas`. If the vendor's list for a `Field::choice` may be out of date, add `.file_takes_any`.
- Where items have `.containers`, one that names none, or has no ID although items have one, is taken for one that the service made itself, and the shared implementation refuses to change it. One that names a snippet and a folder lives in the snippet alone, and the folder is not sent back. Never do either in a call.
- If a list also has entries that are something else, such as the firewalls among the folders, or that are the vendor's and have an ID, such as its snippets, add `.only_shows`. If a word that `scm` does not know could mean such an entry, count it as one. If a file with such an entry would make a new item of the customer, refuse that in `.settle`, which gets the file as it is, as `shared/setup/snippets.rs` does. If an item names another one of the same list, such as its parent, check it with `.check_among_all`, which `import` asks for the whole file, and never in a call. `.delete_warning_among_all` says what depends on an item before it is deleted. `shared/setup/folders.rs` has all three.
- If the user should know something before an item is created, such as that nothing can delete it, add `.create_note`. The help of `create` ends with it. `.update_note` does the same for `update`, such as what a change does not reach. `.change_help` does it for `update`, `replace` and `import`, for what a file can change too. If each change should say it too, and not only help, use `.change_note`. What depends on the change, such as who loses access, comes from `.difference_note`.
- A change does not ask. Only for a singleton with which a wrong value can lock people out, add `.asks_before_change`: `update` and `import` then ask with what `.difference_note` says, and have `--force`. `airs/gateway/auth_settings.rs` has it, and DESIGN names each such command.
- If a call has to look at more than the answer to its own request, such as whether the other members of a group are still there, use `.create_checked`, `.update_checked`, `.replace_checked` and `.delete_checked`, whose calls can fail with an error of ours. What only a look at the service shows to be impossible, such as a second item where there is room for one, goes in the call and also in `.check_new` or `.delete_warning_checked`, for the dry run and the question. `airs/supplychain/group_members.rs` does all of it. Pass on an error of the SDK with a plain `?`, or `import` goes on after a failure that every item would have.
- If whoever creates an item also gives it its ID, add `Identity::id_is_given`. `create` then needs a file, and sends the ID. If a call can find an item that no command may touch, such as one of another tenant, refuse it in `.get_checked`. `airs/redteam/instances.rs` does both.
- If a write answers with a receipt, such as an ID and a version, or if the vendor promises nothing about its answer, add `.answers_with_receipt`. `scm` then reads the item again with `get`, shows that, and fails if a field is not what was asked for or if a change lost one that nobody named. So declare everything that the service sets itself as a `Field::read_only`, and let `get` return each field in the form that the change takes. If the change is a PUT, still send all that the item has: the comparison comes too late to save it.
- If a body needs what only the client knows, such as the ID of the tenant or of the workspace, set it in `.prepare_with`, which gets the client value, also in a dry run. Never set it in a call, because the body is checked before that. `lockers` and `safes` in `resource-probe` show both options, and `airs/gateway/mod.rs` has the client value for every resource of the gateway.
- If something can be there in the place of a deleted item, such as an earlier revision, add `.delete_note`, which looks and says what is there. Never claim what the call did not see.
- If the service gives an item another ID with every change, add `Identity::id_changes`. Such items need a name.
- What the service sets is a `Field::read_only`, so it is never sent. Add `.only_in_json` if few people need it. If an item has it in one of two places, such as the name of the vendor's rule or that of a custom one, add `.or_at` with the second. A `Field::only_in_file` has it too, for what the service returns in another place than it takes. The shared look at lost secrets does not see such a place, so compare the two in `.prepare`, as `airs/redteam/instances.rs` does.
- If the service takes a field and does not return it, add `.only_if_there`, or `get` shows a `-` as if there were none. If it is private and the service wants it with every change, such as the prompt of a test run, use `.never_returned` instead: `update` then insists on it, and nothing shows it.
- `.workspace` gets the form that the calls take, the UUID, the slug, the name of the scope, or the UUID with the service's own word for the default workspace, and `resource/workspace.rs` looks it up. Look up which one it is: a service may take the wrong one and answer with nothing. A new form goes in `WorkspaceForm`. Never look a workspace up anywhere else, and name the one that was found in every message about a change. A hand-written command with a `Connection` of its own gets it from `Resource::find_workspace`, once, and gives it to each `Resource::find`. If it does not act in a workspace but is about some, such as those that may use an integration, it gets each from `Resource::workspace_called`, as `airs/gateway/integration_workspaces.rs` does.
- Items that belong to an item of another resource, such as prompts to a prompt set, need `.parent` with the description of that resource. Name the flag after the parent, such as `prompt-set`. If its name is of no use, because many share it or it has none, end the flag in `-id`: it then takes only the ID. Never look a parent up in a call. The items need every scope flag that the parent has. They have no `export` and no `import`. If a body has the ID of the parent, name the field with `.parent_id_at` and make it a `Field::read_only`: `scm` adds the ID to the body of `create`, and to that of a change if the SDK's type insists on it. Never add it in a call, because a dry run would not check the same body.
- If the API needs the parent only for its list, and reads one item by its ID alone, use `.parent_only_to_list`.
- A list that belongs to one item, such as the attacks of a scan, is an `.item_list_by_offset`. The flags of its command are the API's filters: read them with `query.filter`, and test each. Return the total or the next offset as in a `list` call. A function gets the item and what was typed, and returns the `Entries`: the pointer to the ID of each, what tells those with the same ID apart, and the columns. They can depend on the item, as in `airs/redteam/scans.rs`. If the item or a flag makes the list impossible, return an error there and not in the call, which `--limit 0` never makes. Never return such a list from an `.action`, unless the API sends all of it in one answer, or lists what belongs to every item and the call reads each page, as `revisions` in `airs/runtime/profiles.rs` does.
- If a new item has the ID of an item of another resource, use `.refers_to`, so that its flag takes a name, and two matches are an error. If the service shows only a sign of a secret, such as its last letters, name that with `.fingerprint`: it tells whether a change that did not send the secret lost it. `airs/gateway/integrations.rs` has both. If the new item also needs another field of that item, add `.takes_from_reference`. If not everybody who makes a new one may read the other resource, add `.takes_id_unseen`: `airs/gateway/mcp_servers.rs`.
- If a list is all there is and `get` would read all of it for one item, add `.without_get()`. If an export would leave out something that an import then loses, such as the states of the rules in a group, add `.without_export()`. If `import` leaves it alone in an item that is there, and only a new item lacks it, as the prompts of a prompt set, `.export_note` says so instead: that is an exception for DESIGN to name. If an answer can leave out a field without a word, refuse that with `.check_export`.
- If the list call leaves some items out unless a filter asks for them, such as archived ones, say which it returns with `.finds_only`: a name finds no others. If the API lists those apart, read both lists with `.list_parts_by_offset` when `query.wants_all()` is true, or `import` creates what is already there. Read the first once more at the end, because an item may move to it in between: `airs/redteam/prompt_sets.rs` does that.
- If the service can cut a list short and the SDK has no pages for it, add `.id_needs_no_list`, so that an ID still works. If unknown fields could be secrets, add `.hides_unknown_fields`, and `.hides_unknown_parts` for what is inside a field. If a change could lose what no call takes and the service shows, add `Field::must_stay`. If an export would have what no call takes, take it out with `.settle_export`. If the service moves something on by itself, such as a counter, `.settle_after` takes it out of the comparison after a write. `airs/gateway/providers.rs` has all of these.
- Items that also have a slug need `.with_slug`, and a field that shows it.
- If the service can test what it saves against a system of the customer, add `.validate`. Send the switch in every request, also when it is off. If an item can lack something that is worth a message and no refusal, add `.saved_note`.
- If the service runs code of the customer when it saves, unless it is told not to, add `.draft`. Say in every request which of the two it is.
- Rules need `.rulebase`. Another argument that every call takes becomes a common flag in `flags.rs` and a method next to `.rulebase`.
- Put the resources in an `Area`. Shared configuration is one function that returns areas, called for `firewalls` and for `sase`.
- A family of SDK clients with equal calls can share a small macro that adds the calls. For shared configuration these are in `shared/calls.rs`: `reading_calls!`, which takes the kinds of container that the client knows, and `changing_calls!`, for clients whose calls take nothing but the item. The second also adds `.done_note` with what every change says about the push. A client that is described by hand needs that note too. Read every list there through its `page`, which refuses one without a total and takes HTTP 404 for "nothing has this name" if a name was asked for, and never use `fetch` or `list_all` of these clients. A client that does not answer with a `ListPage`, such as that of the jobs, has a `page` of its own, which refuses the same and takes what follows from `calls::more`: `shared/jobs.rs`.
- Do not test what the shared implementation does again for each resource. Test one `list` and one change, to see that the paths and fields are right.
- An action on one item is a `Command` with only its own flags, given to `.action` with what it answers with (`Shows`: the item, a list of items, or something else with its own columns) and its call. If it destroys something or takes access away, give it `flags::force()`, and it asks first. If its flags say what it acts on, `.plan` words the question and the dry run, and can refuse before either. `create` can have one too, for an item that does more than its name says, such as an override that lets something pass: its dry run and its message then say that.
- Any other command has code of its own. Give it with its function to `.hand_written`, of the resource it belongs to or of the `Area`, at any depth. The shared implementation adds it to the tree and runs it. Never match it yourself. If it takes a file with secrets, give each item to `Resource::learn_given` first, as `airs/redteam/devices.rs` does, and then to `Resource::check_given`, which refuses masks and marks, as `airs/redteam/targets_probe.rs` does. If it is about one or all items of a resource, also of another one, get them with `Resource::on_items`, which passes on `--days` but no filter, and never look an item up yourself. If a flag has the ID of the item, such as `--app-id`, use `Resource::on_item_with_id`. If it needs items of several resources, or the scanner too, make one `Connection` and give it to `Resource::find` for each, as `airs/runtime/topic_eval.rs` does. If the item comes with a list in pages, read that with `resource::read_while`, which also stops when the command has enough. For a hand-written `list` whose pages are numbered, there is `resource::read_by_page`, as `airs/gateway/telemetry_logs.rs` uses it. Join several calls inside it, so that nothing is shown if one fails, and never put 0 for a number that is not there. `airs/runtime/consumption.rs` does both.
- Private data, such as prompts, responses and who sent them (DESIGN section 7), is no secret, so nothing hides it for you. Hide it unless a flag of the command asks for it, never put it in an error or a status message, and write it to a file only with `resource::NewFile`, which you make before the request. `airs/runtime/sessions.rs` shows how, and its tests what to look at.
- A domain that works in part, as `firewalls` and `sase` do, has only the areas with a command that works, and such an area only the resources with one. Add no `Area::placeholder` for the others: they are unknown commands until they land. Where a tree has a placeholder, what lands replaces that line with `.resource(…)`, `.areas([…])` or `.hand_written(…)`. Help stops saying that an area is not available yet as soon as something in it works.

### The grammar test

`crates/scm-cli/tests/grammar` walks the whole command tree and fails on any break of the common grammar (DESIGN section 3), naming each command. A domain that lands adds what it needs to `registry.rs` there, in the same pull request:

- An action, such as `scan`, goes in `actions` with whether it acts on one existing item. If it does, `flags::item()` is its first argument.
- A command named after a task, such as a workflow, goes in `tasks` by its path. It has no commands under it.
- A resource with exactly one item goes in `singletons` by its path, once for each domain that has it. Its commands take no item, actions included, and it has no `list`, `create` or `delete`.
- A resource of which one item is selected on this machine goes in `selected` by its path. Its `get` may leave the item out.
- A command that takes `--folder` or `--device` more than once goes in `repeated`, by its path and that flag, and uses `flags::folders()` or `flags::devices()`. That is only for a flag that says what the command acts on, such as the folders of a push, and not where an item lives.
- A short name goes in `short_names` with the command it stands for, and a flag letter in `short_flags`. Hidden aliases count. Agree on a new one in DESIGN section 3 first.
- A part of only `firewalls` or only `sase` goes in `FIREWALLS_ONLY` or `SASE_ONLY`. Everything else in those two domains is shared configuration: build it with one function and add it to both. The help of a shared command has to end with both spellings, and that of a part of one product must not name the other.

An area of `airs` never has the name or short name of a domain, because the AIRS shortcut takes both in the same place. Rename the area; there is nothing to register.

Only the global flags and `--version` may come before the verb: a command with commands under it takes no arguments. After the verb, only actions, tasks and `add` may take an argument other than the item that is not a flag.

A new common flag goes in `flags.rs` and in `common_flags()` in `checker.rs`. A command may change only how it combines with other arguments, such as making it required. `--days` is the exception: each command gives its own numbers and default, and the checker compares the rest. Never register a break of the grammar to make the test pass. A new rule needs a test that breaks it in the tree in `sample.rs`.

In test code, Clippy allows `unwrap()` and `expect()` only inside `#[test]` functions and `#[cfg(test)]` modules. Helper functions in `tests/` return a `Result` instead.

## The test harness

Start `scm`, or the probe, in a test only through `crates/scm-cli-test-harness`. It gives the child an empty home and a cleared environment, answers its requests from a server on `127.0.0.1`, and ends the child if it tries to leave this machine. How it does that depends on the system, see below. The crate documentation says what the network guard covers and what it does not.

- A test of a prompt runs the probe or `whole-scm` through `in-terminal`, a program in `crates/scm-cli-probe` that gives it a terminal and types.
- `Sandbox` is the child's home, `Runner` starts the binary (also through a link named `airs`), `Running` waits for a part of its output and signals it, `Runner::config_home` and `without_home` break its folder variables without leaving the sandbox, and `Fixture` answers expected requests and fails the test on any other.
- `crates/scm-cli/tests/doctor.rs` shows how to register a tenant that points at a `Fixture`, run `scm` and check the requests it made.
- Use `127.0.0.1`, not `localhost`: looking up a name counts as leaving the machine.
- An SDK client built inside a test is not guarded. Run it in a child, as `crates/scm-cli-sdk-tests` does.
- The child gets its three streams and no other descriptor of the test process. It starts as `/bin/bash`, which closes the others, and then turns into the program.
- A test that closes the reading end of a pipe and expects the next write to fail does it with `close_reader`: the child of another test may still have a copy for a moment. A test that starts a program without the harness, such as `mkfifo`, waits for its end at once, because that program can hold what another test waits for.
- On Linux the guard needs `ptrace`. Where that is blocked, or under a debugger or `strace`, tests fail instead of running unguarded.
- On macOS the child runs in a sandbox (`sandbox-exec`, no privileges needed) that allows only connections to this machine. An attempt at anything else fails, kills the process that made it and fails the test, but the error cannot name the destination. If a process that the child started makes the attempt, it is stopped too, but the test sees only what the child makes of it. The child cannot ask system services for anything, because they could use the network for it.
- On other systems only the proxy trap is left, which a client can ignore. Do not rely on a test run there.
- A test that cannot work on macOS is left out there with `#[cfg(...)]` and a comment that says why.
- Never test `scm-cli-sdk-tests` together with the other crates, as a plain `cargo test --workspace` does. Cargo merges features across the crates it builds together, so `scm` and the probe could pass with an SDK feature that a release lacks. Use the two test commands below, or `--package` for one crate.
- Only `scm-cli` turns on SDK features for the product. The harness, the probe and the reference tool turn on none; a test that needs one of its own goes in `crates/scm-cli-sdk-tests`. `scripts/ci/check-test-features.sh` fails on any other crate that adds one.

## Required checks

CI ([.forgejo/workflows/ci.yml](.forgejo/workflows/ci.yml)) runs these on every pull request and on every push to `main`:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
scripts/ci/check-test-features.sh
cargo test --workspace --exclude scm-cli-sdk-tests --locked
cargo test --package scm-cli-sdk-tests --locked
cargo +1.89.0 check --workspace --all-targets --locked
cargo deny --locked --all-features check
cargo build --release --locked --package scm-cli --target x86_64-unknown-linux-musl
scripts/ci/check-static-binary.sh target/x86_64-unknown-linux-musl/release/scm
node --test scripts/ci/check-skill.test.mjs
node scripts/ci/check-skill.mjs skills/scm-cli
(cd docs-site && pnpm install --frozen-lockfile && pnpm build)
```

The musl build needs a C compiler for that target. Where it is `musl-gcc`, as in CI, set `CC_x86_64_unknown_linux_musl=musl-gcc`.

The `macos` job runs Clippy, the two test commands and these on an Apple Silicon Mac:

```sh
cargo build --release --locked --package scm-cli
scripts/ci/check-macos-binary.sh target/release/scm
```

It runs directly on the Mac, not in a container. Read [docs/macos-build-host.md](docs/macos-build-host.md) before changing it, and never give it a signing key, a credential or another secret. Its scripts have to work with bash 3.2 and with only `/usr/bin`, `/bin` and Node.js in `PATH`.

CI uses Rust 1.99.0 and cargo-deny 0.22.3. The minimum supported Rust version is 1.89, the same as the SDK's. The docs job uses the Node.js and pnpm versions in `scripts/ci/install-node.sh`.

- Actions are pinned to commit SHAs, and downloads to versions and checksums. Workflows get no secrets.
- The `linux` and `musl` jobs cache the downloaded crates and what was built for the dependencies. Never cache anything of this workspace, or the registry index: `cargo deny` reads there which versions were yanked. The key has the job, the Rust versions, `Cargo.lock` and the manifests; add what else changes how a dependency is built.
- Only pull requests use the cache, and only a push to `main` saves one. `main` always builds from nothing, because the runner keeps apart only what pull request runs write: a push to any branch of this repository can write what others read.
- The Linux runner takes one job of this repository at a time, so `linux`, `musl` and `docs` run one after another. Splitting a job would make it slower.
- `main` requires the `linux`, `musl`, `docs` and `macos` jobs by name, so rename one only together with the branch protection rule. A branch has to be up to date with `main` before it can be merged.
- A new licence or an ignored advisory in `deny.toml` needs a reason in the pull request.

## Issues, branches and commits

Issues and pull requests live in Forgejo at [cdot.io/scm-cli-rs](https://git.cdot.io/cdot.io/scm-cli-rs). Use `tea`, not `gh`:

```sh
tea issues list --repo cdot.io/scm-cli-rs
tea api repos/cdot.io/scm-cli-rs/issues/<number>
```

- Work on a branch and merge through a pull request. Never commit to `main`.
- Name the issue in the pull request.
- Use Conventional Commits (`feat:`, `fix:`, `docs:`, `ci:`, `build:`, `test:`, `chore:`), one logical change per commit, with no AI co-author trailer.
- Never commit credentials, tenant files or real tenant data.
