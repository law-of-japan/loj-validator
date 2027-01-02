//! `loj-validator check` for the next specification (loj/v1alpha2 to loj/v1alpha5 and the
//! loj-history, loj-glyphs, loj-registry, loj-rebuild kinds). A report follows the
//! `report.schema.json` of the common version its input is read with (docs/output-contract.md).
use law_semantic::checks::{run_with_fetch, Input, RepositoryKind};
use law_semantic::common::{Check, Report};
use std::path::PathBuf;

pub const USAGE: &str =
    "next specification (loj/v1alpha2 to loj/v1alpha5 and history, glyphs, registry, rebuild):
  loj-validator check PATH [--level L0|L1|L2|L3|L4]... [--category NAME]... [--check NAME]...
                     [--format json|text] [--ast FILE] [--registration-space SPACE] [--record ID]
  loj-validator check --registry DIR --repository DIR... [--level L4] [--category NAME]...
  loj-validator check BUNDLE [--repository-kind law|registry] [--base COMMIT] --head COMMIT
                     [--legacy-boundary COMMIT]     (change check, CHG-02..09)
  loj-validator check BUNDLE --registry DIR --reference REF     (reference resolution)

  PATH is law.yaml or its directory (package), a law repository (history.yaml),
  or a registry (records/). Categories: historyStructure, evidence (L3);
  relationResolution, relationConsistency, timeConsistency, displayConsistency (L4).
  The default repository kind for change checks is law.
  Without --base, the change check covers every commit reachable from --head,
  from the first commit (the commit without a parent) on. A --base that is not
  in the bundle, is --head or is not an ancestor of --head fails CHG-07.
  --legacy-boundary COMMIT is the parent of the first commit of a canonical
  branch started on a legacy repository commit: it and its ancestors are not
  checked, and its children are checked as first commits. It is never inferred;
  one that is not an ancestor of --head (or is given for a registry) fails CHG-03.
  A change report of common/v1alpha3 or later records the given --base and
  --legacy-boundary as target.base and target.legacyBoundary (VAL-03).
  --registration-space SPACE supplies the registry space ([a-z][a-z0-9-]*);
  no default is inferred from space.yaml. --record ID selects a repository/records report.
  --ast is package-only; --registration-space requires a registry input.
  Checks: L0, L1, L2 (package of loj/v1alpha3 or later, or law repository of common/v1alpha3 or later), L3[/category], L4[/category], registry, rebuild, change, reference.
  rebuild reads loj-rebuild/v1alpha1 and loj-rebuild/v1alpha2. A migration commit is
  checked by common/v1alpha3 or v1alpha4 (packages of loj/v1alpha2 or loj/v1alpha3
  to loj/v1alpha4, or of loj/v1alpha4 to loj/v1alpha5).
  Select --check L4/clauseReference explicitly for loj/v1alpha4 or later (clauseReferences).
  Select --check L3/sourceMatch for collation.yaml and artifacts/<sha256>.bin.
  --artifact-base HTTPS_URL enables fetching missing artifacts with curl (default offline).
  sourceMatch reports nodes, matched, confirmed and networkUsed. Differences appear in diagnostics.
  Defaults exclude L2, sourceMatch and clauseReference.
  Unix CLI: SIGINT/SIGTERM stop git groups and clean temporary directories, then
  exit 3; JSON reports error.kind=incomplete. Other checks stop at per-file,
  revision, record, commit and Markdown token checkpoints; a single parse,
  hash or blocked filesystem call finishes first.
  Signals after result completion do not change output; repeated signals do not
  force exit. SIGKILL/abort/host failure cannot guarantee cleanup.";

/// The JSON output of a next-specification check that ends without a report:
/// `{"error":{"kind","message"}}` (schemas/check-error.schema.json). `kind`
/// is one of `usage`, `argument`, `output`, `internal` (exit code 2) or
/// `incomplete` (exit code 3).
#[must_use]
pub fn error_json(kind: &str, message: &str) -> String {
    serde_json::json!({"error": {"kind": kind, "message": message}}).to_string()
}

