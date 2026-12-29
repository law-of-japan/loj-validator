use super::*;
use serde_json::json;
fn inspect(kind: &str, before: &Snapshot, after: &Snapshot) -> Findings {
    let mut f = Findings::default();
    let change = Change {
        initial: false,
        commit: "c",
        at: "c",
        kind,
        declared: &["b7k2m9qd".into()],
        reviewed: false,
        common: COMMON,
    };
    check(&change, before, after, &mut f);
    f
}
fn snapshot(history: Value) -> Snapshot<'static> {
    Snapshot {
        history: Some(history),
        ..Snapshot::default()
    }
}
/// Declares the packages of `b7k2m9qd` and `c7k2m9qd`, each listing `main.md`.
fn with_packages(mut s: Snapshot<'static>) -> Snapshot<'static> {
    for id in ["b7k2m9qd", "c7k2m9qd"] {
        let manifest = format!("versions/{id}/law.yaml");
        s.packages.insert(id.into(), manifest.clone());
        s.documents
            .insert(manifest, json!({"documents": [{"path": "main.md"}]}));
    }
    s
}
#[test]
fn revision_add_after_a_root_without_history_cannot_introduce_top_level_metadata() {
    let after = snapshot(json!({
        "schemaVersion": "loj-history/v1alpha1",
        "record": "20990101-act-1",
        "revisions": [{"id": "b7k2m9qd", "text": {"status": "absent"}}]
    }));
    let f = inspect("revisionAdd", &Snapshot::default(), &after);
    assert!(f
        .items
        .iter()
        .any(|(_, d)| d.rule == "CHG-02" && d.message == "unrelated history metadata changed"));
}

#[test]
fn revision_add_reports_a_missing_base_as_a_change_violation() {
    let after = snapshot(json!({"revisions":[{"id":"a","basedOn":"missing"}]}));
    let f = inspect("revisionAdd", &Snapshot::default(), &after);
    assert!(f
        .items
        .iter()
        .any(|(_, d)| d.rule == "CHG-02" && d.message.contains("basedOn missing")));
}

#[test]
fn retired_id_reuse_compares_multiplicities() {
    let change = Change {
        initial: false,
        commit: "c",
        at: "c",
        kind: "revisionFix",
        declared: &[],
        reviewed: false,
        common: COMMON,
    };
    for status in ["retracted", "merged", "split"] {
        let retired = json!({"id":"a","status":status});
        let restored = json!({"id":"a","status":"active","text":{"status":"absent"}});
        let old = json!({"revisions":[retired]});
        let single = json!({"revisions":[restored]});
        let duplicate = json!({"revisions":[restored,retired]});
        for (before, after, expected) in [
            (&old, &single, false),
            (&old, &duplicate, true),
            (&duplicate, &duplicate, false),
        ] {
            let mut f = Findings::default();
            retired_id_reuse(&change, before, after, &mut f);
            assert_eq!(f.items.iter().any(|(_, d)| d.rule == "REV-01"), expected);
        }
    }
}

#[test]
fn dependent_mappings_and_revision_fix_are_scoped() {
    let h = json!({"revisions":[{"id":"b7k2m9qd","status":"active","basis":[{"relation":"rel","items":["item"]}]}],"relations":[{"id":"rel","status":"active","items":[{"id":"item"}]}],"termination":[{"relation":"rel"}]});
    let before = snapshot(h.clone());
    let mut after = snapshot(h);
    let h = after.history.as_mut().unwrap();
    h["revisions"][0]["status"] = json!("retracted");
    assert!(!inspect("revisionFix", &before, &after).failed(CH));
    let h = after.history.as_mut().unwrap();
    h["relations"] = json!([]);
    assert!(inspect("revisionFix", &before, &after).failed(CH));
    let h = after.history.as_mut().unwrap();
    h["relations"] = before.history.as_ref().unwrap()["relations"].clone();
    h["relations"][0]["status"] = json!("retracted");
    assert!(inspect("revisionFix", &before, &after).failed(CH));
    let h = after.history.as_mut().unwrap();
    h["relations"] = before.history.as_ref().unwrap()["relations"].clone();
    h["termination"] = json!([]);
    assert!(inspect("revisionFix", &before, &after).failed(CH));
    after.history.as_mut().unwrap()["revisions"][0]["id"] = json!("c7k2m9qd");
    assert!(inspect("revisionFix", &before, &after).failed(CH));
    let mut before = Snapshot::default();
    let mut after = Snapshot::default();
    before.documents.insert(
        "rebuild.yaml".into(),
        json!({"mappings":[{"commit":"c","revisions":["b7k2m9qd"],"verification":"old"}]}),
    );
    after
        .documents
        .insert("rebuild.yaml".into(), json!({"mappings":[]}));
    let change = Change {
        initial: false,
        commit: "c",
        at: "c",
        kind: "restoration",
        declared: &[],
        reviewed: false,
        common: COMMON,
    };
    let mut f = Findings::default();
    mappings(
        &change,
        &before,
        &after,
        &BTreeSet::from(["b7k2m9qd".into()]),
        &mut f,
    );
    assert!(!f.failed(CH));
    before.documents.get_mut("rebuild.yaml").unwrap()["mappings"][0]["revisions"] =
        json!(["b7k2m9qd", "c7k2m9qd"]);
    mappings(
        &change,
        &before,
        &after,
        &BTreeSet::from(["b7k2m9qd".into()]),
        &mut f,
    );
    assert!(f.failed(CH));
}

#[test]
fn official_correction_requires_its_source_kind_and_retired_records_survive() {
    let before = snapshot(
        json!({"revisions":[{"id":"b7k2m9qd","text":{"sources":[{"source":"s"}]}}],"sources":[{"id":"s","kind":"other"}]}),
    );
    let after = snapshot(before.history.clone().unwrap());
    assert!(inspect("officialCorrection", &before, &after).failed(CH));
    let mut after = after;
    after.history.as_mut().unwrap()["sources"][0]["kind"] = json!("officialCorrection");
    assert!(!inspect("officialCorrection", &before, &after).failed(CH));
    let mut before = Snapshot::default();
    before.documents.insert(
        "records/retired.yaml".into(),
        json!({"id":"retired","status":"merged"}),
    );
    let after = Snapshot::default();
    let f = inspect("metadata", &before, &after);
    assert!(f
        .items
        .iter()
        .any(|(_, d)| d.rule == "REG-01" && d.schema_version == crate::registry::REGISTRY));
    // A v1alpha2 Record is cited with its own version (REG-01, RID-05).
    let mut before = Snapshot::default();
    let retired = json!({"schemaVersion": crate::registry::REGISTRY_V2,
        "id": "retired", "status": "merged"});
    before
        .documents
        .insert("records/retired.yaml".into(), retired.clone());
    let f = inspect("metadata", &before, &Snapshot::default());
    assert!(f
        .items
        .iter()
        .any(|(_, d)| d.rule == "REG-01" && d.schema_version == crate::registry::REGISTRY_V2));
    let mut after = Snapshot::default();
    let mut reuse = retired.clone();
    reuse["id"] = json!("reused");
    reuse["status"] = json!("active");
    reuse["aliases"] = json!([{"id": "RETIRED"}]);
    after
        .documents
        .insert("records/retired.yaml".into(), retired);
    after.documents.insert("records/reused.yaml".into(), reuse);
    let f = inspect("metadata", &before, &after);
    assert!(f
        .items
        .iter()
        .any(|(_, d)| d.rule == "RID-05" && d.schema_version == crate::registry::REGISTRY_V2));
    let empty = Snapshot::default();
    assert!(inspect("correction", &empty, &snapshot(json!({"revisions":[]}))).failed(CH));
}

#[test]
fn ambiguous_ids_are_incomplete_and_unknown_kinds_cannot_change_data() {
    let change = Change {
        initial: false,
        commit: "c",
        at: "c",
        kind: "metadata",
        declared: &[],
        reviewed: false,
        common: COMMON,
    };
    for entries in [
        json!([{"id":"same"},{"id":"same"}]),
        json!([{"id":false}]),
        json!([{}]),
        json!("not an array"),
    ] {
        let mut f = Findings::default();
        assert!(!processable(
            &change,
            &snapshot(json!({"revisions":entries})),
            &mut f
        ));
        assert_eq!(f.result(CH), crate::common::ResultValue::Incomplete);
    }
    let before = Snapshot::default();
    let mut after = Snapshot::default();
    after.files.insert("history.yaml".into(), [1; 32]);
    assert!(inspect("future-kind", &before, &after).failed(CH));
    after.files.clear();
    after.files.insert("records/new.yaml".into(), [1; 32]);
    assert!(inspect("revisionAdd", &before, &after).failed(CH));
}

#[test]
fn corrections_keep_unrelated_revision_metadata_and_allow_only_dependent_fields() {
    let h = json!({"revisions":[{"id":"b7k2m9qd","effective":"unchanged","text":{"sources":[{"source":"s"}],"glyphCheck":"pending"}}, {"id":"c7k2m9qd","text":{}}]});
    let before = snapshot(h.clone());
    let mut after = snapshot(h);
    after.history.as_mut().unwrap()["revisions"][0]["text"]["glyphCheck"] = json!("verified");
    assert!(!inspect("correction", &before, &after).failed(CH));
    after.history.as_mut().unwrap()["revisions"][1]["label"] = json!("unrelated");
    assert!(inspect("correction", &before, &after).failed(CH));
}
#[test]
fn declarations_of_a_version_without_text_follow_chg02() {
    // An absent version carries no text.sources (HIST-08), so every
    // correction-like kind that declares it lacks evidence, and only
    // restoration may change text.status.
    let absent = json!({"revisions":[{"id":"b7k2m9qd","text":{"status":"absent"}}]});
    let partial = json!({"revisions":[{"id":"b7k2m9qd","text":{"status":"partial","gaps":[{"article":"1"}],"sources":[{"source":"s"}]}}]});
    let complete = json!({"revisions":[{"id":"b7k2m9qd","text":{"status":"complete","sources":[{"source":"s"}]}}]});
    let errors = |kind: &str, before: &Value, after: &Value| -> Vec<String> {
        let f = inspect(kind, &snapshot(before.clone()), &snapshot(after.clone()));
        f.items
            .iter()
            .filter(|(_, d)| d.rule == "CHG-02" && d.is_error())
            .map(|(_, d)| d.message.clone())
            .collect()
    };
    let has = |errors: &[String], text: &str| errors.iter().any(|m| m.contains(text));
    const EVIDENCE: &str = "requires source evidence";
    const STATUS: &str = "unrelated Revision metadata changed";
    // restoration: absent before and after, and text turned into absent
    let e = errors("restoration", &absent, &absent);
    assert!(has(&e, EVIDENCE) && has(&e, "does not update the text status"));
    assert!(has(&errors("restoration", &complete, &absent), EVIDENCE));
    assert!(has(&errors("restoration", &partial, &absent), EVIDENCE));
    // restoration that adds or completes text passes
    assert_eq!(
        errors("restoration", &absent, &complete),
        Vec::<String>::new()
    );
    assert_eq!(
        errors("restoration", &partial, &complete),
        Vec::<String>::new()
    );
    // correction may not change text.status, in either direction
    assert_eq!(
        errors("correction", &partial, &complete),
        vec![format!("{STATUS}: b7k2m9qd")]
    );
    assert_eq!(
        errors("correction", &absent, &complete),
        vec![format!("{STATUS}: b7k2m9qd")]
    );
    let e = errors("correction", &complete, &absent);
    assert!(has(&e, STATUS) && has(&e, EVIDENCE));
    assert!(has(
        &errors("officialCorrection", &absent, &absent),
        EVIDENCE
    ));
    assert_eq!(
        errors("correction", &complete, &complete),
        Vec::<String>::new()
    );
}

#[test]
fn metadata_cannot_touch_package_bytes_and_revert_keeps_revision_records() {
    let mut before = with_packages(snapshot(json!({"revisions":[{"id":"b7k2m9qd"}]})));
    before
        .files
        .insert("versions/b7k2m9qd/main.md".into(), [0; 32]);
    let mut after = with_packages(snapshot(before.history.clone().unwrap()));
    after
        .files
        .insert("versions/b7k2m9qd/main.md".into(), [1; 32]);
    assert!(inspect("metadata", &before, &after).failed(CH));
    after.history = Some(json!({"revisions":[]}));
    assert!(inspect("revisionFix", &before, &after).failed(CH));
}

fn auxiliary_findings(before: &Snapshot, after: &Snapshot) -> Findings {
    let mut f = Findings::default();
    let change = Change {
        initial: false,
        commit: "c",
        at: "c",
        kind: "auxiliary",
        declared: &[],
        reviewed: false,
        common: COMMON,
    };
    auxiliary(&change, before, after, &mut f);
    f
}

#[test]
fn auxiliary_keeps_every_canonical_file_by_bytes_and_mode() {
    let mut before = Snapshot::default();
    for path in [
        "history.yaml",
        "rebuild.yaml",
        "space.yaml",
        "versions/b7k2m9qd/main.md",
        "versions/b7k2m9qd/README.md",
        "records/a.yaml",
        ".github/workflows/ci.yml",
        "tools/gen.sh",
    ] {
        before.files.insert(path.into(), [0; 32]);
    }
    before.executable.insert("tools/gen.sh".into());
    let base = || Snapshot {
        files: before.files.clone(),
        executable: before.executable.clone(),
        ..Snapshot::default()
    };
    // Files outside the canonical data: bytes, mode, addition and removal.
    let mut after = base();
    after
        .files
        .insert(".github/workflows/ci.yml".into(), [1; 32]);
    after.files.insert("docs/new.md".into(), [1; 32]);
    after.files.remove("tools/gen.sh");
    after.executable.clear();
    assert!(!auxiliary_findings(&before, &after).failed(CH));
    assert!(!auxiliary_findings(&before, &before).failed(CH));
    for path in [
        "history.yaml",
        "rebuild.yaml",
        "space.yaml",
        "versions/b7k2m9qd/main.md",
        "versions/b7k2m9qd/README.md",
        "records/a.yaml",
    ] {
        let mut changed = base();
        changed.files.insert(path.into(), [1; 32]);
        assert!(auxiliary_findings(&before, &changed).failed(CH), "{path}");
        let mut removed = base();
        removed.files.remove(path);
        assert!(auxiliary_findings(&before, &removed).failed(CH), "{path}");
        let mut executable = base();
        executable.executable.insert(path.into());
        assert!(
            auxiliary_findings(&before, &executable).failed(CH),
            "{path}"
        );
        assert!(
            auxiliary_findings(&executable, &before).failed(CH),
            "{path}"
        );
    }
    // A rename within the canonical data is an addition and a removal.
    let mut renamed = base();
    renamed.files.remove("records/a.yaml");
    renamed.files.insert("records/b.yaml".into(), [0; 32]);
    let f = auxiliary_findings(&before, &renamed);
    assert_eq!(
        f.items.iter().filter(|(_, d)| d.rule == "CHG-02").count(),
        2
    );
    for path in ["versions/b7k2m9qd/new.md", "records/new.yaml", "space.yaml"] {
        let mut added = Snapshot::default();
        added.files.insert(path.into(), [0; 32]);
        assert!(
            auxiliary_findings(&Snapshot::default(), &added).failed(CH),
            "{path}"
        );
    }
    // Lookalike paths outside the canonical data.
    let mut lookalike = base();
    for path in [
        "docs/history.yaml",
        "versions.md",
        "records.yaml",
        "x/space.yaml",
    ] {
        lookalike.files.insert(path.into(), [1; 32]);
    }
    assert!(!auxiliary_findings(&before, &lookalike).failed(CH));
}

#[test]
fn space_manifest_is_canonical_data_for_the_other_kinds() {
    let before = Snapshot::default();
    let mut after = Snapshot::default();
    after.files.insert("space.yaml".into(), [1; 32]);
    assert!(inspect("format", &before, &after).failed(CH));
    assert!(inspect("correction", &before, &after).failed(CH));
    assert!(!inspect("metadata", &before, &after).failed(CH));
    let mut ci = Snapshot::default();
    ci.files.insert(".github/workflows/ci.yml".into(), [1; 32]);
    assert!(!inspect("format", &before, &ci).failed(CH));
}

/// CHG-02: changing only the Git file mode changes the file, so a kind
/// fails for a mode-only change to a file outside its range and passes one
/// to a file inside it, in either direction (law-of-japan/loj-validator#57).
#[test]
fn mode_only_change_is_a_change_of_the_file() {
    let package = "versions/b7k2m9qd/main.md";
    for (kind, path, outside) in [
        ("metadata", package, true),
        ("format", "history.yaml", true),
        ("correction", "versions/c7k2m9qd/main.md", true),
        ("format", package, false),
        ("metadata", "history.yaml", false),
        ("correction", package, false),
        ("metadata", ".github/gen.sh", false),
        ("correction", "rebuild.yaml", true),
        ("restoration", "rebuild.yaml", false),
        ("revisionAdd", "versions/c7k2m9qd/main.md", true),
        ("revisionFix", package, false),
    ] {
        for to_executable in [true, false] {
            let mut before = with_packages(Snapshot::default());
            before.files.insert(path.into(), [1; 32]);
            let mut after = with_packages(Snapshot {
                files: before.files.clone(),
                ..Snapshot::default()
            });
            if to_executable {
                after.executable.insert(path.into());
            } else {
                before.executable.insert(path.into());
            }
            let f = inspect(kind, &before, &after);
            // `correction` fails here for its missing history, never for the file.
            let about_path: Vec<_> = f
                .items
                .iter()
                .map(|(_, d)| d)
                .filter(|d| d.message.contains(path))
                .collect();
            assert!(
                about_path
                    .iter()
                    .all(|d| d.rule == "CHG-02" && d.is_error()),
                "{kind} {path}"
            );
            assert_eq!(!about_path.is_empty(), outside, "{kind} {path}");
            assert!(!f.incomplete.contains(&CH), "{kind} {path}");
        }
    }
}

fn modes_findings(kind: &str, before: &Snapshot, after: &Snapshot) -> Vec<String> {
    let mut f = Findings::default();
    let change = Change {
        initial: false,
        commit: "c",
        at: "c",
        kind,
        declared: &["b7k2m9qd".into()],
        reviewed: false,
        common: COMMON,
    };
    modes(&change, before, after, &mut f);
    assert!(f
        .items
        .iter()
        .all(|(_, d)| d.rule == "CHG-02" && d.is_error()));
    f.items.into_iter().map(|(_, d)| d.message).collect()
}

/// CHG-02: only a canonical data file that the commit adds or changes must
/// be `100644`; one left untouched with a wrong mode is not reported again.
#[test]
fn file_modes_are_checked_for_added_or_changed_canonical_files_only() {
    let package = "versions/b7k2m9qd/main.md";
    let files = |paths: &[(&str, u8)]| {
        paths
            .iter()
            .map(|(p, b)| ((*p).to_owned(), [*b; 32]))
            .collect::<BTreeMap<_, _>>()
    };
    let snapshot = |paths: &[(&str, u8)], executable: &[&str]| {
        with_packages(Snapshot {
            files: files(paths),
            executable: executable.iter().map(|p| (*p).to_owned()).collect(),
            ..Snapshot::default()
        })
    };
    let report = |path: &str| format!("canonical data file {path} has mode 100755, not 100644");
    // A commit without a parent: every canonical file is added.
    let first = snapshot(
        &[(package, 1), ("history.yaml", 1), ("tools/gen.sh", 1)],
        &[package, "history.yaml", "tools/gen.sh"],
    );
    assert_eq!(
        modes_findings("revisionAdd", &Snapshot::default(), &first),
        [report("history.yaml"), report(package)]
    );
    // Untouched, wrong already: no finding.
    assert!(modes_findings("metadata", &first, &first).is_empty());
    // Bytes changed, the mode kept at 100755: reported for the change.
    let edited = snapshot(
        &[(package, 2), ("history.yaml", 1)],
        &[package, "history.yaml"],
    );
    assert_eq!(modes_findings("format", &first, &edited), [report(package)]);
    // Made executable, inside the range of the kind.
    let regular = snapshot(&[(package, 1)], &[]);
    let executable = snapshot(&[(package, 1)], &[package]);
    assert_eq!(
        modes_findings("format", &regular, &executable),
        [report(package)]
    );
    // Made executable outside the range: both the range and the mode are
    // CHG-02 and both are reported, as the specification names each.
    let mut f = inspect("metadata", &regular, &executable);
    assert_eq!(f.items.len(), 1);
    let mode = modes_findings("metadata", &regular, &executable);
    f.items
        .retain(|(_, d)| d.message == format!("metadata cannot change {package}"));
    assert_eq!((f.items.len(), mode), (1, vec![report(package)]));
    // Back to 100644, and a file outside the canonical data.
    assert!(modes_findings("format", &executable, &regular).is_empty());
    let tool = snapshot(&[("tools/gen.sh", 1)], &["tools/gen.sh"]);
    assert!(modes_findings("metadata", &Snapshot::default(), &tool).is_empty());
}

/// A file directly under `versions/` belongs to no version package but is
/// canonical data (CHG-01): only `metadata` may change it.
#[test]
fn file_directly_under_versions_is_canonical_non_package_data() {
    let before = Snapshot::default();
    let mut after = Snapshot::default();
    after.files.insert("versions/README.md".into(), [1; 32]);
    assert!(!inspect("metadata", &before, &after).failed(CH));
    for kind in ["format", "correction", "restoration", "revisionAdd"] {
        assert!(inspect(kind, &before, &after).failed(CH), "{kind}");
    }
    assert!(auxiliary_findings(&before, &after).failed(CH));
}

#[test]
fn untrusted_scalar_fields_do_not_panic() {
    for value in [json!(false), json!(1), json!("x"), json!(null)] {
        let before = snapshot(json!({"revisions":[{"id":"b7k2m9qd","text":value}]}));
        let after = snapshot(json!({"revisions":[{"id":"b7k2m9qd","text":{}}]}));
        assert!(inspect("correction", &before, &after).failed(CH));
    }
}

/// MAN-03 / CHG-02: a file in a package directory that `law.yaml` does not
/// list is not a file of the version package. Only `metadata` may change it.
#[test]
fn unlisted_file_in_a_package_directory_is_non_package_data() {
    let notes = "versions/b7k2m9qd/notes.md";
    let before = with_packages(Snapshot::default());
    for (path, kind, fails) in [
        (notes, "format", true),
        (notes, "correction", true),
        (notes, "officialCorrection", true),
        (notes, "restoration", true),
        (notes, "revisionFix", true),
        (notes, "metadata", false),
        ("versions/b7k2m9qd/main.md", "format", false),
        ("versions/b7k2m9qd/main.md", "metadata", true),
        ("versions/b7k2m9qd/law.yaml", "format", false),
        ("versions/b7k2m9qd/glyphs.yaml", "correction", false),
        ("versions/b7k2m9qd/glyphs.yaml", "format", true),
        // A directory of no package at all: not a package file either.
        ("versions/d7k2m9qd/main.md", "format", true),
        ("versions/d7k2m9qd/main.md", "metadata", false),
    ] {
        let mut after = with_packages(Snapshot::default());
        after.files.insert(path.into(), [1; 32]);
        let f = inspect(kind, &before, &after);
        let about: Vec<_> = f
            .items
            .iter()
            .filter(|(_, d)| d.message == format!("{kind} cannot change {path}"))
            .collect();
        assert_eq!(!about.is_empty(), fails, "{kind} {path}");
        assert!(!f.incomplete.contains(&CH), "{kind} {path}");
    }
}

/// A document listed only before or only after the commit (a file split or
/// joined by `format`) is a file of the package.
#[test]
fn a_document_listed_on_either_side_is_a_package_file() {
    let part = "versions/b7k2m9qd/part.md";
    let before = with_packages(Snapshot::default());
    let mut after = with_packages(Snapshot::default());
    after.files.insert(part.into(), [1; 32]);
    after.documents.insert(
        "versions/b7k2m9qd/law.yaml".into(),
        json!({"documents": [{"path": "main.md"}, {"path": "part.md"}]}),
    );
    for (old, new) in [(&before, &after), (&after, &before)] {
        let f = inspect("format", old, new);
        assert!(
            !f.items.iter().any(|(_, d)| d.message.contains(part)),
            "{:?}",
            f.items
        );
    }
}

/// When `law.yaml` cannot be read, whether it lists a file is unknown: the
/// range check is undetermined where the answer depends on it, never a pass
/// or a failure.
#[test]
fn unreadable_package_manifest_leaves_the_range_undetermined() {
    let notes = "versions/b7k2m9qd/notes.md";
    let manifest = "versions/b7k2m9qd/law.yaml";
    let unreadable = |mut s: Snapshot<'static>| {
        s.documents.remove(manifest);
        s.files.insert(manifest.into(), [9; 32]);
        s
    };
    let before = unreadable(with_packages(Snapshot::default()));
    let mut after = unreadable(with_packages(Snapshot::default()));
    after.files.insert(notes.into(), [1; 32]);
    for (kind, outcome) in [
        ("format", None),
        ("metadata", None),
        ("correction", None),
        // b7k2m9qd is not added: outside the range whether or not it is listed.
        ("revisionAdd", Some(true)),
    ] {
        let f = inspect(kind, &before, &after);
        let range = f
            .items
            .iter()
            .any(|(_, d)| d.message == format!("{kind} cannot change {notes}"));
        let undetermined = f.items.iter().any(|(_, d)| {
            d.class == Class::Undetermined && d.message.contains(notes) && d.rule == "CHG-02"
        });
        match outcome {
            None => assert!(undetermined && !range, "{kind}"),
            Some(fails) => assert!(!undetermined && range == fails, "{kind}"),
        }
    }
    // A `law.yaml` whose `documents` is not a list is unknown as well.
    let malformed = || {
        let mut s = with_packages(Snapshot::default());
        s.documents
            .insert(manifest.into(), json!({"documents": "main.md"}));
        s
    };
    let mut changed = malformed();
    changed.files.insert(notes.into(), [1; 32]);
    let f = inspect("format", &malformed(), &changed);
    assert!(f
        .items
        .iter()
        .any(|(_, d)| d.class == Class::Undetermined && d.message.contains(notes)));
}

