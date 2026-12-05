//! The bidi pass against an independent implementation of UAX #9.
//!
//! `screen_order` has to match python-bidi's display order for every case in the fixture; a
//! disagreement means we are wrong about the algorithm, not about our own expectations.

#[path = "oracle/oracle_data.rs"]
mod oracle_data;

#[test]
fn screen_order_matches_the_uax9_oracle() {
    let mut failures = Vec::new();
    for (logical, display) in oracle_data::CASES {
        let ours = lili_ui_text::screen_order(logical);
        if ours != *display {
            failures.push(format!("logical {logical:?}\n  ours    {ours:?}\n  oracle  {display:?}"));
        }
    }
    assert!(failures.is_empty(), "{} case(s) differ:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn visual_puts_right_to_left_runs_back_in_reading_order() {
    // The widget gets `visual`'s string and lets its shaper reverse each right-to-left run, so the
    // run that the bidi pass found has to come back whole, space included.
    assert_eq!(lili_ui_text::visual("\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} \u{0628}\u{0627}\u{0644}\u{0639}\u{0627}\u{0644}\u{0645}"), "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} \u{0628}\u{0627}\u{0644}\u{0639}\u{0627}\u{0644}\u{0645}");
    // A mixed line keeps its Latin runs where the algorithm placed them, and each right-to-left
    // run is the reading order the shaper needs.
    assert_eq!(lili_ui_text::visual("Hello \u{0645}\u{0631}\u{062d}\u{0628}\u{0627} world"), "Hello \u{0645}\u{0631}\u{062d}\u{0628}\u{0627} world");
}

#[test]
fn latin_only_text_is_untouched() {
    for text in ["abc", "Hello, world", "Lili3D 2.0 (beta)", "line one\nline two"] {
        assert_eq!(lili_ui_text::screen_order(text), text);
        assert_eq!(lili_ui_text::visual(text), text);
    }
}
