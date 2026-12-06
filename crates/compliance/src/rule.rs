//! A rule as a code document states it, and the approval that makes it enforceable.
//!
//! Two rules from Bunyan are kept exactly: nothing that is read is approved on arrival, and an approval is bound to a
//! hash of what the rule decides, so changing the threshold of an approved rule makes it pending again. A rule file
//! that says "approved" is not approved; only [`Rule::approve`] on this session's rule is.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// What a rule type is: its key, the label a panel shows, the unit its threshold is kept in, whether it is a maximum,
/// and what its filter matches. A type is known only if it is in [`ALL_TYPES`]; an unknown one is not checkable, never
/// a pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleTypeInfo {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub is_max: bool,
    pub filter_help: &'static str,
}

/// The rule types this crate checks. Bunyan's architectural family, with the same keys, so a rule set written there
/// reads here unchanged.
pub mod types {
    pub const MIN_ROOM_AREA: &str = "MinRoomArea";
    pub const MIN_CEILING_HEIGHT: &str = "MinCeilingHeight";
    pub const MIN_DOOR_WIDTH: &str = "MinDoorWidth";
    pub const MIN_CORRIDOR_WIDTH: &str = "MinCorridorWidth";
    pub const MAX_STAIR_RISER: &str = "MaxStairRiser";
    pub const MIN_STAIR_TREAD: &str = "MinStairTread";
    pub const MAX_EGRESS_TRAVEL: &str = "MaxEgressTravel";
    pub const MIN_CLEARANCE: &str = "MinClearance";
    /// Text only: it needs a person, so it is never checked by the engine.
    pub const MANUAL: &str = "Manual";
}

pub const ALL_TYPES: &[RuleTypeInfo] = &[
    RuleTypeInfo {
        key: types::MIN_ROOM_AREA,
        label: "Minimum room area",
        unit: "m2",
        is_max: false,
        filter_help: "words from the room's name (empty = every room)",
    },
    RuleTypeInfo {
        key: types::MIN_CEILING_HEIGHT,
        label: "Minimum ceiling height",
        unit: "mm",
        is_max: false,
        filter_help: "words from the room's name (empty = every room)",
    },
    RuleTypeInfo {
        key: types::MIN_DOOR_WIDTH,
        label: "Minimum door width",
        unit: "mm",
        is_max: false,
        filter_help: "words from the door's or its type's name (empty = every door)",
    },
    RuleTypeInfo {
        key: types::MIN_CORRIDOR_WIDTH,
        label: "Minimum corridor width",
        unit: "mm",
        is_max: false,
        filter_help: "words from the corridor's name (empty = every room)",
    },
    RuleTypeInfo {
        key: types::MAX_STAIR_RISER,
        label: "Maximum stair riser",
        unit: "mm",
        is_max: true,
        filter_help: "words from the stair's name",
    },
    RuleTypeInfo {
        key: types::MIN_STAIR_TREAD,
        label: "Minimum stair tread",
        unit: "mm",
        is_max: false,
        filter_help: "words from the stair's name",
    },
    RuleTypeInfo {
        key: types::MAX_EGRESS_TRAVEL,
        label: "Maximum egress travel (straight line)",
        unit: "m",
        is_max: true,
        filter_help: "words that name an exit door (empty = every door)",
    },
    RuleTypeInfo {
        key: types::MIN_CLEARANCE,
        label: "Minimum clearance in front of equipment",
        unit: "mm",
        is_max: false,
        filter_help: "words from the equipment's name (empty = every piece)",
    },
    RuleTypeInfo { key: types::MANUAL, label: "Text only (manual review)", unit: "", is_max: false, filter_help: "" },
];

/// What a rule type says about itself, if it is one this crate knows.
pub fn type_info(key: &str) -> Option<&'static RuleTypeInfo> {
    ALL_TYPES.iter().find(|t| t.key == key)
}

