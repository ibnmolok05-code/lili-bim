//! Whether a rule applies to this building at all.
//!
//! A rule can carry an optional condition written as `quantity operator number`, for example `height_m > 22.86` or
//! `storeys >= 5`. Fixed code reads it against numbers the model already holds; the assistant never evaluates it and
//! never writes one. There are four outcomes, and none of them is a pass:
//!
//! - **applies**: the rule runs as usual.
//! - **out of scope**: the rule is listed with its condition and counted in nothing. It is not a pass, and it is not
//!   a failure.
//! - **unknown**: the building does not carry the quantity (nobody read the height), so the rule is not checkable and
//!   says which quantity is missing.
//! - **not readable**: the condition itself cannot be read, so the rule is not checkable and says why.
//!
//! A rule that silently stops applying is worse than one that fails, so nothing here returns "skip".

use crate::engine::Building;

/// The quantities a condition may name. Each is read from the building, never computed here: a height recomputed from
/// level elevations drops base offsets and turns a passing room into a failing one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    HeightM,
    Storeys,
}

impl Field {
    pub fn name(self) -> &'static str {
        match self {
            Field::HeightM => "height_m",
            Field::Storeys => "storeys",
        }
    }

    fn read(self, b: &Building) -> Option<f64> {
        match self {
            Field::HeightM => b.height_m,
            Field::Storeys => b.storeys.map(f64::from),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Gt,
    Ge,
    Lt,
    Le,
    Eq,
}

impl Op {
    pub fn symbol(self) -> &'static str {
        match self {
            Op::Gt => ">",
            Op::Ge => ">=",
            Op::Lt => "<",
            Op::Le => "<=",
            Op::Eq => "==",
        }
    }

    fn holds(self, value: f64, limit: f64) -> bool {
        match self {
            Op::Gt => value > limit,
            Op::Ge => value >= limit,
            Op::Lt => value < limit,
            Op::Le => value <= limit,
            // Equality on measured lengths: a millimetre of noise must not turn a match into a miss.
            Op::Eq => (value - limit).abs() < 1e-9,
        }
    }
}

/// The quantities a condition may name, in the words the file uses.
pub const FIELDS: &[&str] = &["height_m", "storeys"];
/// The operators a condition may use, longest first so `>=` is not read as `>`.
pub const OPS: &[&str] = &[">=", "<=", "==", ">", "<"];

#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub field: Field,
    pub op: Op,
    pub value: f64,
}

impl Condition {
    /// `Ok(None)` when the condition is empty: the rule always applies. `Err` names what is wrong with it.
    pub fn parse(text: &str) -> Result<Option<Condition>, String> {
        let t = text.trim();
        if t.is_empty() {
            return Ok(None);
        }
        for (symbol, op) in [(">=", Op::Ge), ("<=", Op::Le), ("==", Op::Eq), (">", Op::Gt), ("<", Op::Lt)] {
            let Some(at) = t.find(symbol) else { continue };
            let left = t[..at].trim();
            let right = t[at + symbol.len()..].trim();
            let field = match FIELDS.iter().position(|f| *f == left) {
                Some(0) => Field::HeightM,
                Some(_) => Field::Storeys,
                None => {
                    return Err(format!(
                        "the condition names a quantity this check does not know: '{}' (it knows: {})",
                        left,
                        FIELDS.join(", ")
                    ));
                }
            };
            let value: f64 = match right.parse() {
                Ok(v) => v,
                Err(_) => return Err(format!("the condition's number cannot be read: '{}'", right)),
            };
            if !value.is_finite() {
                return Err(format!("the condition's number is not a finite number: '{}'", right));
            }
            return Ok(Some(Condition { field, op, value }));
        }
        Err(format!("the condition is not 'quantity operator number' (operators: {})", OPS.join(" ")))
    }

    /// The condition as the user reads it, with the number as the file wrote it.
    pub fn describe(&self) -> String {
        format!("{} {} {}", self.field.name(), self.op.symbol(), self.value)
    }
}

/// What a condition says about one building.
#[derive(Clone, Debug, PartialEq)]
pub enum Scope {
    Applies,
    OutOfScope { condition: String },
    Unknown { quantity: String },
    NotReadable { reason: String },
}

