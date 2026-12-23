//! The pure checks: glosses, rewrites and the glosses a block carries.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::error::{AppError, AppResult};
use crate::text::{clip_chars, collapse_ws, contains_cjk};
use crate::vocabulary::{self, Lexicon};
use crate::worksheet::assemble::{project, text_units, Sheet};
use crate::worksheet::key_vocab;
use crate::worksheet::vocab::{self, OverLevelWord, VocabCheck};
use crate::worksheet::{
    Audience, Content, Gloss, Level, GLOSS_DEFINITION_CHARS, GLOSS_MEANING_CHARS, GLOSS_POS_CHARS,
};

use super::{
    GlossSuggestion, Place, RawGlosses, RawReplace, ADDED_PER_OCCURRENCE, CHANGED_PER_OCCURRENCE,
    CHANGE_WINDOW, MAX_REPLACEMENT_WORDS,
};

// ---------------------------------------------------------------- checks (pure)

/// The word of `check` named `base` (trimmed and lower-cased), or the error both handlers give
/// for a word the analysis did not find above the level.
pub(super) fn over_level_word<'a>(
    check: &'a VocabCheck,
    base: &str,
) -> AppResult<&'a OverLevelWord> {
    check.words.iter().find(|w| w.base == base).ok_or_else(|| {
        AppError::bad_request(format!(
            "「{}」不是這次分析中超出級別的字。",
            clip_chars(base, 40)
        ))
    })
}

/// The words of `text` above `target`, as the analysis finds them.
pub(super) fn words_above(text: &str, lex: &Lexicon, target: u8) -> Vec<String> {
    vocabulary::analyze(text, lex, target)
        .above_target
        .into_iter()
        .map(|a| a.base)
        .collect()
}

/// What a second call should fix.
pub(super) type Problems = Vec<String>;

/// Meanings that can be shown, by word, and what a second call should fix. A meaning must be
/// Chinese; an English definition that uses a word above the target level (often the word
/// itself) is dropped, not sent back.
pub fn evaluate_glosses(
    raw: &RawGlosses,
    words: &[OverLevelWord],
    lex: &Lexicon,
    target: u8,
) -> (BTreeMap<String, (GlossSuggestion, Problems)>, Problems) {
    let mut out: BTreeMap<String, (GlossSuggestion, Vec<String>)> = BTreeMap::new();
    let mut problems = Vec::new();
    for g in &raw.glosses {
        let base = g.word.trim().to_lowercase();
        let Some(word) = words.iter().find(|w| w.base == base) else {
            problems.push(format!("「{}」不是要解釋的字。", clip_chars(&base, 30)));
            continue;
        };
        if out.contains_key(&base) {
            continue;
        }
        let meaning = collapse_ws(&g.meaning_zh);
        if !contains_cjk(&meaning) {
            problems.push(format!("「{base}」的 meaning_zh 要寫中文意思。"));
            continue;
        }
        let meaning = clip_chars(&meaning, GLOSS_MEANING_CHARS);
        let mut notes = Vec::new();
        let mut definition = collapse_ws(&g.definition_en);
        if contains_cjk(&definition) {
            definition.clear();
        } else if !definition.is_empty() {
            let above = words_above(&definition, lex, target);
            if !above.is_empty() {
                notes.push(format!(
                    "英文解釋用了超出級別的字（{}），所以沒有附上。",
                    above.join("、")
                ));
                definition.clear();
            }
        }
        out.insert(
            base,
            (
                GlossSuggestion {
                    pos: clip_chars(&key_vocab::resolve_pos(&g.pos, &word.pos), GLOSS_POS_CHARS),
                    meaning_zh: meaning,
                    definition_en: clip_chars(&definition, GLOSS_DEFINITION_CHARS),
                },
                notes,
            ),
        );
    }
    for w in words {
        if !out.contains_key(&w.base) {
            problems.push(format!("沒有給「{}」的意思。", w.base));
        }
    }
    (out, problems)
}