pub struct Args {
    pub input: Input,
    pub checks: Vec<Check>,
    pub json: bool,
    pub ast: Option<PathBuf>,
    pub registration_space: Option<String>,
    pub record: Option<String>,
    pub artifact_base: Option<String>,
}

/// Read the arguments of a next-specification check.
///
/// # Errors
///
/// An option is unknown, repeated, lacks its value or contradicts another
/// one, or no input is given. The message is shown with the usage (exit
/// code 2).
pub fn parse(args: &[String]) -> Result<Args, String> {
    let mut path = None;
    let mut levels = Vec::new();
    let mut categories: Vec<String> = Vec::new();
    let mut named = Vec::new();
    let mut registry = None;
    let mut repository_kind = None;
    let mut registration_space = None;
    let mut record = None;
    let mut artifact_base = None;
    let mut repositories = Vec::new();
    let (mut base, mut head, mut reference) = (None, None, None);
    let mut legacy_boundary = None;
    let mut json = false;
    let mut ast = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (arg.as_str(), None),
        };
        if !name.starts_with("--") {
            if path.replace(PathBuf::from(arg)).is_some() {
                return Err(format!("unexpected argument: {arg}"));
            }
            continue;
        }
        let value = match inline {
            Some(v) => v,
            None => rest
                .next()
                .cloned()
                .ok_or_else(|| format!("{name} requires a value"))?,
        };
        let once = |slot: &mut Option<String>, v: String| {
            if slot.replace(v).is_some() {
                Err(format!("{name} given more than once"))
            } else {
                Ok(())
            }
        };
        match name {
            "--level" => levels.extend(value.split(',').map(str::to_owned)),
            "--category" => categories.extend(value.split(',').map(str::to_owned)),
            "--check" => named.extend(value.split(',').map(str::to_owned)),
            "--artifact-base" => once(&mut artifact_base, value)?,
            "--registry" => once(&mut registry, value)?,
            "--record" => once(&mut record, value)?,
            "--registration-space" => once(&mut registration_space, value)?,
            "--repository" => repositories.push(PathBuf::from(value)),
            "--repository-kind" => once(&mut repository_kind, value)?,
            "--base" => once(&mut base, value)?,
            "--head" => once(&mut head, value)?,
            "--legacy-boundary" => once(&mut legacy_boundary, value)?,
            "--reference" => once(&mut reference, value)?,
            "--format" => match value.as_str() {
                "json" => json = true,
                "text" => json = false,
                _ => return Err(format!("unsupported format: {value}")),
            },
            "--ast" => {
                if ast.replace(PathBuf::from(value)).is_some() {
                    return Err("--ast given more than once".into());
                }
            }
            _ => return Err(format!("unknown option: {name}")),
        }
    }
    if registration_space
        .as_deref()
        .is_some_and(|s| !law_semantic::common::valid_registration_space(s))
    {
        return Err("--registration-space must match [a-z][a-z0-9-]*".into());
    }
    if repository_kind.is_some() && head.is_none() {
        return Err("--repository-kind requires a change check".into());
    }
    if legacy_boundary.is_some() && head.is_none() {
        return Err("--legacy-boundary requires a change check".into());
    }
    let input = match (path, registry, base, head, reference) {
        (Some(bundle), None, base, Some(head), None) if repositories.is_empty() => Input::Change {
            bundle,
            base,
            head,
            legacy_boundary,
            repository: match repository_kind.as_deref() {
                None | Some("law") => RepositoryKind::Law,
                Some("registry") => RepositoryKind::Registry,
                _ => return Err("--repository-kind must be law or registry".into()),
            },
        },
        (Some(bundle), Some(registry), None, None, Some(reference)) if repositories.is_empty() => {
            Input::Reference {
                bundle: bundle.clone(),
                registry: registry.into(),
                reference,
            }
        }
        (None, Some(registry), None, None, None) if !repositories.is_empty() => Input::Records {
            registry: registry.into(),
            repositories,
        },
        (Some(p), None, None, None, None) if repositories.is_empty() => Input::detect(&p),
        (None, None, None, None, None) => return Err("missing input path".into()),
        _ => return Err("inconsistent input options (see usage)".into()),
    };
    if registration_space.is_some()
        && !matches!(
            &input,
            Input::Registry(_) | Input::Records { .. } | Input::Reference { .. }
        )
    {
        return Err("--registration-space requires a registry input".into());
    }
    if record.is_some() && !matches!(&input, Input::Repository(_) | Input::Records { .. }) {
        return Err("--record requires a repository or records input".into());
    }
    if ast.is_some() && !matches!(&input, Input::Package(_)) {
        return Err("--ast requires a package input".into());
    }
    let mut checks = Vec::new();
    for l in &levels {
        if !matches!(l.as_str(), "L0" | "L1" | "L2" | "L3" | "L4") {
            return Err(format!("unknown level: {l}"));
        }
    }
    for n in levels.iter().chain(&named) {
        for c in Check::parse(n)? {
            if !checks.contains(&c) {
                checks.push(c);
            }
        }
    }
    if !categories.is_empty() {
        let mut picked = Vec::new();
        for k in &categories {
            let found: Vec<Check> = ["L3", "L4"]
                .iter()
                .filter_map(|l| Check::parse(&format!("{l}/{k}")).ok())
                .flatten()
                .collect();
            if found.is_empty() {
                return Err(Check::parse(&format!("L3/{k}"))
                    .and_then(|_| Check::parse(&format!("L4/{k}")))
                    .err()
                    .unwrap_or_else(|| format!("unknown category: {k}")));
            }
            picked.extend(found);
        }
        // A category narrows its level; other selected checks stay.
        checks.retain(|c| c.category.is_none());
        for c in picked {
            if !checks.contains(&c) {
                checks.push(c);
            }
        }
    }
    if checks.is_empty() {
        checks = input.default_checks();
    }
    if let Some(base) = &artifact_base {
        if !matches!(input, Input::Repository(_))
            || !checks.contains(&Check::SOURCE_MATCH)
            || !valid_base(base)
        {
            return Err("--artifact-base requires an HTTPS directory URL and L3/sourceMatch on a repository".into());
        }
    }
    Ok(Args {
        artifact_base,
        input,
        checks,
        json,
        ast,
        registration_space,
        record,
    })
}

