# Using and maintaining scm

`scm` is one command line for everything managed through Strata Cloud Manager. Between 2026-12-21 and 2026-12-27
Claude, an AI assistant, built it for the maintainer. These pages are for the people who work with it from now on: who
use it, change it, and help when something fails. They describe version 0.1.0 as it was on 2026-12-27.

**New in the team? Begin with the [presentation](presentation.html).** It is made of these pages and ends with six cases
to try. Get this repository and open the file in a browser. It needs no network. Its links to these pages lead to
Forgejo and need a sign-in there.

| Page | What is in it | Read it if you want to know |
|---|---|---|
| [1. What happened](01-what-happened.md) | The request, the decisions with their reasons, a timeline, the numbers of today | how it came to this |
| [2. How it works](02-how-it-works.md) | The way of one command, credentials and hosts, secrets, traces, the draft and the push | what happens when you press Enter |
| [3. Using scm](03-using-scm.md) | Building it, tenants, the grammar, files, rules, pushes, ten everyday tasks | how to do your work with it |
| [4. When something fails](04-when-something-fails.md) | Exit codes, messages, what `doctor` says, pushes that fail, lost answers, traces | what to do after `error:` |
| [5. The code](05-the-code.md) | The five crates, the main files, where to look for a change, the rules and what enforces them | where to change what |
| [6. Making a change](06-making-a-change.md) | Setting up a computer, the way to a pull request, three worked examples, common traps | how to get your first change in |
| [7. Testing and CI](07-testing-and-ci.md) | The harness, the network guard, how to write a test, every required check, where CI runs | whether your change is good |
| [8. The SDK, releases, and what is not in git](08-sdk-and-releases.md) | The exact version of `scm-sdk`, what to do when it lacks something, why there is no release yet | how the two repositories fit together |
| [9. Mistakes and open points](09-mistakes-and-open-points.md) | What went wrong, what `scm` cannot do, what nobody has tried, what is open | what to be careful with |

These documents are kept up to date and win if a page here says something else:

- [AGENTS.md](../../AGENTS.md): the rules for every change.
- [DESIGN](../DESIGN.md): what `scm` does. [The decisions](../adr) say why.
- [GLOSSARY](../../GLOSSARY.md): the words of the project.
- [The docs site](../../docs-site/docs/index.md): every command, for people who only use `scm`.
