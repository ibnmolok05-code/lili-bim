#!/usr/bin/env node
// Write PROVENANCE before a release is tagged, so an archive can say what it is.
//
//   node tools/release.mjs           # writes PROVENANCE for the version in Cargo.toml
//   node tools/release.mjs --check   # verifies PROVENANCE matches the tree, writes nothing
//
// PROVENANCE carries four facts:
//   commit        filled by `git archive` (export-subst); a checkout keeps the placeholder
//   tree          the git tree id, filled the same way
//   tag           v<version>, so a reader never has to guess or type it
//   tree_sha256   sha256 over the sorted "path sha256" lines of the files an app vendors: every
//                 tracked file except PROVENANCE, .gitignore and tools/. Writing this line does not
//                 change the value it records, and the vendoring tool recomputes it from the copy.
//
// That last one is the one that matters when a crate is vendored: it covers the content, so a
// file edited after the tag stops matching, and the vendoring tool can recompute it from an
// extracted archive and refuse the copy if it disagrees.
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, readdirSync, statSync } from 'node:fs';
import { dirname, join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..');
const PROVENANCE = 'PROVENANCE';
const git = (args) => execFileSync('git', args, { cwd: repo, encoding: 'utf8' });

const version = readFileSync(join(repo, 'Cargo.toml'), 'utf8').match(/^version\s*=\s*"([^"]+)"/m)[1];
const tag = `v${version}`;

// The same set tools/sync-crate.mjs copies into an app: everything tracked except this
// file, the .gitignore, and tools/ (a gate script is not part of the crate an app vendors). A
// digest over a different set could not be recomputed from the vendored copy, which is the whole
// point of recording it.
const SKIP = new Set([PROVENANCE, '.gitignore']);
// The vendoring tool walks the tree one directory at a time, names sorted per directory, and
// hashes the lines in that order. A flat sort of the tracked paths gives a different order as soon
// as there is a nested directory, so this must walk the same way or the two values never agree.
const walk = (dir, base = dir) => {
  const out = [];
  for (const name of readdirSync(dir).sort()) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) {
      if (name === '.git' || name === 'target' || name === 'tools') continue;
      out.push(...walk(full, base));
    } else if (!SKIP.has(name)) {
      out.push(relative(base, full).split(sep).join('/'));
    }
  }
  return out;
};
const tracked = walk(repo).filter((p) => !p.startsWith('tools/'));
const lines = tracked.map((rel) => {
  const hash = createHash('sha256').update(readFileSync(join(repo, rel))).digest('hex');
  return `${rel} ${hash}`;
});
const treeSha = createHash('sha256').update(lines.join('\n')).digest('hex');

const body = `# Written by tools/release.mjs before the tag, and filled by git archive on the way out.
# In a checkout commit and tree stay unsubstituted on purpose, so a checkout is never mistaken
# for an archive. tree_sha256 covers every tracked file except this one.
commit=$Format:%H$
tree=$Format:%T$
tag=${tag}
tree_sha256=${treeSha}
`;

