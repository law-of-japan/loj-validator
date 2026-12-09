//! TYPE-07: align the label of a Scope (`text`) with the node IDs it records
//! (`nodes`).
//!
//! The label is split into parts at the words that join them (`及び`,
//! `並びに`, `、` and their older forms). A part that names its target by
//! number (`第三条第二項`, `附則第二条`, `第二章`, `第一号イ`) is turned into
//! the segments of a node ID and compared with the nodes; a part that names
//! its target by content, or by forms not handled here (a caption, a table
//! of an appendix), is undetermined and never fails. An appendix
//! (`別表第一`) is found by the number in its title (the `display` of the
//! appended material), as its ID carries the manifest key, not the number.
//! A part that starts by number
//! and goes on by content (`第二条成人の日の項`) needs a node below its
//! numbered prefix; the rest is undetermined.
use super::heading::{bare_article, compare_numbers, number, range_endpoints, SEPARATORS};
use crate::common::{number::Digits, Class};
use regex::Regex;
use std::sync::LazyLock;

const IROHA: &str = "イロハニホヘトチリヌルヲワカヨタレソツネナラムウヰノオクヤマケフコエテアサキユメミシヱヒモセス";
const ARTICLE: usize = 6;

/// `第` + a number, with branch numbers, after `別表` (`別表第一の二`).
static APPENDIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("^別表(?:第([〇一二三四五六七八九十百千0-9０-９]+)((?:[のノ][〇一二三四五六七八九十百千0-9０-９]+)*))?")
        .expect("constant regex")
});

/// The number of an appendix label or title (`別表第一` -> `Some("1")`,
/// `別表` -> `None`) and the rest; `None` if it does not start as an
/// appendix, `Some(Err(()))` if its number cannot be read.
#[allow(clippy::type_complexity)]
fn appendix(text: &str) -> Option<Result<(Option<String>, &str), ()>> {
    let c = APPENDIX.captures(text)?;
    let rest = &text[c[0].len()..];
    let Some(n) = c.get(1) else {
        // `別表` alone, or with a caption. Anything else after it (`別表第`,
        // `別表1`, a space before the number) is a number that cannot be read.
        return Some(if rest.is_empty() || rest.starts_with(['（', '(']) {
            Ok((None, rest))
        } else {
            Err(())
        });
    };
    let branches = c.get(2).map_or("", |m| m.as_str());
    match number(
        &format!("{}{branches}", n.as_str()),
        SEPARATORS,
        Digits::Any,
    ) {
        Some(n) => Some(Ok((Some(n), rest))),
        None => Some(Err(())),
    }
}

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
    /// An appendix by the number in its title (`None`: `別表` alone);
    /// `within`: a part of it named by content (`別表第一の表`).
    Appendix {
        number: Option<String>,
        within: bool,
    },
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
                "号" | "號" => (8, "item"),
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

fn part(text: &str, previous: &[Step]) -> Part {
    match appendix(text) {
        Some(Ok((number, rest))) => {
            return Part::Appendix {
                number,
                within: !rest.is_empty(),
            }
        }
        Some(Err(())) => return Part::Opaque,
        None => {}
    }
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
/// version, whose node IDs `ids` gives). `None` when they align, `Error`
/// when a part named by number has no node or a node is named by no part,
/// `Undetermined` when that cannot be decided by number.
/// `nodes_of` gives every node of the version as its ID and `display`.
pub(crate) fn align(
    label: &str,
    nodes: &[&str],
    nodes_of: &dyn Fn() -> Vec<(String, String)>,
) -> Option<Class> {
    // A deleted range written with `及び` (HEAD-04) is one range, not two
    // parts, when a node is that range.
    let whole =
        range_endpoints(label).and_then(|(s, e)| Some((bare_article(s)?, bare_article(e)?)));
    let parts: Vec<Part> = match whole {
        Some((start, end))
            if nodes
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
            for text in split(label) {
                let part = part(text, &previous);
                match &part {
                    Part::Path(s) | Part::Within(s) => previous.clone_from(s),
                    Part::Range { prefix, start, .. } => {
                        previous.clone_from(prefix);
                        previous.push(Step {
                            level: ARTICLE,
                            segments: vec!["article".into(), start.clone()],
                        });
                    }
                    // Nothing below an appendix is read by number.
                    Part::Appendix { .. } => previous.clear(),
                    Part::Opaque => {}
                }
                parts.push(part);
            }
            parts
        }
    };
    // Built once, on first use, for every part that needs it.
    let all = std::cell::OnceCell::new();
    let nodes_of = || all.get_or_init(nodes_of);
    let mut named = vec![false; nodes.len()];
    let (mut error, mut unknown) = (false, false);
    for part in &parts {
        match part {
            Part::Path(steps) => {
                let mut found = false;
                for (i, node) in nodes.iter().enumerate() {
                    if matches(steps, node, false) {
                        named[i] = true;
                        found = true;
                    }
                }
                if found {
                    continue;
                }
                // One article of a deleted range is named by number but
                // cannot be matched by number (TYPE-07).
                let (prefix, last) = steps.split_at(steps.len() - 1);
                if last[0].level == ARTICLE {
                    let n = &last[0].segments[1];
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
                let expected: Vec<&String> = nodes_of()
                    .iter()
                    .map(|(id, _)| id)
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
                error |= !found;
            }
            Part::Appendix { number, within } => {
                // The keys of the appendices whose title has this number.
                let mut keys = Vec::new();
                let mut unreadable = Vec::new();
                for (id, display) in nodes_of() {
                    let segments = node_segments(id);
                    let [scope, key] = segments[..] else {
                        continue;
                    };
                    if scope != "appendix" {
                        continue;
                    }
                    match appendix(display) {
                        Some(Ok((n, _))) if n == *number => keys.push(key.to_owned()),
                        Some(Err(())) => unreadable.push(key.to_owned()),
                        _ => {}
                    }
                }
                let below = |node: &str, keys: &[String]| {
                    let segments = node_segments(node);
                    segments.len() >= 2
                        && segments[0] == "appendix"
                        && keys.iter().any(|k| k == segments[1])
                        && (*within || segments.len() == 2)
                };
                let mut found = false;
                for (i, node) in nodes.iter().enumerate() {
                    if below(node, &keys) {
                        named[i] = true;
                        found = true;
                    } else if below(node, &unreadable) {
                        // A title whose number cannot be read may be this one.
                        named[i] = true;
                        unknown = true;
                    }
                }
                if *within {
                    unknown = true;
                }
                if !found {
                    if unreadable.is_empty() {
                        error = true;
                    } else {
                        unknown = true;
                    }
                }
            }
            Part::Opaque => unknown = true,
        }
    }
    // A node that no part names by number may be named by content. A part
    // that starts by number names only nodes below that number.
    let opaque = parts.iter().any(|p| matches!(p, Part::Opaque));
    if named.iter().any(|n| !n) && !opaque {
        error = true;
    }
    if error {
        Some(Class::Error)
    } else if unknown {
        Some(Class::Undetermined)
    } else {
        None
    }
}

/// The parts of a label, split at the words that join them.
fn split(label: &str) -> Vec<&str> {
    let mut parts = vec![label];
    for joiner in ["並びに", "並ニ", "及び", "及ヒ", "、"] {
        parts = parts.into_iter().flat_map(|p| p.split(joiner)).collect();
    }
    parts
}

#[cfg(test)]
mod tests;