/// The highest word-list level of a replacement's words, or why it cannot be used: every word
/// must be a listed word (or a form of one) within `target`.
pub fn replacement_level(lex: &Lexicon, text: &str, target: u8) -> Result<u8, String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return Err("沒有寫要換成什麼字。".to_string());
    }
    if words.len() > MAX_REPLACEMENT_WORDS {
        return Err(format!("「{}」太長了。", clip_chars(text, 40)));
    }
    let mut highest = 1;
    for w in words {
        if !w
            .chars()
            .all(|c| c.is_ascii_alphabetic() || c == '\'' || c == '-')
        {
            return Err(format!("「{}」不是英文單字。", clip_chars(w, 40)));
        }
        let parts: Vec<&str> = w.split('-').filter(|p| !p.is_empty()).collect();
        for p in parts {
            match vocabulary::word_level(lex, p).level {
                Some(l) if l <= target => highest = highest.max(l),
                Some(l) => {
                    return Err(format!("「{p}」是第 {l} 級，超出第 {target} 級。"));
                }
                None => return Err(format!("「{p}」不在參考詞彙表裡，無法確認級別。")),
            }
        }
    }
    Ok(highest)
}

// ---------------------------------------------------------------- checking a rewrite (pure)

/// Lower-cased words (letters, digits, inner apostrophes and hyphens) and single punctuation
/// marks: what the change of a rewrite is measured in.
pub(super) fn diff_tokens(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().map(|c| if c == '’' { '\'' } else { c }).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_alphanumeric() {
            let start = i;
            while i < chars.len()
                && (chars[i].is_alphanumeric()
                    || (matches!(chars[i], '\'' | '-')
                        && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric())))
            {
                i += 1;
            }
            out.push(chars[start..i].iter().collect::<String>().to_lowercase());
        } else {
            out.push(c.to_string());
            i += 1;
        }
    }
    out
}

pub(super) fn is_word(t: &str) -> bool {
    t.chars().next().is_some_and(char::is_alphanumeric)
}

/// One run of change between two token lists: original tokens `from..to` became `added` new
/// ones (words only are counted).
pub(super) struct Hunk {
    from: usize,
    to: usize,
    removed_words: usize,
    added_words: usize,
}

pub(super) fn hunks(a: &[String], b: &[String]) -> Vec<Hunk> {
    let (n, m) = (a.len(), b.len());
    let mut dp = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out: Vec<Hunk> = Vec::new();
    let mut open: Option<Hunk> = None;
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            if let Some(h) = open.take() {
                out.push(h);
            }
            i += 1;
            j += 1;
            continue;
        }
        let h = open.get_or_insert(Hunk {
            from: i,
            to: i,
            removed_words: 0,
            added_words: 0,
        });
        if j >= m || (i < n && dp[i + 1][j] >= dp[i][j + 1]) {
            h.removed_words += usize::from(is_word(&a[i]));
            i += 1;
            h.to = i;
        } else {
            h.added_words += usize::from(is_word(&b[j]));
            j += 1;
        }
    }
    out.extend(open);
    out
}

