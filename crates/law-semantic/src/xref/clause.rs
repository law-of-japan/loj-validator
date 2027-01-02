//! XREF-04 and CLREF-01..03. Inspect every supplied package once at L1.
use super::*;
use crate::common::{documents::DocumentPaths, Diagnostic, ResultValue};
use crate::repository::history::{package_path, valid_revision_id};
use std::collections::BTreeSet;

/// The versions that introduced clause references, cited for a Record that no
/// combination of theirs or later has.
const SV: &str = "common/v1alpha3";
const LOJ: &str = "loj/v1alpha4";

/// Why a package gives no AST: the result of a mark whose candidate it is,
/// and, for an unprocessable package, the diagnostic that explains it.
type Unusable = (&'static str, Option<Diagnostic>);

/// One version package, read at L1 for its marks and its AST.
pub(super) struct Package {
    /// The `schemaVersion` of its `law.yaml`, when this checker processes it.
    version: Option<&'static str>,
    /// Its AST and marks, or the result of a mark whose candidate it is,
    /// with the diagnostic that explains an unprocessable package.
    outcome: Result<(Value, Vec<Value>), Unusable>,
}
pub(super) type Packages = BTreeMap<(String, String), Package>;
pub(super) fn load(manifests: &BTreeMap<String, (String, Value)>, packages: &mut Packages) {
    use crate::v1alpha2::{check_with_budget, Version, MAX_FILE_BYTES, MAX_TOTAL_BYTES};
    let mut budget = crate::common::budget::ReadBudget::new(MAX_TOTAL_BYTES, MAX_FILE_BYTES);
    for (record, (dir, h)) in manifests {
        let Ok(mut paths) = DocumentPaths::new(&Path::new(dir).join("history.yaml")) else {
            continue;
        };
        // VAL-04: the version of a package whose own one cannot be read.
        let common = crate::repository::versions(Path::new(dir), h)
            .ok()
            .and_then(|v| v.record_common());
        let fallback = Version::parse(crate::common::combination::newest_with(common).loj)
            .unwrap_or_else(crate::v1alpha2::newest_version);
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
            let pkg = check_with_budget(&path, &[Check::L1], fallback, &mut budget);
            let version = crate::common::load_yaml(&path).version("loj/");
            // VAL-04: a package whose version this checker does not process
            // is unprocessable; its own diagnostic gives the reason.
            let unsupported = pkg
                .report
                .diagnostics
                .iter()
                .find(|d| d.code.ends_with("/unsupported-version"))
                .cloned();
            let outcome = match (pkg.ast, unsupported) {
                (_, Some(reason)) if version.is_none() => Err(("unprocessable", Some(reason))),
                (Some(ast), _) => Ok((ast, pkg.clauses)),
                (None, _) if pkg.report.result(Check::L1) == Some(ResultValue::Fail) => {
                    Err(("invalidAst", None))
                }
                (None, _) => Err(("unavailable", None)),
            };
            packages.insert((record.clone(), id.into()), Package { version, outcome });
        }
    }
}

