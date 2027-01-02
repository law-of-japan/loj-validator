//! CORE-05: the versions that may be read together (spec/README.md,
//! "組み合わせて使える版").
//!
//! A check reads files of several kinds. It is processed only when the
//! versions of those files fit one combination of the table; otherwise the
//! check is unprocessable (VAL-04): incomplete, never failed. Files whose own
//! version is unknown are left out here, since their own check already
//! reports them as unprocessable.
use std::collections::BTreeSet;

/// One row of the table. Neither the rebuild report nor the registry is a
/// column: which of their versions go with a row is given by
/// [`rebuild_version`] and [`registry_versions`]. The numbers of the rows that
/// differed only in them are retired: inputs of rows 2, 6 and 7 now match rows
/// 1, 5 and 4, and those of rows 8, 9, 10 and 12 match rows 3, 5, 5 and 11.
struct Combination {
    number: u8,
    loj: &'static str,
    history: &'static str,
    glyphs: &'static str,
    /// The common version of the row (`common/v1alpha<n>`, as `n`).
    common: u8,
}

const TABLE: [Combination; 8] = [
    row(1, "loj/v1alpha2", "loj-glyphs/v1alpha1"),
    row(3, "loj/v1alpha3", "loj-glyphs/v1alpha1"),
    row(4, "loj/v1alpha2", "loj-glyphs/v1alpha2"),
    row(5, "loj/v1alpha3", "loj-glyphs/v1alpha2"),
    row(11, "loj/v1alpha4", "loj-glyphs/v1alpha2"),
    Combination {
        number: 13,
        loj: "loj/v1alpha4",
        history: "loj-history/v1alpha2",
        glyphs: "loj-glyphs/v1alpha3",
        common: 3,
    },
    Combination {
        number: 14,
        loj: "loj/v1alpha4",
        history: "loj-history/v1alpha3",
        glyphs: "loj-glyphs/v1alpha3",
        common: 4,
    },
    Combination {
        number: 15,
        loj: "loj/v1alpha5",
        history: "loj-history/v1alpha3",
        glyphs: "loj-glyphs/v1alpha3",
        common: 4,
    },
];
const HISTORY: &str = "loj-history/v1alpha1";
pub(crate) const COMMON_V3: &str = "common/v1alpha3";
pub(crate) const COMMON_V4: &str = "common/v1alpha4";
const REBUILD: &str = crate::rebuild::REBUILD;
const REBUILD_V2: &str = crate::rebuild::REBUILD_V2;

const fn row(number: u8, loj: &'static str, glyphs: &'static str) -> Combination {
    Combination {
        number,
        loj,
        history: HISTORY,
        glyphs,
        common: match loj.as_bytes()[loj.len() - 1] {
            b'2' => 1,
            b'3' => 2,
            _ => 3,
        },
    }
}

/// The rebuild report version a combination may carry (spec/README.md,
/// "再構築報告の版"): loj-rebuild/v1alpha1 in rows 1 and 4, which
/// rebuild into loj/v1alpha2 (REB-01), and loj-rebuild/v1alpha2 in every
/// other row. A Record without a report fits a row by its other files alone.
const fn rebuild_version(number: u8) -> &'static str {
    match number {
        1 | 4 => REBUILD,
        _ => REBUILD_V2,
    }
}

/// The registry versions read together with the rows of a common version
/// (spec/README.md, "登録台帳の版"). The registry is a repository of its own
/// and moves to a new version apart from the law repositories. A version whose
/// `id`, `status`, `replacedBy` or `numbers` L4 cannot read under a common
/// version is not added to it; a published pair is never removed.
const fn registry_versions(common: u8) -> &'static [&'static str] {
    use crate::registry::{REGISTRY, REGISTRY_V2, REGISTRY_V3};
    match common {
        1..=4 => &[REGISTRY, REGISTRY_V2, REGISTRY_V3],
        _ => &[],
    }
}

std::thread_local! {
    /// The rows this thread processes, or `None` for the whole table; see
    /// [`with_rows`].
    static PROCESSED: std::cell::RefCell<Option<BTreeSet<u8>>> = const { std::cell::RefCell::new(None) };
}

/// The numbers of the rows of the table, in order.
pub(crate) fn row_numbers() -> impl Iterator<Item = u8> {
    TABLE.iter().map(|c| c.number)
}

