//! One law repository: L0..L2 of every version package, L3 historyStructure
//! and evidence (VAL-05). Each result is judged independently (VAL-02).
mod collation;
pub(crate) mod glyphs;
pub(crate) mod history;
mod k0_only;
const SM: Check = Check::SOURCE_MATCH;
pub(crate) const HISTORY_V2: &str = "loj-history/v1alpha2";
pub(crate) const HISTORY_V3: &str = "loj-history/v1alpha3";
pub(crate) const GLYPHS_V3: &str = "loj-glyphs/v1alpha3";

use crate::common::findings::Findings;
use crate::common::{load_yaml, Check, Class, Loaded, Report, ResultValue};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const HISTORY: &str = "loj-history/v1alpha1";
pub const GLYPHS: &str = "loj-glyphs/v1alpha1";
pub const GLYPHS_V2: &str = "loj-glyphs/v1alpha2";
pub(crate) const HS: Check = Check::HISTORY_STRUCTURE;
pub(crate) const EVIDENCE: Check = Check::EVIDENCE;

/// The version of a history manifest, when this checker processes it.
pub(crate) fn history_version(h: &Value) -> Option<&'static str> {
    [HISTORY, HISTORY_V2, HISTORY_V3]
        .into_iter()
        .find(|v| h["schemaVersion"] == *v)
}

/// Whether the rules that loj-history/v1alpha2 introduced apply to the
/// manifest: interval comparison, conditions of application, collation
/// records, ruby notes.
pub(crate) fn since_v2(h: &Value) -> bool {
    matches!(history_version(h), Some(HISTORY_V2 | HISTORY_V3))
}

/// CORE-05: the common version, from common/v1alpha3 on, whose rules judge the
/// files of a Record, or `None` when an earlier one does. It is that of the
/// Record's combination. Files that fit no combination still tell it when one
/// of them is of a version that goes with a single common version: the
/// history manifest (v1alpha2 or v1alpha3) or a loj/v1alpha5 package.
pub(crate) fn rules_common(repo: &Path, h: &Value) -> Option<&'static str> {
    use crate::common::combination::{since_v3, COMMON_V3, COMMON_V4};
    let versions = versions(repo, h).unwrap_or_default();
    if let Some(common) = versions.record_common() {
        return Some(common).filter(|c| since_v3(c));
    }
    match history_version(h) {
        Some(HISTORY_V3) => Some(COMMON_V4),
        _ if versions.loj.contains(crate::v1alpha2::SCHEMA_VERSION_V5) => Some(COMMON_V4),
        Some(HISTORY_V2) => Some(COMMON_V3),
        _ => None,
    }
}

/// CORE-05: the versions of the files of a law repository: the history
/// manifest, every version package, every glyph-notes file and the rebuild
/// report. A file that cannot be read, or whose version is unknown, is left
/// out: its own check reports it as unprocessable. The version of a file that
/// violates CORE-03 is the one its `schemaVersion` line gives (VAL-04). Paths are resolved as the
/// checks resolve them, so nothing outside the repository is read.
///
/// `Err` when the versions cannot all be gathered (the repository paths
/// cannot be resolved, or the run was cancelled): a partial set could fit a
/// combination the whole repository does not, so the caller must not judge.
pub(crate) fn versions(
    repo: &Path,
    h: &Value,
) -> Result<crate::common::combination::Versions, String> {
    let mut v = crate::common::combination::Versions::default();
    v.history.extend(history_version(h));
    let mut paths = crate::common::documents::DocumentPaths::new(&repo.join("history.yaml"))
        .map_err(|e| format!("repository paths cannot be resolved: {e}"))?;
    let mut read = |name: &str, kind: &str| match paths.resolve_yaml(name) {
        Ok(path) if path.is_file() => load_yaml(&path).version(kind),
        _ => None,
    };
    for r in history::list(&h["revisions"]) {
        if crate::cancellation::checkpoint() {
            return Err("cancelled before every file version was read".into());
        }
        let Some(id) = r["id"].as_str().filter(|id| history::valid_revision_id(id)) else {
            continue;
        };
        if matches!(r["text"]["status"].as_str(), Some("complete" | "partial")) {
            v.loj.extend(read(&history::package_path(r), "loj/"));
        }
        v.glyphs
            .extend(read(&format!("versions/{id}/glyphs.yaml"), "loj-glyphs/"));
    }
    v.rebuild.extend(read(crate::rebuild::FILE, "loj-rebuild/"));
    Ok(v)
}

