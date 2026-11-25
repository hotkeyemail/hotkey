use super::{Signal, SignalKind};

const MIN_DIGITS: usize = 4;
const MAX_DIGITS: usize = 8;
const EVIDENCE_RADIUS: usize = 40;
const NEAR_TOKENS: usize = 8;
const AFTER_TOKENS: usize = 4;
const IMMEDIATE_CONFIDENCE: u8 = 90;
const TRAILING_CONFIDENCE: u8 = 85;
const NEAR_CONFIDENCE: u8 = 65;
const NEAR_MIN_DIGITS: usize = 6;
const KEYWORDS: [&str; 10] = [
    "code", "otp", "passcode", "pin", "código", "codigo", "clave", "codi", "codice", "kode",
];
const QUALIFIERS: [&str; 23] = [
    "postal",
    "zip",
    "area",
    "country",
    "promo",
    "promotional",
    "discount",
    "coupon",
    "voucher",
    "tracking",
    "order",
    "color",
    "colour",
    "hex",
    "source",
    "error",
    "descuento",
    "promocional",
    "cupón",
    "cupon",
    "pedido",
    "seguimiento",
    "país",
];
const CONNECTORS: [&str; 15] = [
    "de", "del", "of", "for", "para", "the", "a", "an", "la", "el", "your", "tu", "su", "our", "my",
];
const LINKING_VERBS: [&str; 10] = [
    "is", "was", "es", "fue", "és", "è", "est", "ist", "era", "sera",
];

pub(super) fn verification_codes(text: &str) -> Vec<Signal> {
    let mut found: Vec<Signal> = Vec::new();
    for (start, end) in digit_runs(text) {
        let digits = end - start;
        if !(MIN_DIGITS..=MAX_DIGITS).contains(&digits) || !stands_alone(text, start, end) {
            continue;
        }
        let Some(confidence) = confidence_of(text, start, end, digits) else {
            continue;
        };
        let value = &text[start..end];
        match found.iter_mut().find(|signal| signal.value == value) {
            Some(existing) => existing.confidence = existing.confidence.max(confidence),
            None => found.push(Signal {
                kind: SignalKind::VerificationCode,
                value: value.to_owned(),
                evidence: evidence_around(text, start, end),
                confidence,
            }),
        }
    }
    found
}

fn digit_runs(text: &str) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut start = None;
    for (index, character) in text.char_indices() {
        match (character.is_ascii_digit(), start) {
            (true, None) => start = Some(index),
            (false, Some(begin)) => {
                runs.push((begin, index));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(begin) = start {
        runs.push((begin, text.len()));
    }
    runs
}

fn stands_alone(text: &str, start: usize, end: usize) -> bool {
    let mut before = text[..start].chars().rev();
    let mut after = text[end..].chars();
    let previous = before.next();
    let next = after.next();
    let joined_before = match previous {
        Some(character) if character.is_alphanumeric() => true,
        Some('$' | '€' | '£' | '+' | '#' | '_' | '@') => true,
        Some('.' | ',' | '-' | '/') => before.next().is_some_and(|c| c.is_ascii_digit()),
        _ => false,
    };
    let joined_after = match next {
        Some(character) if character.is_alphanumeric() => true,
        Some('%' | '_' | '@') => true,
        Some('.' | ',' | '-' | '/') => after.next().is_some_and(|c| c.is_ascii_digit()),
        _ => false,
    };
    !joined_before && !joined_after
}

fn words(text: &str) -> impl DoubleEndedIterator<Item = String> + '_ {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

fn is_keyword(word: &str) -> bool {
    KEYWORDS.contains(&word)
}

fn is_qualifier(word: &str) -> bool {
    QUALIFIERS.contains(&word)
}

fn is_qualified(closer: &[String], farther: Option<&String>) -> bool {
    farther.is_some_and(|word| is_qualifier(word)) || phrase_continues_to_qualifier(closer)
}

fn phrase_continues_to_qualifier(closer: &[String]) -> bool {
    for word in closer.iter().rev() {
        if is_qualifier(word) {
            return true;
        }
        if !CONNECTORS.contains(&word.as_str()) {
            return false;
        }
    }
    false
}

fn confidence_of(text: &str, start: usize, end: usize, digits: usize) -> Option<u8> {
    let window_start = text[..start].floor_char_boundary(start.saturating_sub(120));
    let before: Vec<String> = words(&text[window_start..start])
        .rev()
        .take(NEAR_TOKENS)
        .collect();
    let keyword_at = before.iter().enumerate().find_map(|(position, word)| {
        (is_keyword(word) && !is_qualified(&before[..position], before.get(position + 1)))
            .then_some(position)
    });
    if keyword_at.is_some_and(|position| position < 2) {
        return Some(IMMEDIATE_CONFIDENCE);
    }
    let window_end = end + text[end..].floor_char_boundary(120.min(text.len() - end));
    let after: Vec<String> = words(&text[end..window_end])
        .take(AFTER_TOKENS + 1)
        .collect();
    if let Some((verb, named)) = after.split_first()
        && LINKING_VERBS.contains(&verb.as_str())
        && named.iter().enumerate().any(|(position, word)| {
            is_keyword(word) && !is_qualified(&named[..position], named.get(position + 1))
        })
    {
        return Some(TRAILING_CONFIDENCE);
    }
    (digits >= NEAR_MIN_DIGITS && keyword_at.is_some()).then_some(NEAR_CONFIDENCE)
}

fn evidence_around(text: &str, start: usize, end: usize) -> String {
    let mut from = text[..start].floor_char_boundary(start.saturating_sub(EVIDENCE_RADIUS));
    let mut to = end + text[end..].floor_char_boundary(EVIDENCE_RADIUS.min(text.len() - end));
    if cuts_a_word(text, from)
        && let Some(gap) = text[from..start].find(char::is_whitespace)
    {
        from += gap;
    }
    if cuts_a_word(text, to)
        && let Some(gap) = text[end..to].rfind(char::is_whitespace)
    {
        to = end + gap;
    }
    text[from..to]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn cuts_a_word(text: &str, at: usize) -> bool {
    text[..at]
        .chars()
        .next_back()
        .is_some_and(char::is_alphanumeric)
        && text[at..].chars().next().is_some_and(char::is_alphanumeric)
}