#[derive(Default)]
struct Outcome {
    records: Vec<String>,
    revisions: BTreeSet<String>,
    warnings: Vec<String>,
    /// CLREF-03: later revisions the recheck could not judge.
    undetermined: Vec<String>,
    /// CORE-05: why candidate packages are unprocessable, keyed by package.
    reasons: Vec<((String, String), Diagnostic)>,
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

/// CLREF-02: the active revisions of `h` that took effect on or before `t`,
/// or `None` when the order of some active revision to `t` is not determined
/// (`uncertainTime`). Each revision is placed by its fixed day, then by the
/// interval of a month or year date; one still undecided is dropped when it is
/// the base state of a revision placed before `t`, is after `t` when it is
/// `pending`, and is after `t` when it is based on a revision after `t`.
fn before<'a>(
    h: &'a Value,
    by_id: &BTreeMap<&str, &'a Value>,
    t: crate::common::time::Date,
) -> Option<BTreeSet<&'a str>> {
    let mut placed: BTreeMap<&str, bool> = BTreeMap::new();
    let mut undecided = Vec::new();
    for r in active(h) {
        let id = r["id"].as_str()?;
        match crate::common::time::day_interval(&r["effective"]) {
            Some((_, last)) if last <= t => {
                placed.insert(id, true);
            }
            Some((first, _)) if first > t => {
                placed.insert(id, false);
            }
            _ => undecided.push((id, r)),
        }
    }
    // 3. The base states of revisions before `t` are never candidates.
    let mut bases = BTreeSet::new();
    for (id, _) in placed.iter().filter(|(_, b)| **b) {
        if let Some(chain) = by_id.get(id).and_then(|r| ancestors(r, by_id)) {
            bases.extend(chain);
        }
    }
    undecided.retain(|(id, _)| !bases.contains(id));
    // 4. A revision whose effective date is still pending is after `t`.
    undecided.retain(|(id, r)| {
        let pending = r["effective"]["state"] == "pending";
        if pending {
            placed.insert(id, false);
        }
        !pending
    });
    // 5. A revision based on one after `t` is after `t`, to a fixed point.
    loop {
        let before = undecided.len();
        undecided.retain(|(id, r)| {
            let later = ancestors(r, by_id)
                .is_some_and(|a| a.iter().any(|b| placed.get(b) == Some(&false)));
            if later {
                placed.insert(id, false);
            }
            !later
        });
        if undecided.len() == before {
            break;
        }
    }
    // 6. Any other undecided revision leaves the candidates uncertain.
    undecided.is_empty().then(|| {
        placed
            .into_iter()
            .filter_map(|(id, b)| b.then_some(id))
            .collect()
    })
}

