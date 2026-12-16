//! Formal conformance of the next specification (vendored loj-spec, see
//! vendor/loj-spec/COMMIT): one test per suite. Expected results are never
//! adjusted to the implementation (CONF-01).
// Test helpers outside `#[test]` functions may unwrap, and offsets read
// back from JSON are cast for slicing: a failure here fails the test.
#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]
use law_semantic::common::{Check, Report, ResultValue, SPEC_COMMIT};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, path::PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/loj-spec")
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn vendored_specification_is_pinned() {
    let root = root();
    assert_eq!(
        fs::read_to_string(root.join("COMMIT")).unwrap().trim(),
        SPEC_COMMIT
    );
    let hashes = read_json(&root.join("SHA256SUMS.json"));
    assert!(hashes.as_object().unwrap().len() > 1000);
    for (path, hash) in hashes.as_object().unwrap() {
        assert_eq!(
            format!("{:x}", Sha256::digest(fs::read(root.join(path)).unwrap())),
            hash.as_str().unwrap(),
            "Fixed specification asset changed: {path}"
        );
    }
}

/// The checks a case is judged on: its expected results, else its own check.
fn selected(case: &Value, expected: &Value) -> Vec<Check> {
    let mut out = Vec::new();
    let mut push = |check: &str, category: Option<&str>| {
        let label = match category {
            Some(c) => format!("{check}/{c}"),
            None => check.to_owned(),
        };
        for c in Check::parse(&label).unwrap() {
            if !out.contains(&c) {
                out.push(c);
            }
        }
    };
    if let Some(results) = expected["results"].as_array() {
        for r in results {
            push(r["check"].as_str().unwrap(), r["category"].as_str());
        }
    }
    push(case["check"].as_str().unwrap(), case["category"].as_str());
    out
}

struct Actual {
    report: Report,
    ast: Option<Value>,
    positions: Vec<Value>,
}

fn run(case: &Value, checks: &[Check], suite: &str) -> Actual {
    let root = root();
    let input = &case["input"];
    match input["kind"].as_str().unwrap() {
        "package" => {
            use law_semantic::v1alpha2::{check_with_fallback, Version};
            let fallback = match suite {
                "loj/v1alpha4" => Version::V1alpha4,
                "loj/v1alpha3" => Version::V1alpha3,
                "loj/v1alpha2" => Version::V1alpha2,
                _ => panic!("unsupported package suite: {suite}"),
            };
            let r = check_with_fallback(
                &root.join(input["path"].as_str().unwrap()),
                checks,
                fallback,
            );
            Actual {
                report: r.report,
                ast: r.ast,
                positions: r.positions,
            }
        }
        "repository" => Actual {
            report: law_semantic::checks::run_with_space(
                &law_semantic::checks::Input::Repository(
                    root.join(input["path"].as_str().unwrap()),
                ),
                checks,
                Some("loj"),
            ),
            ast: None,
            positions: Vec::new(),
        },
        "registry" => Actual {
            report: law_semantic::checks::run_with_space(
                &law_semantic::checks::Input::Registry(root.join(input["path"].as_str().unwrap())),
                checks,
                Some("loj"),
            ),
            ast: None,
            positions: Vec::new(),
        },
        "records" => Actual {
            report: law_semantic::checks::run_with_space(
                &law_semantic::checks::Input::Records {
                    registry: root.join(input["registry"].as_str().unwrap()),
                    repositories: input["repositories"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|p| root.join(p.as_str().unwrap()))
                        .collect(),
                },
                checks,
                Some("loj"),
            ),
            ast: None,
            positions: Vec::new(),
        },
        "change" => Actual {
            report: law_semantic::checks::run_with_space(
                &law_semantic::checks::Input::Change {
                    repository: match input["repository"].as_str() {
                        None | Some("law") => law_semantic::checks::RepositoryKind::Law,
                        Some("registry") => law_semantic::checks::RepositoryKind::Registry,
                        other => panic!("unknown repository kind {other:?}"),
                    },
                    bundle: root.join(input["bundle"].as_str().unwrap()),
                    // `base` is omitted for a check from the first commit.
                    base: input["base"].as_str().map(Into::into),
                    head: input["head"].as_str().unwrap().into(),
                    legacy_boundary: input["legacyBoundary"].as_str().map(Into::into),
                },
                checks,
                Some("loj"),
            ),
            ast: None,
            positions: Vec::new(),
        },
        "reference" => Actual {
            report: law_semantic::checks::run_with_space(
                &law_semantic::checks::Input::Reference {
                    bundle: root.join(input["bundle"].as_str().unwrap()),
                    registry: root.join(input["registry"].as_str().unwrap()),
                    reference: input["reference"].as_str().unwrap().into(),
                },
                checks,
                Some("loj"),
            ),
            ast: None,
            positions: Vec::new(),
        },
        other => panic!("unknown input kind: {other}"),
    }
}

