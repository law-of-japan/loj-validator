//! `loj/v1alpha2` to `loj/v1alpha5` version packages: L0, L1 and L2
//! (spec/v1alpha2 to spec/v1alpha5).
//!
//! In addition to L2 marks (AST-01, REF-02), `loj/v1alpha3` also accepts a
//! ranked item display (`第一`). Everything else is shared, and every
//! diagnostic and the AST carry the version the manifest declares.
//!
//! Built on the v1alpha1 pipeline (manifest, CommonMark regions, markers,
//! rank stack, IDs, byte positions) with unnumbered paragraphs (PARA-01),
//! tables (TABLE-01..03), the preamble and enact statement (PRE-01..02),
//! the 條/ノ heading forms and the spaced supplement heading.
mod directives;
mod kind;
pub(crate) mod l2;
mod manifest;
pub(crate) mod marks;
pub(crate) mod ruby;
mod syntax;
pub(crate) use syntax::{align_gap, align_scope, ScopeRules};

use crate::common::{validator, Check, Diagnostic, Report, ResultValue};
use serde_json::{json, Map, Value};
use std::path::Path;

pub const SCHEMA_VERSION: &str = "loj/v1alpha2";
pub const MANIFEST_SCHEMA: &str =
    include_str!("../../../../vendor/loj-spec/schemas/v1alpha2/manifest.schema.json");
pub const AST_SCHEMA: &str =
    include_str!("../../../../vendor/loj-spec/schemas/v1alpha2/ast.schema.json");
pub const SCHEMA_VERSION_V5: &str = "loj/v1alpha5";
pub const SCHEMA_VERSION_V4: &str = "loj/v1alpha4";
pub const SCHEMA_VERSION_V3: &str = "loj/v1alpha3";
pub const MANIFEST_SCHEMA_V3: &str =
    include_str!("../../../../vendor/loj-spec/schemas/v1alpha3/manifest.schema.json");
pub const AST_SCHEMA_V3: &str =
    include_str!("../../../../vendor/loj-spec/schemas/v1alpha3/ast.schema.json");

/// A supported version-package `schemaVersion`, in the order of the
/// versions: a rule that a version adds applies from it on (`>=`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Version {
    V1alpha2,
    V1alpha3,
    V1alpha4,
    V1alpha5,
}

impl Version {
    /// The version a `schemaVersion` value names, if it is supported.
    #[must_use]
    pub(crate) fn parse(schema_version: &str) -> Option<Version> {
        match schema_version {
            SCHEMA_VERSION => Some(Version::V1alpha2),
            SCHEMA_VERSION_V5 => Some(Version::V1alpha5),
            SCHEMA_VERSION_V4 => Some(Version::V1alpha4),
            SCHEMA_VERSION_V3 => Some(Version::V1alpha3),
            _ => None,
        }
    }
    #[must_use]
    pub fn schema_version(self) -> &'static str {
        match self {
            Version::V1alpha2 => SCHEMA_VERSION,
            Version::V1alpha5 => SCHEMA_VERSION_V5,
            Version::V1alpha4 => SCHEMA_VERSION_V4,
            Version::V1alpha3 => SCHEMA_VERSION_V3,
        }
    }
    /// DISP-01 of loj/v1alpha3: an item may display its rank (`第一`).
    fn ranked_items(self) -> bool {
        self != Version::V1alpha2
    }
    fn manifest_validator(self) -> &'static jsonschema::Validator {
        static V2: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
        static V5: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
        static V4: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
        static V3: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
        match self {
            Version::V1alpha2 => V2.get_or_init(|| validator(MANIFEST_SCHEMA, &[])),
            Version::V1alpha5 => V5.get_or_init(|| {
                validator(
                    include_str!(
                        "../../../../vendor/loj-spec/schemas/v1alpha5/manifest.schema.json"
                    ),
                    &[],
                )
            }),
            Version::V1alpha4 => V4.get_or_init(|| {
                validator(
                    include_str!(
                        "../../../../vendor/loj-spec/schemas/v1alpha4/manifest.schema.json"
                    ),
                    &[],
                )
            }),
            Version::V1alpha3 => V3.get_or_init(|| validator(MANIFEST_SCHEMA_V3, &[])),
        }
    }
    fn ast_validator(self) -> &'static jsonschema::Validator {
        static V2: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
        static V5: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
        static V4: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
        static V3: std::sync::OnceLock<jsonschema::Validator> = std::sync::OnceLock::new();
        match self {
            Version::V1alpha2 => V2.get_or_init(|| validator(AST_SCHEMA, &[])),
            Version::V1alpha5 => V5.get_or_init(|| {
                validator(
                    include_str!("../../../../vendor/loj-spec/schemas/v1alpha5/ast.schema.json"),
                    &[],
                )
            }),
            Version::V1alpha4 => V4.get_or_init(|| {
                validator(
                    include_str!("../../../../vendor/loj-spec/schemas/v1alpha4/ast.schema.json"),
                    &[],
                )
            }),
            Version::V1alpha3 => V3.get_or_init(|| validator(AST_SCHEMA_V3, &[])),
        }
    }
}
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: usize = 128 * 1024 * 1024;

