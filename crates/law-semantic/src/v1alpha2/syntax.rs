//! Semantic construction for loj/v1alpha2 (HEAD, DIR, DISP, AST, SRC, ID,
//! PARA, TABLE, PRE). Derived from the v1alpha1 builder.
#[cfg(test)]
use super::directives::marker;
use super::directives::{parse_marker, Container, Marker};
use super::kind::Kind;
use super::ruby::Rubies;
use super::Context;
use crate::common::{
    markdown::{bare, incomplete_split_blocks, line_end, plain_heading},
    number::Digits,
    structure::{tokens, Token, ARTICLE_RANK, ATX},
};
use serde_json::{json, Value};
use std::{collections::HashSet, ops::Range};

mod heading;
mod scope;
mod validation;

pub(crate) use scope::{align as align_scope, align_gap, Rules as ScopeRules};

use heading::{
    bare_article, caption_ok, compare_numbers, item_range, number, range_endpoints, subitem_number,
    supplement_label, tail_ok, Supplement, HEADING, SEPARATORS,
};
use validation::{check_overlaps, structure};

/// ID-01 (loj/v1alpha5): the segment of a classification without a number.
const UNNUMBERED: &str = "unnumbered";

/// Open containers at once; the deepest valid nesting is under 20.
const MAX_DEPTH: usize = 64;

/// Unicode 15.1 White_Space, fixed for MD-04 (25 code points).
pub(super) fn white_space(c: char) -> bool {
    matches!(c, '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{0085}' | '\u{00a0}' |
        '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' |
        '\u{202f}' | '\u{205f}' | '\u{3000}')
}
/// A byte range of one source file.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Position {
    path: String,
    start: usize,
    end: usize,
}
impl Position {
    fn to_json(&self) -> Value {
        json!({"path":self.path,"start":self.start,"end":self.end})
    }
}
/// The source fragments that one run of own text was read from, in order.
/// There is always at least one.
#[derive(Clone, Debug)]
struct Fragments {
    first: Position,
    rest: Vec<Position>,
}
impl Fragments {
    fn new(first: Position) -> Self {
        Fragments {
            first,
            rest: Vec::new(),
        }
    }
    fn push(&mut self, position: Position) {
        self.rest.push(position);
    }
    fn first(&self) -> &Position {
        &self.first
    }
    fn last(&self) -> &Position {
        self.rest.last().unwrap_or(&self.first)
    }
    fn iter(&self) -> impl Iterator<Item = &Position> {
        std::iter::once(&self.first).chain(&self.rest)
    }
    /// Map a concatenated text offset back to its original source fragment.
    fn locate(&self, mut offset: usize, length: usize) -> Position {
        for p in self.iter() {
            let size = p.end - p.start;
            if offset < size {
                let start = p.start + offset;
                return Position {
                    path: p.path.clone(),
                    start,
                    end: start.saturating_add(length).min(p.end),
                };
            }
            offset -= size;
        }
        let last = self.last();
        Position {
            path: last.path.clone(),
            start: last.end,
            end: last.end,
        }
    }
}
#[derive(Clone)]
enum Content {
    /// Own text and where it was read from.
    Text(String, Fragments),
    Node(usize),
}
struct Node {
    kind: Kind,
    id: String,
    number: Option<String>,
    display: String,
    level: usize,
    /// HEAD-04: a deleted article. DISP-02 (loj/v1alpha5): a paragraph, item
    /// or subitem with `status=deleted`.
    deleted: bool,
    /// The line of the opening marker, or for a heading with `numbering=none`
    /// the line of its `heading` marker (SRC-01).
    marker: Range<usize>,
    /// HEAD-06 (loj/v1alpha5): a marked heading whose kind and number are not
    /// decided (DIR-01), and the article that holds what follows it. Neither
    /// is a finding of its own.
    undecided: bool,
    rank: usize,
    implicit: bool,
    caption_present: bool,
    /// PARA-02 (loj/v1alpha4): the caption line, read before rubies are
    /// replaced, holds a ruby tag.
    caption_ruby: bool,
    /// DISP-01 (loj/v1alpha4): the code points of a display number written
    /// without a separator.
    display_length: Option<usize>,
    caption: Option<String>,
    key: Option<String>,
    header: bool,
    rowspan: Option<u64>,
    colspan: Option<u64>,
    own_length: usize,
    content: Vec<Content>,
    /// RUBY-02: `{offset, base, text}` of each ruby of the own text.
    rubies: Vec<Value>,
    path: String,
    span: Range<usize>,
}
impl Node {
    fn new(
        kind: Kind,
        id: String,
        number: Option<String>,
        display: String,
        path: &str,
        span: Range<usize>,
    ) -> Self {
        Self {
            kind,
            id,
            number,
            display,
            level: 0,
            deleted: false,
            marker: span.clone(),
            undecided: false,
            rank: 0,
            implicit: false,
            caption_present: false,
            caption_ruby: false,
            display_length: None,
            caption: None,
            key: None,
            header: false,
            rowspan: None,
            colspan: None,
            own_length: 0,
            content: Vec::new(),
            rubies: Vec::new(),
            path: path.into(),
            span,
        }
    }
    fn children<'a>(&'a self, nodes: &'a [Node], kind: Kind) -> impl Iterator<Item = usize> + 'a {
        self.content.iter().filter_map(move |c| match c {
            Content::Node(i) if nodes[*i].kind == kind => Some(*i),
            _ => None,
        })
    }
}
fn export(nodes: &[Node], index: usize) -> Value {
    let n = &nodes[index];
    let content: Vec<_> = n
        .content
        .iter()
        .map(|c| match c {
            Content::Text(t, _) => json!({"text":t}),
            Content::Node(i) => export(nodes, *i),
        })
        .collect();
    let mut v = json!({"kind":n.kind.as_str(),"id":n.id,"number":n.number,"display":n.display,"content":content});
    match n.kind {
        Kind::Article => v["status"] = json!(if n.deleted { "deleted" } else { "active" }),
        Kind::Subitem => v["level"] = json!(n.level),
        Kind::Paragraph => {
            v["numbering"] = json!(if n.implicit { "implicit" } else { "explicit" });
            if let Some(caption) = &n.caption {
                v["caption"] = json!(caption);
            }
        }
        // AMEND-01: `explicit` stands for an omitted `instruction`.
        Kind::Amendment => {
            v["instruction"] = json!(if n.implicit { "implicit" } else { "explicit" })
        }
        Kind::Row => {
            v["key"] = json!(n.key);
            if n.header {
                v["role"] = json!("header");
            }
        }
        Kind::Cell => {
            if let Some(r) = n.rowspan {
                v["rowspan"] = json!(r);
            }
            if let Some(c) = n.colspan {
                v["colspan"] = json!(c);
            }
        }
        _ => {}
    }
    // DISP-02: only a deleted paragraph, item or subitem has a status.
    if n.deleted && matches!(n.kind, Kind::Paragraph | Kind::Item | Kind::Subitem) {
        v["status"] = json!("deleted");
    }
    if !n.rubies.is_empty() {
        v["rubies"] = json!(n.rubies);
    }
    v
}
fn add(
    nodes: &mut Vec<Node>,
    parent: usize,
    node: Node,
    ctx: &mut Context,
    ids: &mut HashSet<String>,
) -> usize {
    if !ids.insert(node.id.clone()) {
        let rule = if node.rank > 0 {
            "HEAD-02"
        } else if node.kind == Kind::Row {
            "TABLE-02"
        } else if matches!(node.kind, Kind::Preamble | Kind::EnactStatement | Kind::Toc) {
            if node.kind == Kind::Toc {
                "TOC-01"
            } else if node.kind == Kind::Preamble {
                "PRE-01"
            } else {
                "PRE-02"
            }
        } else if node.kind == Kind::Figure {
            "FIG-01"
        } else {
            "DIR-02"
        };
        ctx.diag(
            rule,
            "Duplicate scoped number or key",
            &node.path,
            node.span.start,
            node.span.end,
        );
        ctx.diag(
            "AST-02",
            "Duplicate logical ID",
            &node.path,
            node.span.start,
            node.span.end,
        );
    }
    let i = nodes.len();
    let front = matches!(node.kind, Kind::Preamble | Kind::EnactStatement | Kind::Toc);
    nodes.push(node);
    if front {
        // AST-01: EnactStatement, Preamble, then MainProvision.
        let at = nodes[parent]
            .content
            .iter()
            .take_while(|c| matches!(c, Content::Node(j) if matches!(nodes[*j].kind, Kind::EnactStatement | Kind::Preamble | Kind::Toc)))
            .count();
        nodes[parent].content.insert(at, Content::Node(i));
    } else {
        nodes[parent].content.push(Content::Node(i));
    }
    i
}
fn text(
    nodes: &mut [Node],
    index: usize,
    source: &str,
    path: &str,
    span: Range<usize>,
    ctx: &mut Context,
) {
    if span.is_empty() {
        return;
    }
    if matches!(nodes[index].kind, Kind::Table | Kind::Row) {
        // DIR-02: only blank lines directly inside Table and Row; never stored.
        if !source[span.clone()].trim_matches(white_space).is_empty() {
            ctx.diag(
                "DIR-02",
                "Text directly inside a table or row",
                path,
                span.start,
                span.end,
            );
        }
        return;
    }
    let node = &mut nodes[index];
    stray_tags(node, source, path, &span, ctx);
    let mut cursor = span.start;
    let first = ctx.links.partition_point(|link| link.span.end <= cursor);
    for link in ctx.links[first..]
        .iter()
        .take_while(|link| link.span.start < span.end)
    {
        if crate::cancellation::checkpoint() {
            return;
        }
        append(node, source, path, cursor..link.span.start, &ctx.rubies);
        let kept = link.project(
            source,
            span.clone(),
            node.own_length,
            &node.id,
            path,
            &ctx.rubies,
            &mut ctx.marks,
        );
        append(node, source, path, kept, &ctx.rubies);
        cursor = link.span.end;
    }
    append(node, source, path, cursor..span.end, &ctx.rubies);
}

