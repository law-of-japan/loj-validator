//! Resolution of fixed and Revision references (common/v1alpha1 FIXREF-02..07),
//! reported apart from the conformance levels.
use crate::change::Ast;
use crate::common::findings::Findings;
use crate::common::{Check, Class, Report, COMMON};
use crate::git::{Bundle, ExportError};
use crate::registry::{self, Resolution};
use serde_json::{json, Map, Value};
use std::path::Path;

const RF: Check = Check::REFERENCE;

/// FIXREF-02 string form.
#[derive(Debug, PartialEq, Eq)]
pub struct Parsed {
    pub space: String,
    pub record: String,
    /// Empty for a Record reference.
    pub revision: String,
    pub commit: Option<String>,
    pub node: Option<String>,
}

/// Split a fixed or Revision reference
/// (`loj:<space>/<record>/<revision>[@<commit>][#<node>]`, FIXREF-02) into its
/// parts, without resolving it.
///
/// # Errors
///
/// The text does not have that form, or a part of it is empty. The message
/// is the text of the finding.
pub fn parse(s: &str) -> Result<Parsed, String> {
    let rest = s
        .strip_prefix("loj:")
        .ok_or("a reference starts with loj:")?;
    let (rest, node) = match rest.split_once('#') {
        Some((a, n)) => (a, Some(n.to_owned())),
        None => (rest, None),
    };
    let (path, commit) = match rest.split_once('@') {
        Some((a, c)) => (a, Some(c.to_owned())),
        None => (rest, None),
    };
    let parts: Vec<&str> = path.split('/').collect();
    let (space, record, revision) = match parts.as_slice() {
        [space, record] if commit.is_none() && node.is_none() => (*space, *record, ""),
        [space, record, revision] if !revision.is_empty() => (*space, *record, *revision),
        _ => return Err("expected loj:<space>/<record>[/<revision>[@<commit>][#<node>]]".into()),
    };
    if [space, record]
        .iter()
        .any(|p| p.is_empty() || p.contains(['@', '#']))
        || node
            .as_deref()
            .is_some_and(|n| n.is_empty() || n.contains(['@', '#']))
        || commit.as_deref().is_some_and(|c| c.contains(['@', '#']))
    {
        return Err("empty or invalid component".into());
    }
    Ok(Parsed {
        space: space.into(),
        record: record.into(),
        revision: revision.into(),
        commit,
        node,
    })
}

/// Convert a structured RecordRef, RevisionRef or FixedRef to FIXREF-02.
/// Auxiliary label, path and repository fields are deliberately not serialized.
/// An omitted registration space requires explicit caller context.
///
/// # Errors
/// Returns a diagnostic message for an invalid shape or missing space context.
pub fn to_string_reference(value: &Value, space: Option<&str>) -> Result<String, String> {
    string_reference(value, space).map_err(|error| error.message())
}

#[derive(Debug)]
enum ConversionError {
    MissingSpace,
    Invalid(String),
}
impl ConversionError {
    fn message(self) -> String {
        match self {
            Self::MissingSpace => "registration space was not supplied".into(),
            Self::Invalid(message) => message,
        }
    }
}
impl From<&str> for ConversionError {
    fn from(message: &str) -> Self {
        Self::Invalid(message.into())
    }
}

fn string_reference(value: &Value, space: Option<&str>) -> Result<String, ConversionError> {
    let kind = if value.get("record").is_none() {
        "RecordRef"
    } else if value.get("commit").is_some() {
        "FixedRef"
    } else {
        "RevisionRef"
    };
    let schema = json!({"$ref": format!("https://law-of-japan.github.io/loj-spec/schemas/common/v1alpha1/types.schema.json#/$defs/{kind}")});
    let validator =
        crate::common::validator(&schema.to_string(), &[crate::repository::history::TYPES]);
    if let Some(error) = validator.iter_errors(value).next() {
        return Err(ConversionError::Invalid(error.to_string()));
    }
    let record = if kind == "RecordRef" {
        value
    } else {
        &value["record"]
    };
    let space = record["space"]
        .as_str()
        .or(space)
        .filter(|s| !s.is_empty())
        .ok_or(ConversionError::MissingSpace)?;
    if !crate::common::valid_registration_space(space) {
        return Err("invalid registration space".into());
    }
    let mut text = format!(
        "loj:{space}/{}",
        record["id"].as_str().ok_or("missing Record ID")?
    );
    if kind != "RecordRef" {
        text.push('/');
        text.push_str(value["revision"].as_str().ok_or("missing Revision ID")?);
    }
    if let Some(commit) = value["commit"].as_str() {
        text.push('@');
        text.push_str(commit);
    }
    if let Some(node) = value["node"].as_str() {
        text.push('#');
        text.push_str(node);
    }
    Ok(text)
}

