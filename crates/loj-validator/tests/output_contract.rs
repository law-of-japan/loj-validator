//! The JSON output contract of the next-specification CLI (docs/output-contract.md):
//! every `check --format json` output is one JSON value that is either a report
//! matching report.schema.json of the vendored loj-spec, or an error matching
//! schemas/check-error.schema.json, and its exit code agrees with it.
// Test helpers outside `#[test]` functions may unwrap: a failure fails the test.
#![allow(clippy::unwrap_used)]
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const SPEC: &str = "vendor/loj-spec";

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn types() -> [&'static str; 2] {
    [
        include_str!("../../../vendor/loj-spec/schemas/common/v1alpha3/types.schema.json"),
        include_str!("../../../vendor/loj-spec/schemas/common/v1alpha4/types.schema.json"),
    ]
}

fn report_schema(version: &str) -> jsonschema::Validator {
    let schema = match version {
        "v1alpha1" => {
            include_str!("../../../vendor/loj-spec/schemas/common/v1alpha1/report.schema.json")
        }
        "v1alpha2" => {
            include_str!("../../../vendor/loj-spec/schemas/common/v1alpha2/report.schema.json")
        }
        "v1alpha3" => {
            include_str!("../../../vendor/loj-spec/schemas/common/v1alpha3/report.schema.json")
        }
        "v1alpha4" => {
            include_str!("../../../vendor/loj-spec/schemas/common/v1alpha4/report.schema.json")
        }
        _ => panic!("unknown report schema {version}"),
    };
    law_semantic::common::validator(schema, &types())
}

fn error_schema() -> jsonschema::Validator {
    law_semantic::common::validator(
        include_str!("../../../schemas/check-error.schema.json"),
        &[],
    )
}

/// The report schema of the common version that a suite's inputs are read with
/// (the same choice as the conformance test of law-semantic).
fn suite_report_version(suite: &str) -> &'static str {
    match suite {
        "loj/v1alpha5" | "common/v1alpha4" | "loj-history/v1alpha3" => "v1alpha4",
        "loj/v1alpha4" | "common/v1alpha3" | "loj-collation/v1alpha1" | "loj-glyphs/v1alpha3" => {
            "v1alpha3"
        }
        "loj/v1alpha3" => "v1alpha2",
        _ => "v1alpha1",
    }
}

