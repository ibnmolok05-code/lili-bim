# The thin layer: filling a `Snapshot` from a Lili BIM model

`crates/compliance` is finished and tested on its own (50 tests). What is missing is one function in the app that fills
[`snapshot::Snapshot`](src/snapshot.rs) from `bimcraft_core::model::Model`, and a rules screen and a panel around it.

This file exists so that work is mechanical for whoever has a machine where `bimcraft-core` compiles. It names the APIs,
the convention for each, and the one mistake that would produce a **wrong number** instead of a "not checkable" result.
That distinction is the whole point: a rule that passes on a wrong number is worse than a rule that says it could not
check.

Every name below was read in the source at commit `28722c9` (branch `lili/ar-catalog`); the file and line are given with
each one. Section 4 lists them together so a reviewer can check the file rather than trust this page.

## 1. The four APIs

### 1.1 Elements per category

- `Model.elements: Elements` (`crates/core/src/model.rs`), the one place every element lives. `Elements` itself is in
  `crates/core/src/ids.rs:200`.
- Iterate it with `Elements::iter(&self) -> Iter<'_>` (`ids.rs:563`), which yields `(&Id, &Element)`. `&Elements` is
  also `IntoIterator` (`ids.rs:659`), so `for (id, e) in &m.elements` is the same loop.
- `Element` is an enum (`model.rs:3022`): `Element::Room(Room)`, `Element::Door(Opening)`, `Element::Window(Opening)`,
  `Element::Stair(Stair)`, and the rest. Select a category by matching the variant, or filter on `Element::category()`
  (`model.rs:3284`), which gives `"room"`, `"door"`, `"window"`, `"stair"`, `"wall"` and so on.
- The `Guid` for an `Id`: `Elements::guid(&self, k: impl Key) -> Option<Guid>` (`ids.rs:148`), where
  `crate::ids::Key` is implemented for both `Id` and `Guid`.

**Convention.** An element's identity in a result is its `Guid` as text, not its numeric `Id`: a `Guid` survives a save
and a re-open, an `Id` does not. `Snapshot` fields are `String` for exactly that reason.

**The mistake that silently gives a wrong number.** Filling `id` from `Id` (`100008`) instead of `Guid`. Every count and
every violation then looks right, and the panel cannot find the element again after a save, so the user is shown a
violation on an element that no longer exists. Nothing fails; the numbers are just unusable.

### 1.2 A room's boundary, its area, and its height

- `crate::rooms::Rooms::new(&m)` (`crates/core/src/rooms.rs:49`), then:
  - `region(&self, r: &Room) -> Option<Region>` (`rooms.rs:119`) — the room's boundary where the project measures rooms,
    `None` when it is not enclosed.
  - `region_at(&self, r: &Room, at: RoomArea) -> Option<Region>` (`rooms.rs:132`) — the same at a chosen `RoomArea`.
  - `bound(&self, r: &Room, at: RoomArea) -> Result<Region, Unbound>` (`rooms.rs:138`) — the same with the reason it has
    none.
  - `outline(&self, r: &Room) -> (Vec<P2>, bool)` (`rooms.rs:124`) — the boundary, **and whether it is real**.
- `crate::geom::Region { pub outer: Vec<P2>, pub holes: Vec<Vec<P2>> }` (`crates/core/src/geom.rs:539`), and its area:
  `Region::area(&self) -> f64` (`geom.rs:545`), which subtracts the holes from the outer ring. Millimetres in, square
  millimetres out: divide by 1_000_000 for `area_m2`.
- `Model.room_area: RoomArea` (`model.rs:4567`), with `RoomArea::Centre` (the default) and `RoomArea::Finish`
  (`model.rs:4425`).
- Height: `Model::room_span(&self, r: &Room) -> (f64, f64)` (`model.rs:9140`), the room's bottom and top elevation, and
  `Model::room_height(&self, r: &Room) -> f64` (`model.rs:9145`), the difference. That is the number `height_mm` wants.

**Convention.** `Model.room_area` is the project's measurement rule (centre or finish). The check must measure the way
the project does — `Rooms::region`, which uses `m.room_area` — and not pick a `RoomArea` of its own, or the program will
report a room as 0.2 m² short against the number the user reads in their own schedule.

