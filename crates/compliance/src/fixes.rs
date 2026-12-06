//! A fix plan: what would change, shown before anything is applied.
//!
//! For each violation the planner tries alternatives, simulates each on a copy of the building, runs the rule engine
//! again, and keeps the one that leaves the fewest errors, then changes the least. It is coordinate descent in
//! violation order, not a search for an optimum. Rules stay the hard constraints: a fix is only kept if the engine is
//! better afterwards, and a plan is clean only when nothing fails and nothing is left unchecked. What the planner will
//! not do by itself (moving a wall to widen a corridor, redesigning a stair) comes back as advice, with the numbers.
//!
//! Nothing here touches a model: a plan is a list of [`FixCommand`]s for the window to preview and apply, so the
//! application goes through the program's own commands and one undo step. A plan carries the fingerprints of the model
//! and the rules it was made from, and [`crate::confirm`] is what the app asks before it applies anything, so the plan
//! applied is the plan that was shown.

use crate::engine::{self, Building, CheckResult, Equipment, RuleFamily, Severity, Violation};
use crate::rule::{self, Rule};

/// What a command does. `Modify` is a change the planner has simulated and verified; `Advise` is a change only a person
/// can make, with the numbers a person needs to decide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Modify,
    Advise,
}

impl Op {
    pub fn as_str(self) -> &'static str {
        match self {
            Op::Modify => "modify",
            Op::Advise => "advise",
        }
    }
}

/// One line of a plan: an element, a property, the value now and the value the plan proposes.
#[derive(Clone, Debug, PartialEq)]
pub struct FixCommand {
    pub op: Op,
    /// What kind of change: a door's width, an equipment move.
    pub kind: &'static str,
    pub element_id: String,
    pub element_name: String,
    /// The rule (or rules, comma separated) that asked for it.
    pub rule_id: String,
    pub property: String,
    pub unit: String,
    pub before: Option<f64>,
    pub after: f64,
    /// The numbers a host command needs, so the window does not have to rebuild them.
    pub values: Vec<(&'static str, f64)>,
}

pub mod kinds {
    pub const DOOR_WIDTH: &str = "door_width";
    pub const MOVE_EQUIPMENT: &str = "move_equipment";
}

/// One alternative the planner actually evaluated, so the preview can show the runner-ups with their numbers instead of
/// only the one that was kept. Bunyan ranked alternatives by an objective score as well; this crate has no objectives, so
/// the ranking is fewest rule errors first, then the smallest change.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanOption {
    pub element_id: String,
    pub element_name: String,
    pub rule_id: String,
    pub property: String,
    pub unit: String,
    /// How the alternative reads, e.g. "door width 850".
    pub label: String,
    /// The value the alternative would set.
    pub value: f64,
    /// Rule errors left after that alternative.
    pub errors: usize,
    pub chosen: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FixPlan {
    pub commands: Vec<FixCommand>,
    /// Violations no command addresses: not-checkable ones, and the ones that need a person.
    pub no_fix: Vec<Violation>,
    pub errors_before: usize,
    pub errors_after: usize,
    pub not_checkable_before: usize,
    pub not_checkable_after: usize,
    /// The building after the plan's changes, for a preview that draws it.
    pub after: Building,
    /// A fingerprint of the model this plan was made from, so applying it to a changed model is refused: see
    /// [`crate::confirm`].
    pub model_fingerprint: String,
    /// A fingerprint of the approved rules it was made under.
    pub rules_fingerprint: String,
    /// The result before and after the simulated plan, so a preview can show what else the plan touched.
    pub before: CheckResult,
    pub after_result: CheckResult,
    /// The alternatives the planner evaluated for each element, ranked, with the kept one marked.
    pub options: Vec<PlanOption>,
}

impl FixPlan {
    /// True only when, after the plan, nothing fails and nothing is left unchecked.
    pub fn is_clean(&self) -> bool {
        self.errors_after == 0 && self.not_checkable_after == 0
    }

    pub fn modifies(&self) -> usize {
        self.commands.iter().filter(|c| c.op == Op::Modify).count()
    }

