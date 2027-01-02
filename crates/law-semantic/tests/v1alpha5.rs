//! Boundaries of loj/v1alpha5 (DISP-02, HEAD-06), common/v1alpha4 (TIME-08,
//! TYPE-07, CHG-09) and loj-history/v1alpha3 (HIST-05, HIST-07) beyond the fixed cases.
//! Every text is synthetic.
#![allow(clippy::unwrap_used)]
use law_semantic::checks::{run_with_space, Input};
use law_semantic::common::{Check, Class, Report, ResultValue};
use law_semantic::v1alpha2::PackageCheck;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const V4: &str = "loj/v1alpha4";
const V5: &str = "loj/v1alpha5";

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "loj-v1alpha5-{}-{}",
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

fn package(version: &str, main: &str) -> PackageCheck {
    let dir = Scratch::new();
    write_package(&dir, "", version, main);
    law_semantic::v1alpha2::check(&dir.0, &[Check::L0, Check::L1, Check::L2])
}

fn write_package(dir: &Scratch, at: &str, version: &str, main: &str) {
    let law = json!({"schemaVersion": version,
        "documents": [{"path": "main.md", "parent": "main"}],
        "law": {"id": RECORD, "title": "Synthetic law", "type": "act", "number": null,
            "promulgatedAt": null, "language": "ja"}});
    dir.write(&format!("{at}law.yaml"), law.to_string());
    dir.write(&format!("{at}main.md"), main);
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

fn node(r: &PackageCheck, id: &str) -> Value {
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
    find(&ast["root"], &format!("{RECORD}/{id}"))
        .unwrap_or_else(|| panic!("{id} in {ast}"))
        .clone()
}

fn items(body: &str) -> String {
    format!("# 第一条\n<!-- loj:paragraph number=1 -->\n本文。\n{body}<!-- loj:end-paragraph -->\n")
}

fn item(attributes: &str, text: &str) -> String {
    format!("<!-- loj:item {attributes} -->\n{text}\n<!-- loj:end-item -->\n")
}

/// DISP-02: the one line of a deleted item is its display and `削除`.
#[test]
fn a_deleted_item_holds_its_display_and_the_word_only() {
    for (attributes, text, display) in [
        ("number=3 status=deleted", "三　削除", "三"),
        ("number=3 status=deleted", "三 \u{3000} 削除", "三"),
        ("number=3-2 status=deleted", "三の二　削除", "三の二"),
        ("number=1 status=deleted display-length=1", "一削除", "一"),
        ("number=3 status=deleted", "\n三　削除\n\n\u{3000}", "三"),
    ] {
        let r = package(V5, &items(&item(attributes, text)));
        assert_eq!(rules(&r), [""; 0], "{text:?}");
        let number = attributes[7..].split(' ').next().unwrap();
        let n = node(&r, &format!("main/article/1/paragraph/1/item/{number}"));
        assert_eq!(n["status"], "deleted", "{text:?}");
        assert_eq!(n["display"], display, "{text:?}");
        assert_eq!(n["content"], json!([]), "{text:?}");
    }
    for text in [
        "三　削除。",
        "三　削除 ",
        "三　刪除",
        "三　",
        "三",
        "三　削除\n後の行。",
        "三　<ruby>削<rt>さく</rt></ruby>除",
        "三　[削除](lojref:main/article/1)",
    ] {
        let source = items(&item("number=3 status=deleted", text));
        let r = package(V5, &source);
        let found = errors(&r, &source);
        assert_eq!(found.len(), 1, "{text:?}: {found:?}");
        assert_eq!(found[0].0, "DISP-02", "{text:?}");
    }
    // The number is still compared with the display under DISP-01.
    let r = package(V5, &items(&item("number=3 status=deleted", "四　削除")));
    assert_eq!(rules(&r), ["DISP-01"]);
    // The word alone is no declaration: the item has that text.
    let r = package(V5, &items(&item("number=3", "三　削除")));
    assert_eq!(rules(&r), [""; 0]);
    let n = node(&r, "main/article/1/paragraph/1/item/3");
    assert!(n.get("status").is_none());
    assert_ne!(n["content"], json!([]));
}

/// DISP-02 is a rule of loj/v1alpha5: the attribute and the ranges are
/// unknown to every earlier version.
#[test]
fn deleted_items_and_ranges_are_unknown_before_v1alpha5() {
    for (attributes, text) in [
        ("number=3 status=deleted", "三　削除"),
        ("number=3:4 status=deleted", "三及び四　削除"),
    ] {
        let source = items(&item(attributes, text));
        assert_eq!(rules(&package(V5, &source)), [""; 0]);
        for version in ["loj/v1alpha2", "loj/v1alpha3", V4] {
            assert_eq!(rules(&package(version, &source))[0], "DIR-01", "{version}");
        }
    }
    let source = "<!-- loj:heading kind=part numbering=none -->\n# 總則\n#### 第一條\n<!-- loj:paragraph number=1 -->\n本文。\n<!-- loj:end-paragraph -->\n# 第一編　架空\n#### 第二條\n<!-- loj:paragraph number=1 -->\n本文。\n<!-- loj:end-paragraph -->\n";
    assert_eq!(rules(&package(V5, source)), [""; 0]);
    assert!(rules(&package(V4, source)).contains(&"DIR-01"));
}

/// DISP-02: the display of a range is its two numbers and the word between.
#[test]
fn a_range_of_deleted_items_is_read_from_its_display() {
    let range = |number: &str, text: &str| {
        package(
            V5,
            &items(&item(&format!("number={number} status=deleted"), text)),
        )
    };
    for (number, text) in [
        ("19:20", "十九及び二十　削除"),
        ("19:20", "十九及ヒ二十　削除"),
        ("4:7", "四乃至七　削除"),
        ("4:7", "四から七まで　削除"),
        ("2-2:2-4", "二の二から二の四まで　削除"),
        ("4:7", "4から7まで　削除"),
    ] {
        let r = range(number, text);
        assert_eq!(rules(&r), [""; 0], "{text}");
        let n = node(&r, &format!("main/article/1/paragraph/1/item/{number}"));
        assert_eq!(n["number"], number);
        assert_eq!(n["display"], text.trim_end_matches("　削除"));
    }
    for (number, text) in [
        ("4:7", "四から七　削除"),
        ("4:7", "四及び七まで　削除"),
        ("4:7", "四 及び 七　削除"),
        ("4:7", "四及び7　削除"),
        ("4:7", "第四及び第七　削除"),
        ("4:7", "四、五及び七　削除"),
        ("4:7", "四　削除"),
        ("4:4", "四及び四　削除"),
        ("7:4", "七及び四　削除"),
    ] {
        assert_eq!(rules(&range(number, text)), ["DISP-02"], "{number} {text}");
    }
    // Ranges are written on deleted items only, and have two whole numbers.
    for source in [
        items(&item("number=4:7", "四及び七　削除")),
        items(&item("number=4: status=deleted", "四及び七　削除")),
        items(&item("number=4:5:6 status=deleted", "四及び七　削除")),
        items(&item("number=0:5 status=deleted", "四及び七　削除")),
        "# 第一条\n<!-- loj:paragraph number=2:3 status=deleted -->\n２及び３　削除\n<!-- loj:end-paragraph -->\n".into(),
    ] {
        assert_eq!(rules(&package(V5, &source))[0], "DIR-01", "{source}");
    }
}

/// DIR-02: a range holds every number in it, in either order of the items.
#[test]
fn numbers_in_a_deleted_range_are_not_used_again() {
    let range = |number: &str, text: &str| item(&format!("number={number} status=deleted"), text);
    let four_to_seven = range("4:7", "四から七まで　削除");
    for (other, repeated) in [
        (item("number=3", "三　本文。"), false),
        (item("number=4", "四　本文。"), true),
        (item("number=5-2", "五の二　本文。"), true),
        (item("number=7", "七　本文。"), true),
        (item("number=7-2", "七の二　本文。"), false),
        (range("7:9", "七から九まで　削除"), true),
        (range("8:9", "八及び九　削除"), false),
        (range("2:3", "二及び三　削除"), false),
    ] {
        for body in [
            format!("{four_to_seven}{other}"),
            format!("{other}{four_to_seven}"),
        ] {
            let source = items(&body);
            let r = package(V5, &source);
            let expected: &[&str] = if repeated { &["DIR-02"] } else { &[] };
            assert_eq!(rules(&r), expected, "{body}");
            if repeated {
                // It is reported at the later of the two in the text.
                let d = &r.report.diagnostics[0];
                let at = d.location.as_ref().unwrap()["start"].as_u64().unwrap();
                let second = source.rfind("<!-- loj:item").unwrap();
                assert_eq!(at, second as u64, "{body}");
            }
        }
    }
}

const PART: &str = "# 第一編　架空\n";
const UNNUMBERED: &str = "<!-- loj:heading kind=part numbering=none -->\n# 總則\n";

/// HEAD-06: an unnumbered division goes with the numbered ones beside it.
#[test]
fn an_unnumbered_division_follows_the_kind_of_the_next_numbered_one() {
    let article = |n: &str| {
        format!("#### {n}\n<!-- loj:paragraph number=1 -->\n本文。\n<!-- loj:end-paragraph -->\n")
    };
    let (one, two) = (article("第一條"), article("第二條"));
    // Before the numbered ones, and after the last of them.
    for source in [
        format!("{UNNUMBERED}{one}{PART}{two}"),
        format!("{PART}{one}{UNNUMBERED}{two}"),
    ] {
        let r = package(V5, &source);
        assert_eq!(rules(&r), [""; 0], "{source}");
        let n = node(&r, "main/part/unnumbered");
        assert_eq!(n["number"], Value::Null);
        assert_eq!(n["display"], "總則");
    }
    // No numbered division beside it, or one of another kind next.
    for source in [
        format!("{UNNUMBERED}{one}"),
        format!("{UNNUMBERED}{one}# 第一章　架空\n{two}"),
    ] {
        assert_eq!(rules(&package(V5, &source)), ["HEAD-06"], "{source}");
    }
    // A label that has a form of a division, an article, a range or a supplement.
    for label in ["第二編　總則", "第一條", "第二條及ヒ第三條", "附則"] {
        let source = format!("{}{one}{PART}{two}", UNNUMBERED.replace("總則", label));
        assert!(
            rules(&package(V5, &source)).contains(&"HEAD-06"),
            "{label}: {:?}",
            package(V5, &source).report.diagnostics
        );
    }
    // A heading of an unknown number is not reported again for its place.
    let undecided = UNNUMBERED.replace("numbering=none", "number=1 numbering=none");
    let source = format!("{undecided}{one}{PART}{two}");
    assert_eq!(rules(&package(V5, &source)), ["DIR-01"]);
}

const RECORD: &str = "8ab2m4d9cd";
const REVISION: &str = "c4f7h2k9";
const FIRST: &str = "b3e6g9k2";

fn evidence() -> Value {
    json!([{"source": "src", "locator": "附則"}])
}
fn verification() -> Value {
    json!({"state": "unverified", "reason": "架空の資料"})
}
fn day(value: &str) -> Value {
    json!({"state": "date", "precision": "day", "value": value, "raw": value,
        "evidence": evidence(), "verification": verification()})
}
fn earlier(time: &Value) -> Value {
    json!({"time": time, "changedBy": {"record": {"id": "3kq7w2x9pd"}, "evidence": evidence()}})
}

/// A history manifest of an enactment and one revision amending it, without text.
fn history(version: &str) -> Value {
    json!({
        "schemaVersion": version,
        "record": {"id": RECORD},
        "sources": [{"id": "src", "kind": "other", "title": "架空の資料"}],
        "relations": [{"id": "rel", "type": "amends", "from": {"id": "9bc3n5e0df"},
            "promulgated": day("2101-01-01"),
            "items": [{"id": "i1", "scope": {"text": "第一条"}, "effective": day("2102-04-01"),
                "evidence": evidence(), "verification": verification()}],
            "status": "active", "evidence": evidence(), "verification": verification()}],
        "revisions": [
            {"id": FIRST, "origin": "enactment", "effective": day("2100-04-01"),
                "applicability": {"state": "unsurveyed"}, "text": {"status": "absent"},
                "status": "active"},
            {"id": REVISION, "basedOn": FIRST, "basis": [{"relation": "rel", "items": ["i1"]}],
                "effective": day("2102-04-01"), "applicability": {"state": "unsurveyed"},
                "text": {"status": "absent"}, "status": "active"}],
        "coverage": {"state": "unconfirmed"}
    })
}

fn run(dir: &Scratch, checks: &[Check]) -> Report {
    run_with_space(&Input::Repository(dir.0.clone()), checks, Some("loj"))
}

/// The errors of the history structure, as `(rule, version, pointer)`.
fn structure(h: &Value) -> Vec<(String, String, String)> {
    let dir = Scratch::new();
    dir.write("history.yaml", h.to_string());
    let r = run(&dir, &[Check::HISTORY_STRUCTURE]);
    let found: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| {
            let pointer = d.location.as_ref().unwrap()["pointer"].as_str().unwrap();
            (d.rule.clone(), d.schema_version.clone(), pointer.to_owned())
        })
        .collect();
    let expected = if found.is_empty() {
        ResultValue::Pass
    } else {
        ResultValue::Fail
    };
    assert_eq!(
        r.result(Check::HISTORY_STRUCTURE),
        Some(expected),
        "{found:?}"
    );
    found
}

