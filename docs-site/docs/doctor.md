---
title: Check your setup
description: How to find out why scm cannot reach a tenant.
---

# Check your setup

`scm doctor` checks that this machine can use the selected [registered tenant](tenants.md), or the one that `--tenant` names:

```sh
scm doctor
scm doctor --tenant lab --output json
```

It changes nothing. It signs in and makes one read request, and contacts only the tenant's own token and SASE endpoints.

## What it checks

| Check | What it looks at |
|---|---|
| `version` | Shows the version of `scm`. It does not look for a newer one |
| `configuration` | The `scm-cli` folder exists, and only you can open it and its files |
| `tenant` | There is a tenant to use, and its file is valid |
| `token` | The token endpoint gives an access token |
| `api` | The API answers a request for the tenants that the service account can see |

Each check is `ok`, `failed` or `skipped`. A check is skipped if one that it needs failed, so start with the first `failed` one. The exit code is 1 if any check failed, and the report is on standard output in that case too.

## What a failure means

| Detail | What to do |
|---|---|
| The folder does not exist, or no tenant is registered | Run `scm tenant add`, or [copy the tenants of prisma-airs-cli](migration.md#registered-tenants) |
| Must be closed to others | `chmod 700` the folder or `chmod 600` the file that is named. `scm` never does this for you |
| The service refused the client ID, the client secret or the TSG ID | Correct them with `scm tenant update` |
| The service could not be reached | Check the endpoint in `scm tenant get`, the network, and `HTTPS_PROXY` if you use a proxy. `scm` does not say whether the name, the connection or the certificate was the problem |
| A proxy would receive the credentials unencrypted | The endpoint is an `http` address on this machine, but your proxy settings apply to it. Add the address to `NO_PROXY` |
| HTTPS cannot be set up | If `SSL_CERT_FILE` or `SSL_CERT_DIR` is set, check it, because it replaces the certificates of the system. macOS ignores both and uses its Keychain. Otherwise install your system's root certificates (often the package `ca-certificates`), or set `SSL_CERT_FILE` to a file with them |
| The service did not accept the credentials (HTTP 401) | You can sign in, but the API does not know the access token. Check that the token and SASE endpoints belong together |
| The credentials are not allowed to do this (HTTP 403) | You can sign in, but the service account has no access here. Ask who manages the tenant |
| The service sent a redirect | Check the endpoint. `scm` does not follow redirects, so that credentials never go to another host |
| The service returned an error (HTTP 404 or 405) | The endpoint is probably wrong. Compare it with the [defaults](tenants.md), and correct it with `scm tenant update`. The token endpoint is a whole URL, with its path |
| The service returned another error, or the request took too long | Try again later. `scm doctor` tries once and waits up to 15 seconds for each answer |

For a bug report, add `--debug`: it writes a trace of the requests without their contents and prints where it is.
