//! Change check between two commits of a law repository (CHG-02, CHG-03,
//! CHG-04 of common/v1alpha1; common/v1alpha3 splits CHG-06 to CHG-09 out of
//! CHG-02 and CHG-03), reported apart from the conformance levels.
use crate::checks::RepositoryKind;
use crate::common::findings::Findings;
use crate::common::{Check, Class, Report, COMMON};
use crate::git::{Bundle, GitError};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

const CH: Check = Check::CHANGE;
mod migration;
mod policy;
mod snapshots;
use policy::{declared_change, reviewed};
use snapshots::{load_snapshot, Snapshot};
pub(crate) use snapshots::{snapshot, Ast};

/// Implementation limits of one change check (VAL-04): past either, the check
/// ends as incomplete rather than running for as long as the input allows.
struct Limits {
    /// The most commits checked.
    commits: usize,
    /// The longest the check runs, measured before each commit: the commit
    /// being checked when it passes finishes first (each git command has its
    /// own timeout).
    duration: Duration,
    /// The time since the check started (a parameter so tests can let the
    /// limit pass between two commits).
    elapsed: fn(Instant) -> Duration,
}

const LIMITS: Limits = Limits {
    commits: 10_000,
    duration: Duration::from_secs(3600),
    elapsed: |start| start.elapsed(),
};
/// End the check as incomplete (VAL-04), with `why` as the reason. The note
/// carries CHG-02 of common/v1alpha1, the rule of the change check as a whole,
/// whichever step (commit resolution, range, message) could not be completed:
/// the spec gives no rule of its own for an undetermined change check, and the
/// check ends before the combination of any commit is known, so none of the
/// requirements common/v1alpha3 split out of CHG-02 and CHG-03 (CHG-06..09)
/// is cited.
fn undetermined(mut f: Findings, target: Map<String, Value>, why: String) -> Report {
    f.incomplete.insert(CH);
    f.note(CH, Class::Undetermined, "CHG-02", COMMON, why, "", "");
    let mut r = f.into_report(&[CH]);
    r.target = target;
    r
}

/// The change check (CHG-02, CHG-03) of the commits after `base` up to `head`,
/// or, without `base`, of every commit reachable from `head` from the first
/// commit on; a commit without a parent is compared with no record before it.
#[cfg(test)]
fn check(bundle: &Path, base: Option<&str>, head: &str) -> Report {
    check_repository(bundle, base, head, None, RepositoryKind::Law)
}

/// Check commits using the explicitly selected repository layout.
///
/// `legacy_boundary` is the legacy boundary of a law repository whose canonical
/// branch starts on a commit of the legacy repository (CHG-03): it and its
/// ancestors are legacy commits, not checked, and a canonical commit whose
/// parent is one of them is checked as a first commit, against no record
/// before it. It is an input of the caller and never inferred from the files
/// or the commit messages. A boundary that is not in the bundle, is `head`
/// itself, is not reachable from `head`, or is given for a registry
/// repository fails CHG-03 without any commit being checked, as does a `base`
/// that is not in the bundle, is `head` itself or is not reachable from it.
pub fn check_repository(
    bundle: &Path,
    base: Option<&str>,
    head: &str,
    legacy_boundary: Option<&str>,
    repository: RepositoryKind,
) -> Report {
    let mut f = Findings::default();
    let mut report = Report::default();
    let b = match Bundle::open(bundle) {
        Ok(b) => b,
        Err(e) => {
            f.incomplete.insert(CH);
            f.note(
                CH,
                Class::Undetermined,
                "CHG-02",
                COMMON,
                e.to_string(),
                &bundle.to_string_lossy(),
                "",
            );
            let mut r = f.into_report(&[CH]);
            r.target
                .insert("repository".into(), json!(bundle.to_string_lossy()));
            return r;
        }
    };
    report
        .target
        .insert("repository".into(), json!(bundle.to_string_lossy()));
    let range = Range {
        base,
        head,
        legacy_boundary,
    };
    let mut compared_v3 = false;
    let mut r = check_bundle(&b, f, report, &range, repository, &LIMITS, &mut compared_v3);
    record_range(&mut r, &range, compared_v3);
    r
}

