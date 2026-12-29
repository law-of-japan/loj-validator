//! Boundaries of `migration` beyond the fixed cases of common/v1alpha3. Each
//! test edits the trees of common-014 (`loj/v1alpha2` before, `loj/v1alpha4`
//! after the move) or common-015 (`loj/v1alpha3` before) and checks one commit.
use super::super::check;
use crate::common::{Report, ResultValue};
use crate::git::tests::Scratch;
use std::path::Path;

const C014_BASE: &str = "fd288d2c9460e8f5f3367e2b7fbccd8b50f2824e";
const C014_HEAD: &str = "106e250d97c61ca21c9305efbfe5c061401e557d";
const C015_BASE: &str = "11a69842a84105cbfcd7d4aba59964a9d2bbd170";
const PACKAGES: [&str; 2] = ["versions/98mj5vgx/law.yaml", "versions/zwgmz1rt/law.yaml"];

/// One edit of a file of the parent tree: its new text, or `None` to remove it.
type Edit<'a> = (&'a str, Option<String>);

struct Repo(Scratch);

impl Repo {
    /// A scratch repository holding the commits of the case bundle.
    fn new(case: &str) -> Repo {
        let s = Scratch::new();
        let bundle = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../vendor/loj-spec/conformance/common/v1alpha3/valid/{case}/repo.bundle"
        ));
        s.run(
            &[
                "fetch",
                "--quiet",
                &bundle.to_string_lossy(),
                &format!("refs/heads/main:refs/heads/{case}"),
            ],
            None,
        );
        Repo(s)
    }

    /// The text of `path` at `commit` (files end with one line feed).
    fn show(&self, commit: &str, path: &str) -> String {
        format!(
            "{}\n",
            self.0
                .run(&["cat-file", "blob", &format!("{commit}:{path}")], None)
        )
    }

    /// `path` at `commit` with `from` replaced by `to`.
    fn replaced(&self, commit: &str, path: &str, from: &str, to: &str) -> String {
        let text = self.show(commit, path);
        assert!(text.contains(from), "{path} has no {from:?}");
        text.replace(from, to)
    }

    /// A commit on `parent` with the edits applied and the declared kind.
    fn commit(&self, parent: &str, edits: &[Edit<'_>], kind: &str) -> String {
        self.commit_with_mode(parent, edits, &[], kind)
    }

    /// The same, with the Git file mode of each of `modes` set (`+x`/`-x`).
    fn commit_with_mode(
        &self,
        parent: &str,
        edits: &[Edit<'_>],
        modes: &[(&str, &str)],
        kind: &str,
    ) -> String {
        let s = &self.0;
        s.run(&["read-tree", parent], None);
        for (path, text) in edits {
            match text {
                Some(text) => {
                    let blob = s.run(&["hash-object", "-w", "--stdin"], Some(text.as_bytes()));
                    s.run(
                        &[
                            "update-index",
                            "--add",
                            "--cacheinfo",
                            &format!("100644,{blob},{path}"),
                        ],
                        None,
                    );
                }
                None => {
                    s.run(&["update-index", "--force-remove", path], None);
                }
            }
        }
        for (path, mode) in modes {
            // The index entry only: the scratch repository has no work tree files.
            let blob = s.run(&["rev-parse", &format!(":{path}")], None);
            let mode = if *mode == "+x" { "100755" } else { "100644" };
            s.run(
                &[
                    "update-index",
                    "--cacheinfo",
                    &format!("{mode},{blob},{path}"),
                ],
                None,
            );
        }
        let tree = s.run(&["write-tree"], None);
        let message = format!("m\n\nLoJ-Change: {kind}\n");
        s.run(&["commit-tree", &tree, "-p", parent, "-m", &message], None)
    }

    /// The edits of the move of common-014: both packages to loj/v1alpha4
    /// and the rebuild report to v1alpha2, on top of `extra`.
    fn moved<'a>(&self, parent: &str, extra: Vec<Edit<'a>>) -> Vec<Edit<'a>> {
        let mut edits: Vec<Edit<'a>> = PACKAGES
            .iter()
            .map(|p| {
                (
                    *p,
                    Some(self.replaced(parent, p, "loj/v1alpha2", "loj/v1alpha4")),
                )
            })
            .collect();
        edits.push((
            "rebuild.yaml",
            Some(self.replaced(
                parent,
                "rebuild.yaml",
                "loj-rebuild/v1alpha1",
                "loj-rebuild/v1alpha2",
            )),
        ));
        for (path, text) in extra {
            edits.retain(|(p, _)| *p != path);
            edits.push((path, text));
        }
        edits
    }

    /// Check the one commit `head` on `parent`.
    fn check(&self, parent: &str, head: &str) -> Report {
        check(&self.0.bundle_head(head), Some(parent), head)
    }

    fn migrate(&self, parent: &str, edits: &[Edit<'_>]) -> Report {
        let head = self.commit(parent, edits, "migration");
        self.check(parent, &head)
    }
}

