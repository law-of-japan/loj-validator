//! L4 (common/v1alpha1 XREF-01..03): relationResolution, relationConsistency
//! and timeConsistency over the registry and several law repositories.
use crate::common::combination::since_v3;
use crate::common::findings::Findings;
use crate::common::time::fixed_day;
use crate::common::{Check, Class, Report, COMMON};
use crate::registry::{self, Resolution};
use crate::repository::history::list;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

mod clause;
pub(crate) use clause::LATER_REVISION;
const CLAUSE: Check = Check::CLAUSE_REFERENCE;
const RES: Check = Check::RELATION_RESOLUTION;
const CON: Check = Check::RELATION_CONSISTENCY;
const TIME: Check = Check::TIME_CONSISTENCY;
const DISPLAY: Check = Check::DISPLAY_CONSISTENCY;

pub fn check_with_space(
    registry_dir: &Path,
    repositories: &[std::path::PathBuf],
    checks: &[Check],
    space: Option<&str>,
) -> Report {
    let categories = || {
        [RES, CON, TIME, DISPLAY, CLAUSE]
            .into_iter()
            .filter(|c| *c != CLAUSE || checks.contains(c))
    };
    let mut f = Findings::default();
    let mut references: Vec<(Check, Value)> = Vec::new();
    let mut scratch = Findings::default();
    let reg = registry::load_with_space(registry_dir, space, &mut scratch);
    // Manifests by Record ID; unreadable ones leave the L4 results incomplete.
    let mut manifests: BTreeMap<String, (String, Value)> = BTreeMap::new();
    // Records whose files are not read as a clause reference's target
    // (CORE-05): a history manifest this checker does not process, or files
    // that fit no combination.
    let mut unprocessable: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for repo in repositories {
        if crate::cancellation::checkpoint() {
            break;
        }
        let mut hf = Findings::default();
        match crate::repository::load_history(repo, &mut hf) {
            Some(h) => {
                let id = h["record"]["id"].as_str().filter(|id| !id.is_empty());
                if id.is_none() || id.is_some_and(|id| manifests.contains_key(id)) {
                    for c in categories() {
                        f.note(
                            c,
                            Class::Undetermined,
                            "XREF-01",
                            COMMON,
                            "input histories have a missing or duplicate Record ID",
                            &repo.join("history.yaml").to_string_lossy(),
                            "/record/id",
                        );
                    }
                    return finish(f, references, checks);
                }
                if let Some(id) = id {
                    manifests.insert(id.to_owned(), (repo.to_string_lossy().into_owned(), h));
                }
            }
            None => {
                for c in categories() {
                    f.incomplete.insert(c);
                }
                f.items.extend(hf.items);
                // CLREF-01: a target whose manifest is unprocessable (an
                // unknown `schemaVersion`) is named by its `record.id`.
                if let crate::common::Loaded::Ok(h, _) =
                    crate::common::load_yaml(&repo.join("history.yaml"))
                {
                    if let Some(id) = h["record"]["id"].as_str().filter(|id| !id.is_empty()) {
                        unprocessable.insert(id.to_owned());
                    }
                }
            }
        }
    }
    // CLREF-01 still reports each known mark if the registry is unavailable.
    let reg = reg.or_else(|| {
        if !checks.contains(&CLAUSE) {
            return None;
        }
        f.incomplete.extend(categories());
        f.items.extend(std::mem::take(&mut scratch.items));
        Some(registry::Registry {
            space: space
                .filter(|s| crate::common::valid_registration_space(s))
                .unwrap_or_default()
                .to_owned(),
            ..Default::default()
        })
    });
    let Some(reg) = reg else {
        for c in categories() {
            f.incomplete.insert(c);
        }
        f.items.extend(scratch.items);
        return finish(f, references, checks);
    };
    for c in [RES, CON, TIME, DISPLAY] {
        f.applicable.insert(c);
    }
    // CORE-05: L4 reads the registry and every repository together.
    let mut versions = crate::common::combination::Versions {
        registry: reg.versions.clone(),
        ..Default::default()
    };
    let mut unread = Vec::new();
    for (path, h) in manifests.values() {
        match crate::repository::versions(Path::new(path), h) {
            Ok(v) => versions.extend(&v),
            Err(e) => unread.push(format!("{path}: {e}")),
        }
    }
    let why = if unread.is_empty() {
        versions.misfit()
    } else {
        Some(unread.join("; "))
    };
    // CORE-05 from common/v1alpha3 on: when the inputs fit no one combination,
    // the combination is decided per Record, if a Record has one of these
    // common versions (11 or later) or none has any (a registry of mixed
    // versions among others).
    // - A Record that fits none is unprocessable alone: its own judgments are
    //   left undetermined and the others go on, reading it neither as a
    //   counterpart nor as a target.
    // - The earlier common versions do not decide per Record, so a Record of
    //   their combinations is judged only when every input fits the same one.
    //   Its own judgments are unprocessable, but it has a combination, so the
    //   others read it as a counterpart and as a target.
    let mut misfits = Vec::new();
    let mut unjudged = std::collections::BTreeSet::new();
    // The common version of the diagnostics of a Record judged by its own
    // combination (11 or later). With one combination of all inputs, every Record
    // is judged by the common version of that combination.
    let mut commons: BTreeMap<String, &'static str> = BTreeMap::new();
    let why = match why {
        Some(why) if unread.is_empty() => {
            let mut per_record = Vec::new();
            for (id, (path, h)) in &manifests {
                let Ok(mut v) = crate::repository::versions(Path::new(path), h) else {
                    per_record.clear();
                    break;
                };
                v.registry.clone_from(&reg.versions);
                per_record.push((id.clone(), v.record_common()));
            }
            if per_record.iter().any(|(_, c)| c.is_some_and(since_v3))
                || (!per_record.is_empty() && per_record.iter().all(|(_, c)| c.is_none()))
            {
                for (id, common) in per_record {
                    match common {
                        None => misfits.push(id),
                        Some(common) if since_v3(common) => {
                            commons.insert(id, common);
                        }
                        Some(_) => {
                            unjudged.insert(id);
                        }
                    }
                }
                None
            } else {
                Some(why)
            }
        }
        why => why,
    };
    if why.is_none() && commons.is_empty() && misfits.is_empty() && unjudged.is_empty() {
        if let Some(common) = versions.record_common().filter(|c| since_v3(c)) {
            for id in manifests.keys() {
                commons.insert(id.clone(), common);
            }
        }
    }
    for id in &misfits {
        unprocessable.insert(id.clone());
        if let Some((path, h)) = manifests.remove(id) {
            for c in categories() {
                f.incomplete.insert(c);
            }
            if let Some(c) = categories().next() {
                f.unprocessable(
                    c,
                    crate::common::Diagnostic::error(
                        "CORE-05",
                        crate::repository::rules_common(Path::new(&path), &h)
                            .unwrap_or(crate::common::combination::COMMON_V3),
                        format!(
                            "the files of Record {id} ({path}) fit no combination of the CORE-05 table"
                        ),
                    ),
                );
            }
        }
    }
    for id in &unjudged {
        // One reason per category asked for.
        for c in categories().filter(|c| checks.contains(c)) {
            f.incomplete.insert(c);
            f.note(
                c,
                Class::Undetermined,
                "CORE-05",
                COMMON,
                format!(
                    "Record {id} is of a combination of an earlier common version, which is judged only when all inputs fit it"
                ),
                &format!("{}/history.yaml", manifests[id].0),
                "",
            );
        }
    }
    if let Some(why) = why {
        for c in categories() {
            f.incomplete.insert(c);
            f.note(
                c,
                Class::Undetermined,
                "CORE-05",
                COMMON,
                why.clone(),
                "",
                "",
            );
        }
        return finish(f, references, checks);
    }
    let mut packages = clause::Packages::new();
    if checks.contains(&CLAUSE) {
        clause::load(&manifests, &mut packages);
    }
    let reasons = std::cell::RefCell::default();
    let mut per_record = Vec::new();
    for (this, (path, h)) in &manifests {
        if crate::cancellation::checkpoint() {
            break;
        }
        if unjudged.contains(this) {
            continue;
        }
        let mut local = Findings::default();
        local.applicable.extend([RES, CON, TIME, DISPLAY]);
        let subject = Subject {
            reg: &reg,
            manifests: &manifests,
            this,
            file: format!("{path}/history.yaml"),
            h,
            common: commons.get(this.as_str()).copied().unwrap_or(COMMON),
            unprocessable: &unprocessable,
            reasons: &reasons,
        };
        subject.endpoints(&mut local, &mut references);
        subject.total_revision_origins(&mut local);
        subject.same_as(&mut local, &mut references);
        if checks.contains(&DISPLAY) {
            display_numbers(&reg, subject.common, Path::new(path), h, &mut local);
        }
        let clauses = if checks.contains(&CLAUSE) {
            subject.clauses(&packages, &mut local)
        } else {
            Vec::new()
        };
        local
            .items
            .retain(|(c, _)| checks.contains(c) || !checks.contains(&CLAUSE));
        per_record.push((this, path, local, clauses));
    }
    let mut cross = Findings::default();
    if !checks.contains(&CLAUSE) || checks.contains(&TIME) {
        promulgated_consistency(&reg, &manifests, &commons, &mut cross);
    }
    let mut records = Vec::new();
    for (id, path, mut local, clauses) in per_record {
        local.items.extend(
            cross
                .items
                .iter()
                .filter(|(_, d)| {
                    d.location
                        .as_ref()
                        .is_some_and(|l| l["file"] == format!("{path}/history.yaml"))
                })
                .cloned(),
        );
        if !clauses.is_empty() {
            f.applicable.insert(CLAUSE);
        }
        f.incomplete.extend(local.incomplete.iter().copied());
        f.items.extend(local.items.iter().cloned());
        let mut report = local.into_report(checks);
        report.clause_references = clauses;
        report.target.insert("repository".into(), json!(path));
        records.push((id.clone(), report));
    }
    let mut report = finish(f, references, checks);
    report
        .target
        .insert("repository".into(), json!(registry_dir.to_string_lossy()));
    report.clause_references = records
        .iter()
        .flat_map(|(_, r)| r.clause_references.iter().cloned())
        .collect();
    report.records = records;
    report
}