fn result_value(s: &str) -> ResultValue {
    match s {
        "pass" => ResultValue::Pass,
        "fail" => ResultValue::Fail,
        "notApplicable" => ResultValue::NotApplicable,
        "incomplete" => ResultValue::Incomplete,
        _ => panic!("unknown expected result: {s}"),
    }
}

/// CONF-01 compares diagnostic identity and only explicitly expected positions.
fn diagnostic_matches(expected: &Value, actual: &Value) -> bool {
    expected
        .get("difference")
        .is_none_or(|d| actual.get("difference") == Some(d))
        && ["rule", "schemaVersion", "class"].iter().all(|key| {
            expected
                .get(*key)
                .is_some_and(|value| value.is_string() && actual.get(*key) == Some(value))
        })
        && expected.get("location").is_none_or(|location| {
            ["path", "start", "end"].iter().all(|key| {
                location.get(*key).is_some_and(|value| {
                    let valid = if *key == "path" {
                        value.is_string()
                    } else {
                        value.is_u64()
                    };
                    valid && actual["location"].get(*key) == Some(value)
                })
            })
        })
}

/// VAL-07 assigns common types to their containing file's check. The report
/// does not carry a check on diagnostics, so use its rule and source location.
fn diagnostic_belongs_to(d: &Value, own: &[Check]) -> bool {
    let rule = d["rule"].as_str().unwrap_or("");
    let path = d["location"]["path"]
        .as_str()
        .or_else(|| d["location"]["file"].as_str())
        .unwrap_or("")
        .replace('\\', "/");
    let family = rule.split('-').next().unwrap_or("");
    let check = match family {
        "XREF" => match rule {
            "XREF-01" => Check::RELATION_RESOLUTION,
            "XREF-02" => Check::RELATION_CONSISTENCY,
            "XREF-03" | "XREF-06" => Check::TIME_CONSISTENCY,
            "XREF-05" => Check::DISPLAY_CONSISTENCY,
            "XREF-04" | "XREF-07" | "XREF-08" | "XREF-09" => Check::CLAUSE_REFERENCE,
            _ => panic!("unclassified cross-record diagnostic: {rule}"),
        },
        "BASIC" | "MAN" => match rule {
            "BASIC-03" => Check::L1,
            "BASIC-04" | "MAN-03" if path.ends_with(".md") => Check::L1,
            _ => Check::L0,
        },
        "REF"
            if matches!(
                rule,
                "REF-02" | "REF-03" | "REF-04" | "REF-05" | "REF-06" | "REF-07"
            ) =>
        {
            Check::L2
        }
        "SRCM" | "COLL" => Check::SOURCE_MATCH,
        "MD" | "HEAD" | "NUM" | "DIR" | "DISP" | "AST" | "SRC" | "ID" | "REF" | "PARA"
        | "TABLE" | "PRE" | "TOC" => Check::L1,
        "HIST" | "REV" => Check::HISTORY_STRUCTURE,
        "TYPE" | "TIME" | "GLYPH" | "FIXREF" | "RID" => {
            if path.ends_with("collation.yaml") {
                Check::SOURCE_MATCH
            } else if path.contains("records/") {
                Check::REGISTRY
            } else if path.ends_with("rebuild.yaml") {
                Check::REBUILD
            } else if family == "RID" {
                Check::REGISTRY
            } else if family == "FIXREF"
                && !path.ends_with("history.yaml")
                && !path.ends_with("glyphs.yaml")
            {
                Check::REFERENCE
            } else if family == "TIME" {
                Check::HISTORY_STRUCTURE
            } else {
                Check::EVIDENCE
            }
        }
        "REG" => Check::REGISTRY,
        "REB" | "REBR" => Check::REBUILD,
        "CHG" => Check::CHANGE,
        _ => panic!("unclassified diagnostic family: {rule}"),
    };
    own.contains(&check)
}

#[test]
#[should_panic(expected = "unclassified diagnostic family")]
fn unknown_rule_families_cannot_hide_errors() {
    diagnostic_belongs_to(&json!({"rule":"FUTURE-01"}), &[Check::L1]);
}

