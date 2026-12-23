//! COLL-01 and SRCM-01..04 (common/v1alpha3 12-source-match.md; every
//! diagnostic cites SRCM-01, as the requirement prescribes). Compare only the
//! text of the current node.
use super::{
    glyphs,
    history::{self, list},
    json, Check, Class, Findings, HashMap, HashSet, Loaded, Path, Value, EVIDENCE, HISTORY_V2, SM,
};
use crate::common::{documents::DocumentPaths, Diagnostic, MAX_FILE_BYTES};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const COMMON: &str = "common/v1alpha3";
const COLL: &str = "loj-collation/v1alpha1";

fn bound(h: &Value, e: &Value) -> bool {
    list(&h["sources"]).iter().any(|s| {
        s["id"] == e["source"]
            && list(&e["artifacts"])
                .iter()
                .all(|digest| list(&s["artifacts"]).iter().any(|a| a["digest"] == *digest))
    })
}

pub(super) fn bindings(h: &Value, evidence: &Value, c: Check, file: &str, f: &mut Findings) {
    for e in list(evidence) {
        if !bound(h, e) {
            f.error(
                c,
                "TYPE-03",
                COMMON,
                "Evidence must reference artifacts of its own Source",
                file,
                "",
            );
        }
    }
}

pub(super) fn validate_sources(h: &Value, f: &mut Findings) {
    for s in list(&h["sources"]) {
        let mut seen = HashSet::new();
        for a in list(&s["artifacts"]) {
            if !seen.insert(&a["digest"]) {
                f.error(
                    EVIDENCE,
                    "TYPE-02",
                    COMMON,
                    "Duplicate digest within Source",
                    "history.yaml",
                    "/sources",
                );
            }
        }
    }
    let mut refs = Vec::new();
    history::evidence_refs(h, String::new(), &mut refs);
    for (p, _) in refs {
        if let Some(e) = h.pointer(&p) {
            if e.get("artifacts").is_some() && !bound(h, e) {
                f.error(
                    EVIDENCE,
                    "TYPE-03",
                    COMMON,
                    "Unknown Source artifact",
                    "history.yaml",
                    &p,
                );
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reason {
    Unfixed,
    DigestMismatch,
    Unavailable,
    Variance,
    UnsupportedGlyph,
    Unverified,
    Ready,
}
impl Reason {
    fn name(self) -> &'static str {
        match self {
            Self::Unfixed => "unfixed",
            Self::DigestMismatch => "digestMismatch",
            Self::Unavailable => "unavailable",
            Self::Variance => "variance",
            Self::UnsupportedGlyph => "unsupportedGlyph",
            Self::Unverified => "unverified",
            Self::Ready => "",
        }
    }
}

struct Store<'a> {
    paths: DocumentPaths,
    cache: HashMap<String, Reason>,
    budget: crate::common::budget::ReadBudget,
    fetch: Option<crate::checks::Fetch<'a>>,
    used: bool,
}
impl Store<'_> {
    fn verify(&mut self, digest: &str) -> Reason {
        if let Some(r) = self.cache.get(digest) {
            return *r;
        }
        let Some(hex) = digest.strip_prefix("sha256:").filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || b"abcdef".contains(&b))
        }) else {
            return Reason::Unfixed;
        };
        let limit = (self.budget.remaining() as u64).min(MAX_FILE_BYTES);
        let bytes = match self.paths.artifact(hex) {
            Ok(path) => self.budget.read_file(&path).ok().flatten(),
            Err(e) if e.io && limit > 0 => self.fetch.as_mut().and_then(|fetch| {
                self.used = true;
                let bytes = fetch(hex, limit)?;
                let (data, exceeded) = self.budget.read(bytes.as_slice()).ok()?;
                (!exceeded).then_some(data)
            }),
            _ => None,
        };
        let result = match bytes {
            Some(bytes) if bytes.len() as u64 <= limit => {
                if format!("{:x}", Sha256::digest(&bytes)) == hex {
                    Reason::Ready
                } else {
                    Reason::DigestMismatch
                }
            }
            _ => Reason::Unavailable,
        };
        self.cache.insert(digest.into(), result);
        result
    }
    fn evidence(&mut self, h: &Value, values: &Value) -> Reason {
        let mut reason = Reason::Ready;
        if list(values).is_empty() {
            return Reason::Unfixed;
        }
        for e in list(values) {
            if crate::cancellation::checkpoint() {
                return Reason::Unavailable;
            }
            if list(&e["artifacts"]).is_empty() || !bound(h, e) {
                return Reason::Unfixed;
            }
            for d in list(&e["artifacts"]) {
                if crate::cancellation::checkpoint() {
                    return Reason::Unavailable;
                }
                reason = reason.min(self.verify(d.as_str().unwrap_or_default()));
            }
        }
        reason
    }
}