/// A rewritten sentence the worksheet may print, or why not: one line of English, every word it
/// adds a listed word within `target` (words the sentence already had are fine), none of `bases`
/// left (except quoted), and the change local — at most [`CHANGED_PER_OCCURRENCE`] words
/// changed and [`ADDED_PER_OCCURRENCE`] (+1) added per occurrence, every change within
/// [`CHANGE_WINDOW`] tokens of an occurrence.
pub fn check_rewrite(
    lex: &Lexicon,
    target: u8,
    original: &str,
    rewritten: &str,
    bases: &[String],
) -> Result<String, String> {
    let new = collapse_ws(rewritten);
    if new.is_empty() {
        return Err("沒有寫出改寫的句子。".to_string());
    }
    if contains_cjk(&new) {
        return Err("改寫的句子有中文。".to_string());
    }
    if new == collapse_ws(original) {
        return Err("句子沒有改。".to_string());
    }
    let before = vocabulary::analyze(original, lex, target);
    let after = vocabulary::analyze(&new, lex, target);
    let chars: Vec<char> = new.chars().collect();
    for base in bases {
        if let Some(e) = after.above_target.iter().find(|a| &a.base == base) {
            let unquoted = e.positions.iter().any(|p| {
                let s = p.col.saturating_sub(1);
                !vocab::quoted(&chars, s, s + p.form.chars().count())
            });
            if unquoted {
                return Err(format!("「{base}」還在句子裡。"));
            }
        }
    }
    let had: HashSet<&str> = before
        .above_target
        .iter()
        .map(|a| a.base.as_str())
        .collect();
    if let Some(a) = after
        .above_target
        .iter()
        .find(|a| !had.contains(a.base.as_str()))
    {
        let form = a.positions.first().map_or(a.base.as_str(), |p| &p.form);
        return Err(format!(
            "用了「{form}」（第 {} 級），超出第 {target} 級。",
            a.level
        ));
    }
    let old_tokens = diff_tokens(original);
    let old_words: HashSet<&str> = old_tokens.iter().map(String::as_str).collect();
    let is_new = |w: &str| !old_words.contains(w.to_lowercase().replace('’', "'").as_str());
    if let Some(l) = after
        .unknown
        .iter()
        .chain(&after.proper_nouns)
        .find(|l| is_new(&l.word))
    {
        return Err(format!("「{}」不在參考詞彙表裡，無法確認級別。", l.word));
    }
    for l in after.multiword.iter().filter(|l| is_new(&l.word)) {
        let ok = l.occurrences.iter().all(|o| {
            o.component_levels
                .as_ref()
                .is_some_and(|parts| parts.iter().all(|c| c.level.is_some_and(|v| v <= target)))
        });
        if !ok {
            return Err(format!("「{}」無法確認級別。", l.word));
        }
    }
    let new_tokens = diff_tokens(&new);
    if old_tokens.len() > 300 || new_tokens.len() > 300 {
        return Err("句子太長了。".to_string());
    }
    let occurrences: Vec<usize> = old_tokens
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            is_word(t)
                && bases.iter().any(|b| {
                    *t == b || vocabulary::word_level(lex, t).base.as_deref() == Some(b.as_str())
                })
        })
        .map(|(i, _)| i)
        .collect();
    if occurrences.is_empty() {
        return Err("原句裡找不到要換的字。".to_string());
    }
    let k = occurrences.len();
    let changes = hunks(&old_tokens, &new_tokens);
    let removed: usize = changes.iter().map(|h| h.removed_words).sum();
    let added: usize = changes.iter().map(|h| h.added_words).sum();
    if removed > CHANGED_PER_OCCURRENCE * k || added > ADDED_PER_OCCURRENCE * k + 1 {
        return Err("改動太多：只能改這個字和它旁邊的幾個字，句子其他部分要保持原樣。".to_string());
    }
    let near = |h: &Hunk| {
        occurrences
            .iter()
            .any(|&o| o + CHANGE_WINDOW >= h.from && o < h.to + CHANGE_WINDOW)
    };
    if !changes.iter().all(near) {
        return Err("改到了離這個字較遠的地方。".to_string());
    }
    Ok(new)
}

/// What one replace call gave: rewrites that passed, by place id, why the others did not, the
/// hint word of each word, and what a second call should fix.
#[derive(Debug, Default)]
pub struct Rewrites {
    pub sentences: BTreeMap<String, String>,
    pub failed: BTreeMap<String, String>,
    pub hints: BTreeMap<String, String>,
    pub notes: BTreeMap<String, Vec<String>>,
    pub problems: Vec<String>,
}

pub fn evaluate_rewrites(
    raw: &RawReplace,
    bases: &[String],
    places: &[Place],
    lex: &Lexicon,
    target: u8,
) -> Rewrites {
    let mut out = Rewrites::default();
    for w in &raw.words {
        let base = w.word.trim().to_lowercase();
        if !bases.contains(&base) || out.hints.contains_key(&base) {
            continue;
        }
        let hint = collapse_ws(&w.replacement);
        if hint.is_empty() {
            continue;
        }
        match replacement_level(lex, &hint, target) {
            Ok(_) if !hint.eq_ignore_ascii_case(&base) => {
                out.hints.insert(base, hint);
            }
            Ok(_) => {}
            Err(why) => out.notes.entry(base).or_default().push(why),
        }
    }
    for s in &raw.sentences {
        let id = s.id.trim();
        let Some(place) = places.iter().find(|p| p.id == id) else {
            out.problems
                .push(format!("「{}」不是要改寫的句子。", clip_chars(id, 20)));
            continue;
        };
        if out.sentences.contains_key(id) {
            continue;
        }
        match check_rewrite(lex, target, &place.original, &s.rewritten, &place.bases) {
            Ok(new) => {
                out.failed.remove(id);
                out.sentences.insert(id.to_string(), new);
            }
            Err(why) => {
                out.problems.push(format!(
                    "{id}（{}）：{why}",
                    clip_chars(&collapse_ws(&s.rewritten), 120)
                ));
                out.failed.insert(id.to_string(), why);
            }
        }
    }
    for p in places {
        if !out.sentences.contains_key(&p.id) && !out.failed.contains_key(&p.id) {
            out.problems.push(format!("沒有改寫 {}。", p.id));
            out.failed
                .insert(p.id.clone(), "這次沒有寫出改寫的句子。".to_string());
        }
    }
    out
}

