//! Small text operations shared by prompts, validation and presentation.

/// What a prompt sees for an empty field.
pub const NONE: &str = "（沒有）";

/// Text shown to the model for an optional teacher field.
pub fn or_blank(s: &str) -> String {
    if s.trim().is_empty() {
        "（尚未填寫）".to_string()
    } else {
        s.to_string()
    }
}

/// Text shown to the model for an optional teacher field that may be empty: trimmed, or [`NONE`].
pub fn or_none(s: &str) -> String {
    if s.trim().is_empty() {
        NONE.to_string()
    } else {
        s.trim().to_string()
    }
}

/// `lines` one per line, or `empty` when there are none.
pub fn lines_or(lines: Vec<String>, empty: &str) -> String {
    if lines.is_empty() {
        empty.to_string()
    } else {
        lines.join("\n")
    }
}

/// `labels` joined with 「、」, or `empty` when there are none.
pub fn labels_or(labels: &[String], empty: &str) -> String {
    if labels.is_empty() {
        empty.to_string()
    } else {
        labels.join("、")
    }
}

/// Paragraph numbers as `[P1]<sep>[P2]`.
pub fn paragraph_labels<N: std::fmt::Display>(nos: &[N], sep: &str) -> String {
    nos.iter()
        .map(|n| format!("[P{n}]"))
        .collect::<Vec<_>>()
        .join(sep)
}

/// Paragraph numbers as `[P1][P2]`.
pub fn nos_label(nos: &[i64]) -> String {
    paragraph_labels(nos, "")
}

/// Clips to `max` characters, adding an ellipsis when something was cut.
pub fn clip_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

/// Runs of whitespace (line breaks included) become one space; the ends are trimmed.
pub fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// [`collapse_ws`], then the first `max` characters (no ellipsis). Whether to trim afterwards or
/// to run [`clean_markup`] first is the caller's call.
pub fn one_line(s: &str, max: usize) -> String {
    collapse_ws(s).chars().take(max).collect()
}

/// `base` trimmed and cut so that `base` plus `suffix` fits in `max` characters, then `suffix`.
pub fn with_suffix(base: &str, suffix: &str, max: usize) -> String {
    let room = max.saturating_sub(suffix.chars().count());
    let base: String = base.trim().chars().take(room).collect();
    format!("{}{suffix}", base.trim_end())
}

/// A CJK ideograph: the unified and compatibility blocks and extensions A–G.
pub fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3400..=0x4DBF   // CJK Extension A
        | 0x4E00..=0x9FFF // CJK Unified Ideographs
        | 0xF900..=0xFAFF // CJK Compatibility Ideographs
        | 0x20000..=0x2EBEF // Extensions B–F
        | 0x30000..=0x3134F) // Extension G
}

/// Whether `s` has any CJK ideograph.
pub fn contains_cjk(s: &str) -> bool {
    s.chars().any(is_cjk)
}

/// Whitespace and typographic normalisation used for verbatim comparison (case is kept).
pub fn norm(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| match c {
            '’' | '‘' => '\'',
            '“' | '”' => '"',
            '—' | '–' => '-',
            '\u{a0}' => ' ',
            c => c,
        })
        .collect();
    collapse_ws(&s)
}

/// True when `quote` is one continuous piece of `source`. Surrounding quotation marks and a
/// trailing punctuation mark are forgiven; a quote spliced with "..." is not a substring.
pub fn is_verbatim(quote: &str, source: &str) -> bool {
    locate_verbatim(quote, source).is_some()
}

