//! Recognition and comparison of heading labels and display numbers.
use crate::common::{markdown::plain_heading, number::Digits, structure::ARTICLE_RANK};
use regex::Regex;
use std::sync::LazyLock;

pub(super) const SEPARATORS: &[char] = &['の', 'ノ'];

pub(super) fn number(text: &str, separators: &[char], digits: Digits) -> Option<String> {
    let mut style = None;
    for c in text.chars().filter(|c| !separators.contains(c)) {
        let next = if c.is_ascii_digit() {
            0
        } else if ('０'..='９').contains(&c) {
            1
        } else {
            2
        };
        if style.is_some_and(|old| old != next) {
            return None;
        }
        style = Some(next);
    }
    crate::common::number::number(text, separators, digits)
}

pub(super) fn subitem_number(token: &str) -> (Option<String>, u8) {
    const IROHA: &str = "イロハニホヘトチリヌルヲワカヨタレソツネナラムウヰノオクヤマケフコエテアサキユメミシヱヒモセス";
    if token.chars().count() == 1 {
        if let Some(i) = IROHA.chars().position(|c| token.starts_with(c)) {
            return (Some((i + 1).to_string()), 1);
        }
    }
    if let Some(inner) = token.strip_prefix('（').and_then(|s| s.strip_suffix('）')) {
        let style = if inner.starts_with(|c: char| c.is_ascii_digit()) {
            2
        } else {
            3
        };
        return (number(inner, &[], Digits::Arabic), style);
    }
    (number(token, SEPARATORS, Digits::Ascii), 0)
}

pub(super) fn caption_ok(text: &str) -> bool {
    if !text.starts_with('（')
        || !text.ends_with('）')
        || !plain_heading(&format!("# {text}"), text)
    {
        return false;
    }
    let mut depth = 0usize;
    let mut previous_open = false;
    for (offset, c) in text.char_indices() {
        match c {
            '（' => {
                depth += 1;
                previous_open = true;
            }
            '）' => {
                if depth == 0 || previous_open {
                    return false;
                }
                depth -= 1;
                if depth == 0 && offset + c.len_utf8() != text.len() {
                    return false;
                }
                previous_open = false;
            }
            '\r' | '\n' => return false,
            _ => previous_open = false,
        }
    }
    depth == 0
}

pub(super) fn tail_ok(rank: usize, tail: &str) -> bool {
    if rank == ARTICLE_RANK {
        tail.is_empty() || caption_ok(tail)
    } else {
        crate::common::structure::tail_ok(rank, tail)
    }
}

/// A structural heading label: number, kind, branch numbers, rest.
pub(super) static HEADING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^第([^編章節款目条條]+)([編章節款目条條])((?:[のノ][^のノ 　（）]+)*)(.*)$")
        .expect("constant regex")
});
/// Split a deleted-article label without interpreting words inside captions.
pub(super) fn range_endpoints(label: &str) -> Option<(&str, &str)> {
    for connector in ["及び", "及ヒ", "乃至", "から"] {
        if let Some((start, end)) = label.split_once(connector) {
            let end = if connector == "から" {
                end.strip_suffix("まで")?
            } else {
                end
            };
            return Some((start, end));
        }
    }
    None
}

pub(super) fn bare_article(label: &str) -> Option<String> {
    let c = HEADING.captures(label)?;
    if !matches!(&c[2], "条" | "條") || !c[4].is_empty() {
        return None;
    }
    number(&format!("{}{}", &c[1], &c[3]), SEPARATORS, Digits::Any)
}

/// DISP-02 (loj/v1alpha5): the ends of the display number of items deleted
/// together (`十九及び二十`, `四から七まで`), both in kanji or both in ASCII
/// digits, branches included.
pub(super) fn item_range(token: &str) -> Option<(String, String)> {
    let (start, end) = range_endpoints(token)?;
    let ascii = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
    if ascii(start) != ascii(end) || token.chars().any(|c| ('０'..='９').contains(&c)) {
        return None;
    }
    let one = |s: &str| number(s, SEPARATORS, Digits::Any);
    Some((one(start)?, one(end)?))
}

/// Canonical components have no leading zeroes, so length then lexical order
/// compares each component numerically.
pub(super) fn compare_numbers(left: &str, right: &str) -> std::cmp::Ordering {
    components(left).cmp(components(right))
}

/// The components of a canonical number, in the order of HEAD-04.
pub(super) fn components(number: &str) -> impl Iterator<Item = (usize, &str)> {
    number.split('-').map(|n| (n.len(), n))
}

/// HEAD-03: `附`, zero or more U+3000, `則`. Other spacing is reported, not ignored.
pub(super) enum Supplement {
    No,
    Valid,
    BadSpacing,
}
pub(super) fn supplement_label(label: &str) -> Supplement {
    let Some(middle) = label.strip_prefix('附').and_then(|s| s.strip_suffix('則')) else {
        return Supplement::No;
    };
    if middle.chars().all(|c| c == '\u{3000}') {
        Supplement::Valid
    } else if middle.chars().all(char::is_whitespace) {
        Supplement::BadSpacing
    } else {
        Supplement::No
    }
}