impl Subject<'_> {
    /// The common version of the clause-reference rules this Record is judged by.
    fn clause_common(&self) -> &'static str {
        Some(self.common).filter(|c| since_v3(c)).unwrap_or(SV)
    }

    /// The `loj` version of this Record's combination, which is that of its
    /// own packages: a candidate package of another version is unprocessable
    /// (CORE-05), as its AST is not read by the rules of the referring Record.
    fn loj(&self, packages: &Packages) -> &'static str {
        packages
            .iter()
            .filter(|((record, _), _)| record == self.this)
            .find_map(|(_, package)| package.version)
            .unwrap_or(LOJ)
    }

    pub(super) fn clauses(&self, packages: &Packages, f: &mut Findings) -> Vec<Value> {
        let sv = self.clause_common();
        let mut entries = Vec::new();
        if !self.h["revisions"].is_array() {
            f.note(
                CLAUSE,
                Class::Undetermined,
                "XREF-04",
                sv,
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
            let Some(Package {
                outcome: Ok((_, marks)),
                ..
            }) = packages.get(&key)
            else {
                f.note(
                    CLAUSE,
                    Class::Undetermined,
                    "XREF-04",
                    sv,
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
                match result {
                    "resolved" => {}
                    // CORE-05 / VAL-04: the reason is the diagnostic of the
                    // unprocessable file or combination, given once each.
                    "unprocessable" => {
                        f.incomplete.insert(CLAUSE);
                    }
                    _ => {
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
                            sv,
                            format!("{target}: {result}"),
                            &self.file,
                            "/revisions",
                        );
                    }
                }
                let mut reported = self.reasons.borrow_mut();
                for (package, reason) in out.reasons {
                    if reported.insert(package) {
                        f.unprocessable(CLAUSE, reason);
                    }
                }
                for warning in out.warnings {
                    f.note(
                        CLAUSE,
                        Class::Warning,
                        "CLREF-03",
                        sv,
                        format!("{target}: {warning}"),
                        &self.file,
                        "/revisions",
                    );
                }
                // CLREF-03 / VAL-04: the recheck of later revisions only warns,
                // so its undetermined notes do not decide the category.
                for why in out.undetermined {
                    f.push(
                        CLAUSE,
                        Diagnostic::error("CLREF-03", sv, format!("{target}: {why}"))
                            .with_class(Class::Undetermined)
                            .with_code(&format!("{sv}{LATER_REVISION}"))
                            .at_pointer(&self.file, "/revisions"),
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
        let (sv, loj) = (self.clause_common(), self.loj(packages));
        let (dest, node) = target
            .split_once('#')
            .map_or((target, None), |(d, n)| (d, Some(n)));
        let (id, revision) = dest
            .split_once('/')
            .map_or((dest, None), |(r, v)| (r, Some(v)));
        // VAL-03: the Record ID of a mark is compared with `id` only.
        let record = match self.reg.trace(
            &json!({"id":id}),
            Some(&mut out.records),
            registry::aliases_resolve(sv),
        ) {
            Resolution::Resolved(id) => id,
            Resolution::Candidates(ids) => {
                for id in ids {
                    if !out.records.contains(&id) {
                        out.records.push(id);
                    }
                }
                return ("candidates", "CLREF-01");
            }
            Resolution::NonexistentConfirmed => return ("nonexistent", "CLREF-01"),
            Resolution::NotFetched(_) => return ("unavailable", "CLREF-01"),
        };
        if record == self.this && revision.is_none() {
            return ("self", "CLREF-01");
        }
        if node.is_none() && revision.is_none() {
            return ("resolved", "CLREF-01");
        }
        // CORE-05: the history of a target Record that fits no combination,
        // or whose history manifest is unprocessable, is not read.
        if self.unprocessable.contains(&record) {
            return ("unprocessable", "CLREF-01");
        }
        let Some((_, h)) = self.manifests.get(&record) else {
            return ("unavailable", "CLREF-01");
        };
        let by_id: BTreeMap<_, _> = list(&h["revisions"])
            .iter()
            .filter_map(|r| Some((r["id"].as_str()?, r)))
            .collect();
        if by_id.len() != list(&h["revisions"]).len() {
            return ("unavailable", "CLREF-01");
        }
        if let Some(mut v) = revision {
            let mut seen = BTreeSet::new();
            loop {
                if !seen.insert(v) {
                    return ("unavailable", "CLREF-01");
                }
                let Some(r) = by_id.get(v) else {
                    return ("unavailable", "CLREF-01");
                };
                let replacements = list(&r["replacedBy"]["revisions"]);
                match r["status"].as_str() {
                    Some("retracted") => return ("withdrawn", "CLREF-01"),
                    Some("split") => {
                        out.revisions.extend(
                            replacements
                                .iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned),
                        );
                        return ("candidates", "CLREF-01");
                    }
                    Some("merged") => {
                        if let [Value::String(next)] = replacements {
                            v = next
                        } else {
                            return ("unavailable", "CLREF-01");
                        }
                    }
                    Some("active") => {
                        if record == self.this && source["id"] == v {
                            return ("self", "CLREF-01");
                        }
                        out.revisions.insert(v.to_owned());
                        break;
                    }
                    _ => return ("unavailable", "CLREF-01"),
                }
            }
        } else {
            let Some(t) = fixed_day(&source["effective"]) else {
                return ("uncertainTime", "CLREF-02");
            };
            let Some(eligible) = before(h, &by_id, t) else {
                return ("uncertainTime", "CLREF-02");
            };
            let mut bases = BTreeSet::new();
            for id in &eligible {
                let Some(chain) = by_id.get(id).and_then(|r| ancestors(r, &by_id)) else {
                    return ("uncertainTime", "CLREF-02");
                };
                bases.extend(chain);
            }
            out.revisions
                .extend(eligible.difference(&bases).map(|s| s.to_string()));
            if out.revisions.is_empty() {
                return ("uncertainTime", "CLREF-02");
            }
        }
        let Some(node) = node else {
            return ("resolved", "CLREF-01");
        };
        // CLREF-03: the result of `node` in revision `id`, the order of the
        // checks being the order of the rule. Only a candidate's package is
        // compared with the `loj` version of the referring combination
        // (CORE-05); the reason is kept for a candidate only.
        let inspect = |id: &str, reasons: Option<&mut Vec<((String, String), Diagnostic)>>| {
            let Some(r) = by_id.get(id) else {
                return ("unavailable", false);
            };
            if r["text"]["status"] == "absent" {
                return ("noText", false);
            }
            let key = (record.clone(), id.to_owned());
            let Some(package) = packages.get(&key) else {
                return ("unavailable", false);
            };
            if let Some(version) = package.version.filter(|v| *v != loj) {
                if let Some(reasons) = reasons {
                    reasons.push((
                        key.clone(),
                        Diagnostic::error(
                            "CORE-05",
                            sv,
                            format!(
                                "version package {record}/{id} is {version}, not {loj} of the referring Record's combination"
                            ),
                        ),
                    ));
                }
                return ("unprocessable", false);
            }
            match &package.outcome {
                Ok((ast, _)) => {
                    crate::v1alpha2::l2::clause_node(ast, node, list(&r["text"]["gaps"]))
                }
                Err((e, reason)) => {
                    if let (Some(reasons), Some(reason)) = (reasons, reason) {
                        reasons.push((key.clone(), reason.clone()));
                    }
                    (*e, false)
                }
            }
        };
        let mut results = BTreeSet::new();
        let mut reasons = Vec::new();
        for id in &out.revisions {
            let (result, deleted) = inspect(id, Some(&mut reasons));
            results.insert(result);
            if deleted {
                out.warnings.push(format!("deleted provision in {id}"));
            }
        }
        out.reasons = reasons;
        if results.len() != 1 {
            out.warnings.clear();
            return ("candidates", "CLREF-02");
        }
        let result = results.into_iter().next().unwrap_or("unavailable");
        if result == "resolved" && revision.is_none() {
            // The upper bound: the first effective day of the active
            // revisions based directly on the source. Unless all of them are
            // fixed days, the bound is unknown and nothing is rechecked.
            let bounds: Option<Vec<_>> = active(self.h)
                .filter(|r| r["basedOn"] == source["id"])
                .map(|r| fixed_day(&r["effective"]))
                .collect();
            if let (Some(t), Some(days)) = (fixed_day(&source["effective"]), bounds) {
                let upper = days.into_iter().min();
                // Later revisions: active, on a fixed day after `t` and
                // before the bound, based (transitively) on a candidate.
                for r in active(h) {
                    let (Some(day), Some(id)) = (fixed_day(&r["effective"]), r["id"].as_str())
                    else {
                        continue;
                    };
                    if day <= t || upper.is_some_and(|u| day >= u) {
                        continue;
                    }
                    if !ancestors(r, &by_id)
                        .is_some_and(|a| a.iter().any(|s| out.revisions.contains(*s)))
                    {
                        continue;
                    }
                    match inspect(id, None) {
                        ("missing", _) | (_, true) => out
                            .warnings
                            .push(format!("missing or deleted in later revision {id}")),
                        (why @ ("noText" | "unavailable" | "unprocessable" | "invalidAst"), _) => {
                            out.undetermined
                                .push(format!("later revision {id} cannot be rechecked: {why}"));
                        }
                        _ => {}
                    }
                }
            }
        }
        (result, "CLREF-03")
    }
}

/// The end of the code (after the common version) of the undetermined notes of the CLREF-03 recheck of later
/// revisions, which VAL-04 does not count in the result of the category.
pub(crate) const LATER_REVISION: &str = "/clref-03/later-revision";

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
            Package {
                version: Some(LOJ),
                outcome: Ok((
                    json!({"law":{"id":"R"},"root":{"id":"R","kind":"Law","content":content}}),
                    vec![],
                )),
            },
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
            common: COMMON,
            unprocessable: &BTreeSet::new(),
            reasons: &std::cell::RefCell::default(),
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

/// CLREF-02: the order of each active revision to `t`, in the steps of the rule.
#[test]
fn candidates_follow_the_steps_of_clref_02() {
    let t = crate::common::time::Date::parse("2000-06-15").unwrap();
    let day = |v: &str| json!({"state":"date","precision":"day","value":v});
    let month = |v: &str| json!({"state":"date","precision":"month","value":v});
    let rev = |id: &str, base: Option<&str>, effective: Value| {
        let mut r = json!({"id": id, "status": "active", "effective": effective});
        if let Some(b) = base {
            r["basedOn"] = json!(b);
        }
        r
    };
    let run = |revisions: Vec<Value>| {
        let h = json!({ "revisions": revisions });
        let by_id: BTreeMap<&str, &Value> = list(&h["revisions"])
            .iter()
            .map(|r| (r["id"].as_str().unwrap(), r))
            .collect();
        before(&h, &by_id, t).map(|s| s.into_iter().map(str::to_owned).collect::<Vec<_>>())
    };
    let unknown = json!({"state": "unknown"});
    // 1, 2: days and month intervals; the same day as `t` is before it.
    assert_eq!(
        run(vec![
            rev("a", None, day("2000-06-15")),
            rev("b", Some("a"), month("2000-05")),
            rev("c", Some("b"), month("2000-07")),
        ]),
        Some(vec!["a".into(), "b".into()])
    );
    // 2: a month containing `t` is not determined.
    assert_eq!(run(vec![rev("a", None, month("2000-06"))]), None);
    // 3: an unknown coverage start below a revision before `t` is dropped.
    assert_eq!(
        run(vec![
            rev("a", None, unknown.clone()),
            rev("b", Some("a"), day("2000-01-01")),
        ]),
        Some(vec!["b".into()])
    );
    // 4, 5: pending is after `t`, and so is a revision based on it.
    assert_eq!(
        run(vec![
            rev("a", None, day("2000-01-01")),
            rev("b", Some("a"), json!({"state": "pending"})),
            rev("c", Some("b"), unknown.clone()),
        ]),
        Some(vec!["a".into()])
    );
    // 6: any other undecided revision makes the candidates uncertain.
    assert_eq!(
        run(vec![
            rev("a", None, day("2000-01-01")),
            rev("b", Some("a"), unknown),
        ]),
        None
    );
}

#[cfg(test)]
mod boundaries {
    use super::*;

    fn day(value: &str) -> Value {
        json!({"state":"date","precision":"day","value":value})
    }
    fn rev(id: &str, base: Option<&str>, effective: Value) -> Value {
        let mut r = json!({"id": id, "status": "active", "effective": effective});
        if let Some(b) = base {
            r["basedOn"] = json!(b);
        }
        r
    }
    fn package(version: &'static str) -> Package {
        Package {
            version: Some(version),
            outcome: Ok((
                json!({"law":{"id":"R"},"root":{"id":"R","kind":"Law","content":[
                    {"id":"R/main","kind":"Main","content":[{"id":"R/main/article/1","kind":"Article"}]}]}}),
                vec![],
            )),
        }
    }
    fn registry() -> registry::Registry {
        let mut reg = registry::Registry::default();
        reg.records
            .insert("R".into(), json!({"id":"R","status":"active"}));
        reg
    }

    /// Resolve `target` from a source revision effective on 1950-01-01 whose
    /// own history is `h`, against the history `other` of Record R.
    fn resolve(
        h: &Value,
        other: Value,
        packages: &Packages,
        unprocessable: &BTreeSet<String>,
        target: &str,
    ) -> (&'static str, Outcome) {
        let reg = registry();
        let manifests = BTreeMap::from([("R".to_string(), (String::new(), other))]);
        let subject = Subject {
            reg: &reg,
            manifests: &manifests,
            this: "S",
            file: String::new(),
            h,
            common: SV,
            unprocessable,
            reasons: &std::cell::RefCell::default(),
        };
        let mut out = Outcome::default();
        let source = &h["revisions"][0];
        let (result, _) = subject.resolve_clause(source, target, packages, &mut out);
        (result, out)
    }

    /// CLREF-03: a later revision that a candidate would find `noText`,
    /// `unprocessable` or `invalidAst` is undetermined for that revision, and
    /// the others are still rechecked. Revisions not based (transitively) on a
    /// candidate, and those not on a fixed day, are not later revisions.
    #[test]
    fn later_revisions_that_cannot_be_rechecked_are_undetermined() {
        let h = json!({"revisions":[rev("s", None, day("1950-01-01"))]});
        let mut absent = rev("b", Some("a"), day("1960-01-01"));
        absent["text"] = json!({"status":"absent"});
        let other = json!({"revisions":[
            rev("a", None, day("1930-01-01")),
            absent,
            rev("c", Some("b"), day("1965-01-01")),
            rev("d", Some("c"), day("1970-01-01")),
            rev("e", Some("d"), day("1975-01-01")),
            rev("f", Some("a"), json!({"state":"date","precision":"month","value":"1980-01"})),
            rev("x", None, day("1962-01-01")),
        ]});
        let mut packages = Packages::new();
        packages.insert(("R".into(), "a".into()), package(LOJ));
        packages.insert(("R".into(), "c".into()), package("loj/v1alpha3"));
        packages.insert(
            ("R".into(), "d".into()),
            Package {
                version: Some(LOJ),
                outcome: Err(("invalidAst", None)),
            },
        );
        let mut e = package(LOJ);
        e.outcome = Ok((
            json!({"law":{"id":"R"},"root":{"id":"R","kind":"Law","content":[
                {"id":"R/main","kind":"Main","content":[]}]}}),
            vec![],
        ));
        packages.insert(("R".into(), "e".into()), e);
        packages.insert(("R".into(), "f".into()), package(LOJ));
        packages.insert(("R".into(), "x".into()), package(LOJ));
        let (result, out) = resolve(
            &h,
            other.clone(),
            &packages,
            &BTreeSet::new(),
            "R#main/article/1",
        );
        assert_eq!(result, "resolved");
        assert_eq!(out.revisions, BTreeSet::from(["a".to_owned()]));
        let undetermined: Vec<_> = out
            .undetermined
            .iter()
            .map(|w| w.split(':').next_back().unwrap().trim())
            .collect();
        assert_eq!(undetermined, ["noText", "unprocessable", "invalidAst"]);
        assert_eq!(out.warnings, ["missing or deleted in later revision e"]);
        // A later revision is no candidate: its package gives no CORE-05 reason.
        assert!(out.reasons.is_empty());

        // An upper bound that is not a fixed day stops the recheck.
        let bounded = json!({"revisions":[
            rev("s", None, day("1950-01-01")),
            rev("t", Some("s"), json!({"state":"pending"})),
        ]});
        let (result, out) = resolve(
            &bounded,
            other,
            &packages,
            &BTreeSet::new(),
            "R#main/article/1",
        );
        assert_eq!(result, "resolved");
        assert!(out.undetermined.is_empty() && out.warnings.is_empty());
    }

    /// CORE-05 / CLREF-03: a candidate package of another `loj` version than
    /// the referring combination's is unprocessable, with one reason.
    #[test]
    fn candidates_of_another_package_version_are_unprocessable() {
        let h = json!({"revisions":[rev("s", None, day("1950-01-01"))]});
        let other = json!({"revisions":[rev("a", None, day("1930-01-01"))]});
        let mut packages = Packages::new();
        packages.insert(("R".into(), "a".into()), package("loj/v1alpha3"));
        for target in ["R#main/article/1", "R/a#main/article/1"] {
            let (result, out) = resolve(&h, other.clone(), &packages, &BTreeSet::new(), target);
            assert_eq!(result, "unprocessable", "{target}");
            assert_eq!(out.reasons.len(), 1);
            assert_eq!(out.reasons[0].1.rule, "CORE-05");
        }
        // A mark that reads no package compares no version.
        let (result, out) = resolve(&h, other, &packages, &BTreeSet::new(), "R/a");
        assert_eq!(result, "resolved");
        assert!(out.reasons.is_empty());
    }

    /// CLREF-01 / CORE-05: the history of a target Record that fits no
    /// combination (or is unprocessable) is not read; a mark that stops before
    /// reading it is still resolved.
    #[test]
    fn unprocessable_targets_are_read_only_when_needed() {
        let h = json!({"revisions":[rev("s", None, day("1950-01-01"))]});
        let other = json!({"revisions":[rev("a", None, day("1930-01-01"))]});
        let mut packages = Packages::new();
        packages.insert(("R".into(), "a".into()), package(LOJ));
        let unprocessable = BTreeSet::from(["R".to_owned()]);
        for (target, expected) in [
            ("R", "resolved"),
            ("R/a", "unprocessable"),
            ("R#main/article/1", "unprocessable"),
        ] {
            let (result, _) = resolve(&h, other.clone(), &packages, &unprocessable, target);
            assert_eq!(result, expected, "{target}");
        }
        let (result, _) = resolve(&h, other, &packages, &BTreeSet::new(), "R#main/article/1");
        assert_eq!(result, "resolved");
    }
}