/// The piece of `source` that `quote` copies, exactly as `source` writes it. Besides what
/// [`is_verbatim`] forgives, double quotation marks are ignored on both sides: the model copies
/// `the words "Trust Stand" on the side` as `the words Trust Stand on the side` (real-model run:
/// such quotes failed the check, cost a repair call, and some questions were dropped).
pub fn locate_verbatim(quote: &str, source: &str) -> Option<String> {
    // Normalised characters, each with the byte range it came from in `source`.
    fn chars(s: &str) -> Vec<(char, usize, usize)> {
        let mut out: Vec<(char, usize, usize)> = Vec::new();
        for (i, c) in s.char_indices() {
            let end = i + c.len_utf8();
            let c = match c {
                '\u{2019}' | '\u{2018}' => '\'',
                '\u{201c}' | '\u{201d}' | '"' => continue,
                '\u{2014}' | '\u{2013}' => '-',
                c if c.is_whitespace() => ' ',
                c => c,
            };
            if c == ' ' && out.last().is_none_or(|(p, _, _)| *p == ' ') {
                continue;
            }
            out.push((c, i, end));
        }
        while out.last().is_some_and(|(c, _, _)| *c == ' ') {
            out.pop();
        }
        out
    }
    let q: String = chars(quote).into_iter().map(|(c, _, _)| c).collect();
    let q = q.trim_matches(|c| c == ' ' || c == '\'');
    // A trailing punctuation mark is forgiven, but kept when the source has it too.
    let punct = q
        .chars()
        .last()
        .filter(|c| matches!(c, '.' | ',' | ';' | ':' | '!' | '?'));
    let q = q
        .trim_end_matches(['.', ',', ';', ':', '!', '?'])
        .trim_end();
    let needle: Vec<char> = q.chars().collect();
    if needle.len() < 3 {
        return None;
    }
    let hay = chars(source);
    let at = hay
        .windows(needle.len())
        .position(|w| w.iter().zip(&needle).all(|((c, _, _), n)| c == n))?;
    let (start, mut end) = (hay[at].1, hay[at + needle.len() - 1].2);
    if let Some(p) = punct.filter(|p| source[end..].starts_with(*p)) {
        end += p.len_utf8();
    }
    // Keep a closing quotation mark that belongs to the copied words.
    let tail = source[end..]
        .chars()
        .next()
        .filter(|c| matches!(c, '"' | '\u{201d}'));
    let opens = source[start..end].matches(['"', '\u{201c}']).count();
    let closes = source[start..end].matches(['"', '\u{201d}']).count();
    let end = match tail {
        Some(c)
            if opens > closes
                || (opens == closes && source[start..end].matches('"').count() % 2 == 1) =>
        {
            end + c.len_utf8()
        }
        _ => end,
    };
    Some(source[start..end].to_string())
}

pub fn english_only(s: &str) -> bool {
    !contains_cjk(s)
}

/// Removes the LaTeX and Markdown leftovers the model sometimes writes (`$\rightarrow$`, which
/// JSON-decodes to a carriage return plus `ightarrow$`; `**`).
pub fn clean_markup(s: &str) -> String {
    let mut out = s.to_string();
    for arrow in [
        "$\\rightarrow$",
        "$\rightarrow$",
        "\\rightarrow",
        "\rightarrow",
        "$\\to$",
    ] {
        out = out.replace(arrow, "→");
    }
    out = out.replace("**", "").replace(['\r', '\u{8}', '\u{c}'], "");
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const P1: &str =
        "Mrs. Lin put an umbrella stand outside her shop. A sign said, “Take one if you need it.”";

    #[test]
    fn verbatim_forgives_quotes_and_punctuation_but_not_splices() {
        assert!(is_verbatim("Take one if you need it.", P1));
        assert!(is_verbatim(
            "\"A sign said, \"Take one if you need it.\"",
            P1
        ));
        assert!(is_verbatim("  umbrella   stand outside ", P1));
        assert!(!is_verbatim(
            "Mrs. Lin put an umbrella stand ... Take one if you need it",
            P1
        ));
        assert!(!is_verbatim(
            "Mrs. Lin put an umbrella stand… A sign said",
            P1
        ));
        assert!(!is_verbatim("mrs. lin put an umbrella stand", P1));
        assert!(!is_verbatim("it", P1));
        assert!(!is_verbatim("However, something unexpected followed", P1));
    }

    #[test]
    fn quotation_marks_inside_a_copy_are_forgiven_and_the_source_is_returned() {
        let src = "The noodle seller painted the words \"Trust Stand\" on the side. \u{201c}Science is about noticing a problem,\u{201d} she says.";
        assert_eq!(
            locate_verbatim("painted the words Trust Stand on the side", src).as_deref(),
            Some("painted the words \"Trust Stand\" on the side")
        );
        assert_eq!(
            locate_verbatim("Science is about noticing a problem, she says", src).as_deref(),
            Some("Science is about noticing a problem,\u{201d} she says")
        );
        assert!(locate_verbatim("painted the words Trust Shop on the side", src).is_none());
    }

    #[test]
    fn markup_leftovers_are_removed() {
        assert_eq!(clean_markup("原因 $\\rightarrow$ 結果"), "原因 → 結果");
        assert_eq!(clean_markup("原因 $\rightarrow$ 結果"), "原因 → 結果");
        assert_eq!(clean_markup(" **重點** "), "重點");
    }

    #[test]
    fn cjk_detection() {
        assert!(contains_cjk("Think-Pair-Share 活動"));
        assert!(!contains_cjk("Think-Pair-Share, 100%!"));
        assert!(
            !contains_cjk("（）。，"),
            "punctuation alone is not Chinese text"
        );
    }
}
