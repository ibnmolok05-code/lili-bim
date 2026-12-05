// The one walk over a crate's files, shared by the release tool and the vendoring tool.
//
// Both write or check the same tree_sha256, so both must see the same files in the same order:
// names sorted per directory, directories walked in sorted order, .git/target/tools skipped, and
// PROVENANCE and the vendoring manifest left out because they describe the tree rather than being
// part of it. Two copies of this rule drifted apart once and every app refused the archive.
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, sep } from 'node:path';

export const PROVENANCE = 'PROVENANCE';
export const MANIFEST = 'VENDORED.toml';
const SKIP_DIRS = new Set(['.git', 'target', 'tools', 'node_modules']);
const SKIP_FILES = new Set([PROVENANCE, MANIFEST, '.gitignore']);

/// Every file of the tree at `dir` that a crate is made of, in the one order both tools hash.
export function walk(dir, base = dir) {
  const out = [];
  for (const name of readdirSync(dir).sort()) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) {
      if (SKIP_DIRS.has(name)) continue;
      out.push(...walk(full, base));
    } else if (!SKIP_FILES.has(name)) {
      out.push(relative(base, full).split(sep).join('/'));
    }
  }
  return out;
}

/// The recipe, in the words a reader needs to reproduce a digest without reading this file.
export function recipe() {
  const shell = [
    "  shell  cd <crate> && find . -type f -not -path './tools/*' -not -path './target/*' \\",
    "           -not -path './.git/*' -not -name PROVENANCE -not -name .gitignore \\",
    "           -not -name VENDORED.toml | sed 's|^\\./||' | sed 's|/|\\x01|g' \\",
    "           | LC_ALL=C sort | sed 's|\\x01|/|g' \\",
    "           | while IFS= read -r p; do printf '%s %s\\n' \"$p\" \"$(sha256sum \"$p\" | cut -d' ' -f1)\"; done \\",
    "           | head -c -1 | sha256sum",
    "         (sorting with '/' as byte 0x01 is what makes a flat sort agree with the walk order.)",
  ].join('\n');
  return `tree_sha256 recipe (tools/tree.mjs is the implementation):
  files  every file under the crate root, except PROVENANCE, .gitignore, VENDORED.toml, and
         anything under .git/, target/, tools/ or node_modules/. Paths are relative to the crate
         root, '/'-separated, with no leading './'.
  order  the tree walked one directory at a time, entry names sorted per directory (byte order),
         descending depth-first. That is NOT a flat sort of the paths: 'tests/oracle.rs' comes
         after 'tests/oracle/gen.py', because the directory is entered first. A flat sort of the
         same files gives a different digest, which is the mistake this note exists to prevent.
  line   '<relative path>' + one space + sha256 of the file's bytes, lowercase hex
  body   the lines joined with a newline, and no trailing newline
  value  sha256 of that body
${shell}
  cargo  Cargo.lock is part of the digest, so never run cargo inside a vendored copy: a build
         rewrites the lock and the copy stops matching. Build the app, not vendor/.`;
}

/// The digest over `dir`: sha256 of the "path sha256" lines in walk order.
export function digestOf(dir) {
  const files = walk(dir);
  const lines = files.map((rel) => `${rel} ${createHash('sha256').update(readFileSync(join(dir, rel))).digest('hex')}`);
  return { digest: createHash('sha256').update(lines.join('\n')).digest('hex'), files: files.length };
}
