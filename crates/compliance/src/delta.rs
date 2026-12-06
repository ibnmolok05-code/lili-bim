//! What changed between two checks: the answer to "what did my edit do", and the plan preview's side effects.
//!
//! Two results of the same rules on two versions of a model are compared finding by finding. A finding is the same
//! finding when the same rule reports the same kind of failure on the same element, whatever the measured value: a door
//! widened from 700 to 800 mm under an 850 mm rule is still the same finding, not a new one and not a fixed one.
//!
//! Scope is compared too. A rule whose condition stopped holding leaves the scope, and a rule that starts to apply enters
//! it: both are reported, because a result that silently loses a rule reads as a pass.

use crate::engine::{CheckResult, Severity, Violation, ViolationCode};

/// How one finding, or one rule's scope, changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DeltaKind {
    /// The rule stopped applying to this building.
    LeftScope,
    /// The rule started to apply.
    EnteredScope,
    New,
    Resolved,
    Still,
}

impl DeltaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DeltaKind::LeftScope => "left the scope",
            DeltaKind::EnteredScope => "entered the scope",
            DeltaKind::New => "new",
            DeltaKind::Resolved => "resolved",
            DeltaKind::Still => "still there",
        }
    }
}

/// One line of a comparison.
#[derive(Clone, Debug, PartialEq)]
pub struct DeltaEntry {
    pub kind: DeltaKind,
    pub rule_id: String,
    pub code_key: String,
    pub element_id: String,
    pub element_name: String,
    pub severity: Severity,
    /// `None` for a scope entry: the rule did not run, so there is no finding to name.
    pub code: Option<ViolationCode>,
    /// The condition that moved the rule in or out of scope, empty for a finding.
    pub condition: String,
}

impl DeltaEntry {
    /// What makes two findings the same finding, and what a plan's command can be matched against.
    pub fn key(&self) -> String {
        format!("{}\u{1f}{}\u{1f}{}", qualified(&self.code_key, &self.rule_id), self.element_id, self.severity.as_str())
    }
}

fn qualified(code_key: &str, rule_id: &str) -> String {
    if code_key.is_empty() {
        rule_id.to_string()
    } else {
        format!("{}:{}/{}", code_key.len(), code_key, rule_id)
    }
}

fn identity(v: &Violation) -> String {
    format!("{}\u{1f}{}\u{1f}{}\u{1f}{}", v.qualified_rule_id(), v.element_id, v.severity.as_str(), v.code.english())
}

fn entry(kind: DeltaKind, v: &Violation) -> DeltaEntry {
    DeltaEntry {
        kind,
        rule_id: v.rule_id.clone(),
        code_key: v.code_key.clone(),
        element_id: v.element_id.clone(),
        element_name: v.element_name.clone(),
        severity: v.severity,
        code: Some(v.code.clone()),
        condition: String::new(),
    }
}

/// The comparison of two check results.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Delta {
    pub entries: Vec<DeltaEntry>,
}

impl Delta {
    pub fn count(&self, kind: DeltaKind) -> usize {
        self.entries.iter().filter(|e| e.kind == kind).count()
    }

    pub fn new_count(&self) -> usize {
        self.count(DeltaKind::New)
    }

    pub fn resolved_count(&self) -> usize {
        self.count(DeltaKind::Resolved)
    }

    pub fn still_count(&self) -> usize {
        self.count(DeltaKind::Still)
    }

    pub fn left_scope_count(&self) -> usize {
        self.count(DeltaKind::LeftScope)
    }

    pub fn entered_scope_count(&self) -> usize {
        self.count(DeltaKind::EnteredScope)
    }

    /// Nothing appeared, nothing was fixed, nothing moved in or out of scope.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// One line, for a log or a test. The app says this in the user's language from the entries.
    pub fn english(&self) -> String {
        let mut s = format!("{} new, {} resolved, {} still there", self.new_count(), self.resolved_count(), self.still_count());
        if self.left_scope_count() > 0 {
            s.push_str(&format!(", {} rule(s) left the scope", self.left_scope_count()));
        }
        if self.entered_scope_count() > 0 {
            s.push_str(&format!(", {} rule(s) entered the scope", self.entered_scope_count()));
        }
        s
    }
}

