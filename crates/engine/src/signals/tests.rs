use super::{MAX_SIGNALS, MAX_TEXT_BYTES, SignalKind, extract};

fn codes(subject: &str, body: &str) -> Vec<(String, u8)> {
    extract(subject, body)
        .into_iter()
        .map(|signal| (signal.value, signal.confidence))
        .collect()
}

#[test]
fn a_code_named_right_before_the_digits_is_the_most_confident() {
    assert_eq!(
        codes(
            "Sign in",
            "Your verification code is 482913. It expires in 10 minutes."
        ),
        [("482913".to_owned(), 90)]
    );
    assert_eq!(codes("", "Your PIN: 4829"), [("4829".to_owned(), 90)]);
    assert_eq!(codes("", "OTP 77123456"), [("77123456".to_owned(), 90)]);
}

#[test]
fn a_code_named_right_after_the_digits_is_confident() {
    assert_eq!(
        codes("", "482913 is your verification code"),
        [("482913".to_owned(), 85)]
    );
    assert_eq!(codes("", "4829 was your PIN"), [("4829".to_owned(), 85)]);
}

#[test]
fn a_code_named_further_away_needs_six_digits() {
    assert_eq!(
        codes("", "Use this code to verify your login: 482913"),
        [("482913".to_owned(), 65)]
    );
    assert!(codes("", "Use this code to verify your login: 4829").is_empty());
}

#[test]
fn numbers_without_a_code_word_are_not_codes() {
    assert!(codes("Order 482913 shipped", "Invoice 20241122 is due").is_empty());
    assert!(codes("Code of conduct 2024 update", "").is_empty());
}

#[test]
fn numbers_that_are_part_of_something_else_are_skipped() {
    for text in [
        "code is 3.141592",
        "code is 1,234,567",
        "code is A482913",
        "code is 482913B",
        "code is $482913",
        "code is 482913%",
        "code is 12-345-6789",
        "code is 123456789",
        "code is 123",
    ] {
        assert!(codes("", text).is_empty(), "{}", text.len());
    }
}

#[test]
fn a_sentence_ending_after_the_digits_still_counts() {
    assert_eq!(
        codes("", "Your code is 482913, valid today. Or 482913."),
        [("482913".to_owned(), 90)]
    );
}

#[test]
fn the_same_code_in_subject_and_body_is_one_signal_with_the_best_confidence() {
    let signals = extract("482913 is your code", "Your code is 482913.");
    assert_eq!(signals.len(), 1);
    assert_eq!(signals[0].confidence, 90);
    assert_eq!(signals[0].kind, SignalKind::VerificationCode);
}

#[test]
fn evidence_is_a_short_collapsed_excerpt_around_the_digits() {
    let body = format!(
        "{}\nYour code is   482913\n\nthanks {}",
        "x ".repeat(100),
        "y ".repeat(100)
    );
    let signals = extract("", &body);
    assert_eq!(signals.len(), 1);
    assert!(signals[0].evidence.contains("Your code is 482913 thanks"));
    assert!(signals[0].evidence.chars().count() <= 90);
}

#[test]
fn most_confident_signals_come_first_and_the_list_is_bounded() {
    let mut body = String::new();
    for index in 0..20 {
        body.push_str(&format!("Your code is {} ", 100_000 + index));
    }
    assert_eq!(extract("", &body).len(), MAX_SIGNALS);
    let mixed = codes("", "Use this code to log in: 111111. Your code is 222222.");
    assert_eq!(mixed[0], ("222222".to_owned(), 90));
}

#[test]
fn only_the_first_part_of_a_huge_text_is_read_and_multibyte_text_never_panics() {
    let padding = "é".repeat(MAX_TEXT_BYTES);
    assert!(codes("", &format!("{padding} your code is 482913")).is_empty());
    assert_eq!(
        codes("", &format!("日本語 your code is 482913 {padding}")),
        [("482913".to_owned(), 90)]
    );
    assert!(codes(&padding, &padding).is_empty());
}