/// CHG-04: a `format` commit without a review record fails only for a change
/// to a file known to be in the uncomparable version's package. A file whose
/// listing is unknown (unreadable `law.yaml`) or that is not listed is no
/// CHG-04 failure; the AST is still undetermined.
#[test]
fn format_on_an_uncomparable_version_fails_chg04_only_for_its_package_files() {
    let manifest = "versions/b7k2m9qd/law.yaml";
    let change = Change {
        initial: false,
        commit: "c",
        at: "c",
        kind: "format",
        declared: &[],
        reviewed: false,
        common: COMMON,
    };
    let uncomparable = |readable: bool, path: &str, bytes: u8| {
        let mut s = with_packages(Snapshot::default());
        if !readable {
            s.documents.remove(manifest);
            s.files.insert(manifest.into(), [9; 32]);
        }
        s.files.insert(path.into(), [bytes; 32]);
        s.asts.insert(
            "b7k2m9qd".into(),
            Ast::Unbuildable("the package does not pass L1".into()),
        );
        s
    };
    for (readable, path, fails) in [
        (true, "versions/b7k2m9qd/main.md", true),
        (true, "versions/b7k2m9qd/notes.md", false),
        (false, "versions/b7k2m9qd/notes.md", false),
    ] {
        let mut f = Findings::default();
        change.kept_asts(
            &uncomparable(readable, path, 1),
            &uncomparable(readable, path, 2),
            &mut f,
        );
        let chg04 = |class: Class| {
            f.items
                .iter()
                .any(|(_, d)| d.rule == "CHG-04" && d.class == class)
        };
        assert_eq!(chg04(Class::Error), fails, "{readable} {path}");
        assert!(f.incomplete.contains(&CH), "{readable} {path}");
    }
}

