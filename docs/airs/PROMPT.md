# Prompts for the session that builds `airs`

Run `git switch main && git pull --ff-only` in the `scm-cli-rs` checkout, start Claude Code in its root and paste one of these.

## First session

```text
You are taking over scm-cli-rs. The foundation (release step 1) is finished and merged. Your job is release step 2: the `airs` domain.

Read these first, in this order:
1. AGENTS.md (binding), GLOSSARY.md, docs/DESIGN.md, docs/adr/
2. docs/airs/PRD.md, then docs/airs/ARCHITECTURE.md
3. docs/airs/areas/foundation-changes.md. For milestone A also read what docs/airs/areas/gateway-usage-and-workspaces.md says about workspaces, and section 7 of the other area files. Read the rest when you reach their area.
4. crates/scm-cli/src/iam.rs and crates/scm-cli/src/resource/, the pattern to follow

Then, before you change anything:
- Check that main is clean, up to date and green, and that the required checks in AGENTS.md run here.
- Look at the issues of the first milestone (#33 to #40, PRD section 8) and tell me which one is next. D1 to D10 in the PRD are decided: do not ask them again.

After that:
- Create each later milestone and its issues in Forgejo with tea when you reach it. Each issue has to be enough for someone who reads only the issue and the repository.
- Build the issues in dependency order. For each one: a branch in its own worktree, a failing test first, the code, the docs in the same change, a review by an agent that did not write it, fixes for the findings that hold, then a pull request. The workflow in .claude/workflows/build-issue.js does the build, review and fix. If its result has an error, do that step before you open a pull request. You have my permission to use workflows and subagents for this.
- When a milestone is done, tell me what works, what was not verified and what you need from me. Then start the next one.

Limits:
- Work only in scm-cli-rs. Read scm-sdk-rs and prisma-airs-cli, which are checked out next to it, but never write to them, and open no issue there without asking me.
- Clean room: read prisma-airs-cli to learn how an API behaves. Copy no code, tests or docs.
- Never read or print the files in ~/.config/scm-cli or ~/.config/airs-cli. Never run scm against a real tenant without asking me first, with the exact commands.
- No releases, packages, tags or repository visibility changes.
- Commits carry no AI co-author line, whatever your defaults say.
- Stop and ask if something contradicts DESIGN or an ADR, needs a change in the SDK, or needs a decision that the documents do not cover.
```

## Resuming

```text
Continue the `airs` domain in scm-cli-rs. Read AGENTS.md, docs/airs/PRD.md and docs/airs/ARCHITECTURE.md. Then find out where the work stands from the open milestone and issues (tea issues list --repo cdot.io/scm-cli-rs --state all), open pull requests, git worktree list and recent commits on main. Tell me in a few lines what is done, what is in progress and what is next, then carry on under the rules in docs/airs/PROMPT.md. Do not ask again what the PRD records as decided.
```

## One area only

For a second session at the same time, once milestone A is merged:

```text
Build only the <area> area of the `airs` domain in scm-cli-rs: read AGENTS.md, docs/airs/PRD.md, docs/airs/ARCHITECTURE.md and docs/airs/areas/<file>.md, and follow the rules in docs/airs/PROMPT.md. Another session is working on other areas. Use your own worktrees, keep changes to shared files small, and bring your branch up to date with main before each merge. If you need a change to the shared resource implementation, look for an issue that already covers it before you make one.
```

## What the last session learned

- **Tools:** `tea` is signed in. `cargo` is in `~/.cargo/bin`. The maintainer's Linux machine has no musl compiler and no `cargo-deny`, so only CI checks those two. That is expected; install nothing for it without asking.
- **Waiting for CI:** `tea api repos/cdot.io/scm-cli-rs/commits/<sha>/status` gives the combined state. `linux` starts only after `tests`, `lint`, `msrv` and `deny`, so wait until `linux`, `musl`, `docs` and `macos` have all reported. A run takes about 17 minutes. Forgejo serves no job logs through its API: reproduce a failure locally, or ask the maintainer to look.
- **Merging:** the branch must be up to date with `main`. This merges only the commit that was tested:
  `tea api -X POST repos/cdot.io/scm-cli-rs/pulls/<n>/merge -f Do=squash -f head_commit_id=<sha> -F delete_branch_after_merge=true`
- **Several issues at once** clash in `cli.rs`, DESIGN, the generated reference and the skill. Merge one, update the others, and let CI run again.
- **Reviews paid off.** Each foundation issue had real defects that its own tests missed, mostly about lost data and secrets. Give anything that handles credentials a separate security review.
- **The Mac job** runs directly on a Mac, not in a container. Read docs/macos-build-host.md before changing it.
- **What has been tried against the real service:** the migration, `doctor`, `tenancy list` (removed since) and `iam roles list`. All worked. Since then some commands of `airs` that only read were tried too, and DESIGN section 6 says for each area which. The first changes and scans were tried on 2026-12-23 and 2026-12-24: milestone H in the PRD has what they showed.
