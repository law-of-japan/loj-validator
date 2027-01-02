//! L3 historyStructure of `history.yaml` (loj-history/v1alpha1: HIST, REV;
//! common: TIME) and its evidence references (TYPE-03, TYPE-05).
use super::{EVIDENCE as EV, HISTORY, HS};
use crate::common::findings::{common_type_rule, Findings};
use crate::common::time::{calc, fixed_day, Date};
use crate::common::{Check, Class, COMMON};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const SCHEMA: &str =
    include_str!("../../../../vendor/loj-spec/schemas/loj-history/v1alpha1/history.schema.json");
const TYPES_V4: &str =
    include_str!("../../../../vendor/loj-spec/schemas/common/v1alpha4/types.schema.json");
pub const TYPES_V3: &str =
    include_str!("../../../../vendor/loj-spec/schemas/common/v1alpha3/types.schema.json");
pub const TYPES: &str =
    include_str!("../../../../vendor/loj-spec/schemas/common/v1alpha1/types.schema.json");

pub(crate) fn validator() -> &'static jsonschema::Validator {
    static V: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
    V.get_or_init(|| crate::common::validator(SCHEMA, &[TYPES]))
}

const FILE: &str = "history.yaml";

/// Map a schema error of the history manifest to its rule.
pub(crate) fn classify(schema_path: &str, instance: &str) -> (Check, &'static str, &'static str) {
    for (path, rule) in [
        ("/properties/revisions/items/allOf/0/then", "HIST-05"),
        ("/properties/revisions/items/allOf/0/else", "HIST-04"),
        ("/properties/revisions/items/allOf/1", "HIST-04"),
        ("/properties/revisions/items/allOf/2", "HIST-10"),
        (
            "/properties/revisions/items/properties/applicability/allOf",
            "HIST-07",
        ),
        (
            "/properties/revisions/items/properties/applicability/properties/conditions/items/properties/provisions/minItems",
            "HIST-07",
        ),
        (
            "/properties/revisions/items/properties/applicability/properties/conditions/items/properties/provisions/type",
            "HIST-07",
        ),
        (
            "/properties/revisions/items/properties/applicability/properties/conditions/items/properties/afterTermination",
            "HIST-07",
        ),
        ("/properties/termination/items/allOf/0", "HIST-12"),
    ] {
        if schema_path.starts_with(path) {
            return (HS, rule, HISTORY);
        }
    }
    if schema_path.contains("/$defs/revisionId") {
        return (HS, "REV-01", HISTORY);
    }
    if let Some((check, rule)) = common_type_rule(schema_path) {
        if rule == "TIME-01" && previous_term(schema_path, instance) {
            return (check, "TIME-08", COMMON);
        }
        return (check, rule, COMMON);
    }
    if let Some(path) = schema_path.strip_prefix("/properties/revisions/items/properties/text/") {
        // Shared types have already been classified above. VAL-07 leaves
        // unknown fields and schema-only constraints with HIST-01.
        let keyword = path.rsplit('/').next().unwrap_or("");
        if matches!(keyword, "required" | "enum" | "type" | "pattern" | "not")
            || path == "properties/variances/items/properties/readings/minItems"
            || path == "allOf/0/then/properties/sources/minItems"
        {
            return (HS, "HIST-08", HISTORY);
        }
    }
    (HS, "HIST-01", HISTORY)
}

/// TIME-08: whether a schema error on a TimePoint is one of the shape of its
/// `previousTerms` that lies outside `PreviousTerm` itself: the list, its place
/// in a `base`, and the fields of `changedBy`. The other fields of a `time` are those of every
/// TimePoint (TIME-01).
fn previous_term(schema_path: &str, instance: &str) -> bool {
    let (_, def) = schema_path.rsplit_once("/$defs/").unwrap_or(("", ""));
    match def.split('/').next() {
        Some("TimePoint") => def.contains("/properties/previousTerms"),
        Some("DeterminedBy") => instance
            .rsplit('/')
            .take(2)
            .any(|segment| segment == "changedBy"),
        _ => false,
    }
}

/// TIME-08: the items of every `previousTerms` list with their pointers. The
/// field is known from loj-history/v1alpha3 on, so an earlier manifest has none.
pub(crate) fn previous_terms(h: &Value) -> Vec<(String, &Value)> {
    fn walk<'a>(v: &'a Value, pointer: &str, out: &mut Vec<(String, &'a Value)>) {
        match v {
            Value::Object(m) => {
                for (k, x) in m {
                    let p = format!("{pointer}/{k}");
                    if k == "previousTerms" {
                        for (i, item) in list(x).iter().enumerate() {
                            out.push((format!("{p}/{i}"), item));
                        }
                    }
                    walk(x, &p, out);
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    walk(x, &format!("{pointer}/{i}"), out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    if super::history_version(h) == Some(super::HISTORY_V3) {
        walk(h, "", &mut out);
    }
    out
}

/// Walk every TimePoint (`effective`, `base`) with its JSON pointer. The `time`
/// of an earlier term is given by [`previous_terms`].
pub(crate) fn time_points<'a>(v: &'a Value, pointer: String, out: &mut Vec<(String, &'a Value)>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let p = format!("{pointer}/{k}");
                if matches!(k.as_str(), "effective" | "base" | "promulgated") && x.is_object() {
                    out.push((p.clone(), x));
                }
                time_points(x, p, out);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                time_points(x, format!("{pointer}/{i}"), out);
            }
        }
        _ => {}
    }
}

/// Walk every Evidence list (`evidence`, `surveyed`, `text.sources`).
pub(crate) fn evidence_refs<'a>(v: &'a Value, pointer: String, out: &mut Vec<(String, &'a str)>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let p = format!("{pointer}/{k}");
                let list = k == "evidence"
                    || k == "surveyed"
                    || k == "correctionsSurveyed"
                    || (k == "sources" && m.contains_key("status"));
                if list {
                    if let Some(a) = x.as_array() {
                        for (i, e) in a.iter().enumerate() {
                            if let Some(s) = e["source"].as_str() {
                                out.push((format!("{p}/{i}"), s));
                            }
                        }
                    }
                }
                evidence_refs(x, p, out);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                evidence_refs(x, format!("{pointer}/{i}"), out);
            }
        }
        _ => {}
    }
}