/// CORE-05 / VAL-04: when the versions of a repository are not a combination
/// of the table, the checks that read it as a whole are unprocessable: each is
/// incomplete with one diagnostic, and none of them is run.
fn unprocessable_combination(repo: &Path, h: &Value, checks: &[Check], f: &mut Findings) -> bool {
    let why = match versions(repo, h) {
        Ok(v) => match v.misfit() {
            Some(why) => why,
            None => return false,
        },
        Err(why) => why,
    };
    // Violations found while loading the packages (HIST-02) are not reported
    // either: an unprocessable check is never failed (VAL-04). Findings that
    // explain why an input was unprocessable stay.
    f.items
        .retain(|(c, d)| !matches!(*c, HS | EVIDENCE | Check::REBUILD) || !Findings::violation(d));
    for c in [HS, EVIDENCE, Check::REBUILD, SM] {
        if checks.contains(&c) {
            f.applicable.insert(c);
            f.incomplete.insert(c);
            if c == Check::REBUILD {
                if let Some(d) = crate::rebuild::unprocessable_combination(repo, &why) {
                    f.unprocessable(c, d);
                    continue;
                }
            }
            f.note(
                c,
                Class::Undetermined,
                "CORE-05",
                crate::common::COMMON,
                why.clone(),
                "history.yaml",
                "",
            );
        }
    }
    true
}

/// Whether the Record's combination has a published common version
/// (common/v1alpha1 or v1alpha2). Those say nothing of L0..L2 of a law
/// repository beyond its packages one by one, so there a revision without a
/// readable `law.yaml` stays out of the results, and L2 does not apply. A
/// Record that fits no row is not one of theirs.
fn published_common(repo: &Path, h: &Value) -> bool {
    versions(repo, h).is_ok_and(|v| {
        v.record_common()
            .is_some_and(|c| !crate::common::combination::since_v3(c))
    })
}

/// VAL-04: whether L0..L2 are unprocessable because `history.yaml` gives no
/// list of revisions: it cannot be read, its version is unknown, it violates
/// CORE-03, or `revisions` is missing, no array or empty. The reason is HIST-01, no
/// violation; the packages under `versions/` say nothing of what is missing.
/// Call it right after [`load_history`], whose finding tells the version. The
/// published combinations do not decide this and are left as they are.
fn unlisted_revisions(
    repo: &Path,
    h: Option<&Value>,
    checks: &[Check],
    level: Check,
    f: &mut Findings,
) -> bool {
    if h.is_some_and(|h| !history::list(&h["revisions"]).is_empty()) {
        return false;
    }
    // The violation of CORE-03, if that is why there is no document.
    let violation = match h {
        None => f.items.iter().find(|(_, d)| Findings::violation(d)),
        Some(_) => None,
    }
    .map(|(_, d)| (d.schema_version.clone(), d.message.clone()));
    let version = match (h, &violation) {
        (Some(h), _) => h["schemaVersion"].as_str().map(str::to_owned),
        (None, v) => v.as_ref().map(|(version, _)| version.clone()),
    };
    if published_common(repo, &json!({ "schemaVersion": version })) {
        return false;
    }
    // Otherwise the version is unknown and `load_history` gave the reason.
    if let Some(version) = version {
        // The history structure reports the violation; the package levels on
        // their own give the reason alone.
        if !checks
            .iter()
            .any(|c| !matches!(*c, Check::L0 | Check::L1 | Check::L2))
        {
            f.items.clear();
        }
        let why = violation.map_or(
            "revisions is missing, not an array or empty".into(),
            |(_, m)| m,
        );
        f.unprocessable(
            level,
            crate::common::Diagnostic::error(
                "HIST-01",
                &version,
                format!("history.yaml gives no list of revisions: {why}"),
            )
            .at_pointer("history.yaml", ""),
        );
    }
    true
}

