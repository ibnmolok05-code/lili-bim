# The link to the shared kernel (lili-geom)

LiliBIM is one of the Lili apps that sweep profiles into solids, and every one of them uses the same
kernel. This repository takes it through one pinned revision and checks it with one test.

## The pinned revision

`Cargo.toml`, `[workspace.dependencies]`:

```toml
lili-geom = { git = "https://github.com/ibnmolok05-code/lili-geom", tag = "v0.2.0" }
```

Pinned to a release tag, never a branch, so the kernel cannot move under a build: `v0.2.0`, which is
commit deb90cd, and `Cargo.lock` holds that commit. LiliCad, Lili3D and LiliBuilding pin the same
tag. `sketcore-record` is pinned the same way, at the revision lili-geom itself pins.

## What the app asks it for

`crates/kernel-pin` carries the pin and the one call the app makes: `swept_volume`, a closed section
profile swept straight up by a height, extruded by the kernel and measured by it.

A column's concrete is that solid. `quantities` (`crates/core/src/quantities.rs`, `column_take`) hands
the kernel the column's section rectangle and its height and takes the volume back, instead of
working the section's area out itself. The fallback is the section's own area by the height, so a
profile the kernel declines (one that crosses itself, or encloses nothing) still answers. A round
column and a column with a steel profile keep their own measurement: a tessellated circle is not the
pi r^2 the formwork beside it is counted from, and a profiled column is a `Weight`, not concrete.

Everything else in the app is still its own geometry: every other element's volume, every 3D solid and
every view, walls, floors, roofs, stairs, and the IFC it writes. The next kind to move is the beam's,
which is the same section by its length.

Family forms are not going to move. A family's solid (`family::sweep`, `family::revolve`, cut by
voids) has no swept-solid parameter form, so IFC written from a kernel body would be a triangulated
shell where the app writes a solid today, and LiliBIM is sold to people who open their models in
another BIM tool. It stays on the app's own geometry: not replaced, and the reason is here.

`crates/kernel-pin/tests/kernel_pin.rs` also holds the pin's smoke test, which builds a 100 x 60 mm
rectangle through the kernel, extrudes it 25 mm and asserts the 150,000 mm3 the analytic volume says.

## Switching to a vendored copy or a submodule

One line. In `Cargo.toml`, `[workspace.dependencies]`, replace the `git = ...` entry above with:

```toml
lili-geom = { path = "vendor/lili-geom/crates/lili-geom" }
```

`vendor/lili-geom` is either a copy (a vendored kernel) or a git submodule; the line is the same
either way, and no crate changes, because each takes the kernel through `[workspace.dependencies]`.
Do the switch if the kernel goes private: a public repository cannot fetch a private one without a
token, and a token in a public repository is a leak.

## Running the test

```sh
cargo test -p bimcraft-kernel-pin
```

The app path is checked in `crates/core` with the rest of the quantities:
`cargo test -p bimcraft-core a_columns_volume_is_measured_by_the_shared_kernel`.
