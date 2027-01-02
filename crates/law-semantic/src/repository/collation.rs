//! COLL-01 and SRCM-01..04 (common/v1alpha3 12-source-match.md; every
//! diagnostic cites SRCM-01, as the requirement prescribes). Compare only the
//! text of the current node.
use super::{
    glyphs::{self, Field, NodeText},
    history::{self, list},
    json, Check, Class, Findings, HashMap, HashSet, Loaded, Path, Value, EVIDENCE, SM,
};
use crate::common::{documents::DocumentPaths, Diagnostic, MAX_FILE_BYTES};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// The version the findings are written with; a Record of a later common
/// version has them reported under that one (see `check_with_fetch`).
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

/// The code points of `raw` with each CRLF as LF.
fn folded(raw: &str) -> Vec<char> {
    raw.replace("\r\n", "\n").chars().collect()
}

/// The positions of the LF of each CRLF of `raw`, in code points.
fn line_feeds(raw: &str) -> Vec<usize> {
    let mut previous = ' ';
    let mut found = Vec::new();
    for (i, c) in raw.chars().enumerate() {
        if previous == '\r' && c == '\n' {
            found.push(i);
        }
        previous = c;
    }
    found
}

/// SRCM-03: a position in a string, after each CRLF became LF. A position
/// between CR and LF is that of the LF, where no base can start.
fn folded_offset(line_feeds: &[usize], offset: usize) -> usize {
    offset - line_feeds.partition_point(|lf| *lf <= offset)
}

/// SRCM-03: each recorded ruby with the first transcribed one at the same
/// place that no other was paired with, then the transcribed ones that are
/// left, all in the order of their places.
fn pair_rubies<'a>(
    recorded: &'a [glyphs::Ruby],
    transcribed: &'a [glyphs::Ruby],
) -> Vec<(Option<usize>, Option<usize>, &'a glyphs::Ruby)> {
    let mut places: HashMap<(usize, &str), VecDeque<usize>> = HashMap::new();
    for (i, r) in transcribed.iter().enumerate() {
        places.entry((r.offset, &r.base)).or_default().push_back(i);
    }
    let mut pairs = Vec::new();
    for (i, r) in recorded.iter().enumerate() {
        let other = places
            .get_mut(&(r.offset, r.base.as_str()))
            .and_then(VecDeque::pop_front);
        pairs.push((Some(i), other, r));
    }
    let mut left: Vec<usize> = places.into_values().flatten().collect();
    left.sort_unstable();
    pairs.extend(left.into_iter().map(|i| (None, Some(i), &transcribed[i])));
    pairs.sort_by_key(|(.., r)| r.offset);
    pairs
}