/// VAL-03 (from common/v1alpha3 on): a change check records the `base` and the legacy
/// boundary it was given, as `base` and `legacyBoundary` of `target`, next to
/// `commit` (its `head`). Only a report of those versions has them: the
/// `target` of the common/v1alpha1 and v1alpha2 report schemas holds no
/// other field. The report is of such a version on the same condition as
/// its diagnostics: a commit was compared under its rules (a history
/// manifest of loj-history/v1alpha2 or later on either side, see
/// `Change::common`), or a diagnostic cites it (a migration, a `base` that
/// fails CHG-03). A
/// value is recorded as given, and only when given and nonempty.
fn record_range(report: &mut Report, range: &Range, compared_v3: bool) {
    let v3 = compared_v3
        || report
            .diagnostics
            .iter()
            .any(|d| crate::common::combination::since_v3(&d.schema_version));
    if !v3 {
        return;
    }
    for (key, value) in [
        ("base", range.base),
        ("legacyBoundary", range.legacy_boundary),
    ] {
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            report.target.entry(key).or_insert_with(|| json!(value));
        }
    }
}

/// The commits a change check covers, as given by the caller.
struct Range<'a> {
    base: Option<&'a str>,
    head: &'a str,
    legacy_boundary: Option<&'a str>,
}

/// Why a given `base` does not meet the conditions of CHG-03 (a commit in the
/// bundle, reachable from `head`, and not `head` itself), or `None` when it
/// does. `base` is the resolved commit (`None` when it is not in the bundle).
fn base_problem(b: &Bundle, base: Option<&str>, head: &str) -> Result<Option<String>, GitError> {
    let Some(base) = base else {
        return Ok(Some("base is not a commit in the bundle".into()));
    };
    Ok(if base == head {
        Some(format!("base {base} is head itself"))
    } else if !b.is_ancestor(base, head)? {
        Some(format!("base {base} is not reachable from head"))
    } else {
        None
    })
}

/// The common version of the CHG-07 findings on an unsuitable `base`: that of
/// the tree of `head`, but at least common/v1alpha3, which introduced the rule
/// (an unsuitable legacy boundary was already one of common/v1alpha1, CHG-03,
/// and keeps that version).
fn base_common(b: &Bundle, head: &str, repository: RepositoryKind) -> &'static str {
    Some(own_common(b, head, repository))
        .filter(|common| crate::common::combination::since_v3(common))
        .unwrap_or(migration::COMMON)
}

/// The rule of a requirement that common/v1alpha3 split out of CHG-02 and
/// CHG-03 (CHG-06 to CHG-09): `v3` under the rules of `common`, else `earlier`.
pub(super) fn split_rule(common: &str, v3: &'static str, earlier: &'static str) -> &'static str {
    if crate::common::combination::since_v3(common) {
        v3
    } else {
        earlier
    }
}

/// The common version of the rules of a commit that is not compared (a merge
/// commit, a first commit declaring another kind): that of its own tree
/// (`policy::common_of`), or common/v1alpha1 when the tree cannot be read.
/// Its tree is not checked, so a refused tree is not noted here.
fn own_common(b: &Bundle, commit: &str, repository: RepositoryKind) -> &'static str {
    match snapshots::read_snapshot(b, commit, repository, crate::git::Links::List) {
        Ok(after) => policy::common_of(&Snapshot::default(), &after),
        Err(_) => COMMON,
    }
}

/// Why a given legacy boundary does not meet the conditions of CHG-03, or
/// `None` when it does. `boundary` is the resolved commit (`None` when it is
/// not in the bundle) and `head` the resolved head commit.
fn boundary_problem(
    b: &Bundle,
    boundary: Option<&str>,
    head: &str,
    repository: RepositoryKind,
) -> Result<Option<String>, GitError> {
    if repository == RepositoryKind::Registry {
        return Ok(Some(
            "a legacy boundary is not given for a registry repository".into(),
        ));
    }
    let Some(boundary) = boundary else {
        return Ok(Some(
            "the legacy boundary is not a commit in the bundle".into(),
        ));
    };
    Ok(if boundary == head {
        Some(format!("the legacy boundary {boundary} is head itself"))
    } else if !b.is_ancestor(boundary, head)? {
        Some(format!(
            "the legacy boundary {boundary} is not reachable from head"
        ))
    } else {
        None
    })
}

