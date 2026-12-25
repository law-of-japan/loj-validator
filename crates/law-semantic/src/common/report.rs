//! The check report of `schemas/common/v1alpha1/report.schema.json` (VAL-04, VAL-07).
use serde_json::{json, Map, Value};

/// A check (`L0` … `reference`), with the category for L3 and L4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Check {
    pub check: &'static str,
    pub category: Option<&'static str>,
}

impl Check {
    pub const L0: Check = Check::plain("L0");
    pub const L2: Check = Check::plain("L2");
    pub const L1: Check = Check::plain("L1");
    pub const REGISTRY: Check = Check::plain("registry");
    pub const REBUILD: Check = Check::plain("rebuild");
    pub const CHANGE: Check = Check::plain("change");
    pub const REFERENCE: Check = Check::plain("reference");
    pub const HISTORY_STRUCTURE: Check = Check::l3("historyStructure");
    pub const EVIDENCE: Check = Check::l3("evidence");
    pub const RELATION_RESOLUTION: Check = Check::l4("relationResolution");
    pub const RELATION_CONSISTENCY: Check = Check::l4("relationConsistency");
    pub const TIME_CONSISTENCY: Check = Check::l4("timeConsistency");
    pub const SOURCE_MATCH: Check = Check::l3("sourceMatch");
    pub const CLAUSE_REFERENCE: Check = Check::l4("clauseReference");
    pub const DISPLAY_CONSISTENCY: Check = Check::l4("displayConsistency");

    #[must_use]
    pub const fn plain(check: &'static str) -> Check {
        Check {
            check,
            category: None,
        }
    }
    #[must_use]
    pub const fn l3(category: &'static str) -> Check {
        Check {
            check: "L3",
            category: Some(category),
        }
    }
    #[must_use]
    pub const fn l4(category: &'static str) -> Check {
        Check {
            check: "L4",
            category: Some(category),
        }
    }
    /// Parse `L1`, `L3`, `L3/evidence`, `registry`, … Reserved checks are refused.
    ///
    /// # Errors
    ///
    /// The name is not a supported check.
    pub fn parse(s: &str) -> Result<Vec<Check>, String> {
        if s == "L3/sourceMatch" {
            return Ok(vec![Check::SOURCE_MATCH]);
        }
        if s == "L4/clauseReference" {
            return Ok(vec![Check::CLAUSE_REFERENCE]);
        }
        let (check, category) = match s.split_once('/') {
            Some((c, k)) => (c, Some(k)),
            None => (s, None),
        };
        let all: &[Check] = &[
            Check::L0,
            Check::L1,
            Check::L2,
            Check::HISTORY_STRUCTURE,
            Check::EVIDENCE,
            Check::RELATION_RESOLUTION,
            Check::RELATION_CONSISTENCY,
            Check::TIME_CONSISTENCY,
            Check::DISPLAY_CONSISTENCY,
            Check::REGISTRY,
            Check::REBUILD,
            Check::CHANGE,
            Check::REFERENCE,
        ];
        let found: Vec<Check> = all
            .iter()
            .copied()
            .filter(|c| c.check == check && category.is_none_or(|k| c.category == Some(k)))
            .collect();
        if found.is_empty() {
            return Err(format!("unknown check: {s}"));
        }
        Ok(found)
    }
    #[must_use]
    pub fn label(&self) -> String {
        match self.category {
            Some(c) => format!("{}/{}", self.check, c),
            None => self.check.to_owned(),
        }
    }
}

/// VAL-04 result values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultValue {
    Pass,
    Fail,
    NotApplicable,
    Incomplete,
}

impl ResultValue {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ResultValue::Pass => "pass",
            ResultValue::Fail => "fail",
            ResultValue::NotApplicable => "notApplicable",
            ResultValue::Incomplete => "incomplete",
        }
    }
    /// Combine two results of the same check: fail > incomplete > pass > notApplicable.
    #[must_use]
    pub fn worst(self, other: ResultValue) -> ResultValue {
        use ResultValue::*;
        let rank = |r| match r {
            Fail => 3,
            Incomplete => 2,
            Pass => 1,
            NotApplicable => 0,
        };
        if rank(other) > rank(self) {
            other
        } else {
            self
        }
    }
}

