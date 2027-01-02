//! REF-02..07. Resolution uses the complete package tree in document order.
use super::{marks::Mark, Version};
use crate::common::{Check, Class, Diagnostic, Report, ResultValue};
use serde_json::{json, Value};
use std::collections::HashMap;

#[test]
fn appendix_paths_require_complete_steps() {
    for tail in [
        "",
        "/table/1",
        "/table/1/row/k3v9",
        "/table/1/row/k3v9/cell/2",
    ] {
        assert!(node_ref(&format!("appendix/a{tail}"), Version::V1alpha3));
    }
    for tail in [
        "/table",
        "/row/k3v9",
        "/table/1/row",
        "/table/1/row/k3v9/cell/2/extra",
    ] {
        assert!(!node_ref(&format!("appendix/a{tail}"), Version::V1alpha3));
    }
}

/// grammar/v1alpha5/references.ebnf: a classification without a number
/// (HEAD-06) and the range of items deleted together (DISP-02).
#[test]
fn unnumbered_divisions_and_item_ranges_are_targets_from_v1alpha5() {
    for target in [
        "main/part/unnumbered",
        "main/part/1/chapter/6/section/unnumbered",
        "main/article/1/paragraph/1/item/19:20",
        "main/article/1/paragraph/1/item/2-2:2-4",
    ] {
        assert!(node_ref(target, Version::V1alpha5), "{target}");
        for version in [Version::V1alpha3, Version::V1alpha4] {
            assert!(!node_ref(target, version), "{target}");
        }
    }
    for target in [
        "main/article/unnumbered",
        "main/part/Unnumbered",
        "main/part/1:2",
        "main/article/1/paragraph/1:2",
        "main/article/1/paragraph/1/item/19:",
        "main/article/1/paragraph/1/item/19:20:21",
        "main/article/1/paragraph/1/item/1/subitem/1/1:2",
    ] {
        assert!(!node_ref(target, Version::V1alpha5), "{target}");
    }
}

fn position(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit())
}

fn number(s: &str) -> bool {
    s.split('-').all(|part| part.len() <= 4 && position(part))
}

fn key(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn row_key(arg: &str) -> bool {
    arg.len() == 4
        && arg
            .bytes()
            .all(|b| b"0123456789abcdefghjkmnpqrstvwxyz".contains(&b))
}

// grammar/v1alpha3/references.ebnf, and grammar/v1alpha5/references.ebnf from
// loj/v1alpha5 on. Structure is deliberately left to REF-04.
fn node_ref(s: &str, version: Version) -> bool {
    let v5 = version >= Version::V1alpha5;
    let numbers = |arg: &str| {
        arg.split_once(':')
            .map_or_else(|| number(arg), |(a, b)| number(a) && number(b))
    };
    let mut parts = s.split('/');
    match parts.next() {
        Some("toc" | "preamble" | "enact-statement") => return parts.next().is_none(),
        Some("appendix") => {
            if !parts.next().is_some_and(key) {
                return false;
            }
            for (step, valid) in [
                ("table", number as fn(&str) -> bool),
                ("row", row_key),
                ("cell", position),
            ] {
                let Some(actual) = parts.next() else {
                    return true;
                };
                if actual != step || !parts.next().is_some_and(valid) {
                    return false;
                }
            }
            return parts.next().is_none();
        }
        Some("supplement") if parts.next().is_some_and(key) => (),
        Some("main") => (),
        _ => return false,
    }
    while let Some(step) = parts.next() {
        if step == "content" {
            continue;
        }
        let Some(arg) = parts.next() else {
            return false;
        };
        let valid = match step {
            "part" | "chapter" | "section" | "subsection" | "division" => {
                number(arg) || (v5 && arg == "unnumbered")
            }
            "item" if v5 => numbers(arg),
            "paragraph" | "item" | "list" | "table" | "amendment" => number(arg),
            "article" => numbers(arg),
            "subitem" => {
                (arg == "10" || (arg.len() == 1 && position(arg)))
                    && parts.next().is_some_and(number)
            }
            "cell" => position(arg),
            "row" => row_key(arg),
            _ => false,
        };
        if !valid {
            return false;
        }
    }
    true
}

struct Node<'a> {
    parent: &'a str,
    kind: &'a str,
    order: usize,
    deleted: bool,
    amendment: bool,
}

type Index<'a> = HashMap<&'a str, Node<'a>>;

fn index<'a>(node: &'a Value, parent: &'a str, inside: bool, nodes: &mut Index<'a>) {
    if crate::cancellation::checkpoint() {
        return;
    }
    let (Some(id), Some(kind)) = (node["id"].as_str(), node["kind"].as_str()) else {
        return;
    };
    let amendment = inside || matches!(kind, "Amendment" | "AmendmentContent");
    nodes.insert(
        id,
        Node {
            parent,
            kind,
            order: nodes.len(),
            deleted: node["status"] == "deleted",
            amendment,
        },
    );
    if let Some(content) = node["content"].as_array() {
        for child in content {
            index(child, id, amendment, nodes);
        }
    }
}