/// The change check on an opened bundle. A git failure is never reported as a
/// finding about the data: it ends the check as incomplete with its reason
/// (VAL-04) at the first failure, so a broken git is not noted (or waited for)
/// once per commit. A tree refused for its content (an unsafe name, the input
/// budget) is noted for that commit and the check goes on.
fn check_bundle(
    b: &Bundle,
    mut f: Findings,
    mut report: Report,
    range: &Range,
    repository: RepositoryKind,
    limits: &Limits,
    compared_v3: &mut bool,
) -> Report {
    let start = Instant::now();
    let base = match range.base.map(|base| b.commit(base)).transpose() {
        Ok(base) => base,
        Err(e) => return undetermined(f, report.target, e.to_string()),
    };
    let head = match b.commit(range.head) {
        Ok(Some(head)) => head,
        Ok(None) => {
            let why = "head commit is not in the bundle".into();
            return undetermined(f, report.target, why);
        }
        Err(e) => return undetermined(f, report.target, e.to_string()),
    };
    report.target.insert("commit".into(), json!(head));
    f.applicable.insert(CH);
    let boundary = match range.legacy_boundary.map(|c| b.commit(c)).transpose() {
        Ok(boundary) => boundary,
        Err(e) => return undetermined(f, report.target, e.to_string()),
    };
    // CHG-07 (CHG-03 before common/v1alpha3): with a boundary or a `base`
    // that does not meet its conditions,
    // the range of commits (and which are legacy commits) is unknown, so no
    // commit is checked and the check fails. Every such input is reported.
    let mut range_problems = Vec::new();
    if let Some(base) = &base {
        match base_problem(b, base.as_deref(), &head) {
            Ok(Some(problem)) => {
                let common = base_common(b, &head, repository);
                range_problems.push((problem, common, "CHG-07", "base"));
            }
            Ok(None) => {}
            Err(e) => return undetermined(f, report.target, e.to_string()),
        }
    }
    if let Some(boundary) = &boundary {
        match boundary_problem(b, boundary.as_deref(), &head, repository) {
            Ok(Some(problem)) => {
                range_problems.push((problem, COMMON, "CHG-03", "legacy boundary"));
            }
            Ok(None) => {}
            Err(e) => return undetermined(f, report.target, e.to_string()),
        }
    }
    if !range_problems.is_empty() {
        for (problem, common, rule, at) in range_problems {
            f.error(CH, rule, common, problem, at, "");
        }
        let mut r = f.into_report(&[CH]);
        r.target = report.target;
        return r;
    }
    let base = base.flatten();
    let boundary = boundary.flatten();
    // The legacy commits are those reached from the boundary, so excluding it
    // leaves the canonical commits. A `base` among the legacy commits excludes
    // no more than the boundary does: the check starts from the first commit.
    let exclude: Vec<&str> = base.iter().chain(&boundary).map(String::as_str).collect();
    let commits = match b.range(&exclude, &head, limits.commits) {
        Ok(Some(c)) => c,
        // Past the limit, no commit is checked: a check of only some commits
        // would say nothing about the rest.
        Ok(None) => {
            let why = format!("more than {} commits to check", limits.commits);
            return undetermined(f, report.target, why);
        }
        Err(e) => return undetermined(f, report.target, e.to_string()),
    };
    // A refused tree is cached as `None`, so it is exported and noted only once
    // even when the commit is both a parent and a child in the range.
    let mut cache: BTreeMap<String, Option<Snapshot>> = BTreeMap::new();
    // Commits whose unusable history manifest has been noted, once each.
    let mut noted: BTreeSet<String> = BTreeSet::new();
    // How many commits of the list compare with each commit as their parent:
    // a snapshot is dropped from the cache after its last such comparison, so
    // a check of the whole history does not keep every snapshot in memory.
    let mut uses: BTreeMap<String, usize> = BTreeMap::new();
    let initial = match first_commits(b, &commits, boundary.as_deref()) {
        Ok(initial) => initial,
        Err(e) => return undetermined(f, report.target, e.to_string()),
    };
    for (commit, parents) in &commits {
        if let [parent] = parents.as_slice() {
            if !initial.contains(commit) {
                *uses.entry(parent.clone()).or_default() += 1;
            }
        }
    }
    for (commit, parents) in commits {
        let first = initial.contains(&commit);
        if crate::cancellation::checkpoint() {
            return undetermined(f, report.target, GitError::Cancelled.to_string());
        }
        if (limits.elapsed)(start) >= limits.duration {
            let why = format!(
                "the change check ran longer than {} s",
                limits.duration.as_secs()
            );
            return undetermined(f, report.target, why);
        }
        let last_use = match parents.as_slice() {
            [parent] if !first => uses.get_mut(parent).is_some_and(|n| {
                *n -= 1;
                *n == 0
            }),
            _ => false,
        };
        'commit: {
            let at = format!("commit {commit}");
            if parents.len() > 1 {
                // CHG-06 (CHG-03 before common/v1alpha3).
                let common = own_common(b, &commit, repository);
                f.error(
                    CH,
                    split_rule(common, "CHG-06", "CHG-03"),
                    common,
                    "merge commits are not permitted",
                    &at,
                    "",
                );
                break 'commit;
            }
            let message = match b.message(&commit) {
                Ok(Some(m)) => m,
                Ok(None) => {
                    f.error(
                        CH,
                        "CHG-03",
                        COMMON,
                        format!("{commit}: the commit message is not UTF-8"),
                        &at,
                        "",
                    );
                    // Without a readable message the change kind is unknown, so the
                    // commit's trees are not compared (as for a missing LoJ-Change).
                    break 'commit;
                }
                Err(e) => return undetermined(f, report.target, format!("{commit}: {e}")),
            };
            let Some((kind, declared)) = declared_change(&commit, &at, &message, &mut f) else {
                break 'commit;
            };
            let parent = parents.first().filter(|_| !first);
            let (layout, first_kind) = match repository {
                RepositoryKind::Law => ("law", "revisionAdd"),
                RepositoryKind::Registry => ("registry", "metadata"),
            };
            if first && kind != first_kind {
                // CHG-06 (CHG-03 before common/v1alpha3).
                let common = own_common(b, &commit, repository);
                f.error(
                    CH,
                    split_rule(common, "CHG-06", "CHG-03"),
                    common,
                    format!("first {layout} commit must declare {first_kind}"),
                    &at,
                    "",
                );
                break 'commit;
            }
            let change = Change {
                initial: first,
                commit: &commit,
                at: &at,
                kind: &kind,
                declared: &declared,
                reviewed: reviewed(&message),
                common: COMMON,
            };
            for c in parent.into_iter().chain(std::iter::once(&commit)) {
                if let Err(why) = load_snapshot(b, c, repository, &change, &mut cache, &mut f) {
                    return undetermined(f, report.target, why);
                }
            }
            let empty = Snapshot::default();
            let before = match parent {
                Some(parent) => match cache.get(parent) {
                    Some(Some(snapshot)) => snapshot,
                    _ => break 'commit,
                },
                None => &empty,
            };
            let Some(Some(after)) = cache.get(&commit) else {
                break 'commit;
            };
            let change = Change {
                common: policy::common_of(before, after),
                ..change
            };
            *compared_v3 |= crate::common::combination::since_v3(change.common);
            change.check_snapshots(
                parent.map(String::as_str),
                before,
                after,
                &mut noted,
                &mut f,
            );
        }
        if last_use {
            cache.remove(&parents[0]);
        }
        // A commit that no later commit compares with (the head, or one whose
        // child is a merge commit) is not needed again either.
        if !uses.contains_key(&commit) {
            cache.remove(&commit);
        }
    }
    let mut r = f.into_report(&[CH]);
    r.target = report.target;
    r
}