fn structure_rules(h: &Value) -> Vec<String> {
    let mut rules: Vec<String> = structure(h).into_iter().map(|(rule, ..)| rule).collect();
    rules.sort();
    rules.dedup();
    rules
}

const H3: &str = "loj-history/v1alpha3";

/// TIME-08: where earlier terms may be and their shape.
#[test]
fn earlier_terms_have_their_own_rule() {
    assert!(structure(&history(H3)).is_empty());
    let with = |pointer: &str, terms: Value| {
        let mut h = history(H3);
        h.pointer_mut(pointer).unwrap()["previousTerms"] = terms;
        h
    };
    let origin = "/revisions/0/effective";
    let item = "/relations/0/items/0/effective";
    let good = earlier(&day("2099-04-01"));
    let pending = earlier(&json!({"state": "unknown", "reason": "架空の資料"}));
    for at in [origin, item, "/relations/0/promulgated"] {
        let h = with(at, json!([good.clone(), pending.clone()]));
        assert_eq!(structure(&h), [], "{at}");
    }
    let mut no_time = good.clone();
    no_time.as_object_mut().unwrap().remove("time");
    let mut unknown_field = good.clone();
    unknown_field["note"] = json!("x");
    let mut no_evidence = good.clone();
    no_evidence["changedBy"]
        .as_object_mut()
        .unwrap()
        .remove("evidence");
    for terms in [
        json!([]),
        json!({}),
        json!([no_time]),
        json!([unknown_field]),
        json!([no_evidence]),
        json!([earlier(&json!({"state": "notApplicable", "reason": "x"}))]),
    ] {
        let h = with(origin, terms.clone());
        let found = structure(&h);
        assert!(!found.is_empty(), "{terms}");
        for (rule, version, pointer) in found {
            assert_eq!(rule, "TIME-08", "{terms}");
            assert_eq!(version, "common/v1alpha4", "{terms}");
            assert!(pointer.starts_with("/revisions/0/effective/previousTerms"));
        }
    }
    // The other fields of `time` are those of every TimePoint.
    let mut no_raw = day("2099-04-01");
    no_raw.as_object_mut().unwrap().remove("value");
    let h = with(origin, json!([earlier(&no_raw)]));
    assert_eq!(structure_rules(&h), ["TIME-01"]);
    let h = with(origin, json!([earlier(&day("2099-02-29"))]));
    assert_eq!(
        structure(&h),
        [(
            "TIME-02".into(),
            "common/v1alpha4".into(),
            "/revisions/0/effective/previousTerms/0/time".into()
        )]
    );
    // Neither the `base` of a derived time nor an earlier term has them.
    let mut base = day("2100-03-31");
    base["previousTerms"] = json!([good.clone()]);
    let mut h = history(H3);
    h["revisions"][0]["effective"] = json!({"state": "derived", "value": "2100-04-01",
        "raw": "x", "rule": "x", "calc": {"op": "nextDay"}, "base": base,
        "evidence": evidence(), "verification": verification()});
    assert_eq!(structure_rules(&h), ["TIME-08"]);
    let mut nested = day("2099-04-01");
    nested["previousTerms"] = json!([good.clone()]);
    let h = with(origin, json!([earlier(&nested)]));
    assert_eq!(structure_rules(&h), ["TIME-08"]);
    // The field is unknown to the earlier manifests.
    let mut h = with(origin, json!([good]));
    h["schemaVersion"] = json!("loj-history/v1alpha2");
    assert_eq!(structure_rules(&h), ["TIME-01"]);
}

