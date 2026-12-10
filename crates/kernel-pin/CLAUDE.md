# bimcraft-kernel-pin

The pinned shared kernel, and the app's one call into it. `src/lib.rs` carries `KERNEL_REV`, the revision the
workspace pins, and `swept_volume`: a closed section profile swept up by a height, extruded and measured by the kernel.
`quantities` measures a column's concrete with it (`crates/core/src/quantities.rs`, `column_take`), falling back to the
section's own area when the kernel declines the profile.

The pin itself is in the root `Cargo.toml`, `[workspace.dependencies]`: `lili-geom` at the `v0.2.0` tag (commit deb90cd), never a branch, and
`sketcore-record` at the revision lili-geom pins. Both are dependencies here, because `swept_volume` uses them. The revision is the same one LiliCad, Lili3D and LiliBuilding pin. Switching to a vendored copy or a submodule is
that one line and nothing else, documented in [the link to the shared kernel](../../docs/kernel-link.md).

`tests/kernel_pin.rs` builds a 100 x 60 mm rectangle through `loop_from_polyline` and `region_from_loops`, extrudes it
25 mm, and asserts the body measures 150,000 mm3 within 1e-6; it also holds `swept_volume` to that same body, and to
`None` for a profile that crosses itself. It is the one check that the pin still resolves and still
does the thing every app in the family needs, and it runs in CI with `cargo test --workspace`. Moving the pin to a
revision that breaks it fails here, before an app finds out.

Every crate directory carries a `CLAUDE.md` and the root file links it (the `agent_docs` test in `crates/core`): this
note is the one for this crate, and a change of substance belongs here rather than in the root.

Run `cargo test -p bimcraft-kernel-pin` after touching the pin, and the root checks (`cargo fmt --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`) after any change.
