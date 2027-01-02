//! DIR-01 lexical grammar (grammar/v1alpha2/directives.ebnf), applied only to
//! eligible CommonMark regions.
use super::kind::Kind;
use crate::common::number::{number, Digits};

/// A reserved marker line.
pub(super) enum Marker {
    /// `end-…`: closes the innermost container of this kind.
    Close(Kind),
    Preamble,
    EnactStatement,
    Toc,
    Open(Container),
    /// HEAD-05 (loj/v1alpha4): the kind and canonical number of the heading
    /// on the next line, whose label is not read. It has no closing marker.
    /// Without a `number` (`numbering=none`, loj/v1alpha5 HEAD-06), the
    /// heading is a classification that has no number.
    Heading {
        kind: Kind,
        number: Option<String>,
    },
}

/// An opening marker of a container, with the attributes its kind requires.
pub(super) enum Container {
    /// `display_length` (loj/v1alpha4 DISP-01): the code points of a display
    /// number with no separator after it.
    Paragraph {
        number: String,
        implicit: bool,
        caption: bool,
        display_length: Option<usize>,
        deleted: bool,
    },
    /// The `number` of a deleted item may be a range (`19:20`, DISP-02).
    Item {
        number: String,
        display_length: Option<usize>,
        deleted: bool,
    },
    Subitem {
        number: String,
        level: usize,
        display_length: Option<usize>,
        deleted: bool,
    },
    /// LIST-01: one line of an unnumbered enumeration.
    List {
        number: String,
    },
    Table {
        number: String,
    },
    Row {
        header: bool,
        key: String,
    },
    Cell {
        rowspan: Option<u64>,
        colspan: Option<u64>,
    },
    /// AMEND-01: an amendment with content; `implicit` when it has no
    /// instruction text (`instruction=implicit`).
    Amendment {
        number: String,
        implicit: bool,
    },
    /// AMEND-01/02: the content of an amendment.
    AmendmentContent,
    /// FIG-01 (loj/v1alpha4): the place of a figure. It has no closing marker
    /// and holds nothing.
    Figure {
        number: String,
    },
}

impl Container {
    pub(super) fn kind(&self) -> Kind {
        match self {
            Container::Paragraph { .. } => Kind::Paragraph,
            Container::Item { .. } => Kind::Item,
            Container::Subitem { .. } => Kind::Subitem,
            Container::List { .. } => Kind::List,
            Container::Table { .. } => Kind::Table,
            Container::Row { .. } => Kind::Row,
            Container::Cell { .. } => Kind::Cell,
            Container::Amendment { .. } => Kind::Amendment,
            Container::AmendmentContent => Kind::AmendmentContent,
            Container::Figure { .. } => Kind::Figure,
        }
    }
}

/// A lexical error: DIR-01 plus any rule that constrains the offending value.
pub(super) struct Invalid {
    pub(super) also: Option<&'static str>,
    /// HEAD-06 (loj/v1alpha5): a `heading` marker with both of `number` and
    /// `numbering`, with neither, or with `kind=article numbering=none`. It
    /// still marks the heading on the next line, whose kind and number are
    /// not decided; this is the kind that the marker gives.
    pub(super) heading: Option<Kind>,
}

fn invalid() -> Invalid {
    Invalid {
        also: None,
        heading: None,
    }
}

fn invalid_as(rule: &'static str) -> Invalid {
    Invalid {
        also: Some(rule),
        heading: None,
    }
}

fn span(v: &str) -> Result<u64, Invalid> {
    let n = v
        .parse::<u64>()
        .ok()
        .filter(|n| n.to_string() == v)
        .ok_or_else(invalid)?;
    if n < 2 {
        // TABLE-03: an explicit span is at least two, including no explicit default.
        return Err(invalid_as("TABLE-03"));
    }
    Ok(n)
}

#[cfg(test)]
pub(super) fn marker(s: &str) -> Result<Marker, Invalid> {
    parse_marker(s, super::Version::V1alpha2)
}