/// Run `f` processing only the rows numbered in `rows`, as CONF-05
/// (from common/v1alpha3 on) requires when a conformance case is run: a Record's
/// combination (CORE-05) is chosen among those rows only, and a Record that
/// fits only rows left out is unprocessable (VAL-04). Numbers that are no row
/// of the table are ignored. Every other caller processes the whole table.
pub(crate) fn with_rows<T>(rows: &BTreeSet<u8>, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<BTreeSet<u8>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            PROCESSED.with(|p| *p.borrow_mut() = previous);
        }
    }
    let _restore = Restore(PROCESSED.with(|p| p.replace(Some(rows.clone()))));
    f()
}

fn processed(number: u8) -> bool {
    PROCESSED.with(|p| {
        p.borrow()
            .as_ref()
            .is_none_or(|rows| rows.contains(&number))
    })
}

/// The common version (`common/v1alpha<n>`) of a combination number.
pub(crate) fn common_version(number: u8) -> Option<&'static str> {
    TABLE
        .iter()
        .find(|c| c.number == number)
        .map(|c| match c.common {
            1 => "common/v1alpha1",
            2 => "common/v1alpha2",
            3 => COMMON_V3,
            _ => COMMON_V4,
        })
}

/// Whether the rules that common/v1alpha3 introduced apply to a Record of
/// this common version: a combination per Record, Record IDs resolved by
/// `id` only, clause references, source match (CORE-05, VAL-03).
pub(crate) fn since_v3(common: &str) -> bool {
    matches!(common, COMMON_V3 | COMMON_V4)
}

/// The versions that the reason for a file whose version cannot be read is
/// reported under (VAL-04).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Newest {
    pub loj: &'static str,
    pub history: &'static str,
    pub glyphs: &'static str,
    pub common: &'static str,
}

const NEWEST_V3: Newest = Newest {
    loj: "loj/v1alpha4",
    history: "loj-history/v1alpha2",
    glyphs: "loj-glyphs/v1alpha3",
    common: COMMON_V3,
};
const NEWEST_V4: Newest = Newest {
    loj: "loj/v1alpha5",
    history: "loj-history/v1alpha3",
    glyphs: "loj-glyphs/v1alpha3",
    common: COMMON_V4,
};

/// VAL-04: the newest version of each kind among the rows of the newest
/// common version this thread processes. The common versions before
/// common/v1alpha3 do not state the version, so its rows are the floor.
pub(crate) fn newest() -> Newest {
    if TABLE.iter().any(|c| c.common == 4 && processed(c.number)) {
        NEWEST_V4
    } else {
        NEWEST_V3
    }
}

/// VAL-04: as [`newest`], for a file of a Record whose combination has the
/// common version `common`, if the other files of the Record give one.
pub(crate) fn newest_with(common: Option<&str>) -> Newest {
    match common {
        Some(COMMON_V4) => NEWEST_V4,
        Some(_) => NEWEST_V3,
        None => newest(),
    }
}

/// The glyph-notes version of the combinations whose history manifest version
/// is `history`, when they all share one (the rows of loj-history/v1alpha2
/// and v1alpha3 have loj-glyphs/v1alpha3). A requirement of the glyph-notes version
/// that reads the history manifest applies even without a glyph-notes file
/// (GLYPH-10 of v1alpha3), so the version comes from the table.
pub(crate) fn glyphs_with_history(history: &str) -> Option<&'static str> {
    let mut rows = TABLE.iter().filter(|c| c.history == history);
    let first = rows.next()?.glyphs;
    rows.all(|c| c.glyphs == first).then_some(first)
}

/// The versions of the files one check reads, per kind.
#[derive(Default, Debug, Clone)]
pub(crate) struct Versions {
    pub loj: BTreeSet<&'static str>,
    pub history: BTreeSet<&'static str>,
    pub glyphs: BTreeSet<&'static str>,
    pub rebuild: BTreeSet<&'static str>,
    /// The versions of the registry's Records. More than one is a registry of
    /// mixed versions, which is read together with no row.
    pub registry: BTreeSet<&'static str>,
}

