//! Boundaries of the rubies of loj/v1alpha4 (RUBY-01, RUBY-02) and of their
//! collation (SRCM-03) beyond the fixed cases. Every text is synthetic.
#![allow(clippy::unwrap_used)]
use law_semantic::checks::{run_with_space, Input};
use law_semantic::common::{Check, Report};
use law_semantic::v1alpha2::PackageCheck;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const RUBY: &str = "<ruby>竿<rt>ざお</rt></ruby>";

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "loj-ruby-{}-{}",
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

/// Check a package whose other documents are `(path, parent, text)`.
fn package(version: &str, main: &str, others: &[(&str, &str, &str)], extra: Value) -> PackageCheck {
    let dir = Scratch::new();
    let mut documents = vec![json!({"path": "main.md", "parent": "main"})];
    for (path, parent, text) in others {
        documents.push(json!({"path": path, "parent": parent}));
        dir.write(path, text);
    }
    let mut law = json!({"schemaVersion": version, "documents": documents,
        "law": {"id": "synthetic", "title": "Synthetic law", "type": "act", "number": null,
            "promulgatedAt": null, "language": "ja"}});
    for (key, value) in extra.as_object().unwrap() {
        law[key] = value.clone();
    }
    dir.write("law.yaml", law.to_string());
    dir.write("main.md", main);
    law_semantic::v1alpha2::check(&dir.0, &[Check::L0, Check::L1, Check::L2])
}

fn paragraph(attributes: &str, body: &str) -> String {
    format!("# 第一条\n<!-- loj:paragraph number=1{attributes} -->\n{body}\n<!-- loj:end-paragraph -->\n")
}

fn main_only(text: &str) -> PackageCheck {
    package("loj/v1alpha4", text, &[], json!({}))
}

/// `(rule, the source text it points to)` of each error.
fn errors<'a>(r: &PackageCheck, source: &'a str) -> Vec<(String, &'a str)> {
    r.report
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| {
            let l = d.location.as_ref().unwrap();
            let at = |k: &str| usize::try_from(l[k].as_u64().unwrap()).unwrap();
            (d.rule.clone(), &source[at("start")..at("end")])
        })
        .collect()
}

fn rules(r: &PackageCheck) -> Vec<&str> {
    r.report
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.rule.as_str())
        .collect()
}