/// VAL-04: the package of one element of `revisions` as L0..L2 see it: its
/// revision ID, `None` when it has no text, or why it cannot be told whether
/// there is a package or where it is. Its `status` does not matter. An ID that
/// is missing or malformed names no path that may be opened: it could lead out
/// of the repository.
fn package_id(r: &Value) -> Result<Option<&str>, &'static str> {
    match r["text"]["status"].as_str() {
        Some("complete" | "partial") => r["id"]
            .as_str()
            .filter(|id| history::valid_revision_id(id))
            .map(Some)
            .ok_or("it has no well-formed revision ID"),
        Some("absent") => Ok(None),
        _ => Err("its text.status is missing or unknown"),
    }
}

/// Read `history.yaml`. `None` with an incomplete/fail finding on error.
pub(crate) fn load_history(repo: &Path, f: &mut Findings) -> Option<Value> {
    let newest = crate::common::combination::newest().history;
    match load_yaml(&repo.join("history.yaml")) {
        Loaded::Unreadable(e) => {
            f.unprocessable(
                HS,
                crate::common::Diagnostic::error(
                    "HIST-01",
                    // VAL-04: the newest history version, as for an unknown
                    // one below.
                    newest,
                    format!("history.yaml unreadable: {e}"),
                )
                .at_pointer("history.yaml", ""),
            );
            f.incomplete.insert(HS);
            f.incomplete.insert(EVIDENCE);
            None
        }
        Loaded::Invalid(e, version) => {
            f.error(HS, "HIST-01", version, e, "history.yaml", "");
            f.incomplete.insert(EVIDENCE);
            None
        }
        Loaded::Ok(v, _) if history_version(&v).is_none() => {
            // VAL-04: unknown versions are unprocessable (incomplete), not read as this one.
            f.push(
                HS,
                // VAL-04: the newest history version of the combinations of
                // the newest common version, as the file's own version cannot
                // be read.
                crate::common::Diagnostic::error("HIST-01", newest, "unsupported schemaVersion")
                    .with_code(&format!("{newest}/unsupported-version"))
                    .at_pointer("history.yaml", "/schemaVersion"),
            );
            f.incomplete.insert(HS);
            f.incomplete.insert(EVIDENCE);
            None
        }
        Loaded::Ok(v, _) => Some(v),
    }
}

