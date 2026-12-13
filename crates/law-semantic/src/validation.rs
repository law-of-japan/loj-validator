//! JSON Schema validation plus the relational checks the schema cannot express:
//! ID and scoped-number uniqueness, source hash and UTF-8 ranges, origin
//! containment, empty bodies, mixed supplements, deletion declarations, anchor
//! bindings and same-file reference resolution.
// JSON Schema integers also admit integral floats; decode those explicitly.
use crate::fields::{list, text};
use crate::references;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

fn issue(out: &mut Vec<Value>, code: &str, message: String, node: &Value, related: Value) {
    out.push(json!({"code":code,"severity":"error","message":message,
        "rule_id":format!("semantic/{code}"),"node_id":node.get("id"),
        "primary_span":node["origins"].get(0),"related_spans":related}));
}

/// JSON Schema integers include `1.0` and `1e0`. Decode without rounding or
/// saturating; offsets that cannot be represented must not reach byte slicing.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn byte_offset(value: &Value) -> Option<u64> {
    if let Some(n) = value.as_u64() {
        return Some(n);
    }
    let n = value.as_f64()?;
    // The exclusive bound is exactly 2^64; u64::MAX rounded to f64 is also 2^64.
    // These checks make the cast lossless, including for schema-valid 2^53-1.
    if n.is_finite() && (0.0..18_446_744_073_709_551_616.0).contains(&n) && n.fract() == 0.0 {
        Some(n as u64)
    } else {
        None
    }
}

fn span_contains(parent: &Value, child: &Value) -> bool {
    if parent["source"] != child["source"] {
        return false;
    }
    match (
        byte_offset(&parent["start_byte"]),
        byte_offset(&parent["end_byte"]),
        byte_offset(&child["start_byte"]),
        byte_offset(&child["end_byte"]),
    ) {
        (Some(ps), Some(pe), Some(cs), Some(ce)) => ps <= cs && pe >= ce,
        _ => false,
    }
}

/// `Err` is the message of a `SPAN_INVALID` finding.
fn span_check(span: &Value, source: &HashMap<String, String>) -> Result<(), String> {
    let Some(path) = span["source"].as_str() else {
        return Err(format!("unknown source: {}", span["source"]));
    };
    let text = source
        .get(path)
        .ok_or_else(|| format!("unknown source: {path}"))?;
    let offset = |key: &str| {
        byte_offset(&span[key])
            // Preserve the legacy diagnostic for offsets beyond usize on 32-bit.
            // usize::MAX is past any source text and is never used for slicing.
            .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
            .ok_or_else(|| format!("invalid byte offset {} in {path}", span[key]))
    };
    let (start, end) = (offset("start_byte")?, offset("end_byte")?);
    if start >= end
        || end > text.len()
        || !text.is_char_boundary(start)
        || !text.is_char_boundary(end)
    {
        return Err(format!("invalid UTF-8 interval [{start},{end}) in {path}"));
    }
    Ok(())
}

struct Checks {
    sources: HashMap<String, String>,
    ids: HashMap<String, Value>,
    duplicate_ids: std::collections::HashSet<String>,
    numbers: HashMap<String, Value>,
    issues: Vec<Value>,
}

