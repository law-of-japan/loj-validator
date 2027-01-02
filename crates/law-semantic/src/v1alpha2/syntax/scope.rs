//! TYPE-07: align the label of a Scope (`text`) with the node IDs it records
//! (`nodes`).
//!
//! The label is split into parts at the words that join them (`及び`,
//! `並びに`, `、` and their older forms). A part that names its target by
//! number (`第三条第二項`, `附則第二条`, `第二章`, `第一号イ`) is turned into
//! the segments of a node ID and compared with the nodes; a part that names
//! its target by content, or by forms not handled here (an appendix, a
//! caption), is undetermined and never fails. An appended material has no
//! number and TYPE-07 does not compare titles, so `別表第一` is not named by
//! number and is undetermined. A part that starts by number and goes on by
//! content (`第二条成人の日の項`) needs a node at or below its numbered
//! prefix; the rest is undetermined.
//!
//! common/v1alpha3 reads the label as the original text with the amending
//! instruction ([`Rules::V3`]): quoted words (`「雲」`) are not compared, the
//! words of the amending action after a numbered part (`中`, `を削る`) are
//! not content, `又は` and `若しくは` also join parts, a part starting with
//! `附則` is undetermined when the version has two or more supplements, and a
//! numbered part matches when a node has its path, without requiring that
//! every node is named by some part. A range label (HEAD-04, also with `及び`)
//! is one part and matches its range node or nodes of both of its ends. An
//! article inside a deleted range of the version, or a range that the version
//! does not have with such an end, is undetermined whatever the nodes.
use super::heading::{bare_article, compare_numbers, number, range_endpoints, SEPARATORS};
use crate::common::{number::Digits, Class};
use regex::Regex;
use std::sync::LazyLock;

const IROHA: &str = "イロハニホヘトチリヌルヲワカヨタレソツネナラムウヰノオクヤマケフコエテアサキユメミシヱヒモセス";
const ARTICLE: usize = 6;
const ITEM: usize = 8;

/// The version of the rules of TYPE-07.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rules {
    /// common/v1alpha2.
    V2,
    /// common/v1alpha3 and later.
    V3,
}

/// Stands for a quoted passage, which is never compared (common/v1alpha3).
const QUOTED: char = '\u{FFFC}';

/// `label` with each quoted passage (`「…」`, with the brackets and double
/// brackets nested in it) replaced by [`QUOTED`]; `None` when the brackets
/// do not pair.
fn unquote(label: &str) -> Option<String> {
    let mut out = String::with_capacity(label.len());
    let mut open: Vec<char> = Vec::new();
    for c in label.chars() {
        match c {
            '「' => open.push('」'),
            '『' if !open.is_empty() => open.push('』'),
            '」' | '』' if !open.is_empty() => {
                if open.pop() != Some(c) {
                    return None;
                }
                if open.is_empty() {
                    out.push(QUOTED);
                }
                continue;
            }
            '」' => return None,
            _ => {}
        }
        if open.is_empty() {
            out.push(c);
        }
    }
    open.is_empty().then_some(out)
}

/// Words of the amending action that follow a numbered part (common/v1alpha3):
/// they are not compared and do not name content.
fn action(rest: &str) -> bool {
    rest.is_empty()
        || rest.starts_with(QUOTED)
        || [
            "中",
            "を",
            "に",
            "の次に",
            "の前に",
            "の後に",
            "と",
            "は",
            "が",
            "。",
            "ヲ",
            "ノ次ニ",
            "ノ前ニ",
            "ノ後ニ",
        ]
        .iter()
        .any(|w| rest.starts_with(w))
}

/// A numbered label anywhere in a text.
static ANY_STEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("第[〇一二三四五六七八九十百千0-9０-９]+[編章節款目条條項号號]")
        .expect("constant regex")
});

/// `第` + a number + a unit, with branch numbers (`第十二条の二`).
static STEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        "^第([〇一二三四五六七八九十百千0-9０-９]+)([編章節款目条條項号號])((?:[のノ][〇一二三四五六七八九十百千0-9０-９]+)*)",
    )
    .expect("constant regex")
});