fn difference(a: &[char], b: &[char]) -> Option<Value> {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    if start == a.len() && start == b.len() {
        return None;
    }
    let tail = a[start..]
        .iter()
        .rev()
        .zip(b[start..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let left = &a[start..a.len() - tail];
    let right = &b[start..b.len() - tail];
    let both = || left.iter().chain(right).copied();
    let kind = if both().any(glyphs::selector) {
        "variationSelector"
    } else if both().any(glyphs::compat) {
        "compatibility"
    } else if left.is_empty() {
        "insertion"
    } else if right.is_empty() {
        "deletion"
    } else {
        "replacement"
    };
    Some(
        json!({"offset":start,"length":left.len(),"recorded":left.iter().collect::<String>(),"transcription":right.iter().collect::<String>(),"kind":kind}),
    )
}

struct Comparison<'a> {
    history: &'a Value,
    rev: &'a Value,
    notes: &'a [Value],
    kinds: &'a glyphs::SourceKinds,
    file: &'a str,
}
impl Comparison<'_> {
    fn compare(
        &self,
        id: &str,
        own: &str,
        display: &str,
        entry: &Value,
        store: &mut Store,
        f: &mut Findings,
    ) -> (&'static str, &'static str) {
        let mut reason = store.evidence(self.history, &entry["evidence"]);
        for v in list(&self.rev["text"]["variances"]) {
            if v.get("resolvedBy").is_none()
                && v["scope"]["nodes"]
                    .as_array()
                    .is_none_or(|nodes| nodes.iter().any(|n| n == id))
            {
                reason = reason.min(Reason::Variance);
            }
        }
        if reason != Reason::Ready {
            return ("undetermined", reason.name());
        }
        let mut mismatch = false;
        let transcription = entry.get("transcription");
        for (field, raw) in [("display", display), ("text", own)] {
            let a: Vec<_> = raw.replace("\r\n", "\n").chars().collect();
            let mut b: Vec<_> = transcription
                .and_then(|t| t[field].as_str())
                .unwrap_or_default()
                .replace("\r\n", "\n")
                .chars()
                .collect();
            // GLYPH-04 addresses original code points, before CRLF folding.
            let mut offset = 0;
            let mut chars = raw.chars().enumerate().peekable();
            while let Some((original, ch)) = chars.next() {
                if ch == '\r' && chars.peek().is_some_and(|(_, c)| *c == '\n') {
                    chars.next();
                }
                if ch == '〓' || b.get(offset) == Some(&'〓') {
                    let note = self.notes.iter().find(|n| {
                        n["node"] == id
                            && (n["field"] == "display") == (field == "display")
                            && n["offset"] == original
                            && n["recorded"] == ch.to_string()
                    });
                    if ch == '〓' && note.is_none() {
                        reason = reason.min(Reason::UnsupportedGlyph);
                        // The placeholder itself cannot establish a mismatch.
                        // Keep comparing the rest of this field and the other field.
                        if let Some(other) = b.get_mut(offset) {
                            *other = ch;
                        }
                    }
                    if let Some(n) = note.filter(|n| {
                        ch != '〓' && n["kind"] == "illegible" && n["basis"] == "otherSource"
                    }) {
                        let support = if glyphs::other_source_roles(n, self.kinds) {
                            store.evidence(self.history, &n["evidence"])
                        } else {
                            Reason::Unfixed
                        };
                        reason = reason.min(support);
                        b[offset] = ch;
                    }
                }
                offset += 1;
            }
            if transcription.is_some() {
                if let Some(mut diff) = difference(&a, &b) {
                    mismatch = true;
                    diff["node"] = json!(id);
                    diff["field"] = json!(field);
                    diff["revision"] = self.rev["id"].clone();
                    diff["evidence"] = entry["evidence"].clone();
                    let mut d = Diagnostic::error(
                        "SRCM-01",
                        COMMON,
                        format!("Transcription differs at {id} {field}"),
                    )
                    .at(self.file, None);
                    d.difference = Some(diff);
                    f.push(SM, d);
                }
            }
        }
        if mismatch {
            return ("mismatch", "");
        }
        if transcription.is_none() && entry["verification"]["state"] != "confirmed" {
            reason = reason.min(Reason::Unverified);
        }
        if reason != Reason::Ready {
            ("undetermined", reason.name())
        } else if transcription.is_none() {
            ("confirmed", "")
        } else {
            ("match", "")
        }
    }
}