fn resolve(
    version: Version,
    mark: &Mark,
    law: Option<&str>,
    nodes: &Index,
    report: &mut Report,
) -> ResultValue {
    let mut result = ResultValue::Pass;
    let mut issue = |rule, message: &str, class| {
        result = result.worst(if class == Class::Error {
            ResultValue::Fail
        } else {
            ResultValue::Incomplete
        });
        report.diagnostics.push(
            Diagnostic::error(rule, version.schema_version(), message)
                .with_class(class)
                .at(&mark.path, Some((mark.span.start, mark.span.end))),
        );
    };
    let mut ends = mark.target.split("..");
    let start = ends.next().unwrap_or_default();
    let end = ends.next();
    if !mark.form_ok
        || !node_ref(start, version)
        || end.is_some_and(|s| !node_ref(s, version))
        || ends.next().is_some()
    {
        issue("REF-02", "Invalid reference mark syntax", Class::Error);
    } else if let Some(law) = law {
        if nodes.get(mark.node.as_str()).is_some_and(|n| n.amendment) {
            issue("REF-03", "Reference inside an amendment", Class::Error);
        }
        let mut lookup = |target: &str| match nodes.get(format!("{law}/{target}").as_str()) {
            None => {
                issue("REF-04", "Reference target does not exist", Class::Error);
                None
            }
            Some(n) if n.amendment || matches!(n.kind, "Law" | "Cell") => {
                issue("REF-05", "Disallowed reference target", Class::Error);
                None
            }
            found => found,
        };
        if let (Some(a), Some(b)) = (lookup(start), end.and_then(lookup)) {
            if a.parent != b.parent || a.kind != b.kind || a.order >= b.order {
                issue(
                    "REF-06",
                    "Range requires distinct siblings of the same kind in order",
                    Class::Error,
                );
            }
        }
    } else {
        issue(
            "REF-07",
            "Resolution requires a passing L1 check",
            Class::Undetermined,
        );
    }
    result
}

pub(super) fn check(version: Version, marks: &[Mark], ast: Option<&Value>, report: &mut Report) {
    let mut nodes = Index::new();
    if let Some(tree) = ast.filter(|_| !marks.is_empty()) {
        index(&tree["root"], "", false, &mut nodes);
    }
    let law = ast.and_then(|tree| tree["law"]["id"].as_str());
    let mut overall = ResultValue::NotApplicable;
    for mark in marks.iter().filter(|m| !m.clause) {
        if crate::cancellation::checkpoint() {
            return;
        }
        let result = resolve(version, mark, law, &nodes, report);
        overall = overall.worst(result);
        let status = match result {
            ResultValue::Pass => "resolved",
            ResultValue::Fail => "error",
            _ => "undetermined",
        };
        let mut entry = json!({"target":mark.target, "result":status});
        // pkg-025: no display text exists. The report schema requires
        // length >= 1 when from is present. Keep the raw diagnostic span.
        if law.is_some() && mark.length > 0 {
            entry["from"] = json!({"node":mark.node, "offset":mark.offset, "length":mark.length});
        }
        report.node_references.push(entry);
    }
    report.set(Check::L2, overall);
}

fn clause_syntax(target: &str, version: Version) -> bool {
    let (record, node) = target
        .split_once('#')
        .map_or((target, None), |(r, n)| (r, Some(n)));
    let (id, revision) = record
        .split_once('/')
        .map_or((record, None), |(r, v)| (r, Some(v)));
    id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && revision.is_none_or(crate::repository::history::valid_revision_id)
        && node.is_none_or(|n| {
            n.split_once("..").map_or_else(
                || node_ref(n, version),
                |(a, b)| node_ref(a, version) && node_ref(b, version),
            )
        })
}

pub(super) fn validate_clauses(
    version: Version,
    marks: &[Mark],
    ast: Option<&Value>,
    ds: &mut Vec<(Check, Diagnostic)>,
) {
    let mut nodes = Index::new();
    if let Some(tree) = ast.filter(|_| marks.iter().any(|m| m.clause)) {
        index(&tree["root"], "", false, &mut nodes);
    }
    for m in marks.iter().filter(|m| m.clause) {
        let (rule, msg) = if !m.form_ok || !clause_syntax(&m.target, version) {
            ("REF-09", "Invalid clause reference syntax")
        } else if nodes.get(m.node.as_str()).is_some_and(|n| n.amendment) {
            ("REF-10", "Clause reference inside an amendment")
        } else {
            continue;
        };
        ds.push((
            Check::L1,
            Diagnostic::error(rule, version.schema_version(), msg)
                .at(&m.path, Some((m.span.start, m.span.end))),
        ));
    }
}