fn result(r: &Report) -> ResultValue {
    r.results
        .iter()
        .find(|(c, _)| *c == crate::common::Check::CHANGE)
        .unwrap()
        .1
}

/// The change result and the messages of the error diagnostics.
fn errors(r: &Report) -> (ResultValue, Vec<String>) {
    for d in &r.diagnostics {
        assert_eq!(d.rule.split('-').next(), Some("CHG"), "{d:?}");
        assert_eq!(d.schema_version, "common/v1alpha3", "{d:?}");
    }
    let messages = r
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| {
            d.message
                .split_once(": ")
                .map_or(d.message.as_str(), |(_, m)| m)
                .to_owned()
        })
        .collect();
    (result(r), messages)
}

#[test]
fn the_move_of_every_package_and_the_report_passes() {
    let repo = Repo::new("common-014");
    let r = repo.migrate(C014_BASE, &repo.moved(C014_BASE, Vec::new()));
    assert_eq!(
        errors(&r),
        (ResultValue::Pass, Vec::new()),
        "{:?}",
        r.diagnostics
    );
    // Keeping the rebuild report at v1alpha1 is the same move with a report
    // of no combination after it (loj/v1alpha4 with loj-rebuild/v1alpha1).
    let r = repo.migrate(
        C014_BASE,
        &repo.moved(
            C014_BASE,
            vec![("rebuild.yaml", Some(repo.show(C014_BASE, "rebuild.yaml")))],
        ),
    );
    let (value, messages) = errors(&r);
    assert_eq!(value, ResultValue::Fail);
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].starts_with("after the migration, versions read together"),
        "{messages:?}"
    );
}

#[test]
fn every_package_moves_in_one_commit_to_one_version() {
    let repo = Repo::new("common-014");
    // One package left at loj/v1alpha2.
    let r = repo.migrate(
        C014_BASE,
        &repo.moved(
            C014_BASE,
            vec![(PACKAGES[1], Some(repo.show(C014_BASE, PACKAGES[1])))],
        ),
    );
    let (value, messages) = errors(&r);
    assert_eq!(value, ResultValue::Fail);
    for expected in [
        "migration moves packages to more than one version (loj/v1alpha2, loj/v1alpha4)",
        "no AST mapping table from loj/v1alpha2 to loj/v1alpha2",
    ] {
        assert!(
            messages.iter().any(|m| m == expected),
            "{expected}: {messages:?}"
        );
    }
    // Packages of two versions before the move (a row-10 package beside a
    // row-7 one, made by an earlier commit outside the range).
    let mixed = repo.commit(
        C014_BASE,
        &[(
            PACKAGES[0],
            Some(repo.replaced(C014_BASE, PACKAGES[0], "loj/v1alpha2", "loj/v1alpha3")),
        )],
        "format",
    );
    let r = repo.migrate(
        &mixed,
        &repo.moved(
            C014_BASE,
            vec![(
                PACKAGES[0],
                Some(repo.replaced(&mixed, PACKAGES[0], "loj/v1alpha3", "loj/v1alpha4")),
            )],
        ),
    );
    let (value, messages) = errors(&r);
    assert_eq!(value, ResultValue::Fail);
    assert_eq!(
        messages,
        ["migration moves packages of more than one version (loj/v1alpha2, loj/v1alpha3)"]
    );
}

