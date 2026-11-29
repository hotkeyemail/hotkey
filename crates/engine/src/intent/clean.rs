const MAX_BYTES: usize = 16 * 1024;
const MAX_HEADER_LINE: usize = 240;

pub(crate) fn clean(body: &str) -> String {
    let lines: Vec<&str> = body.lines().map(str::trim_end).collect();
    let end = lines
        .iter()
        .enumerate()
        .find(|(index, _)| starts_history(&lines, *index))
        .map_or(lines.len(), |(index, _)| index);
    let mut kept = String::new();
    let mut blank_run = false;
    for line in &lines[..end] {
        if line.trim_start().starts_with('>') {
            continue;
        }
        if line.is_empty() {
            blank_run = !kept.is_empty();
            continue;
        }
        if blank_run {
            kept.push('\n');
            blank_run = false;
        }
        kept.push_str(line);
        kept.push('\n');
        if kept.len() >= MAX_BYTES {
            break;
        }
    }
    let cut = kept.floor_char_boundary(MAX_BYTES.min(kept.len()));
    kept.truncate(cut);
    kept.trim().to_owned()
}

fn starts_history(lines: &[&str], index: usize) -> bool {
    let line = lines[index].trim();
    if line == "--" || line == "-- " || is_original_marker(line) {
        return true;
    }
    if !starts_reply_header(line) || line.len() > MAX_HEADER_LINE {
        return false;
    }
    ends_reply_header(line)
        || lines
            .get(index + 1)
            .is_some_and(|next| next.len() <= MAX_HEADER_LINE && ends_reply_header(next.trim()))
}

fn is_original_marker(line: &str) -> bool {
    let lowered = line.to_lowercase();
    let inner = lowered.trim_matches(|c: char| c == '-' || c == '_' || c.is_whitespace());
    matches!(
        inner,
        "original message" | "mensaje original" | "forwarded message"
    )
}

fn starts_reply_header(line: &str) -> bool {
    line.starts_with("On ") || line.starts_with("El ")
}

fn ends_reply_header(line: &str) -> bool {
    line.ends_with("wrote:") || line.ends_with("escribió:")
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn keeps_the_new_text_only() {
        let body = "Sounds good, see you then.\n\nOn Mon, 3 Nov 2025 at 10:00, Ana <ana@example.com> wrote:\n> Are we on?\n> Thanks";
        assert_eq!(clean(body), "Sounds good, see you then.");
    }

    #[test]
    fn handles_a_header_wrapped_onto_two_lines() {
        let body = "Yes.\n\nOn Monday, November 3, 2025 at 10:00 AM Ana Example\n<ana@example.com> wrote:\n> hi";
        assert_eq!(clean(body), "Yes.");
    }

    #[test]
    fn drops_quoted_lines_and_signatures() {
        let body = "Hello\n> old\nthanks\n-- \nAna\nExample Corp";
        assert_eq!(clean(body), "Hello\nthanks");
    }

    #[test]
    fn cuts_at_original_message_markers() {
        let body = "Please see below.\n\n-----Original Message-----\nFrom: B\nSent: today";
        assert_eq!(clean(body), "Please see below.");
    }

    #[test]
    fn reads_spanish_headers() {
        let body = "Perfecto.\nEl lun, 3 nov 2025 a las 10:00, Ana escribió:\n> hola";
        assert_eq!(clean(body), "Perfecto.");
    }

    #[test]
    fn an_on_sentence_that_is_not_a_header_stays() {
        let body = "On Friday we ship. Please reply.";
        assert_eq!(clean(body), "On Friday we ship. Please reply.");
    }

    #[test]
    fn collapses_blank_runs_and_bounds_length() {
        assert_eq!(clean("a\n\n\n\nb"), "a\n\nb");
        assert!(clean(&"word ".repeat(10_000)).len() <= 16 * 1024);
    }
}
