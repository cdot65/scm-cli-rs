---
title: Mobile users
description: How to look at and change the forwarding and tunnel profiles of mobile users with scm sase mobile-agent.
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
| `agent-versions` | Versions of the agent | `list`, `get` |

Agent profiles, authentication settings, global and infrastructure settings, the locations for mobile users and their enablement are planned. **Nobody has tried any of this with a real tenant,** neither to read nor to change something. Look at the result.

:::

:::warning[A change can send traffic another way]

These profiles decide which traffic of mobile users goes through the tunnel. A wrong one can cut users off, or let their traffic go around Prisma Access. Look with `--dry-run` first. Only `delete` asks before it acts; `--force` leaves out the question.

What you change does nothing before it is pushed, with [`scm sase commit`](shared-configuration.md#push-the-changes). Each change says so.

:::

Everything here is in the folder `Mobile Users`, the only one that the service takes, so no command has a `--folder`. If the service lists an item from another folder or a snippet, or one without an ID, `scm` shows it, does not change it, and leaves it out of an export. Only `list` shows one without an ID: `get` of it is an error. Source applications, user locations and proxies are an exception: one without an ID makes their whole list fail.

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

The other two kinds have no `traffic_type` and no `source_applications`, and another `block_rule`. Two kinds at once are an error, and an `import` of another kind takes the old one out. `connectivity` is `direct` if you leave it out, says the vendor. The vendor does not list what else it can be. By their names, the proxies below belong there. An export of a profile that works shows it.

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
choice:
  internal_host_detection:
    ip_address: 192.0.2.1
    fqdn: host.lab.example
```

```yaml
name: office
choice:
  ip_addresses:
    - name: 192.0.2.0/24
```

A proxy has up to two servers, `proxy_1` and `proxy_2`, each with `fqdn`, `port` and `location`. `connectivity_preference` and `prisma_access_locations` also come from a file.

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

## Agent versions

```sh
scm sase mobile-agent agent-versions list
```

In JSON each version is an object with `version`. The service does not say how many there are, so `scm` cannot notice if some are missing.