#[test]
fn the_table_has_no_reverse_direction_and_no_other_target() {
    let repo = Repo::new("common-014");
    // Back from loj/v1alpha4 (common-014 head) to loj/v1alpha2.
    let back: Vec<Edit<'_>> = PACKAGES
        .iter()
        .map(|p| {
            (
                *p,
                Some(repo.replaced(C014_HEAD, p, "loj/v1alpha4", "loj/v1alpha2")),
            )
        })
        .chain([(
            "rebuild.yaml",
            Some(repo.replaced(
                C014_HEAD,
                "rebuild.yaml",
                "loj-rebuild/v1alpha2",
                "loj-rebuild/v1alpha1",
            )),
        )])
        .collect();
    let (value, messages) = errors(&repo.migrate(C014_HEAD, &back));
    assert_eq!(value, ResultValue::Fail);
    for expected in [
        "no AST mapping table from loj/v1alpha4 to loj/v1alpha2",
        "migration cannot change the schemaVersion of rebuild.yaml from \"loj-rebuild/v1alpha2\" to \"loj-rebuild/v1alpha1\"",
    ] {
        assert!(messages.iter().any(|m| m == expected), "{expected}: {messages:?}");
    }
    // From loj/v1alpha2 to loj/v1alpha3: a combination (row 5), but no mapping table.
    let to_v3: Vec<Edit<'_>> = repo
        .moved(C014_BASE, Vec::new())
        .into_iter()
        .map(|(p, text)| (p, text.map(|t| t.replace("loj/v1alpha4", "loj/v1alpha3"))))
        .collect();
    let (value, messages) = errors(&repo.migrate(C014_BASE, &to_v3));
    assert_eq!(value, ResultValue::Fail);
    assert!(
        messages
            .iter()
            .any(|m| m == "no AST mapping table from loj/v1alpha2 to loj/v1alpha3"),
        "{messages:?}"
    );
}

#[test]
fn a_loj_v1alpha3_package_moves_without_the_link_precondition() {
    let repo = Repo::new("common-015");
    let edits: Vec<Edit<'_>> = PACKAGES
        .iter()
        .map(|p| {
            (
                *p,
                Some(repo.replaced(C015_BASE, p, "loj/v1alpha3", "loj/v1alpha4")),
            )
        })
        .collect();
    let r = repo.migrate(C015_BASE, &edits);
    assert_eq!(
        errors(&r),
        (ResultValue::Pass, Vec::new()),
        "{:?}",
        r.diagnostics
    );
}