/// TIME-02 / TIME-03 / TIME-04 on one TimePoint.
pub(crate) fn check_time(tp: &Value, pointer: &str, file: &str, f: &mut Findings, check: Check) {
    let value = tp["value"].as_str();
    match tp["state"].as_str() {
        Some("date") => {
            let ok = match (tp["precision"].as_str(), value) {
                (Some("day"), Some(v)) => Date::parse(v).is_some(),
                (Some("month"), Some(v)) => {
                    v.len() == 7 && Date::parse(&format!("{v}-01")).is_some()
                }
                (Some("year"), Some(v)) => {
                    v.len() == 4 && Date::parse(&format!("{v}-01-01")).is_some()
                }
                _ => true, // shape errors are TIME-01 (schema)
            };
            if !ok {
                f.error(
                    check,
                    "TIME-02",
                    COMMON,
                    "date value is not an existing Gregorian date of its precision",
                    file,
                    pointer,
                );
            }
        }
        Some("derived") => {
            if let Some(base) = fixed_day(&tp["base"]) {
                match value.and_then(Date::parse) {
                    None => f.error(
                        check,
                        "TIME-03",
                        COMMON,
                        "derived with a fixed base requires the computed value",
                        file,
                        pointer,
                    ),
                    Some(v) => {
                        if tp.get("calc").is_some() {
                            match calc(&tp["calc"], base) {
                                Some(c) if c == v => {}
                                Some(c) => f.error(
                                    check,
                                    "TIME-03",
                                    COMMON,
                                    format!(
                                        "value {} differs from calc result {}",
                                        v.to_iso(),
                                        c.to_iso()
                                    ),
                                    file,
                                    pointer,
                                ),
                                None => f.note(
                                    check,
                                    Class::Undetermined,
                                    "TIME-03",
                                    COMMON,
                                    "calc could not be evaluated within the supported date range",
                                    file,
                                    pointer,
                                ),
                            }
                        } else {
                            f.note(
                                check,
                                Class::Warning,
                                "TIME-03",
                                COMMON,
                                "derived without calc: computed value not checked",
                                file,
                                pointer,
                            );
                        }
                    }
                }
            } else if tp.get("value").is_some() {
                f.error(
                    check,
                    "TIME-03",
                    COMMON,
                    "derived without a fixed base must not have a value",
                    file,
                    pointer,
                );
            }
        }
        _ => {}
    }
    if tp.get("determinedBy").is_some() && tp.get("delegation").is_none() {
        f.error(
            check,
            "TIME-04",
            COMMON,
            "determinedBy requires the delegation it determined",
            file,
            pointer,
        );
    }
}

/// The elements of an array, or nothing when `v` is not an array (the schema
/// check has already reported that).
pub(crate) fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// Revisions and relations of the manifest by id.
type ById<'a> = HashMap<&'a str, &'a Value>;

/// Check one parsed history manifest (schemaVersion already confirmed).
pub(crate) fn check(h: &Value, repo: &Path, f: &mut Findings) {
    f.applicable.insert(HS);
    f.applicable.insert(EV);
    if super::since_v2(h) {
        static V2: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
        static V3: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
        let (cell, schema, types) = if h["schemaVersion"] == super::HISTORY_V3 {
            (
                &V3,
                include_str!(
                    "../../../../vendor/loj-spec/schemas/loj-history/v1alpha3/history.schema.json"
                ),
                TYPES_V4,
            )
        } else {
            (
                &V2,
                include_str!(
                    "../../../../vendor/loj-spec/schemas/loj-history/v1alpha2/history.schema.json"
                ),
                TYPES_V3,
            )
        };
        let schema = cell.get_or_init(|| crate::common::validator(schema, &[types]));
        f.schema(schema, h, FILE, |p, i| {
            if i.starts_with("/sources/") && i.contains("/artifacts") {
                (EV, "TYPE-02", super::collation::COMMON)
            } else {
                classify(p, i)
            }
        });
        super::collation::validate_sources(h, f);
    } else {
        f.schema(validator(), h, FILE, classify);
    }
    let sources = source_ids(h, f);
    evidence_sources(h, &sources, f);
    let relations = relation_ids(h, f);
    let revisions = list(&h["revisions"]);
    let by_id = revision_ids(revisions, f);
    // loj-history orders month and year dates as intervals from v1alpha2 on.
    let intervals = super::since_v2(h);
    // HIST-04: origins, basedOn targets and cycles.
    if !revisions.iter().any(|r| r.get("origin").is_some()) {
        f.error(
            HS,
            "HIST-04",
            HISTORY,
            "the manifest has no origin revision",
            FILE,
            "/revisions",
        );
    }
    for (i, r) in revisions.iter().enumerate() {
        let p = format!("/revisions/{i}");
        let retroactive = list(&r["basis"]).iter().any(|basis| {
            relations
                .get(basis["relation"].as_str().unwrap_or(""))
                .is_some_and(|relation| {
                    list(&relation["items"]).iter().any(|item| {
                        list(&basis["items"]).contains(&item["id"])
                            && item.get("retroactive").is_some()
                    })
                })
        });
        based_on(r, &p, &by_id, retroactive, intervals, f);
        basis(r, &p, &relations, intervals, f);
        replaced_by(r, &p, &by_id, f);
        verified_sources(h, r, &p, f);
    }
    one_revision_per_time(revisions, f);
    packages(revisions, &by_id, intervals, repo, f);
    termination(h, &relations, revisions, intervals, f);
    if h["schemaVersion"] == super::HISTORY_V3 {
        current_terms(revisions, f);
        after_termination(h, revisions, f);
    }
    // TIME-02..04 on every TimePoint.
    let mut tps = Vec::new();
    time_points(h, String::new(), &mut tps);
    for (p, item) in previous_terms(h) {
        tps.push((format!("{p}/time"), &item["time"]));
    }
    for (p, tp) in tps {
        check_time(tp, &p, FILE, f, HS);
    }
}

