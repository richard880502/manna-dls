#[test]
fn a_list_reads_the_text_only_while_it_must_and_never_the_paragraphs() {
    let cols = super::list_cols();
    assert!(cols.contains("THEN text ELSE '' END"));
    assert!(cols.contains("'[]'::jsonb AS paragraphs,"));
    assert!(cols.contains("AS paragraph_count"));
}

#[test]
fn pasted_text_without_a_title_is_named_after_its_first_line() {
    assert_eq!(
        title_from_text("\n  Why Bees Matter \n\nBees are small."),
        "Why Bees Matter"
    );
    let long = "Most people think of bees as small insects that make honey and sometimes sting, but bees do much more.";
    let t = title_from_text(long);
    assert!(t.ends_with('…') && t.chars().count() <= 61, "{t}");
    assert!(
        t.starts_with("Most people think of bees as small insects"),
        "{t}"
    );
    assert_eq!(title_from_text("   "), "");
}

#[test]
fn footnote_marks_and_long_first_lines_make_a_clean_title() {
    // Trailing ASCII digits on a lowercase word are stripped.
    assert_eq!(
        title_from_text("The about seven percent of communication involving theory1"),
        "The about seven percent of communication involving theory"
    );
    // Digits after capitals, short words or alone are kept.
    assert_eq!(
        title_from_text("COVID19, B2B and mp3 formats in 2026"),
        "COVID19, B2B and mp3 formats in 2026"
    );
    // Bracketed numeric markers are removed.
    assert_eq!(
        title_from_text("Some claim [3] that it works"),
        "Some claim that it works"
    );
    // Unicode superscript digits are removed.
    assert_eq!(
        title_from_text("The result² was surprising"),
        "The result was surprising"
    );
    // A line of exactly 80 characters is a heading and kept whole.
    let heading = "a".repeat(80);
    assert_eq!(title_from_text(&heading), heading);
    // A long line whose first sentence is short yields that sentence.
    let long = "Bees matter. They pollinate crops worldwide and support entire ecosystems on every continent.";
    assert!(long.chars().count() > 80);
    assert_eq!(title_from_text(long), "Bees matter");
}

use super::*;

#[test]
fn evidence_is_scrubbed_wherever_it_sits() {
    let mut v = json!({
        "status": "shown",
        "data": {
            "main_idea": "信任",
            "language_focus": [{ "item": "however", "evidence": "However, something followed." }],
            "paragraphs": [
                { "paragraph_no": 1, "summary": "開場",
                  "features": [{ "feature": "故事", "evidence": "Mrs. Lin put an umbrella stand" },
                               { "feature": "空的", "evidence": "" }] }
            ]
        }
    });
    assert!(scrub_evidence(&mut v));
    let text = v.to_string();
    assert!(
        !text.contains("umbrella") && !text.contains("However"),
        "{text}"
    );
    assert_eq!(
        v["data"]["paragraphs"][0]["features"][0]["evidence"],
        DELETED_MATERIAL_MARK
    );
    assert_eq!(v["data"]["paragraphs"][0]["features"][1]["evidence"], "");
    assert_eq!(v["data"]["paragraphs"][0]["summary"], "開場");
    assert_eq!(v["data"]["language_focus"][0]["item"], "however");
    assert!(!scrub_evidence(&mut v), "second pass changes nothing");
}

#[test]
fn sizes_read_naturally() {
    assert_eq!(megabytes(20 * 1024 * 1024), "20 MB");
    assert_eq!(megabytes(1024 * 1024 * 3 / 2), "1.5 MB");
    assert_eq!(megabytes(1024 * 1024 * 1024), "1024 MB");
}
