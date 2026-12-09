use super::*;
use crate::common::Class::{Error, Undetermined};

/// The node IDs of a synthetic version.
const IDS: &[&str] = &[
    "law/main",
    "law/main/part/1",
    "law/main/part/1/chapter/2",
    "law/main/part/1/chapter/2/section/1",
    "law/main/article/1",
    "law/main/article/1/paragraph/1",
    "law/main/article/2",
    "law/main/article/3",
    "law/main/article/3/paragraph/1",
    "law/main/article/3/paragraph/2",
    "law/main/article/3/paragraph/2/item/1",
    "law/main/article/3/paragraph/2/item/1/subitem/1/1",
    "law/main/article/3/paragraph/2/item/1/subitem/1/2",
    "law/main/article/3/paragraph/2/item/1/subitem/1/2/subitem/2/1",
    "law/main/article/3/paragraph/3",
    "law/main/article/3-2",
    "law/main/article/4",
    "law/main/article/5:6",
    "law/supplement/original",
    "law/supplement/original/article/1",
    "law/supplement/original/article/2",
    "law/supplement/original/article/3",
    "law/supplement/amend-1",
    "law/supplement/amend-1/paragraph/1",
    "law/supplement/amend-1/paragraph/2",
    "law/appendix/table-1",
    "law/appendix/table-1/table/1",
    "law/appendix/table-1/table/1/row/b6gr",
    "law/appendix/table-2",
    "law/appendix/form",
];

/// The `display` of the appended materials: their declared titles.
fn display(id: &str) -> &'static str {
    match id {
        "law/appendix/table-1" => "別表第一（第三条関係）",
        "law/appendix/table-2" => "別表第二",
        "law/appendix/form" => "様式第一",
        _ => "",
    }
}

fn check(label: &str, nodes: &[&str]) -> Option<Class> {
    let nodes: Vec<String> = nodes.iter().map(|n| format!("law/main/{n}")).collect();
    check_ids(label, &nodes.iter().map(String::as_str).collect::<Vec<_>>())
}

fn check_ids(label: &str, nodes: &[&str]) -> Option<Class> {
    for n in nodes {
        assert!(IDS.contains(n), "{n} is not a node of the fixture");
    }
    align(label, nodes, &|| {
        IDS.iter()
            .map(|s| ((*s).to_owned(), display(s).to_owned()))
            .collect()
    })
}

#[test]
fn single_articles_paragraphs_and_deleted_ranges() {
    let paragraph = "article/3/paragraph/2";
    assert_eq!(check("第三条第二項", &[paragraph]), None);
    assert_eq!(check("第三條第２項", &[paragraph]), None);
    assert_eq!(check("第二項", &[paragraph]), None);
    assert_eq!(check("第三条第二項", &["article/1"]), Some(Error));
    assert_eq!(check("第三条第三項", &[paragraph]), Some(Error));
    assert_eq!(check("第三条", &[paragraph]), Some(Error));
    assert_eq!(check("成人の日の項", &[paragraph]), Some(Undetermined));
    let range = "article/5:6";
    assert_eq!(check("第五条から第六条まで", &[range]), None);
    assert_eq!(check("第五条及び第六条", &[range]), None);
    assert_eq!(check("第五條及ヒ第六條", &[range]), None);
    assert_eq!(check("第五条乃至第六条", &[range]), None);
    assert_eq!(check("第五条", &[range]), Some(Undetermined));
    assert_eq!(check("第七条", &[range]), Some(Error));
    assert_eq!(check("第三条の二", &["article/3-2"]), None);
    assert_eq!(check("第三条ノ二", &["article/3-2"]), None);
    assert_eq!(check("第三条の二", &["article/3"]), Some(Error));
}

#[test]
fn items_and_subitems() {
    let item = "article/3/paragraph/2/item/1";
    assert_eq!(check("第三条第二項第一号", &[item]), None);
    assert_eq!(check("第三条第二項第一號", &[item]), None);
    assert_eq!(check("第三条第二項第二号", &[item]), Some(Error));
    assert_eq!(check("第一号", &[item]), None);
    assert_eq!(
        check("第三条第二項第一号イ", &[&format!("{item}/subitem/1/1")]),
        None
    );
    assert_eq!(check("第一号ロ", &[&format!("{item}/subitem/1/2")]), None);
    assert_eq!(
        check(
            "第一号ロ（１）",
            &[&format!("{item}/subitem/1/2/subitem/2/1")]
        ),
        None
    );
    assert_eq!(
        check("第一号イ", &[&format!("{item}/subitem/1/2")]),
        Some(Error)
    );
    // A katakana word is not a subitem: the rest is content.
    assert_eq!(check("第一号イベント", &[item]), Some(Undetermined));
}