/// HIST-05 (loj-history/v1alpha3): the earlier terms of a Revision based on
/// items of a relation are those of the items, so its own `effective` has none.
fn current_terms(revisions: &[Value], f: &mut Findings) {
    for (i, r) in revisions.iter().enumerate() {
        if list(&r["basis"])
            .iter()
            .any(|b| b.get("relation").is_some())
            && r["effective"].get("previousTerms").is_some()
        {
            f.error(
                HS,
                "HIST-05",
                HISTORY,
                "a revision based on items of a relation takes previousTerms from the items",
                FILE,
                &format!("/revisions/{i}/effective/previousTerms"),
            );
        }
    }
}

/// HIST-07 (loj-history/v1alpha3): a condition that applies after the end of
/// the law needs that end in the manifest (HIST-12). An empty `termination`
/// records no end.
fn after_termination(h: &Value, revisions: &[Value], f: &mut Findings) {
    if h.get("termination").is_some_and(|t| *t != json!([])) {
        return;
    }
    for (i, r) in revisions.iter().enumerate() {
        for (j, c) in list(&r["applicability"]["conditions"]).iter().enumerate() {
            if c["afterTermination"] == true {
                f.error(
                    HS,
                    "HIST-07",
                    HISTORY,
                    "afterTermination is true but the manifest has no termination",
                    FILE,
                    &format!("/revisions/{i}/applicability/conditions/{j}/afterTermination"),
                );
            }
        }
    }
}

/// GLYPH-10: the `text.sources` of a revision with `glyphCheck: verified`
/// point to a Source with `glyphPreservation: preserved`, and, from
/// loj-glyphs/v1alpha3, to a Source of `kind: promulgation` (an official
/// correction does not count). The glyph-notes version is that of the CORE-05
/// combination of the history manifest version, since the condition applies
/// to revisions without a glyph-notes file. A history version whose rows have
/// more than one glyph-notes version (v1alpha1) keeps the first condition,
/// which every glyph-notes version has, reported as loj-glyphs/v1alpha1.
fn verified_sources(h: &Value, r: &Value, p: &str, f: &mut Findings) {
    if r["text"]["glyphCheck"] != "verified" {
        return;
    }
    let glyphs = h["schemaVersion"]
        .as_str()
        .and_then(crate::common::combination::glyphs_with_history)
        .unwrap_or(super::GLYPHS);
    let cited: Vec<&Value> = list(&r["text"]["sources"])
        .iter()
        .filter_map(|e| list(&h["sources"]).iter().find(|s| s["id"] == e["source"]))
        .collect();
    let pointer = format!("{p}/text/sources");
    if !cited.iter().any(|s| s["glyphPreservation"] == "preserved") {
        f.error(
            EV,
            "GLYPH-10",
            glyphs,
            "verified glyphCheck requires evidence from a glyph-preserving Source",
            FILE,
            &pointer,
        );
    }
    if glyphs == super::GLYPHS_V3 && !cited.iter().any(|s| s["kind"] == "promulgation") {
        f.error(
            EV,
            "GLYPH-10",
            glyphs,
            "verified glyphCheck requires evidence from a promulgation Source",
            FILE,
            &pointer,
        );
    }
}

/// Source ids are unique: HIST-02 of loj-history/v1alpha1, which
/// loj-history leaves from v1alpha2 on to TYPE-02 of the common types. The category
/// follows the rule (VAL-07: TYPE is evidence).
fn source_ids<'a>(h: &'a Value, f: &mut Findings) -> HashSet<&'a str> {
    let (check, rule, version) = if super::since_v2(h) {
        (EV, "TYPE-02", super::collation::COMMON)
    } else {
        (HS, "HIST-02", HISTORY)
    };
    let mut sources = HashSet::new();
    for (i, s) in list(&h["sources"]).iter().enumerate() {
        if let Some(id) = s["id"].as_str() {
            if !sources.insert(id) {
                f.error(
                    check,
                    rule,
                    version,
                    format!("duplicate Source id {id}"),
                    FILE,
                    &format!("/sources/{i}"),
                );
            }
        }
    }
    sources
}

/// TYPE-03: Evidence points to a Source of this file.
fn evidence_sources(h: &Value, sources: &HashSet<&str>, f: &mut Findings) {
    let mut refs = Vec::new();
    evidence_refs(h, String::new(), &mut refs);
    for (p, s) in refs {
        if !sources.contains(s) {
            f.error(
                EV,
                "TYPE-03",
                COMMON,
                format!("Evidence source {s} is not a Source of this file"),
                FILE,
                &p,
            );
        }
    }
}

/// HIST-03: relation ids, and item ids within a relation, are unique.
fn relation_ids<'a>(h: &'a Value, f: &mut Findings) -> ById<'a> {
    let mut relations = ById::new();
    for (i, r) in list(&h["relations"]).iter().enumerate() {
        let Some(id) = r["id"].as_str() else { continue };
        if relations.insert(id, r).is_some() {
            f.error(
                HS,
                "HIST-03",
                HISTORY,
                format!("duplicate relation id {id}"),
                FILE,
                &format!("/relations/{i}"),
            );
        }
        let mut items = HashSet::new();
        if r["status"] == "active"
            && matches!(r["type"].as_str(), Some("repeals" | "totallyRevises"))
            && list(&r["items"])
                .iter()
                .filter(|item| item["verification"]["state"] != "retracted")
                .count()
                > 1
        {
            f.error(
                HS,
                "HIST-03",
                HISTORY,
                "active termination relation has multiple non-retracted items",
                FILE,
                &format!("/relations/{i}/items"),
            );
        }
        for (j, it) in list(&r["items"]).iter().enumerate() {
            if let Some(iid) = it["id"].as_str() {
                if !items.insert(iid) {
                    f.error(
                        HS,
                        "HIST-03",
                        HISTORY,
                        format!("duplicate item id {iid} in relation {id}"),
                        FILE,
                        &format!("/relations/{i}/items/{j}"),
                    );
                }
            }
        }
    }
    relations
}