/// One input file as it was read (SRC-01).
pub(super) struct Source {
    path: String,
    /// The text, or the raw bytes when they are not UTF-8.
    content: Result<String, Vec<u8>>,
}

impl Source {
    fn to_json(&self) -> Value {
        match &self.content {
            Ok(text) => json!({"path":self.path,"text":text}),
            Err(bytes) => json!({"path":self.path,"bytes":bytes}),
        }
    }
}

/// Diagnostics are tagged with the level of the stage that found them
/// (spec/v1alpha2/10-validation.md: manifest reading is L0, structure is L1).
pub(super) struct Context {
    diagnostics: Vec<(Check, Diagnostic)>,
    sources: Vec<Source>,
    /// Output records of [`PackageCheck::positions`].
    positions: Vec<Value>,
    source_map: Map<String, Value>,
    links: Vec<marks::Link>,
    marks: Vec<marks::Mark>,
    /// Rubies of the file being read; none before loj/v1alpha4.
    rubies: ruby::Rubies,
    level: Check,
    /// The declared version; loj/v1alpha2 until the manifest has been read.
    version: Version,
    /// L0 could not be completed (IO, limits, unsupported version).
    incomplete: bool,
    /// Some listed document could not be read; L1 cannot be completed.
    missing: bool,
}

impl Default for Context {
    fn default() -> Self {
        Context {
            diagnostics: Vec::new(),
            sources: Vec::new(),
            positions: Vec::new(),
            source_map: Map::new(),
            links: Vec::new(),
            marks: Vec::new(),
            rubies: ruby::Rubies::default(),
            level: Check::L0,
            version: Version::V1alpha2,
            incomplete: false,
            missing: false,
        }
    }
}

impl Context {
    fn diag(&mut self, rule: &str, message: &str, path: &str, start: usize, end: usize) {
        self.diagnostics.push((
            self.level,
            Diagnostic::error(rule, self.version.schema_version(), message)
                .at(path, Some((start, end))),
        ));
    }
    /// A diagnostic with an implementation code of its own instead of the
    /// one derived from the rule.
    fn diag_with_code(
        &mut self,
        rule: &str,
        code: &str,
        message: &str,
        path: &str,
        span: std::ops::Range<usize>,
    ) {
        self.diagnostics.push((
            self.level,
            Diagnostic::error(rule, self.version.schema_version(), message)
                .with_code(code)
                .at(path, Some((span.start, span.end))),
        ));
    }
    fn position(&mut self, id: &str, path: &str, start: usize, end: usize) {
        // Every entry of the source map is an array: nothing else is inserted.
        if let Some(spans) = self
            .source_map
            .entry(id.to_owned())
            .or_insert_with(|| json!([]))
            .as_array_mut()
        {
            spans.push(json!({"path":path,"start":start,"end":end}));
        } else {
            debug_assert!(false, "a source map entry that is not an array: {id}");
        }
        self.positions
            .push(json!({"nodeId":id,"path":path,"start":start,"end":end}));
    }
}

/// Result of checking one version package.
#[derive(Debug, Clone)]
pub struct PackageCheck {
    /// Report in the shape of `report.schema.json`.
    pub report: Report,
    pub(crate) clauses: Vec<Value>,
    /// Complete semantic AST; only when L1 passed (AST-02).
    pub ast: Option<Value>,
    /// Node positions `{nodeId, path, start, end}` and text fragments.
    pub positions: Vec<Value>,
    /// Positions per node ID (SRC-01).
    pub source_map: Map<String, Value>,
    /// Original inputs `{path, text}` (SRC-01).
    pub sources: Vec<Value>,
}

