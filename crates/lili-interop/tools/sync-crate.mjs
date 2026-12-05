#!/usr/bin/env node
// Vendor a family crate into an app repository as a path dependency, and check that a vendored copy
// still matches the manifest it claims. One tool for every crate: it reads the crate's name from its
// own Cargo.toml, so there is no second script to drift from this one.
//
//   node tools/sync-crate.mjs <app-repo-dir> [--dest vendor/<crate>]
//       Copy this crate into <app-repo-dir>/vendor/<crate> and write its VENDORED.toml.
//       Run it from a checkout of the crate repository, at the tag you mean to ship.
//
//   node tools/sync-crate.mjs --check <app-repo-dir> [--dest vendor/<crate>]
//       Recompute the digest of the vendored copy and compare it with VENDORED.toml. Needs
//       nothing but the app repository, so CI can run it with no credentials and no network.
//
// The digest is sha256 over the sorted "path sha256" lines of every vendored file except
// VENDORED.toml itself, so any edit, addition or deletion inside the vendored copy fails
// the check.
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const MANIFEST = 'VENDORED.toml';
const PROVENANCE = 'PROVENANCE';
// Not part of the crate: this tool, git's own state, build output, the manifest itself.
const SKIP_DIRS = new Set(['.git', 'target', 'tools']);
const SKIP_FILES = new Set([MANIFEST, '.gitignore']);

const here = dirname(fileURLToPath(import.meta.url));
const crate = resolve(here, '..');

// The crate's own name and home come from the crate, never from a constant here: a copy of this
// tool in another crate must describe that crate.
const crateName = (() => {
  const manifest = join(crate, 'Cargo.toml');
  if (!existsSync(manifest)) return '';
  const m = readFileSync(manifest, 'utf8').match(/^name\s*=\s*"([^"]+)"/m);
  return m ? m[1] : '';
})();

const USAGE =
  'usage: node tools/sync-crate.mjs [--check] <app-repo-dir> [--dest vendor/<crate>] [--archive-sha256 <hex>]';
const VALUE_FLAGS = new Set(['--dest', '--archive-sha256']);

// A flag this tool does not know used to fall through as the positional target: `--help` or a
// mistyped `--checkk` vendored the crate into a directory named after the flag and exited zero.
// Every argument starting with `-` is now either handled here or refused before anything is read.
const usage = (problem) => {
  if (problem) console.error(`error: ${problem}`);
  console.error(USAGE);
  process.exit(problem ? 2 : 0);
};

const args = process.argv.slice(2);
if (args.includes('--help') || args.includes('-h')) usage();

const check = args.includes('--check');
const values = new Map();
const positional = [];
for (let i = 0; i < args.length; i += 1) {
  const arg = args[i];
  if (arg === '--check') continue;
  if (VALUE_FLAGS.has(arg)) {
    const value = args[i + 1];
    if (value === undefined || value.startsWith('-')) usage(`${arg} needs a value`);
    values.set(arg, value);
    i += 1;
    continue;
  }
  if (arg.startsWith('-')) usage(`unknown option ${arg}`);
  positional.push(arg);
}
if (positional.length > 1) usage(`unexpected argument ${positional[1]}`);
let dest = values.get('--dest') ?? '';
const archiveSha = values.get('--archive-sha256') ?? '';
const target = positional[0];
if (!target) usage('no app repo directory given');
if (!dest) dest = join('vendor', crateName || 'crate');

const walk = (dir, base = dir) => {
  const out = [];
  for (const name of readdirSync(dir).sort()) {
    const full = join(dir, name);
    const stat = statSync(full);
    if (stat.isDirectory()) {
      if (SKIP_DIRS.has(name)) continue;
      out.push(...walk(full, base));
    } else if (!SKIP_FILES.has(name)) {
      out.push(relative(base, full).split(sep).join('/'));
    }
  }
  return out;
};

// PROVENANCE describes the tree, so it is not part of the tree this digest covers: it is written
// before the tag and filled by git archive, and the release tool hashes the same set, so the two
// values can be compared.
const digestOf = (dir) => {
  const lines = walk(dir).filter((rel) => rel !== PROVENANCE && rel !== MANIFEST).map((rel) => {
    const hash = createHash('sha256').update(readFileSync(join(dir, rel))).digest('hex');
    return `${rel} ${hash}`;
  });
  return { digest: createHash('sha256').update(lines.join('\n')).digest('hex'), files: lines.length };
};