/// REV-01: revision ids are unique.
fn revision_ids<'a>(revisions: &'a [Value], f: &mut Findings) -> ById<'a> {
    let mut by_id = ById::new();
    for (i, r) in revisions.iter().enumerate() {
        if let Some(id) = r["id"].as_str() {
            if by_id.insert(id, r).is_some() {
                f.error(
                    HS,
                    "REV-01",
                    HISTORY,
                    format!("duplicate revision_id {id}"),
                    FILE,
                    &format!("/revisions/{i}/id"),
                );
            }
        }
    }
    by_id
}

/// Shared by history validation and the revisionAdd comparison (CHG-02).
pub(crate) fn based_on_order(r: &Value, b: &str, by_id: &ById, mut error: impl FnMut(String)) {
    let Some(base) = by_id.get(b) else {
        error(format!("basedOn {b} is not a revision of this manifest"));
        return;
    };
    if r["status"] == "active" && base["status"] != "active" {
        error("active revision cannot be based on a withdrawn, merged or split revision".into());
    }
    let mut seen = HashSet::from([r["id"].as_str().unwrap_or("")]);
    let mut cur = b;
    while let Some(next) = by_id.get(cur) {
        if !seen.insert(cur) {
            error("basedOn forms a cycle".into());
            break;
        }
        match next["basedOn"].as_str() {
            Some(n) => cur = n,
            None => break,
        }
    }
}

/// Whether TimePoint `a` is after `b` (HIST-06, HIST-12), or `None` when the
/// order is not determined: by fixed days, and with `intervals`
/// (loj-history/v1alpha2) also by the intervals of month and year dates.
fn after(a: &Value, b: &Value, intervals: bool) -> Option<bool> {
    if intervals {
        crate::common::time::interval_order(a, b).map(|o| o.is_gt())
    } else {
        fixed_day(a).zip(fixed_day(b)).map(|(a, b)| a > b)
    }
}

/// HIST-04: the basedOn target exists and the chain has no cycle.
/// HIST-06: the base state does not take effect after the revision.
fn based_on(
    r: &Value,
    p: &str,
    by_id: &ById,
    retroactive: bool,
    intervals: bool,
    f: &mut Findings,
) {
    let b = match &r["basedOn"] {
        Value::String(b) => b.as_str(),
        Value::Object(_) => {
            f.note(
                HS,
                Class::Pending,
                "HIST-06",
                HISTORY,
                "basedOn is unknown; order pending",
                FILE,
                &format!("{p}/basedOn"),
            );
            return;
        }
        _ => return,
    };
    based_on_order(r, b, by_id, |message| {
        f.error(
            HS,
            "HIST-04",
            HISTORY,
            message,
            FILE,
            &format!("{p}/basedOn"),
        );
    });
    let Some(base) = by_id.get(b) else { return };
    if base["origin"] == "coverageStart" && fixed_day(&base["effective"]).is_none() {
        return;
    }
    match after(&base["effective"], &r["effective"], intervals) {
        Some(true) if !retroactive => f.note(
            HS,
            Class::Warning,
            "HIST-06",
            HISTORY,
            "base state takes effect after this revision",
            FILE,
            &format!("{p}/effective"),
        ),
        Some(_) => {}
        None => f.note(
            HS,
            Class::Undetermined,
            "HIST-06",
            HISTORY,
            "effective times are not both dates; order not determined",
            FILE,
            &format!("{p}/effective"),
        ),
    }
}

/// HIST-05: basis refers to items of one relation of this manifest, and
/// each item takes effect when the revision does.
fn basis(r: &Value, p: &str, relations: &ById, intervals: bool, f: &mut Findings) {
    if r.get("origin").is_none() && list(&r["basis"]).len() != 1 {
        f.error(
            HS,
            "HIST-05",
            HISTORY,
            "non-origin revision requires exactly one basis",
            FILE,
            &format!("{p}/basis"),
        );
    }
    let mut basis_relations = HashSet::new();
    for (j, b) in list(&r["basis"]).iter().enumerate() {
        let Some(rel) = b["relation"].as_str() else {
            continue;
        };
        basis_relations.insert(rel);
        let bp = format!("{p}/basis/{j}");
        let Some(relation) = relations.get(rel) else {
            f.error(
                HS,
                "HIST-05",
                HISTORY,
                format!("basis relation {rel} is not in this manifest"),
                FILE,
                &bp,
            );
            continue;
        };
        if r["status"] == "active" && relation["status"] == "retracted" {
            f.error(
                HS,
                "HIST-05",
                HISTORY,
                "active revision cannot use a retracted relation",
                FILE,
                &bp,
            );
        }
        let retroactive = list(&relation["items"]).iter().any(|item| {
            list(&b["items"]).contains(&item["id"]) && item.get("retroactive").is_some()
        });
        match after(&relation["promulgated"], &r["effective"], intervals) {
            Some(true) if !retroactive => f.note(
                HS,
                Class::Warning,
                "HIST-06",
                HISTORY,
                "revision takes effect before promulgation without retroactive evidence",
                FILE,
                &format!("{p}/effective"),
            ),
            None => f.note(
                HS,
                Class::Undetermined,
                "HIST-06",
                HISTORY,
                "promulgation and effective dates cannot be ordered",
                FILE,
                &format!("{p}/effective"),
            ),
            _ => {}
        }
        for (k, item) in list(&b["items"]).iter().enumerate() {
            let Some(iid) = item.as_str() else { continue };
            match list(&relation["items"]).iter().find(|x| x["id"] == iid) {
                None => f.error(
                    HS,
                    "HIST-05",
                    HISTORY,
                    format!("basis item {iid} is not an item of relation {rel}"),
                    FILE,
                    &format!("{bp}/items/{k}"),
                ),
                Some(x) => {
                    if r["status"] == "active" && x["verification"]["state"] == "retracted" {
                        f.error(
                            HS,
                            "HIST-05",
                            HISTORY,
                            "active revision cannot use a retracted item",
                            FILE,
                            &format!("{bp}/items/{k}"),
                        );
                    }
                    let (a, c) = (&x["effective"], &r["effective"]);
                    if fixed_day(a).zip(fixed_day(c)).is_some_and(|(a, c)| a != c) {
                        f.error(
                            HS,
                            "HIST-05",
                            HISTORY,
                            format!("item {iid} takes effect at another time than the revision"),
                            FILE,
                            &format!("{p}/effective"),
                        );
                    }
                }
            }
        }
    }
    if basis_relations.len() > 1 {
        f.error(
            HS,
            "HIST-05",
            HISTORY,
            "basis refers to more than one relation",
            FILE,
            &format!("{p}/basis"),
        );
    }
}