/// XREF-05 reads only the declared revisions' own default package paths.
fn display_numbers(
    reg: &registry::Registry,
    common: &str,
    repo: &Path,
    history: &Value,
    f: &mut Findings,
) {
    let Some(id) = resolved_id(reg, common, &history["record"]) else {
        f.incomplete.insert(DISPLAY);
        return;
    };
    let Some(record) = reg.records.get(&id) else {
        return;
    };
    let Some(claim) = list(&record["numbers"])
        .iter()
        .find(|n| n["decision"] == "adopted")
    else {
        return;
    };
    if claim["state"] == "conflicting" {
        return;
    }
    let Ok(mut paths) = crate::common::documents::DocumentPaths::new(&repo.join("history.yaml"))
    else {
        f.incomplete.insert(DISPLAY);
        return;
    };
    let mut budget =
        crate::common::budget::ReadBudget::new(128 * 1024 * 1024, crate::common::MAX_FILE_BYTES);
    for revision in list(&history["revisions"]) {
        if crate::cancellation::checkpoint() {
            break;
        }
        if !matches!(
            revision["text"]["status"].as_str(),
            Some("complete" | "partial")
        ) {
            continue;
        }
        let Some(id) = revision["id"].as_str() else {
            continue;
        };
        if id.len() != 8
            || !id
                .bytes()
                .all(|b| b"0123456789abcdefghjkmnpqrstvwxyz".contains(&b))
        {
            f.incomplete.insert(DISPLAY);
            continue;
        }
        let path = format!("versions/{id}/law.yaml");
        let manifest = paths
            .resolve_yaml(&path)
            .ok()
            .and_then(|p| budget.read_file(&p).ok().flatten())
            .and_then(|bytes| crate::common::strict_text(bytes).ok())
            .and_then(|text| crate::common::yaml::parse(&text).ok());
        let Some(manifest) = manifest.filter(|m| {
            m["schemaVersion"]
                .as_str()
                .and_then(crate::v1alpha2::Version::parse)
                .is_some()
        }) else {
            f.note(
                DISPLAY,
                Class::Undetermined,
                "XREF-05",
                common,
                "package could not be read for display comparison",
                &path,
                "/law/number",
            );
            continue;
        };
        let number = &manifest["law"]["number"];
        let matches = match claim["state"].as_str() {
            Some("exists" | "illegible") => {
                number == &claim["raw"]
                    || claim["structured"]["period"]["raw"]
                        .as_str()
                        .zip(claim["raw"].as_str())
                        .is_some_and(|(period, raw)| {
                            number.as_str() == Some(format!("{period}{raw}").as_str())
                        })
            }
            Some("nonexistent" | "unknown") => number.is_null(),
            _ => continue,
        };
        if !matches {
            f.note(
                DISPLAY,
                Class::Warning,
                "XREF-05",
                common,
                "law.number differs from the adopted number claim",
                &path,
                "/law/number",
            );
        }
    }
}

