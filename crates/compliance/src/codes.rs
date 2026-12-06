//! Standards as data: a code set, the project's profile of which sets apply, and the conflicts between them.
//!
//! A code set is the rules of one document edition together with the metadata that says which document it was.
//! Nothing here ships with values: a set comes from the document the user supplied, and both the set and its rules
//! are approved by a person, never by a file. The project profile says which approved sets this project is checked
//! against, and is approved the same way. Where two approved sets constrain the same thing the difference is
//! reported and nothing is resolved: no set wins, no threshold is averaged or overridden, and every rule still runs.
//!
//! One function decides which rules run ([`RunScope::select`]), and the check, a re-check and a fix preview all go
//! through it, so none of them can see a different set of rules.

use crate::engine::{self, Building, CheckResult, RuleFamily};
use crate::rule::{self, Rule};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Where a code set stands. A set is never approved by a file: see [`RuleSet::load`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SetStatus {
    #[default]
    Draft,
    Approved,
}

/// One building code, one edition, with the rules read from it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RuleSet {
    /// e.g. "ECP 203".
    #[serde(default)]
    pub code: String,
    /// e.g. "2025", or "EN 1992-1-1:2004 + NA Egypt".
    #[serde(default)]
    pub edition: String,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub title: String,
    /// The language the document is written in. Free text, for a report to quote; it decides nothing.
    #[serde(default)]
    pub language: String,
    /// "metric", "imperial" or "mixed", as the document is written. Decides nothing: every threshold carries its unit.
    #[serde(rename = "unitSystem", default)]
    pub unit_system: String,
    /// SHA-256 of the source document, computed from its bytes and never typed. Part of the approval.
    #[serde(rename = "sourceHash", default)]
    pub source_hash: String,
    #[serde(rename = "extractedOn", default)]
    pub extracted_on: String,
    #[serde(rename = "approvedBy", default)]
    pub approved_by: String,
    #[serde(default)]
    pub status: SetStatus,
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// The hash this approval was given for. Never read from a file, and never written to one: setting it by hand is
    /// the same as approving, which only a person's action does.
    #[serde(skip)]
    pub approval_hash: Option<String>,
}

/// "Code · Edition", with the separator removed from both parts so two different pairs never give the same key.
fn clean(s: &str) -> String {
    s.replace('\u{00b7}', " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

impl RuleSet {
    pub fn key(&self) -> String {
        let c = clean(&self.code);
        let e = clean(&self.edition);
        if e.is_empty() {
            c
        } else {
            format!("{c} \u{00b7} {e}")
        }
    }

    /// A hash of the metadata that decides what this set is, and of every rule's content. Two sets whose rules
    /// differ by anything that decides a check hash differently, so an approval cannot survive an edit.
    pub fn content_hash(&self) -> String {
        self.content_hash_for(&self.rules)
    }

    /// The same hash for a set whose rules live elsewhere (a review grid keeps rules apart from the set's metadata).
    pub fn content_hash_for(&self, rules: &[Rule]) -> String {
        let mut sorted: Vec<&Rule> = rules.iter().collect();
        sorted.sort_by(|a, b| a.id.cmp(&b.id).then_with(|| a.content_hash().cmp(&b.content_hash())));
        let mut joined = [self.key(), self.country.clone(), self.unit_system.clone(), self.source_hash.clone()].join("\u{1e}");
        for r in sorted {
            joined.push('\u{1e}');
            joined.push_str(&r.content_hash());
        }
        hex(Sha256::digest(joined.as_bytes()))
    }

    /// Approve the set as it is now. Only a person's action calls this; a file that says "approved" is draft.
    pub fn approve(&mut self, by: &str) {
        let h = self.content_hash();
        self.status = SetStatus::Approved;
        self.approved_by = by.to_string();
        self.approval_hash = Some(h);
    }

    pub fn approve_for(&mut self, by: &str, rules: &[Rule]) {
        let h = self.content_hash_for(rules);
        self.status = SetStatus::Approved;
        self.approved_by = by.to_string();
        self.approval_hash = Some(h);
    }

    pub fn revoke(&mut self) {
        self.status = SetStatus::Draft;
        self.approved_by.clear();
        self.approval_hash = None;
    }

    pub fn is_approved(&self) -> bool {
        self.is_approved_for(&self.rules)
    }

    pub fn is_approved_for(&self, rules: &[Rule]) -> bool {
        self.status == SetStatus::Approved && self.approval_hash.as_deref() == Some(self.content_hash_for(rules).as_str())
    }

    /// Put this set's key on every rule, so a rule knows which code it belongs to. This changes each rule's content,
    /// so it drops any rule approval: stamp before approving, which is what [`RuleSet::load`] does.
    pub fn stamp(&mut self) {
        let k = self.key();
        if k.is_empty() {
            return;
        }
        for r in &mut self.rules {
            r.code_key = k.clone();
        }
    }

    /// The set without its rules, for a list of code sets that must not carry thousands of rules each.
    pub fn meta(&self) -> RuleSet {
        let mut c = self.clone();
        c.rules.clear();
        c
    }

    /// The source document's SHA-256, from the document itself.
    pub fn set_source_bytes(&mut self, bytes: &[u8]) {
        self.source_hash = hex(Sha256::digest(bytes));
    }

    pub fn save(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// A rule set file, or an old plain rule array (then the set has no code and its rules get no code key). Every
    /// rule comes back pending and the set comes back draft, whatever the file says. Null entries are counted.
    pub fn load(json: &str) -> Result<(RuleSet, usize), String> {
        let text = json.trim_start_matches('\u{feff}').trim_start();
        if text.is_empty() {
            return Err("the file is empty".to_string());
        }
        if text.starts_with('[') {
            let (rules, skipped) = rule::load(text)?;
            return Ok((RuleSet { rules, ..RuleSet::default() }, skipped));
        }
        let raw: RawSet = serde_json::from_str(text).map_err(|e| format!("the file is not a rule set: {e}"))?;
        let mut skipped = 0;
        let mut rules = Vec::new();
        for entry in raw.rules {
            match entry {
                Some(mut r) => {
                    r.sanitize();
                    rules.push(r);
                }
                None => skipped += 1,
            }
        }
        let mut set = RuleSet {
            code: raw.code,
            edition: raw.edition,
            country: raw.country,
            title: raw.title,
            language: raw.language,
            unit_system: raw.unit_system,
            source_hash: raw.source_hash,
            extracted_on: raw.extracted_on,
            approved_by: String::new(),
            status: SetStatus::Draft,
            rules,
            approval_hash: None,
        };
        if !set.key().is_empty() {
            set.stamp();
        }
        Ok((set, skipped))
    }
}

#[derive(Deserialize)]
struct RawSet {
    #[serde(default)]
    code: String,
    #[serde(default)]
    edition: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    language: String,
    #[serde(rename = "unitSystem", default)]
    unit_system: String,
    #[serde(rename = "sourceHash", default)]
    source_hash: String,
    #[serde(rename = "extractedOn", default)]
    extracted_on: String,
    #[serde(default)]
    rules: Vec<Option<Rule>>,
}

/// One code set in a project's profile. `precedence` decides the order results are shown in, never whether a rule
/// passes: lower is shown first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfileEntry {
    /// A rule set key.
    #[serde(default)]
    pub key: String,
    /// A free label a report may show, e.g. "structural".
    #[serde(default)]
    pub discipline: String,
    #[serde(default)]
    pub precedence: i32,
}

/// Which code sets apply to this project. Reviewed and approved like a rule, and saved next to the model.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectProfile {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub entries: Vec<ProfileEntry>,
    /// As saved. It only counts with a matching hash from this session: see [`ProjectProfile::is_approved`].
    #[serde(default)]
    pub approved: bool,
    #[serde(rename = "approvedBy", default)]
    pub approved_by: String,
    #[serde(skip)]
    pub approval_hash: Option<String>,
}

/// What makes a profile unsafe to run. Empty list: it can run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileProblem {
    NoEntries,
    Duplicate { key: String },
    NotLoaded { key: String },
    NotApproved { key: String },
}

