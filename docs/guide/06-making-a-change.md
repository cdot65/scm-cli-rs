# 6. Making a change

This page takes you from an idea to a merged pull request. [The code](05-the-code.md) says which file does what.
[Testing and CI](07-testing-and-ci.md) says how to run and read the tests. The binding rules are in
[AGENTS.md](../../AGENTS.md). Where this page and AGENTS.md differ, AGENTS.md wins.

State: 2027-01-02. **What is merged into `main` is public on GitHub soon after,** with its commit messages:
[the mirror](08-sdk-and-releases.md#the-mirror-on-github).

## Set up a computer

Linux (x86-64 or Arm64) and macOS work. On another Unix the tests have only a weak guard against real network
requests, so do not rely on a test run there. On Windows the tests do not compile.

| You need | Version | What for |
|---|---|---|
| Rust, installed with `rustup` | 1.99.0, as in CI, and 1.89.0 | 1.89 is the oldest version that must be able to build `scm` |
| A C compiler | any | Builds the cryptography library |
| `git` and `/bin/bash` | any | The test harness starts each program through `bash` |
| Node.js and pnpm | 26.15.1 and 12.24.0 | The docs site and the check of the agent skill |
| `cargo-deny` | 0.22.3 | The check of licences and known vulnerabilities |
| `jq` | any | The test of the release script, `scripts/ci/release.test.sh` |
| `musl-gcc` and the Rust target `x86_64-unknown-linux-musl` | any | The static Linux program. On Debian: `musl-tools` |
| `tea`, signed in to `git.cdot.io` | any | Issues and pull requests. The work is in Forgejo. `gh` sees only [the mirror on GitHub](08-sdk-and-releases.md#the-mirror-on-github) |

The versions come from [ci.yml](../../.forgejo/workflows/ci.yml), [install-node.sh](../../scripts/ci/install-node.sh)
and [install-cargo-deny.sh](../../scripts/ci/install-cargo-deny.sh). The first three rows are enough for most changes.
CI runs the rest too.

```sh
git clone ssh://git@git-ssh.cdot.io/cdot.io/scm-cli-rs.git
cd scm-cli-rs
rustup toolchain install 1.99.0 --component rustfmt,clippy --target x86_64-unknown-linux-musl
rustup toolchain install 1.89.0 --profile minimal
rustup override set 1.99.0
cargo build --package scm-cli
target/debug/scm --version
```

`rustup override` makes 1.99.0 the version for this folder and all below it. The repository has no file that does so.
The last command prints the version in `Cargo.toml`. After each [release](08-sdk-and-releases.md#releases) it is raised, so
it is higher than that of the newest one.

It helps to have [scm-sdk-rs](https://github.com/cdot65/scm-sdk-rs) checked out next to it, to read. The SDK is the
Rust library that sends every request.

### Try your build without your own tenants

`scm` reads the registered tenants in `~/.config/scm-cli`. A build that you try by hand can therefore change a real
tenant. Give it an empty home:

```sh
H=$(mktemp -d)
env -i PATH=/usr/bin HOME="$H" target/debug/scm firewalls objects tags update --help
```

`env -i` clears all variables, so nothing else leads to your own files. Many mistakes show without any service. Every
`--help` and every wrong flag work at once. `create --dry-run` of most resources needs a registered tenant, but asks no
service. A made-up one is enough, because `tenant add` does not check the credentials:

```sh
echo made-up | env -i PATH=/usr/bin HOME="$H" target/debug/scm tenant add lab \
  --tsg-id 1234567890 --client-id example --client-secret-stdin
```

Without `--dry-run`, `scm` would try to sign in at the real address with it. The tests also use an empty home, and a
fake server in the place of the service.

## The route

1. **Issue.** Each change has one in [Forgejo](https://git.cdot.io/cdot.io/scm-cli-rs/issues). It says what the user
   gets, so that somebody who has only the issue and the repository can build it. A problem that somebody reports on
   GitHub is not copied, so it needs an issue here too.
   `tea issues list --repo cdot.io/scm-cli-rs`
2. **Branch in a worktree.** A *worktree* is a second folder of the same repository with another branch in it. So two
   changes do not get in each other's way.

   ```sh
   git fetch origin
   git worktree add ../scm-cli-rs-tag-comments -b feat/tag-comments origin/main
   cd ../scm-cli-rs-tag-comments
   ```

3. **Read.** The part of [DESIGN](../DESIGN.md) about the command, the words in [GLOSSARY.md](../../GLOSSARY.md), and
   the client in the SDK that you will call.
4. **Failing test.** Write it first, and see it fail for the right reason.
5. **Code.** As little as makes the test pass.
6. **Docs, in the same change.** See [the table below](#which-documents-change).
7. **Checks.** Those in [page 7](07-testing-and-ci.md#every-required-check).
8. **Review.** By somebody, or an agent, who did not write it. Code that handles credentials gets a second review that
   looks only at security. Try to refute each finding, and fix those that hold, with a test.
9. **Pull request.** It names the issue. CI has to be green, and the branch up to date with `main`. Nobody commits to
   `main` directly.

A commit has one logical change and a title in the form of Conventional Commits: `feat:`, `fix:`, `docs:`, `ci:`,
`build:`, `test:` or `chore:`. Say what the user gets, such as `feat: manage HIP objects and HIP profiles`, and end the
text with `Refs #123`. Commits carry **no AI co-author line**, whatever a tool adds by default.

```sh
git push -u origin feat/tag-comments
tea pulls create --repo cdot.io/scm-cli-rs --base main --title "feat: ..." --description-file body.md
```

### Which documents change

| You changed | Then change |
|---|---|
| What a command does | [docs/DESIGN.md](../DESIGN.md), and the page about it in [docs-site/docs](../../docs-site/docs) |
| A command, a flag or a help text | Run `cargo run --package scm-cli-reference`. It writes `docs-site/docs/commands/` and [page 10](10-supported-commands.md). Never edit those by hand. A new resource also needs its name in the command reference of [the slides](presentation.html) |
| A slide of [the presentation](presentation.html) | Nothing else: the docs site makes the three parts from it. A new slide needs the `data-section` of its part. Try it with `node docs-site/scripts/presentation.mjs`, and open the files in `docs-site/static/guide/` |
| Which commands exist | The [README](../../README.md), the [agent skill](../../skills/scm-cli/SKILL.md), and `docs-site/docs/migration.md` if prisma-airs-cli had the command |
| Something that a user notices | The section of the next version in [CHANGELOG.md](../../CHANGELOG.md). Its text becomes the text of the release |
| A dependency, or its version | Run `cargo run --package scm-cli-licences`. It writes [THIRD-PARTY-LICENSES.txt](../../THIRD-PARTY-LICENSES.txt), and says if [NOTICE](../../NOTICE) lacks something |
| A word of the project | [GLOSSARY.md](../../GLOSSARY.md) |
| A decision that is hard to reverse | A new record in [docs/adr](../adr) |
| An option of `Resource` or `Field` | The section "Describing a resource" in [AGENTS.md](../../AGENTS.md) |

Never describe a planned command as working.

## Example 1: a field with a flag

The two large examples use code that is in the repository, so every line of the code compiles. Read them as if the
feature were still missing. The first is `--comments` of `objects tags`. A *tag* is a coloured word that marks other
objects and rules.

A *resource* is a kind of thing that `scm` manages. It is **described**, not programmed: the description says which
fields there are and which SDK call lists, creates and changes. The shared implementation makes the commands
`list`, `get`, `create`, `update`, `replace`, `delete`, `export` and `import` from it.

### Step 1: ask the SDK

Look at the types that the client takes and returns. In scm-sdk 0.14.0 they are in `src/models/strata_objects/tag.rs`:

```rust
#[serde(rename = "comments", default)]
pub comments: Patch<String>,
```

Three questions decide what you write:

| Question | Answer here | What follows |
|---|---|---|
| Do the SDK and the vendor's specification both have the field? | Yes | It may have a flag. If only one has it, it is `Field::only_in_file` or left out |
| Does a change send the whole item or only what changed? | The whole item, with PUT | The resource has `.replace`, and the rest of the item is sent back |
| Can it hold a secret? | No | `Field::text`. Otherwise `Field::secret`, never a plain flag |

### Step 2: the failing test

It goes in [crates/scm-cli/tests/shared/tags.rs](../../crates/scm-cli/tests/shared/tags.rs). `PATH`, `one()` and the
other helpers are there already. This short version is written for this page and is not in the repository. The shipped
test that covers the same is `a_tag_is_created_changed_and_deleted`.

```rust
#[test]
fn a_tag_can_say_what_it_is_for() {
    // `scm` runs twice, so it signs in twice.
    let world = done(World::new(2));
    let new = json!({"name": "web", "folder": "Texas", "color": "Red", "comments": "Web"});
    let there = json!({
        "id": id(1), "name": "web", "folder": "Texas", "color": "Red", "comments": "Web",
    });
    world.expect(Expect::post(PATH).json(new), there.clone());
    let words = "create --name web --color Red --comments Web --folder Texas --output json";
    let created = world.run(&format!("firewalls objects tags {words}"));
    assert_eq!(data(&created), there);

    let other = json!({"name": "web", "folder": "Texas", "color": "Red", "comments": "Other"});
    world.expect(one(), there);
    let put = Expect::put(format!("{PATH}/{}", id(1)));
    world.expect(put.json(other.clone()), other);
    let updated = world.run(&format!(
        "firewalls objects tags update {} --comments Other",
        id(1)
    ));
    assert_eq!(updated.code(), Some(0), "{}", updated.stderr_text());
    world.done();
}
```

It says exactly which requests the service gets. The body of the PUT has the colour too, although only the comment
changed. That proves that nothing gets lost.

```sh
cargo test --package scm-cli --test shared --locked tags::a_tag_can_say_what_it_is_for
```

Without the flag, the test fails with exit code 2 and `error: unexpected argument`. That is the right reason. If it
does not compile, or fails at the sign-in, the test is wrong and not the code.

### Step 3: the code

One line in the `.fields([...])` of [tags.rs](../../crates/scm-cli/src/shared/objects/tags.rs):

```rust
Field::text("comments", "What it is for").in_list(),
```

This one line gives you all of this:

- `--comments <TEXT>` for `create` and `update`, in `scm firewalls` and in `scm sase`;
- `comments` in the file of `create`, `replace` and `import`, and a check that it is text;
- a row in the output of `get`, and with `.in_list()` a column in that of `list`;
- a field in `export` and in the comparison that `import` makes.

The name of the flag is also the place in the item: `comments` is at `/comments`, and `packet-buffer-protection` would
be at `/packet_buffer_protection`. If the place is another one, name it with `.at`:

```rust
Field::number("latitude", "Where it is, from -90 to 90").at("/geo_location/latitude"),
```

| Kind of field | Use |
|---|---|
| A text | `Field::text` |
| Several texts, with a flag that can be repeated | `Field::texts`, for names in shared configuration with `.without_commas()` |
| A whole number, a number with decimals | `Field::integer`, `Field::number` |
| `true` or `false` | `Field::boolean` |
| One of a few words | `Field::choice`, with `.file_takes_any()` if the list may be out of date |
| A secret | `Field::secret`. It makes `--<name>-stdin` and `--<name>-file`. It also wants to know what the API does if a change leaves the secret out (`WhenUnchanged`) |
| A list of objects | `Field::only_in_file`. There is no flag |
| What the service sets itself | `Field::read_only`. It is shown and never sent |

A debug build compares the names with the types of the SDK. So with a typo such as `coments`, a debug build
stops as soon as it starts, and so does every test that starts `scm`. The message names the place: "the SDK does not
know the field `/coments`; if the service does, add `untyped`". A release does not check. Some types of the SDK take any
name, and then a typo is not noticed.

### Step 4: what is special here

The SDK says that `comments` can be an object in an *answer*, while a *change* takes only text. If `scm` sent such an
object back, the request would fail in the SDK with an error that does not name the field. So the resource has a check:

```rust
.prepare(refuse_other_comments)
```

`.prepare` runs before each `create`, `replace`, `update` and `import`, also for `--dry-run`. This is the place for
everything that the SDK would only refuse with the request. Look at the function in `tags.rs`: its error names the
field, says what to do, and never shows the value.

### Step 5: the docs

```sh
cargo run --package scm-cli-reference
git diff --stat docs-site/docs/commands
```

Only `shared-objects.md` changes. It gets the flag twice, for `create` and for `update`. DESIGN has a sentence because
of the special case ("`comments` of a tag can be an object in an answer"). A plain field needs none.

### Step 6: check the small things

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --package scm-cli --test shared --locked tags::
cargo test --package scm-cli --test grammar --locked
cargo test --package scm-cli-reference --locked
```

And by hand, without a service:

```
$ scm firewalls objects tags create --name web --comments Web --folder Texas --dry-run --output json
dry run: would create the tag web in the folder Texas; nothing changed
{
  "comments": "Web",
  "folder": "Texas",
  "name": "web"
}
a change is not live before it is pushed, with `scm firewalls commit` or `scm sase commit`, which do the same
```

This needs a registered tenant, but sends nothing to it. Only the JSON is on standard output.

## Example 2: a whole small resource

`setup labels` is the smallest complete resource. A *label* marks folders, snippets and devices. It has a name, a
description and an ID that the service gives. It lives in no folder. The original change is commit `912572b6` (#238),
which also brought the folders.

### Step 1: ask the SDK

`LabelClient` is in `src/strata/setup.rs` of the SDK, behind the feature `strata-setup`. A *feature* is a part of a
library that you turn on. It has `list`, `get`, `create`, `update` and `delete`, and its address is
`/config/setup/v1/labels`. `list` answers in pages and says how many items there are.

If the feature is not on yet, add it to `features` of `scm-sdk` in
[crates/scm-cli/Cargo.toml](../../crates/scm-cli/Cargo.toml), and nowhere else. Commit `Cargo.lock` if it changed.

### Step 2: the failing test

A new file [crates/scm-cli/tests/shared/labels.rs](../../crates/scm-cli/tests/shared/labels.rs), and the line
`mod labels;` in `main.rs` next to it. Without that line, Rust does not compile the file and no test runs. The start of
the shipped test, shortened:

```rust
const PATH: &str = "/config/setup/v1/labels";

let there = json!({
    "id": id(1), "name": "branch", "description": "Branches", "not_known_to_scm": [1, {"deep": true}],
});
world.expect(whole(PATH, "100"), all());
assert_eq!(data(&run("list", "")), json!([there]), "{domain}");
```

The field `not_known_to_scm` is there on purpose: whatever the service sends must be shown and sent back. The
implementation is shared, so do not test again what [the probe](07-testing-and-ci.md#the-probes) tests already. One
`list` and one change show that the paths and the fields are right.

### Step 3: the description

This is all of [labels.rs](../../crates/scm-cli/src/shared/setup/labels.rs):

```rust
use scm_sdk::strata::setup::LabelClient;

use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{PAGE, changing_calls, page};
use crate::tenant::Service;

pub(super) fn labels() -> Resource<LabelClient> {
    let resource = Resource::new(
        Names {
            name: "labels",
            one: "label",
            about: "Labels for folders, snippets and devices",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        LabelClient::new,
    )
    .fields([Field::text("description", "What it is for").in_list()])
    .list_by_offset_checked(PAGE, async |client, mut query, offset| {
        // Asked for a name, this service answers HTTP 200 with something that is no list, whether a label has the
        // name or not. Without one, `scm` reads all labels and compares the names itself.
        query.name = None;
        page(&query, offset, async |options| {
            client.list(&options, None).await
        })
        .await
    })
    .get(async |client, id| client.get(&id, None).await);
    changing_calls!(resource)
}
```

| Part | What it does |
|---|---|
| `Names` | The word in the command, the word in messages ("would create the label branch"), and the help |
| `Identity` | An item has a UUID in `/id` and a name in `/name`. So `get branch` works as well as `get <ID>` |
| `Service::Strata` | Which host is asked. The address comes from the registered tenant |
| `.list_by_offset_checked` | Reads one page. `PAGE` is 200. The shared code asks for the next pages |
| `page` | Refuses an answer that does not say how many items there are. Otherwise half a list could look whole |
| `.get` | Reads one item. Without it, `scm` would show what the list has |
| `changing_calls!` | Adds `create`, `replace` and `delete`, and the reminder that a change is not live before a push |

`export` and `import` come by themselves, because there is a list, a `create` and a change.

If the API sends everything in one answer, the call is `.list`, as in the documentation of
[resource/mod.rs](../../crates/scm-cli/src/resource/mod.rs):

```rust
.list(async |client, _| {
    client.send_json::<Vec<JsonValue>>(RawRequest::read("/labels"), None).await
})
```

Take the form that says how many items there are, if the API has one. If the items live in a folder, a snippet or on a
device, use the macro `reading_calls!(resource, ContainerKind::ALL)` instead of both read calls, as `tags.rs` does.
Then the commands also get `--folder`, `--snippet` and `--device`.

The comment about names is a finding: the service does something that no document says, and only a look at a real tenant
can show it. Write such a finding next to the code, or the next person takes the line out.

### Step 4: put it in the tree

In [shared/setup/mod.rs](../../crates/scm-cli/src/shared/setup/mod.rs):

```rust
mod labels;
// ...
    .resource(labels::labels())
```

The area `setup` is shared configuration, so both `firewalls.rs` and `sase.rs` call `shared::setup()`. A new area has to
be added to both. An area of one product goes only to its own domain.

### Step 5: the lists that a test checks

| List | For labels | The test that fails if you forget it |
|---|---|---|
| [workflows/deploy/order.rs](../../crates/scm-cli/src/workflows/deploy/order.rs) | Nothing: the areas `setup` and `ztna` are in `LEFT_OUT` with a reason. Any other resource of `firewalls` or `sase` with `import` needs a line in `ORDER`, after everything that its items name. Resources of other domains do not belong there | `every_resource_with_import_has_a_place_or_is_left_out` |
| [tests/grammar/registry.rs](../../crates/scm-cli/tests/grammar/registry.rs) | Nothing. An action, a singleton, a short name or a part of one product needs an entry | `scm_follows_the_common_grammar` |
| [docs-site/docs/commands](../../docs-site/docs/commands) | `shared-setup.md`, written by the tool | `the_committed_reference_is_up_to_date` |
| [old_wordings/strata.rs](../../crates/scm-cli/src/old_wordings/strata.rs) | The old group `setup labels` has a row already. Old flags that are gone go in `lost_flags.txt` | `every_old_flag_is_still_there_or_on_the_migration_page` |

### Step 6: the texts

The original change also touched DESIGN, `shared-configuration.md`, `migration.md`, `index.md`, `concepts.md`,
`command-grammar.md`, the README and the skill. `SKILL.md` has exactly 100 lines, and 100 is the limit. To add a line,
shorten another one.

The result:

```
$ scm firewalls setup labels create --name branch --description Branches --dry-run
dry run: would create the label branch; nothing changed
Name:        branch
ID:          -
Description: Branches
a change is not live before it is pushed, with `scm firewalls commit` or `scm sase commit`, which do the same
```

## Example 3: an error message

A *region* can have a place on the map, with two numbers. The SDK would refuse only one of them without naming the
field. So [regions.rs](../../crates/scm-cli/src/shared/objects/regions.rs) has this in `.prepare`:

```rust
fn refuse_half_a_location(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let location = &body["geo_location"];
    if location.is_null() || (location["latitude"].is_number() && location["longitude"].is_number())
    {
        return Ok(());
    }
    Err(Error::Operational(
        "a location needs both `--latitude` and `--longitude`, in a file `geo_location.latitude` and \
         `geo_location.longitude`"
            .into(),
    ))
}
```

```
$ scm firewalls objects regions create --name dallas --latitude 32.78 --folder Texas
error: a location needs both `--latitude` and `--longitude`, in a file `geo_location.latitude` and `geo_location.longitude`
```

The exit code is 1, and no request was made. The test is `a_location_has_both_numbers`.

What makes a good error here:

- It says what to do, with the flag **and** the field in a file.
- It never repeats an argument that is wrong, or the value of a field. A secret in the wrong place would otherwise end
  up in a log. It can name an item, a folder or a flag.
- `Error::Operational` ends with exit code 1, `Error::Usage` with 2. Usage means that the command was typed wrongly.
- It starts with a small letter and has no full stop at the end. `scm` puts `error: ` in front.
- A name from the user in a command that you suggest goes through [shell.rs](../../crates/scm-cli/src/shell.rs), so that
  a shell takes it as it is.

### A command that no description can say

Give it to `.hand_written` of the resource or the area, with its function. The shared code adds it to the tree and runs
it. A short one to read is [upload_url.rs](../../crates/scm-cli/src/airs/supplychain/upload_url.rs). It takes the tenant
from `Tenant::for_command`, does its network work inside `runtime::block_on`, makes one `Connection`, and writes
messages and data through `output.rs`. The signed address, which is a secret, goes to a private file. If the command
acts on one existing item, it is an `.action` instead, such as `move` of a rule.

## Before a pull request

- [ ] The issue is named in the pull request.
- [ ] The new test failed before the code was there.
- [ ] All [required checks](07-testing-and-ci.md#every-required-check) that this computer can run are green.
- [ ] `cargo run --package scm-cli-reference` was run, and its pages are committed.
- [ ] DESIGN, the site and the skill say what works now, and nothing that is only planned.
- [ ] Each secret is in a `Secret`, has no plain flag, and has a test that looks for it in output, errors and the trace.
- [ ] A command that destroys something asks first, and has `--force` and `--dry-run`.
- [ ] The dry run refuses everything that the real run would refuse without asking the service.
- [ ] No name, address, serial number or ID of a real tenant is in code, tests, docs, a commit message or the pull
      request. After the merge, all of that but the pull request is public, and the history keeps it.
- [ ] A change that a user notices is in the changelog.
- [ ] Nothing was copied from prisma-airs-cli ([ADR 0004](../adr/0004-clean-room-rebuild.md)).
- [ ] No commit has an AI co-author line.
- [ ] Somebody else has reviewed it, and the branch is up to date with `main`.

## Common traps

| Trap | What happens | Do this |
|---|---|---|
| `.update` where the API forgets what is left out, or `.replace` where it keeps it | A change loses data without a word | Read the SDK client. If nobody knows, use `.update` and send the other fields too, with `keep_texts` in `.prepare` |
| A plain `cargo test --workspace` | Cargo merges the SDK features of all crates, so a test could pass with a feature that `scm` does not have | Use the two test commands on [page 7](07-testing-and-ci.md#every-required-check) |
| A list without a total is taken as whole | A part of a list looks like all of it | Return `More::Total`, `More::Yes` or `More::NextOffset`, or make it an error |
| `println!` in a command | Status messages get into the data | Write through `output.rs`. Data goes to standard output, all else to standard error |
| `{:?}` or `dbg!` in shipped code | It shows every field, secrets too. `tests/debug_formatting.rs` fails | Implement `Display`, or name the safe fields |
| `unwrap()` in a helper function of a test | Clippy fails. It allows it only in `#[test]` functions and `#[cfg(test)]` modules | Return a `Result`, or use `done(...)` |
| `localhost` in a test | Looking up a name counts as leaving the machine, and the test fails | `127.0.0.1` |
| The address of a `Fixture` that has ended, as one where nothing answers | The server of another test can get the port. Then both tests fail, now and then | `ClosedPort`, see [page 7](07-testing-and-ci.md#a-test-that-fails-only-sometimes) |
| A flag for a field that only the SDK or only the vendor's specification has | The service may ignore it without an error | `Field::only_in_file` with `.only_if_there()`, and a sentence in DESIGN |
| A new shared resource is put only in `firewalls.rs` | The grammar test fails: shared configuration must be the same in both | One function, called by both domains |
| A break of the grammar is registered to make the test pass | The commands drift apart | Rename the command. The registry is for agreed exceptions |
| Two branches change DESIGN, the reference and the skill | Conflicts | Merge one, bring the other up to date, run the reference tool again |