/// Validate a `law.yaml` path or its directory at the requested levels (L0, L1, L2).
/// When the manifest gives no version this checker reads, the diagnostics
/// carry the newest version-package version of the combinations processed
/// (VAL-04): `loj/v1alpha5`, unless the caller leaves rows out (CONF-05).
#[must_use]
pub fn check(input: &Path, levels: &[Check]) -> PackageCheck {
    check_with_fallback(input, levels, newest_version())
}

/// The newest version-package version of the combinations processed (VAL-04).
pub(crate) fn newest_version() -> Version {
    Version::parse(crate::common::combination::newest().loj).unwrap_or(Version::V1alpha5)
}

/// Select the diagnostic vocabulary when the manifest cannot identify a supported
/// version. A readable, supported declaration always takes precedence.
#[must_use]
pub fn check_with_fallback(input: &Path, levels: &[Check], fallback: Version) -> PackageCheck {
    let mut budget = crate::common::budget::ReadBudget::new(MAX_TOTAL_BYTES, MAX_FILE_BYTES);
    check_with_budget(input, levels, fallback, &mut budget)
}

pub(crate) fn check_with_budget(
    input: &Path,
    levels: &[Check],
    fallback: Version,
    budget: &mut crate::common::budget::ReadBudget,
) -> PackageCheck {
    let mut ctx = Context {
        version: fallback,
        ..Context::default()
    };
    let path = if input.is_dir() {
        input.join("law.yaml")
    } else {
        input.to_owned()
    };
    let loaded = manifest::load(&path, &mut ctx, budget);
    let mut ast = None;
    let manifest_ok = loaded.is_some();
    if let Some((manifest, documents)) = loaded {
        for (_, source, _) in &documents {
            if crate::cancellation::checkpoint() {
                ctx.incomplete = true;
                break;
            }
            // L0: each file is parsed as CommonMark (never fails, MD-03).
            for _ in pulldown_cmark::Parser::new(source) {}
        }
        if (levels.contains(&Check::L1)
            || (levels.contains(&Check::L2) && ctx.version != Version::V1alpha2))
            && !ctx.missing
            && !ctx.incomplete
        {
            ctx.level = Check::L1;
            if manifest["unsupportedFeatures"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
            {
                let end = ctx
                    .sources
                    .first()
                    .and_then(|s| s.content.as_ref().ok())
                    .map_or(0, String::len);
                ctx.diag(
                    "BASIC-03",
                    "Declared unsupported legal structure",
                    "law.yaml",
                    0,
                    end,
                );
            }
            ast = syntax::build(&manifest, &documents, &mut ctx);
            // From loj/v1alpha5 on, the tree of a package with an error is
            // not examined: a heading or a deleted item in error has no
            // valid node, which is a consequence of that error (VAL-07).
            let examined = ctx.version < Version::V1alpha5
                || !ctx
                    .diagnostics
                    .iter()
                    .any(|(l, d)| *l == Check::L1 && d.is_error());
            if examined
                && ast
                    .as_ref()
                    .is_some_and(|tree| !ctx.version.ast_validator().is_valid(tree))
            {
                ctx.diag(
                    "AST-01",
                    "Constructed tree fails AST schema",
                    "law.yaml",
                    0,
                    0,
                );
            }
        }
    }
    if ctx.version >= Version::V1alpha4 {
        l2::validate_clauses(ctx.version, &ctx.marks, ast.as_ref(), &mut ctx.diagnostics);
    }
    let failed = |level: Check| {
        ctx.diagnostics
            .iter()
            .any(|(l, d)| *l == level && d.is_error())
    };
    let mut report = Report::default();
    report
        .target
        .insert("path".into(), json!(path.to_string_lossy()));
    report.target.insert(
        "repository".into(),
        json!(path.parent().unwrap_or(&path).to_string_lossy()),
    );
    for &level in levels {
        let result = if level == Check::L0 {
            if ctx.incomplete {
                ResultValue::Incomplete
            } else if failed(Check::L0) {
                ResultValue::Fail
            } else {
                ResultValue::Pass
            }
        } else if level == Check::L1 {
            if ast.is_none() || ctx.incomplete {
                ResultValue::Incomplete
            } else if failed(Check::L1) {
                ResultValue::Fail
            } else {
                ResultValue::Pass
            }
        } else {
            continue;
        };
        report.set(level, result);
    }
    let l1_pass = ast.is_some() && !ctx.incomplete && !failed(Check::L1);
    report.diagnostics = ctx.diagnostics.into_iter().map(|(_, d)| d).collect();
    if levels.contains(&Check::L2) {
        if !manifest_ok
            || ctx.missing
            || ctx.incomplete
            || (ctx.version != Version::V1alpha2 && ast.is_none())
        {
            report.set(Check::L2, ResultValue::Incomplete);
        } else if ctx.version == Version::V1alpha2 {
            report.set(Check::L2, ResultValue::Incomplete);
            report.diagnostics.push(
                Diagnostic::error(
                    "VAL-01",
                    "common/v1alpha1",
                    "L2 is reserved for loj/v1alpha2",
                )
                .with_class(crate::common::Class::Undetermined),
            );
        } else {
            l2::check(
                ctx.version,
                &ctx.marks,
                ast.as_ref().filter(|_| l1_pass),
                &mut report,
            );
        }
    }
    // A cancelled package check holds a partial tree only (see `cancellation`).
    if crate::cancellation::finish(&mut report, levels) {
        return PackageCheck {
            report,
            clauses: Vec::new(),
            ast: None,
            positions: Vec::new(),
            source_map: Map::new(),
            sources: Vec::new(),
        };
    }
    PackageCheck {
        report,
        clauses: ctx
            .marks
            .iter()
            .filter(|m| l1_pass && m.clause)
            .map(|m| json!({"node":m.node,"offset":m.offset,"length":m.length,"target":m.target}))
            .collect(),
        ast: if l1_pass { ast } else { None },
        positions: ctx.positions,
        source_map: ctx.source_map,
        sources: ctx.sources.iter().map(Source::to_json).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_are_returned_as_text_or_as_the_bytes_that_were_read() {
        let text = Source {
            path: "main.md".into(),
            content: Ok("第一条\r\n".into()),
        };
        assert_eq!(
            text.to_json(),
            json!({"path": "main.md", "text": "第一条\r\n"})
        );
        // Not UTF-8: the bytes are kept as they are, not replaced or dropped.
        let bytes = Source {
            path: "main.md".into(),
            content: Err(vec![0xff, b'a', 0x80]),
        };
        assert_eq!(
            bytes.to_json(),
            json!({"path": "main.md", "bytes": [255, 97, 128]})
        );
    }

    #[test]
    fn a_file_that_is_not_utf8_is_reported_at_its_start_and_kept_as_bytes() {
        let dir = std::env::temp_dir().join(format!("loj2-source-bytes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bytes = b"schemaVersion: loj/v1alpha2\n# \xff\n";
        std::fs::write(dir.join("law.yaml"), bytes).unwrap();
        let checked = check(&dir, &[Check::L0]);
        // VAL-04: the same byte in the schemaVersion line leaves no version
        // to judge the bytes under: unprocessable, not failed.
        let line = b"schemaVersion: loj/v1alpha2\xff\n";
        std::fs::write(dir.join("law.yaml"), line).unwrap();
        let unprocessable = check(&dir, &[Check::L0]);
        std::fs::remove_dir_all(&dir).unwrap();
        let d = &checked.report.diagnostics[0];
        assert_eq!(d.rule, "BASIC-02");
        assert_eq!(d.schema_version, "loj/v1alpha2");
        assert_eq!(
            d.location,
            Some(json!({"path": "law.yaml", "start": 0, "end": 0}))
        );
        assert_eq!(checked.report.result(Check::L0), Some(ResultValue::Fail));
        assert_eq!(checked.sources.len(), 1);
        assert_eq!(checked.sources[0]["path"], "law.yaml");
        assert_eq!(checked.sources[0]["bytes"], json!(bytes.to_vec()));
        assert!(checked.ast.is_none());
        let d = &unprocessable.report.diagnostics;
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].rule, "BASIC-01");
        assert_eq!(
            unprocessable.report.result(Check::L0),
            Some(ResultValue::Incomplete)
        );
        assert_eq!(unprocessable.sources[0]["bytes"], json!(line.to_vec()));
    }

    /// The builder reads manifest fields with `expect`; the loader returns
    /// before it for any manifest that its schema refuses.
    #[test]
    fn a_manifest_that_fails_its_schema_is_reported_and_never_built() {
        let law = r#""law": {"id": "20990101-act-1", "title": "架空試験法", "type": "act",
            "number": "架空法律第一号", "promulgatedAt": "2099-01-01", "language": "ja"}"#;
        let cases = [
            // No title, no id, a title that is not a string.
            r#"{"schemaVersion": "loj/v1alpha2", "law": {"id": "20990101-act-1"},
                "documents": [{"path": "main.md", "parent": "main"}]}"#
                .to_owned(),
            r#"{"schemaVersion": "loj/v1alpha2", "law": {"title": "架空試験法"},
                "documents": [{"path": "main.md", "parent": "main"}]}"#
                .to_owned(),
            // No documents, documents that are not an array, entries without fields.
            format!(r#"{{"schemaVersion": "loj/v1alpha2", {law}}}"#),
            format!(r#"{{"schemaVersion": "loj/v1alpha2", {law}, "documents": "main.md"}}"#),
            format!(
                r#"{{"schemaVersion": "loj/v1alpha2", {law}, "documents": [{{"parent": "main"}}]}}"#
            ),
            format!(
                r#"{{"schemaVersion": "loj/v1alpha2", {law}, "documents": [{{"path": "main.md"}}]}}"#
            ),
            format!(
                r#"{{"schemaVersion": "loj/v1alpha2", {law}, "documents": [{{"path": 1, "parent": 2}}]}}"#
            ),
            // A supplement without a key, an appendix without a title.
            format!(
                r#"{{"schemaVersion": "loj/v1alpha2", {law},
                "documents": [{{"path": "main.md", "parent": "main"}}],
                "supplements": [{{"title": "附則"}}]}}"#
            ),
            format!(
                r#"{{"schemaVersion": "loj/v1alpha2", {law},
                "documents": [{{"path": "main.md", "parent": "main"}}],
                "appendices": [{{"key": "table-1"}}]}}"#
            ),
        ];
        for (i, manifest) in cases.iter().enumerate() {
            let dir = std::env::temp_dir()
                .join(format!("loj2-schema-refused-{}-{i}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("law.yaml"), manifest).unwrap();
            std::fs::write(dir.join("main.md"), "# 第一条\n").unwrap();
            let checked = check(&dir, &[Check::L0, Check::L1]);
            std::fs::remove_dir_all(&dir).unwrap();
            assert!(checked.ast.is_none(), "{manifest}");
            assert_eq!(
                checked.report.result(Check::L0),
                Some(ResultValue::Fail),
                "{manifest}"
            );
            assert!(
                checked
                    .report
                    .diagnostics
                    .iter()
                    .all(|d| d.rule == "MAN-01"),
                "{manifest}"
            );
        }
    }

    #[test]
    fn an_unsupported_version_has_its_own_code() {
        let dir = std::env::temp_dir().join(format!("loj2-version-code-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = r#"{"schemaVersion": "loj/v9"}"#;
        std::fs::write(dir.join("law.yaml"), manifest).unwrap();
        let checked = check(&dir, &[Check::L0]);
        std::fs::remove_dir_all(&dir).unwrap();
        let d = &checked.report.diagnostics[0];
        assert_eq!(
            (d.rule.as_str(), d.code.as_str()),
            ("BASIC-01", "loj/v1alpha2/unsupported-version")
        );
        assert_eq!(
            d.location,
            Some(json!({"path": "law.yaml", "start": 0, "end": manifest.len()}))
        );
        assert_eq!(
            checked.report.result(Check::L0),
            Some(ResultValue::Incomplete)
        );
    }
}

#[test]
fn two_packages_share_one_read_limit() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vendor/loj-spec/conformance/v1alpha4/valid/pkg-001");
    let mut budget = crate::common::budget::ReadBudget::new(MAX_TOTAL_BYTES, MAX_FILE_BYTES);
    let run = |budget: &mut crate::common::budget::ReadBudget| {
        check_with_budget(&path, &[Check::L1], Version::V1alpha4, budget)
            .report
            .result(Check::L1)
    };
    assert_eq!(run(&mut budget), Some(ResultValue::Pass));
    let mut budget = crate::common::budget::ReadBudget::new(
        MAX_TOTAL_BYTES - budget.remaining(),
        MAX_FILE_BYTES,
    );
    assert_eq!(run(&mut budget), Some(ResultValue::Pass));
    assert_eq!(run(&mut budget), Some(ResultValue::Incomplete));
}
