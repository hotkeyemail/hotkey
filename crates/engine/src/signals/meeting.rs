use super::{MAX_SIGNALS, Signal, SignalKind};

const MAX_LINK_BYTES: usize = 2048;
const CONFIDENCE: u8 = 90;
const SCHEME: &str = "https://";
const LINK_END: [char; 8] = ['<', '>', '"', '\'', ')', ']', '}', '\\'];
const LEADING_PUNCTUATION: [char; 5] = ['(', '<', '[', '{', '"'];
const TRAILING_PUNCTUATION: [char; 6] = ['.', ',', ';', ':', '!', '?'];

#[derive(Clone, Copy)]
enum Provider {
    Zoom,
    GoogleMeet,
    MicrosoftTeams,
    Webex,
}

impl Provider {
    fn name(self) -> &'static str {
        match self {
            Self::Zoom => "Zoom",
            Self::GoogleMeet => "Google Meet",
            Self::MicrosoftTeams => "Microsoft Teams",
            Self::Webex => "Webex",
        }
    }
}

pub(super) fn meeting_links(text: &str) -> Vec<Signal> {
    let lowered = text.to_ascii_lowercase();
    let mut found: Vec<Signal> = Vec::new();
    let mut from = 0;
    while let Some(offset) = lowered[from..].find(SCHEME) {
        let start = from + offset;
        let end = link_end(text, start);
        from = end.max(start + SCHEME.len());
        if !starts_its_word(text, start) {
            continue;
        }
        let link = text[start..end].trim_end_matches(TRAILING_PUNCTUATION);
        let Some((provider, host)) = recognize(link) else {
            continue;
        };
        if found.iter().any(|signal| signal.value == link) {
            continue;
        }
        found.push(Signal {
            kind: SignalKind::MeetingLink,
            value: link.to_owned(),
            evidence: format!("{} · {host}", provider.name()),
            confidence: CONFIDENCE,
        });
        if found.len() == MAX_SIGNALS {
            break;
        }
    }
    found
}

fn starts_its_word(text: &str, start: usize) -> bool {
    let before = &text[..start];
    let word = before.rfind(char::is_whitespace).map_or(before, |gap| {
        &before[gap + before[gap..].chars().next().map_or(1, char::len_utf8)..]
    });
    word.chars()
        .all(|character| LEADING_PUNCTUATION.contains(&character))
}

fn link_end(text: &str, start: usize) -> usize {
    text[start..]
        .find(|character: char| {
            character.is_whitespace() || character.is_control() || LINK_END.contains(&character)
        })
        .map_or(text.len(), |length| start + length)
}

fn recognize(link: &str) -> Option<(Provider, String)> {
    if link.len() > MAX_LINK_BYTES {
        return None;
    }
    let rest = link.get(SCHEME.len()..)?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, remainder) = rest.split_at(authority_end);
    if authority.contains(['@', ':']) {
        return None;
    }
    let host = authority.to_ascii_lowercase();
    let path = remainder
        .split(['?', '#'])
        .next()
        .filter(|path| !path.is_empty())?;
    if path.split('/').any(is_dot_segment) {
        return None;
    }
    let provider = provider_of(&host, path)?;
    Some((provider, host))
}

fn provider_of(host: &str, path: &str) -> Option<Provider> {
    if is_host_of(host, "zoom.us") && zoom_path(path) {
        Some(Provider::Zoom)
    } else if host == "meet.google.com" && meet_path(path) {
        Some(Provider::GoogleMeet)
    } else if teams_path(host, path) {
        Some(Provider::MicrosoftTeams)
    } else if is_host_of(host, "webex.com") && webex_path(path) {
        Some(Provider::Webex)
    } else {
        None
    }
}

fn is_host_of(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.') && prefix.len() > 1)
}

fn has_content_after<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    path.strip_prefix(prefix).filter(|rest| !rest.is_empty())
}

fn zoom_path(path: &str) -> bool {
    let digits_after = |prefix: &str| {
        has_content_after(path, prefix).is_some_and(|id| {
            (8..=12).contains(&id.len()) && id.chars().all(|c| c.is_ascii_digit())
        })
    };
    digits_after("/j/")
        || digits_after("/wc/join/")
        || has_content_after(path, "/my/").is_some_and(|name| !name.contains('/'))
}

fn meet_path(path: &str) -> bool {
    let Some(code) = path.strip_prefix('/') else {
        return false;
    };
    let parts: Vec<&str> = code.split('-').collect();
    matches!(parts.as_slice(), [a, b, c] if [(a, 3), (b, 4), (c, 3)]
        .iter()
        .all(|(part, length)| part.len() == *length && part.chars().all(|ch| ch.is_ascii_lowercase())))
}

fn teams_path(host: &str, path: &str) -> bool {
    match host {
        "teams.microsoft.com" => {
            has_content_after(path, "/l/meetup-join/").is_some()
                || has_content_after(path, "/meet/").is_some()
        }
        "teams.live.com" => has_content_after(path, "/meet/").is_some(),
        _ => false,
    }
}

fn webex_path(path: &str) -> bool {
    has_content_after(path, "/meet/").is_some()
        || has_content_after(path, "/join/").is_some()
        || path.ends_with("/j.php")
}

fn is_dot_segment(segment: &str) -> bool {
    matches!(
        segment.to_ascii_lowercase().as_str(),
        "." | ".." | "%2e" | "%2e%2e" | ".%2e" | "%2e."
    )
}
