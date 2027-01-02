//! Synthetic boundaries beyond the fixed conformance corpus.
#![allow(clippy::unwrap_used)]
use law_semantic::checks::{run_with_space, Input};
use law_semantic::common::{Check, Class, ResultValue};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

#[test]
fn library_git_cancellation_is_incomplete_not_a_violation() {
    use std::sync::{atomic::AtomicBool, Arc};
    let scratch = Scratch::new();
    scratch.write(
        "input.bundle",
        b"synthetic bundle; cancellation precedes git",
    );
    let input = Input::Change {
        repository: law_semantic::checks::RepositoryKind::Law,
        bundle: scratch.0.join("input.bundle"),
        base: Some("aaaa".into()),
        head: "bbbb".into(),
        legacy_boundary: None,
    };
    let report = law_semantic::cancellation::with_flag(Arc::new(AtomicBool::new(true)), || {
        run_with_space(&input, &[Check::CHANGE], None)
    });
    assert_eq!(report.result(Check::CHANGE), Some(ResultValue::Incomplete));
    assert_eq!(report.exit_code(), 3);
    // The git error is replaced, as every partial finding is, by the one
    // cancellation diagnostic.
    assert_eq!(report.diagnostics.len(), 1, "{:?}", report.diagnostics);
    let d = &report.diagnostics[0];
    assert_eq!((d.rule.as_str(), d.class), ("VAL-04", Class::Undetermined));
    assert_eq!(d.code, "common/v1alpha1/cancelled");
}

/// Every public next-specification entry point turns a cancelled scope into
/// `incomplete`, whatever the input would otherwise produce, and outside a
/// scope the same inputs keep their results.
#[test]
fn library_cancellation_without_git_is_incomplete_at_every_entry_point() {
    use std::sync::{atomic::AtomicBool, Arc};
    let cancelled = |run: &dyn Fn() -> law_semantic::common::Report| {
        law_semantic::cancellation::with_flag(Arc::new(AtomicBool::new(true)), run)
    };
    let only_cancellation = |report: &law_semantic::common::Report| {
        assert!(
            report
                .results
                .iter()
                .all(|(_, r)| *r == ResultValue::Incomplete),
            "{:?}",
            report.results
        );
        assert_eq!(report.exit_code(), 3);
        assert_eq!(report.diagnostics.len(), 1, "{:?}", report.diagnostics);
        assert_eq!(report.diagnostics[0].rule, "VAL-04");
        assert!(!report.diagnostics[0].is_error());
        assert!(report.references.is_empty() && report.resolution.is_none());
    };
    let dir = Scratch::new();
    // A failing package: cancellation must not keep its violation either.
    let bad = "# 第一条\n<!-- loj:unknown -->";
    let checked = package(&dir, bad);
    assert_eq!(checked.report.result(Check::L1), Some(ResultValue::Fail));
    let levels = [Check::L0, Check::L1];
    let checked = law_semantic::cancellation::with_flag(Arc::new(AtomicBool::new(true)), || {
        law_semantic::v1alpha2::check(&dir.0, &levels)
    });
    only_cancellation(&checked.report);
    assert!(checked.ast.is_none() && checked.sources.is_empty());
    for input in [
        Input::Package(dir.0.clone()),
        Input::Registry(dir.0.clone()),
        Input::Records {
            registry: dir.0.clone(),
            repositories: vec![dir.0.clone()],
        },
    ] {
        let checks = input.default_checks();
        only_cancellation(&cancelled(&|| {
            run_with_space(&input, &checks, Some("alpha"))
        }));
    }
    let good = "# 第一条\n<!-- loj:paragraph number=1 -->\n本文。\n<!-- loj:end-paragraph -->";
    assert_eq!(
        package(&dir, good).report.result(Check::L1),
        Some(ResultValue::Pass)
    );
    only_cancellation(&cancelled(&|| {
        run_with_space(&Input::Package(dir.0.clone()), &[Check::L1], None)
    }));
    // A structured reference refused before any git or file access.
    let bundle = dir.0.join("absent.bundle");
    let value = json!({"record": "not a record"});
    let refused = law_semantic::fixref::check_structured(&bundle, &dir.0, &value, None);
    assert_ne!(
        refused.result(Check::REFERENCE),
        Some(ResultValue::Incomplete)
    );
    only_cancellation(&cancelled(&|| {
        law_semantic::fixref::check_structured(&bundle, &dir.0, &value, None)
    }));
    only_cancellation(&cancelled(&|| {
        law_semantic::fixref::check(&bundle, &dir.0, "not a reference")
    }));
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "loj-next-boundaries-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn record(id: &str) -> Value {
    json!({"schemaVersion":"loj-registry/v1alpha1","id":id,"label":"Synthetic record",
        "status":"active","identity":{"evidence":[{"source":"s","locator":"1"}],"verification":{"state":"confirmed"}},
        "collection":{"state":"notCollected"},"sources":[{"id":"s","kind":"other","title":"Synthetic source"}],"numbers":[],"externalIds":[]})
}
#[test]
fn registry_space_is_explicit_and_replaced_by_requires_the_same_registry() {
    let dir = Scratch::new();
    let a = record("a7k2m9qd3x");
    let mut b = record("b7k2m9qd3x");
    b["status"] = json!("merged");
    b["replacedBy"] = json!([{"record":{"id":"a7k2m9qd3x","space":"alpha"},"evidence":[{"source":"s","locator":"2"}],"verification":{"state":"confirmed"}}]);
    dir.write("records/a7k2m9qd3x.yaml", a.to_string());
    dir.write("records/b7k2m9qd3x.yaml", b.to_string());
    let input = Input::Registry(dir.0.clone());
    let check = |space| run_with_space(&input, &[Check::REGISTRY], space);
    assert_eq!(
        check(Some("alpha")).result(Check::REGISTRY),
        Some(ResultValue::Pass)
    );
    assert_eq!(
        check(None).result(Check::REGISTRY),
        Some(ResultValue::Incomplete)
    );
    assert_eq!(
        check(Some("beta")).result(Check::REGISTRY),
        Some(ResultValue::Fail)
    );
    b["replacedBy"][0]["record"]["id"] = json!("never-issued");
    dir.write("records/b7k2m9qd3x.yaml", b.to_string());
    assert_eq!(
        check(None).result(Check::REGISTRY),
        Some(ResultValue::Incomplete)
    );
    assert_eq!(
        check(Some("alpha")).result(Check::REGISTRY),
        Some(ResultValue::Fail)
    );
    b["replacedBy"][0]["record"]["id"] = json!("a7k2m9qd3x");
    dir.write("records/b7k2m9qd3x.yaml", b.to_string());
    let before = check(Some("alpha")).to_json();
    for bytes in [b"id: beta".as_slice(), b"not: [yaml", b"\xff"] {
        dir.write("space.yaml", bytes);
        assert_eq!(check(Some("alpha")).to_json(), before);
    }
    b["replacedBy"][0]["record"]
        .as_object_mut()
        .unwrap()
        .remove("space");
    dir.write("records/b7k2m9qd3x.yaml", b.to_string());
    assert_eq!(check(None).result(Check::REGISTRY), Some(ResultValue::Pass));
}
fn package(dir: &Scratch, text: &str) -> law_semantic::v1alpha2::PackageCheck {
    package_version(dir, "loj/v1alpha2", text)
}
fn package_version(
    dir: &Scratch,
    version: &str,
    text: &str,
) -> law_semantic::v1alpha2::PackageCheck {
    dir.write("law.yaml", json!({"schemaVersion":version,"law":{"id":"synthetic","title":"Synthetic law","type":"act","number":null,"promulgatedAt":null,"language":"ja"},"documents":[{"path":"main.md","parent":"main"}]}).to_string());
    dir.write("main.md", text);
    law_semantic::v1alpha2::check(&dir.0, &[Check::L0, Check::L1])
}
#[test]
fn paragraph_caption_is_explicit_and_must_precede_children() {
    let dir = Scratch::new();
    let good = "# 第一条\n<!-- loj:paragraph number=1 caption=present -->\n（見出し）\n本文。\n<!-- loj:end-paragraph -->";
    let result = package(&dir, good);
    assert_eq!(
        result.report.result(Check::L1),
        Some(ResultValue::Pass),
        "{:?}",
        result.report.diagnostics
    );
    assert!(result.ast.unwrap().to_string().contains("caption"));
    let plain = package(&dir, &good.replace(" caption=present", ""));
    assert!(!plain.ast.unwrap().to_string().contains("caption"));
    let bad = "# 第一条\n<!-- loj:paragraph number=1 caption=present -->\n<!-- loj:item number=1 -->\n一　子の本文。\n<!-- loj:end-item -->\n（見出し）\n本文。\n<!-- loj:end-paragraph -->";
    let result = package(&dir, bad);
    assert!(result
        .report
        .diagnostics
        .iter()
        .any(|d| d.rule == "PARA-02"));
}
#[test]
fn diagnostic_offsets_use_original_crlf_and_four_byte_characters() {
    let dir = Scratch::new();
    let text = "# 第一条\r\n<!-- loj:paragraph number=1 -->\r\n😀本文。\r\n<!-- loj:unknown -->";
    let result = package(&dir, text);
    let start = text.find("<!-- loj:unknown").unwrap();
    assert!(
        result.report.diagnostics.iter().any(|d| d.rule == "DIR-01"
            && d.location
                .as_ref()
                .is_some_and(|l| l["start"] == start && l["end"] == text.len())),
        "{:?}",
        result.report.diagnostics
    );
}

#[test]
fn fragmented_caption_diagnostic_uses_the_later_source_fragment() {
    let dir = Scratch::new();
    let text = "# 第一条\r\n<!-- loj:paragraph number=1 caption=present -->\r\n\r\n<!-- loj:unknown -->\r\n(bad caption)\r\n本文。\r\n<!-- loj:end-paragraph -->";
    let result = package(&dir, text);
    let start = text.find("(bad caption)").unwrap();
    assert!(
        result.report.diagnostics.iter().any(|d| d.rule == "PARA-02"
            && d.location.as_ref().is_some_and(
                |l| l["start"] == start && l["end"] == start + "(bad caption)\r\n".len()
            )),
        "{:?}",
        result.report.diagnostics
    );
}
#[test]
fn determining_record_is_looked_up_in_its_registration_space() {
    let dir = Scratch::new();
    dir.write(
        "registry/records/unknown.yaml",
        record("unknown").to_string(),
    );
    let input = Input::Records {
        registry: dir.0.join("registry"),
        repositories: vec![dir.0.join("repo")],
    };
    let mut withdrawn = record("retired");
    withdrawn["status"] = json!("withdrawn");
    dir.write("registry/records/retired.yaml", withdrawn.to_string());
    let check = Check::RELATION_RESOLUTION;
    for (id, space, result, resolution) in [
        ("unknown", "alpha", ResultValue::Pass, "resolved"),
        (
            "retired",
            "alpha",
            ResultValue::Pass,
            "nonexistentConfirmed",
        ),
        ("unknown", "beta", ResultValue::Incomplete, "notFetched"),
        ("unissued", "alpha", ResultValue::Incomplete, "notFetched"),
    ] {
        let h = json!({"schemaVersion":"loj-history/v1alpha1","record":{"id":"unknown"},
            "revisions":[{"effective":{"base":{"determinedBy":{"record":{"id":id,"space":space}}}}}]});
        dir.write("repo/history.yaml", h.to_string());
        let report = run_with_space(&input, &[check], Some("alpha"));
        assert_eq!(report.result(check), Some(result));
        assert!(report
            .references
            .iter()
            .any(|r| r["target"] == format!("loj:{space}/{id}") && r["result"] == resolution));
    }
}

#[test]
fn duplicate_or_unidentified_l4_inputs_are_incomplete() {
    let dir = Scratch::new();
    dir.write(
        "registry/records/a7k2m9qd3x.yaml",
        record("a7k2m9qd3x").to_string(),
    );
    let h = json!({"schemaVersion":"loj-history/v1alpha1","record":{"id":"a7k2m9qd3x"},"revisions":[],"relations":[]});
    dir.write("a/history.yaml", h.to_string());
    dir.write("b/history.yaml", h.to_string());
    let input = Input::Records {
        registry: dir.0.join("registry"),
        repositories: vec![dir.0.join("a"), dir.0.join("b")],
    };
    let checks = input.default_checks();
    for value in [
        h,
        json!({"schemaVersion":"loj-history/v1alpha1","record":{"id":false}}),
    ] {
        dir.write("b/history.yaml", value.to_string());
        let report = run_with_space(&input, &checks, Some("alpha"));
        assert!(
            report
                .results
                .iter()
                .all(|(_, r)| *r == ResultValue::Incomplete),
            "{:?}",
            report.results
        );
    }
}

fn rules(result: &law_semantic::v1alpha2::PackageCheck) -> Vec<String> {
    result
        .report
        .diagnostics
        .iter()
        .filter(|d| d.class == Class::Error)
        .map(|d| d.rule.clone())
        .collect()
}

#[test]
fn amendment_contents_keep_their_own_article_context() {
    let dir = Scratch::new();
    // Two amendments: the first content holds a deleted and an active quoted
    // article; the second content holds a paragraph group. Neither content's
    // article context leaks into the next content or into the amending law.
    let text = "# 第一条\n<!-- loj:paragraph number=1 -->\n甲法の一部を次のように改正する。\n\
<!-- loj:amendment number=1 -->\n第四条及び第五条を次のように改める。\n<!-- loj:amendment-content -->\n\
# 第四条\n削除\n\n# 第五条（記録）\n<!-- loj:paragraph number=1 -->\n記録する。\n<!-- loj:end-paragraph -->\n\
<!-- loj:end-amendment-content -->\n<!-- loj:end-amendment -->\n\
<!-- loj:amendment number=2 -->\n第六条に次の一項を加える。\n<!-- loj:amendment-content -->\n\
<!-- loj:paragraph number=2 -->\n２　公表する。\n<!-- loj:end-paragraph -->\n\
<!-- loj:end-amendment-content -->\n<!-- loj:end-amendment -->\n<!-- loj:end-paragraph -->\n\
# 第二条\n<!-- loj:paragraph number=1 -->\n乙法の一部を次のように改正する。\n\
<!-- loj:item number=1 -->\n一　第二条を次のように改める。\n<!-- loj:amendment number=1 -->\n第二条を次のように改める。\n\
<!-- loj:amendment-content -->\n# 第二条\n<!-- loj:paragraph number=1 -->\n雪を記録する。\n<!-- loj:end-paragraph -->\n\
<!-- loj:end-amendment-content -->\n<!-- loj:end-amendment -->\n<!-- loj:end-item -->\n<!-- loj:end-paragraph -->\n";
    let result = package(&dir, text);
    assert_eq!(
        result.report.result(Check::L1),
        Some(ResultValue::Pass),
        "{:?}",
        result.report.diagnostics
    );
    let ast = result.ast.unwrap().to_string();
    let first = "synthetic/main/article/1/paragraph/1/amendment/1/content";
    assert!(ast.contains(&format!("\"{first}/article/4\"")), "{ast}");
    assert!(ast.contains("\"status\":\"deleted\""), "{ast}");
    assert!(ast.contains(&format!("\"{first}/article/5/paragraph/1\"")));
    let second = "synthetic/main/article/1/paragraph/1/amendment/2/content/paragraph/2";
    assert!(ast.contains(&format!("\"{second}\"")), "{ast}");
    assert!(ast.contains("\"synthetic/main/article/2/paragraph/1\""));
    let quoted = "synthetic/main/article/2/paragraph/1/item/1/amendment/1/content/article/2";
    assert!(ast.contains(&format!("\"{quoted}\"")), "{ast}");
}

#[test]
fn text_and_headings_in_amendment_contents_follow_the_document_rules() {
    let dir = Scratch::new();
    let head = "# 第一条\n<!-- loj:paragraph number=1 -->\n甲法の一部を次のように改正する。\n\
<!-- loj:amendment number=1 -->\n第五条を次のように改める。\n<!-- loj:amendment-content -->\n";
    let tail = "<!-- loj:end-amendment-content -->\n<!-- loj:end-amendment -->\n<!-- loj:end-paragraph -->\n";
    // Text after a quoted article heading, outside its paragraphs: MD-03.
    let loose = format!(
        "{head}# 第五条\n本文。\n<!-- loj:paragraph number=1 -->\n記録する。\n<!-- loj:end-paragraph -->\n{tail}"
    );
    assert!(rules(&package(&dir, &loose)).contains(&"MD-03".to_owned()));
    // A supplement heading in a content is unrecognized (HEAD-01), never HEAD-03.
    let supplement = format!(
        "{head}# 附　則\n<!-- loj:paragraph number=1 -->\n施行する。\n<!-- loj:end-paragraph -->\n{tail}"
    );
    let found = rules(&package(&dir, &supplement));
    assert!(found.contains(&"HEAD-01".to_owned()), "{found:?}");
    assert!(!found.contains(&"HEAD-03".to_owned()), "{found:?}");
    // In the article form, a paragraph after an article belongs to it.
    let article_form =
        "# 第一条\n<!-- loj:paragraph number=1 -->\n本文。\n<!-- loj:end-paragraph -->\n\
<!-- loj:paragraph number=2 -->\n２　本文。\n<!-- loj:end-paragraph -->\n";
    let result = package(&dir, article_form);
    assert_eq!(
        result.report.result(Check::L1),
        Some(ResultValue::Pass),
        "{:?}",
        result.report.diagnostics
    );
    assert!(result
        .ast
        .unwrap()
        .to_string()
        .contains("\"synthetic/main/article/1/paragraph/2\""));
}