/// HIST-05: a revision based on a relation has no earlier terms of its own,
/// and no earlier term is compared with other times.
#[test]
fn earlier_terms_are_written_once_and_never_compared() {
    let terms = json!([earlier(&day("2090-04-01"))]);
    let mut h = history(H3);
    h["relations"][0]["items"][0]["effective"]["previousTerms"] = terms.clone();
    assert_eq!(structure(&h), []);
    h["revisions"][1]["effective"]["previousTerms"] = terms.clone();
    assert_eq!(
        structure(&h),
        [(
            "HIST-05".into(),
            H3.into(),
            "/revisions/1/effective/previousTerms".into()
        )]
    );
    // A staged enactment records them itself.
    h["revisions"][1]["basis"] =
        json!([{"enactment": {"scope": {"text": "第一条"}, "evidence": evidence()}}]);
    assert_eq!(structure(&h), []);
}

/// HIST-07: `afterTermination: true` needs a termination.
#[test]
fn conditions_after_the_termination_need_one() {
    let with = |value: Value, termination: Option<Value>| {
        let mut h = history(H3);
        h["revisions"][1]["applicability"] = json!({"state": "recorded", "conditions": [
            {"kind": "transitional", "text": "なお従前の例による。", "scope": {"text": "架空の者"},
                "afterTermination": value, "evidence": evidence(), "verification": verification()}]});
        if let Some(t) = termination {
            h["termination"] = t;
        }
        h
    };
    let ended = json!([{"type": "expired", "effective": day("2110-01-01"),
        "evidence": evidence(), "verification": verification()}]);
    let own = |h: &Value| -> Vec<_> {
        structure(h)
            .into_iter()
            .filter(|(_, _, p)| p.ends_with("afterTermination"))
            .collect()
    };
    let violation = [(
        "HIST-07".to_owned(),
        H3.to_owned(),
        "/revisions/1/applicability/conditions/0/afterTermination".to_owned(),
    )];
    assert_eq!(own(&with(json!(true), None)), violation);
    assert_eq!(own(&with(json!(true), Some(json!([])))), violation);
    assert_eq!(own(&with(json!("true"), Some(ended.clone()))), violation);
    assert_eq!(own(&with(json!(true), Some(ended))), []);
    assert_eq!(own(&with(json!(false), None)), []);
}