/// CHG-04: a partial text is compared like any other under common/v1alpha3,
/// unless its package fails L1, and never under the earlier versions.
#[test]
fn a_partial_text_is_compared_under_common_v1alpha3_only() {
    let id = "b7k2m9qd";
    let side = |ast: Ast| {
        let mut s = with_packages(snapshot(json!({
            "revisions": [{"id": id, "text": {"status": "partial"}}]
        })));
        for path in s.packages.values() {
            s.files.insert(path.clone(), [9; 32]);
        }
        s.asts.insert(id.into(), ast);
        s
    };
    let built = |n: u64| side(Ast::Built(json!({"root": n})));
    let invalid = || side(Ast::Unbuildable("the package does not pass L1".into()));
    let found = |common, before: &Snapshot, after: &Snapshot| {
        let change = Change {
            initial: false,
            commit: "c",
            at: "c",
            kind: "metadata",
            declared: &[],
            reviewed: false,
            common,
        };
        let mut f = Findings::default();
        change.kept_asts(before, after, &mut f);
        f.items
            .iter()
            .map(|(_, d)| (d.rule.clone(), d.class))
            .collect::<Vec<_>>()
    };
    let note = [("CHG-04".to_owned(), Class::Undetermined)];
    let v3 = "common/v1alpha3";
    assert_eq!(found(v3, &built(1), &built(1)), []);
    assert_eq!(
        found(v3, &built(1), &built(2)),
        [("CHG-02".to_owned(), Class::Error)]
    );
    assert_eq!(found(v3, &invalid(), &built(1)), note);
    assert_eq!(found(v3, &built(1), &invalid()), note);
    for common in [COMMON, "common/v1alpha2"] {
        assert_eq!(found(common, &built(1), &built(1)), note);
        assert_eq!(found(common, &built(1), &built(2)), note);
    }
}