/// Run the selected checks over a repository directory.
pub(crate) fn check_with_fetch(
    repo: &Path,
    checks: &[Check],
    fetch: Option<crate::checks::Fetch<'_>>,
) -> Report {
    let mut f = Findings::default();
    let mut report = Report::default();
    report
        .target
        .insert("repository".into(), json!(repo.to_string_lossy()));
    let wants = |c: Check| checks.contains(&c);
    let l3 = wants(HS) || wants(EVIDENCE);
    let h = load_history(repo, &mut f);
    // L0..L2 of each version package with text, and the ASTs for evidence.
    let mut budget = crate::common::budget::ReadBudget::new(
        crate::v1alpha2::MAX_TOTAL_BYTES,
        crate::common::MAX_FILE_BYTES,
    );
    let mut asts: HashMap<String, Option<Value>> = HashMap::new();
    let mut package_results: Vec<(Check, ResultValue)> = Vec::new();
    let empty = Vec::new();
    let revisions = h
        .as_ref()
        .and_then(|h| h["revisions"].as_array())
        .unwrap_or(&empty)
        .clone();
    let mut paths = crate::common::documents::DocumentPaths::new(&repo.join("history.yaml")).ok();
    let record = h.as_ref().map(|h| h["record"]["id"].clone());
    let selected: Vec<Check> = [Check::L0, Check::L1, Check::L2]
        .into_iter()
        .filter(|c| wants(*c))
        .collect();
    let common_v3 = h.as_ref().filter(|h| !published_common(repo, h));
    // VAL-04: the version of a package whose own one cannot be read.
    let fallback = {
        let common = h
            .as_ref()
            .and_then(|h| versions(repo, h).ok()?.record_common());
        crate::common::combination::newest_with(common).loj
    };
    let by_revision = !selected.is_empty() && common_v3.is_some();
    // The findings of a package belong to a level that is selected, if any.
    let level = selected.first().copied().unwrap_or(Check::L1);
    if !selected.is_empty() && unlisted_revisions(repo, h.as_ref(), checks, level, &mut f) {
        package_results.extend(selected.iter().map(|c| (*c, ResultValue::Incomplete)));
    }
    let mut seen = HashSet::new();
    for (i, r) in revisions.iter().enumerate() {
        if crate::cancellation::checkpoint() {
            break;
        }
        let id = match package_id(r) {
            Ok(Some(id)) => id,
            Ok(None) => continue,
            // Unprocessable, not left out; the other packages are still
            // judged. The history structure reports the element itself.
            Err(why) => {
                if let Some(h) = common_v3.filter(|_| by_revision) {
                    package_results.extend(selected.iter().map(|c| (*c, ResultValue::Incomplete)));
                    f.unprocessable(
                        level,
                        crate::common::Diagnostic::error(
                            "HIST-01",
                            history_version(h).unwrap_or(HISTORY),
                            format!("the package of a revision cannot be told: {why}"),
                        )
                        .at_pointer("history.yaml", &format!("/revisions/{i}")),
                    );
                }
                continue;
            }
        };
        let path = history::package_path(r);
        let first = seen.insert(id.to_owned());
        let resolved = match paths.as_mut() {
            Some(paths) => paths.resolve_yaml(&path).map_err(|e| e.message),
            None => Err("repository paths cannot be resolved".into()),
        };
        let full = match resolved {
            Ok(full) => full,
            Err(why) => {
                f.incomplete.insert(HS);
                f.incomplete.insert(EVIDENCE);
                // VAL-04: a revision without a `law.yaml` that can be read is
                // unprocessable, not left out. (A repeated revision ID names
                // the same package.)
                if by_revision && first {
                    package_results.extend(selected.iter().map(|c| (*c, ResultValue::Incomplete)));
                    let mut d = crate::common::Diagnostic::error(
                        "BASIC-01",
                        fallback,
                        format!("the package of a revision cannot be read: {why}"),
                    )
                    .at("law.yaml", Some((0, 0)));
                    d.revision = Some(id.to_owned());
                    f.unprocessable(level, d);
                }
                continue;
            }
        };
        // HIST-02: law.id is the Record ID (read without requiring L1).
        if let (Loaded::Ok(m, _), Some(rid)) = (load_yaml(&full), &record) {
            if m["law"]["id"].is_string() && m["law"]["id"] != *rid {
                f.error(
                    HS,
                    "HIST-02",
                    HISTORY,
                    format!(
                        "{path}: law.id {} is not the Record ID {rid}",
                        m["law"]["id"]
                    ),
                    "history.yaml",
                    &format!("/revisions/{i}"),
                );
            }
        }
        // L0 and L1 are always run: L3 reads the ASTs.
        let mut levels = vec![Check::L0, Check::L1];
        if wants(Check::L2) && by_revision {
            levels.push(Check::L2);
        }
        let version = crate::v1alpha2::Version::parse(fallback)
            .unwrap_or_else(crate::v1alpha2::newest_version);
        let pkg = if wants(SM) {
            crate::v1alpha2::check_with_budget(&full, &levels, version, &mut budget)
        } else {
            crate::v1alpha2::check_with_fallback(&full, &levels, version)
        };
        for c in levels {
            if let Some(v) = pkg.report.result(c) {
                package_results.push((c, v));
            }
        }
        let prefix = Path::new(&path)
            .parent()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        for mut d in pkg.report.diagnostics {
            // VAL-04 (common/v1alpha3): the revision tells the packages apart
            // and the path stays relative to `law.yaml` (SRC-01). The reports
            // of the published common versions have no `revision`, so there
            // the path is that in the repository.
            if common_v3.is_some() {
                d.revision = Some(id.to_owned());
            } else if let Some(l) = d.location.as_mut() {
                for key in ["path", "file"] {
                    if let Some(p) = l[key].as_str() {
                        l[key] = json!(format!("{prefix}/{p}"));
                    }
                }
            }
            f.push(level, d);
        }
        // REF-07: every mark is reported, with its revision (VAL-04).
        for mut entry in pkg.report.node_references {
            entry["revision"] = json!(id);
            report.node_references.push(entry);
        }
        asts.insert(id.to_owned(), pkg.ast);
    }
    for c in [Check::L0, Check::L1, Check::L2] {
        let r = package_results
            .iter()
            .filter(|(k, _)| *k == c)
            .fold(ResultValue::NotApplicable, |acc, (_, v)| acc.worst(*v));
        report.set(c, r);
    }
    // CORE-05: L3 and the rebuild check read the repository as a whole.
    let unprocessable = (l3 || wants(SM) || wants(Check::REBUILD))
        && h.as_ref()
            .is_some_and(|h| unprocessable_combination(repo, h, checks, &mut f));
    if let Some(h) = h.as_ref().filter(|_| !unprocessable) {
        if wants(SM) {
            report.source_match = Some(collation::check(repo, h, &asts, fetch, budget, &mut f));
        }
        if l3 {
            history::check(h, repo, &mut f);
            let sources = glyphs::source_kinds(&h["sources"]);
            for r in &revisions {
                if crate::cancellation::checkpoint() {
                    break;
                }
                let Some(id) = r["id"].as_str() else { continue };
                if !matches!(r["text"]["status"].as_str(), Some("complete" | "partial")) {
                    continue;
                }
                // HIST-08: the file is the one of the revision's own path. A
                // missing one is unreadable input when `glyphNotes` names it
                // (VAL-04), whatever the package is; any other `glyphNotes`
                // is not followed. No path is made from a malformed ID: it
                // could lead out of the repository.
                let notes = format!("versions/{id}/glyphs.yaml");
                let well_formed = history::valid_revision_id(id);
                let missing = !well_formed || history::missing(&repo.join(&notes));
                if missing && r["text"]["glyphNotes"] == notes.as_str() {
                    let why = if well_formed {
                        format!("{notes} does not exist")
                    } else {
                        format!("{notes} is not read: the revision ID is malformed")
                    };
                    glyphs::unreadable(&notes, why, &mut f);
                    continue;
                }
                let Some(ast) = asts.get(id) else { continue };
                glyphs::check(
                    repo,
                    id,
                    (!missing).then_some(notes.as_str()),
                    ast.as_ref(),
                    &sources,
                    h,
                    &mut f,
                );
            }
            scope_nodes(h, &asts, common_v3.is_some(), &mut f);
            row_key_reuse(h, &asts, &mut f);
        }
    }
    if wants(SM) && h.is_none() {
        f.incomplete.insert(SM);
    }
    if wants(SM) {
        f.items.retain(|(c, _)| wants(*c) || h.is_none());
    }
    if wants(Check::REBUILD) && !unprocessable {
        crate::rebuild::check(repo, h.as_ref(), &asts, &mut f);
    }
    // CORE-05 (from common/v1alpha3 on): the common rules of a Record are judged
    // and reported under the common version of its combination, whichever
    // common version its kinds' texts cite.
    if let Some((h, common)) = h.as_ref().and_then(|h| Some((h, rules_common(repo, h)?))) {
        // The later history versions retain the earlier rules. The source
        // match is written with common/v1alpha3, which introduced it.
        let manifest = history_version(h).filter(|_| since_v2(h));
        for (c, d) in &mut f.items {
            let version = match (*c, d.schema_version.as_str()) {
                (HS | EVIDENCE, HISTORY) => manifest.unwrap_or(HISTORY),
                (HS | EVIDENCE, crate::common::COMMON) => common,
                (HS | EVIDENCE | SM, collation::COMMON) => common,
                (SM, crate::common::COMMON) if common != collation::COMMON => common,
                _ => continue,
            };
            d.code = d.code.replacen(&d.schema_version, version, 1);
            d.schema_version = version.into();
        }
    }
    let mut out = Report::default();
    for c in [HS, EVIDENCE, Check::REBUILD, SM] {
        out.set(c, f.result(c));
    }
    for (c, r) in out.results {
        report.set(c, r);
    }
    for c in checks {
        if report.result(*c).is_none() {
            report.set(*c, ResultValue::NotApplicable);
        }
    }
    report.select(checks);
    report.diagnostics = f.items.into_iter().map(|(_, d)| d).collect();
    if let Some(id) = record.and_then(|id| id.as_str().map(str::to_owned)) {
        report.records.push((id, report.clone()));
    }
    report
}