impl ProfileProblem {
    pub fn english(&self) -> String {
        match self {
            ProfileProblem::NoEntries => "the profile names no code set".to_string(),
            ProfileProblem::Duplicate { key } => format!("the set {key} is listed twice"),
            ProfileProblem::NotLoaded { key } => format!("the set {key} is not loaded"),
            ProfileProblem::NotApproved { key } => format!("the set {key} is not approved yet"),
        }
    }
}

impl ProjectProfile {
    pub fn content_hash(&self) -> String {
        let mut sorted: Vec<&ProfileEntry> = self.entries.iter().collect();
        sorted.sort_by_key(|a| a.key.to_lowercase());
        let mut s = self.name.clone();
        for e in sorted {
            s.push('\u{1e}');
            s.push_str(&e.key);
            s.push('\u{1f}');
            s.push_str(&e.discipline);
            s.push('\u{1f}');
            s.push_str(&e.precedence.to_string());
        }
        hex(Sha256::digest(s.as_bytes()))
    }

    /// Only a person's approve action calls this. A profile file can say "approved": true, and it is ignored.
    pub fn approve(&mut self, by: &str) {
        let h = self.content_hash();
        self.approved = true;
        self.approved_by = by.to_string();
        self.approval_hash = Some(h);
    }

    pub fn revoke(&mut self) {
        self.approved = false;
        self.approved_by.clear();
        self.approval_hash = None;
    }

    pub fn is_approved(&self) -> bool {
        self.approved && self.approval_hash.as_deref() == Some(self.content_hash().as_str())
    }

    /// Problems that make the profile unsafe to run. A set counts as approved only while its own approval holds.
    pub fn validate(&self, available: &[&RuleSet]) -> Vec<ProfileProblem> {
        self.validate_using(available, |s| s.is_approved())
    }

    /// The same, for a caller that keeps rules outside the set object and decides approval itself.
    pub fn validate_using(&self, available: &[&RuleSet], is_approved: impl Fn(&RuleSet) -> bool) -> Vec<ProfileProblem> {
        let mut problems = Vec::new();
        if self.entries.is_empty() {
            problems.push(ProfileProblem::NoEntries);
        }
        let mut seen: Vec<String> = Vec::new();
        for e in &self.entries {
            let k = e.key.to_lowercase();
            if seen.contains(&k) {
                if !problems.contains(&ProfileProblem::Duplicate { key: e.key.clone() }) {
                    problems.push(ProfileProblem::Duplicate { key: e.key.clone() });
                }
            } else {
                seen.push(k);
            }
        }
        for e in &self.entries {
            match available.iter().find(|s| s.key().eq_ignore_ascii_case(&e.key)) {
                None => problems.push(ProfileProblem::NotLoaded { key: e.key.clone() }),
                Some(s) if !is_approved(s) => problems.push(ProfileProblem::NotApproved { key: e.key.clone() }),
                Some(_) => {}
            }
        }
        problems
    }

