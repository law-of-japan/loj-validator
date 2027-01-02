use super::policy::{trailers, KINDS};
use super::snapshots::read_snapshot;
use super::*;
use crate::common::ResultValue;
use crate::git::tests::Scratch;
use crate::git::{ExportError, Links};

fn result(r: &Report) -> ResultValue {
    r.results.iter().find(|(c, _)| *c == CH).unwrap().1
}

#[test]
fn trailer_grammar_is_independent_of_git_and_unicode_whitespace() {
    for text in [
        "Title\r\n \t\r\nLoJ-Change:\tformat \t\r\n\r\n",
        "Title\n\nLoJ-Change:format",
    ] {
        assert_eq!(trailers(text).0, ["format"]);
    }
    for text in [
        "LoJ-Change: format",
        "Title\n\nLoJ-Change : format",
        "Title\n\nLoJ-Change: format\nnot-a-trailer",
        "Title\n\nLoJ-Change: format\n\nBody",
        "Title\r\rLoJ-Change: format",
        "Title\n　\nLoJ-Change: format",
        "Title\n\nloj-change: format",
    ] {
        assert!(trailers(text).0.is_empty(), "{text:?}");
    }
    assert_eq!(
        trailers("Title\n\nLoJ-Change:　format\u{a0}").0,
        ["　format\u{a0}"]
    );
    assert!(reviewed("Title\n\nLoJ-Reviewed: person"));
    assert!(reviewed("Title\n\nLoJ-Reviewed:　"));
    for text in [
        "Title\n\nLoJ-Reviewed:",
        "Title\n\nLoJ-Reviewed: \t",
        "Title\n\nLoJ-Reviewed: a\nLoJ-Reviewed: b",
    ] {
        assert!(!reviewed(text));
    }
}

#[test]
fn a_commit_declares_exactly_one_known_change() {
    let mut f = Findings::default();
    let declared = |message: &str, f: &mut Findings| declared_change("c1", "commit c1", message, f);
    assert_eq!(
        declared(
            "Fix\n\nLoJ-Change: correction\nLoJ-Revisions: r1, r2\n",
            &mut f
        ),
        Some((
            "correction".to_owned(),
            vec!["r1".to_owned(), "r2".to_owned()]
        ))
    );
    assert_eq!(
        declared("Tidy\n\nLoJ-Change: format", &mut f),
        Some(("format".to_owned(), Vec::new()))
    );
    assert!(f.items.is_empty());
    for (message, problem) in [
        ("No trailer\n", "c1 declares no LoJ-Change"),
        // Only the last paragraph holds trailers.
        ("LoJ-Change: format\n\nBody\n", "c1 declares no LoJ-Change"),
        (
            "X\n\nLoJ-Change: rewrite\n",
            "c1: unknown change kind rewrite",
        ),
        (
            "X\n\nLoJ-Change: format\nLoJ-Change: metadata\n",
            "c1 declares more than one LoJ-Change",
        ),
    ] {
        let mut f = Findings::default();
        assert_eq!(declared(message, &mut f), None, "{message:?}");
        let found: Vec<_> = f
            .items
            .iter()
            .map(|(_, d)| (d.rule.as_str(), d.message.as_str()))
            .collect();
        assert_eq!(found, [("CHG-03", problem)]);
    }
}

#[test]
fn duplicate_revision_trailers_are_rejected_before_comparison() {
    for kind in KINDS {
        for (first, second) in [("r1", "r1"), ("r1", "r2"), ("", "r1"), ("", "")] {
            let message = format!(
                "Change\n\nLoJ-Change: {kind}\nLoJ-Revisions: {first}\nLoJ-Revisions: {second}\n"
            );
            let mut f = Findings::default();
            assert_eq!(declared_change("c1", "commit c1", &message, &mut f), None);
            assert_eq!(f.items.len(), 1);
            assert_eq!(f.items[0].1.rule, "CHG-03");
            assert_eq!(f.items[0].1.class, Class::Error);
        }
    }
    // These trees have an unreadable history manifest. Exporting them would
    // add an undetermined finding; reject the trailers before loading them.
    let s = Scratch::new();
    let (path, commits) = s.chain(&[
        b"base\n",
        b"Change\n\nLoJ-Change: migration\nLoJ-Revisions:\nLoJ-Revisions:\n",
    ]);
    let report = check(&path, Some(&commits[0]), &commits[1]);
    assert_eq!(result(&report), ResultValue::Fail);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].rule, "CHG-03");
}

#[test]
fn cached_snapshots_build_asts_only_when_a_comparison_needs_them() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/loj-spec");
    let manifest: Value = serde_json::from_slice(
        &std::fs::read(root.join("conformance/common/v1alpha1/manifest.json")).unwrap(),
    )
    .unwrap();
    // These case IDs belong to the pinned specification; revisiting the pin
    // also requires preserving these complete, invalid-L1, and partial inputs.
    for case_id in ["common-041", "common-048", "common-049"] {
        let case = manifest["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["id"] == case_id)
            .unwrap();
        let b = Bundle::open(&root.join(case["input"]["bundle"].as_str().unwrap())).unwrap();
        let commit = case["input"]["base"].as_str().unwrap();
        let declared = ["b7k2m9qd".to_owned()];
        for kind in ["correction", "officialCorrection", "restoration"] {
            let mut change = Change {
                initial: false,
                commit,
                at: "test commit",
                kind,
                declared: &declared,
                reviewed: false,
                common: COMMON,
            };
            let mut cache = BTreeMap::new();
            let mut f = Findings::default();
            load_snapshot(&b, commit, RepositoryKind::Law, &change, &mut cache, &mut f).unwrap();
            let cached = cache[commit].as_ref().unwrap();
            assert!(cached.asts.is_empty());
            assert!(cached.packages.contains_key(&declared[0]));
            let directory = cached.directory.clone();

            // The next commit requires all ASTs, even if it declares IDs.
            change.kind = "metadata";
            load_snapshot(&b, commit, RepositoryKind::Law, &change, &mut cache, &mut f).unwrap();
            let cached = cache[commit].as_ref().unwrap();
            assert_eq!(cached.directory, directory);
            assert_eq!(cached.asts.len(), 1);
            assert_eq!(cached.asts, snapshot(&b, commit).unwrap().asts);
            assert!(f.items.is_empty());

            // Undeclared versions must still be checked during correction.
            change.kind = kind;
            change.declared = &[];
            let mut other_cache = BTreeMap::new();
            load_snapshot(
                &b,
                commit,
                RepositoryKind::Law,
                &change,
                &mut other_cache,
                &mut f,
            )
            .unwrap();
            assert_eq!(other_cache[commit].as_ref().unwrap().asts, cached.asts);
            change.compare(cached, cached, &mut f);
            if case_id != "common-041" {
                assert!(f
                    .items
                    .iter()
                    .any(|(_, d)| d.rule == "CHG-04" && d.class == Class::Undetermined));
            }
        }
    }
}

/// A revision whose package fails L1 cannot build an AST (CHG-04), nor, before
/// common/v1alpha3, one whose text is partial; a package whose check does not complete is undetermined.
#[test]
fn asts_tell_unbuildable_revisions_from_unchecked_packages() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/loj-spec");
    let manifest: Value = serde_json::from_slice(
        &std::fs::read(root.join("conformance/common/v1alpha1/manifest.json")).unwrap(),
    )
    .unwrap();
    let open = |case_id: &str| {
        let case = manifest["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["id"] == case_id)
            .unwrap();
        let b = Bundle::open(&root.join(case["input"]["bundle"].as_str().unwrap())).unwrap();
        (b, case["input"]["base"].as_str().unwrap().to_owned())
    };
    let id = "b7k2m9qd";
    let (b, commit) = open("common-041");
    let complete = snapshot(&b, &commit).unwrap();
    assert!(matches!(complete.asts.get(id), Some(Ast::Built(_))));
    for (case_id, why, partial) in [
        ("common-048", "the package does not pass L1", false),
        ("common-049", "partial text", true),
    ] {
        let (b, commit) = open(case_id);
        let s = snapshot(&b, &commit).unwrap();
        // The commits that share a snapshot may differ in the common version:
        // neither order of asking changes the answers.
        for common in [COMMON, migration::COMMON, COMMON, "common/v1alpha2"] {
            let ast = s.ast(id, common);
            if partial && common == migration::COMMON {
                assert!(matches!(ast, Some(Ast::Built(_))), "{case_id}");
            } else {
                assert_eq!(ast, Some(&Ast::Unbuildable(why.into())), "{case_id}");
            }
        }
    }
    // An unsupported schemaVersion is unprocessable (VAL-04): the revision
    // is not known to be unable to build an AST (CHG-04).
    let mut s = read_snapshot(&b, &commit, RepositoryKind::Law, Links::List).unwrap();
    let law = s.directory.join(&s.packages[id]);
    std::fs::write(&law, "schemaVersion: loj/v9\n").unwrap();
    s.build_asts(|_| true);
    assert!(matches!(s.asts.get(id), Some(Ast::Unprocessable(_))));
    // A package check that does not complete for another reason (a file
    // that cannot be read) leaves it undetermined.
    let mut s = read_snapshot(&b, &commit, RepositoryKind::Law, Links::List).unwrap();
    let law = s.directory.join(&s.packages[id]);
    std::fs::remove_file(&law).unwrap();
    std::fs::create_dir(&law).unwrap();
    s.build_asts(|_| true);
    assert_eq!(
        s.asts.get(id),
        Some(&Ast::Undetermined(
            "the package check did not complete".into()
        ))
    );
}

