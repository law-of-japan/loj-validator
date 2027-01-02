//! Registry checks (loj-registry/v1alpha1, v1alpha2 and v1alpha3: REG, RID),
//! reported apart from the conformance levels (REG-01), and Record resolution
//! for L4 (XREF-01).
//!
//! loj-registry/v1alpha2 is v1alpha1 with the required `names` list
//! (REG-06). loj-registry/v1alpha3 is v1alpha2 on the common types of
//! common/v1alpha3 (a Source may carry `artifacts`), and compares both the
//! file name and the `id` of a Record against the IDs of the others (RID-01).
//! Each Record is checked under the version it declares, and its diagnostics
//! carry that version. Names are never used for resolution (RID-03).
use crate::common::findings::{common_type_rule, Findings};
use crate::common::{load_yaml, Check, Loaded, Report, COMMON};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

pub const REGISTRY: &str = "loj-registry/v1alpha1";
pub const SCHEMA: &str =
    include_str!("../../../vendor/loj-spec/schemas/loj-registry/v1alpha1/record.schema.json");
pub const REGISTRY_V2: &str = "loj-registry/v1alpha2";
pub const SCHEMA_V2: &str =
    include_str!("../../../vendor/loj-spec/schemas/loj-registry/v1alpha2/record.schema.json");
pub const REGISTRY_V3: &str = "loj-registry/v1alpha3";
pub const SCHEMA_V3: &str =
    include_str!("../../../vendor/loj-spec/schemas/loj-registry/v1alpha3/record.schema.json");
const R: Check = Check::REGISTRY;

/// The supported registry version a Record declares, if any.
#[must_use]
pub fn version(record: &Value) -> Option<&'static str> {
    match record["schemaVersion"].as_str() {
        Some(REGISTRY) => Some(REGISTRY),
        Some(REGISTRY_V2) => Some(REGISTRY_V2),
        Some(REGISTRY_V3) => Some(REGISTRY_V3),
        _ => None,
    }
}

/// The common version whose requirements a registry version cites, by which
/// the checks of the registry alone are judged whatever row its law
/// repositories fit (spec/README.md, "登録台帳の版"): common/v1alpha3 for
/// loj-registry/v1alpha3, common/v1alpha1 for the earlier versions.
#[must_use]
pub fn common_version(registry: &str) -> &'static str {
    if registry == REGISTRY_V3 {
        "common/v1alpha3"
    } else {
        COMMON
    }
}

/// The version to stamp on a diagnostic about `record`: the one it
/// declares, or v1alpha1 for rules that are the same in every version.
/// A Record of an unknown version is reported unprocessable by the registry
/// check itself; the rules cited with this (REG-01, REG-02, RID-01, RID-05)
/// read only `id`, `aliases`, `status` and `replacedBy`, which all versions share.
#[must_use]
pub fn rule_version(record: &Value) -> &'static str {
    version(record).unwrap_or(REGISTRY)
}

/// The schema of a supported version; `None` for any other, so that a
/// version added to [`version`] without a schema is never checked as another.
fn validator(version: &str) -> Option<&'static jsonschema::Validator> {
    static V1: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
    static V2: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
    static V3: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
    let types = crate::repository::history::TYPES;
    match version {
        REGISTRY => Some(V1.get_or_init(|| crate::common::validator(SCHEMA, &[types]))),
        REGISTRY_V2 => Some(V2.get_or_init(|| crate::common::validator(SCHEMA_V2, &[types]))),
        REGISTRY_V3 => Some(V3.get_or_init(|| {
            crate::common::validator(SCHEMA_V3, &[crate::repository::history::TYPES_V3])
        })),
        _ => None,
    }
}

fn classify(
    schema_path: &str,
    _instance: &str,
    registry: &'static str,
) -> (Check, &'static str, &'static str) {
    if schema_path.contains("/$defs/spaceId") || schema_path.contains("/properties/space/") {
        return (R, "RID-04", registry);
    }
    if schema_path.starts_with("/properties/numbers/items/properties/glyphs") {
        return (R, "GLYPH-05", crate::repository::GLYPHS);
    }
    if let Some((_, rule)) = common_type_rule(schema_path) {
        if rule != "TYPE-01" || !schema_path.starts_with("/properties/id") {
            return (R, rule, common_version(registry));
        }
    }
    if schema_path.starts_with("/properties/numbers") {
        return (R, "REG-03", registry);
    }
    // REG-06 (v1alpha2 on): the form of each name. Common types inside a name
    // (claimRule, Evidence, Verification) are reported by their own rules above.
    if registry != REGISTRY && schema_path.starts_with("/properties/names") {
        return (R, "REG-06", registry);
    }
    // VAL-07: a missing top-level field is a constraint of the REG-02 table,
    // in every version.
    if schema_path == "/required" {
        return (R, "REG-02", registry);
    }
    if schema_path.starts_with("/allOf")
        || schema_path.starts_with("/properties/aliases")
        || schema_path.starts_with("/properties/replacedBy")
        || schema_path.starts_with("/properties/identity")
        || schema_path.starts_with("/properties/collection")
        || schema_path.starts_with("/properties/repository")
        || schema_path.starts_with("/properties/status")
    {
        return (R, "REG-02", registry);
    }
    if schema_path.starts_with("/properties/externalIds") {
        return (R, "REG-05", registry);
    }
    if schema_path.starts_with("/properties/id") {
        return (R, "RID-02", registry);
    }
    (R, "REG-01", registry)
}