// ---------------------------------------------------------------- glosses in content (pure)

/// Whether the sheet prints `base` anywhere (any level of the list counts).
pub(super) fn prints(sheet: &Sheet, lex: &Lexicon, base: &str) -> bool {
    let text = text_units(sheet)
        .into_iter()
        .map(|u| u.text)
        .collect::<Vec<_>>()
        .join("\n");
    !text.trim().is_empty() && words_above(&text, lex, 0).iter().any(|b| b == base)
}

/// The block whose Glossary explains `base` in `level`: the first block that prints it, or the
/// first printed block when only the title or the objectives have it; `None` when the version
/// does not print it.
pub fn gloss_block(
    title: &str,
    content: &Content,
    level: Level,
    lex: &Lexicon,
    base: &str,
) -> Option<String> {
    let sheet = project(title, content, level, Audience::Student);
    if !prints(&sheet, lex, base) {
        return None;
    }
    let one = |b: &crate::worksheet::assemble::SheetBlock| Sheet {
        title: String::new(),
        objectives: Vec::new(),
        blocks: vec![b.clone()],
        last_page: None,
        ..sheet.clone()
    };
    let found = sheet
        .all_blocks()
        .find(|b| prints(&one(b), lex, base))
        .or(sheet.blocks.first())
        .map(|b| b.id.clone());
    found
}

/// Puts `gloss` in the Glossary of the block that should explain `base` in each of `levels`
/// (and takes those levels off any other entry for the word). Returns the blocks changed.
pub fn add_gloss(
    title: &str,
    content: &mut Content,
    levels: &[Level],
    lex: &Lexicon,
    base: &str,
    gloss: &Gloss,
) -> BTreeSet<String> {
    let mut changed = BTreeSet::new();
    for &level in levels {
        let Some(target) = gloss_block(title, content, level, lex, base) else {
            continue;
        };
        for b in &mut content.blocks {
            let before = b.glosses.clone();
            if b.id == target {
                match b
                    .glosses
                    .iter_mut()
                    .find(|g| g.word.eq_ignore_ascii_case(base))
                {
                    Some(g) => {
                        g.pos = gloss.pos.clone();
                        g.meaning_zh = gloss.meaning_zh.clone();
                        g.definition_en = gloss.definition_en.clone();
                        g.origin = gloss.origin;
                        if !g.levels.contains(&level) {
                            g.levels.push(level);
                        }
                    }
                    None => b.glosses.push(Gloss {
                        levels: vec![level],
                        ..gloss.clone()
                    }),
                }
            } else {
                for g in b
                    .glosses
                    .iter_mut()
                    .filter(|g| g.word.eq_ignore_ascii_case(base))
                {
                    g.levels.retain(|l| *l != level);
                }
                b.glosses.retain(|g| !g.levels.is_empty());
            }
            if b.glosses != before {
                changed.insert(b.id.clone());
            }
        }
    }
    changed
}

/// After 換字: a Glossary entry for `base` stays only in the versions that still print it.
pub fn prune_glosses(
    title: &str,
    content: &mut Content,
    lex: &Lexicon,
    base: &str,
) -> BTreeSet<String> {
    let still: Vec<Level> = content
        .levels
        .clone()
        .into_iter()
        .filter(|l| prints(&project(title, content, *l, Audience::Student), lex, base))
        .collect();
    let mut changed = BTreeSet::new();
    for b in &mut content.blocks {
        let before = b.glosses.clone();
        for g in b
            .glosses
            .iter_mut()
            .filter(|g| g.word.eq_ignore_ascii_case(base))
        {
            g.levels.retain(|l| still.contains(l));
        }
        b.glosses.retain(|g| !g.levels.is_empty());
        if b.glosses != before {
            changed.insert(b.id.clone());
        }
    }
    changed
}