#[test]
fn which_asts_a_change_must_keep() {
    let declared = ["r2".to_owned()];
    let change = |kind| Change {
        initial: false,
        commit: "c1",
        at: "commit c1",
        kind,
        declared: &declared,
        reviewed: false,
        common: COMMON,
    };
    // These kinds never change an AST, whatever they declare.
    for kind in ["format", "metadata", "revisionAdd"] {
        assert!(change(kind).must_keep("r1"), "{kind}");
        assert!(change(kind).must_keep("r2"), "{kind}");
    }
    // The others may change the declared revisions only.
    for kind in [
        "correction",
        "officialCorrection",
        "restoration",
        "revisionFix",
    ] {
        assert!(change(kind).must_keep("r1"), "{kind}");
        assert!(!change(kind).must_keep("r2"), "{kind}");
    }
}

#[test]
fn non_utf8_message_is_a_chg03_error() {
    let s = Scratch::new();
    let (path, c) = s.chain(&[b"base\n", b"bad \xff\xfe\n"]);
    let r = check(&path, Some(&c[0]), &c[1]);
    assert_eq!(result(&r), ResultValue::Fail);
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.rule == "CHG-03" && d.message.contains("not UTF-8")),
        "{:?}",
        r.diagnostics
    );
}

/// A tree of `(mode, path, object ID)` blobs; a path has at most one directory.
fn tree(s: &Scratch, files: &[(&str, &str, &str)]) -> String {
    let mut root = String::new();
    let mut directories: BTreeMap<&str, String> = BTreeMap::new();
    for (mode, path, blob) in files {
        let (spec, name) = match path.split_once('/') {
            Some((directory, name)) => (directories.entry(directory).or_default(), name),
            None => (&mut root, *path),
        };
        spec.push_str(&format!("{mode} blob {blob}\t{name}\n"));
    }
    for (directory, spec) in directories {
        let id = s.run(&["mktree"], Some(spec.as_bytes()));
        root.push_str(&format!("040000 tree {id}\t{directory}\n"));
    }
    s.run(&["mktree"], Some(root.as_bytes()))
}

/// The change check of a commit declared `kind` that adds `added` to a tree
/// holding only `manifest`.
fn check_added(
    repository: RepositoryKind,
    kind: &str,
    manifest: &str,
    added: impl Fn(&Scratch) -> Vec<(String, String)>,
) -> Report {
    let s = Scratch::new();
    let small = s.run(&["hash-object", "-w", "--stdin"], Some(b"x\n"));
    let added = added(&s);
    let mut files = vec![("100644", manifest, small.as_str())];
    let before = tree(&s, &files);
    files.extend(
        added
            .iter()
            .map(|(path, blob)| ("100644", path.as_str(), blob.as_str())),
    );
    let after = tree(&s, &files);
    let base = s.run(&["commit-tree", &before, "-m", "base"], None);
    let message = format!("Add\n\nLoJ-Change: {kind}");
    let head = s.run(&["commit-tree", &after, "-p", &base, "-m", &message], None);
    check_repository(&s.bundle_head(&head), Some(&base), &head, None, repository)
}

/// Nine 16 MiB files, over the 128 MiB total, below `directory`.
fn nine_full_files(s: &Scratch, directory: &str) -> Vec<(String, String)> {
    let full = s.run(
        &["hash-object", "-w", "--stdin"],
        Some(&vec![b'x'; 16 * 1024 * 1024]),
    );
    (0..9)
        .map(|i| (format!("{directory}/{i}.jpg"), full.clone()))
        .collect()
}

/// One file over 16 MiB below `directory`.
fn one_oversized_file(s: &Scratch, directory: &str) -> Vec<(String, String)> {
    let big = s.run(
        &["hash-object", "-w", "--stdin"],
        Some(&vec![b'x'; 16 * 1024 * 1024 + 1]),
    );
    vec![(format!("{directory}/big.jpg"), big)]
}

/// CHG-01: files outside the canonical data are not subject to any change
/// kind's check, so their size does not stop it.
#[test]
fn files_outside_the_canonical_data_do_not_use_the_input_budget() {
    for (repository, manifest) in [
        (RepositoryKind::Law, "history.yaml"),
        (RepositoryKind::Registry, "space.yaml"),
    ] {
        for files in [nine_full_files, one_oversized_file] {
            let r = check_added(repository, "auxiliary", manifest, |s| files(s, "docs"));
            assert_eq!(
                result(&r),
                ResultValue::Pass,
                "{repository:?}: {:?}",
                r.diagnostics
            );
        }
    }
}

/// The canonical data keeps its limits: over them the check is incomplete.
#[test]
fn canonical_data_over_the_input_budget_leaves_the_check_incomplete() {
    for (repository, manifest, directory) in [
        (RepositoryKind::Law, "history.yaml", "versions"),
        (RepositoryKind::Registry, "space.yaml", "records"),
    ] {
        for files in [nine_full_files, one_oversized_file] {
            let r = check_added(repository, "metadata", manifest, |s| files(s, directory));
            assert_eq!(result(&r), ResultValue::Incomplete, "{repository:?}");
            assert!(
                r.diagnostics
                    .iter()
                    .any(|d| d.message.contains("input budget")),
                "{:?}",
                r.diagnostics
            );
        }
    }
}

/// Cancellation observed while walking the exported files is reported as a
/// cancellation, not as a git or file-system failure.
#[test]
fn snapshot_cancellation_is_its_own_kind() {
    let s = Scratch::new();
    let b = Bundle::open(&s.bundle(&[("100644", "blob", "history.yaml")])).unwrap();
    let head = b.branch("main").unwrap().unwrap();
    let read = || read_snapshot(&b, &head, RepositoryKind::Law, Links::Refuse);
    let (whole, checkpoints) = crate::cancellation::test_hook::run(None, || read().is_ok());
    assert!(whole);
    assert!(checkpoints > 0, "the walk has checkpoints");
    for at in 1..=checkpoints {
        let (result, _) = crate::cancellation::test_hook::run(Some(at), read);
        assert!(
            matches!(result, Err(ExportError::Cancelled)),
            "checkpoint {at}: {:?}",
            result.err()
        );
    }
}

/// When git fails (not "absent"), the check is incomplete with git's reason,
/// and reports no finding about the data.
#[test]
fn git_failure_is_incomplete_not_a_finding() {
    let s = Scratch::new();
    let (path, c) = s.chain(&[b"base\n", b"head\n\nLoJ-Change: metadata\n"]);
    let b = Bundle::open(&path).unwrap();
    b.break_for_test();
    let r = check_bundle(
        &b,
        Findings::default(),
        Report::default(),
        &Range {
            base: Some(&c[0]),
            head: &c[1],
            legacy_boundary: None,
        },
        RepositoryKind::Law,
        &LIMITS,
        &mut false,
    );
    assert_eq!(result(&r), ResultValue::Incomplete);
    assert!(
        r.diagnostics.iter().all(|d| !d.is_error()),
        "{:?}",
        r.diagnostics
    );
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.class == Class::Undetermined && d.message.starts_with("git failed")),
        "{:?}",
        r.diagnostics
    );
}