/// A loaded registry.
#[derive(Default)]
pub struct Registry {
    /// Explicit registration space (RID-04); empty when not supplied.
    pub space: String,
    pub records: BTreeMap<String, Value>,
    /// Lowercased alias -> record ID.
    pub aliases: HashMap<String, String>,
    /// The registry versions of the Record files (CORE-05), those that
    /// violate CORE-03 included (VAL-04). A registry of more
    /// than one ([`Registry::is_mixed`]) has no `records`.
    pub(crate) versions: BTreeSet<&'static str>,
}

/// How a Record reference resolved (VAL-06, XREF-01).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    Resolved(String),
    Candidates(Vec<String>),
    NotFetched(String),
    NonexistentConfirmed,
}

impl Resolution {
    pub fn as_str(&self) -> &'static str {
        match self {
            Resolution::Resolved(_) => "resolved",
            Resolution::Candidates(_) => "candidates",
            Resolution::NotFetched(_) => "notFetched",
            Resolution::NonexistentConfirmed => "nonexistentConfirmed",
        }
    }
}

impl Registry {
    /// Whether the Records are of several versions: no version's rules read
    /// such a registry, so its Records are not loaded and it is read together
    /// with no combination (CORE-05).
    pub(crate) fn is_mixed(&self) -> bool {
        self.versions.len() > 1
    }
    /// Resolve a RecordRef under the rules of common/v1alpha1: merged Records
    /// to their target, split Records only to candidates (not resolved),
    /// aliases to their Record when the registry version uses them (RID-03).
    pub fn resolve(&self, r: &Value) -> Resolution {
        self.resolve_in(r, COMMON)
    }
    /// Resolve a RecordRef under the rules of the common version `common`:
    /// common/v1alpha3 (VAL-03) compares the value with the `id` of each
    /// Record only, so an alias, a file name or a value differing only in
    /// case is a Record ID not in the registry. The earlier versions leave it
    /// to RID-03 of the registry version: loj-registry/v1alpha1 and v1alpha2
    /// also resolve aliases, ignoring case, and v1alpha3 does not.
    pub(crate) fn resolve_in(&self, r: &Value, common: &str) -> Resolution {
        let aliases = aliases_resolve(common) && !self.versions.contains(REGISTRY_V3);
        self.trace(r, None, aliases)
    }
    pub(crate) fn trace(
        &self,
        r: &Value,
        mut records: Option<&mut Vec<String>>,
        aliases: bool,
    ) -> Resolution {
        if r["space"].is_string() && self.space.is_empty() {
            return Resolution::NotFetched("registration space was not supplied".into());
        }
        if r["space"].as_str().is_some_and(|s| s != self.space) {
            return Resolution::NotFetched("another registration space".into());
        }
        let Some(id) = r["id"].as_str() else {
            return Resolution::NotFetched("no id".into());
        };
        let mut id = id.to_owned();
        for _ in 0..16 {
            let rec = match self.records.get(&id) {
                Some(rec) => rec,
                None => match aliases
                    .then(|| self.aliases.get(&id.to_ascii_lowercase()))
                    .flatten()
                    .and_then(|target| self.records.get(target))
                {
                    Some(rec) => rec,
                    None => return Resolution::NotFetched(format!("{id} is not in the registry")),
                },
            };
            if let (Some(records), Some(actual)) = (records.as_deref_mut(), rec["id"].as_str()) {
                if !records.iter().any(|s| s == actual) {
                    records.push(actual.to_owned());
                }
            }
            match rec["status"].as_str() {
                Some("merged") => {
                    let target = &rec["replacedBy"][0]["record"];
                    if target["space"]
                        .as_str()
                        .is_some_and(|space| space != self.space)
                    {
                        return Resolution::NotFetched(
                            "merge target's registration space cannot be resolved".into(),
                        );
                    }
                    match target["id"].as_str() {
                        Some(t) => id = t.to_owned(),
                        None => return Resolution::NotFetched("merged without target".into()),
                    }
                }
                Some("split") => {
                    if records.is_some() {
                        let ids: Option<BTreeSet<_>> =
                            crate::repository::history::list(&rec["replacedBy"])
                                .iter()
                                .map(|r| r["record"]["id"].as_str().map(str::to_owned))
                                .collect();
                        if let Some(ids) = ids.filter(|s| !s.is_empty()) {
                            return Resolution::Candidates(ids.into_iter().collect());
                        }
                    }
                    let candidates = crate::repository::history::list(&rec["replacedBy"])
                        .iter()
                        .map(|entry| self.target(&entry["record"]))
                        .collect::<Option<BTreeSet<_>>>();
                    return match candidates {
                        Some(values) if !values.is_empty() => {
                            Resolution::Candidates(values.into_iter().collect())
                        }
                        _ => Resolution::NotFetched(
                            "split Record has no serializable candidate list".into(),
                        ),
                    };
                }
                Some("withdrawn") => return Resolution::NonexistentConfirmed,
                Some("active" | "provisional") => {
                    return Resolution::Resolved(rec["id"].as_str().unwrap_or(&id).to_owned())
                }
                _ => return Resolution::NotFetched("unknown Record status".into()),
            }
        }
        Resolution::NotFetched("merge chain too long".into())
    }
    /// Whether `r`, followed through merged Records, ends at an `id` that no
    /// Record read has (REG-02 of loj-registry/v1alpha3): a Record file whose
    /// `id` cannot be read may be the one it points to. Every other failure to
    /// resolve is decided by the Records that were read.
    fn ends_at_unread_id(&self, r: &Value) -> bool {
        let mut r = r;
        for _ in 0..16 {
            if r["space"].as_str().is_some_and(|s| s != self.space) {
                return false;
            }
            let Some(id) = r["id"].as_str() else {
                return false;
            };
            match self.records.get(id) {
                None => return true,
                Some(rec) if rec["status"] == "merged" => r = &rec["replacedBy"][0]["record"],
                Some(_) => return false,
            }
        }
        false
    }
    pub fn target(&self, r: &Value) -> Option<String> {
        let space = r["space"].as_str().unwrap_or(&self.space);
        let id = r["id"].as_str()?;
        (!space.is_empty() && !id.is_empty()).then(|| format!("loj:{space}/{id}"))
    }
}

