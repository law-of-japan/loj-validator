//! Rebuild report checks (loj-rebuild/v1alpha1 and v1alpha2: REBR),
//! reported apart from the conformance levels (REBR-01).
//!
//! The two versions have the same rules and the same schema apart from the
//! `schemaVersion` value; they differ in the combinations they belong to
//! (REB-01): v1alpha1 with `loj/v1alpha2` packages (common/v1alpha1),
//! v1alpha2 with `loj/v1alpha3` (common/v1alpha2), `loj/v1alpha4`
//! (common/v1alpha3 or v1alpha4) or `loj/v1alpha5` (common/v1alpha4). The rules are written once, with the v1alpha1 names,
//! and the diagnostics are named after the version read (see [`relabel`]).
use crate::common::findings::{common_type_rule, Findings};
use crate::common::{load_yaml, Check, Class, Loaded, COMMON};
use crate::repository::history::list;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

pub const REBUILD: &str = "loj-rebuild/v1alpha1";
pub const REBUILD_V2: &str = "loj-rebuild/v1alpha2";
pub const SCHEMA: &str =
    include_str!("../../../vendor/loj-spec/schemas/loj-rebuild/v1alpha1/rebuild.schema.json");
pub const SCHEMA_V2: &str =
    include_str!("../../../vendor/loj-spec/schemas/loj-rebuild/v1alpha2/rebuild.schema.json");
const RB: Check = Check::REBUILD;
pub(crate) const FILE: &str = "rebuild.yaml";

/// The supported version of a rebuild report, if it is one.
pub(crate) fn version(doc: &Value) -> Option<&'static str> {
    match doc["schemaVersion"].as_str() {
        Some(REBUILD) => Some(REBUILD),
        Some(REBUILD_V2) => Some(REBUILD_V2),
        _ => None,
    }
}

fn validator(version: &str) -> &'static jsonschema::Validator {
    static V1: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
    static V2: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
    let (cell, schema) = if version == REBUILD_V2 {
        (&V2, SCHEMA_V2)
    } else {
        (&V1, SCHEMA)
    };
    cell.get_or_init(|| crate::common::validator(schema, &[crate::repository::history::TYPES]))
}

/// The common-type version of the combinations a rebuild report v1alpha2
/// belongs to, from the version of the packages read with it: rows with
/// `loj/v1alpha3` use common/v1alpha2, rows with `loj/v1alpha4` or later
/// that of the Record (common/v1alpha3 or later). Without a readable
/// package, common/v1alpha2 is assumed.
fn common_v2(repo: &Path, h: Option<&Value>) -> &'static str {
    use crate::v1alpha2::{SCHEMA_VERSION_V4, SCHEMA_VERSION_V5};
    h.filter(|h| {
        crate::repository::versions(repo, h)
            .is_ok_and(|v| v.loj.contains(SCHEMA_VERSION_V4) || v.loj.contains(SCHEMA_VERSION_V5))
    })
    .map_or("common/v1alpha2", |h| {
        crate::repository::rules_common(repo, h).unwrap_or("common/v1alpha3")
    })
}

/// Name the diagnostics found from index `from` on after the rebuild
/// report version that was read, and its common types after that version's
/// combination. A v1alpha1 report keeps the names the rules are written with.
fn relabel(f: &mut Findings, from: usize, version: &str, common: &str) {
    if version == REBUILD {
        return;
    }
    for (c, d) in f.items.iter_mut().skip(from) {
        if *c != RB {
            continue;
        }
        let name = match d.schema_version.as_str() {
            REBUILD => version,
            COMMON => common,
            _ => continue,
        };
        d.code = d.code.replacen(&d.schema_version, name, 1);
        d.schema_version = name.into();
    }
}

/// REBR-01 of loj-rebuild/v1alpha2: when the packages and the report are not
/// of one combination of REB-01, the reason the check is unprocessable
/// (VAL-04) is given as a diagnostic of the report's version. `None` when
/// the report is not of version v1alpha2, whose check keeps the CORE-05
/// diagnostic.
pub(crate) fn unprocessable_combination(
    repo: &Path,
    why: &str,
) -> Option<crate::common::Diagnostic> {
    let declared = load_yaml(&repo.join(FILE)).version("loj-rebuild/");
    (declared == Some(REBUILD_V2)).then(|| {
        crate::common::Diagnostic::error("REBR-01", REBUILD_V2, why)
            .at_pointer(FILE, "/schemaVersion")
    })
}