/// One numbered step of a label: its depth and the ID segments it adds.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Step {
    /// 0 supplement, 1-5 divisions, 6 article, 7 paragraph, 8 item, 9+ subitem.
    level: usize,
    segments: Vec<String>,
}

#[derive(Debug)]
enum Part {
    /// Named wholly by number: the node with exactly these segments.
    Path(Vec<Step>),
    /// Articles `start` to `end` below `prefix` (`第二条から第四条まで`).
    Range {
        prefix: Vec<Step>,
        start: String,
        end: String,
    },
    /// Named by number, then by content: a node below these segments.
    Within(Vec<Step>),
    /// Named by content, or in a form not handled: undetermined.
    Opaque,
}

fn division(unit: &str) -> Option<(usize, &'static str)> {
    Some(match unit {
        "編" => (1, "part"),
        "章" => (2, "chapter"),
        "節" => (3, "section"),
        "款" => (4, "subsection"),
        "目" => (5, "division"),
        _ => return None,
    })
}

/// The numbered steps at the start of `text`, and the rest of it.
fn steps(text: &str) -> (Vec<Step>, &str) {
    let mut out: Vec<Step> = Vec::new();
    let mut rest = text;
    if let Some(after) = rest.strip_prefix('附') {
        let after = after.trim_start_matches('\u{3000}');
        if let Some(after) = after.strip_prefix('則') {
            out.push(Step {
                level: 0,
                segments: vec!["supplement".into(), "*".into()],
            });
            rest = after;
        }
    }
    loop {
        let last = out.last().map(|s| s.level);
        let subitems = out.iter().filter(|s| s.level > 8).count();
        let step = if let Some(c) = STEP.captures(rest) {
            let Some(n) = number(&format!("{}{}", &c[1], &c[3]), SEPARATORS, Digits::Any) else {
                break;
            };
            let (level, kind) = match &c[2] {
                "条" | "條" => (ARTICLE, "article"),
                "項" => (7, "paragraph"),
                "号" | "號" => (ITEM, "item"),
                unit => match division(unit) {
                    Some(d) => d,
                    None => break,
                },
            };
            let len = c[0].len();
            (
                Step {
                    level,
                    segments: vec![kind.into(), n],
                },
                len,
            )
        } else if matches!(last, Some(l) if l >= 8) {
            // A subitem after an item: `イ`, `（１）`. Its level in the ID is
            // its depth below the item.
            let Some((n, len)) = subitem(rest) else {
                break;
            };
            let depth = subitems + 1;
            (
                Step {
                    level: 8 + depth,
                    segments: vec!["subitem".into(), depth.to_string(), n],
                },
                len,
            )
        } else {
            break;
        };
        let (step, len) = step;
        if last.is_some_and(|l| step.level <= l) {
            break;
        }
        out.push(step);
        rest = &rest[len..];
    }
    (out, rest)
}

/// A subitem token at the start of `text`: a single iroha letter ending the
/// part or followed by a parenthesized token, or a parenthesized number.
fn subitem(text: &str) -> Option<(String, usize)> {
    let first = text.chars().next()?;
    if let Some(i) = IROHA.chars().position(|c| c == first) {
        let after = &text[first.len_utf8()..];
        return (after.is_empty() || after.starts_with('（'))
            .then(|| ((i + 1).to_string(), first.len_utf8()));
    }
    let inner = text.strip_prefix('（')?;
    let close = inner.find('）')?;
    let n = number(&inner[..close], &[], Digits::Any)?;
    Some((n, '（'.len_utf8() + close + '）'.len_utf8()))
}

/// A division followed by an article: articles skip divisions in IDs, so
/// the division cannot be checked by the ID.
fn divided_article(steps: &[Step]) -> bool {
    steps.iter().any(|s| (1..ARTICLE).contains(&s.level))
        && steps.iter().any(|s| s.level >= ARTICLE)
}