/// A repository of one package, whose revision has a gap named by `label`.
fn with_gap(loj: &str, manifest: &str, main: &str, label: &str, node: &str) -> Report {
    let dir = Scratch::new();
    write_package(&dir, &format!("versions/{FIRST}/"), loj, main);
    let mut h = history(manifest);
    h["relations"] = json!([]);
    h["revisions"].as_array_mut().unwrap().truncate(1);
    h["revisions"][0]["text"] = json!({"status": "partial",
        "package": format!("versions/{FIRST}/law.yaml"), "sources": evidence(),
        "glyphCheck": "unverified", "correctionsSurveyed": {"state": "unsurveyed"},
        "gaps": [{"text": label, "nodes": [format!("{RECORD}/{node}")]}]});
    dir.write("history.yaml", h.to_string());
    run(&dir, &[Check::EVIDENCE])
}

fn scope_classes(r: &Report) -> Vec<Class> {
    r.diagnostics
        .iter()
        .filter(|d| d.rule == "TYPE-07")
        .map(|d| {
            assert_eq!(d.schema_version, "common/v1alpha4");
            d.class
        })
        .collect()
}

/// TYPE-07: an item in a range of deleted items is not compared by number.
#[test]
fn an_item_inside_a_deleted_range_is_undetermined() {
    let main = items(&format!(
        "{}{}",
        item("number=1", "一　本文。"),
        item("number=4:7 status=deleted", "四から七まで　削除")
    ));
    let paragraph = "main/article/1/paragraph/1";
    let range = format!("{paragraph}/item/4:7");
    for (label, expected) in [
        ("第一条第一項第一号", &[Class::Error][..]),
        ("第一条第一項第四号", &[Class::Undetermined]),
        ("第一条第一項第五号の二", &[Class::Undetermined]),
        ("第七号", &[Class::Undetermined]),
        ("第一条第一項第四号及び第七号", &[Class::Undetermined]),
        ("第一条第一項第八号", &[Class::Error]),
        ("第一条第二項第五号", &[Class::Error]),
        ("第二条第一項第五号", &[Class::Error]),
    ] {
        let r = with_gap(V5, H3, &main, label, &range);
        assert_eq!(scope_classes(&r), expected, "{label}: {:?}", r.diagnostics);
    }
    let r = with_gap(
        V5,
        H3,
        &main,
        "第一条第一項第一号",
        &format!("{paragraph}/item/1"),
    );
    assert_eq!(scope_classes(&r), []);
}

