# Checks before anything leaves

Two failures taught these. Both were cheap to catch and expensive to ship.

## The archive is what gets checked

`cargo metadata` resolves the workspace before any archive leaves this repository. Run it on a clean
extraction of the archive itself, not on the working tree: the working tree carries uncommitted
files and a stale `Cargo.lock`, and neither of those is what the person building it receives.

    rm -rf /tmp/check && mkdir -p /tmp/check
    tar -xzf <archive> -C /tmp/check
    (cd /tmp/check && cargo metadata --format-version 1 > /dev/null)

Exit 0 or the archive does not go out. Not `--offline`: a dependency that is in the lock but not yet
in the local cache is a network question, and the build has a network. A manifest that cannot be
parsed, a package with no workspace root, or a member that is missing are the errors this looks for,
and none of them needs one. What this catches: a manifest that cannot be parsed, a
package that inherits from a workspace root it cannot find, a dependency that is not in the lock,
a member that was left out of `members`. None of those need a compiler, and all of them stop the
build before the first line of Rust is read.

Why the tar: an archive was sent with `crates/ui-text` in the workspace's `exclude` while its own
manifest asked to inherit `version`, `edition` and `lints` from the workspace root. An excluded
package has no root to inherit from, so cargo refused the workspace and the build never started.
The working tree looked fine; the archive did not.

## A vendored crate is checked the moment it arrives

Every crate vendored into this repository gets the same `cargo metadata` check before it goes into
anything anyone builds, and its own `VENDORED` note says where it came from, which tag, and every
edit made to it. A vendored crate carries its own manifest: its own workspace table, its own
edition, its own dependencies, its own tests. Copying the files is not the same as fitting them in.

`crates/lili-interop` is the one here today. A vendored copy with no consumer is not kept: it
drifts from the family version while its digest keeps confirming the stale copy is the stale
copy. Vendor it when something uses it, at the version current then, with a fresh digest.
