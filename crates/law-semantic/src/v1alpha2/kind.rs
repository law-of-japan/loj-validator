//! Node kinds of the loj/v1alpha2 AST (AST-01).

/// The kind of a node. The names in JSON come from [`Kind::as_str`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Law,
    MainProvision,
    SupplementaryProvision,
    AppendedMaterial,
    Part,
    Chapter,
    Section,
    Subsection,
    Division,
    Article,
    Paragraph,
    Item,
    Subitem,
    List,
    Table,
    Row,
    Cell,
    Preamble,
    EnactStatement,
    Toc,
    Amendment,
    AmendmentContent,
    /// FIG-02 (loj/v1alpha4): the place of a figure.
    Figure,
}

impl Kind {
    /// Every kind. A test compares the names with the AST schema.
    #[cfg(test)]
    pub(super) const ALL: [Kind; 23] = [
        Kind::Law,
        Kind::MainProvision,
        Kind::SupplementaryProvision,
        Kind::AppendedMaterial,
        Kind::Part,
        Kind::Chapter,
        Kind::Section,
        Kind::Subsection,
        Kind::Division,
        Kind::Article,
        Kind::Paragraph,
        Kind::Item,
        Kind::Subitem,
        Kind::List,
        Kind::Table,
        Kind::Row,
        Kind::Cell,
        Kind::Preamble,
        Kind::EnactStatement,
        Kind::Toc,
        Kind::Amendment,
        Kind::AmendmentContent,
        Kind::Figure,
    ];

    /// The `kind` value in the AST.
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Kind::Law => "Law",
            Kind::MainProvision => "MainProvision",
            Kind::SupplementaryProvision => "SupplementaryProvision",
            Kind::AppendedMaterial => "AppendedMaterial",
            Kind::Part => "Part",
            Kind::Chapter => "Chapter",
            Kind::Section => "Section",
            Kind::Subsection => "Subsection",
            Kind::Division => "Division",
            Kind::Article => "Article",
            Kind::Paragraph => "Paragraph",
            Kind::Item => "Item",
            Kind::Subitem => "Subitem",
            Kind::List => "List",
            Kind::Table => "Table",
            Kind::Row => "Row",
            Kind::Cell => "Cell",
            Kind::Preamble => "Preamble",
            Kind::EnactStatement => "EnactStatement",
            Kind::Toc => "Toc",
            Kind::Amendment => "Amendment",
            Kind::AmendmentContent => "AmendmentContent",
            Kind::Figure => "Figure",
        }
    }

    /// The kind that a reserved marker name opens or closes (DIR-01). `heading`
    /// and `figure`, which have no closing marker, are not among them.
    pub(super) fn from_marker(name: &str) -> Option<Kind> {
        Some(match name {
            "paragraph" => Kind::Paragraph,
            "item" => Kind::Item,
            "subitem" => Kind::Subitem,
            "list" => Kind::List,
            "table" => Kind::Table,
            "row" => Kind::Row,
            "cell" => Kind::Cell,
            "preamble" => Kind::Preamble,
            "enact-statement" => Kind::EnactStatement,
            "toc" => Kind::Toc,
            "amendment" => Kind::Amendment,
            "amendment-content" => Kind::AmendmentContent,
            _ => return None,
        })
    }

    /// The segment that names this kind in a logical ID (ID-01).
    pub(super) fn id_segment(self) -> String {
        // AMEND-01: the content of an amendment is `{amendment}/content`.
        if self == Kind::AmendmentContent {
            return "content".to_owned();
        }
        self.as_str().to_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `kind` list (`enum` or `const`) of the schema.
    fn kind_lists(v: &serde_json::Value, out: &mut Vec<Vec<String>>) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, x) in m {
                    if k == "kind" {
                        let names = x["enum"].as_array().cloned().unwrap_or_default();
                        let names = names.iter().chain(x.get("const"));
                        out.push(
                            names
                                .filter_map(|n| n.as_str().map(str::to_owned))
                                .collect(),
                        );
                    }
                    kind_lists(x, out);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| kind_lists(x, out)),
            _ => {}
        }
    }

    #[test]
    fn names_are_the_kinds_of_the_ast_schema() {
        for (schema, since_v4) in [
            (super::super::AST_SCHEMA, &["Figure"][..]),
            (super::super::AST_SCHEMA_V3, &["Figure"]),
            (
                include_str!("../../../../vendor/loj-spec/schemas/v1alpha4/ast.schema.json"),
                &[],
            ),
        ] {
            let schema: serde_json::Value = serde_json::from_str(schema).unwrap();
            let mut lists = Vec::new();
            kind_lists(&schema, &mut lists);
            // The longest list is the one of every node kind.
            let mut expected = lists.iter().max_by_key(|l| l.len()).unwrap().clone();
            expected.sort();
            let mut actual: Vec<String> = Kind::ALL
                .iter()
                .map(|k| k.as_str().to_owned())
                .filter(|k| !since_v4.contains(&k.as_str()))
                .collect();
            actual.sort();
            assert_eq!(actual, expected);
            // No kind is named anywhere else in the schema that `Kind` lacks.
            for name in lists.iter().flatten() {
                assert!(actual.contains(name), "{name}");
            }
        }
    }

    #[test]
    fn marker_names_and_id_segments() {
        assert_eq!(
            Kind::from_marker("enact-statement"),
            Some(Kind::EnactStatement)
        );
        assert_eq!(Kind::from_marker("Paragraph"), None);
        assert_eq!(Kind::from_marker("article"), None);
        assert_eq!(Kind::from_marker("figure"), None);
        assert_eq!(Kind::Figure.id_segment(), "figure");
        assert_eq!(Kind::Subsection.id_segment(), "subsection");
        assert_eq!(Kind::Paragraph.id_segment(), "paragraph");
        assert_eq!(Kind::Amendment.id_segment(), "amendment");
        assert_eq!(Kind::from_marker("list"), Some(Kind::List));
        assert_eq!(Kind::List.id_segment(), "list");
        assert_eq!(Kind::AmendmentContent.id_segment(), "content");
        assert_eq!(
            Kind::from_marker("amendment-content"),
            Some(Kind::AmendmentContent)
        );
    }
}
