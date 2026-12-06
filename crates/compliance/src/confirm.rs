//! What will be applied is exactly what was previewed, on the model and the rules it was previewed against.
//!
//! A plan is data: it outlives the window that showed it, and the program applies it later, through its own commands.
//! Between the preview and the apply, the plan, the model or the approved rules can change. So a plan carries a token
//! over its own content and over the state it was planned from, and the app must hand both back before it applies
//! anything. The crate applies nothing itself: it can only say whether this plan is still the one that was shown.
//!
//! Bunyan had no token. Its preview and its apply were one dialog in one session, so a plan could not outlive the
//! preview. This is an addition the port needs, not a translation.

use crate::engine::{Building, P2};
use crate::fixes::FixPlan;
use crate::rule::Rule;
use sha2::{Digest, Sha256};

fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// A number as it is held, bit for bit: 0.0 and -0.0 are different, and two thresholds that differ in the last bit do
/// not collide the way a rounded text form would.
fn n(v: f64) -> String {
    format!("{:016x}", v.to_bits())
}

fn on(v: Option<f64>) -> String {
    v.map(n).unwrap_or_else(|| "-".to_string())
}

fn op(v: Option<P2>) -> String {
    v.map(|p| format!("{},{}", n(p.x), n(p.y))).unwrap_or_else(|| "-".to_string())
}

fn pts(v: &[P2]) -> String {
    v.iter().map(|p| format!("{},{}", n(p.x), n(p.y))).collect::<Vec<_>>().join(";")
}

/// A fingerprint of everything in the model that decides a check. If any of it changes, a plan made before the change
/// is a plan for a different model.
///
/// If a field is added to a building type, add it here and to
/// `confirm::tests::the_model_fingerprint_sees_every_field_that_decides_a_check`, or a changed model will look
/// unchanged to this function.
pub fn model_fingerprint(b: &Building) -> String {
    let mut parts: Vec<String> = Vec::new();
    for s in &b.spaces {
        parts.push(format!(
            "space\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
            s.id,
            s.name,
            s.level,
            n(s.area_m2),
            on(s.height_mm),
            on(s.width_mm),
            pts(&s.points)
        ));
    }
    for d in &b.doors {
        parts.push(format!("door\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}", d.id, d.name, d.level, on(d.width_mm), op(d.at)));
    }
    for s in &b.stairs {
        parts.push(format!("stair\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}", s.id, s.name, on(s.riser_mm), on(s.tread_mm)));
    }
    for e in &b.equipment {
        parts.push(format!(
            "equipment\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
            e.id,
            e.name,
            op(e.facing),
            pts(&e.footprint),
            n(e.z_min),
            n(e.z_max)
        ));
    }
    for o in &b.obstacles {
        let path = o.path.as_ref().map(|p| pts(p)).unwrap_or_else(|| "-".to_string());
        parts.push(format!(
            "obstacle\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
            o.id,
            o.name,
            pts(&o.footprint),
            path,
            n(o.half_thickness_mm),
            n(o.z_min),
            n(o.z_max)
        ));
    }
    parts.push(format!("skipped_rooms\u{1f}{}", b.skipped_rooms));
    parts.push(format!("height_m\u{1f}{}", on(b.height_m)));
    parts.push(format!("storeys\u{1f}{}", b.storeys.map(|s| s.to_string()).unwrap_or_else(|| "-".to_string())));
    hex(Sha256::digest(parts.join("\u{1e}").as_bytes()))
}

/// A fingerprint of the rules that actually run: the approved ones, in qualified-id order, each by its content hash.
/// Editing a pending rule changes nothing here; approving one, or editing an approved one, changes it.
pub fn rules_fingerprint(rules: &[Rule]) -> String {
    let mut approved: Vec<&Rule> = rules.iter().filter(|r| r.is_approved()).collect();
    approved.sort_by_key(|r| r.qualified_id());
    let joined = approved.iter().map(|r| format!("{}\u{1f}{}", r.qualified_id(), r.content_hash())).collect::<Vec<_>>().join("\u{1e}");
    hex(Sha256::digest(joined.as_bytes()))
}

impl FixPlan {
    /// The token for this plan: its commands in order, and the model and rules it was planned from. The app shows the
    /// plan, keeps this token, and hands it back with the plan it is about to apply.
    pub fn confirm_token(&self) -> String {
        let mut parts: Vec<String> = vec![
            self.model_fingerprint.clone(),
            self.rules_fingerprint.clone(),
            self.errors_before.to_string(),
            self.errors_after.to_string(),
            self.not_checkable_before.to_string(),
            self.not_checkable_after.to_string(),
        ];
        for c in &self.commands {
            parts.push(format!(
                "{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
                c.op.as_str(),
                c.kind,
                c.element_id,
                c.element_name,
                c.rule_id,
                c.property,
                c.unit,
                on(c.before),
                n(c.after)
            ));
            for (k, v) in &c.values {
                parts.push(format!("{k}\u{1f}{}", n(*v)));
            }
        }
        hex(Sha256::digest(parts.join("\u{1e}").as_bytes()))
    }
}

