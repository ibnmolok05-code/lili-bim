# What the app hands the plan: the snapshot contract

`bimcraft-walltypes` decides nothing about a project it cannot see. It is handed two plain values: a `Spec` (what the
specification asks for) and a `Snapshot` (what the model holds). The spec comes from a document or by hand. The snapshot is
the app's work, and this file is the contract for it: every field, where it comes from in the model, its unit, and what the
app does when it has no value.

The crate never reads a project, never opens a file and never guesses a value it was not handed. So every gap this
contract leaves open becomes either a question in the plan or a refusal, and never a silent default.

## Units, coordinates and identity

- **Lengths are millimetres**, as the model holds them, with no scaling anywhere: a wall's thickness, a room's boundary, the
  spec's thicknesses and the geometry's tolerance are all mm.
- **Coordinates are the project's plan coordinates**, the same numbers the model's `P2(x, y)` holds
  (`crates/core/src/geom.rs:9`), x and y in mm. No transform, no rotation, no level elevation added: a plan is flat and every
  wall and room in one snapshot is compared in that one plane.
- **Ids are `u64`.** The model's walls and rooms are `Guid`s, and the snapshot's `WallId` and `RoomId` are `u64`, so the app
  assigns them. Two rules: the assignment is deterministic for a given project (the same project read twice gives the same
  ids, or a person's ticked list means nothing), and the app keeps the map from `u64` back to `Guid` for as long as the plan
  lives, because `Request::Apply` hands back `Vec<WallId>` and the app must know which walls those are. An index into the
  model's own element order satisfies both while the project does not change; if the project can change between the snapshot
  and the apply, the app must check that every returned id still names the same wall before running a command.

## A wall

| Field | From the model | Unit / form | When there is no value |
| --- | --- | --- | --- |
| `id` | the app's own id for the wall | `u64`, unique | Never: a wall without an id is not in the snapshot. |
| `type_name` | `Wall::type_name` | the type's name, as `types.wall` keys it | `""`, and the plan asks `unknown_type` for that wall rather than guessing. |
| `thickness_mm` | `Model::thickness(&wall)` (`model.rs:6378`), the wall type's own thickness | mm, `0.0..=10000.0` | Required. A wall with no type has thickness `0.0` there; hand `0.0` and say so, do not invent one: the plan asks `thin_exterior` when it matters. |
| `level` | `Model::level(wall.level)` (`model.rs:6151`), `Level::name` | the level's name, not its `Guid` | `""`. The plan groups by it and never compares it to anything. |
| `room_bounding` | `Wall::room_bounding` | `bool`, `true` unless the model turned it off | `true` is the model's own default, so an older file is right without it. |
| `fire_rating` | `wall.params[spec.fire_rating_parameter]` | the parameter's value as text | `null`. The plan then asks `rating_missing` for a wall whose assembly carries a rating. It does not read the rating from anywhere else: the model has no fire-rating field and this crate adds none. |
| `sides_known` | whether the app could work the sides out, see below | `bool`, `true` unless the app says otherwise | `true` is the default, so a snapshot that says nothing knows its sides. |
| `sides` | see below | `[left, right]`, each a room id or `null` | `[null, null]` only when the wall truly has no room on either side, or when `sides_known` is `false`. |
| `sides_disputed` | `geometry::read`'s `disputed` | room ids, in order | `[]`. Non-empty, the plan asks about the wall (`two_rooms`) and names those rooms; it does not pick one. |

`Wall::start`, `Wall::end`, `Wall::arc` and `Wall::location` are not in the snapshot: they are only how the app works out
`sides`, below.

## A room

| Field | From the model | Unit / form | When there is no value |
| --- | --- | --- | --- |
| `id` | the app's own id for the room | `u64`, unique | Never: a room without an id is not in the snapshot. |
| `name` | `Room::name` | text | `""`. |
| `number` | `Room::number` | text | `""`. |
| `level` | `Model::level(room.level)` → `Level::name` | the level's name | `""`. |
| `use_name` | the project's word for what the room is used as: a project parameter on rooms when it keeps one, else `Room::type_name` (`Room`'s room type) | text, lower case as the model writes it ("bathroom", "corridor") | `null`. An assembly that names spaces then cannot match this room, and the plan asks rather than guessing. |

Only rooms that are on a side of some wall need to be in the snapshot; a room no wall bounds costs nothing but is not
needed. Every room a wall names must be in it, or the snapshot is refused.

## The project's wall types

`wall_types` is the names of the project's wall types, `types.wall`'s keys. Empty means the app does not know them, and then
no wall is questioned for its type. Handing it is what lets the plan ask `unknown_type` instead of silently assigning an
assembly the project cannot make.

## The sides of a wall: three routes, in this order

