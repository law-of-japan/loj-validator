//! Rubies of loj/v1alpha4 (RUBY-01, RUBY-02). CommonMark determines which
//! strings are tags: code, image descriptions, destinations, titles, link
//! reference definitions and escaped strings hold none.
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;

/// One `<ruby>base<rt>text</rt></ruby>`, as byte ranges of the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Ruby {
    pub span: Range<usize>,
    pub base: Range<usize>,
    pub text: Range<usize>,
}

/// The ruby tags of one Markdown file, in order.
#[derive(Debug, Default)]
pub(super) struct Rubies {
    pub forms: Vec<Ruby>,
    /// Every ruby tag, and whether it is a part of one of `forms`.
    pub tags: Vec<(Range<usize>, bool)>,
}

impl Rubies {
    /// The tags that start in `span`.
    pub fn tags_in(&self, span: &Range<usize>) -> &[(Range<usize>, bool)] {
        let first = self.tags.partition_point(|(t, _)| t.start < span.start);
        let end = self.tags.partition_point(|(t, _)| t.start < span.end);
        &self.tags[first..end.max(first)]
    }

    /// The rubies that lie in `span`. A ruby is within one line and one
    /// link label, so no fragment of a body cuts it.
    pub fn forms_in(&self, span: &Range<usize>) -> &[Ruby] {
        let first = self.forms.partition_point(|r| r.span.start < span.start);
        let end = self.forms.partition_point(|r| r.span.end <= span.end);
        &self.forms[first..end.max(first)]
    }

    /// The code points of `span` after each ruby is replaced by its base.
    pub fn length(&self, source: &str, span: &Range<usize>) -> usize {
        let count = |r: &Range<usize>| source[r.clone()].chars().count();
        let removed: usize = self
            .forms_in(span)
            .iter()
            .map(|r| count(&r.span) - count(&r.base))
            .sum();
        count(span) - removed
    }

    /// `span` with each ruby replaced by its base and each other ruby tag
    /// removed: what the line would say without the notation.
    pub fn strip(&self, source: &str, span: &Range<usize>) -> String {
        let mut out = String::new();
        let mut cursor = span.start;
        let mut forms = self.forms_in(span).iter().peekable();
        for (tag, _) in self.tags_in(span) {
            if tag.start < cursor {
                continue;
            }
            out.push_str(&source[cursor..tag.start]);
            cursor = tag.end.min(span.end);
            if let Some(ruby) = forms.next_if(|r| r.span.start == tag.start) {
                out.push_str(&source[ruby.base.clone()]);
                cursor = ruby.span.end;
            }
        }
        out.push_str(&source[cursor..span.end]);
        out
    }
}

/// Where a form that has been read so far ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Base,
    Text,
    Closed,
}

struct Partial {
    stage: Stage,
    start: usize,
    /// Index in `Rubies::tags` of the first tag of the form.
    tag: usize,
    base: Range<usize>,
    text: Range<usize>,
    /// End of the source read so far; the next event must start here.
    end: usize,
}

/// The pieces of the text of an HTML block: where each starts in that text,
/// and its range in the source.
type Pieces = Vec<(usize, Range<usize>)>;

fn ruby_name(name: &str) -> bool {
    ["ruby", "rt", "rp"]
        .iter()
        .any(|n| name.eq_ignore_ascii_case(n))
}

/// Whether some character is not white space (MD-04).
fn solid(s: &str) -> bool {
    s.chars().any(|c| !super::syntax::white_space(c))
}

