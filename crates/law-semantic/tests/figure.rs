//! Boundaries of the figures of loj/v1alpha4 (FIG-01, FIG-02), of the Scopes
//! of `gaps` and `variances` (TYPE-07) and of the collation of figures
//! (SRCM-01, COLL-01) beyond the fixed cases. Every text is synthetic.
#![allow(clippy::unwrap_used)]
use law_semantic::checks::{run_with_space, Input};
use law_semantic::common::{Check, Class, Report, ResultValue};
use law_semantic::v1alpha2::PackageCheck;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "loj-figure-{}-{}",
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

const FIGURE: &str = "<!-- loj:figure number=1 -->\n";

/// The kinds of the content of a node, `text` for its own text.
fn content(r: &PackageCheck, id: &str) -> Vec<String> {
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
    let n = find(&ast["root"], id).unwrap_or_else(|| panic!("{id}"));
    n["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["kind"].as_str().unwrap_or("text").to_owned())
        .collect()
}

fn with_appendix(texts: &[&str]) -> PackageCheck {
    let main = paragraph("", "別記のとおりとする。");
    let names = ["a1.md", "a2.md", "a3.md"];
    let others: Vec<_> = names
        .into_iter()
        .zip(texts)
        .map(|(name, text)| (name, "appendix/figure", *text))
        .collect();
    package(
        "loj/v1alpha4",
        &main,
        &others,
        json!({"appendices": [{"key": "figure", "title": "別記"}]}),
    )
}

#[test]
fn a_figure_splits_the_text_and_stands_beside_other_children() {
    let text = paragraph(
        "",
        "😀雲旗\n<!-- loj:figure number=1 -->\n中\n<!-- loj:list number=1 -->\n白\n<!-- loj:end-list -->\n\
         <!-- loj:figure number=2 -->\n<!-- loj:table number=1 -->\n<!-- loj:row key=a001 -->\n\
         <!-- loj:cell -->\n縦\n<!-- loj:end-cell -->\n<!-- loj:end-row -->\n<!-- loj:end-table -->\n\
         <!-- loj:figure number=3 -->",
    )
    .replace('\n', "\r\n");
    let r = main_only(&text);
    assert!(rules(&r).is_empty(), "{:?}", r.report.diagnostics);
    let p = "synthetic/main/article/1/paragraph/1";
    assert_eq!(
        content(&r, p),
        ["text", "Figure", "text", "List", "Figure", "Table", "Figure"]
    );
    let ast = r.ast.as_ref().unwrap().to_string();
    let node: Value = json!({"kind": "Figure", "id": format!("{p}/figure/2"),
        "number": "2", "display": "", "content": []});
    assert!(ast.contains(&node.to_string()), "{ast}");
}

#[test]
fn figures_open_and_close_an_appendix() {
    let last = "<!-- loj:figure number=2 -->";
    let id = "synthetic/appendix/figure";
    let r = with_appendix(&[&format!("# 別記\n{FIGURE}題\n{last}")]);
    assert!(rules(&r).is_empty(), "{:?}", r.report.diagnostics);
    assert_eq!(content(&r, id), ["Figure", "text", "Figure"]);
    // Files with a figure alone.
    let r = with_appendix(&["# 別記\n", FIGURE, last]);
    assert!(rules(&r).is_empty(), "{:?}", r.report.diagnostics);
    assert_eq!(content(&r, id), ["Figure", "Figure"]);
    // A figure does not make the appendix a structured one: a GFM table is
    // still text.
    let r = with_appendix(&[&format!("# 別記\n{FIGURE}\n| a |\n|---|\n| b |\n")]);
    assert!(rules(&r).is_empty(), "{:?}", r.report.diagnostics);
    // The appendix heading is still required first.
    let r = with_appendix(&[FIGURE]);
    assert!(rules(&r).contains(&"HEAD-03"), "{:?}", rules(&r));
}

#[test]
fn a_figure_anywhere_in_an_amendment_content_is_a_parent_error() {
    let direct = format!("旗\n{FIGURE}");
    let subitem = format!(
        "<!-- loj:item number=1 -->\n一　雲\n<!-- loj:subitem level=1 number=1 -->\nイ　旗\n\
         {FIGURE}<!-- loj:end-subitem -->\n<!-- loj:end-item -->\n"
    );
    let article = format!(
        "# 第二条\n<!-- loj:paragraph number=1 -->\n旗\n{FIGURE}<!-- loj:end-paragraph -->\n"
    );
    for inner in [direct, subitem, article] {
        let text = paragraph(
            "",
            &format!(
                "次のように改正する。\n<!-- loj:amendment number=1 -->\n次のように改める。\n\
                 <!-- loj:amendment-content -->\n{inner}<!-- loj:end-amendment-content -->\n\
                 <!-- loj:end-amendment -->\n{FIGURE}"
            ),
        );
        // The figure after the amendment is one of the paragraph again.
        assert_eq!(
            errors(&main_only(&text), &text),
            [("DIR-02".to_owned(), FIGURE)],
            "{inner}"
        );
    }
}

#[test]
fn numbers_are_one_to_n_and_each_wrong_figure_is_reported_once() {
    let check = |numbers: &[&str]| {
        let body: String = numbers
            .iter()
            .map(|n| format!("図\n<!-- loj:figure number={n} -->\n"))
            .collect();
        let text = paragraph("", &body);
        errors(&main_only(&text), &text)
            .into_iter()
            .filter(|(rule, _)| rule != "AST-02")
            .map(|(rule, at)| (rule, at.trim_end().to_owned()))
            .collect::<Vec<_>>()
    };
    let fig = |n: &str| {
        (
            "FIG-01".to_owned(),
            format!("<!-- loj:figure number={n} -->"),
        )
    };
    assert_eq!(check(&["1", "2", "3"]), []);
    assert_eq!(check(&["1", "1"]), [fig("1")]);
    assert_eq!(check(&["1", "1-2"]), [fig("1-2")]);
    assert_eq!(check(&["2"]), [fig("2")]);
    // The first is out of order, the second repeats it.
    assert_eq!(check(&["2", "2"]).len(), 2);
}

#[test]
fn figures_are_unknown_markers_before_v1alpha4() {
    for version in ["loj/v1alpha2", "loj/v1alpha3"] {
        let r = package(
            version,
            &paragraph("", &format!("旗\n{FIGURE}")),
            &[],
            json!({}),
        );
        assert!(rules(&r).contains(&"DIR-01"), "{version}: {:?}", rules(&r));
        assert!(!rules(&r).contains(&"FIG-01"));
    }
}

#[test]
fn references_cannot_name_a_figure() {
    for target in ["main/article/1/paragraph/1/figure/1", "appendix/a/figure/1"] {
        let r = main_only(&paragraph("", &format!("[図](lojref:{target})\n{FIGURE}")));
        assert_eq!(rules(&r), ["REF-02"], "{target}");
        let link = format!("[図](lojxref:7qx2m4d9ab#{target})\n{FIGURE}");
        assert_eq!(
            rules(&main_only(&paragraph("", &link))).len(),
            1,
            "{target}"
        );
    }
}

const FILES: &str = "versions/6w3k9q2p";
const LAW: &str = "8ab2m4d9cd/main/article/1";

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The report on a collation case after `edit` changed its history and its
/// collation record.
fn repository(case: &str, checks: &[Check], edit: impl Fn(&mut Value, &mut Value)) -> Report {
    let dir = Scratch::new();
    copy(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/loj-spec/conformance/loj-collation/v1alpha1/valid")
            .join(case)
            .join("repo"),
        &dir.0,
    );
    let read = |name: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(dir.0.join(name)).unwrap()).unwrap()
    };
    let record = format!("{FILES}/collation.yaml");
    let (mut history, mut collation) = (read("history.yaml"), read(&record));
    edit(&mut history, &mut collation);
    dir.write("history.yaml", history.to_string());
    dir.write(&record, collation.to_string());
    run_with_space(&Input::Repository(dir.0.clone()), checks, None)
}

