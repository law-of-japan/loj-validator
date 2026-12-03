//! XREF-04, XREF-07..09. Inspect every supplied package once at L1.
use super::*;
use crate::common::{documents::DocumentPaths, ResultValue};
use crate::repository::history::{package_path, valid_revision_id};
use std::collections::BTreeSet;

const SV: &str = "common/v1alpha3";
pub(super) type Packages = BTreeMap<(String, String), Result<(Value, Vec<Value>), &'static str>>;
pub(super) fn load(manifests: &BTreeMap<String, (String, Value)>, packages: &mut Packages) {
    use crate::v1alpha2::{check_with_budget, Version, MAX_FILE_BYTES, MAX_TOTAL_BYTES};
    let mut budget = crate::common::budget::ReadBudget::new(MAX_TOTAL_BYTES, MAX_FILE_BYTES);
    for (record, (dir, h)) in manifests {
        let Ok(mut paths) = DocumentPaths::new(&Path::new(dir).join("history.yaml")) else {
            continue;
        };
        for rev in list(&h["revisions"]) {
            if crate::cancellation::checkpoint() {
                return;
            }
            let Some(id) = rev["id"].as_str().filter(|s| valid_revision_id(s)) else {
                continue;
            };
            if rev["text"]["status"] == "absent" {
                continue;
            }
            let Ok(path) = paths.resolve_yaml(&package_path(rev)) else {
                continue;
            };
            let pkg = check_with_budget(&path, &[Check::L1], Version::V1alpha4, &mut budget);
            let outcome = match pkg.ast {
                Some(ast) => Ok((ast, pkg.clauses)),
                None if pkg.report.result(Check::L1) == Some(ResultValue::Fail) => {
                    Err("invalidAst")
                }
                None => Err("unavailable"),
            };
            packages.insert((record.clone(), id.into()), outcome);
        }
    }
}

#[derive(Default)]
struct Outcome {
    records: Vec<String>,
    revisions: BTreeSet<String>,
    warnings: Vec<String>,
}

fn active(h: &Value) -> impl Iterator<Item = &Value> {
    list(&h["revisions"])
        .iter()
        .filter(|r| r["status"] == "active")
}

fn ancestors<'a>(rev: &'a Value, by_id: &BTreeMap<&str, &'a Value>) -> Option<BTreeSet<&'a str>> {
    let mut seen = BTreeSet::new();
    let mut r = rev;
    while let Some(parent) = r["basedOn"].as_str() {
        if !seen.insert(parent) {
            return None;
        }
        r = by_id.get(parent)?;
    }
    Some(seen)
}