pub fn is_known(key: &str) -> bool {
    type_info(key).is_some()
}

/// Where a rule stands. `Approved` is never read from a file: see [`Rule::status`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Pending,
    Approved,
    Rejected,
}

/// One rule, as the document states it and as a person approved it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    /// The clause it came from, as the document numbers it.
    #[serde(rename = "clauseRef", default)]
    pub clause_ref: String,
    /// The clause's own words, so a result can quote what it enforces.
    #[serde(default)]
    pub clause: String,
    /// What the rule requires, in a sentence the user reads.
    #[serde(default)]
    pub statement: String,
    /// One of [`ALL_TYPES`]' keys.
    #[serde(rename = "type", default)]
    pub type_key: String,
    #[serde(default)]
    pub threshold: f64,
    /// Which elements the rule is about: words from a name, separated by `,` `;` `|` or `،`.
    #[serde(default)]
    pub filter: String,
    /// The unit the document wrote the threshold in. Empty: the type's own.
    #[serde(default)]
    pub unit: String,
    /// An optional condition on the building itself, e.g. `height_m > 22.86`: the rule applies only where it holds.
    /// Empty: the rule always applies. Read by [`crate::scope`], never by the assistant, and part of the content hash,
    /// so editing it after approval drops the approval.
    #[serde(rename = "appliesWhen", default)]
    pub applies_when: String,
    /// The code set it belongs to, e.g. "ECP 203 2025". Empty for an old file or a manual rule.
    #[serde(rename = "codeKey", default)]
    pub code_key: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub status: Status,
    /// The content hash this approval was given for. It is what makes an edit drop the approval.
    #[serde(default)]
    pub approval_hash: Option<String>,
}

impl Default for Rule {
    fn default() -> Self {
        Rule {
            id: String::new(),
            clause_ref: String::new(),
            clause: String::new(),
            statement: String::new(),
            type_key: types::MANUAL.to_string(),
            threshold: 0.0,
            filter: String::new(),
            unit: String::new(),
            code_key: String::new(),
            applies_when: String::new(),
            source: "manual".to_string(),
            status: Status::Pending,
            approval_hash: None,
        }
    }
}

impl Rule {
    /// A hash of everything that decides what this rule checks. Two rules that check the same thing hash the same, in
    /// any project; a changed threshold, filter, unit, clause or type is a different hash and is not approved.
    pub fn content_hash(&self) -> String {
        let mut parts: Vec<String> = vec![
            self.id.clone(),
            self.type_key.clone(),
            // The bits, not the text: 3, 3.0 and 3.0000000001 must not collide by rounding.
            format!("{:016x}", self.threshold.to_bits()),
            self.unit.clone(),
            self.filter.clone(),
            self.code_key.clone(),
            self.clause_ref.clone(),
            self.clause.clone(),
            self.statement.clone(),
            self.applies_when.clone(),
        ];
        for p in &mut parts {
            *p = p.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        let joined = parts.join("\u{1f}");
        let digest = Sha256::digest(joined.as_bytes());
        digest.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Where the rule stands now: approved only while its content is the content that was approved.
    pub fn status(&self) -> Status {
        match self.status {
            Status::Approved if self.approval_hash.as_deref() == Some(self.content_hash().as_str()) => Status::Approved,
            Status::Approved => Status::Pending,
            other => other,
        }
    }

    pub fn is_approved(&self) -> bool {
        self.status() == Status::Approved
    }

    /// Approve the rule as it is now. This is the only way a rule becomes enforceable.
    pub fn approve(&mut self) {
        self.status = Status::Approved;
        self.approval_hash = Some(self.content_hash());
    }

    /// Whether this rule's condition on the building can be read at all, and if not, why. A condition nobody can read
    /// must be refused where the rule is written or approved, not only when a check runs.
    pub fn condition_problem(&self) -> Option<String> {
        crate::scope::Condition::parse(&self.applies_when).err()
    }

    /// Withdraw an approval without rejecting the rule.
    pub fn unapprove(&mut self) {
        self.status = Status::Pending;
        self.approval_hash = None;
    }

    /// Unique across code sets: the same clause number in two codes never collides.
    pub fn qualified_id(&self) -> String {
        if self.code_key.is_empty() {
            self.id.clone()
        } else {
            format!("{}:{}/{}", self.code_key.len(), self.code_key, self.id)
        }
    }

    /// The unit the threshold is kept in: the document's if it wrote one, else the type's.
    pub fn internal_unit(&self) -> &'static str {
        type_info(&self.type_key).map(|t| t.unit).unwrap_or("")
    }

    /// The threshold in the type's own unit, or why it cannot be read. A unit this crate does not convert is an error,
    /// not a guess: a rule in a unit nobody converted is not checkable.
    pub fn effective_threshold(&self) -> Result<f64, UnitProblem> {
        let internal = self.internal_unit();
        if internal.is_empty() {
            return Ok(self.threshold);
        }
        to_internal(self.threshold, &self.unit, internal)
    }

    /// Fill what a file left out and return the rule to pending: used by every loader.
    pub fn sanitize(&mut self) {
        if self.type_key.trim().is_empty() {
            self.type_key = types::MANUAL.to_string();
        }
        if self.source.is_empty() {
            self.source = "file".to_string();
        }
        self.applies_when = self.applies_when.trim().to_string();
        // A file never approves anything: the person approves after reading it here.
        self.status = if self.status == Status::Rejected { Status::Rejected } else { Status::Pending };
        self.approval_hash = None;
    }
}

/// Why a threshold cannot be read in the type's unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnitProblem {
    /// The unit the document wrote is one this crate does not convert.
    Unknown { unit: String, expected: String },
}

