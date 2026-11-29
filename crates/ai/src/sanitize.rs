const THINK_OPEN: &str = "<think>";
const THINK_CLOSE: &str = "</think>";

pub(crate) fn extract_json(raw: &str) -> Option<&str> {
    let answer = strip_reasoning(raw)?;
    let answer = answer.trim();
    let answer = strip_fence(answer);
    (!answer.is_empty()).then_some(answer)
}

fn strip_reasoning(raw: &str) -> Option<&str> {
    let Some(open) = raw.find(THINK_OPEN) else {
        return Some(raw);
    };
    let close = raw.rfind(THINK_CLOSE)?;
    if close < open {
        return None;
    }
    let before = raw[..open].trim();
    let after = &raw[close + THINK_CLOSE.len()..];
    if before.is_empty() { Some(after) } else { None }
}

fn strip_fence(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("```") else {
        return text;
    };
    let Some(body) = rest.strip_suffix("```") else {
        return text;
    };
    let body = body.strip_prefix("json").unwrap_or(body);
    body.trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_json_passes_through() {
        assert_eq!(extract_json(r#" {"a":1} "#), Some(r#"{"a":1}"#));
    }

    #[test]
    fn reasoning_block_is_removed() {
        let raw = "<think>maybe a link\nor not</think>\n{\"a\":1}";
        assert_eq!(extract_json(raw), Some("{\"a\":1}"));
    }

    #[test]
    fn unterminated_reasoning_is_rejected() {
        assert_eq!(extract_json("<think>still going {\"a\":1}"), None);
    }

    #[test]
    fn text_before_reasoning_is_rejected() {
        assert_eq!(extract_json("hello <think>x</think>{\"a\":1}"), None);
    }

    #[test]
    fn json_fence_is_removed() {
        assert_eq!(extract_json("```json\n{\"a\":1}\n```"), Some("{\"a\":1}"));
        assert_eq!(extract_json("```\n{\"a\":1}\n```"), Some("{\"a\":1}"));
    }

    #[test]
    fn empty_answer_is_rejected() {
        assert_eq!(extract_json("<think>x</think>   "), None);
        assert_eq!(extract_json(""), None);
    }
}