/// CORE-05: loj-history/v1alpha3 goes with loj/v1alpha4 and v1alpha5, and
/// loj/v1alpha5 with no earlier manifest. The reason of an unlisted
/// combination has the common version its files go with.
#[test]
fn combinations_of_the_new_versions() {
    let main = items("");
    let node = "main/article/1";
    for (loj, manifest, expected) in [
        (V4, H3, ResultValue::Pass),
        (V5, H3, ResultValue::Pass),
        ("loj/v1alpha3", H3, ResultValue::Incomplete),
        (V5, "loj-history/v1alpha2", ResultValue::Incomplete),
        (V5, "loj-history/v1alpha1", ResultValue::Incomplete),
    ] {
        let r = with_gap(loj, manifest, &main, "第一条", node);
        assert_eq!(
            r.result(Check::EVIDENCE),
            Some(expected),
            "{loj} {manifest}: {:?}",
            r.diagnostics
        );
        if expected == ResultValue::Incomplete {
            let d = r.diagnostics.iter().find(|d| d.rule == "CORE-05").unwrap();
            assert_eq!(d.schema_version, "common/v1alpha4", "{loj} {manifest}");
        }
    }
}

/// VAL-04: the version of a package whose own one cannot be read is the
/// newest of the combinations that the rest of the Record leaves.
#[test]
fn an_unreadable_package_is_reported_with_the_version_of_its_record() {
    for (manifest, expected) in [(H3, V5), ("loj-history/v1alpha2", V4)] {
        let dir = Scratch::new();
        write_package(&dir, &format!("versions/{FIRST}/"), "loj/v9", &items(""));
        let mut h = history(manifest);
        h["revisions"][0]["text"] = json!({"status": "complete"});
        dir.write("history.yaml", h.to_string());
        let r = run(&dir, &[Check::L1]);
        assert_eq!(r.result(Check::L1), Some(ResultValue::Incomplete));
        let versions: Vec<_> = r
            .diagnostics
            .iter()
            .map(|d| (d.rule.as_str(), d.schema_version.as_str()))
            .collect();
        assert_eq!(versions, [("BASIC-01", expected)], "{manifest}");
    }
}