/// RUBY-01: each ruby tag of a body is a part of a ruby. Tags in the caption
/// line of a paragraph are PARA-02 instead. Tags with no ruby between them
/// on one line are one finding.
fn stray_tags(node: &mut Node, source: &str, path: &str, span: &Range<usize>, ctx: &mut Context) {
    let tags = ctx.rubies.tags_in(span);
    if tags.is_empty() {
        return;
    }
    let mut caption = 0..0;
    if node.caption_present
        && node
            .content
            .iter()
            .all(|c| matches!(c, Content::Text(t, _) if t.trim_matches(white_space).is_empty()))
    {
        let mut start = span.start;
        for line in source[span.clone()].split_inclusive('\n') {
            if !line.trim_matches(white_space).is_empty() {
                caption = start..start + line.len();
                break;
            }
            start += line.len();
        }
    }
    let mut stray: Vec<Range<usize>> = Vec::new();
    let mut joined = false;
    for (tag, valid) in tags {
        if caption.contains(&tag.start) {
            node.caption_ruby = true;
            continue;
        }
        if *valid {
            joined = false;
            continue;
        }
        match stray.last_mut() {
            Some(last) if joined && !source[last.end..tag.start].contains('\n') => {
                last.end = tag.end;
            }
            _ => stray.push(tag.clone()),
        }
        joined = true;
    }
    for tag in stray {
        ctx.diag(
            "RUBY-01",
            "Ruby tag that is not part of <ruby>base<rt>reading</rt></ruby>",
            path,
            tag.start,
            tag.end,
        );
    }
}

/// RUBY-02: append own text with each ruby replaced by its base.
fn append(node: &mut Node, source: &str, path: &str, span: Range<usize>, rubies: &Rubies) {
    let mut cursor = span.start;
    for ruby in rubies.forms_in(&span) {
        append_source(node, source, path, cursor..ruby.span.start);
        node.rubies.push(json!({
            "offset": node.own_length,
            "base": source[ruby.base.clone()],
            "text": source[ruby.text.clone()],
        }));
        append_source(node, source, path, ruby.base.clone());
        cursor = ruby.span.end;
    }
    append_source(node, source, path, cursor..span.end);
}

fn append_source(node: &mut Node, source: &str, path: &str, span: Range<usize>) {
    if span.is_empty() {
        return;
    }
    node.own_length += source[span.clone()].chars().count();
    let position = Position {
        path: path.into(),
        start: span.start,
        end: span.end,
    };
    if let Some(Content::Text(t, p)) = node.content.last_mut() {
        t.push_str(&source[span]);
        p.push(position);
    } else {
        node.content
            .push(Content::Text(source[span].into(), Fragments::new(position)));
    }
}

/// Close a container: own-text (DIR-02), children counts and display (DISP-01).
fn close(nodes: &mut [Node], index: usize, ctx: &mut Context) {
    let kind = nodes[index].kind;
    if matches!(kind, Kind::Amendment | Kind::AmendmentContent) {
        // AMEND-01/02 check the shape on the finished tree.
        return;
    }
    if matches!(kind, Kind::Table | Kind::Row) {
        let child = if kind == Kind::Table {
            Kind::Row
        } else {
            Kind::Cell
        };
        if nodes[index].children(nodes, child).next().is_none() {
            let n = &nodes[index];
            ctx.diag(
                "DIR-02",
                if kind == Kind::Table {
                    "Table requires a row"
                } else {
                    "Row requires a cell"
                },
                &n.path,
                n.span.start,
                n.span.end,
            );
        }
        return;
    }
    let n = &mut nodes[index];
    if n.deleted {
        return close_deleted(n, ctx);
    }
    let first = n
        .content
        .iter()
        .take_while(|c| !n.caption_present || !matches!(c, Content::Node(_)))
        .find_map(|c| {
            if let Content::Text(t, p) = c {
                (!t.trim_matches(white_space).is_empty()).then_some((t, p))
            } else {
                None
            }
        });
    let Some((t, positions)) = first else {
        ctx.diag(
            if n.caption_present {
                "PARA-02"
            } else {
                "DIR-02"
            },
            "Container has no own non-whitespace text",
            &n.path,
            n.span.start,
            n.span.end,
        );
        return;
    };
    // DISP-01 applies to explicit paragraphs, items and subitems only.
    if !matches!(kind, Kind::Paragraph | Kind::Item | Kind::Subitem) {
        return;
    }
    let mut offset = 0;
    let mut first_line = "";
    let mut first_line_bytes = 0;
    let mut caption_span = None;
    for line in t.split_inclusive('\n') {
        if !line.trim_matches(white_space).is_empty() {
            if n.caption_present && caption_span.is_none() {
                let caption = bare(line);
                n.caption = Some(caption.into());
                caption_span = Some((offset, line.len()));
                if n.caption_ruby || !caption_ok(caption) {
                    let p = positions.locate(offset, line.len());
                    ctx.diag(
                        "PARA-02",
                        "Invalid paragraph caption",
                        &p.path,
                        p.start,
                        p.end,
                    );
                }
                offset += line.len();
                continue;
            }
            first_line = bare(line);
            first_line_bytes = line.len();
            break;
        }
        offset += line.len();
    }
    if n.caption_present && first_line.is_empty() {
        let first = positions.first();
        let (offset, length) = caption_span.unwrap_or((0, first.end - first.start));
        let p = positions.locate(offset, length);
        ctx.diag(
            "PARA-02",
            "Paragraph caption requires following body text before its children",
            &p.path,
            p.start,
            p.end,
        );
    }
    // DISP-01 (loj/v1alpha4): a display number written without a separator
    // is its first `display-length` code points; it is never on an implicit
    // paragraph, and never before a separator.
    let line_at = |ctx: &mut Context, message: &str| {
        let pos = positions.locate(offset, first_line_bytes);
        ctx.diag("DISP-01", message, &pos.path, pos.start, pos.end);
    };
    if n.implicit {
        if n.display_length.is_some() {
            line_at(ctx, "display-length on an implicitly numbered paragraph");
        }
        return;
    }
    let (token, separated) = display_token(first_line, n.display_length);
    if separated && n.display_length.is_some() {
        line_at(ctx, SEPARATOR_AFTER_LENGTH);
    }
    let parsed = display_number(kind, token, ctx.version);
    // A first paragraph with `display-length` places its display number.
    let omitted = kind == Kind::Paragraph
        && n.number.as_deref() == Some("1")
        && parsed.is_none()
        && n.display_length.is_none();
    if !omitted {
        n.display = token.into();
    }
    if !omitted
        && (parsed != n.number
            || first_line
                .get(token.len()..)
                .is_none_or(|r| r.trim_matches(white_space).is_empty()))
    {
        // Locate this line even when own text has multiple source fragments.
        let pos = positions.locate(offset, first_line_bytes);
        ctx.diag(
            "DISP-01",
            "Display number missing or inconsistent",
            &pos.path,
            pos.start,
            pos.end,
        );
    }
}

const SEPARATOR_AFTER_LENGTH: &str = "display-length on a display number followed by a separator";

/// DISP-01: the display token at the start of a line, which ends at a
/// separator or has the given `display-length`, and whether a separator
/// follows it.
fn display_token(line: &str, length: Option<usize>) -> (&str, bool) {
    let end = match length {
        Some(length) => line.char_indices().nth(length).map(|(i, _)| i),
        None => line.find([' ', '　']),
    };
    let (token, rest) = line.split_at(end.unwrap_or(line.len()));
    (token, rest.starts_with([' ', '　']))
}

/// DISP-01: the canonical number of the display token of a paragraph, item
/// or subitem.
fn display_number(kind: Kind, token: &str, version: super::Version) -> Option<String> {
    let digits = match kind {
        Kind::Paragraph => Digits::Arabic,
        Kind::Subitem => Digits::Ascii,
        _ => Digits::Any,
    };
    if kind == Kind::Subitem {
        subitem_number(token).0
    } else if let Some(rank) = token
        .strip_prefix('第')
        .filter(|_| kind == Kind::Item && version.ranked_items())
    {
        // loj/v1alpha3 DISP-01: `第` and exactly one kanji component, no
        // branch. The display keeps `第`; only the number drops it.
        number(rank, &[], Digits::Kanji)
    } else if kind == Kind::Item && token.chars().any(|c| ('０'..='９').contains(&c)) {
        None
    } else {
        number(token, SEPARATORS, digits)
    }
}