/// How an optional file of a revision was read.
enum Optional {
    /// The file is not there.
    Missing,
    /// The file was read but violates its format (reported).
    Invalid,
    /// The file could not be read, or its version cannot be read (VAL-04).
    Unprocessable,
    Read(Value),
}

/// Why an optional file is unprocessable (VAL-04): under the format rule of
/// a collation record (COLL-01), else as an undetermined SRCM-01 note.
fn unprocessable(file: &str, message: impl Into<String>, f: &mut Findings) {
    if file.ends_with("/collation.yaml") {
        f.unprocessable(
            SM,
            Diagnostic::error("COLL-01", COLL, message).at_pointer(file, ""),
        );
    } else {
        f.note(
            SM,
            Class::Undetermined,
            "SRCM-01",
            COMMON,
            message,
            file,
            "",
        );
    }
}

// A missing optional file has different semantics from a refused or unreadable one.
fn optional(repo: &Path, store: &mut Store, file: &str, f: &mut Findings) -> Optional {
    let path = match store.paths.resolve_yaml(file) {
        Ok(p) => p,
        Err(e) if e.io && matches!(repo.join(file).try_exists(), Ok(false)) => {
            return Optional::Missing
        }
        Err(e) => {
            unprocessable(file, e.message, f);
            return Optional::Unprocessable;
        }
    };
    let Ok(Some(bytes)) = store.budget.read_file(&path) else {
        unprocessable(file, "Cannot read input within budget", f);
        return Optional::Unprocessable;
    };
    match crate::common::parse_yaml_bytes(bytes, crate::common::kind_prefix(&path)) {
        Loaded::Ok(v, _) => Optional::Read(v),
        Loaded::Invalid(msg, _) if file.ends_with("/collation.yaml") => {
            f.error(SM, "COLL-01", COLL, msg, file, "");
            Optional::Invalid
        }
        Loaded::Invalid(msg, _) | Loaded::Unreadable(msg) => {
            unprocessable(file, format!("Cannot read input: {msg}"), f);
            Optional::Unprocessable
        }
    }
}

/// The entry of each node the collation record lists once, and the nodes it
/// lists in two or more entries (COLL-01), which are matched to no entry.
type Entries<'a> = (HashMap<&'a str, &'a Value>, BTreeSet<&'a str>);

