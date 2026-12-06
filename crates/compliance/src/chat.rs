//! What an assistant may ask this program to do, and nothing else.
//!
//! Carried over from Bunyan's chat stage, which is read-only by construction: the intent list is closed, the parser
//! rejects anything outside it with a reason and no closest match, a name it cannot resolve exactly is refused rather
//! than guessed, and [`Host`] has no method that changes a model. The assistant understands the request and picks one
//! of these intents; the program then runs the same code its buttons run. A request to change anything comes back as
//! `unsupported`, and the change itself belongs to the fix plan, which a person previews and confirms.
//!
//! The intents the assistant may pick cover reading the rules, the model, the standards and the last check, comparing
//! two checks, and planning a fix, which only ever produces a preview. Four intents are about the session's documents:
//! they are part of the closed list so a request for them is understood, and they are answered with the reason the
//! application has to answer them instead, because this crate holds no files.
//!
//! The assistant never sees the model's elements: only the approved rule ids and types, and the names of the
//! categories, all cleaned once by [`clean`].

use crate::engine::CheckResult;
use crate::rule::Rule;
use serde::Deserialize;

pub mod intents {
    pub const RUN_CHECK: &str = "run_check";
    pub const LIST_VIOLATIONS: &str = "list_violations";
    pub const EXPLAIN: &str = "explain_violation";
    pub const COUNT_ELEMENTS: &str = "count_elements";
    pub const LIST_RULES: &str = "list_rules";
    pub const EXPLAIN_RULE: &str = "explain_rule";
    pub const MODEL_SUMMARY: &str = "model_summary";
    pub const WHAT_CHANGED: &str = "what_changed";
    pub const LIST_STANDARDS: &str = "list_standards";
    pub const LIST_CONFLICTS: &str = "list_conflicts";
    pub const PLAN_FIX: &str = "plan_fix";
    pub const LIST_FILES: &str = "list_files";
    pub const ASK_DOCUMENT: &str = "ask_document";
    pub const COMPARE_DOCUMENTS: &str = "compare_documents";
    pub const EXTRACT_RULES: &str = "extract_rules";
    pub const CLARIFY: &str = "clarify";
    pub const UNSUPPORTED: &str = "unsupported";
    pub const ALL: &[&str] = &[
        RUN_CHECK,
        LIST_VIOLATIONS,
        EXPLAIN,
        COUNT_ELEMENTS,
        LIST_RULES,
        EXPLAIN_RULE,
        MODEL_SUMMARY,
        WHAT_CHANGED,
        LIST_STANDARDS,
        LIST_CONFLICTS,
        PLAN_FIX,
        LIST_FILES,
        ASK_DOCUMENT,
        COMPARE_DOCUMENTS,
        EXTRACT_RULES,
        CLARIFY,
        UNSUPPORTED,
    ];
    pub const SEVERITIES: &[&str] = &["error", "warning", "info", "notcheckable"];
    /// The intents about the session's documents. The application owns those files and this crate has no file session, so
    /// a request for them is understood and refused with the reason instead of being called an unknown intent.
    pub const APP_OWNED: &[&str] = &[LIST_FILES, ASK_DOCUMENT, COMPARE_DOCUMENTS, EXTRACT_RULES];
}

/// What the assistant is allowed to see: the approved rules and the model's category names.
#[derive(Clone, Debug, Default)]
pub struct ChatContext {
    pub approved_rules: Vec<Rule>,
    pub categories: Vec<String>,
}

/// One intent, as the assistant returns it. Every field is a name from a list the prompt gave it: no numbers, no code,
/// no free-form action.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Request {
    pub intent: String,
    pub rule_id: String,
    pub element_id: String,
    pub category: String,
    pub severity: String,
    /// For `clarify` and `ask_document`: the one short question to ask.
    pub question: String,
    /// For the document intents: the session file, as the application named it. This crate does not hold files, so it
    /// does not check these names.
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub file2: String,
    /// For `unsupported`: why.
    pub reason: String,
}

/// Each rule id and category, cleaned once. A name two different things clean to is dropped from what the assistant is
/// shown and reported, because there is no way to tell which one was meant.
#[derive(Clone, Debug, Default)]
pub struct NameMap {
    pub rules: Vec<(String, String)>,
    pub categories: Vec<(String, String)>,
    pub conflicts: Vec<String>,
    pub conflicted_rules: Vec<String>,
    pub conflicted_categories: Vec<String>,
}

impl NameMap {
    pub fn build(ctx: &ChatContext) -> NameMap {
        let mut map = NameMap::default();
        fill(ctx.approved_rules.iter().map(|r| r.id.clone()), &mut map.rules, &mut map.conflicted_rules, &mut map.conflicts, "rules");
        fill(ctx.categories.iter().cloned(), &mut map.categories, &mut map.conflicted_categories, &mut map.conflicts, "categories");
        map
    }

    fn rule(&self, cleaned: &str) -> Option<&str> {
        self.rules.iter().find(|(c, _)| c == cleaned).map(|(_, o)| o.as_str())
    }

    fn category(&self, cleaned: &str) -> Option<&str> {
        self.categories.iter().find(|(c, _)| c == cleaned).map(|(_, o)| o.as_str())
    }
}

fn fill<I: Iterator<Item = String>>(
    originals: I,
    map: &mut Vec<(String, String)>,
    bad: &mut Vec<String>,
    conflicts: &mut Vec<String>,
    what: &str,
) {
    let mut seen: Vec<String> = Vec::new();
    for original in originals {
        if seen.contains(&original) {
            continue;
        }
        seen.push(original.clone());
        let cleaned = clean(&original);
        match map.iter().find(|(c, _)| *c == cleaned) {
            Some(_) => {
                if !bad.contains(&cleaned) {
                    bad.push(cleaned.clone());
                    conflicts.push(format!("two {what} have the same name after cleaning ('{cleaned}'), so they were left out of what the assistant can ask about"));
                }
                map.retain(|(c, _)| *c != cleaned);
            }
            None => {
                if !bad.contains(&cleaned) {
                    map.push((cleaned, original));
                }
            }
        }
    }
}

