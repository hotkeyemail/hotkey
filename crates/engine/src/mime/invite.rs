use std::fmt;

use mail_parser::MessagePart;

const MAX_INVITE_BYTES: usize = 64 * 1024;
const MAX_FIELD_CHARS: usize = 200;
const MAX_ATTENDEES: usize = 100;
const MAX_ADDRESS_CHARS: usize = 254;
const MAX_UID_CHARS: usize = 255;
const MILLISECONDS_PER_DAY: i64 = 86_400_000;
const CALENDAR_TYPES: [&str; 2] = ["text/calendar", "application/ics"];
const REFUSED_METHODS: [&str; 6] = [
    "CANCEL",
    "REPLY",
    "COUNTER",
    "REFRESH",
    "DECLINECOUNTER",
    "ADD",
];

/// How a calendar time is to be read. A zone name needs a time-zone database, so only UTC
/// times are absolute: the others are shown as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InviteTime {
    /// A UTC instant, in milliseconds since the Unix epoch.
    Utc,
    /// A wall-clock time with no zone or a zone Hotkey does not resolve, counted as if it
    /// were UTC.
    Wall,
    /// A calendar date with no time of day, counted as midnight UTC.
    AllDay,
}

/// The event of a calendar invitation (RFC 5545). Message content: `Debug` names the
/// kind of time only.
#[derive(Clone, PartialEq, Eq)]
pub struct CalendarInvite {
    /// The number of the message part that holds the invitation, which finds its attachment.
    pub part: u32,
    pub summary: String,
    pub location: String,
    pub starts_at: i64,
    pub time: InviteTime,
    pub ends_at: Option<i64>,
    pub reply: Option<InviteReply>,
}

/// What a calendar reply (RFC 5546) needs from an invitation that asks for one. Message
/// content: `Debug` names nothing of it.
#[derive(Clone, PartialEq, Eq)]
pub struct InviteReply {
    pub uid: String,
    pub sequence: u32,
    /// The organizer's mail address, lowercase.
    pub organizer: String,
    /// The invited addresses, lowercase, at most [`MAX_ATTENDEES`].
    pub attendees: Vec<String>,
}

impl fmt::Debug for InviteReply {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("InviteReply")
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for CalendarInvite {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CalendarInvite")
            .field("time", &self.time)
            .finish_non_exhaustive()
    }
}

pub(super) fn invite_of(message: &mail_parser::Message<'_>) -> Option<CalendarInvite> {
    message
        .attachments()
        .filter(is_calendar_part)
        .filter(|part| part.decoded_len() <= MAX_INVITE_BYTES)
        .find_map(|part| parse_invite(part.id(), &String::from_utf8_lossy(&part.decoded())))
}

fn is_calendar_part(part: &MessagePart<'_>) -> bool {
    let by_type = part.content_type().is_some_and(|content_type| {
        let media = format!(
            "{}/{}",
            content_type.ctype(),
            content_type.subtype().unwrap_or_default()
        );
        CALENDAR_TYPES
            .iter()
            .any(|name| media.eq_ignore_ascii_case(name))
    });
    by_type
        || part
            .attachment_name()
            .is_some_and(|name| name.to_ascii_lowercase().ends_with(".ics"))
}

pub(super) fn parse_invite(part: u32, text: &str) -> Option<CalendarInvite> {
    let lines = unfolded(text);
    let method = lines.iter().find_map(|line| property(line, "METHOD"));
    if method.as_ref().is_some_and(|method| {
        REFUSED_METHODS
            .iter()
            .any(|refused| method.value.trim().eq_ignore_ascii_case(refused))
    }) {
        return None;
    }
    let start = lines
        .iter()
        .position(|line| line.eq_ignore_ascii_case("BEGIN:VEVENT"))?;
    let event = direct_properties(&lines[start + 1..]);
    let value_of = |name: &str| event.iter().find_map(|line| property(line, name));
    let (starts_at, time) = parse_time(value_of("DTSTART")?)?;
    let ends_at = value_of("DTEND")
        .and_then(parse_time)
        .filter(|(_, end_time)| *end_time == time)
        .map(|(end, _)| end);
    Some(CalendarInvite {
        part,
        summary: bounded(&unescape(value_of("SUMMARY").map_or("", |v| v.value))),
        location: bounded(&unescape(value_of("LOCATION").map_or("", |v| v.value))),
        starts_at,
        time,
        ends_at,
        reply: reply_of(method.as_ref(), &event),
    })
}

