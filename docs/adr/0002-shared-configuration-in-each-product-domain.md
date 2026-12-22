# Shared configuration lives in each product domain that uses it

Firewalls and Prisma Access share much of their configuration: objects, security rules, identity profiles, VPN, QoS, folders, snippets and commit. Instead of giving it a domain of its own, the same commands are reached through both `scm firewalls` and `scm sase`, so an admin does a whole change inside their own product's domain. The folder a command names, not the domain it was typed under, decides what it touches. This is the one deliberate exception to "each operation belongs to exactly one domain".

## Considered options

- A `config` platform domain for the shared configuration: one way to type each command, but an admin moves between two domains for one change, and `config` reads like the CLI's own settings.
- Everything that is committed under one domain (today's `strata`, renamed): one simple rule, but `firewalls` and `sase` would keep little besides monitoring.

## Consequences

- `scm sase commit --folder Texas` pushes a firewall folder; product domains do not filter folders.
- Help and docs describe each shared command once and show both ways to type it.
- Moving off `strata` means replacing `strata` with `firewalls` or `sase`; the rest of the command stays the same.