#[test]
fn amendment_numbers_and_content_counts_are_checked() {
    let dir = Scratch::new();
    let amendment = |number: &str, contents: usize| {
        let content =
            "<!-- loj:amendment-content -->\n（見出し）\n<!-- loj:end-amendment-content -->\n";
        format!(
            "<!-- loj:amendment number={number} -->\n第五条の見出しを次のように改める。\n{}<!-- loj:end-amendment -->\n",
            content.repeat(contents)
        )
    };
    let law = |amendments: &str| {
        format!(
            "# 第一条\n<!-- loj:paragraph number=1 -->\n甲法の一部を次のように改正する。\n{amendments}<!-- loj:end-paragraph -->\n"
        )
    };
    let ok = law(&(amendment("1", 1) + &amendment("2", 1)));
    let result = package(&dir, &ok);
    assert_eq!(
        result.report.result(Check::L1),
        Some(ResultValue::Pass),
        "{:?}",
        result.report.diagnostics
    );
    for (name, text) in [
        ("gap", law(&(amendment("1", 1) + &amendment("3", 1)))),
        ("duplicate", law(&(amendment("1", 1) + &amendment("1", 1)))),
        ("no content", law(&amendment("1", 0))),
        ("two contents", law(&amendment("1", 2))),
    ] {
        let found = rules(&package(&dir, &text));
        assert!(found.contains(&"AMEND-01".to_owned()), "{name}: {found:?}");
    }
}

#[test]
fn amendment_contents_accept_any_subitem_level_and_must_be_closed() {
    let dir = Scratch::new();
    let head = "# 第一条\n<!-- loj:paragraph number=1 -->\n甲法の一部を次のように改正する。\n\
<!-- loj:amendment number=1 -->\n第五条第一号イに次のように加える。\n<!-- loj:amendment-content -->\n";
    let body = "<!-- loj:subitem level=2 number=1 -->\n（１）　霧\n<!-- loj:end-subitem -->\n";
    let tail = "<!-- loj:end-amendment-content -->\n<!-- loj:end-amendment -->\n<!-- loj:end-paragraph -->\n";
    let result = package(&dir, &format!("{head}{body}{tail}"));
    assert_eq!(
        result.report.result(Check::L1),
        Some(ResultValue::Pass),
        "{:?}",
        result.report.diagnostics
    );
    // A content left open at the end of the file fails; it never passes silently.
    let unclosed = package(&dir, &format!("{head}{body}"));
    assert_eq!(unclosed.report.result(Check::L1), Some(ResultValue::Fail));
    assert!(rules(&unclosed).contains(&"DIR-02".to_owned()));
}

#[test]
fn deeply_nested_amendments_are_incomplete_not_a_crash() {
    let dir = Scratch::new();
    let open = "<!-- loj:amendment number=1 -->\n改める。\n<!-- loj:amendment-content -->\n\
<!-- loj:paragraph number=1 -->\n本文。\n";
    let close = "<!-- loj:end-paragraph -->\n<!-- loj:end-amendment-content -->\n<!-- loj:end-amendment -->\n";
    let depth = 5_000;
    let text = format!(
        "# 第一条\n<!-- loj:paragraph number=1 -->\n本文。\n{}{}<!-- loj:end-paragraph -->\n",
        open.repeat(depth),
        close.repeat(depth)
    );
    let result = package(&dir, &text);
    assert_eq!(
        result.report.result(Check::L1),
        Some(ResultValue::Incomplete)
    );
}

/// LIST-01/02 boundaries beyond pkg-208..216.
#[test]
fn lists_are_numbered_in_order_and_kept_apart_from_items() {
    let dir = Scratch::new();
    let list = |n: &str, text: &str| {
        format!("<!-- loj:list number={n} -->\n{text}\n<!-- loj:end-list -->\n")
    };
    let paragraph = |body: &str| {
        format!("# 第一条\n<!-- loj:paragraph number=1 -->\n左の局を置く。\n{body}<!-- loj:end-paragraph -->\n")
    };
    // Lists beside a table in one parent; the order counts lists only, and
    // the text after the last list resumes the parent.
    let table = "<!-- loj:table number=1 -->\n<!-- loj:row key=k3v9 -->\n<!-- loj:cell -->\n欄\n<!-- loj:end-cell -->\n<!-- loj:end-row -->\n<!-- loj:end-table -->\n";
    let text = paragraph(&format!(
        "{}{table}{}続き。\n",
        list("1", "一　雲局"),
        list("2", "雨局")
    ));
    let result = package(&dir, &text);
    assert_eq!(
        rules(&result),
        Vec::<String>::new(),
        "{:?}",
        result.report.diagnostics
    );
    let ast = result.ast.unwrap();
    let p = &ast["root"]["content"][0]["content"][0]["content"][0];
    let first = &p["content"][1];
    assert_eq!(first["kind"], "List");
    assert_eq!(first["id"], "synthetic/main/article/1/paragraph/1/list/1");
    assert_eq!(first["display"], "");
    assert_eq!(first["number"], "1");
    // The leading 一 is text, not a display number.
    assert_eq!(first["content"], json!([{"text": "一　雲局\n"}]));
    assert_eq!(
        p["content"].as_array().unwrap().last().unwrap(),
        &json!({"text": "続き。\n"})
    );

    // A branch number, a gap and a start other than 1 break the order.
    for numbers in [["1", "1-2"], ["1", "3"], ["2", "3"]] {
        let text = paragraph(&format!(
            "{}{}",
            list(numbers[0], "雲局"),
            list(numbers[1], "雨局")
        ));
        let found = rules(&package(&dir, &text));
        assert!(
            !found.is_empty() && found.iter().all(|r| r == "LIST-01"),
            "{numbers:?}: {found:?}"
        );
    }
    // Items and lists in one paragraph are LIST-02.
    let item = "<!-- loj:item number=1 -->\n一　雲\n<!-- loj:end-item -->\n";
    let text = paragraph(&format!("{item}{}", list("1", "雨局")));
    assert_eq!(rules(&package(&dir, &text)), ["LIST-02"]);
    // A list directly under an article is a parent error (in a list: pkg-213).
    let text = format!("# 第一条\n{}", list("1", "雲局"));
    assert!(rules(&package(&dir, &text)).contains(&"DIR-02".to_owned()));
    // A heading inside a list leaves it unclosed.
    let text = paragraph("<!-- loj:list number=1 -->\n雲局\n# 第二条\n");
    let found = rules(&package(&dir, &text));
    assert!(found.contains(&"MD-03".to_owned()), "{found:?}");
}

/// AMEND-02: lists are a group of an amendment content of their own.
#[test]
fn an_amendment_content_may_be_a_group_of_lists() {
    let dir = Scratch::new();
    let content = |body: &str| {
        format!(
            "# 第一条\n<!-- loj:paragraph number=1 -->\n甲法の一部を次のように改正する。\n\
<!-- loj:amendment number=1 -->\n第三条に次の局を加える。\n<!-- loj:amendment-content -->\n{body}\
<!-- loj:end-amendment-content -->\n<!-- loj:end-amendment -->\n<!-- loj:end-paragraph -->\n"
        )
    };
    let lists = "<!-- loj:list number=1 -->\n雪局\n<!-- loj:end-list -->\n<!-- loj:list number=2 -->\n霧局\n<!-- loj:end-list -->\n";
    let result = package(&dir, &content(lists));
    assert_eq!(
        rules(&result),
        Vec::<String>::new(),
        "{:?}",
        result.report.diagnostics
    );
    assert!(result
        .ast
        .unwrap()
        .to_string()
        .contains("\"synthetic/main/article/1/paragraph/1/amendment/1/content/list/2\""));
    let table = "<!-- loj:table number=1 -->\n<!-- loj:row key=k3v9 -->\n<!-- loj:cell -->\n欄\n<!-- loj:end-cell -->\n<!-- loj:end-row -->\n<!-- loj:end-table -->\n";
    assert_eq!(
        rules(&package(&dir, &content(&format!("{lists}{table}")))),
        ["AMEND-02"]
    );
}

/// AMEND-01 `instruction=implicit` boundaries beyond pkg-217..222.
#[test]
fn amendments_without_instruction_text_hold_one_content_only() {
    let dir = Scratch::new();
    let implicit = |n: usize, article: &str| {
        format!("<!-- loj:amendment number={n} instruction=implicit -->\n<!-- loj:amendment-content -->\n# {article}\n削除\n\n<!-- loj:end-amendment-content -->\n<!-- loj:end-amendment -->\n")
    };
    let explicit = "<!-- loj:amendment number=1 -->\n第六條を次のように改める。\n<!-- loj:amendment-content -->\n# 第六條\n削除\n\n<!-- loj:end-amendment-content -->\n<!-- loj:end-amendment -->\n";
    let paragraph = |body: &str| {
        format!("# 第一条\n<!-- loj:paragraph number=1 -->\n甲法の一部を次のように改正する。\n{body}<!-- loj:end-paragraph -->\n")
    };
    // Instruction text between two implicit amendments separates them; an
    // implicit amendment may follow one with instruction text directly.
    let text = paragraph(&format!(
        "{}第八條を削る。\n{}",
        implicit(1, "第七條"),
        implicit(2, "第九條")
    ));
    let result = package(&dir, &text);
    assert_eq!(
        rules(&result),
        Vec::<String>::new(),
        "{:?}",
        result.report.diagnostics
    );
    let ast = result.ast.unwrap().to_string();
    assert!(ast.contains("\"instruction\":\"implicit\""), "{ast}");
    let text = paragraph(&format!("{explicit}{}", implicit(2, "第七條")));
    let result = package(&dir, &text);
    assert_eq!(
        rules(&result),
        Vec::<String>::new(),
        "{:?}",
        result.report.diagnostics
    );
    let ast = result.ast.unwrap().to_string();
    assert!(ast.contains("\"instruction\":\"explicit\""), "{ast}");

    // Only blank text between two implicit amendments: the second fails.
    let text = paragraph(&format!(
        "{}\n{}",
        implicit(1, "第七條"),
        implicit(2, "第九條")
    ));
    assert_eq!(rules(&package(&dir, &text)), ["AMEND-01"]);
    // A blank line before the content, and text after it, are AMEND-01.
    let blank_before = implicit(1, "第七條").replacen(
        " -->\n<!-- loj:amendment-content",
        " -->\n\n<!-- loj:amendment-content",
        1,
    );
    assert_eq!(
        rules(&package(&dir, &paragraph(&blank_before))),
        ["AMEND-01"]
    );
    let text_after = implicit(1, "第七條").replace(
        "<!-- loj:end-amendment -->",
        "附記\n<!-- loj:end-amendment -->",
    );
    assert_eq!(rules(&package(&dir, &paragraph(&text_after))), ["AMEND-01"]);
    // An amendment with instruction text keeps requiring it.
    let no_instruction = explicit.replace("第六條を次のように改める。\n", "");
    assert_eq!(
        rules(&package(&dir, &paragraph(&no_instruction))),
        ["AMEND-01"]
    );
}

/// HEAD-04: `削除` is followed by a blank line or the end of the file, at the
/// document level as in an amendment content.
#[test]
fn a_deleted_article_needs_a_blank_line_or_the_end_of_the_file() {
    let dir = Scratch::new();
    let active = "# 第二条\n<!-- loj:paragraph number=1 -->\n本文。\n<!-- loj:end-paragraph -->\n";
    for (text, expected) in [
        (format!("# 第一条\n削除\n\n{active}"), Vec::<&str>::new()),
        ("# 第一条\n削除\n".to_owned(), vec![]),
        ("# 第一条\n削除".to_owned(), vec![]),
        (format!("# 第一条\n削除\n{active}"), vec!["HEAD-04"]),
    ] {
        let result = package(&dir, &text);
        assert_eq!(
            rules(&result),
            expected,
            "{text:?}: {:?}",
            result.report.diagnostics
        );
        if let Some(ast) = result.ast {
            assert!(
                ast.to_string().contains("\"status\":\"deleted\""),
                "{text:?}"
            );
        }
    }
    // CRLF: the blank line is `\r\n`, and the finding covers the `削除` line
    // in original bytes.
    let crlf_active = active.replace('\n', "\r\n");
    let ok = format!("# 第一条\r\n削除\r\n\r\n{crlf_active}");
    assert_eq!(rules(&package(&dir, &ok)), Vec::<String>::new());
    let bad = format!("# 第一条\r\n削除\r\n{crlf_active}");
    let result = package(&dir, &bad);
    assert_eq!(rules(&result), ["HEAD-04"]);
    let start = bad.find("削除").unwrap();
    let location = result.report.diagnostics[0].location.as_ref().unwrap();
    assert_eq!(location["start"], start);
    assert_eq!(location["end"], start + "削除\r\n".len());
    // In an amendment content, `削除` right before the closing marker.
    let content = "# 第一条\n<!-- loj:paragraph number=1 -->\n甲法の一部を次のように改正する。\n\
<!-- loj:amendment number=1 -->\n第七条を次のように改める。\n<!-- loj:amendment-content -->\n# 第七条\n削除\n\
<!-- loj:end-amendment-content -->\n<!-- loj:end-amendment -->\n<!-- loj:end-paragraph -->\n";
    assert_eq!(rules(&package(&dir, content)), ["HEAD-04"]);
    let blank = content.replace("削除\n<!--", "削除\n\n<!--");
    assert_eq!(rules(&package(&dir, &blank)), Vec::<String>::new());
}

fn record_v2(id: &str, names: Value) -> Value {
    let mut r = record(id);
    r["schemaVersion"] = json!("loj-registry/v1alpha2");
    r["names"] = names;
    r
}
fn name(id: &str, kind: &str, value: &str) -> Value {
    json!({"id":id,"kind":kind,"value":value,
        "evidence":[{"source":"s","locator":"法令略称"}],"verification":{"state":"confirmed"}})
}
/// Registry check of the given Records: the result and the (rule, schemaVersion) of each error.
fn registry(records: &[Value]) -> (Option<ResultValue>, Vec<(String, String)>) {
    let dir = Scratch::new();
    for r in records {
        dir.write(
            &format!("records/{}.yaml", r["id"].as_str().unwrap()),
            r.to_string(),
        );
    }
    let report = run_with_space(
        &Input::Registry(dir.0.clone()),
        &[Check::REGISTRY],
        Some("loj"),
    );
    let errors = report
        .diagnostics
        .iter()
        .filter(|d| d.class == Class::Error)
        .map(|d| (d.rule.clone(), d.schema_version.clone()))
        .collect();
    (report.result(Check::REGISTRY), errors)
}
fn reg06() -> Vec<(String, String)> {
    vec![("REG-06".into(), "loj-registry/v1alpha2".into())]
}

#[test]
fn registry_names_compare_kind_and_code_points_within_one_record() {
    let pass = (Some(ResultValue::Pass), vec![]);
    // The same value under another kind, or in another Record, is allowed.
    assert_eq!(
        registry(&[record_v2(
            "a7k2m9qd3x",
            json!([
                name("m1", "abbreviation", "祝日法"),
                name("m2", "commonName", "祝日法")
            ])
        )]),
        pass
    );
    assert_eq!(
        registry(&[
            record_v2("a7k2m9qd3x", json!([name("m1", "abbreviation", "祝日法")])),
            record_v2("b7k2m9qd3x", json!([name("m1", "abbreviation", "祝日法")])),
        ]),
        pass
    );
    // Values are code point sequences, never normalized: a decomposed
    // dakuten, a full-width letter and a CJK compatibility ideograph differ.
    for (a, b) in [
        ("ガス法", "カ\u{3099}ス法"),
        ("Ａ法", "A法"),
        ("\u{f9a2}法", "廉法"),
    ] {
        assert_eq!(
            registry(&[record_v2(
                "a7k2m9qd3x",
                json!([name("m1", "abbreviation", a), name("m2", "abbreviation", b)])
            )]),
            pass,
            "{a} {b}"
        );
    }
    let duplicate = registry(&[record_v2(
        "a7k2m9qd3x",
        json!([
            name("m1", "abbreviation", "祝日法"),
            name("m2", "abbreviation", "祝日法")
        ]),
    )]);
    assert_eq!(duplicate, (Some(ResultValue::Fail), reg06()));
    let same_id = registry(&[record_v2(
        "a7k2m9qd3x",
        json!([
            name("m1", "abbreviation", "祝日法"),
            name("m1", "commonName", "休日法")
        ]),
    )]);
    assert_eq!(same_id, (Some(ResultValue::Fail), reg06()));
    // A name id may repeat the id of a number claim or a Source.
    assert_eq!(
        registry(&[record_v2(
            "a7k2m9qd3x",
            json!([name("s", "abbreviation", "祝日法")])
        )]),
        pass
    );
}

#[test]
fn registry_names_need_evidence_and_are_never_retracted() {
    let mut empty = name("m1", "abbreviation", "祝日法");
    empty["evidence"] = json!([]);
    empty["verification"] = json!({"state":"unverified","reason":"未照合"});
    assert_eq!(
        registry(&[record_v2("a7k2m9qd3x", json!([empty.clone()]))]),
        (Some(ResultValue::Fail), reg06())
    );
    // A confirmed name without evidence also breaks TYPE-05.
    empty["verification"] = json!({"state":"confirmed"});
    let (result, errors) = registry(&[record_v2("a7k2m9qd3x", json!([empty]))]);
    assert_eq!(result, Some(ResultValue::Fail));
    assert!(errors.contains(&reg06()[0]), "{errors:?}");
    assert!(
        errors.contains(&("TYPE-05".into(), "common/v1alpha1".into())),
        "{errors:?}"
    );
    let mut retracted = name("m1", "abbreviation", "祝日法");
    retracted["verification"] = json!({"state":"retracted","reason":"誤り"});
    assert_eq!(
        registry(&[record_v2("a7k2m9qd3x", json!([retracted]))]).1,
        reg06()
    );
    // A field missing inside a name is REG-06, not the top-level REG-02.
    for field in ["id", "kind", "value", "evidence", "verification"] {
        let mut partial = name("m1", "abbreviation", "祝日法");
        partial.as_object_mut().unwrap().remove(field);
        let mut errors = registry(&[record_v2("a7k2m9qd3x", json!([partial]))]).1;
        // A confirmed name without evidence also breaks TYPE-05.
        errors.retain(|e| !(field == "evidence" && e.0 == "TYPE-05"));
        assert_eq!(errors, reg06(), "{field}");
    }
    let mut empty_value = name("m1", "abbreviation", "");
    assert_eq!(
        registry(&[record_v2("a7k2m9qd3x", json!([empty_value.clone()]))]).1,
        reg06()
    );
    empty_value["value"] = json!("祝日法");
    empty_value["kind"] = json!("title");
    assert_eq!(
        registry(&[record_v2("a7k2m9qd3x", json!([empty_value]))]).1,
        reg06()
    );
    // The evidence of a name cites a Source of its Record (TYPE-03).
    let mut unknown = name("m1", "abbreviation", "祝日法");
    unknown["evidence"] = json!([{"source":"missing","locator":"1"}]);
    assert_eq!(
        registry(&[record_v2("a7k2m9qd3x", json!([unknown]))]).1,
        [("TYPE-03".to_owned(), "common/v1alpha1".to_owned())]
    );
}