/// A refused tree is exported and noted once, even when its commit is both a
/// child and a parent in the range.
#[test]
fn refused_tree_is_noted_once() {
    let s = Scratch::new();
    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(b""));
    let tree = |name: &str| {
        let spec = format!("100644 blob {blob}\t{name}\n");
        s.run(&["mktree"], Some(spec.as_bytes()))
    };
    let (good, bad) = (tree("history.yaml"), tree("a:b"));
    let msg = "m\n\nLoJ-Change: metadata\n";
    let base = s.run(&["commit-tree", &good, "-m", msg], None);
    let mid = s.run(&["commit-tree", &bad, "-p", &base, "-m", msg], None);
    let head = s.run(&["commit-tree", &good, "-p", &mid, "-m", msg], None);
    let r = check(&s.bundle_head(&head), Some(&base), &head);
    assert_eq!(result(&r), ResultValue::Incomplete, "{:?}", r.diagnostics);
    let notes = r
        .diagnostics
        .iter()
        .filter(|d| d.message.starts_with(&format!("{mid}:")))
        .count();
    assert_eq!(notes, 1, "{:?}", r.diagnostics);
}

/// CHG-02 `auxiliary`: the Git file mode reaches the snapshot from the tree,
/// so an executable bit on canonical data fails and one outside it passes.
#[test]
fn auxiliary_compares_file_modes_read_from_the_bundle() {
    let s = Scratch::new();
    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(b"x\n"));
    let tree = |rebuild: &str, generator: &str| {
        let spec =
            format!("{rebuild} blob {blob}\trebuild.yaml\n{generator} blob {blob}\tgen.sh\n");
        s.run(&["mktree"], Some(spec.as_bytes()))
    };
    let msg = "m\n\nLoJ-Change: auxiliary\n";
    let base = s.run(&["commit-tree", &tree("100644", "100644"), "-m", msg], None);
    for (rebuild, generator, expected) in [
        ("100644", "100755", ResultValue::Pass),
        ("100755", "100644", ResultValue::Fail),
    ] {
        let head = s.run(
            &[
                "commit-tree",
                &tree(rebuild, generator),
                "-p",
                &base,
                "-m",
                msg,
            ],
            None,
        );
        let r = check(&s.bundle_head(&head), Some(&base), &head);
        assert_eq!(result(&r), expected, "{:?}", r.diagnostics);
        if expected == ResultValue::Fail {
            assert!(
                r.diagnostics.iter().any(|d| d.rule == "CHG-02"
                    && d.message
                        .contains("file mode of canonical data file rebuild.yaml")),
                "{:?}",
                r.diagnostics
            );
        }
    }
}

/// CHG-02 (CHG-08 of common/v1alpha3): the file mode is read from the tree, so a canonical data file
/// made executable fails every kind, even when the history manifest cannot
/// be used and the rest of the commit stays undetermined.
#[test]
fn file_modes_fail_without_a_usable_history_manifest() {
    let s = Scratch::new();
    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(b"x\n"));
    let history = s.run(&["hash-object", "-w", "--stdin"], Some(b"revisions: [\n"));
    let tree = |main: &str, generator: &str| {
        let spec =
            format!("100644 blob {history}\thistory.yaml\n{generator} blob {blob}\tgen.sh\n");
        let package = format!("{main} blob {blob}\tmain.md\n");
        let package = s.run(&["mktree"], Some(package.as_bytes()));
        let version = format!("040000 tree {package}\tb7k2m9qd\n");
        let version = s.run(&["mktree"], Some(version.as_bytes()));
        let spec = format!("{spec}040000 tree {version}\tversions\n");
        s.run(&["mktree"], Some(spec.as_bytes()))
    };
    let base = s.run(
        &["commit-tree", &tree("100644", "100644"), "-m", "base"],
        None,
    );
    for kind in ["format", "metadata", "correction", "migration"] {
        let msg = format!("m\n\nLoJ-Change: {kind}\nLoJ-Revisions: b7k2m9qd\n");
        let commit = |tree: &str| s.run(&["commit-tree", tree, "-p", &base, "-m", &msg], None);
        let executable = commit(&tree("100755", "100644"));
        let r = check(&s.bundle_head(&executable), Some(&base), &executable);
        assert_eq!(result(&r), ResultValue::Fail, "{kind} {:?}", r.diagnostics);
        // A migration is a rule of common/v1alpha3, which reports the mode
        // under CHG-08; the other kinds here are judged by common/v1alpha1.
        let mode_rule = if kind == "migration" {
            "CHG-08"
        } else {
            "CHG-02"
        };
        assert!(
            r.diagnostics.iter().any(|d| d.rule == mode_rule
                && d.is_error()
                && d.message
                    == "canonical data file versions/b7k2m9qd/main.md has mode 100755, not 100644"),
            "{kind} {:?}",
            r.diagnostics
        );
        if kind != "migration" {
            // Outside the canonical data, the mode is not checked.
            let tool = commit(&tree("100644", "100755"));
            let r = check(&s.bundle_head(&tool), Some(&base), &tool);
            assert_eq!(
                result(&r),
                ResultValue::Incomplete,
                "{kind} {:?}",
                r.diagnostics
            );
        }
    }
}

/// CHG-02 `auxiliary` reads no history manifest: a commit is decided by
/// the bytes alone when `history.yaml` is unreadable, of an unknown
/// `schemaVersion` or names an invalid Revision ID, while every other kind
/// stays undetermined.
#[test]
fn auxiliary_decides_without_a_usable_history_manifest() {
    let s = Scratch::new();
    let tree = |history: &[u8], generator: &[u8]| {
        let h = s.run(&["hash-object", "-w", "--stdin"], Some(history));
        let g = s.run(&["hash-object", "-w", "--stdin"], Some(generator));
        let spec = format!("100644 blob {h}\thistory.yaml\n100644 blob {g}\tgen.sh\n");
        s.run(&["mktree"], Some(spec.as_bytes()))
    };
    let invalid_id = format!(
        "schemaVersion: {}\nrevisions:\n- id: \"../x\"\n  text:\n    status: complete\n",
        crate::repository::HISTORY
    );
    let unusable: [&[u8]; 3] = [
        b"revisions: [\n",
        b"schemaVersion: loj/unknown\n",
        invalid_id.as_bytes(),
    ];
    for unreadable in unusable {
        let base = s.run(
            &["commit-tree", &tree(unreadable, b"a\n"), "-m", "base"],
            None,
        );
        let commit = |tree: &str, kind: &str| {
            let msg = format!("m\n\nLoJ-Change: {kind}\n");
            s.run(&["commit-tree", tree, "-p", &base, "-m", &msg], None)
        };
        let kept = commit(&tree(unreadable, b"b\n"), "auxiliary");
        let r = check(&s.bundle_head(&kept), Some(&base), &kept);
        assert_eq!(result(&r), ResultValue::Pass, "{:?}", r.diagnostics);
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);

        let changed = commit(&tree(b"revisions: [x\n", b"a\n"), "auxiliary");
        let r = check(&s.bundle_head(&changed), Some(&base), &changed);
        assert_eq!(result(&r), ResultValue::Fail, "{:?}", r.diagnostics);
        let found: Vec<_> = r.diagnostics.iter().map(|d| d.rule.as_str()).collect();
        assert_eq!(found, ["CHG-02"], "{:?}", r.diagnostics);
        assert!(r.diagnostics[0]
            .message
            .contains("changes canonical data file history.yaml"));

        // Other kinds read the manifest: undetermined, noted once per commit
        // although `kept` is both a child and a parent here.
        let msg = "m\n\nLoJ-Change: metadata\n";
        let head_tree = tree(unreadable, b"c\n");
        let head = s.run(&["commit-tree", &head_tree, "-p", &kept, "-m", msg], None);
        let r = check(&s.bundle_head(&head), Some(&base), &head);
        assert_eq!(result(&r), ResultValue::Incomplete, "{:?}", r.diagnostics);
        assert!(r.diagnostics.iter().all(|d| !d.is_error()));
        for c in [&kept, &head] {
            let notes = r
                .diagnostics
                .iter()
                .filter(|d| d.message.starts_with(&format!("{c}:")))
                .count();
            assert_eq!(notes, 1, "{c}: {:?}", r.diagnostics);
        }

        // Outside the change check the manifest is still required.
        let b = Bundle::open(&s.bundle_head(&kept)).unwrap();
        assert!(matches!(snapshot(&b, &kept), Err(ExportError::Tree(_))));

        // Either side alone being unusable leaves the other kinds undetermined.
        let usable = format!(
            "schemaVersion: {}\nrevisions: []\n",
            crate::repository::HISTORY
        );
        let readable = s.run(
            &[
                "commit-tree",
                &tree(usable.as_bytes(), b"a\n"),
                "-m",
                "base",
            ],
            None,
        );
        for (from, to) in [
            (unreadable, usable.as_bytes()),
            (usable.as_bytes(), unreadable),
        ] {
            let parent = if from == usable.as_bytes() {
                &readable
            } else {
                &base
            };
            let child = s.run(
                &["commit-tree", &tree(to, b"d\n"), "-p", parent, "-m", msg],
                None,
            );
            let r = check(&s.bundle_head(&child), Some(parent), &child);
            assert_eq!(result(&r), ResultValue::Incomplete, "{:?}", r.diagnostics);
            let side = if to == unreadable { &child } else { parent };
            let found: Vec<_> = r
                .diagnostics
                .iter()
                .map(|d| (d.class, &d.message))
                .collect();
            assert!(
                matches!(found.as_slice(), [(Class::Undetermined, m)] if m.starts_with(&format!("{side}:"))),
                "{found:?}"
            );
        }
    }
}

