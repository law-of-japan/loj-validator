// Test helpers outside `#[test]` functions may unwrap, and offsets read
// back from JSON are cast for slicing: a failure here fails the test.
#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]
use serde_json::Value;
use std::{path::Path, process::Command};

fn run(args: &[&str]) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_loj-validator"))
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .args(args)
        .output()
        .unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
    )
}

fn json(args: &[&str]) -> (i32, Value) {
    let mut a = args.to_vec();
    a.push("--format=json");
    let (code, out) = run(&a);
    (code, serde_json::from_str(&out).unwrap())
}

#[test]
fn repository_l2_alone_is_not_a_pass() {
    let repo = "vendor/loj-spec/conformance/loj-history/v1alpha1/valid/hist-001/repo";
    let (code, r) = json(&["check", repo, "--level=L2"]);
    assert_eq!(code, 3);
    assert_eq!(r["results"][0]["result"], "notApplicable");
}

#[test]
fn package_l2_reports_only_the_selected_level() {
    for (case, expected, status) in [
        ("valid/pkg-008", 0, "resolved"),
        ("invalid/pkg-025", 1, "error"),
        ("invalid/pkg-026", 3, "undetermined"),
    ] {
        let path = format!("vendor/loj-spec/conformance/v1alpha3/{case}");
        let (code, r) = json(&["check", &path, "--level=L2"]);
        assert_eq!(code, expected, "{r}");
        assert_eq!(r["results"].as_array().unwrap().len(), 1);
        assert_eq!(r["results"][0]["check"], "L2");
        let first = &r["nodeReferences"][0];
        assert_eq!(first["result"], status);
        assert_eq!(first.get("from").is_some(), expected == 0);
    }
    let (code, r) = json(&[
        "check",
        "vendor/loj-spec/conformance/v1alpha2/invalid/pkg-026",
        "--level=L2",
    ]);
    assert_eq!(code, 3);
    assert_eq!(r["results"][0]["result"], "incomplete");
    assert!(r.get("nodeReferences").is_none());
}

const PKG: &str = "vendor/loj-spec/conformance/v1alpha2/valid/pkg-110";

#[test]
fn package_report_has_the_report_schema_shape() {
    let (code, r) = json(&["check", PKG]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["results"][0]["check"], "L0");
    assert_eq!(r["results"][1]["check"], "L1");
    assert_eq!(r["results"][1]["result"], "pass");
    assert!(r["diagnostics"].as_array().unwrap().is_empty());
    let schema: Value = serde_json::from_str(include_str!(
        "../../../vendor/loj-spec/schemas/common/v1alpha1/report.schema.json"
    ))
    .unwrap();
    assert!(jsonschema::is_valid(&schema, &r));
    let (code, r) = json(&["check", &format!("{PKG}/law.yaml"), "--level", "L0"]);
    assert_eq!(code, 0);
    assert_eq!(r["results"].as_array().unwrap().len(), 1);
}

#[test]
fn failures_incomplete_and_reserved_checks() {
    let (code, r) = json(&[
        "check",
        "vendor/loj-spec/conformance/v1alpha2/invalid/pkg-118",
        "--level=L1",
    ]);
    assert_eq!(code, 1);
    assert_eq!(r["results"][0]["result"], "fail");
    assert!(r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["rule"] == "TABLE-03" && d["schemaVersion"] == "loj/v1alpha2"));
    // A loj/v1alpha1 package is not read as loj/v1alpha2 (VAL-04).
    let (code, r) = json(&[
        "check",
        "vendor/loj-spec/conformance/v1alpha2/invalid/pkg-124",
    ]);
    assert_eq!(code, 3);
    assert_eq!(r["results"][0]["result"], "incomplete");
    for reserved in ["--check=L3/unknown", "--category=unknown"] {
        let (code, _) = run(&["check", PKG, reserved]);
        assert_eq!(code, 2, "{reserved}");
    }
    // A category selection on a package is reported, not silently passed.
    let (code, r) = json(&["check", PKG, "--category=evidence"]);
    assert_eq!(code, 3);
    assert_eq!(r["results"][0]["result"], "notApplicable");
}