#[test]
fn expected_diagnostic_classes_are_required() {
    use law_semantic::common::{Class, Diagnostic};

    let case = json!({"check": "L1", "success": true});
    for class in [Class::Warning, Class::Undetermined, Class::Pending] {
        let diagnostic = Diagnostic::error("MD-01", "loj/v1alpha2", "synthetic").with_class(class);
        let expected = json!({"diagnostics": [diagnostic.to_json()]});
        let mut actual = Actual {
            report: Report::default(),
            ast: None,
            positions: Vec::new(),
        };
        actual.report.set(Check::L1, ResultValue::Pass);
        assert!(!problems(&case, &expected, &actual).is_empty());
        actual.report.diagnostics.push(diagnostic);
        assert!(problems(&case, &expected, &actual).is_empty());
        actual.report.diagnostics[0].class = Class::Error;
        assert!(!diagnostic_matches(
            &expected["diagnostics"][0],
            &actual.report.diagnostics[0].to_json()
        ));
    }
}

#[test]
fn cases_compare_only_their_expected_results_and_own_errors() {
    use law_semantic::common::Diagnostic;
    let mut actual = Actual {
        report: Report::default(),
        ast: None,
        positions: Vec::new(),
    };
    actual.report.set(Check::L0, ResultValue::Pass);
    let case = json!({"check": "L0", "success": true});
    let expected = json!({"results": [{"check": "L0", "result": "pass"}]});
    assert!(problems(&case, &expected, &actual).is_empty());
    actual
        .report
        .diagnostics
        .push(Diagnostic::error("HEAD-01", "loj/v1alpha2", "outside L0"));
    actual.report.set(Check::L1, ResultValue::Fail);
    assert!(problems(&case, &expected, &actual).is_empty());
    actual
        .report
        .diagnostics
        .push(Diagnostic::error("MAN-01", "loj/v1alpha2", "inside L0"));
    assert!(!problems(&case, &expected, &actual).is_empty());

    actual.report.diagnostics.clear();
    actual
        .report
        .set(Check::RELATION_RESOLUTION, ResultValue::Incomplete);
    let case = json!({"check": "L4", "category": "relationResolution", "success": true});
    let expected = json!({"results": [{"check": "L4", "category": "relationResolution", "result": "incomplete"}]});
    actual.report.diagnostics.push(Diagnostic::error(
        "HIST-04",
        "loj-history/v1alpha1",
        "outside L4",
    ));
    assert!(problems(&case, &expected, &actual).is_empty());
    actual.report.diagnostics.push(Diagnostic::error(
        "XREF-02",
        "common/v1alpha1",
        "other L4 category",
    ));
    assert!(problems(&case, &expected, &actual).is_empty());
    actual.report.diagnostics.push(Diagnostic::error(
        "XREF-01",
        "common/v1alpha1",
        "own category",
    ));
    assert!(!problems(&case, &expected, &actual).is_empty());
}

#[test]
fn expected_diagnostic_locations_are_required() {
    let expected = json!({
        "rule": "MAN-03", "schemaVersion": "loj/v1alpha2", "class": "error",
        "location": {"path": "second.md", "start": 0, "end": 42}
    });
    let mut actual = expected.clone();
    actual["message"] = json!("implementation-specific explanation");
    actual["location"]["line"] = json!(1);
    assert!(diagnostic_matches(&expected, &actual));
    for (key, wrong) in [
        ("path", json!("first.md")),
        ("start", json!(1)),
        ("end", json!(41)),
    ] {
        let mut mismatch = actual.clone();
        mismatch["location"][key] = wrong;
        assert!(!diagnostic_matches(&expected, &mismatch));
    }
    actual.as_object_mut().unwrap().remove("location");
    assert!(!diagnostic_matches(&expected, &actual));
    let mut without_location = expected.clone();
    without_location.as_object_mut().unwrap().remove("location");
    assert!(diagnostic_matches(&without_location, &expected));
    for key in ["rule", "schemaVersion", "class"] {
        let mut mismatch = expected.clone();
        mismatch[key] = json!("different");
        assert!(!diagnostic_matches(&expected, &mismatch));
    }
    for key in ["path", "start", "end"] {
        let mut malformed = expected.clone();
        malformed["location"].as_object_mut().unwrap().remove(key);
        assert!(!diagnostic_matches(&malformed, &malformed));
        malformed["location"][key] = Value::Null;
        assert!(!diagnostic_matches(&malformed, &malformed));
    }
}