fn classify(schema_path: &str, instance: &str) -> (Check, &'static str, &'static str) {
    let field = instance.rsplit('/').next().unwrap_or("");
    if matches!(field, "commit" | "frozenAt") {
        return (RB, "REBR-02", REBUILD); // full hashes only
    }
    if let Some((_, rule)) = common_type_rule(schema_path) {
        if !schema_path.contains("/$defs/revisionId") && !schema_path.contains("/$defs/localId") {
            return (RB, rule, COMMON);
        }
    }
    let rule = if schema_path.starts_with("/properties/sourceChecks") {
        "REBR-03"
    } else if schema_path.starts_with("/properties/mappings")
        || schema_path.starts_with("/properties/pending")
    {
        "REBR-04"
    } else if schema_path.starts_with("/properties/differences") {
        "REBR-05"
    } else if schema_path.starts_with("/properties/record")
        || schema_path.starts_with("/properties/legacy")
    {
        "REBR-02"
    } else {
        "REBR-01"
    };
    (RB, rule, REBUILD)
}

/// Check `rebuild.yaml` against the history manifest and the version ASTs.
pub(crate) fn check(
    repo: &Path,
    history: Option<&Value>,
    asts: &HashMap<String, Option<Value>>,
    f: &mut Findings,
) {
    let from = f.items.len();
    let read = load(repo, f);
    if let Some(version) = read.as_ref().and_then(version) {
        let common = if version == REBUILD_V2 {
            common_v2(repo, history)
        } else {
            COMMON
        };
        check_report(read.as_ref(), history, asts, f);
        relabel(f, from, version, common);
    }
}

fn check_report(
    doc: Option<&Value>,
    history: Option<&Value>,
    asts: &HashMap<String, Option<Value>>,
    f: &mut Findings,
) {
    let Some(doc) = doc else {
        return;
    };
    let Some(h) = history else {
        // Sources, revisions and nodes resolve against the history manifest.
        f.incomplete.insert(RB);
        return;
    };
    let glyphs_of = sources(doc, h, f);
    // Sorted by id, so that the diagnostics come in a fixed order.
    let revisions: BTreeMap<&str, &Value> = list(&h["revisions"])
        .iter()
        .filter_map(|r| Some((r["id"].as_str()?, r)))
        .collect();
    mapped_revisions(doc, &revisions, f);
    differences(doc, &revisions, asts, f);
    verified_glyphs(&revisions, &glyphs_of, f);
}

/// REBR-01: read `rebuild.yaml`. `None` when there is none (the check is then
/// not applicable: a Record not moved from a legacy repository) or when it
/// cannot be used.
fn load(repo: &Path, f: &mut Findings) -> Option<Value> {
    let path = repo.join(FILE);
    if !path.exists() {
        return None;
    }
    f.applicable.insert(RB);
    let doc = match load_yaml(&path) {
        Loaded::Ok(v, _) => v,
        Loaded::Invalid(e, version) => {
            f.error(RB, "REBR-01", version, e, FILE, "");
            return None;
        }
        Loaded::Unreadable(e) => {
            f.unprocessable(
                RB,
                // VAL-04: the newest version, as for an unknown one below.
                crate::common::Diagnostic::error("REBR-01", REBUILD_V2, e).at_pointer(FILE, ""),
            );
            return None;
        }
    };
    let Some(version) = version(&doc) else {
        f.push(
            RB,
            // VAL-04: the newest rebuild-report version of the combinations
            // of the newest common version, as the file's own version cannot be read.
            crate::common::Diagnostic::error("REBR-01", REBUILD_V2, "unsupported schemaVersion")
                .with_code("loj-rebuild/v1alpha2/unsupported-version")
                .at_pointer(FILE, "/schemaVersion"),
        );
        f.incomplete.insert(RB);
        return None;
    };
    f.schema(validator(version), &doc, FILE, classify);
    Some(doc)
}

/// REBR-02: the Record and the checked sources are those of `history.yaml`.
/// TYPE-03: Evidence points to a Source of `history.yaml`.
/// Returns how each checked source treats glyphs (`sourceChecks[].glyphPreservation`).
fn sources<'a>(doc: &'a Value, h: &Value, f: &mut Findings) -> HashMap<&'a str, &'a str> {
    if doc["record"]["id"] != h["record"]["id"] {
        f.error(
            RB,
            "REBR-02",
            REBUILD,
            format!(
                "record {} is not the Record {} of history.yaml",
                doc["record"]["id"], h["record"]["id"]
            ),
            FILE,
            "/record",
        );
    }
    let sources: HashSet<&str> = list(&h["sources"])
        .iter()
        .filter_map(|s| s["id"].as_str())
        .collect();
    let mut glyphs_of = HashMap::new();
    for (i, s) in list(&doc["sourceChecks"]).iter().enumerate() {
        if let Some(id) = s["source"].as_str() {
            if !sources.contains(id) {
                f.error(
                    RB,
                    "REBR-02",
                    REBUILD,
                    format!("source {id} is not a Source of history.yaml"),
                    FILE,
                    &format!("/sourceChecks/{i}/source"),
                );
            }
            glyphs_of.insert(id, s["glyphPreservation"].as_str().unwrap_or(""));
        }
    }
    let mut refs = Vec::new();
    crate::repository::history::evidence_refs(doc, String::new(), &mut refs);
    for (p, s) in refs {
        if !sources.contains(s) {
            f.error(
                RB,
                "TYPE-03",
                COMMON,
                format!("Evidence source {s} is not a Source of history.yaml"),
                FILE,
                &p,
            );
        }
    }
    glyphs_of
}