#[test]
fn registry_versions_are_checked_by_their_own_record() {
    // v1alpha2 requires the list (REG-02); v1alpha1 does not know it (REG-01).
    let mut missing = record_v2("a7k2m9qd3x", json!([]));
    missing.as_object_mut().unwrap().remove("names");
    assert_eq!(
        registry(&[missing]).1,
        [("REG-02".to_owned(), "loj-registry/v1alpha2".to_owned())]
    );
    let mut v1 = record("a7k2m9qd3x");
    v1["names"] = json!([]);
    assert_eq!(
        registry(&[v1]).1,
        [("REG-01".to_owned(), "loj-registry/v1alpha1".to_owned())]
    );
    // A collision is stamped with the version of the Record that reports it.
    let (_, errors) = registry(&[record_v2("a7k2m9qd3x", json!([])), {
        let mut b = record_v2("b7k2m9qd3x", json!([]));
        b["aliases"] = json!([{"id":"A7K2M9QD3X","evidence":[{"source":"s","locator":"1"}],
            "verification":{"state":"confirmed"}}]);
        b
    }]);
    assert_eq!(
        errors,
        [("RID-01".to_owned(), "loj-registry/v1alpha2".to_owned())]
    );
    // Other versions, and values not exactly equal to a version, stay
    // unprocessable (CORE-02).
    for version in [
        "loj-registry/v1alpha4",
        "LOJ-registry/v1alpha3",
        "loj-registry/v1alpha3 ",
    ] {
        let mut other = record_v3("a7k2m9qd3x");
        other["schemaVersion"] = json!(version);
        assert_eq!(
            registry(&[other]).0,
            Some(ResultValue::Incomplete),
            "{version}"
        );
    }
}

fn record_v3(id: &str) -> Value {
    let mut r = record_v2(id, json!([]));
    r["schemaVersion"] = json!("loj-registry/v1alpha3");
    r
}

/// Registry check of Records written under the given file names (without
/// `.yaml`): the result and the (rule, schemaVersion) of each error.
fn registry_files(records: &[(&str, Value)]) -> (Option<ResultValue>, Vec<(String, String)>) {
    let dir = Scratch::new();
    for (name, r) in records {
        dir.write(&format!("records/{name}.yaml"), r.to_string());
    }
    let report = run_with_space(
        &Input::Registry(dir.0.clone()),
        &[Check::REGISTRY],
        Some("loj"),
    );
    let mut errors: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.class == Class::Error)
        .map(|d| (d.rule.clone(), d.schema_version.clone()))
        .collect();
    errors.sort();
    (report.result(Check::REGISTRY), errors)
}

/// loj-registry/v1alpha3 reads the common types of common/v1alpha3 (a Source
/// may hold `artifacts`), and RID-01 compares both the file name and the
/// `id` of a Record whose two differ with the IDs of the other Records.
#[test]
fn registry_v1alpha3_compares_file_names_and_ids() {
    let v3 = |rule: &str| (rule.to_owned(), "loj-registry/v1alpha3".to_owned());
    let mut a = record_v3("a7k2m9qd3x");
    a["sources"][0]["artifacts"] =
        json!([{"digest": format!("sha256:{}", "0".repeat(64)), "mediaType": "application/pdf"}]);
    let b = record_v3("b7k2m9qd3x");
    assert_eq!(
        registry_files(&[("a7k2m9qd3x", a.clone()), ("b7k2m9qd3x", b.clone())]),
        (Some(ResultValue::Pass), vec![])
    );
    // Artifacts are not a field of the common types of v1alpha2 Records.
    let mut a2 = a.clone();
    a2["schemaVersion"] = json!("loj-registry/v1alpha2");
    assert_eq!(
        registry_files(&[("a7k2m9qd3x", a2)]).0,
        Some(ResultValue::Fail)
    );
    // A unique file name whose `id` is another Record's ID (ignoring case).
    let mut c = record_v3("A7K2M9QD3X");
    c["id"] = json!("A7K2M9QD3X");
    assert_eq!(
        registry_files(&[("a7k2m9qd3x", a.clone()), ("c7k2m9qd3x", c)]),
        (Some(ResultValue::Fail), vec![v3("REG-01"), v3("RID-01")])
    );
    // A unique `id` whose file name is another Record's alias.
    let mut aliased = b.clone();
    aliased["aliases"] = json!([{"id":"d7k2m9qd3x","evidence":[{"source":"s","locator":"1"}],
        "verification":{"state":"confirmed"}}]);
    assert_eq!(
        registry_files(&[
            ("b7k2m9qd3x", aliased.clone()),
            ("d7k2m9qd3x", record_v3("e7k2m9qd3x"))
        ]),
        (Some(ResultValue::Fail), vec![v3("REG-01"), v3("RID-01")])
    );
    // The same ID twice within one Record is no collision: a file name that
    // differs from the `id` only in case, or an alias equal to the `id`.
    assert_eq!(
        registry_files(&[("A7K2M9QD3X", a.clone())]),
        (Some(ResultValue::Fail), vec![v3("REG-01")])
    );
    let mut own = a.clone();
    own["aliases"] = json!([{"id":"A7K2M9QD3X","evidence":[{"source":"s","locator":"1"}],
        "verification":{"state":"confirmed"}}]);
    assert_eq!(registry_files(&[("a7k2m9qd3x", own)]).1, vec![]);
    // A collision with a retired Record is the reuse of its ID (RID-05). The
    // file names differ in more than case, for case-insensitive file systems.
    let mut merged = record_v3("f7k2m9qd3x");
    merged["aliases"] = json!([{"id":"h7k2m9qd3x","evidence":[{"source":"s","locator":"1"}],
        "verification":{"state":"confirmed"}}]);
    merged["status"] = json!("merged");
    merged["replacedBy"] = json!([{"record":{"id":"a7k2m9qd3x"},
        "evidence":[{"source":"s","locator":"2"}],"verification":{"state":"confirmed"}}]);
    assert_eq!(
        registry_files(&[
            ("a7k2m9qd3x", a),
            ("f7k2m9qd3x", merged),
            ("H7K2M9QD3X", record_v3("g7k2m9qd3x"))
        ]),
        (Some(ResultValue::Fail), vec![v3("REG-01"), v3("RID-05")])
    );
}

fn l2_body(body: &str) -> String {
    format!(
        "# 第一条\r\n<!-- loj:paragraph number=1 -->\r\n{body}\r\n<!-- loj:end-paragraph -->\r\n"
    )
}

#[test]
fn reserved_links_are_l1_only_and_do_not_change_v2() {
    let dir = Scratch::new();
    let body = l2_body("[x](LoJxReF:abc) and [y](lojxref:) and [z](loj:abc)");
    let old = package(&dir, &body);
    assert_eq!(old.report.result(Check::L1), Some(ResultValue::Pass));
    let current = package_version(&dir, "loj/v1alpha3", &body);
    assert_eq!(rules(&current), ["REF-08", "REF-08"]);
    let l2 = law_semantic::v1alpha2::check(&dir.0, &[Check::L2]);
    assert_eq!(
        l2.report.result(Check::L2),
        Some(ResultValue::NotApplicable)
    );
    assert!(l2.ast.is_none());
    let examples = l2_body("![a](lojxref:img) and `[b](lojxref:code)` and [c](lojxref2:x)");
    assert!(rules(&package_version(&dir, "loj/v1alpha3", &examples)).is_empty());
}

#[test]
fn scope_labels_require_more_than_existing_nodes() {
    let dir = fixture("conformance/v1alpha3/invalid/pkg-284/repo");
    let source = std::fs::read_to_string(dir.0.join("history.yaml")).unwrap();
    for (text, nodes, expected) in [
        ("第三条第二項", "1", Class::Error),
        ("成人の日の項", "1", Class::Undetermined),
        (
            "第一条及び第二条",
            "1\", \"20990101-act-1/main/article/2:3",
            Class::Undetermined,
        ),
    ] {
        dir.write(
            "history.yaml",
            source
                .replace("第二條及ヒ第三條", text)
                .replace("main/article/1\"", &format!("main/article/{nodes}\"")),
        );
        let report = repository(&dir);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.rule == "TYPE-07" && d.class == expected),
            "{:?}",
            report.diagnostics
        );
    }
}

/// TYPE-07 aligns each part of a label with the nodes, so a scope with two
/// or more nodes is no longer undetermined as a whole (#115).
#[test]
fn scope_labels_with_several_nodes_are_aligned_by_part() {
    let source = "第二條及ヒ第三條, nodes: [\"20990101-act-1/main/article/2:3\"]";
    let two = ", nodes: [\"20990101-act-1/main/article/1\", \"20990101-act-1/main/article/2:3\"]";
    for (text, nodes, result) in [
        ("第五条及び第六条", two, ResultValue::Fail),
        ("第一条及び第二条から第三条まで", two, ResultValue::Pass),
        ("第一条及び第二条", two, ResultValue::Incomplete),
        ("第一条及び成人の日の項", two, ResultValue::Incomplete),
    ] {
        let dir = fixture("conformance/v1alpha3/valid/pkg-282/repo");
        let history = std::fs::read_to_string(dir.0.join("history.yaml")).unwrap();
        assert!(history.contains(source));
        dir.write(
            "history.yaml",
            history.replace(source, &format!("{text}{nodes}")),
        );
        let report = repository(&dir);
        assert_eq!(
            report.result(Check::EVIDENCE),
            Some(result),
            "{text} {:?}",
            report.diagnostics
        );
    }
}

/// TYPE-07 cannot compare an appendix by number (an appended material has
/// none, and the title is not compared), so a label naming one is
/// undetermined whatever its nodes, as the specification decided (#120,
/// law-of-japan/loj-spec#260; #131).
#[test]
fn scope_labels_naming_appendices_are_undetermined() {
    let source = "第二條及ヒ第三條, nodes: [\"20990101-act-1/main/article/2:3\"]";
    let table = ", nodes: [\"20990101-act-1/appendix/t1\"]";
    let article = ", nodes: [\"20990101-act-1/main/article/1\"]";
    for (text, nodes, result) in [
        ("別表第一", table, ResultValue::Incomplete),
        ("別表第二", table, ResultValue::Incomplete),
        ("別表第一の表", table, ResultValue::Incomplete),
        ("別表第一", article, ResultValue::Incomplete),
    ] {
        let dir = fixture("conformance/v1alpha3/valid/pkg-282/repo");
        let history = std::fs::read_to_string(dir.0.join("history.yaml")).unwrap();
        dir.write(
            "history.yaml",
            history.replace(source, &format!("{text}{nodes}")),
        );
        let manifest = "versions/d5g8j3m6/law.yaml";
        let law = std::fs::read_to_string(dir.0.join(manifest)).unwrap();
        let law = law.replace(
            "\"parent\": \"main\"
    }
  ]",
            "\"parent\": \"main\"
    },
    {
      \"path\": \"table.md\",
      \"parent\": \"appendix/t1\"
    }
  ],
  \"appendices\": [{\"key\": \"t1\", \"title\": \"別表第一（第一条関係）\"}]",
        );
        assert!(law.contains("appendices"), "{law}");
        dir.write(manifest, law);
        dir.write(
            "versions/d5g8j3m6/table.md",
            "# 別表第一（第一条関係）

雲の種類
",
        );
        let report = repository(&dir);
        assert_eq!(
            report.result(Check::L1),
            Some(ResultValue::Pass),
            "{:?}",
            report.diagnostics
        );
        assert_eq!(
            report.result(Check::EVIDENCE),
            Some(result),
            "{text} {:?}",
            report.diagnostics
        );
    }
}

/// TYPE-07 aligns scope labels for loj/v1alpha4 versions as for loj/v1alpha3,
/// and reports with common/v1alpha3, the common version of the combinations
/// with loj/v1alpha4 (CORE-05 combinations 11 and 13).
#[test]
fn scope_labels_are_aligned_for_loj_v1alpha4_versions() {
    for (case, result, class) in [
        ("valid/pkg-282", ResultValue::Pass, None),
        (
            "valid/pkg-283",
            ResultValue::Incomplete,
            Some(Class::Undetermined),
        ),
        ("invalid/pkg-284", ResultValue::Fail, Some(Class::Error)),
    ] {
        let dir = fixture(&format!("conformance/v1alpha3/{case}/repo"));
        assert_eq!(
            redeclare(&dir.0, "law.yaml", "loj/v1alpha3", "loj/v1alpha4"),
            1,
            "{case}"
        );
        let report = repository(&dir);
        assert_eq!(report.result(Check::L1), Some(ResultValue::Pass), "{case}");
        assert_eq!(
            report.result(Check::EVIDENCE),
            Some(result),
            "{case} {:?}",
            report.diagnostics
        );
        let type07: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.rule == "TYPE-07")
            .map(|d| (d.schema_version.as_str(), d.class))
            .collect();
        match class {
            None => assert!(type07.is_empty(), "{case} {type07:?}"),
            Some(class) => assert_eq!(type07, [("common/v1alpha3", class)], "{case}"),
        }
    }
}

/// TYPE-07/08: the nodes of a condition of application (HIST-07) are those of
/// the revision that has the condition, also without a basis, and its
/// findings point to the Scope.
#[test]
fn scopes_of_conditions_are_checked_in_their_own_revision() {
    const SCOPE: &str = "scope: {text: この法律の施行の際現に保管している雲}";
    const PROVISIONS: &str = "[{text: 第二条, nodes: [8ab2m4d9cd/main/article/2]}]";
    const BASIS: &str = "    basis: [{relation: rel-amend, items: [i1, i2]}]\n";
    let at = "/revisions/1/applicability/conditions/0";
    let check = |edits: &[(&str, &str)]| {
        let dir = fixture("conformance/common/v1alpha3/valid/common-115/repo");
        for (from, to) in edits {
            edit(&dir.0.join("history.yaml"), from, to);
        }
        let report = repository(&dir);
        let found: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.rule.starts_with("TYPE-"))
            .map(|d| {
                assert!(!d.schema_version.ends_with("v1alpha1"), "{d:?}");
                let pointer = d.location.as_ref().unwrap()["pointer"].as_str().unwrap();
                (d.rule.clone(), d.class, pointer.to_owned())
            })
            .collect();
        (report.result(Check::EVIDENCE).unwrap(), found)
    };
    let second = "[{text: 第一条, nodes: [8ab2m4d9cd/main/article/1]}, \
                  {text: 第三条, nodes: [8ab2m4d9cd/main/article/3]}]";
    let content = "[{text: 雲の定め, nodes: [8ab2m4d9cd/main/article/2]}]";
    let with_nodes =
        |n: u32| format!("scope: {{text: 第二条の雲, nodes: [8ab2m4d9cd/main/article/{n}]}}");
    let type07 = |class, pointer: String| vec![("TYPE-07".to_owned(), class, pointer)];
    assert_eq!(check(&[]), (ResultValue::Pass, vec![]));
    // Provisions without nodes are not compared.
    assert_eq!(
        check(&[(PROVISIONS, "[{text: 第九条}]")]),
        (ResultValue::Pass, vec![])
    );
    // Each item is checked, with or without a basis.
    for basis in [BASIS, ""] {
        assert_eq!(
            check(&[(PROVISIONS, second), (BASIS, basis)]),
            (
                ResultValue::Fail,
                type07(Class::Error, format!("{at}/provisions/1"))
            )
        );
    }
    assert_eq!(
        check(&[(PROVISIONS, content)]),
        (
            ResultValue::Incomplete,
            type07(Class::Undetermined, format!("{at}/provisions/0"))
        )
    );
    // The `scope` of the condition: a node of the base revision only.
    assert_eq!(
        check(&[(SCOPE, &with_nodes(3))]),
        (
            ResultValue::Fail,
            type07(Class::Error, format!("{at}/scope"))
        )
    );
}

/// HIST-07: `provisions` is a list of one or more Scopes. What is wrong
/// inside a Scope is TYPE-06.
#[test]
fn malformed_provisions_are_reported_under_their_rule() {
    for (value, rule) in [
        ("[]", "HIST-07"),
        ("第二条", "HIST-07"),
        ("[{nodes: [8ab2m4d9cd/main/article/2]}]", "TYPE-06"),
    ] {
        let dir = fixture("conformance/common/v1alpha3/valid/common-115/repo");
        edit(
            &dir.0.join("history.yaml"),
            "[{text: 第二条, nodes: [8ab2m4d9cd/main/article/2]}]",
            value,
        );
        let report = repository(&dir);
        let rules: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.class == Class::Error)
            .map(|d| d.rule.as_str())
            .collect();
        assert_eq!(rules, [rule], "{value}: {:?}", report.diagnostics);
    }
}

/// loj-history/v1alpha1 has no such rule: the nodes of a condition's `scope`
/// stay unchecked.
#[test]
fn scopes_of_conditions_are_not_checked_in_history_v1alpha1() {
    let dir = fixture("conformance/common/v1alpha3/valid/common-115/repo");
    let history = dir.0.join("history.yaml");
    edit(&history, "loj-history/v1alpha2", "loj-history/v1alpha1");
    edit(
        &history,
        "          provisions: [{text: 第二条, nodes: [8ab2m4d9cd/main/article/2]}]\n",
        "",
    );
    let evidence = |report: law_semantic::common::Report| {
        assert!(
            !report.diagnostics.iter().any(|d| d.rule == "TYPE-07"),
            "{:?}",
            report.diagnostics
        );
        report.result(Check::EVIDENCE)
    };
    let before = evidence(repository(&dir));
    edit(
        &history,
        "scope: {text: この法律の施行の際現に保管している雲}",
        "scope: {text: 第三条の雲, nodes: [8ab2m4d9cd/main/article/3]}",
    );
    assert_eq!(evidence(repository(&dir)), before);
}

