//! CORE-05: the versions that may be read together (spec/README.md,
//! "組み合わせて使える版").
//!
//! A check reads files of several kinds. It is processed only when the
//! versions of those files fit one combination of the table; otherwise the
//! check is unprocessable (VAL-04): incomplete, never failed. Files whose own
//! version is unknown are left out here, since their own check already
//! reports them as unprocessable.
use std::collections::BTreeSet;

/// One row of the table. Rows 8-10 and 12 are retired numbers: the rebuild
/// report is no longer a column, and the Records they matched now match rows
/// 3, 5, 6 and 11 (see [`rebuild_version`]).
struct Combination {
    number: u8,
    loj: &'static str,
    history: &'static str,
    glyphs: &'static str,
    registry: &'static str,
    /// The common version of the row (`common/v1alpha<n>`, as `n`).
    common: u8,
}

const TABLE: [Combination; 9] = [
    row(
        1,
        "loj/v1alpha2",
        "loj-glyphs/v1alpha1",
        "loj-registry/v1alpha1",
    ),
    row(
        2,
        "loj/v1alpha2",
        "loj-glyphs/v1alpha1",
        "loj-registry/v1alpha2",
    ),
    row(
        3,
        "loj/v1alpha3",
        "loj-glyphs/v1alpha1",
        "loj-registry/v1alpha1",
    ),
    row(
        4,
        "loj/v1alpha2",
        "loj-glyphs/v1alpha2",
        "loj-registry/v1alpha1",
    ),
    row(
        5,
        "loj/v1alpha3",
        "loj-glyphs/v1alpha2",
        "loj-registry/v1alpha1",
    ),
    row(
        6,
        "loj/v1alpha3",
        "loj-glyphs/v1alpha2",
        "loj-registry/v1alpha2",
    ),
    row(
        7,
        "loj/v1alpha2",
        "loj-glyphs/v1alpha2",
        "loj-registry/v1alpha2",
    ),
    row(
        11,
        "loj/v1alpha4",
        "loj-glyphs/v1alpha2",
        crate::registry::REGISTRY_V3,
    ),
    Combination {
        number: 13,
        loj: "loj/v1alpha4",
        history: "loj-history/v1alpha2",
        glyphs: "loj-glyphs/v1alpha3",
        registry: crate::registry::REGISTRY_V3,
        common: 3,
    },
];
const HISTORY: &str = "loj-history/v1alpha1";
const REBUILD: &str = crate::rebuild::REBUILD;
const REBUILD_V2: &str = crate::rebuild::REBUILD_V2;

const fn row(
    number: u8,
    loj: &'static str,
    glyphs: &'static str,
    registry: &'static str,
) -> Combination {
    Combination {
        number,
        loj,
        history: HISTORY,
        glyphs,
        registry,
        common: match loj.as_bytes()[loj.len() - 1] {
            b'2' => 1,
            b'3' => 2,
            _ => 3,
        },
    }
}

/// The rebuild report version a combination may carry (spec/README.md,
/// "再構築報告の版"): loj-rebuild/v1alpha1 in rows 1, 2, 4 and 7, which
/// rebuild into loj/v1alpha2 (REB-01), and loj-rebuild/v1alpha2 in every
/// other row. A Record without a report fits a row by its other files alone.
const fn rebuild_version(number: u8) -> &'static str {
    match number {
        1 | 2 | 4 | 7 => REBUILD,
        _ => REBUILD_V2,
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
/// (common/v1alpha3) requires when a conformance case is run: a Record's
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
            _ => "common/v1alpha3",
        })
}

