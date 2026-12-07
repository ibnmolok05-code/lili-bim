# Where the example spec comes from

`specs/site-supervision.txt` is a spec this crate reads, and every assembly in it is a rule taken from one book, cited by
its section, table and page. The book is *Site Supervision Art and Details* by Adel Ali Shedid, 459 pages, the copy in
`/downloads/site-supervision-art-and-details-english.pdf` (and its Arabic edition in Drive). It is a supervision handbook,
not a project specification: what it gives is rules, and the model's own wall types are the thing those rules are checked
against.

## 1. Concrete walls and their fire resistance

**§12.4 "Minimum Wall, Slab and Column Thickness/Size", Table 12.1 "Fire resistance of singular layer concrete walls,
floors and roofs", page 408**, which the book reproduces from ACI 216.1-97.

The table's rows are aggregate types and its columns are fire resistance ratings, and each cell is the minimum equivalent
thickness in mm:

| Aggregate | 1 hr | 1½ hr | 2 hr | 3 hr | 4 hr |
| --- | --- | --- | --- | --- | --- |
| Siliceous | 90 | 110 | 125 | 160 | 180 |
| Carbonate | 80 | 100 | 115 | 145 | 170 |
| Semi-lightweight | 70 | 75 | 95 | 115 | 140 |
| Lightweight | 65 | 80 | 90 | 110 | 130 |

`specs/site-supervision.txt` encodes all four rows of the table: twenty assemblies, one layer of structure each, the
material the row names, the thickness the cell gives, and the rating its column names (`CON-SIL-090` … `CON-SLW-140`).
Every one of them carries the citation in its `source`, so the plan can show the rule an assignment rests on.

**The book's own limit, kept as it wrote it:** the cells are *minimum equivalent thickness* for a **singular layer** of
concrete. A wall with plaster, insulation or a cavity is not that wall, and the number does not carry over. The spec says
so by giving these assemblies one layer and nothing else.

## 2. Rules in the book that are not assemblies, and why

- **§3.3.6 "Water Proofing Protection", page 99**: vertical waterproofing membranes are protected with boards or a 100 mm
  block wall or both; horizontal waterproofing is protected with a cement screed, or 50 mm of plain concrete with fine
  aggregate. This is a rule about protecting a membrane, not a wall type: it names no exterior, no rating and no space, so
  as an assembly it would fit every wall in the model. This crate refuses an assembly that names no criterion, and that
  refusal is what happened when it was written in: `spec (the assemblies do not make a spec: assembly `BLK-100` names no
  criterion: an exterior, a fire rating or a space)`.
- **§3.3.1, page 97** and **§10.10.3, page 367**: bituminous waterproofing membrane sheets 4 to 5 mm thick, torch applied,
  5 mm at the project the chapter describes. A range and one project's case, not a rule a wall can be held to: encoding
  either would be a guess, so neither is encoded.

## 3. What the book does not give

Interior partition build-ups. §10 (page 339) names "block wall, dry wall and acotec partitions" as things that need a gap
at the top of the wall, without a thickness or a layer for any of them. So there is no interior assembly in the spec, and
every interior wall in a model is a question until a project specification supplies one.

## 4. What this means for a plan made from this spec

- A concrete wall whose rating and thickness match a row is assigned that assembly, with the book's own citation. The
  table gives four assemblies at each rating (one per aggregate), so the plan narrows by the wall's thickness and assigns
  only when exactly one of them is that thick: a 125 mm wall at 2 hr is `CON-SIL-125`, the table's siliceous row.
- A wall whose thickness is none of the four at its rating, a wall with finishes, and every interior wall are questions. A
  130 mm wall at 2 hr is one: the table has five 2 hr assemblies and none of them is 130 mm thick, so the plan asks which
  one it is rather than picking the nearest.
- A wall whose fire rating parameter says `EI 60` will not match an assembly that says `1 hr`: the crate compares a rating
  by its letters and digits, and these two are different words for the same hour. The project's parameter has to use the
  words the spec uses, or the plan asks (`rating_missing`), which is the correct answer for a mismatch nobody has settled.
