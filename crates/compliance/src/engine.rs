//! A deterministic check of a building against approved rules.
//!
//! Same building and same rules give the same result, in the same order: no clock, no network, no randomness, and
//! rules run in qualified-id order. "Not checkable" is a severity of its own and is never a pass: an unknown rule
//! type, a threshold that cannot be read, nothing matching the rule's filter, a value the model does not hold, or a
//! family that reports a problem all come back as not-checkable. [`CheckResult::is_clean`] is true only when nothing
//! failed and nothing was left unchecked.

use crate::rule::{self, Rule};
use std::fmt;

/// A point in plan, in millimetres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct P2 {
    pub x: f64,
    pub y: f64,
}

impl P2 {
    pub fn new(x: f64, y: f64) -> P2 {
        P2 { x, y }
    }
}

/// A room as the check sees it. `height_mm` is the clear height, `width_mm` the narrowest width of a corridor, both
/// `None` when the model does not hold them: that is not-checkable, never a pass.
#[derive(Clone, Debug, Default)]
pub struct Space {
    pub id: String,
    pub name: String,
    pub level: String,
    pub area_m2: f64,
    pub height_mm: Option<f64>,
    pub width_mm: Option<f64>,
    /// Its boundary, for the egress distance. Empty: the centroid alone is used.
    pub points: Vec<P2>,
}

#[derive(Clone, Debug, Default)]
pub struct Door {
    pub id: String,
    pub name: String,
    pub level: String,
    pub width_mm: Option<f64>,
    pub at: Option<P2>,
}

#[derive(Clone, Debug, Default)]
pub struct Stair {
    pub id: String,
    pub name: String,
    pub riser_mm: Option<f64>,
    pub tread_mm: Option<f64>,
}

/// A piece of equipment whose front clearance a rule may check: the way it faces, and its footprint in plan.
#[derive(Clone, Debug, Default)]
pub struct Equipment {
    pub id: String,
    pub name: String,
    pub facing: Option<P2>,
    pub footprint: Vec<P2>,
    pub z_min: f64,
    pub z_max: f64,
}

/// Anything that can stand in front of equipment: a wall (a path with a thickness) or a body (a footprint).
#[derive(Clone, Debug, Default)]
pub struct Obstacle {
    pub id: String,
    pub name: String,
    pub footprint: Vec<P2>,
    pub path: Option<Vec<P2>>,
    pub half_thickness_mm: f64,
    pub z_min: f64,
    pub z_max: f64,
}

/// What a check runs over: the plain view of a Lili BIM model this crate needs. Nothing else of the model reaches it.
#[derive(Clone, Debug, Default)]
pub struct Building {
    pub spaces: Vec<Space>,
    pub doors: Vec<Door>,
    pub stairs: Vec<Stair>,
    pub equipment: Vec<Equipment>,
    pub obstacles: Vec<Obstacle>,
    /// Rooms the model could not measure (unplaced, no boundary): said out loud, never hidden.
    pub skipped_rooms: u32,
    /// The building's height above ground in metres, read from the model. `None` when nobody read it, which makes a
    /// rule that depends on it not checkable rather than silently out of scope.
    pub height_m: Option<f64>,
    /// The number of storeys above ground, read from the model.
    pub storeys: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
    NotCheckable,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
            Severity::NotCheckable => "notcheckable",
        }
    }
}

/// What a result says, as data rather than a sentence: the window says it in the user's language, and
/// [`ViolationCode::english`] is for tests and logs.
#[derive(Clone, Debug, PartialEq)]
pub enum ViolationCode {
    RoomAreaBelow,
    RoomHeightUnknown,
    RoomHeightBelow,
    DoorWidthUnknown,
    DoorWidthBelow,
    CorridorWidthUnknown,
    CorridorWidthBelow,
    StairRiserUnknown,
    StairRiserAbove,
    StairTreadUnknown,
    StairTreadBelow,
    NoExitOnLevel(String),
    EgressTooFar,
    FacingUnknown,
    ClearanceBlocked {
        obstacle: String,
        obstacle_id: String,
    },
    UnmeasurableRooms(u32),
    UnitUnconvertible(String),
    ThresholdInvalid,
    NoFamilyForType(String),
    NoMatchingElements,
    FamilyError(String),
    ManualRule,
    /// The rule's condition on the building cannot be read, so the rule could not run.
    ConditionNotReadable(String),
    /// The rule's condition names a quantity the building does not carry, so the rule could not run.
    ScopeValueUnknown(String),
}

impl ViolationCode {
    pub fn english(&self) -> String {
        match self {
            ViolationCode::RoomAreaBelow => "the room is smaller than the rule requires".into(),
            ViolationCode::RoomHeightUnknown => "the room's height is not available".into(),
            ViolationCode::RoomHeightBelow => "the room is lower than the rule requires".into(),
            ViolationCode::DoorWidthUnknown => "the door's width is not available".into(),
            ViolationCode::DoorWidthBelow => "the door is narrower than the rule requires".into(),
            ViolationCode::CorridorWidthUnknown => "no boundary to measure the corridor's width from".into(),
            ViolationCode::CorridorWidthBelow => "the corridor is narrower than the rule requires".into(),
            ViolationCode::StairRiserUnknown => "the stair's riser is not available".into(),
            ViolationCode::StairRiserAbove => "the stair's riser is higher than the rule allows".into(),
            ViolationCode::StairTreadUnknown => "the stair's tread is not available".into(),
            ViolationCode::StairTreadBelow => "the stair's tread is shallower than the rule requires".into(),
            ViolationCode::NoExitOnLevel(level) => format!("no exit door on level '{level}' (check the door type names)"),
            ViolationCode::EgressTooFar => "the travel distance to the nearest exit is longer than the rule allows".into(),
            ViolationCode::FacingUnknown => "the equipment's facing is not known, so its clearance cannot be checked".into(),
            ViolationCode::ClearanceBlocked { obstacle, obstacle_id } => {
                format!("the front clearance is blocked by {obstacle} #{obstacle_id}")
            }
            ViolationCode::UnmeasurableRooms(n) => format!("{n} room(s) could not be measured and were not checked"),
            ViolationCode::UnitUnconvertible(u) => format!("the rule's unit cannot be read: {u}"),
            ViolationCode::ThresholdInvalid => "the threshold is not a number above zero".into(),
            ViolationCode::NoFamilyForType(t) => format!("no check is registered for the rule type {t}"),
            ViolationCode::NoMatchingElements => "nothing matched the rule's filter, so nothing was checked (this is not a pass)".into(),
            ViolationCode::FamilyError(e) => format!("the check could not run: {e}"),
            ViolationCode::ManualRule => "a text rule: it needs a person to review it".into(),
            ViolationCode::ConditionNotReadable(reason) => format!("the rule's condition cannot be read: {reason}"),
            ViolationCode::ScopeValueUnknown(q) => {
                format!("the rule depends on {q}, which the model does not carry, so it was not checked")
            }
        }
    }
}