/// DISP-02 (loj/v1alpha5): a paragraph, item or subitem with `status=deleted`
/// has one line, its display number and `削除`, and no children. The node
/// keeps the display number only. Violations are located at the opening
/// marker, except a display number that does not fit DISP-01, which is
/// located at its line.
fn close_deleted(n: &mut Node, ctx: &mut Context) {
    let path = n.path.clone();
    let marker = n.marker.clone();
    let invalid = |ctx: &mut Context, message: &str| {
        ctx.diag("DISP-02", message, &path, marker.start, marker.end);
    };
    if n.implicit || n.caption_present {
        return invalid(
            ctx,
            "A deleted paragraph has an explicit number and no caption",
        );
    }
    let children = n.content.iter().any(|c| matches!(c, Content::Node(_)));
    if children {
        return invalid(ctx, "Deleted text has no children");
    }
    // `text` appends adjacent fragments to one run, so without children there
    // is at most one.
    let Some(Content::Text(t, positions)) = n.content.first() else {
        return invalid(ctx, "Deleted text is a display number and 削除");
    };
    let mut offset = 0;
    let mut lines = Vec::new();
    for line in t.split_inclusive('\n') {
        if !line.trim_matches(white_space).is_empty() {
            lines.push((offset, line));
        }
        offset += line.len();
    }
    let Some(&(offset, line)) = lines.first() else {
        return invalid(ctx, "Deleted text is a display number and 削除");
    };
    let text = bare(line);
    let (token, separated) = display_token(text, n.display_length);
    let declared = n.number.as_deref();
    let range = declared.is_some_and(|v| v.contains(':'));
    let parsed = if range {
        item_range(token).map(|(a, b)| format!("{a}:{b}"))
    } else {
        display_number(n.kind, token, ctx.version)
    };
    // DISP-01: a first paragraph may have no display number, but not a
    // deleted one.
    if n.kind == Kind::Paragraph
        && declared == Some("1")
        && parsed.is_none()
        && n.display_length.is_none()
    {
        return invalid(ctx, "A deleted paragraph has a display number");
    }
    let mismatch = if separated && n.display_length.is_some() {
        Some(SEPARATOR_AFTER_LENGTH)
    } else if !range && parsed.as_deref() != declared {
        Some("Display number missing or inconsistent")
    } else {
        None
    };
    if let Some(message) = mismatch {
        let p = positions.locate(offset, line.len());
        ctx.diag("DISP-01", message, &p.path, p.start, p.end);
    }
    let rest = &text[token.len()..];
    let rest = if n.display_length.is_some() {
        rest
    } else {
        rest.trim_start_matches([' ', '　'])
    };
    let message = if range && parsed.as_deref() != declared {
        Some("The display number of deleted items is not their range")
    } else if range
        && declared
            .and_then(|v| v.split_once(':'))
            .is_some_and(|(a, b)| !compare_numbers(a, b).is_lt())
    {
        Some("The range of deleted items must increase")
    } else if rest != "削除" || lines.len() > 1 {
        Some("Deleted text is exactly 削除 after the display number")
    } else if !n.rubies.is_empty()
        // The marks of a container are the last ones while it is closed.
        || ctx.marks.iter().rev().take_while(|m| m.node == n.id).next().is_some()
    {
        // The notation would be lost with the text.
        Some("Deleted text holds no ruby or reference mark")
    } else {
        None
    };
    n.display = token.into();
    if let Some(message) = message {
        return invalid(ctx, message);
    }
    if mismatch.is_none() {
        n.content.clear();
        n.own_length = 0;
    }
}

/// DIR-02: whether the container that `open` starts may be a child of `p`.
fn valid_parent(open: &Container, p: &Node) -> bool {
    match open {
        // PARA-03: a main provision without articles; AMEND-02: an amendment content.
        Container::Paragraph { .. } => matches!(
            p.kind,
            Kind::Article
                | Kind::SupplementaryProvision
                | Kind::MainProvision
                | Kind::AmendmentContent
        ),
        Container::Item { .. } => matches!(p.kind, Kind::Paragraph | Kind::AmendmentContent),
        // AMEND-02: any level directly in an amendment content.
        Container::Subitem { .. } if p.kind == Kind::AmendmentContent => true,
        Container::Subitem { level: 1, .. } => p.kind == Kind::Item,
        Container::Subitem { level, .. } => p.kind == Kind::Subitem && p.level + 1 == *level,
        // LIST-01: a list holds text only, so a list in a list is a parent error.
        Container::Table { .. } if p.kind == Kind::AppendedMaterial => true,
        Container::List { .. } | Container::Table { .. } => matches!(
            p.kind,
            Kind::Paragraph | Kind::Item | Kind::Subitem | Kind::AmendmentContent
        ),
        Container::Row { .. } => p.kind == Kind::Table,
        Container::Cell { .. } => p.kind == Kind::Row,
        // AMEND-01; an amendment inside a content is AMEND-02, not a parent error.
        Container::Amendment { .. } => {
            matches!(p.kind, Kind::Paragraph | Kind::Item | Kind::Subitem)
        }
        Container::AmendmentContent => p.kind == Kind::Amendment,
        // FIG-01; `container` refuses one anywhere in an amendment content.
        Container::Figure { .. } => matches!(
            p.kind,
            Kind::Paragraph | Kind::Item | Kind::Subitem | Kind::AppendedMaterial
        ),
    }
}

/// The document being read and the state that ends with it.
struct Document<'a> {
    path: &'a str,
    source: &'a str,
    /// Node of the scope (main, a supplement or an appendix) the file belongs to.
    scope: usize,
    /// This is the first file of its scope.
    first: bool,
    appendix: bool,
    supplementary: bool,
    /// The scope heading (`附則`, or the appendix title) has been read.
    special_heading: bool,
    /// The article that following markers belong to.
    article: Option<usize>,
    /// Open containers, innermost last.
    stack: Vec<usize>,
    /// Open amendment contents, innermost last (AMEND-02).
    frames: Vec<Frame>,
    /// End of the last structural line that was handled.
    cursor: usize,
    /// HEAD-05: a `heading` marker waiting for the heading on its next line.
    heading_marker: Option<HeadingMarker>,
}

/// HEAD-05: the kind and number that a `heading` marker gives, and its line.
struct HeadingMarker {
    kind: Kind,
    number: MarkedNumber,
    span: Range<usize>,
}

enum MarkedNumber {
    /// HEAD-05: `number`.
    Given(String),
    /// HEAD-06 (loj/v1alpha5): `numbering=none`.
    None,
    /// HEAD-06: the attributes do not decide the kind and number, which has
    /// been reported under DIR-01.
    Undecided,
}

impl HeadingMarker {
    /// HEAD-05: where a marker stands and what it is attached to, or HEAD-06
    /// for a heading that `numbering=none` cannot mark.
    fn violation(&self, rule: &str, message: &str, path: &str, ctx: &mut Context) {
        if !matches!(self.number, MarkedNumber::Undecided) {
            ctx.diag(rule, message, path, self.span.start, self.span.end);
        }
    }
}

/// The depth of a classification, or of an article.
fn heading_rank(kind: Kind) -> usize {
    match kind {
        Kind::Part => 1,
        Kind::Chapter => 2,
        Kind::Section => 3,
        Kind::Subsection => 4,
        Kind::Division => 5,
        _ => ARTICLE_RANK,
    }
}

/// AMEND-02: an open amendment content is a scope of its own for its
/// classifications and articles.
struct Frame {
    content: usize,
    groups: Vec<usize>,
    article: Option<usize>,
}

impl Document<'_> {
    /// The open amendment content when it is the innermost container.
    fn content_frame(&self, nodes: &[Node]) -> Option<&Frame> {
        let innermost = *self.stack.last()?;
        (nodes[innermost].kind == Kind::AmendmentContent)
            .then(|| self.frames.last())
            .flatten()
    }
}

/// MAN-03: how a later file of a scope begins, and how a nonfinal appendix
/// file ends. `continued` says that the next file belongs to the same scope.
fn file_boundaries(
    doc: &Document,
    tokens: &[Token],
    continued: bool,
    paragraph_form: bool,
    ctx: &mut Context,
) {
    let (path, source) = (doc.path, doc.source);
    // A main provision in the paragraph form has one file (PARA-03), which
    // is reported there instead.
    if !doc.first && !doc.appendix && !paragraph_form {
        let starts_with_structure = tokens.first().is_some_and(|t| {
            t.heading
                && source[..t.span.start].trim_matches(white_space).is_empty()
                && ATX
                    .captures(bare(&source[t.span.clone()]))
                    .is_some_and(|c| HEADING.is_match(&c[1]))
        });
        if !starts_with_structure {
            ctx.diag(
                "MAN-03",
                "Subsequent file must start with an article or classification heading",
                path,
                0,
                line_end(source, 0),
            );
        }
    }
    if doc.appendix {
        if !doc.first && source.trim_matches(white_space).is_empty() {
            ctx.diag(
                "MAN-03",
                "Subsequent appendix file must contain nonblank text",
                path,
                0,
                source.len(),
            );
        }
        if continued {
            for span in incomplete_split_blocks(source) {
                ctx.diag(
                    "MAN-03",
                    "Nonfinal appendix block requires an explicit terminator",
                    path,
                    span.start,
                    span.end,
                );
            }
        }
    }
}