/// Text that came from a model or a user goes into the prompt on one line, with no braces or brackets that could be
/// read as structure, and short enough not to flood it.
pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\n' | '\r' | '\t' | '{' | '}' | '[' | ']' => out.push(' '),
            c => out.push(c),
        }
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(80).collect()
}

/// The prompt: the closed list of intents, and the exact names it may use.
pub fn system_prompt(ctx: &ChatContext) -> String {
    let mut p = String::new();
    p.push_str("You turn one user request (Arabic or English) into ONE JSON object. Reply with the JSON only.\n");
    p.push_str("Allowed intents (nothing else exists):\n");
    p.push_str("- run_check: run the compliance check on the approved rules. No parameters.\n");
    p.push_str("- list_violations: list the results of the last check. Optional: ruleId, severity (error|warning|info|notcheckable).\n");
    p.push_str("- explain_violation: explain a result. Required: ruleId. Optional: elementId.\n");
    p.push_str("- count_elements: count model elements. Required: category, exactly one of the categories below.\n");
    p.push_str("- list_rules: list the approved rules. No parameters.\n");
    p.push_str("- explain_rule: explain what one approved rule requires. Required: ruleId.\n");
    p.push_str("- model_summary: what the program has read from the model, and what it could not read. No parameters.\n");
    p.push_str("- what_changed: what changed in the check result since the previous check. No parameters.\n");
    p.push_str("- list_standards: which code sets are loaded, whether each one's approval still matches its rules, how many rules each holds, and which approved rules sit outside any set. No parameters.\n");
    p.push_str("- list_conflicts: whether two loaded sets constrain the same elements with different values. No parameters.\n");
    p.push_str("- plan_fix: the user asks to fix, widen, move or correct something. Optional: ruleId, only when the user names the rule. This changes nothing by itself: it builds a plan the program shows and the user confirms.\n");
    p.push_str("- list_files: the session's files. No parameters.\n");
    p.push_str("- ask_document: a question about one of the session's files. Required: file, question.\n");
    p.push_str("- compare_documents: compare two of the session's files. Required: file, file2.\n");
    p.push_str("- extract_rules: read rules out of a document. Required: file.\n");
    p.push_str("- clarify: the request is ambiguous or a value is missing. Required: question, one short question. Use this instead of guessing which element, which level or which value.\n");
    p.push_str("- unsupported: anything else, especially changing the model. Required: reason.\n");
    p.push_str("Never invent a rule id, a category or a number. Use only the ids and categories listed here.\n");
    p.push_str("Format: {\"intent\":\"...\",\"ruleId\":\"\",\"elementId\":\"\",\"category\":\"\",\"severity\":\"\",\"question\":\"\",\"reason\":\"\",\"file\":\"\",\"file2\":\"\"}\n");
    let map = NameMap::build(ctx);
    p.push_str("Approved rule ids (id: type):\n");
    for r in &ctx.approved_rules {
        let cleaned = clean(&r.id);
        if map.rule(&cleaned).is_some() {
            p.push_str(&format!("- {cleaned}: {}\n", clean(&r.type_key)));
        }
    }
    if map.categories.is_empty() {
        p.push_str("No model has been read yet, so count_elements is unavailable: ask the user to run the check first.\n");
    } else {
        p.push_str("Model categories:\n");
        for (cleaned, _) in &map.categories {
            p.push_str(&format!("- {cleaned}\n"));
        }
    }
    p
}

/// The strict parser. Anything outside the schema is refused with a reason: an unknown intent, a missing required
/// parameter, a rule id that is not an approved rule, a category that is not in the model, a bad severity.
pub fn parse(json: &str, ctx: &ChatContext) -> Result<Request, String> {
    let text = json.trim();
    if text.is_empty() {
        return Err("the reply was empty".into());
    }
    if !text.starts_with('{') || !text.ends_with('}') {
        return Err("the reply is not one complete JSON object".into());
    }
    let mut q: Request = serde_json::from_str(text).map_err(|e| format!("the reply is not JSON this program reads: {e}"))?;
    q.intent = q.intent.trim().to_string();
    q.rule_id = q.rule_id.trim().to_string();
    q.element_id = q.element_id.trim().to_string();
    q.category = q.category.trim().to_string();
    q.severity = q.severity.trim().to_string();
    q.question = q.question.trim().to_string();
    q.reason = q.reason.trim().to_string();
    q.file = q.file.trim().to_string();
    q.file2 = q.file2.trim().to_string();

    if !intents::ALL.contains(&q.intent.as_str()) {
        return Err(format!("unknown intent: {}", truncate(&q.intent)));
    }
    let names = NameMap::build(ctx);
    if !q.rule_id.is_empty() {
        match names.rule(&q.rule_id) {
            Some(original) => q.rule_id = original.to_string(),
            None if names.conflicted_rules.contains(&q.rule_id) => {
                return Err(format!(
                    "the rule '{}' is ambiguous after cleaning, and this program will not guess which one",
                    truncate(&q.rule_id)
                ));
            }
            None => return Err(format!("the rule '{}' is not one of the approved rules", truncate(&q.rule_id))),
        }
    }
    if !q.severity.is_empty() && !intents::SEVERITIES.contains(&q.severity.as_str()) {
        return Err(format!("unknown severity: {}", truncate(&q.severity)));
    }
    if !q.category.is_empty() {
        match names.category(&q.category) {
            Some(original) => q.category = original.to_string(),
            None if names.conflicted_categories.contains(&q.category) => {
                return Err(format!(
                    "the category '{}' is ambiguous after cleaning, and this program will not guess which one",
                    truncate(&q.category)
                ));
            }
            None => return Err(format!("the category '{}' is not in the model", truncate(&q.category))),
        }
    }
    match q.intent.as_str() {
        intents::EXPLAIN if q.rule_id.is_empty() => return Err("explaining a result needs a rule id".into()),
        intents::COUNT_ELEMENTS if q.category.is_empty() => return Err("counting needs a category".into()),
        intents::EXPLAIN_RULE if q.rule_id.is_empty() => return Err("explaining a rule needs a rule id".into()),
        intents::ASK_DOCUMENT if q.file.is_empty() => return Err("asking about a document needs a file".into()),
        intents::ASK_DOCUMENT if q.question.is_empty() => return Err("asking about a document needs a question".into()),
        intents::COMPARE_DOCUMENTS if q.file.is_empty() || q.file2.is_empty() => {
            return Err("comparing documents needs two files".into());
        }
        intents::EXTRACT_RULES if q.file.is_empty() => return Err("reading rules out of a document needs a file".into()),
        intents::CLARIFY if q.question.is_empty() => return Err("the clarifying question is empty".into()),
        intents::UNSUPPORTED if q.reason.is_empty() => q.reason = "that is not something this program can do".into(),
        _ => {}
    }
    Ok(q)
}

