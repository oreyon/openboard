//! Tanggal untuk tampilan. Semua fungsi menerima "hari ini" atau waktunya sebagai parameter,
//! karena jam datang dari `Workspace` (test dan screenshot memakai hari tetap).

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, ZonedDateTime};

/// `today + days` sebagai `YYYY-MM-DD`.
pub fn day_from(today: Date, days: i32) -> String {
    today.checked_add(days.days()).unwrap_or(today).to_string()
}

pub fn parse_day(day: &str) -> Option<Date> {
    day.trim().parse().ok()
}

/// "Today", "Tomorrow", atau "Nov 27".
#[allow(dead_code)]
pub fn due_text(day: &str, today: Date) -> String {
    if day == day_from(today, 0) {
        return "Today".into();
    }
    if day == day_from(today, 1) {
        return "Tomorrow".into();
    }
    short_date(day).unwrap_or_else(|| day.to_string())
}

/// `2026-12-07` jadi `Dec 7`.
pub fn short_date(day: &str) -> Option<String> {
    parse_day(day).map(|d| d.strftime("%b %-d").to_string())
}

/// Hari panjang untuk Home: "Wednesday, November 18, 2026".
#[allow(dead_code)]
pub fn long_date(today: Date) -> String {
    today.strftime("%A, %B %-d, %Y").to_string()
}

/// Waktu Unix ms di zona lokal: "Nov 18, 2026 at 14:05".
#[allow(dead_code)]
pub fn stamp(ms: i64) -> String {
    Timestamp::from_millisecond(ms)
        .map(|t| t.to_zoned_datetime(TimeZone::system()).strftime("%b %-d, %Y at %H:%M").to_string())
        .unwrap_or_default()
}

/// Sapaan Home menurut jam lokal.
#[allow(dead_code)]
pub fn greeting(hour: i8) -> &'static str {
    match hour {
        5..12 => "Good morning",
        12..18 => "Good afternoon",
        _ => "Good evening",
    }
}

/// Jam app: sistem, atau hari tetap (`OPENBOARD_TODAY`) dengan jam di akhir hari itu.
#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    fixed: Option<Date>,
}

impl Clock {
    pub fn new(fixed: Option<Date>) -> Clock {
        Clock { fixed }
    }

    pub fn now(&self) -> ZonedDateTime {
        match self.fixed {
            Some(day) => {
                day.at(23, 59, 59, 0).to_zoned_datetime(TimeZone::system()).unwrap_or_else(|_| ZonedDateTime::now())
            }
            None => ZonedDateTime::now(),
        }
    }

    #[allow(dead_code)]
    pub fn today(&self) -> Date {
        self.fixed.unwrap_or_else(|| ZonedDateTime::now().date())
    }

    pub fn now_ms(&self) -> i64 {
        self.now().timestamp().as_millisecond()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_text_uses_today() {
        let today: Date = "2026-11-18".parse().unwrap();
        assert_eq!(due_text("2026-11-18", today), "Today");
        assert_eq!(due_text("2026-11-19", today), "Tomorrow");
        assert_eq!(due_text("2026-11-27", today), "Nov 27");
        assert_eq!(due_text("2026-11-17", today), "Nov 17");
        // Akhir bulan dan akhir tahun.
        let eoy: Date = "2026-12-31".parse().unwrap();
        assert_eq!(due_text("2027-01-01", eoy), "Tomorrow");
        assert_eq!(due_text("rubbish", today), "rubbish");
        assert_eq!(day_from(today, 13), "2026-12-01");
        assert_eq!(long_date(today), "Wednesday, November 18, 2026");
        assert_eq!(short_date("2026-12-07").as_deref(), Some("Dec 7"));
        assert_eq!(short_date("2026-01-31").as_deref(), Some("Jan 31"));
        assert_eq!(short_date("2026-13-01"), None);
        assert_eq!(short_date("nonsense"), None);
        let clock = Clock::new(Some(today));
        assert_eq!(clock.today(), today);
        assert_eq!(clock.now().date(), today);
        assert_eq!(greeting(9), "Good morning");
        assert_eq!(greeting(23), "Good evening");
    }
}
