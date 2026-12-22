//! TimePoint arithmetic (TIME-02, TIME-03). Proleptic Gregorian calendar.
use serde_json::Value;

/// A civil date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub y: i64,
    pub m: u32,
    pub d: u32,
}

fn leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn month_len(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if leap(y) => 29,
        _ => 28,
    }
}

/// A day of the month or a month number, which the arithmetic keeps in 0..=31.
fn small(n: i128) -> u32 {
    u32::try_from(n).expect("a day or month computed from a day count")
}

impl Date {
    /// Parse an existing `YYYY-MM-DD` date (year 0 is not a civil year).
    #[must_use]
    pub fn parse(s: &str) -> Option<Date> {
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        let num = |r: std::ops::Range<usize>| -> Option<u32> {
            let t = &s[r];
            t.bytes()
                .all(|c| c.is_ascii_digit())
                .then(|| t.parse().ok())?
        };
        let (y, m, d) = (i64::from(num(0..4)?), num(5..7)?, num(8..10)?);
        (y >= 1 && (1..=12).contains(&m) && d >= 1 && d <= month_len(y, m)).then_some(Date {
            y,
            m,
            d,
        })
    }
    fn days(self) -> i128 {
        // Days from civil (H. Hinnant).
        let y = i128::from(self.y) - i128::from(self.m <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = i128::from(self.m);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i128::from(self.d) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe
    }
    fn from_days(z: i128) -> Option<Date> {
        let era = z.div_euclid(146097);
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        // `doy` is in 0..=365 and `mp` in 0..=11, so the day is in 1..=31 and
        // the month in 1..=12.
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
        Some(Date {
            y: i64::try_from(y).ok()?,
            m: small(m),
            d: small(d),
        })
    }
    fn valid(self) -> bool {
        (1..=12).contains(&self.m) && self.d >= 1 && self.d <= month_len(self.y, self.m)
    }
    /// Add days, returning None for invalid dates or an unrepresentable year.
    #[must_use]
    pub fn add_days(self, n: i64) -> Option<Date> {
        if !self.valid() {
            return None;
        }
        Date::from_days(self.days() + i128::from(n))
    }
    /// Civil Code art. 143 counting from `self` as the first day: the day after
    /// the period of `n` months ends is the corresponding day `n` months later,
    /// or the first day of the following month when that day does not exist.
    #[must_use]
    pub fn after_months(self, n: i64) -> Option<Date> {
        if !self.valid() {
            return None;
        }
        let total = i128::from(self.y) * 12 + (i128::from(self.m) - 1) + i128::from(n);
        let (y, m) = (
            i64::try_from(total.div_euclid(12)).ok()?,
            small(total.rem_euclid(12)) + 1,
        );
        if self.d <= month_len(y, m) {
            Some(Date { y, m, d: self.d })
        } else {
            Date { y, m, d: 1 }.add_days(i64::from(month_len(y, m)))
        }
    }
    #[must_use]
    pub fn to_iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }
}

/// The days a TimePoint spans when it is ordered by intervals (HIST-06 of
/// loj-history/v1alpha2, CLREF-02): a fixed day is the interval of that day, a
/// `date` of month precision runs from the first to the last day of the month,
/// and one of year precision from 1 January to 31 December. Other TimePoints
/// (`pending`, `unknown`, `notApplicable`, a `derived` whose base is not
/// fixed) have no interval.
#[must_use]
pub fn day_interval(tp: &Value) -> Option<(Date, Date)> {
    if let Some(day) = fixed_day(tp) {
        return Some((day, day));
    }
    if tp["state"] != "date" {
        return None;
    }
    let value = tp["value"].as_str()?;
    match tp["precision"].as_str()? {
        "month" => {
            let first = Date::parse(&format!("{value}-01")).filter(|_| value.len() == 7)?;
            Some((
                first,
                Date {
                    d: month_len(first.y, first.m),
                    ..first
                },
            ))
        }
        "year" => {
            let first = Date::parse(&format!("{value}-01-01")).filter(|_| value.len() == 4)?;
            Some((
                first,
                Date {
                    m: 12,
                    d: 31,
                    ..first
                },
            ))
        }
        _ => None,
    }
}

/// The order of two TimePoints by their intervals ([`day_interval`]): `Less`
/// when `a` ends before `b` begins, `Greater` when `a` begins after `b` ends,
/// `Equal` when both are the same fixed day, and `None` when the intervals
/// otherwise overlap or either has no interval. Only the fixed ends of the
/// intervals are compared, so no TimePoint is taken as a fixed day.
#[must_use]
pub fn interval_order(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    use std::cmp::Ordering;
    let (a, b) = (day_interval(a)?, day_interval(b)?);
    if a.1 < b.0 {
        Some(Ordering::Less)
    } else if a.0 > b.1 {
        Some(Ordering::Greater)
    } else if a.0 == a.1 && a == b {
        Some(Ordering::Equal)
    } else {
        None
    }
}