/// Compare two results, in a fixed order: scope changes first, then new, resolved and still-there findings, each by
/// qualified rule id and element id.
pub fn between(previous: &CheckResult, current: &CheckResult) -> Delta {
    let mut entries: Vec<DeltaEntry> = Vec::new();

    for o in &current.out_of_scope {
        if !previous.out_of_scope.iter().any(|p| p.rule_id == o.rule_id && p.code_key == o.code_key) {
            entries.push(DeltaEntry {
                kind: DeltaKind::LeftScope,
                rule_id: o.rule_id.clone(),
                code_key: o.code_key.clone(),
                element_id: String::new(),
                element_name: String::new(),
                severity: Severity::Info,
                code: None,
                condition: o.condition.clone(),
            });
        }
    }
    for o in &previous.out_of_scope {
        if !current.out_of_scope.iter().any(|p| p.rule_id == o.rule_id && p.code_key == o.code_key) {
            entries.push(DeltaEntry {
                kind: DeltaKind::EnteredScope,
                rule_id: o.rule_id.clone(),
                code_key: o.code_key.clone(),
                element_id: String::new(),
                element_name: String::new(),
                severity: Severity::Info,
                code: None,
                condition: o.condition.clone(),
            });
        }
    }

    let before: Vec<String> = previous.violations.iter().map(identity).collect();
    for v in &current.violations {
        let kind = if before.contains(&identity(v)) { DeltaKind::Still } else { DeltaKind::New };
        entries.push(entry(kind, v));
    }
    let now: Vec<String> = current.violations.iter().map(identity).collect();
    for v in &previous.violations {
        if !now.contains(&identity(v)) {
            entries.push(entry(DeltaKind::Resolved, v));
        }
    }

    entries.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| qualified(&a.code_key, &a.rule_id).cmp(&qualified(&b.code_key, &b.rule_id)))
            .then_with(|| a.element_id.cmp(&b.element_id))
    });
    Delta { entries }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{OutOfScope, RuleSummary};

    fn finding(rule: &str, element: &str, severity: Severity, code: ViolationCode) -> Violation {
        Violation {
            element_id: element.into(),
            element_name: format!("element {element}"),
            rule_id: rule.into(),
            code_key: "ECP 203".into(),
            severity,
            code,
            actual: None,
            required: None,
        }
    }

    fn result(violations: Vec<Violation>) -> CheckResult {
        let mut r = CheckResult::default();
        for v in &violations {
            r.summaries.push(RuleSummary { rule_id: v.rule_id.clone(), code_key: v.code_key.clone(), checked: 1, ..Default::default() });
        }
        r.violations = violations;
        r
    }

    #[test]
    fn a_finding_that_was_not_there_before_is_new_and_one_that_is_gone_is_resolved() {
        let before = result(vec![finding("3.2.1", "d1", Severity::Error, ViolationCode::DoorWidthBelow)]);
        let after = result(vec![finding("3.2.1", "d2", Severity::Error, ViolationCode::DoorWidthBelow)]);
        let d = between(&before, &after);
        assert_eq!(d.new_count(), 1);
        assert_eq!(d.resolved_count(), 1);
        assert_eq!(d.still_count(), 0);
        assert_eq!(d.entries[0].kind, DeltaKind::New);
        assert_eq!(d.entries[0].element_id, "d2");
        assert_eq!(d.entries[1].kind, DeltaKind::Resolved);
        assert_eq!(d.entries[1].element_id, "d1");
    }

    #[test]
    fn the_same_finding_with_another_measurement_is_still_the_same_finding() {
        let mut a = finding("3.2.1", "d1", Severity::Error, ViolationCode::DoorWidthBelow);
        a.actual = Some(700.0);
        let mut b = finding("3.2.1", "d1", Severity::Error, ViolationCode::DoorWidthBelow);
        b.actual = Some(800.0);
        let d = between(&result(vec![a]), &result(vec![b]));
        assert_eq!(d.still_count(), 1);
        assert_eq!(d.new_count(), 0);
        assert_eq!(d.resolved_count(), 0);
    }

    #[test]
    fn a_finding_that_became_not_checkable_is_a_new_finding_not_a_fix() {
        let before = result(vec![finding("3.2.1", "d1", Severity::Error, ViolationCode::DoorWidthBelow)]);
        let after = result(vec![finding("3.2.1", "d1", Severity::NotCheckable, ViolationCode::NoMatchingElements)]);
        let d = between(&before, &after);
        assert_eq!(d.resolved_count(), 1, "the error is gone");
        assert_eq!(d.new_count(), 1, "but a not-checkable appeared, which is not a pass");
        assert!(d.english().contains("1 new, 1 resolved"));
    }

    #[test]
    fn a_rule_that_left_the_scope_is_named_and_not_counted_as_resolved() {
        let before = result(vec![finding("HI-01", "d1", Severity::Error, ViolationCode::DoorWidthBelow)]);
        let mut after = CheckResult::default();
        after.summaries.push(RuleSummary {
            rule_id: "HI-01".into(),
            code_key: "ECP 203".into(),
            note: Some("out of scope".into()),
            ..Default::default()
        });
        after.out_of_scope.push(OutOfScope { rule_id: "HI-01".into(), code_key: "ECP 203".into(), condition: "height_m > 22.86".into() });

        let d = between(&before, &after);
        assert_eq!(d.left_scope_count(), 1);
        assert_eq!(d.resolved_count(), 1);
        let scope = d.entries.iter().find(|e| e.kind == DeltaKind::LeftScope).expect("the scope entry");
        assert_eq!(scope.condition, "height_m > 22.86");
        assert!(d.english().contains("1 rule(s) left the scope"));
    }

    #[test]
    fn a_rule_that_started_to_apply_enters_the_scope() {
        let mut before = CheckResult::default();
        before.out_of_scope.push(OutOfScope { rule_id: "HI-01".into(), code_key: "ECP 203".into(), condition: "height_m > 22.86".into() });
        let after = result(vec![finding("HI-01", "d1", Severity::Error, ViolationCode::DoorWidthBelow)]);
        let d = between(&before, &after);
        assert_eq!(d.entered_scope_count(), 1);
        assert_eq!(d.new_count(), 1);
    }

    #[test]
    fn a_rule_out_of_scope_in_both_checks_is_not_reported_as_a_change() {
        let mut a = CheckResult::default();
        a.out_of_scope.push(OutOfScope { rule_id: "HI-01".into(), code_key: "ECP 203".into(), condition: "height_m > 22.86".into() });
        let b = a.clone();
        assert!(between(&a, &b).is_empty());
    }

    #[test]
    fn the_order_of_the_comparison_does_not_depend_on_the_order_of_the_results() {
        let a = finding("3.2.1", "d1", Severity::Error, ViolationCode::DoorWidthBelow);
        let b = finding("3.2.1", "d2", Severity::Error, ViolationCode::DoorWidthBelow);
        let d1 = between(&result(vec![]), &result(vec![a.clone(), b.clone()]));
        let d2 = between(&result(vec![]), &result(vec![b, a]));
        assert_eq!(d1, d2, "the same two findings compare the same way whatever order they arrive in");
    }
}