#[test]
fn appendix_marker_names_apply_even_when_attributes_are_invalid() {
    use law_semantic::v1alpha2::{check_with_fallback, Version};
    let dir = fixture("conformance/v1alpha3/invalid/pkg-279");
    let first = "# 別表第一\r\n\r\n| 雲 |\r\n| --- |\r\n| 雨雲 |\r\n";
    dir.write("title.md", first);
    let check = || check_with_fallback(&dir.0, &[Check::L1], Version::V1alpha2);
    dir.write("second.md", "<!-- loj:table -->\n");
    let current = check();
    assert!(rules(&current).iter().any(|r| r == "DIR-01"));
    let gfm = current
        .report
        .diagnostics
        .iter()
        .find(|d| d.rule == "TABLE-01")
        .unwrap();
    assert_eq!(gfm.schema_version, "loj/v1alpha3");
    assert_eq!(gfm.location.as_ref().unwrap()["path"], "title.md");
    assert_eq!(gfm.location.as_ref().unwrap()["end"], first.len());
    for marker in ["<!-- loj:foo -->", "<!-- loj:paragraph number=x -->"] {
        dir.write("second.md", marker);
        let current = check();
        assert!(rules(&current).iter().any(|r| r == "HEAD-03"));
        assert!(!rules(&current).iter().any(|r| r == "TABLE-01"));
    }
    dir.write(
        "second.md",
        "\x60\x60\x60\n<!-- loj:table -->\n\x60\x60\x60\n",
    );
    assert!(rules(&check()).is_empty());
    dir.write("title.md", format!("\u{feff}{first}"));
    assert!(rules(&check()).iter().any(|r| r == "BASIC-02"));
}

#[test]
fn row_roles_are_versioned_and_checked_per_table() {
    let dir = Scratch::new();
    let table = "<!-- loj:table number=1 -->\n<!-- loj:row key=k3v9 role=header -->\n<!-- loj:cell -->\n見出し\n<!-- loj:end-cell -->\n<!-- loj:end-row -->\n<!-- loj:end-table -->";
    let body = l2_body(&format!(
        "本文\n{table}\n{}",
        table.replace("number=1", "number=2")
    ));
    assert!(rules(&package(&dir, &body)).iter().any(|r| r == "DIR-01"));
    let result = package_version(&dir, "loj/v1alpha3", &body);
    assert!(rules(&result).is_empty());
    assert!(rules(&package_version(
        &dir,
        "loj/v1alpha3",
        &body.replace("role=header", "role=header role=header")
    ))
    .iter()
    .any(|r| r == "DIR-01"));
}

#[test]
fn l2_mark_limit_never_publishes_partial_results() {
    let dir = Scratch::new();
    package_version(&dir, "loj/v1alpha3", &l2_body("本文"));
    dir.write("main.md", l2_body(&"[a](lojref:main)".repeat(20_001)));
    let checked = law_semantic::v1alpha2::check(&dir.0, &[Check::L0, Check::L1, Check::L2]);
    assert_eq!(checked.report.result(Check::L0), Some(ResultValue::Pass));
    assert_eq!(
        checked.report.result(Check::L1),
        Some(ResultValue::Incomplete)
    );
    assert_eq!(
        checked.report.result(Check::L2),
        Some(ResultValue::Incomplete)
    );
    assert!(checked.ast.is_none() && checked.report.node_references.is_empty());
    assert_eq!(checked.report.diagnostics[0].rule, "VAL-04");
}

#[test]
fn l2_uses_raw_label_text_and_original_source_bytes() {
    let dir = Scratch::new();
    let label = "**日**\\]&amp;\r\n次";
    let body = format!("雲😀[{label}](lojref:main)へ[本文](lojref:main&#47;article/1)。");
    let source = l2_body(&body);
    let plain = package_version(
        &dir,
        "loj/v1alpha3",
        &l2_body(&format!("雲😀{label}へ本文。")),
    );
    let marked = package_version(&dir, "loj/v1alpha3", &source);
    assert!(plain.ast.is_some(), "{:?}", plain.report.diagnostics);
    assert_eq!(plain.ast, marked.ast);
    assert!(marked.report.node_references.is_empty());
    let checked = law_semantic::v1alpha2::check(&dir.0, &[Check::L2]);
    let refs = &checked.report.node_references;
    assert_eq!(checked.report.result(Check::L2), Some(ResultValue::Pass));
    assert_eq!(refs.len(), 2);
    assert_eq!(refs[0]["from"]["offset"], 2);
    assert_eq!(refs[0]["from"]["length"], label.chars().count());
    assert_eq!(refs[1]["from"]["offset"], 3 + label.chars().count());
    for pos in &checked.positions {
        if let Some(spans) = pos["spans"].as_array() {
            let raw: String = spans
                .iter()
                .map(|s| {
                    &source[usize::try_from(s["start"].as_u64().unwrap()).unwrap()
                        ..usize::try_from(s["end"].as_u64().unwrap()).unwrap()]
                })
                .collect();
            assert_eq!(pos["text"], raw);
        }
    }
    dir.write("main.md", format!("\u{feff}{source}"));
    let bom = law_semantic::v1alpha2::check(&dir.0, &[Check::L2]);
    assert_eq!(bom.report.result(Check::L2), Some(ResultValue::Incomplete));
    let old = package(&dir, &source);
    assert!(old.ast.unwrap().to_string().contains("lojref:main"));
}

#[test]
fn l2_distinguishes_link_forms_and_keeps_syntax_independent_of_l1() {
    let dir = Scratch::new();
    let check = |body: &str| {
        package_version(&dir, "loj/v1alpha3", &l2_body(body));
        law_semantic::v1alpha2::check(&dir.0, &[Check::L2]).report
    };
    let none = check("![画像](lojref:main) `[例](lojref:main)` [固定](loj:a/b/c) 他法第一条");
    assert_eq!(none.result(Check::L2), Some(ResultValue::NotApplicable));
    for body in [
        "[例](LOJREF:main)",
        "[例](lojref:main \"\")",
        "[例](lojref:main/article/01)",
        "[例](lojref:main..main..main)",
        "[例][]\n\n[例]: lojref:main",
        "[例]\n\n[例]: lojref:main",
    ] {
        let report = check(body);
        assert_eq!(report.result(Check::L2), Some(ResultValue::Fail), "{body}");
        assert_eq!(report.node_references.len(), 1);
        assert_eq!(report.diagnostics.last().unwrap().rule, "REF-02");
    }
    let r = check("[例](lojref:main..main/article/1)");
    assert_eq!(r.diagnostics.last().unwrap().rule, "REF-06");
    let r = check("[例](lojref:main/article/9..main/article/1)");
    assert_eq!(r.diagnostics.len(), 1);
    assert_eq!(r.diagnostics[0].rule, "REF-04");
    dir.write(
        "main.md",
        "# 第一条\n<!-- loj:paragraph number=1 -->\n本文\n",
    );
    let r = law_semantic::v1alpha2::check(&dir.0, &[Check::L1, Check::L2]).report;
    assert_eq!(r.result(Check::L1), Some(ResultValue::Fail));
    assert_eq!(r.result(Check::L2), Some(ResultValue::NotApplicable));
    let r = law_semantic::v1alpha2::check(&dir.0.join("absent"), &[Check::L2]).report;
    assert_eq!(r.result(Check::L2), Some(ResultValue::Incomplete));
}

/// An article with one paragraph whose items show `displays` and carry the
/// marker numbers `numbers`.
fn ranked_items(displays: &[&str], numbers: &[u32]) -> String {
    assert_eq!(
        displays.len(),
        numbers.len(),
        "one marker number per display"
    );
    let mut text = "# 第一条\n<!-- loj:paragraph number=1 -->\n本文。\n".to_owned();
    for (display, number) in displays.iter().zip(numbers) {
        text.push_str(&format!(
            "<!-- loj:item number={number} -->\n{display}　号の本文。\n<!-- loj:end-item -->\n"
        ));
    }
    text + "<!-- loj:end-paragraph -->\n"
}

#[test]
fn ranked_item_displays_are_accepted_by_loj_v1alpha3_only() {
    let dir = Scratch::new();
    let text = ranked_items(
        &["第一", "二", "第十一", "第九千九百九十九"],
        &[1, 2, 11, 9999],
    );
    let v3 = package_version(&dir, "loj/v1alpha3", &text);
    assert_eq!(
        v3.report.result(Check::L1),
        Some(ResultValue::Pass),
        "{:?}",
        v3.report.diagnostics
    );
    let ast = v3.ast.unwrap();
    assert_eq!(ast["schemaVersion"], "loj/v1alpha3");
    let ast = ast.to_string();
    assert!(ast.contains(r#""display":"第十一""#), "{ast}");
    assert!(ast.contains("第十一　号の本文。"), "{ast}");
    // The published loj/v1alpha2 keeps reporting the ranked form.
    let v2 = package(&dir, &text);
    assert_eq!(rules(&v2), ["DISP-01", "DISP-01", "DISP-01"]);
    assert!(v2
        .report
        .diagnostics
        .iter()
        .all(|d| d.schema_version == "loj/v1alpha2"));
}

#[test]
fn ranked_item_displays_reject_other_forms() {
    let dir = Scratch::new();
    for (display, number) in [
        ("第二", 1),     // the rank must match the marker
        ("第1", 1),      // ASCII digits
        ("第１", 1),     // full-width digits
        ("第一ノ二", 1), // a branch with ノ
        ("第一の二", 1), // a branch with の
        ("第", 1),       // an empty rank
        ("第〇", 1),     // not a NUM-01 component
        ("第一一", 11),  // not a NUM-01 component
        ("第第一", 1),   // `第` only once
        ("一第", 1),     // `第` only in front
    ] {
        let result = package_version(&dir, "loj/v1alpha3", &ranked_items(&[display], &[number]));
        assert_eq!(rules(&result), ["DISP-01"], "{display}");
        let d = &result.report.diagnostics[0];
        assert_eq!(d.schema_version, "loj/v1alpha3", "{display}");
    }
    // A ranked display without body text after it is still incomplete.
    let bare = "# 第一条\n<!-- loj:paragraph number=1 -->\n本文。\n<!-- loj:item number=1 -->\n第一\n<!-- loj:end-item -->\n<!-- loj:end-paragraph -->\n";
    assert_eq!(
        rules(&package_version(&dir, "loj/v1alpha3", bare)),
        ["DISP-01"]
    );
}

#[test]
fn ranked_displays_are_items_only() {
    let dir = Scratch::new();
    let paragraph = "# 第一条\n<!-- loj:paragraph number=1 -->\n本文。\n<!-- loj:end-paragraph -->\n<!-- loj:paragraph number=2 -->\n第二　項の本文。\n<!-- loj:end-paragraph -->\n";
    let subitem = "# 第一条\n<!-- loj:paragraph number=1 -->\n本文。\n<!-- loj:item number=1 -->\n一　号の本文。\n<!-- loj:subitem level=1 number=1 -->\n第一　細分の本文。\n<!-- loj:end-subitem -->\n<!-- loj:end-item -->\n<!-- loj:end-paragraph -->\n";
    for text in [paragraph, subitem] {
        assert_eq!(
            rules(&package_version(&dir, "loj/v1alpha3", text)),
            ["DISP-01"]
        );
    }
}

#[test]
fn other_package_versions_stay_unprocessable() {
    let dir = Scratch::new();
    for version in ["loj/v1alpha6", "loj/v1alpha", "LOJ/v1alpha3"] {
        let result = package_version(&dir, version, &ranked_items(&["第一"], &[1]));
        assert_eq!(
            result.report.result(Check::L0),
            Some(ResultValue::Incomplete)
        );
        assert_eq!(
            result.report.result(Check::L1),
            Some(ResultValue::Incomplete)
        );
        assert!(result.ast.is_none());
    }
}

fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn display_consistency_reads_loj_v1alpha3_packages() {
    let spec = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/loj-spec");
    let dir = Scratch::new();
    copy_tree(
        &spec.join("conformance/loj-registry/v1alpha1/valid/reg-001/registry"),
        &dir.0.join("registry"),
    );
    copy_tree(
        &spec.join("conformance/common/v1alpha1/valid/common-014/hist-001"),
        &dir.0.join("repo"),
    );
    // Without a rebuild report, so the packages may be loj/v1alpha3 (CORE-05).
    std::fs::remove_file(dir.0.join("repo/rebuild.yaml")).unwrap();
    let check = || {
        law_semantic::checks::run_with_space(
            &law_semantic::checks::Input::Records {
                registry: dir.0.join("registry"),
                repositories: vec![dir.0.join("repo")],
            },
            &[Check::DISPLAY_CONSISTENCY],
            Some("loj"),
        )
        .to_json()
    };
    let v2 = check();
    assert!(v2.to_string().contains("XREF-05"), "{v2}");
    let mut changed = 0;
    for entry in std::fs::read_dir(dir.0.join("repo/versions")).unwrap() {
        let manifest = entry.unwrap().path().join("law.yaml");
        let text = std::fs::read_to_string(&manifest).unwrap();
        assert!(text.contains("loj/v1alpha2"));
        let text = text.replace("loj/v1alpha2", "loj/v1alpha3");
        assert!(!text.contains("loj/v1alpha2"));
        std::fs::write(&manifest, text).unwrap();
        changed += 1;
    }
    assert!(changed > 0);
    // The package number is compared the same way, not left undetermined.
    assert_eq!(check(), v2);
}

#[test]
fn repository_checks_read_loj_v1alpha3_packages() {
    let spec = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/loj-spec");
    let dir = Scratch::new();
    copy_tree(
        &spec.join("conformance/loj-history/v1alpha1/valid/hist-001/repo"),
        &dir.0,
    );
    // Without a rebuild report, so the packages may be loj/v1alpha3 (CORE-05).
    std::fs::remove_file(dir.0.join("rebuild.yaml")).unwrap();
    let checks = [
        Check::L0,
        Check::L1,
        Check::HISTORY_STRUCTURE,
        Check::EVIDENCE,
    ];
    let check = || run_with_space(&Input::Repository(dir.0.clone()), &checks, Some("loj"));
    let v2 = check();
    for c in checks {
        assert_eq!(v2.result(c), Some(ResultValue::Pass), "{c:?}");
    }
    let mut changed = 0;
    for entry in std::fs::read_dir(dir.0.join("versions")).unwrap() {
        let manifest = entry.unwrap().path().join("law.yaml");
        let text = std::fs::read_to_string(&manifest)
            .unwrap()
            .replace("loj/v1alpha2", "loj/v1alpha3");
        assert!(!text.contains("loj/v1alpha2"));
        std::fs::write(&manifest, text).unwrap();
        changed += 1;
    }
    assert!(changed > 0);
    let v3 = check();
    for c in checks {
        assert_eq!(v3.result(c), Some(ResultValue::Pass), "{c:?}");
    }
    assert_eq!(v3.diagnostics.len(), v2.diagnostics.len());
}

/// Registry check of one Record: the result and the (rule, version) of the
/// errors about missing properties.
fn missing(r: &Value) -> (Option<ResultValue>, Vec<(String, String)>) {
    let dir = Scratch::new();
    dir.write("records/a7k2m9qd3x.yaml", r.to_string());
    let report = run_with_space(
        &Input::Registry(dir.0.clone()),
        &[Check::REGISTRY],
        Some("loj"),
    );
    let rules = report
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("is a required property"))
        .map(|d| (d.rule.clone(), d.schema_version.clone()))
        .collect();
    (report.result(Check::REGISTRY), rules)
}

/// VAL-07: a field the REG-02 table requires is reported as REG-02 when it
/// is missing, in every registry version.
#[test]
fn missing_record_fields_are_reg_02() {
    for (version, base) in [
        ("loj-registry/v1alpha1", record("a7k2m9qd3x")),
        ("loj-registry/v1alpha2", record_v2("a7k2m9qd3x", json!([]))),
    ] {
        for field in [
            "id",
            "status",
            "identity",
            "collection",
            "sources",
            "numbers",
            "externalIds",
        ] {
            let mut r = base.clone();
            r.as_object_mut().unwrap().remove(field);
            let (result, rules) = missing(&r);
            assert_eq!(result, Some(ResultValue::Fail), "{version} {field}");
            // A missing `status` is also required by the conditions on it.
            assert!(!rules.is_empty(), "{version} {field}");
            assert!(
                rules
                    .iter()
                    .all(|(rule, sv)| rule == "REG-02" && sv == version),
                "{version} {field}: {rules:?}"
            );
        }
        // A field missing inside an item keeps the rule of that item.
        let mut r = base.clone();
        r["numbers"] = json!([{"id":"n1","state":"exists","raw":"第一号",
            "evidence":[{"source":"s","locator":"1"}],"verification":{"state":"confirmed"}}]);
        let (_, rules) = missing(&r);
        assert!(!rules.is_empty(), "{version}");
        assert!(
            rules.iter().all(|(rule, _)| rule == "REG-03"),
            "{version}: {rules:?}"
        );
    }
}

/// A Record without `schemaVersion` is unprocessable, not REG-02.
#[test]
fn a_record_without_a_version_is_unprocessable() {
    let mut r = record("a7k2m9qd3x");
    r.as_object_mut().unwrap().remove("schemaVersion");
    assert_eq!(missing(&r), (Some(ResultValue::Incomplete), vec![]));
}

/// A copy of a fixture of the vendored specification.
fn fixture(path: &str) -> Scratch {
    let spec = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/loj-spec");
    let dir = Scratch::new();
    copy_tree(&spec.join(path), &dir.0);
    dir
}

/// Replace `from` with `to` in every file named `name` under `dir`.
fn redeclare(dir: &std::path::Path, name: &str, from: &str, to: &str) -> usize {
    let mut changed = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            changed += redeclare(&path, name, from, to);
        } else if path.file_name().is_some_and(|n| n == name) {
            let text = std::fs::read_to_string(&path).unwrap();
            if text.contains(from) {
                let text = text.replace(from, to);
                assert!(!text.contains(from));
                std::fs::write(&path, text).unwrap();
                changed += 1;
            }
        }
    }
    changed
}

const REPOSITORY_CHECKS: [Check; 5] = [
    Check::L0,
    Check::L1,
    Check::HISTORY_STRUCTURE,
    Check::EVIDENCE,
    Check::REBUILD,
];