/// The TYPE-07 findings, as `(class, pointer)`.
fn scopes(edit: impl Fn(&mut Value)) -> (ResultValue, Vec<(Class, String)>) {
    let r = repository("coll-030", &[Check::EVIDENCE], |h, _| {
        edit(&mut h["revisions"][0]["text"]);
    });
    let found = r
        .diagnostics
        .iter()
        .filter(|d| d.rule == "TYPE-07")
        .map(|d| {
            assert_eq!(d.schema_version, "common/v1alpha3");
            let pointer = d.location.as_ref().unwrap()["pointer"].as_str().unwrap();
            (d.class, pointer.to_owned())
        })
        .collect();
    (r.result(Check::EVIDENCE).unwrap(), found)
}

fn gap(text: &str, node: &str) -> impl Fn(&mut Value) {
    let scope = json!([{"text": text, "nodes": [format!("{LAW}{node}")]}]);
    move |t| t["gaps"] = scope.clone()
}

#[test]
fn gaps_are_aligned_and_may_name_the_place_of_a_figure() {
    let figure = "/paragraph/1/figure/1";
    let at = || "/revisions/0/text/gaps/0".to_owned();
    for text in ["第一条第一項", "第一条", "第一項"] {
        assert_eq!(
            scopes(gap(text, figure)),
            (ResultValue::Pass, vec![]),
            "{text}"
        );
    }
    let fail = (ResultValue::Fail, vec![(Class::Error, at())]);
    // Not the figure of another provision, nor a node that is not a figure.
    assert_eq!(scopes(gap("第二条", figure)), fail);
    assert_eq!(scopes(gap("第一条", "/paragraph/1")), fail);
    assert_eq!(scopes(gap("第一条第一項", "/paragraph/1/figure/2")), fail);
    // Named by content.
    assert_eq!(
        scopes(gap("二　楽曲", figure)),
        (ResultValue::Incomplete, vec![(Class::Undetermined, at())])
    );
    // Without nodes there is nothing to compare.
    assert_eq!(
        scopes(|t| t["gaps"] = json!([{"text": "第九条"}])),
        (ResultValue::Pass, vec![])
    );
}

