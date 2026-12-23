//! The overlay teacher version of a worksheet with several versions (issue #289): one version
//! printed for the teacher with every support it adds over another (the base) marked by kind,
//! and a summary card on top. Teachers had two separate PDFs and compared them page by page to
//! find what the more supported version added.

use serde::Serialize;

use super::{project, Sheet, SheetItem, SheetSupport, SupportLayout};
use crate::worksheet::tiered::version_code;
use crate::worksheet::SupportKind;
use crate::worksheet::{Audience, Content, Level, KIND_EXAMPLE, KIND_WORD_LIST};

/// The kinds of support the overlay marks, in the order the summary counts them.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AddedKind {
    Hint,
    Organizer,
    Example,
    Checklist,
    Gloss,
}

impl AddedKind {
    pub const ALL: [Self; 5] = [
        Self::Hint,
        Self::Organizer,
        Self::Example,
        Self::Checklist,
        Self::Gloss,
    ];

    /// The kind in the teacher's words: 「提示」.
    pub fn label(self) -> &'static str {
        match self {
            Self::Hint => "提示",
            Self::Organizer => "組織圖",
            Self::Example => "範例",
            Self::Checklist => "檢核表",
            Self::Gloss => "語詞說明",
        }
    }

    /// The counter word of the summary: 「提示 22 則」「組織圖 4 個」.
    fn unit(self) -> &'static str {
        match self {
            Self::Hint | Self::Gloss => "則",
            Self::Organizer => "個",
            Self::Example => "篇",
            Self::Checklist => "份",
        }
    }

    /// The icon the preview and DOCX print before the kind (the PDF fonts have no emoji: the
    /// PDF prints the label in a colour instead).
    pub fn icon(self) -> &'static str {
        match self {
            Self::Hint => "💡",
            Self::Organizer => "🗂",
            Self::Example => "📝",
            Self::Checklist => "✅",
            Self::Gloss => "📖",
        }
    }

    /// The kind of a block's support box.
    fn of_support(s: &SheetSupport) -> Self {
        match (&s.layout, s.kind.as_str()) {
            (Some(SupportLayout::Checklist { .. }), _) => Self::Checklist,
            (Some(SupportLayout::Fields { .. }), _) => Self::Organizer,
            (_, "圖像組織" | "部分完成的大綱或內容") => Self::Organizer,
            (_, k) if k == KIND_EXAMPLE => Self::Example,
            (_, k)
                if k == KIND_WORD_LIST
                    || k == "透過上下文解釋詞義"
                    || k == "標示關鍵概念或字彙" =>
            {
                Self::Gloss
            }
            _ => Self::Hint,
        }
    }
}

/// The part of a question a mark is on.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AddedPart {
    Start,
    Hint,
    Frame,
    Support,
    Share,
    Organizer,
}

/// A support the version adds on one question: where it prints and what kind it is.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct AddedMark {
    pub part: AddedPart,
    pub kind: AddedKind,
}

/// One line of the summary: 「💡 提示 22 則」.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OverlayCount {
    pub kind: AddedKind,
    pub icon: &'static str,
    pub label: &'static str,
    pub count: usize,
    /// 「提示 22 則」, without the icon.
    pub text: String,
}

/// The summary card printed first on the overlay version.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OverlaySummary {
    pub base_level: Level,
    /// The base's code on paper (「C」), when the worksheet has codes.
    pub base_code: Option<String>,
    /// 「一般版（B 版）＝進階版（C 版）＋以下鷹架」.
    pub title: String,
    /// The kinds the version adds, in [`AddedKind::ALL`] order; empty when it adds none.
    pub counts: Vec<OverlayCount>,
    /// Questions that are not in both versions (the versions should have the same questions):
    /// what the teacher should know before using both in one class.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// A version's name with its code: 「一般版（B 版）」, or 「一般版」 without codes.
fn named(level: Level, code: Option<&str>) -> String {
    match code {
        Some(c) => format!("{}（{c} 版）", level.label()),
        None => level.label().to_string(),
    }
}

/// The kind a question's own support from a 差異化學習單 counts as: a word bank is a gloss, a
/// sentence starter, frame or cloze a hint.
fn tier_kind(kind: SupportKind) -> AddedKind {
    if kind == SupportKind::WordBank {
        AddedKind::Gloss
    } else {
        AddedKind::Hint
    }
}

/// The marks of one question against the same question in the base version: each support
/// part it prints that the base does not print the same way.
fn marks(it: &SheetItem, base: &SheetItem) -> Vec<AddedMark> {
    let mut out = Vec::new();
    if !it.start.is_empty() && it.start != base.start {
        out.push(AddedMark {
            part: AddedPart::Start,
            kind: AddedKind::Hint,
        });
    }
    if it.share.is_some() && it.share != base.share {
        out.push(AddedMark {
            part: AddedPart::Share,
            kind: AddedKind::Hint,
        });
    }
    if it.hint.is_some() && it.hint != base.hint {
        out.push(AddedMark {
            part: AddedPart::Hint,
            kind: AddedKind::Hint,
        });
    }
    if it.frame.is_some() && it.frame != base.frame {
        out.push(AddedMark {
            part: AddedPart::Frame,
            kind: AddedKind::Hint,
        });
    }
    if let Some(s) = it
        .support
        .as_ref()
        .filter(|s| Some(*s) != base.support.as_ref())
    {
        out.push(AddedMark {
            part: AddedPart::Support,
            kind: tier_kind(s.kind),
        });
    }
    if it.organizer.is_some() && it.organizer != base.organizer {
        out.push(AddedMark {
            part: AddedPart::Organizer,
            kind: AddedKind::Organizer,
        });
    }
    out
}