/// HIST-13: branch-local row lifetimes; skipped revisions do not delete rows.
fn row_key_reuse(h: &Value, asts: &HashMap<String, Option<Value>>, f: &mut Findings) {
    fn rows(ast: &Value) -> HashSet<String> {
        let mut found = HashSet::new();
        let mut pending = vec![&ast["root"]];
        while let Some(node) = pending.pop() {
            if node["kind"] == "Row" {
                if let Some(id) = node["id"].as_str() {
                    found.insert(id.to_owned());
                }
            }
            pending.extend(history::list(&node["content"]));
        }
        found
    }
    enum Visit {
        Enter(usize),
        Exit(Vec<(String, Option<bool>)>),
    }
    let revisions = history::list(&h["revisions"]);
    let indices: HashMap<&str, usize> = revisions
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r["id"].as_str().map(|id| (id, i)))
        .collect();
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut stack = Vec::new();
    for (i, revision) in revisions.iter().enumerate() {
        if let Some(parent) = revision["basedOn"].as_str().and_then(|id| indices.get(id)) {
            children.entry(*parent).or_default().push(i);
        } else {
            stack.push(Visit::Enter(i));
        }
    }
    let mut seen = HashSet::new();
    // true = present at the previous comparable revision; false = deleted.
    let mut state: HashMap<String, bool> = HashMap::new();
    while let Some(visit) = stack.pop() {
        if crate::cancellation::checkpoint() {
            break;
        }
        let i = match visit {
            Visit::Exit(changes) => {
                for (key, old) in changes.into_iter().rev() {
                    if let Some(old) = old {
                        state.insert(key, old);
                    } else {
                        state.remove(&key);
                    }
                }
                continue;
            }
            Visit::Enter(i) => i,
        };
        if !seen.insert(i) {
            continue;
        }
        let revision = &revisions[i];
        let mut changes = Vec::new();
        if revision["status"] == "active" && revision["text"]["status"] == "complete" {
            if let Some(Some(ast)) = revision["id"].as_str().and_then(|id| asts.get(id)) {
                let keys = rows(ast);
                for (key, present) in &mut state {
                    if *present && !keys.contains(key) {
                        changes.push((key.clone(), Some(true)));
                        *present = false;
                    }
                }
                for key in keys {
                    if state.get(&key) == Some(&false) {
                        f.error(
                            HS,
                            "HIST-13",
                            HISTORY,
                            format!("deleted table row key reused: {key}"),
                            "history.yaml",
                            &format!("/revisions/{i}"),
                        );
                    }
                    if state.get(&key) != Some(&true) {
                        changes.push((key.clone(), state.insert(key, true)));
                    }
                }
            }
        }
        stack.push(Visit::Exit(changes));
        if let Some(children) = children.get(&i) {
            stack.extend(children.iter().rev().map(|i| Visit::Enter(*i)));
        }
    }
}

