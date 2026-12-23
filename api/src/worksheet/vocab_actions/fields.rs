//! Finding the texts 換字 may change and the sentences in them.

use serde::{Deserialize, Serialize};

use crate::vocabulary::{self, Lexicon};
use crate::worksheet::assemble::{block_name, frame_shown, hint_shown, project, Sheet};
use crate::worksheet::vocab::{self};
use crate::worksheet::{Audience, Content, Level, ScaffoldType};

// ---------------------------------------------------------------- the texts 換字 may change

/// Which text of a block a sentence is in.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FieldPart {
    Title,
    Instructions,
    /// A step of a procedural scaffold (`id` = scaffold, `index` = step).
    Step,
    /// A verbal or instructional scaffold's text (`id` = scaffold).
    Support,
    /// A question (`id` = item).
    Prompt,
    /// A choice (`id` = item, `index`).
    Option,
    /// A 表格整理 column heading (`id` = item, `index`).
    TableHeading,
    /// A 圖像組織 question's organizer title (`id` = item).
    OrganizerTitle,
    /// A 圖像組織 section label: a column heading, row label or box name (`id` = item, `index` =
    /// section). The centre word and the cells (pre-filled text, answers) are never changed.
    OrganizerLabel,
    /// The question's hint, in the version that prints it (`id` = item; see
    /// [`hint_shown`]: the lowest of the worksheet's versions, for a question without versions
    /// of its own).
    Hint,
    /// The question's own sentence frame (`id` = item).
    Frame,
    /// A line of this version's support under a question (`id` = item, `index`).
    TierSupport,
    /// A line of this version's 怎麼開始 (`id` = item, `index`).
    Start,
    /// This version's 怎麼分享 (`id` = item).
    Share,
}

/// Where a text 換字 may change is in the worksheet content.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FieldKey {
    pub block: String,
    pub part: FieldPart,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
}

pub(super) fn changeable_support(kind_type: ScaffoldType, kind: &str) -> bool {
    kind_type != ScaffoldType::Procedural
        && kind != crate::worksheet::assemble::KIND_SIMPLIFIED
        && kind != crate::worksheet::KIND_WORD_LIST
}

/// The text at `key` when `level` prints it and 換字 may change it.
pub fn field_mut<'a>(
    content: &'a mut Content,
    level: Level,
    key: &FieldKey,
) -> Option<&'a mut String> {
    let levels = content.levels.clone();
    let as_written = content.differentiated_from.is_some();
    let b = content
        .blocks
        .iter_mut()
        .find(|b| b.enabled && b.id == key.block)?;
    let id = key.id.as_deref();
    match key.part {
        FieldPart::Title => Some(&mut b.title),
        FieldPart::Instructions => Some(&mut b.instructions),
        FieldPart::Step | FieldPart::Support => {
            let s = b
                .scaffolds
                .iter_mut()
                .find(|s| Some(s.id.as_str()) == id && s.levels.contains(&level))?;
            if key.part == FieldPart::Step {
                if s.kind_type != ScaffoldType::Procedural {
                    return None;
                }
                s.steps.get_mut(key.index?)
            } else if changeable_support(s.kind_type, &s.kind) {
                Some(&mut s.content)
            } else {
                None
            }
        }
        _ => {
            let it = b
                .items
                .iter_mut()
                .find(|i| Some(i.id.as_str()) == id && i.levels.contains(&level))?;
            match key.part {
                // The wording this version prints: its own, else the question's.
                FieldPart::Prompt => match it
                    .tiers
                    .iter()
                    .position(|t| t.level == level && !t.prompt.trim().is_empty())
                {
                    Some(at) => Some(&mut it.tiers[at].prompt),
                    None => Some(&mut it.prompt),
                },
                FieldPart::Option => {
                    let count = it.options.len();
                    match it
                        .tiers
                        .iter()
                        .position(|t| t.level == level && t.options.len() == count)
                    {
                        Some(at) => it.tiers[at].options.get_mut(key.index?),
                        None => it.options.get_mut(key.index?),
                    }
                }
                FieldPart::Start => it
                    .tiers
                    .iter_mut()
                    .find(|t| t.level == level)?
                    .start
                    .get_mut(key.index?),
                FieldPart::Share => it
                    .tiers
                    .iter_mut()
                    .find(|t| t.level == level)
                    .map(|t| &mut t.share),
                FieldPart::TableHeading => it.table.as_mut()?.columns.get_mut(key.index?),
                // Only while the question prints its organizer (its format is 圖像組織).
                FieldPart::OrganizerTitle | FieldPart::OrganizerLabel => {
                    it.printed_organizer()?;
                    let org = it.organizer.as_mut()?;
                    if key.part == FieldPart::OrganizerTitle {
                        Some(&mut org.title)
                    } else {
                        org.sections.get_mut(key.index?).map(|s| &mut s.label)
                    }
                }
                FieldPart::Hint
                    if it.tier(level).is_none() && (as_written || hint_shown(level, &levels)) =>
                {
                    Some(&mut it.hint)
                }
                FieldPart::Frame
                    if it.tier(level).is_none() && (as_written || frame_shown(level, &levels)) =>
                {
                    Some(&mut it.frame)
                }
                FieldPart::TierSupport => it
                    .tiers
                    .iter_mut()
                    .find(|t| t.level == level)?
                    .support
                    .get_mut(key.index?),
                _ => None,
            }
        }
    }
}