/// The fixed day of a TimePoint, if it has one: a day-precision `date`, or a
/// `derived` whose value is fixed by its base (TIME-03).
#[must_use]
pub fn fixed_day(tp: &Value) -> Option<Date> {
    match tp["state"].as_str()? {
        "date" if tp["precision"] == "day" => Date::parse(tp["value"].as_str()?),
        "derived" if fixed_day(&tp["base"]).is_some() => Date::parse(tp["value"].as_str()?),
        _ => None,
    }
}

/// Evaluate `calc` on a fixed base day.
#[must_use]
pub fn calc(calc: &Value, base: Date) -> Option<Date> {
    let result = match calc["op"].as_str()? {
        "sameDay" => base.add_days(0),
        "nextDay" => base.add_days(1),
        "afterElapsed" => {
            let n = calc["count"].as_i64().filter(|n| *n >= 1)?;
            match calc["unit"].as_str()? {
                "day" => base.add_days(n),
                "month" => base.after_months(n),
                "year" => base.after_months(n.checked_mul(12)?),
                _ => None,
            }
        }
        _ => None,
    }?;
    // TimePoint values have four-digit Gregorian years. Arithmetic outside the
    // supported representation is unprocessable, never an equality judgment.
    (1..=9999).contains(&result.y).then_some(result)
}

#[cfg(test)]
mod interval_tests {
    use super::*;
    use serde_json::json;
    use std::cmp::Ordering;

    fn date(value: &str, precision: &str) -> Value {
        json!({"state": "date", "value": value, "precision": precision})
    }

    #[test]
    fn month_and_year_dates_are_intervals() {
        let d = |s| Date::parse(s).unwrap();
        assert_eq!(
            day_interval(&date("2024-02", "month")),
            Some((d("2024-02-01"), d("2024-02-29")))
        );
        assert_eq!(
            day_interval(&date("2099", "year")),
            Some((d("2099-01-01"), d("2099-12-31")))
        );
        assert_eq!(
            day_interval(&date("2099-05-01", "day")),
            Some((d("2099-05-01"), d("2099-05-01")))
        );
        for tp in [
            date("2099-13", "month"),
            date("2099-05-01", "month"),
            date("99", "year"),
            json!({"state": "pending"}),
            json!({"state": "derived", "base": {"state": "pending"}}),
        ] {
            assert_eq!(day_interval(&tp), None, "{tp}");
        }
    }