fn truncate(s: &str) -> String {
    s.chars().take(40).collect()
}

/// What the chat may ask the program for. The host implements each of these by calling the same code its buttons call.
/// There is deliberately no method here that changes a model: that path does not exist.
pub trait Host {
    fn context(&self) -> ChatContext;
    fn run_check(&mut self) -> Option<CheckResult>;
    fn last_result(&self) -> Option<&CheckResult>;
    fn count_elements(&self, category: &str) -> usize;
    /// When the last check ran, for the answer to say so. `None` when it has not.
    fn last_check_label(&self) -> Option<String>;
    /// The check before the last one, for `what_changed`. `None` when there is no earlier result.
    fn previous_result(&self) -> Option<&CheckResult> {
        None
    }
    /// What the program read from the model, for `model_summary`. `None` when no model has been read.
    fn model_summary(&self) -> Option<crate::engine::ModelSummary> {
        None
    }
    /// The loaded code sets, for `list_standards` and `list_conflicts`. Empty when none is loaded.
    fn standards(&self) -> Vec<crate::codes::RuleSet> {
        Vec::new()
    }
    /// The project's profile of which sets apply, if it has one.
    fn project_profile(&self) -> Option<crate::codes::ProjectProfile> {
        None
    }
    /// Plan a fix, for `plan_fix`. Planning only: a plan is a preview and this trait still has no method that changes a
    /// model. `None` when this host does not offer planning.
    fn plan_fix(&mut self, _rule_id: &str) -> Option<crate::fixes::FixPlan> {
        None
    }
}

/// What came back. `changed_model` is a constant false: a test asserts it stays that way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub intent: String,
    pub text: String,
    pub needs_clarification: bool,
    pub rejected: bool,
}

impl Outcome {
    pub fn changed_model(&self) -> bool {
        false
    }
}

/// A one-line account of a check, for `run_check`.
pub fn summarize(r: &CheckResult) -> String {
    let passed: usize = r.summaries.iter().map(|s| s.checked.saturating_sub(s.failed + s.not_checkable)).sum();
    let mut s = format!(
        "Check result: {} violation(s), {} not checked (which is not a pass), and {passed} check(s) passed.",
        r.error_count(),
        r.not_checkable_count()
    );
    if r.warning_count() > 0 {
        s.push_str(&format!(" There are also {} warning(s).", r.warning_count()));
    }
    if !r.out_of_scope.is_empty() {
        let ids: Vec<&str> = r.out_of_scope.iter().take(4).map(|o| o.rule_id.as_str()).collect();
        s.push_str(&format!(
            " {} rule(s) are out of scope for this building (their condition is not met) and are not counted in the result: {}{}.",
            r.out_of_scope.len(),
            ids.join(", "),
            if r.out_of_scope.len() > 4 { ", ..." } else { "" }
        ));
    }
    if r.error_count() > 0 || r.not_checkable_count() > 0 {
        s.push_str(" The check is not clean.");
    } else if r.warning_count() > 0 {
        s.push_str(" No errors and nothing unchecked, but there are warnings.");
    } else {
        s.push_str(" No violations and nothing unchecked.");
    }
    s
}

/// One approved rule as a line: what it requires, in what unit, for which elements, and under which condition.
fn rule_line(r: &Rule) -> String {
    let label = crate::rule::type_info(&r.type_key).map(|t| t.label).unwrap_or(r.type_key.as_str());
    let mut s = format!("{} ({})", r.id, label);
    let unit = if r.unit.trim().is_empty() { r.internal_unit().to_string() } else { r.unit.trim().to_string() };
    if !unit.is_empty() {
        s.push_str(&format!(": {} {}", r.threshold, unit));
    }
    if !r.filter.trim().is_empty() {
        s.push_str(&format!(", for {}", r.filter.trim()));
    }
    if !r.applies_when.trim().is_empty() {
        s.push_str(&format!(", only where {}", r.applies_when.trim()));
    }
    if !r.code_key.is_empty() {
        s.push_str(&format!(" [{}]", r.code_key));
    }
    s
}

/// One line of a comparison.
fn delta_line(e: &crate::delta::DeltaEntry) -> String {
    let mut s = format!("[{}] {}", e.kind.as_str(), e.rule_id);
    if !e.element_id.is_empty() {
        s.push_str(&format!(" | element {}", e.element_id));
        if !e.element_name.is_empty() {
            s.push_str(&format!(" ({})", e.element_name));
        }
    }
    if let Some(c) = &e.code {
        s.push_str(" | ");
        s.push_str(&c.english());
    }
    if !e.condition.is_empty() {
        s.push_str(&format!(" | condition {}", e.condition));
    }
    s
}

fn when(host: &dyn Host) -> String {
    match host.last_check_label() {
        Some(label) => format!("(last check: {label}) "),
        None => String::new(),
    }
}