/// A directory named `history.yaml` is no manifest, not an unreadable one.
#[test]
fn history_directory_is_no_manifest() {
    let s = Scratch::new();
    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(b"x\n"));
    let inner = format!("100644 blob {blob}\tx\n");
    let inner = s.run(&["mktree"], Some(inner.as_bytes()));
    let outer = format!("040000 tree {inner}\thistory.yaml\n");
    let outer = s.run(&["mktree"], Some(outer.as_bytes()));
    let path = s.bundle_tree(&outer);
    let b = Bundle::open(&path).unwrap();
    let head = b.branch("main").unwrap().unwrap();
    let snap = snapshot(&b, &head).unwrap();
    assert!(snap.history.is_none() && snap.history_bytes.is_none());
    assert!(snap.manifest_error.is_none());
}

/// Without `base`, every commit reachable from `head` is checked from the
/// commits without a parent on. In a history with two roots, the merge
/// commit joining them and each root that does not declare `revisionAdd`
/// fail CHG-03 without being compared, so no CHG-02 finding (not even the
/// mode of the executable file) is reported.
#[test]
fn without_base_the_whole_history_from_each_root_is_checked() {
    let s = Scratch::new();
    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(b""));
    let tree = |mode: &str| {
        let spec = format!("{mode} blob {blob}\thistory.yaml\n");
        s.run(&["mktree"], Some(spec.as_bytes()))
    };
    let (plain, executable) = (tree("100644"), tree("100755"));
    let commit = |tree: &str, parents: &[&str], msg: &str| {
        let mut args = vec!["commit-tree", tree];
        for p in parents {
            args.extend(["-p", p]);
        }
        args.extend(["-m", msg]);
        s.run(&args, None)
    };
    let first = commit(&plain, &[], "first\n\nLoJ-Change: format\n");
    let other = commit(&executable, &[], "other\n\nLoJ-Change: metadata\n");
    let merge = commit(&plain, &[&first, &other], "m\n\nLoJ-Change: format\n");
    let r = check(&s.bundle_head(&merge), None, &merge);
    assert_eq!(result(&r), ResultValue::Fail, "{:?}", r.diagnostics);
    let errors: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| (d.rule.as_str(), d.message.as_str()))
        .collect();
    assert!(
        errors.iter().all(|(rule, _)| *rule == "CHG-03"),
        "{errors:?}"
    );
    assert!(
        errors.contains(&("CHG-03", "merge commits are not permitted")),
        "{errors:?}"
    );
    assert_eq!(
        errors
            .iter()
            .filter(|e| e.1 == "first law commit must declare revisionAdd")
            .count(),
        2,
        "{errors:?}"
    );
    let at = |c: &str| at_of(&r, c);
    assert_eq!(
        (at(&first), at(&other), at(&merge)),
        (1, 1, 1),
        "{errors:?}"
    );
    // With `base`, the commits up to it are not checked.
    let r = check(&s.bundle_head(&merge), Some(&first), &merge);
    assert_eq!(at_of(&r, &first), 0, "{:?}", r.diagnostics);
    assert_eq!(at_of(&r, &other), 1, "{:?}", r.diagnostics);
}

/// A commit with two children is compared with each of them, although its
/// snapshot is dropped from the cache after its last comparison.
#[test]
fn a_parent_of_two_children_is_compared_with_each() {
    let s = Scratch::new();
    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(b""));
    let tree = |mode: &str| {
        let spec = format!("{mode} blob {blob}\thistory.yaml\n");
        s.run(&["mktree"], Some(spec.as_bytes()))
    };
    let (plain, executable) = (tree("100644"), tree("100755"));
    let commit = |tree: &str, parents: &[&str], msg: &str| {
        let mut args = vec!["commit-tree", tree];
        for p in parents {
            args.extend(["-p", p]);
        }
        args.extend(["-m", msg]);
        s.run(&args, None)
    };
    let root = commit(&plain, &[], "root\n\nLoJ-Change: revisionAdd\n");
    let left = commit(&executable, &[&root], "left\n\nLoJ-Change: metadata\n");
    let right = commit(&executable, &[&root], "right\n\nLoJ-Change: metadata\n");
    let merge = commit(&plain, &[&left, &right], "m\n\nLoJ-Change: format\n");
    let r = check(&s.bundle_head(&merge), None, &merge);
    let mode = |c: &str| {
        r.diagnostics.iter().any(|d| {
            d.rule == "CHG-02"
                && d.message.contains("has mode 100755")
                && d.location.as_ref().and_then(|l| l.get("file"))
                    == Some(&json!(format!("commit {c}")))
        })
    };
    assert!(mode(&left) && mode(&right), "{:?}", r.diagnostics);
    assert_eq!(at_of(&r, &merge), 1, "{:?}", r.diagnostics);
}

/// A refused parent with two children is noted once, although both
/// children compare with it and its cache entry is dropped after the last.
#[test]
fn a_refused_parent_of_two_children_is_noted_once() {
    let s = Scratch::new();
    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(b""));
    let tree = |name: &str| {
        let spec = format!("100644 blob {blob}\t{name}\n");
        s.run(&["mktree"], Some(spec.as_bytes()))
    };
    let (good, bad) = (tree("history.yaml"), tree("a:b"));
    let commit = |tree: &str, parents: &[&str], msg: &str| {
        let mut args = vec!["commit-tree", tree];
        for p in parents {
            args.extend(["-p", p]);
        }
        args.extend(["-m", msg]);
        s.run(&args, None)
    };
    let root = commit(&bad, &[], "root\n\nLoJ-Change: revisionAdd\n");
    let left = commit(&good, &[&root], "left\n\nLoJ-Change: metadata\n");
    let right = commit(&good, &[&root], "right\n\nLoJ-Change: metadata\n");
    let merge = commit(&good, &[&left, &right], "m\n\nLoJ-Change: format\n");
    let r = check(&s.bundle_head(&merge), None, &merge);
    assert_eq!(result(&r), ResultValue::Fail, "{:?}", r.diagnostics);
    let notes = r
        .diagnostics
        .iter()
        .filter(|d| d.message.starts_with(&format!("{root}: tree refused")))
        .count();
    assert_eq!(notes, 1, "{:?}", r.diagnostics);
}

/// The check with `limits` in place of [`LIMITS`].
fn check_with(path: &Path, base: Option<&str>, head: &str, limits: &Limits) -> Report {
    let b = Bundle::open(path).unwrap();
    let range = Range {
        base,
        head,
        legacy_boundary: None,
    };
    check_bundle(
        &b,
        Findings::default(),
        Report::default(),
        &range,
        RepositoryKind::Law,
        limits,
        &mut false,
    )
}