fn repository(dir: &Scratch) -> law_semantic::common::Report {
    run_with_space(
        &Input::Repository(dir.0.clone()),
        &REPOSITORY_CHECKS,
        Some("loj"),
    )
}

/// The checks that read the repository as a whole are incomplete, with one
/// CORE-05 diagnostic each, and no other finding; L0 and L1 still pass.
fn assert_unprocessable_combination(report: &law_semantic::common::Report) {
    assert_eq!(report.result(Check::L0), Some(ResultValue::Pass));
    assert_eq!(report.result(Check::L1), Some(ResultValue::Pass));
    for c in [Check::HISTORY_STRUCTURE, Check::EVIDENCE, Check::REBUILD] {
        assert_eq!(report.result(c), Some(ResultValue::Incomplete), "{c:?}");
    }
    let core: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.rule == "CORE-05")
        .collect();
    assert_eq!(core.len(), 3, "{:?}", report.diagnostics);
    assert!(core
        .iter()
        .all(|d| d.class == Class::Undetermined && d.schema_version == "common/v1alpha1"));
    assert!(
        report.diagnostics.iter().all(|d| d.rule == "CORE-05"),
        "{:?}",
        report.diagnostics
    );
}

#[test]
fn a_rebuild_report_with_loj_v1alpha3_is_not_a_combination() {
    // hist-001 is combination 1: loj/v1alpha2 packages and a rebuild report.
    let dir = fixture("conformance/loj-history/v1alpha1/valid/hist-001/repo");
    let combination_1 = repository(&dir);
    for c in REPOSITORY_CHECKS {
        assert_eq!(combination_1.result(c), Some(ResultValue::Pass), "{c:?}");
    }
    // Rows 3 and 5 go with loj-rebuild/v1alpha2 only (spec/README.md).
    assert!(redeclare(&dir.0, "law.yaml", "loj/v1alpha2", "loj/v1alpha3") > 0);
    assert_unprocessable_combination(&repository(&dir));
    // With glyph notes of v1alpha2 too (row 5), it stays unprocessable.
    assert!(
        redeclare(
            &dir.0,
            "glyphs.yaml",
            "loj-glyphs/v1alpha1",
            "loj-glyphs/v1alpha2"
        ) > 0
    );
    assert_unprocessable_combination(&repository(&dir));
    // Without the report, it is combination 5 and is checked.
    std::fs::remove_file(dir.0.join("rebuild.yaml")).unwrap();
    let combination_5 = repository(&dir);
    for c in [
        Check::L0,
        Check::L1,
        Check::HISTORY_STRUCTURE,
        Check::EVIDENCE,
    ] {
        assert_eq!(combination_5.result(c), Some(ResultValue::Pass), "{c:?}");
    }
    assert_eq!(
        combination_5.result(Check::REBUILD),
        Some(ResultValue::NotApplicable)
    );
}

#[test]
fn a_repository_holds_one_version_of_each_kind() {
    let dir = fixture("conformance/loj-history/v1alpha1/valid/hist-001/repo");
    // One package of loj/v1alpha3 next to one of loj/v1alpha2.
    assert_eq!(
        redeclare(
            &dir.0.join("versions/98mj5vgx"),
            "law.yaml",
            "loj/v1alpha2",
            "loj/v1alpha3"
        ),
        1
    );
    std::fs::remove_file(dir.0.join("rebuild.yaml")).unwrap();
    let report = repository(&dir);
    for c in [Check::HISTORY_STRUCTURE, Check::EVIDENCE] {
        assert_eq!(report.result(c), Some(ResultValue::Incomplete), "{c:?}");
    }
    assert!(report.diagnostics.iter().any(|d| d.rule == "CORE-05"));

    // Glyph notes of two versions.
    let dir = fixture("conformance/loj-history/v1alpha1/valid/hist-001/repo");
    assert_eq!(
        redeclare(
            &dir.0.join("versions/98mj5vgx"),
            "glyphs.yaml",
            "loj-glyphs/v1alpha1",
            "loj-glyphs/v1alpha2"
        ),
        1
    );
    assert_unprocessable_combination(&repository(&dir));
}

#[test]
fn a_violation_in_an_unprocessable_combination_is_not_reported() {
    let dir = fixture("conformance/loj-history/v1alpha1/valid/hist-001/repo");
    // Break the history structure: the Record ID no longer matches law.id.
    let history = std::fs::read_to_string(dir.0.join("history.yaml")).unwrap();
    let id = "record: {id: 19480720-law-178,";
    assert!(history.contains(id));
    std::fs::write(
        dir.0.join("history.yaml"),
        history.replacen(id, "record: {id: 29990101-act-999,", 1),
    )
    .unwrap();
    assert_eq!(
        repository(&dir).result(Check::HISTORY_STRUCTURE),
        Some(ResultValue::Fail)
    );
    redeclare(&dir.0, "law.yaml", "loj/v1alpha2", "loj/v1alpha3");
    let report = repository(&dir);
    // CORE-05: unprocessable, never failed (VAL-04).
    assert_eq!(
        report.result(Check::HISTORY_STRUCTURE),
        Some(ResultValue::Incomplete)
    );
    assert!(!report.diagnostics.iter().any(|d| d.rule == "HIST-02"));
}

#[test]
fn a_registry_holds_records_of_one_version() {
    let dir = fixture("conformance/loj-registry/v1alpha1/valid/reg-001/registry");
    let check = || {
        run_with_space(
            &Input::Registry(dir.0.clone()),
            &[Check::REGISTRY],
            Some("loj"),
        )
    };
    assert_eq!(check().result(Check::REGISTRY), Some(ResultValue::Pass));
    // One Record of v1alpha2 among v1alpha1 Records.
    let records = dir.0.join("records");
    let first = std::fs::read_dir(&records)
        .unwrap()
        .map(|e| e.unwrap().path())
        .min()
        .unwrap();
    let text = std::fs::read_to_string(&first).unwrap();
    std::fs::write(
        &first,
        text.replace("loj-registry/v1alpha1", "loj-registry/v1alpha2") + "names: []\n",
    )
    .unwrap();
    let mixed = check();
    assert_eq!(mixed.result(Check::REGISTRY), Some(ResultValue::Incomplete));
    assert_eq!(
        mixed
            .diagnostics
            .iter()
            .map(|d| d.rule.as_str())
            .collect::<Vec<_>>(),
        ["CORE-05"]
    );
    // All Records of v1alpha2: checked again.
    for entry in std::fs::read_dir(&records).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        if text.contains("loj-registry/v1alpha1") {
            std::fs::write(
                &path,
                text.replace("loj-registry/v1alpha1", "loj-registry/v1alpha2") + "names: []\n",
            )
            .unwrap();
        }
    }
    assert_eq!(check().result(Check::REGISTRY), Some(ResultValue::Pass));
}

#[test]
fn cross_record_checks_read_the_registry_and_repositories_together() {
    let registry = fixture("conformance/loj-registry/v1alpha1/valid/reg-001/registry");
    let repo = fixture("conformance/common/v1alpha1/valid/common-014/hist-001");
    let check = || {
        run_with_space(
            &Input::Records {
                registry: registry.0.clone(),
                repositories: vec![repo.0.clone()],
            },
            &[Check::DISPLAY_CONSISTENCY],
            Some("loj"),
        )
    };
    let combination_1 = check();
    assert_ne!(
        combination_1.result(Check::DISPLAY_CONSISTENCY),
        Some(ResultValue::Incomplete)
    );
    // loj-registry/v1alpha2 with loj/v1alpha2 and a rebuild report: row 1.
    for entry in std::fs::read_dir(registry.0.join("records")).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(
            &path,
            text.replace("loj-registry/v1alpha1", "loj-registry/v1alpha2") + "names: []\n",
        )
        .unwrap();
    }
    assert_eq!(
        check().result(Check::DISPLAY_CONSISTENCY),
        combination_1.result(Check::DISPLAY_CONSISTENCY)
    );
    // With loj/v1alpha3 packages, the rebuild report fits no row.
    assert!(redeclare(&repo.0, "law.yaml", "loj/v1alpha2", "loj/v1alpha3") > 0);
    let misfit = check();
    assert_eq!(
        misfit.result(Check::DISPLAY_CONSISTENCY),
        Some(ResultValue::Incomplete)
    );
    assert!(misfit.diagnostics.iter().any(|d| d.rule == "CORE-05"));
    // Without it, row 5 (glyph notes of the fixture are absent or v1alpha2).
    if repo.0.join("rebuild.yaml").exists() {
        std::fs::remove_file(repo.0.join("rebuild.yaml")).unwrap();
    }
    redeclare(
        &repo.0,
        "glyphs.yaml",
        "loj-glyphs/v1alpha1",
        "loj-glyphs/v1alpha2",
    );
    assert_eq!(
        check().result(Check::DISPLAY_CONSISTENCY),
        combination_1.result(Check::DISPLAY_CONSISTENCY)
    );
}

#[test]
fn glyph_rules_without_a_notes_file_cite_v1alpha1() {
    let dir = fixture("conformance/loj-history/v1alpha1/valid/hist-001/repo");
    std::fs::remove_file(dir.0.join("rebuild.yaml")).unwrap();
    for entry in std::fs::read_dir(dir.0.join("versions")).unwrap() {
        let path = entry.unwrap().path().join("glyphs.yaml");
        if path.exists() {
            std::fs::remove_file(path).unwrap();
        }
    }
    let history = std::fs::read_to_string(dir.0.join("history.yaml")).unwrap();
    std::fs::write(dir.0.join("history.yaml"), strip_glyph_notes(&history)).unwrap();
    let main = dir.0.join("versions/98mj5vgx/main.md");
    let text = std::fs::read_to_string(&main).unwrap();
    // A compatibility ideograph (U+FA19) without a note: GLYPH-11.
    std::fs::write(&main, text.replacen("自由", "\u{fa19}由", 1)).unwrap();
    let report = repository(&dir);
    let glyph: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.rule == "GLYPH-11")
        .collect();
    assert!(!glyph.is_empty(), "{:?}", report.diagnostics);
    assert!(glyph
        .iter()
        .all(|d| d.schema_version == "loj-glyphs/v1alpha1"));
}

/// The history manifest without its `glyphNotes` references.
fn strip_glyph_notes(history: &str) -> String {
    history
        .lines()
        .filter(|line| !line.trim_start().starts_with("glyphNotes:"))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[test]
fn clause_offsets_use_projected_characters_and_diagnostics_use_original_bytes() {
    let dir = Scratch::new();
    let mark = "[日本](LOJXREF:Law)";
    let body = l2_body(&format!("雲😀{mark}"));
    let pkg = package_version(&dir, "loj/v1alpha4", &body);
    let location = pkg
        .report
        .diagnostics
        .iter()
        .find(|d| d.rule == "REF-09")
        .unwrap()
        .location
        .as_ref()
        .unwrap();
    let start = body.find(mark).unwrap();
    assert_eq!(location["start"], start);
    assert_eq!(location["end"], start + mark.len());
    package_version(
        &dir,
        "loj/v1alpha4",
        &l2_body("😀[日本](lojxref:Law)[条](lojref:main)"),
    );
    let pkg = law_semantic::v1alpha2::check(&dir.0, &[Check::L1, Check::L2]);
    assert_eq!(pkg.report.node_references[0]["from"]["offset"], 3);
    assert!(pkg.report.clause_references.is_empty());
}

#[test]
fn source_match_fetches_only_missing_artifacts_and_never_fails_on_bad_bytes() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../vendor/loj-spec/conformance/loj-collation/v1alpha1/valid");
    let input = Input::Repository(base.join("coll-006/repo"));
    let checks = [Check::SOURCE_MATCH];
    let offline = run_with_space(&input, &checks, None);
    assert_eq!(offline.exit_code(), 3);
    assert_eq!(offline.to_json()["sourceMatch"]["networkUsed"], false);
    for expected in ["unavailable", "digestMismatch", "match"] {
        let mut calls = 0;
        let mut fetch = |hex: &str, limit: u64| {
            calls += 1;
            assert_eq!(limit, 16 * 1024 * 1024);
            assert_eq!(
                hex,
                "b17a459e5a7d076b7ebe3a2c383737e4bf5c9b53fe7de6b756a8c1025b0d3929"
            );
            match expected {
                "match" => Some(
                    std::fs::read(base.join(format!("coll-018/repo/artifacts/{hex}.bin"))).unwrap(),
                ),
                "digestMismatch" => Some(vec![0]),
                _ => None,
            }
        };
        let r = law_semantic::checks::run_with_fetch(&input, &checks, None, Some(&mut fetch));
        assert_eq!(calls, 1);
        let m = &r.to_json()["sourceMatch"];
        assert_eq!(m["networkUsed"], true);
        assert_eq!(
            r.exit_code(),
            if expected == "match" { 0 } else { 3 },
            "{m}"
        );
        assert!(!r.diagnostics.iter().any(|d| d.class == Class::Error));
        if expected != "match" {
            assert_eq!(m["nodes"][2]["reason"], expected);
        }
    }
}

#[test]
fn collation_structure_and_unknown_versions_are_distinct() {
    let dir = Scratch::new();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../vendor/loj-spec/conformance/loj-collation/v1alpha1/valid/coll-018/repo");
    let file = "versions/6w3k9q2p/collation.yaml";
    for name in [
        "history.yaml",
        "versions/6w3k9q2p/law.yaml",
        "versions/6w3k9q2p/main.md",
    ] {
        dir.write(name, std::fs::read(root.join(name)).unwrap());
    }
    let original: Value = serde_json::from_slice(&std::fs::read(root.join(file)).unwrap()).unwrap();
    let check = |doc: Value| {
        dir.write(file, doc.to_string());
        run_with_space(
            &Input::Repository(dir.0.clone()),
            &[Check::SOURCE_MATCH],
            None,
        )
    };
    for bad in ["missing", "duplicate", "shape", "source"] {
        let mut doc = original.clone();
        match bad {
            "missing" => doc["entries"][0]["nodes"][0] = json!("nonexistent"),
            "duplicate" => doc["entries"][1]["nodes"] = doc["entries"][0]["nodes"].clone(),
            "shape" => doc["entries"][0]["nodes"] = json!([]),
            _ => doc["entries"][0]["evidence"][0]["source"] = json!("second"),
        }
        assert_eq!(check(doc).exit_code(), 1, "{bad}");
    }
    assert_eq!(
        check(json!({"schemaVersion":"loj-collation/v999"})).exit_code(),
        3
    );
}

#[test]
fn unsupported_glyph_alone_is_uncertain_but_a_separate_difference_fails() {
    let dir = Scratch::new();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../vendor/loj-spec/conformance/loj-collation/v1alpha1/valid/coll-014/repo");
    let file = "versions/6w3k9q2p/collation.yaml";
    for name in [
        "history.yaml",
        "versions/6w3k9q2p/law.yaml",
        "versions/6w3k9q2p/main.md",
        "artifacts/96e689146a7c03975181cf1adf4097d1d2e6e68d154ffd498c0193a32097218d.bin",
    ] {
        dir.write(name, std::fs::read(root.join(name)).unwrap());
    }
    let mut doc: Value = serde_json::from_slice(&std::fs::read(root.join(file)).unwrap()).unwrap();
    for (text, code) in [("字\n", 3), ("字甲\n", 1)] {
        doc["entries"][2]["transcription"]["text"] = json!(text);
        dir.write(file, doc.to_string());
        let r = run_with_space(
            &Input::Repository(dir.0.clone()),
            &[Check::SOURCE_MATCH],
            None,
        );
        assert_eq!(r.exit_code(), code, "{:?}", r.diagnostics);
        if code == 3 {
            assert_eq!(
                r.to_json()["sourceMatch"]["nodes"][2]["reason"],
                "unsupportedGlyph"
            );
        } else {
            assert_eq!(
                r.diagnostics[0].to_json()["difference"]["transcription"],
                "甲"
            );
        }
    }
}

/// HEAD-05 (loj/v1alpha4): a `heading` marker applies to the heading on its
/// very next line, at a place where a structural heading may stand.
#[test]
fn heading_markers_attach_to_the_next_line_only() {
    let dir = Scratch::new();
    let article = |n: &str| {
        format!("<!-- loj:paragraph number=1 -->\n{n}を罰する。\n<!-- loj:end-paragraph -->\n")
    };
    let check = |text: &str| package_version(&dir, "loj/v1alpha4", text);
    // Attached, also in CRLF, the AST takes the marker's number.
    for eol in ["\n", "\r\n"] {
        let text = format!(
            "# 第一条\n{}<!-- loj:heading kind=article number=2 -->\n# 弟二条\n{}",
            article("甲"),
            article("乙")
        )
        .replace('\n', eol);
        let result = check(&text);
        assert!(rules(&result).is_empty(), "{:?}", result.report.diagnostics);
        let ast = result.ast.unwrap().to_string();
        assert!(ast.contains("\"synthetic/main/article/2\""), "{ast}");
        assert!(ast.contains("弟二条"), "{ast}");
    }
    // Followed by the end of the file, by text, or by another marker.
    for text in [
        format!("# 第一条\n{}<!-- loj:heading kind=article number=2 -->\n", article("甲")),
        format!(
            "# 第一条\n{}<!-- loj:heading kind=article number=2 -->\n<!-- loj:heading kind=article number=2 -->\n# 弟二条\n{}",
            article("甲"),
            article("乙")
        ),
    ] {
        let found = rules(&check(&text));
        assert!(found.contains(&"HEAD-05".to_owned()), "{text}: {found:?}");
    }
    // A supplement heading cannot take a marker.
    dir.write("law.yaml", serde_json::json!({"schemaVersion":"loj/v1alpha4","law":{"id":"synthetic","title":"Synthetic law","type":"act","number":null,"promulgatedAt":null,"language":"ja"},"documents":[{"path":"main.md","parent":"main"},{"path":"s.md","parent":"supplement/s1"}],"supplements":[{"key":"s1","title":"附則"}]}).to_string());
    dir.write("main.md", format!("# 第一条\n{}", article("甲")));
    dir.write(
        "s.md",
        format!(
            "<!-- loj:heading kind=article number=1 -->\n# 附則\n{}",
            article("乙")
        ),
    );
    let result = law_semantic::v1alpha2::check(&dir.0, &[Check::L0, Check::L1]);
    assert!(
        rules(&result).contains(&"HEAD-05".to_owned()),
        "{:?}",
        result.report.diagnostics
    );
    // Directly in an amendment content, a marker is allowed.
    let text = format!(
        "# 第一条\n<!-- loj:paragraph number=1 -->\n甲法の一部を次のように改正する。\n\
<!-- loj:amendment number=1 -->\n第四条を次のように改める。\n<!-- loj:amendment-content -->\n\
<!-- loj:heading kind=article number=4 -->\n# 弟四条\n{}<!-- loj:end-amendment-content -->\n\
<!-- loj:end-amendment -->\n<!-- loj:end-paragraph -->\n",
        article("丙")
    );
    let result = check(&text);
    assert!(rules(&result).is_empty(), "{:?}", result.report.diagnostics);
}