/// The tree under construction and the state that spans documents.
struct Builder<'a> {
    law: &'a str,
    nodes: Vec<Node>,
    ids: HashSet<String>,
    /// Scope name (`main`, `supplement/…`, `appendix/…`) to its node.
    scopes: std::collections::HashMap<String, usize>,
    main: usize,
    /// Open classification headings (Part to Division) of the current scope.
    groups: Vec<usize>,
    /// Scope name of the previous document.
    previous: String,
    visited: HashSet<String>,
    structured_appendices: HashSet<usize>,
    // PRE-01/02: only before the first structural heading of the main scope.
    main_heading_seen: bool,
    preamble_seen: bool,
}

impl<'a> Builder<'a> {
    /// The law node and one node per scope of the manifest.
    fn new(manifest: &'a Value, ctx: &mut Context) -> Self {
        let law = manifest["law"]["id"]
            .as_str()
            .expect("a string by the manifest schema");
        let mut nodes = vec![Node::new(
            Kind::Law,
            law.into(),
            None,
            manifest["law"]["title"]
                .as_str()
                .expect("a string by the manifest schema")
                .into(),
            "",
            0..0,
        )];
        let mut ids = HashSet::from([law.to_owned()]);
        let mut scopes = std::collections::HashMap::new();
        let main = add(
            &mut nodes,
            0,
            Node::new(
                Kind::MainProvision,
                format!("{law}/main"),
                None,
                String::new(),
                "",
                0..0,
            ),
            ctx,
            &mut ids,
        );
        scopes.insert("main".to_owned(), main);
        for (field, prefix, kind) in [
            ("supplements", "supplement", Kind::SupplementaryProvision),
            ("appendices", "appendix", Kind::AppendedMaterial),
        ] {
            if let Some(a) = manifest[field].as_array() {
                for s in a {
                    let scope = format!(
                        "{prefix}/{}",
                        s["key"].as_str().expect("a string by the manifest schema")
                    );
                    let i = add(
                        &mut nodes,
                        0,
                        Node::new(
                            kind,
                            format!("{law}/{scope}"),
                            None,
                            if prefix == "supplement" {
                                String::new()
                            } else {
                                s["title"]
                                    .as_str()
                                    .expect("a string by the manifest schema")
                                    .into()
                            },
                            "",
                            0..0,
                        ),
                        ctx,
                        &mut ids,
                    );
                    scopes.insert(scope, i);
                }
            }
        }
        Builder {
            law,
            nodes,
            ids,
            scopes,
            main,
            groups: Vec::new(),
            previous: String::new(),
            visited: HashSet::new(),
            structured_appendices: HashSet::new(),
            main_heading_seen: false,
            preamble_seen: false,
        }
    }

    /// Read document `index` into the tree.
    fn read(&mut self, documents: &[(String, String, String)], index: usize, ctx: &mut Context) {
        let (path, source, scope_name) = &documents[index];
        let Some(&scope) = self.scopes.get(scope_name) else {
            return;
        };
        if self.previous != *scope_name {
            self.groups.clear();
        }
        self.previous = scope_name.clone();
        let first = self.visited.insert(scope_name.clone());
        let appendix = self.nodes[scope].kind == Kind::AppendedMaterial;
        let mut doc = Document {
            path,
            source,
            scope,
            first,
            appendix,
            supplementary: self.nodes[scope].kind == Kind::SupplementaryProvision,
            special_heading: appendix && !first,
            article: None,
            stack: Vec::new(),
            frames: Vec::new(),
            cursor: 0,
            heading_marker: None,
        };
        let tokens = tokens(source);
        let continued = documents
            .get(index + 1)
            .is_some_and(|(_, _, next)| next == scope_name);
        let paragraph_form = scope == self.main && self.main_paragraphs();
        file_boundaries(&doc, &tokens, continued, paragraph_form, ctx);
        for token in &tokens {
            if crate::cancellation::checkpoint() {
                ctx.incomplete = true;
                break;
            }
            let span = &token.span;
            // MAX_DEPTH bounds the recursion of `export`: amendments inside
            // contents (AMEND-02) are kept in the tree, so nesting is otherwise
            // unbounded. A valid package stays far below it.
            if self.nodes.len() >= 20_000 || span.len() > 4096 || doc.stack.len() >= MAX_DEPTH {
                ctx.incomplete = true;
                ctx.diag(
                    "AST-01",
                    "Implementation limit: 20000 nodes, 4096-byte structural token or 64 open containers",
                    path,
                    span.start,
                    span.end,
                );
                break;
            }
            if span.start < doc.cursor {
                continue;
            }
            // HEAD-05: a `heading` marker applies only to a heading on the
            // very next line.
            if let Some(marker) = doc.heading_marker.take() {
                // The marker's span is its line with the terminator.
                if token.heading && marker.span.end == span.start {
                    doc.heading_marker = Some(marker);
                } else {
                    marker.violation(
                        "HEAD-05",
                        "heading marker must be followed by a heading on the next line",
                        path,
                        ctx,
                    );
                }
            }
            let before = doc.cursor..span.start;
            if let Some(frame) = doc
                .content_frame(&self.nodes)
                .filter(|f| f.article.is_some() || !f.groups.is_empty())
            {
                // AMEND-02: after a heading in a content, text belongs to its
                // article as at document level (a deleted article, or MD-03).
                let article = frame.article;
                outside(&mut self.nodes, article, source, path, before, ctx);
            } else if let Some(&i) = doc.stack.last() {
                text(&mut self.nodes, i, source, path, before, ctx);
            } else if appendix && doc.special_heading {
                text(&mut self.nodes, scope, source, path, before, ctx);
            } else {
                outside(&mut self.nodes, doc.article, source, path, before, ctx);
            }
            if token.heading {
                if let Some(toc) = doc
                    .stack
                    .last()
                    .map(|i| &self.nodes[*i])
                    .filter(|node| node.kind == Kind::Toc)
                {
                    // A heading violates both container nesting and the opaque Toc content rule.
                    ctx.diag(
                        "DIR-02",
                        "ATX heading inside Toc container",
                        path,
                        toc.span.start,
                        toc.span.end,
                    );
                    ctx.diag(
                        "TOC-01",
                        "TOC content must not use structural headings",
                        path,
                        span.start,
                        span.end,
                    );
                    doc.cursor = span.end;
                    continue;
                }
                self.heading(&mut doc, token, ctx);
            } else {
                self.reserved_marker(&mut doc, span, ctx);
            }
            doc.cursor = span.end;
        }
        self.end_of_file(doc, ctx);
    }

    /// The text after the last structural line, and what the file left open.
    fn end_of_file(&mut self, doc: Document, ctx: &mut Context) {
        let (path, source) = (doc.path, doc.source);
        if let Some(marker) = &doc.heading_marker {
            marker.violation(
                "HEAD-05",
                "heading marker must be followed by a heading on the next line",
                path,
                ctx,
            );
        }
        let rest = doc.cursor..source.len();
        if let Some(&i) = doc.stack.last() {
            text(&mut self.nodes, i, source, path, rest, ctx);
        } else if doc.appendix {
            text(&mut self.nodes, doc.scope, source, path, rest, ctx);
        } else {
            outside(&mut self.nodes, doc.article, source, path, rest, ctx);
        }
        for i in doc.stack {
            ctx.diag(
                "DIR-02",
                "Unclosed marker at file boundary",
                path,
                self.nodes[i].span.start,
                self.nodes[i].span.end,
            );
        }
        if doc.first && (doc.supplementary || doc.appendix) && !doc.special_heading {
            ctx.diag(
                "HEAD-03",
                "Required initial scope heading missing",
                path,
                0,
                line_end(source, 0),
            );
        }
    }