1. **The model already knows.** If the app can name the room on each side directly, hand it. `left` is the wall's exterior
   side, which the model defines as the left of `start` → `end` (`model.rs:402`), and `right` is the other.
   (`crates/ui-egui/src/walltypes.rs` reads the sides by route 2, from `walls::centre_line` and the rooms' regions.)
2. **Work it out from the plan.** `geometry::sides` (`src/geometry.rs`) takes the walls as segments and the rooms as rings and
   returns the same `[left, right]`, in the same convention, with a tolerance in mm (1 mm is a reasonable default). The rings
   are what the model gives: `Model::room_bound(&room, at)` (`model.rs:9101`) returns a `Region` whose `outer` ring is
   `Vec<P2>`, and `at` is `model.room_area` unless the project says otherwise. Pass `Region::outer`; the holes do not
   matter to a side. The winding of a ring does not matter: the function reads it.
3. **Neither works.** Then hand the wall with `"sides_known": false` and `"sides": [null, null]`, and keep it in the
   snapshot: the plan asks about that wall with the reason `sides_unknown`, naming it, and it is counted with the other
   walls. Never drop the wall and never write `[null, null]` with `sides_known` left `true`: that would say the wall has no
   room on either side, which is a fact, and this is not one.

`geometry::sides` refuses, and the app must pass the refusal on rather than work around it: a wall of no length, a ring of
fewer than three points or of no area, and a side that two rooms share (it names the wall and both rooms). A side two rooms
share is usually a modelling mistake and is worth a person's eye.

`sides_unknown` is a different question from `no_rooms`: the first says the app could not read the wall, the second says it
read it and found no room on either side. Both keep the wall in the plan.

**A side two rooms share.** `geometry::read` returns the walls it read and, separately, the walls with two rooms on one
side: hand each of those with `"sides_known": false`, `"sides": [null, null]` and `"sides_disputed": [the rooms]`. The plan
then asks about that wall with `two_rooms` and names both rooms in the question, which is what a person needs to find the
modelling mistake. It does not choose one, and the wall is not dropped. `geometry::sides` is the same reading that refuses
(`two_rooms`) instead, for a caller that would rather stop.

**Curved walls.** A wall with `arc != 0` is an arc. Hand it as its chords, all with the wall's one id:
`geometry::sides` gathers the rooms found along them into that wall's sides, and refuses (`two_rooms`) when the chords
disagree about a side. The model's own tessellation is the honest source of the chords, never one invented here:
`bimcraft_core::walls::centre_line` gives a wall's centre line, straight or curved, as the points the model draws it with.

**A room with no boundary.** A room whose ring is too short or encloses nothing is named by `geometry::unreadable_rings`,
not refused, and the app leaves that ring out. That does not make the level unreadable: `geometry::could_change` names the
walls a missing room could still change, the ones with a side no room was found on, and only those are handed with
`sides_known: false`. A wall with a room on both sides is known whatever the missing rooms are. A room with no region at
all is missing in the same way.

## What the crate refuses

`Snapshot::read` refuses, with a code the app renders: text that is not a snapshot or holds a key it does not know
(`unreadable`), more than 200 000 walls or rooms (`too_many_walls`, `too_many_rooms`), two walls or two rooms of one id
(`duplicate_wall`, `duplicate_room`), a wall naming a room the snapshot does not hold (`unknown_room`), a thickness that is
not a finite number in `0..=10000` (`not_finite`), and a name, number or level past 256 characters (`long_text`).

A snapshot that is refused is not half used: the app shows the refusal and the plan is not made.

## A snapshot the crate reads

```json
{
  "wall_types": ["EXT-300", "INT-120"],
  "rooms": [
    {"id": 11, "name": "Office 1", "number": "11", "level": "Level 1", "use_name": "office"},
    {"id": 12, "name": "Office 2", "number": "12", "level": "Level 1", "use_name": "office"}
  ],
  "walls": [
    {"id": 1, "type_name": "INT-120", "thickness_mm": 120.0, "level": "Level 1",
     "room_bounding": true, "fire_rating": "EI 30", "sides": [11, 12]},
    {"id": 2, "type_name": "INT-120", "thickness_mm": 150.0, "level": "Level 1",
     "room_bounding": true, "fire_rating": null, "sides": [null, 12]}
  ]
}
```

`src/snapshot_tests.rs` reads exactly this, so the example cannot drift from the code.

## What this contract does not cover

- **The apply step.** `Request::Apply` returns the walls a person ticked; the app runs the `modify` command once per wall,
  with the assembly's code as the wall type's name, and nothing else. A wall whose assembly the project has no type for is
  not touched: the app counts those before anything is ticked and says which codes are missing. This crate has no session and no writer.
- **The fire rating parameter's existence.** A spec that names a parameter the project does not keep makes every wall's
  `fire_rating` `null`, and the plan asks. That is the intended answer, not a bug.
- **Language.** Every value here is the model's own text. Nothing in this crate is translated; the app renders its codes in
  the project's language.