#[test]
fn debug_output_never_shows_message_text() {
    let signals = extract("", "Your code is 482913.");
    let shown = format!("{signals:?}");
    assert!(!shown.contains("482913"));
}

#[test]
fn a_digit_run_cut_by_the_size_limit_is_never_a_code() {
    let in_body = format!("{}Your code is 48291357", " ".repeat(MAX_TEXT_BYTES - 19));
    assert!(codes("", &in_body).is_empty());
    let in_subject = format!("{}482913.", " ".repeat(MAX_TEXT_BYTES - 6));
    assert!(codes(&in_subject, "").is_empty());
    let ends_at_the_limit = format!("{}Your code is 482913 ", " ".repeat(MAX_TEXT_BYTES - 19));
    assert_eq!(codes("", &ends_at_the_limit), [("482913".to_owned(), 90)]);
    let whole = format!("{}Your code is 482913", " ".repeat(MAX_TEXT_BYTES - 40));
    assert_eq!(codes("", &whole), [("482913".to_owned(), 90)]);
}

#[test]
fn codes_are_found_in_spanish_catalan_italian_french_and_german() {
    assert_eq!(
        codes("", "Tu código de acceso es: 184977 Caduca en 5 minutos."),
        [("184977".to_owned(), 65)]
    );
    assert_eq!(codes("", "CÓDIGO: 482913"), [("482913".to_owned(), 90)]);
    assert_eq!(
        codes("", "El teu codi és 482913"),
        [("482913".to_owned(), 90)]
    );
    assert_eq!(
        codes("", "Il tuo codice è 482913"),
        [("482913".to_owned(), 90)]
    );
    assert_eq!(
        codes("", "Votre code de vérification est 482913"),
        [("482913".to_owned(), 65)]
    );
    assert_eq!(
        codes("", "Ihr Code lautet 482913"),
        [("482913".to_owned(), 90)]
    );
}

#[test]
fn a_code_named_after_the_digits_works_with_a_linking_verb_in_other_languages() {
    assert_eq!(
        codes("", "482913 es tu código de verificación"),
        [("482913".to_owned(), 85)]
    );
    assert_eq!(
        codes("", "482913 est votre code de vérification"),
        [("482913".to_owned(), 85)]
    );
}

#[test]
fn postal_zip_promo_and_similar_codes_are_not_verification_codes() {
    for text in [
        "Código postal 28001",
        "Postal code: 28001",
        "ZIP code 90210",
        "Your promo code is 12345678",
        "Código promocional 20251124",
        "Tracking code 1234567890",
        "Código de descuento 12345",
    ] {
        assert!(codes("", text).is_empty(), "{}", text.len());
    }
}

#[test]
fn evidence_starts_and_ends_on_whole_words() {
    let before = "palabra ".repeat(12);
    let after = " siguiente".repeat(12);
    let text = format!("{before}Tu código de acceso es: 482913 Caduca en 5 minutos.{after}");
    let signals = extract("", &text);
    assert_eq!(signals.len(), 1);
    let evidence = &signals[0].evidence;
    assert!(evidence.contains("482913"));
    for word in evidence.split(' ') {
        assert!(
            [
                "palabra",
                "siguiente",
                "Tu",
                "código",
                "de",
                "acceso",
                "es:",
                "482913",
                "Caduca",
                "en",
                "5",
                "minutos."
            ]
            .contains(&word),
            "{}",
            word.len()
        );
    }
}

#[test]
fn a_qualifier_separated_from_the_word_by_connecting_words_still_rules_the_number_out() {
    assert!(codes("", "Código de descuento 123456").is_empty());
    assert!(codes("", "Código de pedido 12345678").is_empty());
    assert!(codes("", "Discount code for your order 12345678").is_empty());
}