    /// A heading line (HEAD-01, HEAD-03, MD-03).
    fn heading(&mut self, doc: &mut Document, token: &Token, ctx: &mut Context) {
        let (path, source, span) = (doc.path, doc.source, &token.span);
        let marker = doc.heading_marker.take();
        let unattached = |marker: Option<HeadingMarker>, why: &str, ctx: &mut Context| {
            if let Some(m) = marker {
                m.violation("HEAD-05", why, path, ctx);
            }
        };
        if doc.appendix && (!doc.first || doc.special_heading) {
            unattached(marker, "heading marker on a heading of appendix text", ctx);
            // An additional heading is text, but cannot cross an open table.
            for i in doc.stack.drain(..) {
                ctx.diag(
                    "DIR-02",
                    "Unclosed before heading",
                    path,
                    self.nodes[i].span.start,
                    self.nodes[i].span.end,
                );
            }
            text(&mut self.nodes, doc.scope, source, path, span.clone(), ctx);
            return;
        }
        // AMEND-02: a heading directly in an amendment content is one of its
        // classifications or articles, and closes none of the open markers.
        let in_content = doc.content_frame(&self.nodes).is_some();
        if doc.scope == self.main && !in_content {
            self.main_heading_seen = true;
        }
        if !doc.stack.is_empty() && !in_content {
            ctx.diag(
                "MD-03",
                "Heading inside explicit container",
                path,
                span.start,
                span.end,
            );
            for i in doc.stack.drain(..) {
                ctx.diag(
                    "DIR-02",
                    "Unclosed before heading",
                    path,
                    self.nodes[i].span.start,
                    self.nodes[i].span.end,
                );
            }
        }
        let raw = bare(&source[span.clone()]);
        let ruby = !ctx.rubies.tags_in(span).is_empty();
        // RUBY-01: the title of an appendix is compared as it is, and the
        // label of a marked heading is not checked, so a ruby tag in them
        // is reported here and the heading is still read.
        let unchecked = ruby && (doc.appendix || marker.is_some());
        if unchecked {
            ctx.diag(
                "RUBY-01",
                "Ruby tag in an appendix title or a marked heading",
                path,
                span.start,
                span.end,
            );
        }
        let label = ATX
            .captures(raw)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str())
            .filter(|l| {
                unchecked
                    || (token.plain && !l.ends_with(char::is_whitespace) && plain_heading(raw, l))
            });
        let Some(label) = label else {
            unattached(
                marker,
                "heading marker on a line that is not a structural heading",
                ctx,
            );
            // RUBY-01: a ruby in a supplement heading is HEAD-03.
            let supplement = ruby && {
                let line = ctx.rubies.strip(source, span);
                let label = bare(&line).trim_start_matches('#').trim();
                !matches!(supplement_label(label), Supplement::No)
            };
            ctx.diag(
                if supplement { "HEAD-03" } else { "HEAD-01" },
                "Expected strict plain ATX heading",
                path,
                span.start,
                span.end,
            );
            return;
        };
        let supplement = supplement_label(label);
        let first_of_supplement = doc.supplementary && !doc.special_heading && !in_content;
        if !doc.appendix && !matches!(supplement, Supplement::No) && !first_of_supplement {
            // HEAD-06: the heading is a marked one, so only the marker is in
            // error.
            if let Some(m) = marker
                .as_ref()
                .filter(|m| !matches!(m.number, MarkedNumber::Given(_)))
            {
                m.violation(
                    "HEAD-06",
                    "numbering=none on a supplement heading",
                    path,
                    ctx,
                );
                let kind = m.kind;
                self.in_scope(doc, |this, doc| {
                    this.undecided_heading(doc, kind, label, span);
                });
                return;
            }
        }
        if doc.appendix || !matches!(supplement, Supplement::No) {
            unattached(
                marker,
                "heading marker on the first heading of a supplement or an appendix",
                ctx,
            );
            return self.special_heading(doc, label, span, supplement, ctx);
        }
        if in_content {
            self.content_heading(doc, label, span, marker, ctx);
            return;
        }
        self.structural_heading(doc, label, span, marker, ctx);
    }

    /// A supplement heading, or the first heading of an appendix (HEAD-03).
    fn special_heading(
        &mut self,
        doc: &mut Document,
        label: &str,
        span: &Range<usize>,
        supplement: Supplement,
        ctx: &mut Context,
    ) {
        let path = doc.path;
        let in_content = doc.content_frame(&self.nodes).is_some();
        if in_content {
            if !matches!(supplement, Supplement::No) {
                // AMEND-02/03: a supplement heading in a content is unrecognized.
                ctx.diag(
                    "HEAD-01",
                    "Unrecognized legal heading in an amendment content",
                    path,
                    span.start,
                    span.end,
                );
                return;
            }
            self.content_heading(doc, label, span, None, ctx);
            return;
        }
        if matches!(supplement, Supplement::BadSpacing) {
            ctx.diag(
                "HEAD-03",
                "Supplement heading allows only U+3000 between 附 and 則",
                path,
                span.start,
                span.end,
            );
            return;
        }
        let is_supplement = matches!(supplement, Supplement::Valid);
        if (doc.supplementary && is_supplement) || doc.appendix {
            self.scope_heading(doc, label, span, ctx);
        } else if is_supplement {
            ctx.diag(
                "HEAD-03",
                "Supplement heading cannot change scope",
                path,
                span.start,
                span.end,
            );
        } else {
            self.structural_heading(doc, label, span, None, ctx);
        }
    }

    /// HEAD-03: the heading that opens a supplement or an appendix.
    fn scope_heading(
        &mut self,
        doc: &mut Document,
        label: &str,
        span: &Range<usize>,
        ctx: &mut Context,
    ) {
        let scope = &mut self.nodes[doc.scope];
        if !doc.first
            || doc.special_heading
            || span.start != 0
            || (doc.appendix && label != scope.display)
        {
            ctx.diag(
                "HEAD-03",
                "Invalid scope heading",
                doc.path,
                span.start,
                span.end,
            );
        }
        if doc.supplementary && !doc.special_heading {
            scope.display = label.into();
        }
        scope.path = doc.path.to_owned();
        scope.span = span.clone();
        doc.special_heading = true;
    }

    /// AMEND-02: read a heading with the content as the scope and its own
    /// classification context, then restore the context of the document.
    fn content_heading(
        &mut self,
        doc: &mut Document,
        label: &str,
        span: &Range<usize>,
        marker: Option<HeadingMarker>,
        ctx: &mut Context,
    ) {
        self.in_scope(doc, |this, doc| {
            this.structural_heading(doc, label, span, marker, ctx);
        });
    }

    /// Run `f` with the scope and the classifications that a heading here
    /// belongs to: those of the open amendment content (AMEND-02) when it is
    /// the innermost container, else those of the document.
    fn in_scope(&mut self, doc: &mut Document, f: impl FnOnce(&mut Self, &mut Document)) {
        let content = doc.content_frame(&self.nodes).is_some();
        let Some(mut frame) = content.then(|| doc.frames.pop()).flatten() else {
            return f(self, doc);
        };
        let scope = std::mem::replace(&mut doc.scope, frame.content);
        std::mem::swap(&mut doc.article, &mut frame.article);
        std::mem::swap(&mut self.groups, &mut frame.groups);
        f(self, doc);
        std::mem::swap(&mut self.groups, &mut frame.groups);
        std::mem::swap(&mut doc.article, &mut frame.article);
        doc.scope = scope;
        doc.frames.push(frame);
    }

    /// Close the open classifications that a heading of this rank ends.
    fn close_groups(&mut self, rank: usize) {
        while rank < ARTICLE_RANK
            && self
                .groups
                .last()
                .is_some_and(|i| self.nodes[*i].rank >= rank)
        {
            self.groups.pop();
        }
    }

    /// HEAD-06 (loj/v1alpha5): a marked heading whose kind and number are not
    /// decided. It and an article below it take in what follows, so that no
    /// finding about belonging, numbers or kinds comes from it.
    fn undecided_heading(
        &mut self,
        doc: &mut Document,
        kind: Kind,
        label: &str,
        span: &Range<usize>,
    ) {
        self.close_groups(heading_rank(kind));
        let kinds: &[Kind] = if kind == Kind::Article {
            &[Kind::Article]
        } else {
            &[kind, Kind::Article]
        };
        for &kind in kinds {
            let parent = self.groups.last().copied().unwrap_or(doc.scope);
            let i = self.nodes.len();
            let mut node = Node::new(
                kind,
                format!("{}/undecided/{i}", self.nodes[parent].id),
                None,
                label.into(),
                doc.path,
                span.clone(),
            );
            node.rank = heading_rank(kind);
            node.undecided = true;
            self.nodes.push(node);
            self.nodes[parent].content.push(Content::Node(i));
            if kind == Kind::Article {
                doc.article = Some(i);
            } else {
                self.groups.push(i);
            }
        }
    }

    /// PARA-03: the main provision has paragraphs directly under it.
    fn main_paragraphs(&self) -> bool {
        self.nodes[self.main]
            .children(&self.nodes, Kind::Paragraph)
            .next()
            .is_some()
    }

    /// The kind, rank, canonical number and article range of a classification
    /// or article label, or the rule and message of why it is not one
    /// (HEAD-01, NUM-01).
    #[allow(clippy::type_complexity)]
    fn label(
        label: &str,
    ) -> Result<(Kind, usize, String, Option<(String, String)>), (&'static str, &'static str)> {
        let range =
            range_endpoints(label).and_then(|(a, b)| Some((bare_article(a)?, bare_article(b)?)));
        let Some(c) = HEADING.captures(label) else {
            return Err(("HEAD-01", "Unrecognized legal heading"));
        };
        // The single-heading pattern can consume another article in its
        // branch suffix. A malformed compound label is a HEAD-01 finding.
        if range.is_none() && matches!(&c[2], "条" | "條") && c[3].contains('第') {
            return Err(("HEAD-01", "Unrecognized article range"));
        }
        let num = number(&format!("{}{}", &c[1], &c[3]), SEPARATORS, Digits::Any);
        let num = range.as_ref().map(|(a, b)| format!("{a}:{b}")).or(num);
        let Some(num) = num else {
            return Err(("NUM-01", "Invalid legal numeral"));
        };
        let (kind, rank) = match &c[2] {
            "編" => (Kind::Part, 1),
            "章" => (Kind::Chapter, 2),
            "節" => (Kind::Section, 3),
            "款" => (Kind::Subsection, 4),
            "目" => (Kind::Division, 5),
            _ => (Kind::Article, ARTICLE_RANK),
        };
        if range.is_none() && !tail_ok(rank, &c[4]) {
            return Err(("HEAD-01", "Invalid heading title or caption"));
        }
        Ok((kind, rank, num, range))
    }

    /// A classification or article heading (HEAD-01, NUM-01). With a
    /// `heading` marker (HEAD-05), the kind and number come from the marker
    /// and the form of the label is not checked, unless the label already
    /// has that kind and number or is an article range, which the marker
    /// must not mark.
    fn structural_heading(
        &mut self,
        doc: &mut Document,
        label: &str,
        span: &Range<usize>,
        marker: Option<HeadingMarker>,
        ctx: &mut Context,
    ) {
        let path = doc.path;
        if let Some(m) = marker
            .as_ref()
            .filter(|m| matches!(m.number, MarkedNumber::Undecided))
        {
            return self.undecided_heading(doc, m.kind, label, span);
        }
        let parsed = Self::label(label);
        // HEAD-06: the line of a marker with `numbering=none`.
        let mut unnumbered = None;
        let (kind, rank, num, range) = match (marker, parsed) {
            (Some(m), Ok(p)) if matches!(m.number, MarkedNumber::None) => {
                m.violation(
                    "HEAD-06",
                    "numbering=none on a label that has a kind and number",
                    path,
                    ctx,
                );
                p
            }
            (Some(m), Ok(p)) if p.3.is_some() => {
                m.violation("HEAD-05", "heading marker on an article range", path, ctx);
                p
            }
            (Some(m), Ok(p))
                if p.0 == m.kind && matches!(&m.number, MarkedNumber::Given(n) if *n == p.2) =>
            {
                m.violation(
                    "HEAD-05",
                    "heading marker on a label that already has its kind and number",
                    path,
                    ctx,
                );
                p
            }
            (Some(m), _) => {
                let number = match m.number {
                    MarkedNumber::Given(n) => n,
                    MarkedNumber::None | MarkedNumber::Undecided => {
                        unnumbered = Some(m.span);
                        UNNUMBERED.to_owned()
                    }
                };
                (m.kind, heading_rank(m.kind), number, None)
            }
            (None, Ok(p)) => p,
            (None, Err((rule, message))) => {
                ctx.diag(rule, message, path, span.start, span.end);
                return;
            }
        };
        self.close_groups(rank);
        let parent = self.groups.last().copied().unwrap_or(doc.scope);
        let id_parent = if rank == ARTICLE_RANK {
            doc.scope
        } else {
            parent
        };
        if let Some((start, end)) = &range {
            if !compare_numbers(start, end).is_lt() {
                ctx.diag(
                    "HEAD-04",
                    "Article range endpoints must increase",
                    path,
                    span.start,
                    span.end,
                );
            }
        }
        let mut node = Node::new(
            kind,
            format!("{}/{}/{}", self.nodes[id_parent].id, kind.id_segment(), num),
            unnumbered.is_none().then_some(num),
            label.into(),
            path,
            span.clone(),
        );
        node.rank = rank;
        if let Some(line) = unnumbered {
            node.marker = line;
        }
        let index = add(&mut self.nodes, parent, node, ctx, &mut self.ids);
        if rank == ARTICLE_RANK {
            doc.article = Some(index);
        } else {
            self.groups.push(index);
            doc.article = None;
        }
    }

    /// A reserved marker line (DIR-01, DIR-02).
    fn reserved_marker(&mut self, doc: &mut Document, span: &Range<usize>, ctx: &mut Context) {
        let path = doc.path;
        let line = bare(&doc.source[span.clone()]);
        if doc.appendix {
            // MD-01 has already selected a reserved comment. Its name determines
            // HEAD-03 and TABLE-01 even when DIR-01 rejects the attributes.
            let name = line
                .split_once(':')
                .and_then(|(_, rest)| rest.trim_end_matches("-->").split_ascii_whitespace().next());
            let v3 = ctx.version != super::Version::V1alpha2;
            if v3 && name == Some("table") {
                self.structured_appendices.insert(doc.scope);
            }
            if name == Some("heading") && ctx.version >= super::Version::V1alpha4 {
                ctx.diag(
                    "HEAD-05",
                    "heading marker in an appendix",
                    path,
                    span.start,
                    span.end,
                );
            }
            if !v3
                || !matches!(
                    name,
                    Some("table" | "row" | "cell" | "end-table" | "end-row" | "end-cell")
                ) && !(name == Some("figure") && ctx.version >= super::Version::V1alpha4)
            {
                ctx.diag(
                    "HEAD-03",
                    "Reserved marker in appendix",
                    path,
                    span.start,
                    span.end,
                );
                return;
            }
        }
        let m = match parse_marker(line, ctx.version) {
            Ok(m) => m,
            Err(e) => {
                ctx.diag(
                    "DIR-01",
                    "Invalid reserved marker syntax or attributes",
                    path,
                    span.start,
                    span.end,
                );
                if let Some(rule) = e.also {
                    ctx.diag(rule, "Invalid attribute value", path, span.start, span.end);
                }
                if let Some(kind) = e.heading {
                    self.heading_marker(doc, kind, MarkedNumber::Undecided, span, ctx);
                }
                return;
            }
        };
        match m {
            Marker::Close(kind) => self.closing_marker(doc, kind, span, ctx),
            Marker::Preamble => self.front_matter(doc, Kind::Preamble, span, ctx),
            Marker::EnactStatement => self.front_matter(doc, Kind::EnactStatement, span, ctx),
            Marker::Toc => self.front_matter(doc, Kind::Toc, span, ctx),
            Marker::Open(open) => self.container(doc, open, span, ctx),
            Marker::Heading { kind, number } => {
                let number = number.map_or(MarkedNumber::None, MarkedNumber::Given);
                self.heading_marker(doc, kind, number, span, ctx);
            }
        }
    }

    /// HEAD-05: a `heading` marker waits for the heading on its next line.
    fn heading_marker(
        &self,
        doc: &mut Document,
        kind: Kind,
        number: MarkedNumber,
        span: &Range<usize>,
        ctx: &mut Context,
    ) {
        let marker = HeadingMarker {
            kind,
            number,
            // The marker's own line: a block may take in the lines after it,
            // which must not count as the next line.
            span: span.start..line_end(doc.source, span.start),
        };
        // HEAD-05: where a structural heading may stand: not in an open
        // container other than an amendment content.
        if doc.stack.is_empty() || doc.content_frame(&self.nodes).is_some() {
            doc.heading_marker = Some(marker);
        } else {
            marker.violation(
                "HEAD-05",
                "heading marker inside an open container",
                doc.path,
                ctx,
            );
        }
    }

    /// DIR-02: a closing marker ends the innermost open container of its kind.
    fn closing_marker(
        &mut self,
        doc: &mut Document,
        kind: Kind,
        span: &Range<usize>,
        ctx: &mut Context,
    ) {
        let Some(&i) = doc.stack.last() else {
            ctx.diag(
                "DIR-02",
                "Unexpected closing marker",
                doc.path,
                span.start,
                span.end,
            );
            return;
        };
        if self.nodes[i].kind == kind {
            self.nodes[i].span.end = span.end;
            close(&mut self.nodes, i, ctx);
            doc.stack.pop();
            if kind == Kind::AmendmentContent {
                doc.frames.pop();
            }
        } else {
            ctx.diag(
                "DIR-02",
                "Mismatched closing marker",
                doc.path,
                span.start,
                span.end,
            );
        }
    }

    /// PRE-01/PRE-02: the preamble and the enact statement are at document
    /// level, in the first main file, before any structural heading; the enact
    /// statement precedes the preamble.
    fn front_matter(
        &mut self,
        doc: &mut Document,
        kind: Kind,
        span: &Range<usize>,
        ctx: &mut Context,
    ) {
        let path = doc.path;
        let preamble = kind == Kind::Preamble;
        let toc_seen = self.nodes.iter().any(|node| node.kind == Kind::Toc);
        let placed = doc.stack.is_empty()
            && doc.article.is_none()
            && self.groups.is_empty()
            && doc.scope == self.main
            && doc.first
            && !self.main_heading_seen
            // PRE-01/PRE-02/TOC-01: in the paragraph form, before the first paragraph.
            && !self.main_paragraphs()
            && (preamble || !self.preamble_seen)
            && (kind != Kind::EnactStatement || !toc_seen);
        if !placed {
            ctx.diag(
                if kind == Kind::Toc || (kind == Kind::EnactStatement && toc_seen) {
                    "TOC-01"
                } else if preamble {
                    "PRE-01"
                } else {
                    "PRE-02"
                },
                "Preamble or enact statement out of place",
                path,
                span.start,
                span.end,
            );
            if !doc.stack.is_empty() {
                ctx.diag("DIR-02", "Invalid legal parent", path, span.start, span.end);
            }
        }
        if preamble {
            self.preamble_seen = true;
        }
        let id = if kind == Kind::Toc {
            format!("{}/toc", self.law)
        } else if preamble {
            format!("{}/preamble", self.law)
        } else {
            format!("{}/enact-statement", self.law)
        };
        let node = Node::new(kind, id, None, String::new(), path, span.clone());
        let i = add(&mut self.nodes, 0, node, ctx, &mut self.ids);
        doc.stack.push(i);
    }

    /// An opening marker of a container, or the marker of a figure, which
    /// opens nothing.
    fn container(
        &mut self,
        doc: &mut Document,
        open: Container,
        span: &Range<usize>,
        ctx: &mut Context,
    ) {
        let path = doc.path;
        let parent = if let Some(frame) = doc.content_frame(&self.nodes) {
            // AMEND-02: in a content, the open article or classification, as
            // at document level.
            frame
                .article
                .or(frame.groups.last().copied())
                .unwrap_or(frame.content)
        } else if let Some(&i) = doc.stack.last() {
            i
        } else if doc.scope == self.main {
            // PARA-03: a paragraph after a classification without an article
            // belongs to the classification (and is a parent error, DIR-02).
            doc.article
                .or(self.groups.last().copied())
                .unwrap_or(doc.scope)
        } else {
            doc.article.unwrap_or(doc.scope)
        };
        if matches!(open, Container::Amendment { .. }) && !doc.frames.is_empty() {
            ctx.diag(
                "AMEND-02",
                "An amendment content cannot contain an amendment",
                path,
                span.start,
                span.end,
            );
        }
        let p = &self.nodes[parent];
        // FIG-01: at any depth of an amendment content.
        let figure_in_content = matches!(open, Container::Figure { .. }) && !doc.frames.is_empty();
        if figure_in_content || !valid_parent(&open, p) {
            if p.kind == Kind::Toc {
                ctx.diag(
                    "TOC-01",
                    "TOC content cannot contain markers",
                    path,
                    span.start,
                    span.end,
                );
            }
            ctx.diag(
                "DIR-02",
                "Invalid legal parent or subitem level",
                path,
                span.start,
                span.end,
            );
            if p.kind == Kind::Cell {
                ctx.diag(
                    "TABLE-03",
                    "A cell contains text only",
                    path,
                    span.start,
                    span.end,
                );
            }
            return;
        }
        // A child of deleted text is DISP-02, reported when that is closed.
        if p.deleted && p.kind == Kind::Article {
            ctx.diag(
                "HEAD-04",
                "Deleted article cannot contain paragraphs",
                path,
                span.start,
                span.end,
            );
        }
        let kind = open.kind();
        // ID-01: the segment that this node adds to the ID of its parent.
        let (suffix, num) = match &open {
            Container::Subitem { number, level, .. } => {
                (format!("subitem/{level}/{number}"), Some(number.clone()))
            }
            Container::Row { key, .. } => (format!("row/{key}"), None),
            Container::Cell { .. } => {
                let c = (p.children(&self.nodes, Kind::Cell).count() + 1).to_string();
                (format!("cell/{c}"), Some(c))
            }
            Container::AmendmentContent => (kind.id_segment(), None),
            Container::Paragraph { number, .. }
            | Container::Item { number, .. }
            | Container::List { number }
            | Container::Table { number }
            | Container::Figure { number }
            | Container::Amendment { number, .. } => (
                format!("{}/{number}", kind.id_segment()),
                Some(number.clone()),
            ),
        };
        let mut node = Node::new(
            kind,
            format!("{}/{suffix}", p.id),
            num,
            String::new(),
            path,
            span.clone(),
        );
        node.marker = span.start..line_end(doc.source, span.start);
        match open {
            Container::Paragraph {
                implicit,
                caption,
                display_length,
                deleted,
                ..
            } => {
                node.deleted = deleted;
                node.implicit = implicit;
                node.caption_present = caption;
                node.display_length = display_length;
            }
            Container::Subitem {
                level,
                display_length,
                deleted,
                ..
            } => {
                node.deleted = deleted;
                node.level = level;
                node.display_length = display_length;
            }
            Container::Item {
                display_length,
                deleted,
                ..
            } => {
                node.deleted = deleted;
                node.display_length = display_length;
            }
            Container::Row { key, header } => {
                node.key = Some(key);
                node.header = header;
            }
            Container::Cell { rowspan, colspan } => {
                node.rowspan = rowspan;
                node.colspan = colspan;
            }
            // AMEND-01: an amendment without instruction text.
            Container::Amendment { implicit, .. } => node.implicit = implicit,
            Container::List { .. }
            | Container::Table { .. }
            | Container::Figure { .. }
            | Container::AmendmentContent => {}
        }
        let i = add(&mut self.nodes, parent, node, ctx, &mut self.ids);
        if kind == Kind::Figure {
            return;
        }
        doc.stack.push(i);
        if kind == Kind::AmendmentContent {
            doc.frames.push(Frame {
                content: i,
                groups: Vec::new(),
                article: None,
            });
        }
    }

    /// Check the finished tree, record the positions (SRC-01) and export the AST.
    fn finish(
        self,
        manifest: &Value,
        documents: &[(String, String, String)],
        ctx: &mut Context,
    ) -> Value {
        let nodes = &self.nodes;
        check_overlaps(nodes, ctx);
        // Detect GFM in the original Markdown of each file, including cells and files
        // preceding the first table. Never join separate files into one Markdown block.
        if ctx.version != super::Version::V1alpha2 {
            for (path, source, scope) in documents {
                if crate::cancellation::checkpoint() {
                    ctx.incomplete = true;
                    break;
                }
                if scope.starts_with("appendix/")
                    && self
                        .scopes
                        .get(scope)
                        .is_some_and(|i| self.structured_appendices.contains(i))
                    && validation::has_gfm_table(source)
                {
                    ctx.diag(
                        "TABLE-01",
                        "GFM table in structured appendix",
                        path,
                        0,
                        source.len(),
                    );
                }
            }
        }
        for i in 0..nodes.len() {
            if crate::cancellation::checkpoint() {
                ctx.incomplete = true;
                break;
            }
            structure(nodes, i, documents, self.law, ctx);
        }
        for n in nodes.iter().filter(|n| !n.undecided) {
            if !n.path.is_empty() {
                ctx.position(&n.id, &n.path, n.span.start, n.span.end);
            } else {
                ctx.source_map
                    .entry(n.id.clone())
                    .or_insert_with(|| json!([]));
            }
            for (j, c) in n.content.iter().enumerate() {
                if let Content::Text(t, positions) = c {
                    let spans: Vec<Value> = positions.iter().map(Position::to_json).collect();
                    ctx.positions
                        .push(json!({"nodeId":n.id,"contentIndex":j,"text":t,"spans":spans}));
                }
            }
        }
        json!({"schemaVersion":ctx.version.schema_version(),"law":manifest["law"],"root":export(nodes,0)})
    }
}

