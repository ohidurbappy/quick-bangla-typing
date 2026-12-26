//! The Bangla calendar of Bangladesh.
//!
//! West Bengal's follows the sun and differs by a day or two.

use crate::numbers::bangla_digits;

/// The year that the present month lengths were introduced for. All of it can
/// be converted: up to 15 October 2019 they give the same dates as the ones
/// before, so nobody saw another date on any of its days. The year before
/// ended under the old lengths, with a Falgun of 30 days.
const FIRST_YEAR: i32 = 1426;

/// ১ বৈশাখ is always 14 April, this many years later.
const YEARS_BEHIND: i32 = 593;

const MONTHS: [&str; 12] =
    ["বৈশাখ", "জ্যৈষ্ঠ", "আষাঢ়", "শ্রাবণ", "ভাদ্র", "আশ্বিন", "কার্তিক", "অগ্রহায়ণ", "পৌষ", "মাঘ", "ফাল্গুন", "চৈত্র"];

const GREGORIAN_MONTHS: [&str; 12] =
    ["জানুয়ারি", "ফেব্রুয়ারি", "মার্চ", "এপ্রিল", "মে", "জুন", "জুলাই", "আগস্ট", "সেপ্টেম্বর", "অক্টোবর", "নভেম্বর", "ডিসেম্বর"];

const WEEKDAYS: [&str; 7] = ["রবিবার", "সোমবার", "মঙ্গলবার", "বুধবার", "বৃহস্পতিবার", "শুক্রবার", "শনিবার"];

/// A date in the Bangla calendar. Months count from 1 (বৈশাখ).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BanglaDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

/// `None` if there is no such day, or it is from before the present rules.
pub fn bangla_date(year: i32, month: u32, day: u32) -> Option<BanglaDate> {
    if !exists(year, month, day) {
        return None;
    }
    let start = if (month, day) < (4, 14) { year - 1 } else { year };
    let bangla_year = start - YEARS_BEHIND;
    if bangla_year < FIRST_YEAR {
        return None;
    }
    // 29 February is in ফাল্গুন, which has a day more for it.
    let falgun = if is_leap(start + 1) { 30 } else { 29 };
    let mut left = (day_number(year, month, day) - day_number(start, 4, 14)) as u32;
    for (month, length) in (1..).zip([31, 31, 31, 31, 31, 31, 30, 30, 30, 30, falgun, 30]) {
        if left < length {
            return Some(BanglaDate { year: bangla_year, month, day: left + 1 });
        }
        left -= length;
    }
    None
}

/// ১০ পৌষ ১৪৩৩
impl std::fmt::Display for BanglaDate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let month = MONTHS.get((self.month as usize).wrapping_sub(1)).unwrap_or(&"");
        f.write_str(&bangla_digits(&format!("{} {month} {}", self.day, self.year)))
    }
}

/// The same day as most people write it: ২৫ ডিসেম্বর ২০২৬.
pub fn gregorian_text(year: i32, month: u32, day: u32) -> Option<String> {
    exists(year, month, day).then(|| bangla_digits(&format!("{day} {} {year}", GREGORIAN_MONTHS[month as usize - 1])))
}

/// শুক্রবার
pub fn weekday(year: i32, month: u32, day: u32) -> Option<&'static str> {
    // Day 0 was a Wednesday.
    exists(year, month, day).then(|| WEEKDAYS[(day_number(year, month, day) + 3).rem_euclid(7) as usize])
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn exists(year: i32, month: u32, day: u32) -> bool {
    let days = match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return false,
    };
    // Four digits are the years that people write.
    (1..=9999).contains(&year) && (1..=days).contains(&day)
}