/// Run and render. Returns the output text and the exit code.
#[must_use]
pub fn execute(args: &Args) -> (String, i32) {
    let report: Report = if let (Some(out), Input::Package(p)) = (&args.ast, &args.input) {
        let r = law_semantic::checks::run_package(p, &args.checks);
        if let Some(ast) = &r.ast {
            if let Err(e) = std::fs::write(
                out,
                serde_json::to_vec_pretty(ast).expect("a JSON value serializes"),
            ) {
                return (
                    if args.json {
                        error_json("output", &format!("cannot write AST: {e}"))
                    } else {
                        format!("error: cannot write AST: {e}")
                    },
                    2,
                );
            }
        }
        r.report
    } else {
        let mut fetch =
            |hex: &str, limit| fetch_artifact(args.artifact_base.as_deref()?, hex, limit);
        run_with_fetch(
            &args.input,
            &args.checks,
            args.registration_space.as_deref(),
            if args.artifact_base.is_some() {
                Some(&mut fetch)
            } else {
                None
            },
        )
    };
    let report = if let Some(id) = &args.record {
        match report.records.iter().find(|(record, _)| record == id) {
            Some((_, record)) => record.clone(),
            None => {
                return (
                    if args.json {
                        error_json(
                            "argument",
                            &format!("Record {id} is not among the checked inputs"),
                        )
                    } else {
                        format!("Record {id} is not among the checked inputs")
                    },
                    2,
                )
            }
        }
    } else {
        report
    };
    let code = report.exit_code();
    if args.json {
        return (
            serde_json::to_string_pretty(&report.to_json()).expect("a JSON value serializes"),
            code,
        );
    }
    let mut s = String::new();
    // VAL-03: the range a change check recorded (reports of common/v1alpha3 or later).
    let range: Vec<String> = ["base", "legacyBoundary"]
        .iter()
        .filter_map(|k| Some(format!("{k} {}", report.target.get(*k)?.as_str()?)))
        .collect();
    if !range.is_empty() {
        s.push_str(&format!(
            "target: commit {} ({})\n",
            report
                .target
                .get("commit")
                .and_then(|c| c.as_str())
                .unwrap_or(""),
            range.join(", ")
        ));
    }
    for (c, r) in &report.results {
        s.push_str(&format!("{}: {}\n", c.label(), r.as_str()));
    }
    for d in &report.diagnostics {
        let at = d.location.as_ref().map_or(String::new(), |l| {
            match (l["start"].as_u64(), l["end"].as_u64()) {
                (Some(a), Some(b)) => format!(" {} [{a}..{b}]", l["path"].as_str().unwrap_or("")),
                _ => format!(" {}", l["file"].as_str().unwrap_or("")),
            }
        });
        let revision = d
            .revision
            .as_ref()
            .map_or(String::new(), |id| format!(" revision {id}"));
        s.push_str(&format!(
            "{} {} ({}){revision}{at}: {}\n",
            d.class, d.rule, d.schema_version, d.message
        ));
    }
    if let Some(m) = &report.source_match {
        s.push_str(&format!(
            "sourceMatch matched={} confirmed={} networkUsed={}\n",
            m["matched"], m["confirmed"], m["networkUsed"]
        ));
        for node in m["nodes"].as_array().into_iter().flatten() {
            s.push_str(&format!("{node}\n"));
        }
    }
    for entry in &report.clause_references {
        s.push_str(&format!(
            "{} lojxref:{} from {}\n",
            entry["result"].as_str().unwrap_or_default(),
            entry["target"].as_str().unwrap_or_default(),
            entry["from"]
        ));
    }
    for entry in &report.node_references {
        if entry["result"] != "resolved" {
            let from = entry.get("from").map_or(String::new(), |f| {
                format!(
                    " from {} offset {} length {}",
                    f["node"], f["offset"], f["length"]
                )
            });
            let revision = entry["revision"]
                .as_str()
                .map_or(String::new(), |id| format!(" in revision {id}"));
            s.push_str(&format!(
                "{} lojref:{}{from}{revision}\n",
                entry["result"].as_str().unwrap_or_default(),
                entry["target"].as_str().unwrap_or_default()
            ));
        }
    }
    (s, code)
}

