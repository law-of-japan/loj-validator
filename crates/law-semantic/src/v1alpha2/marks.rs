//! CommonMark determines which links are marks. Keep the label's original
//! Markdown (including escapes and entities), not the rendered event text.
use pulldown_cmark::{Event, LinkType, Parser, Tag, TagEnd};
use std::ops::Range;

pub(super) struct Link {
    pub span: Range<usize>,
    label: Range<usize>,
    inline: bool,
    pub clause: bool,
    pub form_ok: bool,
    pub target: String,
}

pub(super) struct Mark {
    pub node: String,
    pub path: String,
    pub offset: usize,
    pub length: usize,
    pub span: Range<usize>,
    pub clause: bool,
    pub form_ok: bool,
    pub target: String,
}

// Bound both the number of report entries and the total destination
// bytes after CommonMark expands repeated reference links.
#[derive(Default)]
pub(super) struct Budget {
    count: usize,
    bytes: usize,
}

pub(super) fn scan(
    source: &str,
    budget: &mut Budget,
    clauses: bool,
    mut reserved: impl FnMut(Range<usize>),
) -> Result<Vec<Link>, Range<usize>> {
    let mut links = Vec::new();
    let mut events = Parser::new(source).into_offset_iter();
    while let Some((event, span)) = events.next() {
        if crate::cancellation::checkpoint() {
            break;
        }
        let Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            ..
        }) = event
        else {
            continue;
        };
        let is_reserved = dest_url
            .get(..8)
            .is_some_and(|s| s.eq_ignore_ascii_case("lojxref:"));
        if !is_reserved
            && !dest_url
                .get(..7)
                .is_some_and(|s| s.eq_ignore_ascii_case("lojref:"))
        {
            continue;
        }
        budget.count += 1;
        budget.bytes += dest_url.len();
        if budget.count > 20_000 || budget.bytes > 16 * 1024 * 1024 {
            return Err(span);
        }
        if is_reserved && !clauses {
            reserved(span);
            continue;
        }
        let inline = link_type == LinkType::Inline;
        let start = span.start + 1;
        let mut end = start;
        for (inner, range) in events.by_ref() {
            if inner == Event::End(TagEnd::Link) {
                break;
            }
            end = end.max(range.end);
        }
        // The end event covers the entire link. The last inner event can
        // omit trailing source bytes (e.g. whitespace or an escape).
        if link_type != LinkType::Autolink {
            if let Some(i) = source[end..span.end].find(']') {
                end += i;
            }
        }
        // CommonMark returns the same title string for absent and empty.
        let suffix = source[end..span.end]
            .strip_suffix(')')
            .unwrap_or("")
            .trim_end();
        let empty_title = ["\"\"", "''", "()"].iter().any(|pair| {
            suffix
                .strip_suffix(pair)
                .is_some_and(|s| s.ends_with(char::is_whitespace))
        });
        links.push(Link {
            span,
            clause: is_reserved,
            label: start..end,
            inline,
            form_ok: inline
                && start < end
                && title.is_empty()
                && !empty_title
                && dest_url.starts_with(if is_reserved { "lojxref:" } else { "lojref:" }),
            target: dest_url[if is_reserved { 8 } else { 7 }..].to_owned(),
        });
    }
    Ok(links)
}

/// Whether a link (inline, reference or autolink, not an image) has a
/// destination that starts with `lojref:` or `lojxref:` in any ASCII case,
/// after CommonMark has resolved escapes and character references. Code
/// spans and unused link definitions produce no link, so they are not seen.
/// This is the precondition of the `loj/v1alpha2` row of the loj/v1alpha4
/// AST mapping table (spec/v1alpha4/06-semantic-model.md).
pub(crate) fn has_reference_link(source: &str) -> bool {
    Parser::new(source).any(|event| {
        matches!(event, Event::Start(Tag::Link { ref dest_url, .. })
        if ["lojref:", "lojxref:"].iter().any(|scheme| {
            dest_url
                .get(..scheme.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(scheme))
        }))
    })
}

impl Link {
    /// Slice a text fragment around the link delimiters. Record a mark
    /// once, even if its raw bytes intersect more than one fragment.
    #[allow(clippy::too_many_arguments)]
    pub fn project(
        &self,
        source: &str,
        span: Range<usize>,
        offset: usize,
        node: &str,
        path: &str,
        rubies: &super::ruby::Rubies,
        marks: &mut Vec<Mark>,
    ) -> Range<usize> {
        let kept = if self.inline { &self.label } else { &self.span };
        if span.contains(&self.span.start) {
            marks.push(Mark {
                node: node.into(),
                path: path.into(),
                offset: offset + usize::from(!self.inline),
                // REF-07: a ruby in the label counts as its base.
                length: rubies.length(source, &self.label),
                span: self.span.clone(),
                clause: self.clause,
                form_ok: self.form_ok,
                target: self.target.clone(),
            });
        }
        span.start.max(kept.start)..span.end.min(kept.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_links_are_found_in_any_case_but_not_in_code_or_images() {
        for source in [
            "[a](lojref:main)",
            "[a](LOJREF:main)",
            "[a](LojXref:x)",
            "[a]\n\n[a]: lojref:main",
            "[a][b]\n\n[b]: <lojxref:x>",
            "<lojref:main>",
            "[a](&#108;ojref:main)",
            "[a](lojref&#58;main)",
            "![i](x.png) [a](lojref:main)",
        ] {
            assert!(has_reference_link(source), "{source:?}");
        }
        for source in [
            "`[a](lojref:main)`",
            "    [a](lojref:main)",
            "[a]: lojref:main",
            "![i](lojref:main)",
            "[a](https://example.invalid/lojref:main)",
            "[a](lojre:main)",
            "\\[a](lojref:main) lojref:main",
        ] {
            assert!(!has_reference_link(source), "{source:?}");
        }
    }

    #[test]
    fn expanded_destinations_share_one_package_budget() {
        let mut budget = Budget {
            count: 0,
            bytes: 16 * 1024 * 1024 - 2 * "lojref:main".len(),
        };
        let source = "[a] [a]\n\n[a]: lojref:main";
        assert_eq!(scan(source, &mut budget, false, |_| {}).unwrap().len(), 2);
        assert_eq!(scan(source, &mut budget, false, |_| {}).err(), Some(0..3));
    }
}