#[test]
fn clause_reports_keep_record_and_warning_without_assuming_a_space() {
    let root = "vendor/loj-spec/conformance/common/v1alpha3/valid/common-002";
    let check = |registry: &str| {
        json(&[
            "check",
            "--registry",
            registry,
            "--repository",
            &format!("{root}/source"),
            "--repository",
            &format!("{root}/target"),
            "--category=clauseReference",
            "--record=8ab2m4d9cd",
        ])
    };
    let (code, r) = check(&format!("{root}/registry"));
    assert_eq!(code, 0, "{r}");
    assert!(r["clauseReferences"][0]["from"].get("space").is_none());
    assert_eq!(r["clauseReferences"][0]["result"], "resolved");
    assert_eq!(r["diagnostics"][0]["class"], "warning");
    let (code, r) = check(&format!("{root}/missing"));
    assert_eq!(code, 3, "{r}");
    assert_eq!(r["clauseReferences"][0]["result"], "unavailable");
}

#[test]
fn repository_registry_and_records() {
    let base = "vendor/loj-spec/conformance";
    let (code, r) = json(&[
        "check",
        &format!("{base}/loj-history/v1alpha1/valid/hist-001/repo"),
        "--level=L3",
    ]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["results"].as_array().unwrap().len(), 2);
    let (code, r) = json(&[
        "check",
        &format!("{base}/loj-glyphs/v1alpha1/invalid/glyph-009/repo"),
        "--level=L1",
        "--category=evidence",
    ]);
    assert_eq!(code, 1, "{r}");
    let (code, r) = json(&[
        "check",
        &format!("{base}/loj-registry/v1alpha1/invalid/reg-003/registry"),
    ]);
    assert_eq!(code, 1);
    assert_eq!(r["results"][0]["check"], "registry");
    let (code, r) = json(&[
        "check",
        &format!("--registry={base}/loj-registry/v1alpha1/valid/reg-001/registry"),
        &format!("--repository={base}/loj-history/v1alpha1/valid/hist-004/repo"),
        "--category=timeConsistency",
        "--registration-space=loj",
    ]);
    assert_eq!(code, 3, "{r}");
    assert_eq!(r["references"][0]["result"], "notFetched");
}

