//! Assigning: what every wall of a snapshot becomes, from a spec, as a plan.
//!
//! The order is fixed, and it is what makes the plan explainable: a wall whose type the project lacks is a question
//! first, then a wall with no room on either side, then an exterior wall thinner than the spec allows, then a wall whose
//! rating the spec needs and it does not carry, and only then the assemblies that fit. Where none fits, or more than one
//! fits equally, the wall is a question and no assembly is picked.

use crate::plan::{Assignment, Criterion, Entry, Evidence, Plan, Question, Reason, RoomRef, Totals};
use crate::snapshot::{Room, Snapshot, Wall, WallId};
use crate::spec::{Assembly, Spec, norm};

/// The plan of a spec and a snapshot: one entry per wall, by wall id, and nothing changed.
pub fn plan(spec: &Spec, snap: &Snapshot) -> Plan {
    let mut walls: Vec<&Wall> = snap.walls.iter().collect();
    walls.sort_by_key(|w| w.id);
    let mut entries = Vec::with_capacity(walls.len());
    let mut totals = Totals::default();
    for w in walls {
        totals.walls += 1;
        let entry = one(spec, snap, w);
        match &entry {
            Entry::Assign(_) => totals.assigned += 1,
            Entry::Question(q) => {
                totals.questions += 1;
                *totals.by_reason.entry(q.reason).or_insert(0) += 1;
            }
        }
        entries.push(entry);
    }
    Plan { entries, totals }
}

/// What the plan would do with one wall.
fn one(spec: &Spec, snap: &Snapshot, w: &Wall) -> Entry {
    if snap.has_type(&w.type_name) == Some(false) {
        return ask(w.id, Reason::UnknownType, Vec::new());
    }
    let left = w.sides[0].and_then(|id| snap.room(id)).map(room_ref);
    let right = w.sides[1].and_then(|id| snap.room(id)).map(room_ref);
    let exterior = match (&left, &right) {
        (Some(_), Some(_)) => false,
        (None, None) => return ask(w.id, Reason::NoRooms, Vec::new()),
        _ => true,
    };
    let spaces = uses(&left, &right);
    let base: Vec<&Assembly> = spec.assemblies.iter().filter(|a| fits_side(a, exterior) && fits_space(a, &spaces)).collect();
    if exterior
        && let Some(min) = spec.min_exterior_thickness_mm
        && w.thickness_mm < min
    {
        return ask(w.id, Reason::ThinExterior, codes(&base));
    }
    let rating = w.fire_rating.as_deref().map(norm);
    if rating.is_none() && base.iter().any(|a| a.fire_rating.is_some()) {
        return ask(w.id, Reason::RatingMissing, codes(&base));
    }
    let mut picked: Vec<&Assembly> = base
        .iter()
        .copied()
        .filter(|a| match (&a.fire_rating, &rating) {
            (Some(want), Some(have)) => norm(want) == *have,
            (Some(_), None) => false,
            (None, _) => true,
        })
        .collect();
    // A criterion the spec states beats one it leaves silent: an assembly that names the wall's space, or its rating,
    // is what the spec meant over one that names neither.
    if picked.iter().any(|a| !a.spaces.is_empty()) {
        picked.retain(|a| !a.spaces.is_empty());
    }
    if picked.iter().any(|a| a.fire_rating.is_some()) {
        picked.retain(|a| a.fire_rating.is_some());
    }
    let Some(only) = picked.first() else {
        return ask(w.id, Reason::NoCandidate, Vec::new());
    };
    if picked.len() > 1 {
        return ask(w.id, Reason::Ambiguous, codes(&picked));
    }
    let mut matched = vec![if exterior { Criterion::Exterior } else { Criterion::Interior }];
    if only.fire_rating.is_some() {
        matched.push(Criterion::FireRating);
    }
    if !only.spaces.is_empty() {
        matched.push(Criterion::Space);
    }
    Entry::Assign(Assignment {
        wall: w.id,
        assembly: only.code.clone(),
        current: Some(w.type_name.clone()).filter(|t| !t.is_empty()),
        evidence: Evidence { left, right, matched },
    })
}

fn ask(wall: WallId, reason: Reason, candidates: Vec<String>) -> Entry {
    Entry::Question(Question { wall, reason, candidates })
}

fn codes(assemblies: &[&Assembly]) -> Vec<String> {
    assemblies.iter().map(|a| a.code.clone()).collect()
}

fn room_ref(r: &Room) -> RoomRef {
    RoomRef { id: r.id, name: r.name.clone(), number: r.number.clone(), use_name: r.use_name.clone() }
}

/// What the rooms on a wall's two sides are used as, compared by their letters and digits.
fn uses(left: &Option<RoomRef>, right: &Option<RoomRef>) -> Vec<String> {
    let mut out = Vec::new();
    for side in [left, right] {
        if let Some(u) = side.as_ref().and_then(|r| r.use_name.as_deref()) {
            let u = norm(u);
            if !u.is_empty() && !out.contains(&u) {
                out.push(u);
            }
        }
    }
    out
}

fn fits_side(a: &Assembly, exterior: bool) -> bool {
    a.exterior.is_none_or(|e| e == exterior)
}

fn fits_space(a: &Assembly, spaces: &[String]) -> bool {
    a.spaces.is_empty() || a.spaces.iter().any(|s| spaces.contains(&norm(s)))
}