impl UnitProblem {
    pub fn english(&self) -> String {
        match self {
            UnitProblem::Unknown { unit, expected } => {
                format!("the unit '{unit}' is not one this program converts (the rule type is in {expected})")
            }
        }
    }
}

/// A number in `from`, in `to`. Only the units a code document uses for these rule types: lengths in mm, m, cm, and
/// areas in m², mm², cm². Anything else is [`UnitProblem::Unknown`]; nothing is guessed.
pub fn to_internal(value: f64, from: &str, to: &str) -> Result<f64, UnitProblem> {
    let f = from.trim().to_lowercase();
    let t = to.trim().to_lowercase();
    if f.is_empty() || f == t {
        return Ok(value);
    }
    let mm = |unit: &str| -> Option<f64> {
        match unit {
            "mm" => Some(1.0),
            "cm" => Some(10.0),
            "m" | "meter" | "metre" => Some(1000.0),
            _ => None,
        }
    };
    let m2 = |unit: &str| -> Option<f64> {
        match unit {
            "m2" | "m²" | "sqm" => Some(1.0),
            "mm2" | "mm²" => Some(1e-6),
            "cm2" | "cm²" => Some(1e-4),
            _ => None,
        }
    };
    match (mm(&f), mm(&t)) {
        (Some(a), Some(b)) => return Ok(value * a / b),
        _ => {}
    }
    match (m2(&f), m2(&t)) {
        (Some(a), Some(b)) => return Ok(value * a / b),
        _ => {}
    }
    Err(UnitProblem::Unknown { unit: from.to_string(), expected: to.to_string() })
}