/// VAL-04 (common/v1alpha3): one CORE-05 reason without a location for a
/// registry of mixed versions, whichever they are, and no violation of its
/// files. The version of a file that violates CORE-03 counts; a file whose
/// version cannot be read does not, and has a REG-01 reason of its own.
#[test]
fn a_mixed_registry_reports_its_reason_alone() {
    let check = |files: &[(&str, &str)]| {
        let dir = Scratch::new();
        for (name, text) in files {
            dir.write(&format!("records/{name}"), text);
        }
        let report = run_with_space(
            &Input::Registry(dir.0.clone()),
            &[Check::REGISTRY],
            Some("loj"),
        );
        let found: Vec<_> = report
            .diagnostics
            .iter()
            .map(|d| {
                assert_eq!(d.class, Class::Error);
                (
                    d.rule.clone(),
                    d.schema_version.clone(),
                    d.location.is_some(),
                )
            })
            .collect();
        (report.result(Check::REGISTRY), found)
    };
    let reason = || ("CORE-05".into(), "common/v1alpha4".into(), false);
    let unread = || ("REG-01".into(), "loj-registry/v1alpha3".into(), true);
    let v = |n: u8| format!("schemaVersion: loj-registry/v1alpha{n}\n");
    let (v1, v2, v3) = (v(1), v(2), v(3));
    // The files themselves violate REG-02, and more in some of them.
    let duplicate = format!("{v2}id: x\nid: x\n");
    let syntax = format!("{v2}id: [\n");
    let bom = format!("\u{feff}{v2}id: x\n");
    let twice = format!("{v2}{v2}");
    for (a, b) in [
        (&v1, &v2),
        (&v1, &v3),
        (&v2, &v3),
        (&v3, &duplicate),
        (&v3, &syntax),
        (&v3, &bom),
        (&v3, &twice),
    ] {
        assert_eq!(
            check(&[("a.yaml", a), ("b.yaml", b), ("stray.txt", "x")]),
            (Some(ResultValue::Incomplete), vec![reason()]),
            "{a:?} {b:?}"
        );
    }
    let comment = format!("{} # note\nid: [\n", v2.trim_end());
    let differ = format!("{v2}{v3}");
    let json = "{\"schemaVersion\": \"loj-registry/v1alpha2\", \"id\": 1, \"id\": 1}";
    for text in [comment.as_str(), &differ, json, "", "schemaVersion: x\n"] {
        // Alone it does not mix the registry: the other file is checked.
        let (result, found) = check(&[("a.yaml", &v3), ("b.yaml", text)]);
        assert_eq!(result, Some(ResultValue::Fail), "{text:?}");
        assert!(found.contains(&unread()), "{text:?}: {found:?}");
        assert!(found.iter().all(|d| d.0 != "CORE-05"), "{found:?}");
        assert_eq!(
            check(&[("b.yaml", text)]),
            (Some(ResultValue::Incomplete), vec![unread()]),
            "{text:?}"
        );
        assert_eq!(
            check(&[("a.yaml", &v3), ("b.yaml", text), ("c.yaml", &v1)]),
            (Some(ResultValue::Incomplete), vec![unread(), reason()]),
            "{text:?}"
        );
    }
    // Not mixed: the violation, under the version the line gives.
    assert_eq!(
        check(&[("b.yaml", &duplicate)]),
        (
            Some(ResultValue::Fail),
            vec![("REG-01".into(), "loj-registry/v1alpha2".into(), true)]
        )
    );
}

/// VAL-04 (common/v1alpha3): every kind of YAML file that violates CORE-03
/// is judged under the version of its `schemaVersion` line, and is
/// unprocessable under the newest version of its kind without one.
#[test]
fn a_yaml_violation_is_judged_under_the_version_of_its_line() {
    let base = "conformance/loj-history/v1alpha1/valid/hist-001/repo";
    for (file, kind, own, newest, rule, check) in [
        (
            "history.yaml",
            "loj-history",
            "v1alpha1",
            "v1alpha3",
            "HIST-01",
            Check::HISTORY_STRUCTURE,
        ),
        (
            "rebuild.yaml",
            "loj-rebuild",
            "v1alpha1",
            "v1alpha2",
            "REBR-01",
            Check::REBUILD,
        ),
        (
            "glyphs.yaml",
            "loj-glyphs",
            "v1alpha1",
            "v1alpha3",
            "GLYPH-01",
            Check::EVIDENCE,
        ),
    ] {
        for (line, readable) in [
            (format!("schemaVersion: {kind}/{own}\n"), true),
            (format!("schemaVersion: {kind}/{own} # note\n"), false),
        ] {
            for violation in ["a: [\n", "a: 1\na: 1\n", "a: 1\r"] {
                let dir = fixture(base);
                let path = if file == "glyphs.yaml" {
                    let version = std::fs::read_dir(dir.0.join("versions"))
                        .unwrap()
                        .map(|e| e.unwrap().path())
                        .filter(|p| p.join("law.yaml").is_file())
                        .min()
                        .unwrap();
                    version.join(file)
                } else {
                    dir.0.join(file)
                };
                std::fs::write(path, format!("{line}{violation}")).unwrap();
                let report = repository(&dir);
                let at = format!("{file} {line:?} {violation:?}: {:?}", report.diagnostics);
                let expected = if readable {
                    (ResultValue::Fail, format!("{kind}/{own}"))
                } else {
                    (ResultValue::Incomplete, format!("{kind}/{newest}"))
                };
                assert_eq!(report.result(check), Some(expected.0), "{at}");
                let found: Vec<_> = report
                    .diagnostics
                    .iter()
                    .filter(|d| d.rule == rule)
                    .map(|d| (d.schema_version.clone(), d.class))
                    .collect();
                assert_eq!(found, [(expected.1, Class::Error)], "{at}");
            }
        }
    }
}

/// VAL-04: the version read from the line of a file that violates CORE-03
/// also takes part in the combination of its Record (CORE-05).
#[test]
fn the_version_of_an_invalid_file_decides_the_combination() {
    let dir = fixture("conformance/loj-history/v1alpha1/valid/hist-001/repo");
    let write = |line: &str| {
        std::fs::write(dir.0.join("rebuild.yaml"), format!("{line}\na: 1\na: 1\n")).unwrap();
        repository(&dir)
    };
    let fits = write("schemaVersion: loj-rebuild/v1alpha1");
    assert_eq!(fits.result(Check::REBUILD), Some(ResultValue::Fail));
    assert_eq!(
        fits.result(Check::HISTORY_STRUCTURE),
        Some(ResultValue::Pass)
    );
    // loj/v1alpha2 packages and loj-rebuild/v1alpha2 are no combination.
    let misfit = write("schemaVersion: loj-rebuild/v1alpha2");
    for check in [Check::REBUILD, Check::HISTORY_STRUCTURE] {
        assert_eq!(misfit.result(check), Some(ResultValue::Incomplete));
    }
    // Without a readable version the file takes no part.
    let unread = write("schemaVersion: loj-rebuild/v1alpha2 # note");
    assert_eq!(unread.result(Check::REBUILD), Some(ResultValue::Incomplete));
    assert_eq!(
        unread.result(Check::HISTORY_STRUCTURE),
        Some(ResultValue::Pass)
    );
}

const L4_CASES: &str = "conformance/common/v1alpha3";

/// L4 of the repositories `repos` of the case directory `dir` with its
/// `registry`, processing every row of the CORE-05 table as the CLI does.
fn cross_records(dir: &Scratch, repos: &[&str], check: Check) -> law_semantic::common::Report {
    run_with_space(
        &Input::Records {
            registry: dir.0.join("registry"),
            repositories: repos.iter().map(|r| dir.0.join(r)).collect(),
        },
        &[check],
        Some("loj"),
    )
}

/// Move every Record of the registry of `dir` to the version `to`.
fn move_registry(dir: &Scratch, from: &str, to: &str) {
    for entry in std::fs::read_dir(dir.0.join("registry/records")).unwrap() {
        let path = entry.unwrap().path();
        let mut record: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(record["schemaVersion"], from);
        record["schemaVersion"] = json!(to);
        // `names` is required from loj-registry/v1alpha2 on, and unknown before.
        if to == "loj-registry/v1alpha1" {
            record.as_object_mut().unwrap().remove("names");
        } else {
            record["names"] = json!([]);
        }
        std::fs::write(&path, record.to_string()).unwrap();
    }
}

fn cited(report: &law_semantic::common::Report) -> Vec<(&str, &str, Class)> {
    report
        .diagnostics
        .iter()
        .map(|d| (d.rule.as_str(), d.schema_version.as_str(), d.class))
        .collect()
}

/// spec/README.md, "登録台帳の版": every common version is read with every
/// registry version. An alias resolves only under common/v1alpha1 and
/// v1alpha2 with a registry whose RID-03 uses it.
#[test]
fn the_registry_version_is_independent_of_the_packages() {
    const REGISTRIES: [&str; 3] = [
        "loj-registry/v1alpha1",
        "loj-registry/v1alpha2",
        "loj-registry/v1alpha3",
    ];
    for loj in ["loj/v1alpha2", "loj/v1alpha3", "loj/v1alpha4"] {
        for registry in REGISTRIES {
            // common-082 names the origin of its relation by `id`, 083 by an alias.
            for (case, alias) in [("common-082", false), ("common-083", true)] {
                let dir = fixture(&format!("{L4_CASES}/valid/{case}"));
                if registry != REGISTRIES[0] {
                    move_registry(&dir, REGISTRIES[0], registry);
                }
                if loj != "loj/v1alpha4" {
                    assert!(redeclare(&dir.0, "law.yaml", "loj/v1alpha4", loj) > 0);
                }
                let report = cross_records(&dir, &["source"], Check::RELATION_RESOLUTION);
                let resolves =
                    !alias || (loj != "loj/v1alpha4" && registry != "loj-registry/v1alpha3");
                let at = format!("{case}, {loj}, {registry}: {:?}", report.diagnostics);
                assert_eq!(
                    report.result(Check::RELATION_RESOLUTION),
                    Some(if resolves {
                        ResultValue::Pass
                    } else {
                        ResultValue::Incomplete
                    }),
                    "{at}"
                );
                assert!(
                    report.diagnostics.iter().all(|d| d.rule == "XREF-01"),
                    "{at}"
                );
                assert_eq!(report.diagnostics.is_empty(), resolves, "{at}");
            }
        }
    }
}

/// CORE-05 / VAL-04: a registry of mixed versions is read with no
/// combination, so each Record given with its repository has one reason and
/// nothing is judged, whatever the versions of its files.
#[test]
fn a_mixed_registry_leaves_every_record_unprocessable() {
    let dir = fixture(&format!("{L4_CASES}/invalid/common-067"));
    let records = dir.0.join("registry/records");
    let first = records.join("7qx2m4d9ab.yaml");
    let text = std::fs::read_to_string(&first).unwrap();
    std::fs::write(
        &first,
        text.replace("loj-registry/v1alpha3", "loj-registry/v1alpha2"),
    )
    .unwrap();
    for check in [
        Check::RELATION_RESOLUTION,
        Check::RELATION_CONSISTENCY,
        Check::TIME_CONSISTENCY,
        Check::DISPLAY_CONSISTENCY,
        Check::CLAUSE_REFERENCE,
    ] {
        for repos in [&["source"][..], &["target"], &["source", "target"]] {
            let report = cross_records(&dir, repos, check);
            assert_eq!(
                report.result(check),
                Some(ResultValue::Incomplete),
                "{check:?} {repos:?}"
            );
            assert_eq!(
                cited(&report),
                vec![("CORE-05", "common/v1alpha3", Class::Error); repos.len()],
                "{check:?} {repos:?}"
            );
            assert!(report.references.is_empty() && report.clause_references.is_empty());
        }
    }
    // A fixed reference through it is not fetched.
    let report = run_with_space(
        &Input::Reference {
            bundle: dir.0.join("absent.bundle"),
            registry: dir.0.join("registry"),
            reference: "loj:loj/8ab2m4d9cd".into(),
        },
        &[Check::REFERENCE],
        Some("loj"),
    );
    assert_eq!(
        report.result(Check::REFERENCE),
        Some(ResultValue::Incomplete)
    );
    assert_eq!(report.resolution.unwrap()["result"], "notFetched");
}

/// CORE-05 (common/v1alpha3): a Record of loj/v1alpha3 packages fits row 3
/// with a loj-registry/v1alpha3 registry. It is not judged together with a
/// Record of row 11, but it does not stop the judgments of that Record, and a
/// clause reference to its package is unprocessable for the package version.
#[test]
fn a_record_of_an_earlier_combination_does_not_stop_the_others() {
    let dir = fixture(&format!("{L4_CASES}/invalid/common-067"));
    let both = ["source", "target"];
    let report = cross_records(&dir, &both, Check::CLAUSE_REFERENCE);
    assert_eq!(
        report.result(Check::CLAUSE_REFERENCE),
        Some(ResultValue::Incomplete)
    );
    assert_eq!(report.clause_references.len(), 1);
    assert_eq!(report.clause_references[0]["result"], "unprocessable");
    // The history of the target is read: its candidate revision is named.
    assert_eq!(
        report.clause_references[0]["revisions"],
        json!(["98mj5vgx"])
    );
    let mut diagnostics = cited(&report);
    diagnostics.sort_by_key(|(_, version, _)| *version);
    assert_eq!(
        diagnostics,
        [
            ("CORE-05", "common/v1alpha1", Class::Undetermined),
            ("CORE-05", "common/v1alpha3", Class::Error),
        ]
    );

    // A violation of the row 11 Record is still reported.
    let withdrawn = dir.0.join("registry/records/7qx2m4d9ab.yaml");
    let mut record: Value =
        serde_json::from_str(&std::fs::read_to_string(&withdrawn).unwrap()).unwrap();
    record["status"] = json!("withdrawn");
    std::fs::write(&withdrawn, record.to_string()).unwrap();
    let report = cross_records(&dir, &both, Check::CLAUSE_REFERENCE);
    assert_eq!(
        report.result(Check::CLAUSE_REFERENCE),
        Some(ResultValue::Fail)
    );
    assert_eq!(report.clause_references[0]["result"], "nonexistent");

    // Alone, the earlier Record is judged by its own combination.
    let dir = fixture(&format!("{L4_CASES}/invalid/common-067"));
    let alone = cross_records(&dir, &["target"], Check::RELATION_RESOLUTION);
    assert_eq!(
        alone.result(Check::RELATION_RESOLUTION),
        Some(ResultValue::Pass),
        "{:?}",
        alone.diagnostics
    );
    // Without a Record of common/v1alpha3, nothing is judged by Record.
    assert!(
        redeclare(
            &dir.0.join("source"),
            "law.yaml",
            "loj/v1alpha4",
            "loj/v1alpha2"
        ) > 0
    );
    let report = cross_records(&dir, &both, Check::RELATION_RESOLUTION);
    assert_eq!(
        report.result(Check::RELATION_RESOLUTION),
        Some(ResultValue::Incomplete)
    );
    assert!(report.records.is_empty());
    assert!(cited(&report)
        .iter()
        .all(|d| *d == ("CORE-05", "common/v1alpha1", Class::Undetermined)));
}

/// VAL-04 (common/v1alpha3): a glyph-notes file that `glyphNotes` names and
/// that does not exist is unreadable input. The reason is GLYPH-01 of the
/// newest version, and L3 (evidence) is incomplete, never passed or failed.
#[test]
fn missing_glyph_notes_are_unreadable_input() {
    let dir = fixture("conformance/loj-history/v1alpha1/valid/hist-001/repo");
    let missing = "versions/98mj5vgx/glyphs.yaml";
    std::fs::remove_file(dir.0.join(missing)).unwrap();
    let reasons = |report: &law_semantic::common::Report| -> Vec<_> {
        report
            .diagnostics
            .iter()
            .filter(|d| d.rule.starts_with("GLYPH-"))
            .map(|d| {
                (
                    d.rule.clone(),
                    d.schema_version.clone(),
                    d.class,
                    d.location.as_ref().unwrap()["file"].clone(),
                )
            })
            .collect()
    };
    let expected = [(
        "GLYPH-01".to_owned(),
        "loj-glyphs/v1alpha3".to_owned(),
        Class::Error,
        json!(missing),
    )];
    let report = repository(&dir);
    assert_eq!(
        report.result(Check::EVIDENCE),
        Some(ResultValue::Incomplete)
    );
    assert_eq!(reasons(&report), expected);

    // Without the notes, a glyph that needs one cannot be called unnoted.
    let main = dir.0.join("versions/98mj5vgx/main.md");
    let text = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, text.replacen("自由", "\u{fa19}由", 1)).unwrap();
    let report = repository(&dir);
    assert_eq!(
        report.result(Check::EVIDENCE),
        Some(ResultValue::Incomplete)
    );
    assert_eq!(reasons(&report), expected);
}