    /// The set's place in the order results are shown in. A set the profile does not list comes last.
    pub fn precedence_of(&self, key: &str) -> i32 {
        self.entries.iter().find(|e| e.key.eq_ignore_ascii_case(key)).map(|e| e.precedence).unwrap_or(i32::MAX)
    }

    pub fn covers(&self, key: &str) -> bool {
        self.entries.iter().any(|e| e.key.eq_ignore_ascii_case(key))
    }

    pub fn save(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// A profile file. It comes back unapproved whatever it says, and null entries are counted.
    pub fn load(json: &str) -> Result<(ProjectProfile, usize), String> {
        let text = json.trim_start_matches('\u{feff}').trim_start();
        if text.is_empty() {
            return Err("the file is empty".to_string());
        }
        let raw: RawProfile = serde_json::from_str(text).map_err(|e| format!("the file is not a project profile: {e}"))?;
        let mut skipped = 0;
        let mut entries = Vec::new();
        for entry in raw.entries {
            match entry {
                Some(e) => entries.push(e),
                None => skipped += 1,
            }
        }
        let p = ProjectProfile { name: raw.name, entries, approved: false, approved_by: String::new(), approval_hash: None };
        Ok((p, skipped))
    }
}

#[derive(Deserialize)]
struct RawProfile {
    #[serde(default)]
    name: String,
    #[serde(default)]
    entries: Vec<Option<ProfileEntry>>,
}

/// The rules that run for a project, and what the profile left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunScope {
    pub rules: Vec<Rule>,
    /// Approved rules of a set the profile does not cover. Counted so the answer can say it.
    pub excluded_by_profile: usize,
    /// Rules with no code set: an old file or a manual entry. They always run, and are listed so the user sees it.
    pub uncoded_always_run: Vec<String>,
}

impl RunScope {
    /// The one place that decides which rules run. Pending rules never run; with an approved profile only the sets
    /// it covers run, and a rule with no code set always runs.
    pub fn select(rules: &[Rule], profile: Option<&ProjectProfile>) -> RunScope {
        let mut scope = RunScope::default();
        for r in rules.iter().filter(|r| r.is_approved()) {
            if r.code_key.is_empty() {
                scope.rules.push(r.clone());
                scope.uncoded_always_run.push(r.id.clone());
            } else if profile.is_none_or(|p| p.covers(&r.code_key)) {
                scope.rules.push(r.clone());
            } else {
                scope.excluded_by_profile += 1;
            }
        }
        scope
    }

    pub fn english(&self, profile: Option<&ProjectProfile>) -> String {
        let mut s = match profile {
            None => format!("no project profile: every approved rule ran ({})", self.rules.len()),
            Some(p) => format!(
                "project profile: {} | rules that ran: {} | left out by the profile: {}",
                p.name,
                self.rules.len(),
                self.excluded_by_profile
            ),
        };
        if !self.uncoded_always_run.is_empty() {
            s.push_str(&format!(" | rules with no code set (always run): {}", self.uncoded_always_run.join(",")));
        }
        s
    }
}

/// A check and the scope it ran in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScopedCheck {
    pub result: CheckResult,
    pub scope: RunScope,
}

/// Check a model against the approved rules the profile covers. Violations are ordered by the profile's precedence,
/// and within one set by the engine's own order.
pub fn check(b: &Building, rules: &[Rule], families: &[&dyn RuleFamily], profile: Option<&ProjectProfile>) -> ScopedCheck {
    let scope = RunScope::select(rules, profile);
    let mut result = engine::run(b, &scope.rules, families);
    if let Some(p) = profile {
        // A stable sort: equal precedence keeps the engine's order.
        result.violations.sort_by_key(|v| p.precedence_of(&v.code_key));
    }
    ScopedCheck { result, scope }
}

/// One side of a conflict, as a result can quote it.
#[derive(Clone, Debug, PartialEq)]
pub struct ConflictSide {
    pub code_key: String,
    pub rule_id: String,
    /// Empty: every element.
    pub filter: String,
    pub clause_ref: String,
    /// The threshold in the rule type's own unit, or `None` when it cannot be read in that unit.
    pub threshold: Option<f64>,
    pub unit: String,
}

/// Two approved rules from different code sets that constrain the same thing. Reported, never resolved.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub type_key: String,
    /// The filters as they read, joined with " / " when they differ.
    pub filter: String,
    pub first: ConflictSide,
    pub second: ConflictSide,
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn words(f: &str) -> Vec<String> {
    f.split([',', ';', '\u{060c}', '\u{061b}']).map(norm).filter(|w| !w.is_empty()).collect()
}

/// Two filters can select the same element: either is empty (which means everything), or they share a word either way.
pub fn filters_overlap(a: &str, b: &str) -> bool {
    let (wa, wb) = (words(a), words(b));
    if wa.is_empty() || wb.is_empty() {
        return true;
    }
    wa.iter().any(|x| wb.iter().any(|y| x.contains(y.as_str()) || y.contains(x.as_str())))
}