impl Checks {
    /// `Err` names a field the built-in schema requires that is missing or
    /// mistyped: the relational checks cannot run.
    fn node(&mut self, n: &Value, parent: Option<&Value>, scope: &str) -> Result<(), String> {
        let kind = text(n, "/kind")?;
        let id = text(n, "/id")?;
        if let Some(prior) = self.ids.insert(id.into(), n["origins"].clone()) {
            self.duplicate_ids.insert(id.into());
            issue(
                &mut self.issues,
                "ID_DUPLICATE",
                format!("duplicate id: {id}"),
                n,
                prior,
            );
        }
        let scope = if kind == "Law" || kind == "Supplement" {
            id
        } else {
            scope
        };
        if !n["number"].is_null() {
            // Articles are unique across chapters within a main/supplement scope.
            let owner = match parent {
                Some(p) if kind != "Article" => text(p, "/id")?,
                _ => scope,
            };
            let key = format!("{owner}|{kind}|{}", n["number"]["parts"]);
            if let Some(prior) = self.numbers.insert(key.clone(), n["origins"].clone()) {
                issue(
                    &mut self.issues,
                    "NUMBER_DUPLICATE",
                    format!("duplicate scoped number: {key}"),
                    n,
                    prior,
                );
            }
        }
        let origins = list(n, "/origins")?;
        for span in origins {
            if let Err(msg) = span_check(span, &self.sources) {
                issue(&mut self.issues, "SPAN_INVALID", msg, n, json!([]));
            }
            if let Some(p) = parent {
                let contains = list(p, "/origins")?
                    .iter()
                    .any(|ps| span_contains(ps, span));
                if !contains {
                    issue(
                        &mut self.issues,
                        "SPAN_OUTSIDE_PARENT",
                        "child origin is outside parent origins".into(),
                        n,
                        p["origins"].clone(),
                    );
                }
            }
        }
        for reference in list(n, "/references")? {
            for span in list(reference, "/origins")? {
                if let Err(msg) = span_check(span, &self.sources) {
                    issue(&mut self.issues, "SPAN_INVALID", msg, n, json!([]));
                }
                let contains = origins.iter().any(|ps| span_contains(ps, span));
                if !contains {
                    issue(
                        &mut self.issues,
                        "REF_SPAN_OUTSIDE_NODE",
                        "reference source range is outside its owner".into(),
                        n,
                        json!([span]),
                    );
                }
            }
        }
        let content = list(n, "/content")?;
        for block in content {
            for span in list(block, "/origins")? {
                if let Err(msg) = span_check(span, &self.sources) {
                    issue(&mut self.issues, "SPAN_INVALID", msg, n, json!([]));
                }
                let contains = origins.iter().any(|ps| span_contains(ps, span));
                if !contains {
                    issue(
                        &mut self.issues,
                        "CONTENT_OUTSIDE_NODE",
                        "content origin is outside node origins".into(),
                        n,
                        json!([span]),
                    );
                }
            }
            if block["kind"] == "unsupported" {
                issue(
                    &mut self.issues,
                    "INCOMPLETE",
                    "unmapped content is preserved but not validated".into(),
                    n,
                    json!([]),
                );
            }
        }
        if kind == "Paragraph" || kind == "Item" {
            let mut empty = true;
            for block in content {
                empty &= text(block, "/text")?.trim().is_empty();
            }
            if empty {
                issue(
                    &mut self.issues,
                    "BODY_EMPTY",
                    "node has no non-whitespace content".into(),
                    n,
                    json!([]),
                );
            }
        }
        let children = list(n, "/children")?;
        if kind == "Supplement"
            && children.iter().any(|c| c["kind"] == "Article")
            && children.iter().any(|c| c["kind"] == "Paragraph")
        {
            issue(
                &mut self.issues,
                "SUPPLEMENT_MIXED",
                "supplement mixes articles and direct paragraphs".into(),
                n,
                json!([]),
            );
        }
        if kind == "Article"
            && n["status"] == "deleted"
            && (content.len() != 1
                || content[0]["kind"] != "paragraph"
                || content[0]["text"] != "削除")
        {
            issue(
                &mut self.issues,
                "DELETION_INVALID",
                "deleted article requires exactly the deletion declaration".into(),
                n,
                json!([]),
            );
        }
        for child in children {
            self.node(child, Some(n), scope)?;
        }
        Ok(())
    }
}

/// Validate a semantic AST against `schema`, then run the relational checks.
///
/// Returns every error diagnostic (empty when valid). Schema violations are
/// reported as `SCHEMA_INVALID` and stop before the relational checks, exactly
/// as in the prototype. `Err` means the validator could not run: `schema` does
/// not compile, or `schema` accepted a document that does not satisfy the
/// built-in contract ([`crate::SEMANTIC_SCHEMA`]) the relational checks rely on.
///
/// # Errors
///
/// The validator could not run, as described above. Problems of the
/// document itself are in the returned diagnostics, never an `Err`.
pub fn validate(schema: &Value, data: &Value) -> Result<Vec<Value>, String> {
    let validator = jsonschema::options()
        .build(schema)
        .map_err(|e| e.to_string())?;
    let issues: Vec<Value> = validator.iter_errors(data).map(|e| {
        let path = e.instance_path().as_str().to_string();
        let mut ancestor = path.clone();
        let node = loop {
            let candidate = data.pointer(&ancestor).unwrap_or(&Value::Null);
            if candidate.get("id").is_some() { break candidate; }
            match ancestor.rfind('/') { Some(i)=>ancestor.truncate(i), None=>break &Value::Null }
        };
        json!({
        "code":"SCHEMA_INVALID", "severity":"error", "message":e.to_string(),
        "rule_id":format!("semantic/schema{}",e.schema_path().as_str()), "node_id":node.get("id"),
        "primary_span":node["origins"].get(0),"related_spans":[],"instance_path":path
    })}).collect();
    if !issues.is_empty() {
        return Ok(issues);
    }
    if !crate::conforms(data)? {
        return Err("document passed the supplied schema but not the built-in semantic contract required by relational checks".into());
    }
    relations(data, issues)
}

