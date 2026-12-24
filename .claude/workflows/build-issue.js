export const meta = {
  name: 'build-issue',
  description: 'Build one scm-cli-rs issue in its worktree, review it independently, and fix what holds',
  whenToUse: 'For each issue. args: { issue: 40, worktree: "/abs/path", branch: "feat/x", brief: "...", security: false }',
  phases: [{ title: 'Build' }, { title: 'Review' }, { title: 'Fix' }],
}
// Create the worktree and branch first. Nothing here pushes or opens a pull request: do that yourself after checking the result.
const input = typeof args === 'string' ? JSON.parse(args) : args
const { issue, worktree, branch, brief = '', security = false } = input ?? {}
if (!issue || !worktree?.startsWith('/') || !branch) {
  throw new Error('args must be an object with issue, worktree (an absolute path) and branch')
}
const RULES = `
- Work ONLY in the git worktree ${worktree}, branch ${branch}. Use absolute paths, or cd there first. Write to no other repository or worktree. The checkouts scm-sdk-rs and prisma-airs-cli next to scm-cli-rs may be read, never changed.
- Read first: AGENTS.md (binding), docs/DESIGN.md, GLOSSARY.md, docs/adr/, docs/configuration/PRD.md, docs/configuration/ARCHITECTURE.md, the area file for this work in docs/configuration/areas/, and the issue with its comments: tea api repos/cdot.io/scm-cli-rs/issues/${issue} and .../issues/${issue}/comments
- Clean room (ADR 0004): copy no code, tests or docs from prisma-airs-cli.
- export PATH="$HOME/.cargo/bin:$PATH" before cargo.
- Do NOT push, open pull requests, comment on issues, or change Forgejo settings, git config or system settings. Conventional commits, no AI co-author line.
- NEVER read, list or write ~/.config/airs-cli or ~/.config/scm-cli, and never run scm outside the test harness or an explicit temporary HOME, XDG_CONFIG_HOME and XDG_STATE_HOME. Use only invented secrets. Tests talk only to 127.0.0.1.
- Other agents may be working on this machine: run slow test suites as independent parts, with at most 6 build jobs (cargo -j 6).
- If something needs a product decision that the documents do not cover, or a change in scm-sdk-rs, take the most careful reading and list it under "questions".
- Report honestly what you ran and its real result.`
const text = { type: 'string' }
const list = { type: 'array', items: text }
const REPORT = { type: 'object', required: ['summary', 'commits', 'checks', 'decisions', 'questions', 'unverified'],
  properties: { summary: text, commits: list, checks: list, decisions: list, questions: list, unverified: list } }
const FINDINGS = { type: 'object', required: ['findings'], properties: { findings: { type: 'array', items: { type: 'object',
  required: ['title', 'where', 'severity', 'evidence', 'fix'],
  properties: { title: text, where: text, severity: { type: 'string', enum: ['high', 'medium', 'low'] }, evidence: text, fix: text } } } } }
const DONE = 'Run every check in AGENTS.md that this machine can run, commit in small logical commits, and leave the tree clean.'

phase('Build')
const built = await agent(`${RULES}

TASK: implement issue #${issue}, test first. Keep it as simple as the issue allows. Update DESIGN, the docs site, the generated reference, the grammar registry, old wordings and the skill where affected.
${brief}
${DONE}`, { label: `build:#${issue}`, phase: 'Build', schema: REPORT })
if (!built) return { error: 'the build agent did not finish' }

const REVIEWS = [
  ['correctness', 'Try to break this change. Does it do what the issue and DESIGN say? Look for lost data, partial lists shown as whole, wrong SDK calls, dry runs that differ from the real run, and tests that would pass with the bug present.'],
  ['rules', 'Check the change against AGENTS.md, the grammar, GLOSSARY and the clean room. Is it simpler than it could be, or more complicated than it needs to be? Do the docs describe exactly what works?'],
]
if (security) REVIEWS.push(['security', 'Review only security: can a secret reach output, a trace, an error, a file with the wrong mode or another host? Can a credential be used where it does not belong? Can a crash or a signal leave one behind?'])

phase('Review')
const reviews = await parallel(REVIEWS.map(([name, prompt]) => () => agent(`${RULES}

${prompt}
Review branch ${branch} against main. READ ONLY: experiment in a copy in a new temporary folder with its own CARGO_TARGET_DIR, and delete it when done. Report only real problems with evidence that you produced; an empty list is fine. Limits that DESIGN states openly are accepted.
The author's report: ${JSON.stringify(built)}`, { label: `${name}:#${issue}`, phase: 'Review', schema: FINDINGS })))
const findings = reviews.filter(Boolean).flatMap((review) => review.findings)

phase('Fix')
const fixed = findings.length ? await agent(`${RULES}

Take these review findings one at a time. Try to refute each. Fix those that hold, with a test, and reject the rest with a reason. Prefer the simplest fix. Give one line for each finding in "decisions". ${DONE}
${JSON.stringify(findings, null, 1)}`, { label: `fix:#${issue}`, phase: 'Fix', schema: REPORT }) : null
const missing = REVIEWS.filter((_, i) => !reviews[i]).map(([name]) => name)
const problems = []
if (missing.length) problems.push(`reviews not finished: ${missing.join(', ')}`)
if (findings.length && !fixed) problems.push('the fix agent did not finish, so the findings are still open')
return { error: problems.join('; ') || undefined, issue, built, findings, fixed }
