# `airs` enters the airs domain directly

The CLI is one program installed under two names. Started as `scm`, it expects a domain first (`scm airs runtime profiles list`, `scm sase …`); started as `airs`, it is already inside the airs domain (`airs runtime profiles list`), and a few other commands AIRS users rely on are forwarded to `scm`. We chose this so people who work only with AIRS can leave the domain out. It is a shortcut, not a compatibility promise: AIRS commands follow the same grammar as every other product, and prisma-airs-cli 9.x wordings are not kept. It reverses prisma-airs-cli's rule that every name of the program behaves identically (DESIGN §21.2, STRATA_CLI_DESIGN §1).

## Consequences

- Behaviour depends on the name the program was started under, so every way of installing it (npm, Homebrew, release archives) must start it under that name. A copy renamed to anything but `airs` behaves as `scm`.
- Until prisma-airs-cli is retired, packages install only `scm`, because prisma-airs-cli also installs `airs`.
