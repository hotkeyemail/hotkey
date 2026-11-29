use super::{Signal, SignalKind};

const CONFIDENCE: u8 = 40;
const CUE_REACH: usize = 3;
const MIN_YEAR: u16 = 2000;
const MAX_YEAR: u16 = 2099;
const CUES: [&str; 31] = [
    "on",
    "by",
    "before",
    "until",
    "till",
    "due",
    "deadline",
    "expires",
    "expiring",
    "ends",
    "starts",
    "scheduled",
    "meeting",
    "call",
    "appointment",
    "event",
    "webinar",
    "reminder",
    "date",
    "el",
    "para",
    "antes",
    "hasta",
    "vence",
    "caduca",
    "reunión",
    "reunion",
    "cita",
    "plazo",
    "fecha",
    "evento",
];
const MONTHS: [(&str, u8); 31] = [
    ("january", 1),
    ("jan", 1),
    ("february", 2),
    ("feb", 2),
    ("march", 3),
    ("mar", 3),
    ("april", 4),
    ("apr", 4),
    ("may", 5),
    ("june", 6),
    ("jun", 6),
    ("july", 7),
    ("jul", 7),
    ("august", 8),
    ("aug", 8),
    ("september", 9),
    ("sept", 9),
    ("sep", 9),
    ("october", 10),
    ("oct", 10),
    ("november", 11),
    ("nov", 11),
    ("december", 12),
    ("dec", 12),
    ("enero", 1),
    ("febrero", 2),
    ("marzo", 3),
    ("abril", 4),
    ("mayo", 5),
    ("junio", 6),
    ("julio", 7),
];
const SPANISH_LATE_MONTHS: [(&str, u8); 8] = [
    ("agosto", 8),
    ("septiembre", 9),
    ("setiembre", 9),
    ("octubre", 10),
    ("noviembre", 11),
    ("diciembre", 12),
    ("ene", 1),
    ("dic", 12),
];
const CONNECTORS: [&str; 2] = ["of", "de"];

struct Token<'a> {
    start: usize,
    end: usize,
    lower: String,
    text: &'a str,
}

struct Mention {
    start: usize,
    end: usize,
    year: Option<u16>,
    month: u8,
    day: u8,
}

pub(super) fn dates(text: &str) -> Vec<Signal> {
    let tokens = tokenize(text);
    let mut found: Vec<Signal> = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let Some((mention, next)) = mention_at(text, &tokens, index) else {
            index += 1;
            continue;
        };
        index = next;
        let Some(cue) = cue_before(&tokens, first_token_of(&tokens, &mention)) else {
            continue;
        };
        let value = value_of(&mention);
        if found.iter().any(|signal| signal.value == value) {
            continue;
        }
        found.push(Signal {
            kind: SignalKind::Date,
            value,
            evidence: text[tokens[cue].start..mention.end]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            confidence: CONFIDENCE,
        });
    }
    found
}

fn value_of(mention: &Mention) -> String {
    match mention.year {
        Some(year) => format!("{year:04}-{:02}-{:02}", mention.month, mention.day),
        None => format!("--{:02}-{:02}", mention.month, mention.day),
    }
}