/// A package whose check did not complete (an unreadable file, a limit) is
/// not a revision that cannot build an AST: a format commit changing it is
/// not a CHG-04 violation, and the comparison is undetermined (CHG-02).
#[test]
fn format_on_an_unchecked_package_is_undetermined_not_failed() {
    let change = Change {
        initial: false,
        commit: "c",
        at: "c",
        kind: "format",
        declared: &[],
        reviewed: false,
        common: COMMON,
    };
    let unchecked = |bytes: u8| {
        let mut s = with_packages(Snapshot::default());
        s.files
            .insert("versions/b7k2m9qd/main.md".into(), [bytes; 32]);
        s.asts.insert(
            "b7k2m9qd".into(),
            Ast::Undetermined("the package check did not complete".into()),
        );
        s
    };
    let mut f = Findings::default();
    change.kept_asts(&unchecked(1), &unchecked(2), &mut f);
    assert!(!f.failed(CH), "{:?}", f.items);
    assert!(f.incomplete.contains(&CH));
    assert!(f
        .items
        .iter()
        .all(|(_, d)| d.rule == "CHG-02" && d.class == Class::Undetermined));
    assert_eq!(f.items.len(), 1);
}

/// CHG-04 / VAL-04: a version without its `law.yaml` is unprocessable for a
/// BASIC-01 reason, not undetermined. A side that cannot build an AST is
/// still reported, and still fails a format commit without a review record.
#[test]
fn a_missing_manifest_is_unprocessable_when_its_ast_is_compared() {
    let manifest = "versions/b7k2m9qd/law.yaml";
    let state = |ast: Ast, present: bool| {
        let mut s = with_packages(Snapshot::default());
        if present {
            s.files.insert(manifest.into(), [9; 32]);
        } else {
            s.documents.remove(manifest);
        }
        s.asts.insert("b7k2m9qd".into(), ast);
        s
    };
    let missing = || {
        state(
            Ast::Undetermined("the package check did not complete".into()),
            false,
        )
    };
    let built = state(Ast::Built(json!({})), true);
    let invalid = state(
        Ast::Unbuildable("the package does not pass L1".into()),
        true,
    );
    for common in [COMMON, "common/v1alpha3"] {
        let change = |kind| Change {
            initial: false,
            commit: "c",
            at: "c",
            kind,
            declared: &[],
            reviewed: false,
            common,
        };
        for (kind, before, after, others) in [
            ("format", &built, &missing(), vec![]),
            ("metadata", &missing(), &built, vec![]),
            ("metadata", &missing(), &missing(), vec![]),
            (
                "metadata",
                &invalid,
                &missing(),
                vec![("CHG-04", Class::Undetermined)],
            ),
            (
                "format",
                &invalid,
                &missing(),
                vec![("CHG-04", Class::Error), ("CHG-04", Class::Undetermined)],
            ),
        ] {
            let mut f = Findings::default();
            change(kind).kept_asts(before, after, &mut f);
            let (reasons, rest): (Vec<_>, Vec<_>) =
                f.items.iter().partition(|(_, d)| d.rule == "BASIC-01");
            assert_eq!(reasons.len(), 1, "{:?}", f.items);
            assert_eq!(reasons[0].1.schema_version, "loj/v1alpha4");
            assert_eq!(reasons[0].1.class, Class::Error);
            assert!(!Findings::violation(&reasons[0].1));
            assert!(reasons[0].1.message.contains("does not exist"));
            let rest: Vec<_> = rest
                .iter()
                .map(|(_, d)| (d.rule.as_str(), d.class))
                .collect();
            assert_eq!(rest, others, "{kind}");
            assert!(f.incomplete.contains(&CH));
        }
    }
}

