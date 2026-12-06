# Bunyan port notes

This note is mine, not the app team's. `THIN-LAYER.md` in this directory is their contract for the mapping between
their types and this crate; I do not rewrite it. What follows is what the port owes the app, what is parked with its
dependency named, and every place where the Rust behaves differently from Bunyan's C#.

## What the app owes, as the port accumulates

### B0, the rule's condition on the building

- Fill `height_m` and `storeys` in the snapshot from the model's own levels. Never sum elevations: a base offset of
  100 mm turns 3100 into 3000, the same trap the room height already has.
- Do not show `chat::summarize()` raw. Render the sentence in MSA from `ViolationCode` and from
  `CheckResult::out_of_scope`, which carries the rule id, the code key and the condition as it reads.
- Refuse an unreadable condition where a rule is written or saved, not only when a check runs. The crate refuses it
  at check time (not checkable, with the reason), which is too late to be useful to whoever typed it. This needs the
  rule-facing intents, which is B3: see Parked.

### B1, standards as data

- Approve both: a set's rules are approved rule by rule, and the set is approved on top of them. The engine runs
  approved rules; the profile gates approved sets. Approving only one of the two leaves the set running or not for a
  reason the user cannot see.
- Render `ProfileProblem`, `ConflictSide` and `RunScope` in MSA. None of them carries a sentence: `english()` exists
  for tests and logs only.
- Show `RunScope::excluded_by_profile` and `RunScope::uncoded_always_run`. A rule with no code set runs in every
  project, and the user has to be told which ones.
- `ConflictSide::threshold` is `None` when the rule's unit cannot be read in the type's own unit. Say that; do not
  print a zero.
- Compute `source_hash` from the document's bytes (`RuleSet::set_source_bytes`). It is part of the set's approval, so
  a typed or defaulted hash silently approves a different document.
- When a rule moves from one set to another, re-stamp (`RuleSet::stamp`) and re-approve it: stamping writes the set
  key into the rule, which is part of the rule's content hash, so the move drops the old approval by design.

### B2, the plan confirm token

- Keep the token from the preview and hand it back with the plan it applies. Call `confirm::verify` immediately before
  the app applies anything, with the plan it showed and the model and rules it is holding now. The crate applies
  nothing: the app's own command layer does, in one undo step.
- Render the three refusals in MSA, and do not resolve them by re-planning and applying: a re-plan is a new preview
  that the user has to see.
- If a field is added to a building type, add it to `confirm::model_fingerprint` and to its test. A field the
  fingerprint does not read is a model change the app cannot see.

## Deliberate omissions, as decisions on record

- `ParamMap` (a core property to the parameter names a Revit template uses): not ported. It exists to read a Revit
  template, and this crate has no host. The app's thin layer owns its own parameter mapping.
- The host layers (Revit, AutoCAD, ETABS), DXF reading and writing, the CAD-to-model comparison, the NSGA-II
  optimizer, and generating a model from a reference drawing: not ported, for the same reason or because they are
  generation work rather than compliance. This is the same list as the crate's own module documentation.

## Parked, with the dependency named

- The delta sentence for a rule that left the scope between two checks has nowhere to live until B3 adds the delta.
  Bunyan had it; this crate has no delta at all yet. Do not re-derive why it is missing.
- Refusing an unreadable condition before the check depends on B3's rule-facing intents. Until then the only refusal
  is at check time.
- The five items in Bunyan's own `docs/PARKED.md` stay there, unchanged by the port.

## Where this differs from Bunyan's C#

### B2, the plan confirm token

1. Bunyan has no confirm token at all: its preview and its apply were one dialog in one session, so a plan could not
   outlive the preview. This is an addition the port needs, not a translation of anything.
2. The model fingerprint is new. Bunyan's plan never recorded which model it was made from. It reads every field that
   decides a check, as the numbers are held bit for bit, so 0.0 and -0.0 differ and nothing is rounded away.
3. The rules fingerprint is new as well: approved rules only, by qualified id and content hash, so editing a pending
   rule changes nothing and approving one does.
4. `verify` returns a typed `PlanProblem` (the plan changed, the model changed, the rules changed) rather than a
   sentence; the app renders which one it is.

### B0, the condition field

1. Bunyan's out-of-scope text is Arabic in the executor; here `Condition::describe()` is ASCII (`height_m > 22.86`) and
   the sentence around it is English. Deliberate: the app renders MSA from the codes.
2. The condition is on the rule and in the rule's content hash, as in Bunyan, including the whitespace-normalised
   hashing.
3. Bunyan reports out of scope as a summary note; this adds a typed `out_of_scope` list, because the app needs the ids
   to render its own sentence.
4. Bunyan compares `storeys` as an integer; here it is converted to f64 and `==` uses a 1e-9 tolerance, so a
   millimetre of noise in a measured quantity cannot flip a match.
5. Bunyan's delta can say a rule "left the scope" between two checks. There is no delta here yet (B3).
6. Bunyan refuses a bad condition at the rule-editing layer as well as the engine; here only the engine refuses it,
   because the crate has no rule editor. B3's rule-facing intents must repeat the refusal (see Parked).

### B1, standards as data

1. Bunyan's `ProjectProfile.Validate` returns Arabic sentences; here `ProfileProblem` is an enum with `english()` for
   tests and logs, and the app renders the sentence.
2. Bunyan's conflict lines are built as Arabic display strings ("every element", "clause"). Here `ConflictSide`
   carries `filter` (empty means every element), `clause_ref` (empty means none) and `threshold: Option<f64>` (`None`
   means the unit cannot be read in the type's unit).
3. A set's status is `SetStatus` (draft, approved) instead of a free string, so a file cannot invent a third status.
   `Rejected` is a rule status, not a set status.
4. `RuleSet::load` returns the number of null entries it skipped; Bunyan drops them in silence. Same for a profile.
5. The set's approval hash is a private field that is never serialised and never read back, as in Bunyan. The rule's
   `approval_hash` is still serialised by the crate's existing rule format (null unless approved) and cleared on load,
   which is what makes a file unable to approve a rule.
6. Bunyan's `ProfileRunner.Run` selects the rules and reorders the results in one call. Here `RunScope::select` is the
   one selection, and `codes::check` returns `ScopedCheck { result, scope }` so the excluded count and the uncoded ids
   reach the app instead of being thrown away.
7. `EditionCompare` returned Arabic `Detail` strings; here `EditionDiffKind` plus `from`, `to` and `unit`, with
   `english()` for logs. An equal threshold in two different units is still not a change, and an unconvertible unit is
   still reported rather than compared.
8. Bunyan's `ParamMap` (core property to Revit parameter names) is not ported: it exists to read a Revit template and
   this crate has no host.
9. Bunyan's `Validate` takes a predicate because its UI keeps rules outside the set object. That is kept as
   `validate_using`, and plain `validate` uses `RuleSet::is_approved`.