fn problems(case: &Value, expected: &Value, actual: &Actual) -> Vec<String> {
    let mut problems = Vec::new();
    let report = &actual.report;
    let json = report.to_json();
    let diagnostics = json["diagnostics"].as_array().unwrap();
    if let Some(results) = expected["results"].as_array() {
        for r in results {
            let label = match r["category"].as_str() {
                Some(c) => format!("{}/{c}", r["check"].as_str().unwrap()),
                None => r["check"].as_str().unwrap().to_owned(),
            };
            let check = Check::parse(&label).unwrap()[0];
            let want = result_value(r["result"].as_str().unwrap());
            if report.result(check) != Some(want) {
                problems.push(format!(
                    "{label}: expected {}, got {:?}",
                    want.as_str(),
                    report.result(check).map(ResultValue::as_str)
                ));
            }
        }
    }
    let own = Check::parse(&match case["category"].as_str() {
        Some(c) => format!("{}/{c}", case["check"].as_str().unwrap()),
        None => case["check"].as_str().unwrap().to_owned(),
    })
    .unwrap();
    // CONF-01 compares only listed results: success explicitly permits incomplete.
    if case["success"] == true {
        let errors: Vec<_> = diagnostics
            .iter()
            .filter(|d| d["class"] == "error" && diagnostic_belongs_to(d, &own))
            .collect();
        if !errors.is_empty() {
            problems.push(format!("unexpected error diagnostics: {errors:?}"));
        }
        if let Some(ast) = expected.get("ast") {
            if actual.ast.as_ref() != Some(ast) {
                problems.push(format!(
                    "AST mismatch: {}",
                    serde_json::to_string(&actual.ast).unwrap()
                ));
            }
        }
        if let Some(positions) = expected["positions"].as_array() {
            for p in positions {
                if !actual.positions.contains(p) {
                    problems.push(format!("missing position: {p}"));
                }
            }
        }
    }
    if let Some(ds) = expected["diagnostics"].as_array() {
        for d in ds {
            if !diagnostics.iter().any(|got| diagnostic_matches(d, got)) {
                problems.push(format!(
                    "missing diagnostic {d}; got {}",
                    serde_json::to_string(diagnostics).unwrap()
                ));
            }
        }
    }
    if let Some(want) = expected.get("sourceMatch") {
        if want != &json["sourceMatch"] {
            problems.push(format!("expected {want}, got {}", json["sourceMatch"]));
        }
    }
    if let Some(want) = expected["clauseReferences"].as_array() {
        let mut got = report.clause_references.clone();
        for w in want {
            if let Some(i) = got.iter().position(|g| {
                w.as_object()
                    .unwrap()
                    .iter()
                    .all(|(k, v)| match k.as_str() {
                        "records" | "revisions" => {
                            v.as_array().unwrap().len() == g[k].as_array().unwrap().len()
                                && v.as_array()
                                    .unwrap()
                                    .iter()
                                    .all(|x| g[k].as_array().unwrap().contains(x))
                        }
                        _ => g.get(k) == Some(v),
                    })
            }) {
                got.remove(i);
            } else {
                problems.push(format!("missing {w}, got {got:?}"));
            }
        }
        if !got.is_empty() {
            problems.push(format!("extra {got:?}"));
        }
    }
    if let Some(want) = expected["nodeReferences"].as_array() {
        for w in want {
            if !report.node_references.iter().any(|g| {
                g["target"] == w["target"]
                    && g["result"] == w["result"]
                    && w.get("from").is_none_or(|from| g.get("from") == Some(from))
            }) {
                problems.push(format!(
                    "missing node reference {w}, got {:?}",
                    report.node_references
                ));
            }
        }
    }
    // References: every expected entry is reported (its given fields match).
    // CONF-01: listed references must be reported; extra ones are allowed.
    if let Some(want) = expected["references"].as_array() {
        let got = json["references"].as_array().cloned().unwrap_or_default();
        for w in want {
            let found = got.iter().any(|g| {
                w.as_object().unwrap().iter().all(|(k, v)| {
                    if k == "candidates" {
                        let strings = |value: &Value| {
                            value.as_array().and_then(|a| {
                                a.iter()
                                    .map(|item| item.as_str().map(str::to_owned))
                                    .collect::<Option<std::collections::BTreeSet<_>>>()
                            })
                        };
                        strings(v).is_some() && strings(v) == strings(&g[k])
                    } else {
                        g.get(k) == Some(v)
                    }
                })
            });
            if !found {
                problems.push(format!("missing reference {w}; got {got:?}"));
            }
        }
    }
    if let Some(want) = expected.get("resolution") {
        if json.get("resolution") != Some(want) {
            problems.push(format!(
                "resolution: expected {want}, got {:?}",
                json.get("resolution")
            ));
        }
    }
    problems
}