fn side(r: &Rule) -> ConflictSide {
    ConflictSide {
        code_key: r.code_key.clone(),
        rule_id: r.id.clone(),
        filter: r.filter.trim().to_string(),
        clause_ref: r.clause_ref.clone(),
        threshold: r.effective_threshold().ok(),
        unit: r.internal_unit().to_string(),
    }
}

/// Pairs of approved rules of the same type, from different code sets, whose filters can select the same element.
/// Each is reported with both thresholds in the type's own unit. Nothing here decides which one applies: the check
/// runs both.
pub fn find_conflicts(rules: &[Rule]) -> Vec<Conflict> {
    let mut approved: Vec<&Rule> =
        rules.iter().filter(|r| r.is_approved() && r.type_key != rule::types::MANUAL && !r.code_key.is_empty()).collect();
    approved.sort_by(|a, b| {
        a.type_key.cmp(&b.type_key).then_with(|| a.code_key.to_lowercase().cmp(&b.code_key.to_lowercase())).then_with(|| a.id.cmp(&b.id))
    });
    let mut out = Vec::new();
    for i in 0..approved.len() {
        for j in i + 1..approved.len() {
            let (x, y) = (approved[i], approved[j]);
            if x.type_key != y.type_key || x.code_key.eq_ignore_ascii_case(&y.code_key) || !filters_overlap(&x.filter, &y.filter) {
                continue;
            }
            let (fx, fy) = (norm(&x.filter), norm(&y.filter));
            let filter = if fx == fy { fx } else { format!("{fx} / {fy}") };
            out.push(Conflict { type_key: x.type_key.clone(), filter, first: side(x), second: side(y) });
        }
    }
    out
}

/// How one clause of one edition differs from the other edition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditionDiffKind {
    OnlyInA,
    OnlyInB,
    Changed,
    /// One side's threshold is in a unit this crate does not convert, so the two are not compared.
    UnitNotConvertible,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditionDiff {
    pub clause_ref: String,
    pub type_key: String,
    pub kind: EditionDiffKind,
    /// The first edition's threshold, in the type's own unit.
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub unit: String,
}

impl EditionDiff {
    pub fn english(&self) -> String {
        match self.kind {
            EditionDiffKind::OnlyInA => format!("{} {}: only in the first edition", self.clause_ref, self.type_key),
            EditionDiffKind::OnlyInB => format!("{} {}: only in the second edition", self.clause_ref, self.type_key),
            EditionDiffKind::Changed => {
                let f = self.from.map(|v| format!("{v:.3}")).unwrap_or_default();
                let t = self.to.map(|v| format!("{v:.3}")).unwrap_or_default();
                format!("{} {}: {f} to {t} {}", self.clause_ref, self.type_key, self.unit)
            }
            EditionDiffKind::UnitNotConvertible => {
                format!("{} {}: a unit this program does not convert, so not compared", self.clause_ref, self.type_key)
            }
        }
    }
}

fn clause_key(r: &Rule) -> String {
    format!("{}|{}|{}", norm(&r.clause_ref).replace(' ', ""), r.type_key, norm(&r.filter))
}

