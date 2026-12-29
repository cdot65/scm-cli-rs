---
title: Mobile users
description: How to look at and change the profiles, settings and locations of mobile users with scm sase mobile-agent.
---

# Mobile users

`scm sase mobile-agent` is about the users who reach Prisma Access with the GlobalProtect agent. Firewalls have none of it, so `scm firewalls` does not have these commands. The [command reference](commands/sase.md#scm-sase-mobile-agent) has every flag.

:::note[What works today]

| Resource | What it is | Commands |
|---|---|---|
| `forwarding-profiles` | Which traffic goes through the tunnel, through a proxy or directly | `list`, `get`, `create`, `update`, `replace`, `delete`, `export`, `import` |
| `forwarding-destinations` | Destinations that their rules name | the same |
| `forwarding-source-apps` | Applications that their rules name | the same |
| `forwarding-user-locations` | Where a user is, for their rules | the same |
| `forwarding-proxies` | Regional and custom proxies that their rules name | the same |
| `tunnel-profiles` | Which users get which tunnel, and what goes through it | the same |
| `agent-profiles` | How the agent behaves, with its two passwords | the same |
| `auth-settings` | How users sign in, in the order of the list | the same, and `move` |
| `global-settings` | The version of the agent and the manual gateways | `get`, `update`, `replace`, `export`, `import` |
| `infrastructure-settings` | The portal, address pools and DNS, by name | `get`, `create`, `update`, `replace`, `delete` |
| `locations` | Where users can connect | `get`, `replace`, `export`, `import` |
| `enablement` | Whether the tenant has mobile users at all | `get`, `enable` |
| `agent-versions` | Versions of the agent | `list`, `get` |

**Not everything was tried.** On 2026-12-26, destinations, source applications, user locations, proxies, forwarding, tunnel and agent profiles and authentication settings were created, changed and deleted with one real tenant. Nobody has tried to turn on mobile users or to change the settings of the whole tenant, and there was no set of `infrastructure-settings` to read. `locations` was answered with HTTP 500.

:::

:::warning[A change can send traffic another way]

These profiles decide which traffic of mobile users goes through the tunnel. A wrong one can cut users off, or let their traffic go around Prisma Access. The settings and locations are for all mobile users of the tenant. Look with `--dry-run` first. Only `delete`, `enablement enable` and a change of `locations` that takes one away ask before they act; `--force` leaves out the question.

What you change does nothing before it is pushed, with [`scm sase commit`](shared-configuration.md#push-the-changes). Each change says so.

:::

Everything here is in the folder `Mobile Users`, the only one that the service takes, so no command has a `--folder`. If the service lists an item from another folder or a snippet, or one without an ID, `scm` shows it, does not change it, and leaves it out of an export. Only `list` shows one without an ID: `get` of it is an error. Source applications and proxies are an exception: one without an ID makes their whole list fail.

## Forwarding profiles

```sh
scm sase mobile-agent forwarding-profiles list
scm sase mobile-agent forwarding-profiles export staff --to-file staff.yaml
scm sase mobile-agent forwarding-profiles import --file staff.yaml --dry-run
scm sase mobile-agent forwarding-profiles update staff --definition-method rules
```

The rules come from a file. It has the whole list, in its order: a rule that you leave out is gone. A profile is of one kind, `pac_file`, `global_protect_proxy` or `ztna_agent`, below `type`:

```yaml
name: staff
definition_method: rules
type:
  ztna_agent:
    forwarding_rules:
      - name: lab
        traffic_type: dns-and-network-traffic
        user_locations: Any
        source_applications: Any
        destinations: lab
        connectivity: direct
    block_rule:
      block_outbound_lan_access_when_connected_to_tunnel: true
```

The one real tenant that was asked refused the kind `ztna_agent` with HTTP 400, and took the other two. These have no `traffic_type` and no `source_applications`, and another `block_rule`. Two kinds at once are an error, and an `import` of another kind takes the old one out. `connectivity` is `direct` if you leave it out, says the vendor. The vendor does not list what else it can be. By their names, the proxies below belong there. An export of a profile that works shows it.

## What the rules name

```sh
scm sase mobile-agent forwarding-source-apps create --name browsers --application chrome.exe --application firefox.exe --dry-run
scm sase mobile-agent forwarding-destinations create --file lab.yaml --dry-run
scm sase mobile-agent forwarding-proxies update west --fallback-option fail-safe --dry-run
```

A destination has domain names, addresses or both, each with a port if you want:

```yaml
name: lab
fqdn:
  - name: "*.lab.example"
    port: 443
ip_addresses:
  - name: 192.0.2.0/24
```

A user location has exactly one of two ways to tell where the user is. It is no [location of Prisma Access](prisma-access.md#locations):

```yaml
name: office
internal_host_detection:
  ip_address: 192.0.2.1
  fqdn: host.lab.example
```

```yaml
name: office
ip_addresses: [192.0.2.0/24]
```

The vendor's document has both below `choice`. The service ignores that, and would make a location without them, so `scm` refuses a file with it.

A proxy has up to two servers, `proxy_1` and `proxy_2`, each with `fqdn`, `port` and `location`. `connectivity_preference` and `prisma_access_locations` also come from a file. With one real tenant, only the type `ztna-agent` worked, and only without `--location-preference`: with it, the service answered HTTP 400, and for `gp-and-pac` HTTP 500.

Rules have these names as plain texts. `scm` does not check that a name is there, and does not look which rules have an item that you delete. Nobody knows whether a rule follows if you give the item another name.

## Tunnel profiles

```sh
scm sase mobile-agent tunnel-profiles create --name staff --os Windows --source-user staff --access-route 192.0.2.0/24 --dry-run
scm sase mobile-agent tunnel-profiles update staff --access-route 192.0.2.0/24 --access-route 198.51.100.0/24
scm sase mobile-agent tunnel-profiles export staff --to-file tunnel.yaml
```

- **The name cannot be changed,** because the service has nothing else to find a profile by.
- **A repeated flag is the whole list.** It takes no comma. A user or group with a comma in its name, as in LDAP, comes from a file.
- **`--os` takes `Android`, `Chrome`, `IoT`, `Linux`, `Mac`, `Windows`, `WindowsUWP` or `iOS`,** written like that, and so does `os` in a file. Another one is an error, unless the profile has it already.
- **The domains to include and exclude, and the settings for cookies, come from a file:**

```yaml
name: staff
split_tunneling:
  exclude_domains:
    list:
      - name: "*.video.example"
        ports: [443]
authentication_override:
  accept_cookie:
    generate_cookie: true
    cookie_encrypt_decrypt_cert: cookies
    cookie_lifetime:
      lifetime_in_hours: 24
```

A cookie has one lifetime, in days, hours or minutes. The certificate is the name of one.

Nobody knows whether the order of the profiles counts. No command can change it, because the service has no call for that.

## Agent profiles

```sh
scm sase mobile-agent agent-profiles create --name staff --os Windows --source-user staff --certificate staff --dry-run
scm sase mobile-agent agent-profiles update staff --os Windows --os Mac
scm sase mobile-agent agent-profiles update staff --passcode-file code.txt
scm sase mobile-agent agent-profiles export staff --to-file agent.yaml
```

The name, `--os` and repeated flags work as for [tunnel profiles](#tunnel-profiles). The rest comes from a file: the timeouts and welcome page in `agent_ui`, `authentication_override`, `custom_checks`, `gateways`, `gp_app_config`, `hip_collection`, `internal_host_detection` with its `_v6`, and `machine_account_exists_with_serialno`. A gateway has a name or an address, not both, and a cookie has one lifetime.

`agent_ui` has two secrets, `passcode` and `uninstall_password`. The service sends them encrypted, and `scm` never shows them:

- **A change that says nothing of one keeps it:** `scm` sends the encrypted text back. One real tenant kept the secret then, but nobody has checked it with a real agent. If the service shows anything else, the change needs the secret again. Give a new one with `--passcode-file` or `--uninstall-password-file`, one of them with `-stdin`, or in the file of `replace` or `import`.
- **`null` in a file removes one.** A flag cannot say that. An empty text says nothing.
- **`replace` refuses a file without `agent_ui`** if the profile has a secret in it. `agent_ui: null` takes it out with its secrets. The service then puts a welcome page there again.
- **A new profile with `agent_ui`,** a copy too, needs a word on both. Without `agent_ui`, it has neither.
- **An export has `[redacted]`** in their place. Take these lines out to keep the secrets of the same profile. A new one needs the secrets or `null`.

```yaml
name: staff
os: [Windows]
agent_ui:
  max_agent_user_overrides: 2
  passcode: null
  uninstall_password: put-the-password-here
```

The one real tenant that was asked refused a profile with timeouts for the override in `agent_ui` with HTTP 400.

`scm` reads the profile again after a change. If a field is not what you asked for, that is an error.

**The service adds many options of its own to `gp_app_config`.** These are no difference, and their order is none either. An option that you gave has to be there with its value. The value of `tunnel-mtu` has to be a number, as in `value: [1300]`, though `get` shows it as text. So `import` says `unchanged` if the profile has every option in the file, also if it has another one that somebody set and the file leaves out. Look at that with `get`.

:::caution[Only two options in one request]
With one real tenant in December 2026, the service refused every request with more than two options in `gp_app_config`, although a profile there had 68 of them. So `update` failed with HTTP 400, and `scm` says why. `replace` with a file that has at most two options worked. **It sets every other option to the default of the service, also one that somebody set.** It does the same with `authentication_override`, `gateways`, `hip_collection` and `save_user_credentials` if the file leaves them out.

An `import` that changes a profile keeps these four fields. But it also sends only the options of the file, so every other option gets its default. If the file has no `gp_app_config`, it sends all of them and is refused like `update`. If a profile needs more options than two, change it in Strata Cloud Manager.
:::

## Authentication settings

```sh
scm sase mobile-agent auth-settings list
scm sase mobile-agent auth-settings create --name mac --os Mac --authentication-profile staff --user-credential-or-client-cert-required true --dry-run
scm sase mobile-agent auth-settings move UserAuth_1700000000000 --top --dry-run
```

Each says which authentication profile checks the users of one system. `--os` takes `Any`, `Android`, `Browser`, `Chrome`, `IoT`, `Linux`, `Mac`, `Satellite`, `Windows`, `WindowsUWP` or `iOS`. `scm` does not check that the authentication profile is there. A wrong value can keep users from signing in.

**The order counts:** the first one that fits a user probably decides, so one for `Any` belongs at the end. The vendor does not write that down. The service decides where a new one goes, also with `import`, so look at `list` afterwards.

**The name is not kept.** The service gives a new one a name of its own, such as `UserAuth_1700000000000`, and every other command needs that one. `create` and `import` say it. If `scm` cannot tell which one is new, it is an error that says so: look at `list` before you try again. An `import` of the same file does not find the setting and creates one more, so write a new export afterwards.

`move` takes exactly one of `--top`, `--bottom`, `--before <name>` and `--after <name>`. It does not ask, sends its request once, reads the list again and says the new place. If that is not where you wanted it, it is an error. A name with `/` or `\` in it cannot be moved: move the others around it.

## Settings for all mobile users

```sh
scm sase mobile-agent global-settings get
scm sase mobile-agent global-settings update --agent-version 6.2.4 --dry-run
scm sase mobile-agent infrastructure-settings get main --output json > main.json
scm sase mobile-agent infrastructure-settings replace main --file main.json --dry-run
```

`global-settings` has the version of the agent and, in a file, `manual_gateway` with regions and their locations.

`infrastructure-settings` has the portal, the address pools, DNS and WINS. **The service shows a set only by its exact name,** so there is no `list`, and no `export` or `import`: neither could know that it has all. `get --output json` writes a file that `create` and `replace` take. `ip_pools`, `dns_servers` and `portal_hostname` are always needed and come from a file. `update` has flags for the hostnames of the portal, `--ipv6`, `--udp-attempts` and `--udp-interval`.

## Locations of mobile users

```sh
scm sase mobile-agent locations export --to-file locations.yaml
scm sase mobile-agent locations replace --file locations.yaml --dry-run
```

```yaml
region:
  - name: americas
    locations: [us-east-1, us-west-1]
```

The file has the whole list, so there is no `update`. An empty one leaves no location. Which names the service takes for a region is not documented: begin with an export.

**`replace` and `import` ask if a location goes away,** and only then, because users there can lose their connection. The question and the dry run name each one. `--force` leaves out the question. Without a terminal and without `--force`, nothing is sent and the command fails. If the service sends the locations in several entries, without their regions or not all of them, that is an error.

## Turn on mobile users

```sh
scm sase mobile-agent enablement get
scm sase mobile-agent enablement enable --dry-run
```

:::danger[This cannot be undone]

Neither `scm` nor the API can turn mobile users off again. The guide of prisma-airs-cli says that the web interface asks for a choice, IP Optimization, that cannot be changed later either. `scm` cannot set it.

:::

`enable` looks first and sends nothing if they are on. Otherwise it asks. If the service took the request and they are still off, it says "requested", and `enablement get` shows when they are on.

## Agent versions

```sh
scm sase mobile-agent agent-versions list
```

In JSON each version is an object with `version`. The service does not say how many there are, so `scm` cannot notice if some are missing.