/// The entries of a collation record; `None` when its version is unknown
/// (VAL-04): then no entry is read, and the reason is reported under COLL-01.
fn entries<'a>(
    doc: &'a Value,
    h: &Value,
    texts: Option<&glyphs::Texts>,
    file: &str,
    f: &mut Findings,
) -> Option<Entries<'a>> {
    let mut entries = HashMap::new();
    let mut duplicates = BTreeSet::new();
    if doc["schemaVersion"] != COLL {
        f.unprocessable(
            SM,
            Diagnostic::error(
                "COLL-01",
                COLL,
                "Unsupported schemaVersion of the collation record",
            )
            .with_code("loj-collation/v1alpha1/unsupported-version")
            .at_pointer(file, "/schemaVersion"),
        );
        return None;
    }
    static V: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
    let schema = V.get_or_init(|| {
        crate::common::validator(
            include_str!(
                "../../../../vendor/loj-spec/schemas/loj-collation/v1alpha1/collation.schema.json"
            ),
            &[history::TYPES_V3],
        )
    });
    f.schema(schema, doc, file, |p, i| {
        if i.contains("/evidence/") {
            (SM, "TYPE-03", COMMON)
        } else if let Some((_, rule)) = crate::common::findings::common_type_rule(p) {
            (SM, rule, COMMON)
        } else {
            (SM, "COLL-01", COLL)
        }
    });
    if !schema.is_valid(doc) {
        return Some((entries, duplicates));
    }
    for (i, entry) in list(&doc["entries"]).iter().enumerate() {
        bindings(h, &entry["evidence"], SM, file, f);
        for (j, id) in list(&entry["nodes"])
            .iter()
            .enumerate()
            .filter_map(|(j, n)| Some((j, n.as_str()?)))
        {
            // One error per node outside the tree, and one per repeated node
            // however many entries list it.
            if texts.is_some_and(|t| !t.contains(id)) {
                f.error(
                    SM,
                    "COLL-01",
                    COLL,
                    format!("Node {id} is not in the semantic AST of the revision"),
                    file,
                    &format!("/entries/{i}/nodes/{j}"),
                );
            }
            if duplicates.contains(id) {
                continue;
            }
            if entries.insert(id, entry).is_some() {
                entries.remove(id);
                duplicates.insert(id);
                f.error(
                    SM,
                    "COLL-01",
                    COLL,
                    format!("Node {id} is listed in two or more entries"),
                    file,
                    &format!("/entries/{i}/nodes/{j}"),
                );
            }
        }
    }
    Some((entries, duplicates))
}

/// SRCM-01: the nodes in the gaps of a partial text, which are not compared,
/// and whether a gap without `nodes` leaves the rest undecided. A listed node
/// excludes itself and its descendants; a node not in the tree excludes none.
fn gaps(rev: &Value) -> (Vec<&str>, bool) {
    let gaps = list(&rev["text"]["gaps"]);
    let nodes = gaps
        .iter()
        .flat_map(|g| list(&g["nodes"]))
        .filter_map(Value::as_str)
        .collect();
    (nodes, gaps.iter().any(|g| g.get("nodes").is_none()))
}