**The mistake that silently gives a wrong number.** Taking `Rooms::outline`'s points and ignoring its `bool`. When a room
is not enclosed, `outline` returns `crate::model::unbounded_square(r.point)` — a fabricated square around the room's
point — and the check then measures that square. A room with no walls around it reports a plausible area instead of "not
enclosed, not checked". Use `region`/`bound`, and leave `area_m2: None` when there is no region.

**The same mistake, for the height.** Computing the top yourself as the elevation of `r.top_level` and forgetting
`base_offset` and `limit_offset`, or reading `top_level: None` as no height at all. `room_height` is
`elevation(top_level.unwrap_or(level)) + limit_offset − (elevation(level) + base_offset)`; a room raised 100 mm off its
level with its upper limit one level up and a 0 offset is 3100 mm, not 3000, and a 2450 mm room is then reported as
failing a 2400 mm rule it passes. Call `room_height`.

### 1.3 A door's width

- `Model.types: Types` (`model.rs:4203`), holding `door: BTreeMap<String, OpeningType>` (`model.rs:4206`) and
  `window: BTreeMap<String, OpeningType>` (`model.rs:4207`).
- `OpeningType { width: f64, height: f64, sill: f64, operation: Option<Operation> }` (`model.rs:4045`), in millimetres.
- The door element is `Element::Door(Opening)`; `Opening.type_name` (`model.rs:1074`) names its type, so the width is
  `m.types.door.get(&o.type_name).map(|t| t.width)`. `crate::doors::pieces` reads it the same way.

**Convention.** Width in millimetres, from the **door** map. The core distinguishes doors from windows by which map the
type is in (`commands.rs` and `import.rs` both do `if is_door { &m.types.door } else { &m.types.window }`), so the
lookup has to know which one it is holding.

**The mistake that silently gives a wrong number.** Looking the type up in `types.window` for a door, or falling back to
"the first type with a matching name" across both maps. A 900 mm window type found for a 780 mm door makes the door pass
a 850 mm rule. `Snapshot` has `width_mm: Option<f64>`: when the type is not found, fill `None` and let the engine say
"the door's width is not available", which is a result a reviewer can act on.

### 1.4 A stair's riser and tread

- The stair element is `Element::Stair(Stair)`; `Stair.riser: f64` (`model.rs:2263`) and `Stair.tread: f64`
  (`model.rs:2264`), in millimetres.
- A stair can also be drawn along a path (`Stair.path: Vec<PathSeg>`, `model.rs:2280`), drawn by hand
  (`Stair.sketch: Vec<SketchStep>`, `model.rs:2284`, each riser a line of its own), a spiral
  (`Stair.spiral: Option<Spiral>`, `model.rs:2275`), or converted to a sketch and back
  (`Stair.unsketched: Option<Box<Unsketched>>`, `model.rs:2259`). `Stair.lock_going` (`model.rs:2256`) says whether the
  treads are exactly `tread` deep or stretch to end where the stair was drawn.

**Convention.** `riser` and `tread` are the stair's own numbers when it was laid out from them. `Stair.lock_going` says
whether the treads are exactly `tread` deep or stretch to end where the stair was drawn.

**The mistake that silently gives a wrong number.** Reading `riser`/`tread` for a stair that was drawn by hand
(`sketch` non-empty, or `unsketched` set) or spiralled (`spiral` set). The fields still hold the numbers the stair was
*created* with, not what is built, so a hand-drawn stair with a 200 mm riser reports the 175 mm it was laid out with and
passes. For those stairs, fill `riser_mm: None` / `tread_mm: None`: "the stair's riser is not available" is honest, and
a wrong pass is not.

## 2. The test that proves the mapping