#[test]
fn variances_are_aligned_without_the_rule_of_gaps() {
    let variance = |text: &str, node: &str| {
        let v = json!([{"scope": {"text": text, "nodes": [format!("{LAW}{node}")]},
            "readings": [
                {"source": "primary", "locator": "一頁", "raw": "雲"},
                {"source": "primary", "locator": "一頁", "raw": "旗"}],
            "verification": {"state": "disputed"}}]);
        scopes(move |t| t["variances"] = v.clone())
    };
    assert_eq!(
        variance("第一条第一項", "/paragraph/1"),
        (ResultValue::Pass, vec![])
    );
    let fail = (
        ResultValue::Fail,
        vec![(
            Class::Error,
            "/revisions/0/text/variances/0/scope".to_owned(),
        )],
    );
    assert_eq!(variance("第一条第一項", "/paragraph/1/figure/1"), fail);
    assert_eq!(variance("第一条第二項", "/paragraph/2"), fail);
}

/// The result of the figure, the category, and the rules of the errors.
fn collated(edit: impl Fn(&mut Value, &mut Value)) -> (String, ResultValue, Vec<String>) {
    let r = repository("coll-027", &[Check::SOURCE_MATCH], edit);
    let json = r.to_json();
    let node = json["sourceMatch"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["node"].as_str().unwrap().ends_with("/figure/1"))
        .unwrap()
        .clone();
    let errors = r
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.rule.clone())
        .collect();
    let result = node["reason"].as_str().or(node["result"].as_str()).unwrap();
    (
        result.to_owned(),
        r.result(Check::SOURCE_MATCH).unwrap(),
        errors,
    )
}

#[test]
fn a_figure_is_judged_by_its_verification_whatever_is_transcribed() {
    let coll = || vec!["COLL-01".to_owned()];
    for text in ["", "図の中の字"] {
        let transcription = json!({"display": "", "text": text});
        assert_eq!(
            collated(|_, c| c["entries"][3]["transcription"] = transcription.clone()),
            ("confirmed".into(), ResultValue::Fail, coll())
        );
        assert_eq!(
            collated(|_, c| {
                c["entries"][3]["transcription"] = transcription.clone();
                c["entries"][3]["verification"] = json!({"state": "unverified"});
            }),
            ("unverified".into(), ResultValue::Fail, coll())
        );
    }
    // Two entries with a transcription: one error for it, one for the repeat.
    let (result, _, errors) = collated(|_, c| {
        c["entries"][3]["transcription"] = json!({"display": "", "text": ""});
        let again = c["entries"][3].clone();
        c["entries"].as_array_mut().unwrap().push(again);
    });
    assert_eq!(result, "duplicateEntry");
    assert_eq!(errors, ["COLL-01", "COLL-01"]);
}

#[test]
fn a_figure_needs_its_artifact_and_an_undisputed_text() {
    assert_eq!(
        collated(|_, c| {
            let evidence = c["entries"][3]["evidence"][0].as_object_mut().unwrap();
            evidence.remove("artifacts");
        }),
        ("unfixed".into(), ResultValue::Incomplete, vec![])
    );
    assert_eq!(
        collated(|h, _| {
            h["revisions"][0]["text"]["variances"] = json!([{
                "scope": {"text": "図", "nodes": [format!("{LAW}/paragraph/1/figure/1")]},
                "readings": [
                    {"source": "primary", "locator": "一頁", "raw": "雲"},
                    {"source": "primary", "locator": "一頁", "raw": "旗"}],
                "verification": {"state": "disputed"}}]);
        }),
        ("variance".into(), ResultValue::Incomplete, vec![])
    );
}