/// Marks on `sheet` (one version, for the teacher) every support it adds over `base`, and puts
/// the summary card on it. Questions and blocks are matched by id, supports by kind and text,
/// glosses by word. The card's warnings are #289's checks that can still fail on a saved
/// worksheet: a question of only one of the two versions, fewer answer lines than the base, and
/// a hint that gives the answer away ([`crate::worksheet::checks::hint_gives_away`]). The others
/// hold by construction: the stems are the same question's, a chart that repeats a table is not
/// printed, and boxes and questions are kept on one page.
pub fn overlay(sheet: &mut Sheet, title: &str, content: &Content, base: Level) {
    let base_sheet = project(title, content, base, Audience::Teacher);
    let mut counts = [0usize; 5];
    let count = |counts: &mut [usize; 5], kind: AddedKind| {
        let at = AddedKind::ALL.iter().position(|k| *k == kind).unwrap_or(0);
        counts[at] += 1;
    };
    let base_items: Vec<&SheetItem> = base_sheet.blocks.iter().flat_map(|b| &b.items).collect();
    let mut only_here = Vec::new();
    let mut fewer_lines = Vec::new();
    let mut giveaways = Vec::new();
    for b in &mut sheet.blocks {
        let base_block = base_sheet.blocks.iter().find(|x| x.id == b.id);
        for s in &mut b.supports {
            let there = base_block.is_some_and(|x| {
                x.supports
                    .iter()
                    .any(|o| o.kind == s.kind && o.content.trim() == s.content.trim())
            });
            if !there {
                let kind = AddedKind::of_support(s);
                s.added = Some(kind);
                count(&mut counts, kind);
            }
        }
        for g in &mut b.glosses {
            let there = base_block.is_some_and(|x| x.glosses.iter().any(|o| o.word == g.word));
            if !there {
                g.added = true;
                count(&mut counts, AddedKind::Gloss);
            }
        }
        for it in &mut b.items {
            match base_items.iter().find(|x| x.id == it.id) {
                Some(base_item) => {
                    it.added = marks(it, base_item);
                    for m in &it.added {
                        count(&mut counts, m.kind);
                    }
                    if it.lines < base_item.lines {
                        fewer_lines.push(it.no.to_string());
                    }
                }
                None => only_here.push(it.no.to_string()),
            }
            let answer = it.answer.as_deref().unwrap_or_default();
            if let Some(why) = it
                .hint
                .iter()
                .chain(&it.start)
                .find_map(|h| crate::worksheet::checks::hint_gives_away(h, answer))
            {
                giveaways.push(format!("第 {} 題（{why}）", it.no));
            }
        }
    }
    let here_ids: Vec<&str> = sheet
        .blocks
        .iter()
        .flat_map(|b| b.items.iter().map(|i| i.id.as_str()))
        .collect();
    let only_base: Vec<String> = base_items
        .iter()
        .filter(|i| !here_ids.contains(&i.id.as_str()))
        .map(|i| i.no.to_string())
        .collect();
    let base_code = version_code(&content.levels, &content.student_order, base);
    let base_name = named(base, base_code.as_deref());
    let here_name = named(sheet.level, sheet.version_code.as_deref());
    let mut warnings = Vec::new();
    if !only_here.is_empty() {
        warnings.push(format!(
            "第 {} 題只在{here_name}，{base_name}沒有：兩版的題號會對不上。",
            only_here.join("、")
        ));
    }
    if !only_base.is_empty() {
        warnings.push(format!(
            "{base_name}的第 {} 題在{here_name}沒有：兩版的題號會對不上。",
            only_base.join("、")
        ));
    }
    if !fewer_lines.is_empty() {
        warnings.push(format!(
            "第 {} 題在{here_name}的作答行數比{base_name}少。",
            fewer_lines.join("、")
        ));
    }
    if !giveaways.is_empty() {
        warnings.push(format!(
            "這些題目的提示可能洩漏答案，請改成只縮小範圍或提醒策略：{}。",
            giveaways.join("、")
        ));
    }
    sheet.overlay = Some(OverlaySummary {
        base_level: base,
        base_code,
        title: format!("{here_name}＝{base_name}＋以下鷹架"),
        counts: AddedKind::ALL
            .iter()
            .zip(counts)
            .filter(|(_, n)| *n > 0)
            .map(|(k, n)| OverlayCount {
                kind: *k,
                icon: k.icon(),
                label: k.label(),
                count: n,
                text: format!("{} {n} {}", k.label(), k.unit()),
            })
            .collect(),
        warnings,
    });
}
