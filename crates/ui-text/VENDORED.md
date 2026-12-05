# Vendored: lili-ui-text

Copied unchanged from `lili-3d/crates/ui-text` (commit as cloned on 5 Dec 2026) so this app can
use the family's bidi pass before `lili-interop` carries it. Replace this directory with the
`lili-interop` dependency as soon as that crate exposes it; do not edit the copy.

It is excluded from the workspace members on purpose: its own tests call `unwrap`, which this
workspace denies, and the point of a vendored copy is to stay identical to its source.