#[test]
fn supplementary_provisions() {
    let article = "law/supplement/original/article/2";
    assert_eq!(check_ids("附則第二条", &[article]), None);
    assert_eq!(check_ids("附　則第二条", &[article]), None);
    assert_eq!(check_ids("附則第三条", &[article]), Some(Error));
    assert_eq!(check_ids("第二条", &[article]), Some(Error));
    assert_eq!(
        check_ids("附則第二条", &["law/main/article/2"]),
        Some(Error)
    );
    assert_eq!(
        check_ids("附則第二項", &["law/supplement/amend-1/paragraph/2"]),
        None
    );
    // The supplement of an amending law is named by content.
    assert_eq!(
        check_ids("平成十年法律第一号附則第二条", &[article]),
        Some(Undetermined)
    );
}

#[test]
fn divisions() {
    assert_eq!(check("第一編", &["part/1"]), None);
    // A label may omit the divisions above it.
    assert_eq!(check("第二章", &["part/1/chapter/2"]), None);
    assert_eq!(check("第二章第一節", &["part/1/chapter/2/section/1"]), None);
    assert_eq!(check("第一編第二章", &["part/1/chapter/2"]), None);
    assert_eq!(check("第三章", &["part/1/chapter/2"]), Some(Error));
    assert_eq!(check("第二章", &["part/1"]), Some(Error));
    // Articles skip divisions in IDs, so a division with an article cannot
    // be checked by the ID.
    assert_eq!(check("第二章第三条", &["article/3"]), Some(Undetermined));
    assert_eq!(
        check(
            "第二章第二条から第四条まで",
            &["article/2", "article/3", "article/3-2", "article/4"]
        ),
        Some(Undetermined)
    );
}

#[test]
fn several_parts_and_several_nodes() {
    assert_eq!(check("第一条及び第二条", &["article/1", "article/2"]), None);
    assert_eq!(check("第二条及び第一条", &["article/1", "article/2"]), None);
    assert_eq!(
        check(
            "第一条、第二条及び第四条",
            &["article/1", "article/2", "article/4"]
        ),
        None
    );
    // A part without its node, and a node without its part.
    assert_eq!(check("第一条及び第二条", &["article/1"]), Some(Error));
    assert_eq!(check("第一条", &["article/1", "article/2"]), Some(Error));
    // #115: numbers that name neither node.
    assert_eq!(
        check("第五条及び第六条", &["article/1", "article/2"]),
        Some(Error)
    );
    // A later part is read within the earlier one.
    assert_eq!(
        check(
            "第三条第二項及び第三項",
            &["article/3/paragraph/2", "article/3/paragraph/3"]
        ),
        None
    );
    assert_eq!(
        check(
            "第一条第一項並びに第三条第二項及び第三項",
            &[
                "article/1/paragraph/1",
                "article/3/paragraph/2",
                "article/3/paragraph/3"
            ]
        ),
        None
    );
    assert_eq!(
        check_ids(
            "附則第一条及び第二条",
            &[
                "law/supplement/original/article/1",
                "law/supplement/original/article/2"
            ]
        ),
        None
    );
    // An article of a deleted range among other parts.
    assert_eq!(
        check("第一条及び第五条", &["article/1", "article/5:6"]),
        Some(Undetermined)
    );
    // A part named by content may name any other node.
    assert_eq!(
        check("第一条及び成人の日の項", &["article/1", "article/2"]),
        Some(Undetermined)
    );
    assert_eq!(
        check("第三条及び成人の日の項", &["article/1", "article/2"]),
        Some(Error)
    );
}

#[test]
fn ranges_of_articles() {
    let all = ["article/2", "article/3", "article/3-2", "article/4"];
    assert_eq!(check("第二条から第四条まで", &all), None);
    assert_eq!(check("第二条乃至第四条", &all), None);
    assert_eq!(check("第二条から第四条まで", &all[..3]), Some(Error));
    assert_eq!(check("第二条から第三条まで", &all), Some(Error));
    // No article in the range.
    assert_eq!(check("第七条から第八条まで", &["article/1"]), Some(Error));
    assert_eq!(
        check_ids(
            "附則第一条から第三条まで",
            &[
                "law/supplement/original/article/1",
                "law/supplement/original/article/2",
                "law/supplement/original/article/3"
            ]
        ),
        None
    );
    // Ranges of other units are not aligned.
    assert_eq!(
        check("第三条第一項から第三項まで", &["article/3/paragraph/1"]),
        Some(Undetermined)
    );
}

