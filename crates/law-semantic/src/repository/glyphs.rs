//! L3 evidence of `glyphs.yaml` (loj-glyphs/v1alpha1 and v1alpha2).
//!
//! loj-glyphs/v1alpha2 adds one rule to GLYPH-06: a K0-only compatibility
//! ideograph (see `k0_only`) is never `selected`; the unified ideograph is
//! placed and the note is `ambiguous`. Each notes file is checked under the
//! version it declares, and its diagnostics carry that version.
use super::history::list;
use super::{EVIDENCE as EV, GLYPHS, GLYPHS_V2, GLYPHS_V3};
use crate::common::findings::{common_type_rule, Findings};
use crate::common::{load_yaml, Check, Loaded, COMMON};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Source ID -> Source `kind` (empty when absent) of the file that holds the
/// Sources the notes point to; `None` when the ID is listed with two kinds.
pub(crate) type SourceKinds = HashMap<String, Option<String>>;

/// The kinds of the `sources` of a history manifest or registry record. An ID
/// listed with two different kinds is still a Source (TYPE-03) but has no
/// kind, so the order of the duplicates cannot decide GLYPH-05.
pub(crate) fn source_kinds(sources: &Value) -> SourceKinds {
    let mut kinds = SourceKinds::new();
    for s in list(sources) {
        let Some(id) = s["id"].as_str() else { continue };
        let kind = s["kind"].as_str().unwrap_or("").to_owned();
        kinds
            .entry(id.to_owned())
            .and_modify(|k| {
                if k.as_ref() != Some(&kind) {
                    *k = None;
                }
            })
            .or_insert(Some(kind));
    }
    kinds
}

/// Whether a note satisfies this part of GLYPH-05 (`true` for a note it does
/// not concern): an `illegible` note with `basis: otherSource` points to two or
/// more distinct Sources (by ID; citing one twice counts once): one of the
/// promulgated text (`promulgation` or `officialCorrection`) and another that
/// is not of kind `egov` or `index`. Any other note satisfies this. Sources
/// that are not in `kinds` (TYPE-03 reports them) or have no single kind count
/// for neither.
///
/// A Source without `kind` (a schema error, TYPE-02) is not excluded as a
/// draft: only `egov` and `index` are named by the rule.
///
/// A promulgated Source is itself not a draft, so the pair exists exactly when
/// one promulgated Source and two distinct non-draft Sources are cited. This
/// is linear in the evidence, whose length only the file size bounds.
pub(crate) fn other_source_evidence(note: &Value, kinds: &SourceKinds) -> bool {
    if note["kind"] != "illegible" || note["basis"] != "otherSource" {
        return true;
    }
    let mut promulgated = false;
    let mut non_draft = HashSet::new();
    for s in list(&note["evidence"])
        .iter()
        .filter_map(|e| e["source"].as_str())
    {
        let Some(Some(kind)) = kinds.get(s) else {
            continue;
        };
        if !matches!(kind.as_str(), "egov" | "index") {
            non_draft.insert(s);
            promulgated |= matches!(kind.as_str(), "promulgation" | "officialCorrection");
        }
    }
    promulgated && non_draft.len() >= 2
}

/// GLYPH-05 of loj-glyphs/v1alpha3 (`true` for a note it does not concern):
/// every evidence entry of an `illegible` note with `basis: otherSource` has a
/// `role`; each role occurs at least once; a `role: illegible` entry points to
/// the promulgated text (`promulgation` or `officialCorrection`), and a
/// `role: readable` entry points to a Source that is none of the illegible
/// entries' Sources and is not of kind `egov` or `index`. Sources that are not
/// in `kinds` or have no single kind satisfy neither role.
pub(crate) fn other_source_roles(note: &Value, kinds: &SourceKinds) -> bool {
    if note["kind"] != "illegible" || note["basis"] != "otherSource" {
        return true;
    }
    let evidence = list(&note["evidence"]);
    let kind = |e: &Value| match e["source"].as_str().and_then(|s| kinds.get(s)) {
        Some(Some(k)) => Some(k.as_str()),
        _ => None,
    };
    let illegible: HashSet<&str> = evidence
        .iter()
        .filter(|e| e["role"] == "illegible")
        .filter_map(|e| e["source"].as_str())
        .collect();
    let (mut seen_illegible, mut seen_readable) = (false, false);
    for e in evidence {
        let ok = match e["role"].as_str() {
            Some("illegible") => {
                seen_illegible = true;
                matches!(kind(e), Some("promulgation" | "officialCorrection"))
            }
            Some("readable") => {
                seen_readable = true;
                e["source"].as_str().is_some_and(|s| !illegible.contains(s))
                    && kind(e).is_some_and(|k| !matches!(k, "egov" | "index"))
            }
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    seen_illegible && seen_readable
}

/// GLYPH-05 for an `illegible` note read in another source, under the rule of
/// the version of its notes file.
pub(crate) fn other_source_supported(version: &str, note: &Value, kinds: &SourceKinds) -> bool {
    if version == GLYPHS_V3 {
        other_source_roles(note, kinds)
    } else {
        other_source_evidence(note, kinds)
    }
}

pub const SCHEMA: &str =
    include_str!("../../../../vendor/loj-spec/schemas/loj-glyphs/v1alpha1/glyphs.schema.json");
pub const SCHEMA_V2: &str =
    include_str!("../../../../vendor/loj-spec/schemas/loj-glyphs/v1alpha2/glyphs.schema.json");

/// The supported glyph-notes version a document declares, if any.
pub(crate) fn version(doc: &Value) -> Option<&'static str> {
    match doc["schemaVersion"].as_str() {
        Some(GLYPHS) => Some(GLYPHS),
        Some(GLYPHS_V3) => Some(GLYPHS_V3),
        Some(GLYPHS_V2) => Some(GLYPHS_V2),
        _ => None,
    }
}

/// The schema of a supported version; `None` for any other, so that a
/// version added to [`version`] without a schema is never checked as another.
pub(super) fn validator(version: &str) -> Option<&'static jsonschema::Validator> {
    static V1: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
    static V2: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
    static V3: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
    let types = super::history::TYPES;
    match version {
        GLYPHS => Some(V1.get_or_init(|| crate::common::validator(SCHEMA, &[types]))),
        GLYPHS_V3 => Some(V3.get_or_init(|| {
            crate::common::validator(
                include_str!(
                    "../../../../vendor/loj-spec/schemas/loj-glyphs/v1alpha3/glyphs.schema.json"
                ),
                &[super::history::TYPES_V3],
            )
        })),
        GLYPHS_V2 => Some(V2.get_or_init(|| crate::common::validator(SCHEMA_V2, &[types]))),
        _ => None,
    }
}