fn in_gap(node: &str, gaps: &[&str]) -> bool {
    gaps.iter().any(|g| {
        node.strip_prefix(g)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

pub(super) fn check(
    repo: &Path,
    h: &Value,
    asts: &HashMap<String, Option<Value>>,
    fetch: Option<crate::checks::Fetch<'_>>,
    budget: crate::common::budget::ReadBudget,
    f: &mut Findings,
) -> Value {
    let mut nodes = Vec::new();
    let mut matched = 0;
    let mut confirmed = 0;
    let Ok(paths) = DocumentPaths::new(&repo.join("history.yaml")) else {
        f.incomplete.insert(SM);
        return json!({"nodes":[],"matched":0,"confirmed":0,"networkUsed":false});
    };
    let mut store = Store {
        paths,
        cache: HashMap::new(),
        budget,
        fetch,
        used: false,
    };
    let kinds = glyphs::source_kinds(&h["sources"]);
    let mut seen = HashSet::new();
    if !h["revisions"].is_array() {
        f.incomplete.insert(SM);
    }
    for rev in list(&h["revisions"]) {
        if crate::cancellation::checkpoint() {
            break;
        }
        if rev["text"]["status"] == "absent" {
            continue;
        }
        let Some(id) = rev["id"]
            .as_str()
            .filter(|s| history::valid_revision_id(s) && seen.insert(*s))
        else {
            f.incomplete.insert(SM);
            continue;
        };
        let file = format!("versions/{id}/collation.yaml");
        let notes_path = format!("versions/{id}/glyphs.yaml");
        let texts = asts
            .get(id)
            .and_then(Option::as_ref)
            .map(glyphs::Texts::from_ast);
        let doc = optional(repo, &mut store, &file, f);
        let mut entries = (HashMap::new(), BTreeSet::new());
        // SRCM-01: an unprocessable collation record is not read; every node
        // of the revision is undetermined (`unprocessableCollation`).
        let mut unprocessable = matches!(doc, Optional::Unprocessable);
        if let Optional::Read(d) = &doc {
            if h["schemaVersion"] != HISTORY_V2 {
                f.note(
                    SM,
                    Class::Undetermined,
                    "CORE-05",
                    COMMON,
                    "Collation requires combination 13",
                    &file,
                    "",
                );
            } else if let Some(read) = self::entries(d, h, texts.as_ref(), &file, f) {
                entries = read;
            } else {
                unprocessable = true;
            }
        }
        let Some(texts) = texts else {
            f.note(
                SM,
                Class::Undetermined,
                "SRCM-01",
                COMMON,
                format!("No L1 tree for revision {id}"),
                &file,
                "",
            );
            continue;
        };
        let glyphs = optional(repo, &mut store, &notes_path, f);
        let notes = match &glyphs {
            Optional::Missing => &[][..],
            Optional::Invalid | Optional::Unprocessable => continue,
            Optional::Read(d)
                if d["revision"] == id
                    && glyphs::version(d)
                        .and_then(glyphs::validator)
                        .is_some_and(|v| v.is_valid(d)) =>
            {
                list(&d["notes"])
            }
            Optional::Read(_) => {
                f.note(
                    SM,
                    Class::Undetermined,
                    "SRCM-01",
                    COMMON,
                    "Unusable glyph notes",
                    &notes_path,
                    "",
                );
                continue;
            }
        };
        let (gap_nodes, unresolved_gap) = gaps(rev);
        let (entries, duplicates) = &entries;
        let comparison = Comparison {
            history: h,
            rev,
            notes,
            kinds: &kinds,
            file: &file,
        };
        for (node, (text, display, _)) in texts.nodes.into_iter().collect::<BTreeMap<_, _>>() {
            if crate::cancellation::checkpoint() {
                break;
            }
            if text.is_empty() && display.is_empty() || in_gap(&node, &gap_nodes) {
                continue;
            }
            f.applicable.insert(SM);
            let (result, reason) = if unresolved_gap {
                ("undetermined", "unresolvedGap")
            } else if unprocessable {
                ("undetermined", "unprocessableCollation")
            } else if duplicates.contains(node.as_str()) {
                ("undetermined", "duplicateEntry")
            } else {
                match entries.get(node.as_str()) {
                    Some(e) => comparison.compare(&node, &text, &display, e, &mut store, f),
                    None => ("undetermined", "missingEntry"),
                }
            };
            let mut item = json!({"revision":id,"node":node,"result":result});
            match result {
                "match" => matched += 1,
                "confirmed" => confirmed += 1,
                "undetermined" => {
                    item["reason"] = json!(reason);
                    f.note(
                        SM,
                        Class::Undetermined,
                        "SRCM-01",
                        COMMON,
                        format!("{id} {node}: {reason}"),
                        &file,
                        "",
                    );
                }
                _ => {}
            }
            nodes.push(item);
        }
    }
    json!({"nodes":nodes,"matched":matched,"confirmed":confirmed,"networkUsed":store.used})
}

/// SRCM-01: a listed gap node excludes itself and its descendants only.
#[test]
fn gap_nodes_exclude_their_descendants() {
    let rev = json!({"text": {"gaps": [
        {"text": "a", "nodes": ["R/main/article/1", "R/main/article/66:68"]},
    ]}});
    let (nodes, unresolved) = gaps(&rev);
    assert!(!unresolved);
    assert!(in_gap("R/main/article/1", &nodes));
    assert!(in_gap("R/main/article/1/paragraph/1", &nodes));
    assert!(!in_gap("R/main/article/10", &nodes));
    assert!(!in_gap("R/main", &nodes));
    assert!(in_gap("R/main/article/66:68", &nodes));
    assert!(!in_gap("R/main/article/67", &nodes));
    let (_, unresolved) = gaps(&json!({"text": {"gaps": [{"text": "a"}]}}));
    assert!(unresolved);
}

#[test]
fn differences_use_code_points_and_preserve_lone_cr() {
    let diff = |a: &str, b: &str| {
        difference(
            &a.chars().collect::<Vec<_>>(),
            &b.chars().collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        diff("😀\r字", "😀字"),
        Some(json!({"kind":"deletion","offset":1,"length":1,"recorded":"\r","transcription":""}))
    );
    assert_eq!(diff("aa", "aaa").unwrap()["kind"], "insertion");
    assert_eq!(
        diff("神", "神\u{e0100}").unwrap()["kind"],
        "variationSelector"
    );
    assert!(diff("合", "合").is_none());
}
