# 4. When something fails

This page is for the moment after `error:`. It says what the messages mean and what to do first. How a command should
look is in [Using scm](03-using-scm.md).

State: 2027-01-02. The messages are from the code, mostly from
[`error.rs`](../../crates/scm-cli/src/error.rs), and most were produced with the real program and a made-up server.
"Seen" means: on the one real tenant that was used in December 2026.

## First look

1. **Read the exit code.** `2` means that you typed something wrongly. `1` means that it could not be done.
2. **Read the whole error line.** It often has the next command in it, ready to copy.
3. **Look for these words:** `nothing changed`, `nothing was pushed`, `may already have acted`, `do not push again`.
   They say whether you may simply try again.
4. **Run `scm doctor`** if the error is about signing in or reaching the service.

| Exit code | Meaning | What to do |
|---|---|---|
| `0` | Success | |
| `1` | It could not be done | Read the error. Something may have changed |
| `2` | Typed wrongly, an old wording, or not available yet | Read `--help`. Nothing changed |
| `130` | Stopped with Ctrl-C (SIGINT) | The service may go on, for example with a push |
| `143` | Stopped by SIGTERM, for example by a CI system | The same |
| `129`, `131` | Terminal closed (SIGHUP), or Ctrl-\ (SIGQUIT) | The same |

Exit code 1 is also used where nothing broke: a check of `doctor` failed, some items of an `import` failed, a prompt was
blocked with `--fail-on-block`, or you answered no. In the first three cases the report is on standard output.

An error is always one line that begins with `error:`, on standard error. Only errors with exit code 2 can have more
lines. If you typed a word or a flag wrongly, `scm` does not repeat it, because it could be a secret. A command that it
suggests can have the name of your tenant or the ID of a job in it.

## What `doctor` checks

`scm doctor` makes five checks and changes nothing. A check is `skipped` if it needs one that failed, so begin with the
first `failed`. `configuration` looks at the files of all tenants: if only another tenant has a bad file, the checks
after it still run. It asks each address once and waits up to 15 seconds. The code is in
[`doctor.rs`](../../crates/scm-cli/src/doctor.rs).

| Check | It is `ok` if | If it failed |
|---|---|---|
| `version` | Always. It only shows the version | |
| `configuration` | The folder `scm-cli` exists, and only you can open it and its files | `does not exist`: run `scm tenant add`. `must belong to you and be closed to others (mode 0600)`: run `chmod 600` on the file that is named, or `chmod 700` on a folder |
| `tenant` | A tenant is selected or named, and its file is valid | `no tenant is selected`: run `scm tenant use <name>`. A setting in the file is wrong: the error names it, never its value |
| `token` | The token endpoint gives an access token | See the next table |
| `api` | The API answers a harmless question | See the next table |

| Detail of `token` or `api` | Meaning | First step |
|---|---|---|
| `the service refused the client ID, the client secret or the TSG ID (HTTP 401)`, or `(HTTP 400)` | One of the three is wrong. `doctor` cannot say which | `scm tenant update lab --client-secret-prompt`, and compare the IDs with `scm tenant get lab` |
| `the service does not let this service account sign in to the tenant (HTTP 403)` | The account is not for this tenant | Ask who manages the tenant |
| `the service could not be reached` | No connection, a wrong name, or a certificate that is not trusted. `scm` does not say which | Check the address, the network and `HTTPS_PROXY` |
| `the service accepted the credentials, but they are not allowed to do this (HTTP 403)` | You can sign in, but have no access here | Ask for a role |
| `the service did not accept the credentials (HTTP 401)` at `api` | The access token is not known there | Check that the token and SASE endpoints belong together |
| `the service returned an error (HTTP 404)` or `(HTTP 405)` | Probably a wrong endpoint | `scm tenant update lab --reset sase-endpoint`, or `token-endpoint` |
| `the service sent a redirect, which scm does not follow` | Also a wrong endpoint, or a login page of a proxy | Check the endpoint and the network |
| `a proxy would receive the credentials for http://127.0.0.1:8080 unencrypted; add 127.0.0.1 to NO_PROXY` | An `http` address on this machine would go through your proxy | Do what it says |
| `HTTPS cannot be set up` | The machine has no root certificates | Install them, or check `SSL_CERT_FILE` and `SSL_CERT_DIR` |