/// Diagnostic class (`class` of `report.schema.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    /// A violation of the rule: the check fails.
    Error,
    /// Reported, but the check does not fail.
    Warning,
    /// The rule could not be decided.
    Undetermined,
    /// The rule waits for something outside this input.
    Pending,
}

impl Class {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Class::Error => "error",
            Class::Warning => "warning",
            Class::Undetermined => "undetermined",
            Class::Pending => "pending",
        }
    }
}

impl std::fmt::Display for Class {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One diagnostic. `rule` + `schemaVersion` identify the normative rule (VAL-07);
/// `code`, `message` and `location` are implementation specific.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub rule: String,
    pub schema_version: String,
    pub class: Class,
    pub code: String,
    pub message: String,
    /// The revision ID of the version package the diagnostic is about, when
    /// the input is a law repository (VAL-04 of common/v1alpha3).
    pub revision: Option<String>,
    pub location: Option<Value>,
    pub difference: Option<Value>,
}

impl Diagnostic {
    pub fn error(rule: &str, schema_version: &str, message: impl Into<String>) -> Self {
        Diagnostic {
            rule: rule.into(),
            schema_version: schema_version.into(),
            class: Class::Error,
            code: format!("{schema_version}/{}", rule.to_ascii_lowercase()),
            message: message.into(),
            revision: None,
            location: None,
            difference: None,
        }
    }
    #[must_use]
    pub fn with_class(mut self, class: Class) -> Self {
        self.class = class;
        self
    }
    #[must_use]
    pub fn with_code(mut self, code: &str) -> Self {
        self.code = code.into();
        self
    }
    /// A file location; `start`/`end` are UTF-8 byte offsets when known.
    #[must_use]
    pub fn at(mut self, path: &str, span: Option<(usize, usize)>) -> Self {
        if path.is_empty() {
            return self;
        }
        let l = match span {
            Some((s, e)) => json!({"path": path, "start": s, "end": e}),
            None => json!({"file": path}),
        };
        self.location = Some(l);
        self
    }
    /// A location inside a YAML document, by JSON pointer.
    #[must_use]
    pub fn at_pointer(mut self, path: &str, pointer: &str) -> Self {
        self.location = Some(json!({ "file": path, "pointer": pointer }));
        self
    }
    #[must_use]
    pub fn is_error(&self) -> bool {
        self.class == Class::Error
    }
    #[must_use]
    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "rule": self.rule,
            "schemaVersion": self.schema_version,
            "class": self.class.as_str(),
            "code": self.code,
            "message": self.message,
        });
        if let Some(r) = &self.revision {
            v["revision"] = json!(r);
        }
        if let Some(d) = &self.difference {
            v["difference"] = d.clone();
        }
        if let Some(l) = &self.location {
            v["location"] = l.clone();
        }
        v
    }
}

/// A check report.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub target: Map<String, Value>,
    pub results: Vec<(Check, ResultValue)>,
    pub diagnostics: Vec<Diagnostic>,
    pub source_match: Option<Value>,
    pub clause_references: Vec<Value>,
    pub node_references: Vec<Value>,
    pub references: Vec<Value>,
    /// L3/L4 results grouped by input Record (VAL-05/06).
    pub records: Vec<(String, Report)>,
    pub resolution: Option<Value>,
}