/// HIST-10: replacedBy targets exist.
fn replaced_by(r: &Value, p: &str, by_id: &ById, f: &mut Findings) {
    for (j, t) in list(&r["replacedBy"]["revisions"]).iter().enumerate() {
        if let Some(t) = t.as_str() {
            if !by_id.contains_key(t) {
                f.error(
                    HS,
                    "HIST-10",
                    HISTORY,
                    format!("replacedBy {t} is not a revision of this manifest"),
                    FILE,
                    &format!("{p}/replacedBy/revisions/{j}"),
                );
            }
        }
    }
}

/// HIST-05: one active revision per relation and effective time.
fn one_revision_per_time(revisions: &[Value], f: &mut Findings) {
    let mut seen = HashMap::new();
    for (i, r) in revisions.iter().enumerate() {
        if r["status"] != "active" {
            continue;
        }
        for b in list(&r["basis"]) {
            if let Some(rel) = b["relation"].as_str() {
                let Some(day) = fixed_day(&r["effective"]) else {
                    continue;
                };
                let key = (rel, day.to_iso());
                if let Some(first) = seen.insert(key, i) {
                    f.error(
                        HS,
                        "HIST-05",
                        HISTORY,
                        format!(
                            "revisions {first} and {i} share relation {rel} and effective time"
                        ),
                        FILE,
                        &format!("/revisions/{i}"),
                    );
                }
            }
        }
    }
}

/// HIST-08 / REV-03: packages and version directories correspond one-to-one.
/// Nothing is looked up at a path made from a malformed revision ID, which
/// could lead out of the repository; the ID itself is a violation. `v2`: the
/// manifest is of loj-history/v1alpha2 or later (see [`glyph_notes`]).
fn packages(revisions: &[Value], by_id: &ById, v2: bool, repo: &Path, f: &mut Findings) {
    let mut expected_dirs = HashSet::new();
    for (i, r) in revisions.iter().enumerate() {
        let Some(id) = r["id"].as_str() else { continue };
        let p = format!("/revisions/{i}/text");
        let status = r["text"]["status"].as_str().unwrap_or("");
        if matches!(status, "complete" | "partial") {
            let package = package_path(r);
            if let Some(d) = Path::new(&package).parent() {
                expected_dirs.insert(d.to_string_lossy().replace('\\', "/"));
            }
            package_files(r, id, &package, &p, repo, f);
            glyph_notes(r, id, &p, repo, v2, f);
        } else if status == "absent"
            && valid_revision_id(id)
            && repo.join("versions").join(id).exists()
        {
            f.error(
                HS,
                "HIST-08",
                HISTORY,
                format!("revision {id} has no text but versions/{id} exists"),
                FILE,
                &p,
            );
        }
    }
    let entries = match std::fs::read_dir(repo.join("versions")) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            f.unprocessable(
                HS,
                crate::common::Diagnostic::error(
                    "HIST-01",
                    HISTORY,
                    format!("versions/ unreadable: {error}"),
                )
                .at_pointer("versions", ""),
            );
            return;
        }
    };
    for entry in entries {
        if crate::cancellation::checkpoint() {
            break;
        }
        let e = match entry {
            Ok(entry) => entry,
            Err(error) => {
                f.unprocessable(
                    HS,
                    crate::common::Diagnostic::error(
                        "HIST-01",
                        HISTORY,
                        format!("versions/ entry unreadable: {error}"),
                    )
                    .at_pointer("versions", ""),
                );
                continue;
            }
        };
        let name = e.file_name().to_string_lossy().into_owned();
        let rel = format!("versions/{name}");
        if !expected_dirs.contains(&rel)
            && by_id
                .get(name.as_str())
                .is_none_or(|r| r["text"]["status"] != "absent")
        {
            f.error(
                HS,
                "HIST-08",
                HISTORY,
                format!("{rel} has no revision with text"),
                FILE,
                "/revisions",
            );
        }
    }
}

/// Whether there is no file at `path`. A failure to look at it is no proof
/// that it is missing (VAL-04).
pub(super) fn missing(path: &Path) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    match std::fs::metadata(path) {
        Ok(m) => !m.is_file(),
        Err(e) => matches!(e.kind(), NotFound | NotADirectory),
    }
}

/// REV-03 / HIST-08 for one revision that has text: the package directory is
/// named by the revision id, and the package exists.
fn package_files(r: &Value, id: &str, package: &str, p: &str, repo: &Path, f: &mut Findings) {
    if r["text"]["package"]
        .as_str()
        .is_some_and(|declared| declared != package)
    {
        f.error(
            HS,
            "HIST-08",
            HISTORY,
            "text.package must be the revision's default package path",
            FILE,
            &format!("{p}/package"),
        );
    }
    let dir = Path::new(package)
        .parent()
        .and_then(|d| d.file_name())
        .and_then(|d| d.to_str());
    if dir != Some(id) {
        f.error(
            HS,
            "REV-03",
            HISTORY,
            format!("package directory of {id} is not named by its revision_id"),
            FILE,
            &format!("{p}/package"),
        );
    }
    if valid_revision_id(id) && !repo.join(package).is_file() {
        f.error(
            HS,
            "HIST-08",
            HISTORY,
            format!("package {package} of revision {id} does not exist"),
            FILE,
            p,
        );
    }
}