/// The part of one joined piece of a label. With [`Rules::V3`], the second
/// value is set when the piece goes on after the amending action with
/// another numbered label, which is not read here and so is undetermined.
fn part(text: &str, previous: &[Step], rules: Rules) -> (Part, bool) {
    if rules == Rules::V2 {
        return (part_v2(text, previous), false);
    }
    // A range followed by the amending action: `第二条から第四条までを削る`,
    // `第二条乃至第四条を削る`.
    let end = match (text.find("まで"), text.split_once("乃至")) {
        (Some(i), _) => Some(i + "まで".len()),
        (None, Some((_, end))) => Some(text.len() - steps(end).1.len()),
        (None, None) => None,
    };
    let (text, tail) = match end {
        Some(i) if action(&text[i..]) => text.split_at(i),
        _ => (text, ""),
    };
    let (_, rest) = steps(text);
    match part_v2(text, previous) {
        Part::Within(s) if action(rest) => (Part::Path(s), ANY_STEP.is_match(rest)),
        p @ Part::Within(_) => (p, ANY_STEP.is_match(rest)),
        p => (p, ANY_STEP.is_match(tail)),
    }
}

/// common/v1alpha3: the range label that `text`, read as `first`, forms with
/// the piece after it (`第二条及び第三条`), and whether another numbered
/// label follows its amending action. Only whole articles form one, the
/// first before the second (HEAD-04).
fn joined_range(text: &str, first: &Part, joiner: &str, next: &str) -> Option<(Part, bool)> {
    let Part::Path(path) = first else {
        return None;
    };
    let (last, prefix) = path.split_last()?;
    let (own, rest) = steps(next);
    let [end] = own.as_slice() else {
        return None;
    };
    let whole = matches!(joiner, "及び" | "及ヒ")
        && steps(text).1.is_empty()
        && last.level == ARTICLE
        && prefix.iter().all(|s| s.level == 0)
        && end.level == ARTICLE
        && action(rest)
        && compare_numbers(&last.segments[1], &end.segments[1]).is_lt();
    whole.then(|| {
        let range = Part::Range {
            prefix: prefix.to_vec(),
            start: last.segments[1].clone(),
            end: end.segments[1].clone(),
        };
        (range, ANY_STEP.is_match(rest))
    })
}

fn part_v2(text: &str, previous: &[Step]) -> Part {
    let inherit = |mut own: Vec<Step>| {
        let Some(first) = own.first().map(|s| s.level) else {
            return own;
        };
        if first == 0 {
            return own;
        }
        // `第三条第一項及び第二項`: a part that starts below the previous
        // one's first step is read within it. Articles skip divisions in IDs.
        let mut prefix: Vec<Step> = previous
            .iter()
            .filter(|s| s.level < first && !(first >= ARTICLE && (1..ARTICLE).contains(&s.level)))
            .cloned()
            .collect();
        prefix.append(&mut own);
        prefix
    };
    if let Some((start, end)) = text
        .split_once("から")
        .and_then(|(s, e)| Some((s, e.strip_suffix("まで")?)))
        .or_else(|| text.split_once("乃至"))
    {
        let (own, rest) = steps(start);
        if divided_article(&own) {
            return Part::Opaque;
        }
        let mut prefix = inherit(own);
        let last = prefix.pop();
        return match (last, rest.is_empty(), bare_article(end)) {
            (Some(last), true, Some(end)) if last.level == ARTICLE => Part::Range {
                prefix,
                start: last.segments[1].clone(),
                end,
            },
            _ => Part::Opaque,
        };
    }
    let (own, rest) = steps(text);
    if own.is_empty() {
        return Part::Opaque;
    }
    if divided_article(&own) {
        return Part::Opaque;
    }
    let own = inherit(own);
    if rest.is_empty() {
        Part::Path(own)
    } else {
        Part::Within(own)
    }
}

/// The ID segments of a node below its law: `main/article/3`.
fn node_segments(node: &str) -> Vec<&str> {
    node.split('/').skip(1).collect()
}

/// The label segments of `steps`; `None` for a relative label (starting
/// below the article), whose scope and parents are not named.
fn absolute(steps: &[Step]) -> (bool, Vec<&str>) {
    let mut out: Vec<&str> = Vec::new();
    let absolute = steps.first().is_some_and(|s| s.level <= ARTICLE);
    if absolute && steps[0].level != 0 {
        out.push("main");
    }
    for s in steps {
        out.extend(s.segments.iter().map(String::as_str));
    }
    (absolute, out)
}