fn direct_properties(lines: &[String]) -> Vec<&String> {
    let mut depth = 0_usize;
    let mut direct = Vec::new();
    for line in lines {
        if line
            .get(..6)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("BEGIN:"))
        {
            depth += 1;
        } else if line
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("END:"))
        {
            if depth == 0 {
                break;
            }
            depth -= 1;
        } else if depth == 0 {
            direct.push(line);
        }
    }
    direct
}

fn reply_of(method: Option<&Property<'_>>, event: &[&String]) -> Option<InviteReply> {
    if !method.is_some_and(|method| method.value.trim().eq_ignore_ascii_case("REQUEST")) {
        return None;
    }
    let properties = |name: &'static str| event.iter().filter_map(move |line| property(line, name));
    if properties("RECURRENCE-ID").next().is_some() {
        return None;
    }
    let uid = properties("UID").next()?.value.trim().to_owned();
    if uid.is_empty()
        || uid.chars().count() > MAX_UID_CHARS
        || uid
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
    {
        return None;
    }
    let organizer = mailto(properties("ORGANIZER").next()?.value)?;
    let sequence = properties("SEQUENCE")
        .next()
        .and_then(|sequence| sequence.value.trim().parse().ok())
        .unwrap_or(0);
    let attendees: Vec<String> = properties("ATTENDEE")
        .filter_map(|attendee| mailto(attendee.value))
        .take(MAX_ATTENDEES)
        .collect();
    Some(InviteReply {
        uid,
        sequence,
        organizer,
        attendees,
    })
}

fn mailto(value: &str) -> Option<String> {
    let value = value.trim();
    let encoded = value
        .get(..7)
        .filter(|scheme| scheme.eq_ignore_ascii_case("mailto:"))
        .map(|_| &value[7..])?;
    let encoded = encoded
        .split_once('?')
        .map_or(encoded, |(address, _)| address);
    let address = percent_decoded(encoded)?.to_ascii_lowercase();
    let (local, domain) = address.split_once('@')?;
    let plain = |part: &str| {
        !part.is_empty()
            && !part.chars().any(|character| {
                character.is_control()
                    || character.is_whitespace()
                    || "<>,;:\\\"@()[]".contains(character)
            })
    };
    (address.chars().count() <= MAX_ADDRESS_CHARS && plain(local) && plain(domain))
        .then_some(address)
}

fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let pair = text.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(pair, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

struct Property<'a> {
    parameters: &'a str,
    value: &'a str,
}

fn unfolded(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(continuation), Some(last)) => last.push_str(continuation),
            _ => lines.push(line.to_owned()),
        }
    }
    lines
}

fn property<'a>(line: &'a str, name: &str) -> Option<Property<'a>> {
    let separator = value_separator(line)?;
    let (head, value) = (&line[..separator], &line[separator + 1..]);
    let (property_name, parameters) = head.split_once(';').unwrap_or((head, ""));
    property_name
        .eq_ignore_ascii_case(name)
        .then_some(Property { parameters, value })
}

fn value_separator(line: &str) -> Option<usize> {
    let mut quoted = false;
    line.char_indices().find_map(|(index, character)| {
        match character {
            '"' => quoted = !quoted,
            ':' if !quoted => return Some(index),
            _ => {}
        }
        None
    })
}

fn unescape(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            text.push(character);
            continue;
        }
        match characters.next() {
            Some('n' | 'N') => text.push(' '),
            Some(other) => text.push(other),
            None => {}
        }
    }
    text
}

fn bounded(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_FIELD_CHARS)
        .collect()
}

fn parse_time(property: Property<'_>) -> Option<(i64, InviteTime)> {
    let value = property.value.trim();
    let all_day = property
        .parameters
        .to_ascii_uppercase()
        .contains("VALUE=DATE")
        && !property
            .parameters
            .to_ascii_uppercase()
            .contains("VALUE=DATE-TIME");
    let (date, time) = match value.split_once('T') {
        Some((date, time)) => (date, Some(time)),
        None => (value, None),
    };
    if !date.is_ascii() || time.is_some_and(|clock| !clock.is_ascii()) {
        return None;
    }
    let day = days_since_epoch(date)?;
    match time {
        None if all_day || date.len() == 8 => {
            Some((day * MILLISECONDS_PER_DAY, InviteTime::AllDay))
        }
        None => None,
        Some(time) => {
            let (clock, utc) = time
                .strip_suffix(['Z', 'z'])
                .map_or((time, false), |c| (c, true));
            let seconds = clock_seconds(clock)?;
            let at = day * MILLISECONDS_PER_DAY + seconds * 1000;
            Some((
                at,
                if utc {
                    InviteTime::Utc
                } else {
                    InviteTime::Wall
                },
            ))
        }
    }
}

