#!/usr/bin/env node
// Checks an agent skill: SKILL.md is short, its frontmatter is valid, and no file in the skill
// suggests an IAM role name (docs/DESIGN.md section 7).
// Usage: check-skill.mjs <skill folder>

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';

const MAX_LINES = 100;
const MAX_NAME = 64;
const MAX_DESCRIPTION = 1024;

// The predefined roles at https://pan.dev/scm/docs/all-roles/ that ROLE_SHAPES does not catch when
// they are written out as words. "admin" also matches "administrator".
const ROLE_NAMES = [
  'auditor',
  'business admin',
  'data security admin',
  'deployment admin',
  'dlp incident admin',
  'dlp policy admin',
  'iam admin',
  'multitenant manage user',
  'multitenant monitor user',
  'mt manage user',
  'mt monitor user',
  'network admin',
  'project admin',
  'access & data admin',
  'customization admin',
  'permission request admin',
  'security admin',
  'device posture admin',
  'view only analytics',
  'soc admin',
  'soc analyst',
  'posture security admin',
  'superuser',
  'tier 1 support',
  'tier 2 support',
  'view only admin',
];

// Shapes that catch role IDs which are not in the list, such as new ones.
const ROLE_SHAPES = [
  String.raw`[a-z0-9]+(?:_[a-z0-9]+)*_(?:admin|superuser)(?:_[a-z0-9]+)*`,
  // Any value given to a --role flag, unless it is a <placeholder>.
  String.raw`(?<=--role(?:\s+|=))[^\s<][^\s]*`,
];

const ROLE = new RegExp(
  [
    ...ROLE_SHAPES,
    ...ROLE_NAMES.map((name) => {
      const words = name.split(' ').join(String.raw`[\s_-]+`);
      return `(?<![a-z0-9])${words.replace(/admin$/, 'admin(?:istrator)?')}s?(?![a-z0-9])`;
    }),
  ].join('|'),
  'gi',
);

const linesOf = (text) => text.replace(/\r?\n$/, '').split(/\r?\n/);

/**
 * Reads the frontmatter as `key: value` lines. Anything YAML could read differently (quotes, blocks,
 * comments, nesting) is a violation, so the check needs no YAML parser and never guesses.
 */
function readFrontmatter(lines, report) {
  const end = lines.indexOf('---', 1);
  if (lines[0] !== '---' || end === -1) {
    report('SKILL.md: the frontmatter must start on line 1 and be closed, both with ---');
    return undefined;
  }
  const fields = new Map();
  for (const [index, line] of lines.slice(1, end).entries()) {
    const [, key, value] = /^([a-z][a-z-]*):(?: +(.*?))? *$/.exec(line) ?? [];
    const plain = value === undefined || /^(?:$|[a-z0-9](?!.*(?:: |:$| #)))/i.test(value);
    if (key === undefined || !plain || fields.has(key)) {
      report(`SKILL.md:${index + 2}: the frontmatter allows only unique, unquoted "key: value" lines`);
    } else {
      fields.set(key, value ?? '');
    }
  }
  return fields;
}

function checkFrontmatter(fields, folder, report) {
  const name = fields.get('name') ?? '';
  if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(name) || name.length > MAX_NAME) {
    report(
      `SKILL.md: name must be 1 to ${MAX_NAME} lower-case letters, digits and single hyphens`,
    );
  } else if (name !== folder) {
    report(`SKILL.md: name is "${name}", but the skill's folder is "${folder}"`);
  }
  const description = fields.get('description') ?? '';
  if (description === '' || description.length > MAX_DESCRIPTION) {
    report(`SKILL.md: description must be 1 to ${MAX_DESCRIPTION} characters`);
  }
}

function checkRoleNames(file, text, report) {
  for (const match of text.matchAll(ROLE)) {
    const line = text.slice(0, match.index).split('\n').length;
    const found = match[0].replace(/\s+/g, ' ');
    report(`${file}:${line}: "${found}" looks like an IAM role name, which a skill must not suggest`);
  }
}

function checkSkill(directory) {
  const violations = [];
  const report = (violation) => violations.push(violation);

  const main = path.join(directory, 'SKILL.md');
  if (existsSync(main)) {
    const lines = linesOf(readFileSync(main, 'utf8'));
    if (lines.length > MAX_LINES) {
      report(`SKILL.md has ${lines.length} lines; the limit is ${MAX_LINES}`);
    }
    const fields = readFrontmatter(lines, report);
    if (fields !== undefined) {
      checkFrontmatter(fields, path.basename(path.resolve(directory)), report);
    }
  } else {
    report('SKILL.md is missing');
  }

  for (const entry of readdirSync(directory, { recursive: true, withFileTypes: true })) {
    if (!entry.isDirectory()) {
      const file = path.join(entry.parentPath, entry.name);
      checkRoleNames(path.relative(directory, file), readFileSync(file, 'utf8'), report);
    }
  }
  return violations;
}

const args = process.argv.slice(2);
if (args.length !== 1) {
  console.error('usage: check-skill.mjs <skill folder>');
  process.exit(2);
}
const violations = checkSkill(args[0]);
if (violations.length > 0) {
  console.error(violations.join('\n'));
  process.exit(1);
}
console.log(`${args[0]} passes the skill check`);