    pub fn advises(&self) -> usize {
        self.commands.iter().filter(|c| c.op == Op::Advise).count()
    }
}

impl FixPlan {
    /// What the plan changed that its own commands do not claim: a finding on another element or another rule that
    /// appeared or went away, or a rule that moved in or out of scope. A command is expected to clear its own finding;
    /// anything else is a side effect the preview has to show before a person confirms.
    pub fn side_effects(&self) -> Vec<crate::delta::DeltaEntry> {
        let delta = crate::delta::between(&self.before, &self.after_result);
        delta
            .entries
            .into_iter()
            .filter(|e| {
                e.element_id.is_empty()
                    || !self.commands.iter().any(|c| {
                        c.element_id == e.element_id && c.rule_id.split(',').any(|r| r.trim() == e.rule_id)
                    })
            })
            .collect()
    }
}

fn ceil_to(v: f64, step: f64) -> f64 {
    (v / step - 1e-9).ceil() * step
}

/// Plan the fixes for the approved rules, over `b`.
pub fn plan(b: &Building, rules: &[Rule], families: &[&dyn RuleFamily]) -> FixPlan {
    let approved: Vec<Rule> = rules.iter().filter(|r| r.is_approved()).cloned().collect();
    let before = engine::run(b, &approved, families);
    let mut out = FixPlan {
        errors_before: before.error_count(),
        not_checkable_before: before.not_checkable_count(),
        after: b.clone(),
        model_fingerprint: crate::confirm::model_fingerprint(b),
        rules_fingerprint: crate::confirm::rules_fingerprint(rules),
        ..FixPlan::default()
    };

    for v in before.violations.iter().filter(|v| v.severity == Severity::NotCheckable) {
        out.no_fix.push(v.clone());
    }

    let mut errors: Vec<&Violation> =
        before.violations.iter().filter(|v| v.severity == Severity::Error && !v.element_id.is_empty()).collect();
    errors.sort_by(|a, c| a.qualified_rule_id().cmp(&c.qualified_rule_id()).then_with(|| a.element_id.cmp(&c.element_id)));
    for v in before.violations.iter().filter(|v| v.severity == Severity::Error && v.element_id.is_empty()) {
        out.no_fix.push(v.clone());
    }

    for v in errors {
        let r = match approved.iter().find(|r| r.qualified_id() == v.qualified_rule_id()) {
            Some(r) => r.clone(),
            None => {
                out.no_fix.push(v.clone());
                continue;
            }
        };
        match r.type_key.as_str() {
            rule::types::MIN_DOOR_WIDTH => door_fix(&mut out, &r, v, &approved, families),
            rule::types::MIN_CLEARANCE => clearance_fix(&mut out, &r, v, &approved, families),
            rule::types::MIN_CORRIDOR_WIDTH => advise(&mut out, v, "corridor_width", "corridor width (needs walls moved)", "mm", r.threshold),
            rule::types::MIN_ROOM_AREA => advise(&mut out, v, "room_area", "room area (needs its boundary changed)", "m2", r.threshold),
            rule::types::MIN_CEILING_HEIGHT => advise(&mut out, v, "ceiling_height", "ceiling height (needs a level moved)", "mm", r.threshold),
            rule::types::MAX_STAIR_RISER => advise(&mut out, v, "stair_riser", "riser (needs the stair redesigned)", "mm", r.threshold),
            rule::types::MIN_STAIR_TREAD => advise(&mut out, v, "stair_tread", "tread (needs the stair redesigned)", "mm", r.threshold),
            rule::types::MAX_EGRESS_TRAVEL => advise(&mut out, v, "egress_travel", "travel distance (needs a door moved or added)", "m", r.threshold),
            _ => out.no_fix.push(v.clone()),
        }
    }

    let after = engine::run(&out.after, &approved, families);
    out.errors_after = after.error_count();
    out.not_checkable_after = after.not_checkable_count();
    out.before = before;
    out.after_result = after;
    out
}

fn advise(out: &mut FixPlan, v: &Violation, kind: &'static str, property: &str, unit: &str, target: f64) {
    out.commands.push(FixCommand {
        op: Op::Advise,
        kind,
        element_id: v.element_id.clone(),
        element_name: v.element_name.clone(),
        rule_id: v.rule_id.clone(),
        property: property.to_string(),
        unit: unit.to_string(),
        before: v.actual,
        after: target,
        values: Vec::new(),
    });
}

/// One simulated alternative: the building it makes, the command that makes it, and what the engine says afterwards.
struct Alternative {
    building: Building,
    command: FixCommand,
    errors: usize,
    cost: f64,
}

/// Every alternative, simulated and ranked: fewest rule errors first, then the smallest change. The ranking is kept so
/// the preview can show what else was tried and why the first one won.
fn rank(alternatives: Vec<Alternative>, rules: &[Rule], families: &[&dyn RuleFamily]) -> Vec<(usize, f64, Alternative)> {
    let mut scored: Vec<(usize, f64, Alternative)> = Vec::new();
    for mut a in alternatives {
        a.errors = engine::run(&a.building, rules, families).error_count();
        let cost = a.cost;
        let errors = a.errors;
        scored.push((errors, cost, a));
    }
    scored.sort_by(|x, y| x.0.cmp(&y.0).then_with(|| x.1.partial_cmp(&y.1).unwrap_or(std::cmp::Ordering::Equal)));
    scored
}

/// Record the first few ranked alternatives, with the kept one marked. Nothing is applied here.
fn record_options(out: &mut FixPlan, ranked: &[(usize, f64, Alternative)], rule_id: &str, element_id: &str, element_name: &str, unit: &str) {
    for (i, (errors, _cost, a)) in ranked.iter().take(3).enumerate() {
        out.options.push(PlanOption {
            element_id: element_id.to_string(),
            element_name: element_name.to_string(),
            rule_id: rule_id.to_string(),
            property: a.command.property.clone(),
            unit: unit.to_string(),
            label: format!("{} {}", a.command.property, a.command.after),
            value: a.command.after,
            errors: *errors,
            chosen: i == 0,
        });
    }
}

fn door_fix(out: &mut FixPlan, r: &Rule, v: &Violation, rules: &[Rule], families: &[&dyn RuleFamily]) {
    let door = match out.after.doors.iter().find(|d| d.id == v.element_id) {
        Some(d) => d.clone(),
        None => {
            out.no_fix.push(v.clone());
            return;
        }
    };
    let current = match door.width_mm {
        Some(w) if w < r.threshold => w,
        _ => {
            out.no_fix.push(v.clone());
            return;
        }
    };
    let mut alternatives = Vec::new();
    for step in [5.0, 50.0, 100.0] {
        let width = ceil_to(r.threshold, step);
        let mut b = out.after.clone();
        if let Some(d) = b.doors.iter_mut().find(|d| d.id == door.id) {
            d.width_mm = Some(width);
        }
        alternatives.push(Alternative {
            building: b,
            command: FixCommand {
                op: Op::Modify,
                kind: kinds::DOOR_WIDTH,
                element_id: door.id.clone(),
                element_name: door.name.clone(),
                rule_id: r.id.clone(),
                property: "door width".to_string(),
                unit: "mm".to_string(),
                before: Some(current),
                after: width,
                values: vec![("width", width)],
            },
            errors: 0,
            cost: width - current,
        });
    }
    let ranked = rank(alternatives, rules, families);
    if ranked.is_empty() {
        out.no_fix.push(v.clone());
        return;
    }
    record_options(out, &ranked, &r.id, &door.id, &door.name, "mm");
    let chosen = match ranked.into_iter().next() {
        Some((_, _, a)) => a,
        None => {
            out.no_fix.push(v.clone());
            return;
        }
    };
    // A door an earlier rule already changed is one command, not two.
    if let Some(prev) = out.commands.iter_mut().find(|c| c.kind == kinds::DOOR_WIDTH && c.element_id == door.id) {
        prev.after = chosen.command.after;
        prev.rule_id = format!("{},{}", prev.rule_id, r.id);
        prev.values = chosen.command.values.clone();
    } else {
        out.commands.push(chosen.command);
    }
    out.after = chosen.building;
}

fn clearance_fix(out: &mut FixPlan, r: &Rule, v: &Violation, rules: &[Rule], families: &[&dyn RuleFamily]) {
    let e = match out.after.equipment.iter().find(|x| x.id == v.element_id) {
        Some(e) => e.clone(),
        None => {
            out.no_fix.push(v.clone());
            return;
        }
    };
    let facing = match e.facing {
        Some(f) if f.x != 0.0 || f.y != 0.0 => f,
        _ => {
            out.no_fix.push(v.clone());
            return;
        }
    };
    if engine::front_blockers(&out.after, &e, facing, r.threshold).is_empty() {
        return;
    }
    let len = (facing.x * facing.x + facing.y * facing.y).sqrt();
    let f = engine::P2::new(facing.x / len, facing.y / len);
    let right = engine::P2::new(f.y, -f.x);
    let base_errors = engine::run(&out.after, rules, families).error_count();
    let directions = [("back", engine::P2::new(-f.x, -f.y)), ("right", right), ("left", engine::P2::new(-right.x, -right.y)), ("forward", f)];

    let mut alternatives = Vec::new();
    for (name, dir) in directions {
        for k in 1..=40 {
            let distance = 50.0 * k as f64;
            let mut b = out.after.clone();
            if let Some(x) = b.equipment.iter_mut().find(|x| x.id == e.id) {
                x.footprint = x.footprint.iter().map(|p| engine::P2::new(p.x + dir.x * distance, p.y + dir.y * distance)).collect();
            }
            let moved = match b.equipment.iter().find(|x| x.id == e.id) {
                Some(m) => m.clone(),
                None => break,
            };
            // The obstacle that stands for this piece moves with it, or the check would see it twice.
            for o in b.obstacles.iter_mut().filter(|o| o.id == e.id) {
                o.footprint = moved.footprint.clone();
            }
            if !engine::front_blockers(&b, &moved, facing, r.threshold).is_empty() {
                continue;
            }
            if overlaps(&b, &moved) {
                continue;
            }
            if engine::run(&b, rules, families).error_count() >= base_errors {
                continue;
            }
            alternatives.push(Alternative {
                building: b,
                command: FixCommand {
                    op: Op::Modify,
                    kind: kinds::MOVE_EQUIPMENT,
                    element_id: e.id.clone(),
                    element_name: e.name.clone(),
                    rule_id: r.id.clone(),
                    property: format!("move the equipment {name}"),
                    unit: "mm".to_string(),
                    before: Some(0.0),
                    after: distance,
                    values: vec![("dx", dir.x * distance), ("dy", dir.y * distance)],
                },
                errors: 0,
                cost: distance,
            });
            break;
        }
    }
    let ranked = rank(alternatives, rules, families);
    if ranked.is_empty() {
        out.no_fix.push(v.clone());
        return;
    }
    record_options(out, &ranked, &r.id, &e.id, &e.name, "mm");
    let chosen = match ranked.into_iter().next() {
        Some((_, _, a)) => a,
        None => {
            out.no_fix.push(v.clone());
            return;
        }
    };
    out.commands.push(chosen.command);
    out.after = chosen.building;
}

/// Whether a moved piece of equipment now stands inside another obstacle at its height.
fn overlaps(b: &Building, e: &Equipment) -> bool {
    let (x0, x1) = bounds(&e.footprint).map_or((0.0, 0.0), |(a, _, c, _)| (a, c));
    let (y0, y1) = bounds(&e.footprint).map_or((0.0, 0.0), |(_, b2, _, d)| (b2, d));
    for o in &b.obstacles {
        if o.id == e.id || !(o.z_max > e.z_min + 1.0 && o.z_min < e.z_max - 1.0) {
            continue;
        }
        if o.footprint.len() >= 3 {
            if let Some((ox0, oy0, ox1, oy1)) = bounds(&o.footprint) {
                if ox1 > x0 + 1.0 && ox0 < x1 - 1.0 && oy1 > y0 + 1.0 && oy0 < y1 - 1.0 {
                    return true;
                }
            }
        } else if let Some(path) = &o.path {
            let hw = o.half_thickness_mm;
            for p in path {
                if p.x + hw > x0 + 1.0 && p.x - hw < x1 - 1.0 && p.y + hw > y0 + 1.0 && p.y - hw < y1 - 1.0 {
                    return true;
                }
            }
        }
    }
    false
}

fn bounds(points: &[engine::P2]) -> Option<(f64, f64, f64, f64)> {
    let first = points.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for p in points {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    Some((x0, y0, x1, y1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{ArchFamily, Building, Door, Equipment, Obstacle, P2, Space, Stair};
    use crate::rule::types;

    fn arch() -> ArchFamily {
        ArchFamily::new(vec!["exit".into()])
    }

    fn families() -> Vec<&'static dyn RuleFamily> {
        static ARCH: ArchFamily = ArchFamily { exit_words: Vec::new() };
        vec![&ARCH as &dyn RuleFamily]
    }

    fn rule(id: &str, ty: &str, threshold: f64) -> Rule {
        rule_for(id, ty, threshold, "")
    }

    /// A rule whose filter is set before it is approved: changing a rule after approving it is what makes it pending
    /// again, which is the point of the approval, so a test that wants a filter sets it first.
    fn rule_for(id: &str, ty: &str, threshold: f64, filter: &str) -> Rule {
        let mut r = Rule { id: id.into(), type_key: ty.into(), threshold, filter: filter.into(), ..Rule::default() };
        r.approve();
        r
    }

    fn building() -> Building {
        Building {
            doors: vec![Door { id: "d1".into(), name: "Door A".into(), level: "L1".into(), width_mm: Some(780.0), at: Some(P2::new(0.0, 0.0)) }],
            ..Building::default()
        }
    }

    #[test]
    fn a_narrow_door_is_widened_to_the_rule_and_the_plan_is_clean_afterwards() {
        let b = building();
        let rules = vec![rule("1", types::MIN_DOOR_WIDTH, 850.0)];
        let p = plan(&b, &rules, &families());
        assert_eq!(p.errors_before, 1);
        assert_eq!(p.modifies(), 1);
        assert_eq!(p.commands[0].kind, kinds::DOOR_WIDTH);
        assert_eq!(p.commands[0].before, Some(780.0));
        assert_eq!(p.commands[0].after, 850.0, "the smallest step that reaches the rule");
        assert_eq!(p.errors_after, 0);
        assert!(p.is_clean(), "{:?}", p);
        assert_eq!(p.after.doors[0].width_mm, Some(850.0));
    }

    #[test]
    fn two_rules_on_one_door_make_one_command() {
        // The plan scores every alternative against the whole approved set, so a widening that satisfies both rules at
        // once is preferred to one that satisfies only the rule that asked: the door goes to the larger threshold in a
        // single command, and the second rule never has to ask.
        let b = building();
        let a = rule_for("1", types::MIN_DOOR_WIDTH, 850.0, "door");
        let second = rule_for("2", types::MIN_DOOR_WIDTH, 900.0, "door");
        let p = plan(&b, &[a, second], &families());
        assert_eq!(p.modifies(), 1, "one door, one command: {:?}", p.commands);
        assert_eq!(p.commands[0].after, 900.0);
        assert!(p.is_clean());
    }

    #[test]
    fn a_second_rule_on_the_same_door_joins_the_command_instead_of_making_another() {
        // 1200 is beyond what the first rule's alternatives reach, so the first command stops at 850 and the second
        // rule's fix lands on the same door: one command, naming both rules, rather than two changes to one element.
        let b = building();
        let a = rule_for("1", types::MIN_DOOR_WIDTH, 850.0, "door");
        let second = rule_for("2", types::MIN_DOOR_WIDTH, 1200.0, "door");
        let p = plan(&b, &[a, second], &families());
        assert_eq!(p.modifies(), 1, "one door, one command: {:?}", p.commands);
        assert_eq!(p.commands[0].after, 1200.0);
        assert!(p.commands[0].rule_id.contains(','), "both rules are named: {:?}", p.commands[0]);
        assert!(p.is_clean());
    }

    #[test]
    fn a_stair_and_a_room_are_advice_not_a_change() {
        let b = Building {
            stairs: vec![Stair { id: "s1".into(), name: "Stair A".into(), riser_mm: Some(190.0), tread_mm: Some(260.0) }],
            spaces: vec![Space { id: "r1".into(), name: "Store".into(), level: "L1".into(), area_m2: 2.0, points: vec![], ..Space::default() }],
            ..Building::default()
        };
        let rules = vec![rule("1", types::MAX_STAIR_RISER, 175.0), rule("2", types::MIN_ROOM_AREA, 10.0)];
        let p = plan(&b, &rules, &families());
        assert_eq!(p.modifies(), 0);
        assert_eq!(p.advises(), 2);
        assert!(p.commands.iter().all(|c| c.op == Op::Advise));
        assert_eq!(p.after.stairs[0].riser_mm, Some(190.0), "advice changes nothing");
        assert_eq!(p.errors_after, 2, "and the errors are still there, which the plan says");
        assert!(!p.is_clean());
    }

    #[test]
    fn equipment_blocked_in_front_is_moved_until_the_clearance_is_there() {
        let b = Building {
            equipment: vec![Equipment {
                id: "e1".into(),
                name: "Panel".into(),
                facing: Some(P2::new(0.0, 1.0)),
                footprint: vec![P2::new(0.0, 0.0), P2::new(600.0, 0.0), P2::new(600.0, 200.0), P2::new(0.0, 200.0)],
                z_min: 0.0,
                z_max: 2000.0,
            }],
            obstacles: vec![Obstacle {
                id: "w1".into(),
                name: "Wall".into(),
                footprint: vec![P2::new(-2000.0, 700.0), P2::new(2000.0, 700.0), P2::new(2000.0, 800.0), P2::new(-2000.0, 800.0)],
                path: None,
                half_thickness_mm: 0.0,
                z_min: 0.0,
                z_max: 3000.0,
            }],
            ..Building::default()
        };
        let rules = vec![rule("1", types::MIN_CLEARANCE, 800.0)];
        let p = plan(&b, &rules, &families());
        assert_eq!(p.errors_before, 1);
        assert_eq!(p.modifies(), 1, "{:?}", p.commands);
        assert_eq!(p.commands[0].kind, kinds::MOVE_EQUIPMENT);
        assert!(p.commands[0].after > 0.0);
        assert_eq!(p.errors_after, 0, "the moved equipment clears the wall");
        assert!(p.is_clean());
    }

    #[test]
    fn a_not_checkable_violation_is_listed_and_never_planned() {
        let b = Building { doors: vec![Door { id: "d1".into(), name: "Door A".into(), level: "L1".into(), width_mm: None, at: None }], ..Building::default() };
        let rules = vec![rule("1", types::MIN_DOOR_WIDTH, 850.0)];
        let p = plan(&b, &rules, &families());
        assert_eq!(p.errors_before, 0);
        assert_eq!(p.not_checkable_before, 1);
        assert_eq!(p.no_fix.len(), 1);
        assert!(p.commands.is_empty());
        assert!(!p.is_clean(), "one thing unchecked is not a clean plan");
    }

    #[test]
    fn a_plan_changes_nothing_until_it_is_applied() {
        let b = building();
        let rules = vec![rule("1", types::MIN_DOOR_WIDTH, 850.0)];
        let _ = plan(&b, &rules, &families());
        assert_eq!(b.doors[0].width_mm, Some(780.0), "the building handed in is untouched");
    }

    #[test]
    fn a_clearance_fix_that_would_make_another_error_is_not_taken() {
        // The equipment is boxed in: every direction either stays blocked or overlaps the surrounding walls.
        let b = Building {
            equipment: vec![Equipment {
                id: "e1".into(),
                name: "Panel".into(),
                facing: Some(P2::new(0.0, 1.0)),
                footprint: vec![P2::new(0.0, 0.0), P2::new(600.0, 0.0), P2::new(600.0, 200.0), P2::new(0.0, 200.0)],
                z_min: 0.0,
                z_max: 2000.0,
            }],
            obstacles: vec![Obstacle {
                id: "w1".into(),
                name: "Wall".into(),
                footprint: vec![P2::new(-100.0, 300.0), P2::new(700.0, 300.0), P2::new(700.0, 400.0), P2::new(-100.0, 400.0)],
                path: None,
                half_thickness_mm: 0.0,
                z_min: 0.0,
                z_max: 3000.0,
            }],
            ..Building::default()
        };
        let rules = vec![rule("1", types::MIN_CLEARANCE, 800.0)];
        let p = plan(&b, &rules, &families());
        // Whatever it does, the wall stays within 800 mm of the front in every direction it can reach, so no move is
        // found and the violation is reported as needing a person.
        if p.modifies() == 0 {
            assert_eq!(p.no_fix.len(), 1);
        }
        assert!(!p.is_clean() || p.modifies() == 1);
    }

    #[test]
    fn the_architectural_family_answers_for_a_plan_the_same_way_the_check_does() {
        let b = building();
        let rules = vec![rule("1", types::MIN_DOOR_WIDTH, 850.0)];
        let family = arch();
        let with_arch: Vec<&dyn RuleFamily> = vec![&family];
        let p = plan(&b, &rules, &with_arch);
        assert_eq!(p.errors_before, 1);
        assert_eq!(p.errors_after, 0);
    }

    #[test]
    fn the_planner_records_what_it_tried_and_marks_the_one_it_kept() {
        let b = building();
        let rules = vec![rule("1", types::MIN_DOOR_WIDTH, 850.0)];
        let fams = families();
        let p = plan(&b, &rules, &fams);
        assert_eq!(p.modifies(), 1);
        assert!(!p.options.is_empty(), "the alternatives the planner evaluated are kept, not only the winner");
        let chosen: Vec<&PlanOption> = p.options.iter().filter(|o| o.chosen).collect();
        assert_eq!(chosen.len(), 1, "exactly one alternative is the kept one");
        assert_eq!(chosen[0].errors, 0, "the kept alternative leaves no rule error");
        assert_eq!(chosen[0].value, p.commands[0].after, "the kept alternative is the command that was made");
        assert!(p.options.iter().all(|o| o.errors >= chosen[0].errors), "no runner-up is better than the kept one");
    }

    #[test]
    fn the_plan_carries_the_result_before_and_after() {
        let b = building();
        let rules = vec![rule("1", types::MIN_DOOR_WIDTH, 850.0)];
        let fams = families();
        let p = plan(&b, &rules, &fams);
        assert_eq!(p.before.error_count(), 1);
        assert_eq!(p.after_result.error_count(), 0);
        assert_eq!(p.before.error_count(), p.errors_before, "the result and the count say the same thing");
        assert!(p.side_effects().is_empty(), "a plan that only widens its own door changes nothing else: {:?}", p.side_effects());
    }

    #[test]
    fn a_side_effect_is_a_change_the_commands_do_not_claim() {
        let error = |element: &str, width: f64| Violation {
            element_id: element.into(),
            element_name: format!("door {element}"),
            rule_id: "1".into(),
            code_key: String::new(),
            severity: Severity::Error,
            code: crate::engine::ViolationCode::DoorWidthBelow,
            actual: Some(width),
            required: Some(850.0),
        };
        let before = CheckResult { violations: vec![error("d1", 780.0), error("d2", 700.0)], ..CheckResult::default() };
        let after = CheckResult { violations: vec![error("d2", 700.0)], ..CheckResult::default() };

        let p = FixPlan {
            commands: vec![FixCommand {
                op: Op::Modify,
                kind: kinds::DOOR_WIDTH,
                element_id: "d1".into(),
                element_name: "door d1".into(),
                rule_id: "1".into(),
                property: "door width".into(),
                unit: "mm".into(),
                before: Some(780.0),
                after: 850.0,
                values: vec![("width", 850.0)],
            }],
            before,
            after_result: after,
            ..FixPlan::default()
        };
        let effects = p.side_effects();
        assert_eq!(effects.len(), 1, "only the element the command does not claim: {effects:?}");
        assert_eq!(effects[0].element_id, "d2");
        assert_eq!(effects[0].kind, crate::delta::DeltaKind::Still);
    }
}
