---
title: Prisma Access Browser
description: How to look at Prisma Access Browser with scm browser, change it, publish the draft, and act on users, devices and requests.
---

# Prisma Access Browser

`scm browser` shows how Prisma Access Browser is set up and who uses it, and changes groups, applications and tags. `scm seb` is the short name.

- **Users** and **devices** are those that signed in with the browser. **User groups** and **device groups** put them together.
- **Applications** are what people open in it, with **groups**, **tags** and **categories**.
- Four **policies** have rules, and sections that group the rules: access and data, customization, security and sign-in.
- **User requests** are what people asked to be let through. **Screenshots** and **recordings** say when the browser recorded something.
- **Pending changes** are in the draft and not published.

It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. Every flag is in the [command reference](commands/browser.md).

:::note[What was tried]

Every command was tried with a real tenant on 2026-12-28, with test items that are gone again. The tenant had no device, no user request, no screenshot, no recording, no cloud storage and no IdP application sync. So these were only tried with an ID that is not there, and what `scm` says about them comes from the documents of the vendor.

:::

## Long lists

`list` shows 100 items, and `--all` shows every one. If `--limit` ends a list, a message can name the `--cursor` that goes on with it. **Give the same filters again with it:** nobody knows whether the service remembers them.

```sh
scm browser applications list --type custom --cursor <cursor>
```

## The draft

Every change of the configuration first goes to a draft, which the whole tenant shares, and people get it when somebody publishes the draft. `scm` shows the draft, unless you ask for what is published. So a rule in `list` can be one that nobody has yet.

```sh
scm browser pending-changes list
scm browser pending-changes list --type securityRule --changed-by me
```

`pending-changes list` shows what is in the draft and not published, also what others changed. A tenant that has no draft gets an error that says so.

To see what people have now, add `--published`:

```sh
scm browser policy security-rules list --published
scm browser application-groups get "Finance" --published --output json
```

- `list` and `get` of `application-groups`, `application-tags`, `applications`, `device-groups`, and the rules and sections of each policy have it. **Nothing else does:** every change starts from the draft, and so does `export`, because an exported file does not say of which version it is.
- A message on standard error says that this is what is published. With `--output json`, each item also has `"published": true`, also with `--quiet`. Without the flag that field is not there. Tables look the same in both versions, and an empty list has only the message.
- If an item is only in the draft, `get --published` fails and says so. If only its name is new, look for it with its ID.
- Give `--published` again with a `--cursor`.

:::note[What was tried]

Every one of these lists was tried with `--published` in a real tenant on 2026-12-30, and so was `get` of rules of all four policies, an application and an application group. A new tag, application group, device group and section were only in the draft: the published lists did not have them, and `get --published` said so. **Nobody has tried** an item that is published and has another content in the draft, and `get --published` of a tag, a device group or a section that is published, because the tenant had none. Of a rule or section, `scm` stops if the answer calls itself the draft. An answer with a device group does not say its version.

:::

## Publish the draft

```sh
scm browser publish --dry-run
scm browser publish --description "Applications of the finance team"
```

**This publishes the whole draft, also what others changed and may not have finished.** All users of the browser get it. `scm` shows the changes and asks. If somebody changes the draft while the question is open, the service publishes nothing. It counts in whole seconds, so a change in the same second goes unnoticed.