/// One rule's line in a breakdown of a check: what it checked, what failed, what it could not check, and whether it
/// ran at all. This is the table a panel shows and the chat quotes, built from one result so the two cannot disagree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuleBreakdown {
    pub rule_id: String,
    pub code_key: String,
    pub checked: usize,
    pub failed: usize,
    pub not_checkable: usize,
    pub warnings: usize,
    pub infos: usize,
    /// The condition that put the rule out of scope. Empty when the rule ran.
    pub out_of_scope: String,
    pub note: Option<String>,
}

impl RuleBreakdown {
    /// True when this rule neither failed nor was left unchecked: the only shape that may be read as a pass.
    pub fn is_pass(&self) -> bool {
        self.failed == 0 && self.not_checkable == 0 && self.out_of_scope.is_empty()
    }
}

/// One result of one rule on one element (or on the model, when it is not tied to an element).
#[derive(Clone, Debug, PartialEq)]
pub struct Violation {
    pub element_id: String,
    pub element_name: String,
    pub rule_id: String,
    pub code_key: String,
    pub severity: Severity,
    pub code: ViolationCode,
    pub actual: Option<f64>,
    pub required: Option<f64>,
}

impl Violation {
    pub fn qualified_rule_id(&self) -> String {
        if self.code_key.is_empty() {
            self.rule_id.clone()
        } else {
            format!("{}:{}/{}", self.code_key.len(), self.code_key, self.rule_id)
        }
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {} | {}", self.severity.as_str(), self.rule_id, self.code.english())?;
        if let (Some(a), Some(r)) = (self.actual, self.required) {
            write!(f, " | actual {a}, required {r}")?;
        }
        Ok(())
    }
}

/// How one rule went: what it checked, what failed, what it could not check.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuleSummary {
    pub rule_id: String,
    pub code_key: String,
    pub checked: usize,
    pub failed: usize,
    pub not_checkable: usize,
    pub note: Option<String>,
}

/// A rule that did not apply to this building, kept so the answer can name it. It is not a pass and not a failure.
#[derive(Clone, Debug, PartialEq)]
pub struct OutOfScope {
    pub rule_id: String,
    pub code_key: String,
    /// The condition as it reads, e.g. `height_m > 22.86`.
    pub condition: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckResult {
    pub violations: Vec<Violation>,
    pub summaries: Vec<RuleSummary>,
    /// Rules whose condition the building does not meet. Counted in nothing: see [`CheckResult::out_of_scope_count`].
    pub out_of_scope: Vec<OutOfScope>,
}

impl CheckResult {
    pub fn error_count(&self) -> usize {
        self.violations.iter().filter(|v| v.severity == Severity::Error).count()
    }

    pub fn not_checkable_count(&self) -> usize {
        self.violations.iter().filter(|v| v.severity == Severity::NotCheckable).count()
    }

    pub fn warning_count(&self) -> usize {
        self.violations.iter().filter(|v| v.severity == Severity::Warning).count()
    }

    pub fn checked_total(&self) -> usize {
        self.summaries.iter().map(|s| s.checked).sum()
    }

    /// How many rules were left out because the building does not meet their condition.
    pub fn out_of_scope_count(&self) -> usize {
        self.out_of_scope.len()
    }

    /// Every approved rule the last check ran, one line each, in qualified-id order. A rule that was out of scope is
    /// in here too, with its condition and zero counts, so a breakdown can never lose a rule.
    pub fn per_rule(&self) -> Vec<RuleBreakdown> {
        let mut out: Vec<RuleBreakdown> = Vec::new();
        for s in &self.summaries {
            let mut line = RuleBreakdown {
                rule_id: s.rule_id.clone(),
                code_key: s.code_key.clone(),
                checked: s.checked,
                failed: s.failed,
                not_checkable: s.not_checkable,
                note: s.note.clone(),
                ..RuleBreakdown::default()
            };
            for v in self.violations.iter().filter(|v| v.rule_id == s.rule_id && v.code_key == s.code_key) {
                match v.severity {
                    Severity::Warning => line.warnings += 1,
                    Severity::Info => line.infos += 1,
                    _ => {}
                }
            }
            if let Some(o) = self.out_of_scope.iter().find(|o| o.rule_id == s.rule_id && o.code_key == s.code_key) {
                line.out_of_scope = o.condition.clone();
            }
            out.push(line);
        }
        out.sort_by(|a, b| {
            let qa = if a.code_key.is_empty() { a.rule_id.clone() } else { format!("{}:{}/{}", a.code_key.len(), a.code_key, a.rule_id) };
            let qb = if b.code_key.is_empty() { b.rule_id.clone() } else { format!("{}:{}/{}", b.code_key.len(), b.code_key, b.rule_id) };
            qa.cmp(&qb)
        });
        out
    }

