# A resource is described by its SDK calls

ADR 0005 asks for one implementation driven by a description of each resource. A description is a builder in Rust, `scm_cli::resource::Resource`, that takes words (names, fields, where the ID and the name are) and closures that call the SDK. A verb exists exactly when the description has the call it needs, so there is no list of verbs that could disagree with it. Only a verb that would mislead is switched off, with `.without_get` or `.without_export`.

```rust
Resource::new(
    Names { name: "scopes", one: "scope", about: "Scopes" },
    Identity::name("/name").name_is_fixed(),
    Service::Sase,
    |client| IamScopesClient::new(under(&client, "/iam/v1")?),
)
.fields([Field::text("description", "What it is for").in_list()])
.list(async |client, _| Ok(client.list(None).await?.items))
.get(async |client, name| client.get(&name, None).await)
.create(async |client, body| client.create(&body, None).await)
.replace(async |client, found, body| client.update(&found.id, &body, None).await)
.delete(async |client, found| client.delete(&found.id, None).await)
```

Sketches of eight resources that have little in common put this to the test. They were in `crates/scm-cli-sdk-tests/src/bin/resource-sketches.rs`, until the domain of each shipped. The IAM ones are now in `crates/scm-cli/src/iam.rs`, and the customer apps in `crates/scm-cli/src/airs/runtime/customer_apps.rs`. The tenants shipped too, but were removed again, because `scm` does not manage tenants in the cloud:

| Resource | What it asks of the shape |
|---|---|
| Strata addresses | A client from the SDK's macro, containers, offsets with a total, one of four fields, an update type that insists on the ID |
| Strata security rules | A rulebase that every writing call takes, and an action, `move` |
| IAM scopes | A name and no ID, no pages |
| IAM access policies | An ID and no name, no way to change one |
| IAM service accounts | A secret that the service makes and shows only once, in `create` and in an action, `reset` |
| IAM users | Nothing but `create`, and an email address as the name |
| Tenants (TSGs) | An ID of digits, a name in `display_name`, an update whose type takes only the changes, a warning before a deletion |
| AIRS customer apps | A workspace, a next offset instead of a total, updated by ID but deleted by name |

What the compiler checks: the closures use the SDK's own types, and the type of a body follows from the call, so a changed SDK breaks the build. A singleton is `Resource<C, ()>`, which has no `list`, `create` or `delete` to give. `--workspace`, `--region` and `--rulebase` exist only together with the closure that applies them to the client; another argument of the calls becomes one more flag of this kind. `replace` (the API takes a whole item) and `update` (the API takes only changes) are different methods, because confusing them loses data. A call that changes or deletes an item gets the item that was found, not only its ID, because some APIs want the name or the kind.

The API's own filters are flags given with `.filters`, and the list call asks its `Query` for them. The query has them only when the user runs `list`. When the shared code finds an item by name, exports or imports, it has none, so a filter cannot make a name look unique or missing.

An action on one item, such as `move`, is a `Command` with its own flags, what the answer is (`Shows`) and a closure. The shared code finds the item, adds the scope flags and asks first if the command has `--force`. With `.plan`, the description says what the action will do, or why it cannot, before that question. An answer of another kind than the description says is an error, never dropped or shown as an item of dashes.

Items that belong to an item of another resource get it with `.parent`, which takes the description of that resource and a closure that applies the ID to the client. So the parent is found by the same code as every item, and no call can forget it. Where a body needs the ID too, `.parent_id_at` names the field, and the shared code fills it in before it checks the body against the SDK's type. It is a flag of the one resource, not a common flag. A list that belongs to one item is an action with a page call, `.item_list_by_offset`, which the reader of every other list reads.

An ID that is another one after every change is marked with `.id_changes()` of the identity. The shared code then ignores the ID in a file, shows the new one after a change and recommends the name. What a user should know before a change is `.change_note`, what the help of `delete` says is `.delete_help`, and what is there after a deletion is found by the call of `.delete_note`. A service that only marks an item as deleted has `.deleted_softly`, and one that archives it, so that a new item can have its name, `.deleted_when`.

A secret that the service makes and shows only once is named with `.shown_once(command, pointer)`, for `create` or an action. The shared code gives that command a required `--secret-output`, creates the file before the call and writes the secret to it. `import` does not create such items, because one file cannot take the secrets of many.

A secret that a new item takes from an item of another resource is named with `.looked_up`, which takes the description of that resource, as `.parent` does. The shared code finds the other item before it checks the body, so a dry run finds the same mistakes, and no call and no output of the domain ever handles the secret.

What it cannot check is checked when a debug build makes the command tree, which every test of the tree does: a flag that is a common flag, a field or flag that is there twice, a group of fields that is not all required or all optional, a pointer with a typo, a name that cannot be found because there is no list, and an `update` whose type needs a whole item. An `update` whose `.prepare` puts in the rest of the item is right. The pointers and the `update` are found by trying values on the SDK's types: those of the bodies for fields with a flag, and those of all bodies and answers for the ID, the name, the version, the container, read-only fields and secrets. A field that the service has and the SDK does not know is named with `.untyped(…)`.

This finds nothing where a type accepts any JSON (the browser clients), accepts a wrong value for a field it knows (most of IAM, tenancy and subscriptions), or refuses an item without saying why and needs a field that the description does not have (AIRS security profiles). One such answer type is enough to leave the pointers without a flag unchecked. A typo in a version overwrites other changes. One in a secret is caught at run time if the name of the real field looks like that of a secret: such a text is hidden as well, and treated as a secret that the API gives back (`resource/guess.rs`). But a guess can miss, and does not know what the API does when the secret is left out. So each secret and each version needs a test of its own. A field that the guess is wrong about is named with `.public_at(…)`, and a debug build says so for each field in the description.

Alternatives:

- **A trait for each SDK client.** An adapter of about eight methods for each of some 150 clients, most of them saying that something does not exist.
- **A macro with its own syntax.** Shorter for the Strata clients, but its errors are hard to read and every odd client needs an escape. A family of equal clients can still have a small macro of its own that adds the calls, as the address sketch does.
- **A data file.** The compiler could not check it against the SDK.

Consequences:

- Items are JSON between the call and the output, so fields that `scm` does not know survive an update, unless the SDK's own type drops them. The SDK's IAM scope client does, so its description refuses them with `.prepare`.
- The SDK does not show response headers. A concurrent change is noticed only where an item has a version field, given with `.version(…)`. Elsewhere the last change wins.
- Every secret has to be named, with what the API does when it is left out. The program cannot find that out by itself, and its guess from the name is only a safety net.
- A new field of a service whose name looks like that of a secret is hidden until the description says that it is public.