fn same(label: &[&str], node: &[&str]) -> bool {
    label.len() == node.len() && label.iter().zip(node).all(|(l, n)| *l == "*" || l == n)
}

/// Whether `node` is the node of `steps` (`within`: or below it).
fn matches(steps: &[Step], node: &str, within: bool) -> bool {
    let (absolute, label) = absolute(steps);
    let node = node_segments(node);
    let fits = |at: &[&str]| {
        if within {
            at.len() >= label.len() && same(&label, &at[..label.len()])
        } else {
            same(&label, at)
        }
    };
    if !absolute {
        // A relative label: the parents are not named, so any node whose
        // path continues with these segments.
        return (0..node.len()).any(|i| fits(&node[i..]));
    }
    let scope = if label.first() == Some(&"supplement") {
        2
    } else {
        1
    };
    if node.len() < scope || !same(&label[..scope], &node[..scope]) {
        return false;
    }
    let (label_rest, mut node_rest) = (&label[scope..], &node[scope..]);
    let fits_rest = |at: &[&str]| {
        if within {
            at.len() >= label_rest.len() && same(label_rest, &at[..label_rest.len()])
        } else {
            same(label_rest, at)
        }
    };
    // A division label may omit the divisions above it.
    let divisions = ["part", "chapter", "section", "subsection", "division"];
    let skip = label_rest.first().is_some_and(|k| divisions.contains(k));
    loop {
        if fits_rest(node_rest) {
            return true;
        }
        if !skip || node_rest.len() < 2 || !divisions.contains(&node_rest[0]) {
            return false;
        }
        node_rest = &node_rest[2..];
    }
}

/// The article number of the node, if it is an article directly below the
/// scope that `prefix` names.
fn article_below<'a>(prefix: &[Step], node: &'a str) -> Option<&'a str> {
    let (_, label) = absolute(prefix);
    let mut label = label;
    if label.is_empty() {
        label.push("main");
    }
    let node = node_segments(node);
    let (head, tail) = node.split_at(node.len().checked_sub(2)?);
    (same(&label, head) && tail[0] == "article").then_some(tail[1])
}

fn within_range(n: &str, start: &str, end: &str) -> bool {
    !compare_numbers(n, start).is_lt() && !compare_numbers(n, end).is_gt()
}

/// TYPE-07: whether `label` names the `nodes` (which all exist in the
/// version, whose node IDs `ids` gives). Empty when they align; `Error` when
/// a part named by number has no node (common/v1alpha2: or a node is named
/// by no part); `Undetermined` when that cannot be decided by number. Under
/// common/v1alpha2 an error hides the undetermined parts; common/v1alpha3
/// reports both.
pub(crate) fn align(
    label: &str,
    nodes: &[&str],
    ids: &dyn Fn() -> Vec<String>,
    rules: Rules,
) -> Vec<Class> {
    align_with(label, nodes, ids, rules, false)
}

/// TYPE-07 (common/v1alpha3) for a Scope of `gaps`: a figure has no words of
/// its own, so a part named by number also matches a figure below its node.
pub(crate) fn align_gap(label: &str, nodes: &[&str], ids: &dyn Fn() -> Vec<String>) -> Vec<Class> {
    align_with(label, nodes, ids, Rules::V3, true)
}

/// Whether the ID is that of a figure (ID-01): `…/figure/{number}`.
fn is_figure(node: &str) -> bool {
    node.rsplit('/').nth(1) == Some("figure")
}