/// XREF-06 groups by the resolved origin and compares only across Records.
fn promulgated_consistency(
    reg: &registry::Registry,
    manifests: &BTreeMap<String, (String, Value)>,
    commons: &BTreeMap<String, &'static str>,
    f: &mut Findings,
) {
    use crate::common::time::Date;
    use std::collections::BTreeSet;
    let mut groups: BTreeMap<String, BTreeMap<&str, BTreeSet<Option<Date>>>> = BTreeMap::new();
    for (record, (_, history)) in manifests {
        for relation in list(&history["relations"]) {
            if relation["status"] == "retracted" || !relation["promulgated"].is_object() {
                continue;
            }
            let common = commons.get(record).copied().unwrap_or(COMMON);
            let Some(origin) = resolved_id(reg, common, &relation["from"]) else {
                continue;
            };
            groups
                .entry(origin)
                .or_default()
                .entry(record)
                .or_default()
                .insert(fixed_day(&relation["promulgated"]));
        }
    }
    for (origin, records) in groups {
        if records.len() < 2 {
            continue;
        }
        for record in records.keys() {
            let file = format!("{}/history.yaml", manifests[*record].0);
            let common = commons.get(*record).copied().unwrap_or(COMMON);
            if records.values().any(|days| days.contains(&None)) {
                f.note(
                    TIME,
                    Class::Undetermined,
                    "XREF-06",
                    common,
                    format!("promulgation of {origin} is not fixed in all Records"),
                    &file,
                    "/relations",
                );
            }
            let fixed_records = records
                .values()
                .filter(|days| days.iter().any(Option::is_some))
                .count();
            let days: BTreeSet<Date> = records
                .values()
                .flat_map(|days| days.iter().flatten().copied())
                .collect();
            if fixed_records >= 2 && days.len() > 1 {
                f.error(
                    TIME,
                    "XREF-06",
                    common,
                    format!("promulgation of {origin} differs across Records"),
                    &file,
                    "/relations",
                );
            }
        }
    }
}

