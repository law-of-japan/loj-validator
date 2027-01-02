//! Checks on the completed syntax tree.
use super::heading::{components, subitem_number};
use super::{white_space, Content, Context, Kind, Node, ARTICLE_RANK};
use std::collections::{BTreeMap, HashMap, HashSet};

/// TABLE-04 uses intervals, never a grid proportional to untrusted span values.
pub(super) fn rectangular_table(nodes: &[Node], table: usize) -> bool {
    let rows: Vec<_> = nodes[table].children(nodes, Kind::Row).collect();
    let mut occupied: BTreeMap<u64, u64> = BTreeMap::new();
    let mut expires: BTreeMap<usize, Vec<u64>> = BTreeMap::new();
    let mut covered = 0u64;
    let mut width = None;
    for (row, index) in rows.iter().enumerate() {
        for start in expires.remove(&row).unwrap_or_default() {
            if let Some(end) = occupied.remove(&start) {
                covered -= end - start;
            }
        }
        let mut cursor = 0u64;
        for cell in nodes[*index].children(nodes, Kind::Cell) {
            while let Some(end) = occupied.get(&cursor) {
                cursor = *end;
            }
            let node = &nodes[cell];
            if node.colspan == Some(0) || node.rowspan == Some(0) {
                return false;
            }
            let Some(end) = cursor.checked_add(node.colspan.unwrap_or(1)) else {
                return false;
            };
            if occupied.range(cursor..end).next().is_some() {
                return false;
            }
            let Ok(span) = usize::try_from(node.rowspan.unwrap_or(1)) else {
                return false;
            };
            let Some(until) = row.checked_add(span).filter(|until| *until <= rows.len()) else {
                return false;
            };
            let Some(total) = covered.checked_add(end - cursor) else {
                return false;
            };
            covered = total;
            occupied.insert(cursor, end);
            expires.entry(until).or_default().push(cursor);
            cursor = end;
        }
        let end = occupied.last_key_value().map_or(0, |(_, end)| *end);
        if covered != end || width.is_some_and(|width| width != end) {
            return false;
        }
        width = Some(end);
    }
    true
}

/// HEAD-02, DIR-02: a range of deleted articles, or of deleted items
/// (loj/v1alpha5), holds every number from its start to its end, branches
/// included. The later definition of an overlap is reported (SRC-01), without
/// expanding a range: the numbers read so far in a scope are kept as disjoint
/// intervals, in which two intervals that overlap are one.
pub(super) fn check_overlaps(nodes: &[Node], ctx: &mut Context) {
    for (kind, rule) in [(Kind::Article, "HEAD-02"), (Kind::Item, "DIR-02")] {
        if !nodes
            .iter()
            .any(|n| n.kind == kind && n.number.as_deref().is_some_and(|v| v.contains(':')))
        {
            continue;
        }
        type Key<'a> = Vec<(usize, &'a str)>;
        let mut scopes: HashMap<&str, BTreeMap<Key, Key>> = HashMap::new();
        let mut ids = HashSet::new();
        for node in nodes.iter().filter(|n| n.kind == kind) {
            let (Some(number), Some((scope, _))) =
                (node.number.as_deref(), node.id.rsplit_once('/'))
            else {
                continue;
            };
            let (start, end) = number.split_once(':').unwrap_or((number, number));
            let (mut start, mut end): (Key, Key) =
                (components(start).collect(), components(end).collect());
            if start > end {
                // Reported as a range that does not increase.
                continue;
            }
            let read = scopes.entry(scope).or_default();
            let mut overlaps = false;
            while let Some((a, b)) = read.range(..=end.clone()).next_back() {
                if *b < start {
                    break;
                }
                overlaps = true;
                let a = a.clone();
                if let Some(b) = read.remove(&a) {
                    end = end.max(b);
                }
                start = start.min(a);
            }
            read.insert(start, end);
            // Equal IDs are diagnosed when the node is inserted.
            if ids.insert(&node.id) && overlaps {
                ctx.diag(
                    rule,
                    "Overlapping scoped numbers",
                    &node.path,
                    node.marker.start,
                    node.marker.end,
                );
            }
        }
    }
}