/// The condition of the v1alpha3 schema that `ruby` goes with `field: ruby`
/// only (GLYPH-04); the other conditions on a note are GLYPH-05.
const RUBY_INDEX: &str = "/properties/notes/items/allOf/10/";

fn classify(
    schema_path: &str,
    instance: &str,
    glyphs: &'static str,
) -> (Check, &'static str, &'static str) {
    if glyphs == GLYPHS_V3 {
        if schema_path.starts_with(RUBY_INDEX) {
            return (EV, "GLYPH-04", glyphs);
        }
        // GLYPH-05 gives the evidence of a note read in another source a
        // `role`; the other errors in an evidence entry are TYPE-03.
        if schema_path.starts_with("/properties/notes/items/allOf/")
            || instance.rsplit('/').next() == Some("role")
        {
            return (EV, "GLYPH-05", glyphs);
        }
        if instance.contains("/evidence/") {
            return (EV, "TYPE-03", super::collation::COMMON);
        }
    }
    if let Some((check, rule)) = common_type_rule(schema_path) {
        if !schema_path.contains("/$defs/revisionId") {
            return (check, rule, COMMON);
        }
    }
    let field = instance.rsplit('/').next().unwrap_or("");
    if schema_path.starts_with("/properties/notes/items/allOf/")
        || matches!(
            field,
            "candidates" | "basis" | "description" | "kind" | "id"
        )
        || instance.contains("/candidates/")
    {
        return (EV, "GLYPH-05", glyphs);
    }
    if matches!(field, "node" | "offset" | "recorded" | "field" | "ruby") {
        return (EV, "GLYPH-04", glyphs);
    }
    (EV, "GLYPH-01", glyphs)
}