/// Recover the identity fields of a FIXREF-02 reference.
///
/// # Errors
/// Returns an error when the reference has invalid syntax.
pub fn to_structured(reference: &str) -> Result<Value, String> {
    let p = parse(reference)?;
    let record = json!({"space": p.space, "id": p.record});
    if p.revision.is_empty() {
        to_string_reference(&record, None)?;
        return Ok(record);
    }
    let mut value = json!({"record": record, "revision": p.revision});
    if let Some(commit) = p.commit {
        value["commit"] = json!(commit);
    }
    if let Some(node) = p.node {
        value["node"] = json!(node);
    }
    // The schema also checks IDs and prevents nodes on Revision references.
    to_string_reference(&value, None)?;
    Ok(value)
}

/// Resolve a structured reference. `path` is checked against HIST-08 and is
/// never used as an alternative read location.
#[must_use]
pub fn check_structured(
    bundle: &Path,
    registry: &Path,
    value: &Value,
    space: Option<&str>,
) -> Report {
    let text = match string_reference(value, space) {
        Ok(text) => text,
        Err(error) => {
            let mut f = Findings::default();
            f.applicable.insert(RF);
            let class = if matches!(error, ConversionError::MissingSpace) {
                Class::Undetermined
            } else {
                Class::Error
            };
            f.note(RF, class, "FIXREF-01", COMMON, error.message(), "", "");
            let mut report = f.into_report(&[RF]);
            crate::cancellation::finish(&mut report, &[RF]);
            return report;
        }
    };
    let mut report = check_with_space(bundle, registry, &text, space);
    if report
        .resolution
        .as_ref()
        .is_some_and(|r| r["result"] == "resolved")
    {
        if let Some(path) = value["path"].as_str() {
            let expected = format!(
                "versions/{}/law.yaml",
                value["revision"].as_str().unwrap_or("")
            );
            if path != expected {
                report.diagnostics.push(crate::common::Diagnostic::error(
                    "FIXREF-03",
                    COMMON,
                    "path differs from the revision package",
                ));
                report.set(RF, crate::common::ResultValue::Fail);
                report.resolution = Some(json!({"result": "error"}));
            }
        }
    }
    crate::cancellation::finish(&mut report, &[RF]);
    report
}