pub(super) fn build(
    manifest: &Value,
    documents: &[(String, String, String)],
    ctx: &mut Context,
) -> Option<Value> {
    let mut budget = super::marks::Budget::default();
    let mut builder = Builder::new(manifest, ctx);
    for index in 0..documents.len() {
        if crate::cancellation::checkpoint() {
            ctx.incomplete = true;
            break;
        }
        if ctx.version != super::Version::V1alpha2 {
            let (path, source, _) = &documents[index];
            match super::marks::scan(
                source,
                &mut budget,
                ctx.version >= super::Version::V1alpha4,
                |span| {
                    ctx.diag(
                        "REF-08",
                        "Reserved lojxref: link",
                        path,
                        span.start,
                        span.end,
                    );
                },
            ) {
                Ok(links) => ctx.links = links,
                Err(span) => {
                    ctx.diagnostics.push((
                    crate::common::Check::L1,
                    crate::common::Diagnostic::error(
                        "VAL-04",
                        crate::common::COMMON,
                        "Package exceeds 20000 reference marks or 16 MiB of expanded destinations",
                    )
                    .with_class(crate::common::Class::Undetermined)
                    .at(path, Some((span.start, span.end))),
                ));
                    return None;
                }
            }
        }
        if ctx.version >= super::Version::V1alpha4 {
            ctx.rubies = super::ruby::scan(&documents[index].1);
        }
        builder.read(documents, index, ctx);
    }
    Some(builder.finish(manifest, documents, ctx))
}