/// The exit code a report implies (VAL-04): 1 any fail; 3 any incomplete or
/// nothing passed; otherwise 0.
fn report_exit_code(report: &Value) -> i32 {
    let results: Vec<&str> = report["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["result"].as_str().unwrap())
        .collect();
    if results.contains(&"fail") {
        1
    } else if results.contains(&"incomplete") || !results.contains(&"pass") {
        3
    } else {
        0
    }
}

fn error_exit_code(kind: &str) -> i32 {
    if kind == "incomplete" {
        3
    } else {
        2
    }
}

/// Run the CLI with `--format=json`; return the exit code and the output parsed
/// as exactly one JSON value.
fn run(args: &[String]) -> Result<(i32, Value), String> {
    let output = Command::new(env!("CARGO_BIN_EXE_loj-validator"))
        .current_dir(workspace())
        .args(args)
        .arg("--format=json")
        .output()
        .map_err(|e| e.to_string())?;
    let code = output.status.code().ok_or("terminated by a signal")?;
    let text = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    let value = serde_json::from_str(&text).map_err(|e| format!("not one JSON value: {e}"))?;
    Ok((code, value))
}

/// The problems of one output against the contract, or none.
fn contract_problems(code: i32, value: &Value, suite_version: Option<&str>) -> Vec<String> {
    let mut problems = Vec::new();
    if value.get("error").is_some() {
        if !error_schema().is_valid(value) {
            problems.push(format!(
                "error does not match check-error.schema.json: {value}"
            ));
        } else if code != error_exit_code(value["error"]["kind"].as_str().unwrap()) {
            problems.push(format!("exit code {code} for {value}"));
        }
        return problems;
    }
    // The CLI processes every row of the CORE-05 table, so an input that fits
    // rows of several common versions (a history-only repository fits rows
    // 1, 3, 4, 5 and 11) is read with the newest (docs/conformance-levels.md). A
    // change check reported so records its range in `target` (VAL-03), which
    // only the report schemas from common/v1alpha3 on have: such a report is not one of
    // the suite's version.
    let v3_report = ["base", "legacyBoundary"]
        .iter()
        .any(|key| value["target"].get(*key).is_some());
    let suite_version = suite_version.filter(|_| !v3_report);
    for version in ["v1alpha3", "v1alpha4"].into_iter().chain(suite_version) {
        if let Some(e) = report_schema(version).iter_errors(value).next() {
            problems.push(format!(
                "report does not match common/{version}/report.schema.json: {e} at {}",
                e.instance_path()
            ));
        }
    }
    if problems.is_empty() {
        if value["results"].as_array().unwrap().is_empty() {
            problems.push("a report without results".into());
        } else if code != report_exit_code(value) {
            problems.push(format!("exit code {code} for results {}", value["results"]));
        }
    }
    problems
}

/// The checks a case is judged on: its expected results, and its own check.
fn check_args(case: &Value, expected: Option<&Value>) -> Vec<String> {
    let mut labels: Vec<String> = Vec::new();
    let results = expected.and_then(|e| e["results"].as_array());
    for r in results.into_iter().flatten().chain([case]) {
        let Some(check) = r["check"].as_str() else {
            continue;
        };
        let label = match r["category"].as_str() {
            Some(c) => format!("{check}/{c}"),
            None => check.to_owned(),
        };
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    labels.iter().map(|l| format!("--check={l}")).collect()
}

/// The command line of a conformance case: the same input as the case, read
/// by the CLI.
fn case_args(case: &Value, expected: Option<&Value>) -> Vec<String> {
    let input = &case["input"];
    let at = |key: &str| format!("{SPEC}/{}", input[key].as_str().unwrap());
    let mut args = vec!["check".to_owned()];
    match input["kind"].as_str().unwrap() {
        "package" | "repository" => args.push(at("path")),
        "registry" => {
            args.push(at("path"));
            args.push("--registration-space=loj".into());
        }
        "records" => {
            args.push(format!("--registry={}", at("registry")));
            for r in input["repositories"].as_array().unwrap() {
                args.push(format!("--repository={SPEC}/{}", r.as_str().unwrap()));
            }
            args.push("--registration-space=loj".into());
        }
        "change" => {
            args.push(at("bundle"));
            args.push(format!("--head={}", input["head"].as_str().unwrap()));
            for (key, option) in [
                ("base", "--base"),
                ("legacyBoundary", "--legacy-boundary"),
                ("repository", "--repository-kind"),
            ] {
                if let Some(v) = input[key].as_str() {
                    args.push(format!("{option}={v}"));
                }
            }
        }
        "reference" => {
            args.push(at("bundle"));
            args.push(format!("--registry={}", at("registry")));
            args.push(format!(
                "--reference={}",
                input["reference"].as_str().unwrap()
            ));
            args.push("--registration-space=loj".into());
        }
        other => panic!("unknown input kind: {other}"),
    }
    args.extend(check_args(case, expected));
    args
}

fn manifests(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            manifests(&path, out);
        } else if path.file_name().is_some_and(|n| n == "manifest.json") {
            out.push(path);
        }
    }
}

