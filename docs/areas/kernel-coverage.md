# Where LiliBIM computes geometry, and whose measurement it is

Every Lili program sweeps profiles into solids, and one kernel, [lili-geom](https://github.com/ibnmolok05-code/lili-geom),
does it for all of them. This page is the count of where LiliBIM still works a geometric number out for itself, what
that number is used for, and whether the kernel has a call that should own it. It is written to be read as a work list,
not as a claim: most of this app's geometry is still its own, and the moves are named one at a time.

The link itself is [`docs/kernel-link.md`](../kernel-link.md): one pinned tag in `Cargo.toml`, one crate
(`crates/kernel-pin`) that every call goes through, and a fallback beside each move so a profile the kernel declines is
still answered.

## What counts as "on the kernel"

A number is the kernel's when the app asks `bimcraft_kernel_pin` for it and the app's own working survives only as the
answer for input the kernel refuses. A move is not "call the kernel and keep both": it is one instrumented path, and the
app's own sum named and documented as the fallback. That is what the columns, the walls and now the areas and the beams
look like.

A computation is *deliberately* local when the kernel cannot express it, or when the cost of expressing it is a worse
product: the family solids and the display meshes below are the two cases, and each says why.

## What the kernel offers, at the pinned tag

`v0.3.1` (commit `2264afd`), the tag LiliCad and Lili3D pin too. Of the public surface, the calls a BIM application has
some use for:

- `loop_area(&Loop2) -> Option<f64>` — the area a closed loop encloses, exact for lines and arcs, `None` for a loop with
  a Bézier or a conic in it.
- `swept_volume(&Region2, height) -> Option<f64>` — a region swept straight up, without building the solid.
- `wall(centreline, thickness, height, openings) -> Body`, `wall_plan(centreline, thickness)` — a wall as one exact
  solid, mitred at its corners, its openings cut by booleans.
- `extrude`, `revolve`, `loft`, `sweep`, `box_solid`, `cylinder`, `sphere`, `torus` — solids from profiles and
  primitives.
- `boolean`, `union_all`, `split_by_plane`, `transform`, `place_matrix` — solids combined and placed.
- `measure`, `measure_mass` — volume, area, centroid and box of a body, integrated on its exact surfaces.
- `body_distance`, `tessellate`, `mesh_body`, `step_export`, `step_import`, fillets, chamfers, healing.

`crates/kernel-pin` exposes two of those to the app: `ring_area` (this branch) and `swept_volume`.

## Areas

| What | Where | Whose |
| --- | --- | --- |
| A ring's signed area | `geom.rs:101` `area` | **Kernel** (`kernel_pin::ring_area` → `lili_geom::loop_area`); the app's own sum at `geom.rs:117` `app_area` answers only a ring the kernel declines |
| A region: outer less its islands | `geom.rs:564` `Region::area` | Kernel, through `geom::area` |
| A sketch's profile | `sketch.rs:340` `Profile::area` | Kernel, through `Region::area` |
| A steel section's area, six shapes with fillets | `profiles.rs:357` `Profile::area` | Local — analytic from the plates; kernel gap |
| A family piece's mesh area | `adaptive/geometry.rs:71` | Local — from its triangles; kernel gap |

`geom::area` is the one that matters: it is the ring area every plan area in the app is made of, and there are **169
call sites outside `*tests*.rs`**. By module, the heaviest are `commands.rs` (26), `model.rs` (21), `import.rs` (15),
`view3d.rs` (12), `triangulation.rs` (8), `skeleton.rs` (8), `ifc.rs` (8), `walls.rs` (7), `sketch.rs` (7), `family.rs`
(7), `render.rs` (5), `stairs.rs` (4), `walls/profile.rs`, `view3d/caps.rs`, `ramps.rs`, `profiles.rs` and `massing.rs`
(3 each). Through it, a wall's prisms, a floor's pieces, a roof's faces, a ceiling's slabs, a room's outline, a
schedule's area, a mass floor, a stair's treads and a filled drawing region are all the kernel's number.

## Volumes

| What | Where | Whose |
| --- | --- | --- |
| A column's or a footing's concrete | `quantities.rs:271` `column_take` | **Kernel** (`kernel_swept` → `swept_volume`); a round or profiled section keeps its own area |
| A beam's and a strip footing's concrete | `quantities.rs:162` `run_take` → `section_swept` (`:189`) | **Kernel** (this branch); a round or profiled section keeps its own area |
| A wall's volume, top parallel to bottom | `walls.rs:1311` `prism_volume` → `:1318` `kernel_prism_volume` | **Kernel** (`swept_volume`) |
| A wall's volume, top tilting across the plan | `walls.rs:1332` `prismatoid` | Local — the kernel has no prism with a sloped top; kernel gap |
| A floor's, ceiling's and roof's volume | `model.rs:7476`, `:7500`, `:7513` | Kernel's area (`geom::area`) × the app's rise, and the rise is read at the app's centroid — so the area is the kernel's and the product is the app's |
| A mullion's `GrossVolume` in the IFC | `ifc.rs` (`kernel_swept`) | **Kernel** |
| A closed polyhedron's volume | `model.rs:928` `volume(&Polyhedron)` | Local — divergence theorem over its faces; kernel gap (it measures a `Body`, not corners and faces) |
| A mass's volume between two levels | `model.rs:7080` `mass_volume` | Kernel's area, the app's product |
| A toposolid's volume | `model.rs:7689` | Local, through `volume(&Polyhedron)` |

## Lengths

| What | Where | Whose |
| --- | --- | --- |
| A point's or a vector's length | `geom.rs:37` `P2::length` | Local — `hypot`, arithmetic rather than geometry |
| A ring's perimeter | `geom.rs:138`, `geom.rs:567` `Region::perimeter` | Local — a sum of distances; kernel gap |
| A ring's perimeter, again, inside the IFC writer | `ifc.rs:1544` `fn perimeter` | Local, and a duplicate of the line above: it should call it |
| A run's length and plan length | `runs.rs:108`, `:113` | Local — segment sums; kernel gap |
| A line's, a ramp's, a curtain surface's length | `lines.rs:134`, `ramps.rs:71`, `curtain/surface.rs:61` | Local |
| A curve's length (arc, spline) | `curves.rs:334` | Local — exact for an arc, sampled for a spline; kernel gap |
| A rebar path's length | `rebar.rs:23` | Local — a polyline sum; kernel gap |
| A 3D dimension's length | `dims3d.rs:55` | Local |

## Solid modelling, display and derivation: deliberately local

- **A family's solids and its voids** (`family.rs`, `csg.rs`): convex polygons in a BSP, as csg.js does it. The decision
  and its reason are in [`kernel-link.md`](../kernel-link.md): a family's solid has no swept-solid parameter form, so IFC
  written from a kernel body would be a triangulated shell where the app writes a solid today. This is not a gap; it is a
  product decision, and moving it would change what a user's file contains.
- **Triangulation** (`triangulation.rs`): a constrained Delaunay in plan on a 0.01 mm grid, for a shaped floor's or a flat
  roof's top and for filled display. The kernel's `Region2Geom::triangulate` slabs by height; it is not a CDT with
  interior points.
- **The straight skeleton** (`skeleton.rs`): a roof's hips, valleys and ridges from its footprint. The kernel has no
  skeleton.
- **The 3D view's meshes and rasteriser** (`view3d.rs`, `view3d/gpu.rs`, `view3d/caps.rs`): display only.
- **Picking and snapping** (`snap.rs`, `align.rs`, `alignment.rs`, `geom.rs`'s `ray_hit`, `contains`, `clip`): predicates
  on what is under the cursor, not measurements of a building.
- **Property boundaries** (`site.rs`): bearings and closure.
- **Shared coordinates** (`coordinates.rs`): the transform to a project's survey point.
- **Units** (`units.rs:147`, `:152`): mm² to m²/ft² and mm³ to m³/ft³ for display. Not geometry, and not the kernel's
  job: the kernel is millimetres throughout, as every file and command is.

## Kernel gaps, in the order they cost the app

Six of them are calls `lili-geom` does not have. The seventh is not a gap in the kernel at all, and is listed with the
rest because the work is still the app's.

1. **A loop's centroid.** `geom::centroid` (`geom.rs:122`) has 22 call sites, and a floor's or a roof's volume needs an
   area *and* a centroid for each piece. The kernel's 2D traits already have a centroid — `Loop2Geom::centroid`, in
   `lili-geom-core` — but `lili-geom` re-exports nothing of `lili-geom-core`, so the app cannot reach it, and it is
   area-weighted on the sampled polyline rather than exact for a loop's arcs. Either way the app needs a call it can make.
2. **A loop's length.** No call for the length round a closed loop, and `Seg2` carries no length of its own; four modules
   sum segment distances by hand.
3. **A closed polyhedron given as corners and faces.** `model::volume` is the divergence theorem over `(corners, faces)`;
   the kernel measures a `Body`, which means `mesh_body` per query, and its mesh measure normalises the sign of a closed
   inside-out mesh, which changes what an inverted solid reports.
4. **A prism whose top is not parallel to its bottom.** `walls::prismatoid` answers it today; `swept_volume` takes one
   height. Its exact volume is the section's area times the top's height at the section's centroid, so this one waits on
   the centroid above.
5. **A steel section's properties from its plates** (`profiles.rs`): area and perimeter for six shapes, with fillets.
   Nothing parametric belongs in a B-rep kernel, so what this really needs is the section's drawn outline carrying its
   fillets as arcs, and the kernel's area and length measuring that.
6. **A constrained triangulation with interior points**, for shape editing. The kernel's `Region2Geom::triangulate` slabs
   by height; it is not a CDT with interior points.
7. **Not a gap: a 2D boolean of regions.** `lili_geom::planar_regions_boolean` is public and does it
   (`crates/lili-geom/src/prism.rs`). The work here is the app's: rooms and family outlines compute their own booleans,
   and moving one of them is a change to what a schedule and an IFC space report, so it wants one caller proved against
   the current result before rooms are touched.

## The numbers, and how to read a move

Each move onto the kernel prints the app's number beside the kernel's, on a case with an exact answer, under its own CI
step:

```sh
cargo test -p bimcraft-core --lib ring_area -- --nocapture    # RING AREA: …
cargo test -p bimcraft-core --lib wall_volume -- --nocapture  # WALL VOLUME: …
cargo test -p bimcraft-core --lib member_volume -- --nocapture # MEMBER VOLUME: …
cargo test -p bimcraft-core --lib beam_volume -- --nocapture  # BEAM VOLUME: …
cargo test -p bimcraft-kernel-pin                             # the pin, and the kernel's own numbers
```

A move is done when the two numbers are one number, the app's own sum survives only as a named fallback, and the
fallback's case has a test of its own (a two-point ring, a circle, a profile that crosses itself).

## What is not 100%, said plainly

This branch makes every plan area and a beam's concrete the kernel's. The measurement layer is now the kernel's wherever
the kernel has a call for it. What is left is what the gaps above list: a centroid, a length, a polyhedron's volume, a
tilted prism, a steel section, a triangulation — and the app-side booleans. Until those exist in `lili-geom`, "every
number in the app is the kernel's" is not true, and no workaround in the app would make it true — which is why they are
listed here rather than worked around.

One cost is not in any of the above: `lili-geom` is pinned by LiliCad and Lili3D as well. A gap closed in the kernel
needs a tag, and all three applications re-pinned to it, or BIM's pin and its siblings' drift apart.