/// Problems that make a rule set unsafe to run. Only approved rules matter: a pending rule is not a rule yet.
pub fn validate(rules: &[Rule]) -> Vec<String> {
    let mut problems = Vec::new();
    let approved: Vec<&Rule> = rules.iter().filter(|r| r.is_approved()).collect();
    for r in &approved {
        if r.id.trim().is_empty() {
            problems.push("an approved rule has no number".to_string());
        }
        if let Err(p) = r.effective_threshold() {
            problems.push(format!("rule {}: {}", r.id, p.english()));
        }
        if let Some(p) = r.condition_problem() {
            problems.push(format!("rule {}: its condition cannot be read ({p}), so it would never check", r.id));
        }
        if r.type_key != types::MANUAL {
            let t = r.threshold;
            if !t.is_finite() || t <= 0.0 {
                problems.push(format!("rule {}: the threshold must be a number above zero", r.id));
            }
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for r in &approved {
        if r.id.trim().is_empty() {
            continue;
        }
        let key = r.qualified_id().to_lowercase();
        if seen.contains(&key) {
            problems.push(format!("two approved rules share the number {}", r.qualified_id()));
        } else {
            seen.push(key);
        }
    }
    problems
}

/// Rules read from a JSON array, as a code set or a file holds them: every rule comes back pending, and entries that
/// are null are counted and skipped rather than dropped in silence.
pub fn load(json: &str) -> Result<(Vec<Rule>, usize), String> {
    let raw: Vec<Option<Rule>> = serde_json::from_str(json).map_err(|e| format!("the rule file is not a list of rules: {e}"))?;
    let mut skipped = 0;
    let mut rules = Vec::new();
    for entry in raw {
        match entry {
            Some(mut r) => {
                r.sanitize();
                rules.push(r);
            }
            None => skipped += 1,
        }
    }
    Ok((rules, skipped))
}

pub fn save(rules: &[Rule]) -> String {
    serde_json::to_string_pretty(rules).unwrap_or_else(|_| "[]".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn door_rule() -> Rule {
        Rule {
            id: "3.2.1".into(),
            clause_ref: "3.2.1".into(),
            clause: "Door leaves in a means of escape shall be at least 850 mm wide.".into(),
            statement: "every door at least 850 mm".into(),
            type_key: types::MIN_DOOR_WIDTH.into(),
            threshold: 850.0,
            filter: "".into(),
            unit: "mm".into(),
            code_key: "ECP 203 2025".into(),
            ..Rule::default()
        }
    }

    #[test]
    fn an_approval_does_not_survive_an_edit() {
        let mut r = door_rule();
        assert_eq!(r.status(), Status::Pending, "a new rule is pending");
        r.approve();
        assert!(r.is_approved());
        r.threshold = 800.0;
        assert_eq!(r.status(), Status::Pending, "changing the threshold must drop the approval");
        assert!(!r.is_approved());
    }

    #[test]
    fn a_file_that_says_approved_is_pending() {
        let mut r = door_rule();
        r.approve();
        let json = save(&[r]);
        let (loaded, skipped) = load(&json).expect("a rule list reads back");
        assert_eq!(skipped, 0);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].status(), Status::Pending, "nothing is approved by a file");
        assert!(loaded[0].approval_hash.is_none());
    }

    #[test]
    fn the_same_content_hashes_the_same_and_a_change_does_not() {
        let a = door_rule();
        let mut b = door_rule();
        assert_eq!(a.content_hash(), b.content_hash());
        b.filter = "corridor".into();
        assert_ne!(a.content_hash(), b.content_hash());
        // Whitespace that decides nothing is not a change.
        let mut c = door_rule();
        c.clause = c.clause.replace(' ', "  ");
        assert_eq!(a.content_hash(), c.content_hash(), "runs of spaces are not content");
    }

    #[test]
    fn the_threshold_converts_only_units_it_knows() {
        let mut r = door_rule();
        assert_eq!(r.effective_threshold(), Ok(850.0));
        r.unit = "m".into();
        assert_eq!(r.effective_threshold(), Ok(850_000.0), "850 m is 850000 mm");
        r.unit = "cm".into();
        assert_eq!(r.effective_threshold(), Ok(8500.0));
        r.unit = "ft".into();
        assert!(matches!(r.effective_threshold(), Err(UnitProblem::Unknown { .. })), "feet are not guessed");
    }

    #[test]
    fn an_area_in_metres_converts_to_metres_squared_units() {
        assert_eq!(to_internal(2.0, "m2", "m2"), Ok(2.0));
        assert_eq!(to_internal(1.0, "cm2", "m2"), Ok(0.0001));
    }

    #[test]
    fn the_validator_names_what_makes_a_set_unsafe() {
        let mut a = door_rule();
        a.approve();
        assert!(validate(&[a.clone()]).is_empty());

        let mut no_id = a.clone();
        no_id.id = "  ".into();
        no_id.approve();
        assert!(validate(&[no_id]).iter().any(|p| p.contains("no number")));

        let mut bad_unit = a.clone();
        bad_unit.unit = "ft".into();
        bad_unit.approve();
        assert!(validate(&[bad_unit]).iter().any(|p| p.contains("not one this program converts")));

        let mut zero = a.clone();
        zero.threshold = 0.0;
        zero.approve();
        assert!(validate(&[zero]).iter().any(|p| p.contains("above zero")));

        let mut nan = a.clone();
        nan.threshold = f64::NAN;
        nan.approve();
        assert!(validate(&[nan]).iter().any(|p| p.contains("above zero")));

        let mut dup = a.clone();
        dup.approve();
        assert!(validate(&[a, dup]).iter().any(|p| p.contains("share the number")));

        // A pending duplicate is not a problem: it is not a rule yet.
        let mut pending_dup = door_rule();
        pending_dup.status = Status::Pending;
        let mut approved = door_rule();
        approved.approve();
        assert!(validate(&[approved, pending_dup]).is_empty());
    }

    #[test]
    fn a_null_entry_is_counted_not_dropped_in_silence() {
        let json = format!("[{}, null]", serde_json::to_string(&door_rule()).unwrap());
        let (rules, skipped) = load(&json).expect("reads");
        assert_eq!(rules.len(), 1);
        assert_eq!(skipped, 1);
        assert!(load("not json").is_err());
    }

    #[test]
    fn a_rule_with_no_type_is_a_manual_rule_and_a_rejected_one_stays_rejected() {
        let mut r = Rule { type_key: "  ".into(), ..Rule::default() };
        r.status = Status::Rejected;
        r.sanitize();
        assert_eq!(r.type_key, types::MANUAL);
        assert_eq!(r.status(), Status::Rejected);
    }

    #[test]
    fn the_same_clause_number_in_two_codes_does_not_collide() {
        let mut a = door_rule();
        let mut b = door_rule();
        b.code_key = "IBC 2021".into();
        assert_ne!(a.qualified_id(), b.qualified_id());
        a.code_key.clear();
        assert_eq!(a.qualified_id(), "3.2.1");
    }

    #[test]
    fn an_unreadable_condition_is_refused_before_a_check_runs() {
        let mut r = door_rule();
        r.applies_when = "width > 3".into();
        assert!(r.condition_problem().is_some(), "a condition this crate cannot read is a problem at the rule");
        r.approve();
        let problems = validate(&[r.clone()]);
        assert!(problems.iter().any(|p| p.contains("condition cannot be read")), "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("would never check")), "the reason says what it costs the user: {problems:?}");

        // A condition it can read, and no condition at all, are both fine.
        r.applies_when = "height_m > 22.86".into();
        r.approve();
        assert!(validate(&[r.clone()]).is_empty());
        r.applies_when = String::new();
        r.approve();
        assert!(validate(&[r]).is_empty());
    }

    #[test]
    fn editing_the_condition_after_approval_drops_the_approval() {
        let mut r = Rule { id: "HI-01".into(), type_key: types::MIN_DOOR_WIDTH.into(), threshold: 900.0, ..Rule::default() };
        r.approve();
        assert!(r.is_approved());
        r.applies_when = "height_m > 22.86".into();
        assert!(!r.is_approved(), "the condition decides what the rule does, so it is part of the approval");
        assert_eq!(r.status(), Status::Pending);
    }
}