#[test]
fn a_disqualified_keyword_does_not_hide_other_evidence() {
    assert_eq!(
        codes(
            "",
            "Your postal code is 28001. 482913 is your verification code."
        ),
        [("482913".to_owned(), 85)]
    );
}

#[test]
fn a_qualifier_on_the_word_after_the_digits_rules_the_number_out() {
    assert!(codes("", "28001 es tu código postal").is_empty());
    assert!(codes("", "28001 is your postal code").is_empty());
    assert_eq!(
        codes("", "482913 es tu código de verificación"),
        [("482913".to_owned(), 85)]
    );
}

#[test]
fn a_qualifier_in_a_separate_clause_does_not_rule_out_an_explicit_otp() {
    assert_eq!(
        codes("", "Your OTP to confirm your order is 482913"),
        [("482913".to_owned(), 65)]
    );
    assert_eq!(
        codes("", "Tu código para confirmar el pedido es 482913"),
        [("482913".to_owned(), 65)]
    );
    assert!(codes("", "Código de descuento 123456").is_empty());
    assert!(codes("", "Discount code for your order 12345678").is_empty());
}

fn meetings(body: &str) -> Vec<String> {
    extract("", body)
        .into_iter()
        .filter(|signal| signal.kind == SignalKind::MeetingLink)
        .map(|signal| signal.value)
        .collect()
}

fn dates(body: &str) -> Vec<String> {
    extract("", body)
        .into_iter()
        .filter(|signal| signal.kind == SignalKind::Date)
        .map(|signal| signal.value)
        .collect()
}

#[test]
fn join_links_of_the_four_hosts_are_meeting_links() {
    for link in [
        "https://us02web.zoom.us/j/81234567890?pwd=abc123",
        "https://zoom.us/my/ana.silva",
        "https://meet.google.com/abc-defg-hij",
        "https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc%40thread.v2/0",
        "https://teams.live.com/meet/9876543210",
        "https://acme.webex.com/meet/ana",
        "https://acme.webex.com/acme/j.php?MTID=m123",
    ] {
        assert_eq!(
            meetings(&format!("Join here: {link} see you")),
            [link.to_owned()],
            "{link}"
        );
    }
}

#[test]
fn a_meeting_link_keeps_its_query_and_loses_trailing_punctuation_and_brackets() {
    assert_eq!(
        meetings("Join (https://zoom.us/j/81234567890?pwd=abc)."),
        ["https://zoom.us/j/81234567890?pwd=abc"]
    );
    assert_eq!(
        meetings("<https://meet.google.com/abc-defg-hij>,"),
        ["https://meet.google.com/abc-defg-hij"]
    );
    assert_eq!(
        meetings("HTTPS://Zoom.us/j/81234567890"),
        ["HTTPS://Zoom.us/j/81234567890"]
    );
}

#[test]
fn lookalike_hosts_and_non_join_pages_are_not_meeting_links() {
    for link in [
        "https://zoom.us.evil.test/j/81234567890",
        "https://evilzoom.us/j/81234567890",
        "https://zoom.us@evil.test/j/81234567890",
        "https://evil.test/?u=https://zoom.us/j/81234567890",
        "http://evil.test/?u=https://zoom.us/j/81234567890",
        "see:ftp://x/https://zoom.us/j/81234567890",
        "https://zoom.us/my/%2e%2e?x=1",
        "https://zoom.us/my/..",
        "https://zoom.us/j/../81234567890",
        "https://zoom.us:8443/j/81234567890",
        "http://zoom.us/j/81234567890",
        "https://zoom.us/",
        "https://zoom.us/pricing",
        "https://zoom.us/j/123",
        "https://meet.google.com/",
        "https://meet.google.com/landing",
        "https://meet.google.com/abc-defg-hij/extra",
        "https://teams.microsoft.com/",
        "https://www.webex.com/",
        "https://webex.com.evil.test/meet/ana",
    ] {
        assert!(meetings(link).is_empty(), "{link}");
    }
}