/// The commits of the list that are first commits, compared with no record
/// before them (CHG-02, CHG-03): those without a parent and, with a legacy
/// boundary, those whose one parent is a legacy commit (the boundary or one of
/// its ancestors). A legacy commit has no record, so its tree is never
/// compared. A canonical commit on a legacy commit other than the boundary
/// cannot be the only start of the canonical branch (the boundary is reachable
/// from `head`), so a merge commit joining it is reported in any case. Merge
/// commits are not compared at all, so they are never first commits.
fn first_commits(
    b: &Bundle,
    commits: &[crate::git::CommitParents],
    boundary: Option<&str>,
) -> Result<BTreeSet<String>, GitError> {
    let listed: BTreeSet<&str> = commits.iter().map(|(c, _)| c.as_str()).collect();
    let mut legacy: BTreeMap<&str, bool> = BTreeMap::new();
    let mut first = BTreeSet::new();
    for (commit, parents) in commits {
        let is_first = match (parents.as_slice(), boundary) {
            ([], _) => true,
            // A listed parent is canonical: the legacy commits are excluded.
            ([parent], Some(boundary)) if !listed.contains(parent.as_str()) => {
                match legacy.get(parent.as_str()) {
                    Some(known) => *known,
                    None => {
                        let known = b.is_ancestor(parent, boundary)?;
                        legacy.insert(parent, known);
                        known
                    }
                }
            }
            _ => false,
        };
        if is_first {
            first.insert(commit.clone());
        }
    }
    Ok(first)
}

/// One commit of the range and the change it declares.
struct Change<'a> {
    initial: bool,
    commit: &'a str,
    /// Location of its diagnostics.
    at: &'a str,
    /// `LoJ-Change`, one of the supported change kinds.
    kind: &'a str,
    /// `LoJ-Revisions`.
    declared: &'a [String],
    reviewed: bool,
    /// The common version of the diagnostics of the commit: common/v1alpha3
    /// when either side reads a history manifest of loj-history/v1alpha2
    /// (combination 13), else common/v1alpha1. `migration` has its own.
    common: &'static str,
}

#[cfg(test)]
mod tests;