fn undetermined_by(r: &Report, message: &str) -> bool {
    r.diagnostics
        .iter()
        .any(|d| d.rule == "CHG-02" && d.class == Class::Undetermined && d.message == message)
}

fn limits(commits: usize, duration: Duration) -> Limits {
    Limits {
        commits,
        duration,
        elapsed: LIMITS.elapsed,
    }
}

/// Up to the commit limit every commit is checked; one commit more and none
/// is, so the check is incomplete without the finding of any commit, with
/// or without `base`.
#[test]
fn the_commit_limit_makes_the_check_incomplete() {
    let s = Scratch::new();
    let (path, c) = s.chain(&[
        b"first\n\nLoJ-Change: revisionAdd\n",
        b"second\n\nLoJ-Change: metadata\n",
        b"third\n",
    ]);
    // Three commits without base, two after `base`: at the limit, the
    // third commit's missing `LoJ-Change` is found.
    for (base, n) in [(None, 3), (Some(c[0].as_str()), 2)] {
        let r = check_with(&path, base, &c[2], &limits(n, LIMITS.duration));
        assert_eq!(result(&r), ResultValue::Fail, "{:?}", r.diagnostics);
        assert_eq!(at_of(&r, &c[2]), 1, "{:?}", r.diagnostics);
        let r = check_with(&path, base, &c[2], &limits(n - 1, LIMITS.duration));
        assert_eq!(result(&r), ResultValue::Incomplete, "{:?}", r.diagnostics);
        assert!(
            r.diagnostics.iter().all(|d| !d.is_error()),
            "{:?}",
            r.diagnostics
        );
        let why = format!("more than {} commits to check", n - 1);
        assert!(undetermined_by(&r, &why), "{:?}", r.diagnostics);
        assert_eq!(r.target["commit"], c[2]);
    }
}

/// Past the time limit, the check stops before the next commit with an
/// undetermined note. With no finding yet it is incomplete.
#[test]
fn the_time_limit_makes_the_check_incomplete() {
    let s = Scratch::new();
    let (path, c) = s.chain(&[b"first\n\nLoJ-Change: revisionAdd\n", b"second\n"]);
    let r = check_with(&path, None, &c[1], &limits(LIMITS.commits, Duration::ZERO));
    assert_eq!(result(&r), ResultValue::Incomplete, "{:?}", r.diagnostics);
    assert!(
        r.diagnostics.iter().all(|d| !d.is_error()),
        "{:?}",
        r.diagnostics
    );
    let why = "the change check ran longer than 0 s";
    assert!(undetermined_by(&r, why), "{:?}", r.diagnostics);
    // Within the limit, the same input is decided.
    let r = check_with(&path, None, &c[1], &LIMITS);
    assert_eq!(result(&r), ResultValue::Fail, "{:?}", r.diagnostics);
}

/// A finding made before the time limit passed is kept: a violation found
/// is a violation whatever the unchecked commits hold, so the check fails
/// (fail > incomplete) and the note says why the rest was not checked.
#[test]
fn a_finding_before_the_time_limit_still_fails_the_check() {
    thread_local! {
        static CALLS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    // No time has passed before the first commit; the limit has passed
    // before the second.
    fn clock(_: Instant) -> Duration {
        CALLS.with(|n| {
            n.set(n.get() + 1);
            if n.get() == 1 {
                Duration::ZERO
            } else {
                Duration::MAX
            }
        })
    }
    let s = Scratch::new();
    let (path, c) = s.chain(&[b"first\n", b"second\n"]);
    let limits = Limits {
        elapsed: clock,
        ..limits(LIMITS.commits, LIMITS.duration)
    };
    let r = check_with(&path, None, &c[1], &limits);
    assert_eq!(CALLS.with(std::cell::Cell::get), 2);
    assert_eq!(result(&r), ResultValue::Fail, "{:?}", r.diagnostics);
    assert_eq!(at_of(&r, &c[0]), 1, "{:?}", r.diagnostics);
    assert_eq!(at_of(&r, &c[1]), 0, "{:?}", r.diagnostics);
    let why = "the change check ran longer than 3600 s";
    assert!(undetermined_by(&r, why), "{:?}", r.diagnostics);
}

/// The errors reported at `commit` (the change check's `location.file`).
fn at_of(r: &Report, commit: &str) -> usize {
    let file = format!("commit {commit}");
    r.diagnostics
        .iter()
        .filter(|d| {
            d.is_error()
                && d.location
                    .as_ref()
                    .and_then(|l| l.get("file"))
                    .and_then(Value::as_str)
                    == Some(file.as_str())
        })
        .count()
}

#[test]
fn registry_metadata_ignores_an_executable_invalid_law_manifest() {
    let s = Scratch::new();
    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(b"bad: ["));
    let tree = s.run(
        &["mktree"],
        Some(format!("100755 blob {blob}\thistory.yaml\n").as_bytes()),
    );
    let head = s.run(
        &[
            "commit-tree",
            &tree,
            "-m",
            "registry root\n\nLoJ-Change: metadata",
        ],
        None,
    );
    let r = check_repository(
        &s.bundle_head(&head),
        None,
        &head,
        None,
        RepositoryKind::Registry,
    );
    assert_eq!(result(&r), ResultValue::Pass, "{:?}", r.diagnostics);
}

/// A commit of the given tree, parents and message.
fn commit_of(s: &Scratch, tree: &str, parents: &[&str], msg: &str) -> String {
    let mut args = vec!["commit-tree", tree];
    for p in parents {
        args.extend(["-p", p]);
    }
    args.extend(["-m", msg]);
    s.run(&args, None)
}

fn errors(r: &Report) -> Vec<(String, String)> {
    r.diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| (d.rule.clone(), d.message.clone()))
        .collect()
}

/// With a legacy boundary, the boundary and its ancestors (without
/// declarations, with a merge commit) are not checked, and the canonical
/// commit on the boundary is a first commit: it must declare `revisionAdd`
/// and is compared with no record, not with the tree of the boundary (whose
/// `history.yaml` it would otherwise change). A `base` among the legacy
/// commits checks from the first commit on.
#[test]
fn a_legacy_boundary_excludes_the_legacy_commits() {
    let s = Scratch::new();
    let blob = |text: &[u8]| s.run(&["hash-object", "-w", "--stdin"], Some(text));
    let tree = |text: &[u8]| {
        let spec = format!("100644 blob {}\thistory.yaml\n", blob(text));
        s.run(&["mktree"], Some(spec.as_bytes()))
    };
    let (legacy_tree, other_tree) = (tree(b"old: 1\n"), tree(b"old: 2\n"));
    let empty = s.run(&["mktree"], Some(b""));
    let root = commit_of(&s, &legacy_tree, &[], "legacy root\n");
    let side = commit_of(&s, &other_tree, &[&root], "legacy side\n");
    let boundary = commit_of(&s, &legacy_tree, &[&root, &side], "legacy merge\n");
    // The first commit removes the legacy file: compared with the tree of
    // the boundary, it would change a history manifest that has no record.
    let first = commit_of(
        &s,
        &empty,
        &[&boundary],
        "first\n\nLoJ-Change: revisionAdd\n",
    );
    let path = s.bundle_head(&first);
    let with = |base: Option<&str>, boundary: Option<&str>| {
        check_repository(&path, base, &first, boundary, RepositoryKind::Law)
    };
    for base in [None, Some(root.as_str()), Some(boundary.as_str())] {
        let r = with(base, Some(&boundary));
        assert_eq!(
            result(&r),
            ResultValue::Pass,
            "{base:?} {:?}",
            r.diagnostics
        );
    }
    // Without the boundary, the legacy commits are reported.
    let r = with(None, None);
    assert_eq!(result(&r), ResultValue::Fail);
    for c in [&root, &side, &boundary] {
        assert_eq!(at_of(&r, c), 1, "{:?}", r.diagnostics);
    }
    // A first commit on the boundary declares revisionAdd.
    let format = commit_of(&s, &empty, &[&boundary], "fmt\n\nLoJ-Change: format\n");
    let r = check_repository(
        &s.bundle_head(&format),
        None,
        &format,
        Some(&boundary),
        RepositoryKind::Law,
    );
    assert_eq!(
        errors(&r),
        [(
            "CHG-03".to_owned(),
            "first law commit must declare revisionAdd".to_owned()
        )]
    );
    // A later commit is compared with its canonical parent as before.
    let second = commit_of(&s, &empty, &[&first], "second\n\nLoJ-Change: format\n");
    let r = check_repository(
        &s.bundle_head(&second),
        None,
        &second,
        Some(&boundary),
        RepositoryKind::Law,
    );
    assert_eq!(result(&r), ResultValue::Pass, "{:?}", r.diagnostics);
}