fn digits(text: &str) -> Option<i64> {
    (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

fn clock_seconds(clock: &str) -> Option<i64> {
    if clock.len() != 6 {
        return None;
    }
    let (hour, minute, second) = (
        digits(&clock[0..2])?,
        digits(&clock[2..4])?,
        digits(&clock[4..6])?,
    );
    (hour < 24 && minute < 60 && second < 61).then_some(hour * 3600 + minute * 60 + second.min(59))
}

fn days_since_epoch(date: &str) -> Option<i64> {
    if date.len() != 8 {
        return None;
    }
    let (year, month, day) = (
        digits(&date[0..4])?,
        digits(&date[4..6])?,
        digits(&date[6..8])?,
    );
    let longest = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => return None,
    };
    if !(1970..=2200).contains(&year) || !(1..=longest).contains(&day) {
        return None;
    }
    let shifted_year = if month <= 2 { year - 1 } else { year };
    let era = shifted_year.div_euclid(400);
    let year_of_era = shifted_year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era - 719_468)
}

#[cfg(test)]
mod tests {
    use super::{InviteTime, parse_invite};

    const BASE: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\n";
    const END: &str = "END:VEVENT\r\nEND:VCALENDAR\r\n";

    fn invite(body: &str) -> Option<super::CalendarInvite> {
        parse_invite(3, &format!("{BASE}{body}{END}"))
    }

    #[test]
    fn a_utc_event_is_an_absolute_instant_with_its_title_and_place() {
        let event = invite(
            "SUMMARY:Team sync\\, weekly\r\nLOCATION:Room 4\r\nDTSTART:20261203T150000Z\r\nDTEND:20261203T153000Z\r\n",
        )
        .expect("an event");

        assert_eq!(event.part, 3);
        assert_eq!(event.summary, "Team sync, weekly");
        assert_eq!(event.location, "Room 4");
        assert_eq!(event.time, InviteTime::Utc);
        assert_eq!(event.starts_at, 1_796_310_000_000);
        assert_eq!(event.ends_at, Some(1_796_311_800_000));
    }

    #[test]
    fn a_zoned_or_floating_time_is_kept_as_written_and_a_date_is_all_day() {
        let zoned = invite("SUMMARY:Lunch\r\nDTSTART;TZID=Europe/Madrid:20261203T130000\r\n")
            .expect("an event");
        assert_eq!(zoned.time, InviteTime::Wall);
        assert_eq!(zoned.starts_at, 1_796_302_800_000);

        let all_day =
            invite("SUMMARY:Holiday\r\nDTSTART;VALUE=DATE:20261225\r\n").expect("an event");
        assert_eq!(all_day.time, InviteTime::AllDay);
        assert_eq!(all_day.starts_at, 1_798_156_800_000);
        assert_eq!(all_day.ends_at, None);
    }

    #[test]
    fn folded_lines_are_joined_and_an_end_of_another_kind_is_dropped() {
        let event = invite(
            "SUMMARY:A very long\r\n  title\r\nDTSTART:20261203T150000Z\r\nDTEND;VALUE=DATE:20261204\r\n",
        )
        .expect("an event");

        assert_eq!(event.summary, "A very long title");
        assert_eq!(event.ends_at, None);
    }

    #[test]
    fn a_cancellation_a_reply_or_an_unreadable_event_offers_nothing() {
        for method in ["CANCEL", "REPLY", "COUNTER", "cancel"] {
            let text = format!(
                "BEGIN:VCALENDAR\r\nMETHOD:{method}\r\nBEGIN:VEVENT\r\nDTSTART:20261203T150000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
            );
            assert!(parse_invite(1, &text).is_none(), "{method}");
        }
        for body in [
            "SUMMARY:No start\r\n",
            "DTSTART:20261303T150000Z\r\n",
            "DTSTART:20260230T150000Z\r\n",
            "DTSTART:20261203T250000Z\r\n",
            "DTSTART:soon\r\n",
            "DTSTART:123😀5T150000Z\r\n",
            "DTSTART:20261203T1😀2\r\n",
            "DTSTART:19600101T000000Z\r\n",
        ] {
            assert!(invite(body).is_none(), "{body}");
        }
        assert!(parse_invite(1, "not a calendar").is_none());
    }