fn vendored(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vendor/loj-spec")
        .join(path)
}

/// XREF-01 (TIME-08, TYPE-01): the law that replaced an earlier term is
/// looked up in the registry as `determinedBy` is: never a violation.
#[test]
fn the_law_that_replaced_an_earlier_term_is_looked_up() {
    let dir = Scratch::new();
    let mut h = history(H3);
    h["relations"] = json!([]);
    h["revisions"].as_array_mut().unwrap().truncate(1);
    h["revisions"][0]["effective"]["previousTerms"] = json!([earlier(&day("2099-04-01"))]);
    dir.write("history.yaml", h.to_string());
    let registry = vendored("conformance/common/v1alpha4/valid/common-005/registry");
    let r = run_with_space(
        &Input::Records {
            registry,
            repositories: vec![dir.0.clone()],
        },
        &[Check::RELATION_RESOLUTION],
        Some("loj"),
    );
    let targets: Vec<_> = r
        .references
        .iter()
        .map(|r| r["target"].as_str().unwrap().to_owned())
        .collect();
    assert!(
        targets.contains(&"loj:loj/3kq7w2x9pd".to_owned()),
        "{targets:?}"
    );
    assert!(r.diagnostics.iter().all(|d| !d.is_error()));
    assert!(r.diagnostics.iter().any(|d| d.rule == "XREF-01"
        && d.schema_version == "common/v1alpha4"
        && d.location.as_ref().unwrap()["pointer"]
            == "/revisions/0/effective/previousTerms/0/changedBy/record"));
}