impl Subject<'_> {
    pub(super) fn clauses(&self, packages: &Packages, f: &mut Findings) -> Vec<Value> {
        let mut entries = Vec::new();
        if !self.h["revisions"].is_array() {
            f.note(
                CLAUSE,
                Class::Undetermined,
                "XREF-04",
                SV,
                "Cannot enumerate source revisions",
                &self.file,
                "/revisions",
            );
            return entries;
        }
        for rev in list(&self.h["revisions"]) {
            if rev["text"]["status"] == "absent" {
                continue;
            }
            let key = (
                self.this.to_owned(),
                rev["id"].as_str().unwrap_or_default().to_owned(),
            );
            let Some(Ok((_, marks))) = packages.get(&key) else {
                f.note(
                    CLAUSE,
                    Class::Undetermined,
                    "XREF-04",
                    SV,
                    format!("Cannot inspect source revision {}", rev["id"]),
                    &self.file,
                    "/revisions",
                );
                continue;
            };
            for mark in marks {
                if crate::cancellation::checkpoint() {
                    return entries;
                }
                let mut from = mark.clone();
                let Some(target) = from.as_object_mut().and_then(|o| o.remove("target")) else {
                    continue;
                };
                from["record"] = json!(self.this);
                from["revision"] = rev["id"].clone();
                if !self.reg.space.is_empty() {
                    from["space"] = json!(self.reg.space);
                }
                let mut out = Outcome::default();
                let (result, rule) = self.resolve_clause(
                    rev,
                    target.as_str().unwrap_or_default(),
                    packages,
                    &mut out,
                );
                if result != "resolved" {
                    let class = match result {
                        "self" | "nonexistent" | "withdrawn" | "missing" | "invalidTarget" => {
                            Class::Error
                        }
                        _ => Class::Undetermined,
                    };
                    f.note(
                        CLAUSE,
                        class,
                        rule,
                        SV,
                        format!("{target}: {result}"),
                        &self.file,
                        "/revisions",
                    );
                }
                for warning in out.warnings {
                    f.note(
                        CLAUSE,
                        Class::Warning,
                        "XREF-09",
                        SV,
                        format!("{target}: {warning}"),
                        &self.file,
                        "/revisions",
                    );
                }
                entries.push(json!({"from":from,"target":target,"result":result,"records":out.records,"revisions":out.revisions,"snapshots":[]}));
            }
        }
        if !entries.is_empty() {
            f.applicable.insert(CLAUSE);
        }
        entries
    }

    fn resolve_clause(
        &self,
        source: &Value,
        target: &str,
        packages: &Packages,
        out: &mut Outcome,
    ) -> (&'static str, &'static str) {
        let (dest, node) = target
            .split_once('#')
            .map_or((target, None), |(d, n)| (d, Some(n)));
        let (id, revision) = dest
            .split_once('/')
            .map_or((dest, None), |(r, v)| (r, Some(v)));
        let record = match self.reg.trace(&json!({"id":id}), Some(&mut out.records)) {
            Resolution::Resolved(id) => id,
            Resolution::Candidates(ids) => {
                for id in ids {
                    if !out.records.contains(&id) {
                        out.records.push(id);
                    }
                }
                return ("candidates", "XREF-07");
            }
            Resolution::NonexistentConfirmed => return ("nonexistent", "XREF-07"),
            Resolution::NotFetched(_) => return ("unavailable", "XREF-07"),
        };
        if record == self.this && revision.is_none() {
            return ("self", "XREF-07");
        }
        if node.is_none() && revision.is_none() {
            return ("resolved", "XREF-07");
        }
        let Some((_, h)) = self.manifests.get(&record) else {
            return ("unavailable", "XREF-07");
        };
        let by_id: BTreeMap<_, _> = list(&h["revisions"])
            .iter()
            .filter_map(|r| Some((r["id"].as_str()?, r)))
            .collect();
        if by_id.len() != list(&h["revisions"]).len() {
            return ("unavailable", "XREF-07");
        }
        if let Some(mut v) = revision {
            let mut seen = BTreeSet::new();
            loop {
                if !seen.insert(v) {
                    return ("unavailable", "XREF-07");
                }
                let Some(r) = by_id.get(v) else {
                    return ("unavailable", "XREF-07");
                };
                let replacements = list(&r["replacedBy"]["revisions"]);
                match r["status"].as_str() {
                    Some("retracted") => return ("withdrawn", "XREF-07"),
                    Some("split") => {
                        out.revisions.extend(
                            replacements
                                .iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned),
                        );
                        return ("candidates", "XREF-07");
                    }
                    Some("merged") => {
                        if let [Value::String(next)] = replacements {
                            v = next
                        } else {
                            return ("unavailable", "XREF-07");
                        }
                    }
                    Some("active") => {
                        if record == self.this && source["id"] == v {
                            return ("self", "XREF-07");
                        }
                        out.revisions.insert(v.to_owned());
                        break;
                    }
                    _ => return ("unavailable", "XREF-07"),
                }
            }
        } else {
            let Some(t) = fixed_day(&source["effective"]) else {
                return ("uncertainTime", "XREF-08");
            };
            let mut eligible = BTreeSet::new();
            let mut bases = BTreeSet::new();
            for r in active(h) {
                let (Some(day), Some(id)) = (fixed_day(&r["effective"]), r["id"].as_str()) else {
                    return ("uncertainTime", "XREF-08");
                };
                if day <= t {
                    eligible.insert(id);
                    let Some(chain) = ancestors(r, &by_id) else {
                        return ("uncertainTime", "XREF-08");
                    };
                    bases.extend(chain);
                }
            }
            out.revisions
                .extend(eligible.difference(&bases).map(|s| s.to_string()));
            if out.revisions.is_empty() {
                return ("uncertainTime", "XREF-08");
            }
        }
        let Some(node) = node else {
            return ("resolved", "XREF-07");
        };
        let inspect = |id: &str| {
            let Some(r) = by_id.get(id) else {
                return ("unavailable", false);
            };
            if r["text"]["status"] == "absent" {
                return ("noText", false);
            }
            match packages.get(&(record.clone(), id.to_owned())) {
                Some(Ok((ast, _))) => {
                    crate::v1alpha2::l2::clause_node(ast, node, list(&r["text"]["gaps"]))
                }
                Some(Err(e)) => (*e, false),
                None => ("unavailable", false),
            }
        };
        let mut results = BTreeSet::new();
        for id in &out.revisions {
            let (result, deleted) = inspect(id);
            results.insert(result);
            if deleted {
                out.warnings.push(format!("deleted article in {id}"));
            }
        }
        if results.len() != 1 {
            out.warnings.clear();
            return ("candidates", "XREF-08");
        }
        let result = results.into_iter().next().unwrap_or("unavailable");
        if result == "resolved" && revision.is_none() {
            let bounds: Option<Vec<_>> = active(self.h)
                .filter(|r| r["basedOn"] == source["id"])
                .map(|r| fixed_day(&r["effective"]))
                .collect();
            if let (Some(t), Some(days)) = (fixed_day(&source["effective"]), bounds) {
                let upper = days.into_iter().min();
                for r in active(h) {
                    let (Some(day), Some(id)) = (fixed_day(&r["effective"]), r["id"].as_str())
                    else {
                        continue;
                    };
                    if day <= t || upper.is_some_and(|u| day >= u) {
                        continue;
                    }
                    if ancestors(r, &by_id)
                        .is_some_and(|a| a.iter().any(|s| out.revisions.contains(*s)))
                        && matches!(inspect(id), ("missing", _) | (_, true))
                    {
                        out.warnings
                            .push(format!("missing or deleted in later revision {id}"));
                    }
                }
            }
        }
        (result, "XREF-09")
    }
}

