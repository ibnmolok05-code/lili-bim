# bimcraft-kernel-pin

The pinned shared kernel. The crate holds no code of its own: `src/lib.rs` carries `KERNEL_REV`, the revision the
workspace pins, and one test sweeps a drawn profile through the kernel into a solid and measures it.

The pin itself is in the root `Cargo.toml`, `[workspace.dependencies]`: `lili-geom` at a revision, never a branch, and
`sketcore-record` at the revision lili-geom pins. Both are development dependencies here, because only the test uses
them. The revision is the same one LiliCad, Lili3D and LiliBuilding pin. Switching to a vendored copy or a submodule is
that one line and nothing else, documented in [the link to the shared kernel](../../docs/kernel-link.md).

`tests/kernel_pin.rs` builds a 100 x 60 mm rectangle through `loop_from_polyline` and `region_from_loops`, extrudes it
25 mm, and asserts the body measures 150,000 mm3 within 1e-6. It is the one check that the pin still resolves and still
does the thing every app in the family needs, and it runs in CI with `cargo test --workspace`. Moving the pin to a
revision that breaks it fails here, before an app finds out.

Every crate directory carries a `CLAUDE.md` and the root file links it (the `agent_docs` test in `crates/core`): this
note is the one for this crate, and a change of substance belongs here rather than in the root.

Run `cargo test -p bimcraft-kernel-pin` after touching the pin, and the root checks (`cargo fmt --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`) after any change.