/// A Scope whose `nodes` are node IDs of the package of a revision.
struct RevisionScope<'a> {
    scope: &'a Value,
    /// Where its diagnostics point.
    pointer: String,
    /// A Scope of `text.gaps`, which can name a figure by the number of the
    /// provision that has it.
    gap: bool,
}

/// TYPE-07/08: the Scopes of the package of revision `i`: those of the
/// revision's `basis`; from loj-history/v1alpha2 on the `scope` and the
/// `provisions` of its conditions of application (HIST-07), whatever the
/// basis; and with common/v1alpha3 (`draft`) those of the `gaps` and the
/// `variances` of its text (HIST-08). Results under the published common
/// versions do not change.
fn revision_scopes<'a>(
    h: &'a Value,
    i: usize,
    r: &'a Value,
    draft: bool,
) -> Vec<RevisionScope<'a>> {
    let found = |scope, pointer| RevisionScope {
        scope,
        pointer,
        gap: false,
    };
    let mut scopes = Vec::new();
    for b in history::list(&r["basis"]) {
        let Some(rel) = history::list(&h["relations"])
            .iter()
            .find(|x| x["id"] == b["relation"])
        else {
            continue;
        };
        for item in history::list(&b["items"]) {
            if let Some(it) = history::list(&rel["items"])
                .iter()
                .find(|x| x["id"] == *item)
            {
                scopes.push(found(&it["scope"], format!("/revisions/{i}/basis")));
            }
        }
    }
    if since_v2(h) {
        for (j, c) in history::list(&r["applicability"]["conditions"])
            .iter()
            .enumerate()
        {
            let at = format!("/revisions/{i}/applicability/conditions/{j}");
            scopes.push(found(&c["scope"], format!("{at}/scope")));
            for (k, p) in history::list(&c["provisions"]).iter().enumerate() {
                scopes.push(found(p, format!("{at}/provisions/{k}")));
            }
        }
    }
    if draft {
        let at = format!("/revisions/{i}/text");
        for (j, gap) in history::list(&r["text"]["gaps"]).iter().enumerate() {
            scopes.push(RevisionScope {
                scope: gap,
                pointer: format!("{at}/gaps/{j}"),
                gap: true,
            });
        }
        for (j, v) in history::list(&r["text"]["variances"]).iter().enumerate() {
            scopes.push(found(&v["scope"], format!("{at}/variances/{j}/scope")));
        }
    }
    scopes
}