/// A branch merged in from another parent is canonical unless it is
/// reached from the boundary: its commits are checked, and a commit on a
/// legacy commit other than the boundary is compared with no record.
#[test]
fn a_merged_branch_is_canonical_unless_reached_from_the_boundary() {
    let s = Scratch::new();
    let empty = s.run(&["mktree"], Some(b""));
    let root = commit_of(&s, &empty, &[], "legacy root\n");
    let boundary = commit_of(&s, &empty, &[&root], "legacy\n");
    let first = commit_of(&s, &empty, &[&boundary], "a\n\nLoJ-Change: revisionAdd\n");
    // Starts on the legacy root, which is not the boundary, and declares
    // nothing: it is a canonical commit and is reported.
    let stray = commit_of(&s, &empty, &[&root], "undeclared\n");
    let merge = commit_of(&s, &empty, &[&first, &stray], "m\n\nLoJ-Change: format\n");
    let r = check_repository(
        &s.bundle_head(&merge),
        None,
        &merge,
        Some(&boundary),
        RepositoryKind::Law,
    );
    assert_eq!(result(&r), ResultValue::Fail);
    assert_eq!(at_of(&r, &stray), 1, "{:?}", r.diagnostics);
    assert_eq!(at_of(&r, &merge), 1, "{:?}", r.diagnostics);
    assert_eq!(at_of(&r, &first), 0, "{:?}", r.diagnostics);
    assert_eq!(at_of(&r, &root), 0, "{:?}", r.diagnostics);
    assert_eq!(at_of(&r, &boundary), 0, "{:?}", r.diagnostics);
}

/// A merge commit with the boundary as one of its parents is a canonical
/// commit: it fails CHG-03 as a merge commit and is not a first commit,
/// while the boundary itself is still not reported.
#[test]
fn a_merge_commit_on_the_boundary_is_reported() {
    let s = Scratch::new();
    let empty = s.run(&["mktree"], Some(b""));
    let boundary = commit_of(&s, &empty, &[], "legacy\n");
    let first = commit_of(&s, &empty, &[&boundary], "a\n\nLoJ-Change: revisionAdd\n");
    let merge = commit_of(
        &s,
        &empty,
        &[&first, &boundary],
        "m\n\nLoJ-Change: revisionAdd\n",
    );
    let r = check_repository(
        &s.bundle_head(&merge),
        None,
        &merge,
        Some(&boundary),
        RepositoryKind::Law,
    );
    assert_eq!(result(&r), ResultValue::Fail);
    assert_eq!(
        errors(&r),
        [(
            "CHG-03".to_owned(),
            "merge commits are not permitted".to_owned()
        )]
    );
    assert_eq!(at_of(&r, &merge), 1, "{:?}", r.diagnostics);
    assert_eq!(at_of(&r, &boundary), 0, "{:?}", r.diagnostics);
}

/// A boundary that is absent, `head` itself, not reached from `head`, or
/// given for a registry fails CHG-03 once, and no commit is checked. An
/// invalid revision is absent, not a git failure.
#[test]
fn an_unusable_legacy_boundary_fails_without_checking_commits() {
    let s = Scratch::new();
    let empty = s.run(&["mktree"], Some(b""));
    let root = commit_of(&s, &empty, &[], "legacy\n");
    let head = commit_of(&s, &empty, &[&root], "undeclared\n");
    // In the bundle, but a child of `head`, not an ancestor.
    let elsewhere = commit_of(&s, &empty, &[&head], "later\n");
    let path = s.bundle_head(&elsewhere);
    let absent = "0123456789abcdef0123456789abcdef01234567";
    for (boundary, kind, problem) in [
        (absent, RepositoryKind::Law, "is not a commit in the bundle"),
        (
            "--all",
            RepositoryKind::Law,
            "is not a commit in the bundle",
        ),
        (head.as_str(), RepositoryKind::Law, "is head itself"),
        (
            elsewhere.as_str(),
            RepositoryKind::Law,
            "is not reachable from head",
        ),
        (
            root.as_str(),
            RepositoryKind::Registry,
            "registry repository",
        ),
    ] {
        let r = check_repository(&path, None, &head, Some(boundary), kind);
        assert_eq!(result(&r), ResultValue::Fail, "{boundary}");
        let found = errors(&r);
        assert_eq!(found.len(), 1, "{boundary}: {found:?}");
        assert_eq!(found[0].0, "CHG-03");
        assert!(found[0].1.contains(problem), "{boundary}: {found:?}");
    }
}

#[test]
fn only_the_law_root_may_create_whole_rebuild_metadata_as_revision_add() {
    let s = Scratch::new();
    let blob = s.run(
        &["hash-object", "-w", "--stdin"],
        Some(b"schemaVersion: loj-rebuild/v1alpha1"),
    );
    let tree = s.run(
        &["mktree"],
        Some(format!("100644 blob {blob}\trebuild.yaml\n").as_bytes()),
    );
    let message = "root\n\nLoJ-Change: revisionAdd";
    let head = s.run(&["commit-tree", &tree, "-m", message], None);
    let r = check(&s.bundle_head(&head), None, &head);
    assert_eq!(result(&r), ResultValue::Pass, "{:?}", r.diagnostics);
    let empty = s.run(&["mktree"], Some(b""));
    let root = s.run(&["commit-tree", &empty, "-m", message], None);
    let child = s.run(&["commit-tree", &tree, "-p", &root, "-m", message], None);
    let r = check(&s.bundle_head(&child), None, &child);
    assert!(r
        .diagnostics
        .iter()
        .any(|d| d.rule == "CHG-02" && d.message.contains("unrelated rebuild data")));
}

/// Without `base`, a lone first commit is compared with no record before
/// it: `revisionAdd` of an executable canonical data file fails CHG-02.
#[test]
fn without_base_a_first_commit_is_checked_against_no_record() {
    let s = Scratch::new();
    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(b""));
    let spec = format!("100755 blob {blob}\thistory.yaml\n");
    let tree = s.run(&["mktree"], Some(spec.as_bytes()));
    let msg = "first\n\nLoJ-Change: revisionAdd\n";
    let first = s.run(&["commit-tree", &tree, "-m", msg], None);
    let r = check(&s.bundle_head(&first), None, &first);
    assert_eq!(result(&r), ResultValue::Fail, "{:?}", r.diagnostics);
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.rule == "CHG-02" && d.message.contains("has mode 100755")),
        "{:?}",
        r.diagnostics
    );
    assert_eq!(r.target["commit"], first);
    // A `head` missing from the bundle stays undetermined.
    let r = check(&s.bundle_head(&first), None, &"0".repeat(40));
    assert_eq!(result(&r), ResultValue::Incomplete, "{:?}", r.diagnostics);
}