#[test]
fn an_unreadable_manifest_is_undetermined_not_kept() {
    let repo = Repo::new("common-014");
    // VAL-04: the `schemaVersion` line gives the version of a manifest that
    // violates the YAML data model. It fails L1, so it is a CHG-04 note.
    for text in [
        "schemaVersion: loj/v1alpha4\nlaw: [\n",
        "schemaVersion: loj/v1alpha4\nlaw: 1\nlaw: 1\n",
    ] {
        let r = repo.migrate(
            C014_BASE,
            &repo.moved(C014_BASE, vec![(PACKAGES[0], Some(text.to_owned()))]),
        );
        assert_eq!(
            result(&r),
            ResultValue::Incomplete,
            "{text:?}: {:?}",
            r.diagnostics
        );
        assert!(
            r.diagnostics.iter().any(|d| d.rule == "CHG-04"
                && d.schema_version == "common/v1alpha3"
                && d.message.contains("revision 98mj5vgx not compared")),
            "{text:?}: {:?}",
            r.diagnostics
        );
    }
    // CHG-04 / VAL-04: a manifest without a version, or of a version this
    // checker does not process, is unprocessable: the reason is reported
    // under BASIC-01 of loj/v1alpha4, not as an undetermined CHG-04, and its
    // version is not used to judge the range of the migration.
    for text in [
        "law: {}\n",
        // CORE-03 violated, and no line gives a known version.
        "schemaVersion: [\n",
        "schemaVersion: loj/v1alpha4 # note\nlaw: [\n",
        "schemaVersion: loj/v9alpha9\n",
        "schemaVersion: Loj/v1alpha4\n",
    ] {
        let r = repo.migrate(
            C014_BASE,
            &repo.moved(C014_BASE, vec![(PACKAGES[0], Some(text.to_owned()))]),
        );
        assert_eq!(
            result(&r),
            ResultValue::Incomplete,
            "{text:?}: {:?}",
            r.diagnostics
        );
        assert!(
            r.diagnostics.iter().any(|d| d.rule == "BASIC-01"
                && d.schema_version == "loj/v1alpha4"
                && d.code.ends_with("/unprocessable")),
            "{text:?}: {:?}",
            r.diagnostics
        );
        assert!(
            r.diagnostics.iter().all(|d| d.rule != "CHG-04"),
            "{text:?}: {:?}",
            r.diagnostics
        );
    }
    // CHG-04: with an unknown version on one side the comparison is
    // unprocessable, which is not reported as an undetermined CHG-04, whatever
    // the other side is.
    let parent = repo.commit(
        C014_BASE,
        &[(
            PACKAGES[0],
            Some("schemaVersion: loj/v9alpha9\n".to_owned()),
        )],
        "metadata",
    );
    for text in [
        "schemaVersion: [\n",
        "schemaVersion: loj/v1alpha4\nlaw: [\n",
    ] {
        let r = repo.migrate(
            &parent,
            &repo.moved(C014_BASE, vec![(PACKAGES[0], Some(text.to_owned()))]),
        );
        assert_eq!(result(&r), ResultValue::Incomplete, "{:?}", r.diagnostics);
        assert!(
            r.diagnostics.iter().any(|d| d.rule == "BASIC-01"
                && d.schema_version == "loj/v1alpha4"
                && d.code.ends_with("/unprocessable")),
            "{:?}",
            r.diagnostics
        );
        assert!(
            r.diagnostics.iter().all(|d| d.rule != "CHG-04"),
            "{:?}",
            r.diagnostics
        );
    }
}