pub(super) fn parse_marker(s: &str, version: super::Version) -> Result<Marker, Invalid> {
    let inner = s
        .strip_prefix("<!-- loj:")
        .and_then(|s| s.strip_suffix(" -->"))
        .ok_or_else(invalid)?;
    if let Some(k) = inner.strip_prefix("end-") {
        return Ok(Marker::Close(Kind::from_marker(k).ok_or_else(invalid)?));
    }
    if inner.contains(['\t', '\r', '\n'])
        || inner.contains("  ")
        || inner.starts_with(' ')
        || inner.ends_with(' ')
    {
        return Err(invalid());
    }
    if let Some(attributes) = inner.strip_prefix("heading ") {
        if version < super::Version::V1alpha4 {
            return Err(invalid());
        }
        return heading(attributes, version);
    }
    // FIG-01: `number` is the only attribute. A bare `figure`, `end-figure`
    // and every figure before loj/v1alpha4 are unknown markers.
    if let Some(attributes) = inner
        .strip_prefix("figure ")
        .filter(|_| version >= super::Version::V1alpha4)
    {
        let number = attributes
            .strip_prefix("number=")
            .and_then(|v| number(v, &['-'], Digits::Ascii))
            .ok_or_else(invalid)?;
        return Ok(Marker::Open(Container::Figure { number }));
    }
    let mut words = inner.split(' ').filter(|s| !s.is_empty());
    let kind = Kind::from_marker(words.next().ok_or_else(invalid)?).ok_or_else(invalid)?;
    let v4 = version >= super::Version::V1alpha4;
    let v5 = version >= super::Version::V1alpha5;
    let allowed: &[&str] = match kind {
        Kind::Paragraph if v5 => &["number", "numbering", "caption", "display-length", "status"],
        Kind::Item if v5 => &["number", "display-length", "status"],
        Kind::Subitem if v5 => &["number", "level", "display-length", "status"],
        Kind::Paragraph if v4 => &["number", "numbering", "caption", "display-length"],
        Kind::Paragraph => &["number", "numbering", "caption"],
        Kind::Item if v4 => &["number", "display-length"],
        Kind::Item | Kind::List | Kind::Table => &["number"],
        Kind::Amendment => &["number", "instruction"],
        Kind::Subitem if v4 => &["number", "level", "display-length"],
        Kind::Subitem => &["number", "level"],
        Kind::Row if version != super::Version::V1alpha2 => &["key", "role"],
        Kind::Row => &["key"],
        Kind::Cell => &["rowspan", "colspan"],
        _ => &[],
    };
    let (mut num, mut level, mut numbering, mut key) = (None, None, None, None);
    let (mut rowspan, mut colspan) = (None, None);
    let mut header = false;
    let mut caption = false;
    let mut instruction_implicit = false;
    let mut display_length = None;
    let mut deleted = false;
    let mut range = false;
    let mut error: Option<Invalid> = None;
    let mut seen = std::collections::HashSet::new();
    for word in words {
        let (k, v) = word.split_once('=').ok_or_else(invalid)?;
        if !seen.insert(k) || !allowed.contains(&k) {
            return Err(invalid());
        }
        match k {
            "role" if v == "header" => header = true,
            "role" => return Err(invalid()),
            "caption" if v == "present" => caption = true,
            "caption" => return Err(invalid()),
            // AMEND-01: `implicit` is the only value; `explicit` is never written.
            "instruction" if v == "implicit" => instruction_implicit = true,
            "instruction" => return Err(invalid()),
            // DISP-02 (loj/v1alpha5): `deleted` is the only value.
            "status" if v == "deleted" => deleted = true,
            "status" => return Err(invalid()),
            // DISP-02: the items deleted under one display number.
            "number" if v5 && kind == Kind::Item && v.contains(':') => {
                let end = |n: &str| number(n, &['-'], Digits::Ascii);
                let (a, b) = v.split_once(':').ok_or_else(invalid)?;
                num = Some(format!(
                    "{}:{}",
                    end(a).ok_or_else(invalid)?,
                    end(b).ok_or_else(invalid)?
                ));
                range = true;
            }
            "number" => num = Some(number(v, &['-'], Digits::Ascii).ok_or_else(invalid)?),
            "level" => {
                let n = v.parse::<usize>().ok().ok_or_else(invalid)?;
                if n == 0 || n > 10 || n.to_string() != v {
                    return Err(invalid());
                }
                level = Some(n);
            }
            "numbering" => {
                numbering = Some(match v {
                    "explicit" => false,
                    "implicit" => true,
                    _ => return Err(invalid()),
                })
            }
            "key" => {
                // TABLE-02: lowercase Crockford Base32, four characters.
                if v.len() != 4
                    || !v
                        .bytes()
                        .all(|b| b.is_ascii_digit() || b"abcdefghjkmnpqrstvwxyz".contains(&b))
                {
                    return Err(invalid_as("TABLE-02"));
                }
                key = Some(v.to_owned());
            }
            // DISP-01 (loj/v1alpha4): 1 to 99 in decimal, no leading zero.
            "display-length" => {
                let n = v.parse::<usize>().ok().ok_or_else(invalid)?;
                if !(1..=99).contains(&n) || n.to_string() != v {
                    return Err(invalid());
                }
                display_length = Some(n);
            }
            "rowspan" | "colspan" => match span(v) {
                Ok(n) if k == "rowspan" => rowspan = Some(n),
                Ok(n) => colspan = Some(n),
                Err(e) => error = Some(e),
            },
            _ => unreachable!(),
        }
    }
    if let Some(e) = error {
        return Err(e);
    }
    // DISP-02: only deleted items have a range of numbers.
    if range && !deleted {
        return Err(invalid());
    }
    // A required attribute that is missing is a lexical error (DIR-01).
    let number = num.ok_or_else(invalid);
    Ok(match kind {
        Kind::Preamble => Marker::Preamble,
        Kind::EnactStatement => Marker::EnactStatement,
        Kind::Toc => Marker::Toc,
        Kind::Paragraph => Marker::Open(Container::Paragraph {
            number: number?,
            implicit: numbering.unwrap_or(false),
            caption,
            display_length,
            deleted,
        }),
        Kind::Item => Marker::Open(Container::Item {
            number: number?,
            display_length,
            deleted,
        }),
        Kind::List => Marker::Open(Container::List { number: number? }),
        Kind::Table => Marker::Open(Container::Table { number: number? }),
        Kind::Subitem => Marker::Open(Container::Subitem {
            number: number?,
            level: level.ok_or_else(invalid)?,
            display_length,
            deleted,
        }),
        Kind::Row => Marker::Open(Container::Row {
            header,
            key: key.ok_or(invalid_as("TABLE-02"))?,
        }),
        Kind::Cell => Marker::Open(Container::Cell { rowspan, colspan }),
        Kind::Amendment => Marker::Open(Container::Amendment {
            number: number?,
            implicit: instruction_implicit,
        }),
        Kind::AmendmentContent => Marker::Open(Container::AmendmentContent),
        // `Kind::from_marker` returns no other kind.
        _ => return Err(invalid()),
    })
}