/// HIST-08: a missing `glyphs.yaml` that `glyphNotes` names is a violation in
/// loj-history/v1alpha2 only. The text of v1alpha1 does not judge it, so the
/// structure is neither failed nor passed. L3 (evidence) is incomplete under
/// both (VAL-04), whether or not the package can be read.
#[test]
fn missing_glyph_notes_are_a_history_violation_in_v1alpha2_only() {
    for (case, version, class, result) in [
        (
            "common-086",
            "loj-history/v1alpha2",
            Class::Error,
            ResultValue::Fail,
        ),
        (
            "common-087",
            "loj-history/v1alpha1",
            Class::Undetermined,
            ResultValue::Incomplete,
        ),
    ] {
        let dir = fixture(&format!("conformance/common/v1alpha3/invalid/{case}/repo"));
        let findings = |rule: &str| -> Vec<_> {
            let report = repository(&dir);
            assert_eq!(
                report.result(Check::EVIDENCE),
                Some(ResultValue::Incomplete),
                "{case}"
            );
            report
                .diagnostics
                .iter()
                .filter(|d| d.rule == rule)
                .map(|d| (d.schema_version.clone(), d.class))
                .collect()
        };
        let reason = [("loj-glyphs/v1alpha3".to_owned(), Class::Error)];
        assert_eq!(findings("HIST-08"), [(version.to_owned(), class)]);
        assert_eq!(findings("GLYPH-01"), reason);
        assert_eq!(
            repository(&dir).result(Check::HISTORY_STRUCTURE),
            Some(result),
            "{case}"
        );
        // A path that is not the revision's own is a violation in both.
        let history = std::fs::read_to_string(dir.0.join("history.yaml")).unwrap();
        dir.write(
            "history.yaml",
            history.replace("d5g8j3m6/glyphs.yaml", "d5g8j3m6/notes.yaml"),
        );
        assert_eq!(
            repository(&dir).result(Check::HISTORY_STRUCTURE),
            Some(ResultValue::Fail),
            "{case}"
        );
        dir.write("history.yaml", history);
        // Neither an L1-invalid package nor a missing one hides the reason.
        dir.write("versions/d5g8j3m6/main.md", "# 第一条\n<!-- loj:x -->\n");
        assert_eq!(findings("GLYPH-01"), reason);
        std::fs::remove_file(dir.0.join("versions/d5g8j3m6/law.yaml")).unwrap();
        assert_eq!(findings("GLYPH-01"), reason);
    }
}

/// REG-02 (loj-registry/v1alpha3): a `replacedBy` that ends at an ID no
/// Record has is undetermined while the `id` of some Record file cannot be
/// read, and a violation otherwise.
#[test]
fn replaced_by_is_undetermined_while_a_record_id_cannot_be_read() {
    let merged = |id: &str, target: Value| {
        let mut r = record_v3(id);
        r["status"] = json!("merged");
        r["replacedBy"] = json!([{"record": target,
            "evidence":[{"source":"s","locator":"2"}],"verification":{"state":"confirmed"}}]);
        r
    };
    let reg02 = |records: &[(&str, String)]| {
        let dir = Scratch::new();
        for (name, text) in records {
            dir.write(&format!("records/{name}.yaml"), text);
        }
        let report = run_with_space(
            &Input::Registry(dir.0.clone()),
            &[Check::REGISTRY],
            Some("loj"),
        );
        let classes: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.rule == "REG-02" && d.message.starts_with("replacedBy"))
            .map(|d| d.class)
            .collect();
        (report.result(Check::REGISTRY).unwrap(), classes)
    };
    let a = merged("a7k2m9qd3x", json!({"id": "b7k2m9qd3x"})).to_string();
    let incomplete = (ResultValue::Incomplete, vec![Class::Undetermined]);
    let failed = (ResultValue::Fail, vec![Class::Error]);
    let unknown = "schemaVersion: loj-registry/v9alpha9\n".to_owned();
    assert_eq!(reg02(&[("a7k2m9qd3x", a.clone())]), failed);
    // The name of the unread file does not matter.
    for name in ["b7k2m9qd3x", "z7k2m9qd3x"] {
        for text in [unknown.clone(), String::new(), "id: [\n".into()] {
            assert_eq!(
                reg02(&[("a7k2m9qd3x", a.clone()), (name, text.clone())]),
                incomplete,
                "{name} {text:?}"
            );
        }
        // CORE-03 violated, with a version: also a violation of its own.
        assert_eq!(
            reg02(&[
                ("a7k2m9qd3x", a.clone()),
                (name, "schemaVersion: loj-registry/v1alpha3\nid: [\n".into())
            ]),
            (ResultValue::Fail, vec![Class::Undetermined])
        );
    }
    // The `id` of a file that only fails its schema is read.
    assert_eq!(
        reg02(&[
            ("a7k2m9qd3x", a.clone()),
            (
                "z7k2m9qd3x",
                json!({"schemaVersion": "loj-registry/v1alpha3", "id": "z7k2m9qd3x"}).to_string()
            )
        ]),
        failed
    );
    // Another registration space points to no Record of this registry.
    let other = merged("a7k2m9qd3x", json!({"id": "b7k2m9qd3x", "space": "other"}));
    assert_eq!(
        reg02(&[
            ("a7k2m9qd3x", other.to_string()),
            ("z7k2m9qd3x", unknown.clone())
        ]),
        failed
    );
    // The end of a chain of merged Records decides.
    let c = merged("c7k2m9qd3x", json!({"id": "a7k2m9qd3x"})).to_string();
    assert_eq!(
        reg02(&[
            ("a7k2m9qd3x", a.clone()),
            ("c7k2m9qd3x", c),
            ("z7k2m9qd3x", unknown.clone())
        ]),
        (
            ResultValue::Incomplete,
            vec![Class::Undetermined, Class::Undetermined]
        )
    );
    // A Record that was read and leads nowhere is not explained by the file.
    let mut withdrawn = record_v3("b7k2m9qd3x");
    withdrawn["status"] = json!("withdrawn");
    assert_eq!(
        reg02(&[
            ("a7k2m9qd3x", a),
            ("b7k2m9qd3x", withdrawn.to_string()),
            ("z7k2m9qd3x", unknown.clone())
        ]),
        failed
    );
    // The published loj-registry/v1alpha2 has no such rule.
    let mut v2 = merged("a7k2m9qd3x", json!({"id": "b7k2m9qd3x"}));
    v2["schemaVersion"] = json!("loj-registry/v1alpha2");
    assert_eq!(
        reg02(&[("a7k2m9qd3x", v2.to_string()), ("z7k2m9qd3x", unknown)]),
        failed
    );
}

/// VAL-04: a missing `law.yaml` is unreadable input for a BASIC-01 reason of
/// the newest version. A missing document is still MAN-02.
#[test]
fn a_missing_manifest_is_unprocessable_under_basic_01() {
    let dir = fixture("conformance/v1alpha4/valid/pkg-001");
    let check = || {
        let report = law_semantic::v1alpha2::check(&dir.0, &[Check::L0, Check::L1]).report;
        let found: Vec<_> = report
            .diagnostics
            .iter()
            .map(|d| (d.rule.clone(), d.code.clone(), d.schema_version.clone()))
            .collect();
        (
            report.result(Check::L0).unwrap(),
            report.result(Check::L1).unwrap(),
            found,
        )
    };
    std::fs::remove_file(dir.0.join("main.md")).unwrap();
    let (l0, _, found) = check();
    assert_eq!(l0, ResultValue::Fail);
    assert!(found.iter().all(|(rule, ..)| rule == "MAN-02"), "{found:?}");
    let reason = (
        ResultValue::Incomplete,
        ResultValue::Incomplete,
        vec![(
            "BASIC-01".to_owned(),
            "loj/v1alpha5/unprocessable".to_owned(),
            "loj/v1alpha5".to_owned(),
        )],
    );
    std::fs::remove_file(dir.0.join("law.yaml")).unwrap();
    assert_eq!(check(), reason);
    // A directory of that name is no manifest that can be read either.
    std::fs::create_dir(dir.0.join("law.yaml")).unwrap();
    assert_eq!(check(), reason);
}

const PACKAGE_LEVELS: [Check; 3] = [Check::L0, Check::L1, Check::L2];

/// L0..L2 of a law repository, each selected on its own, and its BASIC-01
/// reasons as (code, version, path). Every selection gives the same reasons.
fn package_levels(dir: &Scratch) -> ([ResultValue; 3], Vec<(String, String, String)>) {
    let runs = PACKAGE_LEVELS.map(|c| {
        let r = run_with_space(&Input::Repository(dir.0.clone()), &[c], Some("loj"));
        assert!(r.result(Check::HISTORY_STRUCTURE).is_none());
        assert!(r.diagnostics.iter().all(|d| !d.rule.starts_with("HIST-")));
        let reasons: Vec<_> = r
            .diagnostics
            .iter()
            .filter(|d| d.rule == "BASIC-01")
            .map(|d| {
                assert_eq!(d.class, Class::Error);
                (
                    d.code.clone(),
                    d.schema_version.clone(),
                    format!(
                        "{} {}",
                        d.revision.as_deref().unwrap(),
                        d.location.as_ref().unwrap()["path"].as_str().unwrap()
                    ),
                )
            })
            .collect();
        (r.result(c).unwrap(), reasons)
    });
    assert!(runs.iter().all(|(_, reasons)| *reasons == runs[0].1));
    (runs.clone().map(|(r, _)| r), runs[0].1.clone())
}

fn package_reason(id: &str) -> (String, String, String) {
    (
        "loj/v1alpha4/unprocessable".into(),
        "loj/v1alpha4".into(),
        format!("{id} law.yaml"),
    )
}

fn edit(path: &std::path::Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains(from), "{from}");
    std::fs::write(path, text.replacen(from, to, 1)).unwrap();
}

/// VAL-04 (common/v1alpha3): L0..L2 of a law repository cover every revision
/// with text. One without its `law.yaml` is unprocessable, whatever the
/// version of the history manifest, and the other packages are still judged.
#[test]
fn a_revision_without_its_manifest_is_unprocessable_at_every_package_level() {
    use ResultValue::{Fail, Incomplete, NotApplicable, Pass};
    const READ: &str = "d5g8j3m6";
    const GONE: &str = "zwgmz1rt";
    for history in ["v1alpha2", "v1alpha1"] {
        let dir = fixture("conformance/common/v1alpha3/invalid/common-091/repo");
        let manifest = dir.0.join("history.yaml");
        edit(
            &manifest,
            "loj-history/v1alpha2",
            &format!("loj-history/{history}"),
        );
        let main = dir.0.join(format!("versions/{READ}/main.md"));
        // The package that is read has no mark: its L2 does not apply, but
        // that of the missing one is not known.
        let gone = vec![package_reason(GONE)];
        assert_eq!(package_levels(&dir), ([Incomplete; 3], gone.clone()));

        // A resolved mark does not pass the other version either.
        edit(&main, "架空の雲", "[第一条](lojref:main/article/1)の雲");
        assert_eq!(package_levels(&dir), ([Incomplete; 3], gone.clone()));
        let l2 = run_with_space(&Input::Repository(dir.0.clone()), &[Check::L2], Some("loj"));
        assert_eq!(l2.node_references.len(), 1);
        assert_eq!(l2.node_references[0]["result"], "resolved");

        // A violation of another version fails the level it belongs to.
        edit(&main, "main/article/1", "main/article/9");
        assert_eq!(
            package_levels(&dir),
            ([Incomplete, Incomplete, Fail], gone.clone())
        );
        edit(&main, "number=1", "number=2");
        assert_eq!(package_levels(&dir).0, [Incomplete, Fail, Incomplete]);
        std::fs::remove_file(&main).unwrap();
        assert_eq!(package_levels(&dir).0[0], Fail);

        // `partial` has a package too, and a directory is no manifest.
        edit(&manifest, "status: complete", "status: partial");
        std::fs::remove_file(dir.0.join(format!("versions/{READ}/law.yaml"))).unwrap();
        std::fs::create_dir(dir.0.join(format!("versions/{GONE}/law.yaml"))).unwrap();
        assert_eq!(
            package_levels(&dir),
            (
                [Incomplete; 3],
                vec![package_reason(READ), package_reason(GONE)]
            )
        );

        // `absent` has none: nothing is left to examine.
        let text = std::fs::read_to_string(&manifest).unwrap();
        let text = text
            .replace("status: partial", "status: absent")
            .replace("status: complete", "status: absent");
        std::fs::write(&manifest, text).unwrap();
        assert_eq!(package_levels(&dir), ([NotApplicable; 3], vec![]));
    }

    // With every package there, L2 applies to the marks alone.
    let dir = fixture("conformance/common/v1alpha3/invalid/common-091/repo");
    std::fs::copy(
        dir.0.join(format!("versions/{READ}/law.yaml")),
        dir.0.join(format!("versions/{GONE}/law.yaml")),
    )
    .unwrap();
    assert_eq!(package_levels(&dir), ([Pass, Pass, NotApplicable], vec![]));
    edit(
        &dir.0.join(format!("versions/{GONE}/main.md")),
        "架空の雲",
        "[第一条](lojref:main/article/1)の雲",
    );
    assert_eq!(package_levels(&dir), ([Pass; 3], vec![]));
}

/// The history structure keeps its own violation (HIST-08) and gives no
/// BASIC-01 reason when no package level is selected.
#[test]
fn a_missing_manifest_stays_a_history_violation() {
    let dir = fixture("conformance/common/v1alpha3/invalid/common-091/repo");
    let check = |checks: &[Check]| {
        let r = run_with_space(&Input::Repository(dir.0.clone()), checks, Some("loj"));
        assert_eq!(r.result(Check::HISTORY_STRUCTURE), Some(ResultValue::Fail));
        let mut rules: Vec<_> = r
            .diagnostics
            .iter()
            .filter(|d| d.class == Class::Error)
            .map(|d| d.rule.clone())
            .collect();
        rules.sort();
        rules
    };
    assert_eq!(check(&[Check::HISTORY_STRUCTURE]), ["HIST-08"]);
    assert_eq!(
        check(&[Check::L0, Check::HISTORY_STRUCTURE]),
        ["BASIC-01", "HIST-08"]
    );
}

/// The published common versions do not say what L0..L2 of such a revision
/// are, so the results of the combinations with them are as before.
#[test]
fn a_missing_manifest_changes_no_package_level_of_the_published_combinations() {
    use ResultValue::{NotApplicable, Pass};
    for version in ["loj/v1alpha2", "loj/v1alpha3"] {
        let dir = fixture("conformance/loj-history/v1alpha1/valid/hist-001/repo");
        std::fs::remove_file(dir.0.join("rebuild.yaml")).unwrap();
        let mut manifests: Vec<_> = std::fs::read_dir(dir.0.join("versions"))
            .unwrap()
            .map(|e| e.unwrap().path().join("law.yaml"))
            .collect();
        manifests.sort();
        assert!(manifests.len() > 1);
        for m in &manifests {
            edit(m, "loj/v1alpha2", version);
        }
        let before = package_levels(&dir);
        assert_eq!(before, ([Pass, Pass, NotApplicable], vec![]));
        std::fs::remove_file(&manifests[0]).unwrap();
        assert_eq!(package_levels(&dir), before, "{version}");
    }
}

/// VAL-04 (common/v1alpha3): a revision whose ID is malformed or missing is
/// not left out of L0..L2 either. Its package is never opened, so an ID that
/// leads out of the repository reads nothing there.
#[test]
fn a_revision_with_a_malformed_id_is_unprocessable_at_every_package_level() {
    use ResultValue::{Fail, Incomplete, NotApplicable, Pass};
    const GOOD: &str = "d5g8j3m6";
    const BAD: &str = "zwgmz1rt";
    // The repository is below the scratch directory, with a package beside it
    // that fails L0 when it is read.
    let set_up = || {
        let dir = fixture("conformance/common/v1alpha3/invalid/common-091");
        let repo = Scratch(dir.0.join("repo"));
        std::fs::create_dir(dir.0.join("outside")).unwrap();
        std::fs::write(
            dir.0.join("outside/law.yaml"),
            "schemaVersion: loj/v1alpha4\n",
        )
        .unwrap();
        (dir, repo)
    };
    let absolute = |dir: &Scratch| dir.0.join("outside").to_string_lossy().replace('\\', "/");
    let levels = |repo: &Scratch, revision: usize| {
        PACKAGE_LEVELS.map(|c| {
            let r = run_with_space(&Input::Repository(repo.0.clone()), &[c], Some("loj"));
            let result = r.result(c).unwrap();
            let basic: Vec<_> = r
                .diagnostics
                .iter()
                .filter(|d| d.rule == "HIST-01")
                .collect();
            assert!(basic.iter().all(|d| d.revision.is_none()));
            assert_eq!(basic.len(), 1, "{:?}", r.diagnostics);
            assert_eq!(basic[0].code, "loj-history/v1alpha2/unprocessable");
            assert_eq!(
                basic[0].location,
                Some(json!({"file": "history.yaml", "pointer": format!("/revisions/{revision}")}))
            );
            // Nothing of the package outside is reported.
            assert!(r.diagnostics.iter().all(|d| d.rule != "MAN-01"));
            result
        })
    };
    let (probe, _repo) = set_up();
    let mut ids = vec![
        "id: ZWGMZ1RT".into(),
        "id: short".into(),
        "id: ../../outside".into(),
        "id: '..\\..\\outside'".into(),
        "id: ..".into(),
        "id: ''".into(),
        "id: 12345678".into(),
        "id: null".into(),
        "note: no id".into(),
    ];
    ids.push(format!("id: '{}'", absolute(&probe)));
    // The packages outside are there to be found by a check that follows IDs.
    assert!(probe
        .0
        .join("repo/versions/../../outside/law.yaml")
        .is_file());
    for id in &ids {
        let (_dir, repo) = set_up();
        let manifest = repo.0.join("history.yaml");
        edit(&manifest, &format!("id: {BAD}"), id);
        let main = repo.0.join(format!("versions/{GOOD}/main.md"));
        // With a package that passes, then with one that fails L1.
        assert_eq!(levels(&repo, 1), [Incomplete; 3], "{id}");
        edit(&main, "number=1", "number=2");
        assert_eq!(levels(&repo, 1), [Incomplete, Fail, Incomplete], "{id}");
        // On its own.
        edit(&manifest, "status: complete", "status: absent");
        assert_eq!(levels(&repo, 1), [Incomplete; 3], "{id}");
        // Without text it has no package.
        edit(&manifest, "status: complete", "status: absent");
        assert_eq!(package_levels(&repo), ([NotApplicable; 3], vec![]), "{id}");
    }

    // A malformed ID whose directory exists is not opened either, and the ID
    // itself stays a violation of the history structure.
    let (_dir, repo) = set_up();
    let manifest = repo.0.join("history.yaml");
    edit(&manifest, &format!("id: {BAD}"), "id: short");
    copy_tree(
        &repo.0.join(format!("versions/{GOOD}")),
        &repo.0.join("versions/short"),
    );
    assert_eq!(levels(&repo, 1), [Incomplete; 3]);
    let l3 = run_with_space(
        &Input::Repository(repo.0.clone()),
        &[Check::HISTORY_STRUCTURE],
        Some("loj"),
    );
    assert_eq!(l3.result(Check::HISTORY_STRUCTURE), Some(Fail));
    assert!(l3
        .diagnostics
        .iter()
        .all(|d| d.code != "loj-history/v1alpha2/unprocessable"));

    // The combinations with a published common version are as before.
    let dir = fixture("conformance/loj-history/v1alpha1/valid/hist-001/repo");
    let manifest = dir.0.join("history.yaml");
    let before = package_levels(&dir);
    assert_eq!(before, ([Pass, Pass, NotApplicable], vec![]));
    edit(&manifest, "id: 98mj5vgx", "id: short");
    assert_eq!(package_levels(&dir), before);
}