#[test]
fn split_outcomes_do_not_warn_and_unknown_upper_bounds_stop_later_checks() {
    let day = |year| json!({"state":"date","precision":"day","value":format!("{year}-01-01")});
    let src = json!({"id":"s","effective":day(1950)});
    let h = json!({"revisions":[src,{"id":"t","status":"active","basedOn":"s","effective":{"state":"unknown"}}]});
    let mut reg = registry::Registry::default();
    reg.records
        .insert("R".into(), json!({"id":"R","status":"active"}));
    let mut packages = Packages::new();
    for (id, content) in [
        (
            "a",
            json!([{"id":"R/main","kind":"Main","status":"deleted"}]),
        ),
        ("b", json!([])),
    ] {
        packages.insert(
            ("R".into(), id.into()),
            Ok((
                json!({"law":{"id":"R"},"root":{"id":"R","kind":"Law","content":content}}),
                vec![],
            )),
        );
    }
    for (year, expected) in [(1940, "candidates"), (1955, "resolved")] {
        let mut other = json!({"revisions":[{"id":"a","status":"active","effective":day(1930)},{"id":"b","status":"active","effective":day(year)}]});
        if year == 1955 {
            other["revisions"][1]["basedOn"] = json!("a");
        }
        let manifests = BTreeMap::from([("R".to_string(), (String::new(), other))]);
        let subject = Subject {
            reg: &reg,
            manifests: &manifests,
            this: "S",
            file: String::new(),
            h: &h,
        };
        let mut out = Outcome::default();
        assert_eq!(
            subject
                .resolve_clause(&src, "R#main", &packages, &mut out)
                .0,
            expected
        );
        assert_eq!(out.warnings.len(), usize::from(year == 1955));
    }
}