#[test]
fn numbered_prefix_then_content() {
    let paragraph = "article/3/paragraph/2";
    assert_eq!(
        check("第三条成人の日の項", &[paragraph]),
        Some(Undetermined)
    );
    assert_eq!(
        check("第三条成人の日の項", &["article/3"]),
        Some(Undetermined)
    );
    assert_eq!(check("第四条成人の日の項", &[paragraph]), Some(Error));
    // A caption is not checked by number.
    assert_eq!(check("第三条（定義）", &["article/3"]), Some(Undetermined));
    assert_eq!(check("別表第一", &["article/1"]), Some(Error));
}

#[test]
fn untrusted_labels_do_not_panic() {
    for label in [
        "",
        "第",
        "第条",
        "附則",
        "附則第",
        "から",
        "からまで",
        "第一条から",
        "乃至",
        "及び",
        "、、",
        "第一号（",
        "第一号（）",
        "第一号（一",
        "第〇条",
        "第一万条",
        "第一条から第二項まで",
    ] {
        let _ = check(label, &["article/1"]);
    }
}

/// #120: an appendix is found by the number in its title, as its ID
/// carries the manifest key.
#[test]
fn appendices_by_the_number_in_their_title() {
    let table1 = "law/appendix/table-1";
    let table2 = "law/appendix/table-2";
    assert_eq!(check_ids("別表第一", &[table1]), None);
    assert_eq!(check_ids("別表第１", &[table1]), None);
    assert_eq!(check_ids("別表第二", &[table2]), None);
    assert_eq!(check_ids("別表第一", &[table2]), Some(Error));
    assert_eq!(check_ids("別表第三", &[table1]), Some(Error));
    assert_eq!(check_ids("別表第一及び別表第二", &[table1, table2]), None);
    assert_eq!(check_ids("別表第一及び別表第二", &[table1]), Some(Error));
    assert_eq!(
        check_ids("第三条及び別表第一", &["law/main/article/3", table1]),
        None
    );
    // A table or row inside it is named by content.
    let row = "law/appendix/table-1/table/1/row/b6gr";
    assert_eq!(check_ids("別表第一の表", &[row]), Some(Undetermined));
    assert_eq!(
        check_ids("別表第一成人の日の項", &[row]),
        Some(Undetermined)
    );
    assert_eq!(check_ids("別表第二成人の日の項", &[row]), Some(Error));
    // The whole appendix is not one of its rows.
    assert_eq!(check_ids("別表第一", &[row]), Some(Error));
    // Other appended materials are named by content.
    assert_eq!(
        check_ids("様式第一", &["law/appendix/form"]),
        Some(Undetermined)
    );
    // 別表 alone names an appendix titled 別表 alone.
    assert_eq!(check_ids("別表", &[table1]), Some(Error));
}

/// A title whose number cannot be read may be the one named, so the label
/// is undetermined rather than failed.
#[test]
fn unreadable_appendix_titles_leave_the_label_undetermined() {
    let nodes = || {
        vec![
            ("law/appendix/a".to_owned(), "別表第一2".to_owned()),
            ("law/appendix/b".to_owned(), "別表第二".to_owned()),
        ]
    };
    assert_eq!(
        align("別表第三", &["law/appendix/a"], &nodes),
        Some(Undetermined)
    );
    // Known to be another appendix.
    assert_eq!(align("別表第三", &["law/appendix/b"], &nodes), Some(Error));
    assert_eq!(align("別表第二", &["law/appendix/b"], &nodes), None);
    // A space or ASCII digits after 別表 is a number that cannot be read,
    // not an appendix without a number.
    for title in ["別表　第一（第三条関係）", "別表 第一", "別表1"] {
        let nodes = || {
            vec![
                ("law/appendix/a".to_owned(), title.to_owned()),
                ("law/appendix/b".to_owned(), "別表第二".to_owned()),
            ]
        };
        assert_eq!(
            align("別表第一", &["law/appendix/a"], &nodes),
            Some(Undetermined),
            "{title}"
        );
    }
    let captioned = || vec![("law/appendix/a".to_owned(), "別表（第三条関係）".to_owned())];
    assert_eq!(align("別表", &["law/appendix/a"], &captioned), None);
    // An unreadable label is undetermined too.
    assert_eq!(
        align("別表第", &["law/appendix/b"], &nodes),
        Some(Undetermined)
    );
}