Add it in `crates/compliance/tests/` (or in the app's own tests, next to the code that fills the snapshot) and build the
model **through the app's own API** rather than from a JSON literal:

1. Build the same model the constructed fixture in `src/snapshot.rs` describes (the test
   `a_constructed_snapshot_checks_rooms_doors_and_stairs`): two rooms on Level 1 (18 m² with a 2700 mm height; 2 m² with
   no height), walls enclosing them, a 1200 mm exit door and a 780 mm door, a stair with a 180 mm riser and a 280 mm
   tread, a panel facing +y with a wall 500 mm in front of it.
2. Fill a `Snapshot` from it with the function this file is about.
3. Run `engine::run` with the same five rules the fixture uses (`MIN_ROOM_AREA` 10, `MIN_CEILING_HEIGHT` 2400,
   `MIN_DOOR_WIDTH` 850, `MAX_STAIR_RISER` 175, `MIN_CLEARANCE` 800).

It must assert exactly:

- `error_count() == 4` — the 2 m² store, the 780 mm door, the 180 mm riser, the 500 mm clearance.
- `not_checkable_count() == 1` — the store has no height.
- `checked_total() == 7` — two rooms by area, one of them by height, two doors, one stair, one panel.
- `is_clean() == false`.

**If those four numbers do not come out, the mapping is wrong**, and the difference says where: a `checked_total` of 6
with 5 errors is usually a room measured at the wrong `RoomArea`; 8 measurements is usually the fabricated square from
`outline` being counted; a passing door is usually the window map.

## 3. Build and test, and the memory figure

On a machine where the core compiles:

```
cargo test -p bimcraft-compliance
cargo check --workspace --all-targets
cargo test -p bimcraft-core rooms
```

`cargo test -p bimcraft-compliance` runs on 2 GB and passes: 50 tests. The crate depends only on serde, serde_json and
sha2, so it needs none of the core's memory.

The full workspace check does not. Measured on this box (1993 MB RAM, no swap):

- `cargo check --workspace --all-targets`: `rustc --crate-name bimcraft_core` reached **1.77 GB RSS** and was killed by
  the kernel — `signal: 9, SIGKILL`, `cargo` exit `101`.
- A second attempt with `--config profile.dev.debug=0 --config profile.dev.package.bimcraft-core.opt-level=0
  --config profile.dev.incremental=false` died the same way. The flags reached the child build and did not help: the
  crate alone is larger than the machine.
- No `bimcraft` or `bimcraft-cli` binary has ever been produced there, which is why no panel has been seen on screen.

Give the build **at least 6 GB**; `build.cmd` on Windows already takes its low-memory path below that.

## 4. Where each name was read

At `28722c9`, in the order this file uses them:

| Name | File:line |
| --- | --- |
| `Elements` | `crates/core/src/ids.rs:200` |
| `Elements::iter` | `crates/core/src/ids.rs:563` |
| `impl IntoIterator for &Elements` | `crates/core/src/ids.rs:659` |
| `Elements::guid` | `crates/core/src/ids.rs:148` |
| `Element` (enum) | `crates/core/src/model.rs:3022` |
| `Element::category` | `crates/core/src/model.rs:3284` |
| `Rooms::new` | `crates/core/src/rooms.rs:49` |
| `Rooms::region` | `crates/core/src/rooms.rs:119` |
| `Rooms::outline` | `crates/core/src/rooms.rs:124` |
| `Rooms::region_at` | `crates/core/src/rooms.rs:132` |
| `Rooms::bound` | `crates/core/src/rooms.rs:138` |
| `Region` | `crates/core/src/geom.rs:539` |
| `Region::area` | `crates/core/src/geom.rs:545` |
| `RoomArea` | `crates/core/src/model.rs:4425` |
| `Model.room_area` | `crates/core/src/model.rs:4567` |
| `Model::room_span` | `crates/core/src/model.rs:9140` |
| `Model::room_height` | `crates/core/src/model.rs:9145` |
| `Types` | `crates/core/src/model.rs:4203` |
| `Types.door` / `Types.window` | `crates/core/src/model.rs:4206`, `:4207` |
| `OpeningType` | `crates/core/src/model.rs:4045` |
| `Opening.type_name` | `crates/core/src/model.rs:1074` |
| `Stair.lock_going` | `crates/core/src/model.rs:2256` |
| `Stair.unsketched` | `crates/core/src/model.rs:2259` |
| `Stair.riser` / `Stair.tread` | `crates/core/src/model.rs:2263`, `:2264` |
| `Stair.spiral` | `crates/core/src/model.rs:2275` |
| `Stair.path` | `crates/core/src/model.rs:2280` |
| `Stair.sketch` | `crates/core/src/model.rs:2284` |

The one thing this file cannot give: whether the app has a screen to put the results on. That is section 1's caller, and
it does not exist yet.