/// An advisory comparison of two editions of the same code, matched by clause number, type and filter. Clause
/// numbers can change between editions, so a clause in only one of them may be a renumbering: a person confirms.
pub fn compare_editions(a: &RuleSet, b: &RuleSet) -> Vec<EditionDiff> {
    let mut ma: Vec<(String, &Rule)> = Vec::new();
    for r in a.rules.iter().filter(|r| !r.clause_ref.trim().is_empty()) {
        let k = clause_key(r);
        if !ma.iter().any(|(x, _)| *x == k) {
            ma.push((k, r));
        }
    }
    let mut mb: Vec<(String, &Rule)> = Vec::new();
    for r in b.rules.iter().filter(|r| !r.clause_ref.trim().is_empty()) {
        let k = clause_key(r);
        if !mb.iter().any(|(x, _)| *x == k) {
            mb.push((k, r));
        }
    }
    let mut keys: Vec<String> = ma.iter().map(|(k, _)| k.clone()).chain(mb.iter().map(|(k, _)| k.clone())).collect();
    keys.sort();
    keys.dedup();

    let mut out = Vec::new();
    for k in keys {
        let ra = ma.iter().find(|(x, _)| *x == k).map(|(_, r)| *r);
        let rb = mb.iter().find(|(x, _)| *x == k).map(|(_, r)| *r);
        let mut diff = match (ra, rb) {
            (Some(x), None) => EditionDiff {
                clause_ref: x.clause_ref.clone(),
                type_key: x.type_key.clone(),
                kind: EditionDiffKind::OnlyInA,
                from: None,
                to: None,
                unit: x.internal_unit().to_string(),
            },
            (None, Some(y)) => EditionDiff {
                clause_ref: y.clause_ref.clone(),
                type_key: y.type_key.clone(),
                kind: EditionDiffKind::OnlyInB,
                from: None,
                to: None,
                unit: y.internal_unit().to_string(),
            },
            (Some(x), Some(y)) => {
                let (ta, tb) = (x.effective_threshold().ok(), y.effective_threshold().ok());
                let kind = match (ta, tb) {
                    (Some(p), Some(q)) if (p - q).abs() > 1e-6 => EditionDiffKind::Changed,
                    (Some(_), Some(_)) => continue,
                    _ => EditionDiffKind::UnitNotConvertible,
                };
                EditionDiff {
                    clause_ref: x.clause_ref.clone(),
                    type_key: x.type_key.clone(),
                    kind,
                    from: ta,
                    to: tb,
                    unit: x.internal_unit().to_string(),
                }
            }
            (None, None) => continue,
        };
        if diff.kind != EditionDiffKind::Changed {
            diff.from = None;
            diff.to = None;
        }
        out.push(diff);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{ArchFamily, Door, Severity};

    fn door_rule(id: &str, code: &str, threshold: f64, filter: &str) -> Rule {
        Rule {
            id: id.into(),
            clause_ref: id.into(),
            clause: "Door leaves in a means of escape shall be at least the stated width.".into(),
            statement: format!("every door at least {threshold} mm"),
            type_key: rule::types::MIN_DOOR_WIDTH.into(),
            threshold,
            filter: filter.into(),
            unit: "mm".into(),
            code_key: code.into(),
            ..Rule::default()
        }
    }

    fn building_with_door(width_mm: f64) -> Building {
        Building {
            doors: vec![Door { id: "d1".into(), name: "Exit D1".into(), level: "Level 1".into(), width_mm: Some(width_mm), at: None }],
            ..Building::default()
        }
    }

    fn families() -> Vec<ArchFamily> {
        vec![ArchFamily::new(vec!["exit".into()])]
    }

    fn approved_set(code: &str, edition: &str) -> RuleSet {
        let mut set = RuleSet {
            code: code.into(),
            edition: edition.into(),
            country: "EG".into(),
            unit_system: "metric".into(),
            rules: vec![door_rule("3.2.1", "", 850.0, "")],
            ..RuleSet::default()
        };
        set.stamp();
        for r in &mut set.rules {
            r.approve();
        }
        set.approve("Hassan");
        set
    }

    #[test]
    fn a_set_key_names_the_code_and_the_edition() {
        let set = RuleSet { code: "ECP 203".into(), edition: "2025".into(), ..RuleSet::default() };
        assert_eq!(set.key(), "ECP 203 \u{00b7} 2025");
        let no_edition = RuleSet { code: "ECP 203".into(), ..RuleSet::default() };
        assert_eq!(no_edition.key(), "ECP 203");
        // A separator written inside a part must not invent a second pair.
        let inside = RuleSet { code: "ECP 203 \u{00b7} 2025".into(), ..RuleSet::default() };
        let pair = RuleSet { code: "ECP 203".into(), edition: "2025".into(), ..RuleSet::default() };
        assert_ne!(inside.key(), pair.key());
        assert_eq!(inside.key(), "ECP 203 2025");
    }

    #[test]
    fn a_set_file_never_approves_itself_or_its_rules() {
        let set = approved_set("ECP 203", "2025");
        assert!(set.is_approved());
        let json = set.save();
        let (loaded, skipped) = RuleSet::load(&json).expect("a set reads back");
        assert!(loaded.approval_hash.is_none(), "the set's approval hash is never read from a file");
        assert_eq!(skipped, 0);
        assert_eq!(loaded.status, SetStatus::Draft);
        assert!(loaded.approved_by.is_empty());
        assert!(!loaded.is_approved(), "a file that says approved is draft");
        assert!(loaded.rules.iter().all(|r| !r.is_approved()), "and its rules are pending");
        assert_eq!(loaded.rules[0].code_key, "ECP 203 \u{00b7} 2025", "loading stamps the set's key on its rules");
    }

    #[test]
    fn editing_a_rule_drops_the_set_approval() {
        let mut set = approved_set("ECP 203", "2025");
        set.rules[0].threshold = 800.0;
        assert!(!set.is_approved(), "a set is approved for its rules, so a changed rule is not approved");
    }

    #[test]
    fn the_metadata_that_names_the_document_is_part_of_the_approval_and_a_title_is_not() {
        let mut set = approved_set("ECP 203", "2025");
        set.title = "Egyptian Code for Architecture".into();
        set.language = "ar".into();
        set.extracted_on = "2026-12-06".into();
        assert!(set.is_approved(), "a title, a language and a date decide nothing, so they do not drop an approval");
        set.unit_system = "imperial".into();
        assert!(!set.is_approved(), "the unit system is what the document is written in, so it is part of the approval");
    }

    #[test]
    fn the_source_hash_comes_from_the_bytes() {
        let mut a = RuleSet::default();
        a.set_source_bytes(b"the code, edition 2025");
        let mut b = RuleSet::default();
        b.set_source_bytes(b"the code, edition 2025");
        let mut c = RuleSet::default();
        c.set_source_bytes(b"the code, edition 2018");
        assert_eq!(a.source_hash, b.source_hash);
        assert_ne!(a.source_hash, c.source_hash);
        assert_eq!(a.source_hash.len(), 64);
    }

    #[test]
    fn an_old_plain_rule_array_loads_as_a_set_with_no_code() {
        let rule = door_rule("3.2.1", "ECP 203", 850.0, "");
        let json = format!("[{}, null]", serde_json::to_string(&rule).unwrap());
        let (set, skipped) = RuleSet::load(&json).expect("an array reads as a set");
        assert_eq!(skipped, 1, "a null entry is counted, not dropped in silence");
        assert_eq!(set.key(), "");
        assert_eq!(set.rules.len(), 1);
        assert!(!set.rules[0].is_approved());
    }

    #[test]
    fn a_file_that_is_not_a_set_says_so() {
        assert!(RuleSet::load("   ").is_err());
        assert!(RuleSet::load("not json").is_err());
        assert!(ProjectProfile::load("").is_err());
    }

    #[test]
    fn the_meta_keeps_the_key_and_drops_the_rules() {
        let set = approved_set("ECP 203", "2025");
        let meta = set.meta();
        assert!(meta.rules.is_empty());
        assert_eq!(meta.key(), set.key());
        assert_eq!(meta.status, SetStatus::Approved);
        assert!(!meta.is_approved(), "the approval covers the rules, so a set holding none is not approved for the real ones");
    }

    #[test]
    fn a_profile_names_sets_it_does_not_have_and_sets_that_are_not_approved() {
        let mut set = RuleSet { code: "ECP 203".into(), edition: "2025".into(), ..RuleSet::default() };
        let key = set.key();
        let profile = ProjectProfile {
            name: "Villa".into(),
            entries: vec![
                ProfileEntry { key: key.clone(), discipline: "architectural".into(), precedence: 1 },
                ProfileEntry { key: "IBC \u{00b7} 2021".into(), discipline: "architectural".into(), precedence: 2 },
            ],
            ..ProjectProfile::default()
        };
        let problems = profile.validate(&[&set]);
        assert!(problems.contains(&ProfileProblem::NotApproved { key: key.clone() }), "an unapproved set is a problem: {problems:?}");
        assert!(problems.contains(&ProfileProblem::NotLoaded { key: "IBC \u{00b7} 2021".into() }));

        set.approve("Hassan");
        let problems = profile.validate(&[&set]);
        assert_eq!(problems, vec![ProfileProblem::NotLoaded { key: "IBC \u{00b7} 2021".into() }]);
    }

    #[test]
    fn a_profile_with_no_entries_is_not_usable() {
        let problems = ProjectProfile::default().validate(&[]);
        assert_eq!(problems, vec![ProfileProblem::NoEntries]);
        assert_eq!(problems[0].english(), "the profile names no code set");
    }

    #[test]
    fn a_duplicate_entry_is_reported_once() {
        let set = approved_set("ECP 203", "2025");
        let key = set.key();
        let profile = ProjectProfile {
            name: "Villa".into(),
            entries: vec![
                ProfileEntry { key: key.clone(), discipline: "a".into(), precedence: 1 },
                ProfileEntry { key: key.clone(), discipline: "a".into(), precedence: 2 },
                ProfileEntry { key: key.clone(), discipline: "a".into(), precedence: 3 },
            ],
            ..ProjectProfile::default()
        };
        let problems = profile.validate(&[&set]);
        assert_eq!(problems, vec![ProfileProblem::Duplicate { key }]);
    }

    #[test]
    fn a_profile_file_never_approves_itself() {
        let mut profile = ProjectProfile {
            name: "Villa".into(),
            entries: vec![ProfileEntry { key: "ECP 203 \u{00b7} 2025".into(), discipline: "architectural".into(), precedence: 1 }],
            ..ProjectProfile::default()
        };
        profile.approve("Hassan");
        assert!(profile.is_approved());
        let json = profile.save();
        assert!(!json.contains("approval_hash"));
        let (loaded, skipped) = ProjectProfile::load(&json).expect("a profile reads back");
        assert_eq!(skipped, 0);
        assert!(!loaded.approved);
        assert!(!loaded.is_approved());
        assert!(loaded.approved_by.is_empty());
    }

    #[test]
    fn editing_a_profile_entry_drops_its_approval() {
        let mut profile = ProjectProfile {
            name: "Villa".into(),
            entries: vec![ProfileEntry { key: "ECP 203 \u{00b7} 2025".into(), discipline: "architectural".into(), precedence: 1 }],
            ..ProjectProfile::default()
        };
        profile.approve("Hassan");
        profile.entries[0].precedence = 2;
        assert!(!profile.is_approved(), "the order results are shown in is part of what was approved");
        profile.entries[0].precedence = 1;
        assert!(profile.is_approved(), "putting it back is the content that was approved");
    }

    #[test]
    fn a_null_profile_entry_is_counted_not_dropped_in_silence() {
        let json = r#"{ "name": "Villa", "entries": [ { "key": "A", "precedence": 1 }, null ] }"#;
        let (profile, skipped) = ProjectProfile::load(json).expect("reads");
        assert_eq!(skipped, 1);
        assert_eq!(profile.entries.len(), 1);
    }

    #[test]
    fn only_the_sets_the_profile_covers_run() {
        let egypt = approved_set("ECP 203", "2025");
        let ibc = approved_set("IBC", "2021");
        let mut rules: Vec<Rule> = egypt.rules.clone();
        rules.extend(ibc.rules.clone());
        rules[0].id = "3.2.1".into();
        rules[1].id = "1010.1".into();
        rules[0].approve();
        rules[1].approve();

        let profile = ProjectProfile {
            name: "Villa".into(),
            entries: vec![ProfileEntry { key: egypt.key(), discipline: "architectural".into(), precedence: 1 }],
            ..ProjectProfile::default()
        };
        let scope = RunScope::select(&rules, Some(&profile));
        assert_eq!(scope.rules.len(), 1);
        assert_eq!(scope.rules[0].code_key, egypt.key());
        assert_eq!(scope.excluded_by_profile, 1, "the set the profile does not cover is counted, not silently dropped");
        assert!(scope.english(Some(&profile)).contains("left out by the profile: 1"));
    }

    #[test]
    fn an_uncoded_rule_always_runs_and_is_listed() {
        let mut uncoded = door_rule("old-1", "", 900.0, "");
        uncoded.approve();
        let set = approved_set("ECP 203", "2025");
        let mut rules = set.rules.clone();
        rules.push(uncoded);
        let profile = ProjectProfile {
            name: "Villa".into(),
            entries: vec![ProfileEntry { key: "IBC \u{00b7} 2021".into(), discipline: "a".into(), precedence: 1 }],
            ..ProjectProfile::default()
        };
        let scope = RunScope::select(&rules, Some(&profile));
        assert_eq!(scope.rules.len(), 1);
        assert_eq!(scope.rules[0].id, "old-1");
        assert_eq!(scope.uncoded_always_run, vec!["old-1".to_string()]);
        assert_eq!(scope.excluded_by_profile, 1);
    }

    #[test]
    fn without_a_profile_every_approved_set_runs() {
        let a = approved_set("ECP 203", "2025");
        let b = approved_set("IBC", "2021");
        let rules: Vec<Rule> = a.rules.iter().chain(b.rules.iter()).cloned().collect();
        let scope = RunScope::select(&rules, None);
        assert_eq!(scope.rules.len(), 2);
        assert_eq!(scope.excluded_by_profile, 0);
        assert!(scope.english(None).contains("every approved rule ran (2)"));
    }

    #[test]
    fn a_pending_rule_in_a_covered_set_does_not_run() {
        let set = approved_set("ECP 203", "2025");
        let mut pending = set.rules[0].clone();
        pending.id = "3.2.2".into();
        pending.threshold = 1000.0;
        pending.approval_hash = None;
        pending.status = rule::Status::Pending;
        let mut rules = set.rules.clone();
        rules.push(pending);
        let profile = ProjectProfile {
            name: "Villa".into(),
            entries: vec![ProfileEntry { key: set.key(), discipline: "a".into(), precedence: 1 }],
            ..ProjectProfile::default()
        };
        let scope = RunScope::select(&rules, Some(&profile));
        assert_eq!(scope.rules.len(), 1, "a pending rule is not a rule yet, whatever the profile covers");
    }

    #[test]
    fn results_follow_the_profile_precedence() {
        let egypt = approved_set("ECP 203", "2025");
        let ibc = approved_set("IBC", "2021");
        let mut egypt_rule = egypt.rules[0].clone();
        egypt_rule.id = "3.2.1".into();
        egypt_rule.approve();
        let mut ibc_rule = ibc.rules[0].clone();
        ibc_rule.id = "1010.1".into();
        ibc_rule.approve();
        let rules = vec![egypt_rule, ibc_rule];

        let profile = ProjectProfile {
            name: "Villa".into(),
            entries: vec![
                ProfileEntry { key: ibc.key(), discipline: "a".into(), precedence: 1 },
                ProfileEntry { key: egypt.key(), discipline: "a".into(), precedence: 2 },
            ],
            ..ProjectProfile::default()
        };
        let fams = families();
        let refs: Vec<&dyn RuleFamily> = fams.iter().map(|f| f as &dyn RuleFamily).collect();
        let out = check(&building_with_door(800.0), &rules, &refs, Some(&profile));
        assert_eq!(out.result.error_count(), 2, "both codes' rules still run: a conflict is reported, not resolved");
        assert_eq!(out.result.violations[0].code_key, ibc.key(), "the profile's precedence decides the order");
        assert_eq!(out.result.violations[1].code_key, egypt.key());
    }

    #[test]
    fn two_sets_that_constrain_the_same_doors_are_reported_not_resolved() {
        let mut a = door_rule("3.2.1", "ECP 203 \u{00b7} 2025", 850.0, "");
        a.approve();
        let mut b = door_rule("1010.1", "IBC \u{00b7} 2021", 900.0, "exit");
        b.clause_ref = "1010.1".into();
        b.approve();
        let rules = vec![a, b];

        let conflicts = find_conflicts(&rules);
        assert_eq!(conflicts.len(), 1);
        let c = &conflicts[0];
        assert_eq!(c.type_key, rule::types::MIN_DOOR_WIDTH);
        assert_eq!(c.first.threshold, Some(850.0), "the threshold is reported in the type's own unit");
        assert_eq!(c.first.unit, "mm");
        assert_eq!(c.second.threshold, Some(900.0));
        assert_eq!(c.second.clause_ref, "1010.1");
        assert_eq!(c.filter, " / exit", "one filter is empty, which means every door: the two can select the same door");

        let fams = families();
        let refs: Vec<&dyn RuleFamily> = fams.iter().map(|f| f as &dyn RuleFamily).collect();
        let out = check(&building_with_door(800.0), &rules, &refs, None);
        assert_eq!(out.result.error_count(), 2, "nothing was resolved: both rules fail the door");
        assert!(out.result.violations.iter().all(|v| v.severity == Severity::Error));
    }

    #[test]
    fn rules_from_the_same_set_are_not_a_conflict() {
        let mut a = door_rule("3.2.1", "ECP 203", 850.0, "");
        a.approve();
        let mut b = door_rule("3.2.2", "ECP 203", 900.0, "");
        b.approve();
        assert!(
            find_conflicts(&[a, b]).is_empty(),
            "one code set disagreeing with itself is the document's problem, not a conflict between sets"
        );
    }

    #[test]
    fn filters_that_cannot_select_the_same_element_are_not_a_conflict() {
        let mut a = door_rule("3.2.1", "ECP 203", 850.0, "bedroom");
        a.approve();
        let mut b = door_rule("1010.1", "IBC", 900.0, "kitchen");
        b.approve();
        assert!(find_conflicts(&[a, b]).is_empty());
        assert!(filters_overlap("bedroom", "bedrooms"), "a shared word, either way round, can select the same door");
        assert!(filters_overlap("", "kitchen"), "an empty filter is every element");
        assert!(!filters_overlap("bedroom", "kitchen"));
    }

    #[test]
    fn an_unapproved_or_manual_rule_is_not_a_conflict() {
        let a = door_rule("3.2.1", "ECP 203", 850.0, "");
        let mut b = door_rule("1010.1", "IBC", 900.0, "");
        b.approve();
        assert!(find_conflicts(&[a, b]).is_empty(), "a pending rule is not a rule yet");

        let mut m1 = Rule { id: "M1".into(), type_key: rule::types::MANUAL.into(), code_key: "ECP 203".into(), ..Rule::default() };
        m1.approve();
        let mut m2 = Rule { id: "M2".into(), type_key: rule::types::MANUAL.into(), code_key: "IBC".into(), ..Rule::default() };
        m2.approve();
        assert!(find_conflicts(&[m1, m2]).is_empty(), "a text rule has no threshold to disagree about");
    }

    #[test]
    fn a_threshold_in_a_unit_this_crate_does_not_convert_is_reported_without_a_number() {
        let mut a = door_rule("3.2.1", "ECP 203", 850.0, "");
        a.approve();
        let mut b = door_rule("1010.1", "IBC", 3.0, "");
        b.unit = "ft".into();
        b.approve();
        let conflicts = find_conflicts(&[a, b]);
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].second.threshold, None, "feet are not converted, so no number is claimed");
        assert_eq!(conflicts[0].first.threshold, Some(850.0));
    }

    #[test]
    fn an_edition_that_changed_a_threshold_is_named() {
        let mut a = RuleSet { code: "ECP 203".into(), edition: "2018".into(), ..RuleSet::default() };
        a.rules = vec![door_rule("3.2.1", "", 850.0, "")];
        let mut b = RuleSet { code: "ECP 203".into(), edition: "2025".into(), ..RuleSet::default() };
        b.rules = vec![door_rule("3.2.1", "", 900.0, "")];

        let diffs = compare_editions(&a, &b);
        assert_eq!(diffs.len(), 1);
        assert_eq!(diffs[0].kind, EditionDiffKind::Changed);
        assert_eq!(diffs[0].from, Some(850.0));
        assert_eq!(diffs[0].to, Some(900.0));
        assert_eq!(diffs[0].unit, "mm");
        assert_eq!(diffs[0].english(), "3.2.1 MinDoorWidth: 850.000 to 900.000 mm");

        // The same threshold written in another unit is not a change.
        let mut c = RuleSet { code: "ECP 203".into(), edition: "2018".into(), ..RuleSet::default() };
        let mut r = door_rule("3.2.1", "", 0.85, "");
        r.unit = "m".into();
        c.rules = vec![r];
        let mut d = RuleSet { code: "ECP 203".into(), edition: "2025".into(), ..RuleSet::default() };
        d.rules = vec![door_rule("3.2.1", "", 850.0, "")];
        assert!(compare_editions(&c, &d).is_empty(), "850 mm and 0.85 m are the same threshold");
    }

    #[test]
    fn a_clause_only_in_one_edition_is_named_with_its_side() {
        let mut a = RuleSet { code: "ECP 203".into(), edition: "2018".into(), ..RuleSet::default() };
        a.rules = vec![door_rule("3.2.1", "", 850.0, "")];
        let mut b = RuleSet { code: "ECP 203".into(), edition: "2025".into(), ..RuleSet::default() };
        let mut new_rule = door_rule("3.2.9", "", 900.0, "");
        new_rule.clause_ref = "3.2.9".into();
        b.rules = vec![new_rule];

        let diffs = compare_editions(&a, &b);
        assert_eq!(diffs.len(), 2);
        assert_eq!(diffs[0].clause_ref, "3.2.1");
        assert_eq!(diffs[0].kind, EditionDiffKind::OnlyInA);
        assert_eq!(diffs[1].clause_ref, "3.2.9");
        assert_eq!(diffs[1].kind, EditionDiffKind::OnlyInB);
        assert!(diffs[0].english().contains("only in the first edition"));
    }

    #[test]
    fn a_unit_this_crate_cannot_convert_is_not_compared() {
        let mut a = RuleSet { code: "ECP 203".into(), edition: "2018".into(), ..RuleSet::default() };
        let mut r = door_rule("3.2.1", "", 3.0, "");
        r.unit = "ft".into();
        a.rules = vec![r];
        let mut b = RuleSet { code: "ECP 203".into(), edition: "2025".into(), ..RuleSet::default() };
        b.rules = vec![door_rule("3.2.1", "", 900.0, "")];

        let diffs = compare_editions(&a, &b);
        assert_eq!(diffs.len(), 1);
        assert_eq!(diffs[0].kind, EditionDiffKind::UnitNotConvertible);
        assert_eq!(diffs[0].from, None);
        assert!(diffs[0].english().contains("not compared"));
    }
}