pub(super) fn scan(source: &str) -> Rubies {
    let mut found = Rubies::default();
    let mut partial: Option<Partial> = None;
    let mut images = 0usize;
    // The HTML block being read: its text and where each piece came from.
    let mut html: Option<(String, Pieces)> = None;
    for (event, span) in Parser::new(source).into_offset_iter() {
        if crate::cancellation::checkpoint() {
            break;
        }
        let open = partial.take().filter(|p| p.end == span.start);
        match event {
            Event::Start(Tag::Image { .. }) => images += 1,
            Event::End(TagEnd::Image) => images = images.saturating_sub(1),
            Event::Start(Tag::HtmlBlock) => html = Some((String::new(), Vec::new())),
            Event::Html(text) => {
                if let Some((block, pieces)) = html.as_mut() {
                    pieces.push((block.len(), span));
                    block.push_str(&text);
                }
            }
            Event::End(TagEnd::HtmlBlock) => {
                if let Some((block, pieces)) = html.take() {
                    for tag in block_tags(&block) {
                        found.tags.push((locate(&pieces, &tag), false));
                    }
                }
            }
            Event::Text(text) => {
                // Text that CommonMark changed (an escape, a character
                // reference) differs from the source or leaves a hole.
                partial = open.filter(|p| {
                    p.stage != Stage::Closed
                        && source[span.clone()] == *text
                        && !text.contains(['\r', '\n'])
                });
                if let Some(p) = partial.as_mut() {
                    p.end = span.end;
                }
            }
            Event::InlineHtml(text) if images == 0 => {
                let tag = found.tags.len();
                if TAG
                    .captures(&text)
                    .and_then(|c| c.get(1))
                    .is_some_and(|name| ruby_name(name.as_str()))
                {
                    found.tags.push((span.clone(), false));
                }
                partial = match (&*text, open) {
                    ("<ruby>", _) => Some(Partial {
                        stage: Stage::Base,
                        start: span.start,
                        tag,
                        base: span.end..span.end,
                        text: span.end..span.end,
                        end: span.end,
                    }),
                    ("<rt>", Some(p)) if p.stage == Stage::Base => {
                        let base = p.base.start..span.start;
                        solid(&source[base.clone()]).then_some(Partial {
                            stage: Stage::Text,
                            base,
                            text: span.end..span.end,
                            end: span.end,
                            ..p
                        })
                    }
                    ("</rt>", Some(p)) if p.stage == Stage::Text => {
                        let text = p.text.start..span.start;
                        solid(&source[text.clone()]).then_some(Partial {
                            stage: Stage::Closed,
                            text,
                            end: span.end,
                            ..p
                        })
                    }
                    ("</ruby>", Some(p)) if p.stage == Stage::Closed => {
                        for (_, valid) in &mut found.tags[p.tag..] {
                            *valid = true;
                        }
                        found.forms.push(Ruby {
                            span: p.start..span.end,
                            base: p.base,
                            text: p.text,
                        });
                        None
                    }
                    _ => None,
                };
            }
            _ => {}
        }
    }
    found
}

/// Whether a file holds a ruby tag, headings included: the precondition of
/// the AST mapping table of loj/v1alpha4 (AST-03).
pub(crate) fn has_ruby_tag(source: &str) -> bool {
    !scan(source).tags.is_empty()
}

/// The source range of a range of the text of an HTML block.
fn locate(pieces: &Pieces, range: &Range<usize>) -> Range<usize> {
    let at = |offset: usize| {
        let i = pieces
            .partition_point(|(start, _)| *start <= offset)
            .saturating_sub(1);
        pieces.get(i).map_or(0, |(start, span)| {
            span.start.saturating_add(offset - start).min(span.end)
        })
    };
    // The last byte of a tag is `>`; its end is one past it.
    at(range.start)..at(range.end - 1) + 1
}

/// An open or closing tag of CommonMark at the start of a string; group 1 is
/// the name. White space holds at most one line ending.
static TAG: LazyLock<Regex> = LazyLock::new(|| {
    let space = r"[ \t]*(?:\r\n|\n|\r)?[ \t]*";
    let required = r"(?:[ \t]+(?:\r\n|\n|\r)?[ \t]*|(?:\r\n|\n|\r)[ \t]*)";
    let value = r#"(?:[^ \t\r\n"'=<>`]+|'[^']*'|"[^"]*")"#;
    Regex::new(&format!(
        r"^</?([A-Za-z][A-Za-z0-9-]*)(?:(?:{required}[A-Za-z_:][A-Za-z0-9_.:-]*(?:{space}={space}{value})?)*{space}/?>)"
    ))
    .expect("constant regex")
});

/// Whether what `TAG` matched is a tag: a closing tag has no attribute and
/// no `/` at its end.
fn is_tag(tag: &str, name_end: usize) -> bool {
    !tag.starts_with("</")
        || tag[name_end..]
            .trim_end_matches('>')
            .trim_matches([' ', '\t', '\r', '\n'])
            .is_empty()
}