/// REBR-04: the revisions of every mapping are in `history.yaml`.
fn mapped_revisions(doc: &Value, revisions: &BTreeMap<&str, &Value>, f: &mut Findings) {
    for (i, m) in list(&doc["mappings"]).iter().enumerate() {
        for (j, r) in list(&m["revisions"]).iter().enumerate() {
            if let Some(r) = r.as_str() {
                if !revisions.contains_key(r) {
                    f.error(
                        RB,
                        "REBR-04",
                        REBUILD,
                        format!("revision {r} is not in history.yaml"),
                        FILE,
                        &format!("/mappings/{i}/revisions/{j}"),
                    );
                }
            }
        }
    }
}

/// REBR-05: a difference names a revision of `history.yaml` and, when it
/// names a node, a node of that revision.
fn differences(
    doc: &Value,
    revisions: &BTreeMap<&str, &Value>,
    asts: &HashMap<String, Option<Value>>,
    f: &mut Findings,
) {
    for (i, d) in list(&doc["differences"]).iter().enumerate() {
        let p = format!("/differences/{i}");
        let Some(r) = d["revision"].as_str() else {
            continue;
        };
        if !revisions.contains_key(r) {
            f.error(
                RB,
                "REBR-05",
                REBUILD,
                format!("revision {r} is not in history.yaml"),
                FILE,
                &format!("{p}/revision"),
            );
            continue;
        }
        let Some(node) = d["node"].as_str() else {
            continue;
        };
        match asts.get(r) {
            Some(Some(ast)) => {
                if !crate::repository::glyphs::Texts::from_ast(ast).contains(node) {
                    f.error(
                        RB,
                        "REBR-05",
                        REBUILD,
                        format!("node {node} is not in revision {r}"),
                        FILE,
                        &format!("{p}/node"),
                    );
                }
            }
            _ => f.note(
                RB,
                Class::Undetermined,
                "REBR-05",
                REBUILD,
                format!("node {node} of revision {r} not checked: no valid AST"),
                FILE,
                &format!("{p}/node"),
            ),
        }
    }
}

