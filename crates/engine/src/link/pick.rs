use super::ThreadLink;
use super::anchors::Anchor;
use crate::signals::is_meeting_link;

const MAX_ACTION_LABEL_CHARS: usize = 120;
const MAX_LABEL_CHARS: usize = 80;

const BOILERPLATE_WORDS: [&str; 12] = [
    "unsubscribe",
    "preferences",
    "privacy",
    "terms",
    "view in browser",
    "view in your browser",
    "view online",
    "view this email",
    "opt out",
    "help center",
    "darse de baja",
    "privacidad",
];

const BOILERPLATE_ADDRESS_PARTS: [&str; 5] =
    ["unsubscribe", "preferences", "privacy", "optout", "opt-out"];

const ACTION_WORDS: [&str; 23] = [
    "verify",
    "confirm",
    "sign in",
    "log in",
    "login",
    "activate",
    "reset",
    "accept",
    "view",
    "open",
    "review",
    "pay",
    "download",
    "track",
    "get started",
    "magic link",
    "verificar",
    "confirmar",
    "iniciar sesión",
    "activar",
    "restablecer",
    "aceptar",
    "ver",
];

pub(super) fn clear_link(anchors: Vec<Anchor>) -> Option<ThreadLink> {
    let mut candidates: Vec<(Anchor, bool)> = Vec::new();
    for anchor in anchors {
        if is_boilerplate(&anchor) || is_meeting_link(&anchor.url) {
            continue;
        }
        let action = is_action(&anchor.label);
        match candidates
            .iter_mut()
            .find(|(known, _)| known.url == anchor.url)
        {
            Some(known) => {
                if (action && !known.1) || known.0.label.is_empty() {
                    *known = (anchor, action);
                }
            }
            None => candidates.push((anchor, action)),
        }
    }
    let actions = candidates.iter().filter(|(_, action)| *action).count();
    let chosen = if actions == 1 {
        candidates.into_iter().find(|(_, action)| *action)
    } else if candidates.len() == 1 {
        candidates.pop()
    } else {
        None
    };
    chosen.map(|(anchor, _)| ThreadLink {
        label: (!anchor.label.is_empty() && !anchor.label.contains("://"))
            .then(|| anchor.label.chars().take(MAX_LABEL_CHARS).collect()),
        url: anchor.url,
    })
}

fn is_boilerplate(anchor: &Anchor) -> bool {
    let label = spaced(&anchor.label);
    let url = anchor.url.to_ascii_lowercase();
    BOILERPLATE_WORDS
        .iter()
        .any(|words| has_words(&label, words))
        || BOILERPLATE_ADDRESS_PARTS
            .iter()
            .any(|part| url.contains(part))
}

fn is_action(label: &str) -> bool {
    if label.chars().count() > MAX_ACTION_LABEL_CHARS {
        return false;
    }
    let label = spaced(label);
    ACTION_WORDS.iter().any(|words| has_words(&label, words))
}

fn spaced(label: &str) -> String {
    let words: Vec<String> = label
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    format!(" {} ", words.join(" "))
}

fn has_words(spaced: &str, words: &str) -> bool {
    spaced.contains(&format!(" {words} "))
}

#[cfg(test)]
mod tests {
    use super::super::anchors::Anchor;
    use super::clear_link;

    fn chosen(anchors: &[(&str, &str)]) -> Option<String> {
        clear_link(
            anchors
                .iter()
                .map(|(url, label)| Anchor {
                    url: (*url).to_owned(),
                    label: (*label).to_owned(),
                })
                .collect(),
        )
        .map(|link| link.url)
    }

    const A: &str = "https://example.com/a";
    const B: &str = "https://example.com/b";

    #[test]
    fn the_only_link_is_clear_whatever_it_says() {
        assert_eq!(chosen(&[(A, "here")]).as_deref(), Some(A));
        assert_eq!(chosen(&[(A, ""), (A, "here")]).as_deref(), Some(A));
    }

    #[test]
    fn one_action_among_several_links_is_clear() {
        assert_eq!(
            chosen(&[(A, "Our blog"), (B, "Verify your email")]).as_deref(),
            Some(B)
        );
    }

    #[test]
    fn two_actions_or_several_plain_links_are_not_clear() {
        assert_eq!(chosen(&[(A, "View order"), (B, "Track parcel")]), None);
        assert_eq!(chosen(&[(A, "Blog"), (B, "Docs")]), None);
        assert_eq!(chosen(&[]), None);
    }

    #[test]
    fn action_words_match_whole_words_only() {
        assert_eq!(chosen(&[(A, "Payment overview"), (B, "Docs")]), None);
    }

    #[test]
    fn footer_subscription_and_meeting_links_never_count() {
        for anchor in [
            (A, "Unsubscribe"),
            (A, "View in browser"),
            (A, "Privacy policy"),
            ("https://example.com/unsubscribe?u=1", "here"),
            ("https://meet.google.com/abc-defg-hij", "Join"),
        ] {
            assert_eq!(chosen(&[anchor]), None, "{}", anchor.1);
            assert_eq!(chosen(&[anchor, (B, "here")]).as_deref(), Some(B));
        }
    }
}
