//! Change declarations and comparisons of acquired snapshots (CHG-02 through CHG-04).
use super::{Ast, Change, Findings, Snapshot, CH, COMMON};
use crate::common::Class;
use crate::repository::history::list;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

fn indexed(values: &Value) -> BTreeMap<&str, &Value> {
    list(values)
        .iter()
        .filter_map(|v| v["id"].as_str().map(|id| (id, v)))
        .collect()
}

pub(super) fn revision_ids(snapshot: &Snapshot) -> BTreeSet<String> {
    snapshot
        .history
        .as_ref()
        .map(|h| {
            indexed(&h["revisions"])
                .keys()
                .map(|s| (*s).to_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Count entries before indexing revisions by ID, which would hide reuse.
fn revision_counts(h: &Value) -> BTreeMap<&str, usize> {
    let mut counts = BTreeMap::new();
    for id in list(&h["revisions"])
        .iter()
        .filter_map(|r| r["id"].as_str())
    {
        *counts.entry(id).or_default() += 1;
    }
    counts
}

fn retired_id_reuse(change: &Change<'_>, old: &Value, new: &Value, f: &mut Findings) {
    let old_counts = revision_counts(old);
    let new_counts = revision_counts(new);
    for r in list(&old["revisions"]) {
        let Some(id) = r["id"].as_str() else { continue };
        if matches!(r["status"].as_str(), Some("retracted" | "merged" | "split"))
            && old_counts.get(id) == Some(&1)
            && new_counts.get(id).is_some_and(|n| *n > 1)
        {
            f.error(
                CH,
                "REV-01",
                crate::repository::HISTORY,
                format!("retired Revision id reused: {id}"),
                change.at,
                "",
            );
        }
    }
}

fn version_file(path: &str) -> Option<(&str, &str)> {
    path.strip_prefix("versions/")?.split_once('/')
}

/// CHG-01: the canonical data files, from the layouts of HIST-01 (a law
/// repository) and REG-01 (a registry repository). Every other file of the
/// canonical branch (CI configuration, generators, documents) is outside the
/// canonical data and is not subject to any change kind's check.
/// The snapshot loader exports only the files of the selected layout, so a
/// snapshot holds no other file. Fixed-reference resolution reads one too, but
/// never applies change policy.
pub(super) fn canonical(path: &str) -> bool {
    use crate::checks::RepositoryKind;
    RepositoryKind::Law.canonical(path) || RepositoryKind::Registry.canonical(path)
}

/// A file of a snapshot as its Git file mode and its contents: the bytes of
/// a regular file, the object ID of a link or submodule (never read).
fn entry<'a>(s: &'a Snapshot, path: &str) -> Option<(&'a str, &'a [u8])> {
    match (s.files.get(path), s.links.get(path)) {
        (Some(bytes), _) => {
            let mode = if s.executable.contains(path) {
                "100755"
            } else {
                "100644"
            };
            Some((mode, bytes.as_slice()))
        }
        (None, Some((mode, oid))) => Some((mode.as_str(), oid.as_bytes())),
        (None, None) => None,
    }
}

/// CHG-02 `auxiliary`: the canonical data files are identical before and
/// after: none is added, removed or renamed, and each keeps its bytes and its
/// Git file mode. No AST is compared.
/// `files` always lists all canonical data files: a tree whose canonical data
/// is over the input budget is refused as a whole (the check is then
/// incomplete), never truncated.
pub(super) fn auxiliary(
    change: &Change<'_>,
    before: &Snapshot,
    after: &Snapshot,
    f: &mut Findings,
) {
    let paths: BTreeSet<&String> = before
        .files
        .keys()
        .chain(after.files.keys())
        .chain(before.links.keys())
        .chain(after.links.keys())
        .filter(|path| canonical(path))
        .collect();
    for path in paths {
        let problem = match (entry(before, path), entry(after, path)) {
            (None, _) => "adds",
            (_, None) => "removes",
            (Some((m, _)), Some((n, _))) if m != n => "changes the file mode of",
            (Some(a), Some(b)) if a != b => "changes",
            _ => continue,
        };
        change.error(
            f,
            "CHG-02",
            format!("auxiliary {problem} canonical data file {path}"),
        );
    }
}

fn sources(value: &Value, out: &mut BTreeSet<String>) {
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        match value {
            Value::Object(object) => {
                if let Some(source) = object.get("source").and_then(Value::as_str) {
                    out.insert(source.into());
                }
                pending.extend(object.values());
            }
            Value::Array(values) => pending.extend(values),
            _ => {}
        }
    }
}

/// VAL-04: whether the package of revision `id` has no `law.yaml` that could
/// be read (none at its path, or no regular file).
fn manifest_missing(snapshot: &Snapshot, id: &str) -> bool {
    snapshot.packages.get(id).is_some_and(|path| {
        !snapshot.documents.contains_key(path) && !snapshot.invalid.contains_key(path)
    })
}

/// Ambiguous IDs cannot be projected into maps for a change comparison. This
/// is a missing comparison prerequisite, not a duplicate L3 conformance check.
pub(super) fn processable(change: &Change<'_>, snapshot: &Snapshot, f: &mut Findings) -> bool {
    let Some(history) = &snapshot.history else {
        return true;
    };
    for field in ["revisions", "relations", "sources"] {
        let Some(value) = history.get(field) else {
            continue;
        };
        let mut seen = BTreeSet::new();
        let valid = value.as_array().is_some_and(|values| {
            values.iter().all(|v| {
                v["id"]
                    .as_str()
                    .is_some_and(|id| !id.is_empty() && seen.insert(id))
            })
        });
        if !valid {
            f.note(
                CH,
                Class::Undetermined,
                "CHG-02",
                change.common(),
                format!("cannot compare ambiguous or malformed {field} IDs"),
                change.at,
                "",
            );
            return false;
        }
    }
    true
}

fn remove(value: &mut Value, keys: &[&str]) {
    if let Some(object) = value.as_object_mut() {
        for key in keys {
            object.remove(*key);
        }
    }
}

/// What a canonical data file below `versions/` is to the change policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Member {
    /// A file of a version package: its `law.yaml`, or a document that
    /// `law.yaml` lists before or after the commit.
    Package,
    /// A file that a text change updates with its version: the glyph notes
    /// (GLYPH-01) and the collation record (COLL-01).
    Dependent,
    /// Any other canonical data file, including a file in a package directory
    /// that `law.yaml` does not list (MAN-03: not part of the law's input).
    Other,
    /// A file in the directory of a package whose `law.yaml` cannot be read,
    /// so whether it lists the file is unknown.
    Unknown,
}

/// MAN-03 / CHG-02: a version package is its `law.yaml` and the documents
/// that it lists (spec/v1alpha4/01-overview.md, the same in v1alpha2 and
/// v1alpha3). A file is a package file if it is so in the state before or
/// in the state after the commit.
fn member(before: &Snapshot, after: &Snapshot, path: &str) -> Member {
    let Some((id, file)) = version_file(path) else {
        return Member::Other;
    };
    if matches!(file, "glyphs.yaml" | "collation.yaml") {
        return Member::Dependent;
    }
    let mut unknown = false;
    for snapshot in [before, after] {
        let Some(manifest) = snapshot.packages.get(id) else {
            continue;
        };
        if manifest == path {
            return Member::Package;
        }
        let listing = match snapshot.documents.get(manifest) {
            Some(law) => law["documents"].as_array(),
            // An absent law.yaml lists nothing; an unreadable one is unknown.
            None if !snapshot.files.contains_key(manifest) => continue,
            None => None,
        };
        let Some(listing) = listing else {
            unknown = true;
            continue;
        };
        if listing.iter().any(|d| d["path"].as_str() == Some(file)) {
            return Member::Package;
        }
    }
    if unknown {
        Member::Unknown
    } else {
        Member::Other
    }
}

/// CHG-02: whether a commit of this kind may change the canonical data file
/// `path`; `affected` are its declared (or, for `revisionAdd`, added) versions.
/// A file in a package directory that `law.yaml` does not list is neither a
/// package file nor glyph notes, so only `metadata` may change it.
fn may_change(
    change: &Change<'_>,
    affected: &BTreeSet<String>,
    path: &str,
    member: Member,
) -> bool {
    let package = member == Member::Package;
    match change.kind {
        "format" => package,
        "metadata" => !package,
        "correction" | "officialCorrection" | "restoration" | "revisionAdd" | "revisionFix" => {
            match version_file(path) {
                Some((id, _)) => affected.contains(id) && member != Member::Other,
                None if path == "history.yaml" => true,
                None if path == "rebuild.yaml" => {
                    matches!(change.kind, "restoration" | "revisionAdd")
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// CHG-08 (CHG-02 before common/v1alpha3): a canonical data file that the
/// commit adds or changes (by bytes or by mode) has Git file mode `100644`. Files the commit leaves untouched are
/// not checked, so one wrong mode does not fail every later commit; a commit
/// without a parent changes every file. A file may be `100755`, or a symbolic
/// link (`120000`) or submodule (`160000`), which the export lists by mode and
/// object ID without reading them.
/// `executable` and `links` list entries of the tree only, so a removed file
/// is never seen.
pub(super) fn modes(change: &Change<'_>, before: &Snapshot, after: &Snapshot, f: &mut Findings) {
    for (path, entry) in &after.links {
        if canonical(path) && before.links.get(path) != Some(entry) {
            change.error(
                f,
                change.split_rule("CHG-08", "CHG-02"),
                format!(
                    "canonical data file {path} has mode {}, not 100644",
                    entry.0
                ),
            );
        }
    }
    for path in &after.executable {
        if canonical(path)
            && (before.files.get(path) != after.files.get(path)
                || !before.executable.contains(path))
        {
            change.error(
                f,
                change.split_rule("CHG-08", "CHG-02"),
                format!("canonical data file {path} has mode 100755, not 100644"),
            );
        }
    }
}

pub(super) fn check(change: &Change<'_>, before: &Snapshot, after: &Snapshot, f: &mut Findings) {
    let old_ids = revision_ids(before);
    let new_ids = revision_ids(after);
    let affected: BTreeSet<String> = if change.kind == "revisionAdd" {
        new_ids.difference(&old_ids).cloned().collect()
    } else {
        change.declared.iter().cloned().collect()
    };
    if change.kind == "revisionAdd" {
        if let Some(history) = &after.history {
            let by_id: std::collections::HashMap<_, _> =
                indexed(&history["revisions"]).into_iter().collect();
            for (id, r) in &by_id {
                if !affected.contains(*id) {
                    continue;
                }
                if r.get("basedOn").is_some() == r.get("origin").is_some() {
                    change.error(
                        f,
                        "CHG-02",
                        format!("new Revision {id} must declare either origin or basedOn"),
                    );
                }
                if let Some(base) = r["basedOn"].as_str() {
                    crate::repository::history::based_on_order(r, base, &by_id, |message| {
                        change.error(f, "CHG-02", format!("new Revision {id}: {message}"))
                    });
                }
            }
        }
    }
    if change.kind != "revisionAdd"
        && new_ids
            .difference(&old_ids)
            .any(|id| !affected.contains(id))
    {
        change.error(f, "CHG-02", "new Revision was not declared".into());
    }
    if change.kind == "revisionFix"
        && before
            .packages
            .values()
            .any(|path| before.files.contains_key(path) && !after.files.contains_key(path))
    {
        change.error(
            f,
            "CHG-02",
            "revisionFix must retain existing version packages".into(),
        );
    }
    if !old_ids.is_subset(&new_ids) {
        change.error(
            f,
            "CHG-02",
            "Revision records must be retained, including on revert".into(),
        );
    }
    if !matches!(change.kind, "revisionAdd" | "revisionFix") && old_ids != new_ids {
        change.error(
            f,
            "CHG-02",
            "This change kind cannot add or remove Revision identities".into(),
        );
    }
    let changed: BTreeSet<&String> = before
        .files
        .keys()
        .chain(after.files.keys())
        .filter(|path| {
            before.files.get(*path) != after.files.get(*path)
                || before.executable.contains(*path) != after.executable.contains(*path)
        })
        .collect();
    for path in changed {
        if !canonical(path) {
            // CHG-01/CHG-02: files outside the canonical data may change in a
            // commit of any kind and do not affect its check.
            continue;
        }
        let allowed = match member(before, after, path) {
            Member::Unknown => {
                let package = may_change(change, &affected, path, Member::Package);
                let other = may_change(change, &affected, path, Member::Other);
                (package == other).then_some(package)
            }
            member => Some(may_change(change, &affected, path, member)),
        };
        if allowed.is_none() {
            f.note(
                CH,
                Class::Undetermined,
                "CHG-02",
                change.common(),
                format!("cannot tell whether {path} is a file of its version package: law.yaml is unreadable"),
                change.at,
                "",
            );
        } else if allowed == Some(false) {
            change.error(f, "CHG-02", format!("{} cannot change {path}", change.kind));
        }
        // A mode-only change keeps the bytes, so there is nothing new to inspect.
        if path.ends_with(".yaml")
            && before.files.get(path) != after.files.get(path)
            && after.files.contains_key(path)
            && !after.documents.contains_key(path)
        {
            f.note(
                CH,
                Class::Undetermined,
                "CHG-02",
                COMMON,
                format!("cannot inspect changed YAML {path}"),
                change.at,
                "",
            );
        }
    }
    if !change.initial
        && matches!(
            change.kind,
            "correction" | "officialCorrection" | "restoration"
        )
    {
        for id in &affected {
            glyph_positions(change, before, after, id, f);
        }
    }
    if !change.initial
        && matches!(
            change.kind,
            "correction" | "officialCorrection" | "restoration" | "revisionAdd" | "revisionFix"
        )
    {
        history(change, before, after, &affected, f);
        if before.files.get("rebuild.yaml") != after.files.get("rebuild.yaml") {
            mappings(change, before, after, &affected, f);
        }
    }
    if change.kind == "metadata" {
        registry_ids(change, before, after, f);
    }
}

/// The common version of the diagnostics of a commit (see `Change::common`).
pub(super) fn common_of(before: &Snapshot, after: &Snapshot) -> &'static str {
    if [before, after].into_iter().any(reads_v3) {
        super::migration::COMMON
    } else {
        COMMON
    }
}

/// CORE-05: whether the files of `snapshot` are read by the rules of
/// common/v1alpha3: its history manifest is loj-history/v1alpha2
/// (combination 13), or the versions of its files fit a combination of
/// common/v1alpha3 first among the rows processed (11 and 13; a Record with
/// loj/v1alpha4 packages, or with a history manifest alone, takes 11 when it
/// is processed). Without a usable history manifest, or when the versions
/// cannot all be read, the earlier rules apply.
fn reads_v3(snapshot: &Snapshot) -> bool {
    *snapshot.v3.get_or_init(|| {
        snapshot.history.as_ref().is_some_and(|h| {
            h["schemaVersion"] == crate::repository::HISTORY_V2
                || crate::repository::versions(&snapshot.directory, h)
                    .is_ok_and(|v| v.record_common() == Some(super::migration::COMMON))
        })
    })
}

/// The offset a glyph note should have after a change of the string it
/// addresses from `a` to `b` (CHG-02, code points), or `None` when the note
/// overlaps the changed part. `p` is the common prefix and `s` the common
/// suffix of what follows it; a note ending within the prefix keeps its
/// offset, and one starting within the suffix moves by the change of length.
fn shifted(a: &[char], b: &[char], offset: usize, len: usize) -> Option<usize> {
    let p = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let s = a[p..]
        .iter()
        .rev()
        .zip(b[p..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    if offset.checked_add(len)? <= p {
        Some(offset)
    } else if offset >= a.len() - s {
        (offset + b.len()).checked_sub(a.len())
    } else {
        None
    }
}

/// CHG-02: in a correction, official correction or restoration, a glyph note
/// of the declared version that keeps its `id`, `node` and `field` (`text`
/// or `display`), on a node in both versions, outside the changed part of its string, has moved with
/// the text; otherwise a warning. Only when the notes file is
/// loj-glyphs/v1alpha3 before and after (combination 13). Notes the check
/// does not concern, and versions without an AST on either side, are skipped
/// without being undetermined.
fn glyph_positions(
    change: &Change<'_>,
    before: &Snapshot,
    after: &Snapshot,
    id: &str,
    f: &mut Findings,
) {
    use crate::repository::glyphs::{NodeText, Texts};
    let path = format!("versions/{id}/glyphs.yaml");
    let (Some(old), Some(new)) = (before.documents.get(&path), after.documents.get(&path)) else {
        return;
    };
    if [old, new]
        .iter()
        .any(|d| d["schemaVersion"] != crate::repository::GLYPHS_V3)
    {
        return;
    }
    let (Some(Ast::Built(a)), Some(Ast::Built(b))) = (
        before.ast(id, change.common()),
        after.ast(id, change.common()),
    ) else {
        return;
    };
    let (ta, tb) = (Texts::from_ast(a), Texts::from_ast(b));
    fn by_id(doc: &Value) -> BTreeMap<&str, Option<&Value>> {
        let mut notes: BTreeMap<&str, Option<&Value>> = BTreeMap::new();
        for n in list(&doc["notes"]) {
            if let Some(i) = n["id"].as_str() {
                notes.entry(i).and_modify(|v| *v = None).or_insert(Some(n));
            }
        }
        notes
    }
    let (notes_a, notes_b) = (by_id(old), by_id(new));
    for (note_id, n) in notes_a {
        let (Some(n), Some(Some(m))) = (n, notes_b.get(note_id)) else {
            continue;
        };
        // The same index may name another ruby after a change of the rubies.
        if n["node"] != m["node"] || n["field"] != m["field"] || n["field"] == "ruby" {
            continue;
        }
        let Some(node) = n["node"].as_str() else {
            continue;
        };
        let (Some(x), Some(y)) = (ta.get(node), tb.get(node)) else {
            continue;
        };
        let display = n["field"] == "display";
        let pick = |t: &NodeText| -> Vec<char> {
            if display { &t.display } else { &t.own }.chars().collect()
        };
        let (sa, sb) = (pick(x), pick(y));
        let (Some(offset), Some(recorded), Some(moved)) = (
            n["offset"].as_u64().and_then(|o| usize::try_from(o).ok()),
            n["recorded"].as_str(),
            m["offset"].as_u64(),
        ) else {
            continue;
        };
        let Some(expected) = shifted(&sa, &sb, offset, recorded.chars().count()) else {
            continue;
        };
        if u64::try_from(expected).ok() != Some(moved) {
            f.note(
                CH,
                Class::Warning,
                "CHG-02",
                change.common(),
                format!(
                    "{}: glyph note {note_id} of {id} is at offset {moved}, but the change of {node} moves it to {expected}",
                    change.commit
                ),
                change.at,
                "",
            );
        }
    }
}

fn history(
    change: &Change<'_>,
    before: &Snapshot,
    after: &Snapshot,
    affected: &BTreeSet<String>,
    f: &mut Findings,
) {
    if before.history.is_none() && after.history.is_some() && change.kind != "revisionAdd" {
        change.error(
            f,
            "CHG-02",
            "only revisionAdd can introduce a history manifest in a text change".into(),
        );
    }
    let empty = serde_json::json!({});
    let (old, new) = (
        before.history.as_ref().unwrap_or(&empty),
        after.history.as_ref().unwrap_or(&empty),
    );
    let (old_revisions, new_revisions) = (indexed(&old["revisions"]), indexed(&new["revisions"]));
    let mut allowed_sources = BTreeSet::new();
    let mut selected_items: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for h in [old, new] {
        for revision in list(&h["revisions"])
            .iter()
            .filter(|r| r["id"].as_str().is_some_and(|id| affected.contains(id)))
        {
            sources(revision, &mut allowed_sources);
            for basis in list(&revision["basis"]) {
                if let Some(relation) = basis["relation"].as_str() {
                    selected_items.entry(relation.into()).or_default().extend(
                        list(&basis["items"])
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned),
                    );
                }
            }
        }
    }
    for (id, revision) in &old_revisions {
        let Some(next) = new_revisions.get(id) else {
            continue;
        };
        let (mut a, mut b) = ((*revision).clone(), (*next).clone());
        if affected.contains(*id) && change.kind != "revisionAdd" {
            if change.kind == "revisionFix" {
                continue;
            }
            let fields: &[&str] = if change.kind == "restoration" {
                &["status", "gaps", "sources", "glyphCheck", "glyphNotes"]
            } else {
                &["sources", "glyphCheck", "glyphNotes"]
            };
            if let Some(text) = a.get_mut("text") {
                remove(text, fields);
            }
            if let Some(text) = b.get_mut("text") {
                remove(text, fields);
            }
        }
        if a != b {
            change.error(
                f,
                "CHG-02",
                format!("unrelated Revision metadata changed: {id}"),
            );
        }
    }
    if matches!(
        change.kind,
        "correction" | "officialCorrection" | "restoration"
    ) {
        for id in affected {
            let Some(revision) = new_revisions.get(id.as_str()) else {
                change.error(
                    f,
                    "CHG-02",
                    format!("declared Revision does not exist: {id}"),
                );
                continue;
            };
            if list(&revision["text"]["sources"]).is_empty() {
                change.error(
                    f,
                    "CHG-02",
                    format!("declared Revision {id} requires source evidence"),
                );
            }
            if change.kind == "officialCorrection"
                && !list(&revision["text"]["sources"]).iter().any(|e| {
                    list(&new["sources"])
                        .iter()
                        .any(|s| s["id"] == e["source"] && s["kind"] == "officialCorrection")
                })
            {
                change.error(
                    f,
                    "CHG-02",
                    format!("Revision {id} has no official-correction Source"),
                );
            }
            if change.kind == "restoration"
                && old_revisions.get(id.as_str()).is_some_and(|old| {
                    old["text"]["status"] == revision["text"]["status"]
                        && old["text"]["gaps"] == revision["text"]["gaps"]
                })
            {
                change.error(
                    f,
                    "CHG-02",
                    format!("restoration does not update the text status or gaps of {id}"),
                );
            }
        }
    }
    let (old_relations, new_relations) = (indexed(&old["relations"]), indexed(&new["relations"]));
    for id in old_relations
        .keys()
        .chain(new_relations.keys())
        .copied()
        .collect::<BTreeSet<_>>()
    {
        let (a, b) = (old_relations.get(id), new_relations.get(id));
        if a == b {
            continue;
        }
        if a.is_none() && change.kind == "revisionAdd" {
            if let Some(relation) = b {
                sources(relation, &mut allowed_sources);
            }
            continue;
        }
        let permitted = selected_items.get(id);
        if change.kind == "revisionFix"
            && permitted.is_some()
            && b.is_some_and(|r| r["status"] != "retracted")
        {
            for relation in [a, b].into_iter().flatten() {
                sources(relation, &mut allowed_sources);
            }
            continue;
        }
        let project = |relation: Option<&&Value>| {
            let mut value = relation.map_or(Value::Null, |value| (*value).clone());
            if let Some(items) = permitted {
                remove(&mut value, &["evidence"]);
                if let Some(values) = value.get_mut("items").and_then(Value::as_array_mut) {
                    for item in values {
                        if item["id"].as_str().is_some_and(|id| items.contains(id)) {
                            remove(item, &["evidence"]);
                            if let Some(scope) = item.get_mut("scope") {
                                remove(scope, &["nodes"]);
                            }
                        }
                    }
                }
            }
            value
        };
        if change.kind == "revisionAdd" || project(a) != project(b) {
            change.error(
                f,
                "CHG-02",
                format!("unrelated relation metadata changed: {id}"),
            );
        } else {
            for relation in [a, b].into_iter().flatten() {
                sources(relation, &mut allowed_sources);
            }
        }
    }
    let (old_sources, new_sources) = (indexed(&old["sources"]), indexed(&new["sources"]));
    for id in old_sources
        .keys()
        .chain(new_sources.keys())
        .copied()
        .collect::<BTreeSet<_>>()
    {
        if old_sources.get(id) == new_sources.get(id) {
            continue;
        }
        if !allowed_sources.contains(id)
            || (change.kind == "revisionAdd" && old_sources.contains_key(id))
        {
            change.error(f, "CHG-02", format!("unrelated Source changed: {id}"));
        }
    }
    let (mut a, mut b) = (old.clone(), new.clone());
    remove(&mut a, &["revisions", "relations", "sources"]);
    remove(&mut b, &["revisions", "relations", "sources"]);
    if a != b {
        change.error(f, "CHG-02", "unrelated history metadata changed".into());
    }
}

fn mappings(
    change: &Change<'_>,
    before: &Snapshot,
    after: &Snapshot,
    affected: &BTreeSet<String>,
    f: &mut Findings,
) {
    let project = |snapshot: &Snapshot| {
        let mut doc = snapshot
            .documents
            .get("rebuild.yaml")
            .cloned()
            .unwrap_or(Value::Null);
        if let Some(mappings) = doc.get_mut("mappings").and_then(Value::as_array_mut) {
            mappings.retain_mut(|mapping| {
                let Some(revisions) = mapping.get_mut("revisions").and_then(Value::as_array_mut)
                else {
                    return true;
                };
                let had_revisions = !revisions.is_empty();
                revisions.retain(|id| !id.as_str().is_some_and(|id| affected.contains(id)));
                !had_revisions || !revisions.is_empty()
            });
        }
        doc
    };
    if project(before) != project(after) {
        change.error(f, "CHG-02", "unrelated rebuild data changed".into());
    }
}

fn registry_ids(change: &Change<'_>, before: &Snapshot, after: &Snapshot, f: &mut Findings) {
    let mut reserved = BTreeMap::new();
    for (path, record) in &before.documents {
        if !path.starts_with("records/")
            || !matches!(
                record["status"].as_str(),
                Some("merged" | "split" | "withdrawn")
            )
        {
            continue;
        }
        if !after.files.contains_key(path) && !after.documents.contains_key(path) {
            f.error(
                CH,
                "REG-01",
                crate::registry::rule_version(record),
                format!("retired Record file must be retained: {path}"),
                change.at,
                "",
            );
        }
        for id in std::iter::once(&record["id"])
            .chain(list(&record["aliases"]).iter().map(|alias| &alias["id"]))
        {
            if let Some(id) = id.as_str() {
                reserved.insert(id.to_ascii_lowercase(), path);
            }
        }
    }
    for (path, record) in &after.documents {
        if !path.starts_with("records/") {
            continue;
        }
        for id in std::iter::once(&record["id"])
            .chain(list(&record["aliases"]).iter().map(|alias| &alias["id"]))
        {
            if let Some(owner) = id
                .as_str()
                .and_then(|id| reserved.get(&id.to_ascii_lowercase()))
            {
                if *owner != path
                    || !matches!(
                        record["status"].as_str(),
                        Some("merged" | "split" | "withdrawn")
                    )
                {
                    f.error(
                        CH,
                        "RID-05",
                        crate::registry::rule_version(record),
                        format!("retired registry identifier reused in {path}"),
                        change.at,
                        "",
                    );
                }
            }
        }
    }
}

pub(super) const KINDS: &[&str] = &[
    "format",
    "correction",
    "officialCorrection",
    "restoration",
    "metadata",
    "revisionAdd",
    "revisionFix",
    "migration",
    "auxiliary",
];

/// CHG-03: only a wholly valid final paragraph, excluding the first one.
fn trailer_fields(message: &str) -> Vec<(&str, &str)> {
    let mut paragraphs: Vec<Vec<&str>> = Vec::new();
    let mut current = Vec::new();
    for line in message
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
    {
        if line.trim_matches([' ', '\t']).is_empty() {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }
    if paragraphs.len() < 2 {
        return Vec::new();
    }
    let mut fields = Vec::new();
    for line in paragraphs.last().into_iter().flatten() {
        let Some((name, value)) = line.split_once(':') else {
            return Vec::new();
        };
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Vec::new();
        }
        fields.push((name, value.trim_matches([' ', '\t'])));
    }
    fields
}

pub(super) fn trailers(message: &str) -> (Vec<String>, Vec<String>) {
    let fields = trailer_fields(message);
    let kinds = fields
        .iter()
        .filter(|(name, _)| *name == "LoJ-Change")
        .map(|(_, value)| (*value).into())
        .collect();
    let revisions: Vec<String> = fields
        .iter()
        .filter(|(name, _)| *name == "LoJ-Revisions")
        .map(|(_, value)| (*value).into())
        .collect();
    (kinds, revisions)
}

pub(super) fn reviewed(message: &str) -> bool {
    let fields = trailer_fields(message);
    let values: Vec<_> = fields
        .iter()
        .filter(|(name, _)| *name == "LoJ-Reviewed")
        .collect();
    matches!(values.as_slice(), [(_, value)] if !value.is_empty())
}

/// CHG-03: the commit declares exactly one known `LoJ-Change`. Returns the
/// kind and the `LoJ-Revisions`, or `None` when the declarations are invalid
/// and the trees must not be compared. Revision trailer lines are not combined.
pub(super) fn declared_change(
    commit: &str,
    at: &str,
    message: &str,
    f: &mut Findings,
) -> Option<(String, Vec<String>)> {
    let (kinds, revisions) = trailers(message);
    if revisions.len() > 1 {
        f.error(
            CH,
            "CHG-03",
            COMMON,
            format!("{commit} declares more than one LoJ-Revisions"),
            at,
            "",
        );
        return None;
    }
    let problem = match kinds.as_slice() {
        [k] if KINDS.contains(&k.as_str()) => {
            let declared = revisions
                .first()
                .map(|value| value.split(", ").map(str::to_owned).collect())
                .unwrap_or_default();
            return Some((k.clone(), declared));
        }
        [] => format!("{commit} declares no LoJ-Change"),
        [k] => format!("{commit}: unknown change kind {k}"),
        _ => format!("{commit} declares more than one LoJ-Change"),
    };
    f.error(CH, "CHG-03", COMMON, problem, at, "");
    None
}

impl Change<'_> {
    /// The rule version of the change requirements this commit is checked
    /// by: `migration` is defined by common/v1alpha3 (the loj/v1alpha4 AST
    /// mapping table); every other kind keeps common/v1alpha1.
    /// The rule of a requirement that common/v1alpha3 split out of CHG-02
    /// and CHG-03 (CHG-06 to CHG-09): `v3` under its rules, else `earlier`.
    pub(super) fn split_rule(&self, v3: &'static str, earlier: &'static str) -> &'static str {
        super::split_rule(self.common(), v3, earlier)
    }

    pub(super) fn common(&self) -> &'static str {
        if self.kind == "migration" {
            super::migration::COMMON
        } else {
            self.common
        }
    }

    /// The revisions whose AST `snapshot` builds: those the change must
    /// keep, and the declared versions of a text change whose glyph notes are
    /// loj-glyphs/v1alpha3, which are compared by position (CHG-02,
    /// combination 13). The other declared versions build no AST.
    pub(super) fn needs_ast(&self, snapshot: &Snapshot) -> impl Fn(&str) -> bool + '_ {
        let positions: BTreeSet<String> = if matches!(
            self.kind,
            "correction" | "officialCorrection" | "restoration"
        ) {
            self.declared
                .iter()
                .filter(|id| {
                    snapshot
                        .documents
                        .get(&format!("versions/{id}/glyphs.yaml"))
                        .is_some_and(|d| d["schemaVersion"] == crate::repository::GLYPHS_V3)
                })
                .cloned()
                .collect()
        } else {
            BTreeSet::new()
        };
        move |id| self.must_keep(id) || positions.contains(id)
    }

    pub(super) fn error(&self, f: &mut Findings, rule: &str, message: String) {
        f.error(CH, rule, self.common(), message, self.at, "");
    }

    /// Check modes even if a manifest is unusable. Only auxiliary changes can
    /// also compare the canonical files without a usable manifest.
    pub(super) fn check_snapshots(
        &self,
        parent: Option<&str>,
        before: &Snapshot,
        after: &Snapshot,
        noted: &mut BTreeSet<String>,
        f: &mut Findings,
    ) {
        if self.kind != "auxiliary" {
            modes(self, before, after, f);
            let mut usable = true;
            for (commit, snapshot) in parent
                .map(|id| (id, before))
                .into_iter()
                .chain([(self.commit, after)])
            {
                if let Some(error) = &snapshot.manifest_error {
                    usable = false;
                    if noted.insert(commit.to_owned()) {
                        f.incomplete.insert(CH);
                        f.note(
                            CH,
                            Class::Undetermined,
                            "CHG-02",
                            self.common(),
                            format!("{commit}: tree refused: {error}"),
                            self.at,
                            "",
                        );
                    }
                }
            }
            if !usable {
                return;
            }
            // A link or submodule in the canonical data is never read, so a
            // comparison that reads the data cannot be made. Its mode, when
            // the commit adds or changes it, has failed above.
            let mut linked = false;
            for (commit, snapshot) in parent
                .map(|id| (id, before))
                .into_iter()
                .chain([(self.commit, after)])
            {
                for (path, (mode, _)) in snapshot.links.iter().filter(|(p, _)| canonical(p)) {
                    linked = true;
                    f.note(
                        CH,
                        Class::Undetermined,
                        "CHG-02",
                        self.common(),
                        format!(
                            "{commit}: canonical data file {path} has mode {mode} and is not read"
                        ),
                        self.at,
                        "",
                    );
                }
            }
            if linked {
                return;
            }
        }
        self.compare(before, after, f);
    }

    /// CHG-04 / VAL-04: the package of revision `id` in `snapshot` has no
    /// `law.yaml`, or one of a version this checker does not process, so the
    /// judgments that compare its AST are unprocessable. The reason is
    /// reported once per commit and file under BASIC-01, with the newest
    /// version-package version of the combinations of common/v1alpha3, as
    /// the version of the file cannot be read. Whether the package is such a
    /// package; one that violates CORE-03 is, unless its `schemaVersion` line
    /// gives a version this checker processes.
    pub(super) fn unprocessable_package(
        &self,
        snapshot: &Snapshot,
        id: &str,
        f: &mut Findings,
    ) -> bool {
        let missing = manifest_missing(snapshot, id);
        if !missing
            && !matches!(snapshot.ast(id, self.common()), Some(Ast::Unprocessable(_)))
            && !snapshot.packages.get(id).is_some_and(|path| {
                if let Some(version) = snapshot.invalid.get(path) {
                    return version.is_none();
                }
                snapshot.documents.get(path).is_some_and(|law| {
                    law["schemaVersion"]
                        .as_str()
                        .and_then(crate::v1alpha2::Version::parse)
                        .is_none()
                })
            })
        {
            return false;
        }
        let Some(path) = snapshot.packages.get(id) else {
            return false;
        };
        let (why, pointer) = if missing {
            ("does not exist or cannot be read", "")
        } else {
            (
                "has a schemaVersion this checker does not process",
                "/schemaVersion",
            )
        };
        let message = format!("{}: {path} {why}", self.commit);
        if f.items.iter().any(|(_, d)| d.message == message) {
            return true;
        }
        f.unprocessable(
            CH,
            crate::common::Diagnostic::error(
                "BASIC-01",
                crate::v1alpha2::SCHEMA_VERSION_V4,
                message,
            )
            .at_pointer(path, pointer),
        );
        true
    }

    /// CHG-02 / CHG-03 / CHG-04: compare the states before and after the commit.
    pub(super) fn compare(&self, before: &Snapshot, after: &Snapshot, f: &mut Findings) {
        let (commit, kind) = (self.commit, self.kind);
        if kind == "migration" {
            if processable(self, before, f) && processable(self, after, f) {
                self.migration(before, after, f);
            }
            return;
        }
        if kind == "auxiliary" {
            // CHG-02: only the canonical data files are compared, byte for byte
            // and by mode. No AST is built or compared, so a version that cannot
            // build one is not undetermined here (CHG-04).
            auxiliary(self, before, after, f);
            return;
        }
        if kind == "revisionFix" {
            if let (Some(old), Some(new)) = (&before.history, &after.history) {
                retired_id_reuse(self, old, new, f);
            }
        }
        if !processable(self, before, f) || !processable(self, after, f) {
            return;
        }
        self.kept_asts(before, after, f);
        check(self, before, after, f);
        match kind {
            "format" if before.history_bytes != after.history_bytes => self.error(
                f,
                "CHG-02",
                format!("{commit}: format changes history.yaml"),
            ),
            "metadata" if before.packages != after.packages => self.error(
                f,
                "CHG-02",
                format!("{commit}: metadata changes the version packages"),
            ),
            "revisionAdd"
                if !self.initial
                    && revision_ids(after)
                        .iter()
                        .all(|k| revision_ids(before).contains(k)) =>
            {
                self.error(
                    f,
                    "CHG-02",
                    format!("{commit}: revisionAdd adds no version"),
                )
            }
            _ => {}
        }
    }

    /// Whether the AST of revision `id` must stay identical under this change.
    pub(super) fn must_keep(&self, id: &str) -> bool {
        match self.kind {
            "format" | "metadata" | "revisionAdd" => true,
            "auxiliary" => false,
            _ => !self.declared.iter().any(|d| d == id),
        }
    }

    /// CHG-02: the ASTs that the change must keep are identical. CHG-04: an AST
    /// that cannot be built is never compared as equal.
    fn kept_asts(&self, before: &Snapshot, after: &Snapshot, f: &mut Findings) {
        let (commit, kind) = (self.commit, self.kind);
        for id in before.asts.keys() {
            let Some(old) = before.ast(id, self.common()).filter(|_| self.must_keep(id)) else {
                continue;
            };
            match (old, after.ast(id, self.common())) {
                (Ast::Built(a), Some(Ast::Built(b))) => {
                    if a != b {
                        self.error(
                            f,
                            "CHG-02",
                            format!("{commit}: {kind} changes the AST of revision {id}"),
                        );
                    }
                }
                (_, None) => {
                    if kind != "revisionFix" || !self.declared.contains(id) {
                        self.error(
                            f,
                            "CHG-02",
                            format!("{commit}: {kind} removes revision {id}"),
                        );
                    }
                }
                (Ast::Unprocessable(_), _) | (_, Some(Ast::Unprocessable(_))) => {
                    for snapshot in [before, after] {
                        let _ = self.unprocessable_package(snapshot, id, f);
                    }
                }
                (Ast::Unbuildable(e), _) | (_, Some(Ast::Unbuildable(e))) => {
                    let prefix = format!("versions/{id}/");
                    // A file that law.yaml does not list is not a file of the
                    // version (MAN-03); a format commit changing it fails CHG-02.
                    // A file whose listing is unknown is left to the CHG-02
                    // undetermined note, never failed here.
                    let changed = before.files.keys().chain(after.files.keys()).any(|path| {
                        path.starts_with(&prefix)
                            && member(before, after, path) == Member::Package
                            && before.files.get(path) != after.files.get(path)
                    });
                    if kind == "format" && changed && !self.reviewed {
                        self.error(f, "CHG-04", format!("{commit}: format changes uncomparable revision {id} without a review record"));
                    }
                    // The other side may have no law.yaml, for a reason of its own.
                    for snapshot in [before, after] {
                        if manifest_missing(snapshot, id) {
                            let _ = self.unprocessable_package(snapshot, id, f);
                        }
                    }
                    f.incomplete.insert(CH);
                    f.note(
                        CH,
                        Class::Undetermined,
                        "CHG-04",
                        self.common(),
                        format!("{commit}: revision {id} not compared: {e}"),
                        self.at,
                        "",
                    );
                }
                // The package check did not complete: whether the revision can
                // build an AST is unknown, so a format commit is not judged by
                // CHG-04. Without its law.yaml the comparison is unprocessable
                // (VAL-04); otherwise that of CHG-02 is undetermined.
                (Ast::Undetermined(e), _) | (_, Some(Ast::Undetermined(e))) => {
                    let mut unprocessable = false;
                    for snapshot in [before, after] {
                        unprocessable |= manifest_missing(snapshot, id)
                            && self.unprocessable_package(snapshot, id, f);
                    }
                    if unprocessable {
                        continue;
                    }
                    f.incomplete.insert(CH);
                    f.note(
                        CH,
                        Class::Undetermined,
                        "CHG-02",
                        self.common(),
                        format!("{commit}: revision {id} not compared: {e}"),
                        self.at,
                        "",
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