const readManifest = (dir) => {
  const path = join(dir, MANIFEST);
  if (!existsSync(path)) return null;
  const out = {};
  for (const line of readFileSync(path, 'utf8').split('\n')) {
    const m = line.match(/^(\w+)\s*=\s*"(.*)"\s*$/);
    if (m) out[m[1]] = m[2];
  }
  return out;
};

const crateVersion = () => {
  const manifest = readFileSync(join(crate, 'Cargo.toml'), 'utf8');
  const m = manifest.match(/^version\s*=\s*"([^"]+)"/m);
  return m ? m[1] : '';
};

const git = (cmd) => {
  try {
    return execFileSync('git', cmd, { cwd: crate, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
  } catch {
    return '';
  }
};

const vendored = resolve(target, dest);

if (check) {
  const manifest = readManifest(vendored);
  if (!manifest) {
    console.error(`no ${MANIFEST} in ${vendored}`);
    process.exit(1);
  }
  const { digest, files } = digestOf(vendored);
  const version = crateVersionIn(vendored);
  const problems = [];
  // `vendored` is the family key; `digest` is what the older files spelled it, so both read.
  const recorded = manifest.vendored ?? manifest.digest;
  if (digest !== recorded) problems.push(`digest ${digest} does not match the manifest's ${recorded}`);
  const prov = provenanceOf(vendored);
  if (!prov) {
    problems.push(`no substituted ${PROVENANCE} in the vendored copy: its provenance cannot be verified (an archive has one; a checkout does not)`);
  } else {
    if (manifest.commit !== prov.commit) problems.push(`manifest commit ${manifest.commit || '(empty)'} is not the archive's ${prov.commit}`);
    if (manifest.tag !== `v${manifest.version}`) problems.push(`manifest tag ${manifest.tag || '(empty)'} is not v${manifest.version}`);
    if (prov.tag !== manifest.tag) problems.push(`the archive says ${prov.tag || '(no tag)'}, the manifest says ${manifest.tag || '(empty)'}`);
    if (!prov.treeSha) {
      problems.push('the archive\'s PROVENANCE has no tree_sha256, so the files cannot be checked against it');
    } else {
      if (manifest.tree_sha256 !== prov.treeSha) problems.push(`manifest tree_sha256 ${manifest.tree_sha256 || '(empty)'} is not the archive's ${prov.treeSha}`);
      if (prov.treeSha !== digest) problems.push(`the files here hash to ${digest}, the archive's PROVENANCE says ${prov.treeSha}`);
    }
  }
  const contract = contractVersionOf(join(vendored, 'src', 'lib.rs'));
  if (contract && manifest.contract_version && contract !== manifest.contract_version) {
    problems.push(`the vendored crate declares contract ${contract}, the manifest records ${manifest.contract_version}`);
  }
  if (files !== Number(manifest.files)) problems.push(`${files} files, the manifest records ${manifest.files}`);
  if (version && version !== manifest.version) problems.push(`Cargo.toml says ${version}, the manifest says ${manifest.version}`);
  if (problems.length) {
    console.error(`vendored ${crateName} does not match ${MANIFEST}:`);
    for (const p of problems) console.error(`  - ${p}`);
    console.error(`  run node tools/sync-crate.mjs <app-repo-dir> from the ${crateName} checkout`);
    process.exit(1);
  }
  console.log(`${crateName} ${manifest.version} vendored copy matches ${MANIFEST} (${files} files, ${digest.slice(0, 16)}…)`);
  process.exit(0);
}

/// The commit a release archive was cut from, substituted by `git archive` into PROVENANCE.
/// A checkout keeps the placeholder, so `null` means "this is not an archive": the caller
/// then falls back to git, and --check treats it as a failure rather than a pass.
function provenanceOf(dir) {
  const file = join(dir, PROVENANCE);
  if (!existsSync(file)) return null;
  const text = readFileSync(file, 'utf8');
  if (text.includes('$Format:')) return null;
  const commit = (text.match(/^commit=([0-9a-f]{40})$/m) || [])[1];
  const tag = (text.match(/^tag=(\S+)$/m) || [])[1];
  const treeSha = (text.match(/^tree_sha256=([0-9a-f]{64})$/m) || [])[1];
  return commit ? { commit, tag, treeSha } : null;
}

function contractVersionOf(libRs) {
  const m = readFileSync(libRs, 'utf8').match(/CONTRACT_VERSION:\s*&str\s*=\s*"([^"]+)"/);
  return m ? m[1] : '';
}

function crateVersionIn(dir) {
  const manifest = join(dir, 'Cargo.toml');
  if (!existsSync(manifest)) return '';
  const m = readFileSync(manifest, 'utf8').match(/^version\s*=\s*"([^"]+)"/m);
  return m ? m[1] : '';
}

