//! «Mientras no estabas» and «Buenos días» (ADR 0022, plan L-6 and L-7): when
//! an absence counts, and when the morning's greeting is due. Pure: the app
//! feeds it the last key or mouse movement it saw and the local time.

use chrono::{NaiveDate, NaiveDateTime, Timelike};

/// This long without a key or the mouse counts as having been away.
pub const AWAY_MS: i64 = 10 * 60 * 1000;
/// The morning starts at this hour, local time.
pub const MORNING_HOUR: u32 = 5;

/// The user is back: `before` is the last input seen at the previous look,
/// `now` the last input seen now (Unix ms). The time away (from, to) when it
/// was long enough to count.
pub fn came_back(before: i64, now: i64) -> Option<(i64, i64)> {
    (now.saturating_sub(before) >= AWAY_MS).then_some((before, now))
}

/// The morning's greeting is due: from MORNING_HOUR on, once a day (`last`:
/// the day it was last given).
pub fn morning_due(now: NaiveDateTime, last: Option<NaiveDate>) -> bool {
    now.hour() >= MORNING_HOUR && last != Some(now.date())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 10, day).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn ten_minutes_without_a_key_or_the_mouse_is_away() {
        assert_eq!(came_back(1_000, 1_000 + AWAY_MS - 1), None);
        assert_eq!(came_back(1_000, 1_000 + AWAY_MS), Some((1_000, 1_000 + AWAY_MS)));
        // Hours asleep and back: one absence, from the last key before.
        assert_eq!(came_back(5, 5 + 8 * 3_600_000), Some((5, 5 + 8 * 3_600_000)));
        // A clock that went back a little is no absence.
        assert_eq!(came_back(10_000, 9_000), None);
    }

    #[test]
    fn good_morning_once_a_day_from_five() {
        let yesterday = NaiveDate::from_ymd_opt(2026, 10, 29);
        assert!(!morning_due(at(30, 4, 59), None));
        assert!(morning_due(at(30, 5, 0), None));
        assert!(morning_due(at(30, 9, 30), yesterday));
        assert!(!morning_due(at(30, 9, 30), NaiveDate::from_ymd_opt(2026, 10, 30)));
        // Back at night, after midnight but before five: not yet.
        assert!(!morning_due(at(31, 2, 0), NaiveDate::from_ymd_opt(2026, 10, 30)));
        assert!(morning_due(at(31, 6, 0), NaiveDate::from_ymd_opt(2026, 10, 30)));
    }
}