/// CHG-04 / VAL-04: a version without its `law.yaml` before and after the
/// move is unprocessable for one BASIC-01 reason. The packages that
/// can be read and the files outside the migration are still judged, and a
/// violation still fails the check.
#[test]
fn a_manifest_missing_on_both_sides_is_unprocessable() {
    let repo = Repo::new("common-014");
    let without = |missing: &[&str]| {
        let removed: Vec<_> = missing.iter().map(|p| (*p, None)).collect();
        repo.commit(C014_BASE, &removed, "metadata")
    };
    let moved = |missing: &[&str], extra: Vec<Edit<'static>>| {
        let mut edits = repo.moved(C014_BASE, extra);
        edits.retain(|(p, _)| !missing.contains(p));
        edits
    };
    let outcome = |missing: &[&str], extra: Vec<Edit<'static>>| {
        let r = repo.migrate(&without(missing), &moved(missing, extra));
        let (reasons, rest): (Vec<_>, Vec<_>) =
            r.diagnostics.iter().partition(|d| d.rule == "BASIC-01");
        for path in missing {
            let of_path = reasons.iter().filter(|d| d.message.contains(path)).count();
            assert_eq!(of_path, 1, "{path}: {:?}", r.diagnostics);
        }
        assert_eq!(reasons.len(), missing.len(), "{:?}", r.diagnostics);
        assert!(reasons.iter().all(|d| d.is_error()
            && d.schema_version == "loj/v1alpha4"
            && d.code == "loj/v1alpha4/unprocessable"));
        let rest: Vec<_> = rest
            .iter()
            .map(|d| {
                assert!(d.is_error(), "{d:?}");
                let (_, message) = d.message.split_once(": ").unwrap();
                (d.rule.clone(), message.to_owned())
            })
            .collect();
        (result(&r), rest)
    };
    // Every package, or one next to a package that moves as it should.
    assert_eq!(
        outcome(&PACKAGES, vec![]),
        (ResultValue::Incomplete, vec![])
    );
    assert_eq!(
        outcome(&PACKAGES[..1], vec![]),
        (ResultValue::Incomplete, vec![])
    );
    // The other package is still compared through the mapping table.
    let title = repo
        .replaced(C014_BASE, PACKAGES[1], "loj/v1alpha2", "loj/v1alpha4")
        .replacen("title: ", "title: 新", 1);
    let (found, rest) = outcome(&PACKAGES[..1], vec![(PACKAGES[1], Some(title))]);
    assert_eq!(found, ResultValue::Fail);
    assert_eq!(rest.len(), 1, "{rest:?}");
    assert_eq!(rest[0].0, "CHG-09");
    assert!(rest[0]
        .1
        .contains("zwgmz1rt after the migration is not the mapped AST"));
    // A file outside the migration is judged by its path and bytes.
    let history = repo.show(C014_BASE, "history.yaml") + "# changed\n";
    let (found, rest) = outcome(&PACKAGES, vec![("history.yaml", Some(history))]);
    assert_eq!(found, ResultValue::Fail);
    assert_eq!(rest.len(), 1, "{rest:?}");
    assert!(rest[0].1.contains("history.yaml"), "{rest:?}");
    // On one side only it is a package added or removed, as before.
    for (parent, edits, verb) in [
        (without(&PACKAGES[..1]), moved(&[], vec![]), "adds"),
        (
            C014_BASE.to_owned(),
            moved(&[], vec![(PACKAGES[0], None)]),
            "removes",
        ),
    ] {
        let r = repo.migrate(&parent, &edits);
        assert_eq!(
            errors(&r),
            (
                ResultValue::Fail,
                vec![format!("migration {verb} version package 98mj5vgx")]
            )
        );
    }
}

/// CHG-04 (common/v1alpha3): a partial text that passes L1 is compared by the
/// move, although the commit before it, read by common/v1alpha1, shares the
/// snapshot between them and cannot compare it.
#[test]
fn a_partial_text_is_compared_by_the_move() {
    let repo = Repo::new("common-014");
    let mut history: serde_json::Value =
        crate::common::yaml::parse(&repo.show(C014_BASE, "history.yaml")).unwrap();
    for r in history["revisions"].as_array_mut().unwrap() {
        r["text"]["status"] = "partial".into();
        r["text"]["gaps"] = serde_json::json!([{"text": "第二項"}]);
    }
    let edit = [("history.yaml", Some(format!("{history}\n")))];
    let base = repo.commit(C014_BASE, &edit, "metadata");
    let head = repo.commit(&base, &repo.moved(&base, Vec::new()), "migration");
    assert_eq!(
        errors(&repo.check(&base, &head)),
        (ResultValue::Pass, Vec::new())
    );
    let range = repo.check(C014_BASE, &head);
    assert_eq!(result(&range), ResultValue::Incomplete);
    assert_eq!(range.diagnostics.len(), PACKAGES.len());
    for d in &range.diagnostics {
        assert_eq!(d.rule, "CHG-04", "{d:?}");
        assert_eq!(d.schema_version, "common/v1alpha1", "{d:?}");
        assert!(d.message.contains("partial text"), "{d:?}");
    }
    // A change of the recorded text is found.
    let main = "versions/98mj5vgx/main.md";
    let changed = repo.show(&base, main).replacen("。\n", "あ。\n", 1);
    let r = repo.migrate(&base, &repo.moved(&base, vec![(main, Some(changed))]));
    assert_eq!(
        errors(&r).1,
        ["the AST of revision 98mj5vgx after the migration is not the mapped AST"]
    );
}