/// HIST-08: `text.glyphNotes` is the revision's own path, given when the file
/// exists. A file it names that is missing is a violation in
/// loj-history/v1alpha2 (`v2`). The text of v1alpha1 does not say whether it
/// is one, so there it is undetermined: neither failed nor passed.
fn glyph_notes(r: &Value, id: &str, p: &str, repo: &Path, v2: bool, f: &mut Findings) {
    let default_notes = format!("versions/{id}/glyphs.yaml");
    let own = valid_revision_id(id).then(|| repo.join(&default_notes));
    let missing = own.as_deref().is_some_and(missing);
    let pointer = format!("{p}/glyphNotes");
    match r["text"]["glyphNotes"].as_str() {
        Some(n) if n != default_notes => f.error(
            HS,
            "HIST-08",
            HISTORY,
            format!("glyphNotes {n} is not the revision's own {default_notes}"),
            FILE,
            &pointer,
        ),
        Some(n) if missing && v2 => f.error(
            HS,
            "HIST-08",
            HISTORY,
            format!("glyphNotes {n} does not exist"),
            FILE,
            &pointer,
        ),
        Some(n) if missing => f.note(
            HS,
            crate::common::Class::Undetermined,
            "HIST-08",
            HISTORY,
            format!("glyphNotes {n} does not exist, which loj-history/v1alpha1 does not judge"),
            FILE,
            &pointer,
        ),
        None if own.is_some_and(|path| path.is_file()) => f.error(
            HS,
            "HIST-08",
            HISTORY,
            format!("{default_notes} exists but text.glyphNotes is missing"),
            FILE,
            p,
        ),
        _ => {}
    }
}

/// HIST-12: termination refers to a relation of the matching type, and no
/// revision takes effect after it.
fn termination(
    h: &Value,
    relations: &ById,
    revisions: &[Value],
    intervals: bool,
    f: &mut Findings,
) {
    for (i, t) in list(&h["termination"]).iter().enumerate() {
        let p = format!("/termination/{i}");
        let end = if t["type"] == "expired" {
            Some(&t["effective"])
        } else {
            let want = match t["type"].as_str() {
                Some("repealed") => "repeals",
                Some("totallyRevised") => "totallyRevises",
                _ => continue,
            };
            let Some(rel) = t["relation"].as_str() else {
                continue;
            };
            let Some(r) = relations.get(rel) else {
                f.error(
                    HS,
                    "HIST-12",
                    HISTORY,
                    format!("termination relation {rel} is not in this manifest"),
                    FILE,
                    &p,
                );
                continue;
            };
            if r["type"] != want
                || r["status"] != "active"
                || list(&r["items"])
                    .iter()
                    .filter(|item| item["verification"]["state"] != "retracted")
                    .count()
                    == 0
            {
                f.error(
                    HS,
                    "HIST-12",
                    HISTORY,
                    format!(
                        "termination {} needs a {want} relation, {rel} is {}",
                        t["type"], r["type"]
                    ),
                    FILE,
                    &p,
                );
                continue;
            }
            if list(&r["items"])
                .iter()
                .filter(|item| item["verification"]["state"] != "retracted")
                .count()
                > 1
            {
                continue;
            }
            list(&r["items"])
                .iter()
                .filter(|item| item["verification"]["state"] != "retracted")
                .find(|x| x.get("effective").is_some())
                .map(|x| &x["effective"])
        };

        for (j, rv) in revisions
            .iter()
            .enumerate()
            .filter(|(_, r)| r["status"] == "active")
        {
            let order = end.and_then(|end| after(&rv["effective"], end, intervals));
            let (class, message) = match order {
                Some(true) => (
                    Class::Warning,
                    "revision takes effect after the termination",
                ),
                Some(false) => continue,
                None => (
                    Class::Undetermined,
                    if intervals {
                        "termination order is not determined by the dates or their intervals"
                    } else {
                        "termination order requires two fixed dates"
                    },
                ),
            };
            f.note(
                HS,
                class,
                "HIST-12",
                HISTORY,
                message,
                FILE,
                &format!("/revisions/{j}/effective"),
            );
        }
    }
}

pub(crate) fn valid_revision_id(id: &str) -> bool {
    id.len() == 8
        && id
            .bytes()
            .all(|b| b"0123456789abcdefghjkmnpqrstvwxyz".contains(&b))
}