pub(crate) fn clause_node(ast: &Value, target: &str, gaps: &[Value]) -> (&'static str, bool) {
    let mut nodes = Index::new();
    index(&ast["root"], "", false, &mut nodes);
    let Some(law) = ast["law"]["id"].as_str() else {
        return ("invalidAst", false);
    };
    let ids: Vec<_> = target.split("..").map(|s| format!("{law}/{s}")).collect();
    let found: Vec<_> = ids.iter().filter_map(|id| nodes.get(id.as_str())).collect();
    // CLREF-03: a target (either end of a range) within a gap, that is a
    // node listed in the `nodes` of a gap's Scope or one of its descendants
    // (as in SRCM-01), has no text. An ancestor of a gap keeps its own text,
    // and a range is examined only at its ends, its parent, kinds and order,
    // so a gap that is an ancestor of the target, or lies strictly between
    // the ends of a range, does not overlap it. A Scope without `nodes`
    // leaves the overlap undecidable, which is `noText` as well.
    for gap in gaps {
        let Some(scope) = gap["nodes"].as_array() else {
            return ("noText", false);
        };
        for id in scope.iter().filter_map(Value::as_str) {
            if ids
                .iter()
                .any(|end| end == id || end.starts_with(&format!("{id}/")))
            {
                return ("noText", false);
            }
        }
    }
    if found.len() != ids.len() {
        return ("missing", false);
    }
    if found
        .iter()
        .any(|n| n.amendment || matches!(n.kind, "Law" | "Cell"))
        || matches!(found.as_slice(),[a,b] if a.parent!=b.parent||a.kind!=b.kind||a.order>=b.order)
    {
        return ("invalidTarget", false);
    }
    (
        "resolved",
        nodes.values().any(|n| {
            n.deleted && n.order >= found[0].order && n.order <= found[found.len() - 1].order
        }),
    )
}
#[test]
fn clause_grammar() {
    assert!(clause_syntax(
        "Law-42/6w3k9q2p#main/article/1..main/article/2",
        Version::V1alpha4
    ));
    for bad in [
        "-law",
        "a/0000000i",
        "law#",
        "law#main..main..main",
        "space:law",
        "law/",
    ] {
        assert!(!clause_syntax(bad, Version::V1alpha4));
    }
}

#[test]
fn clause_ranges_and_gaps() {
    let tree = json!({"law":{"id":"L"},"root":{"id":"L","kind":"Law","content":[
        {"id":"L/a","kind":"Article"},{"id":"L/b","kind":"Article"},{"id":"L/c","kind":"Article"},{"id":"L/d","kind":"Paragraph"}]}});
    for target in ["c..a", "a..a", "a..d"] {
        assert_eq!(clause_node(&tree, target, &[]).0, "invalidTarget");
    }
    for gap in [
        json!({"text":"unknown"}),
        json!({"nodes":["L/a"]}),
        json!({"nodes":["L/c"]}),
    ] {
        assert_eq!(clause_node(&tree, "a..c", &[gap]).0, "noText");
    }
    // CLREF-03: only the ends of a range are examined; a gap strictly
    // between them does not overlap the mark.
    assert_eq!(
        clause_node(&tree, "a..c", &[json!({"nodes":["L/b"]})]).0,
        "resolved"
    );
}

/// CLREF-03: a gap overlaps a target that is the listed node or one of its
/// descendants, never one that is only its ancestor.
#[test]
fn clause_gaps_cover_descendants_not_ancestors() {
    let tree = json!({"law":{"id":"L"},"root":{"id":"L","kind":"Law","content":[
        {"id":"L/a","kind":"Article","content":[
            {"id":"L/a/p1","kind":"Paragraph"},
            {"id":"L/a/p2","kind":"Paragraph","content":[{"id":"L/a/p2/i1","kind":"Item"}]}]},
        {"id":"L/ab","kind":"Article"}]}});
    let gap = |id: &str| [json!({"nodes":[id]})];
    // The node itself and its descendants have no text.
    assert_eq!(clause_node(&tree, "a/p2", &gap("L/a/p2")).0, "noText");
    assert_eq!(clause_node(&tree, "a/p2/i1", &gap("L/a/p2")).0, "noText");
    assert_eq!(clause_node(&tree, "a/p2", &gap("L/a")).0, "noText");
    // An ancestor, a sibling and a node whose ID only shares a prefix do not.
    assert_eq!(clause_node(&tree, "a", &gap("L/a/p2")).0, "resolved");
    assert_eq!(clause_node(&tree, "a/p1", &gap("L/a/p2")).0, "resolved");
    assert_eq!(clause_node(&tree, "ab", &gap("L/a")).0, "resolved");
    // Either end of a range within a gap has no text.
    assert_eq!(
        clause_node(&tree, "a/p1..a/p2", &gap("L/a/p2/i1")).0,
        "resolved"
    );
    assert_eq!(clause_node(&tree, "a/p1..a/p2", &gap("L/a/p2")).0, "noText");
    assert_eq!(clause_node(&tree, "a/p1..a/p2", &gap("L/a/p1")).0, "noText");
}