/// HEAD-06 (loj/v1alpha5): a classification without a number has the kind of
/// the next numbered classification of its parent, or of the last one before
/// it when none follows. A parent without one is not supported.
fn unnumbered_kinds(nodes: &[Node], parent: usize, ctx: &mut Context) {
    if ctx.version < crate::v1alpha2::Version::V1alpha5 {
        return;
    }
    let groups: Vec<&Node> = nodes[parent]
        .content
        .iter()
        .filter_map(|c| match c {
            Content::Node(i) => Some(&nodes[*i]),
            Content::Text(..) => None,
        })
        .filter(|n| n.undecided || (1..ARTICLE_RANK).contains(&n.rank))
        .collect();
    // A heading whose kind and number are not decided may be the numbered one.
    if groups.iter().any(|n| n.undecided) {
        return;
    }
    let mut next = vec![None; groups.len()];
    let mut numbered = None;
    for (i, n) in groups.iter().enumerate().rev() {
        next[i] = numbered;
        if n.number.is_some() {
            numbered = Some(n.kind);
        }
    }
    let mut previous = None;
    for (n, next) in groups.iter().zip(next) {
        if n.number.is_some() {
            previous = Some(n.kind);
            continue;
        }
        let message = match next.or(previous) {
            Some(kind) if kind == n.kind => continue,
            Some(_) => "The kind of an unnumbered classification is that of the numbered ones it stands among",
            None => "An unnumbered classification without a numbered one of the same parent",
        };
        ctx.diag("HEAD-06", message, &n.path, n.marker.start, n.marker.end);
    }
}

