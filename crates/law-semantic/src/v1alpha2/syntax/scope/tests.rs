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
    "law/appendix/table-1/table/1/row/b6gr",
    "law/appendix/table-2",
];

fn check(label: &str, nodes: &[&str]) -> Option<Class> {
    let nodes: Vec<String> = nodes.iter().map(|n| format!("law/main/{n}")).collect();
    check_ids(label, &nodes.iter().map(String::as_str).collect::<Vec<_>>())
}

fn check_ids(label: &str, nodes: &[&str]) -> Option<Class> {
    let classes = align_with(label, nodes, Rules::V2);
    assert!(classes.len() <= 1);
    classes.first().copied()
}

fn align_with(label: &str, nodes: &[&str], rules: Rules) -> Vec<Class> {
    for n in nodes {
        assert!(IDS.contains(n), "{n} is not a node of the fixture");
    }
    align(
        label,
        nodes,
        &|| IDS.iter().map(|s| (*s).to_owned()).collect(),
        rules,
    )
}

/// common/v1alpha3, with node IDs below `law/main` unless they start with `law/`.
fn v3(label: &str, nodes: &[&str]) -> Vec<Class> {
    let nodes: Vec<String> = nodes
        .iter()
        .map(|n| {
            if n.starts_with("law/") {
                (*n).to_owned()
            } else {
                format!("law/main/{n}")
            }
        })
        .collect();
    align_with(
        label,
        &nodes.iter().map(String::as_str).collect::<Vec<_>>(),
        Rules::V3,
    )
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
    assert_eq!(check("別表第一", &["article/1"]), Some(Undetermined));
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

/// #120: an appended material has no number to compare and TYPE-07 does
/// not compare titles, so a label naming an appendix is not named by number
/// and is undetermined whatever its nodes, including a table under a
/// supplement or an article (law-of-japan/loj-spec#260; #131).
#[test]
fn appendix_labels_stay_undetermined() {
    let table1 = "law/appendix/table-1";
    let row = "law/appendix/table-1/table/1/row/b6gr";
    for nodes in [
        &[table1][..],
        &[row],
        &["law/appendix/table-2"],
        &["law/supplement/original/article/1"],
        &["law/main/article/1"],
    ] {
        for label in ["別表第一", "別表", "別表第一の表"] {
            assert_eq!(
                check_ids(label, nodes),
                Some(Undetermined),
                "{label} {nodes:?}"
            );
        }
    }
    // Other numbered parts of the label are still aligned.
    assert_eq!(
        check_ids("第一条及び別表第一", &["law/main/article/1", table1]),
        Some(Undetermined)
    );
    assert_eq!(
        check_ids("第二条及び別表第一", &["law/main/article/1", table1]),
        Some(Error)
    );
}

/// common/v1alpha3 reads the label with its amending instruction.
#[test]
fn v3_skips_quotes_and_amending_actions() {
    let none: Vec<Class> = Vec::new();
    assert_eq!(v3("第二条中「雲」を「霧」に改める。", &["article/2"]), none);
    assert_eq!(v3("第二条を削る。", &["article/2"]), none);
    assert_eq!(v3("第二条ヲ削ル", &["article/2"]), none);
    assert_eq!(v3("第二条の次に次の一条を加える。", &["article/2"]), none);
    // A quoted number is not compared.
    assert_eq!(
        v3("第一条中「第二条」を「第三条」に改める。", &["article/2"]),
        [Error]
    );
    // Quotes nest; unpaired brackets leave the whole label undetermined.
    assert_eq!(
        v3("第二条中「『雲』と「霞」」を削る。", &["article/2"]),
        none
    );
    assert_eq!(v3("第二条中「雲を削る。", &["article/2"]), [Undetermined]);
    assert_eq!(v3("第二条中雲」を削る。", &["article/2"]), [Undetermined]);
    // Content after a number still needs a node at or below it.
    assert_eq!(
        v3("第三条成人の日の項を削る。", &["article/3/paragraph/2"]),
        [Undetermined]
    );
    assert_eq!(
        v3("第三条成人の日の項を削る。", &["article/3"]),
        [Undetermined]
    );
    // A later part inherits the upper levels across new joiners.
    for label in ["第三条第二項又は第三項", "第三条第二項若しくは第三項"] {
        assert_eq!(
            v3(label, &["article/3/paragraph/2", "article/3/paragraph/3"]),
            none,
            "{label}"
        );
    }
    // Another numbered label after the action is not read here.
    assert_eq!(v3("第二条を第一条とする。", &["article/2"]), [Undetermined]);
    // 同条 and 全部 are not named by number.
    assert_eq!(
        v3("同条第一項中「雲」を「霧」に改める。", &["article/1"]),
        [Undetermined]
    );
    assert_eq!(v3("全部", &["article/1"]), [Undetermined]);
}

/// common/v1alpha3: a part matches when a node has its path; a node named by
/// no part is not an error. A mismatch and an undetermined part are both
/// reported.
#[test]
fn v3_matches_each_numbered_part() {
    let none: Vec<Class> = Vec::new();
    assert_eq!(v3("第一条", &["article/1", "article/2"]), none);
    assert_eq!(v3("第一条及び第二条", &["article/1"]), [Error]);
    assert_eq!(
        v3("第二条及び別表第一", &["article/1", "law/appendix/table-1"]),
        [Error, Undetermined]
    );
    // A range matches its range node or nodes of both ends.
    assert_eq!(v3("第五条から第六条までを削る。", &["article/5:6"]), none);
    assert_eq!(
        v3("第二条から第四条まで", &["article/2", "article/4"]),
        none
    );
    assert_eq!(
        v3("第二条から第四条まで", &["article/2", "article/3"]),
        [Error]
    );
}

/// common/v1alpha3: which supplement `附則` names is undetermined when the
/// version has two or more.
#[test]
fn v3_supplement_with_two_supplements() {
    assert_eq!(
        v3("附則第二条", &["law/supplement/original/article/2"]),
        [Undetermined]
    );
    assert_eq!(
        v3(
            "第一条及び附則第二条",
            &["article/1", "law/supplement/original/article/2"]
        ),
        [Undetermined]
    );
}

/// common/v1alpha3 (law-of-japan/loj-spec#465): a range label is one part,
/// also before the amending action and among other parts.
#[test]
fn v3_reads_a_range_label_as_one_part() {
    let none: Vec<Class> = Vec::new();
    for label in [
        "第五条及び第六条",
        "第五條及ヒ第六條を削る。",
        "第五条乃至第六条を削る。",
        "第五条から第六条までを削る。",
        "第一条、第五条及び第六条を削る。",
    ] {
        assert_eq!(v3(label, &["article/1", "article/5:6"]), none, "{label}");
    }
    // The version has the range 5:6, so another node is a mismatch.
    for label in ["第五条及び第六条", "第五条乃至第六条を削る。"] {
        assert_eq!(v3(label, &["article/1"]), [Error], "{label}");
    }
    // Both ends, without the articles between them.
    assert_eq!(
        v3("第二条及び第四条を削る。", &["article/2", "article/4"]),
        none
    );
    assert_eq!(v3("第二条及び第四条を削る。", &["article/2"]), [Error]);
    // Not a range label: the last article goes on, or the order is reversed.
    assert_eq!(
        v3(
            "第二条及び第三条第一項",
            &["article/2", "article/3/paragraph/1"]
        ),
        none
    );
    assert_eq!(v3("第三条及び第二条", &["article/2", "article/3"]), none);
    // A later part goes on from the last article.
    assert_eq!(
        v3(
            "第二条及び第三条、第二項",
            &["article/2", "article/3", "article/3/paragraph/2"]
        ),
        none
    );
    // Another numbered label after the action is not read here.
    assert_eq!(
        v3("第五条から第六条までを第四条とする。", &["article/5:6"]),
        [Undetermined]
    );
}

/// common/v1alpha3: an article inside a deleted range of the version cannot
/// be compared by number, whatever the nodes.
#[test]
fn v3_article_inside_a_deleted_range_is_undetermined() {
    for (label, nodes) in [
        ("第五条", &["article/5:6"][..]),
        ("第五条", &["article/1"]),
        ("第一条及び第五条", &["article/1", "article/5:6"]),
        ("第一条及び第五条を削る。", &["article/1"]),
        ("第四条から第五条まで", &["article/4", "article/5:6"]),
        ("第六条乃至第八条", &["article/5:6"]),
    ] {
        assert_eq!(v3(label, nodes), [Undetermined], "{label} {nodes:?}");
    }
    assert_eq!(v3("第七条", &["article/5:6"]), [Error]);
    assert_eq!(v3("第七条及び第八条", &["article/5:6"]), [Error]);
}

/// common/v1alpha4: an item inside a range of deleted items cannot be compared
/// by number either, below the same paragraph or named without its parents.
#[test]
fn v3_item_inside_a_deleted_range_is_undetermined() {
    let ids = [
        "law/main/article/1/paragraph/1/item/3",
        "law/main/article/1/paragraph/1/item/4:7",
        "law/main/article/1/paragraph/2",
    ];
    let check = |label: &str, node: usize| {
        align(
            label,
            &[ids[node]],
            &|| ids.iter().map(|s| (*s).to_owned()).collect(),
            Rules::V3,
        )
    };
    for label in [
        "第一条第一項第四号",
        "第一条第一項第五号の二",
        "第七号",
        "第一条第一項第三号及び第四号",
        "第一条第一項第四号中の字句",
    ] {
        assert_eq!(check(label, 0), [Undetermined], "{label}");
    }
    // The other parts are still compared.
    assert_eq!(check("第三号", 0), []);
    assert_eq!(
        check("第一条第一項第三号及び第四号", 1),
        [Error, Undetermined]
    );
    for label in [
        "第一条第一項第八号",
        "第一条第二項第四号",
        "第二条第一項第四号",
    ] {
        assert_eq!(check(label, 1), [Error], "{label}");
    }
}

/// common/v1alpha3: the parts that `附則` is carried to are as undetermined
/// as the first one when the version has two or more supplements.
#[test]
fn v3_carries_an_undetermined_supplement() {
    for label in [
        "附則第二条及び第三条",
        "附則第二条から第三条まで",
        "附則第二条、第三条",
        "附則第一項及び第二項",
    ] {
        assert_eq!(
            v3(label, &["law/supplement/original/article/2"]),
            [Undetermined],
            "{label}"
        );
    }
}