/// VAL-04 (common/v1alpha3): without a list of revisions L0..L2 of a law
/// repository are unprocessable for a HIST-01 reason. The packages under
/// `versions/` are not judged, and the history structure is as before.
#[test]
fn a_history_without_a_list_of_revisions_is_unprocessable_at_every_package_level() {
    const V1: &str = "loj-history/v1alpha1";
    const V2: &str = "loj-history/v1alpha2";
    const V3: &str = "loj-history/v1alpha3";
    let bad_yaml = "coverage: [\n";
    // (history.yaml, version of the reason, whether L3 reports a violation)
    let cases: Vec<(Option<String>, &str, bool)> = vec![
        (None, V3, false),
        (Some(String::new()), V3, false),
        (
            Some("schemaVersion: loj-history/v9\nrevisions: []\n".into()),
            V3,
            false,
        ),
        (Some("revisions: []\n".into()), V3, false),
        // CORE-03: by the schemaVersion line, or by none.
        (Some(format!("schemaVersion: {V1}\n{bad_yaml}")), V1, true),
        (Some(format!("schemaVersion: {V2}\n{bad_yaml}")), V2, true),
        (Some(format!("schemaVersion: {V3}\n{bad_yaml}")), V3, true),
        (Some(format!("schemaVersion: {V3}\n")), V3, true),
        (
            Some(format!("schemaVersion: {V1} # note\n{bad_yaml}")),
            V3,
            false,
        ),
        (
            Some(format!(
                "schemaVersion: {V1}\nrevisions: []\nrevisions: []\n"
            )),
            V1,
            true,
        ),
        // No list in a document that can be read.
        (Some(format!("schemaVersion: {V1}\n")), V1, true),
        (
            Some(format!("schemaVersion: {V2}\nrevisions: {{}}\n")),
            V2,
            true,
        ),
        (
            Some(format!("schemaVersion: {V2}\nrevisions: null\n")),
            V2,
            true,
        ),
        // A repository of a history alone has a revision too.
        (
            Some(format!("schemaVersion: {V2}\nrevisions: []\n")),
            V2,
            true,
        ),
        (
            Some(format!("schemaVersion: {V1}\nrevisions: []\n")),
            V1,
            true,
        ),
    ];
    for (history, version, violation) in cases {
        let dir = fixture("conformance/common/v1alpha3/invalid/common-094/repo");
        // A package that fails would show if it were judged.
        std::fs::remove_file(dir.0.join("versions/d5g8j3m6/main.md")).unwrap();
        if let Some(history) = &history {
            std::fs::write(dir.0.join("history.yaml"), history).unwrap();
        }
        let check = |checks: &[Check]| {
            run_with_space(&Input::Repository(dir.0.clone()), checks, Some("loj"))
        };
        for c in PACKAGE_LEVELS {
            let r = check(&[c]);
            assert_eq!(r.result(c), Some(ResultValue::Incomplete), "{history:?}");
            let found: Vec<_> = r
                .diagnostics
                .iter()
                .map(|d| (d.rule.as_str(), d.schema_version.as_str(), d.class))
                .collect();
            assert_eq!(found, [("HIST-01", version, Class::Error)], "{history:?}");
            let code = &r.diagnostics[0].code;
            assert!(
                code.ends_with("/unprocessable") || code.ends_with("/unsupported-version"),
                "{code}"
            );
            assert!(r.node_references.is_empty());
        }
        // L3 gives the same result and findings with or without the levels.
        let hs = Check::HISTORY_STRUCTURE;
        let alone = check(&[hs]);
        let both = check(&[Check::L0, Check::L1, hs]);
        let expected = if violation {
            ResultValue::Fail
        } else {
            ResultValue::Incomplete
        };
        assert_eq!(alone.result(hs), Some(expected), "{history:?}");
        assert_eq!(both.result(hs), Some(expected), "{history:?}");
        assert_eq!(both.result(Check::L0), Some(ResultValue::Incomplete));
        let texts = |r: &law_semantic::common::Report| -> Vec<String> {
            r.diagnostics
                .iter()
                .map(|d| d.to_json().to_string())
                .collect()
        };
        let both = texts(&both);
        for d in texts(&alone) {
            assert!(both.contains(&d), "{d} {both:?}");
        }
        assert_eq!(both.len(), alone.diagnostics.len() + usize::from(violation));
    }

    // A rebuild report of loj-rebuild/v1alpha1 leaves the combinations with a
    // published common version only: their results are as before.
    let dir = fixture("conformance/loj-history/v1alpha1/valid/hist-001/repo");
    for rest in [bad_yaml, "revisions: []\n"] {
        dir.write("history.yaml", format!("schemaVersion: {V1}\n{rest}"));
        for c in PACKAGE_LEVELS {
            let r = run_with_space(&Input::Repository(dir.0.clone()), &[c], Some("loj"));
            assert_eq!(r.result(c), Some(ResultValue::NotApplicable));
        }
    }
}

/// VAL-04: `revision` tells the versions apart in L2 of a law repository, and
/// is not given for one version package.
#[test]
fn node_references_name_their_revision_only_in_a_law_repository() {
    let dir = fixture("conformance/common/v1alpha3/valid/common-101/repo");
    let run = |input: Input| run_with_space(&input, &[Check::L2], Some("loj")).node_references;
    let repository = run(Input::Repository(dir.0.clone()));
    let revisions: Vec<_> = repository.iter().map(|r| &r["revision"]).collect();
    assert_eq!(revisions, ["d5g8j3m6", "zwgmz1rt"]);
    let package = run(Input::Package(dir.0.join("versions/d5g8j3m6")));
    assert_eq!(package.len(), 1);
    assert!(package[0].get("revision").is_none());
}

/// HIST-08 looks nothing up at a path made from a malformed revision ID: what
/// is outside the repository changes no result.
#[test]
fn a_malformed_revision_id_makes_no_path_in_l3() {
    let l3 = [Check::HISTORY_STRUCTURE, Check::EVIDENCE];
    for status in ["complete", "partial", "absent"] {
        for notes in ["", "      glyphNotes: versions/../../outside/glyphs.yaml\n"] {
            let dir = fixture("conformance/common/v1alpha3/invalid/common-091");
            let repo = dir.0.join("repo");
            let manifest = repo.join("history.yaml");
            edit(&manifest, "id: zwgmz1rt", "id: ../../outside");
            // The second revision only.
            let text = std::fs::read_to_string(&manifest).unwrap();
            let at = text.rfind("      status: complete\n").unwrap();
            let text = format!(
                "{}      status: {status}\n{notes}{}",
                &text[..at],
                &text[at + "      status: complete\n".len()..]
            );
            std::fs::write(&manifest, text).unwrap();
            let check = || {
                let r = run_with_space(&Input::Repository(repo.clone()), &l3, Some("loj"));
                (
                    l3.map(|c| r.result(c).unwrap()),
                    r.diagnostics
                        .iter()
                        .map(|d| d.to_json().to_string())
                        .collect::<Vec<_>>(),
                )
            };
            let without = check();
            assert_eq!(without.0[0], ResultValue::Fail);
            assert!(
                without.1.iter().any(|d| d.contains("/revisions/1/id")),
                "{without:?}"
            );
            if !notes.is_empty() && status != "absent" {
                assert_eq!(without.0[1], ResultValue::Incomplete);
            }
            dir.write("outside/law.yaml", "schemaVersion: loj/v1alpha4\n");
            dir.write(
                "outside/glyphs.yaml",
                "schemaVersion: loj-glyphs/v1alpha3\n",
            );
            assert_eq!(check(), without, "{status} {notes:?}");
        }
    }
}

/// VAL-04 (common/v1alpha3): an element of `revisions` that does not tell
/// whether it has a package, or where, is unprocessable for a HIST-01 reason
/// in the version of the manifest. The other packages are still judged.
#[test]
fn an_undecidable_revision_is_unprocessable_at_every_package_level() {
    use ResultValue::{Fail, Incomplete, Pass};
    const GOOD: &str = "d5g8j3m6";
    let elements = [
        "- a string",
        "- null",
        "- [id, zwgmz1rt]",
        "- {id: zwgmz1rt}",
        "- {id: zwgmz1rt, text: complete}",
        "- {id: zwgmz1rt, text: null}",
        "- {id: zwgmz1rt, text: [complete]}",
        "- {id: zwgmz1rt, text: {}}",
        "- {id: zwgmz1rt, text: {status: full}}",
        "- {id: zwgmz1rt, text: {status: Complete}}",
        "- {id: zwgmz1rt, text: {status: null}}",
        "- {id: zwgmz1rt, text: {status: [complete]}}",
        "- {text: {status: partial}}",
        "- {id: ZWGMZ1RT, text: {status: complete}}",
    ];
    for version in ["v1alpha1", "v1alpha2"] {
        for element in elements {
            let dir = fixture("conformance/common/v1alpha3/valid/common-107/repo");
            let manifest = dir.0.join("history.yaml");
            edit(
                &manifest,
                "loj-history/v1alpha2",
                &format!("loj-history/{version}"),
            );
            let text = std::fs::read_to_string(&manifest).unwrap();
            let at = text.find("  - id: zwgmz1rt").unwrap();
            let text = format!(
                "{}  {element}\ncoverage: {{state: unconfirmed}}\n",
                &text[..at]
            );
            std::fs::write(&manifest, text).unwrap();
            let check = |expected: [ResultValue; 3]| {
                for (c, expected) in PACKAGE_LEVELS.into_iter().zip(expected) {
                    let r = run_with_space(&Input::Repository(dir.0.clone()), &[c], Some("loj"));
                    assert_eq!(r.result(c), Some(expected), "{element} {c:?}");
                    let reasons: Vec<_> = r
                        .diagnostics
                        .iter()
                        .filter(|d| d.rule.starts_with("HIST-"))
                        .map(|d| (d.code.clone(), d.class, d.revision.clone()))
                        .collect();
                    let code = format!("loj-history/{version}/unprocessable");
                    assert_eq!(reasons, [(code, Class::Error, None)], "{element}");
                }
            };
            check([Incomplete; 3]);
            // A violation of the other package is not hidden.
            let main = dir.0.join(format!("versions/{GOOD}/main.md"));
            edit(&main, "lojref:main/article/2", "lojref:main/article/9");
            check([Incomplete, Incomplete, Fail]);
        }
    }

    // `absent` has no package, whatever its ID.
    let dir = fixture("conformance/common/v1alpha3/valid/common-107/repo");
    let manifest = dir.0.join("history.yaml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let at = text.find("  - id: zwgmz1rt").unwrap();
    let text = format!(
        "{}  - {{id: ZWGMZ1RT, text: {{status: absent}}}}\ncoverage: {{state: unconfirmed}}\n",
        &text[..at]
    );
    std::fs::write(&manifest, text).unwrap();
    assert_eq!(package_levels(&dir), ([Pass; 3], vec![]));
}

/// VAL-04: `text.status` alone decides whether a revision has a package: one
/// that was retracted, merged or split is judged like an active one.
#[test]
fn the_status_of_a_revision_does_not_take_its_package_out() {
    use ResultValue::{Fail, Incomplete};
    const SECOND: &str = "zwgmz1rt";
    for status in ["active", "retracted", "merged", "split"] {
        let dir = fixture("conformance/common/v1alpha3/invalid/common-110/repo");
        let manifest = dir.0.join("history.yaml");
        let text = std::fs::read_to_string(&manifest).unwrap();
        let at = text.rfind("status: active").unwrap();
        std::fs::write(
            &manifest,
            format!(
                "{}status: {status}{}",
                &text[..at],
                &text[at + "status: active".len()..]
            ),
        )
        .unwrap();
        // The mark of the second package has no target.
        assert_eq!(package_levels(&dir).0[2], Fail, "{status}");
        edit(
            &dir.0.join(format!("versions/{SECOND}/main.md")),
            "number=1",
            "number=2",
        );
        assert_eq!(package_levels(&dir).0[1], Fail, "{status}");
        std::fs::remove_file(dir.0.join(format!("versions/{SECOND}/law.yaml"))).unwrap();
        assert_eq!(
            package_levels(&dir),
            ([Incomplete; 3], vec![package_reason(SECOND)]),
            "{status}"
        );
    }
}

/// VAL-04: a diagnostic of a package in a law repository is that of the
/// package on its own, with the revision and the same path (SRC-01).
#[test]
fn package_diagnostics_name_their_revision_only_in_a_law_repository() {
    let dir = fixture("conformance/common/v1alpha3/invalid/common-110/repo");
    let ids = ["d5g8j3m6", "zwgmz1rt"];
    for id in ids {
        edit(
            &dir.0.join(format!("versions/{id}/main.md")),
            "number=1",
            "number=2",
        );
    }
    let found = |input: Input, checks: &[Check]| {
        run_with_space(&input, checks, Some("loj"))
            .diagnostics
            .into_iter()
            .filter(|d| !d.rule.starts_with("HIST-"))
            .collect::<Vec<_>>()
    };
    for checks in [&PACKAGE_LEVELS[..], &[Check::L0, Check::L1]] {
        let mut expected = Vec::new();
        for id in ids {
            let package = found(Input::Package(dir.0.join(format!("versions/{id}"))), checks);
            assert!(!package.is_empty());
            for mut d in package {
                assert!(d.revision.is_none() && d.to_json().get("revision").is_none());
                d.revision = Some(id.into());
                expected.push(d);
            }
        }
        let repository = found(Input::Repository(dir.0.clone()), checks);
        assert_eq!(repository, expected);
        assert!(repository
            .iter()
            .any(|d| d.location.as_ref().unwrap()["path"] == "main.md"));
    }

    // The reports of the published common versions have no such item: the path
    // is that in the repository, as before.
    let dir = fixture("conformance/loj-history/v1alpha1/valid/hist-001/repo");
    std::fs::remove_file(dir.0.join("versions/98mj5vgx/main.md")).unwrap();
    let repository = found(Input::Repository(dir.0.clone()), &[Check::L0]);
    assert!(!repository.is_empty());
    for d in repository {
        assert!(d.revision.is_none());
        let path = d.location.as_ref().unwrap()["path"].as_str().unwrap();
        assert!(path.starts_with("versions/98mj5vgx/"), "{path}");
    }
}

/// CORE-05 (common/v1alpha4): Records of several of the later combinations are
/// each judged by their own one. A candidate package of another `loj` version
/// than the referring Record's is unprocessable, in either direction, and the
/// reason has the common version of the referring Record.
#[test]
fn records_of_the_later_combinations_are_judged_each_by_their_own() {
    const COMMON_005: &str = "conformance/common/v1alpha4/valid/common-005";
    const H2: &str = "loj-history/v1alpha2";
    const H3: &str = "loj-history/v1alpha3";
    const V4: &str = "loj/v1alpha4";
    const V5: &str = "loj/v1alpha5";
    let both = ["source", "target"];
    for (source, target, common, same) in [
        ((H3, V5), (H3, V5), "common/v1alpha4", true),
        ((H3, V4), (H3, V5), "common/v1alpha4", false),
        ((H2, V4), (H3, V5), "common/v1alpha3", false),
        ((H3, V5), (H2, V4), "common/v1alpha4", false),
        ((H3, V4), (H2, V4), "common/v1alpha4", true),
        ((H2, V4), (H3, V4), "common/v1alpha3", true),
    ] {
        let dir = fixture(COMMON_005);
        for (name, (history, loj)) in [("source", source), ("target", target)] {
            let repo = dir.0.join(name);
            assert!(history == H3 || redeclare(&repo, "history.yaml", H3, history) > 0);
            assert!(loj == V5 || redeclare(&repo, "law.yaml", V5, loj) > 0);
        }
        if target.1 == V4 {
            // The item is deleted in loj/v1alpha5 only.
            for entry in std::fs::read_dir(dir.0.join("target/versions")).unwrap() {
                edit(
                    &entry.unwrap().path().join("main.md"),
                    " status=deleted",
                    "",
                );
            }
        }
        let report = cross_records(&dir, &both, Check::CLAUSE_REFERENCE);
        let at = format!("{source:?} {target:?}: {:?}", report.diagnostics);
        let expected = if same {
            (ResultValue::Pass, "resolved")
        } else {
            (ResultValue::Incomplete, "unprocessable")
        };
        assert_eq!(
            report.result(Check::CLAUSE_REFERENCE),
            Some(expected.0),
            "{at}"
        );
        assert_eq!(report.clause_references.len(), 1, "{at}");
        assert_eq!(report.clause_references[0]["result"], expected.1, "{at}");
        let reasons: Vec<_> = cited(&report)
            .into_iter()
            .filter(|(rule, ..)| *rule == "CORE-05")
            .collect();
        let reason = ("CORE-05", common, Class::Error);
        assert_eq!(reasons, vec![reason; usize::from(!same)], "{at}");
        // The source Record is judged under its own common version.
        assert!(
            cited(&report)
                .iter()
                .all(|(_, version, _)| *version == common),
            "{at}"
        );
    }
}