if (!existsSync(join(crate, 'Cargo.toml'))) {
  console.error(`sync mode needs a crate checkout: ${crate} has no Cargo.toml.`);
  console.error('Run this script from the crate repository (node tools/sync-crate.mjs <app-repo-dir>).');
  console.error('The copy inside an app repository is only for --check.');
  process.exit(2);
}

const version = crateVersion();
const prov = provenanceOf(crate);
// An extracted archive has no .git: there the archive is the only source of provenance and
// there is nothing to compare it with. A checkout must agree with its own PROVENANCE.
const inCheckout = existsSync(join(crate, '.git'));
const gitCommit = inCheckout ? git(['rev-parse', 'HEAD']) : '';
const commit = prov ? prov.commit : gitCommit;
if (prov && inCheckout && prov.commit !== gitCommit) {
  console.error(`refusing to vendor: PROVENANCE says ${prov.commit}, this checkout is at ${gitCommit}`);
  process.exit(1);
}
// The tag is derived, never typed: the release is the tag whose name is v<version>, and in a
// checkout that tag must point at the commit the archive records.
const tag = `v${version}`;
if (!prov) {
  if (!inCheckout) {
    console.error(`refusing to vendor: no ${PROVENANCE} and no checkout, so the commit is unknowable`);
    process.exit(1);
  }
  const points = git(['tag', '--points-at', 'HEAD']).split('\n').map((t) => t.trim());
  if (!points.includes(tag)) {
    console.error(`refusing to vendor: HEAD is not at ${tag} (tags here: ${points.filter(Boolean).join(', ') || 'none'})`);
    process.exit(1);
  }
}

// A crate that exists only on this machine cannot be vendored reproducibly, so a checkout that is
// dirty, or that does not say where it lives, is refused before anything is written.
const origin = inCheckout ? git(['remote', 'get-url', 'origin']) : '';
const sourceUrl = origin.replace(/\.git$/, '');
if (inCheckout) {
  const dirty = git(['status', '--porcelain']);
  if (dirty) {
    console.error(`refusing to vendor: ${crate} has uncommitted changes:\n${dirty}`);
    process.exit(1);
  }
  if (!sourceUrl) {
    console.error(`refusing to vendor: ${crate} has no origin remote, so where this crate lives is not recorded`);
    process.exit(1);
  }
}

rmSync(vendored, { recursive: true, force: true });
mkdirSync(vendored, { recursive: true });
for (const rel of walk(crate)) {
  const to = join(vendored, rel);
  mkdirSync(dirname(to), { recursive: true });
  cpSync(join(crate, rel), to);
}
const { digest, files } = digestOf(vendored);
// The archive says what its files should hash to; a copy that does not match it is not the release.
if (prov?.treeSha && prov.treeSha !== digest) {
  console.error(`refusing to vendor: the archive's PROVENANCE says tree_sha256 ${prov.treeSha}, these files hash to ${digest}`);
  process.exit(1);
}
const contractVersion = contractVersionOf(join(crate, 'src', 'lib.rs'));
const manifest = [
  '# Written by tools/sync-crate.mjs. Do not edit by hand.',
  '# `node tools/sync-crate.mjs --check .` verifies this copy.',
  '# These keys belong to the family, not to this crate: name, tag, commit, archive_sha256, source,',
  '# vendored, contract_version, tree_sha256. An app records the same eight whichever crate it',
  '# vendors. tree_sha256 comes from the archive\'s PROVENANCE, never typed.',
  `name = "${crateName}"`,
  `version = "${version}"`,
  `tag = "${tag}"`,
  `commit = "${commit}"`,
  `archive_sha256 = "${archiveSha}"`,
  `tree_sha256 = "${prov?.treeSha ?? digest}"`,
  `source = "${sourceUrl}"`,
  `contract_version = "${contractVersion}"`,
  `vendored = "${digest}"`,
  `files = "${files}"`,
  `synced_at = "${new Date().toISOString().replace(/\.\d+Z$/, 'Z')}"`,
  '',
].join('\n');
writeFileSync(join(vendored, MANIFEST), manifest);
console.log(`vendored ${crateName} ${version}${tag ? ` (${tag})` : ''} into ${vendored}: ${files} files, ${digest.slice(0, 16)}…`);