/// Per-node checks that need the finished tree.
pub(super) fn structure(
    nodes: &[Node],
    i: usize,
    documents: &[(String, String, String)],
    law: &str,
    ctx: &mut Context,
) {
    let n = &nodes[i];
    unnumbered_kinds(nodes, i, ctx);
    if n.kind == Kind::Table {
        let mut body = false;
        for row in n.children(nodes, Kind::Row) {
            let r = &nodes[row];
            if body && r.header {
                ctx.diag(
                    "TABLE-02",
                    "Header follows a body row",
                    &r.path,
                    r.span.start,
                    r.span.end,
                );
            }
            body |= !r.header;
        }
    }
    if n.kind == Kind::Table && !rectangular_table(nodes, i) {
        ctx.diag(
            "TABLE-04",
            "Table cells overlap, leave gaps, or extend outside the rectangle",
            &n.path,
            n.span.start,
            n.span.end,
        );
    }
    let mut subitem_style = None;
    for child in n.children(nodes, Kind::Subitem) {
        let subitem = &nodes[child];
        let (parsed, style) = subitem_number(&subitem.display);
        if parsed.is_some() {
            if subitem_style.is_some_and(|old| old != style) {
                ctx.diag(
                    "DISP-01",
                    "Sibling subitems must use the same display-number style",
                    &subitem.path,
                    subitem.span.start,
                    subitem.span.end,
                );
            }
            subitem_style = Some(style);
        }
    }
    if n.kind == Kind::Article && !n.deleted && n.number.as_deref().is_some_and(|n| n.contains(':'))
    {
        ctx.diag(
            "HEAD-04",
            "An article range must be deleted",
            &n.path,
            n.span.start,
            n.span.end,
        );
    } else if n.kind == Kind::Article && !n.deleted && !n.undecided && n.content.is_empty() {
        ctx.diag(
            "HEAD-04",
            "Active article requires a paragraph",
            &n.path,
            n.span.start,
            n.span.end,
        );
    }
    if (n.rank > 0 && n.rank < 6
        || matches!(
            n.kind,
            Kind::SupplementaryProvision | Kind::AppendedMaterial
        ))
        && n.content.is_empty()
    {
        ctx.diag(
            "AST-01",
            "Empty structural container",
            &n.path,
            n.span.start,
            n.span.end,
        );
    }
    if n.kind == Kind::MainProvision {
        // PARA-03: one form, one file for the paragraph form, never empty.
        let direct = n.children(nodes, Kind::Paragraph).next().is_some();
        let structural = n
            .content
            .iter()
            .any(|c| matches!(c, Content::Node(j) if nodes[*j].kind != Kind::Paragraph));
        let files = documents.iter().filter(|d| d.2 == "main").count();
        // loj/v1alpha4 reports the split of a scope that must be one file
        // under MAN-03; the earlier versions under the form's own rule.
        let split = if ctx.version >= crate::v1alpha2::Version::V1alpha4 {
            "MAN-03"
        } else {
            "PARA-03"
        };
        let message = if n.content.is_empty() {
            Some((
                "PARA-03",
                "Main provision has no classification, article or paragraph",
            ))
        } else if direct && structural {
            Some((
                "PARA-03",
                "Main provision mixes paragraphs with classifications or articles",
            ))
        } else if direct && files > 1 {
            Some((
                split,
                "Main provision in the paragraph form must be one file",
            ))
        } else {
            None
        };
        if let Some((rule, message)) = message {
            ctx.diag(rule, message, &n.path, n.span.start, n.span.end);
        }
    }
    amendment_shape(nodes, i, ctx);
    if n.kind == Kind::SupplementaryProvision {
        let direct = n.children(nodes, Kind::Paragraph).next().is_some();
        let structural = n
            .content
            .iter()
            .any(|c| matches!(c,Content::Node(j) if nodes[*j].kind!=Kind::Paragraph));
        let files = documents
            .iter()
            .filter(|d| format!("{law}/{}", d.2) == n.id)
            .count();
        if direct && structural {
            ctx.diag(
                "HEAD-03",
                "Mixed supplement form",
                &n.path,
                n.span.start,
                n.span.end,
            );
        } else if direct && files > 1 {
            ctx.diag(
                if ctx.version >= crate::v1alpha2::Version::V1alpha4 {
                    "MAN-03"
                } else {
                    "HEAD-03"
                },
                "A supplement in the direct paragraph form must be one file",
                &n.path,
                n.span.start,
                n.span.end,
            );
        }
    }
    // PARA-01: one numbering form per parent, implicit numbers are 1..n,
    // and a sole paragraph is explicit.
    let paragraphs: Vec<usize> = n.children(nodes, Kind::Paragraph).collect();
    if !paragraphs.is_empty() {
        let implicit = paragraphs.iter().filter(|j| nodes[**j].implicit).count();
        let first = &nodes[paragraphs[0]];
        if implicit > 0 && implicit < paragraphs.len() {
            ctx.diag(
                "PARA-01",
                "Implicit and explicit paragraphs are mixed",
                &first.path,
                first.span.start,
                first.span.end,
            );
        } else if implicit == 1 && paragraphs.len() == 1 {
            ctx.diag(
                "PARA-01",
                "A sole paragraph must be explicit",
                &first.path,
                first.span.start,
                first.span.end,
            );
        }
        if implicit == paragraphs.len() {
            for (k, j) in paragraphs.iter().enumerate() {
                let p = &nodes[*j];
                if p.number.as_deref() != Some(&(k + 1).to_string()) {
                    ctx.diag(
                        "PARA-01",
                        "Implicit paragraph numbers are the order 1..n",
                        &p.path,
                        p.span.start,
                        p.span.end,
                    );
                }
            }
        }
    }
    // LIST-01: list numbers are the order 1..n within the parent, so a branch
    // number is never one.
    for (k, j) in n.children(nodes, Kind::List).enumerate() {
        let l = &nodes[j];
        if l.number.as_deref() != Some(&(k + 1).to_string()) {
            ctx.diag(
                "LIST-01",
                "List numbers are the order 1..n within the parent",
                &l.path,
                l.span.start,
                l.span.end,
            );
        }
    }
    // LIST-02: a paragraph, item or subitem has items or subitems, or lists,
    // not both. In an amendment content the mix is AMEND-02 instead.
    if matches!(n.kind, Kind::Paragraph | Kind::Item | Kind::Subitem) {
        let numbered = n
            .content
            .iter()
            .any(|c| matches!(c, Content::Node(j) if matches!(nodes[*j].kind, Kind::Item | Kind::Subitem)));
        if numbered {
            if let Some(l) = n.children(nodes, Kind::List).next() {
                let l = &nodes[l];
                ctx.diag(
                    "LIST-02",
                    "Items or subitems and lists cannot share a parent",
                    &l.path,
                    l.span.start,
                    l.span.end,
                );
            }
        }
    }
    // TABLE-01: table numbers are the order 1..n within the parent.
    for (k, j) in n.children(nodes, Kind::Table).enumerate() {
        let t = &nodes[j];
        if t.number.as_deref() != Some(&(k + 1).to_string()) {
            ctx.diag(
                "TABLE-01",
                "Table numbers are the order 1..n within the parent",
                &t.path,
                t.span.start,
                t.span.end,
            );
        }
    }
    // FIG-01: figure numbers are the order 1..n within the parent. A repeated
    // number is reported where it is repeated, when the node is added.
    let mut numbers = std::collections::HashSet::new();
    for (k, j) in n.children(nodes, Kind::Figure).enumerate() {
        let g = &nodes[j];
        if numbers.insert(&g.number) && g.number.as_deref() != Some(&(k + 1).to_string()) {
            ctx.diag(
                "FIG-01",
                "Figure numbers are the order 1..n within the parent",
                &g.path,
                g.span.start,
                g.span.end,
            );
        }
    }
    // TABLE-01 / MD-02: a GFM table in paragraph, item or subitem text.
    if matches!(n.kind, Kind::Paragraph | Kind::Item | Kind::Subitem) {
        for c in &n.content {
            if let Content::Text(t, positions) = c {
                if has_gfm_table(t) {
                    ctx.diag(
                        "TABLE-01",
                        "Write legal tables with table markers, not GFM tables",
                        &positions.first().path,
                        positions.first().start,
                        positions.last().end,
                    );
                }
            }
        }
    }
}

