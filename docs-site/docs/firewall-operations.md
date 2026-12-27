---
title: Firewall operations
description: The saved configurations of a firewall, and questions to live firewalls.
---

# Firewall operations

`scm firewalls operations` shows and downloads the configurations that Strata Cloud Manager has saved of a firewall, and asks live firewalls questions, such as for their routing table. Nothing here changes a firewall. `scm sase` does not have it.

:::caution[Tried with only one real firewall]

In December 2026, the saved configurations and all seven questions were tried with one firewall, which has advanced routing. `local-config list` and `download` worked, and `interfaces`, `rules`, `dns-proxy` and `logging-service-status` gave data. The questions about routing gave none. `scm` can ask only about the ordinary routing: `route-table` came [without data](#ask-live-firewalls), the job of `fib-table` failed, and `bgp-policy-export` gave only a text that the question is not possible. Nobody has tried a question to several firewalls.

:::

Every command names a firewall by its serial number, which has 14 or 15 digits. [`scm firewalls setup devices list`](shared-configuration.md#devices) may show it.

## Saved configurations

```sh
scm firewalls operations local-config list --device 007951000012345
scm firewalls operations local-config download 2 --device 007951000012345 --to-file fw-dallas-1.xml
```

`list` shows the versions that the service has saved of one firewall. If it is empty, either there are none or the service does not know the serial number: it answers the same for both.

`download` takes the ID of a version from that list, and not its local version, which can look like one. It writes the XML as the service sends it, up to 256 MiB, and may take 15 minutes.

:::warning[The file can have secrets in it]

A configuration can have password hashes and keys in it, and `scm` does not look for them. So it goes only to a new file that nobody else can read. `--to-file` is always required, `-` is refused, and a file that is there already is never overwritten. If the download fails or you stop it with Ctrl-C, no file is left.

:::

## Ask live firewalls

| Command under `scm firewalls operations device` | Asks for |
|---|---|
| `route-table` | The routing table |
| `fib-table` | The forwarding table |
| `dns-proxy` | The state of the DNS proxy |
| `interfaces` | The state of the interfaces |
| `rules` | The rules that are on the firewall, most likely only security rules, and without the disabled ones |
| `bgp-policy-export` | What it exports with BGP |
| `logging-service-status` | Whether it forwards logs to the logging service |

```sh
scm firewalls operations device route-table --device 007951000012345 --output json
scm firewalls operations device interfaces --device 007951000012345 --device 007951000012346
```

**A question changes nothing on a firewall, but it starts a job there.** Nothing here can stop that job.

- **Up to 5 firewalls** can be asked at once. Repeat `--device` for each. They have to be connected.
- **The command waits** until every firewall has answered, for 600 seconds unless `--wait-timeout` says something else. `--no-wait` only starts the job and shows its ID.
- **Exit code 0 means that every firewall gave a complete answer.** If one did not, the exit code is 1, nothing is on standard output, and the error says which one and names the command that shows the answers of the others.
- **A complete answer can have no data.** A message then says so, and the exit code is still 0. It may or may not mean that there is none: the one real firewall that was asked for its `route-table` answered like that, and it has advanced routing.
- **A rule that `rules` does not show may still be on the firewall.** With one real firewall, enabled security rules were in the answer after their push, in their order. One that was then disabled and pushed was no longer there. An enabled NAT rule was not in the answer either, nor were disabled rules of the other kinds.
- **"Not ready yet"** right after the start is normal: the first look at a new job often comes too early. `device jobs wait` looks again too, but `device jobs get` looks only once and can fail then: run it again.
- **What a firewall answered is whole only in `--output json`.** `pretty` and `table` show the state and the message of each, and name the command that shows the rest without asking again. A field whose name looks like that of a secret is hidden, and so are passwords in addresses. `scm` cannot recognise any other secret, so look at an answer before you share it.
- **Firewalls with advanced routing:** `scm` cannot ask for their advanced tables yet.

## Come back to a question

```sh
scm firewalls operations device jobs get 550e8400-e29b-41d4-a716-446655440000 --output json
scm firewalls operations device jobs wait 550e8400-e29b-41d4-a716-446655440000
```

Each question says the ID of its job before it waits. The job goes on if the waiting ends or you stop it with Ctrl-C. `wait` waits for it again, with the same exit codes. `get` only shows how it is: its exit code says nothing about the job, so read `state`, also that of each firewall.

No list shows these jobs. If you lost the ID, or the answer to the question was lost, ask again. A device job is no [configuration job](shared-configuration.md#follow-a-configuration-job): `scm firewalls jobs` does not know it.