/// One history manifest under the L4 checks, and what it is checked against.
struct Subject<'a> {
    reg: &'a registry::Registry,
    /// Histories by Record ID: repository path and manifest.
    manifests: &'a BTreeMap<String, (String, Value)>,
    /// Record ID of this manifest.
    this: &'a str,
    /// Path of this manifest, for diagnostics.
    file: String,
    h: &'a Value,
    /// The common version of the rules this Record is judged by (CORE-05).
    common: &'static str,
    /// Records whose files a clause reference does not read (CORE-05).
    unprocessable: &'a std::collections::BTreeSet<String>,
    /// The packages whose CORE-05 reason has been reported, once each.
    reasons: &'a std::cell::RefCell<std::collections::BTreeSet<(String, String)>>,
}

impl Subject<'_> {
    /// A `references` entry of the report for a reference from this Record.
    fn reference(&self, target: &str, result: &str) -> Value {
        let mut value = json!({"target": target, "result": result});
        if !self.reg.space.is_empty() {
            value["from"] = json!(format!("loj:{}/{}", self.reg.space, self.this));
        }
        value
    }

    /// XREF-01: this Record and the endpoints of its relations are registered.
    fn endpoints(&self, f: &mut Findings, references: &mut Vec<(Check, Value)>) {
        let (reg, file, h) = (self.reg, &self.file, self.h);
        let mut endpoints = Vec::new();
        for (i, r) in list(&h["relations"]).iter().enumerate() {
            let confirmed = r["status"] == "active" && r["verification"]["state"] == "confirmed";
            endpoints.push((format!("/relations/{i}/from"), &r["from"], confirmed));
            endpoints.push(("/record".into(), &h["record"], confirmed));
        }
        for (i, r) in list(&h["revisions"]).iter().enumerate() {
            if r["totallyRevises"].is_object() {
                endpoints.push((
                    format!("/revisions/{i}/totallyRevises/record"),
                    &r["totallyRevises"]["record"],
                    true,
                ));
            }
        }
        let mut points = Vec::new();
        crate::repository::history::time_points(h, String::new(), &mut points);
        for (ptr, point) in points {
            if let Some(record) = point.pointer("/determinedBy/record") {
                endpoints.push((format!("{ptr}/determinedBy/record"), record, false));
            }
        }
        // TIME-08: the law that replaced an earlier term, and the one that
        // determined it, are read as `determinedBy` is.
        for (ptr, item) in crate::repository::history::previous_terms(h) {
            for path in ["changedBy/record", "time/determinedBy/record"] {
                if let Some(record) = item.pointer(&format!("/{path}")) {
                    endpoints.push((format!("{ptr}/{path}"), record, false));
                }
            }
        }
        for (ptr, rref, confirmed) in endpoints {
            let res = reg.resolve_in(rref, self.common);
            if let Some(target) = reg.target(rref) {
                let mut reference = self.reference(&target, res.as_str());
                if let Resolution::Candidates(values) = &res {
                    reference["candidates"] = serde_json::json!(values);
                }
                references.push((RES, reference));
            } else {
                f.note(
                    RES,
                    Class::Undetermined,
                    "XREF-01",
                    self.common,
                    "registration space is needed to serialize the reference",
                    file,
                    &ptr,
                );
            }
            match res {
                Resolution::Resolved(_) => {}
                Resolution::Candidates(_) => {
                    f.incomplete.insert(RES);
                    f.note(
                        RES,
                        Class::Undetermined,
                        "XREF-01",
                        self.common,
                        format!("{rref} resolves to split Record candidates"),
                        file,
                        &ptr,
                    );
                }
                Resolution::NotFetched(why) => {
                    f.incomplete.insert(RES);
                    f.note(
                        RES,
                        Class::Undetermined,
                        "XREF-01",
                        self.common,
                        format!("{rref} not fetched: {why}"),
                        file,
                        &ptr,
                    );
                }
                Resolution::NonexistentConfirmed => {
                    if confirmed {
                        f.error(
                            RES,
                            "XREF-01",
                            self.common,
                            format!("confirmed relation refers to {rref} confirmed nonexistent"),
                            file,
                            &ptr,
                        );
                    }
                }
            }
        }
    }

    /// The history of the Record that `record` refers to. When it cannot be
    /// examined, relationConsistency is incomplete; a history that was not
    /// given is noted at `ptr`.
    fn counterpart(&self, record: &Value, ptr: &str, f: &mut Findings) -> Option<(String, &Value)> {
        let Some(id) = resolved_id(self.reg, self.common, record) else {
            f.incomplete.insert(CON);
            return None;
        };
        let Some((_, other)) = self.manifests.get(&id) else {
            f.incomplete.insert(CON);
            f.note(
                CON,
                Class::Undetermined,
                "XREF-02",
                self.common,
                format!("history of {id} not given"),
                &self.file,
                ptr,
            );
            return None;
        };
        Some((id, other))
    }

    /// XREF-02: a totalRevision origin names a totallyRevises relation, from
    /// this Record, in the history of the Record it revises.
    fn total_revision_origins(&self, f: &mut Findings) {
        for (i, v) in list(&self.h["revisions"]).iter().enumerate() {
            if v["origin"] != "totalRevision" {
                continue;
            }
            let ptr = format!("/revisions/{i}/totallyRevises");
            let Some((old, other)) = self.counterpart(&v["totallyRevises"]["record"], &ptr, f)
            else {
                continue;
            };
            let rel = list(&other["relations"])
                .iter()
                .find(|r| r["id"] == v["totallyRevises"]["relation"]);
            let own = resolved_id(self.reg, self.common, &self.h["record"]);
            if rel.is_some_and(|r| resolved_id(self.reg, self.common, &r["from"]).is_none())
                || own.is_none()
            {
                f.note(
                    CON,
                    Class::Undetermined,
                    "XREF-02",
                    self.common,
                    "relation endpoint is not fetched",
                    &self.file,
                    &ptr,
                );
                continue;
            }
            let ok = rel.is_some_and(|r| {
                r["type"] == "totallyRevises"
                    && r["status"] == "active"
                    && resolved_id(self.reg, self.common, &r["from"]) == own
            });
            if !ok {
                f.error(
                    CON,
                    "XREF-02",
                    self.common,
                    format!(
                        "{old} has no totallyRevises relation {} from {}",
                        v["totallyRevises"]["relation"], self.this
                    ),
                    &self.file,
                    &ptr,
                );
            }
        }
    }

    /// XREF-03: sameAs points to a Revision with the same time.
    fn same_as(&self, f: &mut Findings, references: &mut Vec<(Check, Value)>) {
        let (reg, file) = (self.reg, &self.file);
        let mut tps = Vec::new();
        crate::repository::history::time_points(self.h, String::new(), &mut tps);
        for (ptr, tp) in tps {
            let s = &tp["sameAs"];
            // TIME-08: only the current term is compared with other times.
            if !s.is_object() || ptr.contains("/previousTerms/") {
                continue;
            }
            let rev = s["revision"].as_str().unwrap_or("");
            let reference_target = reg
                .target(&s["record"])
                .map(|target| format!("{target}/{rev}"));
            if reference_target.is_none() {
                f.note(
                    TIME,
                    Class::Undetermined,
                    "XREF-03",
                    self.common,
                    "registration space is needed to serialize the reference",
                    file,
                    &ptr,
                );
            }
            let target = reference_target
                .as_deref()
                .unwrap_or("reference without a registration space");
            let other = match reg.resolve_in(&s["record"], self.common) {
                Resolution::Resolved(id) => self.manifests.get(&id),
                _ => None,
            };
            let Some((_, other)) = other else {
                if reference_target.is_some() {
                    references.push((TIME, self.reference(target, "notFetched")));
                }
                f.incomplete.insert(TIME);
                f.note(
                    TIME,
                    Class::Undetermined,
                    "XREF-03",
                    self.common,
                    format!("{target} not fetched"),
                    file,
                    &ptr,
                );
                continue;
            };
            let Some(r) = list(&other["revisions"]).iter().find(|r| r["id"] == rev) else {
                if reference_target.is_some() {
                    references.push((TIME, self.reference(target, "nonexistentConfirmed")));
                }
                f.error(
                    TIME,
                    "XREF-03",
                    self.common,
                    format!("{target}: no such revision"),
                    file,
                    &ptr,
                );
                continue;
            };
            if reference_target.is_some() {
                references.push((TIME, self.reference(target, "resolved")));
            }
            match (fixed_day(tp), fixed_day(&r["effective"])) {
                (Some(a), Some(b)) if a != b => f.error(
                    TIME,
                    "XREF-03",
                    self.common,
                    format!(
                        "{} differs from {target} effective {}",
                        a.to_iso(),
                        b.to_iso()
                    ),
                    file,
                    &ptr,
                ),
                (Some(_), Some(_)) => {}
                _ => f.note(
                    TIME,
                    Class::Undetermined,
                    "XREF-03",
                    self.common,
                    format!("{target}: not both fixed dates"),
                    file,
                    &ptr,
                ),
            }
        }
    }
}

/// The Record `r` resolves to under the rules of `common` (VAL-03).
fn resolved_id(reg: &registry::Registry, common: &str, r: &Value) -> Option<String> {
    match reg.resolve_in(r, common) {
        Resolution::Resolved(id) => Some(id),
        _ => None,
    }
}

fn finish(f: Findings, references: Vec<(Check, Value)>, checks: &[Check]) -> Report {
    let mut seen = Vec::new();
    for (c, r) in references {
        if checks.contains(&c) && !seen.contains(&r) {
            seen.push(r);
        }
    }
    let mut report = f.into_report(checks);
    report.references = seen;
    report
}