/// Whether the rules of the common version `common` let a Record ID resolve
/// by the aliases of the Records (VAL-03 from common/v1alpha3 on does not,
/// whatever the registry version).
pub(crate) fn aliases_resolve(common: &str) -> bool {
    !crate::common::combination::since_v3(common)
}

/// Load (and, with findings, check) the registry repository. A registry of
/// mixed versions is returned without its Records ([`Registry::is_mixed`]).
pub fn load_with_space(dir: &Path, space: Option<&str>, f: &mut Findings) -> Option<Registry> {
    if space.is_some_and(|s| !crate::common::valid_registration_space(s)) {
        f.incomplete.insert(R);
        f.note(
            R,
            crate::common::Class::Undetermined,
            "RID-04",
            REGISTRY,
            "invalid registration-space input",
            "",
            "",
        );
        return None;
    }
    let mut reg = Registry {
        space: space.unwrap_or("").into(),
        ..Registry::default()
    };
    let entries = match std::fs::read_dir(dir.join("records")) {
        Ok(e) => e,
        Err(e) => {
            f.unprocessable(
                R,
                crate::common::Diagnostic::error(
                    "REG-01",
                    REGISTRY,
                    format!("records/ unreadable: {e}"),
                )
                .at_pointer("records", ""),
            );
            f.incomplete.insert(R);
            return None;
        }
    };
    f.applicable.insert(R);
    let mut files = match entries
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()
    {
        Ok(files) => files,
        Err(error) => {
            f.unprocessable(
                R,
                crate::common::Diagnostic::error(
                    "REG-01",
                    REGISTRY,
                    format!("records/ entry unreadable: {error}"),
                )
                .at_pointer("records", ""),
            );
            return None;
        }
    };
    files.sort();
    // RID-01/02: IDs and aliases never collide, ignoring case.
    // The value is the owner's ID, its file and whether it is retired.
    let mut issued: HashMap<String, (String, String, bool)> = HashMap::new();
    let mut claim = |f: &mut Findings,
                     id: &str,
                     owner: &str,
                     retired: bool,
                     sv: &'static str,
                     path: &str,
                     ptr: &str| {
        let key = id.to_ascii_lowercase();
        // RID-01 (v1alpha3): one ID repeated within one Record (its file
        // name and `id`, or an alias equal to either) is no collision.
        if sv == REGISTRY_V3 && issued.get(&key).is_some_and(|(_, file, _)| file == path) {
            return;
        }
        if let Some((prev, _, was_retired)) =
            issued.insert(key, (owner.to_owned(), path.to_owned(), retired))
        {
            f.error(
                R,
                if retired || was_retired {
                    "RID-05"
                } else {
                    "RID-01"
                },
                sv,
                format!("{id} collides (ignoring case) with an ID or alias of {prev}"),
                path,
                ptr,
            );
        }
    };
    // Read every Record first: CORE-05 decides on the versions of all of
    // them before any is checked.
    let mut loaded = Vec::new();
    // Violations found while reading. They are not reported when the registry
    // is of mixed versions (VAL-04).
    let mut violations = Findings::default();
    // REG-02 (v1alpha3): whether the `id` of some Record file cannot be read,
    // as the file is unprocessable or violates CORE-03.
    let mut unread_id = false;
    for path in files {
        if crate::cancellation::checkpoint() {
            // A partial set of versions cannot be judged (CORE-05).
            f.incomplete.insert(R);
            return None;
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let rel = format!("records/{name}");
        let Some(stem) = name.strip_suffix(".yaml") else {
            violations.error(
                R,
                "REG-01",
                REGISTRY,
                "records/ holds only <Record ID>.yaml files",
                &rel,
                "",
            );
            continue;
        };
        let rec = match load_yaml(&path) {
            Loaded::Ok(v, _) => v,
            Loaded::Invalid(e, sv) => {
                unread_id = true;
                reg.versions.insert(sv);
                violations.error(R, "REG-01", sv, e, &rel, "");
                continue;
            }
            Loaded::Unreadable(e) => {
                unread_id = true;
                f.unprocessable(
                    R,
                    // VAL-04: the newest registry version, as below.
                    crate::common::Diagnostic::error("REG-01", REGISTRY_V3, e).at_pointer(&rel, ""),
                );
                f.incomplete.insert(R);
                continue;
            }
        };
        let Some(sv) = version(&rec) else {
            unread_id = true;
            f.push(
                R,
                // VAL-04: the version of the file cannot be read, so the
                // reason carries the newest registry version read with
                // the newest common version.
                crate::common::Diagnostic::error(
                    "REG-01",
                    REGISTRY_V3,
                    "unsupported schemaVersion",
                )
                .with_code("loj-registry/v1alpha3/unsupported-version")
                .at_pointer(&rel, "/schemaVersion"),
            );
            f.incomplete.insert(R);
            continue;
        };
        reg.versions.insert(sv);
        loaded.push((rel, stem.to_owned(), sv, rec));
    }
    if reg.is_mixed() {
        // VAL-04 (from common/v1alpha3 on): the registry as a whole is unprocessable,
        // whichever versions are mixed and whatever rows of the table are
        // processed. One diagnostic without a location gives the reason, and
        // no violation is reported. Files without a readable version do not
        // take part; the reason of each is reported above.
        let read: Vec<&str> = reg.versions.iter().copied().collect();
        let why = format!(
            "Records of several registry versions ({}) are not read together (CORE-05)",
            read.join(", ")
        );
        f.unprocessable(
            R,
            crate::common::Diagnostic::error(
                "CORE-05",
                crate::common::combination::newest().common,
                why,
            ),
        );
        return Some(reg);
    }
    f.items.append(&mut violations.items);
    for (rel, stem, sv, rec) in loaded {
        if crate::cancellation::checkpoint() {
            break;
        }
        let stem = stem.as_str();
        let Some(schema) = validator(sv) else {
            f.unprocessable(
                R,
                crate::common::Diagnostic::error("REG-01", sv, "no schema for this version")
                    .at_pointer(&rel, "/schemaVersion"),
            );
            continue;
        };
        f.schema(schema, &rec, &rel, |p, i| classify(p, i, sv));
        if rec["id"] != stem {
            f.error(
                R,
                "REG-01",
                sv,
                format!("file name {stem} is not the id {}", rec["id"]),
                &rel,
                "/id",
            );
        }
        let id = rec["id"].as_str().unwrap_or(stem).to_owned();
        let retired = matches!(
            rec["status"].as_str(),
            Some("merged" | "split" | "withdrawn")
        );
        claim(f, &id, &id, retired, sv, &rel, "/id");
        // RID-01 (v1alpha3): a Record whose file name is not its `id` holds
        // both as its IDs; the two are one ID of one Record when they agree
        // ignoring case, so only a different file name is claimed again.
        if sv == REGISTRY_V3 && !stem.eq_ignore_ascii_case(&id) {
            claim(f, stem, &id, retired, sv, &rel, "");
        }
        for (i, a) in rec["aliases"].as_array().into_iter().flatten().enumerate() {
            if let Some(a) = a["id"].as_str() {
                claim(f, a, &id, retired, sv, &rel, &format!("/aliases/{i}"));
                reg.aliases.insert(a.to_ascii_lowercase(), id.clone());
            }
        }
        check_record(&rec, &rel, sv, f);
        reg.records.insert(id, rec);
    }
    // REG-02: replacedBy targets resolve.
    for (id, rec) in &reg.records {
        let sv = rule_version(rec);
        for (i, t) in rec["replacedBy"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let target = &t["record"];
            if target["space"].is_string() && reg.space.is_empty() {
                f.note(
                    R,
                    crate::common::Class::Undetermined,
                    "REG-02",
                    sv,
                    "registration space is required to resolve explicit-space replacedBy",
                    &format!("records/{id}.yaml"),
                    &format!("/replacedBy/{i}"),
                );
            } else if target["id"].is_string()
                && !matches!(
                    reg.resolve_in(target, common_version(sv)),
                    Resolution::Resolved(_)
                )
            {
                if sv == REGISTRY_V3 && unread_id && reg.ends_at_unread_id(target) {
                    f.note(
                        R,
                        crate::common::Class::Undetermined,
                        "REG-02",
                        sv,
                        format!("replacedBy {target} may be a Record whose id cannot be read"),
                        &format!("records/{id}.yaml"),
                        &format!("/replacedBy/{i}"),
                    );
                    continue;
                }
                f.error(
                    R,
                    "REG-02",
                    sv,
                    format!("replacedBy {target} does not resolve in the same registry"),
                    &format!("records/{id}.yaml"),
                    &format!("/replacedBy/{i}"),
                );
            }
        }
    }
    Some(reg)
}

fn check_record(rec: &Value, rel: &str, sv: &'static str, f: &mut Findings) {
    if sv != REGISTRY {
        check_names(rec, rel, sv, f);
    }
    let empty = Vec::new();
    let mut sources = HashSet::new();
    for (i, s) in rec["sources"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .enumerate()
    {
        if let Some(id) = s["id"].as_str() {
            if !sources.insert(id) {
                f.error(
                    R,
                    "TYPE-02",
                    common_version(sv),
                    format!("duplicate Source id {id}"),
                    rel,
                    &format!("/sources/{i}"),
                );
            }
        }
    }
    let mut refs = Vec::new();
    crate::repository::history::evidence_refs(rec, String::new(), &mut refs);
    for (p, s) in refs {
        if !sources.contains(s) {
            f.error(
                R,
                "TYPE-03",
                common_version(sv),
                format!("Evidence source {s} is not a Source of this file"),
                rel,
                &p,
            );
        }
    }
    let numbers = rec["numbers"].as_array().unwrap_or(&empty);
    let ids: HashMap<&str, &Value> = numbers
        .iter()
        .filter_map(|n| n["id"].as_str().map(|i| (i, n)))
        .collect();
    if ids.len() != numbers.iter().filter(|n| n["id"].is_string()).count() {
        f.error(
            R,
            "REG-03",
            sv,
            "number claim ids are not unique",
            rel,
            "/numbers",
        );
    }
    let adopted = numbers
        .iter()
        .filter(|n| n["decision"] == "adopted")
        .count();
    if adopted > 1 {
        f.error(
            R,
            "REG-03",
            sv,
            format!("{adopted} number claims are adopted at once"),
            rel,
            "/numbers",
        );
    }
    let kinds = crate::repository::glyphs::source_kinds(&rec["sources"]);
    for (i, n) in numbers.iter().enumerate() {
        let p = format!("/numbers/{i}");
        if let Some(s) = n["supersedes"].as_str() {
            match ids.get(s) {
                None => f.error(
                    R,
                    "REG-04",
                    sv,
                    format!("supersedes {s} is not a claim of this file"),
                    rel,
                    &format!("{p}/supersedes"),
                ),
                Some(old) if old["decision"] != "retracted" => f.error(
                    R,
                    "REG-04",
                    sv,
                    format!("superseded claim {s} is not retracted"),
                    rel,
                    &format!("{p}/supersedes"),
                ),
                _ => {}
            }
        }
        // REG-03: Gregorian period as a range of existing dates.
        let g = &n["structured"]["period"]["gregorian"];
        if let (Some(a), Some(b)) = (g["from"].as_str(), g["to"].as_str()) {
            let (a, b) = (
                crate::common::time::Date::parse(a),
                crate::common::time::Date::parse(b),
            );
            if a.is_none() || b.is_none() || a > b {
                f.error(
                    R,
                    "REG-03",
                    sv,
                    "period.gregorian is not a range of existing dates",
                    rel,
                    &format!("{p}/structured/period"),
                );
            }
        }
        // GLYPH-05 in number claims: the evidence of a glyph read elsewhere.
        for (j, g) in n["glyphs"].as_array().into_iter().flatten().enumerate() {
            if !crate::repository::glyphs::other_source_evidence(g, &kinds) {
                f.error(
                    R,
                    "GLYPH-05",
                    crate::repository::GLYPHS,
                    "an illegible glyph read in another source needs the promulgated text and a distinct non-draft source",
                    rel,
                    &format!("{p}/glyphs/{j}/evidence"),
                );
            }
        }
        // GLYPH-04 in number claims: offset into raw.
        if let Some(raw) = n["raw"].as_str() {
            let raw: Vec<char> = raw.chars().collect();
            for (j, g) in n["glyphs"].as_array().into_iter().flatten().enumerate() {
                let (Some(o), Some(rec_)) = (g["offset"].as_u64(), g["recorded"].as_str()) else {
                    continue;
                };
                let r: Vec<char> = rec_.chars().collect();
                if crate::repository::glyphs::recorded_at(&raw, o, &r).is_none() {
                    f.error(
                        R,
                        "GLYPH-04",
                        crate::repository::GLYPHS,
                        format!("recorded text is not at offset {o} of raw"),
                        rel,
                        &format!("{p}/glyphs/{j}"),
                    );
                }
            }
        }
    }
}

/// REG-06: within one Record, name ids are unique and no two names share
/// a `kind` and a `value` (compared as code points, never normalized).
/// A name whose fields are not strings is a schema error reported as REG-06
/// already, so it is skipped here rather than reported twice.
fn check_names(rec: &Value, rel: &str, sv: &'static str, f: &mut Findings) {
    let mut ids = HashSet::new();
    let mut pairs = HashSet::new();
    for (i, name) in rec["names"].as_array().into_iter().flatten().enumerate() {
        if let Some(id) = name["id"].as_str() {
            if !ids.insert(id) {
                f.error(
                    R,
                    "REG-06",
                    sv,
                    format!("name id {id} is not unique in this Record"),
                    rel,
                    &format!("/names/{i}/id"),
                );
            }
        }
        if let (Some(kind), Some(value)) = (name["kind"].as_str(), name["value"].as_str()) {
            if !pairs.insert((kind, value)) {
                f.error(
                    R,
                    "REG-06",
                    sv,
                    format!(
                        "another name of this Record has the kind {kind} and the value {value}"
                    ),
                    rel,
                    &format!("/names/{i}"),
                );
            }
        }
    }
}

/// The registry check of `dir`.
pub fn check_with_space(dir: &Path, space: Option<&str>) -> Report {
    let mut f = Findings::default();
    load_with_space(dir, space, &mut f);
    let mut r = f.into_report(&[R]);
    r.target
        .insert("repository".into(), json!(dir.to_string_lossy()));
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn glyph_findings(offset: u64) -> Vec<(String, String)> {
        let rec = json!({"numbers": [{
            "id": "n1",
            "decision": "adopted",
            "raw": "第一号",
            "glyphs": [{"offset": offset, "recorded": "号"}],
        }]});
        let mut f = Findings::default();
        check_record(&rec, "records/x.yaml", REGISTRY, &mut f);
        f.items
            .iter()
            .map(|(_, d)| (d.rule.clone(), d.message.clone()))
            .collect()
    }

    /// GLYPH-05 applies to the glyphs of a number claim with the Sources of
    /// its record.
    #[test]
    fn a_number_glyph_read_in_another_source_cites_the_promulgated_text() {
        let rec = |second: &str| {
            json!({
                "sources": [{"id": "kanpo", "kind": "promulgation"}, {"id": "egov", "kind": "egov"}, {"id": "original", "kind": "other"}],
                "numbers": [{"id": "n1", "decision": "adopted", "raw": "第一号",
                    "glyphs": [{"kind": "illegible", "basis": "otherSource", "offset": 1, "recorded": "一",
                        "evidence": [{"source": "kanpo"}, {"source": second}]}]}],
            })
        };
        let rules = |second: &str| {
            let mut f = Findings::default();
            check_record(&rec(second), "records/x.yaml", REGISTRY, &mut f);
            f.items
                .iter()
                .map(|(_, d)| d.rule.clone())
                .collect::<Vec<_>>()
        };
        assert!(rules("original").is_empty());
        assert_eq!(rules("egov"), ["GLYPH-05"]);
    }

    /// TYPE-02 applies to the Sources of every registry version, with the
    /// common version that the registry version cites.
    #[test]
    fn a_repeated_source_id_of_a_record_is_reported() {
        let rec =
            json!({"names": [], "sources": [{"id": "s"}, {"id": "t"}, {"id": "s"}, {"id": "s"}]});
        for (sv, common) in [
            (REGISTRY, "common/v1alpha1"),
            (REGISTRY_V2, "common/v1alpha1"),
            (REGISTRY_V3, "common/v1alpha3"),
        ] {
            let mut f = Findings::default();
            check_record(&rec, "records/x.yaml", sv, &mut f);
            let found: Vec<_> = f
                .items
                .iter()
                .map(|(c, d)| (*c, d.rule.as_str(), d.schema_version.as_str()))
                .collect();
            assert_eq!(found, [(R, "TYPE-02", common); 2], "{sv}");
        }
    }

    #[test]
    fn a_glyph_offset_beyond_the_raw_number_is_a_finding_not_a_panic() {
        assert!(glyph_findings(2).is_empty());
        for offset in [0, 3, 9, u64::from(u32::MAX) + 1, u64::MAX - 1, u64::MAX] {
            assert_eq!(
                glyph_findings(offset),
                [(
                    "GLYPH-04".to_owned(),
                    format!("recorded text is not at offset {offset} of raw")
                )],
                "{offset}"
            );
        }
    }
}

#[cfg(test)]
mod space_tests {
    use super::*;

    #[test]
    fn every_supported_version_has_its_own_schema() {
        assert!(validator(REGISTRY).is_some() && validator(REGISTRY_V2).is_some());
        assert!(validator(REGISTRY_V3).is_some());
        assert!(validator("loj-registry/v1alpha4").is_none());
        let names = json!({"schemaVersion": REGISTRY_V2, "id": "a", "names": []});
        assert!(!validator(REGISTRY).unwrap().is_valid(&names));
    }

    #[test]
    fn rule_version_cites_the_declared_version_or_v1alpha1() {
        assert_eq!(
            rule_version(&json!({"schemaVersion": REGISTRY_V2})),
            REGISTRY_V2
        );
        assert_eq!(rule_version(&json!({"schemaVersion": REGISTRY})), REGISTRY);
        assert_eq!(
            rule_version(&json!({"schemaVersion": REGISTRY_V3})),
            REGISTRY_V3
        );
        for unknown in [
            json!({"schemaVersion": "loj-registry/v1alpha4"}),
            json!({"schemaVersion": "Loj-registry/v1alpha3"}),
            json!({"schemaVersion": " loj-registry/v1alpha3"}),
            json!({}),
        ] {
            assert_eq!(version(&unknown), None);
            assert_eq!(rule_version(&unknown), REGISTRY);
        }
    }

    /// VAL-03 (common/v1alpha3): a Record ID resolves by the `id` of a
    /// Record only, compared code point by code point. An alias, a value that
    /// differs only in case, and a file name that is not the `id` are Record
    /// IDs not in the registry. The earlier versions still resolve aliases,
    /// ignoring case (RID-03 of loj-registry/v1alpha1 and v1alpha2).
    #[test]
    fn common_v1alpha3_resolves_record_ids_by_id_only() {
        const V3: &str = "common/v1alpha3";
        let resolved = || Resolution::Resolved("a7k2m9qd3x".into());
        let mut reg = Registry::default();
        reg.records.insert(
            "a7k2m9qd3x".into(),
            json!({"id": "a7k2m9qd3x", "status": "active"}),
        );
        reg.aliases.insert("old-name".into(), "a7k2m9qd3x".into());
        reg.records.insert(
            "m3k2m9qd3x".into(),
            json!({"id": "m3k2m9qd3x", "status": "merged",
                "replacedBy": [{"record": {"id": "old-name"}}]}),
        );
        for common in [V3, COMMON, "common/v1alpha2"] {
            assert_eq!(
                reg.resolve_in(&json!({"id": "a7k2m9qd3x"}), common),
                resolved()
            );
        }
        for id in ["old-name", "OLD-Name", "m3k2m9qd3x"] {
            assert_eq!(
                reg.resolve_in(&json!({"id": id}), COMMON),
                resolved(),
                "{id}"
            );
            assert_eq!(reg.resolve(&json!({"id": id})), resolved(), "{id}");
            assert!(
                matches!(
                    reg.resolve_in(&json!({"id": id}), V3),
                    Resolution::NotFetched(_)
                ),
                "{id}"
            );
        }
        for id in ["A7K2M9QD3X", "a7k2m9qd3X"] {
            assert!(
                matches!(
                    reg.resolve_in(&json!({"id": id}), V3),
                    Resolution::NotFetched(_)
                ),
                "{id}"
            );
        }
        // A Record whose file name is not its `id` (REG-01) resolves by `id`.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/loj-spec/conformance/common/v1alpha3/valid/common-080/registry");
        let mut f = Findings::default();
        let reg = load_with_space(&dir, Some("loj"), &mut f).unwrap();
        assert!(f.items.iter().any(|(_, d)| d.rule == "REG-01"));
        assert_eq!(
            reg.resolve_in(&json!({"id": "7qx2m4d9ab"}), V3),
            Resolution::Resolved("7qx2m4d9ab".into())
        );
        assert!(matches!(
            reg.resolve_in(&json!({"id": "3hq8w2n5tf"}), V3),
            Resolution::NotFetched(_)
        ));
    }

    /// spec/README.md, "登録台帳の版": whether an alias resolves is decided by
    /// the common version of the combination when it says so (VAL-03 of
    /// v1alpha3), otherwise by RID-03 of the registry version.
    #[test]
    fn aliases_resolve_by_the_common_version_then_the_registry_version() {
        let mut reg = Registry::default();
        reg.records.insert(
            "a7k2m9qd3x".into(),
            json!({"id": "a7k2m9qd3x", "status": "active"}),
        );
        reg.aliases.insert("old-name".into(), "a7k2m9qd3x".into());
        let alias = json!({"id": "old-name"});
        for registry in [REGISTRY, REGISTRY_V2, REGISTRY_V3] {
            reg.versions = [registry].into();
            for common in [COMMON, "common/v1alpha2", "common/v1alpha3"] {
                assert_eq!(
                    matches!(reg.resolve_in(&alias, common), Resolution::Resolved(_)),
                    registry != REGISTRY_V3 && common != "common/v1alpha3",
                    "{registry} with {common}"
                );
                assert!(matches!(
                    reg.resolve_in(&json!({"id": "a7k2m9qd3x"}), common),
                    Resolution::Resolved(_)
                ));
            }
            // A fixed reference: common/v1alpha1.
            assert_eq!(reg.resolve(&alias), reg.resolve_in(&alias, COMMON));
        }
    }

    /// RID-03: names are display values; a reference never resolves by them.
    #[test]
    fn names_are_not_used_to_resolve_records() {
        let mut reg = Registry::default();
        reg.records.insert(
            "a7k2m9qd3x".into(),
            json!({"schemaVersion": REGISTRY_V2, "id": "a7k2m9qd3x", "status": "active",
                "names": [{"id": "m1", "kind": "abbreviation", "value": "b7k2m9qd3x"},
                          {"id": "m2", "kind": "commonName", "value": "祝日法"}]}),
        );
        for id in ["b7k2m9qd3x", "祝日法", "m1"] {
            assert!(
                matches!(reg.resolve(&json!({"id": id})), Resolution::NotFetched(_)),
                "{id}"
            );
        }
        assert_eq!(
            reg.resolve(&json!({"id": "a7k2m9qd3x"})),
            Resolution::Resolved("a7k2m9qd3x".into())
        );
    }
    #[test]
    fn split_candidates_require_serializable_targets_and_form_a_set() {
        let mut reg = Registry::default();
        let reference = json!({"id":"split"});
        for entries in [
            json!([]),
            json!([{"record":{"id":"local"}}]),
            json!([{"record":{"space":"alpha"}}]),
        ] {
            reg.records.insert(
                "split".into(),
                json!({"status":"split", "replacedBy": entries}),
            );
            assert!(matches!(reg.resolve(&reference), Resolution::NotFetched(_)));
        }
        reg.space = "alpha".into();
        reg.records.insert(
            "split".into(),
            json!({"status":"split","replacedBy":[
            {"record":{"id":"next"}},{"record":{"space":"alpha","id":"next"}},
            {"record":{"space":"beta","id":"remote"}}]}),
        );
        assert_eq!(
            reg.resolve(&reference),
            Resolution::Candidates(vec!["loj:alpha/next".into(), "loj:beta/remote".into()])
        );
    }

    #[test]
    fn explicit_space_is_context_not_an_identifier_alias() {
        let mut reg = Registry::default();
        reg.records.insert(
            "synthetic".into(),
            json!({"id":"synthetic", "status":"active"}),
        );
        let local = json!({"id":"synthetic"});
        let explicit = json!({"id":"synthetic", "space":"alpha"});
        assert_eq!(
            reg.resolve(&local),
            Resolution::Resolved("synthetic".into())
        );
        assert!(matches!(reg.resolve(&explicit), Resolution::NotFetched(_)));
        assert_eq!(reg.target(&local), None);
        reg.space = "alpha".into();
        assert_eq!(reg.resolve(&explicit), reg.resolve(&local));
        assert_eq!(reg.target(&local).as_deref(), Some("loj:alpha/synthetic"));
        assert!(matches!(
            reg.resolve(&json!({"id":"synthetic", "space":"beta"})),
            Resolution::NotFetched(_)
        ));
        reg.records.get_mut("synthetic").unwrap()["status"] = json!("unknown-future-status");
        assert!(matches!(reg.resolve(&local), Resolution::NotFetched(_)));
    }
}