- **`scm` cannot undo a publish.** To go back, change the items back and publish again: the vendor says that a published change is [reversed by publishing a new version](https://pan.dev/prisma-browser/guide/direct-actions/). So save what you are about to change first, with `export`, or with `get --output json` where there is none, as for the rules. The web interface keeps a history of the versions, and the vendor describes it only as something to look at.
- **To look first and publish later,** give `--draft-update-time` the time that `--dry-run` shows. If the draft changed since, nothing is published.
- **To publish only some changes,** name each with `--change` and its `entityId` from `pending-changes list --output json`. The others stay in the draft. The service refuses it if another change has to go along, such as a new group that a rule names.
- In a script, `--force` leaves out the question. The changes are then still shown.
- If the answer is lost, look at `pending-changes list` before you try again.

## Discard the draft

`scm browser discard` throws away **every** change in the draft, also the work of others, and nothing can bring it back. What is published stays. Changes of external dynamic lists stay in the draft. Only an administrator of the whole tenant can do it. To undo only your own change, change or delete the item again.

`scm` reads the changes once more after the question, and stops if they are others. The service has no such guard, so a change in the moment after that is lost.

## Users and devices

```sh
scm browser users list --status suspended
scm browser users get anna@example.com
scm browser devices list --os-type macOS --output json
scm browser user-groups get "Finance"
```

- **The name of a user is the email address,** also for `--name`. `--search` finds parts of it, and of the name of the person.
- A deleted user is only in the list with `--with-deleted`.
- `user-groups get` also has the members: `userIds` are their IDs, and `names` says who each one is.
- **This is data about people.** Take care who gets the output. The serial number, the MAC addresses and the IP address of a device are only in JSON.

### Suspend, sign in again, archive

```sh
scm browser users suspend anna@example.com --dry-run
scm browser users suspend anna@example.com
scm browser users resume anna@example.com
scm browser devices force-reauth tug-7
scm browser devices archive tug-7
scm browser devices unarchive tug-7
scm browser devices delete tug-7
```

- **These act at once,** on one user or device, and not in the draft.
- `suspend`, `force-reauth`, `archive` and `delete` ask first. `--force` does not ask, and `--dry-run` only says what would happen.
- The question about a user has the ID and not the email address. `users get` shows who it is.
- A suspended user can still use the browser extension and mobile devices.
- The service only says that it took an action on a user. `users get` shows the status.
- A deleted device is gone for good. `scm` refuses a suspended one, so use `devices resume` first.

### Change groups of users and devices

```sh
scm browser user-groups create --name "Finance" --user anna@example.com
scm browser user-groups update "Finance" --add-user ben@example.com --remove-user anna@example.com
scm browser device-groups update "Laptops" --name "Company laptops"
scm browser device-groups replace "Company laptops" --file laptops.json
```

- `--user` takes the email address or the ID. `--user` with `update` replaces all members, and `--add-user` and `--remove-user` change single ones.
- A user group with the provider `sso` comes from the directory, and `scm` does not change it.
- What a device must be like is in `attributes`, which only a file can have. **`replace` turns off every attribute that the file leaves out.** `import` leaves it as it is. Nobody can change the platform of a group.

## Applications

```sh
scm browser applications list --type custom
scm browser applications get "GitHub"
scm browser application-tags list --all
```

- **The list has the catalog of Palo Alto Networks too,** which was more than 70,000 applications in one tenant. `--type custom`, `private`, `non-web` or `localdesktopcustom` shows your own ones of that type.
- `get` and `--name` ask the service for the name, so they do not read the whole list. The name has to be whole, with the same capital letters.
- `--all` and `--search` without `--type` read all of it, which takes about 80 requests.

### Plugins

A plugin tells the browser how to recognize a sign-in to an application. An application has at most one, and its commands take the ID of the application:

```sh
scm browser application-plugins list
scm browser application-plugins get 0AP00000000000000000000000001 --output json
scm browser application-plugins create --file plugin.yaml
scm browser application-plugins replace 0AP00000000000000000000000001 --file plugin.yaml
```

```yaml
applicationId: 0AP00000000000000000000000001
plugin:
  events:
    - eventType: loginFail
      requestUrl: https://example.com/login
      method: POST
      statusCode: 401
```

- `replace` forgets what the file leaves out.
- The value of a header in `events` can be a token, so `scm` shows `[redacted]`. Put the value into the file again.
- **A plugin is no part of the draft:** it holds at once. The service refuses one for an application that is not published yet.

### Change applications

```sh
scm browser applications create --type custom --name "Manifest" --url manifest.example.com
scm browser applications update "Manifest" --add-url docs.example.com --add-tag cargo
scm browser applications update "GitHub" --classification Sanctioned
scm browser application-groups update "Office tools" --add-application "GitHub"
```

| Type | What a new one needs |
|---|---|
| `custom` | `--url` |
| `private` | `--url`, `--primary-url` and `--route-to-prisma` |
| `non-web` | `--address`, `--protocol` and `--port` |
| `localdesktopcustom` | `executables` in a file |

- **The service brings a URL into a form of its own.** `manifest.example.com` of a custom application becomes `*://manifest.example.com/*`. `--remove-url` takes it as `get` shows it. To replace a URL by one that differs only in such a form, or in `www.`, use `--add-url` first and `--remove-url` in a second command.
- **Strict URLs:** in a file, a URL can also be `{"url": "...", "strict_mode": true}`. The service then refuses it if it would have to change it. It never shows `strict_mode`, so `get` and `export` cannot say it.
- **Of an application of the catalog,** only the classification and the tags can be changed. It cannot be deleted.
- **`export` has only your own applications** and not the catalog. `import` takes only those too.
- A tag that an application still has cannot be deleted.

## Policies

Each of the four policies has its rules and its sections:

```sh
scm browser policy access-and-data-rules list --mode active
scm browser policy security-rules get "Block old versions" --output json
scm browser policy sign-in-sections list
```

- `list` has the rules in their order, without what each one says. `get --output json` has all of a rule.
- The value of a custom HTTP header can be a secret, so `scm` shows `[redacted]` in its place.

## IDs and names

A rule, a group and an application name other items by their IDs, and so does JSON here. `names` beside them says what each ID stands for:

```json
{
  "name": "Office tools",
  "applications": ["0AP00000000000000000000000001"],
  "names": {"0AP00000000000000000000000001": "GitHub"}
}
```

An ID has 29 capital letters and digits. With one, `scm` reads only that item. The service answers with HTTP 400 for an ID that it does not know, so `scm` says that there is no such item.

## Requests, screenshots and recordings

```sh
scm browser user-requests list --status Pending
scm browser screenshots list --user anna@example.com \
  --start 2026-12-01T00:00:00Z --end 2026-12-02T00:00:00Z
```

- `screenshots list` and `recordings list` need the user and both times. With `--cursor`, give the same ones again.
- They say when and on which device something was recorded. `scm` cannot download a picture or a recording.
- A recording can be missing for up to an hour after its start.

### Answer a request

```sh
scm browser user-requests approve 0RQ00000000000000000000000001 --duration 4h --comment "Until noon"
scm browser user-requests decline 0RQ00000000000000000000000001 --comment "Not from this device"
scm browser user-requests revoke 0RQ00000000000000000000000001
```

- `--duration` is `Once`, `10m`, `1h`, `4h`, `9h`, `12h`, `24h`, `3d`, `7d`, `14d`, `30d`, `60d` or `90d`.
- An approval holds for all applications of the rule that stopped the user, not only for the page.
- `decline` and `revoke` ask first. `scm` then reads the request again, and fails if it is not what you asked for.
- If you approve a request again and the service shows no change, `approve` fails, because the old approval may still hold.

## Connections to other services

`scm browser cloud-storage list` shows where the browser can save files, and `scm browser idp-application-sync list` the identity providers from which it takes applications. The service tries each connection for these commands, so they can take a while. Neither shows credentials.

```sh
scm browser cloud-storage create --name "Team drive" --type microsoft \
  --microsoft-tenant-id <id> --microsoft-client-id <id> --client-secret-stdin
scm browser cloud-storage update "Team drive" --client-secret-file secret.txt
scm browser cloud-storage delete "Team drive"
```

- `--type google` needs `--google-email` and `--service-account-key-stdin` or `--service-account-key-file`.
- `create --file` refuses a field that `scm` does not know.
- The service tries the credentials before it saves them. If the provider refuses them, nothing changes.
- `update` is for new credentials, and needs the secret or the key every time. The name and the type cannot change.
- A storage that a rule still uses cannot be deleted.

## Terraform

```sh
scm browser export-terraform --to-file import.tf
scm browser export-terraform --resource-type pb_security_rule --without-baseline-rules
```

This writes one `import` block for each item of the draft, with its ID and nothing else. **It is no backup.** `terraform plan -generate-config-out=generated.tf` then asks the service for the rest. If the whole text is too large for the service, ask for one type at a time.

## From prisma-airs-cli

[The migration page](migration.md#prisma-access-browser) has the new form of each command and flag. The error for an old command has it too.

## Changing a policy

Every change goes to the draft. `scm` reads the rule again after it, and fails if something that you asked for is not there.

A new rule goes to the **top**, before every other one. So create it with the mode `disabled`, put it in its place, and turn it on then:

```sh
scm browser policy security-rules get "Kiosks" --output json > rule.json
# change the name and the mode in rule.json
scm browser policy security-rules create --file rule.json
scm browser policy security-rules move "Harbour kiosks" --after "Kiosks"
scm browser policy security-rules update "Harbour kiosks" --mode active
```

`get` hides the value of a custom HTTP header, so put that in again. A sign-in rule needs no file:

```sh
scm browser policy sign-in-rules create --name "No guests" --mode disabled --action block
```

To change what a rule says, give `update` a file with only what changes. A list takes the place of the whole list, null takes a control away, and the rest stays:

```json
{"controls": {"cast": {"action": "block"}, "browserHistory": null}}
```

```sh
scm browser policy security-rules update "Harbour kiosks" --file change.json --dry-run
```

- **A setting that does not go with a new value,** such as `userPrompt` of `access` with the action `allow`, needs null in the same file: `{"access": {"action": "allow", "userPrompt": null}}`. In `tracking`, null alone is refused.
- **`{"dlp": {"profileId": null}}`** takes the DLP profile away. With another profile, the service sets `detectionConfidence` anew, unless the file has it.
- **Controls from a control set** cannot be changed with `scm`, because other rules can share them. `get --output json` shows such a set as `controlSet`.
- **`move`** needs `--top`, `--bottom`, `--before` or `--after`. With `--top` and `--bottom` a rule leaves its section, unless `--section-id` names one. `sections list` shows the IDs. With `--before` and `--after` it goes into the section of the other rule.
- **A rule for `customization` cannot have `customHttpHeader` or `userAgent`,** although the default rule shows them. The service moved them to the rules for access and data. So take both out of a file that `get` printed.
- **The default rule** stays the last one. It cannot be deleted or moved, and keeps its name, description, mode and scope.
- **`delete` of a section** leaves its rules, which are then in no section.
- There is no `export` and no `import` of rules, because a file has neither their order nor their sections.

## Pictures and other files for a rule

Some controls of `policy customization-rules` need a file, such as a logo. `assets create` sends it and shows its ID, which goes into the rule. **Keep the ID:** the service cannot show or delete the file.

```sh
scm browser assets create --kind company-logo --file logo.png
```

The kinds are `background-image`, `browser-icon`, `company-logo`, `eula`, `pac-file` and `web-app-icon`. [Help](commands/browser.md) says for each which files it can be and where the ID goes.