#[test]
fn a_repeated_meeting_link_is_listed_once_and_evidence_names_only_the_host() {
    let found = extract(
        "",
        "https://zoom.us/j/81234567890?pwd=secret and again https://zoom.us/j/81234567890?pwd=secret",
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].evidence, "Zoom · zoom.us");
    assert_eq!(found[0].confidence, 90);
}

#[test]
fn only_the_first_signals_worth_of_distinct_meeting_links_is_kept() {
    let body: String = (0..2_000)
        .map(|index| format!("https://zoom.us/j/{:011} ", 80_000_000_000_u64 + index))
        .collect();
    let found = meetings(&body);
    assert_eq!(found.len(), MAX_SIGNALS);
    assert_eq!(found[0], "https://zoom.us/j/80000000000");
}

#[test]
fn a_link_after_an_opening_bracket_or_quote_is_still_a_meeting_link() {
    for text in [
        "(https://meet.google.com/abc-defg-hij)",
        "<https://meet.google.com/abc-defg-hij>",
        "\"https://meet.google.com/abc-defg-hij\"",
        "'https://meet.google.com/abc-defg-hij'",
    ] {
        assert_eq!(
            meetings(text),
            ["https://meet.google.com/abc-defg-hij"],
            "{text}"
        );
    }
}

#[test]
fn many_candidates_without_whitespace_are_not_meeting_links_and_cost_little() {
    let body = "xhttps://zoom.us/j/81234567890)".repeat(2_000);
    assert!(meetings(&body).is_empty());
}

#[test]
fn a_date_after_a_cue_word_is_found_in_its_written_forms() {
    for (text, value) in [
        ("The deadline is 2026-12-03.", "2026-12-03"),
        ("Please reply by December 3, 2026.", "2026-12-03"),
        ("Please reply by Dec 3rd.", "--12-03"),
        ("Meeting on 3 December 2026", "2026-12-03"),
        ("due on the 3rd of December", "--12-03"),
        ("Nos vemos el 3 de diciembre de 2026", "2026-12-03"),
        ("antes del 3 de diciembre", "--12-03"),
        ("Valid until Sept 30", "--09-30"),
        ("expires Feb 29", "--02-29"),
    ] {
        assert_eq!(dates(text), [value], "{text}");
    }
}

#[test]
fn a_date_without_a_cue_or_with_an_ambiguous_or_impossible_form_is_not_found() {
    for text in [
        "Dec 3 was a good day",
        "Order placed Dec 3",
        "Meeting on 12/3",
        "Meeting on 3/12/2026",
        "Meeting on 03-12-2026",
        "Meeting on 2026-13-01",
        "Meeting on Feb 30",
        "Meeting on Feb 29 2027",
        "Meeting on December 32",
        "Meeting at 10:30 Dec 12:00",
        "on the 3rd",
        "Reply by December 3, 1999",
        "Reply by 3 de diciembre de 2100",
        "by 2026",
    ] {
        assert!(dates(text).is_empty(), "{text}");
    }
}

#[test]
fn a_clock_time_before_a_month_is_not_read_as_its_day() {
    assert!(dates("Call on 10:30 Dec").is_empty());
    assert_eq!(dates("Call on Dec 3 at 10:30"), ["--12-03"]);
}

#[test]
fn several_dates_are_listed_once_each_and_evidence_is_the_phrase() {
    let found = extract(
        "",
        "Starts on Dec 3. Ends on Dec 10, 2026. Reminder: Dec 3 again.",
    );
    let dates: Vec<_> = found
        .iter()
        .filter(|signal| signal.kind == SignalKind::Date)
        .collect();
    assert_eq!(dates.len(), 2);
    assert_eq!(dates[0].value, "--12-03");
    assert_eq!(dates[0].evidence, "on Dec 3");
    assert_eq!(dates[1].value, "2026-12-10");
    assert_eq!(dates[1].evidence, "on Dec 10, 2026");
}