/// CHG-02 (combination 13): where a glyph note should be after a text change.
#[test]
fn glyph_notes_move_with_the_text_around_the_change() {
    let c = |s: &str| s.chars().collect::<Vec<_>>();
    // A character added before the note moves it; after, it stays.
    assert_eq!(shifted(&c("雲と霧"), &c("白い雲と霧"), 2, 1), Some(4));
    assert_eq!(shifted(&c("雲と霧"), &c("雲と霧だ"), 2, 1), Some(2));
    // A note on the changed part is not checked.
    assert_eq!(shifted(&c("雲と霧"), &c("雲と霞"), 2, 1), None);
    // An empty note where characters were only added keeps its offset.
    assert_eq!(shifted(&c("雲霧"), &c("雲と霧"), 1, 0), Some(1));
    // A deletion before the note.
    assert_eq!(shifted(&c("白い雲と霧"), &c("雲と霧"), 4, 1), Some(2));
    // Repeated characters: the prefix is taken as long as possible.
    assert_eq!(shifted(&c("雲と雲"), &c("雲雲と雲"), 2, 1), Some(3));
}

/// CHG-02: the collation record of a declared version is updated with it.
#[test]
fn collation_records_are_dependent_files() {
    let s = Snapshot::default();
    assert_eq!(
        member(&s, &s, "versions/b7k2m9qd/collation.yaml"),
        Member::Dependent
    );
}

