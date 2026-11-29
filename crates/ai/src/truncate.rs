const CHARS_PER_TOKEN: usize = 3;
const ANSWER_RESERVE_TOKENS: usize = 256;

pub(crate) fn input_budget_chars(
    context_tokens: usize,
    instructions: &str,
    schema_text: &str,
) -> usize {
    let fixed = instructions.chars().count() + schema_text.chars().count();
    let total = context_tokens
        .saturating_sub(ANSWER_RESERVE_TOKENS)
        .saturating_mul(CHARS_PER_TOKEN);
    total.saturating_sub(fixed)
}

pub(crate) fn fit(text: &str, budget_chars: usize) -> &str {
    match text.char_indices().nth(budget_chars) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_is_kept() {
        assert_eq!(fit("hello", 10), "hello");
    }

    #[test]
    fn long_text_is_cut_on_a_character_boundary() {
        assert_eq!(fit("añbcd", 2), "añ");
    }

    #[test]
    fn budget_never_underflows() {
        assert_eq!(input_budget_chars(100, "x", "y"), 0);
        assert_eq!(input_budget_chars(0, "x", "y"), 0);
    }

    #[test]
    fn budget_subtracts_instructions_and_schema() {
        let budget = input_budget_chars(1256, "abcd", "ef");
        assert_eq!(budget, 1000 * CHARS_PER_TOKEN - 6);
    }

    #[test]
    fn a_huge_context_window_does_not_overflow() {
        assert!(input_budget_chars(usize::MAX / 3 + 257, "", "") > 0);
        assert_eq!(input_budget_chars(usize::MAX, "", ""), usize::MAX);
    }
}