/// CHG-03 (common/v1alpha3): a `base` that is not in the repository, is
/// `head` itself or is not reachable from `head` leaves the range unknown:
/// no commit is checked, and the check fails rather than passing or being
/// incomplete. With an unsuitable boundary too, both are reported, the
/// boundary under common/v1alpha1 as before.
#[test]
fn an_unsuitable_base_fails_without_checking_any_commit() {
    let s = Scratch::new();
    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(b""));
    let spec = format!("100755 blob {blob}\thistory.yaml\n");
    let tree = s.run(&["mktree"], Some(spec.as_bytes()));
    let msg = "first\n\nLoJ-Change: revisionAdd\n";
    let first = s.run(&["commit-tree", &tree, "-m", msg], None);
    let msg = "second\n\nLoJ-Change: metadata\n";
    let second = s.run(&["commit-tree", &tree, "-p", &first, "-m", msg], None);
    // Another root, not reachable from `second`.
    let other = s.run(&["commit-tree", &tree, "-m", "other root"], None);
    let bundle = s.bundle_two(&second, &other);
    // CHG-07 of common/v1alpha3 (split out of CHG-03).
    let chg07 = || ("CHG-07".to_owned(), "common/v1alpha3".to_owned());
    let range_findings = |r: &Report| {
        r.diagnostics
            .iter()
            .map(|d| (d.rule.clone(), d.schema_version.clone()))
            .collect::<Vec<_>>()
    };
    for base in [second.clone(), "0".repeat(40), other.clone()] {
        let r = check(&bundle, Some(&base), &second);
        assert_eq!(result(&r), ResultValue::Fail, "{base}: {:?}", r.diagnostics);
        // The executable history.yaml of the first commit is not checked.
        assert_eq!(range_findings(&r), [chg07()], "{base}");
    }
    let r = check_repository(
        &bundle,
        Some(&second),
        &second,
        Some(&second),
        RepositoryKind::Law,
    );
    assert_eq!(result(&r), ResultValue::Fail);
    assert_eq!(
        range_findings(&r),
        [chg07(), ("CHG-03".to_owned(), "common/v1alpha1".to_owned())]
    );
    // A suitable `base` checks the commits after it (the empty history
    // manifest cannot be read, so the check is incomplete, but not failed).
    let r = check(&bundle, Some(&first), &second);
    assert_eq!(result(&r), ResultValue::Incomplete, "{:?}", r.diagnostics);
    assert!(r
        .diagnostics
        .iter()
        .all(|d| d.rule != "CHG-03" && d.rule != "CHG-07"));
}

/// CHG-02: a symbolic link or submodule as canonical data fails the commit
/// that adds or changes it, by its mode alone; it is never followed or
/// read. Outside the canonical data it does not stop the check. A link the
/// commit leaves untouched is not failed again, but the data it stands for
/// cannot be read, so a comparison that reads the data is undetermined.
#[test]
fn links_and_submodules_are_judged_by_mode() {
    let s = Scratch::new();
    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(b"x\n"));
    let target = s.run(&["hash-object", "-w", "--stdin"], Some(b"elsewhere"));
    let other = s.run(&["hash-object", "-w", "--stdin"], Some(b"other"));
    let root = s.run(
        &["commit-tree", &s.run(&["mktree"], Some(b"")), "-m", "r"],
        None,
    );
    let tree = |entries: &[(&str, &String)]| {
        let mut spec = String::new();
        for (name, entry) in entries {
            spec.push_str(&format!("{entry}\t{name}\n"));
        }
        s.run(&["mktree"], Some(spec.as_bytes()))
    };
    let regular = format!("100644 blob {blob}");
    let link = format!("120000 blob {target}");
    let relinked = format!("120000 blob {other}");
    let submodule = format!("160000 commit {root}");
    let commit = |tree: &str, parent: &str, kind: &str| {
        let msg = format!("m\n\nLoJ-Change: {kind}\n");
        s.run(&["commit-tree", tree, "-p", parent, "-m", &msg], None)
    };
    let base = s.run(
        &[
            "commit-tree",
            &tree(&[("rebuild.yaml", &regular), ("gen.sh", &regular)]),
            "-m",
            "base",
        ],
        None,
    );
    let mode = |path: &str, m: &str| format!("canonical data file {path} has mode {m}, not 100644");
    for (kind, entries, expected, message) in [
        // Added as canonical data: fails, whatever the kind.
        (
            "auxiliary",
            [("rebuild.yaml", &link), ("gen.sh", &regular)],
            ResultValue::Fail,
            None,
        ),
        (
            "metadata",
            [("rebuild.yaml", &link), ("gen.sh", &regular)],
            ResultValue::Fail,
            Some(mode("rebuild.yaml", "120000")),
        ),
        (
            "metadata",
            [("rebuild.yaml", &submodule), ("gen.sh", &regular)],
            ResultValue::Fail,
            Some(mode("rebuild.yaml", "160000")),
        ),
        // Outside the canonical data: no finding, and the check is made.
        (
            "auxiliary",
            [("rebuild.yaml", &regular), ("gen.sh", &link)],
            ResultValue::Pass,
            None,
        ),
        (
            "auxiliary",
            [("rebuild.yaml", &regular), ("gen.sh", &submodule)],
            ResultValue::Pass,
            None,
        ),
    ] {
        let head = commit(&tree(&entries), &base, kind);
        let r = check(&s.bundle_head(&head), Some(&base), &head);
        assert_eq!(
            result(&r),
            expected,
            "{kind} {entries:?} {:?}",
            r.diagnostics
        );
        assert!(
            !r.diagnostics
                .iter()
                .any(|d| d.message.contains("tree refused")),
            "{:?}",
            r.diagnostics
        );
        if let Some(message) = message {
            assert!(
                r.diagnostics
                    .iter()
                    .any(|d| d.rule == "CHG-02" && d.is_error() && d.message == message),
                "{:?}",
                r.diagnostics
            );
        }
    }
    // A link already in the parent.
    let linked = commit(
        &tree(&[("rebuild.yaml", &link), ("gen.sh", &regular)]),
        &base,
        "metadata",
    );
    for (entries, kind, expected) in [
        // Untouched: not failed again, but the data cannot be read.
        (
            [("rebuild.yaml", &link), ("gen.sh", &link)],
            "metadata",
            ResultValue::Incomplete,
        ),
        // auxiliary reads nothing and compares the link as an entry.
        (
            [("rebuild.yaml", &link), ("gen.sh", &link)],
            "auxiliary",
            ResultValue::Pass,
        ),
        (
            [("rebuild.yaml", &relinked), ("gen.sh", &regular)],
            "auxiliary",
            ResultValue::Fail,
        ),
        // Changed to another target: fails by mode.
        (
            [("rebuild.yaml", &relinked), ("gen.sh", &regular)],
            "metadata",
            ResultValue::Fail,
        ),
        // Back to a regular file: the parent's data cannot be read.
        (
            [("rebuild.yaml", &regular), ("gen.sh", &regular)],
            "metadata",
            ResultValue::Incomplete,
        ),
    ] {
        let head = commit(&tree(&entries), &linked, kind);
        let r = check(&s.bundle_head(&head), Some(&linked), &head);
        assert_eq!(
            result(&r),
            expected,
            "{kind} {entries:?} {:?}",
            r.diagnostics
        );
    }
}

/// VAL-03 (common/v1alpha3): `base` and `legacyBoundary` are recorded as
/// given, each only when given and nonempty, and only in a report of
/// common/v1alpha3; a merged report keeps the values of the first.
#[test]
fn the_given_range_is_recorded_only_in_a_report_of_common_v1alpha3() {
    let range = |base, legacy_boundary| Range {
        base,
        head: "h",
        legacy_boundary,
    };
    let fields = |r: &Report| {
        (
            r.target.get("base").cloned(),
            r.target.get("legacyBoundary").cloned(),
        )
    };
    for (base, boundary) in [
        (Some("b"), Some("l")),
        (Some("b"), None),
        (None, Some("l")),
        (None, None),
        (Some(""), Some("")),
    ] {
        let want = (
            base.filter(|b| !b.is_empty()).map(|b| json!(b)),
            boundary.filter(|b| !b.is_empty()).map(|b| json!(b)),
        );
        // Compared under common/v1alpha3.
        let mut r = Report::default();
        record_range(&mut r, &range(base, boundary), true);
        assert_eq!(fields(&r), want, "{base:?} {boundary:?}");
        // A diagnostic of common/v1alpha3.
        let mut r = Report::default();
        r.diagnostics.push(crate::common::Diagnostic::error(
            "CHG-03",
            "common/v1alpha3",
            "x",
        ));
        record_range(&mut r, &range(base, boundary), false);
        assert_eq!(fields(&r), want, "{base:?} {boundary:?}");
        // A report of common/v1alpha1.
        let mut r = Report::default();
        r.diagnostics
            .push(crate::common::Diagnostic::error("CHG-03", COMMON, "x"));
        record_range(&mut r, &range(base, boundary), false);
        assert_eq!(fields(&r), (None, None), "{base:?} {boundary:?}");
    }
    let mut first = Report::default();
    record_range(&mut first, &range(Some("b1"), Some("l1")), true);
    let mut second = Report::default();
    record_range(&mut second, &range(Some("b2"), Some("l2")), true);
    first.merge(second);
    assert_eq!(fields(&first), (Some(json!("b1")), Some(json!("l1"))));
}