struct Comparison<'a> {
    history: &'a Value,
    rev: &'a Value,
    notes: &'a [Value],
    kinds: &'a glyphs::SourceKinds,
    file: &'a str,
}
impl Comparison<'_> {
    /// SRCM-03: take into the transcription `b` of the string `raw` the
    /// characters that a glyph note of `field` read in another source.
    /// Returns why the string is undetermined, or `Ready`.
    fn adopt(
        &self,
        id: &str,
        field: Field,
        raw: &str,
        b: &mut [char],
        store: &mut Store,
    ) -> Reason {
        let mut reason = Reason::Ready;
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
                        && Field::of(n) == Some(field)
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
        reason
    }

    fn differs(&self, id: &str, field: &str, mut diff: Value, entry: &Value, f: &mut Findings) {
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

    /// SRCM-03: the rubies of a node whose `text` equals its transcription.
    /// `before` and `after` are the folded transcription before and after
    /// characters were taken into it. Returns whether a ruby differs, and
    /// why one is undetermined.
    fn rubies(
        &self,
        id: &str,
        node: &NodeText,
        (before, after): (&[char], &[char]),
        entry: &Value,
        store: &mut Store,
        f: &mut Findings,
    ) -> (bool, Reason) {
        let transcription = &entry["transcription"];
        let raw = line_feeds(&node.own);
        let recorded: Vec<_> = node
            .rubies
            .iter()
            .map(|r| glyphs::Ruby {
                offset: folded_offset(&raw, r.offset),
                ..r.clone()
            })
            .collect();
        let raw = line_feeds(transcription["text"].as_str().unwrap_or_default());
        let transcribed: Vec<_> = glyphs::rubies(&transcription["rubies"])
            .into_iter()
            .map(|r| {
                let offset = folded_offset(&raw, r.offset);
                let taken = |(k, c): (usize, char)| match offset.checked_add(k) {
                    Some(at) if c == '〓' && before.get(at) == Some(&'〓') => {
                        after.get(at).copied().unwrap_or(c)
                    }
                    _ => c,
                };
                glyphs::Ruby {
                    offset,
                    base: r.base.chars().enumerate().map(taken).collect(),
                    text: r.text,
                }
            })
            .collect();
        let (mut mismatch, mut reason) = (false, Reason::Ready);
        for (left, right, place) in pair_rubies(&recorded, &transcribed) {
            if crate::cancellation::checkpoint() {
                break;
            }
            let a = left.map_or("", |i| &recorded[i].text);
            let original = right.map_or("", |i| &transcribed[i].text);
            let mut b = folded(original);
            if let (Some(i), Some(_)) = (left, right) {
                reason = reason.min(self.adopt(id, Field::Ruby(i), a, &mut b, store));
            }
            if let Some(mut diff) = difference(&folded(a), &b) {
                mismatch = true;
                diff["offset"] = json!(place.offset);
                diff["length"] = json!(place.base.chars().count());
                diff["recorded"] = json!(a);
                diff["transcription"] = json!(original);
                self.differs(id, "ruby", diff, entry, f);
            }
        }
        (mismatch, reason)
    }

    fn compare(
        &self,
        id: &str,
        node: &NodeText,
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
        // SRCM-03: a figure has no characters to compare; its transcription is
        // an error of the record (COLL-01).
        let transcription = entry.get("transcription").filter(|_| !node.figure);
        for (name, field, raw) in [
            ("display", Field::Display, &node.display),
            ("text", Field::Text, &node.own),
        ] {
            let before = folded(
                transcription
                    .and_then(|t| t[name].as_str())
                    .unwrap_or_default(),
            );
            let mut b = before.clone();
            let undetermined = self.adopt(id, field, raw, &mut b, store);
            reason = reason.min(undetermined);
            if transcription.is_none() {
                continue;
            }
            if let Some(diff) = difference(&folded(raw), &b) {
                mismatch = true;
                self.differs(id, name, diff, entry, f);
            } else if field == Field::Text && undetermined == Reason::Ready {
                let (differ, why) = self.rubies(id, node, (&before, &b), entry, store, f);
                mismatch |= differ;
                reason = reason.min(why);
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
    let mut transcribed = HashSet::new();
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
            if entry.get("transcription").is_some()
                && texts.and_then(|t| t.get(id)).is_some_and(|n| n.figure)
                && transcribed.insert(id)
            {
                f.error(
                    SM,
                    "COLL-01",
                    COLL,
                    format!("Figure {id} must not have a transcription"),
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
            if !super::since_v2(h) {
                f.note(
                    SM,
                    Class::Undetermined,
                    "CORE-05",
                    COMMON,
                    "Collation requires a combination with loj-history/v1alpha2 or later",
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
        for (node, text) in texts.nodes.into_iter().collect::<BTreeMap<_, _>>() {
            if crate::cancellation::checkpoint() {
                break;
            }
            // A figure is compared although it has no text (FIG-02).
            let blank = text.own.is_empty() && text.display.is_empty() && !text.figure;
            if blank || in_gap(&node, &gap_nodes) {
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
                    Some(e) => comparison.compare(&node, &text, e, &mut store, f),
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

#[test]
fn ruby_places_are_folded_and_paired_once_each() {
    // CR 1, LF 2; CR 4 alone.
    let feeds = line_feeds("旗\r\n竿\r側");
    assert_eq!(feeds, [2]);
    let at = |o| folded_offset(&feeds, o);
    assert_eq!([at(0), at(1), at(2), at(3), at(4)], [0, 1, 1, 2, 3]);
    // The schema bounds no offset.
    assert_eq!(at(usize::MAX), usize::MAX - 1);
    let ruby = |offset, base: &str, text: &str| glyphs::Ruby {
        offset,
        base: base.into(),
        text: text.into(),
    };
    let recorded = [ruby(1, "竿", "a"), ruby(5, "梯子", "b")];
    let transcribed = [
        ruby(5, "梯", "b"),
        ruby(1, "竿", "x"),
        ruby(1, "竿", "a"),
        ruby(0, "旗", "c"),
    ];
    let pairs: Vec<_> = pair_rubies(&recorded, &transcribed)
        .into_iter()
        .map(|(a, b, _)| (a, b))
        .collect();
    assert_eq!(
        pairs,
        [
            (None, Some(3)),
            (Some(0), Some(1)),
            (None, Some(2)),
            (Some(1), None),
            (None, Some(0)),
        ]
    );
}
