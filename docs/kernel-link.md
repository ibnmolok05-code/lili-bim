# The link to the shared kernel (lili-geom)

LiliBIM is one of the Lili apps that sweep profiles into solids, and every one of them uses the same
kernel. This repository takes it through one pinned revision and checks it with one test.

## The pinned revision

`Cargo.toml`, `[workspace.dependencies]`:

```toml
lili-geom = { git = "https://github.com/ibnmolok05-code/lili-geom", tag = "v0.3.1" }
```

Pinned to a release tag, never a branch, so the kernel cannot move under a build: `v0.3.1`, which is
commit 2264afd, and `Cargo.lock` holds that commit. LiliCad, Lili3D and LiliBuilding pin the same
tag. `sketcore-record` is pinned the same way, at the revision lili-geom itself pins.

## What the app asks it for

`crates/kernel-pin` carries the pin and the two calls the app makes: `ring_area`, the area a closed
ring of points encloses, by the kernel's own sum over its segments; and `swept_volume`, a closed
section profile swept straight up by a height, extruded by the kernel and measured by it.

`ring_area` is the one that reaches furthest. `geom::area` (`crates/core/src/geom.rs`) is the ring
area every plan area in the app is made of — a wall's prisms, a floor's pieces, a roof's faces, a
ceiling's slabs, a room's outline, a schedule's areas, a family's outlines, a drawing's filled
regions — so the kernel measures all of them. The app's own shoelace sum survives as `app_area`, the
answer for a ring the kernel declines (fewer than three points, or a number that is not finite).

`swept_volume` measures concrete. A column's or a footing's (`quantities::column_take`), a beam's and
a strip footing's (`quantities::run_take` through `section_swept`), a wall's (`walls::prism_volume`)
and a mullion's `GrossVolume` in the IFC export all take it. Each keeps the section's own area as the
fallback for a section the kernel cannot measure: a round one, whose circle handed over as a ring of
straight segments would be measured as that polygon and not as the pi r^2 the formwork beside it is
counted from; a profiled one, which is not the rectangle it would be handed; and a wall whose top
tilts across its plan, which `walls::prismatoid` answers because the kernel has no prism with a
sloped top.

The rest of the app is still its own geometry, and [kernel-coverage](areas/kernel-coverage.md) is the
count of it: what each remaining number is, where it is worked out, and whether the kernel has a call
that should own it or the gap belongs in `lili-geom`.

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