/// Every text `level` prints that 換字 may change, with where it is: block titles and
/// instructions, steps, supports (not a simplified text or a word bank), and this version's
/// questions, options, table headings, hints and support lines (not word banks). Shared texts
/// change in every version that prints them.
pub fn changeable_fields(content: &Content, level: Level) -> Vec<(FieldKey, String)> {
    let mut out = Vec::new();
    for b in content.blocks.iter().filter(|b| b.enabled) {
        let key = |part, id: Option<&str>, index| FieldKey {
            block: b.id.clone(),
            part,
            id: id.map(str::to_string),
            index,
        };
        out.push((key(FieldPart::Title, None, None), b.title.clone()));
        out.push((
            key(FieldPart::Instructions, None, None),
            b.instructions.clone(),
        ));
        for s in b.scaffolds.iter().filter(|s| s.levels.contains(&level)) {
            if s.kind_type == ScaffoldType::Procedural {
                for (i, step) in s.steps.iter().enumerate() {
                    out.push((key(FieldPart::Step, Some(&s.id), Some(i)), step.clone()));
                }
            } else if changeable_support(s.kind_type, &s.kind) {
                out.push((
                    key(FieldPart::Support, Some(&s.id), None),
                    s.content.clone(),
                ));
            }
        }
        for it in b.items.iter().filter(|i| i.levels.contains(&level)) {
            let id = Some(it.id.as_str());
            let tier = it.tier(level);
            let prompt = tier
                .map(|t| &t.prompt)
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(&it.prompt);
            out.push((key(FieldPart::Prompt, id, None), prompt.clone()));
            let options = tier
                .map(|t| &t.options)
                .filter(|o| o.len() == it.options.len())
                .unwrap_or(&it.options);
            for (i, o) in options.iter().enumerate() {
                out.push((key(FieldPart::Option, id, Some(i)), o.clone()));
            }
            for (i, c) in it.table.iter().flat_map(|t| t.columns.iter()).enumerate() {
                out.push((key(FieldPart::TableHeading, id, Some(i)), c.clone()));
            }
            if let Some(org) = it.printed_organizer() {
                out.push((key(FieldPart::OrganizerTitle, id, None), org.title.clone()));
                for (i, s) in org.sections.iter().enumerate() {
                    out.push((key(FieldPart::OrganizerLabel, id, Some(i)), s.label.clone()));
                }
            }
            let as_written = content.differentiated_from.is_some();
            if it.tier(level).is_none() && (as_written || hint_shown(level, &content.levels)) {
                out.push((key(FieldPart::Hint, id, None), it.hint.clone()));
            }
            if it.tier(level).is_none()
                && (as_written || frame_shown(level, &content.levels))
                && !it.frame.trim().is_empty()
            {
                out.push((key(FieldPart::Frame, id, None), it.frame.clone()));
            }
            for t in it.tiers.iter().filter(|t| t.level == level) {
                for (i, line) in t.start.iter().enumerate() {
                    out.push((key(FieldPart::Start, id, Some(i)), line.clone()));
                }
                for (i, line) in t.support.iter().enumerate() {
                    out.push((key(FieldPart::TierSupport, id, Some(i)), line.clone()));
                }
                if !t.share.trim().is_empty() {
                    out.push((key(FieldPart::Share, id, None), t.share.clone()));
                }
            }
        }
    }
    out
}