    /// True only when nothing failed and nothing was left unchecked.
    pub fn is_clean(&self) -> bool {
        !self.violations.iter().any(|v| v.severity == Severity::Error || v.severity == Severity::NotCheckable)
    }
}

/// What the program read from the model. A summary answer names what is there and what is missing, so "0 doors" is
/// never mistaken for "no doors in the building".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelSummary {
    pub rooms: usize,
    pub doors: usize,
    pub stairs: usize,
    pub equipment: usize,
    pub obstacles: usize,
    /// Rooms the model holds but the program could not measure.
    pub skipped_rooms: u32,
    /// The height above ground, when the model holds it. `None` makes a rule that depends on it not checkable.
    pub height_m: Option<f64>,
    pub storeys: Option<u32>,
}

impl Building {
    pub fn summary(&self) -> ModelSummary {
        ModelSummary {
            rooms: self.spaces.len(),
            doors: self.doors.len(),
            stairs: self.stairs.len(),
            equipment: self.equipment.len(),
            obstacles: self.obstacles.len(),
            skipped_rooms: self.skipped_rooms,
            height_m: self.height_m,
            storeys: self.storeys,
        }
    }
}

/// One family of checks: the rule types it answers for, and the check itself. A family that cannot do its work
/// returns `Err` and the engine reports the rule as not-checkable, never as a pass.
pub trait RuleFamily {
    fn type_keys(&self) -> &'static [&'static str];
    fn check(&self, b: &Building, r: &Rule, s: &mut RuleSummary, out: &mut Vec<Violation>) -> Result<(), String>;
}

/// The architectural checks: rooms, doors, corridors, stairs, egress and clearance.
pub struct ArchFamily {
    /// The words that name an exit door, used when a rule's filter is empty.
    pub exit_words: Vec<String>,
}

impl ArchFamily {
    pub fn new(exit_words: Vec<String>) -> ArchFamily {
        ArchFamily { exit_words }
    }
}

const EPS: f64 = 1e-6;

pub const ARCH_TYPES: &[&str] = &[
    rule::types::MIN_ROOM_AREA,
    rule::types::MIN_CEILING_HEIGHT,
    rule::types::MIN_DOOR_WIDTH,
    rule::types::MIN_CORRIDOR_WIDTH,
    rule::types::MAX_STAIR_RISER,
    rule::types::MIN_STAIR_TREAD,
    rule::types::MAX_EGRESS_TRAVEL,
    rule::types::MIN_CLEARANCE,
];

impl RuleFamily for ArchFamily {
    fn type_keys(&self) -> &'static [&'static str] {
        ARCH_TYPES
    }

    fn check(&self, b: &Building, r: &Rule, s: &mut RuleSummary, out: &mut Vec<Violation>) -> Result<(), String> {
        match r.type_key.as_str() {
            rule::types::MIN_ROOM_AREA => room_area(b, r, s, out),
            rule::types::MIN_CEILING_HEIGHT => room_height(b, r, s, out),
            rule::types::MIN_DOOR_WIDTH => door_width(b, r, s, out),
            rule::types::MIN_CORRIDOR_WIDTH => corridor_width(b, r, s, out),
            rule::types::MAX_STAIR_RISER => stair(b, r, s, out, true),
            rule::types::MIN_STAIR_TREAD => stair(b, r, s, out, false),
            rule::types::MAX_EGRESS_TRAVEL => egress(b, r, s, out, &self.exit_words),
            rule::types::MIN_CLEARANCE => clearance(b, r, s, out),
            other => return Err(format!("the architectural family has no check for {other}")),
        }
        Ok(())
    }
}

/// Whether a name matches a rule's filter: any of its words, case-insensitively, anywhere in the name. An empty
/// filter matches everything, or `default` when one is given.
pub fn matches(name: &str, filter: &str, default: &str) -> bool {
    let f = if filter.trim().is_empty() { default } else { filter };
    if f.trim().is_empty() {
        return true;
    }
    let hay = name.to_lowercase();
    f.split([',', ';', '|', '،']).map(str::trim).filter(|w| !w.is_empty()).any(|w| hay.contains(&w.to_lowercase()))
}

fn push(out: &mut Vec<Violation>, r: &Rule, id: &str, name: &str, sev: Severity, code: ViolationCode, actual: Option<f64>) {
    out.push(Violation {
        element_id: id.to_string(),
        element_name: name.to_string(),
        rule_id: r.id.clone(),
        code_key: r.code_key.clone(),
        severity: sev,
        code,
        actual,
        required: Some(r.threshold),
    });
}

fn room_area(b: &Building, r: &Rule, s: &mut RuleSummary, out: &mut Vec<Violation>) {
    for sp in sorted_spaces(b) {
        if sp.area_m2 <= 0.0 || !matches(&sp.name, &r.filter, "") {
            continue;
        }
        s.checked += 1;
        if sp.area_m2 < r.threshold - EPS {
            push(out, r, &sp.id, &sp.name, Severity::Error, ViolationCode::RoomAreaBelow, Some(sp.area_m2));
        }
    }
}

fn room_height(b: &Building, r: &Rule, s: &mut RuleSummary, out: &mut Vec<Violation>) {
    for sp in sorted_spaces(b) {
        if sp.area_m2 <= 0.0 || !matches(&sp.name, &r.filter, "") {
            continue;
        }
        match sp.height_mm {
            None => push(out, r, &sp.id, &sp.name, Severity::NotCheckable, ViolationCode::RoomHeightUnknown, None),
            Some(h) => {
                s.checked += 1;
                if h < r.threshold - EPS {
                    push(out, r, &sp.id, &sp.name, Severity::Error, ViolationCode::RoomHeightBelow, Some(h));
                }
            }
        }
    }
}