/// VAL-03: a change check records with `target` the `base` and legacy
/// boundary it was given, as `base` and `legacyBoundary`, where the report
/// schema has them (common/v1alpha3). The common/v1alpha1 suite's reports
/// keep the `target` of its schema.
fn change_target(case: &Value, suite: &str, report: &Value) -> Vec<String> {
    let input = &case["input"];
    let target = &report["target"];
    let mut problems = Vec::new();
    if target["commit"].as_str().is_none_or(str::is_empty)
        && report["results"][0]["result"] != "incomplete"
    {
        problems.push(format!("target has no commit: {target}"));
    }
    // A report with a diagnostic of common/v1alpha3 is of that version and
    // must record the range; one without may still be (a commit compared
    // under its rules, which the report does not show), so a value recorded
    // there must be the one given. a_change_check_records_its_base_and_legacy_boundary
    // tests a report of common/v1alpha3 without diagnostics.
    let v3 = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["schemaVersion"] == "common/v1alpha3");
    for (given, recorded) in [("base", "base"), ("legacyBoundary", "legacyBoundary")] {
        let want = match suite {
            "common/v1alpha3" if v3 || target.get(recorded).is_some() => input.get(given),
            _ => None,
        };
        if target.get(recorded) != want {
            problems.push(format!(
                "target {recorded}: expected {want:?}, got {:?}",
                target.get(recorded)
            ));
        }
    }
    problems
}

/// The rows of the CORE-05 table each suite's expected results assume
/// (spec/README.md, "適合ケースが前提とする組"), keyed by the index's `suite`.
const SUITE_ROWS: &[(&str, &[u8])] = &[
    ("common/v1alpha1", &[1, 2, 4, 7]),
    ("common/v1alpha3", &[11, 13]),
    ("loj/v1alpha2", &[1, 2, 4, 7]),
    ("loj/v1alpha3", &[3, 5, 6]),
    ("loj/v1alpha4", &[11, 13]),
    ("loj-history/v1alpha1", &[1, 2, 4, 7]),
    ("loj-collation/v1alpha1", &[13]),
    ("loj-glyphs/v1alpha1", &[1, 2]),
    ("loj-glyphs/v1alpha2", &[4, 7]),
    ("loj-glyphs/v1alpha3", &[13]),
    ("loj-registry/v1alpha1", &[1, 4]),
    ("loj-registry/v1alpha2", &[2, 7]),
    ("loj-registry/v1alpha3", &[11, 13]),
    ("loj-rebuild/v1alpha1", &[1, 2, 4, 7]),
    ("loj-rebuild/v1alpha2", &[3, 5, 6, 11, 13]),
];

/// Cases whose expected results assume rows outside their suite's rows, run
/// with the rows they assume instead. coll-010 of loj-collation/v1alpha1
/// (rows 13) is a Record of loj/v1alpha4 and loj-history/v1alpha1, which
/// fits row 11 only, and its title names row 11; with row 13 alone it is
/// unprocessable (CORE-05), not the SRCM-01 result the case expects.
const CASE_ROWS: &[(&str, &[u8])] = &[("coll-010", &[11])];

fn suite_rows(suite: &str) -> &'static [u8] {
    SUITE_ROWS
        .iter()
        .find(|(s, _)| *s == suite)
        .unwrap_or_else(|| panic!("no rows for suite {suite}"))
        .1
}

/// The table of the vendored spec/README.md, so that [`SUITE_ROWS`] cannot
/// drift from the pinned specification.
fn readme_suite_rows() -> Vec<(String, Vec<u8>)> {
    let readme = fs::read_to_string(root().join("spec/README.md")).unwrap();
    let section = readme
        .split("\n## ")
        .find(|s| s.starts_with("適合ケースが前提とする組"))
        .expect("spec/README.md has the section of suite rows");
    section
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line
                .strip_prefix('|')?
                .strip_suffix('|')?
                .split('|')
                .map(str::trim)
                .collect();
            let [suite, rows] = cells[..] else {
                panic!("unexpected row: {line}")
            };
            if suite == "スイート" || suite.starts_with("---") {
                return None;
            }
            let rows = rows.split('・').map(|n| n.parse().unwrap()).collect();
            Some((suite.to_owned(), rows))
        })
        .collect()
}