/// CHG-02: the shift warning is about notes on `text` and `display` only.
/// After a ruby is added, the same index names another ruby.
#[test]
fn ruby_notes_are_not_checked_for_a_shift() {
    let id = "b7k2m9qd";
    let side = |text: &str, rubies: Value, note: Value| {
        let mut s = snapshot(json!({}));
        let ast = json!({"root": {"kind": "Paragraph", "id": "p", "display": "",
            "content": [{"text": text}], "rubies": rubies}});
        s.asts.insert(id.into(), Ast::Built(ast));
        s.documents.insert(
            format!("versions/{id}/glyphs.yaml"),
            json!({"schemaVersion": crate::repository::GLYPHS_V3, "notes": [note]}),
        );
        s
    };
    let warnings = |field: Value| {
        let note = |offset: u64| {
            let mut n = json!({"id": "g1", "node": "p", "offset": offset, "recorded": "〓"});
            for (k, v) in field.as_object().unwrap() {
                n[k] = v.clone();
            }
            n
        };
        let before = side(
            "旗〓",
            json!([{"offset": 0, "base": "旗", "text": "は〓"}]),
            note(1),
        );
        let after = side(
            "白旗〓",
            json!([{"offset": 0, "base": "白", "text": "し〓"},
                   {"offset": 1, "base": "旗", "text": "は〓"}]),
            note(1),
        );
        let change = Change {
            initial: false,
            commit: "c",
            at: "c",
            kind: "correction",
            declared: &[id.into()],
            reviewed: false,
            common: COMMON,
        };
        let mut f = Findings::default();
        glyph_positions(&change, &before, &after, id, &mut f);
        f.items.len()
    };
    assert_eq!(warnings(json!({})), 1);
    assert_eq!(warnings(json!({"field": "ruby", "ruby": 0})), 0);
}