#[test]
fn the_text_and_the_ast_are_kept() {
    let repo = Repo::new("common-014");
    let main = "versions/98mj5vgx/main.md";
    let text = repo.show(C014_BASE, main);
    // One more character of the text changes the AST.
    let changed = text.replacen(
        "。
", "あ。
", 1,
    );
    let r = repo.migrate(
        C014_BASE,
        &repo.moved(C014_BASE, vec![(main, Some(changed))]),
    );
    let (value, messages) = errors(&r);
    assert_eq!(value, ResultValue::Fail);
    assert_eq!(
        messages,
        ["the AST of revision 98mj5vgx after the migration is not the mapped AST"]
    );
}

#[test]
fn links_in_code_are_not_reference_links() {
    let repo = Repo::new("common-014");
    let main = "versions/98mj5vgx/main.md";
    let text = repo.show(C014_BASE, main);
    // Before the move, a code span and an image hold the destinations.
    let index = text.find("。\n").unwrap() + "。".len();
    for inserted in ["`[a](lojref:main)`", "![a](LOJXREF:x)"] {
        let with = format!("{}{inserted}{}", &text[..index], &text[index..]);
        let parent = repo.commit(C014_BASE, &[(main, Some(with.clone()))], "correction");
        let r = repo.migrate(&parent, &repo.moved(&parent, Vec::new()));
        assert_eq!(
            errors(&r),
            (ResultValue::Pass, Vec::new()),
            "{inserted}: {:?}",
            r.diagnostics
        );
    }
    // An autolink and a full reference link are links.
    for inserted in ["<LojRef:main>", "[a][b]\n\n[b]: lojxref:x\n"] {
        let with = format!("{}{inserted}{}", &text[..index], &text[index..]);
        let parent = repo.commit(C014_BASE, &[(main, Some(with.clone()))], "correction");
        let r = repo.migrate(&parent, &repo.moved(&parent, Vec::new()));
        let (value, messages) = errors(&r);
        assert_eq!(value, ResultValue::Fail, "{inserted}: {:?}", r.diagnostics);
        assert!(
            messages
                .iter()
                .all(|m| m.contains("has a lojref: or lojxref: link")),
            "{inserted}: {messages:?}"
        );
    }
}

#[test]
fn the_other_canonical_files_keep_their_values() {
    let repo = Repo::new("common-014");
    let glyphs = "versions/98mj5vgx/glyphs.yaml";
    let new_file = "versions/q7wz2m4k/law.yaml";
    for (edit, expected) in [
        (
            (glyphs, Some(repo.replaced(C014_BASE, glyphs, "loj-glyphs/v1alpha2", "loj-glyphs/v1alpha1"))),
            "migration cannot change the schemaVersion of versions/98mj5vgx/glyphs.yaml from \"loj-glyphs/v1alpha2\" to \"loj-glyphs/v1alpha1\"",
        ),
        ((glyphs, None), "migration removes versions/98mj5vgx/glyphs.yaml"),
        (("rebuild.yaml", None), "migration removes rebuild.yaml"),
        ((new_file, Some(repo.show(C014_BASE, PACKAGES[0]))), "migration cannot change versions/q7wz2m4k/law.yaml"),
        (
            ("history.yaml", Some(format!("{}# comment\n", repo.show(C014_BASE, "history.yaml")))),
            "migration cannot change history.yaml",
        ),
    ] {
        let path = edit.0;
        let r = repo.migrate(C014_BASE, &repo.moved(C014_BASE, vec![edit]));
        let (value, messages) = errors(&r);
        assert_eq!(value, ResultValue::Fail, "{path}");
        assert!(messages.iter().any(|m| m == expected), "{expected}: {messages:?}");
    }
    // A change of the layout alone keeps the values.
    let reformatted = format!("{}\n", repo.show(C014_BASE, glyphs));
    let r = repo.migrate(
        C014_BASE,
        &repo.moved(C014_BASE, vec![(glyphs, Some(reformatted))]),
    );
    assert_eq!(
        errors(&r),
        (ResultValue::Pass, Vec::new()),
        "{:?}",
        r.diagnostics
    );
}