#[test]
fn suite_rows_follow_the_specification() {
    let readme = readme_suite_rows();
    assert!(!readme.is_empty());
    let mut ours: Vec<(String, Vec<u8>)> = SUITE_ROWS
        .iter()
        .map(|(s, r)| ((*s).to_owned(), r.to_vec()))
        .collect();
    let mut theirs = readme.clone();
    ours.sort();
    theirs.sort();
    assert_eq!(ours, theirs, "SUITE_ROWS differs from spec/README.md");
    let names: std::collections::BTreeSet<&str> = SUITE_ROWS.iter().map(|(s, _)| *s).collect();
    assert_eq!(names.len(), SUITE_ROWS.len(), "a suite is listed twice");
    // Every row is a row of the table.
    for (suite, rows) in SUITE_ROWS {
        assert!(
            law_semantic::checks::with_combinations(rows, || ()).is_some(),
            "{suite}: {rows:?}"
        );
    }
    // Every suite of the vendored conformance cases has its rows.
    for dir in SUITES {
        let index = read_json(&root().join(format!("conformance/{dir}/manifest.json")));
        let suite = index["suite"].as_str().unwrap();
        assert!(names.contains(suite), "{dir}: {suite}");
    }
    assert_eq!(SUITES.len(), SUITE_ROWS.len());
    // Every exception names a case of the vendored suites.
    for (id, _) in CASE_ROWS {
        assert!(
            SUITES.iter().any(|dir| {
                read_json(&root().join(format!("conformance/{dir}/manifest.json")))["cases"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["id"] == *id)
            }),
            "{id}"
        );
    }
}

/// The suite directories run by the tests below.
const SUITES: &[&str] = &[
    "v1alpha2",
    "v1alpha3",
    "v1alpha4",
    "common/v1alpha1",
    "common/v1alpha3",
    "loj-collation/v1alpha1",
    "loj-glyphs/v1alpha1",
    "loj-glyphs/v1alpha2",
    "loj-glyphs/v1alpha3",
    "loj-history/v1alpha1",
    "loj-registry/v1alpha1",
    "loj-registry/v1alpha2",
    "loj-registry/v1alpha3",
    "loj-rebuild/v1alpha1",
    "loj-rebuild/v1alpha2",
];

