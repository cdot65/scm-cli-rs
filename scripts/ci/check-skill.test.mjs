// Runs check-skill.mjs on throwaway skills: one that passes, and one for each way to fail.
// Usage: node --test scripts/ci/check-skill.test.mjs

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const checker = fileURLToPath(new URL('check-skill.mjs', import.meta.url));
const repositorySkill = fileURLToPath(new URL('../../skills/scm-cli', import.meta.url));

const run = (...args) => spawnSync(process.execPath, [checker, ...args], { encoding: 'utf8' });

/** A skill that passes, with `frontmatter` and `body` replaceable. */
function skill({ frontmatter = 'name: demo\ndescription: A demo skill.', body = '# Demo\n' } = {}) {
  return `---\n${frontmatter}\n---\n\n${body}`;
}

/** Checks a skill folder called `demo` that holds `files`. */
function check(files) {
  const root = mkdtempSync(path.join(tmpdir(), 'check-skill-'));
  try {
    const directory = path.join(root, 'demo');
    mkdirSync(directory);
    for (const [name, text] of Object.entries(files)) {
      mkdirSync(path.dirname(path.join(directory, name)), { recursive: true });
      writeFileSync(path.join(directory, name), text);
    }
    return run(directory);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

function assertPasses(files) {
  const result = check(files);
  assert.equal(result.status, 0, result.stderr);
}

function assertFails(files, message) {
  const result = check(files);
  assert.equal(result.status, 1, `expected a violation: ${JSON.stringify(files).slice(0, 200)}`);
  assert.match(result.stderr, message);
}

/** A skill whose SKILL.md is exactly `count` lines long. */
function skillOfLength(count, newline = '\n') {
  const start = skill().trimEnd().split('\n');
  const lines = [...start, ...Array(count - start.length).fill('text')];
  return lines.join(newline) + newline;
}

// Every predefined role at https://pan.dev/scm/docs/all-roles/ on 2026-12-21: its label and its ID.
const predefinedRoles = [
  ['ADEM Tier 1 Support', 'adem_tier_1_support'],
  ['Auditor', 'auditor'],
  ['Business Administrator', 'business_admin'],
  ['Data Security Administrator', 'data_security_admin'],
  ['Deployment Administrator', 'deployment_admin'],
  ['DLP Incident Administrator', 'dlp_incident_admin'],
  ['DLP Policy Administrator', 'dlp_policy_admin'],
  ['IAM Administrator', 'iam_admin'],
  ['Multitenant IAM Administrator', 'msp_iam_admin'],
  ['Multitenant Superuser', 'msp_superuser'],
  ['Multitenant Manage User', 'mt_manage_user'],
  ['Multitenant Monitor User', 'mt_monitor_user'],
  ['Network Administrator', 'network_admin'],
  ['Project Admin', 'project_admin'],
  ['Project Admin Push', 'project_admin_push'],
  ['PA Browser Access & Data Administrator', 'seb_access_and_data_admin'],
  ['PA Browser Customization Administrator', 'seb_customization_admin'],
  ['PA Browser Permission Request Administrator', 'seb_permission_request_admin'],
  ['PA Browser Security Administrator', 'seb_security_admin'],
  ['PA Browser Security & Device Posture Administrator', 'seb_security_and_posture_admin'],
  ['PA Browser View Only Analytics', 'seb_view_only_analytics_admin'],
  ['Security Administrator', 'security_admin'],
  ['SaaS SOC Administrator', 'soc_admin'],
  ['SOC Analyst', 'soc_analyst'],
  ['SaaS Posture Security Administrator', 'sspm_appowner_superuser'],
  ['Superuser', 'superuser'],
  ['Tier 1 Support', 'tier_1_support'],
  ['Tier 2 Support', 'tier_2_support'],
  ['View Only Administrator', 'view_only_admin'],
  ['Web Security Admin', 'web_security_admin'],
];

test('the skill in this repository passes', () => {
  const result = run(repositorySkill);
  assert.equal(result.status, 0, result.stderr);
});

test('SKILL.md may have 100 lines but not 101', () => {
  for (const newline of ['\n', '\r\n']) {
    assertPasses({ 'SKILL.md': skillOfLength(100, newline) });
    assertFails({ 'SKILL.md': skillOfLength(101, newline) }, /SKILL\.md has 101 lines/);
  }
  assertFails({ 'SKILL.md': skillOfLength(101).trimEnd() }, /SKILL\.md has 101 lines/);
});

test('a missing SKILL.md fails', () => {
  assertFails({ 'notes.md': 'text\n' }, /SKILL\.md is missing/);
});

test('missing or unclosed frontmatter fails', () => {
  assertFails({ 'SKILL.md': '# Demo\n' }, /frontmatter/);
  assertFails({ 'SKILL.md': '---\nname: demo\ndescription: Text.\n' }, /frontmatter/);
});

test('an invalid name fails', () => {
  const names = ['', 'Demo', 'de mo', '-demo', 'demo-', 'de--mo', 'other', 'd'.repeat(65)];
  for (const name of names) {
    const frontmatter = `name: ${name}\ndescription: Text.`;
    assertFails({ 'SKILL.md': skill({ frontmatter }) }, /name/);
  }
  assertFails({ 'SKILL.md': skill({ frontmatter: 'description: Text.' }) }, /name/);
});

test('an invalid description fails', () => {
  const described = (text) => ({
    'SKILL.md': skill({ frontmatter: `name: demo\ndescription: ${text}` }),
  });
  assertPasses(described('d'.repeat(1024)));
  assertFails(described('d'.repeat(1025)), /description/);
  assertFails(described(''), /description/);
  assertFails({ 'SKILL.md': skill({ frontmatter: 'name: demo' }) }, /description/);
});

test('frontmatter that YAML would read differently fails', () => {
  const lines = [
    'description: Status: unfinished',
    'description: Text # comment',
    'description: "quoted"',
    'description: >',
    'description: [one]',
    'description: One.\ndescription: Two.',
    'description: One.\n  continued',
  ];
  for (const line of lines) {
    assertFails({ 'SKILL.md': skill({ frontmatter: `name: demo\n${line}` }) }, /frontmatter/);
  }
});

test('every predefined IAM role fails, by label and by ID', () => {
  for (const name of predefinedRoles.flat()) {
    assertFails({ 'SKILL.md': skill({ body: `Give them ${name}.\n` }) }, /IAM role name/);
  }
});

test('other spellings of a role name fail', () => {
  const names = [
    'SUPERUSER',
    'view-only admin',
    'View Only\nAdministrator',
    'Network Administrators',
    'some_future_admin',
  ];
  for (const name of names) {
    assertFails({ 'SKILL.md': skill({ body: `Give them ${name}.\n` }) }, /IAM role name/);
  }
});

test('a role name in the description or in another file of the skill fails', () => {
  const frontmatter = 'name: demo\ndescription: Needs superuser.';
  assertFails({ 'SKILL.md': skill({ frontmatter }) }, /SKILL\.md:3: .*IAM role name/);
  assertFails(
    { 'SKILL.md': skill(), 'references/iam.md': 'One.\nUse auditor.\n' },
    /references\/iam\.md:2: .*IAM role name/,
  );
});

test('a --role flag may only be followed by a placeholder', () => {
  const command = (value) => ({ 'SKILL.md': skill({ body: `    scm x --role${value}\n` }) });
  assertPasses(command(' <role>'));
  assertPasses(command('=<role>'));
  assertFails(command(' log_reader'), /IAM role name/);
  assertFails(command('="log_reader"'), /IAM role name/);
});

test('ordinary words about roles and administrators pass', () => {
  const body = 'Ask an administrator which IAM role to use. They manage users.\n';
  assertPasses({ 'SKILL.md': skill({ body }) });
});

test('every violation is reported, not only the first', () => {
  const result = check({ 'SKILL.md': `${skillOfLength(101)}superuser\nauditor\n` });
  assert.equal(result.status, 1);
  assert.equal(result.stderr.trimEnd().split('\n').length, 3, result.stderr);
});

test('wrong usage exits 2', () => {
  assert.equal(run().status, 2);
  assert.equal(run('one', 'two').status, 2);
});