impl Report {
    pub fn set(&mut self, check: Check, result: ResultValue) {
        if let Some(r) = self.results.iter_mut().find(|(c, _)| *c == check) {
            r.1 = result;
        } else {
            self.results.push((check, result));
        }
    }
    #[must_use]
    pub fn result(&self, check: Check) -> Option<ResultValue> {
        self.results
            .iter()
            .find(|(c, _)| *c == check)
            .map(|(_, r)| *r)
    }
    /// Keep only the selected checks (diagnostics are kept: they explain results).
    pub fn select(&mut self, selected: &[Check]) {
        self.results.retain(|(c, _)| selected.contains(c));
    }
    pub fn merge(&mut self, other: Report) {
        for (c, r) in other.results {
            let r = self.result(c).map_or(r, |old| old.worst(r));
            self.set(c, r);
        }
        self.diagnostics.extend(other.diagnostics);
        if other.source_match.is_some() {
            self.source_match = other.source_match;
        }
        self.clause_references.extend(other.clause_references);
        self.node_references.extend(other.node_references);
        self.references.extend(other.references);
        self.records.extend(other.records);
        if other.resolution.is_some() {
            self.resolution = other.resolution;
        }
        for (k, v) in other.target {
            self.target.entry(k).or_insert(v);
        }
    }
    pub fn to_json(&self) -> Value {
        let mut target = self.target.clone();
        // An empty commit explicitly denotes an unbound working-tree input;
        // it must never be mistaken for an immutable commit identity.
        target.entry("repository").or_insert_with(|| json!(""));
        target.entry("commit").or_insert_with(|| json!(""));
        let mut v = json!({
            "target": target,
            "results": self.results.iter().map(|(c, r)| {
                let mut o = json!({"check": c.check, "result": r.as_str()});
                if let Some(k) = c.category { o["category"] = json!(k); }
                o
            }).collect::<Vec<_>>(),
            "diagnostics": self.diagnostics.iter().map(Diagnostic::to_json).collect::<Vec<_>>(),
        });
        if let Some(m) = &self.source_match {
            v["sourceMatch"] = m.clone();
        }
        if !self.clause_references.is_empty() {
            v["clauseReferences"] = json!(self.clause_references);
        }
        if !self.node_references.is_empty() {
            v["nodeReferences"] = json!(self.node_references);
        }
        if !self.references.is_empty() {
            v["references"] = json!(self.references);
        }
        if let Some(r) = &self.resolution {
            v["resolution"] = r.clone();
        }
        v
    }
    /// Process exit code: 1 any fail; 3 any incomplete or nothing passed
    /// (notApplicable alone is not a pass, VAL-04); otherwise 0.
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        if self.results.iter().any(|(_, r)| *r == ResultValue::Fail) {
            1
        } else if !self.results.iter().any(|(_, r)| *r == ResultValue::Pass)
            || self
                .results
                .iter()
                .any(|(_, r)| *r == ResultValue::Incomplete)
        {
            3
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_matches_schema() {
        let mut r = Report::default();
        r.set(Check::L1, ResultValue::Pass);
        r.set(Check::EVIDENCE, ResultValue::Incomplete);
        r.diagnostics
            .push(Diagnostic::error("HEAD-01", "loj/v1alpha2", "x").at("main.md", Some((0, 3))));
        let schema =
            include_str!("../../../../vendor/loj-spec/schemas/common/v1alpha1/report.schema.json");
        let v = super::super::validator(schema, &[]);
        assert!(v.is_valid(&r.to_json()), "{}", r.to_json());
        assert_eq!(r.exit_code(), 3);
        assert_eq!(Check::parse("L2").unwrap(), [Check::L2]);
        assert_eq!(
            Check::parse("L3/sourceMatch").unwrap(),
            [Check::SOURCE_MATCH]
        );
        assert_eq!(Check::parse("L3").unwrap().len(), 2);
    }

    #[test]
    fn class_names_are_those_of_the_report_schema() {
        let schema: Value = serde_json::from_str(include_str!(
            "../../../../vendor/loj-spec/schemas/common/v1alpha1/report.schema.json"
        ))
        .unwrap();
        fn find<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
            match v {
                Value::Object(m) => {
                    for (k, x) in m {
                        if k == "class" && x.get("enum").is_some() {
                            out.push(&x["enum"]);
                        }
                        find(x, out);
                    }
                }
                Value::Array(a) => a.iter().for_each(|x| find(x, out)),
                _ => {}
            }
        }
        let mut found = Vec::new();
        find(&schema, &mut found);
        let all = [
            Class::Error,
            Class::Warning,
            Class::Undetermined,
            Class::Pending,
        ];
        assert!(!found.is_empty());
        for names in found {
            assert_eq!(*names, json!(all.map(Class::as_str)));
        }
        let d = Diagnostic::error("X-01", "common/v1alpha1", "m").with_class(Class::Warning);
        assert!(!d.is_error());
        assert_eq!(d.to_json()["class"], "warning");
        assert_eq!(Class::Undetermined.to_string(), "undetermined");
    }
}
