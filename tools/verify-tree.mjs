#!/usr/bin/env node
// Check a crate's tree digest from a plain directory: no crate checkout, no app repository, no git.
//
//   node tools/verify-tree.mjs <crate-dir> <expected-tree_sha256>
//
// Run it on an extracted archive to see that the bytes are the release, or on a vendored copy to
// see that nobody has touched it. It prints the recipe it used, so a disagreement is something you
// can argue with instead of a value you have to trust.
import { digestOf, recipe } from './tree.mjs';
import { existsSync, statSync } from 'node:fs';
import { resolve } from 'node:path';

const [dir, expectedArg] = process.argv.slice(2);
const expected = (expectedArg || '').toLowerCase();
if (!dir || !expected) {
  console.error('usage: node tools/verify-tree.mjs <crate-dir> <expected-tree_sha256>');
  process.exit(2);
}
if (!/^[0-9a-f]{64}$/.test(expected)) {
  console.error(`error: the expected digest must be 64 hex characters, got ${expected}`);
  process.exit(2);
}
if (!existsSync(dir) || !statSync(dir).isDirectory()) {
  console.error(`error: no directory ${dir}`);
  process.exit(2);
}
const { digest, files } = digestOf(dir);
console.log(recipe());
console.log('');
console.log(`directory ${resolve(dir)}`);
console.log(`files     ${files}`);
console.log(`expected  ${expected}`);
console.log(`computed  ${digest}`);
if (digest !== expected) {
  console.error(`MISMATCH: ${files} files here hash to ${digest}, not ${expected}`);
  console.error('  the usual cause is a build run inside the copy: Cargo.lock is covered, so cargo rewrites it');
  process.exit(1);
}
console.log(`OK: the files here are the release ${expected.slice(0, 16)}…`);