fn suite(name: &str) {
    let root = root();
    let index = read_json(&root.join(format!("conformance/{name}/manifest.json")));
    let report_schema = law_semantic::common::validator(
        if matches!(
            name,
            "v1alpha4" | "common/v1alpha3" | "loj-collation/v1alpha1" | "loj-glyphs/v1alpha3"
        ) {
            include_str!("../../../vendor/loj-spec/schemas/common/v1alpha3/report.schema.json")
        } else if name == "v1alpha3" {
            include_str!("../../../vendor/loj-spec/schemas/common/v1alpha2/report.schema.json")
        } else {
            include_str!("../../../vendor/loj-spec/schemas/common/v1alpha1/report.schema.json")
        },
        &[include_str!(
            "../../../vendor/loj-spec/schemas/common/v1alpha3/types.schema.json"
        )],
    );
    let mut results = Vec::new();
    let mut failures = Vec::new();
    let (mut passed, mut informative) = (0, 0);
    for case in index["cases"].as_array().unwrap() {
        if case["normative"] != true {
            informative += 1;
            results.push(json!({"id":case["id"],"result":"informative: not counted"}));
            continue;
        }
        let expected = read_json(&root.join(case["expected"].as_str().unwrap()));
        let checks = selected(case, &expected);
        let suite = index["suite"].as_str().unwrap();
        // CONF-01 (common/v1alpha3): a case is judged as the result of a
        // checker that processes only the rows its suite assumes.
        let id = case["id"].as_str().unwrap();
        let rows = CASE_ROWS
            .iter()
            .find(|(c, _)| *c == id)
            .map_or_else(|| suite_rows(suite), |(_, rows)| *rows);
        let actual =
            law_semantic::checks::with_combinations(rows, || run(case, &checks, suite)).unwrap();
        if rows != suite_rows(suite) {
            // The exception must stay needed: once the specification fixes
            // the case or its suite's rows, drop it from CASE_ROWS.
            let strict = law_semantic::checks::with_combinations(suite_rows(suite), || {
                run(case, &checks, suite)
            })
            .unwrap();
            assert!(
                !problems(case, &expected, &strict).is_empty(),
                "{id} passes with the rows of {suite}; remove it from CASE_ROWS"
            );
        }
        let mut problems = problems(case, &expected, &actual);
        if case["input"]["kind"] == "change" {
            problems.extend(change_target(case, suite, &actual.report.to_json()));
        }
        if !report_schema.is_valid(&actual.report.to_json()) {
            problems.push("report does not match report.schema.json".into());
        }
        if problems.is_empty() {
            passed += 1;
        } else {
            failures.push(format!("{}: {}", case["id"], problems.join("; ")));
        }
        results.push(
            json!({"id":case["id"],"check":case["check"],"category":case["category"],
            "result":if problems.is_empty(){"pass"}else{"fail"},"problems":problems,
            "report":actual.report.to_json()}),
        );
    }
    let total = results.len() - informative;
    eprintln!(
        "{name}: {passed}/{total} normative cases passed, {} failed, {informative} informative not counted",
        total - passed
    );
    if let Some(dir) = std::env::var_os("LOJ_CONFORMANCE_REPORT_DIR") {
        let path = Path::new(&dir).join(format!("{}.json", name.replace('/', "-")));
        fs::write(path, serde_json::to_vec_pretty(&results).unwrap()).unwrap();
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn package_v1alpha2() {
    suite("v1alpha2");
}

#[test]
fn glyphs_v1alpha3() {
    suite("loj-glyphs/v1alpha3");
}
#[test]
fn collation_v1alpha1() {
    suite("loj-collation/v1alpha1");
}
#[test]
fn package_v1alpha4() {
    suite("v1alpha4");
}
#[test]
fn common_v1alpha3() {
    suite("common/v1alpha3");
}
#[test]
fn package_v1alpha3() {
    suite("v1alpha3");
}

#[test]
fn history_v1alpha1() {
    suite("loj-history/v1alpha1");
}

#[test]
fn glyphs_v1alpha1() {
    suite("loj-glyphs/v1alpha1");
}

#[test]
fn glyphs_v1alpha2() {
    suite("loj-glyphs/v1alpha2");
}

#[test]
fn registry_v1alpha1() {
    suite("loj-registry/v1alpha1");
}

#[test]
fn registry_v1alpha2() {
    suite("loj-registry/v1alpha2");
}

#[test]
fn registry_v1alpha3() {
    suite("loj-registry/v1alpha3");
}

#[test]
fn common_v1alpha1() {
    suite("common/v1alpha1");
}

#[test]
fn rebuild_v1alpha1() {
    suite("loj-rebuild/v1alpha1");
}

#[test]
fn rebuild_v1alpha2() {
    suite("loj-rebuild/v1alpha2");
}

fn history_structure(path: &str, rows: &[u8]) -> Value {
    law_semantic::checks::with_combinations(rows, || {
        law_semantic::checks::run_with_space(
            &law_semantic::checks::Input::Repository(root().join(path)),
            &[Check::HISTORY_STRUCTURE],
            Some("loj"),
        )
        .to_json()
    })
    .unwrap()
}

/// CONF-01 (common/v1alpha3): an input that fits rows of two common versions
/// takes its combination among the rows processed, so the diagnostics' rules
/// follow them; an input that fits only rows left out is unprocessable.
#[test]
fn the_rows_processed_decide_the_combination_of_a_record() {
    // A history-only repository of loj-history/v1alpha1 fits rows 1-7 and 11.
    let history_only = "conformance/loj-history/v1alpha1/invalid/hist-015/repo";
    for (rows, common) in [
        (&[1, 2, 4, 7][..], "common/v1alpha1"),
        (&[11, 13][..], "common/v1alpha3"),
    ] {
        let report = history_structure(history_only, rows);
        assert_eq!(report["results"][0]["result"], "fail", "{rows:?}");
        let diagnostics = report["diagnostics"].as_array().unwrap();
        assert!(
            diagnostics
                .iter()
                .any(|d| d["rule"] == "TIME-03" && d["schemaVersion"] == common),
            "{rows:?}: {diagnostics:?}"
        );
        // Diagnostics of the common types follow the row; those of the
        // history manifest keep its own version.
        assert!(
            diagnostics
                .iter()
                .filter(|d| d["schemaVersion"].as_str().unwrap().starts_with("common/"))
                .all(|d| d["schemaVersion"] == common),
            "{rows:?}: {diagnostics:?}"
        );
    }
    // A repository of loj-history/v1alpha2 fits row 13 only.
    let row_13 = "conformance/loj-collation/v1alpha1/valid/coll-003/repo";
    assert_eq!(
        history_structure(row_13, &[13])["results"][0]["result"],
        "pass"
    );
    let report = history_structure(row_13, &[1, 2, 4, 7]);
    assert_eq!(report["results"][0]["result"], "incomplete");
    assert!(
        report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["rule"] == "CORE-05" && d["class"] == "undetermined"),
        "{report}"
    );
}

#[test]
fn only_rows_of_the_table_restrict_the_checks() {
    use law_semantic::checks::with_combinations;
    assert_eq!(with_combinations(&[1, 13], || 1), Some(1));
    for rows in [&[][..], &[8], &[12], &[0], &[11, 14]] {
        assert_eq!(with_combinations(rows, || ()), None, "{rows:?}");
    }
}

fn change(bundle: &str, base: Option<&str>, head: &str, boundary: Option<&str>) -> Value {
    law_semantic::checks::run_with_space(
        &law_semantic::checks::Input::Change {
            repository: law_semantic::checks::RepositoryKind::Law,
            bundle: root().join(bundle),
            base: base.map(Into::into),
            head: head.into(),
            legacy_boundary: boundary.map(Into::into),
        },
        &[Check::CHANGE],
        Some("loj"),
    )
    .to_json()
}

/// VAL-03 (common/v1alpha3): a change check records the `base` and legacy
/// boundary it was given, each only when given, and only in a report of
/// common/v1alpha3, whose schema has them.
#[test]
fn a_change_check_records_its_base_and_legacy_boundary() {
    let v3 = law_semantic::common::validator(
        include_str!("../../../vendor/loj-spec/schemas/common/v1alpha3/report.schema.json"),
        &[include_str!(
            "../../../vendor/loj-spec/schemas/common/v1alpha3/types.schema.json"
        )],
    );
    let v1 = law_semantic::common::validator(
        include_str!("../../../vendor/loj-spec/schemas/common/v1alpha1/report.schema.json"),
        &[include_str!(
            "../../../vendor/loj-spec/schemas/common/v1alpha3/types.schema.json"
        )],
    );
    let fields = |r: &Value| {
        (
            r["target"].get("base").cloned(),
            r["target"].get("legacyBoundary").cloned(),
        )
    };
    // A repository of loj-history/v1alpha1 with a legacy boundary (common-065,
    // 066): its commits are compared under common/v1alpha1, whose report
    // schema has no place for them.
    let bundle = "conformance/common/v1alpha1/valid/common-065/repo.bundle";
    let head = "70a843cb063993a7119820ea1504689dca39c49b";
    let boundary = "106dac1ef387d3ac814f2e858975588c915fdc03";
    let base = "43922c828b2701a9d2e2f6bddb735e8785e65e40";
    let r = change(bundle, Some(base), head, Some(boundary));
    assert_eq!(r["results"][0]["result"], "pass", "{r}");
    assert_eq!(r["target"]["commit"], head);
    assert_eq!(fields(&r), (None, None));
    assert!(v1.is_valid(&r), "{r}");
    // Both given, unsuitable: CHG-03 of common/v1alpha3 for `base`
    // (common-065 of common/v1alpha3).
    let bundle = "conformance/common/v1alpha3/invalid/common-065/repo.bundle";
    let head = "92c4da24ecce6907f3d8f24709c4b98db7091826";
    let r = change(bundle, Some(head), head, Some(head));
    assert_eq!(r["results"][0]["result"], "fail", "{r}");
    assert_eq!(fields(&r), (Some(json!(head)), Some(json!(head))));
    assert!(v3.is_valid(&r), "{r}");
    // A repository of loj-history/v1alpha2 (common-036), compared under
    // common/v1alpha3, with and without `base`.
    let bundle = "conformance/common/v1alpha3/valid/common-036/repo.bundle";
    let head = "89a83dbdaadb629db03799262fcbb8a54f07b5e3";
    let base = "4f6f40b545150e3521902578fde9bd0ad71a20e5";
    let r = change(bundle, Some(base), head, None);
    assert_eq!(fields(&r), (Some(json!(base)), None));
    assert!(v3.is_valid(&r), "{r}");
    let r = change(bundle, None, head, None);
    assert_eq!(r["target"]["commit"], head);
    assert_eq!(fields(&r), (None, None));
    // An unsuitable `base` fails CHG-03 of common/v1alpha3 before any commit
    // is compared, and is recorded as given (common-063).
    let bundle = "conformance/common/v1alpha3/invalid/common-063/repo.bundle";
    let missing = "a2ed8ceb395f9c145df709722967a79fdb8e7942";
    let r = change(
        bundle,
        Some(missing),
        "92c4da24ecce6907f3d8f24709c4b98db7091826",
        None,
    );
    assert_eq!(r["results"][0]["result"], "fail", "{r}");
    assert_eq!(fields(&r), (Some(json!(missing)), None));
    assert!(v3.is_valid(&r), "{r}");
}