/// REBR-03 / GLYPH-10: verified glyphs need a source that preserves glyphs.
fn verified_glyphs(
    revisions: &BTreeMap<&str, &Value>,
    glyphs_of: &HashMap<&str, &str>,
    f: &mut Findings,
) {
    for (id, r) in revisions {
        if r["text"]["glyphCheck"] != "verified" {
            continue;
        }
        let preserved = list(&r["text"]["sources"]).iter().any(|e| {
            e["source"]
                .as_str()
                .and_then(|s| glyphs_of.get(s))
                .is_some_and(|g| *g == "preserved")
        });
        if !preserved {
            f.error(
                RB,
                "REBR-03",
                REBUILD,
                format!("revision {id} has text.glyphCheck verified without a preserved source"),
                FILE,
                "/sourceChecks",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn found(f: &Findings) -> Vec<(&str, &str)> {
        f.items
            .iter()
            .map(|(_, d)| (d.rule.as_str(), d.message.as_str()))
            .collect()
    }

    /// rebuild-006 of loj-rebuild/v1alpha2 moved to `loj/v1alpha4`: the
    /// common types are named after common/v1alpha3, the report's own rules
    /// after loj-rebuild/v1alpha2, whatever the row.
    #[test]
    fn report_v1alpha2_names_common_types_after_its_row() {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for entry in std::fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let target = to.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    copy(&entry.path(), &target);
                } else {
                    let text = std::fs::read_to_string(entry.path()).unwrap();
                    let text = match entry.file_name().to_str() {
                        Some("law.yaml") => text.replace("loj/v1alpha3", "loj/v1alpha4"),
                        Some("glyphs.yaml") => {
                            text.replace("loj-glyphs/v1alpha1", "loj-glyphs/v1alpha2")
                        }
                        Some(FILE) => {
                            text.replace("revisions: [98mj5vgx]", "revisions: [98mj5vgy]")
                        }
                        _ => text,
                    };
                    std::fs::write(target, text).unwrap();
                }
            }
        }
        let dir = std::env::temp_dir().join(format!("loj-rebuild-row-12-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join(
                "../../vendor/loj-spec/conformance/loj-rebuild/v1alpha2/invalid/rebuild-006/repo",
            ),
            &dir,
        );
        let report = crate::repository::check_with_fetch(&dir, &[RB], None);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(report.result(RB), Some(crate::common::ResultValue::Fail));
        let found: Vec<_> = report
            .diagnostics
            .iter()
            .map(|d| (d.rule.as_str(), d.schema_version.as_str()))
            .collect();
        assert_eq!(
            found,
            [("TYPE-04", "common/v1alpha3"), ("REBR-04", REBUILD_V2)],
            "{:?}",
            report.diagnostics
        );
    }

    #[test]
    fn sources_and_the_record_are_those_of_the_history() {
        let h = json!({"record": {"id": "r1"}, "sources": [{"id": "s1"}, {"id": "s2"}]});
        let doc = json!({
            "record": {"id": "r2"},
            "sourceChecks": [
                {"source": "s1", "glyphPreservation": "preserved"},
                {"source": "s9", "glyphPreservation": "normalized"},
                {"glyphPreservation": "preserved"},
            ],
            "mappings": [{"evidence": [{"source": "s2"}, {"source": "s8"}]}],
        });
        let mut f = Findings::default();
        let glyphs_of = sources(&doc, &h, &mut f);
        assert_eq!(glyphs_of.len(), 2);
        assert_eq!(glyphs_of["s1"], "preserved");
        assert_eq!(glyphs_of["s9"], "normalized");
        assert_eq!(
            found(&f),
            [
                (
                    "REBR-02",
                    "record \"r2\" is not the Record \"r1\" of history.yaml"
                ),
                ("REBR-02", "source s9 is not a Source of history.yaml"),
                (
                    "TYPE-03",
                    "Evidence source s8 is not a Source of history.yaml"
                ),
            ]
        );
    }

    #[test]
    fn verified_glyphs_are_reported_in_the_order_of_the_revision_ids() {
        let h = json!({"revisions": [
            {"id": "c", "text": {"glyphCheck": "verified", "sources": [{"source": "s2"}]}},
            {"id": "a", "text": {"glyphCheck": "verified", "sources": []}},
            {"id": "b", "text": {"glyphCheck": "verified", "sources": [{"source": "s1"}]}},
            {"id": "d", "text": {"glyphCheck": "unverified"}},
            {"text": {"glyphCheck": "verified"}},
        ]});
        let revisions: BTreeMap<&str, &Value> = list(&h["revisions"])
            .iter()
            .filter_map(|r| Some((r["id"].as_str()?, r)))
            .collect();
        let glyphs_of = HashMap::from([("s1", "preserved"), ("s2", "normalized")]);
        let mut f = Findings::default();
        verified_glyphs(&revisions, &glyphs_of, &mut f);
        assert_eq!(
            found(&f),
            [
                (
                    "REBR-03",
                    "revision a has text.glyphCheck verified without a preserved source"
                ),
                (
                    "REBR-03",
                    "revision c has text.glyphCheck verified without a preserved source"
                ),
            ]
        );
    }

    #[test]
    fn mappings_and_differences_name_revisions_and_nodes_that_exist() {
        let h = json!({"revisions": [{"id": "v1"}, {"id": "v2"}]});
        let revisions: BTreeMap<&str, &Value> = list(&h["revisions"])
            .iter()
            .filter_map(|r| Some((r["id"].as_str()?, r)))
            .collect();
        let doc = json!({
            "mappings": [{"revisions": ["v1", "v3"]}],
            "differences": [
                {"revision": "v1", "node": "law/a"},
                {"revision": "v1", "node": "law/b"},
                {"revision": "v2", "node": "law/a"},
                {"revision": "v4", "node": "law/a"},
                {"revision": "v1"},
            ],
        });
        let ast = json!({"root": {"kind": "Law", "id": "law",
            "content": [{"kind": "Article", "id": "law/a", "content": []}]}});
        let asts = HashMap::from([("v1".to_owned(), Some(ast)), ("v2".to_owned(), None)]);
        let mut f = Findings::default();
        mapped_revisions(&doc, &revisions, &mut f);
        differences(&doc, &revisions, &asts, &mut f);
        assert_eq!(
            found(&f),
            [
                ("REBR-04", "revision v3 is not in history.yaml"),
                ("REBR-05", "node law/b is not in revision v1"),
                (
                    "REBR-05",
                    "node law/a of revision v2 not checked: no valid AST"
                ),
                ("REBR-05", "revision v4 is not in history.yaml"),
            ]
        );
        assert_eq!(f.items[2].1.class, Class::Undetermined);
    }
}
