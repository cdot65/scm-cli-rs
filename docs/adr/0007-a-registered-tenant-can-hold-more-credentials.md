# A registered tenant can hold more than one credential

A registered tenant holds one credential, the OAuth client that every management API accepts. Two AIRS services do not accept it: the runtime scanner wants an API key, a token or both, and AI Gateway inference wants a gateway API key. We keep these in the tenant's file as optional settings, so tenant files stay the only source of credentials and `--tenant` chooses all of them at once. Each tenant has one scanner and one inference key.

```toml
scanner.api_key = "..."
scanner.api_token = "..."
inference.api_key = "..."

[endpoints]
scanner = "https://..."     # default: the US host
inference = "https://..."   # no default
```

- **Where they come from:** standard input, a file, a hidden prompt, or the user's own edit of the tenant file, which is private. Never an argument.
- **Placeholders:** `scm` writes each of these settings that is not set as a comment, such as `# scanner.api_key = "<scanner API key>"`, so that people who edit the file see what there is. `tenant update` writes the whole file, so it writes these comments again.
- **Each comment works alone.** Removing the `#` of one line sets exactly the setting that the line names. So `scm` writes the credentials with their full names, set or not, above `[endpoints]`, and always writes the `[endpoints]` line, even with nothing set below it. With `[scanner]` and `[inference]` as tables, which both have an `api_key`, someone who overlooks a commented-out `# [inference]` line would give the inference key to the scanner.
- A placeholder that was uncommented but not filled in is refused, with the name of the setting.
- **Each credential goes only to its own host.** The scanner never receives the OAuth secret or the inference key, and the same holds for the other two.

## Considered options

- Named scanners, several for each tenant, as in prisma-airs-cli: one more thing to select and to name in every scan, for a need that nobody has shown yet. The maintainer decided on 2026-12-23 to leave them out for good.
- A registered tenant of its own for each service: a tenant would no longer stand for one TSG, and one task could need two of them.
- Environment variables: a second source of credentials, which DESIGN section 6 rules out.

## Consequences

- Existing tenant files stay valid. An older `scm` refuses a file that uses the new settings, because it refuses every setting it does not know. Comments and an empty `[endpoints]` do not trouble it.
- The OAuth client stays required, so a tenant only for scanning cannot be registered.
- The code comes in milestone C of the `airs` domain, and DESIGN section 6 changes with it. Until then, `scm` refuses these settings.
