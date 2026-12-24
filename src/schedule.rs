//! Castle battle dates.
//!
//! There is a castle battle every second Saturday. Every other one is the SvS
//! battle; the one in between is internal. The 28-day SvS cycle was checked
//! against the match history published by wosnerds.com.

/// Saturday 12 October 2024, an SvS castle battle, as days since 1970.
const SVS_ANCHOR: i64 = 20_008;
const EVERY: i64 = 14;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Battle {
    Svs,
    Internal,
}

impl Battle {
    pub fn name(self) -> &'static str {
        match self {
            Battle::Svs => "SvS battle",
            Battle::Internal => "Internal battle",
        }
    }

    /// Short form for buttons, sentences and file names.
    pub fn short(self) -> &'static str {
        match self {
            Battle::Svs => "SvS",
            Battle::Internal => "Internal",
        }
    }
}

/// Days since 1970 for a `YYYY-MM-DD` date.
fn parse(date: &str) -> Option<i64> {
    let mut parts = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Counting years from March puts the leap day last.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    Some(365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468)
}

fn format(days: i64) -> String {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Which battle is on `date`, if there is one.
pub fn battle_on(date: &str) -> Option<Battle> {
    let offset = parse(date)? - SVS_ANCHOR;
    match offset.rem_euclid(2 * EVERY) {
        0 => Some(Battle::Svs),
        EVERY => Some(Battle::Internal),
        _ => None,
    }
}

/// The castle battle on or after `date`, or `None` if it is not a date.
pub fn next_battle(date: &str) -> Option<String> {
    let days = parse(date)?;
    Some(format(days + (SVS_ANCHOR - days).rem_euclid(EVERY)))
}

/// The next battle of one kind on or after `date`.
pub fn next_of(date: &str, kind: Battle) -> Option<String> {
    let first = next_battle(date)?;
    if battle_on(&first) == Some(kind) {
        return Some(first);
    }
    Some(format(parse(&first)? + EVERY))
}

/// Dates to choose from: the previous battle, then the upcoming ones.
pub fn choices(today: &str, upcoming: i64) -> Vec<String> {
    let Some(next) = next_battle(today).and_then(|d| parse(&d)) else { return Vec::new() };
    (-1..upcoming).map(|i| format(next + i * EVERY)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_convert_both_ways() {
        assert_eq!(parse("1970-01-01"), Some(0));
        assert_eq!(parse("2024-10-12"), Some(SVS_ANCHOR));
        for days in 0..40_000 {
            assert_eq!(parse(&format(days)), Some(days));
        }
        assert_eq!(format(parse("2028-02-29").unwrap() + 1), "2028-03-01");
        for bad in ["", "x", "2026-13-01", "2026-01", "2026-01-01-01"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    /// Real SvS dates from the wosnerds match history.
    #[test]
    fn matches_past_svs_battles() {
        for date in ["2024-10-12", "2025-11-08", "2026-01-03", "2026-07-18", "2026-11-07"] {
            assert_eq!(battle_on(date), Some(Battle::Svs), "{date}");
        }
        assert_eq!(battle_on("2026-11-21"), Some(Battle::Internal));
        assert_eq!(battle_on("2026-11-14"), None);
        assert_eq!(battle_on("2024-09-28"), Some(Battle::Internal));
    }

    #[test]
    fn finds_upcoming_battles() {
        assert_eq!(next_battle("2026-12-24").unwrap(), "2027-01-02");
        assert_eq!(next_battle("2027-01-02").unwrap(), "2027-01-02");
        assert_eq!(battle_on("2027-01-02"), Some(Battle::Svs));
        assert_eq!(next_of("2026-12-24", Battle::Svs).unwrap(), "2027-01-02");
        assert_eq!(next_of("2026-12-24", Battle::Internal).unwrap(), "2027-01-16");
        assert_eq!(choices("2026-12-24", 3), ["2026-12-19", "2027-01-02", "2027-01-16", "2027-01-30"]);
    }
}