fn align_with(
    label: &str,
    nodes: &[&str],
    ids: &dyn Fn() -> Vec<String>,
    rules: Rules,
    figures: bool,
) -> Vec<Class> {
    let unquoted;
    let label = if rules == Rules::V3 {
        match unquote(label) {
            Some(l) => {
                unquoted = l;
                unquoted.as_str()
            }
            None => return vec![Class::Undetermined],
        }
    } else {
        label
    };
    let supplements = || {
        ids()
            .iter()
            .filter_map(|id| {
                let mut s = id.split('/').skip(1);
                (s.next() == Some("supplement")).then(|| s.next().map(str::to_owned))?
            })
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    };
    // common/v1alpha2: a deleted range written with `及び` (HEAD-04) is one
    // range, not two parts, when a node is that range.
    let whole =
        range_endpoints(label).and_then(|(s, e)| Some((bare_article(s)?, bare_article(e)?)));
    let parts: Vec<Part> = match whole {
        Some((start, end))
            if rules == Rules::V2
                && nodes
                    .iter()
                    .any(|n| article_below(&[], n) == Some(&format!("{start}:{end}"))) =>
        {
            vec![Part::Range {
                prefix: Vec::new(),
                start,
                end,
            }]
        }
        _ => {
            let mut parts = Vec::new();
            let mut previous: Vec<Step> = Vec::new();
            let mut pieces = split(label, rules).into_iter().peekable();
            while let Some(text) = pieces.next() {
                let (mut part, mut later) = part(text, &previous, rules);
                let mut joined = false;
                if let (Rules::V3, Some(next)) = (rules, pieces.peek()) {
                    // The pieces are slices of the label, in order.
                    let at = |s: &str| s.as_ptr() as usize - label.as_ptr() as usize;
                    let joiner = &label[at(text) + text.len()..at(next)];
                    if let Some(range) = joined_range(text, &part, joiner, next) {
                        (part, later) = range;
                        joined = true;
                        pieces.next();
                    }
                }
                if later {
                    parts.push(Part::Opaque);
                }
                match &part {
                    Part::Path(s) | Part::Within(s) => previous.clone_from(s),
                    Part::Range { prefix, start, end } => {
                        // `第二条及び第三条、第二項`: read below 第三条.
                        let start = if joined { end } else { start };
                        previous.clone_from(prefix);
                        previous.push(Step {
                            level: ARTICLE,
                            segments: vec!["article".into(), start.clone()],
                        });
                    }
                    Part::Opaque => {}
                }
                // Which supplement `附則` names is not decided when the
                // version has two or more (common/v1alpha3). The next parts
                // are still read below it.
                if rules == Rules::V3
                    && matches!(&part, Part::Path(s) | Part::Within(s) | Part::Range { prefix: s, .. }
                        if s.first().is_some_and(|s| s.level == 0))
                    && supplements() >= 2
                {
                    part = Part::Opaque;
                }
                parts.push(part);
            }
            parts
        }
    };
    // common/v1alpha3: whether a deleted range of the version holds the article.
    let in_deleted_range = |prefix: &[Step], n: &str| {
        ids().iter().any(|id| {
            article_below(prefix, id)
                .and_then(|a| a.split_once(':'))
                .is_some_and(|(s, e)| within_range(n, s, e))
        })
    };
    // common/v1alpha4: whether a range of deleted items (DISP-02, loj/v1alpha5)
    // holds the item that `steps` name. No earlier version has such a node.
    let in_deleted_items = |steps: &[Step]| {
        let Some((last, above)) = steps.split_last().filter(|(s, _)| s.level == ITEM) else {
            return false;
        };
        ids().iter().any(|id| {
            let range = match node_segments(id).as_slice() {
                [.., "item", range] => range.split_once(':').map(|ends| (*range, ends)),
                _ => None,
            };
            range.is_some_and(|(range, (start, end))| {
                let mut steps = above.to_vec();
                steps.push(Step {
                    level: ITEM,
                    segments: vec!["item".into(), range.into()],
                });
                within_range(&last.segments[1], start, end) && matches(&steps, id, false)
            })
        })
    };
    let mut named = vec![false; nodes.len()];
    let (mut error, mut unknown) = (false, false);
    for part in &parts {
        match part {
            Part::Path(steps) => {
                let mut found = false;
                for (i, node) in nodes.iter().enumerate() {
                    if matches(steps, node, figures && is_figure(node)) {
                        named[i] = true;
                        found = true;
                    }
                }
                if found {
                    continue;
                }
                if rules == Rules::V3 && in_deleted_items(steps) {
                    unknown = true;
                    continue;
                }
                // One article of a deleted range is named by number but
                // cannot be matched by number (TYPE-07).
                let (prefix, last) = steps.split_at(steps.len() - 1);
                if last[0].level == ARTICLE {
                    let n = &last[0].segments[1];
                    if rules == Rules::V3 && in_deleted_range(prefix, n) {
                        unknown = true;
                        continue;
                    }
                    for (i, node) in nodes.iter().enumerate() {
                        if let Some((s, e)) =
                            article_below(prefix, node).and_then(|a| a.split_once(':'))
                        {
                            if within_range(n, s, e) {
                                named[i] = true;
                                found = true;
                                unknown = true;
                            }
                        }
                    }
                }
                error |= !found;
            }
            Part::Range { prefix, start, end } => {
                let range = format!("{start}:{end}");
                let exact: Vec<usize> = (0..nodes.len())
                    .filter(|i| article_below(prefix, nodes[*i]) == Some(range.as_str()))
                    .collect();
                if !exact.is_empty() {
                    for i in exact {
                        named[i] = true;
                    }
                    continue;
                }
                if rules == Rules::V3 {
                    // The nodes of both ends of the range.
                    let ends: Vec<usize> = (0..nodes.len())
                        .filter(|i| {
                            article_below(prefix, nodes[*i]).is_some_and(|a| a == start || a == end)
                        })
                        .collect();
                    let both = [start, end].iter().all(|n| {
                        ends.iter()
                            .any(|i| article_below(prefix, nodes[*i]) == Some(n.as_str()))
                    });
                    for i in ends {
                        named[i] = true;
                    }
                    if !both {
                        // Such an end cannot be compared by number, unless
                        // the version has the range itself.
                        let exists = ids()
                            .iter()
                            .any(|id| article_below(prefix, id) == Some(range.as_str()));
                        if !exists && [start, end].iter().any(|n| in_deleted_range(prefix, n)) {
                            unknown = true;
                        } else {
                            error = true;
                        }
                    }
                    continue;
                }
                let expected: Vec<String> = ids()
                    .into_iter()
                    .filter(|id| {
                        article_below(prefix, id)
                            .is_some_and(|a| !a.contains(':') && within_range(a, start, end))
                    })
                    .collect();
                error |= expected.is_empty();
                for id in &expected {
                    match nodes.iter().position(|n| n == id) {
                        Some(i) => named[i] = true,
                        None => error = true,
                    }
                }
            }
            Part::Within(steps) => {
                unknown = true;
                let mut found = false;
                for (i, node) in nodes.iter().enumerate() {
                    if matches(steps, node, true) {
                        named[i] = true;
                        found = true;
                    }
                }
                error |= !found && !in_deleted_items(steps);
            }
            Part::Opaque => unknown = true,
        }
    }
    // A node that no part names by number may be named by content. A part
    // that starts by number names only nodes below that number.
    let opaque = parts.iter().any(|p| matches!(p, Part::Opaque));
    if rules == Rules::V2 && named.iter().any(|n| !n) && !opaque {
        error = true;
    }
    unknown |= opaque;
    match (error, unknown) {
        (true, true) if rules == Rules::V3 => vec![Class::Error, Class::Undetermined],
        (true, _) => vec![Class::Error],
        (false, true) => vec![Class::Undetermined],
        (false, false) => Vec::new(),
    }
}

/// The parts of a label, split at the words that join them.
fn split(label: &str, rules: Rules) -> Vec<&str> {
    let mut parts = vec![label];
    let joiners: &[&str] = match rules {
        Rules::V2 => &["並びに", "並ニ", "及び", "及ヒ", "、"],
        Rules::V3 => &[
            "並びに",
            "並ニ",
            "竝ニ",
            "竝びに",
            "及び",
            "及ヒ",
            "若しくは",
            "若シクハ",
            "若クハ",
            "又は",
            "又ハ",
            "、",
        ],
    };
    for joiner in joiners {
        parts = parts.into_iter().flat_map(|p| p.split(joiner)).collect();
    }
    parts
}

#[cfg(test)]
mod tests;