fn valid_base(base: &str) -> bool {
    let Some(rest) = base.strip_prefix("https://") else {
        return false;
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._~-".contains(&b))
        && !path.split('/').any(|p| matches!(p, "." | ".."))
}

// The origin comes exclusively from the caller. Never follow metadata URIs,
// redirects or curl configuration. Bound stdout independently of Content-Length.
fn fetch_artifact(base: &str, hex: &str, limit: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new("curl");
    cmd.env_clear();
    for key in ["PATH", "SystemRoot"] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    let mut child = cmd
        .args([
            "-q",
            "--proto",
            "=https",
            "--globoff",
            "--fail",
            "--silent",
            "--max-time",
            "20",
            "--write-out",
            "%{http_code}",
            "--max-filesize",
        ])
        .arg(limit.to_string())
        .arg(format!("{}/{hex}.bin", base.trim_end_matches('/')))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut bytes = Vec::new();
    let read = child.stdout.take()?.take(limit + 4).read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > limit + 3 {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    if !child.wait().ok()?.success() {
        return None;
    }
    response_body(bytes)
}

fn response_body(mut output: Vec<u8>) -> Option<Vec<u8>> {
    let size = output.len().checked_sub(3)?;
    if !matches!(&output[size..], [b'2', b'0'..=b'9', b'0'..=b'9']) {
        return None;
    }
    output.truncate(size);
    Some(output)
}

#[test]
fn only_successful_http_responses_are_artifacts() {
    assert_eq!(response_body(vec![0, 255, 50, 48, 48]), Some(vec![0, 255]));
    for bytes in ["", "x", "redirect302", "error500", "000", "200301"] {
        assert_eq!(response_body(bytes.as_bytes().to_vec()), None);
    }
}