**All five are `ok`, but a command still fails?** `doctor` asks only the token and SASE endpoints. The Strata, apps,
DLP, scanner and inference endpoints, and the role for the thing that you want to do, are not checked. The keys of the
scanner and of inference are not checked either.

## Errors before anything is changed

### Exit code 2: the command is wrong

| Message | Meaning | First step |
|---|---|---|
| `unknown command`, often with ``did you mean `addresses`?`` | No such word in this place | `--help` one level higher |
| `unexpected argument` | No such flag for this command | `--help` of this command |
| `` `--rulebase <RULEBASE>` is required`` | A flag is missing | Add it |
| `` `<--folder <FOLDER>\|--snippet <SNIPPET>\|--device <DEVICE>>` is required`` | You did not say where | Give exactly one of them |
| ``invalid or missing value for `--rulebase <RULEBASE>` `` | A wrong value. The accepted ones follow | Choose one |
| `` `--name <NAME>` is given more than once or cannot be used with the other arguments`` | Two flags exclude each other, often a flag and `--file` | Put everything into the file |
| `` `--folder`, `--snippet` or `--device` is required to find an item by its name`` | A name alone is not enough | Add the folder, or give the ID |
| `nothing to change; give at least one field` | `update` without a change | |
| ``only `scm firewalls` has this: use `scm firewalls setup devices` `` | The other domain has it | Use that command |
| `` `…` from prisma-airs-cli is now `…` `` | [An old wording](#old-wordings-of-prisma-airs-cli) | Use the new one |

### Exit code 1: this machine

| Message | Meaning | First step |
|---|---|---|
| `no tenant is registered` | Nothing is set up here | `scm tenant add` |
| `no tenant is selected` | You removed the selected one | `scm tenant use <name>` |
| `there is no registered tenant with that name or TSG ID; registered: lab, prod` | A typo in `--tenant` | Take one of the list |
| `cannot read the registered tenants: …` | A file is open to others, a link, or not valid | Correct the file that is named |
| `another scm is changing the registered tenants; try again` | Two at the same time | Try again |
| `this needs a confirmation and there is no terminal to ask on` | A script without `--force` | Add `--force` if you are sure. Nothing changed |
| `a secret is needed and there is no terminal to ask on` | The same for a secret | Use `--client-secret-stdin` or `-file` |
| `not confirmed; nothing changed` | You answered no | |
| `this command needs a region, and the registered tenant has none` | `incidents`, `insights` and `ztna` need one | `scm tenant update lab --region americas` |
| `the registered tenant has no API key or token for the scanner` | A scan needs its own key | `scm tenant update lab --scanner-api-key-prompt` |
| `cannot write a debug trace` | The folder for traces is not usable. The command did not run | Correct the folder that is named |

### Exit code 1: the file

| Message | Meaning | First step |
|---|---|---|
| `the definition file has the same field twice at line 2, column 1` | A typo in the YAML | Correct that line |
| `the definition file is not valid YAML or JSON` | The same | Correct it |
| `it names another container than the command` | The file says `Texas`, you said `Ohio` | Add `--retarget`, or leave out `--folder` |
| `it does not say where it lives` | No folder in the file or in the command | Add `--folder` |
| `it names a snippet and a folder` | A new item can have only one place | Give `--snippet`, or remove one |
| `` `bind_password` is `[redacted]` `` | An export has no secrets | Put the secret in, or remove the field |
| ``this change would lose `…`, a secret that the service does not give back`` | The new definition lacks a secret | Put it in, or `null` if it is to go |
| ``this change has another address, connection or protection than `…` was given for`` | `scm` sends no stored secret to a new address, or over a connection that is protected in another way. A key of OSPFv3 needs the same `spi` and algorithm | Give the secret again. [Items with a secret](03-using-scm.md#items-with-a-secret) |
| ``… begins with `-AQ==`, as the service shows a secret that it has encrypted`` | You gave the encrypted text | Give the secret itself, or leave it out to keep the one that is there |
| `` `description` cannot be set: the service drops it without an error`` | Regions, HTTP profiles and logical routers have no description | Take it out of the file |
| `the definition does not have the fields and types that the service takes` | A field is wrong or has the wrong type | Compare with `get --output json` |
| `another item in the file has the same name` | Two folders in one file, often with `--retarget` | Rename or remove one |
| ``must be text; put it in quotes`` | YAML read `443` as a number | Write `"443"` |

If the text has `nothing was imported`, the whole file was refused before the first change. With `--if-exists fail` that
is so if something in it is there already: `skip` imports the rest.

## The item was not found

| Message | Meaning | First step |
|---|---|---|
| ``there is no address with that name or ID; check `--folder` too`` | No such item. The service may say the same for a folder that does not exist | `scm firewalls setup folders list --all` |
| `no tag with that name or ID lives in the container given; there is one in the folder All` | It is [inherited](03-using-scm.md#inherited-items) | Name the folder where it lives |
| `2 items match, so give an ID …` | The name is not unique | Take the ID from the list |
| `… so scm takes it for one that the service made itself, and only shows it` | An item of the vendor | It cannot be changed here |
| `… is not in the list of the rulebase pre` | The rule is in `post` | Use the other `--rulebase` |

## Errors of the service

A message has the kind of failure and the HTTP status. A reason follows only if it is one of the fixed texts that the
vendor documents, and a code only if it looks like one:

```text
error: the service returned an error (HTTP 400): Object Not Present; its code is E005
```

`scm` leaves out all other text of the service, because it could quote your configuration. So an error without a reason
does not mean that the service gave none. The web interface may tell you more.

| Status | Text of `scm` | What it can mean | First step |
|---|---|---|---|
| 400 | `the service returned an error` | The definition is not right for the service, or it names something that is not there | Look at the names, then see the list below |
| 401 | `the service did not accept the credentials` | The token was refused. For ZTNA Connector and ADEM also: no license | `scm doctor` |
| 403 | `the service accepted the credentials, but they are not allowed to do this` | The service account lacks a role. For Enterprise DLP and AgentGuard, the tenant may not have the product | Ask for the role, or look at the license. Repeating does not help |
| 404 | `the service returned an error` | Not there, a wrong endpoint, or the product is not enabled for the tenant | Look with `list` |
| 409 | `the service returned an error` | A conflict: something still uses the item, or it exists already | Find out who uses it |
| 424 | `the service returned an error` | Seen for ZTNA Connector: most likely no license. The message says so | Look at the license |
| 429 | `the service returned an error` | Too many requests | Wait, then run it again |
| 500 | `the service returned an error` | The service itself failed, or does not like the request | Look what is there, then try once more |
| 502, 503, 504 | `the service returned an error` | Not available now | Try later. After a change, look first what is there |

**What `scm` repeats by itself:** only reads. This was counted with a made-up server:

| Answer | A `list` was sent | A `create` was sent |
|---|---|---|
| 429, 503 | 3 times | Once |
| 502, 504 | 3 times | Not counted |
| 401, 403 | 2 times, the second after a new sign-in | Once |
| 500 | Once | Once |
| 400, 404, 408, 409, 424 | Once | Not counted |

After a `create` with 500 or 503, the error ends with `the service may already have acted on it`: see
[The answer was lost](#the-answer-was-lost).

### Refusals that were seen

| What was done | Answer | What helped, or is known |
|---|---|---|
| An address with a tag, or a rule with an address, that is not there | 400 | Create the named thing first |
| `update --description ""` | 400 | `replace` with a file without the field |
| Push of a new folder without a firewall below it | 400, code `API_I00013` | Push a folder that has one. The cause is likely, not proven |
| NAT rule with `any` in `to` | 400. `any` in `from` alone was taken | Name a zone that has layer 3 interfaces |
| External dynamic list with `auth` but without `certificate_profile` | 400 | Add it |
| `list` and `create` of quarantined devices | 400 | Nothing. Most likely the service itself |
| `sase adem route-hops` | 400 | Nothing is known |
| Deleting an item that another one uses | 409 | Change or delete the other one first |
| A new folder directly below `All` | 500 | One below `ngfw-shared` worked |
| Every list of `sase ztna` | 424 | Most likely no license |
| Everything of AgentGuard | 403 | The account may have no role for it |
| Deleting a folder with another folder below it | 200, but the folder is still there. `scm` looks, and ends with exit code 1 and `nothing was deleted` | Delete the folders below it first |
| `update` of an agent profile of mobile users | 400, for more than two options in `gp_app_config` | `replace` with at most two. **That sets all other options to their default** |
| Putting a rule right before or after the place of a snippet | 400, so `scm` refuses it and does not send the move | Another place for `move` |

Sources: [Shared configuration](../../docs-site/docs/shared-configuration.md),
[Security rules](../../docs-site/docs/security-rules.md), [Mobile users](../../docs-site/docs/mobile-agent.md), [Alerts and reports](../../docs-site/docs/insights.md),
[ZTNA Connector](../../docs-site/docs/ztna.md) and [Supply chain](../../docs-site/docs/supplychain.md).

### Codes of the AI Gateway

| Code | Meaning that is known |
|---|---|
| `AB03` with 403 | The service account lacks a grant: on the workspace, or at the root of the tenant. For a new provider also: the workspace may not use the integration |
| `AB01` with 400, new or changed integration or MCP integration | The host is not on the egress allowlist, where a private IP address needs its port, no credential was given, or the host is unsafe |
| `AB01` with 400, config | A target names a provider that is not in the workspace |

### Other errors on the way

| Message | Meaning |
|---|---|
| `the service could not be reached` | No connection, or it broke |
| `the request took too long` | More than 60 seconds for one operation with its repeats. Getting an access token has 30 seconds, and large files have more |
| ``the service sent a response scm does not understand …: `data.0.status` is missing or not what scm expects`` | The answer has another form than the SDK knows. This is a bug of `scm`, of the SDK or of the service. [Report it](#report-a-problem) with that place |
| `the service sent fewer different items than it announced` | A list was not complete, so `scm` shows nothing. Try again |

## Some items of an import failed

With `--output table`, the report looks like this:

```text
Item  Result     Detail
web   unchanged  -
a1    failed     the service returned an error (HTTP 400): Object Not Present; its code is E005
error: 1 of 2 items failed
```

The other items are done. Correct the cause and run the same command again: what is done is then `unchanged`. Only an
item with a secret can be `updated` again, because `scm` cannot always compare it. After `--if-exists fail`, use
`--if-exists skip` the second time, because `fail` would stop at what is done. That is then `skipped`.

`workflows deploy` stops after the first file with a failure and pushes nothing. Items that it did not reach are
`not tried`.

## Pushes and their jobs

A push has one job that commits, and jobs below it that deliver. So there are several ends. The code is in
[`commit.rs`](../../crates/scm-cli/src/shared/commit.rs) and [`jobs.rs`](../../crates/scm-cli/src/shared/jobs.rs).

| The message has | Is it live? | What to do |
|---|---|---|
| `the job 1234 and the 1 job below it have ended with OK` (exit code 0) | Yes, it was delivered | Look at the result |
| `the job 1234 has ended with OK; no job is below it` (exit code 0) | It was committed, but `scm` saw no job that delivers it | Look at the result in the web interface |
| `the job 1234 has ended with the result FAIL` | Most likely not. The job that commits has failed itself, and `scm` did not look for jobs below it | Run the `jobs get` command in the message, correct the cause, and look at the result in the web interface before you push again |
| `nothing was pushed` | No. Nothing happened | Correct the cause, then push again |
| `was committed, but not delivered by every job below it` | **Not everywhere** | See below |
| `the service may have pushed` | **Nobody knows** | [Look first](#the-answer-was-lost) |
| `it is not finished after 600 seconds` | Not known yet. It goes on | Run the `jobs wait` command in the message |

### Committed, but not delivered

```text
error: the job 1234 was committed, but not delivered by every job below it: 1235 (fw-dallas-1) with the status PUSHFAIL and the result FAIL; `scm firewalls jobs get 1235 --tenant lab` shows why
```

1. Run the command in the message. The reason should be in `errors` of `Details`. It is not in the error itself, because
   it can quote your configuration.
2. Correct the cause.
3. Look at the result in the web interface before you push again. Whether a second push delivers what is committed
   already is not known.

It was seen twice. `Service Connections` was pushed, but the tenant had no service connection. And a firewall refused a
NAT rule whose zone had no kind (`of type unknown`). After the rule and the zone were deleted, the next push was
delivered. **What was committed stays committed,** also if its delivery failed.

### The words of a job

| Status and result | Meaning |
|---|---|
| `FIN` with `OK` | Ended well |
| `FIN` with anything else | Ended, not well |
| `PUSHFAIL`, or result `FAIL` | Failed |
| `ACT`, `PEND`, `PUSHSENT` and others | Not ended. The exact meaning is not known, so `scm` shows them as they came |

Exit code 1 of `jobs wait` can also mean "not finished yet". Then the message says
`this does not mean that it failed`. Ctrl-C stops only the waiting, with exit code 130:

```text
error: interrupted: the waiting was stopped: the job 1234 has the status ACT; what still runs goes on in the service, so do not push again: `scm firewalls jobs wait 1234 --tenant lab` waits for it
```

## The answer was lost

Sometimes the request went out and no answer came back, or one such as HTTP 500 or 503. Then nobody knows whether it was
done:

```text
error: the service could not be reached; the service may already have acted on it
```

`scm` does not repeat such a request. Do this:

1. **Do not run the command again yet.** You could get two items or two pushes.
2. **Look what is there.**

   | It was | Look with |
   |---|---|
   | `create`, `update`, `delete` | `list --name <name>` or `get <name>` |
   | `commit` | `scm firewalls jobs list --all`. Look at the start time and the user. The job has the description of its push: the table does not show it, `--output json` does |
   | A scan | Nothing. A new scan is a second scan |
   | A question to a firewall (`operations device`) | Nothing. Ask again: it changes nothing |

3. **Then decide.** Run it again only if your change was not made. A new job can appear late, so look for a push more than
   once.

**If the request made a secret,** such as a new API key, the message adds that the secret is lost. The item may exist
without anybody knowing its secret. Find it and delete it or give it a new secret.

A `list` or a `get` never says this, because it changes nothing. A question to a live firewall (`operations device`) can,
because it starts a job. It changes nothing either, so ask again, as the message says.

## A scan without a verdict

| Message | Meaning |
|---|---|
| `the scanner blocked what was scanned` | Only with `--fail-on-block`. The verdict is `block`, and the answer is on standard output |
| `the scan has no clear verdict, so do not take it as allowed: a check timed out` | Something was not checked. Treat it as not allowed |
| `the scan failed: the scanner did not accept the scanner API key or token` | Correct the key with `scm tenant update` |
| `the scan failed: …; nobody knows whether it was scanned, and scm does not repeat it` | The answer was lost |

For the last three, standard output is empty.

## Make and read a debug trace

`--debug` writes which requests were made, and never what was in them:

```sh
scm firewalls objects tags list --folder Texas --debug
```

```text
debug trace: /home/you/.local/state/scm-cli/traces/20261227T194611Z-3786328.jsonl
```

Each line is one JSON object. This one is a `list` that worked. The numbers and
hosts are examples, and the field `time` is left out:

```json
{"command":"scm firewalls objects tags list","event":"start","version":"0.1.0"}
{"body_bytes":55,"event":"request","host":"auth.apps.paloaltonetworks.com","method":"POST","operation":"oauth.token","path":"/oauth2/access_token","port":443,"request":1}
{"event":"response","milliseconds":310,"request":1,"status":200}
{"body_bytes":0,"event":"request","host":"api.strata.paloaltonetworks.com","method":"GET","operation":"strata.objects.tags.list","path":"/config/objects/v1/tags","port":443,"request":2}
{"event":"response","milliseconds":420,"request":2,"status":200}
{"event":"end","exit_code":0}
```

How to read it:

- `request` numbers join a request with its `response`. If no answer came, there is a `failure` in its place, or
  `cancelled` if the request was given up.
- `host` says which endpoint was asked. A wrong one is visible at once.
- `operation` is the name of the call in the SDK. It leads you to the code: see [The code](05-the-code.md).
- The same `operation` several times is a repeat, or the next page of a list.

What to know before you share one:

- It has no query, no header, no body and no flags that you typed. The folder `Texas` is not in it.
- **It can still name things.** Paths have IDs and sometimes names, and the host is there. Read it first.
- Only you can read the file. `scm` never deletes traces, so remove old ones.
- `--quiet` hides the path, but the file is written all the same.

## Report a problem

| You found | Report it |
|---|---|
| A mistake, or something that is missing | In the [issues on GitHub](https://github.com/cdot65/scm-cli-rs/issues). With an account on Forgejo, [there](https://git.cdot.io/cdot.io/scm-cli-rs/issues), where the work is |
| A vulnerability, such as a secret in an output | **Not in an issue.** [Privately on GitHub](https://github.com/cdot65/scm-cli-rs/security/advisories/new), where only the maintainer sees it |

Give the command without private names, what you expected, the exit code, the error line, `scm --version` and your system.
A trace helps if you have read it.

**An issue on GitHub is public.** Take out secrets, and the names, IDs and addresses of your tenant.
[Contributing](../../docs-site/docs/contributing.md) says the same for those who do not read this guide.

## Old wordings of prisma-airs-cli

If you type an old command that has another name now, `scm` stops with exit code 2 and names the new one. If there is no
new one, it says why. Nothing is sent.

```text
$ scm strata objects addresses backup
error: `strata objects addresses backup` from prisma-airs-cli is now `scm firewalls objects addresses export` or `scm sase objects addresses export`
Migration guide: https://cdot65.github.io/scm-cli-rs/migration
```

| Old | New |
|---|---|
| `strata …` | `scm firewalls …` or `scm sase …` |
| `… backup` | `export` |
| `… load`, or `… restore` in `airs` | `import` |
| `tenant switch lab` | `scm tenant use lab` |
| `runtime bulk-scan` | `scm airs runtime scan-batches start` |
| `workflows strata-deploy` | `scm workflows deploy`, with other flags |
| `runtime dlp patterns`, `runtime dlp dictionaries` | `scm dlp data-patterns`, `scm dlp dictionaries` |
| `runtime dlp profiles` | `scm dlp data-profiles` |
| The other groups of `runtime dlp` | `scm dlp` with the same name, such as `scm dlp ocr`. Only `legacy-incidents` is now `scm dlp incidents` |
| `browser config pending-changes` | `scm browser pending-changes list` |
| The other groups of `browser` | `scm browser` with the same name, for most. The error names the new form |
| `scm show …`, `scm set …` | Commands no longer start with a verb |

- **A few old flags still work but mean something else.** No error can tell you. They are listed in
  [Same flag, other meaning](../../docs-site/docs/migration.md#same-flag-other-meaning).
- **Old backup files do not work.** Make a new export with `scm`.

## Never do this

1. **Never push again after a push whose end you do not know.** Look at `jobs list --all` first.
2. **Never use `--admin all` without asking the others.** It also pushes what they have not finished.
3. **Never use `--force` to get rid of a question that you did not read.** For `delete` and `commit` it is the last
   check.
4. **Never put a secret into a command, a ticket or Git.** Not in an argument, and not the file of a tenant or an import
   file with secrets.
5. **Never take an unclear scan as allowed,** and never give somebody else's prompt as an argument.
6. **Never change `All`, a shared snippet or a folder of Prisma Access to try something out.** Use a test folder or a
   snippet of your own.
7. **Never delete and recreate an item to repair an error** before you know who uses it.
8. **Never loosen the rights of the files** of `scm`, for example with `chmod 644`. `scm` then refuses them.
9. **Never edit a saved scan batch** in `~/.local/state/scm-cli/scan-batches`. Nothing else knows which prompts were
   sent.
10. **Never trust only the exit code of a pipe.** Use `set -o pipefail`.

What went wrong in the project itself, and what is still open, is in
[Mistakes and open points](09-mistakes-and-open-points.md).
