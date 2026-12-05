# Text, Arabic, and the three ways it goes wrong

The BIM canvas letters its own text. Direction, shaping and fallback live in
`crates/core/src/text/`, and the engine keeps them: it owns the glyph layout and the geometry that
depends on it. The family's `lili-ui-text` is the one implementation of *UI-layer* bidi - layer
names, command lines, palettes, tab and file names - and the engine does not depend on it.

## What the canvas does

- A line every character of which the single-stroke lettering font has, with no right-to-left
  character, is drawn per character exactly as it always was. This path is untouched, byte for
  byte, and that is the property that matters: a fix for Arabic cannot regress the lines that
  already worked.
- Any other line - Arabic, Hebrew, or any script the lettering font does not cover - goes to the
  shaped path: the engine decides the line's base direction (`base_is_rtl`, Unicode P2/P3 on the
  first strong character), rustybuzz orders and joins it, and each glyph is drawn as its own
  outline from the first face in the chain that has it (IBM Plex Sans, IBM Plex Mono, then the
  system's wide-coverage families). All the rings of one glyph go in a single fill, so counters
  fill as holes.
- A character no face in the chain has is drawn as a question mark, and noted. That is the last
  resort now, not the first answer, which is what it used to be.

## Three ways Arabic comes out wrong, and they are not the same bug

They look different on screen, they have different causes, and only the first is ours.

**1. Wrong ordering.** The letters are joined correctly but the sequence is wrong - a word's letters
run the wrong way, or a number sits at the wrong end of a line. Cause: the bidirectional pass put
the runs in the wrong order, or nobody ran one. This is the only one that is an ordering bug, and it
is fixed in the ordering code.

**2. Isolated or broken letters.** Each letter is drawn separately, in its isolated form, or the
word looks like loose shapes rather than joined script. Cause: the face has no Arabic shaping
features (no `init`/`medi`/`fina`/`liga` for Arabic, no `arab` script tag), so the shaper has nothing
to join with and does not synthesize it. Ordering is fine; the font is the problem. The fix is a
presentation-form fallback inside the engine - map each letter to its contextual form from the
Arabic Presentation Forms blocks when the face cannot do it itself. No library swap fixes this.

**3. Boxes, or a question mark.** The glyph is simply not in the face. Cause: a missing glyph, not a
layout problem. The fix is the fallback chain (a face further down that has it), and the question
mark only when the whole chain does not.

**Who can fix which.** Boxes are usually the user's own font selection: the face they chose has no
Arabic, and choosing one that does fixes it, so that is theirs. Isolated letters are ours: the engine
has to synthesize the presentation forms. Wrong order is our bug outright.

The distinction matters because the three send you to three different files. Screenshots of a room
tag that reads "؟؟؟" and one that reads "م ح م د" look similar in a bug report and are not the same
defect.

## What this engine deliberately does not do

- Per-character embedding levels, bracket mirroring, and explicit embeddings and isolates
  (U+202A-U+202E, U+2066-U+2069). Nothing in this program's lettering uses them, and `strong()`
  reads them as neutral rather than pretending otherwise.
- Presentation-form synthesis for faces without Arabic shaping features. Documented above as the
  second failure mode; it is engine work when a face needs it, and CAD craft's bidi layer is the
  reference for how, not a component to import.
- Run splitting by script within a line. A line is one run today, on purpose: a run has to carry its
  logical byte range as well as its place on screen, and rebuilding that mapping here would be a
  second bidi pass. The seam is `runs()` and the note on it says so.

## Where the family's rules put this

- UI strings: `lili-ui-text`. Not the engine.
- Engine glyph layout: the engine. Direction, shaping, fallback, and the geometry that depends on
  them are the engine's, because only the engine knows what it is drawing.
- Fonts without Arabic features: a per-engine fallback, never a shared crate that would have to
  know every engine's drawing model.