impl Versions {
    pub(crate) fn extend(&mut self, other: &Versions) {
        self.loj.extend(&other.loj);
        self.history.extend(&other.history);
        self.glyphs.extend(&other.glyphs);
        self.rebuild.extend(&other.rebuild);
        self.registry.extend(&other.registry);
    }

    /// The combinations the versions fit (each kind holds at most the
    /// combination's version; an absent kind fits any), with the registry, if
    /// given, of one version its common version is read with.
    fn fitting(&self) -> Vec<u8> {
        let fits =
            |set: &BTreeSet<&str>, version: Option<&str>| set.iter().all(|v| Some(*v) == version);
        TABLE
            .iter()
            .filter(|c| {
                processed(c.number)
                    && fits(&self.loj, Some(c.loj))
                    && fits(&self.history, Some(c.history))
                    && fits(&self.glyphs, Some(c.glyphs))
                    && fits(&self.rebuild, Some(rebuild_version(c.number)))
                    && self.registry.len() <= 1
                    && self
                        .registry
                        .iter()
                        .all(|v| registry_versions(c.common).contains(v))
            })
            .map(|c| c.number)
            .collect()
    }

    /// CORE-05 (from common/v1alpha3 on): the combination of one Record, from the
    /// versions of its files and of the registry. Of the combinations it
    /// fits, the one with the newest common version, then the one with the
    /// smallest number.
    pub(crate) fn record_combination(&self) -> Option<u8> {
        TABLE
            .iter()
            .filter(|c| self.fitting().contains(&c.number))
            .max_by_key(|c| (c.common, std::cmp::Reverse(c.number)))
            .map(|c| c.number)
    }