/// The strings of one node that notes address.
#[derive(Default)]
pub(crate) struct NodeText {
    /// Own text, children excluded.
    pub(crate) own: String,
    pub(crate) display: String,
    /// `display` holds characters of its own, not a token of the own text.
    pub(super) heading: bool,
    /// The place of a figure, which has no characters (FIG-02).
    pub(super) figure: bool,
    /// The `rubies` of the node (RUBY-02), in order.
    pub(super) rubies: Vec<Ruby>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ruby {
    pub(super) offset: usize,
    pub(super) base: String,
    pub(super) text: String,
}

/// The items of a `rubies` list. One that breaks its schema, which reports
/// it, is read as empty strings or left out.
pub(super) fn rubies(value: &Value) -> Vec<Ruby> {
    list(value)
        .iter()
        .filter_map(|r| {
            Some(Ruby {
                offset: r["offset"].as_u64().and_then(|o| usize::try_from(o).ok())?,
                base: r["base"].as_str().unwrap_or("").to_owned(),
                text: r["text"].as_str().unwrap_or("").to_owned(),
            })
        })
        .collect()
}

/// Text addressed by notes, per node ID.
pub(crate) struct Texts {
    pub(super) nodes: HashMap<String, NodeText>,
}

impl Texts {
    pub(crate) fn from_ast(ast: &Value) -> Texts {
        fn walk(n: &Value, out: &mut HashMap<String, NodeText>) {
            let mut own = String::new();
            for c in n["content"].as_array().into_iter().flatten() {
                if let Some(t) = c["text"].as_str() {
                    own.push_str(t);
                } else {
                    walk(c, out);
                }
            }
            // Headings and the title carry their own characters in `display`.
            let heading = matches!(
                n["kind"].as_str().unwrap_or(""),
                "Law"
                    | "Part"
                    | "Chapter"
                    | "Section"
                    | "Subsection"
                    | "Division"
                    | "Article"
                    | "SupplementaryProvision"
                    | "AppendedMaterial"
            );
            if let Some(id) = n["id"].as_str() {
                let display = n["display"].as_str().unwrap_or("").to_owned();
                let node = NodeText {
                    own,
                    display,
                    heading,
                    figure: n["kind"] == "Figure",
                    rubies: rubies(&n["rubies"]),
                };
                out.insert(id.to_owned(), node);
            }
        }
        let mut nodes = HashMap::new();
        walk(&ast["root"], &mut nodes);
        Texts { nodes }
    }
    pub(crate) fn get(&self, id: &str) -> Option<&NodeText> {
        self.nodes.get(id)
    }
    pub(crate) fn contains(&self, id: &str) -> bool {
        self.nodes.contains_key(id)
    }
    /// Every node ID of the version.
    pub(crate) fn ids(&self) -> Vec<String> {
        self.nodes.keys().cloned().collect()
    }
}

pub(super) fn compat(c: char) -> bool {
    matches!(c as u32, 0xF900..=0xFA6D | 0xFA70..=0xFAD9 | 0x2F800..=0x2FA1D)
        && !matches!(
            c as u32,
            0xFA0E
                | 0xFA0F
                | 0xFA11
                | 0xFA13
                | 0xFA14
                | 0xFA1F
                | 0xFA21
                | 0xFA23
                | 0xFA24
                | 0xFA27
                | 0xFA28
                | 0xFA29
        )
}
pub(super) fn selector(c: char) -> bool {
    matches!(c as u32, 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}
fn forbidden(c: char) -> bool {
    matches!(c as u32, 0xFFFD | 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD)
}

/// Check the glyph notes of one revision. `notes` is the glyphNotes path
/// (relative to the repository), `ast` the package AST when L1 passed.
pub(crate) fn check(
    repo: &Path,
    revision: &str,
    notes: Option<&str>,
    ast: Option<&Value>,
    sources: &SourceKinds,
    history: &Value,
    f: &mut Findings,
) {
    f.applicable.insert(EV);
    // No glyph-note judgment is possible without the L1 node model.
    let Some(ast) = ast else {
        f.note(
            EV,
            crate::common::Class::Undetermined,
            "GLYPH-11",
            GLYPHS,
            "glyph notes cannot be checked without an L1-valid package",
            "history.yaml",
            "/revisions",
        );
        return;
    };
    let file = notes.unwrap_or("");
    let doc = notes.and_then(|n| load(repo, n, f));
    // Unreadable or unknown-version notes cannot prove that a glyph is unnoted.
    if notes.is_some() && doc.is_none() {
        return;
    }
    // Without a notes file the rules are cited from v1alpha1, where they are the same.
    let sv = doc.as_ref().and_then(version).unwrap_or(GLYPHS);
    let entries = doc.as_ref().map_or(&[][..], |d| list(&d["notes"]));
    if let Some(d) = &doc {
        document(d, entries, revision, file, sources, sv, f);
        if sv == GLYPHS_V3 {
            for note in entries {
                super::collation::bindings(history, &note["evidence"], EV, file, f);
            }
        }
    }
    // GLYPH-11 / VAL-02: notes address L1 node IDs; without a valid AST they are not judged.
    let texts = Texts::from_ast(ast);
    let covered = located(entries, &texts, file, sv, f);
    // Only the combinations of loj-history/v1alpha2 and later have
    // loj-glyphs/v1alpha3, which notes rubies.
    let rubies = super::since_v2(history);
    unnoted(&texts, &covered, rubies, file, sv, f);
}

/// VAL-04: without its bytes the notes file `n` is unreadable input. The
/// reason has the newest glyph-notes version, as for an unknown one, and the
/// evidence cannot be judged.
pub(crate) fn unreadable(n: &str, why: impl Into<String>, f: &mut Findings) {
    f.applicable.insert(EV);
    f.unprocessable(
        EV,
        crate::common::Diagnostic::error("GLYPH-01", super::GLYPHS_V3, why).at_pointer(n, ""),
    );
}

/// GLYPH-01: read the notes file `n`. `None` when it cannot be used.
fn load(repo: &Path, n: &str, f: &mut Findings) -> Option<Value> {
    if let Err(e) = std::fs::metadata(repo.join(n)) {
        unreadable(n, e.to_string(), f);
        return None;
    }
    let Some(path) = crate::common::documents::DocumentPaths::new(&repo.join("history.yaml"))
        .ok()
        .and_then(|mut paths| paths.resolve_yaml(n).ok())
    else {
        f.note(
            EV,
            crate::common::Class::Undetermined,
            "GLYPH-01",
            GLYPHS,
            "Cannot resolve notes within repository",
            n,
            "",
        );
        return None;
    };
    match load_yaml(&path) {
        Loaded::Unreadable(e) => {
            unreadable(n, e, f);
            None
        }
        Loaded::Invalid(e, version) => {
            f.error(EV, "GLYPH-01", version, e, n, "");
            None
        }
        Loaded::Ok(v, _) => {
            let Some((sv, schema)) = version(&v).and_then(|sv| Some((sv, validator(sv)?))) else {
                f.unprocessable(
                    EV,
                    // VAL-04: the newest glyph-notes version of the
                    // combinations of common/v1alpha3 and v1alpha4.
                    crate::common::Diagnostic::error(
                        "GLYPH-01",
                        super::GLYPHS_V3,
                        "unsupported schemaVersion",
                    )
                    .at_pointer(n, "/schemaVersion"),
                );
                f.incomplete.insert(EV);
                return None;
            };
            f.schema(schema, &v, n, |p, i| classify(p, i, sv));
            Some(v)
        }
    }
}

/// GLYPH-01 (the revision), GLYPH-05 (note ids, candidates) and TYPE-03
/// (Evidence sources): what the notes file says without the AST.
fn document(
    d: &Value,
    list: &[Value],
    revision: &str,
    file: &str,
    sources: &SourceKinds,
    sv: &'static str,
    f: &mut Findings,
) {
    if d["revision"].as_str().is_some_and(|r| r != revision) {
        f.error(
            EV,
            "GLYPH-01",
            sv,
            format!("notes are for revision {}, not {revision}", d["revision"]),
            file,
            "/revision",
        );
    }
    let mut ids = HashSet::new();
    for (i, n) in list.iter().enumerate() {
        let p = format!("/notes/{i}");
        if let Some(id) = n["id"].as_str() {
            if !ids.insert(id) {
                f.error(
                    EV,
                    "GLYPH-05",
                    sv,
                    format!("duplicate note id {id}"),
                    file,
                    &p,
                );
            }
        }
        for (j, e) in n["evidence"].as_array().into_iter().flatten().enumerate() {
            if let Some(s) = e["source"].as_str() {
                if !sources.contains_key(s) {
                    f.error(
                        EV,
                        "TYPE-03",
                        COMMON,
                        format!("Evidence source {s} is not a Source of the history manifest"),
                        file,
                        &format!("{p}/evidence/{j}"),
                    );
                }
            }
        }
        if let Some(recorded) = n["recorded"].as_str() {
            let matches = if recorded.chars().any(selector) {
                n["ivd"]["sequence"].as_str().is_some_and(|sequence| {
                    sequence
                        .split(' ')
                        .map(|hex| u32::from_str_radix(hex, 16).ok())
                        .eq(recorded.chars().map(|c| Some(u32::from(c))))
                })
            } else {
                n.get("ivd").is_none()
            };
            if !matches {
                f.error(
                    EV,
                    "GLYPH-05",
                    sv,
                    "IVD sequence must match recorded text with a variation selector",
                    file,
                    &format!("{p}/ivd"),
                );
            }
        }
        if !other_source_supported(sv, n, sources) {
            f.error(
                EV,
                "GLYPH-05",
                sv,
                if sv == GLYPHS_V3 {
                    "an illegible note read in another source needs an illegible place in the promulgated text and a readable place in a distinct non-draft source"
                } else {
                    "an illegible note read in another source needs the promulgated text and a distinct non-draft source"
                },
                file,
                &format!("{p}/evidence"),
            );
        }
        // GLYPH-06 (v1alpha2): a K0-only compatibility ideograph is not selected.
        if sv != GLYPHS
            && n["kind"] == "selected"
            && n["recorded"]
                .as_str()
                .is_some_and(|r| r.chars().any(super::k0_only::k0_only))
        {
            f.error(
                EV,
                "GLYPH-06",
                sv,
                "a K0-only compatibility ideograph must not be selected; place the unified ideograph as ambiguous",
                file,
                &format!("{p}/kind"),
            );
        }
        if n["kind"] == "ambiguous" && n["recorded"] != "〓" {
            let has = n["candidates"]
                .as_array()
                .is_some_and(|c| c.contains(&n["recorded"]));
            if !has {
                f.error(
                    EV,
                    "GLYPH-05",
                    sv,
                    "candidates must include the recorded text",
                    file,
                    &format!("{p}/candidates"),
                );
            }
        }
    }
}

/// GLYPH-04: where `recorded` is in `text`, if it is at code point `offset`.
/// The offset comes from the input: it may exceed any text, or `usize`.
pub(crate) fn recorded_at(
    text: &[char],
    offset: u64,
    recorded: &[char],
) -> Option<std::ops::Range<usize>> {
    let start = usize::try_from(offset).ok()?;
    let range = start..start.checked_add(recorded.len())?;
    let splits_crlf =
        |i: usize| i > 0 && text.get(i - 1) == Some(&'\r') && text.get(i) == Some(&'\n');
    if splits_crlf(range.start) || splits_crlf(range.end) {
        return None;
    }
    (text.get(range.clone()) == Some(recorded)).then_some(range)
}

/// The string of a node that a note is about (GLYPH-04).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Field {
    Text,
    Display,
    /// The index in the `rubies` of the node (loj-glyphs/v1alpha3).
    Ruby(usize),
}

impl Field {
    /// The field of a note; `None` for `field: ruby` without a usable
    /// index. Any other value is read as the default, `text`.
    pub(super) fn of(note: &Value) -> Option<Field> {
        match note["field"].as_str() {
            Some("display") => Some(Field::Display),
            Some("ruby") => {
                let index = note["ruby"].as_u64()?;
                // An index beyond `usize` is beyond every list.
                Some(Field::Ruby(usize::try_from(index).unwrap_or(usize::MAX)))
            }
            _ => Some(Field::Text),
        }
    }
}

/// Code point ranges that notes cover, per node ID and field.
type Covered = HashMap<(String, Field), Vec<(usize, usize)>>;

/// GLYPH-04: each note names a node of this version and the recorded text is
/// at its offset. Returns what the notes cover.
fn located(
    list: &[Value],
    texts: &Texts,
    file: &str,
    sv: &'static str,
    f: &mut Findings,
) -> Covered {
    let mut covered = Covered::new();
    for (i, n) in list.iter().enumerate() {
        let p = format!("/notes/{i}");
        let (Some(node), Some(offset), Some(recorded)) = (
            n["node"].as_str(),
            n["offset"].as_u64(),
            n["recorded"].as_str(),
        ) else {
            continue;
        };
        // Before v1alpha3, `ruby` is no field (the schema reports it).
        let field = if sv == GLYPHS_V3 || n["field"] != "ruby" {
            Field::of(n)
        } else {
            Some(Field::Text)
        };
        // The schema reports a missing index.
        let Some(field) = field else { continue };
        let Some(text) = texts.nodes.get(node) else {
            f.error(
                EV,
                "GLYPH-04",
                sv,
                format!("note node {node} does not resolve in this version"),
                file,
                &format!("{p}/node"),
            );
            continue;
        };
        let target = match field {
            Field::Text => &text.own,
            Field::Display => &text.display,
            Field::Ruby(index) => match text.rubies.get(index) {
                Some(ruby) => &ruby.text,
                None => {
                    f.error(
                        EV,
                        "GLYPH-04",
                        sv,
                        format!(
                            "{node} has {} rubies, none with index {}",
                            text.rubies.len(),
                            n["ruby"]
                        ),
                        file,
                        &format!("{p}/ruby"),
                    );
                    continue;
                }
            },
        };
        let target: Vec<char> = target.chars().collect();
        let recorded: Vec<char> = recorded.chars().collect();
        let Some(range) = recorded_at(&target, offset, &recorded) else {
            f.error(
                EV,
                "GLYPH-04",
                sv,
                format!("recorded text is not at offset {offset} of {node}"),
                file,
                &format!("{p}/offset"),
            );
            continue;
        };
        // An empty recorded text still marks the code point at its offset.
        let end = range.end.max(range.start.saturating_add(1));
        covered
            .entry((node.to_owned(), field))
            .or_default()
            .push((range.start, end));
    }
    covered
}

/// GLYPH-02 / GLYPH-11: every `〓`, compatibility ideograph and variation
/// sequence of the text has a note. GLYPH-03: no forbidden code point. The
/// text includes the rubies only under loj-glyphs/v1alpha3 (`rubies`), whose
/// notes alone can point to them.
fn unnoted(
    texts: &Texts,
    covered: &Covered,
    rubies: bool,
    file: &str,
    sv: &'static str,
    f: &mut Findings,
) {
    let mut ids: Vec<&String> = texts.nodes.keys().collect();
    ids.sort();
    for id in ids {
        let node = &texts.nodes[id];
        let mut strings = vec![(Field::Text, &node.own, sv)];
        if node.heading {
            // A container's display token is part of its own text.
            strings.push((Field::Display, &node.display, sv));
        }
        if rubies {
            strings.extend(
                node.rubies
                    .iter()
                    .enumerate()
                    .map(|(i, r)| (Field::Ruby(i), &r.text, GLYPHS_V3)),
            );
        }
        for (field, s, sv) in strings {
            let chars: Vec<char> = s.chars().collect();
            let ranges = covered.get(&(id.clone(), field));
            let is_covered =
                |k: usize| ranges.is_some_and(|r| r.iter().any(|(a, b)| *a <= k && k < *b));
            let field = match field {
                Field::Text => "text".to_owned(),
                Field::Display => "display".to_owned(),
                Field::Ruby(i) => format!("ruby {i}"),
            };
            for (k, c) in chars.iter().enumerate() {
                let rule = if *c == '〓' {
                    Some("GLYPH-02")
                } else if compat(*c) || chars.get(k + 1).is_some_and(|n| selector(*n)) {
                    Some("GLYPH-11")
                } else {
                    None
                };
                if let Some(rule) = rule {
                    if !is_covered(k) {
                        f.error(
                            EV,
                            rule,
                            sv,
                            format!(
                                "U+{:04X} at {field} offset {k} of {id} has no glyph note",
                                *c as u32
                            ),
                            file,
                            "/notes",
                        );
                    }
                }
                if forbidden(*c) {
                    f.error(
                        EV,
                        "GLYPH-03",
                        sv,
                        format!(
                            "U+{:04X} must not be placed in the text (use 〓)",
                            *c as u32
                        ),
                        file,
                        "/notes",
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// GLYPH-06 errors of one note checked as `kind` with `recorded` text.
    fn glyph06(sv: &'static str, kind: &str, recorded: &str) -> Vec<(String, String)> {
        let mut note = json!({"id": "g1", "kind": kind, "recorded": recorded});
        if kind == "ambiguous" {
            note["candidates"] = json!([recorded]);
        }
        let mut f = Findings::default();
        document(
            &Value::Null,
            &[note],
            "rev",
            "glyphs.yaml",
            &SourceKinds::new(),
            sv,
            &mut f,
        );
        f.items
            .iter()
            .filter(|(_, d)| d.rule == "GLYPH-06")
            .map(|(_, d)| (d.rule.clone(), d.schema_version.clone()))
            .collect()
    }

    #[test]
    fn k0_only_compatibility_ideographs_are_not_selected_in_v1alpha2() {
        let error = vec![("GLYPH-06".to_owned(), GLYPHS_V2.to_owned())];
        // U+F99A and U+F9A2 have K0 sources only, alone or within the text.
        // With a variation selector, the base character is still the
        // compatibility ideograph that was selected.
        for recorded in [
            "\u{f99a}",
            "\u{f9a2}",
            "\u{f99a}\u{f9a2}",
            "第\u{f9a2}",
            "\u{f99a}\u{fe00}",
        ] {
            assert_eq!(
                glyph06(GLYPHS_V2, "selected", recorded),
                error,
                "{recorded}"
            );
            // The published v1alpha1 has no such exception.
            assert!(
                glyph06(GLYPHS, "selected", recorded).is_empty(),
                "{recorded}"
            );
        }
        // K0 with J3, UTC sources, other ideographs and ambiguous notes pass.
        for (kind, recorded) in [
            ("selected", "\u{f970}"),
            ("selected", "\u{f9d0}"),
            ("selected", "\u{fa17}"),
            ("selected", "\u{fa19}"),
            ("selected", "連"),
            ("ambiguous", "連"),
            ("ambiguous", "\u{f99a}"),
        ] {
            assert!(
                glyph06(GLYPHS_V2, kind, recorded).is_empty(),
                "{kind} {recorded}"
            );
        }
    }

    #[test]
    fn notes_are_validated_by_the_schema_of_their_version() {
        let doc = |sv: &str| json!({"schemaVersion": sv, "revision": "q7v3n2xc", "notes": []});
        for sv in [GLYPHS, GLYPHS_V2, GLYPHS_V3] {
            assert_eq!(version(&doc(sv)), Some(sv));
            assert!(validator(sv).unwrap().is_valid(&doc(sv)), "{sv}");
        }
        assert!(!validator(GLYPHS).unwrap().is_valid(&doc(GLYPHS_V2)));
        assert!(!validator(GLYPHS_V2).unwrap().is_valid(&doc(GLYPHS)));
        assert!(validator("loj-glyphs/v1alpha4").is_none());
        assert_eq!(version(&doc("loj-glyphs/v1alpha4")), None);
    }

    #[test]
    fn ivd_covers_the_entire_recorded_sequence() {
        for (recorded, sequence, valid) in [
            ("一\u{fe00}二", Some("4E00 FE00 4E8C"), true),
            ("一\u{fe00}二", Some("4E00 FE00"), false),
            ("一\u{e0100}", None, false),
            ("一二", Some("4E00 4E8C"), false),
        ] {
            let mut note = json!({"recorded":recorded});
            if let Some(sequence) = sequence {
                note["ivd"] = json!({"sequence":sequence});
            }
            let mut findings = Findings::default();
            document(
                &Value::Null,
                &[note],
                "rev",
                "glyphs.yaml",
                &SourceKinds::new(),
                GLYPHS,
                &mut findings,
            );
            assert_eq!(!findings.failed(EV), valid);
        }
    }

    #[test]
    fn unknown_notes_do_not_become_missing_glyph_violations() {
        let root = std::env::temp_dir();
        let name = format!("loj-unknown-glyphs-{}.yaml", std::process::id());
        std::fs::write(root.join(&name), "schemaVersion: loj-glyphs/v999\n").unwrap();
        let ast = json!({"root":{"kind":"Law","id":"law","content":[{"text":"〓"}]}});
        let mut f = Findings::default();
        check(
            &root,
            "b7k2m9qd",
            Some(&name),
            Some(&ast),
            &SourceKinds::new(),
            &Value::Null,
            &mut f,
        );
        std::fs::remove_file(root.join(name)).unwrap();
        assert_eq!(f.result(EV), crate::common::ResultValue::Incomplete);
        assert!(!f.items.iter().any(|(_, d)| d.rule == "GLYPH-11"));
    }

    /// GLYPH-05: `illegible` with `basis: otherSource` cites the promulgated
    /// text and a distinct Source that is not a draft.
    #[test]
    fn a_glyph_read_in_another_source_cites_two_kinds_of_sources() {
        let kinds: SourceKinds = [
            ("kanpo", "promulgation"),
            ("seigo", "officialCorrection"),
            ("kanpo2", "promulgation"),
            ("original", "other"),
            ("egov", "egov"),
            ("index", "index"),
            ("plain", ""),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_owned(), Some(b.to_owned())))
        .collect();
        let note = |sources: &[&str]| {
            let evidence: Vec<_> = sources.iter().map(|s| json!({"source": s})).collect();
            json!({"kind": "illegible", "basis": "otherSource", "evidence": evidence})
        };
        for ok in [
            &["kanpo", "original"][..],
            &["original", "seigo"],
            &["kanpo", "kanpo2"],
            &["kanpo", "plain"],
            &["egov", "kanpo", "original"],
            &["kanpo", "original", "original"],
        ] {
            assert!(other_source_evidence(&note(ok), &kinds), "{ok:?}");
        }
        for bad in [
            &["kanpo", "kanpo"][..],
            &["kanpo", "kanpo", "egov"],
            &["kanpo", "egov"],
            &["kanpo", "index"],
            &["original", "egov"],
            &["kanpo", "unknown"],
            &["kanpo"],
            &[],
        ] {
            assert!(!other_source_evidence(&note(bad), &kinds), "{bad:?}");
        }
        // Other notes are not subject to it.
        for other in [
            json!({"kind": "illegible", "evidence": []}),
            json!({"kind": "illegible", "basis": "undetermined", "evidence": []}),
            json!({"kind": "ambiguous", "basis": "otherSource", "evidence": []}),
        ] {
            assert!(other_source_evidence(&other, &kinds), "{other}");
        }
    }

    /// GLYPH-05 (loj-glyphs/v1alpha3): each evidence entry of a note read in
    /// another source says which place it shows.
    #[test]
    fn a_glyph_read_in_another_source_gives_each_place_a_role() {
        let kinds: SourceKinds = [
            ("kanpo", "promulgation"),
            ("seigo", "officialCorrection"),
            ("kanpo2", "promulgation"),
            ("original", "other"),
            ("egov", "egov"),
            ("index", "index"),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_owned(), Some(b.to_owned())))
        .collect();
        let note = |entries: &[(&str, Option<&str>)]| {
            let evidence: Vec<_> = entries
                .iter()
                .map(|(s, r)| match r {
                    Some(r) => json!({"source": s, "role": r}),
                    None => json!({"source": s}),
                })
                .collect();
            json!({"kind": "illegible", "basis": "otherSource", "evidence": evidence})
        };
        let (i, r) = (Some("illegible"), Some("readable"));
        for ok in [
            &[("kanpo", i), ("original", r)][..],
            &[("seigo", i), ("kanpo", r)],
            &[("kanpo", i), ("kanpo2", r)],
            &[("kanpo", i), ("seigo", i), ("original", r), ("kanpo2", r)],
        ] {
            assert!(other_source_roles(&note(ok), &kinds), "{ok:?}");
        }
        for bad in [
            // A role is missing.
            &[("kanpo", None), ("original", r)][..],
            &[("kanpo", i), ("original", r), ("egov", None)],
            // The roles are swapped: the readable place is a draft.
            &[("original", i), ("kanpo", r)],
            &[("kanpo", i), ("egov", r)],
            &[("kanpo", i), ("index", r)],
            // No illegible place, or no readable place.
            &[("kanpo", r), ("original", r)],
            &[("kanpo", i), ("seigo", i)],
            // The readable place is the illegible Source.
            &[("kanpo", i), ("kanpo", r)],
            &[("kanpo", i), ("unknown", r)],
            &[],
        ] {
            assert!(!other_source_roles(&note(bad), &kinds), "{bad:?}");
        }
        assert!(other_source_roles(
            &json!({"kind": "illegible", "basis": "undetermined", "evidence": [{"source": "egov"}]}),
            &kinds
        ));
        // Earlier versions keep the rule without roles.
        let old = note(&[("kanpo", None), ("original", None)]);
        assert!(other_source_supported(GLYPHS_V2, &old, &kinds));
        assert!(!other_source_supported(GLYPHS_V3, &old, &kinds));
    }

    #[test]
    fn a_source_listed_with_two_kinds_counts_for_neither() {
        let kinds = source_kinds(&json!([
            {"id": "kanpo", "kind": "promulgation"},
            {"id": "x", "kind": "egov"},
            {"id": "x", "kind": "other"},
            {"id": "y", "kind": "other"},
            {"id": "y", "kind": "other"},
        ]));
        assert_eq!(kinds.len(), 3);
        assert_eq!(kinds["x"], None);
        assert_eq!(kinds["y"].as_deref(), Some("other"));
        let note = json!({"kind": "illegible", "basis": "otherSource",
            "evidence": [{"source": "kanpo"}, {"source": "x"}]});
        assert!(!other_source_evidence(&note, &kinds));
    }

    #[test]
    fn unicode_151_compatibility_boundaries() {
        for code in [
            0xfa0e, 0xfa0f, 0xfa11, 0xfa13, 0xfa14, 0xfa1f, 0xfa21, 0xfa23, 0xfa24, 0xfa27, 0xfa28,
            0xfa29, 0xfa6e, 0xfa6f, 0xfada, 0xfaff, 0x2fa1e, 0x2fa1f,
        ] {
            assert!(!compat(char::from_u32(code).unwrap()), "{code:X}");
        }
        for code in [
            0xf900, 0xfa0d, 0xfa10, 0xfa19, 0xfa6d, 0xfa70, 0xfad9, 0x2f800, 0x2fa1d,
        ] {
            assert!(compat(char::from_u32(code).unwrap()), "{code:X}");
        }
    }

    fn texts() -> Texts {
        Texts::from_ast(&json!({"root": {
            "kind": "Law", "id": "law", "display": "試験法",
            "content": [{"kind": "Paragraph", "id": "law/p", "display": "",
                "content": [{"text": "〓と亞\u{fa19}の字"}]}],
        }}))
    }

    fn found(f: &Findings) -> Vec<(&str, String)> {
        f.items
            .iter()
            .map(|(_, d)| {
                let pointer = d.location.as_ref().unwrap()["pointer"].as_str().unwrap();
                (d.rule.as_str(), pointer.to_owned())
            })
            .collect()
    }

    #[test]
    fn appendix_text_excludes_cell_text_and_retains_the_text_after_the_table() {
        let texts = Texts::from_ast(&json!({"root":{
            "kind":"AppendedMaterial","id":"a","content":[{"text":"前𠮷"},
            {"kind":"Table","id":"t","content":[{"kind":"Row","id":"r","content":[
                {"kind":"Cell","id":"c","content":[{"text":"雲〓"}]}]}]}, {"text":"後"}]}}));
        let notes = json!([
            {"node":"a","offset":2,"recorded":"後"},
            {"node":"c","offset":1,"recorded":"〓"},
            {"node":"a","offset":2,"recorded":"雲"}
        ]);
        let mut f = Findings::default();
        located(list(&notes), &texts, "glyphs.yaml", GLYPHS, &mut f);
        assert_eq!(found(&f), [("GLYPH-04", "/notes/2/offset".to_owned())]);
    }

    #[test]
    fn notes_are_located_by_code_point_offset() {
        let notes = json!([
            {"node": "law/p", "offset": 0, "recorded": "〓"},
            {"node": "law/p", "offset": 3, "recorded": "\u{fa19}"},
            {"node": "law", "field": "display", "offset": 0, "recorded": "試験"},
            // Wrong text, past the end, and an unknown node.
            {"node": "law/p", "offset": 1, "recorded": "亞"},
            {"node": "law/p", "offset": 6, "recorded": "字"},
            {"node": "law/q", "offset": 0, "recorded": "字"},
            // Incomplete notes are left to the schema check.
            {"node": "law/p", "recorded": "字"},
        ]);
        let mut f = Findings::default();
        let covered = located(list(&notes), &texts(), "glyphs.yaml", GLYPHS, &mut f);
        assert_eq!(
            covered[&("law/p".to_owned(), Field::Text)],
            [(0, 1), (3, 4)]
        );
        assert_eq!(covered[&("law".to_owned(), Field::Display)], [(0, 2)]);
        assert_eq!(
            found(&f),
            [
                ("GLYPH-04", "/notes/3/offset".to_owned()),
                ("GLYPH-04", "/notes/4/offset".to_owned()),
                ("GLYPH-04", "/notes/5/node".to_owned()),
            ]
        );
    }

    #[test]
    fn an_offset_beyond_any_text_is_a_finding_not_a_panic() {
        for offset in [u64::MAX, u64::MAX - 1, u64::from(u32::MAX) + 1, 7] {
            let notes = json!([{"node": "law/p", "offset": offset, "recorded": "字の"}]);
            let mut f = Findings::default();
            let covered = located(list(&notes), &texts(), "glyphs.yaml", GLYPHS, &mut f);
            assert!(covered.is_empty(), "{offset}");
            assert_eq!(found(&f), [("GLYPH-04", "/notes/0/offset".to_owned())]);
            assert_eq!(
                f.items[0].1.message,
                format!("recorded text is not at offset {offset} of law/p")
            );
        }
    }

    #[test]
    fn recorded_text_is_found_only_at_its_offset() {
        let text: Vec<char> = "第一条の二".chars().collect();
        let chars = |s: &str| s.chars().collect::<Vec<char>>();
        assert_eq!(recorded_at(&text, 1, &chars("一条")), Some(1..3));
        assert_eq!(recorded_at(&text, 4, &chars("二")), Some(4..5));
        assert_eq!(recorded_at(&text, 5, &[]), Some(5..5));
        assert_eq!(recorded_at(&text, 0, &chars("一条")), None);
        assert_eq!(recorded_at(&text, 4, &chars("二の")), None);
        assert_eq!(recorded_at(&text, 6, &[]), None);
        for offset in [u64::MAX, u64::MAX - 1, u64::from(u32::MAX) + 1] {
            assert_eq!(recorded_at(&text, offset, &chars("二")), None, "{offset}");
            assert_eq!(recorded_at(&text, offset, &[]), None, "{offset}");
        }
    }

    #[test]
    fn characters_that_need_a_note_are_reported_once_each() {
        let mut f = Findings::default();
        let covered = Covered::from([(("law/p".to_owned(), Field::Text), vec![(0, 1)])]);
        unnoted(&texts(), &covered, false, "glyphs.yaml", GLYPHS, &mut f);
        // `〓` at 0 is covered; the compatibility ideograph at 3 is not.
        let messages: Vec<_> = f.items.iter().map(|(_, d)| d.message.as_str()).collect();
        assert_eq!(
            messages,
            ["U+FA19 at text offset 3 of law/p has no glyph note"]
        );
        assert_eq!(f.items[0].1.rule, "GLYPH-11");
    }

    fn ruby_texts() -> Texts {
        Texts::from_ast(
            &json!({"root": {"kind": "Paragraph", "id": "p", "display": "",
            "content": [{"text": "旗竿と梯子"}],
            "rubies": [{"offset": 1, "base": "竿", "text": "ざ〓"},
                       {"offset": 3, "base": "梯子", "text": "\u{fa19}し〓"}]}}),
        )
    }

    #[test]
    fn ruby_notes_are_located_in_the_ruby_they_name() {
        let notes = json!([
            {"node": "p", "field": "ruby", "ruby": 0, "offset": 1, "recorded": "〓"},
            {"node": "p", "field": "ruby", "ruby": 1, "offset": 2, "recorded": "〓"},
            {"node": "p", "field": "ruby", "ruby": 0, "offset": 2, "recorded": "〓"},
            {"node": "p", "field": "ruby", "ruby": 2, "offset": 0, "recorded": "ざ"},
            {"node": "p", "field": "ruby", "ruby": u64::MAX, "offset": 0, "recorded": "ざ"},
            // The schema check reports the missing index.
            {"node": "p", "field": "ruby", "offset": 0, "recorded": "ざ"},
        ]);
        let mut f = Findings::default();
        let covered = located(list(&notes), &ruby_texts(), "g", GLYPHS_V3, &mut f);
        assert_eq!(
            found(&f),
            [
                ("GLYPH-04", "/notes/2/offset".to_owned()),
                ("GLYPH-04", "/notes/3/ruby".to_owned()),
                ("GLYPH-04", "/notes/4/ruby".to_owned()),
            ]
        );
        assert_eq!(covered.len(), 2);
        // The compatibility ideograph of the second ruby is left.
        let mut f = Findings::default();
        unnoted(&ruby_texts(), &covered, true, "g", GLYPHS_V3, &mut f);
        assert_eq!(found(&f), [("GLYPH-11", "/notes".to_owned())]);
        assert!(f.items[0].1.message.contains("ruby 1 offset 0 of p"));
    }

    #[test]
    fn notes_of_another_field_do_not_cover_a_ruby_nor_the_reverse() {
        let texts = Texts::from_ast(&json!({"root": {"kind": "Paragraph", "id": "p",
            "display": "", "content": [{"text": "〓"}],
            "rubies": [{"offset": 0, "base": "〓", "text": "〓"}]}}));
        for note in [
            json!({"node": "p", "offset": 0, "recorded": "〓"}),
            json!({"node": "p", "field": "ruby", "ruby": 0, "offset": 0, "recorded": "〓"}),
        ] {
            let mut f = Findings::default();
            let covered = located(&[note], &texts, "g", GLYPHS_V3, &mut f);
            unnoted(&texts, &covered, true, "g", GLYPHS_V3, &mut f);
            assert_eq!(found(&f), [("GLYPH-02", "/notes".to_owned())]);
        }
    }

    #[test]
    fn rubies_are_not_glyph_text_before_v1alpha3() {
        let mut f = Findings::default();
        unnoted(
            &ruby_texts(),
            &Covered::new(),
            false,
            "g",
            GLYPHS_V2,
            &mut f,
        );
        assert!(f.items.is_empty());
        // Without a notes file the ruby rule is still that of v1alpha3.
        unnoted(&ruby_texts(), &Covered::new(), true, "", GLYPHS, &mut f);
        assert_eq!(f.items.len(), 3);
        assert!(f.items.iter().all(|(_, d)| d.schema_version == GLYPHS_V3));
    }

    #[test]
    fn a_ruby_index_goes_with_the_ruby_field_only() {
        let note = |extra: Value| {
            let mut n = json!({"id": "g1", "node": "p", "offset": 0, "recorded": "〓",
                "kind": "illegible", "evidence": [{"source": "kanpo", "locator": "1"}],
                "verification": {"state": "unverified"}});
            for (k, v) in extra.as_object().unwrap() {
                n[k] = v.clone();
            }
            json!({"schemaVersion": GLYPHS_V3, "revision": "abcd2345", "notes": [n]})
        };
        let rules = |doc: &Value| {
            let mut f = Findings::default();
            let schema = validator(GLYPHS_V3).unwrap();
            f.schema(schema, doc, "g", |p, i| classify(p, i, GLYPHS_V3));
            f.items
                .iter()
                .map(|(_, d)| d.rule.clone())
                .collect::<Vec<_>>()
        };
        let with = rules(&note(json!({"field": "ruby", "ruby": 0})));
        assert!(with.is_empty(), "{with:?}");
        for extra in [
            json!({"field": "ruby"}),
            json!({"ruby": 0}),
            json!({"field": "display", "ruby": 0}),
            json!({"field": "ruby", "ruby": -1}),
            json!({"field": "ruby", "ruby": "0"}),
        ] {
            let found = rules(&note(extra.clone()));
            assert!(
                !found.is_empty() && found.iter().all(|r| r == "GLYPH-04"),
                "{extra}: {found:?}"
            );
        }
    }
}