fn tokenize(text: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut start = None;
    for (index, character) in text.char_indices() {
        let inside = character.is_alphanumeric() || character == '-';
        match (inside, start) {
            (true, None) => start = Some(index),
            (false, Some(begin)) => {
                push_token(text, begin, index, &mut tokens);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(begin) = start {
        push_token(text, begin, text.len(), &mut tokens);
    }
    tokens
}

fn push_token<'a>(text: &'a str, start: usize, end: usize, tokens: &mut Vec<Token<'a>>) {
    let word = &text[start..end];
    let trimmed = word.trim_matches('-');
    if trimmed.is_empty() {
        return;
    }
    let offset = word.len() - word.trim_start_matches('-').len();
    tokens.push(Token {
        start: start + offset,
        end: start + offset + trimmed.len(),
        lower: trimmed.to_lowercase(),
        text: &text[start + offset..start + offset + trimmed.len()],
    });
}

fn first_token_of(tokens: &[Token<'_>], mention: &Mention) -> usize {
    tokens
        .iter()
        .position(|token| token.start == mention.start)
        .unwrap_or(0)
}

fn cue_before(tokens: &[Token<'_>], first: usize) -> Option<usize> {
    let from = first.saturating_sub(CUE_REACH);
    (from..first)
        .rev()
        .find(|&position| CUES.contains(&tokens[position].lower.as_str()))
}

fn mention_at(text: &str, tokens: &[Token<'_>], index: usize) -> Option<(Mention, usize)> {
    iso_at(text, tokens, index)
        .or_else(|| day_first_at(text, tokens, index))
        .or_else(|| month_first_at(text, tokens, index))
}

fn iso_at(text: &str, tokens: &[Token<'_>], index: usize) -> Option<(Mention, usize)> {
    let token = &tokens[index];
    let mut parts = token.text.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return None;
    }
    let year: u16 = year.parse().ok()?;
    let (month, day): (u8, u8) = (month.parse().ok()?, day.parse().ok()?);
    if !(MIN_YEAR..=MAX_YEAR).contains(&year)
        || !is_real_day(Some(year), month, day)
        || is_joined(text, token)
    {
        return None;
    }
    Some((
        Mention {
            start: token.start,
            end: token.end,
            year: Some(year),
            month,
            day,
        },
        index + 1,
    ))
}

fn month_first_at(text: &str, tokens: &[Token<'_>], index: usize) -> Option<(Mention, usize)> {
    let month = month_of(&tokens[index].lower)?;
    let day_token = tokens.get(index + 1)?;
    let day = day_of(text, day_token)?;
    let (year, next) = year_at(text, tokens, index + 2)?;
    is_real_day(year, month, day).then_some((
        Mention {
            start: tokens[index].start,
            end: year.map_or(day_token.end, |_| tokens[next - 1].end),
            year,
            month,
            day,
        },
        next,
    ))
}

fn day_first_at(text: &str, tokens: &[Token<'_>], index: usize) -> Option<(Mention, usize)> {
    let day = day_of(text, &tokens[index])?;
    let mut position = index + 1;
    if tokens
        .get(position)
        .is_some_and(|token| CONNECTORS.contains(&token.lower.as_str()))
    {
        position += 1;
    }
    let month_token = tokens.get(position)?;
    let month = month_of(&month_token.lower)?;
    let (year, next) = year_at(text, tokens, position + 1)?;
    is_real_day(year, month, day).then_some((
        Mention {
            start: tokens[index].start,
            end: year.map_or(month_token.end, |_| tokens[next - 1].end),
            year,
            month,
            day,
        },
        next,
    ))
}

fn year_at(text: &str, tokens: &[Token<'_>], index: usize) -> Option<(Option<u16>, usize)> {
    let connected = tokens.get(index).is_some_and(|token| token.lower == "de");
    let position = if connected { index + 1 } else { index };
    let Some(token) = tokens
        .get(position)
        .filter(|token| token.text.len() == 4 && !is_joined(text, token))
    else {
        return Some((None, index));
    };
    match token.text.parse::<u16>() {
        Ok(year) if (MIN_YEAR..=MAX_YEAR).contains(&year) => Some((Some(year), position + 1)),
        Ok(_) => None,
        Err(_) => Some((None, index)),
    }
}

fn month_of(word: &str) -> Option<u8> {
    MONTHS
        .iter()
        .chain(SPANISH_LATE_MONTHS.iter())
        .find_map(|(name, number)| (*name == word).then_some(*number))
}

fn day_of(text: &str, token: &Token<'_>) -> Option<u8> {
    if is_joined(text, token) {
        return None;
    }
    let digits = token
        .lower
        .trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let suffix = &token.lower[digits.len()..];
    if !matches!(suffix, "" | "st" | "nd" | "rd" | "th") || digits.len() > 2 {
        return None;
    }
    digits.parse().ok().filter(|day| (1..=31).contains(day))
}

fn is_joined(text: &str, token: &Token<'_>) -> bool {
    let before = text[..token.start].chars().next_back();
    let after = text[token.end..].chars().next();
    matches!(before, Some(':' | '/' | '.' | '$' | '#' | '@'))
        || matches!(after, Some(':' | '/' | '%'))
        || (after == Some('.') && text[token.end + 1..].starts_with(|c: char| c.is_ascii_digit()))
}

fn is_real_day(year: Option<u16>, month: u8, day: u8) -> bool {
    let longest = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => match year {
            Some(year) if !is_leap(year) => 28,
            _ => 29,
        },
        _ => return false,
    };
    (1..=longest).contains(&day)
}

fn is_leap(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}