/// Days since 1 March of the year 0. A year that starts in March has its leap
/// day at the end, and its months then follow one formula.
fn day_number(year: i32, month: u32, day: u32) -> i32 {
    let (year, month) = if month < 3 { (year - 1, month as i32 + 9) } else { (year, month as i32 - 3) };
    year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + day as i32 - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(year: i32, month: u32, day: u32) -> String {
        bangla_date(year, month, day).unwrap().to_string()
    }

    #[test]
    fn knows_the_national_days() {
        for year in 2020..2101 {
            for (month, day, expected) in [
                (4, 14, (1, 1)),   // পহেলা বৈশাখ
                (5, 8, (1, 25)),   // Tagore's birthday
                (5, 25, (2, 11)),  // Nazrul's birthday
                (8, 6, (4, 22)),   // Tagore's death
                (8, 27, (5, 12)),  // Nazrul's death
                (12, 16, (9, 1)),  // Victory Day
                (2, 14, (11, 1)),  // পহেলা ফাল্গুন
                (2, 21, (11, 8)),  // Language Martyrs' Day
                (3, 26, (12, 12)), // Independence Day
                (4, 13, (12, 30)), // চৈত্র সংক্রান্তি
            ] {
                let date = bangla_date(year, month, day).unwrap();
                assert_eq!((date.month, date.day), expected, "{year}-{month}-{day}");
                assert_eq!(date.year, if month > 4 || (month, day) == (4, 14) { year - 593 } else { year - 594 });
            }
        }
    }

    /// From the top of Bangladeshi news pages, and the day of the change.
    #[test]
    fn agrees_with_newspapers() {
        assert_eq!(text(2019, 10, 16), "৩১ আশ্বিন ১৪২৬");
        assert_eq!(text(2019, 10, 17), "১ কার্তিক ১৪২৬");
        for (year, month, day, weekday_, bangla) in [
            (2026, 7, 8, "বুধবার", "২৪ আষাঢ় ১৪৩৩"),
            (2026, 7, 11, "শনিবার", "২৭ আষাঢ় ১৪৩৩"),
            (2026, 10, 11, "রবিবার", "২৬ আশ্বিন ১৪৩৩"),
            (2026, 12, 25, "শুক্রবার", "১০ পৌষ ১৪৩৩"),
        ] {
            assert_eq!(text(year, month, day), bangla);
            assert_eq!(weekday(year, month, day), Some(weekday_));
        }
    }

    #[test]
    fn leap_days_are_in_falgun() {
        assert_eq!(text(2024, 2, 29), "১৬ ফাল্গুন ১৪৩০");
        assert_eq!(text(2024, 3, 14), "৩০ ফাল্গুন ১৪৩০");
        assert_eq!(text(2023, 3, 14), "২৯ ফাল্গুন ১৪২৯");
        assert_eq!(text(2100, 3, 15), "১ চৈত্র ১৫০৬");
    }

    /// Walks from day to day with nothing but the rules in words: no day is
    /// left out or comes twice, and the weekdays go on.
    #[test]
    fn every_day_follows_the_one_before() {
        let (mut year, mut month, mut day) = (2019, 4, 14);
        let mut bangla = BanglaDate { year: 1426, month: 1, day: 1 };
        let mut weekday_ = 0;
        while year < 2420 {
            assert_eq!(bangla_date(year, month, day), Some(bangla), "{year}-{month}-{day}");
            assert_eq!(weekday(year, month, day), Some(WEEKDAYS[weekday_]));

            weekday_ = (weekday_ + 1) % 7;
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            let last = match bangla.month {
                1..=6 => 31,
                11 if leap => 30,
                11 => 29,
                _ => 30,
            };
            bangla = match (bangla.month, bangla.day) {
                (12, d) if d == last => BanglaDate { year: bangla.year + 1, month: 1, day: 1 },
                (month, d) if d == last => BanglaDate { month: month + 1, day: 1, ..bangla },
                (_, d) => BanglaDate { day: d + 1, ..bangla },
            };
            let last = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month as usize - 1];
            assert_eq!(gregorian_text(year, month, last + 1), None);
            (year, month, day) = match (month, day) {
                (12, 31) => (year + 1, 1, 1),
                (_, d) if d == last => (year, month + 1, 1),
                _ => (year, month, day + 1),
            };
        }
    }

    #[test]
    fn refuses_other_days() {
        for (year, month, day) in [
            (2026, 2, 29),
            (2100, 2, 29),
            (2026, 4, 31),
            (2026, 0, 1),
            (2026, 13, 1),
            (2026, 1, 0),
            (2026, 1, u32::MAX),
        ] {
            assert_eq!(bangla_date(year, month, day), None);
            assert_eq!(gregorian_text(year, month, day), None);
            assert_eq!(weekday(year, month, day), None);
        }
        for year in [i32::MIN, -1, 0, 10_000, i32::MAX] {
            assert_eq!(bangla_date(year, 5, 1), None);
            assert_eq!(weekday(year, 5, 1), None);
        }
        assert_eq!(bangla_date(2019, 4, 13), None);
        assert_eq!(text(2019, 4, 14), "১ বৈশাখ ১৪২৬");
    }

    #[test]
    fn writes_gregorian_dates_of_any_time() {
        assert_eq!(gregorian_text(2026, 12, 25).unwrap(), "২৫ ডিসেম্বর ২০২৬");
        assert_eq!(gregorian_text(2024, 2, 29).unwrap(), "২৯ ফেব্রুয়ারি ২০২৪");
        assert_eq!(weekday(1971, 12, 16), Some("বৃহস্পতিবার"));
        assert_eq!(weekday(1952, 2, 21), Some("বৃহস্পতিবার"));
        assert_eq!(weekday(2000, 2, 29), Some("মঙ্গলবার"));
        assert_eq!(weekday(1, 1, 1), Some("সোমবার"));
    }
}