    /// The common version of the Record's combination ([`Self::record_combination`]).
    pub(crate) fn record_common(&self) -> Option<&'static str> {
        self.record_combination().and_then(common_version)
    }

    /// `None` when the versions fit a combination, otherwise why they do not.
    pub(crate) fn misfit(&self) -> Option<String> {
        if !self.fitting().is_empty() {
            return None;
        }
        let kinds = [
            &self.loj,
            &self.history,
            &self.glyphs,
            &self.rebuild,
            &self.registry,
        ];
        let read: Vec<String> = kinds
            .iter()
            .flat_map(|set| set.iter().map(|v| (*v).to_owned()))
            .collect();
        Some(format!(
            "versions read together ({}) are not a combination of the CORE-05 table",
            read.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn versions(
        loj: &[&'static str],
        glyphs: &[&'static str],
        rebuild: bool,
        registry: &[&'static str],
    ) -> Versions {
        with_rebuild(
            loj,
            glyphs,
            if rebuild { &[REBUILD] } else { &[] },
            registry,
        )
    }
    fn with_rebuild(
        loj: &[&'static str],
        glyphs: &[&'static str],
        rebuild: &[&'static str],
        registry: &[&'static str],
    ) -> Versions {
        Versions {
            loj: loj.iter().copied().collect(),
            history: [HISTORY].into(),
            glyphs: glyphs.iter().copied().collect(),
            rebuild: rebuild.iter().copied().collect(),
            registry: registry.iter().copied().collect(),
        }
    }
    const L2: &str = "loj/v1alpha2";
    const L3: &str = "loj/v1alpha3";
    const L4: &str = "loj/v1alpha4";
    const G1: &str = "loj-glyphs/v1alpha1";
    const G2: &str = "loj-glyphs/v1alpha2";
    const G3: &str = "loj-glyphs/v1alpha3";
    const L5: &str = "loj/v1alpha5";
    const H2: &str = "loj-history/v1alpha2";
    const H3: &str = "loj-history/v1alpha3";
    const R1: &str = "loj-registry/v1alpha1";
    const R2: &str = "loj-registry/v1alpha2";
    const R3: &str = "loj-registry/v1alpha3";

    /// CORE-05: a Record's combination is the fitting one with the newest
    /// common version, then the smallest number.
    #[test]
    fn a_record_takes_the_newest_fitting_combination() {
        // A history-only Record of loj-history/v1alpha1 fits all but 13.
        let history_only = Versions {
            history: [HISTORY].into(),
            ..Default::default()
        };
        assert_eq!(history_only.fitting(), [1, 3, 4, 5, 11]);
        assert_eq!(history_only.record_combination(), Some(11));
        assert_eq!(history_only.record_common(), Some("common/v1alpha3"));
        // The registry version does not change it.
        for registry in [R1, R2, R3] {
            let mut with_registry = history_only.clone();
            with_registry.registry.insert(registry);
            assert_eq!(with_registry.record_combination(), Some(11), "{registry}");
        }
        let v2 = Versions {
            history: [H2].into(),
            ..Default::default()
        };
        assert_eq!(v2.record_combination(), Some(13));
        // Rows 14 and 15 share their history and common versions: the
        // smallest number, unless the packages give the row.
        let mut v3 = Versions {
            history: [H3].into(),
            ..Default::default()
        };
        assert_eq!(v3.fitting(), [14, 15]);
        assert_eq!(v3.record_combination(), Some(14));
        assert_eq!(v3.record_common(), Some(COMMON_V4));
        v3.loj.insert(L5);
        assert_eq!(v3.record_combination(), Some(15));
        v3.loj.insert(L4);
        assert_eq!(v3.record_combination(), None);
        let misfit = Versions {
            loj: [L3].into(),
            history: [H2].into(),
            ..Default::default()
        };
        assert_eq!(misfit.record_combination(), None);
        assert_eq!(misfit.record_common(), None);
        assert_eq!(
            versions(&[L3], &[G2], false, &[R2]).record_combination(),
            Some(5)
        );
        // Among rows of one common version, the smallest number.
        assert_eq!(
            versions(&[L2], &[], false, &[]).record_combination(),
            Some(1)
        );
    }

    /// CONF-05 (common/v1alpha3): restricted to the rows of a suite, a
    /// Record takes its combination among them, and a Record that fits only
    /// rows left out fits none.
    #[test]
    fn rows_left_out_are_not_processed() {
        let history_only = Versions {
            history: [HISTORY].into(),
            ..Default::default()
        };
        let row_13 = Versions {
            history: [H2].into(),
            ..Default::default()
        };
        with_rows(&[1, 4].into(), || {
            assert_eq!(history_only.fitting(), [1, 4]);
            assert_eq!(history_only.record_common(), Some("common/v1alpha1"));
            assert!(row_13.misfit().is_some());
        });
        with_rows(&[11, 13].into(), || {
            assert_eq!(history_only.fitting(), [11]);
            assert_eq!(history_only.record_common(), Some("common/v1alpha3"));
            assert_eq!(row_13.record_combination(), Some(13));
        });
        // Rows that no common version bounds (loj-rebuild/v1alpha2: 3, 5,
        // 11 and 13): a history-only Record takes row 11, a Record of
        // loj/v1alpha2 fits none.
        with_rows(&[3, 5, 11, 13].into(), || {
            assert_eq!(history_only.record_combination(), Some(11));
            assert!(versions(&[L2], &[], false, &[]).misfit().is_some());
            assert_eq!(
                versions(&[L3], &[], false, &[]).record_combination(),
                Some(3)
            );
        });
        // Nested restrictions restore the outer one.
        with_rows(&[13].into(), || {
            with_rows(&[1].into(), || {
                assert_eq!(history_only.fitting(), [1]);
            });
            assert!(history_only.misfit().is_some());
        });
        // The whole table again once the restriction ends.
        assert_eq!(history_only.record_combination(), Some(11));
        assert_eq!(row_13.record_combination(), Some(13));
    }

    /// VAL-04: the version a reason is reported under follows the Record's
    /// combination, else the newest row processed.
    #[test]
    fn the_newest_versions_follow_the_rows_and_the_record() {
        assert_eq!(newest(), NEWEST_V4);
        with_rows(&[11, 13].into(), || assert_eq!(newest(), NEWEST_V3));
        with_rows(&[1, 4].into(), || assert_eq!(newest(), NEWEST_V3));
        with_rows(&[14].into(), || assert_eq!(newest(), NEWEST_V4));
        assert_eq!(newest_with(Some("common/v1alpha1")), NEWEST_V3);
        assert_eq!(newest_with(Some(COMMON_V3)), NEWEST_V3);
        assert_eq!(newest_with(Some(COMMON_V4)), NEWEST_V4);
        assert_eq!(newest_with(None), NEWEST_V4);
        // They are rows of the table.
        for n in [NEWEST_V3, NEWEST_V4] {
            assert!(TABLE.iter().any(|c| {
                (c.loj, c.history, c.glyphs) == (n.loj, n.history, n.glyphs)
                    && common_version(c.number) == Some(n.common)
            }));
        }
    }

    #[test]
    fn the_history_version_selects_a_glyph_version_only_when_unique() {
        assert_eq!(glyphs_with_history(H2), Some(G3));
        assert_eq!(glyphs_with_history(H3), Some(G3));
        // loj-history/v1alpha1 rows have loj-glyphs v1alpha1 and v1alpha2.
        assert_eq!(glyphs_with_history(HISTORY), None);
        assert_eq!(glyphs_with_history("loj-history/v9"), None);
    }

    /// spec/README.md, "登録台帳の版": the registry is no column, so each row
    /// is read with every registry version its common version reads.
    #[test]
    fn each_row_fits_itself_with_every_registry_version() {
        for registry in [&[][..], &[R1], &[R2], &[R3]] {
            for (expected, v) in [
                (1, versions(&[L2], &[G1], true, registry)),
                (3, versions(&[L3], &[G1], false, registry)),
                (4, versions(&[L2], &[G2], true, registry)),
                (5, versions(&[L3], &[G2], false, registry)),
                (11, versions(&[L4], &[G2], false, registry)),
                (13, versions(&[L4], &[G3], false, registry)),
                (14, versions(&[L4], &[G3], false, registry)),
                (15, versions(&[L5], &[G3], false, registry)),
            ] {
                let mut v = v;
                match expected {
                    13 => v.history = [H2].into(),
                    14 | 15 => v.history = [H3].into(),
                    _ => {}
                }
                assert_eq!(v.fitting(), [expected], "{v:?}");
                assert!(v.misfit().is_none());
            }
        }
    }

    /// A registry whose Records are of several versions is read with no row,
    /// whatever the other files, and neither is a version no row lists.
    #[test]
    fn a_registry_of_mixed_versions_fits_no_row() {
        for mixed in [&[R1, R2][..], &[R1, R3], &[R2, R3], &[R1, R2, R3]] {
            for v in [
                versions(&[], &[], false, mixed),
                versions(&[L2], &[G1], true, mixed),
                versions(&[L3], &[G2], false, mixed),
                versions(&[L4], &[G2], false, mixed),
                Versions {
                    registry: mixed.iter().copied().collect(),
                    ..Default::default()
                },
            ] {
                assert_eq!(v.record_combination(), None, "{v:?}");
                assert!(v.misfit().is_some_and(|why| why.contains(mixed[0])));
            }
        }
        assert!(versions(&[L4], &[], false, &["loj-registry/v9"])
            .misfit()
            .is_some());
    }

    /// The registry versions read with each common version are those of the
    /// table of the vendored spec/README.md, as are the rows.
    #[test]
    fn the_tables_follow_the_specification() {
        let readme = include_str!("../../../../vendor/loj-spec/spec/README.md");
        let section = |title: &str| {
            let (_, rest) = readme.split_once(&format!("# {title}\n")).unwrap();
            let rest = rest.split("\n#").next().unwrap();
            rest.lines()
                .filter(|l| l.starts_with('|') && !l.starts_with("|---"))
                .skip(1)
                .map(|l| {
                    l.trim_matches('|')
                        .split('|')
                        .map(|c| c.replace("（草案）", "").replace('`', "").trim().to_owned())
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
        let rows: Vec<Vec<String>> = TABLE
            .iter()
            .map(|c| {
                let short = |v: &str| v.rsplit('/').next().unwrap().to_owned();
                vec![
                    c.number.to_string(),
                    short(c.loj),
                    short(c.history),
                    short(c.glyphs),
                    format!("v1alpha{}", c.common),
                ]
            })
            .collect();
        let listed: Vec<Vec<String>> = section("組み合わせて使える版")
            .into_iter()
            .map(|r| r[..5].to_vec())
            .collect();
        assert_eq!(rows, listed);
        let registries: Vec<Vec<String>> = (1..=4)
            .map(|c| vec![format!("v1alpha{c}"), registry_versions(c).join("、")])
            .collect();
        assert_eq!(registries, section("登録台帳の版"));
        assert!(registry_versions(5).is_empty());
        let rebuilds: Vec<(String, String)> = section("再構築報告の版")
            .into_iter()
            .map(|r| (r[0].clone(), r[1].clone()))
            .collect();
        assert_eq!(rebuilds[0], ("1・4".to_owned(), REBUILD.to_owned()));
        for c in TABLE {
            let v1 = matches!(c.number, 1 | 4);
            assert_eq!(rebuild_version(c.number) == REBUILD, v1, "{}", c.number);
        }
    }

    /// The rebuild report is no column (rows 8-10 and 12 are retired): a
    /// report of loj-rebuild/v1alpha2 goes with every row but 1 and 4, and
    /// the Records the retired rows matched match 3, 5 and 11.
    #[test]
    fn rebuild_reports_attach_to_rows_by_their_own_table() {
        for (expected, v) in [
            (3, with_rebuild(&[L3], &[G1], &[REBUILD_V2], &[R1])),
            (5, with_rebuild(&[L3], &[G2], &[REBUILD_V2], &[R1])),
            (5, with_rebuild(&[L3], &[G2], &[REBUILD_V2], &[R2])),
            (11, with_rebuild(&[L4], &[G2], &[REBUILD_V2], &[R3])),
            (13, with_rebuild(&[L4], &[G3], &[REBUILD_V2], &[R3])),
            (14, with_rebuild(&[L4], &[G3], &[REBUILD_V2], &[R3])),
            (15, with_rebuild(&[L5], &[G3], &[REBUILD_V2], &[R3])),
        ] {
            let mut v = v;
            match expected {
                13 => v.history = [H2].into(),
                14 | 15 => v.history = [H3].into(),
                _ => {}
            }
            assert_eq!(v.record_combination(), Some(expected), "{v:?}");
        }
        assert_eq!(
            versions(&[], &[], true, &[]).fitting(),
            [1, 4],
            "loj-rebuild/v1alpha1"
        );
        assert_eq!(
            with_rebuild(&[], &[], &[REBUILD_V2], &[]).fitting(),
            [3, 5, 11]
        );
        for retired in [2, 6, 7, 8, 9, 10, 12] {
            assert_eq!(common_version(retired), None);
            assert!(!row_numbers().any(|n| n == retired));
        }
    }

    #[test]
    fn absent_kinds_fit_every_row_that_matches_the_others() {
        assert_eq!(versions(&[], &[], false, &[]).fitting(), [1, 3, 4, 5, 11]);
        assert_eq!(versions(&[L3], &[], false, &[]).fitting(), [3, 5]);
        assert_eq!(versions(&[L2], &[], false, &[]).fitting(), [1, 4]);
        for registry in [R1, R2, R3] {
            assert_eq!(
                versions(&[], &[G2], false, &[registry]).fitting(),
                [4, 5, 11]
            );
        }
    }

    #[test]
    fn rebuild_reports_mixtures_and_unlisted_pairs_do_not_fit() {
        for v in [
            // A rebuild report v1alpha1 with loj/v1alpha3 or v1alpha4.
            versions(&[L3], &[], true, &[]),
            versions(&[L3], &[G2], true, &[R2]),
            versions(&[L4], &[], true, &[]),
            // A rebuild report v1alpha2 with loj/v1alpha2 (REB-01).
            with_rebuild(&[L2], &[], &[REBUILD_V2], &[]),
            with_rebuild(&[L3], &[], &[REBUILD, REBUILD_V2], &[]),
            // Two versions of one kind.
            versions(&[L2, L3], &[], false, &[]),
            versions(&[L2], &[G1, G2], false, &[]),
            versions(&[L2], &[], false, &[R1, R2]),
            versions(&[L4], &[], false, &[R2, R3]),
            // Pairs no row holds.
            versions(&[L4], &[G1], false, &[]),
            versions(&[L4], &[G1], false, &[R1]),
            versions(&[L3], &[G3], false, &[R3]),
            // loj/v1alpha5 with the earlier history manifests.
            versions(&[L5], &[], false, &[]),
            versions(&[L5], &[G3], false, &[R3]),
        ] {
            let why = v.misfit().unwrap_or_else(|| panic!("{v:?} fits"));
            assert!(why.contains("CORE-05"), "{why}");
        }
    }
}
