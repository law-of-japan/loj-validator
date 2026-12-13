//! CORE-05: the versions that may be read together (spec/README.md,
//! "組み合わせて使える版").
//!
//! A check reads files of several kinds. It is processed only when the
//! versions of those files fit one combination of the table; otherwise the
//! check is unprocessable (VAL-04): incomplete, never failed. Files whose own
//! version is unknown are left out here, since their own check already
//! reports them as unprocessable.
use std::collections::BTreeSet;

/// One row of the table. `rebuild: None` is "なし": the combination has no
/// rebuild report version, so a repository holding `rebuild.yaml` never fits it.
struct Combination {
    number: u8,
    loj: &'static str,
    history: &'static str,
    glyphs: &'static str,
    rebuild: Option<&'static str>,
    registry: &'static str,
}

const TABLE: [Combination; 13] = [
    row(
        1,
        "loj/v1alpha2",
        "loj-glyphs/v1alpha1",
        Some(REBUILD),
        "loj-registry/v1alpha1",
    ),
    row(
        2,
        "loj/v1alpha2",
        "loj-glyphs/v1alpha1",
        Some(REBUILD),
        "loj-registry/v1alpha2",
    ),
    row(
        3,
        "loj/v1alpha3",
        "loj-glyphs/v1alpha1",
        None,
        "loj-registry/v1alpha1",
    ),
    row(
        4,
        "loj/v1alpha2",
        "loj-glyphs/v1alpha2",
        Some(REBUILD),
        "loj-registry/v1alpha1",
    ),
    row(
        5,
        "loj/v1alpha3",
        "loj-glyphs/v1alpha2",
        None,
        "loj-registry/v1alpha1",
    ),
    row(
        6,
        "loj/v1alpha3",
        "loj-glyphs/v1alpha2",
        None,
        "loj-registry/v1alpha2",
    ),
    row(
        7,
        "loj/v1alpha2",
        "loj-glyphs/v1alpha2",
        Some(REBUILD),
        "loj-registry/v1alpha2",
    ),
    row(
        8,
        "loj/v1alpha3",
        "loj-glyphs/v1alpha1",
        Some(REBUILD_V2),
        "loj-registry/v1alpha1",
    ),
    row(
        9,
        "loj/v1alpha3",
        "loj-glyphs/v1alpha2",
        Some(REBUILD_V2),
        "loj-registry/v1alpha1",
    ),
    row(
        10,
        "loj/v1alpha3",
        "loj-glyphs/v1alpha2",
        Some(REBUILD_V2),
        "loj-registry/v1alpha2",
    ),
    row(
        11,
        "loj/v1alpha4",
        "loj-glyphs/v1alpha2",
        None,
        "loj-registry/v1alpha2",
    ),
    row(
        12,
        "loj/v1alpha4",
        "loj-glyphs/v1alpha2",
        Some(REBUILD_V2),
        "loj-registry/v1alpha2",
    ),
    Combination {
        number: 13,
        loj: "loj/v1alpha4",
        history: "loj-history/v1alpha2",
        glyphs: "loj-glyphs/v1alpha3",
        rebuild: None,
        registry: "loj-registry/v1alpha2",
    },
];
const HISTORY: &str = "loj-history/v1alpha1";
const REBUILD: &str = crate::rebuild::REBUILD;
const REBUILD_V2: &str = crate::rebuild::REBUILD_V2;

