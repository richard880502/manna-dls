//! One term per worksheet.

use std::collections::HashMap;

use crate::worksheet::Block;

// ---------------------------------------------------------------- one term per worksheet

/// Names of one idea a worksheet must not mix (a teacher found "informative writing" and
/// "expository writing" on one sheet; a real-model run wrote "informational text" for a sample
/// that says "informative writing"). Each group is one idea; its words are recognised before
/// one of [`TERM_NOUNS`] ("informative writing", "Expository texts").
const TERM_GROUPS: [&[&str]; 1] = [&["informative", "expository", "informational"]];
const TERM_NOUNS: &str =
    r"writing|texts?|essays?|articles?|paragraphs?|passages?|genre|style|structure|features?";

static TERM_PATTERNS: std::sync::LazyLock<Vec<regex::Regex>> = std::sync::LazyLock::new(|| {
    TERM_GROUPS
        .iter()
        .map(|group| {
            regex::Regex::new(&format!(
                r"(?i)\b({})(\s+(?:{TERM_NOUNS}))\b",
                group.join("|")
            ))
            .expect("valid regex")
        })
        .collect()
});

/// Every text of a block the student or teacher reads, except quotes from the material.
fn block_texts(b: &mut Block) -> Vec<&mut String> {
    let mut out: Vec<&mut String> = vec![&mut b.title, &mut b.instructions];
    for it in &mut b.items {
        out.push(&mut it.prompt);
        out.push(&mut it.answer);
        out.push(&mut it.hint);
        out.push(&mut it.frame);
        out.push(&mut it.suggested_start);
        out.push(&mut it.suggested_share);
        out.extend(it.options.iter_mut());
        for t in &mut it.tiers {
            out.push(&mut t.prompt);
            out.push(&mut t.share);
            out.extend(t.options.iter_mut());
            out.extend(t.start.iter_mut());
        }
    }
    for s in &mut b.scaffolds {
        out.push(&mut s.content);
        out.extend(s.steps.iter_mut());
    }
    out
}

/// The same texts, to read.
fn block_strings(b: &Block) -> Vec<&str> {
    let mut out = vec![b.title.as_str(), b.instructions.as_str()];
    for it in &b.items {
        out.extend([
            it.prompt.as_str(),
            it.answer.as_str(),
            it.hint.as_str(),
            it.frame.as_str(),
            it.suggested_start.as_str(),
            it.suggested_share.as_str(),
        ]);
        out.extend(it.options.iter().map(String::as_str));
        for t in &it.tiers {
            out.extend([t.prompt.as_str(), t.share.as_str()]);
            out.extend(t.options.iter().chain(&t.start).map(String::as_str));
        }
    }
    for s in &b.scaffolds {
        out.push(s.content.as_str());
        out.extend(s.steps.iter().map(String::as_str));
    }
    out
}

/// The texts of `blocks` ([`block_texts`]), one per line: a reference for [`unify_terms`].
pub fn blocks_text(blocks: &[Block]) -> String {
    blocks
        .iter()
        .flat_map(block_strings)
        .filter(|t| !t.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// How often each word of `group` names the idea in `text` (lower case).
fn term_counts(pattern: &regex::Regex, text: &str) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for c in pattern.captures_iter(text) {
        *counts.entry(c[1].to_lowercase()).or_insert(0) += 1;
    }
    counts
}

/// One name per idea across `blocks` ([`TERM_GROUPS`]): when the blocks use two words of a
/// group (or, with `mixed_only` false, a word another than the reference's), the one the first
/// of `reference` uses wins (a whole sheet: the template, then the material; one block made
/// again: the other blocks); with none there, the one the blocks use most (the first used on a
/// tie). The others are replaced, keeping a capital first letter. Blocks written in parallel
/// cannot see each other, so the model alone cannot keep this. Returns how many words were
/// replaced.
pub fn unify_terms(blocks: &mut [Block], reference: &[&str], mixed_only: bool) -> usize {
    let mut replaced = 0;
    for pattern in TERM_PATTERNS.iter() {
        let mut order: Vec<String> = Vec::new();
        let mut used: HashMap<String, usize> = HashMap::new();
        for b in blocks.iter() {
            for text in block_strings(b) {
                for c in pattern.captures_iter(text) {
                    let w = c[1].to_lowercase();
                    if !order.contains(&w) {
                        order.push(w.clone());
                    }
                    *used.entry(w).or_insert(0) += 1;
                }
            }
        }
        if order.is_empty() || (mixed_only && order.len() < 2) {
            continue;
        }
        let chosen = reference
            .iter()
            .find_map(|text| {
                let counts = term_counts(pattern, text);
                counts
                    .iter()
                    .max_by_key(|(w, n)| {
                        (**n, std::cmp::Reverse(order.iter().position(|o| o == *w)))
                    })
                    .map(|(w, _)| w.clone())
            })
            .unwrap_or_else(|| {
                order
                    .iter()
                    .max_by_key(|w| {
                        (
                            used[*w],
                            std::cmp::Reverse(order.iter().position(|o| o == *w)),
                        )
                    })
                    .cloned()
                    .unwrap_or_default()
            });
        for b in blocks.iter_mut() {
            for text in block_texts(b) {
                let new = pattern.replace_all(text, |c: &regex::Captures| {
                    let w = &c[1];
                    if w.to_lowercase() == chosen {
                        return format!("{w}{}", &c[2]);
                    }
                    replaced += 1;
                    let word = if w.starts_with(char::is_uppercase) {
                        let mut chars = chosen.chars();
                        chars
                            .next()
                            .map(|f| f.to_uppercase().chain(chars).collect::<String>())
                            .unwrap_or_default()
                    } else {
                        chosen.clone()
                    };
                    format!("{word}{}", &c[2])
                });
                if new != *text {
                    *text = new.into_owned();
                }
            }
        }
    }
    replaced
}
