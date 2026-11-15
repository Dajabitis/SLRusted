//! .NET time helpers: `DateTime.Ticks` and `TimeBehaviour`.
//!
//! Ban files store `DateTime.UtcNow.Ticks` (100 ns units since 0001-01-01 UTC). Every function
//! that depends on the current time takes it as an argument so tests are deterministic.

use chrono::{DateTime, Datelike, FixedOffset, Local, TimeZone, Timelike, Utc};

/// `TimeSpan.TicksPerSecond`.
pub const TICKS_PER_SECOND: i64 = 10_000_000;

/// `DateTime.UnixEpoch.Ticks`: 1970-01-01 00:00:00 UTC.
pub const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;

/// `DateTime.Ticks` of a UTC instant.
pub fn ticks_from_datetime(date: DateTime<Utc>) -> i64 {
    UNIX_EPOCH_TICKS
        + date.timestamp() * TICKS_PER_SECOND
        + i64::from(date.timestamp_subsec_nanos() / 100)
}

/// The UTC instant of a `DateTime.Ticks` value, or `None` when it is out of chrono's range.
pub fn datetime_from_ticks(ticks: i64) -> Option<DateTime<Utc>> {
    let since_epoch = ticks.checked_sub(UNIX_EPOCH_TICKS)?;
    let secs = since_epoch.div_euclid(TICKS_PER_SECOND);
    let nanos = since_epoch.rem_euclid(TICKS_PER_SECOND) * 100;
    Utc.timestamp_opt(secs, u32::try_from(nanos).ok()?).single()
}

/// `TimeBehaviour.CurrentTimestamp`: `DateTime.UtcNow.Ticks`.
pub fn current_ticks() -> i64 {
    ticks_from_datetime(Utc::now())
}

/// The local time with its UTC offset, as `DateTimeOffset.Now` gives it.
pub fn local_now() -> DateTime<FixedOffset> {
    Local::now().fixed_offset()
}

/// `TimeBehaviour.ValidateTimestamp`: `exit - entry < limit` (unchecked arithmetic, as in C#).
pub fn validate_timestamp(entry: i64, exit: i64, limit: i64) -> bool {
    exit.wrapping_sub(entry) < limit
}

/// `Misc.LeadingZeroes`: pads the absolute value with zeroes and puts the sign in front.
pub fn leading_zeroes(value: i32, len: usize, plus_sign: bool) -> String {
    let digits = value.unsigned_abs().to_string();
    let sign = if value < 0 {
        "-"
    } else if plus_sign {
        "+"
    } else {
        ""
    };
    format!("{sign}{digits:0>len$}")
}

/// `TimeBehaviour.FormatTime`: the game's own format engine, a chain of plain string
/// replacements in a fixed order (so `M` after `MM`, `d` after `dd` and so on). The offset parts
/// use `TimeSpan.Hours`/`Minutes`, which keep the sign; a negative half-hour offset therefore
/// renders as `-03:-30`, exactly like the game.
pub fn format_time(format: &str, date: &DateTime<FixedOffset>) -> String {
    let offset_secs = date.offset().local_minus_utc();
    let offset_hours = offset_secs / 3600;
    let offset_minutes = (offset_secs / 60) % 60;
    let millis = (date.nanosecond() / 1_000_000).min(999) as i32;
    let month = date.month() as i32;
    let day = date.day() as i32;
    let hour = date.hour() as i32;
    let minute = date.minute() as i32;
    let second = date.second() as i32;
    format
        .replace("yyyy", &date.year().to_string())
        .replace("MM", &leading_zeroes(month, 2, false))
        .replace('M', &month.to_string())
        .replace("dd", &leading_zeroes(day, 2, false))
        .replace('d', &day.to_string())
        .replace("HH", &leading_zeroes(hour, 2, false))
        .replace('H', &hour.to_string())
        .replace("mm", &leading_zeroes(minute, 2, false))
        .replace('m', &minute.to_string())
        .replace("ss", &leading_zeroes(second, 2, false))
        .replace('s', &second.to_string())
        .replace("fff", &leading_zeroes(millis, 3, false))
        .replace("ff", &leading_zeroes(millis / 10, 2, false))
        .replace('f', &(millis / 100).to_string())
        .replace(
            "zzz",
            &format!(
                "{}:{}",
                leading_zeroes(offset_hours, 2, true),
                leading_zeroes(offset_minutes, 2, false)
            ),
        )
        .replace("zz", &leading_zeroes(offset_hours, 2, true))
        .replace('z', &leading_zeroes(offset_hours, 1, true))
}

/// `TimeBehaviour.Rfc3339Time(DateTimeOffset)`: `yyyy-MM-dd HH:mm:ss.fffZ` in UTC, otherwise
/// `yyyy-MM-dd HH:mm:ss.fff zzz`.
pub fn rfc3339_time(date: &DateTime<FixedOffset>) -> String {
    if date.offset().local_minus_utc() == 0 {
        format_time("yyyy-MM-dd HH:mm:ss.fffZ", date)
    } else {
        format_time("yyyy-MM-dd HH:mm:ss.fff zzz", date)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(offset_secs: i32) -> DateTime<FixedOffset> {
        FixedOffset::east_opt(offset_secs)
            .unwrap()
            .with_ymd_and_hms(2026, 3, 7, 4, 5, 6)
            .unwrap()
            + chrono::Duration::milliseconds(89)
    }

    #[test]
    fn ticks_round_trip() {
        let epoch = Utc.timestamp_opt(0, 0).unwrap();
        assert_eq!(ticks_from_datetime(epoch), UNIX_EPOCH_TICKS);
        let date = Utc.with_ymd_and_hms(2026, 11, 14, 12, 0, 0).unwrap();
        assert_eq!(
            datetime_from_ticks(ticks_from_datetime(date)).unwrap(),
            date
        );
        // DateTime(2000, 1, 1).Ticks
        let y2k = Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap();
        assert_eq!(ticks_from_datetime(y2k), 630_822_816_000_000_000);
    }

    #[test]
    fn formats_like_time_behaviour() {
        assert_eq!(rfc3339_time(&at(0)), "2026-03-07 04:05:06.089Z");
        assert_eq!(
            rfc3339_time(&at(3 * 3600)),
            "2026-03-07 04:05:06.089 +03:00"
        );
        assert_eq!(
            rfc3339_time(&at(-(3 * 3600 + 1800))),
            "2026-03-07 04:05:06.089 -03:-30"
        );
        assert_eq!(
            format_time("yyyy-MM-dd HH.mm.ss", &at(0)),
            "2026-03-07 04.05.06"
        );
        assert_eq!(format_time("M/d H:m:s f", &at(0)), "3/7 4:5:6 0");
    }

    #[test]
    fn leading_zeroes_sign() {
        assert_eq!(leading_zeroes(5, 2, true), "+05");
        assert_eq!(leading_zeroes(-5, 3, false), "-005");
        assert_eq!(leading_zeroes(123, 2, false), "123");
    }

    #[test]
    fn timestamp_validation() {
        assert!(validate_timestamp(10, 5, 0));
        assert!(!validate_timestamp(10, 10, 0));
    }
}