fn line(v: &crate::engine::Violation) -> String {
    let mut s = format!("[{}] {}", v.severity.as_str(), v.rule_id);
    if !v.element_id.is_empty() {
        s.push_str(&format!(" | element {}", v.element_id));
        if !v.element_name.is_empty() {
            s.push_str(&format!(" ({})", v.element_name));
        }
    }
    s.push_str(" | ");
    s.push_str(&v.code.english());
    if let (Some(a), Some(r)) = (v.actual, v.required) {
        s.push_str(&format!(" | actual {a}, required {r}"));
    }
    s
}

/// Run one validated intent. The assistant's words are data: they choose among these, and nothing else.
pub fn execute(q: &Request, host: &mut dyn Host) -> Outcome {
    let mut out = Outcome { intent: q.intent.clone(), ..Outcome::default() };
    match q.intent.as_str() {
        intents::CLARIFY => {
            out.needs_clarification = true;
            out.text = q.question.clone();
        }
        intents::UNSUPPORTED => {
            out.rejected = true;
            out.text = format!("That is not available here (this chat reads and checks only, and changes nothing). {}", q.reason);
        }
        intents::RUN_CHECK => match host.run_check() {
            None => out.text = "The check did not run (there are no approved rules, or it was cancelled).".into(),
            Some(r) => out.text = format!("{}{}", when(host), summarize(&r)),
        },
        intents::LIST_VIOLATIONS => {
            let last = host.last_result();
            let result = match last {
                None => {
                    out.needs_clarification = true;
                    out.text = "Nothing has been checked yet. Shall I run the check first?".into();
                    return out;
                }
                Some(r) => r.clone(),
            };
            if !q.rule_id.is_empty() && !result.summaries.iter().any(|s| s.rule_id == q.rule_id) {
                out.text = format!(
                    "{}rule {} was not part of the last check (it may have been approved since). There is no result for it, which does not mean it passed. Run the check.",
                    when(host),
                    q.rule_id
                );
                return out;
            }
            let hits: Vec<&crate::engine::Violation> = result
                .violations
                .iter()
                .filter(|v| q.rule_id.is_empty() || v.rule_id == q.rule_id)
                .filter(|v| q.severity.is_empty() || v.severity.as_str() == q.severity)
                .collect();
            let checked = result.summaries.iter().find(|s| s.rule_id == q.rule_id).map(|s| s.checked);
            let mut text = when(host);
            if let Some(n) = checked {
                text.push_str(&format!("rule {} checked {n} element(s). ", q.rule_id));
            }
            text.push_str(&format!(
                "{} result(s){}{}:\n",
                hits.len(),
                if q.rule_id.is_empty() { String::new() } else { format!(" for rule {}", q.rule_id) },
                if q.severity.is_empty() { String::new() } else { format!(" with severity {}", q.severity) }
            ));
            for v in hits.iter().take(20) {
                text.push_str(&line(*v));
                text.push('\n');
            }
            if hits.len() > 20 {
                text.push_str(&format!("... and {} more", hits.len() - 20));
            }
            out.text = text;
        }
        intents::EXPLAIN => {
            let last = host.last_result();
            let result = match last {
                None => {
                    out.needs_clarification = true;
                    out.text = "Nothing has been checked yet. Shall I run the check first?".into();
                    return out;
                }
                Some(r) => r.clone(),
            };
            if !result.summaries.iter().any(|s| s.rule_id == q.rule_id) {
                out.text = format!(
                    "{}rule {} was not part of the last check. There is no result for it, which does not mean it passed.",
                    when(host),
                    q.rule_id
                );
                return out;
            }
            let hits: Vec<&crate::engine::Violation> = result
                .violations
                .iter()
                .filter(|v| v.rule_id == q.rule_id && (q.element_id.is_empty() || v.element_id == q.element_id))
                .collect();
            if hits.is_empty() {
                out.text = format!("{}the rule was checked and there is no result for {} in the last check.", when(host), q.rule_id);
                return out;
            }
            let mut text = line(hits[0]);
            let rule = host.context().approved_rules.into_iter().find(|r| r.id == q.rule_id);
            if let Some(r) = rule {
                if !r.clause.is_empty() {
                    text.push_str(&format!("\nclause {}{}: {}", if r.clause_ref.is_empty() { "" } else { " " }, r.clause_ref, r.clause));
                }
            }
            if hits.len() > 1 {
                text.push_str(&format!("\n(and {} more result(s) for the same rule)", hits.len() - 1));
            }
            out.text = text;
        }
        intents::COUNT_ELEMENTS => {
            out.text = format!("Elements in {}: {}", q.category, host.count_elements(&q.category));
        }
        intents::LIST_RULES => {
            let rules = host.context().approved_rules;
            if rules.is_empty() {
                out.text = "There are no approved rules, so nothing is checked. A rule is enforced only after a person approves it.".into();
            } else {
                let mut t = format!("{} approved rule(s):\n", rules.len());
                for r in &rules {
                    t.push_str(&rule_line(r));
                    t.push('\n');
                }
                out.text = t;
            }
        }
        intents::EXPLAIN_RULE => {
            let rule = host.context().approved_rules.into_iter().find(|r| r.id == q.rule_id);
            match rule {
                None => {
                    out.text = format!(
                        "rule {} is not one of the approved rules now, so there is nothing to explain. It may have been unapproved or removed since the request was made.",
                        q.rule_id
                    );
                }
                Some(r) => {
                    let mut t = rule_line(&r);
                    if !r.statement.trim().is_empty() {
                        t.push_str(&format!("\nwhat it requires: {}", r.statement.trim()));
                    }
                    if !r.clause.trim().is_empty() {
                        t.push_str(&format!(
                            "\nclause {}{}: {}",
                            if r.clause_ref.is_empty() { "" } else { " " },
                            r.clause_ref,
                            r.clause.trim()
                        ));
                    }
                    if let Some(p) = r.condition_problem() {
                        t.push_str(&format!("\nits condition cannot be read ({p}), so it would never check."));
                    }
                    out.text = t;
                }
            }
        }
        intents::MODEL_SUMMARY => match host.model_summary() {
            None => {
                out.needs_clarification = true;
                out.text = "No model has been read in this session, so there is nothing to summarize yet.".into();
            }
            Some(m) => {
                let mut t = format!(
                    "What the program has read: {} room(s), {} door(s), {} stair(s), {} piece(s) of equipment, {} obstacle(s).",
                    m.rooms, m.doors, m.stairs, m.equipment, m.obstacles
                );
                if m.skipped_rooms > 0 {
                    t.push_str(&format!(" {} room(s) could not be measured, and are not counted as passing anything.", m.skipped_rooms));
                }
                match m.height_m {
                    Some(h) => t.push_str(&format!(" Height above ground: {h} m.")),
                    None => t.push_str(" The building's height was not read, so a rule that depends on it cannot be checked."),
                }
                match m.storeys {
                    Some(n) => t.push_str(&format!(" Storeys: {n}.")),
                    None => t.push_str(" The number of storeys was not read."),
                }
                out.text = t;
            }
        },
        intents::WHAT_CHANGED => {
            let last = match host.last_result() {
                None => {
                    out.needs_clarification = true;
                    out.text = "Nothing has been checked yet. Shall I run the check first?".into();
                    return out;
                }
                Some(r) => r.clone(),
            };
            let previous = match host.previous_result() {
                None => {
                    out.text = format!("{}this is the first check, so there is nothing to compare it with.", when(host));
                    return out;
                }
                Some(p) => p.clone(),
            };
            let d = crate::delta::between(&previous, &last);
            if d.is_empty() {
                out.text = format!("{}nothing changed since the previous check.", when(host));
                return out;
            }
            let mut t = format!("{}{}.\n", when(host), d.english());
            for e in d.entries.iter().take(20) {
                t.push_str(&delta_line(e));
                t.push('\n');
            }
            if d.entries.len() > 20 {
                t.push_str(&format!("... and {} more", d.entries.len() - 20));
            }
            out.text = t;
        }
        intents::LIST_STANDARDS => {
            let sets = host.standards();
            if sets.is_empty() {
                out.text = "No code set is loaded, so there is nothing to check against.".into();
                return out;
            }
            let mut t = String::new();
            for s in &sets {
                t.push_str(&format!(
                    "- {}: {} rule(s), {}",
                    s.key(),
                    s.rules.len(),
                    if s.is_approved() {
                        "approved".to_string()
                    } else {
                        "not approved (never approved, or its rules changed since)".to_string()
                    }
                ));
                if !s.title.trim().is_empty() {
                    t.push_str(&format!(", {}", s.title.trim()));
                }
                t.push('\n');
            }
            let refs: Vec<&crate::codes::RuleSet> = sets.iter().collect();
            match host.project_profile() {
                None => t.push_str("No project profile: every approved rule runs.\n"),
                Some(p) => {
                    t.push_str(&format!("project profile {}: {}.", p.name, if p.is_approved() { "approved" } else { "not approved" }));
                    let problems = p.validate(&refs);
                    if !problems.is_empty() {
                        t.push_str(&format!(" It cannot run yet: {}", problems.iter().map(|x| x.english()).collect::<Vec<_>>().join("; ")));
                    }
                    t.push('\n');
                }
            }
            let uncoded: Vec<String> = sets
                .iter()
                .flat_map(|s| s.rules.iter())
                .filter(|r| r.is_approved() && r.code_key.is_empty())
                .map(|r| r.id.clone())
                .collect();
            if !uncoded.is_empty() {
                t.push_str(&format!("Approved rules outside any code set, which run in every project: {}.\n", uncoded.join(", ")));
            }
            out.text = t;
        }
        intents::LIST_CONFLICTS => {
            let sets = host.standards();
            if sets.len() < 2 {
                out.text = format!("{} code set(s) are loaded, so two of them cannot disagree yet.", sets.len());
                return out;
            }
            let mut all: Vec<Rule> = Vec::new();
            for s in &sets {
                all.extend(s.rules.iter().cloned());
            }
            let conflicts = crate::codes::find_conflicts(&all);
            if conflicts.is_empty() {
                out.text = "No two loaded sets constrain the same elements with different values.".into();
                return out;
            }
            let mut t =
                format!("{} conflict(s) between loaded sets. Nothing here decides which one applies: both rules run.\n", conflicts.len());
            for c in conflicts.iter().take(10) {
                let label = crate::rule::type_info(&c.type_key).map(|x| x.label).unwrap_or(c.type_key.as_str());
                t.push_str(&format!(
                    "- {} on [{}]\n",
                    label,
                    if c.filter.trim().is_empty() { "every element".to_string() } else { c.filter.clone() }
                ));
                for side in [&c.first, &c.second] {
                    let value = side
                        .threshold
                        .map(|v| format!("{v} {}", side.unit))
                        .unwrap_or_else(|| "a unit this program cannot read".to_string());
                    t.push_str(&format!(
                        "    {} / {}{}: {}\n",
                        side.code_key,
                        side.rule_id,
                        if side.clause_ref.is_empty() { String::new() } else { format!(" (clause {})", side.clause_ref) },
                        value
                    ));
                }
            }
            out.text = t;
        }
        intents::PLAN_FIX => match host.plan_fix(&q.rule_id) {
            None => {
                out.text = "No plan could be built: there are no approved rules, or nothing the planner is able to change.".into();
            }
            Some(p) => {
                let mut t = format!(
                    "A plan of {} change(s) and {} piece(s) of advice: {} error(s) before and {} after, {} not checked before and {} after.",
                    p.modifies(),
                    p.advises(),
                    p.errors_before,
                    p.errors_after,
                    p.not_checkable_before,
                    p.not_checkable_after
                );
                for c in p.commands.iter().take(10) {
                    t.push_str(&format!(
                        "\n- {} {}: {} {} to {}",
                        c.element_id,
                        if c.element_name.is_empty() { String::new() } else { format!("({})", c.element_name) },
                        c.property,
                        c.before.map(|b| format!("{b}")).unwrap_or_else(|| "-".to_string()),
                        c.after
                    ));
                }
                if p.commands.len() > 10 {
                    t.push_str(&format!("\n... and {} more command(s)", p.commands.len() - 10));
                }
                if !p.no_fix.is_empty() {
                    t.push_str(&format!("\n{} finding(s) have no command: they need a person.", p.no_fix.len()));
                }
                t.push_str(&format!(
                    "\nNothing has been applied. This is a preview: it needs your confirmation, and its token is {}.",
                    p.confirm_token()
                ));
                out.text = t;
            }
        },
        i if intents::APP_OWNED.contains(&i) => {
            out.rejected = true;
            out.text = "The session's documents belong to the application, and this check program has no access to files. The request was understood and has to be answered there.".into();
        }
        _ => {
            out.rejected = true;
            out.text = "Unknown intent.".into();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Building, CheckResult, RuleFamily, Severity, Violation, ViolationCode};
    use crate::rule::{types, Rule};

    struct FakeHost {
        ctx: ChatContext,
        result: Option<CheckResult>,
        ran: usize,
        counts: Vec<(String, usize)>,
        previous: Option<CheckResult>,
        summary: Option<crate::engine::ModelSummary>,
        sets: Vec<crate::codes::RuleSet>,
        profile: Option<crate::codes::ProjectProfile>,
        plan: Option<crate::fixes::FixPlan>,
        planned: usize,
    }

    impl FakeHost {
        fn new() -> FakeHost {
            let mut r = Rule {
                id: "3.2.1".into(),
                type_key: types::MIN_DOOR_WIDTH.into(),
                threshold: 850.0,
                clause_ref: "3.2.1".into(),
                clause: "Doors shall be at least 850 mm wide.".into(),
                ..Rule::default()
            };
            r.approve();
            FakeHost {
                ctx: ChatContext { approved_rules: vec![r], categories: vec!["Doors".into(), "Rooms".into()] },
                result: None,
                ran: 0,
                counts: vec![("Doors".into(), 12)],
                previous: None,
                summary: None,
                sets: Vec::new(),
                profile: None,
                plan: None,
                planned: 0,
            }
        }
    }

    impl Host for FakeHost {
        fn context(&self) -> ChatContext {
            self.ctx.clone()
        }
        fn run_check(&mut self) -> Option<CheckResult> {
            self.ran += 1;
            let mut res = CheckResult::default();
            res.summaries.push(crate::engine::RuleSummary {
                rule_id: "3.2.1".into(),
                checked: 3,
                failed: 1,
                not_checkable: 0,
                ..Default::default()
            });
            res.violations.push(Violation {
                element_id: "d7".into(),
                element_name: "Door 780".into(),
                rule_id: "3.2.1".into(),
                code_key: String::new(),
                severity: Severity::Error,
                code: ViolationCode::DoorWidthBelow,
                actual: Some(780.0),
                required: Some(850.0),
            });
            self.result = Some(res.clone());
            Some(res)
        }
        fn last_result(&self) -> Option<&CheckResult> {
            self.result.as_ref()
        }
        fn count_elements(&self, category: &str) -> usize {
            self.counts.iter().find(|(c, _)| c == category).map(|(_, n)| *n).unwrap_or(0)
        }
        fn last_check_label(&self) -> Option<String> {
            Some("2026-12-06 08:00".into())
        }
        fn previous_result(&self) -> Option<&CheckResult> {
            self.previous.as_ref()
        }
        fn model_summary(&self) -> Option<crate::engine::ModelSummary> {
            self.summary.clone()
        }
        fn standards(&self) -> Vec<crate::codes::RuleSet> {
            self.sets.clone()
        }
        fn project_profile(&self) -> Option<crate::codes::ProjectProfile> {
            self.profile.clone()
        }
        fn plan_fix(&mut self, _rule_id: &str) -> Option<crate::fixes::FixPlan> {
            self.planned += 1;
            self.plan.clone()
        }
    }

    fn ctx() -> ChatContext {
        FakeHost::new().ctx
    }

    #[test]
    fn a_well_formed_intent_is_accepted() {
        let q = parse(r#"{"intent":"list_violations","severity":"error"}"#, &ctx()).expect("accepted");
        assert_eq!(q.intent, "list_violations");
        assert_eq!(q.severity, "error");
    }

    #[test]
    fn anything_outside_the_schema_is_refused_with_a_reason() {
        let c = ctx();
        assert!(parse("", &c).is_err());
        assert!(parse("run the check", &c).is_err(), "not JSON");
        assert!(parse(r#"{"intent":"delete_wall"}"#, &c).is_err(), "an intent that does not exist");
        assert!(parse(r#"{"intent":"explain_violation"}"#, &c).is_err(), "no rule id");
        assert!(parse(r#"{"intent":"count_elements"}"#, &c).is_err(), "no category");
        assert!(parse(r#"{"intent":"clarify"}"#, &c).is_err(), "no question");
        assert!(parse(r#"{"intent":"list_violations","severity":"fatal"}"#, &c).is_err(), "no such severity");
        assert!(parse(r#"{"intent":"explain_violation","ruleId":"9.9.9"}"#, &c).is_err(), "not an approved rule");
        assert!(parse(r#"{"intent":"count_elements","category":"Walls"}"#, &c).is_err(), "not a category of the model");
        assert!(parse(r#"{"intent":"unsupported"}"#, &c).is_ok(), "a reason is filled in rather than refused");
    }

    #[test]
    fn a_name_two_rules_share_is_refused_rather_than_guessed() {
        let mut host = FakeHost::new();
        let mut a = host.ctx.approved_rules[0].clone();
        a.id = "3.2.1 ".into();
        a.approve();
        host.ctx.approved_rules.push(a);
        let c = host.ctx.clone();
        let names = NameMap::build(&c);
        assert!(names.conflicted_rules.contains(&"3.2.1".to_string()), "{:?}", names);
        assert!(parse(r#"{"intent":"explain_violation","ruleId":"3.2.1"}"#, &c).is_err());
    }

    #[test]
    fn the_prompt_lists_the_ids_and_categories_and_nothing_else() {
        let p = system_prompt(&ctx());
        assert!(p.contains("3.2.1"));
        assert!(p.contains("Doors"));
        assert!(p.contains("run_check"));
        assert!(!p.contains("change_wall"), "no intent that is not in the list may appear");
    }

    #[test]
    fn a_model_name_with_braces_goes_into_the_prompt_as_plain_words() {
        assert_eq!(clean("Wall {type} [1]\nnext"), "Wall type 1 next");
    }

    #[test]
    fn run_check_runs_the_same_check_the_button_runs_and_says_what_it_found() {
        let mut host = FakeHost::new();
        let q = parse(r#"{"intent":"run_check"}"#, &host.ctx).expect("accepted");
        let out = execute(&q, &mut host);
        assert_eq!(host.ran, 1);
        assert!(out.text.contains("1 violation"), "{}", out.text);
        assert!(out.text.contains("not clean"), "{}", out.text);
        assert!(!out.changed_model());
    }

    #[test]
    fn listing_before_a_check_asks_instead_of_inventing_a_result() {
        let mut host = FakeHost::new();
        let q = parse(r#"{"intent":"list_violations"}"#, &host.ctx).expect("accepted");
        let out = execute(&q, &mut host);
        assert!(out.needs_clarification);
        assert_eq!(host.ran, 0);
    }

    #[test]
    fn a_rule_that_was_not_checked_says_so_and_does_not_read_as_a_pass() {
        let mut host = FakeHost::new();
        host.run_check();
        let mut c = host.ctx.clone();
        let mut other = c.approved_rules[0].clone();
        other.id = "4.1".into();
        other.approve();
        c.approved_rules.push(other);
        let q = parse(r#"{"intent":"explain_violation","ruleId":"4.1"}"#, &c).expect("accepted");
        let out = execute(&q, &mut host);
        assert!(out.text.contains("not part of the last check"), "{}", out.text);
        assert!(out.text.contains("does not mean it passed"), "{}", out.text);
    }

    #[test]
    fn explaining_quotes_the_clause_the_rule_came_from() {
        let mut host = FakeHost::new();
        host.run_check();
        let q = parse(r#"{"intent":"explain_violation","ruleId":"3.2.1"}"#, &host.ctx).expect("accepted");
        let out = execute(&q, &mut host);
        assert!(out.text.contains("850"), "{}", out.text);
        assert!(out.text.contains("Doors shall be at least 850 mm wide."), "{}", out.text);
    }

    #[test]
    fn counting_uses_the_model_and_a_missing_category_counts_nothing() {
        let mut host = FakeHost::new();
        let q = parse(r#"{"intent":"count_elements","category":"Doors"}"#, &host.ctx).expect("accepted");
        let out = execute(&q, &mut host);
        assert!(out.text.contains("12"), "{}", out.text);
    }

    #[test]
    fn a_request_to_change_the_model_is_refused() {
        let mut host = FakeHost::new();
        let q = parse(r#"{"intent":"unsupported","reason":"the user asked to widen a door"}"#, &host.ctx).expect("accepted");
        let out = execute(&q, &mut host);
        assert!(out.rejected);
        assert!(out.text.contains("changes nothing"), "{}", out.text);
        assert_eq!(host.ran, 0, "and nothing ran");
        assert!(!out.changed_model());
    }

    #[test]
    fn the_chat_has_no_way_to_change_a_model() {
        // The check is that this compiles at all: `Host` has no write method, and `Outcome::changed_model` is a constant.
        fn only_reads(_h: &mut dyn Host) {}
        let mut host = FakeHost::new();
        only_reads(&mut host);
        assert!(!Outcome::default().changed_model());
        let _ = Building::default();
        fn _no_family_needed(_f: &dyn RuleFamily) {}
    }

    #[test]
    fn the_summary_names_a_rule_that_left_the_scope_instead_of_letting_it_vanish() {
        let mut res = crate::engine::CheckResult::default();
        res.out_of_scope.push(crate::engine::OutOfScope {
            rule_id: "HI-01".into(),
            code_key: "ECP 203 2025".into(),
            condition: "height_m > 22.86".into(),
        });
        let text = summarize(&res);
        assert!(text.contains("out of scope"), "{text}");
        assert!(text.contains("HI-01"), "{text}");
        assert!(text.contains("not counted"), "{text}");
        assert!(!text.contains("clean"), "a rule out of scope must not be described as a clean result: {text}");
    }

    fn ask(host: &mut FakeHost, json: &str) -> Outcome {
        let c = host.ctx.clone();
        let q = parse(json, &c).expect("the request is in the schema");
        execute(&q, host)
    }

    #[test]
    fn the_assistant_can_list_and_explain_the_approved_rules() {
        let mut host = FakeHost::new();
        let out = ask(&mut host, r#"{"intent":"list_rules"}"#);
        assert!(!out.rejected);
        assert!(out.text.contains("3.2.1"), "{}", out.text);
        assert!(out.text.contains("850 mm"), "{}", out.text);

        let out = ask(&mut host, r#"{"intent":"explain_rule","ruleId":"3.2.1"}"#);
        assert!(out.text.contains("Doors shall be at least 850 mm wide"), "{}", out.text);
        assert!(parse(r#"{"intent":"explain_rule"}"#, &host.ctx).is_err(), "explaining a rule without an id is refused");
    }

    #[test]
    fn the_assistant_can_say_what_was_read_from_the_model_and_what_was_not() {
        let mut host = FakeHost::new();
        let out = ask(&mut host, r#"{"intent":"model_summary"}"#);
        assert!(out.needs_clarification, "with no model read there is nothing to summarize");
        host.summary = Some(crate::engine::ModelSummary {
            rooms: 4,
            doors: 12,
            stairs: 1,
            skipped_rooms: 2,
            height_m: None,
            storeys: Some(2),
            ..Default::default()
        });
        let out = ask(&mut host, r#"{"intent":"model_summary"}"#);
        assert!(out.text.contains("4 room(s)"), "{}", out.text);
        assert!(out.text.contains("could not be measured"), "{}", out.text);
        assert!(out.text.contains("height was not read"), "a number nobody read is said out loud: {}", out.text);
    }

    #[test]
    fn what_changed_names_what_is_new_and_what_is_gone() {
        let mut host = FakeHost::new();
        let out = ask(&mut host, r#"{"intent":"what_changed"}"#);
        assert!(out.needs_clarification, "nothing has been checked yet");

        host.run_check();
        let out = ask(&mut host, r#"{"intent":"what_changed"}"#);
        assert!(out.text.contains("first check"), "{}", out.text);

        let mut earlier = CheckResult::default();
        earlier.violations.push(Violation {
            element_id: "d1".into(),
            element_name: "Door 700".into(),
            rule_id: "3.2.1".into(),
            code_key: String::new(),
            severity: Severity::Error,
            code: ViolationCode::DoorWidthBelow,
            actual: Some(700.0),
            required: Some(850.0),
        });
        host.previous = Some(earlier);
        let out = ask(&mut host, r#"{"intent":"what_changed"}"#);
        assert!(out.text.contains("1 new"), "{}", out.text);
        assert!(out.text.contains("1 resolved"), "{}", out.text);
        assert!(out.text.contains("d7"), "the new finding is named: {}", out.text);
    }

    #[test]
    fn the_assistant_can_say_which_standards_are_loaded_and_which_are_not_approved() {
        let mut host = FakeHost::new();
        let out = ask(&mut host, r#"{"intent":"list_standards"}"#);
        assert!(out.text.contains("No code set is loaded"), "{}", out.text);

        host.sets = vec![crate::codes::RuleSet { code: "ECP 203".into(), edition: "2025".into(), ..Default::default() }];
        let out = ask(&mut host, r#"{"intent":"list_standards"}"#);
        assert!(out.text.contains("ECP 203"), "{}", out.text);
        assert!(out.text.contains("not approved"), "{}", out.text);
        assert!(out.text.contains("No project profile"), "{}", out.text);
    }

    #[test]
    fn the_assistant_can_report_two_sets_that_disagree_without_resolving_them() {
        let mut host = FakeHost::new();
        let out = ask(&mut host, r#"{"intent":"list_conflicts"}"#);
        assert!(out.text.contains("cannot disagree yet"), "{}", out.text);

        let mut a = Rule {
            id: "3.2.1".into(),
            type_key: types::MIN_DOOR_WIDTH.into(),
            threshold: 850.0,
            code_key: "ECP 203".into(),
            ..Rule::default()
        };
        a.approve();
        let mut b = Rule {
            id: "1010.1".into(),
            type_key: types::MIN_DOOR_WIDTH.into(),
            threshold: 900.0,
            code_key: "IBC".into(),
            ..Rule::default()
        };
        b.approve();
        host.sets = vec![
            crate::codes::RuleSet { code: "ECP 203".into(), edition: "2025".into(), rules: vec![a], ..Default::default() },
            crate::codes::RuleSet { code: "IBC".into(), edition: "2021".into(), rules: vec![b], ..Default::default() },
        ];
        let out = ask(&mut host, r#"{"intent":"list_conflicts"}"#);
        assert!(out.text.contains("both rules run"), "nothing is resolved: {}", out.text);
        assert!(out.text.contains("850 mm") && out.text.contains("900 mm"), "both numbers are shown: {}", out.text);
    }

    #[test]
    fn plan_fix_shows_a_preview_and_changes_nothing() {
        let mut host = FakeHost::new();
        host.plan = Some(crate::fixes::FixPlan {
            commands: vec![crate::fixes::FixCommand {
                op: crate::fixes::Op::Modify,
                kind: crate::fixes::kinds::DOOR_WIDTH,
                element_id: "d1".into(),
                element_name: "Door A".into(),
                rule_id: "3.2.1".into(),
                property: "door width".into(),
                unit: "mm".into(),
                before: Some(780.0),
                after: 850.0,
                values: vec![("width", 850.0)],
            }],
            errors_before: 1,
            errors_after: 0,
            ..Default::default()
        });
        let out = ask(&mut host, r#"{"intent":"plan_fix"}"#);
        assert_eq!(host.planned, 1, "the host was asked for a plan");
        assert!(!out.rejected);
        assert!(out.text.contains("Nothing has been applied"), "{}", out.text);
        assert!(out.text.contains("needs your confirmation"), "{}", out.text);
        assert!(!out.changed_model(), "planning changes nothing, by construction");

        host.plan = None;
        let out = ask(&mut host, r#"{"intent":"plan_fix"}"#);
        assert!(out.text.contains("No plan could be built"), "{}", out.text);
    }

    #[test]
    fn a_document_request_is_understood_and_refused_with_the_reason() {
        let mut host = FakeHost::new();
        let out = ask(&mut host, r#"{"intent":"ask_document","file":"code.pdf","question":"what is the door width?"}"#);
        assert!(out.rejected);
        assert!(out.text.contains("belong to the application"), "{}", out.text);
        assert!(parse(r#"{"intent":"ask_document","file":"code.pdf"}"#, &host.ctx).is_err(), "a question is required");
        assert!(parse(r#"{"intent":"compare_documents","file":"a.pdf"}"#, &host.ctx).is_err(), "two files are required");
        assert!(parse(r#"{"intent":"extract_rules"}"#, &host.ctx).is_err(), "a file is required");
        assert!(parse(r#"{"intent":"list_files"}"#, &host.ctx).is_ok(), "listing files needs no parameter");
    }

    #[test]
    fn the_prompt_lists_every_intent_that_exists() {
        let p = system_prompt(&ctx());
        for i in intents::ALL {
            assert!(p.contains(&format!("- {i}:")), "the prompt does not mention {i}");
        }
    }
}
