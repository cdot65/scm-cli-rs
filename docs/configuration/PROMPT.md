# Prompt for a session on shared configuration

Run `git switch main && git pull --ff-only` in the `scm-cli-rs` checkout, start Claude Code in its root and paste this.

```text
Continue shared configuration, with the domains `firewalls` and `sase`, in scm-cli-rs. Read AGENTS.md, docs/configuration/PRD.md and docs/configuration/ARCHITECTURE.md, and the file in docs/configuration/areas/ for the next issue. Then find out where the work stands from the open milestone and issues (tea issues list --repo cdot.io/scm-cli-rs --state all), open pull requests, git worktree list and recent commits on main. Tell me in a few lines what is done, what is in progress and what is next, then carry on.

The rules are those in docs/airs/PROMPT.md: how to build an issue, the limits, and what the last session learned. Read docs/configuration/ where it says docs/airs/. C1 to C12 in the PRD are decided: do not ask them again. C12 says what is allowed on the dev tenant, for merging and for issues in scm-sdk-rs. Where it differs from docs/airs/PROMPT.md, C12 holds.
```