/// Where a text is, in the teacher's words: 「A 活動 · 第 4 題」.
pub(super) fn label_of(sheet: &Sheet, content: &Content, key: &FieldKey) -> String {
    let Some(sb) = sheet.blocks.iter().find(|b| b.id == key.block) else {
        return String::new();
    };
    let name = block_name(sb);
    let no = || {
        sb.items
            .iter()
            .find(|i| Some(i.id.as_str()) == key.id.as_deref())
            .map(|i| i.no)
            .unwrap_or_default()
    };
    let n = key.index.unwrap_or_default() + 1;
    let what = match key.part {
        FieldPart::Title => "標題".to_string(),
        FieldPart::Instructions => "作答指示".to_string(),
        FieldPart::Step => format!("步驟 {n}"),
        FieldPart::Support => content
            .block(&key.block)
            .and_then(|b| {
                b.scaffolds
                    .iter()
                    .find(|s| Some(s.id.as_str()) == key.id.as_deref())
            })
            .map(|s| s.kind.clone())
            .unwrap_or_else(|| "鷹架".to_string()),
        FieldPart::Prompt => format!("第 {} 題", no()),
        FieldPart::Option => format!("第 {} 題選項 {n}", no()),
        FieldPart::TableHeading => format!("第 {} 題表格欄位 {n}", no()),
        FieldPart::OrganizerTitle => format!("第 {} 題圖像組織標題", no()),
        FieldPart::OrganizerLabel => format!("第 {} 題圖像組織標籤 {n}", no()),
        FieldPart::Hint => format!("第 {} 題提示", no()),
        FieldPart::Frame => format!("第 {} 題句型框架", no()),
        FieldPart::TierSupport => format!("第 {} 題支持", no()),
        FieldPart::Start => format!("第 {} 題怎麼開始 {n}", no()),
        FieldPart::Share => format!("第 {} 題怎麼分享", no()),
    };
    format!("{name} · {what}")
}

/// One sentence 換字 rewrites: where it is, the sentence (`start..end`, in characters of the
/// text), and the words to avoid in it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Place {
    /// `p1`, `p2` … in worksheet order (the model's ids).
    pub id: String,
    pub field: FieldKey,
    /// 「A 活動 · 第 1 題」
    pub place: String,
    pub start: usize,
    pub end: usize,
    pub original: String,
    /// The chosen words it has (base forms).
    pub bases: Vec<String>,
}

pub(super) fn is_sentence_end(chars: &[char], i: usize) -> bool {
    matches!(chars[i], '.' | '!' | '?')
        && chars
            .get(i + 1)
            .is_none_or(|c| c.is_whitespace() || matches!(c, '"' | '”' | '’' | ')' | '\''))
}

/// The sentence around `start..end` (character offsets): from after the previous sentence end
/// or line break to its own end mark (with a closing quote or bracket), or the line's end.
pub fn sentence_span(chars: &[char], start: usize, end: usize) -> (usize, usize) {
    let mut s = start;
    while s > 0 && chars[s - 1] != '\n' && !is_sentence_end(chars, s - 1) {
        s -= 1;
    }
    while s < start && chars[s].is_whitespace() {
        s += 1;
    }
    let mut e = end;
    while e < chars.len() && chars[e] != '\n' {
        if is_sentence_end(chars, e) {
            e += 1;
            while e < chars.len() && matches!(chars[e], '"' | '”' | '’' | ')' | '\'') {
                e += 1;
            }
            break;
        }
        e += 1;
    }
    while e > end && chars[e - 1].is_whitespace() {
        e -= 1;
    }
    (s, e)
}

/// Every sentence `level` prints that has one of `bases` where 換字 may change it (not quoted).
/// A sentence with two of the words is one place.
pub fn collect_places(
    title: &str,
    content: &Content,
    level: Level,
    lex: &Lexicon,
    target: u8,
    bases: &[String],
) -> Vec<Place> {
    let sheet = project(title, content, level, Audience::Student);
    let mut out: Vec<Place> = Vec::new();
    for (key, text) in changeable_fields(content, level) {
        if text.trim().is_empty() {
            continue;
        }
        let analysis = vocabulary::analyze(&text, lex, target);
        let chars: Vec<char> = text.chars().collect();
        let mut line_starts = vec![0usize];
        line_starts.extend(
            chars
                .iter()
                .enumerate()
                .filter(|(_, c)| **c == '\n')
                .map(|(i, _)| i + 1),
        );
        let mut spans: Vec<(usize, usize, Vec<String>)> = Vec::new();
        for base in bases {
            let Some(entry) = analysis.above_target.iter().find(|a| &a.base == base) else {
                continue;
            };
            for p in &entry.positions {
                let Some(line_start) = line_starts.get(p.line.saturating_sub(1)) else {
                    continue;
                };
                let start = line_start + p.col.saturating_sub(1);
                let end = start + p.form.chars().count();
                if end > chars.len() || vocab::quoted(&chars, start, end) {
                    continue;
                }
                let (s, e) = sentence_span(&chars, start, end);
                match spans.iter_mut().find(|x| x.0 == s && x.1 == e) {
                    Some(x) if !x.2.contains(base) => x.2.push(base.clone()),
                    Some(_) => {}
                    None => spans.push((s, e, vec![base.clone()])),
                }
            }
        }
        spans.sort_by_key(|x| x.0);
        for (start, end, found) in spans {
            out.push(Place {
                id: format!("p{}", out.len() + 1),
                field: key.clone(),
                place: label_of(&sheet, content, &key),
                start,
                end,
                original: chars[start..end].iter().collect(),
                bases: found,
            });
        }
    }
    out
}