#[test]
fn every_conformance_case_output_follows_the_contract() {
    let root = workspace().join(SPEC);
    let mut runs: Vec<(String, &'static str, Vec<String>)> = Vec::new();
    let mut paths = Vec::new();
    manifests(&root.join("conformance"), &mut paths);
    for manifest in paths {
        let index = read_json(&manifest);
        // The v1alpha1 profile has its own output (docs/v1alpha1-implementation.md).
        let Some(suite) = index["suite"].as_str() else {
            continue;
        };
        let version = suite_report_version(suite);
        for case in index["cases"].as_array().unwrap() {
            let expected = case["expected"]
                .as_str()
                .map(|p| root.join(p))
                .filter(|p| p.is_file())
                .map(|p| read_json(&p));
            runs.push((
                format!("{suite} {}", case["id"]),
                version,
                case_args(case, expected.as_ref()),
            ));
        }
    }
    assert!(runs.len() > 900, "{} cases", runs.len());
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((id, version, args)) = runs.get(i) else {
                    break;
                };
                let problems = match run(args) {
                    // Each case is a valid command line: it must yield a report.
                    Ok((_, value)) if value.get("error").is_some() => {
                        vec![format!("no report: {value}")]
                    }
                    Ok((code, value)) => contract_problems(code, &value, Some(version)),
                    Err(e) => vec![e],
                };
                if !problems.is_empty() {
                    failures.lock().unwrap().push(format!(
                        "{id} ({}): {}",
                        args.join(" "),
                        problems.join("; ")
                    ));
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn errors_follow_the_contract() {
    let package = format!("{SPEC}/conformance/v1alpha2/valid/pkg-110");
    let repository = format!("{SPEC}/conformance/loj-history/v1alpha1/valid/hist-001/repo");
    let missing_dir =
        std::env::temp_dir().join(format!("loj-output-contract-errors-{}", std::process::id()));
    let unwritable = missing_dir.join("ast.json").to_string_lossy().into_owned();
    for (args, kind) in [
        (vec!["check".to_owned(), "--level=L9".into()], "usage"),
        (
            vec!["check".to_owned(), package.clone(), "--level=L9".into()],
            "usage",
        ),
        (
            vec!["check".to_owned(), package.clone(), "--unknown=x".into()],
            "usage",
        ),
        (
            vec![
                "check".to_owned(),
                repository,
                "--check=L3".into(),
                "--record=no-such-record".into(),
            ],
            "argument",
        ),
        (
            vec!["check".to_owned(), package, format!("--ast={unwritable}")],
            "output",
        ),
    ] {
        let (code, value) = run(&args).unwrap();
        assert_eq!(value["error"]["kind"], kind, "{args:?}: {value}");
        let problems = contract_problems(code, &value, None);
        assert!(problems.is_empty(), "{args:?}: {problems:?}");
    }
}

#[test]
fn the_contract_rejects_other_shapes() {
    // The legacy error shape and an error with an unknown kind are not errors
    // of the contract; a report must have results and agree with the exit code.
    let legacy = serde_json::json!({"status":"error","exit_code":2,"errors":[{"kind":"usage","message":"x"}]});
    assert!(!contract_problems(2, &legacy, None).is_empty());
    let unknown = serde_json::json!({"error":{"kind":"other","message":"x"}});
    assert!(!contract_problems(2, &unknown, None).is_empty());
    let incomplete = serde_json::json!({"error":{"kind":"incomplete","message":"x"}});
    assert!(contract_problems(3, &incomplete, None).is_empty());
    assert!(!contract_problems(2, &incomplete, None).is_empty());
    let report = |result: &str| {
        serde_json::json!({"target":{"repository":"","commit":""},
            "results":[{"check":"L0","result":result}],"diagnostics":[]})
    };
    assert!(contract_problems(0, &report("pass"), Some("v1alpha1")).is_empty());
    assert!(!contract_problems(0, &report("notApplicable"), Some("v1alpha1")).is_empty());
    assert!(contract_problems(3, &report("notApplicable"), Some("v1alpha1")).is_empty());
    assert!(!contract_problems(1, &report("incomplete"), None).is_empty());
    let empty =
        serde_json::json!({"target":{"repository":"","commit":""},"results":[],"diagnostics":[]});
    assert!(!contract_problems(3, &empty, None).is_empty());
}
