---
title: Prisma Access Browser
description: How to look at the users, devices, applications, policies and pending changes of Prisma Access Browser with scm browser.
---

# Prisma Access Browser

`scm browser` shows how Prisma Access Browser is set up and who uses it. `scm seb` is the short name.

- **Users** and **devices** are those that signed in with the browser. **User groups** and **device groups** put them together.
- **Applications** are what people open in it, with **groups**, **tags** and **categories**.
- Four **policies** have rules, and sections that group the rules: access and data, customization, security and sign-in.
- **User requests** are what people asked to be let through. **Screenshots** and **recordings** say when the browser recorded something.
- **Pending changes** are in the draft and not published.

It uses the [registered tenant](tenants.md) that is selected, or the one that `--tenant` names. Every flag is in the [command reference](commands/browser.md).

:::note[Only reading]

So far there are only `list` and `get`. Nothing here can change, publish or discard anything yet.

Every command and every filter was tried with a real tenant on 2026-12-28. It had users, applications, application groups and rules, and none of the rest. So what `scm` says about devices, groups of users and devices, tags, user requests, screenshots, recordings, cloud storage, IdP application sync, sections and pending changes comes from the documents of the vendor.

:::

## Long lists

`list` shows 100 items, and `--all` shows every one. If `--limit` ends a list, a message can name the `--cursor` that goes on with it. **Give the same filters again with it:** nobody knows whether the service remembers them.

```sh
scm browser applications list --type custom --cursor <cursor>
```

## The draft

Every change of the configuration first goes to a draft, which the whole tenant shares, and people get it when somebody publishes the draft. `scm` shows the draft. So a rule in `list` can be one that nobody has yet.

```sh
scm browser pending-changes list
scm browser pending-changes list --type securityRule --changed-by me
```

`pending-changes list` shows what is in the draft and not published, also what others changed. A tenant that has no draft gets an error that says so.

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

## Applications

```sh
scm browser applications list --type custom
scm browser applications get "GitHub"
scm browser application-tags list --all
```

- **The list has the catalog of Palo Alto Networks too,** which was more than 70,000 applications in one tenant. `--type custom`, `private`, `non-web` or `localdesktopcustom` shows your own ones of that type.
- `get` and `--name` ask the service for the name, so they do not read the whole list. The name has to be whole, with the same capital letters.
- `--all` and `--search` without `--type` read all of it, which takes about 80 requests.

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

## Connections to other services

`scm browser cloud-storage list` shows where the browser can save files, and `scm browser idp-application-sync list` the identity providers from which it takes applications. The service tries each connection for these commands, so they can take a while. Neither shows credentials.

## From prisma-airs-cli

[The migration page](migration.md#prisma-access-browser) has the new form of each command and flag. The error for an old command has it too, and says if the new one is still to come.