fn door_width(b: &Building, r: &Rule, s: &mut RuleSummary, out: &mut Vec<Violation>) {
    for d in sorted_doors(b) {
        if !matches(&d.name, &r.filter, "") {
            continue;
        }
        match d.width_mm {
            None => push(out, r, &d.id, &d.name, Severity::NotCheckable, ViolationCode::DoorWidthUnknown, None),
            Some(w) => {
                s.checked += 1;
                if w < r.threshold - EPS {
                    push(out, r, &d.id, &d.name, Severity::Error, ViolationCode::DoorWidthBelow, Some(w));
                }
            }
        }
    }
}

fn corridor_width(b: &Building, r: &Rule, s: &mut RuleSummary, out: &mut Vec<Violation>) {
    for sp in sorted_spaces(b) {
        if sp.area_m2 <= 0.0 || !matches(&sp.name, &r.filter, "") {
            continue;
        }
        match sp.width_mm {
            None => push(out, r, &sp.id, &sp.name, Severity::NotCheckable, ViolationCode::CorridorWidthUnknown, None),
            Some(w) => {
                s.checked += 1;
                if w < r.threshold - 0.5 {
                    push(out, r, &sp.id, &sp.name, Severity::Error, ViolationCode::CorridorWidthBelow, Some(w));
                }
            }
        }
    }
}

fn stair(b: &Building, r: &Rule, s: &mut RuleSummary, out: &mut Vec<Violation>, riser: bool) {
    let mut stairs: Vec<&Stair> = b.stairs.iter().collect();
    stairs.sort_by(|a, c| a.id.cmp(&c.id));
    for st in stairs {
        if !matches(&st.name, &r.filter, "") {
            continue;
        }
        let value = if riser { st.riser_mm } else { st.tread_mm };
        match value {
            None => {
                let code = if riser { ViolationCode::StairRiserUnknown } else { ViolationCode::StairTreadUnknown };
                push(out, r, &st.id, &st.name, Severity::NotCheckable, code, None);
            }
            Some(v) => {
                s.checked += 1;
                if riser && v > r.threshold + EPS {
                    push(out, r, &st.id, &st.name, Severity::Error, ViolationCode::StairRiserAbove, Some(v));
                }
                if !riser && v < r.threshold - EPS {
                    push(out, r, &st.id, &st.name, Severity::Error, ViolationCode::StairTreadBelow, Some(v));
                }
            }
        }
    }
}

fn egress(b: &Building, r: &Rule, s: &mut RuleSummary, out: &mut Vec<Violation>, exit_words: &[String]) {
    let default = exit_words.join(",");
    let mut exits: Vec<&Door> = b.doors.iter().filter(|d| matches(&d.name, &r.filter, &default)).collect();
    exits.sort_by(|a, c| a.id.cmp(&c.id));
    let mut no_exit_levels: Vec<String> = Vec::new();
    for sp in sorted_spaces(b) {
        if sp.area_m2 <= 0.0 {
            continue;
        }
        let on_level: Vec<&&Door> =
            exits.iter().filter(|d| d.level == sp.level || d.level.is_empty() || sp.level.is_empty()).filter(|d| d.at.is_some()).collect();
        if on_level.is_empty() {
            if !no_exit_levels.contains(&sp.level) {
                no_exit_levels.push(sp.level.clone());
                let code = ViolationCode::NoExitOnLevel(sp.level.clone());
                push(out, r, "", "", Severity::NotCheckable, code, None);
            }
            continue;
        }
        s.checked += 1;
        let mut points = sp.points.clone();
        points.push(centroid(&sp.points));
        // The travel distance is taken from the farthest point of the room to the nearest exit: a straight line, which
        // is shorter than the real path, so a pass here is not a promise about the walk.
        let mut worst: f64 = 0.0;
        for p in &points {
            let nearest = on_level.iter().map(|d| dist(*p, d.at.unwrap_or_default())).fold(f64::INFINITY, f64::min);
            if nearest.is_finite() && nearest > worst {
                worst = nearest;
            }
        }
        let metres = worst / 1000.0;
        if metres > r.threshold + EPS {
            push(out, r, &sp.id, &sp.name, Severity::Error, ViolationCode::EgressTooFar, Some(metres));
        }
    }
    s.note =
        Some("a straight line from the farthest point of the room to the nearest exit door, which is shorter than the real path".into());
}

fn clearance(b: &Building, r: &Rule, s: &mut RuleSummary, out: &mut Vec<Violation>) {
    let mut equipment: Vec<&Equipment> = b.equipment.iter().collect();
    equipment.sort_by(|a, c| a.id.cmp(&c.id));
    for e in equipment {
        if !matches(&e.name, &r.filter, "") {
            continue;
        }
        let facing = match e.facing {
            Some(f) if f.x != 0.0 || f.y != 0.0 => f,
            _ => {
                push(out, r, &e.id, &e.name, Severity::NotCheckable, ViolationCode::FacingUnknown, None);
                continue;
            }
        };
        if e.footprint.len() < 3 {
            push(out, r, &e.id, &e.name, Severity::NotCheckable, ViolationCode::FacingUnknown, None);
            continue;
        }
        s.checked += 1;
        if let Some(blocker) = front_blockers(b, e, facing, r.threshold)
            .into_iter()
            .min_by(|a, c| a.distance.partial_cmp(&c.distance).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.id.cmp(&c.id)))
        {
            let code = ViolationCode::ClearanceBlocked { obstacle: blocker.name, obstacle_id: blocker.id };
            push(out, r, &e.id, &e.name, Severity::Error, code, Some(blocker.distance));
        }
    }
}

