#!/bin/sh
# Check the formatting of every Rust file this repo owns, and none that it vendors.
#
# `cargo fmt --all` and `cargo fmt -p <crate>` both reach into a vendored crate when it is a path
# dependency, so an app inherits a fmt failure inside a copy it is not allowed to reformat: editing
# the vendored file breaks the digest that proves it matches its tag. rustfmt's own `ignore` key
# would express the boundary, but it is nightly-only and does nothing on stable.
#
# The file list is the boundary instead: git's tracked files are exactly the ones the repo owns,
# minus anything under vendor/.
#
#   tools/fmt-check.sh          check
#   tools/fmt-check.sh --write  reformat in place
set -eu

root=$(git rev-parse --show-toplevel)
cd "$root"

write=0
case "${1:-}" in
  --write) write=1 ;;
  --help|-h) sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
  '') ;;
  *) echo "error: unknown option $1" >&2; echo "usage: tools/fmt-check.sh [--write]" >&2; exit 2 ;;
esac

edition=2021
if [ -f Cargo.toml ]; then
  found=$(sed -n 's/^edition *= *"\([0-9]*\)".*/\1/p' Cargo.toml | head -1)
  [ -n "$found" ] && edition=$found
fi

files=$(git ls-files '*.rs' | grep -v -e '^vendor/' -e '/vendor/' || true)
if [ -z "$files" ]; then
  echo "ok  no Rust files outside vendor/"
  exit 0
fi
count=$(printf '%s\n' "$files" | wc -l | tr -d ' ')

rustfmt_bin=${RUSTFMT:-rustfmt}
if ! command -v "$rustfmt_bin" >/dev/null 2>&1; then
  echo "error: rustfmt not found; install it with: rustup component add rustfmt" >&2
  exit 2
fi

mode=--check
[ "$write" = 1 ] && mode=

out=$(printf '%s\n' "$files" | xargs "$rustfmt_bin" --edition "$edition" $mode 2>&1) || {
  printf '%s\n' "$out"
  echo "fail  $count files checked, the diff above is what rustfmt wants" >&2
  echo "      run tools/fmt-check.sh --write to apply it" >&2
  exit 1
}
echo "ok  $count Rust files outside vendor/ are rustfmt-clean (edition $edition)"