/// Other raw HTML by its opening string: how much of it the end may not
/// overlap, and its end.
const OTHER: [(&str, usize, &str); 3] =
    [("<!--", 4, "-->"), ("<?", 2, "?>"), ("<![CDATA[", 9, "]]>")];

/// RUBY-01: the ruby tags of an HTML block. The earliest string that has the
/// form of raw HTML is taken each time, so a tag inside a comment or an
/// attribute value is not one.
fn block_tags(block: &str) -> Vec<Range<usize>> {
    let mut tags = Vec::new();
    let mut at = 0;
    // An end that is not in the rest of the block is not searched again.
    let mut absent = [false; OTHER.len() + 1];
    while let Some(start) = block[at..].find('<').map(|i| at + i) {
        if crate::cancellation::checkpoint() {
            break;
        }
        let rest = &block[start..];
        at = start + 1;
        if let Some(c) = TAG.captures(rest) {
            let (Some(all), Some(name)) = (c.get(0), c.get(1)) else {
                continue;
            };
            if is_tag(all.as_str(), name.end()) {
                at = start + all.end();
                if ruby_name(name.as_str()) {
                    tags.push(start..at);
                }
            }
            continue;
        }
        if let Some(short) = ["<!-->", "<!--->"].iter().find(|s| rest.starts_with(**s)) {
            at = start + short.len();
            continue;
        }
        let other = OTHER
            .iter()
            .position(|(open, ..)| rest.starts_with(open))
            .map(|i| (i, OTHER[i].1, OTHER[i].2))
            .or_else(|| {
                (rest.starts_with("<!")
                    && rest.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic))
                .then_some((OTHER.len(), 2, ">"))
            });
        if let Some((i, skip, end)) = other.filter(|(i, ..)| !absent[*i]) {
            match rest[skip..].find(end) {
                Some(found) => at = start + skip + found + end.len(),
                None => absent[i] = true,
            }
        }
    }
    tags
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUBY: &str = "<ruby>竿<rt>ざお</rt></ruby>";

    fn parts(source: &str) -> (Vec<(&str, &str)>, Vec<&str>) {
        let found = scan(source);
        (
            found
                .forms
                .iter()
                .map(|r| (&source[r.base.clone()], &source[r.text.clone()]))
                .collect(),
            found
                .tags
                .iter()
                .filter(|(_, valid)| !valid)
                .map(|(t, _)| &source[t.clone()])
                .collect(),
        )
    }

    #[test]
    fn forms_are_read_in_text_emphasis_and_links() {
        for source in [
            format!("旗{RUBY}側"),
            format!("**旗{RUBY}**"),
            format!("[旗{RUBY}](lojref:main)"),
            format!("[旗{RUBY}][x]\n\n[x]: https://example.invalid"),
            format!("旗\r\n{RUBY}側\r\n"),
            format!("- {RUBY}"),
            format!("> 旗\n> {RUBY}"),
        ] {
            assert_eq!(parts(&source), (vec![("竿", "ざお")], vec![]), "{source:?}");
        }
        // Characters that do not act as delimiters are plain text.
        assert_eq!(
            parts("<ruby>a * b_c [d] & e<rt>　x</rt></ruby>").0,
            [("a * b_c [d] & e", "　x")]
        );
    }

    #[test]
    fn strings_that_are_not_tags_are_left_alone() {
        for source in [
            format!("`{RUBY}`"),
            format!("```\n{RUBY}\n```\n"),
            format!("    {RUBY}\n"),
            format!("![{RUBY}](x.png)"),
            "[a](<ruby> \"<rt>\")".into(),
            "[a]: <ruby> '<rt>'\n".into(),
            "\\<ruby>竿\\<rt>".into(),
            format!("旗<!-- {RUBY} -->"),
            format!("<!-- {RUBY} -->\n"),
            format!("<!--\n{RUBY}\n-->\n"),
            format!("<div>\n<!-- {RUBY} -->\n</div>\n"),
            "<div title=\"<ruby>\">\n</div>\n".into(),
            "<?x <ruby> ?>\n".into(),
            "<![CDATA[<ruby>]]>\n".into(),
            "<rubyx> <r-t> < ruby>".into(),
            "<div>\n<rubyx> </rt x> </rt/> <ruby =>\n</div>\n".into(),
        ] {
            assert_eq!(parts(&source), (vec![], vec![]), "{source:?}");
            assert!(!has_ruby_tag(&source), "{source:?}");
        }
    }

    #[test]
    fn every_other_tag_is_stray() {
        for (source, stray) in [
            ("<ruby >竿<rt>ざお</rt></ruby>", 4),
            ("<RUBY>竿<rt>ざお</rt></ruby>", 4),
            ("<ruby/>", 1),
            ("<ruby\nlang=\"ja\">竿", 1),
            ("<ruby>竿<rt>ざお</rt>側</ruby>", 4),
            ("<ruby>　<rt>ざお</rt></ruby>", 4),
            ("<ruby>竿<rt> </rt></ruby>", 4),
            ("<ruby>竿<rt>ざ\nお</rt></ruby>", 4),
            ("<ruby>竿\\*<rt>ざお</rt></ruby>", 4),
            ("<ruby>&amp;<rt>ざお</rt></ruby>", 4),
            ("<ruby>`竿`<rt>ざお</rt></ruby>", 4),
            ("<ruby>[竿](x)<rt>ざお</rt></ruby>", 4),
            ("<ruby>![竿](x)<rt>ざお</rt></ruby>", 4),
            ("<ruby>竿<!-- x --><rt>ざお</rt></ruby>", 4),
            ("*a<ruby>竿*b<rt>ざお</rt></ruby>", 4),
            ("<ruby>竿</ruby>", 2),
            ("<rt>ざお</rt>", 2),
            // Any type of HTML block, unclosed comments included.
            ("<div>\n<ruby>竿<rt>ざお</rt></ruby>\n</div>\n", 4),
            ("<pre>\n<ruby>竿<rt>ざお</rt></ruby>\n</pre>\n", 4),
            ("<ruby>\n竿<rt>ざお</rt></ruby>\n", 4),
            ("<!-- x --> <ruby>竿<rt>ざお</rt></ruby>\n", 4),
            ("<pre>\n<!-- <ruby>\n</pre>\n", 1),
            ("<!--> <ruby>\n", 1),
            ("<div>\n<a title='x> <rt>\n</div>\n", 1),
        ] {
            let (forms, tags) = parts(source);
            assert_eq!((forms.len(), tags.len()), (0, stray), "{source:?}");
            assert!(tags.iter().all(|t| t.starts_with('<') && t.ends_with('>')));
        }
    }

    #[test]
    fn only_the_inner_form_of_a_nested_ruby_is_valid() {
        assert_eq!(
            parts("<ruby>旗<ruby>竿<rt>ざお</rt></ruby><rt>はたざお</rt></ruby>"),
            (
                vec![("竿", "ざお")],
                vec!["<ruby>", "<rt>", "</rt>", "</ruby>"]
            )
        );
    }

    #[test]
    fn tags_of_html_blocks_are_located_in_the_source() {
        let source = "> <div>\r\n> 旗<ruby\r\n> lang=ja>竿\r\n> </div>\r\n";
        let found = scan(source);
        assert_eq!(found.tags.len(), 1);
        assert_eq!(&source[found.tags[0].0.clone()], "<ruby\r\n> lang=ja>");
    }

    #[test]
    fn lengths_and_stripped_lines_use_the_base() {
        let source = format!("旗{RUBY}側<rp>（</rp>");
        let found = scan(&source);
        assert_eq!(found.strip(&source, &(0..source.len())), "旗竿側（");
        let end = source.find("<rp>").unwrap();
        assert_eq!(found.length(&source, &(0..end)), 3);
    }

    #[test]
    fn many_unclosed_openings_are_read_in_linear_time() {
        let source = format!(
            "<pre>\n{}\n</pre>\n",
            "<!-- <? <![CDATA[ <!a <a b='".repeat(200_000)
        );
        assert!(scan(&source).tags.is_empty());
    }
}