/// Read a rule's condition against the building. Empty condition: applies.
pub fn evaluate(text: &str, b: &Building) -> Scope {
    let condition = match Condition::parse(text) {
        Ok(None) => return Scope::Applies,
        Ok(Some(c)) => c,
        Err(reason) => return Scope::NotReadable { reason },
    };
    match condition.field.read(b) {
        None => Scope::Unknown { quantity: condition.field.name().to_string() },
        Some(value) => {
            if condition.op.holds(value, condition.value) {
                Scope::Applies
            } else {
                Scope::OutOfScope { condition: condition.describe() }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{self, ArchFamily, Building, Door, P2, RuleFamily, Severity, ViolationCode};
    use crate::rule::{Rule, types};

    fn families() -> Vec<&'static dyn RuleFamily> {
        static ARCH: ArchFamily = ArchFamily { exit_words: Vec::new() };
        vec![&ARCH as &dyn RuleFamily]
    }

    fn door_building(width_mm: f64) -> Building {
        Building {
            doors: vec![Door {
                id: "10".into(),
                name: "Single door".into(),
                level: "L1".into(),
                width_mm: Some(width_mm),
                at: Some(P2::new(0.0, 0.0)),
            }],
            ..Building::default()
        }
    }

    fn high_rise_door_rule(condition: &str) -> Rule {
        let mut r = Rule {
            id: "HI-01".into(),
            type_key: types::MIN_DOOR_WIDTH.into(),
            threshold: 900.0,
            applies_when: condition.into(),
            ..Rule::default()
        };
        r.approve();
        r
    }

    #[test]
    fn a_well_formed_condition_is_read() {
        let c = Condition::parse("height_m > 22.86").unwrap().unwrap();
        assert_eq!(c.field, Field::HeightM);
        assert_eq!(c.op, Op::Gt);
        assert!((c.value - 22.86).abs() < 1e-9);
        assert_eq!(c.describe(), "height_m > 22.86");
        let s = Condition::parse("storeys >= 5").unwrap().unwrap();
        assert_eq!(s.field, Field::Storeys);
        assert_eq!(s.op, Op::Ge);
        assert!(Condition::parse("   ").unwrap().is_none(), "an empty condition means the rule always applies");
    }

    #[test]
    fn a_condition_that_cannot_be_read_is_refused_with_the_reason() {
        for bad in ["width > 3", "height_m ~ 3", "height_m > abc", "height_m >", "22.86"] {
            assert!(Condition::parse(bad).is_err(), "'{bad}' must not be read as a condition");
        }
        assert!(Condition::parse("width > 3").unwrap_err().contains("does not know"));
    }

    #[test]
    fn the_rule_runs_on_the_building_it_was_written_for() {
        let mut b = door_building(800.0);
        b.height_m = Some(30.0);
        let res = engine::run(&b, &[high_rise_door_rule("height_m > 22.86")], &families());
        assert_eq!(res.error_count(), 1, "above the threshold the rule must run: {:?}", res.violations);
        assert!(res.out_of_scope.is_empty());
        assert_eq!(res.checked_total(), 1);
    }

    #[test]
    fn a_rule_that_leaves_the_scope_is_listed_and_never_counted_as_a_pass() {
        let mut b = door_building(800.0);
        b.height_m = Some(20.0);
        let res = engine::run(&b, &[high_rise_door_rule("height_m > 22.86")], &families());
        assert_eq!(res.error_count(), 0, "the rule does not apply, so it cannot fail: {:?}", res.violations);
        assert_eq!(res.not_checkable_count(), 0, "out of scope is not 'not checked': {:?}", res.violations);
        assert_eq!(res.out_of_scope.len(), 1);
        assert_eq!(res.out_of_scope[0].rule_id, "HI-01");
        assert!(res.out_of_scope[0].condition.contains("22.86"), "{:?}", res.out_of_scope);
        assert_eq!(res.checked_total(), 0, "a rule out of scope checked nothing, and nothing here is a pass");
        assert_eq!(res.summaries.len(), 1);
        assert!(res.summaries[0].note.as_deref().unwrap_or("").contains("out of scope"));
    }

    #[test]
    fn an_unknown_quantity_is_not_checkable_and_not_out_of_scope() {
        let b = door_building(800.0); // height_m stays None: nobody read the height
        let res = engine::run(&b, &[high_rise_door_rule("height_m > 22.86")], &families());
        assert_eq!(res.error_count(), 0);
        assert!(res.out_of_scope.is_empty(), "an unknown height must not be reported as out of scope");
        assert_eq!(res.not_checkable_count(), 1, "{:?}", res.violations);
        assert!(matches!(res.violations[0].code, ViolationCode::ScopeValueUnknown(_)));
        assert!(res.violations[0].required.is_none(), "there is no number to compare against");
        assert!(!res.is_clean(), "a rule that could not run is not a clean check");
    }

    #[test]
    fn a_condition_this_crate_cannot_read_is_not_checkable_with_its_reason() {
        let mut b = door_building(800.0);
        b.height_m = Some(30.0);
        let res = engine::run(&b, &[high_rise_door_rule("width > 3")], &families());
        assert_eq!(res.error_count(), 0);
        assert_eq!(res.not_checkable_count(), 1, "{:?}", res.violations);
        match &res.violations[0].code {
            ViolationCode::ConditionNotReadable(reason) => assert!(reason.contains("does not know"), "{reason}"),
            other => panic!("expected ConditionNotReadable, got {other:?}"),
        }
        assert!(res.violations[0].severity == Severity::NotCheckable);
    }

    #[test]
    fn a_rule_without_a_condition_still_runs_on_a_bungalow() {
        // The control: the gate is the condition, not the rule's type or the building's size.
        let mut b = door_building(800.0);
        b.height_m = Some(6.0);
        let res = engine::run(&b, &[high_rise_door_rule("")], &families());
        assert_eq!(res.error_count(), 1, "{:?}", res.violations);
        assert!(res.out_of_scope.is_empty());
    }

    #[test]
    fn a_storey_condition_counts_storeys() {
        let mut b = door_building(800.0);
        b.storeys = Some(8);
        let r = engine::run(&b, &[high_rise_door_rule("storeys >= 5")], &families());
        assert_eq!(r.error_count(), 1, "{:?}", r.violations);
        b.storeys = Some(3);
        let r = engine::run(&b, &[high_rise_door_rule("storeys >= 5")], &families());
        assert_eq!(r.error_count(), 0);
        assert_eq!(r.out_of_scope.len(), 1);
        b.storeys = None;
        let r = engine::run(&b, &[high_rise_door_rule("storeys >= 5")], &families());
        assert_eq!(r.not_checkable_count(), 1, "a storey count nobody read is not checkable");
    }
}