fn outside(
    nodes: &mut [Node],
    article: Option<usize>,
    source: &str,
    path: &str,
    span: Range<usize>,
    ctx: &mut Context,
) {
    let s = &source[span.clone()];
    if s.trim_matches(white_space).is_empty() {
        return;
    }
    if let Some(i) = article {
        let n = &mut nodes[i];
        let mut lines = s.split_inclusive('\n');
        let first = lines.next().unwrap_or("");
        let second = lines.next();
        if span.start == n.span.end
            && bare(first) == "削除"
            && second.is_none_or(|l| bare(l).is_empty())
            && s[first.len()..].trim_matches(white_space).is_empty()
        {
            n.deleted = true;
            // HEAD-04: `削除` is followed by a blank line or the end of the
            // file, also before a heading or a closing marker of a content.
            if second.is_none() && span.end != source.len() {
                ctx.diag(
                    "HEAD-04",
                    "削除 must be followed by a blank line or the end of the file",
                    path,
                    span.start,
                    span.end,
                );
            }
            return;
        }
    }
    ctx.diag(
        "MD-03",
        "Text outside a legal text container",
        path,
        span.start,
        span.end,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_and_nested_captions_use_pinned_rules() {
        let spaces = [
            0x9, 0xa, 0xb, 0xc, 0xd, 0x20, 0x85, 0xa0, 0x1680, 0x2000, 0x2001, 0x2002, 0x2003,
            0x2004, 0x2005, 0x2006, 0x2007, 0x2008, 0x2009, 0x200a, 0x2028, 0x2029, 0x202f, 0x205f,
            0x3000,
        ];
        for code in spaces {
            assert!(white_space(char::from_u32(code).unwrap()));
        }
        for c in ['\u{200b}', '\u{feff}', '\u{180e}'] {
            assert!(!white_space(c));
        }
        assert!(caption_ok("（本文（補足））"));
        for text in [
            "（）",
            "（本文（））",
            "（本文）（補足）",
            "（**本文**）",
            "（本文",
            "本文）",
        ] {
            assert!(!caption_ok(text), "{text}");
        }
    }

    #[test]
    fn rectangular_table_checks_intervals_without_expanding_large_spans() {
        fn table(rows: &[&[(u64, u64)]]) -> bool {
            let node = |kind| Node::new(kind, String::new(), None, String::new(), "", 0..0);
            let mut nodes = vec![node(Kind::Table)];
            for cells in rows {
                let row = nodes.len();
                nodes.push(node(Kind::Row));
                nodes[0].content.push(Content::Node(row));
                for &(colspan, rowspan) in *cells {
                    let cell = nodes.len();
                    let mut n = node(Kind::Cell);
                    n.colspan = Some(colspan);
                    n.rowspan = Some(rowspan);
                    nodes.push(n);
                    nodes[row].content.push(Content::Node(cell));
                }
            }
            validation::rectangular_table(&nodes, 0)
        }
        assert!(table(&[&[(1, 2), (1, 1)], &[(1, 1)]]));
        assert!(!table(&[&[(1, 1), (1, 2)], &[(2, 1)]])); // overlap, never slide right
        assert!(!table(&[&[(1, 1), (1, 2)], &[]])); // hole
        assert!(!table(&[&[(1, 2)]])); // below the last row
        assert!(table(&[&[(u64::MAX, 1)]])); // constant memory
        assert!(!table(&[&[(u64::MAX, 1), (1, 1)]])); // overflow
        assert!(!table(&[&[(1, u64::MAX)]]));
    }

    #[test]
    fn fragments_always_have_a_first_and_a_last() {
        let at = |start, end| Position {
            path: "a.md".into(),
            start,
            end,
        };
        let mut fragments = Fragments::new(at(3, 5));
        assert_eq!(fragments.first(), &at(3, 5));
        assert_eq!(fragments.last(), &at(3, 5));
        assert_eq!(fragments.iter().count(), 1);
        fragments.push(at(9, 12));
        fragments.push(at(20, 21));
        assert_eq!(fragments.first(), &at(3, 5));
        assert_eq!(fragments.last(), &at(20, 21));
        let all: Vec<_> = fragments.iter().cloned().collect();
        assert_eq!(all, [at(3, 5), at(9, 12), at(20, 21)]);
    }

    #[test]
    fn supplement_labels() {
        for valid in ["附則", "附　則", "附　　則"] {
            assert!(
                matches!(supplement_label(valid), Supplement::Valid),
                "{valid:?}"
            );
        }
        for bad in ["附 則", "附\t則", "附　 則"] {
            assert!(
                matches!(supplement_label(bad), Supplement::BadSpacing),
                "{bad:?}"
            );
        }
        for no in ["附属書", "附x則", "則", "附則　抄", "第一条"] {
            assert!(matches!(supplement_label(no), Supplement::No), "{no:?}");
        }
    }

    #[test]
    fn heading_inside_toc_reports_dir_02_at_opener_and_toc_01_at_heading() {
        let manifest = json!({"law":{"id":"law","title":"例"}});
        let source = include_str!(
            "../../../../vendor/loj-spec/conformance/v1alpha2/invalid/pkg-232/main.md"
        );
        let documents = [("main.md".into(), source.into(), "main".into())];
        let mut ctx = Context::default();
        build(&manifest, &documents, &mut ctx).unwrap();
        for (rule, start, end) in [("DIR-02", 0, 17), ("TOC-01", 24, 60)] {
            let locations: Vec<_> = ctx
                .diagnostics
                .iter()
                .filter(|(_, d)| d.rule == rule)
                .map(|(_, d)| d.location.as_ref())
                .collect();
            assert_eq!(
                locations,
                [Some(&json!({"path":"main.md","start":start,"end":end}))],
                "{rule}"
            );
        }
    }

    #[test]
    fn malformed_article_ranges_are_unrecognized_headings() {
        let manifest = json!({"law":{"id":"law","title":"例"}});
        for label in [
            "第一条から第三条まで及び第五条",
            "第一条乃至第三条余分",
            "第一条の二から第三条",
            "第一条の二乃至第三条まで",
        ] {
            let documents = [(
                "main.md".into(),
                format!("# {label}\n削除\n"),
                "main".into(),
            )];
            let mut ctx = Context::default();
            build(&manifest, &documents, &mut ctx).unwrap();
            assert!(
                ctx.diagnostics.iter().any(|(_, d)| d.rule == "HEAD-01"),
                "{label}"
            );
        }
    }

    #[test]
    fn article_ranges_compare_numeric_branches_within_their_own_scope() {
        let article = |scope: &str, number: &str| {
            Node::new(
                Kind::Article,
                format!("{scope}/art/{number}"),
                Some(number.to_owned()),
                String::new(),
                "main.md",
                0..1,
            )
        };
        let mut nodes = vec![
            article("main", "10-2"),
            article("main", "9-2:10"),
            article("supplement", "9-2"),
            article("main", "9-1"),
        ];
        let mut ctx = Context::default();
        check_overlaps(&nodes, &mut ctx);
        assert!(ctx.diagnostics.is_empty());
        for number in ["9-2-1:9-3", "9-2:9-4", "10", "10:10-1"] {
            nodes.push(article("main", number));
            check_overlaps(&nodes, &mut ctx);
            assert_eq!(ctx.diagnostics.len(), 1, "{number}");
            assert_eq!(ctx.diagnostics[0].1.rule, "HEAD-02");
            ctx.diagnostics.clear();
            nodes.pop();
        }
    }

    #[test]
    fn parents_of_containers() {
        let node = |kind, level| {
            let mut n = Node::new(kind, String::new(), None, String::new(), "", 0..0);
            n.level = level;
            n
        };
        let open = |s: &str| match marker(s) {
            Ok(Marker::Open(container)) => container,
            _ => panic!("not an opening marker: {s}"),
        };
        let paragraph = open("<!-- loj:paragraph number=1 -->");
        assert!(valid_parent(&paragraph, &node(Kind::Article, 0)));
        assert!(valid_parent(
            &paragraph,
            &node(Kind::SupplementaryProvision, 0)
        ));
        assert!(!valid_parent(&paragraph, &node(Kind::Chapter, 0)));
        assert!(!valid_parent(&paragraph, &node(Kind::Paragraph, 0)));
        let item = open("<!-- loj:item number=1 -->");
        assert!(valid_parent(&item, &node(Kind::Paragraph, 0)));
        assert!(!valid_parent(&item, &node(Kind::Article, 0)));
        let first = open("<!-- loj:subitem number=1 level=1 -->");
        assert!(valid_parent(&first, &node(Kind::Item, 0)));
        assert!(!valid_parent(&first, &node(Kind::Subitem, 1)));
        let third = open("<!-- loj:subitem number=1 level=3 -->");
        assert!(valid_parent(&third, &node(Kind::Subitem, 2)));
        assert!(!valid_parent(&third, &node(Kind::Subitem, 1)));
        assert!(!valid_parent(&third, &node(Kind::Item, 0)));
        let table = open("<!-- loj:table number=1 -->");
        for kind in [Kind::Paragraph, Kind::Item, Kind::Subitem] {
            assert!(valid_parent(&table, &node(kind, 0)));
        }
        assert!(!valid_parent(&table, &node(Kind::Cell, 0)));
        let row = open("<!-- loj:row key=k3v9 -->");
        assert!(valid_parent(&row, &node(Kind::Table, 0)));
        assert!(!valid_parent(&row, &node(Kind::Row, 0)));
        let cell = open("<!-- loj:cell -->");
        assert!(valid_parent(&cell, &node(Kind::Row, 0)));
        assert!(!valid_parent(&cell, &node(Kind::Table, 0)));
    }
}