/// CHG-06 (CHG-03 before common/v1alpha3): a merge commit and a first
/// commit declaring another kind are not compared, so they are reported under
/// the rules their own tree is read by (CORE-05). A history-only Record fits
/// rows 1, 3, 4, 5 and 11: every row processed, it takes row 11 (common/v1alpha3);
/// with rows 1 and 4 only, row 1 (common/v1alpha1).
#[test]
fn uncompared_commits_follow_the_combination_of_their_tree() {
    let s = Scratch::new();
    let history = s.run(
        &["hash-object", "-w", "--stdin"],
        Some(b"schemaVersion: loj-history/v1alpha1\nrecord: {id: a7k2m9qd3x}\nrevisions: []\n"),
    );
    let spec = format!("100644 blob {history}\thistory.yaml\n");
    let tree = s.run(&["mktree"], Some(spec.as_bytes()));
    let first = s.run(
        &[
            "commit-tree",
            &tree,
            "-m",
            "first\n\nLoJ-Change: metadata\n",
        ],
        None,
    );
    let side = s.run(
        &[
            "commit-tree",
            &tree,
            "-p",
            &first,
            "-m",
            "side\n\nLoJ-Change: auxiliary\n",
        ],
        None,
    );
    let merge = s.run(
        &[
            "commit-tree",
            &tree,
            "-p",
            &first,
            "-p",
            &side,
            "-m",
            "m\n\nLoJ-Change: auxiliary\n",
        ],
        None,
    );
    let bundle = s.bundle_head(&merge);
    let errors = |r: &Report| {
        let mut errors: Vec<_> = r
            .diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| (d.rule.clone(), d.schema_version.clone(), d.message.clone()))
            .collect();
        errors.sort();
        errors
    };
    let expected = |rule: &str, common: &str| {
        let mut e: Vec<_> = [
            "first law commit must declare revisionAdd",
            "merge commits are not permitted",
        ]
        .iter()
        .map(|m| (rule.to_owned(), common.to_owned(), (*m).to_owned()))
        .collect();
        e.sort();
        e
    };
    let r = check(&bundle, None, &merge);
    assert_eq!(result(&r), ResultValue::Fail);
    assert_eq!(errors(&r), expected("CHG-06", "common/v1alpha3"));
    let r = crate::common::combination::with_rows(&BTreeSet::from([1, 4]), || {
        check(&bundle, None, &merge)
    });
    assert_eq!(result(&r), ResultValue::Fail);
    assert_eq!(errors(&r), expected("CHG-03", COMMON));
}

/// The bundle and the two commits of a law repository of one revision, moved
/// from `(history, loj)` and main text to another by a commit of `kind`.
fn moved(
    kind: &str,
    from: (&str, &str, &str),
    to: (&str, &str, &str),
) -> (Scratch, std::path::PathBuf, String, String) {
    let s = Scratch::new();
    let blob = |text: &str| s.run(&["hash-object", "-w", "--stdin"], Some(text.as_bytes()));
    let tree = |(history, loj, main): (&str, &str, &str)| {
        let history = blob(&format!(
            "schemaVersion: {history}\nrecord: {{id: 8ab2m4d9cd}}\nrevisions:\n  - {{id: c4f7h2k9, origin: enactment, status: active, text: {{status: complete}}}}\n"
        ));
        let law = blob(&format!(
            "schemaVersion: {loj}\nlaw: {{id: 8ab2m4d9cd, title: 架空法, type: act, number: null, promulgatedAt: null, language: ja}}\ndocuments:\n  - {{path: main.md, parent: main}}\n"
        ));
        let main = blob(main);
        let package = format!("100644 blob {law}\tlaw.yaml\n100644 blob {main}\tmain.md\n");
        let package = s.run(&["mktree"], Some(package.as_bytes()));
        let versions = format!("040000 tree {package}\tc4f7h2k9\n");
        let versions = s.run(&["mktree"], Some(versions.as_bytes()));
        let root =
            format!("100644 blob {history}\thistory.yaml\n040000 tree {versions}\tversions\n");
        s.run(&["mktree"], Some(root.as_bytes()))
    };
    let base = commit_of(&s, &tree(from), &[], "base");
    let message = format!("Move\n\nLoJ-Change: {kind}\n");
    let head = commit_of(&s, &tree(to), &[&base], &message);
    let bundle = s.bundle_head(&head);
    (s, bundle, base, head)
}

/// CHG-09 (common/v1alpha4): packages move from loj/v1alpha4 to v1alpha5 with
/// their ruby tags and links, below a manifest of loj-history/v1alpha3 that
/// stays as it is. The rules are those of the later common version.
#[test]
fn packages_move_to_v1alpha5_below_the_later_manifest() {
    const H2: &str = "loj-history/v1alpha2";
    const H3: &str = "loj-history/v1alpha3";
    const V3: &str = "loj/v1alpha3";
    const V4: &str = "loj/v1alpha4";
    const V5: &str = "loj/v1alpha5";
    let text = |body: &str| {
        format!("# 第一条\n<!-- loj:paragraph number=1 -->\n{body}\n<!-- loj:end-paragraph -->\n")
    };
    let plain = text("<ruby>雲<rt>くも</rt></ruby>は[第一条](lojref:main/article/1)による。");
    let other = text("雨は第一条による。");
    // The text that the next version reads as another AST: a deleted item.
    let item = |attribute: &str| {
        text(&format!(
            "本文。\n<!-- loj:item number=1{attribute} -->\n一　削除\n<!-- loj:end-item -->"
        ))
    };
    let (live, deleted) = (item(""), item(" status=deleted"));
    let found = |kind: &str, from: (&str, &str, &String), to: (&str, &str, &String)| {
        let (_s, bundle, base, head) = moved(kind, (from.0, from.1, from.2), (to.0, to.1, to.2));
        let r = check(&bundle, Some(&base), &head);
        let mut found: Vec<_> = r
            .diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| (d.rule.clone(), d.schema_version.clone()))
            .collect();
        found.sort();
        found.dedup();
        (result(&r), found)
    };
    let v4 = |rule: &str| (rule.to_owned(), "common/v1alpha4".to_owned());
    let pass = (ResultValue::Pass, vec![]);
    let fail = |rules: &[&str]| (ResultValue::Fail, rules.iter().map(|r| v4(r)).collect());
    assert_eq!(found("migration", (H3, V4, &plain), (H3, V5, &plain)), pass);
    // The manifest moves first, by `metadata`.
    assert_eq!(found("metadata", (H2, V4, &plain), (H3, V4, &plain)), pass);
    for (from, to, rules) in [
        // Another text, or a text that the new version reads otherwise.
        ((H3, V4, &plain), (H3, V5, &other), &["CHG-09"][..]),
        ((H3, V4, &live), (H3, V5, &deleted), &["CHG-09"]),
        // No table for the way back, nor for a step over a version.
        ((H3, V5, &plain), (H3, V4, &plain), &["CHG-09"]),
        ((H3, V3, &other), (H3, V5, &other), &["CHG-09"]),
        // The manifest moves with the packages, or not at all.
        ((H2, V4, &plain), (H3, V5, &plain), &["CHG-02"]),
        ((H2, V4, &plain), (H2, V5, &plain), &["CHG-09"]),
    ] {
        assert_eq!(found("migration", from, to), fail(rules), "{from:?} {to:?}");
    }
}

/// CHG-07: an unsuitable `base` is reported under the common version of the
/// tree of `head`, when that is common/v1alpha3 or later.
#[test]
fn an_unsuitable_base_is_reported_under_the_version_of_head() {
    for (history, loj, common) in [
        ("loj-history/v1alpha2", "loj/v1alpha4", "common/v1alpha3"),
        ("loj-history/v1alpha3", "loj/v1alpha5", "common/v1alpha4"),
    ] {
        let (_s, bundle, _, head) = moved("format", (history, loj, ""), (history, loj, "\n"));
        let r = check(&bundle, Some(&head), &head);
        let found: Vec<_> = r
            .diagnostics
            .iter()
            .map(|d| (d.rule.as_str(), d.schema_version.as_str()))
            .collect();
        assert_eq!(found, [("CHG-07", common)]);
        assert_eq!(r.target["base"], json!(head));
    }
}
