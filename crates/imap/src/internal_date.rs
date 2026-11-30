const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub(crate) fn to_unix_millis(value: &str) -> Option<i64> {
    let mut fields = value.split_whitespace();
    let date = fields.next()?;
    let time = fields.next()?;
    let zone = fields.next()?;
    if fields.next().is_some() {
        return None;
    }
    let (day, month, year) = parse_date(date)?;
    let (hour, minute, second) = parse_time(time)?;
    let offset_minutes = parse_zone(zone)?;
    let seconds = days_from_civil(year, month, day)
        .checked_mul(86_400)?
        .checked_add(i64::from(hour) * 3_600)?
        .checked_add(i64::from(minute) * 60)?
        .checked_add(i64::from(second))?
        .checked_sub(i64::from(offset_minutes) * 60)?;
    seconds.checked_mul(1_000)
}

fn parse_date(value: &str) -> Option<(u32, u32, i64)> {
    let (day, rest) = value.split_once('-')?;
    let (month, year) = rest.split_once('-')?;
    let day: u32 = day.parse().ok()?;
    let year: i64 = year.parse().ok()?;
    let month = u32::try_from(
        MONTHS
            .iter()
            .position(|name| name.eq_ignore_ascii_case(month))?,
    )
    .ok()?
        + 1;
    (day >= 1 && day <= days_in_month(month, year)).then_some((day, month, year))
}

fn parse_time(value: &str) -> Option<(u32, u32, u32)> {
    let mut fields = value.split(':');
    let hour: u32 = fields.next()?.parse().ok()?;
    let minute: u32 = fields.next()?.parse().ok()?;
    let second: u32 = fields.next()?.parse().ok()?;
    if fields.next().is_some() || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some((hour, minute, second))
}

fn parse_zone(value: &str) -> Option<i32> {
    let bytes = value.as_bytes();
    let sign = match bytes.first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    if bytes.len() != 5 {
        return None;
    }
    let text = value.get(1..)?;
    let hour: i32 = text.get(..2)?.parse().ok()?;
    let minute: i32 = text.get(2..)?.parse().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(sign * (hour * 60 + minute))
}

fn days_in_month(month: u32, year: i64) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let shifted_month = i64::from((month + 9) % 12);
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::to_unix_millis;

    #[test]
    fn reads_internal_dates_in_their_zone() {
        assert_eq!(
            to_unix_millis("17-Jul-1996 02:44:25 -0700"),
            Some(837_596_665_000)
        );
        assert_eq!(
            to_unix_millis(" 7-Feb-2024 15:04:05 +0000"),
            Some(1_707_318_245_000)
        );
        assert_eq!(
            to_unix_millis("29-Feb-2020 12:00:00 +0000"),
            Some(1_582_977_600_000)
        );
        assert_eq!(to_unix_millis("1-Jan-1970 00:00:00 +0000"), Some(0));
    }

    #[test]
    fn rejects_dates_the_server_could_not_have_sent() {
        for value in [
            "",
            "17-Jul-1996 02:44:25",
            "29-Feb-2023 12:00:00 +0000",
            "32-Jan-2024 12:00:00 +0000",
            "1-Xxx-2024 12:00:00 +0000",
            "1-Jan-2024 24:00:00 +0000",
            "1-Jan-2024 12:60:00 +0000",
            "1-Jan-2024 12:00:60 +0000",
            "1-Jan-2024 12:00:00 +2500",
            "1-Jan-2024 12:00:00 +0060",
            "1-Jan-2024 12:00:00 UTC",
            "1-Jan-2024 12:00:00 +0000 extra",
        ] {
            assert_eq!(to_unix_millis(value), None, "{value}");
        }
    }
}