/// The own text of a node and its `rubies` as `(offset, base, text)`.
fn node(r: &PackageCheck, id: &str) -> (String, Vec<(u64, String, String)>) {
    fn find<'a>(n: &'a Value, id: &str) -> Option<&'a Value> {
        if n["id"] == id {
            return Some(n);
        }
        n["content"].as_array()?.iter().find_map(|c| find(c, id))
    }
    let ast = r
        .ast
        .as_ref()
        .unwrap_or_else(|| panic!("{:?}", r.report.diagnostics));
    let n = find(&ast["root"], id).unwrap();
    let own = n["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["text"].as_str())
        .collect();
    let rubies = n["rubies"].as_array().map_or(Vec::new(), |a| {
        a.iter()
            .map(|r| {
                (
                    r["offset"].as_u64().unwrap(),
                    r["base"].as_str().unwrap().to_owned(),
                    r["text"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    });
    (own, rubies)
}

const P1: &str = "synthetic/main/article/1/paragraph/1";

fn zao(offset: u64) -> (u64, String, String) {
    (offset, "竿".into(), "ざお".into())
}

#[test]
fn offsets_count_original_code_points_across_line_ends_and_children() {
    let text = paragraph(
        "",
        &format!("😀旗\n{RUBY}\n<!-- loj:item number=1 -->\n一　{RUBY}\n<!-- loj:end-item -->\n後の{RUBY}"),
    )
    .replace('\n', "\r\n");
    let r = main_only(&text);
    // CR and LF are two code points; the text of the item is not counted.
    assert_eq!(
        node(&r, P1),
        ("😀旗\r\n竿\r\n後の竿\r\n".into(), vec![zao(4), zao(9)])
    );
    assert_eq!(
        node(&r, &format!("{P1}/item/1")),
        ("一　竿\r\n".into(), vec![zao(2)])
    );
}

#[test]
fn marks_and_rubies_are_projected_in_either_order() {
    let text = paragraph(
        "",
        &format!("{RUBY}と[旗{RUBY}側](lojref:main)と**{RUBY}**と[{RUBY}](https://example.invalid)と[条](lojref:main)"),
    );
    let r = main_only(&text);
    let (own, rubies) = node(&r, P1);
    assert_eq!(
        own,
        "竿と旗竿側と**竿**と[竿](https://example.invalid)と条\n"
    );
    assert_eq!(rubies, [zao(0), zao(3), zao(8), zao(13)]);
    // REF-07: the mark covers the three characters that remain.
    let from: Vec<_> = r
        .report
        .node_references
        .iter()
        .map(|m| (m["from"]["offset"].clone(), m["from"]["length"].clone()))
        .collect();
    let last = own.chars().position(|c| c == '条').unwrap();
    assert_eq!(from, [(json!(2), json!(3)), (json!(last), json!(1))]);
}

#[test]
fn the_display_number_is_read_after_the_replacement() {
    let text = "# 第一条\n<!-- loj:paragraph number=1 -->\n次による。\n\
                <!-- loj:item number=1 -->\n<ruby>一<rt>いち</rt></ruby>　雲\n<!-- loj:end-item -->\n\
                <!-- loj:end-paragraph -->\n";
    let r = main_only(text);
    assert!(rules(&r).is_empty(), "{:?}", r.report.diagnostics);
    assert!(r.ast.unwrap().to_string().contains("\"display\":\"一\""));
}

#[test]
fn stray_tags_are_ruby_01_at_their_place() {
    let body = format!("雲<rp>（</rp>と{RUBY}と<RT>\n<rt>");
    let text = paragraph("", &body);
    assert_eq!(
        errors(&main_only(&text), &text),
        [
            ("RUBY-01".to_owned(), "<rp>（</rp>"),
            ("RUBY-01".to_owned(), "<RT>"),
            ("RUBY-01".to_owned(), "<rt>"),
        ]
    );
    // Not tags: the text keeps them as they are.
    let body = format!("`{RUBY}`と\\<ruby>と<!-- {RUBY} -->");
    let r = main_only(&paragraph("", &body));
    assert_eq!(node(&r, P1), (format!("{body}\n"), vec![]));
}

#[test]
fn a_caption_line_is_judged_before_the_replacement() {
    // The rubies of the caption line are PARA-02 alone, valid or not.
    for caption in [format!("（{RUBY}）"), "（<ruby>竿）".into()] {
        let text = paragraph(" caption=present", &format!("\n{caption}\n旗{RUBY}"));
        let r = main_only(&text);
        assert_eq!(rules(&r), ["PARA-02"], "{caption}");
    }
    // A stray tag after the caption line is RUBY-01.
    let text = paragraph(" caption=present", "（見出し）\n旗<ruby>");
    assert_eq!(rules(&main_only(&text)), ["RUBY-01"]);
    let text = paragraph(" caption=present", &format!("（見出し）\n旗{RUBY}"));
    assert_eq!(node(&main_only(&text), P1).1, [zao(7)]);
}

#[test]
fn tags_in_headings_are_reported_under_the_rule_of_the_heading() {
    let body = "<!-- loj:paragraph number=1 -->\n旗。\n<!-- loj:end-paragraph -->\n";
    let heading = format!("# 第一条（{RUBY}）\n{body}");
    let found = main_only(&heading);
    assert!(rules(&found).contains(&"HEAD-01"));
    assert!(!rules(&found).contains(&"RUBY-01"));
    let marked = format!("<!-- loj:heading kind=article number=1 -->\n# 弟一条（{RUBY}）\n{body}");
    assert_eq!(rules(&main_only(&marked)), ["RUBY-01"]);

    let main = format!("# 第一条\n{body}");
    let supplement = format!("# 附<ruby>則<rt>そく</rt></ruby>\n{body}");
    let r = package(
        "loj/v1alpha4",
        &main,
        &[("s.md", "supplement/s1", &supplement)],
        json!({"supplements": [{"key": "s1", "title": "附則"}]}),
    );
    assert!(rules(&r).contains(&"HEAD-03"), "{:?}", rules(&r));
    assert!(!rules(&r).iter().any(|r| ["RUBY-01", "HEAD-01"].contains(r)));

    // The title of an appendix, also when the manifest repeats the tag.
    let title = format!("別記{RUBY}");
    let r = package(
        "loj/v1alpha4",
        &main,
        &[(
            "a.md",
            "appendix/a",
            &format!("# {title}\n旗\n\n## {RUBY}\n"),
        )],
        json!({"appendices": [{"key": "a", "title": title}]}),
    );
    assert_eq!(rules(&r), ["RUBY-01"]);
    // A later heading is text of the appendix.
    let r = package(
        "loj/v1alpha4",
        &main,
        &[("a.md", "appendix/a", &format!("# 別記\n旗\n\n## {RUBY}\n"))],
        json!({"appendices": [{"key": "a", "title": "別記"}]}),
    );
    assert_eq!(
        node(&r, "synthetic/appendix/a"),
        ("旗\n\n## 竿\n".into(), vec![zao(6)])
    );
}

#[test]
fn earlier_versions_keep_the_tags_as_text() {
    let body = format!("旗{RUBY}と<rp>");
    for version in ["loj/v1alpha2", "loj/v1alpha3"] {
        let r = package(version, &paragraph("", &body), &[], json!({}));
        assert_eq!(rules(&r).iter().filter(|r| **r != "VAL-01").count(), 0);
        assert_eq!(node(&r, P1), (format!("{body}\n"), vec![]), "{version}");
    }
}

const FILES: &str = "versions/6w3k9q2p";

/// The report on coll-024 with another paragraph: its body, its
/// transcription, and the glyph notes on it.
fn collate(body: &str, transcription: Value, notes: &[Value]) -> Report {
    let dir = Scratch::new();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../vendor/loj-spec/conformance/loj-collation/v1alpha1/valid/coll-024/repo");
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    let json = |name: &str| serde_json::from_str::<Value>(&read(name)).unwrap();
    // A second source, for a character read outside the promulgated text.
    let other = "雲の資料";
    let digest = format!("{:x}", Sha256::digest(other));
    let mut history = json("history.yaml");
    history["sources"].as_array_mut().unwrap().push(json!({
        "id": "second", "title": "架空資料second", "kind": "book",
        "glyphPreservation": "preserved",
        "artifacts": [{"digest": format!("sha256:{digest}"),
            "mediaType": "application/octet-stream", "size": other.len(), "part": "一頁"}]}));
    dir.write(&format!("artifacts/{digest}.bin"), other);
    let first = "artifacts/96e689146a7c03975181cf1adf4097d1d2e6e68d154ffd498c0193a32097218d.bin";
    dir.write(first, std::fs::read(root.join(first)).unwrap());
    dir.write(
        &format!("{FILES}/law.yaml"),
        read(&format!("{FILES}/law.yaml")),
    );
    dir.write(&format!("{FILES}/main.md"), paragraph("", body));
    let mut collation = json(&format!("{FILES}/collation.yaml"));
    collation["entries"][2]["transcription"] = transcription;
    dir.write(&format!("{FILES}/collation.yaml"), collation.to_string());
    if !notes.is_empty() {
        let evidence = |source: &str, digest: &Value, role: &str| json!({"source": source, "locator": "一頁", "artifacts": [digest], "role": role});
        let notes: Vec<_> = notes
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let mut note = json!({"id": format!("g{i}"),
                    "node": "8ab2m4d9cd/main/article/1/paragraph/1",
                    "kind": "illegible", "basis": "otherSource",
                    "verification": {"state": "confirmed"},
                    "evidence": [
                        evidence("primary", &history["sources"][0]["artifacts"][0]["digest"], "illegible"),
                        evidence("second", &history["sources"][1]["artifacts"][0]["digest"], "readable"),
                    ]});
                for (k, v) in n.as_object().unwrap() {
                    note[k] = v.clone();
                }
                // `null` stands for a field the note does not have.
                note.as_object_mut().unwrap().retain(|_, v| !v.is_null());
                note
            })
            .collect();
        history["revisions"][0]["text"]["glyphNotes"] = json!(format!("{FILES}/glyphs.yaml"));
        let doc =
            json!({"schemaVersion": "loj-glyphs/v1alpha3", "revision": "6w3k9q2p", "notes": notes});
        dir.write(&format!("{FILES}/glyphs.yaml"), doc.to_string());
    }
    dir.write("history.yaml", history.to_string());
    run_with_space(
        &Input::Repository(dir.0.clone()),
        &[Check::SOURCE_MATCH],
        None,
    )
}

/// The result of the paragraph, with its reason, and each difference as
/// `[field, kind, offset, length, recorded, transcription]`.
fn outcome(r: &Report) -> (String, Vec<Value>) {
    let report = r.to_json();
    let nodes = report["sourceMatch"]["nodes"].as_array().unwrap();
    let node = nodes
        .iter()
        .find(|n| n["node"].as_str().unwrap().ends_with("/paragraph/1"))
        .unwrap();
    let result = node["reason"].as_str().or(node["result"].as_str()).unwrap();
    let differences = r
        .diagnostics
        .iter()
        .map(law_semantic::common::Diagnostic::to_json)
        .filter(|d| d.get("difference").is_some())
        .map(|d| {
            let d = &d["difference"];
            json!([
                d["field"],
                d["kind"],
                d["offset"],
                d["length"],
                d["recorded"],
                d["transcription"]
            ])
        })
        .collect();
    (result.to_owned(), differences)
}

fn transcription(text: &str, rubies: &[(u64, &str, &str)]) -> Value {
    let mut t = json!({"display": "", "text": text});
    if !rubies.is_empty() {
        t["rubies"] = rubies
            .iter()
            .map(|(o, b, r)| json!({"offset": o, "base": b, "text": r}))
            .collect();
    }
    t
}

fn compared(body: &str, text: &str, rubies: &[(u64, &str, &str)]) -> (String, Vec<Value>) {
    outcome(&collate(body, transcription(text, rubies), &[]))
}

#[test]
fn each_transcribed_ruby_is_paired_once() {
    let body = format!("旗{RUBY}側");
    let ruby = (1, "竿", "ざお");
    assert_eq!(
        compared(&body, "旗竿側\n", &[ruby]),
        ("match".into(), vec![])
    );
    // The first of two at one place is paired, the other is left.
    assert_eq!(
        compared(&body, "旗竿側\n", &[ruby, ruby]).1,
        [json!(["ruby", "insertion", 1, 1, "", "ざお"])]
    );
    assert_eq!(
        compared(&body, "旗竿側\n", &[(1, "竿", "さお"), ruby]).1,
        [
            json!(["ruby", "replacement", 1, 1, "ざお", "さお"]),
            json!(["ruby", "insertion", 1, 1, "", "ざお"]),
        ]
    );
    // The same ruby on another base is two differences.
    assert_eq!(
        compared(&body, "旗竿側\n", &[(0, "旗竿", "ざお")]).1,
        [
            json!(["ruby", "insertion", 0, 2, "", "ざお"]),
            json!(["ruby", "deletion", 1, 1, "ざお", ""]),
        ]
    );
}

#[test]
fn rubies_are_not_compared_where_the_text_differs() {
    let body = format!("旗{RUBY}側");
    assert_eq!(
        compared(&body, "旗竿\n", &[]),
        (
            "mismatch".into(),
            vec![json!(["text", "deletion", 2, 1, "側", ""])]
        )
    );
    // Nor where it is undetermined: a placeholder without a note.
    let body = format!("〓{RUBY}側");
    assert_eq!(
        compared(&body, "旗竿側\n", &[]),
        ("unsupportedGlyph".into(), vec![])
    );
}

#[test]
fn places_are_compared_after_line_ends_and_supplied_characters() {
    // CRLF in the transcription only.
    let body = format!("旗\n{RUBY}側");
    assert_eq!(
        compared(&body, "旗\r\n竿側\r\n", &[(3, "竿", "ざお")]).0,
        "match"
    );
    assert_eq!(
        compared(&body, "旗\r\n竿側\r\n", &[(2, "竿", "ざお")]).0,
        "mismatch"
    );
    // The transcriber could not read the base; a note supplies it.
    let body = format!("旗{RUBY}側");
    let note = json!({"offset": 1, "recorded": "竿"});
    let t = transcription("旗〓側\n", &[(1, "〓", "ざお")]);
    assert_eq!(
        outcome(&collate(&body, t.clone(), std::slice::from_ref(&note))),
        ("match".into(), vec![])
    );
    assert_eq!(outcome(&collate(&body, t, &[])).0, "mismatch");
}

#[test]
fn glyph_notes_on_a_ruby_support_that_ruby_only() {
    // A placeholder in the ruby: undetermined without its own note.
    let body = "旗<ruby>竿<rt>ざ〓</rt></ruby>側";
    let t = transcription("旗竿側\n", &[(1, "竿", "ざお")]);
    let text_note = json!({"offset": 1, "recorded": "竿"});
    assert_eq!(
        outcome(&collate(body, t, &[text_note])),
        ("unsupportedGlyph".into(), vec![])
    );
    let t = transcription("旗竿側\n", &[(1, "竿", "ざ〓")]);
    let note = json!({"field": "ruby", "ruby": 0, "offset": 1, "recorded": "〓",
        "basis": null,
        "evidence": [{"source": "primary", "locator": "一頁"}]});
    let placeholder = note;
    assert_eq!(
        outcome(&collate(body, t, std::slice::from_ref(&placeholder))).0,
        "match"
    );
    // A character of the ruby that a second source supplies.
    let body = format!("旗{RUBY}側");
    let t = transcription("旗竿側\n", &[(1, "竿", "ざ〓")]);
    let note = |field: Value| {
        let mut n = json!({"offset": 1, "recorded": "お"});
        for (k, v) in field.as_object().unwrap() {
            n[k] = v.clone();
        }
        n
    };
    let ruby = note(json!({"field": "ruby", "ruby": 0}));
    assert_eq!(
        outcome(&collate(&body, t.clone(), &[ruby])),
        ("match".into(), vec![])
    );
    for other in [json!({"field": "ruby", "ruby": 1}), json!({})] {
        assert_eq!(
            outcome(&collate(&body, t.clone(), &[note(other)])).1,
            [json!(["ruby", "replacement", 1, 1, "ざお", "ざ〓"])]
        );
    }
    // And a ruby note does not support the text at the same offset.
    let body = "旗〓<ruby>竿<rt>ざ〓</rt></ruby>側";
    let t = transcription("旗雲竿側\n", &[]);
    assert_eq!(
        outcome(&collate(body, t, &[placeholder])),
        ("unsupportedGlyph".into(), vec![])
    );
}
