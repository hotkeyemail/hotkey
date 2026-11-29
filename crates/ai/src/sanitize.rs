const THINK_OPEN: &str = "<think>";
const THINK_CLOSE: &str = "</think>";

pub(crate) fn extract_json(raw: &str) -> Option<&str> {
    let answer = strip_reasoning(raw)?;
    let answer = answer.trim();
    let answer = strip_fence(answer);
    (!answer.is_empty()).then_some(answer)
}

fn strip_reasoning(raw: &str) -> Option<&str> {
    let Some(inside) = raw.trim_start().strip_prefix(THINK_OPEN) else {
        return Some(raw);
    };
    let close = inside.find(THINK_CLOSE)?;
    Some(&inside[close + THINK_CLOSE.len()..])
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
    fn only_a_leading_reasoning_block_is_removed() {
        let raw = "hello <think>x</think>{\"a\":1}";
        assert_eq!(extract_json(raw), Some(raw));
    }

    #[test]
    fn reasoning_markers_inside_json_strings_are_kept() {
        assert_eq!(
            extract_json(r#"{"text":"<think>"}"#),
            Some(r#"{"text":"<think>"}"#)
        );
        assert_eq!(
            extract_json("<think>why</think>{\"text\":\"</think>\"}"),
            Some("{\"text\":\"</think>\"}")
        );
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