/// AMEND-01: instruction text, then exactly one content, nothing after it;
/// amendments are numbered 1..n within their parent. AMEND-02: a content is
/// one group of children, or text only, and never empty.
fn amendment_shape(nodes: &[Node], i: usize, ctx: &mut Context) {
    let n = &nodes[i];
    let blank =
        |c: &Content| matches!(c, Content::Text(t, _) if t.trim_matches(white_space).is_empty());
    for (k, j) in n.children(nodes, Kind::Amendment).enumerate() {
        let a = &nodes[j];
        if a.number.as_deref() != Some(&(k + 1).to_string()) {
            ctx.diag(
                "AMEND-01",
                "Amendment numbers are the order 1..n within the parent",
                &a.path,
                a.span.start,
                a.span.end,
            );
        }
    }
    // AMEND-01: an amendment without instruction text never follows another
    // one in its parent with only blank parent text between them.
    let mut previous_implicit = false;
    for c in &n.content {
        match c {
            Content::Node(j) if nodes[*j].kind == Kind::Amendment => {
                let a = &nodes[*j];
                if a.implicit && previous_implicit {
                    ctx.diag(
                        "AMEND-01",
                        "An amendment without instruction text cannot directly follow another",
                        &a.path,
                        a.span.start,
                        a.span.end,
                    );
                }
                previous_implicit = a.implicit;
            }
            Content::Text(..) if !blank(c) => previous_implicit = false,
            _ => {}
        }
    }
    match n.kind {
        Kind::Amendment => {
            let contents = n.children(nodes, Kind::AmendmentContent).count();
            let position = n.content.iter().position(|c| matches!(c, Content::Node(_)));
            let before = position.map_or(&n.content[..], |p| &n.content[..p]);
            // With instruction text: some non-blank text first. Without it
            // (`instruction=implicit`): no text at all, not even a blank line.
            let instruction = if n.implicit {
                position.is_some() && before.is_empty()
            } else {
                before
                    .iter()
                    .any(|c| matches!(c, Content::Text(..)) && !blank(c))
            };
            let after = position.map_or(&[][..], |p| &n.content[p + 1..]);
            if contents != 1 || !instruction || !after.iter().all(blank) {
                ctx.diag(
                    "AMEND-01",
                    "An amendment is instruction text followed by exactly one content",
                    &n.path,
                    n.span.start,
                    n.span.end,
                );
            }
        }
        Kind::AmendmentContent => {
            let children: Vec<&Node> = n
                .content
                .iter()
                .filter_map(|c| match c {
                    Content::Node(j) => Some(&nodes[*j]),
                    Content::Text(..) => None,
                })
                .collect();
            let text = n
                .content
                .iter()
                .any(|c| !blank(c) && matches!(c, Content::Text(..)));
            let one = |f: &dyn Fn(&Node) -> bool| children.iter().all(|c| f(c));
            let group = one(&|c| c.rank > 0)
                || one(&|c| c.kind == Kind::Paragraph)
                || one(&|c| c.kind == Kind::Item)
                || one(&|c| c.kind == Kind::Table)
                || one(&|c| c.kind == Kind::List)
                || (one(&|c| c.kind == Kind::Subitem)
                    && children
                        .first()
                        .is_some_and(|f| children.iter().all(|c| c.level == f.level)));
            let valid = if children.is_empty() {
                text
            } else {
                group && !text
            };
            if !valid {
                ctx.diag(
                    "AMEND-02",
                    "An amendment content is one group of children, or text only",
                    &n.path,
                    n.span.start,
                    n.span.end,
                );
            }
        }
        _ => {}
    }
}

pub(super) fn has_gfm_table(text: &str) -> bool {
    use pulldown_cmark::{Event, Options, Parser, Tag};
    Parser::new_ext(text, Options::ENABLE_TABLES).any(|e| matches!(e, Event::Start(Tag::Table(_))))
}