/// An obstacle standing in the front clearance zone of a piece of equipment.
#[derive(Clone, Debug)]
pub struct Blocker {
    pub id: String,
    pub name: String,
    pub distance: f64,
}

/// Obstacles inside the zone that reaches `clearance_mm` out from the equipment's front face, and within its width.
pub fn front_blockers(b: &Building, e: &Equipment, facing: P2, clearance_mm: f64) -> Vec<Blocker> {
    let len = (facing.x * facing.x + facing.y * facing.y).sqrt();
    if len == 0.0 || e.footprint.len() < 3 {
        return Vec::new();
    }
    let f = P2::new(facing.x / len, facing.y / len);
    // The origin is the middle of the footprint, not its first corner: the frame's direction is all that matters, and a
    // centroid keeps the box the same whichever corner the footprint happens to start at.
    let origin = centroid(&e.footprint);
    let (mut amin, mut amax, mut bmax) = (f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in &e.footprint {
        let (a, bb) = to_local(origin, f, *p);
        amin = amin.min(a);
        amax = amax.max(a);
        bmax = bmax.max(bb);
    }

    let mut found = Vec::new();
    let mut obstacles: Vec<&Obstacle> = b.obstacles.iter().collect();
    obstacles.sort_by(|a, c| a.id.cmp(&c.id));
    for o in obstacles {
        if o.id == e.id {
            continue;
        }
        // Only what stands at the equipment's height can block it; touching is not blocking.
        if !(o.z_max > e.z_min + 1.0 && o.z_min < e.z_max - 1.0) {
            continue;
        }
        let mut nearest: Option<f64> = None;
        if let Some(path) = &o.path {
            let hw = o.half_thickness_mm;
            for p in sample(path, 100.0) {
                let (a, bb) = to_local(origin, f, p);
                if a > amin - hw + EPS && a < amax + hw - EPS && bb + hw > bmax + EPS && bb - hw < bmax + clearance_mm - EPS {
                    let d = (bb - hw - bmax).max(0.0);
                    nearest = Some(nearest.map_or(d, |n: f64| n.min(d)));
                }
            }
        } else if o.footprint.len() >= 3 {
            let (mut oamin, mut oamax, mut obmin, mut obmax) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
            for p in &o.footprint {
                let (a, bb) = to_local(origin, f, *p);
                oamin = oamin.min(a);
                oamax = oamax.max(a);
                obmin = obmin.min(bb);
                obmax = obmax.max(bb);
            }
            if oamax > amin + EPS && oamin < amax - EPS && obmax > bmax + EPS && obmin < bmax + clearance_mm - EPS {
                nearest = Some((obmin - bmax).max(0.0));
            }
        }
        if let Some(distance) = nearest {
            found.push(Blocker { id: o.id.clone(), name: o.name.clone(), distance });
        }
    }
    found
}

/// A point in the equipment's own frame: `a` across its width, `b` out from its face.
fn to_local(origin: P2, facing: P2, p: P2) -> (f64, f64) {
    let dx = p.x - origin.x;
    let dy = p.y - origin.y;
    (dx * facing.y - dy * facing.x, dx * facing.x + dy * facing.y)
}

fn sample(path: &[P2], step: f64) -> Vec<P2> {
    let mut out = Vec::new();
    if path.len() == 1 {
        out.push(path[0]);
    }
    for pair in path.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let len = dist(a, b);
        let n = ((len / step).ceil() as usize).max(1);
        for k in 0..=n {
            let t = k as f64 / n as f64;
            out.push(P2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
        }
    }
    out
}

pub fn dist(a: P2, b: P2) -> f64 {
    ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).sqrt()
}

fn centroid(points: &[P2]) -> P2 {
    if points.is_empty() {
        return P2::default();
    }
    let (mut x, mut y) = (0.0, 0.0);
    for p in points {
        x += p.x;
        y += p.y;
    }
    P2::new(x / points.len() as f64, y / points.len() as f64)
}

fn sorted_spaces(b: &Building) -> Vec<&Space> {
    let mut v: Vec<&Space> = b.spaces.iter().collect();
    v.sort_by(|a, c| a.id.cmp(&c.id));
    v
}

fn sorted_doors(b: &Building) -> Vec<&Door> {
    let mut v: Vec<&Door> = b.doors.iter().collect();
    v.sort_by(|a, c| a.id.cmp(&c.id));
    v
}

/// The rule types no family answers for, so a panel can say so before a check runs.
pub fn types_without_family(families: &[&dyn RuleFamily]) -> Vec<&'static str> {
    rule::ALL_TYPES
        .iter()
        .filter(|t| t.key != rule::types::MANUAL)
        .filter(|t| !families.iter().any(|f| f.type_keys().contains(&t.key)))
        .map(|t| t.key)
        .collect()
}