pub(crate) fn full_hash(c: &str) -> bool {
    (c.len() == 40 || c.len() == 64)
        && c.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[must_use]
pub fn check(bundle: &Path, registry_dir: &Path, reference: &str) -> Report {
    check_with_space(bundle, registry_dir, reference, None)
}

#[must_use]
pub fn check_with_space(
    bundle: &Path,
    registry_dir: &Path,
    reference: &str,
    space: Option<&str>,
) -> Report {
    let mut f = Findings::default();
    f.applicable.insert(RF);
    let mut resolution = json!({"result": "error"});
    resolve(
        bundle,
        registry_dir,
        reference,
        space,
        &mut f,
        &mut resolution,
    );
    match resolution["result"].as_str() {
        Some("notFetched") => {
            f.incomplete.insert(RF);
        }
        Some("error") if !f.failed(RF) => {
            f.error(
                RF,
                "FIXREF-06",
                COMMON,
                "reference not resolved",
                reference,
                "",
            );
        }
        _ => {}
    }
    let mut r = f.into_report(&[RF]);
    r.target
        .insert("repository".into(), json!(bundle.to_string_lossy()));
    if let Some(commit) = resolution["commit"].as_str() {
        r.target.insert("commit".into(), json!(commit));
    }
    r.resolution = Some(resolution);
    crate::cancellation::finish(&mut r, &[RF]);
    r
}

fn resolve(
    bundle: &Path,
    registry_dir: &Path,
    reference: &str,
    space: Option<&str>,
    f: &mut Findings,
    out: &mut Value,
) {
    let err = |f: &mut Findings, rule: &str, msg: String| {
        f.error(RF, rule, COMMON, msg, reference, "");
    };
    let p = match parse(reference) {
        Ok(p) => p,
        Err(e) => return err(f, "FIXREF-02", e),
    };
    if !crate::common::valid_registration_space(&p.space) {
        // A reference string belongs to no Record; RID-04 is the same in
        // every registry version, so v1alpha1 is cited.
        f.error(
            RF,
            "RID-04",
            registry::REGISTRY,
            "invalid registration space",
            reference,
            "",
        );
        return;
    }
    if !p.revision.is_empty() && !crate::repository::history::valid_revision_id(&p.revision) {
        return err(f, "FIXREF-03", "reference must use a revision_id".into());
    }
    // FIXREF-07: a node needs a commit.
    if p.node.is_some() && p.commit.is_none() {
        err(f, "FIXREF-07", "a node is given without @<commit>".into());
        return err(
            f,
            "FIXREF-06",
            "a reference without commit cannot address a node".into(),
        );
    }
    // FIXREF-04: full hashes only.
    if let Some(c) = &p.commit {
        if !full_hash(c) {
            err(f, "FIXREF-04", format!("{c} is not a full commit hash"));
            return err(f, "FIXREF-06", "commit cannot be identified".into());
        }
    }
    let mut scratch = Findings::default();
    let Some(reg) = registry::load_with_space(registry_dir, space, &mut scratch) else {
        *out = json!({"result": "notFetched"});
        return;
    };
    if reg.is_mixed() {
        // CORE-05: a registry of mixed versions is not read.
        *out = json!({"result": "notFetched"});
        return;
    }
    if p.space != reg.space {
        return not_fetched(
            f,
            out,
            reference,
            if reg.space.is_empty() {
                "registration space was not supplied".into()
            } else {
                "reference names another registration space".into()
            },
        );
    }
    let record = match reg.resolve(&json!({"id": p.record})) {
        Resolution::Resolved(id) => id,
        _ => {
            *out = json!({"result": "notFetched"});
            return;
        }
    };
    let Some(rec) = reg.records.get(&record) else {
        *out = json!({"result": "notFetched"});
        return;
    };
    if p.revision.is_empty() {
        *out = json!({"result": "resolved", "record": record});
        return;
    }
    let branch = rec["repository"]["canonicalBranch"]
        .as_str()
        .unwrap_or("main")
        .to_owned();
    match Bundle::open(bundle) {
        Ok(b) => resolve_in(&b, &p, &record, &branch, reference, f, out),
        Err(e) => not_fetched(f, out, reference, e.to_string()),
    }
}

/// The repository could not be read (git missing or failing, an unusable tree,
/// no canonical branch or commit): the reference is not fetched, with the
/// reason, and never reported as unresolvable (VAL-04). `check` marks the check
/// incomplete for every notFetched result; the note only adds the reason. The
/// note carries FIXREF-06, the rule that defines the result values, notFetched
/// among them.
fn not_fetched(f: &mut Findings, out: &mut Value, reference: &str, why: String) {
    f.note(
        RF,
        Class::Undetermined,
        "FIXREF-06",
        COMMON,
        why,
        reference,
        "",
    );
    *out = json!({"result": "notFetched"});
}

/// Resolve `p` in an opened bundle holding `record`, whose canonical branch is
/// `branch`.
fn resolve_in(
    b: &Bundle,
    p: &Parsed,
    record: &str,
    branch: &str,
    reference: &str,
    f: &mut Findings,
    out: &mut Value,
) {
    let err = |f: &mut Findings, rule: &str, msg: String| {
        f.error(RF, rule, COMMON, msg, reference, "");
    };
    let tip = match b.branch(branch) {
        Ok(Some(tip)) => tip,
        // The canonical branch is not in the bundle: the bundle does not hold the
        // record's history, so the reference is not fetched, and the note says why.
        Ok(None) => {
            let why = format!("the canonical branch {branch} is not in the bundle");
            return not_fetched(f, out, reference, why);
        }
        Err(e) => return not_fetched(f, out, reference, e.to_string()),
    };
    let commit = match &p.commit {
        None => tip.clone(), // FIXREF-05: latest record version of the canonical branch
        Some(c) => match b.commit(c) {
            Ok(Some(full)) if full == *c => match b.is_ancestor(c, &tip) {
                Ok(true) => full,
                Ok(false) => {
                    return err(
                        f,
                        "FIXREF-04",
                        format!("{c} is not reachable from {branch}"),
                    );
                }
                Err(e) => return not_fetched(f, out, reference, e.to_string()),
            },
            // `resolve` has already refused an abbreviated hash (FIXREF-04), and a
            // full hash resolves to itself, so this is a commit not in the bundle.
            Ok(_) => {
                let why = format!("commit {c} is not in the bundle");
                return not_fetched(f, out, reference, why);
            }
            Err(e) => return not_fetched(f, out, reference, e.to_string()),
        },
    };
    let snap = match crate::change::snapshot(b, &commit) {
        Ok(s) => s,
        // Unlike the change check, a refused tree (`ExportError::Tree`) gets the
        // same result as a git failure: either way the revision cannot be read,
        // so the reference is not fetched. Only the reason says which it was.
        Err(ExportError::Tree(e)) => {
            return not_fetched(f, out, reference, format!("tree refused: {e}"));
        }
        Err(e @ (ExportError::Environment(_) | ExportError::Io(_) | ExportError::Cancelled)) => {
            return not_fetched(f, out, reference, e.to_string())
        }
    };
    let Some(h) = snap.history.as_ref() else {
        return err(f, "FIXREF-06", format!("no history manifest at {commit}"));
    };
    let Some(rev) = h["revisions"]
        .as_array()
        .and_then(|a| a.iter().find(|r| r["id"] == p.revision.as_str()))
    else {
        return err(
            f,
            "FIXREF-06",
            format!("revision {} is not in history.yaml at {commit}", p.revision),
        );
    };
    if rev["status"] != "active" {
        // FIXREF-05: report retraction, merge or split; never forward silently.
        f.note(
            RF,
            Class::Warning,
            "FIXREF-05",
            COMMON,
            format!(
                "revision {} is {}; replacedBy {}",
                p.revision, rev["status"], rev["replacedBy"]["revisions"]
            ),
            reference,
            "",
        );
    }
    let mut o = Map::new();
    o.insert("result".into(), json!("resolved"));
    o.insert("record".into(), json!(record));
    o.insert("revision".into(), json!(p.revision));
    o.insert("commit".into(), json!(commit));
    if let Some(node) = &p.node {
        let path = crate::repository::history::package_path(rev);
        // FIXREF-07: the node of the package at that commit, whatever the
        // status of the text. CHG-04 (`Snapshot::ast`) limits only what the
        // change check compares.
        let ast = match snap.asts.get(&p.revision) {
            Some(Ast::Built(a)) => a,
            // The package could not be checked: the node is not fetched, and
            // the package is not reported as invalid (VAL-04).
            Some(Ast::Undetermined(why)) => {
                return not_fetched(
                    f,
                    out,
                    reference,
                    format!("revision {} at {commit}: {why}", p.revision),
                )
            }
            // VAL-04: an unprocessable package is explained by BASIC-01 with
            // the newest version, as in the change check.
            Some(Ast::Unprocessable(why)) => {
                f.unprocessable(
                    RF,
                    crate::common::Diagnostic::error(
                        "BASIC-01",
                        crate::common::combination::newest().loj,
                        format!("{commit}: {why}"),
                    )
                    .at_pointer(&path, "/schemaVersion"),
                );
                *out = json!({"result": "notFetched"});
                return;
            }
            _ => {
                return err(
                    f,
                    "FIXREF-06",
                    format!("revision {} has no valid package at {commit}", p.revision),
                )
            }
        };
        let Some(text) = own_text(&ast["root"], node) else {
            return err(
                f,
                "FIXREF-07",
                format!("node {node} is not in revision {} at {commit}", p.revision),
            );
        };
        o.insert("path".into(), json!(path));
        o.insert("node".into(), json!(node));
        o.insert("text".into(), json!(text));
    }
    *out = Value::Object(o);
}

/// Own text of a node (children excluded), as in the semantic AST.
fn own_text(n: &Value, id: &str) -> Option<String> {
    if n["id"] == id {
        return Some(
            n["content"]
                .as_array()?
                .iter()
                .filter_map(|c| c["text"].as_str())
                .collect(),
        );
    }
    n["content"]
        .as_array()?
        .iter()
        .filter(|c| c.get("kind").is_some())
        .find_map(|c| own_text(c, id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::ResultValue;
    #[test]
    fn structured_identity_roundtrips_and_requires_space_context() {
        let value = json!({"record":{"id":"synthetic", "label":"display"}, "revision":"b7k2m9qd", "commit":"a".repeat(40), "node":"law/main", "path":"versions/b7k2m9qd/law.yaml", "repository":"auxiliary"});
        assert!(to_string_reference(&value, None).is_err());
        let text = to_string_reference(&value, Some("alpha")).unwrap();
        let back = to_structured(&text).unwrap();
        assert_eq!(back["record"], json!({"id":"synthetic", "space":"alpha"}));
        assert_eq!(back["revision"], value["revision"]);
        assert_eq!(back["commit"], value["commit"]);
        assert_eq!(back["node"], value["node"]);
        assert!(back.get("path").is_none());
        assert_eq!(to_string_reference(&back, None).unwrap(), text);
        assert_eq!(
            to_structured("loj:alpha/synthetic").unwrap(),
            json!({"id":"synthetic", "space":"alpha"})
        );
        for commit in ["A".repeat(40), "a".repeat(39), "main".into()] {
            let mut bad = value.clone();
            bad["commit"] = json!(commit);
            assert!(to_string_reference(&bad, Some("alpha")).is_err());
        }
        assert!(to_string_reference(
            &json!({"record":{"id":"synthetic"},"revision":"b7k2m9qd","node":"law"}),
            Some("alpha")
        )
        .is_err());
    }

    #[test]
    fn string_forms() {
        let p = parse("loj:loj/a/b7k2m9qd@0123#a/main").unwrap();
        assert_eq!(p.commit.as_deref(), Some("0123"));
        assert_eq!(p.node.as_deref(), Some("a/main"));
        assert_eq!(parse("loj:loj/a").unwrap().revision, "");
        assert!(parse("loj:loj/a@0123").is_err());
        assert!(parse("lo:loj/a/b").is_err());
        assert!(!full_hash("02086ca"));
        assert!(full_hash(&"a".repeat(64)));
    }

    /// A git failure after the bundle is open leaves the reference not fetched,
    /// with git's reason, and reports no error about the reference.
    #[test]
    fn git_failure_is_not_fetched_not_an_error() {
        let bundle = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/loj-spec/conformance/common/v1alpha1/valid/common-004/repo.bundle");
        let reference = "loj:loj/20990101-act-1/b7k2m9qd";
        let p = parse(reference).unwrap();
        let resolve = |b: &Bundle| {
            let mut f = Findings::default();
            let mut out = json!({"result": "error"});
            resolve_in(b, &p, "20990101-act-1", "main", reference, &mut f, &mut out);
            (f, out)
        };
        // The unbroken bundle resolves.
        let b = Bundle::open(&bundle).unwrap();
        let (f, out) = resolve(&b);
        assert_eq!(out["result"], "resolved", "{out} {:?}", f.items);
        // A broken repository: every git command fails.
        b.break_for_test();
        let (f, out) = resolve(&b);
        assert_eq!(out["result"], "notFetched", "{out}");
        assert!(!f.failed(RF), "{:?}", f.items);
        assert!(
            f.items
                .iter()
                .any(|(_, d)| d.class == Class::Undetermined && d.message.starts_with("git failed")),
            "{:?}",
            f.items
        );
    }

    /// The findings and the result of resolving a revision of a commit whose
    /// tree holds `history.yaml`, `outside` at the root, and `inside` below
    /// `versions/`, each as `(mode, name, contents)`.
    fn resolve_with(
        outside: &[(&str, &str, &[u8])],
        inside: &[(&str, &str, &[u8])],
    ) -> (Findings, Value) {
        let s = crate::git::tests::Scratch::new();
        let entries = |files: &[(&str, &str, &[u8])]| -> String {
            files
                .iter()
                .map(|(mode, name, contents)| {
                    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(contents));
                    format!("{mode} blob {blob}\t{name}\n")
                })
                .collect()
        };
        let history = format!(
            "schemaVersion: {}\nrevisions:\n- id: b7k2m9qd\n  status: active\n",
            crate::repository::HISTORY
        );
        let mut root = entries(&[("100644", "history.yaml", history.as_bytes())]);
        root.push_str(&entries(outside));
        if !inside.is_empty() {
            let versions = s.run(&["mktree"], Some(entries(inside).as_bytes()));
            root.push_str(&format!("040000 tree {versions}\tversions\n"));
        }
        let tree = s.run(&["mktree"], Some(root.as_bytes()));
        let b = Bundle::open(&s.bundle_tree(&tree)).unwrap();
        let reference = "loj:loj/a/b7k2m9qd";
        let mut f = Findings::default();
        let mut out = json!({"result": "error"});
        let p = parse(reference).unwrap();
        resolve_in(&b, &p, "a", "main", reference, &mut f, &mut out);
        (f, out)
    }

    fn assert_not_fetched((f, out): &(Findings, Value), why: &str) {
        assert_eq!(out["result"], "notFetched", "{out}");
        assert!(
            f.items
                .iter()
                .any(|(_, d)| d.class == Class::Undetermined && d.message.contains(why)),
            "{why}: {:?}",
            f.items
        );
    }

    /// FIXREF-03: a fixed reference resolves to `history.yaml` and the version
    /// package at the commit, so the size of other files does not stop it. The
    /// canonical data keeps its limits.
    #[test]
    fn only_canonical_data_uses_the_input_budget() {
        let full = vec![b'x'; 16 * 1024 * 1024];
        let big = vec![b'x'; 16 * 1024 * 1024 + 1];
        let names: Vec<String> = (0..9).map(|i| format!("{i}.jpg")).collect();
        let nine: Vec<_> = names
            .iter()
            .map(|name| ("100644", name.as_str(), full.as_slice()))
            .collect();
        for files in [&nine[..], &[("100644", "big.jpg", big.as_slice())]] {
            let (f, out) = resolve_with(files, &[]);
            assert_eq!(out["result"], "resolved", "{out} {:?}", f.items);
            assert_not_fetched(&resolve_with(&[], files), "input budget");
        }
    }

    /// A link is refused wherever it is in the tree, also outside the
    /// canonical data, and so are unsafe names there.
    #[test]
    fn links_and_unsafe_names_refuse_the_whole_tree() {
        let link: &[_] = &[("120000", "link", b"x".as_slice())];
        assert_not_fetched(&resolve_with(link, &[]), "unsupported tree entry");
        assert_not_fetched(&resolve_with(&[], link), "unsupported tree entry");
        let unsafe_name: &[_] = &[("100644", "a:b", b"x".as_slice())];
        assert_not_fetched(&resolve_with(unsafe_name, &[]), "tree refused");
        let case: &[_] = &[
            ("100644", "A.jpg", b"x".as_slice()),
            ("100644", "a.jpg", b"x".as_slice()),
        ];
        assert_not_fetched(&resolve_with(case, &[]), "differing only by case");
    }

    /// The result of resolving `node` at a commit whose revision has a text of
    /// `status` and a package of `schema` holding `body`.
    fn resolve_node(status: &str, schema: &str, body: &str, node: &str) -> (Findings, Value) {
        let s = crate::git::tests::Scratch::new();
        let blob = |name: &str, contents: &str| {
            let id = s.run(&["hash-object", "-w", "--stdin"], Some(contents.as_bytes()));
            format!("100644 blob {id}\t{name}\n")
        };
        let mktree = |spec: String| s.run(&["mktree"], Some(spec.as_bytes()));
        let law = format!(
            "schemaVersion: {schema}\nlaw:\n  id: \"20990101-act-1\"\n  title: \"合成法\"\n  type: act\n  number: \"令和八十一年法律第一号\"\n  promulgatedAt: \"2099-01-01\"\n  language: ja\ndocuments:\n  - path: main.md\n    parent: main\n"
        );
        let package = mktree(blob("law.yaml", &law) + &blob("main.md", body));
        let versions = mktree(format!("040000 tree {package}\tb7k2m9qd\n"));
        let history = format!(
            "schemaVersion: {}\nrevisions:\n- id: b7k2m9qd\n  status: active\n  text:\n    status: {status}\n",
            crate::repository::HISTORY
        );
        let tree =
            mktree(blob("history.yaml", &history) + &format!("040000 tree {versions}\tversions\n"));
        let b = Bundle::open(&s.bundle_tree(&tree)).unwrap();
        let commit = s.run(&["rev-parse", "main"], None);
        let reference = format!("loj:loj/a/b7k2m9qd@{commit}#{node}");
        let p = parse(&reference).unwrap();
        let mut f = Findings::default();
        f.applicable.insert(RF);
        let mut out = json!({"result": "error"});
        resolve_in(&b, &p, "a", "main", &reference, &mut f, &mut out);
        (f, out)
    }

    const NODE_BODY: &str =
        "## 第一条\n<!-- loj:paragraph number=1 -->\n本文とする。\n<!-- loj:end-paragraph -->\n";
    const NODE: &str = "20990101-act-1/main/article/1/paragraph/1";

    /// FIXREF-07: a node resolves in the version package at the commit,
    /// whatever the status of the text. CHG-04 is a rule of the change check.
    #[test]
    fn a_node_of_a_partial_text_resolves() {
        for (status, schema) in [
            ("complete", "loj/v1alpha2"),
            ("partial", "loj/v1alpha2"),
            ("partial", "loj/v1alpha3"),
            ("partial", "loj/v1alpha4"),
        ] {
            let (f, out) = resolve_node(status, schema, NODE_BODY, NODE);
            assert_eq!(
                out["result"], "resolved",
                "{status} {schema}: {:?}",
                f.items
            );
            assert_eq!(out["text"], "本文とする。\n");
            assert_eq!(out["path"], "versions/b7k2m9qd/law.yaml");
            assert_eq!(f.result(RF), ResultValue::Pass, "{:?}", f.items);
        }
    }

    /// A partial text gives no other excuse: a node that is not in the package
    /// and a package that does not pass L1 are errors, as for a complete text.
    #[test]
    fn a_partial_text_keeps_the_errors_of_a_complete_one() {
        for status in ["complete", "partial"] {
            for (body, rule) in [(NODE_BODY, "FIXREF-07"), ("<!-- loj:x -->\n", "FIXREF-06")] {
                let (f, out) = resolve_node(
                    status,
                    "loj/v1alpha2",
                    body,
                    "20990101-act-1/main/article/2",
                );
                assert_eq!(out["result"], "error", "{status} {rule}: {out}");
                assert_eq!(f.result(RF), ResultValue::Fail);
                let rules: Vec<_> = f.items.iter().map(|(_, d)| d.rule.as_str()).collect();
                assert_eq!(rules, [rule], "{status}: {:?}", f.items);
            }
        }
    }

    /// VAL-04: a package whose `schemaVersion` this checker does not process is
    /// unprocessable. The reference is not fetched, and BASIC-01 says why.
    #[test]
    fn a_node_of_an_unprocessable_package_is_not_fetched() {
        for status in ["complete", "partial"] {
            for schema in ["loj/v9", "loj/v1alpha1", "1"] {
                let (f, out) = resolve_node(status, schema, NODE_BODY, NODE);
                assert_eq!(
                    out["result"], "notFetched",
                    "{status} {schema}: {:?}",
                    f.items
                );
                assert_eq!(f.result(RF), ResultValue::Incomplete, "{:?}", f.items);
                let rules: Vec<_> = f.items.iter().map(|(_, d)| d.rule.as_str()).collect();
                assert_eq!(rules, ["BASIC-01"], "{status} {schema}: {:?}", f.items);
            }
        }
    }
}