/// TYPE-07: the `nodes` of each Scope exist in the package it points to, and
/// its label is aligned with them.
fn scope_nodes(h: &Value, asts: &HashMap<String, Option<Value>>, draft: bool, f: &mut Findings) {
    for (i, r) in history::list(&h["revisions"]).iter().enumerate() {
        if crate::cancellation::checkpoint() {
            break;
        }
        let id = r["id"].as_str().unwrap_or("");
        // Read once per revision, and only when a Scope has nodes.
        let mut texts = None;
        for found in revision_scopes(h, i, r, draft) {
            let RevisionScope {
                scope,
                pointer,
                gap,
            } = found;
            let Some(nodes) = scope["nodes"].as_array() else {
                continue;
            };
            let Some(Some(ast)) = asts.get(id) else {
                f.note(
                    EVIDENCE,
                    Class::Undetermined,
                    "TYPE-07",
                    if draft {
                        collation::COMMON
                    } else {
                        crate::common::COMMON
                    },
                    format!("scope nodes of revision {id} not checked: no valid AST"),
                    "history.yaml",
                    &format!("/revisions/{i}"),
                );
                continue;
            };
            let ids = texts.get_or_insert_with(|| glyphs::Texts::from_ast(ast));
            // TYPE-07 aligns labels from loj/v1alpha3 on; its diagnostics
            // carry the common version of the combination (CORE-05):
            // common/v1alpha2 for loj/v1alpha3, common/v1alpha3 or later (which
            // replaces it when the findings are reported) for the later ones.
            // Earlier versions only check that nodes exist.
            let aligned = match ast["schemaVersion"].as_str() {
                Some(crate::v1alpha2::SCHEMA_VERSION_V3) => Some("common/v1alpha2"),
                Some(crate::v1alpha2::SCHEMA_VERSION_V4 | crate::v1alpha2::SCHEMA_VERSION_V5) => {
                    Some(collation::COMMON)
                }
                _ => None,
            };
            let common = aligned.unwrap_or(crate::common::COMMON);
            let nodes: Vec<&str> = nodes.iter().filter_map(Value::as_str).collect();
            let mut present = true;
            for n in &nodes {
                if !ids.contains(n) {
                    present = false;
                    f.error(
                        EVIDENCE,
                        "TYPE-07",
                        common,
                        format!("scope node {n} is not in revision {id}"),
                        "history.yaml",
                        &pointer,
                    );
                }
            }
            // The label is aligned with the nodes once they all exist.
            if aligned.is_none() || !present || nodes.is_empty() {
                continue;
            }
            let label = scope["text"].as_str().unwrap_or("");
            let rules = if common == "common/v1alpha2" {
                crate::v1alpha2::ScopeRules::V2
            } else {
                crate::v1alpha2::ScopeRules::V3
            };
            let classes = if gap && rules == crate::v1alpha2::ScopeRules::V3 {
                crate::v1alpha2::align_gap(label, &nodes, &|| ids.ids())
            } else {
                crate::v1alpha2::align_scope(label, &nodes, &|| ids.ids(), rules)
            };
            for class in classes {
                f.note(
                    EVIDENCE,
                    class,
                    "TYPE-07",
                    common,
                    format!(
                        "scope label {label} could not be matched to {}",
                        nodes.join(", ")
                    ),
                    "history.yaml",
                    &pointer,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CORE-05: on an unlisted combination, violations of the checks that
    /// read the whole repository are dropped; findings that explain why an
    /// input was unprocessable are kept.
    #[test]
    fn an_unlisted_combination_keeps_unprocessable_findings_only() {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for entry in std::fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let target = to.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    copy(&entry.path(), &target);
                } else if entry.file_name() == "law.yaml" {
                    let text = std::fs::read_to_string(entry.path()).unwrap();
                    std::fs::write(target, text.replace("loj/v1alpha2", "loj/v1alpha3")).unwrap();
                } else {
                    std::fs::copy(entry.path(), target).unwrap();
                }
            }
        }
        let dir =
            std::env::temp_dir().join(format!("loj-repository-combination-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../vendor/loj-spec/conformance/loj-history/v1alpha1/valid/hist-001/repo"),
            &dir,
        );
        let mut f = Findings::default();
        let h = load_history(&dir, &mut f).unwrap();
        f.error(HS, "HIST-02", HISTORY, "a violation", "history.yaml", "");
        f.unprocessable(
            EVIDENCE,
            crate::common::Diagnostic::error("GLYPH-01", GLYPHS, "unreadable"),
        );
        // A rebuild report with loj/v1alpha3 packages fits no row.
        assert!(unprocessable_combination(&dir, &h, &[HS, EVIDENCE], &mut f));
        let rules: Vec<_> = f.items.iter().map(|(c, d)| (*c, d.rule.as_str())).collect();
        assert_eq!(
            rules,
            [
                (EVIDENCE, "GLYPH-01"),
                (HS, "CORE-05"),
                (EVIDENCE, "CORE-05")
            ]
        );
        assert_eq!(f.result(HS), ResultValue::Incomplete);
        assert_eq!(f.result(EVIDENCE), ResultValue::Incomplete);
        // Without the report, the same versions fit row 3.
        std::fs::remove_file(dir.join("rebuild.yaml")).unwrap();
        assert!(!unprocessable_combination(
            &dir,
            &h,
            &[HS],
            &mut Findings::default()
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn row_lifetimes_follow_branches_and_skip_partial_snapshots() {
        let revision = |id: &str, parent: Option<&str>, status: &str| json!({"id":id,"status":"active","basedOn":parent,"text":{"status":status}});
        let history = json!({"revisions":[revision("a",None,"complete"),revision("b",Some("a"),"complete"),revision("c",Some("b"),"partial"),revision("d",Some("c"),"complete"),revision("e",Some("a"),"complete")]});
        let rows = |present| {
            Some(
                json!({"root":{"kind":"Law","content":if present {vec![json!({"kind":"Row","id":"law/table/1/row/k3v9"})]} else {vec![]}}}),
            )
        };
        let asts = HashMap::from([
            ("a".into(), rows(true)),
            ("b".into(), rows(false)),
            ("c".into(), rows(true)),
            ("d".into(), rows(true)),
            ("e".into(), rows(true)),
        ]);
        let mut f = Findings::default();
        row_key_reuse(&history, &asts, &mut f);
        let findings: Vec<_> = f
            .items
            .iter()
            .filter(|(_, d)| d.rule == "HIST-13")
            .collect();
        assert_eq!(findings.len(), 1);
        assert_eq!(
            findings[0].1.location.as_ref().unwrap()["pointer"],
            "/revisions/3"
        );
    }
}