    #[test]
    fn only_the_events_own_properties_count_and_a_quoted_colon_does_not_split_a_property() {
        let event = invite(
            "BEGIN:VALARM\r\nSUMMARY:Reminder text\r\nEND:VALARM\r\nDTSTART;X-NOTE=\"a:b\":20261203T150000Z\r\nLOCATION;ALTREP=\"https://example.com/room\":Room 4\r\n",
        )
        .expect("an event");

        assert_eq!(event.summary, "");
        assert_eq!(event.location, "Room 4");
        assert_eq!(event.time, InviteTime::Utc);
    }

    #[test]
    fn a_request_names_who_to_reply_to_and_who_is_invited() {
        let event = invite(
            "UID:abc-123@example.com\r\nSEQUENCE:2\r\nORGANIZER;CN=Ana:mailto:Ana@Example.com\r\nATTENDEE;PARTSTAT=NEEDS-ACTION;RSVP=TRUE:mailto:Me@Example.com\r\nATTENDEE:mailto:bob@example.com\r\nDTSTART:20261203T150000Z\r\n",
        )
        .expect("an event");

        let reply = event.reply.expect("a reply");
        assert_eq!(reply.uid, "abc-123@example.com");
        assert_eq!(reply.sequence, 2);
        assert_eq!(reply.organizer, "ana@example.com");
        assert_eq!(reply.attendees, ["me@example.com", "bob@example.com"]);
    }

    #[test]
    fn an_encoded_address_matches_and_an_alarm_recipient_is_not_an_attendee() {
        let event = invite(
            "UID:u1\r\nORGANIZER:mailto:ana@example.com\r\nATTENDEE:mailto:me%2Bcalendar@Example.com\r\nBEGIN:VALARM\r\nATTENDEE:mailto:alarm@example.com\r\nEND:VALARM\r\nDTSTART:20261203T150000Z\r\n",
        )
        .expect("an event");

        assert_eq!(
            event.reply.expect("a reply").attendees,
            ["me+calendar@example.com"]
        );
        let with_fields = invite(
            "UID:u1\r\nORGANIZER:mailto:ana@example.com?subject=Hi\r\nATTENDEE:mailto:me@example.com?subject=RSVP\r\nDTSTART:20261203T150000Z\r\n",
        )
        .expect("an event")
        .reply
        .expect("a reply");
        assert_eq!(with_fields.organizer, "ana@example.com");
        assert_eq!(with_fields.attendees, ["me@example.com"]);
        for bad in ["a%0Ab@example.com", "a%zz@example.com", "a%2@example.com"] {
            let body = format!("UID:u1\r\nORGANIZER:mailto:{bad}\r\nDTSTART:20261203T150000Z\r\n");
            assert!(invite(&body).expect("an event").reply.is_none(), "{bad}");
        }
    }

    #[test]
    fn nothing_to_reply_to_without_a_request_an_organizer_a_uid_or_with_a_recurrence() {
        let full = "UID:u1\r\nORGANIZER:mailto:ana@example.com\r\nDTSTART:20261203T150000Z\r\n";
        assert!(invite(full).expect("an event").reply.is_some());
        let published = format!("BEGIN:VCALENDAR\r\nMETHOD:PUBLISH\r\nBEGIN:VEVENT\r\n{full}{END}");
        assert!(
            parse_invite(1, &published)
                .expect("an event")
                .reply
                .is_none()
        );
        let unmarked = format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n{full}{END}");
        assert!(
            parse_invite(1, &unmarked)
                .expect("an event")
                .reply
                .is_none()
        );
        for body in [
            "ORGANIZER:mailto:ana@example.com\r\nDTSTART:20261203T150000Z\r\n",
            "UID:u1\r\nDTSTART:20261203T150000Z\r\n",
            "UID:u1\r\nORGANIZER:https://example.com\r\nDTSTART:20261203T150000Z\r\n",
            "UID:u1\r\nORGANIZER:mailto:a b@example.com\r\nDTSTART:20261203T150000Z\r\n",
            "UID:u1\r\nORGANIZER:mailto:ana@example.com\r\nRECURRENCE-ID:20261203T150000Z\r\nDTSTART:20261203T150000Z\r\n",
        ] {
            assert!(invite(body).expect("an event").reply.is_none(), "{body}");
        }
    }

    #[test]
    fn debug_never_shows_the_event() {
        let event =
            invite("SUMMARY:Secret plan\r\nDTSTART:20261203T150000Z\r\n").expect("an event");
        assert!(!format!("{event:?}").contains("Secret"));
    }
}