#[test]
fn the_report_and_the_glyph_notes_keep_their_file_mode() {
    let repo = Repo::new("common-014");
    let glyphs = "versions/98mj5vgx/glyphs.yaml";
    let moved = repo.moved(C014_BASE, Vec::new());
    for path in [glyphs, "rebuild.yaml"] {
        let head = repo.commit_with_mode(C014_BASE, &moved, &[(path, "+x")], "migration");
        let (value, messages) = errors(&repo.check(C014_BASE, &head));
        assert_eq!(value, ResultValue::Fail, "{path}");
        let expected = format!("migration changes the file mode of {path}");
        assert!(messages.contains(&expected), "{messages:?}");
        // Back to 100644: modes() has nothing to report, the scope still does.
        let back = repo.commit_with_mode(&head, &[], &[(path, "-x")], "migration");
        let (value, messages) = errors(&repo.check(&head, &back));
        assert_eq!(value, ResultValue::Fail, "{path}");
        assert!(messages.contains(&expected), "{messages:?}");
    }
}

#[test]
fn files_a_package_does_not_list_are_outside_the_migration() {
    let repo = Repo::new("common-014");
    let notes = "versions/98mj5vgx/notes.md";
    // Added: the AST is kept, the file is outside the package.
    let r = repo.migrate(
        C014_BASE,
        &repo.moved(
            C014_BASE,
            vec![(
                notes,
                Some(
                    "note
"
                    .to_owned(),
                ),
            )],
        ),
    );
    let (value, messages) = errors(&r);
    assert_eq!(value, ResultValue::Fail);
    assert_eq!(messages, [format!("migration cannot change {notes}")]);
    // Changed and removed, when an earlier commit put it there.
    let parent = repo.commit(
        C014_BASE,
        &[(
            notes,
            Some(
                "note
"
                .to_owned(),
            ),
        )],
        "auxiliary",
    );
    for text in [
        Some(
            "other
"
            .to_owned(),
        ),
        None,
    ] {
        let r = repo.migrate(&parent, &repo.moved(&parent, vec![(notes, text.clone())]));
        let (value, messages) = errors(&r);
        assert_eq!(value, ResultValue::Fail, "{text:?}");
        assert_eq!(messages, [format!("migration cannot change {notes}")]);
    }
}

#[test]
fn ruby_tags_are_not_mapped_from_either_version() {
    let main = "versions/98mj5vgx/main.md";
    for (case, base, version) in [
        ("common-014", C014_BASE, "loj/v1alpha2"),
        ("common-015", C015_BASE, "loj/v1alpha3"),
    ] {
        let repo = Repo::new(case);
        let text = repo.show(base, main);
        let index = text.find("。\n").unwrap() + "。".len();
        for (inserted, tag) in [
            ("旗<ruby>竿<rt>ざお</rt></ruby>", true),
            ("旗<RP>", true),
            ("`<ruby>`と\\<rt>と<!-- <rp> -->", false),
        ] {
            let with = format!("{}{inserted}{}", &text[..index], &text[index..]);
            let parent = repo.commit(base, &[(main, Some(with))], "correction");
            let edits: Vec<Edit<'_>> = PACKAGES
                .iter()
                .map(|p| {
                    let law = repo.replaced(&parent, p, version, "loj/v1alpha4");
                    (*p, Some(law))
                })
                .collect();
            let edits = if case == "common-014" {
                repo.moved(&parent, Vec::new())
            } else {
                edits
            };
            let r = repo.migrate(&parent, &edits);
            let (value, messages) = errors(&r);
            if tag {
                assert_eq!(value, ResultValue::Fail, "{case} {inserted}");
                assert!(
                    messages.iter().all(|m| m.contains("has a ruby tag")),
                    "{messages:?}"
                );
            } else {
                assert_eq!(value, ResultValue::Pass, "{case} {inserted}: {messages:?}");
            }
        }
    }
}