#[test]
fn change_and_reference() {
    let c = "vendor/loj-spec/conformance/common/v1alpha1";
    let manifest: Value = serde_json::from_str(include_str!(
        "../../../vendor/loj-spec/conformance/common/v1alpha1/manifest.json"
    ))
    .unwrap();
    let case = manifest["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "common-006")
        .unwrap();
    let (code, r) = json(&[
        "check",
        &format!("{c}/invalid/common-006/repo.bundle"),
        &format!("--base={}", case["input"]["base"].as_str().unwrap()),
        &format!("--head={}", case["input"]["head"].as_str().unwrap()),
    ]);
    assert_eq!(code, 1, "{r}");
    assert_eq!(r["results"][0]["check"], "change");
    // Without --base, the history is checked from the first commit (common-059).
    let head = |id: &str| {
        let case = manifest["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap();
        assert!(case["input"].get("base").is_none());
        format!("--head={}", case["input"]["head"].as_str().unwrap())
    };
    let (code, r) = json(&[
        "check",
        &format!("{c}/valid/common-004/repo.bundle"),
        &head("common-059"),
    ]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["results"][0]["result"], "pass");
    let (code, r) = json(&[
        "check",
        &format!("{c}/invalid/common-060/repo.bundle"),
        &head("common-060"),
    ]);
    assert_eq!(code, 1, "{r}");
    assert_eq!(r["diagnostics"][0]["rule"], "CHG-03");
    // A README-only root still uses the explicitly selected repository layout.
    for (layout, expected_code) in [("registry", 0), ("law", 1), ("unknown", 2)] {
        let (code, report) = json(&[
            "check",
            &format!("{c}/valid/common-064/repo.bundle"),
            &head("common-064"),
            &format!("--repository-kind={layout}"),
        ]);
        assert_eq!(code, expected_code, "{report}");
    }
    let (code, report) = json(&[
        "check",
        &format!("{c}/valid/common-064/repo.bundle"),
        "--repository-kind=registry",
    ]);
    assert_eq!(code, 2, "{report}");
    assert_eq!(report["error"]["kind"], "usage");
    // --base alone is still not an input; the error is one JSON object.
    let (code, r) = json(&[
        "check",
        &format!("{c}/valid/common-004/repo.bundle"),
        "--base=HEAD",
    ]);
    assert_eq!(code, 2, "{r}");
    assert_eq!(r["error"]["kind"], "usage", "{r}");
    // --legacy-boundary excludes the legacy commits (common-065, common-067).
    let legacy = manifest["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "common-065")
        .unwrap();
    let bundle = format!("{c}/valid/common-065/repo.bundle");
    let legacy_head = format!("--head={}", legacy["input"]["head"].as_str().unwrap());
    let boundary = format!(
        "--legacy-boundary={}",
        legacy["input"]["legacyBoundary"].as_str().unwrap()
    );
    let (code, r) = json(&["check", &bundle, &legacy_head, &boundary]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["results"][0]["result"], "pass");
    let (code, r) = json(&["check", &bundle, &legacy_head]);
    assert_eq!(code, 1, "{r}");
    // A boundary given for a registry fails CHG-03; one without a change check
    // or given twice is a usage error.
    let (code, r) = json(&[
        "check",
        &bundle,
        &legacy_head,
        &boundary,
        "--repository-kind=registry",
    ]);
    assert_eq!(code, 1, "{r}");
    assert_eq!(r["diagnostics"][0]["rule"], "CHG-03", "{r}");
    for args in [
        vec!["check", bundle.as_str(), boundary.as_str()],
        vec![
            "check",
            bundle.as_str(),
            legacy_head.as_str(),
            boundary.as_str(),
            boundary.as_str(),
        ],
    ] {
        let (code, r) = json(&args);
        assert_eq!(code, 2, "{r}");
        assert_eq!(r["error"]["kind"], "usage", "{r}");
    }
    let (code, r) = json(&[
        "check",
        &format!("{c}/valid/common-004/repo.bundle"),
        &format!("--registry={c}/valid/common-008/registry"),
        "--reference=loj:loj/20990101-act-1/b7k2m9qd",
        "--registration-space=loj",
    ]);
    assert_eq!(code, 0, "{r}");
    assert!(r["resolution"]["commit"]
        .as_str()
        .is_some_and(|c| c.len() == 40));
}

/// VAL-03: a change check of common/v1alpha3 shows the `base` and legacy
/// boundary it recorded, in JSON and in text; one of common/v1alpha1 has
/// neither.
#[test]
fn change_reports_show_the_recorded_range() {
    let c = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../vendor/loj-spec/conformance/common"
    );
    let head = "92c4da24ecce6907f3d8f24709c4b98db7091826";
    let bundle = format!("{c}/v1alpha3/invalid/common-065/repo.bundle");
    let args = [
        "check".to_owned(),
        bundle,
        format!("--head={head}"),
        format!("--base={head}"),
        format!("--legacy-boundary={head}"),
    ];
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (code, r) = json(&args);
    assert_eq!(code, 1, "{r}");
    assert_eq!(r["target"]["commit"], head);
    assert_eq!(r["target"]["base"], head);
    assert_eq!(r["target"]["legacyBoundary"], head);
    let (code, text) = run(&args);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.starts_with(&format!(
            "target: commit {head} (base {head}, legacyBoundary {head})\n"
        )),
        "{text}"
    );
    let head = "70a843cb063993a7119820ea1504689dca39c49b";
    let args = [
        "check".to_owned(),
        format!("{c}/v1alpha1/valid/common-065/repo.bundle"),
        format!("--head={head}"),
        "--legacy-boundary=106dac1ef387d3ac814f2e858975588c915fdc03".to_owned(),
    ];
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (code, r) = json(&args);
    assert_eq!(code, 0, "{r}");
    assert!(r["target"].get("legacyBoundary").is_none(), "{r}");
    let (_, text) = run(&args);
    assert!(!text.contains("target:"), "{text}");
}

#[test]
fn registration_space_and_record_selection_are_explicit_cli_inputs() {
    for arg in [
        "--registration-space=",
        "--registration-space=Upper",
        "--registration-space=a/b",
        "--registration-space=alpha",
        "--record=synthetic",
    ] {
        let (code, r) = json(&["check", PKG, arg]);
        assert_eq!(code, 2, "{r}");
    }
    let repo = "vendor/loj-spec/conformance/loj-history/v1alpha1/valid/hist-001/repo";
    let (code, r) = json(&["check", repo, "--level=L3", "--record=19480720-law-178"]);
    assert_eq!(code, 0, "{r}");
    assert!(r.get("records").is_none());
    assert_eq!(r["target"]["commit"], "");
    let (code, _) = json(&["check", repo, "--record=missing"]);
    assert_eq!(code, 2);
    let base = "vendor/loj-spec/conformance/common/v1alpha1/valid/common-008";
    let (code, r) = json(&[
        "check",
        "missing.bundle",
        &format!("--registry={base}/registry"),
        "--reference=loj:loj/20990101-act-1/b7k2m9qd",
    ]);
    assert_eq!(code, 3, "{r}");
    assert_eq!(r["resolution"]["result"], "notFetched");
}

#[test]
fn ast_output_preserves_package_report_and_reports_write_errors() {
    let path = std::env::temp_dir().join(format!("loj-package-ast-{}.json", std::process::id()));
    for selection in [
        &["check", PKG][..],
        &["check", PKG, "--level=L1", "--category=evidence"],
    ] {
        let mut with_ast = selection.to_vec();
        with_ast.extend(["--ast", path.to_str().unwrap()]);
        let result = json(&with_ast);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(result, json(selection));
        assert!(serde_json::from_slice::<Value>(&bytes).unwrap().is_object());
    }

    let (code, report) = json(&["check", PKG, "--ast", PKG]);
    assert_eq!(code, 2);
    assert_eq!(report["error"]["kind"], "output");
}

/// CORE-05 / VAL-04: a repository with a rebuild report read with
/// loj/v1alpha3 packages fits no combination: exit code 3, not 0 or 1.
#[test]
fn an_unlisted_version_combination_is_incomplete() {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &target);
            } else if entry.file_name() == "law.yaml" {
                let text = std::fs::read_to_string(entry.path()).unwrap();
                std::fs::write(target, text.replace("loj/v1alpha2", "loj/v1alpha3")).unwrap();
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = std::env::temp_dir().join(format!("loj-cli-combination-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy(
        &root.join("vendor/loj-spec/conformance/loj-history/v1alpha1/valid/hist-001/repo"),
        &dir,
    );
    let (code, r) = json(&["check", dir.to_str().unwrap()]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(code, 3, "{r}");
    let results = r["results"].as_array().unwrap();
    for item in results {
        let expected = if matches!(item["check"].as_str(), Some("L0" | "L1")) {
            "pass"
        } else {
            "incomplete"
        };
        assert_eq!(item["result"], expected, "{item}");
    }
    assert!(r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .all(|d| d["rule"] == "CORE-05" && d["class"] == "undetermined"));
}

#[test]
fn explicit_source_match_offline_and_invalid_origins() {
    let repo = "vendor/loj-spec/conformance/loj-collation/v1alpha1/valid/coll-018/repo";
    let (code, r) = json(&[
        "check",
        repo,
        "--category=sourceMatch",
        "--record=8ab2m4d9cd",
        "--artifact-base=https://example.invalid/store",
    ]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["sourceMatch"]["networkUsed"], false);
    assert_eq!(r["sourceMatch"]["matched"], 3);
    for base in [
        "http://example.invalid",
        "https://",
        "https://user@example.invalid",
        "https://example.invalid/?a",
    ] {
        assert_eq!(
            json(&[
                "check",
                repo,
                "--check=L3/sourceMatch",
                "--artifact-base",
                base
            ])
            .0,
            2
        );
    }
}

/// VAL-04: a law repository without its history.yaml is still one, so the
/// reason is HIST-01 and not a missing law.yaml.
#[test]
fn a_directory_of_versions_is_a_law_repository_without_its_history() {
    let repo = "vendor/loj-spec/conformance/common/v1alpha3/invalid/common-094/repo";
    let (code, r) = json(&["check", repo, "--level=L0"]);
    assert_eq!(code, 3);
    assert_eq!(r["results"][0]["result"], "incomplete");
    let rules: Vec<_> = r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| &d["rule"])
        .collect();
    assert_eq!(rules, ["HIST-01"]);
}

#[test]
fn text_output_names_the_revision_of_a_reference() {
    let repo = "vendor/loj-spec/conformance/common/v1alpha3/invalid/common-102/repo";
    let (code, out) = run(&["check", repo, "--level=L2"]);
    assert_eq!(code, 1);
    assert!(out.contains("in revision zwgmz1rt"), "{out}");
}

#[test]
fn text_output_names_the_revision_of_a_package_diagnostic() {
    let repo = "vendor/loj-spec/conformance/common/v1alpha3/invalid/common-111/repo";
    let (code, out) = run(&["check", repo, "--level=L0"]);
    assert_eq!(code, 1);
    assert!(
        out.contains("error MAN-01 (loj/v1alpha4) revision zwgmz1rt law.yaml ["),
        "{out}"
    );
}