/// The relational checks of [`validate`], appended to `issues`. `Err` names a
/// field the built-in schema requires that is missing or mistyped.
fn relations(data: &Value, mut issues: Vec<Value>) -> Result<Vec<Value>, String> {
    let mut sources = HashMap::new();
    for src in list(data, "/sources")? {
        let path = text(src, "/path")?;
        let body = text(src, "/text")?;
        if sources.insert(path.into(), body.into()).is_some() {
            issue(
                &mut issues,
                "SOURCE_DUPLICATE",
                format!("duplicate source: {path}"),
                &Value::Null,
                json!([]),
            );
        }
        let hash = format!("{:x}", Sha256::digest(body.as_bytes()));
        if hash != text(src, "/sha256")? {
            issue(
                &mut issues,
                "SOURCE_HASH",
                format!("hash mismatch: {path}"),
                &Value::Null,
                json!([]),
            );
        }
    }
    let mut checks = Checks {
        sources,
        ids: HashMap::new(),
        duplicate_ids: std::collections::HashSet::new(),
        numbers: HashMap::new(),
        issues,
    };
    for law in list(data, "/laws")? {
        checks.node(law, None, "")?;
    }
    for anchor in list(data, "/anchors")? {
        for span in list(anchor, "/origins")? {
            if let Err(msg) = span_check(span, &checks.sources) {
                issue(
                    &mut checks.issues,
                    "SPAN_INVALID",
                    msg,
                    &Value::Null,
                    json!([span]),
                );
            }
            if let Some(id) = anchor["node_id"].as_str() {
                let contains = checks
                    .ids
                    .get(id)
                    .and_then(Value::as_array)
                    .is_some_and(|origins| origins.iter().any(|ps| span_contains(ps, span)));
                if !contains && !checks.duplicate_ids.contains(id) {
                    issue(
                        &mut checks.issues,
                        "ANCHOR_BINDING_INVALID",
                        format!("anchor not within bound node {id}"),
                        &Value::Null,
                        json!([span]),
                    );
                }
            }
        }
    }
    for d in list(data, "/diagnostics")? {
        if d["severity"] == "error" && d["rule_id"] != "semantic/local-reference" {
            checks.issues.push(d.clone());
        }
    }
    checks.issues.extend(
        references::resolve(&mut data.clone())?
            .into_iter()
            .filter(|d| d["severity"] == "error"),
    );
    Ok(checks.issues)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every JSON pointer of `v`, the root included.
    fn pointers(v: &Value, at: String, out: &mut Vec<String>) {
        match v {
            Value::Object(map) => {
                for (key, child) in map {
                    let key = key.replace('~', "~0").replace('/', "~1");
                    pointers(child, format!("{at}/{key}"), out);
                }
            }
            Value::Array(items) => {
                for (i, child) in items.iter().enumerate() {
                    pointers(child, format!("{at}/{i}"), out);
                }
            }
            _ => {}
        }
        out.push(at);
    }

    /// The relational checks and reference resolution read every field without
    /// relying on the schema check: replacing any value with one of another
    /// type, or removing it, gives findings or `Err`, never a panic.
    #[test]
    fn mistyped_ast_fields_never_panic() {
        let source = "# 試験法\n\n## 第一条（目的）\n\n本文。[第二条](#第二条)\n\n## 第二条\n\n1. 一項\n2. 二項\n\n## 附則\n\n施行する。\n";
        let ast = crate::map_markdown(source, "t.md", "t", &crate::law_of_japan_profile()).unwrap();
        let base = relations(&ast, vec![]).unwrap();
        assert!(base.is_empty(), "{base:#?}");
        let mut all = Vec::new();
        pointers(&ast, String::new(), &mut all);
        assert!(all.len() > 50, "{}", all.len());
        for pointer in &all {
            for replacement in [json!(0), json!("x"), json!([]), json!({}), Value::Null] {
                let mut changed = ast.clone();
                *changed.pointer_mut(pointer).unwrap() = replacement;
                let _ = relations(&changed, vec![]);
                let _ = references::coverage(&changed);
                let _ = references::resolve(&mut changed);
            }
            if let Some((parent, key)) = pointer.rsplit_once('/') {
                let mut changed = ast.clone();
                match changed.pointer_mut(parent).unwrap() {
                    Value::Object(map) => {
                        map.remove(&key.replace("~1", "/").replace("~0", "~"));
                    }
                    Value::Array(items) => {
                        items.remove(key.parse::<usize>().unwrap());
                    }
                    _ => unreachable!(),
                }
                let _ = relations(&changed, vec![]);
                let _ = references::coverage(&changed);
                let _ = references::resolve(&mut changed);
            }
        }
        // A required field of another type stops the checks with `Err`.
        let mut changed = ast.clone();
        changed["laws"][0]["children"] = json!(0);
        assert_eq!(
            relations(&changed, vec![]),
            Err("semantic AST: /children is not an array".into())
        );
        let mut changed = ast.clone();
        changed["laws"][0]["references"] = json!("x");
        assert!(references::resolve(&mut changed).is_err());
        assert!(references::coverage(&changed).is_err());
        // A span with a source of another type is a SPAN_INVALID finding.
        let mut changed = ast;
        changed["laws"][0]["origins"][0]["source"] = json!(7);
        let issues = relations(&changed, vec![]).unwrap();
        assert!(
            issues
                .iter()
                .any(|i| i["code"] == "SPAN_INVALID" && i["message"] == "unknown source: 7"),
            "{issues:?}"
        );
    }
}