/// The attributes of a `heading` marker: `kind`, and one of `number`
/// (HEAD-05) and `numbering=none` (loj/v1alpha5 HEAD-06), each once.
fn heading(attributes: &str, version: super::Version) -> Result<Marker, Invalid> {
    let (mut kind, mut num, mut unnumbered) = (None, None, false);
    for word in attributes.split(' ') {
        let (k, v) = word.split_once('=').ok_or_else(invalid)?;
        match k {
            "kind" if kind.is_none() => {
                kind = Some(match v {
                    "part" => Kind::Part,
                    "chapter" => Kind::Chapter,
                    "section" => Kind::Section,
                    "subsection" => Kind::Subsection,
                    "division" => Kind::Division,
                    "article" => Kind::Article,
                    _ => return Err(invalid()),
                });
            }
            "number" if num.is_none() => num = Some(number(v, &['-'], Digits::Ascii)),
            "numbering" if version >= super::Version::V1alpha5 && v == "none" && !unnumbered => {
                unnumbered = true;
            }
            _ => return Err(invalid()),
        }
    }
    let kind = kind.ok_or_else(invalid)?;
    match num {
        Some(number) if !unnumbered => {
            let number = Some(number.ok_or_else(invalid)?);
            return Ok(Marker::Heading { kind, number });
        }
        None if unnumbered && kind != Kind::Article => {
            return Ok(Marker::Heading { kind, number: None });
        }
        _ => {}
    }
    Err(Invalid {
        also: None,
        heading: (version >= super::Version::V1alpha5).then_some(kind),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HEAD-05 (loj/v1alpha4): a `heading` marker gives a kind and a number
    /// and has no closing marker.
    #[test]
    fn heading_markers() {
        let v4 = |s: &str| parse_marker(s, super::super::Version::V1alpha4);
        assert!(matches!(
            v4("<!-- loj:heading kind=section number=4 -->"),
            Ok(Marker::Heading { kind: Kind::Section, number }) if number.as_deref() == Some("4")
        ));
        assert!(matches!(
            v4("<!-- loj:heading number=12-2 kind=article -->"),
            Ok(Marker::Heading { kind: Kind::Article, number }) if number.as_deref() == Some("12-2")
        ));
        for bad in [
            "<!-- loj:heading -->",
            "<!-- loj:heading kind=section -->",
            "<!-- loj:heading number=4 -->",
            "<!-- loj:heading kind=paragraph number=4 -->",
            "<!-- loj:heading kind=section number=4 kind=section -->",
            "<!-- loj:heading kind=section number=04 -->",
            "<!-- loj:heading kind=section  number=4 -->",
            "<!-- loj:heading kind=section number=4 caption=present -->",
            "<!-- loj:end-heading -->",
        ] {
            assert!(v4(bad).is_err(), "{bad}");
        }
        assert!(parse_marker(
            "<!-- loj:heading kind=section number=4 -->",
            super::super::Version::V1alpha3
        )
        .is_err());
    }

    /// FIG-01 (loj/v1alpha4): a `figure` marker has a number and no closing
    /// marker, and is unknown before v1alpha4.
    #[test]
    fn figure_markers() {
        let v4 = |s: &str| parse_marker(s, super::super::Version::V1alpha4);
        assert!(matches!(
            v4("<!-- loj:figure number=12 -->"),
            Ok(Marker::Open(Container::Figure { number })) if number == "12"
        ));
        for bad in [
            "<!-- loj:figure -->",
            "<!-- loj:figure number= -->",
            "<!-- loj:figure number=01 -->",
            "<!-- loj:figure number=0 -->",
            "<!-- loj:figure number=1 number=1 -->",
            "<!-- loj:figure number=1 title=a -->",
            "<!-- loj:figure title=a -->",
            "<!-- loj:figure  number=1 -->",
            "<!-- loj:end-figure -->",
        ] {
            assert!(v4(bad).is_err(), "{bad}");
        }
        for version in [
            super::super::Version::V1alpha2,
            super::super::Version::V1alpha3,
        ] {
            assert!(parse_marker("<!-- loj:figure number=1 -->", version).is_err());
        }
    }

    /// DISP-01 (loj/v1alpha4): `display-length` is 1 to 99 without a leading
    /// zero, on paragraphs, items and subitems, and unknown before v1alpha4.
    #[test]
    fn display_length_is_lexical_in_v1alpha4_only() {
        let v4 = |s: &str| parse_marker(s, super::super::Version::V1alpha4);
        for ok in [
            "<!-- loj:item number=1 display-length=1 -->",
            "<!-- loj:item display-length=99 number=1 -->",
            "<!-- loj:paragraph number=2 display-length=3 caption=present -->",
            "<!-- loj:subitem level=1 number=1 display-length=2 -->",
        ] {
            assert!(v4(ok).is_ok(), "{ok}");
        }
        assert!(matches!(
            v4("<!-- loj:item number=1 display-length=12 -->"),
            Ok(Marker::Open(Container::Item {
                display_length: Some(12),
                ..
            }))
        ));
        for bad in [
            "<!-- loj:item number=1 display-length=0 -->",
            "<!-- loj:item number=1 display-length=01 -->",
            "<!-- loj:item number=1 display-length=100 -->",
            "<!-- loj:item number=1 display-length= -->",
            "<!-- loj:item number=1 display-length=1 display-length=1 -->",
            "<!-- loj:list number=1 display-length=1 -->",
        ] {
            assert!(v4(bad).is_err(), "{bad}");
        }
        assert!(marker("<!-- loj:item number=1 display-length=1 -->").is_err());
        assert!(parse_marker(
            "<!-- loj:item number=1 display-length=1 -->",
            super::super::Version::V1alpha3
        )
        .is_err());
    }
    #[test]
    fn grammar() {
        assert!(matches!(
            marker("<!-- loj:paragraph numbering=implicit number=2 -->"),
            Ok(Marker::Open(Container::Paragraph { implicit: true, number, .. })) if number == "2"
        ));
        assert!(matches!(
            marker("<!-- loj:paragraph number=3 -->"),
            Ok(Marker::Open(Container::Paragraph {
                implicit: false,
                ..
            }))
        ));
        assert!(matches!(
            marker("<!-- loj:subitem number=1 level=2 -->"),
            Ok(Marker::Open(Container::Subitem { level: 2, .. }))
        ));
        assert!(matches!(
            marker("<!-- loj:row key=k3v9 -->"),
            Ok(Marker::Open(Container::Row { key, header: false })) if key == "k3v9"
        ));
        assert!(matches!(
            marker("<!-- loj:cell colspan=2 rowspan=10 -->"),
            Ok(Marker::Open(Container::Cell {
                rowspan: Some(10),
                colspan: Some(2)
            }))
        ));
        assert!(matches!(
            marker("<!-- loj:preamble -->"),
            Ok(Marker::Preamble)
        ));
        // A required attribute that is missing is refused, never defaulted.
        for bad in [
            "<!-- loj:item -->",
            "<!-- loj:table -->",
            "<!-- loj:list -->",
            "<!-- loj:subitem number=1 -->",
            "<!-- loj:subitem level=1 -->",
        ] {
            assert!(marker(bad).is_err_and(|e| e.also.is_none()), "{bad}");
        }
        assert!(marker("<!-- loj:row -->").is_err_and(|e| e.also == Some("TABLE-02")));
        assert!(marker("<!-- loj:subitem number=1 level=2 -->").is_ok());
        assert!(marker("<!-- loj:cell -->").is_ok());
        // LIST-01, not DIR-01, refuses a branch number of a list.
        assert!(matches!(
            marker("<!-- loj:list number=2-1 -->"),
            Ok(Marker::Open(Container::List { number })) if number == "2-1"
        ));
        assert!(matches!(
            marker("<!-- loj:end-list -->"),
            Ok(Marker::Close(Kind::List))
        ));
        assert!(marker("<!-- loj:list number=1 level=1 -->").is_err());
        assert!(marker("<!-- loj:cell colspan=2 rowspan=10 -->").is_ok());
        assert!(marker("<!-- loj:enact-statement -->").is_ok());
        assert!(matches!(
            marker("<!-- loj:amendment number=2 -->"),
            Ok(Marker::Open(Container::Amendment { number, implicit: false })) if number == "2"
        ));
        assert!(matches!(
            marker("<!-- loj:amendment instruction=implicit number=1 -->"),
            Ok(Marker::Open(Container::Amendment { implicit: true, .. }))
        ));
        assert!(matches!(
            marker("<!-- loj:amendment-content -->"),
            Ok(Marker::Open(Container::AmendmentContent))
        ));
        assert!(matches!(
            marker("<!-- loj:end-amendment-content -->"),
            Ok(Marker::Close(Kind::AmendmentContent))
        ));
        for bad in [
            "<!-- loj:amendment -->",
            "<!-- loj:amendment instruction=implicit -->",
            "<!-- loj:amendment number=1 instruction=explicit -->",
            "<!-- loj:amendment number=1 instruction=Implicit -->",
            "<!-- loj:amendment number=1 instruction=implicit instruction=implicit -->",
            "<!-- loj:item number=1 instruction=implicit -->",
            "<!-- loj:amendment-content number=1 -->",
        ] {
            assert!(marker(bad).is_err(), "{bad}");
        }
        assert!(matches!(
            marker("<!-- loj:end-preamble -->"),
            Ok(Marker::Close(Kind::Preamble))
        ));
        for bad in [
            "<!-- loj:paragraph -->",
            "<!-- loj:paragraph number=1 number=1 -->",
            "<!-- loj:paragraph number=01 -->",
            "<!-- loj:paragraph number=1 numbering=none -->",
            "<!-- loj:item number=1 numbering=explicit -->",
            "<!-- loj:preamble number=1 -->",
            "<!-- loj:end-paragraph number=1 -->",
            "<!-- loj:Paragraph number=1 -->",
            "<!-- loj:paragraph\tnumber=1 -->",
        ] {
            assert!(marker(bad).is_err(), "{bad}");
        }
        assert_eq!(
            marker("<!-- loj:row key=K3V9 -->").err().unwrap().also,
            Some("TABLE-02")
        );
        assert_eq!(
            marker("<!-- loj:row key=k3vi -->").err().unwrap().also,
            Some("TABLE-02")
        );
        assert_eq!(
            marker("<!-- loj:cell colspan=1 -->").err().unwrap().also,
            Some("TABLE-03")
        );
        assert_eq!(
            marker("<!-- loj:cell rowspan=0 -->").err().unwrap().also,
            Some("TABLE-03")
        );
    }
}