    #[test]
    fn intervals_are_ordered_only_when_they_do_not_overlap() {
        let (m, day) = (date("2099-03", "month"), |s| date(s, "day"));
        assert_eq!(interval_order(&m, &day("2099-05-01")), Some(Ordering::Less));
        assert_eq!(
            interval_order(&day("2099-04-01"), &m),
            Some(Ordering::Greater)
        );
        assert_eq!(interval_order(&m, &day("2099-03-31")), None);
        assert_eq!(interval_order(&m, &day("2099-03-01")), None);
        assert_eq!(interval_order(&m, &m), None);
        assert_eq!(interval_order(&date("2099", "year"), &m), None);
        assert_eq!(
            interval_order(&day("2099-03-01"), &day("2099-03-01")),
            Some(Ordering::Equal)
        );
        assert_eq!(interval_order(&m, &json!({"state": "unknown"})), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }
    #[test]
    fn enormous_counts_and_invalid_dates_do_not_overflow() {
        use serde_json::json;
        for unit in ["day", "month", "year"] {
            for count in [json!(i64::MAX), json!(u64::MAX)] {
                assert_eq!(
                    calc(
                        &json!({"op":"afterElapsed","unit":unit,"count":count}),
                        d("2024-01-01")
                    ),
                    None
                );
            }
        }
        for year in [i64::MIN, i64::MAX] {
            let date = Date {
                y: year,
                m: 12,
                d: 31,
            };
            for count in [i64::MIN, i64::MAX] {
                let _ = date.add_days(count);
                let _ = date.after_months(count);
            }
        }
        assert_eq!(
            Date {
                y: i64::MAX,
                m: 12,
                d: 31
            }
            .add_days(1),
            None
        );
        assert_eq!(
            Date {
                y: i64::MIN,
                m: 1,
                d: 1
            }
            .add_days(-1),
            None
        );
        assert_eq!(
            Date {
                y: 2024,
                m: 0,
                d: 1
            }
            .add_days(1),
            None
        );
        assert_eq!(
            Date {
                y: 2024,
                m: 2,
                d: 30
            }
            .after_months(1),
            None
        );
    }

    #[test]
    fn derived_is_fixed_only_when_every_base_is_fixed() {
        use serde_json::json;
        let day = json!({"state":"date","precision":"day","value":"2024-01-01"});
        let nested = json!({"state":"derived","base":{"state":"derived","base":day,"value":"2024-01-02"},"value":"2024-01-03"});
        assert_eq!(fixed_day(&nested), Some(d("2024-01-03")));
        for base in [
            json!({"state":"unknown"}),
            json!({"state":"date","precision":"month","value":"2024-01"}),
            json!({"state":"derived","base":day}),
        ] {
            assert_eq!(
                fixed_day(&json!({"state":"derived","base":base,"value":"2024-01-03"})),
                None
            );
        }
    }

    #[test]
    fn calendar() {
        assert!(Date::parse("2023-02-29").is_none());
        assert!(Date::parse("2024-02-29").is_some());
        assert!(Date::parse("0000-01-01").is_none());
        assert_eq!(d("2019-04-30").add_days(1).unwrap(), d("2019-05-01"));
        assert_eq!(d("1999-12-31").add_days(1).unwrap(), d("2000-01-01"));
        assert_eq!(d("2020-01-01").add_days(30).unwrap(), d("2020-01-31"));
        assert_eq!(d("2020-01-15").after_months(6).unwrap(), d("2020-07-15"));
        assert_eq!(d("2020-01-31").after_months(1).unwrap(), d("2020-03-01"));
        assert_eq!(d("2019-01-31").after_months(1).unwrap(), d("2019-03-01"));
        assert_eq!(d("2020-02-29").after_months(12).unwrap(), d("2021-03-01"));
        assert_eq!(d("2020-12-10").after_months(2).unwrap(), d("2021-02-10"));
        for s in ["1873-01-01", "1600-02-29", "2400-12-31"] {
            assert_eq!(d(s).add_days(0).unwrap().to_iso(), s);
        }
    }

    #[test]
    fn parse_takes_ten_ascii_characters() {
        for bad in [
            "2020-1-01",
            "2020-01-1",
            "2020/01/01",
            "20200101",
            "2020-13-01",
            "2020-00-10",
            "2020-04-31",
            "2020-01-00",
            "+020-01-01",
            "2020-+1-01",
            "２０２０-01-01",
            "2020-01-01 ",
            "",
        ] {
            assert!(Date::parse(bad).is_none(), "{bad:?}");
        }
        assert_eq!(d("0001-01-01"), Date { y: 1, m: 1, d: 1 });
        assert_eq!(
            d("9999-12-31"),
            Date {
                y: 9999,
                m: 12,
                d: 31
            }
        );
    }

    #[test]
    fn days_and_months_cross_every_boundary() {
        // Every day of a leap year and of the years around a century.
        for start in ["2023-12-31", "1899-12-31", "1999-12-31"] {
            let mut day = d(start);
            for _ in 0..800 {
                let next = day.add_days(1).unwrap();
                assert!(next > day);
                assert_eq!(next.add_days(-1).unwrap(), day);
                assert_eq!(Date::parse(&next.to_iso()), Some(next));
                day = next;
            }
        }
        assert_eq!(d("2024-02-28").add_days(1).unwrap(), d("2024-02-29"));
        assert_eq!(d("2100-02-28").add_days(1).unwrap(), d("2100-03-01"));
        assert_eq!(d("2000-03-01").add_days(-1).unwrap(), d("2000-02-29"));
        assert_eq!(d("0001-01-01").add_days(-1).unwrap().to_iso(), "0000-12-31");
        // Months: across a year end, backwards, and onto a shorter month.
        assert_eq!(d("2020-11-30").after_months(3).unwrap(), d("2021-03-01"));
        assert_eq!(d("2020-11-30").after_months(15).unwrap(), d("2022-03-01"));
        assert_eq!(d("2020-03-31").after_months(-1).unwrap(), d("2020-03-01"));
        assert_eq!(d("2020-03-15").after_months(-3).unwrap(), d("2019-12-15"));
        assert_eq!(d("2020-01-15").after_months(-1).unwrap(), d("2019-12-15"));
        assert_eq!(d("2020-01-15").after_months(0).unwrap(), d("2020-01-15"));
        assert_eq!(d("2023-01-31").after_months(13).unwrap(), d("2024-03-01"));
        assert_eq!(d("2023-01-29").after_months(13).unwrap(), d("2024-02-29"));
    }
}