/// HIST-08 fixes the package location independently of untrusted metadata.
pub(crate) fn package_path(r: &Value) -> String {
    format!("versions/{}/law.yaml", r["id"].as_str().unwrap_or(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_schema_errors_follow_the_requirement_owning_the_constraint() {
        let doc = json!({"revisions": [{"text": {
            "status": "partial", "glyphCheck": "unknown", "unexpected": true, "sources": [],
            "variances": [{"readings": [{}]}],
            "correctionsSurveyed": {"state": "unsurveyed"}
        }}, {"text": {"status": "unknown"}}]});
        let errors: Vec<_> = validator()
            .iter_errors(&doc)
            .map(|e| {
                let pointer = e.instance_path().to_string();
                let rule = classify(&e.schema_path().to_string(), &pointer).1;
                (pointer, e.schema_path().to_string(), rule)
            })
            .collect();
        for (location, keyword, expected) in [
            ("0/text", "additionalProperties", "HIST-01"),
            ("0/text", "required", "HIST-08"),
            ("0/text/glyphCheck", "enum", "HIST-08"),
            (
                "0/text/sources",
                "allOf/0/then/properties/sources/minItems",
                "HIST-08",
            ),
            ("0/text/variances/0/readings", "minItems", "HIST-08"),
            ("0/text/variances/0/readings/0", "required", "HIST-08"),
            ("0/text/correctionsSurveyed", "required", "HIST-08"),
            ("1/text/status", "enum", "HIST-08"),
        ] {
            let location = format!("/revisions/{location}");
            let keyword = format!("/{keyword}");
            let mut rules = errors
                .iter()
                .filter(|(p, k, _)| p == &location && k.ends_with(&keyword))
                .map(|(_, _, rule)| *rule);
            assert_eq!(rules.next(), Some(expected), "{errors:?}");
            assert!(rules.all(|rule| rule == expected), "{errors:?}");
        }
    }

    /// GLYPH-10 messages and versions for one verified revision whose
    /// `text.sources` cite Sources of the given kinds (all glyph-preserving
    /// unless the kind ends with `!`).
    fn glyph10(history: &str, kinds: &[&str]) -> Vec<(String, String)> {
        let sources: Vec<Value> = kinds
            .iter()
            .enumerate()
            .map(|(i, kind)| {
                let preserved = if kind.ends_with('!') {
                    "lost"
                } else {
                    "preserved"
                };
                json!({"id": format!("s{i}"), "kind": kind.trim_end_matches('!'),
                    "glyphPreservation": preserved})
            })
            .collect();
        let cited: Vec<Value> = (0..kinds.len())
            .map(|i| json!({"source": format!("s{i}"), "locator": "p"}))
            .collect();
        let h = json!({"schemaVersion": history, "sources": sources});
        let r = json!({"text": {"glyphCheck": "verified", "sources": cited}});
        let mut f = Findings::default();
        verified_sources(&h, &r, "/revisions/0", &mut f);
        let unverified = json!({"text": {"glyphCheck": "unverified", "sources": []}});
        verified_sources(&h, &unverified, "/revisions/1", &mut f);
        f.items
            .iter()
            .map(|(_, d)| {
                assert_eq!(d.rule, "GLYPH-10");
                (d.schema_version.clone(), d.message.clone())
            })
            .collect()
    }

    #[test]
    fn verified_revisions_cite_a_promulgation_source_from_glyphs_v1alpha3() {
        let v2 = "loj-history/v1alpha2";
        let promulgation = "verified glyphCheck requires evidence from a promulgation Source";
        let preserved = "verified glyphCheck requires evidence from a glyph-preserving Source";
        let v3 = |m: &str| ("loj-glyphs/v1alpha3".to_owned(), m.to_owned());
        assert!(glyph10(v2, &["promulgation"]).is_empty());
        assert!(glyph10(v2, &["other", "promulgation"]).is_empty());
        // An official correction is not a promulgation Source.
        assert_eq!(
            glyph10(v2, &["officialCorrection", "other"]),
            [v3(promulgation)]
        );
        assert_eq!(glyph10(v2, &["other"]), [v3(promulgation)]);
        assert_eq!(glyph10(v2, &[]), [v3(preserved), v3(promulgation)]);
        // Each condition counts on its own Source.
        assert!(glyph10(v2, &["promulgation!", "other"]).is_empty());
        assert_eq!(glyph10(v2, &["promulgation!"]), [v3(preserved)]);
        // loj-history/v1alpha1 is read with loj-glyphs v1alpha1 or v1alpha2,
        // which have the glyph-preserving condition only.
        let v1 = "loj-history/v1alpha1";
        assert!(glyph10(v1, &["other"]).is_empty());
        assert_eq!(
            glyph10(v1, &["other!"]),
            [("loj-glyphs/v1alpha1".to_owned(), preserved.to_owned())]
        );
    }

    fn found(f: &Findings) -> Vec<(&str, Class, String)> {
        f.items
            .iter()
            .map(|(_, d)| {
                let pointer = d.location.as_ref().unwrap()["pointer"].as_str().unwrap();
                (d.rule.as_str(), d.class, pointer.to_owned())
            })
            .collect()
    }

    fn day(value: &str) -> Value {
        json!({"state": "date", "precision": "day", "value": value})
    }

    #[test]
    fn unevaluable_calc_is_not_silently_accepted() {
        let mut f = Findings::default();
        f.applicable.insert(HS);
        let time = json!({"state":"derived","base":day("2024-01-01"),"value":"2024-01-02","calc":{"op":"afterElapsed","unit":"day","count":i64::MAX}});
        check_time(&time, "/effective", FILE, &mut f, HS);
        assert_eq!(f.result(HS), crate::common::ResultValue::Incomplete);
        assert!(f
            .items
            .iter()
            .any(|(_, d)| d.rule == "TIME-03" && d.class == Class::Undetermined));
    }

    #[test]
    fn unreadable_versions_listing_is_incomplete() {
        let root =
            std::env::temp_dir().join(format!("loj-versions-listing-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("versions"), "not a directory").unwrap();
        let mut f = Findings::default();
        f.applicable.insert(HS);
        packages(&[], &ById::new(), false, &root, &mut f);
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(f.result(HS), crate::common::ResultValue::Incomplete);
        assert!(f
            .items
            .iter()
            .any(|(_, d)| d.code.ends_with("/unprocessable")));
    }

    #[test]
    fn based_on_reports_missing_targets_cycles_and_order() {
        let revisions = json!([
            {"id": "a", "basedOn": "b", "effective": day("2020-01-01")},
            {"id": "b", "basedOn": "a", "effective": day("2021-01-01")},
            {"id": "c", "basedOn": "x"},
            {"id": "d", "basedOn": {"state": "unknown"}},
            {"id": "e"},
            {"id": "f", "basedOn": "e", "effective": {"state": "date", "precision": "month", "value": "2020-01"}},
            {"id": "g", "basedOn": "a", "effective": day("2020-01-01")},
        ]);
        let revisions = list(&revisions);
        let mut f = Findings::default();
        let by_id = revision_ids(revisions, &mut f);
        assert!(f.items.is_empty());
        for (i, r) in revisions.iter().enumerate() {
            based_on(r, &format!("/revisions/{i}"), &by_id, false, false, &mut f);
        }
        assert_eq!(
            found(&f),
            [
                // a -> b -> a, and b (2021) takes effect after a (2020).
                ("HIST-04", Class::Error, "/revisions/0/basedOn".to_owned()),
                (
                    "HIST-06",
                    Class::Warning,
                    "/revisions/0/effective".to_owned()
                ),
                // b -> a -> b; a is not after b.
                ("HIST-04", Class::Error, "/revisions/1/basedOn".to_owned()),
                ("HIST-04", Class::Error, "/revisions/2/basedOn".to_owned()),
                ("HIST-06", Class::Pending, "/revisions/3/basedOn".to_owned()),
                // A month is not a fixed day: the order is not decided.
                (
                    "HIST-06",
                    Class::Undetermined,
                    "/revisions/5/effective".to_owned()
                ),
                // g -> a -> b -> a: the cycle is reached, not started, by g.
                ("HIST-04", Class::Error, "/revisions/6/basedOn".to_owned()),
            ]
        );
    }

    #[test]
    fn duplicate_ids_are_reported_where_they_repeat() {
        let h = json!({
            "sources": [{"id": "s"}, {"id": "s"}, {}],
            "relations": [
                {"id": "r", "items": [{"id": "i"}, {"id": "i"}]},
                {"id": "r"},
            ],
            "revisions": [{"id": "v"}, {"id": "v"}, {}],
        });
        let mut f = Findings::default();
        assert_eq!(source_ids(&h, &mut f).len(), 1);
        assert_eq!(relation_ids(&h, &mut f).len(), 1);
        assert_eq!(revision_ids(list(&h["revisions"]), &mut f).len(), 1);
        assert_eq!(
            found(&f),
            [
                ("HIST-02", Class::Error, "/sources/1".to_owned()),
                ("HIST-03", Class::Error, "/relations/0/items/1".to_owned()),
                ("HIST-03", Class::Error, "/relations/1".to_owned()),
                ("REV-01", Class::Error, "/revisions/1/id".to_owned()),
            ]
        );
        // A value that is not an array has no elements; the schema reports it.
        assert!(list(&json!({"a": 1})).is_empty());
        assert!(list(&Value::Null).is_empty());
    }

    /// loj-history/v1alpha2 reports a repeated Source id as TYPE-02 of
    /// common/v1alpha3, whose category is evidence (VAL-07).
    #[test]
    fn a_repeated_source_id_is_type_02_in_v1alpha2() {
        let h = json!({
            "schemaVersion": super::super::HISTORY_V2,
            "sources": [{"id": "s"}, {"id": "t"}, {"id": "s"}],
        });
        let mut f = Findings::default();
        assert_eq!(source_ids(&h, &mut f).len(), 2);
        assert_eq!(
            found(&f),
            [("TYPE-02", Class::Error, "/sources/2".to_owned())]
        );
        assert_eq!(f.items[0].0, EV);
        assert_eq!(f.items[0].1.schema_version, "common/v1alpha3");
    }

    #[test]
    fn basis_must_name_items_of_one_relation_at_the_same_time() {
        let h = json!({"relations": [
            {"id": "r1", "promulgated": day("2020-01-01"), "items": [
                {"id": "i1", "effective": day("2020-04-01")},
                {"id": "i2", "effective": day("2021-04-01")},
            ]},
            {"id": "r2", "items": []},
        ]});
        let mut f = Findings::default();
        let relations = relation_ids(&h, &mut f);
        let ok = json!({"effective": day("2020-04-01"),
            "basis": [{"relation": "r1", "items": ["i1"]}]});
        basis(&ok, "/revisions/0", &relations, false, &mut f);
        assert!(f.items.is_empty());
        let bad = json!({"effective": day("2020-04-01"), "basis": [
            {"relation": "r1", "items": ["i2", "zz"]},
            {"relation": "nope", "items": ["i1"]},
            {"relation": "r2", "items": []},
        ]});
        basis(&bad, "/revisions/1", &relations, false, &mut f);
        assert_eq!(
            found(&f),
            [
                ("HIST-05", Class::Error, "/revisions/1/basis".to_owned()),
                ("HIST-05", Class::Error, "/revisions/1/effective".to_owned()),
                (
                    "HIST-05",
                    Class::Error,
                    "/revisions/1/basis/0/items/1".to_owned()
                ),
                ("HIST-05", Class::Error, "/revisions/1/basis/1".to_owned()),
                (
                    "HIST-06",
                    Class::Undetermined,
                    "/revisions/1/effective".to_owned()
                ),
                ("HIST-05", Class::Error, "/revisions/1/basis".to_owned()),
            ]
        );
    }

    /// HIST-06/HIST-12: only loj-history/v1alpha2 orders month and year dates
    /// as intervals; overlapping intervals stay undetermined.
    #[test]
    fn month_and_year_dates_are_ordered_only_from_history_v1alpha2() {
        let month = json!({"state": "date", "value": "2099-03", "precision": "month"});
        let day = |v: &str| json!({"state": "date", "value": v, "precision": "day"});
        assert_eq!(after(&day("2099-05-01"), &month, true), Some(true));
        assert_eq!(after(&month, &day("2099-05-01"), true), Some(false));
        assert_eq!(after(&month, &day("2099-03-15"), true), None);
        assert_eq!(after(&day("2099-05-01"), &month, false), None);
        assert_eq!(
            after(&day("2099-05-01"), &day("2099-05-01"), true),
            Some(false)
        );
        assert_eq!(
            after(&day("2099-05-02"), &day("2099-05-01"), false),
            Some(true)
        );
    }

    #[test]
    fn termination_needs_a_relation_of_its_type() {
        let h = json!({
            "relations": [
                {"id": "rep", "status": "active", "type": "repeals", "items": [{"effective": day("2022-01-01")}]},
                {"id": "amd", "type": "amends"},
            ],
            "termination": [
                {"type": "repealed", "relation": "rep"},
                {"type": "repealed", "relation": "amd"},
                {"type": "totallyRevised", "relation": "gone"},
                {"type": "expired", "effective": day("2023-01-01")},
            ],
        });
        let revisions = json!([
            {"status": "active", "effective": day("2021-12-31")},
            {"status": "active", "effective": day("2022-01-02")},
        ]);
        let mut f = Findings::default();
        let relations = relation_ids(&h, &mut f);
        termination(&h, &relations, list(&revisions), false, &mut f);
        assert_eq!(
            found(&f),
            [
                (
                    "HIST-12",
                    Class::Warning,
                    "/revisions/1/effective".to_owned()
                ),
                ("HIST-12", Class::Error, "/termination/1".to_owned()),
                ("HIST-12", Class::Error, "/termination/2".to_owned()),
            ]
        );
    }
}