/// The glyph-notes version of the combinations whose history manifest version
/// is `history`, when they all share one (loj-history/v1alpha2 is only in the
/// row with loj-glyphs/v1alpha3). A requirement of the glyph-notes version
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
    /// combination's version; an absent kind fits any).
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
                    && fits(&self.registry, Some(c.registry))
            })
            .map(|c| c.number)
            .collect()
    }

    /// CORE-05 (common/v1alpha3): the combination of one Record, from the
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
    const H2: &str = "loj-history/v1alpha2";
    const R1: &str = "loj-registry/v1alpha1";
    const R2: &str = "loj-registry/v1alpha2";
    const R3: &str = "loj-registry/v1alpha3";

    /// CORE-05: a Record's combination is the fitting one with the newest
    /// common version, then the smallest number.
    #[test]
    fn a_record_takes_the_newest_fitting_combination() {
        // A history-only Record of loj-history/v1alpha1 fits 1-7 and 11.
        let history_only = Versions {
            history: [HISTORY].into(),
            ..Default::default()
        };
        assert_eq!(history_only.fitting(), [1, 2, 3, 4, 5, 6, 7, 11]);
        assert_eq!(history_only.record_combination(), Some(11));
        assert_eq!(history_only.record_common(), Some("common/v1alpha3"));
        // With a registry of v1alpha2, the newest common version is v1alpha2.
        let mut with_registry = history_only.clone();
        with_registry.registry.insert(R2);
        assert_eq!(with_registry.record_combination(), Some(6));
        assert_eq!(with_registry.record_common(), Some("common/v1alpha2"));
        let v2 = Versions {
            history: [H2].into(),
            ..Default::default()
        };
        assert_eq!(v2.record_combination(), Some(13));
        let misfit = Versions {
            loj: [L3].into(),
            history: [H2].into(),
            ..Default::default()
        };
        assert_eq!(misfit.record_combination(), None);
        assert_eq!(misfit.record_common(), None);
        assert_eq!(
            versions(&[L3], &[G2], false, &[R2]).record_combination(),
            Some(6)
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
        with_rows(&[1, 2, 4, 7].into(), || {
            assert_eq!(history_only.fitting(), [1, 2, 4, 7]);
            assert_eq!(history_only.record_common(), Some("common/v1alpha1"));
            assert!(row_13.misfit().is_some());
        });
        with_rows(&[11, 13].into(), || {
            assert_eq!(history_only.fitting(), [11]);
            assert_eq!(history_only.record_common(), Some("common/v1alpha3"));
            assert_eq!(row_13.record_combination(), Some(13));
        });
        // Rows that no common version bounds (loj-rebuild/v1alpha2: 3, 5, 6,
        // 11 and 13): a history-only Record takes row 11, a Record of
        // loj/v1alpha2 fits none.
        with_rows(&[3, 5, 6, 11, 13].into(), || {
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

    #[test]
    fn the_history_version_selects_a_glyph_version_only_when_unique() {
        assert_eq!(glyphs_with_history(H2), Some(G3));
        // loj-history/v1alpha1 rows have loj-glyphs v1alpha1 and v1alpha2.
        assert_eq!(glyphs_with_history(HISTORY), None);
        assert_eq!(glyphs_with_history("loj-history/v9"), None);
    }

    #[test]
    fn each_row_of_the_table_fits_itself() {
        for (expected, v) in [
            (1, versions(&[L2], &[G1], true, &[R1])),
            (2, versions(&[L2], &[G1], true, &[R2])),
            (3, versions(&[L3], &[G1], false, &[R1])),
            (4, versions(&[L2], &[G2], true, &[R1])),
            (5, versions(&[L3], &[G2], false, &[R1])),
            (6, versions(&[L3], &[G2], false, &[R2])),
            (7, versions(&[L2], &[G2], true, &[R2])),
            (11, versions(&[L4], &[G2], false, &[R3])),
            (13, versions(&[L4], &[G3], false, &[R3])),
        ] {
            let mut v = v;
            if expected == 13 {
                v.history = [H2].into();
            }
            assert_eq!(v.fitting(), [expected], "{v:?}");
            assert!(v.misfit().is_none());
        }
    }

    /// The rebuild report is no column (rows 8-10 and 12 are retired): a
    /// report of loj-rebuild/v1alpha2 goes with every row but 1, 2, 4 and 7,
    /// and the Records the retired rows matched match 3, 5, 6 and 11.
    #[test]
    fn rebuild_reports_attach_to_rows_by_their_own_table() {
        for (expected, v) in [
            (3, with_rebuild(&[L3], &[G1], &[REBUILD_V2], &[R1])),
            (5, with_rebuild(&[L3], &[G2], &[REBUILD_V2], &[R1])),
            (6, with_rebuild(&[L3], &[G2], &[REBUILD_V2], &[R2])),
            (11, with_rebuild(&[L4], &[G2], &[REBUILD_V2], &[R3])),
            (13, with_rebuild(&[L4], &[G3], &[REBUILD_V2], &[R3])),
        ] {
            let mut v = v;
            if expected == 13 {
                v.history = [H2].into();
            }
            assert_eq!(v.record_combination(), Some(expected), "{v:?}");
        }
        assert_eq!(
            versions(&[], &[], true, &[]).fitting(),
            [1, 2, 4, 7],
            "loj-rebuild/v1alpha1"
        );
        assert_eq!(
            with_rebuild(&[], &[], &[REBUILD_V2], &[]).fitting(),
            [3, 5, 6, 11]
        );
        for retired in [8, 9, 10, 12] {
            assert_eq!(common_version(retired), None);
        }
    }

    #[test]
    fn absent_kinds_fit_every_row_that_matches_the_others() {
        assert_eq!(
            versions(&[], &[], false, &[]).fitting(),
            [1, 2, 3, 4, 5, 6, 7, 11]
        );
        assert_eq!(versions(&[L3], &[], false, &[]).fitting(), [3, 5, 6]);
        assert_eq!(versions(&[L2], &[], false, &[]).fitting(), [1, 2, 4, 7]);
        assert_eq!(versions(&[], &[G2], false, &[R2]).fitting(), [6, 7]);
        assert_eq!(versions(&[], &[G2], false, &[R3]).fitting(), [11]);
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
            versions(&[L3], &[G1], false, &[R2]),
            versions(&[L4], &[G1], false, &[]),
            versions(&[L4], &[], false, &[R2]),
            versions(&[L3], &[], false, &[R3]),
        ] {
            let why = v.misfit().unwrap_or_else(|| panic!("{v:?} fits"));
            assert!(why.contains("CORE-05"), "{why}");
        }
    }
}