// `--selftest <archive.tar.gz>` is the gate that runs before a tag: it vendors the archive into a
// temporary app tree and checks the promises the tool makes, so a broken release is something that
// cannot be tagged rather than something a person has to notice. Two releases in a row broke in
// this tool (0.1.9 and 0.1.12) and both were caught by hand, which is not a control.
if (process.argv.includes('--selftest')) {
  const archive = process.argv[process.argv.indexOf('--selftest') + 1];
  if (!archive) {
    console.error('usage: node tools/release.mjs --selftest <archive.tar.gz>');
    process.exit(2);
  }
  const { mkdtempSync, mkdirSync: mk, rmSync: rm, readFileSync: rf, writeFileSync: wf, appendFileSync } = await import('node:fs');
  const { spawnSync } = await import('node:child_process');
  const { tmpdir } = await import('node:os');
  const { createHash: ch } = await import('node:crypto');
  const run = (args, cwd) => {
    const r = spawnSync('node', args, { cwd, encoding: 'utf8' });
    return { code: r.status ?? 1, out: `${r.stdout ?? ''}${r.stderr ?? ''}` };
  };
  const failures = [];
  const work = mkdtempSync(join(tmpdir(), 'lili-selftest-'));
  try {
    const sha = ch('sha256').update(rf(archive)).digest('hex');
    execFileSync('tar', ['xzf', archive, '-C', work]);
    const [crateDir] = readdirSync(work);
    const cratePath = join(work, crateDir);
    const tool = join(cratePath, 'tools', 'sync-crate.mjs');
    const app = join(work, 'app');
    mk(app, { recursive: true });

    // A crate that is not rustfmt-clean poisons every app's fmt gate: the vendored copy cannot be
    // reformatted without breaking its digest, and reformatting anything else does not help, so each
    // app inherits a failure it cannot fix. The check runs inside the archive that would be tagged.
    const cargo = process.env.CARGO || 'cargo';
    const fmt = spawnSync(cargo, ['fmt', '--all', '--', '--check'], { cwd: cratePath, encoding: 'utf8' });
    if (fmt.error) {
      failures.push(`could not run ${cargo} fmt: ${fmt.error.message}`);
    } else if (fmt.status !== 0) {
      const said = `${fmt.stdout ?? ''}${fmt.stderr ?? ''}`.trim().split('\n').filter(Boolean).slice(0, 4).join(' | ');
      failures.push(`cargo fmt --all -- --check failed inside the archive (exit ${fmt.status}): ${said || '(no output)'}`);
    }

    const vendor = run([tool, '--archive-sha256', sha, app], cratePath);
    if (vendor.code !== 0) {
      // Everything after this reads the vendored copy, so a failed vendoring is reported as itself
      // rather than as a crash on a missing path.
      failures.push(`vendoring the archive failed: ${vendor.out.trim()}`);
      console.error(failures.map((f) => `fail  ${f}`).join('\n'));
      console.error('\nno tag: the archive does not survive its own tool');
      process.exit(1);
    }
    const crateName = rf(join(cratePath, 'Cargo.toml'), 'utf8').match(/^name\s*=\s*"([^"]+)"/m)?.[1];
    if (!crateName) {
      console.error('fail  the archive\'s Cargo.toml has no package name');
      process.exit(1);
    }
    const vendored = join(app, 'vendor', crateName); // sync-crate.mjs defaults to vendor/<crate>

    const clean = run([tool, '--check', app], cratePath);
    if (clean.code !== 0) failures.push(`--check failed on an untouched copy: ${clean.out.trim()}`);

    const victim = join(vendored, 'src', 'lib.rs');
    appendFileSync(victim, '\n// tampered\n');
    const dirty = run([tool, '--check', app], cratePath);
    if (dirty.code === 0) failures.push('--check passed after a vendored file was edited');
    else {
      if (!dirty.out.includes('does not match the manifest')) failures.push(`--check did not report the manifest mismatch: ${dirty.out.trim()}`);
      if (!dirty.out.includes("the archive's PROVENANCE says")) failures.push(`--check did not compare against PROVENANCE: ${dirty.out.trim()}`);
    }

    // An archive whose PROVENANCE disagrees with its own files must be refused, not warned about.
    // The tampering is in a second extraction, because vendoring reads PROVENANCE from the source
    // crate and replaces the app's copy: editing the app's copy tests nothing.
    const tamperedRoot = join(work, 'tampered');
    mk(tamperedRoot, { recursive: true });
    execFileSync('tar', ['xzf', archive, '-C', tamperedRoot]);
    const tamperedCrate = join(tamperedRoot, crateDir);
    const prov = join(tamperedCrate, 'PROVENANCE');
    wf(prov, rf(prov, 'utf8').replace(/^tree_sha256=.*$/m, `tree_sha256=${'0'.repeat(64)}`));
    const fresh = join(work, 'app2');
    mk(fresh, { recursive: true });
    const refused = run([join(tamperedCrate, 'tools', 'sync-crate.mjs'), '--archive-sha256', sha, fresh], tamperedCrate);
    if (refused.code === 0) failures.push('vendoring succeeded although the copy disagreed with its PROVENANCE');
    else if (!refused.out.includes('tree_sha256')) failures.push(`the refusal did not name tree_sha256: ${refused.out.trim()}`);

    // A flag the tool does not know must not become the destination. `--help` used to vendor into a
    // directory named `--help` and exit zero, so the gate runs the flags an operator might mistype.
    for (const flag of ['--help', '--chek', '--dry-run']) {
      const before = new Set(readdirSync(cratePath));
      const r = run([tool, flag, app], cratePath);
      const created = readdirSync(cratePath).filter((n) => !before.has(n));
      if (flag === '--help') {
        if (r.code !== 0) failures.push(`--help exited ${r.code}`);
        if (!r.out.includes('usage:')) failures.push(`--help did not print usage: ${r.out.trim()}`);
      } else {
        if (r.code === 0) failures.push(`${flag} exited zero`);
        if (!r.out.includes('unknown option')) failures.push(`${flag} was not refused as unknown: ${r.out.trim()}`);
      }
      if (created.length) failures.push(`${flag} created ${created.join(', ')} in the crate directory`);
    }
    const noValue = run([tool, '--dest'], cratePath);
    if (noValue.code === 0) failures.push('--dest with no value exited zero');

    if (failures.length) {
      console.error(failures.map((f) => `fail  ${f}`).join('\n'));
      console.error('\nno tag: the archive does not survive its own tool');
      process.exit(1);
    }
    console.log(`ok  the archive is rustfmt-clean, vendors, passes --check, fails --check when edited, and refuses a PROVENANCE mismatch (${sha.slice(0, 16)}…)`);
    process.exit(0);
  } finally {
    rm(work, { recursive: true, force: true });
  }
}

if (process.argv.includes('--check')) {
  const current = readFileSync(join(repo, PROVENANCE), 'utf8');
  const read = (key) => (current.match(new RegExp(`^${key}=(.*)$`, 'm')) || [])[1]?.trim();
  const problems = [];
  if (read('tag') !== tag) problems.push(`tag is ${read('tag') || '(absent)'}, expected ${tag}`);
  if (read('tree_sha256') !== treeSha) problems.push(`tree_sha256 is ${read('tree_sha256') || '(absent)'}, expected ${treeSha}`);
  if (problems.length) {
    console.error(problems.map((p) => `fail  PROVENANCE: ${p}`).join('\n'));
    process.exit(1);
  }
  console.log(`ok  PROVENANCE matches the tree: ${tag}, ${tracked.length} files, ${treeSha.slice(0, 16)}…`);
  process.exit(0);
}

writeFileSync(join(repo, PROVENANCE), body);
console.log(`PROVENANCE written for ${tag}: ${tracked.length} files, tree_sha256 ${treeSha}`);