const fn row(
    number: u8,
    loj: &'static str,
    glyphs: &'static str,
    rebuild: Option<&'static str>,
    registry: &'static str,
) -> Combination {
    Combination {
        number,
        loj,
        history: HISTORY,
        glyphs,
        rebuild,
        registry,
    }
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
                fits(&self.loj, Some(c.loj))
                    && fits(&self.history, Some(c.history))
                    && fits(&self.glyphs, Some(c.glyphs))
                    && fits(&self.rebuild, c.rebuild)
                    && fits(&self.registry, Some(c.registry))
            })
            .map(|c| c.number)
            .collect()
    }

    /// CORE-05 (common/v1alpha3): the combination of one Record, from the
    /// versions of its files and of the registry. Of the combinations it
    /// fits, the one with the newest common version (that of its `loj`
    /// version), then the one with the smallest number.
    pub(crate) fn record_combination(&self) -> Option<u8> {
        let common = |n: u8| match TABLE[usize::from(n) - 1].loj {
            "loj/v1alpha2" => 1,
            "loj/v1alpha3" => 2,
            _ => 3,
        };
        self.fitting()
            .into_iter()
            .max_by_key(|n| (common(*n), std::cmp::Reverse(*n)))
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
    const R1: &str = "loj-registry/v1alpha1";
    const R2: &str = "loj-registry/v1alpha2";

    /// CORE-05: a Record's combination is the fitting one with the newest
    /// common version, then the smallest number.
    #[test]
    fn a_record_takes_the_newest_fitting_combination() {
        // A history-only Record of loj-history/v1alpha1 fits 1-12.
        let history_only = Versions {
            history: [HISTORY].into(),
            registry: [R2].into(),
            ..Default::default()
        };
        assert_eq!(history_only.record_combination(), Some(11));
        let v2 = Versions {
            history: ["loj-history/v1alpha2"].into(),
            ..Default::default()
        };
        assert_eq!(v2.record_combination(), Some(13));
        let misfit = Versions {
            loj: [L3].into(),
            history: ["loj-history/v1alpha2"].into(),
            ..Default::default()
        };
        assert_eq!(misfit.record_combination(), None);
        assert_eq!(
            versions(&[L3], &[G2], false, &[R2]).record_combination(),
            Some(6)
        );
    }

    #[test]
    fn the_history_version_selects_a_glyph_version_only_when_unique() {
        assert_eq!(
            glyphs_with_history("loj-history/v1alpha2"),
            Some("loj-glyphs/v1alpha3")
        );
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
            (8, with_rebuild(&[L3], &[G1], &[REBUILD_V2], &[R1])),
            (9, with_rebuild(&[L3], &[G2], &[REBUILD_V2], &[R1])),
            (10, with_rebuild(&[L3], &[G2], &[REBUILD_V2], &[R2])),
            (11, versions(&[L4], &[G2], false, &[R2])),
            (12, with_rebuild(&[L4], &[G2], &[REBUILD_V2], &[R2])),
        ] {
            // Without a rebuild report, a row also fits the row that differs
            // from it only by the report (3 and 8, 5 and 9, 6 and 10, 11 and 12).
            assert!(v.fitting().contains(&expected), "{v:?}");
            assert!(v.misfit().is_none());
        }
    }

    #[test]
    fn absent_kinds_fit_every_row_that_matches_the_others() {
        assert_eq!(
            versions(&[], &[], false, &[]).fitting(),
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]
        );
        assert_eq!(
            versions(&[L3], &[], false, &[]).fitting(),
            [3, 5, 6, 8, 9, 10]
        );
        // Without rebuild.yaml, a v1alpha2 repository fits 1, 2, 4 and 7 as well.
        assert_eq!(versions(&[L2], &[], false, &[]).fitting(), [1, 2, 4, 7]);
        assert_eq!(
            versions(&[], &[G2], false, &[R2]).fitting(),
            [6, 7, 10, 11, 12]
        );
        assert_eq!(with_rebuild(&[L4], &[], &[REBUILD_V2], &[]).fitting(), [12]);
    }

    #[test]
    fn rebuild_reports_mixtures_and_unlisted_pairs_do_not_fit() {
        for v in [
            // A rebuild report with loj/v1alpha3 (rows 3, 5, 6 have none).
            versions(&[L3], &[], true, &[]),
            versions(&[L3], &[G2], true, &[R2]),
            // Two versions of one kind.
            versions(&[L2, L3], &[], false, &[]),
            versions(&[L2], &[G1, G2], false, &[]),
            versions(&[L2], &[], false, &[R1, R2]),
            // Pairs no row holds.
            versions(&[L3], &[G1], false, &[R2]),
            versions(&[L4], &[G1], false, &[]),
            with_rebuild(&[L3], &[G1], &[REBUILD_V2], &[R2]),
            // A rebuild report v1alpha2 goes with loj/v1alpha3 or v1alpha4
            // only, and v1alpha1 with loj/v1alpha2 only (REB-01).
            with_rebuild(&[L2], &[], &[REBUILD_V2], &[]),
            versions(&[L4], &[], true, &[]),
            with_rebuild(&[L3], &[], &[REBUILD, REBUILD_V2], &[]),
        ] {
            let why = v.misfit().unwrap_or_else(|| panic!("{v:?} fits"));
            assert!(why.contains("CORE-05"), "{why}");
        }
    }
}