/// Run every approved rule through the family that owns its type, in qualified-id order.
pub fn run(b: &Building, rules: &[Rule], families: &[&dyn RuleFamily]) -> CheckResult {
    let mut res = CheckResult::default();
    let mut approved: Vec<&Rule> = rules.iter().filter(|r| r.is_approved()).collect();
    approved.sort_by(|a, c| a.qualified_id().cmp(&c.qualified_id()));

    for r in approved {
        let mut summary = RuleSummary { rule_id: r.id.clone(), code_key: r.code_key.clone(), ..RuleSummary::default() };
        let mut violations: Vec<Violation> = Vec::new();

        // The rule's own condition on the building comes before anything else: a rule written for a high-rise must not
        // run on a bungalow, and a rule that leaves the scope is named rather than dropped.
        match crate::scope::evaluate(&r.applies_when, b) {
            crate::scope::Scope::Applies => {}
            crate::scope::Scope::OutOfScope { condition } => {
                summary.note = Some(format!("out of scope: {condition}"));
                res.out_of_scope.push(OutOfScope { rule_id: r.id.clone(), code_key: r.code_key.clone(), condition });
                finish(&mut res, summary, violations);
                continue;
            }
            crate::scope::Scope::Unknown { quantity } => {
                push(&mut violations, r, "", "", Severity::NotCheckable, ViolationCode::ScopeValueUnknown(quantity), None);
                if let Some(v) = violations.last_mut() {
                    v.required = None;
                }
                summary.not_checkable = 1;
                finish(&mut res, summary, violations);
                continue;
            }
            crate::scope::Scope::NotReadable { reason } => {
                push(&mut violations, r, "", "", Severity::NotCheckable, ViolationCode::ConditionNotReadable(reason), None);
                if let Some(v) = violations.last_mut() {
                    v.required = None;
                }
                summary.not_checkable = 1;
                finish(&mut res, summary, violations);
                continue;
            }
        }

        let threshold = match r.effective_threshold() {
            Err(p) => {
                push(&mut violations, r, "", "", Severity::NotCheckable, ViolationCode::UnitUnconvertible(p.english()), None);
                summary.not_checkable += 1;
                finish(&mut res, summary, violations);
                continue;
            }
            Ok(v) => v,
        };
        // From here the rule's threshold is the converted one, so a result reports the number the check used.
        let mut effective = r.clone();
        effective.threshold = threshold;

        if r.type_key == rule::types::MANUAL {
            summary.note = Some("a text rule: it needs a person to review it".into());
            push(&mut violations, &effective, "", "", Severity::Info, ViolationCode::ManualRule, None);
        } else if !threshold.is_finite() || threshold <= 0.0 {
            push(&mut violations, &effective, "", "", Severity::NotCheckable, ViolationCode::ThresholdInvalid, None);
            summary.not_checkable += 1;
        } else {
            match families.iter().find(|f| f.type_keys().contains(&r.type_key.as_str())) {
                None => {
                    let code = ViolationCode::NoFamilyForType(r.type_key.clone());
                    push(&mut violations, &effective, "", "", Severity::NotCheckable, code, None);
                    summary.not_checkable += 1;
                }
                Some(family) => {
                    match family.check(b, &effective, &mut summary, &mut violations) {
                        Err(e) => {
                            push(&mut violations, &effective, "", "", Severity::NotCheckable, ViolationCode::FamilyError(e), None);
                        }
                        Ok(()) => {
                            let found = violations.iter().any(|v| v.severity == Severity::Error || v.severity == Severity::NotCheckable);
                            if summary.checked == 0 && !found {
                                push(&mut violations, &effective, "", "", Severity::NotCheckable, ViolationCode::NoMatchingElements, None);
                            }
                        }
                    }
                    if !r.unit.trim().is_empty() && r.unit.trim().to_lowercase() != r.internal_unit() {
                        let note = format!("the document's threshold {} {} = {} {}", r.threshold, r.unit, threshold, r.internal_unit());
                        summary.note = Some(match summary.note.take() {
                            Some(n) => format!("{n} | {note}"),
                            None => note,
                        });
                    }
                }
            }
        }
        summary.failed = violations.iter().filter(|v| v.severity == Severity::Error).count();
        summary.not_checkable = violations.iter().filter(|v| v.severity == Severity::NotCheckable).count();
        finish(&mut res, summary, violations);
    }
    res
}