/// Why a plan may not be applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanProblem {
    /// The token is not this plan's: the plan changed after it was shown.
    TokenMismatch,
    /// The model is not the one the plan was made for.
    ModelChanged,
    /// The approved rules are not the ones the plan was made for.
    RulesChanged,
}

impl PlanProblem {
    pub fn english(&self) -> String {
        match self {
            PlanProblem::TokenMismatch => "this is not the plan that was shown: the plan itself changed after the preview".to_string(),
            PlanProblem::ModelChanged => "the model changed after the plan was made, so the plan is for a different model".to_string(),
            PlanProblem::RulesChanged => {
                "the approved rules changed after the plan was made, so the plan is for a different standard".to_string()
            }
        }
    }
}

/// Whether this plan, with this token, may be applied to this model under these rules. The app calls this immediately
/// before it applies anything, with the same plan it showed and the model and rules it is holding now.
pub fn verify(plan: &FixPlan, token: &str, b: &Building, rules: &[Rule]) -> Result<(), PlanProblem> {
    if token.trim() != plan.confirm_token() {
        return Err(PlanProblem::TokenMismatch);
    }
    if plan.model_fingerprint != model_fingerprint(b) {
        return Err(PlanProblem::ModelChanged);
    }
    if plan.rules_fingerprint != rules_fingerprint(rules) {
        return Err(PlanProblem::RulesChanged);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{ArchFamily, Door, RuleFamily};
    use crate::fixes;
    use crate::rule;

    fn door_rule(threshold: f64) -> Rule {
        let mut r = Rule {
            id: "3.2.1".into(),
            clause_ref: "3.2.1".into(),
            statement: format!("every door at least {threshold} mm"),
            type_key: rule::types::MIN_DOOR_WIDTH.into(),
            threshold,
            unit: "mm".into(),
            code_key: "ECP 203 \u{00b7} 2025".into(),
            ..Rule::default()
        };
        r.approve();
        r
    }

    fn building(width_mm: f64) -> Building {
        Building {
            doors: vec![Door { id: "d1".into(), name: "Exit D1".into(), level: "Level 1".into(), width_mm: Some(width_mm), at: None }],
            skipped_rooms: 0,
            ..Building::default()
        }
    }

    fn families() -> Vec<ArchFamily> {
        vec![ArchFamily::new(vec!["exit".into()])]
    }

    fn a_plan() -> (FixPlan, Building, Vec<Rule>) {
        let b = building(800.0);
        let rules = vec![door_rule(900.0)];
        let fams = families();
        let refs: Vec<&dyn RuleFamily> = fams.iter().map(|f| f as &dyn RuleFamily).collect();
        let plan = fixes::plan(&b, &rules, &refs);
        assert_eq!(plan.modifies(), 1, "the plan widens the door");
        (plan, b, rules)
    }

    #[test]
    fn the_same_plan_on_the_same_model_has_the_same_token() {
        let (plan, b, rules) = a_plan();
        let fams = families();
        let refs: Vec<&dyn RuleFamily> = fams.iter().map(|f| f as &dyn RuleFamily).collect();
        let again = fixes::plan(&b, &rules, &refs);
        assert_eq!(plan.confirm_token(), again.confirm_token());
        assert_eq!(plan.confirm_token().len(), 64);
    }

    #[test]
    fn the_plan_that_was_shown_is_the_plan_that_may_be_applied() {
        let (plan, b, rules) = a_plan();
        let token = plan.confirm_token();
        assert_eq!(verify(&plan, &token, &b, &rules), Ok(()));
    }

    #[test]
    fn a_plan_edited_after_it_was_shown_is_refused() {
        let (mut plan, b, rules) = a_plan();
        let token = plan.confirm_token();
        plan.commands[0].after = 850.0;
        assert_ne!(token, plan.confirm_token(), "the token covers the commands");
        assert_eq!(verify(&plan, &token, &b, &rules), Err(PlanProblem::TokenMismatch));
    }

    #[test]
    fn a_plan_for_one_model_is_refused_on_another() {
        let (plan, b, rules) = a_plan();
        let token = plan.confirm_token();
        let mut moved = b.clone();
        moved.doors[0].width_mm = Some(810.0);
        assert_eq!(verify(&plan, &token, &moved, &rules), Err(PlanProblem::ModelChanged));

        // The numbers that decide a check but are not an element change it too.
        let mut taller = b.clone();
        taller.height_m = Some(30.0);
        assert_eq!(verify(&plan, &token, &taller, &rules), Err(PlanProblem::ModelChanged));

        let mut unmeasured = b.clone();
        unmeasured.skipped_rooms = 1;
        assert_eq!(verify(&plan, &token, &unmeasured, &rules), Err(PlanProblem::ModelChanged));
    }

    #[test]
    fn a_plan_is_refused_when_the_rules_changed_after_the_preview() {
        let (plan, b, rules) = a_plan();
        let token = plan.confirm_token();
        let mut changed = rules.clone();
        changed[0].threshold = 1000.0;
        assert_eq!(verify(&plan, &token, &b, &changed), Err(PlanProblem::RulesChanged));
    }

    #[test]
    fn editing_a_pending_rule_does_not_change_what_runs_and_approving_it_does() {
        let approved = door_rule(900.0);
        let mut pending = approved.clone();
        pending.status = rule::Status::Pending;
        pending.approval_hash = None;
        let before = rules_fingerprint(&[approved.clone(), pending.clone()]);
        pending.threshold = 1200.0;
        assert_eq!(before, rules_fingerprint(&[approved.clone(), pending.clone()]), "a pending rule does not run, so it decides nothing");
        pending.approve();
        assert_ne!(before, rules_fingerprint(&[approved, pending]), "an approved rule is part of what runs");
    }

    #[test]
    fn the_model_fingerprint_sees_every_field_that_decides_a_check() {
        let base = building(800.0);
        let fp = model_fingerprint(&base);
        assert_eq!(fp, model_fingerprint(&base.clone()));

        let mut space = base.clone();
        space.spaces.push(crate::engine::Space { id: "r1".into(), area_m2: 18.0, ..Default::default() });
        assert_ne!(fp, model_fingerprint(&space), "a room");

        let mut area = base.clone();
        area.spaces.push(crate::engine::Space { id: "r1".into(), area_m2: 18.0, ..Default::default() });
        let before = model_fingerprint(&area);
        area.spaces[0].area_m2 = 18.5;
        assert_ne!(before, model_fingerprint(&area), "a room's area");

        let mut stair = base.clone();
        stair.stairs.push(crate::engine::Stair { id: "s1".into(), riser_mm: Some(180.0), ..Default::default() });
        assert_ne!(fp, model_fingerprint(&stair), "a stair");

        let mut equipment = base.clone();
        equipment.equipment.push(crate::engine::Equipment { id: "e1".into(), z_max: 900.0, ..Default::default() });
        assert_ne!(fp, model_fingerprint(&equipment), "a piece of equipment");

        let mut obstacle = base.clone();
        obstacle.obstacles.push(crate::engine::Obstacle { id: "o1".into(), half_thickness_mm: 100.0, ..Default::default() });
        assert_ne!(fp, model_fingerprint(&obstacle), "an obstacle");

        let mut storeys = base.clone();
        storeys.storeys = Some(3);
        assert_ne!(fp, model_fingerprint(&storeys), "the storeys");

        let mut point = base.clone();
        point.doors[0].at = Some(P2::new(1000.0, 0.0));
        assert_ne!(fp, model_fingerprint(&point), "a door's position");

        let mut level = base.clone();
        level.doors[0].level = "Level 2".into();
        assert_ne!(fp, model_fingerprint(&level), "a door's level");
    }

    #[test]
    fn the_token_does_not_round_the_numbers_away() {
        let (mut plan, b, rules) = a_plan();
        let token = plan.confirm_token();
        plan.commands[0].after += 1e-9;
        assert_ne!(token, plan.confirm_token(), "a threshold that differs in the last bits is a different plan");
        assert_eq!(verify(&plan, &token, &b, &rules), Err(PlanProblem::TokenMismatch));
    }

    #[test]
    fn a_plan_with_nothing_to_modify_still_has_a_token_and_verifies() {
        let b = building(1000.0);
        let rules = vec![door_rule(900.0)];
        let fams = families();
        let refs: Vec<&dyn RuleFamily> = fams.iter().map(|f| f as &dyn RuleFamily).collect();
        let plan = fixes::plan(&b, &rules, &refs);
        assert_eq!(plan.commands.len(), 0);
        assert_eq!(verify(&plan, &plan.confirm_token(), &b, &rules), Ok(()));
    }

    #[test]
    fn each_refusal_says_which_one_it_is() {
        assert!(PlanProblem::TokenMismatch.english().contains("not the plan that was shown"));
        assert!(PlanProblem::ModelChanged.english().contains("different model"));
        assert!(PlanProblem::RulesChanged.english().contains("different standard"));
    }
}