fn finish(res: &mut CheckResult, summary: RuleSummary, violations: Vec<Violation>) {
    res.summaries.push(summary);
    res.violations.extend(violations);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule::{types, Rule};

    fn families() -> Vec<&'static dyn RuleFamily> {
        static ARCH: ArchFamily = ArchFamily { exit_words: Vec::new() };
        vec![&ARCH as &dyn RuleFamily]
    }

    fn arch() -> ArchFamily {
        ArchFamily::new(vec!["exit".into(), "مخرج".into()])
    }

    fn approved(mut r: Rule) -> Rule {
        r.approve();
        r
    }

    fn rule(id: &str, ty: &str, threshold: f64) -> Rule {
        Rule { id: id.into(), type_key: ty.into(), threshold, unit: "".into(), ..Rule::default() }
    }

    fn building() -> Building {
        Building {
            spaces: vec![
                Space {
                    id: "r1".into(),
                    name: "Living".into(),
                    level: "Level 1".into(),
                    area_m2: 18.0,
                    height_mm: Some(2700.0),
                    width_mm: None,
                    points: vec![P2::new(0.0, 0.0), P2::new(4000.0, 0.0), P2::new(4000.0, 4500.0), P2::new(0.0, 4500.0)],
                },
                Space {
                    id: "r2".into(),
                    name: "Store".into(),
                    level: "Level 1".into(),
                    area_m2: 2.0,
                    height_mm: None,
                    width_mm: None,
                    points: vec![],
                },
            ],
            doors: vec![
                Door {
                    id: "d1".into(),
                    name: "Door 900".into(),
                    level: "Level 1".into(),
                    width_mm: Some(900.0),
                    at: Some(P2::new(4000.0, 2000.0)),
                },
                Door {
                    id: "d2".into(),
                    name: "Exit 1200".into(),
                    level: "Level 1".into(),
                    width_mm: Some(1200.0),
                    at: Some(P2::new(0.0, 0.0)),
                },
                Door { id: "d3".into(), name: "Door 700".into(), level: "Level 1".into(), width_mm: None, at: None },
            ],
            stairs: vec![Stair { id: "s1".into(), name: "Stair A".into(), riser_mm: Some(180.0), tread_mm: Some(280.0) }],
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
                footprint: vec![P2::new(0.0, 700.0), P2::new(600.0, 700.0), P2::new(600.0, 800.0), P2::new(0.0, 800.0)],
                path: None,
                half_thickness_mm: 0.0,
                z_min: 0.0,
                z_max: 3000.0,
            }],
            skipped_rooms: 0,
            // Read from the model in the app, never recomputed here. The test building carries both, so a rule that
            // depends on them runs; a snapshot that leaves them out makes such a rule not checkable.
            height_m: Some(30.0),
            storeys: Some(8),
        }
    }

    #[test]
    fn a_room_below_the_rule_fails_and_one_above_passes() {
        let b = building();
        let res = run(&b, &[approved(rule("1", types::MIN_ROOM_AREA, 10.0))], &families());
        assert_eq!(res.error_count(), 1, "{:?}", res.violations);
        assert_eq!(res.violations[0].element_id, "r2");
        assert_eq!(res.violations[0].actual, Some(2.0));
        assert!(!res.is_clean());
    }

    #[test]
    fn missing_data_is_not_checkable_and_never_a_pass() {
        let b = building();
        let res = run(&b, &[approved(rule("1", types::MIN_CEILING_HEIGHT, 2400.0))], &families());
        assert_eq!(res.not_checkable_count(), 1, "{:?}", res.violations);
        assert!(matches!(res.violations[0].code, ViolationCode::RoomHeightUnknown));
        assert!(!res.is_clean(), "one room checked and one unknown is not clean");

        let res = run(&b, &[approved(rule("2", types::MIN_DOOR_WIDTH, 850.0))], &families());
        // d3 has no width: not checkable. d1 is 900 and passes, d2 is 1200 and passes.
        assert_eq!(res.not_checkable_count(), 1);
        assert_eq!(res.error_count(), 0);
        assert!(!res.is_clean());
    }

    #[test]
    fn a_rule_that_matches_nothing_says_so() {
        let b = building();
        let mut r = rule("1", types::MIN_DOOR_WIDTH, 850.0);
        r.filter = "no such door".into();
        let res = run(&b, &[approved(r)], &families());
        assert!(matches!(res.violations[0].code, ViolationCode::NoMatchingElements));
        assert_eq!(res.violations[0].severity, Severity::NotCheckable);
        assert!(!res.is_clean());
    }

    #[test]
    fn an_unknown_type_or_an_unreadable_threshold_is_not_checkable() {
        let b = building();
        let res = run(&b, &[approved(rule("1", "NotARuleType", 10.0))], &families());
        assert!(matches!(res.violations[0].code, ViolationCode::NoFamilyForType(_)));

        let mut bad = rule("2", types::MIN_ROOM_AREA, 10.0);
        bad.unit = "ft2".into();
        let res = run(&b, &[approved(bad)], &families());
        assert!(matches!(res.violations[0].code, ViolationCode::UnitUnconvertible(_)));

        let res = run(&b, &[approved(rule("3", types::MIN_ROOM_AREA, 0.0))], &families());
        assert!(matches!(res.violations[0].code, ViolationCode::ThresholdInvalid));
    }

    #[test]
    fn a_pending_rule_is_not_run() {
        let b = building();
        let mut r = rule("1", types::MIN_ROOM_AREA, 100.0);
        r.status = crate::rule::Status::Pending;
        let res = run(&b, &[r], &families());
        assert!(res.violations.is_empty());
        assert!(res.summaries.is_empty());
    }

    #[test]
    fn the_same_building_and_rules_give_the_same_result_every_time() {
        let b = building();
        let rules = vec![
            approved(rule("2", types::MIN_DOOR_WIDTH, 850.0)),
            approved(rule("1", types::MIN_ROOM_AREA, 10.0)),
            approved(rule("3", types::MAX_STAIR_RISER, 175.0)),
        ];
        let first = run(&b, &rules, &families());
        for _ in 0..5 {
            assert_eq!(run(&b, &rules, &families()), first);
        }
        // And the order is the qualified id's, not the order they were handed in.
        let ids: Vec<&str> = first.summaries.iter().map(|s| s.rule_id.as_str()).collect();
        assert_eq!(ids, vec!["1", "2", "3"]);
        assert_eq!(first.error_count(), 2, "the small room and the 180 riser: {:?}", first.violations);
    }

    #[test]
    fn the_stair_riser_is_a_maximum_and_the_tread_a_minimum() {
        let b = building();
        let res = run(&b, &[approved(rule("1", types::MAX_STAIR_RISER, 175.0))], &families());
        assert_eq!(res.error_count(), 1, "180 > 175");
        let res = run(&b, &[approved(rule("1", types::MAX_STAIR_RISER, 180.0))], &families());
        assert_eq!(res.error_count(), 0, "exactly at the limit is inside it");
        let res = run(&b, &[approved(rule("1", types::MIN_STAIR_TREAD, 300.0))], &families());
        assert_eq!(res.error_count(), 1, "280 < 300");
    }

    #[test]
    fn egress_measures_from_the_farthest_point_to_the_nearest_exit() {
        let b = building();
        // The exit is at (0,0); the farthest corner of r1 is (4000,4500) = 6021 mm = 6.02 m.
        let res = run(&b, &[approved(rule("1", types::MAX_EGRESS_TRAVEL, 5.0))], &[&arch() as &dyn RuleFamily]);
        let far: Vec<&Violation> = res.violations.iter().filter(|v| matches!(v.code, ViolationCode::EgressTooFar)).collect();
        assert_eq!(far.len(), 1, "{:?}", res.violations);
        assert!((far[0].actual.unwrap_or_default() - 6.021).abs() < 0.01, "got {:?}", far[0].actual);

        let res = run(&b, &[approved(rule("1", types::MAX_EGRESS_TRAVEL, 7.0))], &[&arch() as &dyn RuleFamily]);
        assert_eq!(res.error_count(), 0);
        assert!(res.is_clean());
    }

    #[test]
    fn a_level_with_no_exit_is_not_checkable() {
        let mut b = building();
        b.doors.clear();
        let res = run(&b, &[approved(rule("1", types::MAX_EGRESS_TRAVEL, 5.0))], &[&arch() as &dyn RuleFamily]);
        assert!(matches!(res.violations[0].code, ViolationCode::NoExitOnLevel(_)));
        assert_eq!(res.violations[0].severity, Severity::NotCheckable);
    }

    #[test]
    fn clearance_finds_the_wall_in_front_and_ignores_what_touches() {
        let b = building();
        // The equipment faces +y with its front at y=200; the wall starts at y=700, so 500 mm of clearance.
        let res = run(&b, &[approved(rule("1", types::MIN_CLEARANCE, 800.0))], &families());
        assert_eq!(res.error_count(), 1, "{:?}", res.violations);
        assert!((res.violations[0].actual.unwrap_or_default() - 500.0).abs() < 1.0);
        let res = run(&b, &[approved(rule("1", types::MIN_CLEARANCE, 500.0))], &families());
        assert_eq!(res.error_count(), 0, "exactly at the limit is inside it");
    }

    #[test]
    fn equipment_with_no_facing_cannot_be_checked() {
        let mut b = building();
        b.equipment[0].facing = None;
        let res = run(&b, &[approved(rule("1", types::MIN_CLEARANCE, 800.0))], &families());
        assert!(matches!(res.violations[0].code, ViolationCode::FacingUnknown));
        assert!(!res.is_clean());
    }

    #[test]
    fn a_manual_rule_is_info_and_does_not_make_the_check_unclean() {
        let b = building();
        let res = run(&b, &[approved(rule("1", types::MANUAL, 0.0))], &families());
        assert_eq!(res.violations[0].severity, Severity::Info);
        assert!(res.is_clean(), "a text rule asks for a person, it is not a failure");
    }

    #[test]
    fn a_threshold_in_another_unit_is_reported_in_the_type_unit() {
        let b = building();
        let mut r = rule("1", types::MIN_DOOR_WIDTH, 0.85);
        r.unit = "m".into();
        let res = run(&b, &[approved(r)], &families());
        assert_eq!(res.error_count(), 0, "0.85 m is 850 mm and every door with a width is at least that");
        assert_eq!(res.summaries[0].checked, 2);
        assert!(res.summaries[0].note.as_deref().unwrap_or_default().contains("850"));
    }

    #[test]
    fn a_family_that_reports_a_problem_is_not_checkable() {
        struct Broken;
        impl RuleFamily for Broken {
            fn type_keys(&self) -> &'static [&'static str] {
                &[types::MIN_ROOM_AREA]
            }
            fn check(&self, _b: &Building, _r: &Rule, _s: &mut RuleSummary, _o: &mut Vec<Violation>) -> Result<(), String> {
                Err("the reader did not give room areas".into())
            }
        }
        let b = building();
        let res = run(&b, &[approved(rule("1", types::MIN_ROOM_AREA, 10.0))], &[&Broken]);
        assert!(matches!(res.violations[0].code, ViolationCode::FamilyError(_)));
        assert_eq!(res.violations[0].severity, Severity::NotCheckable);
    }

    #[test]
    fn the_filter_matches_any_word_of_the_name() {
        assert!(matches("Door 900", "", ""));
        assert!(matches("Corridor A", "corridor,ممر", ""));
        assert!(matches("ممر رئيسي", "corridor،ممر", ""));
        assert!(!matches("Door 900", "window", ""));
        assert!(matches("Exit 1200", "", "exit"), "an empty filter falls back to the default words");
        assert!(!matches("Door 900", "", "exit"));
    }

    #[test]
    fn a_type_no_family_answers_for_is_named_before_a_check_runs() {
        let missing = types_without_family(&families());
        assert!(missing.is_empty(), "the architectural family answers for every measured type: {missing:?}");
        assert!(types_without_family(&[]).contains(&types::MIN_ROOM_AREA));
    }

    #[test]
    fn a_breakdown_has_one_line_per_rule_and_only_a_rule_that_ran_clean_is_a_pass() {
        let mut r = CheckResult::default();
        r.summaries.push(RuleSummary { rule_id: "1".into(), code_key: "A".into(), checked: 3, ..Default::default() });
        r.summaries.push(RuleSummary { rule_id: "2".into(), code_key: "A".into(), checked: 2, failed: 1, ..Default::default() });
        r.summaries.push(RuleSummary {
            rule_id: "HI".into(),
            code_key: "A".into(),
            note: Some("out of scope".into()),
            ..Default::default()
        });
        r.violations.push(Violation {
            element_id: "d1".into(),
            element_name: "D1".into(),
            rule_id: "2".into(),
            code_key: "A".into(),
            severity: Severity::Error,
            code: ViolationCode::DoorWidthBelow,
            actual: Some(700.0),
            required: Some(850.0),
        });
        r.out_of_scope.push(OutOfScope { rule_id: "HI".into(), code_key: "A".into(), condition: "height_m > 22.86".into() });

        let lines = r.per_rule();
        assert_eq!(lines.len(), 3, "one line per rule the check ran");
        assert!(lines.iter().find(|l| l.rule_id == "1").expect("rule 1").is_pass());
        let two = lines.iter().find(|l| l.rule_id == "2").expect("rule 2");
        assert!(!two.is_pass(), "a rule with a failure is not a pass");
        assert_eq!(two.failed, 1);
        let hi = lines.iter().find(|l| l.rule_id == "HI").expect("the out-of-scope rule is in the breakdown");
        assert!(!hi.is_pass(), "a rule that did not run is not a pass");
        assert_eq!(hi.out_of_scope, "height_m > 22.86");
    }
}
