//! A template block's support boxes.

use super::items::{organizer_of, table_of, FRAME_PREFIX_NOTE};
use super::objective::objective_check;
use super::section::{
    described, finish_section, item_checks, names_a_resource, section_core,
    syllable_answer_from_dictionary,
};
use super::{
    clean, clean_all, clean_prompt, greeting_frame, open_format, sentence_frame_only,
    split_directions, split_frames, verbatim_piece, CleanSection, CleanSectionItem, Eval,
    ObjectiveCopy, SectionCtx, Tally, CHECK_NOT_AN_OBJECTIVE,
};
use crate::syllables;
use crate::text::clip_chars;
use crate::text::norm;
use crate::worksheet::template::{SupportRole, WsTemplateSupport};
use crate::worksheet::Bloom;
use crate::worksheet::{ScaffoldType, ANSWER_FORMATS, FMT_SHORT, KIND_FRAMES};

// ---------------------------------------------------------------- a template block's support boxes

const TEMPLATE_SECTION_CHECKS: [&str; 10] = [
    "labels_from_spec_sets",
    "items_wellformed",
    "organizer_wellformed",
    "answer_not_in_prompt",
    CHECK_NOT_AN_OBJECTIVE,
    "item_count_within_template",
    "has_items",
    "no_invented_material",
    "syllables_match_dictionary",
    "supports_wellformed",
];

/// One support box of a template block, checked: what it prints as, under which heading.
#[derive(Debug, Clone, PartialEq)]
pub struct CleanSupport {
    /// The sample's heading; `None` prints the kind's own heading (a template read before
    /// supports, or a box of frames the code had to add).
    pub heading: Option<String>,
    /// What the box is for (`None`: a kind no role prints as).
    pub role: Option<SupportRole>,
    pub kind_type: ScaffoldType,
    pub kind: String,
    pub lines: Vec<String>,
}

impl CleanSupport {
    fn of_role(heading: Option<String>, role: SupportRole) -> Self {
        Self {
            heading,
            role: Some(role),
            kind_type: role.kind_type(),
            kind: role.kind().to_string(),
            lines: Vec::new(),
        }
    }

    fn is_frames(&self) -> bool {
        self.kind == KIND_FRAMES
    }

    /// What the box is called in a message to the model.
    fn name(&self) -> String {
        self.heading.clone().unwrap_or_else(|| self.kind.clone())
    }
}

/// A checked template block: its text and items, and its support boxes in print order.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateSection {
    pub section: CleanSection,
    pub supports: Vec<CleanSupport>,
}

/// What a template block's support boxes are checked against.
pub struct SupportsCtx<'a> {
    /// The section's boxes, in the sample's order. Empty for a template read before supports:
    /// the block's one scaffold (`scaffold` lines) is then of the `legacy` kind.
    pub supports: &'a [WsTemplateSupport],
    pub legacy: (ScaffoldType, &'a str),
}

fn same_heading(a: &str, b: &str) -> bool {
    norm(a).to_lowercase() == norm(b).to_lowercase()
}

/// Checks a block generated from a template section like [`evaluate_section`], and its support
/// boxes: one box per box of the section (its lines, under the section's heading), or the one
/// scaffold of a template read before supports. Every box holds what its role says
/// (`supports_wellformed`): directions written in a box of sentence frames go to a Directions box
/// (the section's, or a new one before the frames), frames written among directions go to the
/// frames; a box the section has but the output left empty is reported. A question that is a
/// greeting-led frame for sharing aloud (「Hi! In Paragraph 2, …」, also wrapped in a task such as
/// 「Write … using the frame: …」) or only a sentence frame fails `items_wellformed` and leaves
/// the numbering: the greeting frame goes into the sharing-frame box, the other into a box of
/// sentence frames (as [`crate::worksheet::assemble::lift_frames`] does it, the question it
/// supports keeps its place). Boxes left empty are not printed.
pub fn evaluate_template_section(
    raw: &crate::worksheet::template::RawSectionOut,
    ctx: &SectionCtx<'_>,
    sup: &SupportsCtx<'_>,
) -> Eval<TemplateSection> {
    let mut t = Tally::new(TEMPLATE_SECTION_CHECKS);
    let (mut out, syllable_section) = section_core(raw, ctx, &mut t);
    let mut supports = supports_of(raw, &out.scaffold, sup, syllable_section, ctx, &mut t);
    sort_supports(&mut supports, &mut t);
    lift_template_frames(&mut out.items, &mut supports, ctx.passage, &mut t);
    if !sup.supports.is_empty() {
        report_empty_boxes(&supports, &mut t);
    }
    supports.retain(|s| !s.lines.is_empty());
    finish_section(out, ctx, t, |section| TemplateSection { section, supports })
}

/// The boxes as written: one per box of the section (matched by heading, else by position), or
/// the legacy scaffold. Each line is cleaned and checked like the block's own text.
fn supports_of(
    raw: &crate::worksheet::template::RawSectionOut,
    scaffold: &str,
    sup: &SupportsCtx<'_>,
    syllable_section: bool,
    ctx: &SectionCtx<'_>,
    t: &mut Tally,
) -> Vec<CleanSupport> {
    let mut checked = |lines: &[String]| -> Vec<String> {
        lines
            .iter()
            .map(|l| {
                let mut l = clean(l);
                section_text_checks([("supports", &mut l)], syllable_section, ctx, t);
                l
            })
            .filter(|l| !l.is_empty())
            .collect()
    };
    if sup.supports.is_empty() {
        let (kind_type, kind) = sup.legacy;
        let lines: Vec<String> = scaffold.lines().map(str::to_string).collect();
        return vec![CleanSupport {
            heading: None,
            role: SupportRole::of_kind(kind),
            kind_type,
            kind: kind.to_string(),
            lines: checked(&lines),
        }];
    }
    let mut used = vec![false; raw.supports.len()];
    let mut out = Vec::new();
    for (i, ts) in sup.supports.iter().enumerate() {
        let pick = raw
            .supports
            .iter()
            .enumerate()
            .position(|(j, r)| !used[j] && same_heading(&r.heading, &ts.heading))
            .or_else(|| (i < used.len() && !used[i]).then_some(i));
        let lines = match pick {
            Some(j) => {
                used[j] = true;
                checked(&raw.supports[j].lines)
            }
            None => Vec::new(),
        };
        let mut b = CleanSupport::of_role(Some(ts.heading.clone()), ts.role);
        b.lines = lines;
        out.push(b);
    }
    out
}

/// Every box holds what its role says: directions out of the boxes of frames, frames out of the
/// boxes of directions, each to a box of its own (see [`evaluate_template_section`]). A box of
/// the section that is still empty is reported (the sample prints it).
fn sort_supports(supports: &mut Vec<CleanSupport>, t: &mut Tally) {
    // A greeting-led frame belongs in the sharing-frame box, whatever box it was written in
    // (a template read before supports wrote it in its one scaffold, e.g. 「Words in context:
    // Sentence Frame: Hi! …」). Sent back only when the section has that box to write it in.
    let has_sharing = supports
        .iter()
        .any(|s| s.role == Some(SupportRole::SharingFrame));
    let mut greetings: Vec<(String, String)> = Vec::new();
    for s in supports.iter_mut().filter(|s| {
        s.role != Some(SupportRole::SharingFrame) && s.kind_type != ScaffoldType::Procedural
    }) {
        let name = s.name();
        let mut kept = Vec::new();
        for line in std::mem::take(&mut s.lines) {
            match greeting_frame(&line, "") {
                Some(frame) => greetings.push((name.clone(), frame)),
                None => kept.push(line),
            }
        }
        s.lines = kept;
    }
    for (name, frame) in greetings {
        let problem = format!(
            "「{name}」裡寫了口頭分享用的句型（「{}」）：Hi! 開頭的分享句型寫在分享句型的提示框。",
            clip_chars(&frame, 80)
        );
        let repair = "分享句型移到分享句型方框";
        if has_sharing {
            t.fail("supports_wellformed", problem, repair);
        } else {
            t.fixed("supports_wellformed", problem, repair);
        }
        push_new(&mut frame_box(supports, true).lines, frame);
    }
    let mut directions: Vec<String> = Vec::new();
    for s in supports.iter_mut().filter(|s| s.is_frames()) {
        let (frames, moved) = split_frames(&s.lines);
        if !moved.is_empty() {
            t.fail(
                "supports_wellformed",
                format!(
                    "「{}」是句型框架，卻寫了作答步驟（「{}」）：句型框架只寫有空格 ______ 讓學生完成的句子，不要寫步驟或「Use this frame:」；步驟寫在 Directions（directions）的提示框。",
                    s.name(),
                    clip_chars(&moved.join(" "), 100)
                ),
                "步驟移到 Directions 方框",
            );
            directions.extend(moved);
        }
        s.lines = frames;
    }
    let mut frames: Vec<String> = Vec::new();
    for s in supports
        .iter_mut()
        .filter(|s| s.kind_type == ScaffoldType::Procedural)
    {
        let (steps, moved) = split_directions(&s.lines);
        if !moved.is_empty() {
            t.fail(
                "supports_wellformed",
                format!(
                    "「{}」是作答步驟，卻寫了句型框架（「{}」）：步驟只寫簡短的祈使句，不要有空格；句型框架寫在句型框架的提示框。",
                    s.name(),
                    clip_chars(&moved.join(" "), 100)
                ),
                "句型框架移到句型框架方框",
            );
            frames.extend(moved);
        }
        s.lines = steps;
    }
    if !directions.is_empty() {
        let at = match supports
            .iter()
            .position(|s| s.kind_type == ScaffoldType::Procedural)
        {
            Some(at) => at,
            None => {
                let at = supports.iter().position(|s| s.is_frames()).unwrap_or(0);
                supports.insert(
                    at,
                    CleanSupport::of_role(
                        Some(SupportRole::Directions.default_heading().to_string()),
                        SupportRole::Directions,
                    ),
                );
                at
            }
        };
        for d in directions {
            push_new(&mut supports[at].lines, d);
        }
    }
    for f in frames {
        match greeting_frame(&f, "") {
            Some(g) => push_new(&mut frame_box(supports, true).lines, g),
            None => push_new(&mut frame_box(supports, false).lines, f),
        }
    }
}

/// A box of the section that is still empty is reported (the sample prints it); it is not
/// printed.
fn report_empty_boxes(supports: &[CleanSupport], t: &mut Tally) {
    for s in supports.iter().filter(|s| s.lines.is_empty()) {
        t.fail(
            "supports_wellformed",
            format!(
                "「{}」這個提示框沒有內容；原學習單在這一區有這個提示框，要依它的用途寫出來。",
                s.name()
            ),
            "這個提示框不印",
        );
    }
}

/// Adds `line` unless the box already has it.
pub(super) fn push_new(lines: &mut Vec<String>, line: String) {
    if !lines.iter().any(|l| norm(l) == norm(&line)) {
        lines.push(line);
    }
}

/// The box a frame goes into: the sharing-frame box for a greeting-led frame, otherwise the box
/// of sentence frames (any box of frames that is not for sharing). One the section does not have
/// is added at the end: 「Sentence Frame for Sharing」, or a box under the kind's own heading.
fn frame_box(supports: &mut Vec<CleanSupport>, sharing: bool) -> &mut CleanSupport {
    let at = if sharing {
        supports
            .iter()
            .position(|s| s.role == Some(SupportRole::SharingFrame))
    } else {
        supports
            .iter()
            .position(|s| s.role == Some(SupportRole::SentenceFrame))
            .or_else(|| {
                supports
                    .iter()
                    .position(|s| s.is_frames() && s.role != Some(SupportRole::SharingFrame))
            })
    };
    let at = match at {
        Some(at) => at,
        None => {
            supports.push(if sharing {
                CleanSupport::of_role(
                    Some(SupportRole::SharingFrame.default_heading().to_string()),
                    SupportRole::SharingFrame,
                )
            } else {
                CleanSupport::of_role(None, SupportRole::SentenceFrame)
            });
            supports.len() - 1
        }
    };
    &mut supports[at]
}

/// Frames written as questions leave the numbering (see [`evaluate_template_section`]). The
/// sharing-frame box gets the first greeting frame only when it has none of its own (the model
/// wrote the frame twice otherwise).
fn lift_template_frames(
    items: &mut Vec<CleanSectionItem>,
    supports: &mut Vec<CleanSupport>,
    passage: &str,
    t: &mut Tally,
) {
    let open = |i: &CleanSectionItem| open_format(Some(&i.answer_format));
    let mut kept: Vec<CleanSectionItem> = Vec::new();
    for (k, mut item) in std::mem::take(items).into_iter().enumerate() {
        let iname = format!("第 {} 題", k + 1);
        if let Some(frame) = greeting_frame(&item.prompt, passage) {
            let b = frame_box(supports, true);
            t.fail(
                "items_wellformed",
                format!(
                    "{iname}（「{}」）是口頭分享用的句型框架，不是題目：寫在「{}」的提示框（不編題號），不要寫成一題，也不要包成「Write … using the frame: …」「Complete the analysis paragraph: …」這樣的題目；題目不要用 Hi!、Hello! 這類招呼語開頭。",
                    clip_chars(&item.prompt, 80),
                    b.name()
                ),
                "移出題號，印在分享句型的方框（不編號）",
            );
            if b.lines.is_empty() {
                b.lines.push(frame);
            }
            continue;
        }
        if sentence_frame_only(&item.prompt, passage) {
            t.fail(
                "items_wellformed",
                format!(
                    "{iname} 只有句型框架（「{}」），沒有題目：句型框架是語言鷹架，不是一題，寫在句型框架的提示框；prompt 要換成一題針對課文內容的題目，寫出要學生做什麼（完整的題目或指示）；{FRAME_PREFIX_NOTE}。",
                    clip_chars(&item.prompt, 80)
                ),
                "句型框架移出題號，印在這一區的句型框架方框（不編號）",
            );
            push_new(&mut frame_box(supports, false).lines, item.prompt.clone());
            if kept.last().is_some_and(open) {
                continue;
            }
            item.prompt = crate::worksheet::frames::FRAME_TASK.to_string();
            if !open(&item) {
                item.answer_format = FMT_SHORT.to_string();
                item.options.clear();
                item.organizer = None;
            }
            kept.push(item);
            continue;
        }
        kept.push(item);
    }
    *items = kept;
}

/// The checks of a section's own text: in a section about syllables, the dictionary's division
/// in the instructions and scaffold (an example there, "e.g., be-hav-ior", is a division too);
/// in a section that needs the teacher's material, no named or invented resource (cleared).
pub(super) fn section_text_checks<const N: usize>(
    fields: [(&str, &mut String); N],
    syllable_section: bool,
    ctx: &SectionCtx<'_>,
    t: &mut Tally,
) {
    for (what, field) in fields {
        if syllable_section && what != "title" {
            let (fixed, corrections) = syllables::correct(field);
            if !corrections.is_empty() {
                t.fixed(
                    "syllables_match_dictionary",
                    format!("{what} 的音節劃分與字典不同：{}", described(&corrections)),
                    "依字典改正",
                );
                *field = fixed;
            }
        }
        if ctx.needs_external && names_a_resource(field) {
            t.fail(
                "no_invented_material",
                format!("{what} 寫出了外部素材（網址或影片網站）；這一區的素材要由教師提供，不可以寫出或編造。"),
                "清空這個欄位",
            );
            field.clear();
        }
    }
}

/// One generated item, cleaned and checked like every item of a template section (fixed
/// answer-format label, well-formed, no answer in the stem, no invented resource, the
/// dictionary's syllables); `None` when it failed (recorded in `t`). An answer quoted from the
/// material gets that quote as its evidence.
pub(super) fn section_item(
    it: &crate::worksheet::template::RawOutItem,
    iname: &str,
    syllable_section: bool,
    (ctx, copy): (&SectionCtx<'_>, &ObjectiveCopy<'_>),
    t: &mut Tally,
) -> Option<CleanSectionItem> {
    let format = it.answer_format.trim().to_string();
    if !ANSWER_FORMATS.contains(&format.as_str()) {
        t.fail(
            "labels_from_spec_sets",
            format!(
                "{iname} 的 answer_format「{}」不在允許的清單內。",
                it.answer_format
            ),
            "拿掉這一題",
        );
        return None;
    }
    let mut item = CleanSectionItem {
        answer_format: format,
        prompt: clean_prompt(&it.prompt),
        options: clean_all(&it.options),
        answer: clean(&it.answer),
        evidence: None,
        // A label outside the fixed set (a provider that ignores the schema) is dropped.
        bloom: it.bloom.as_deref().and_then(Bloom::parse),
        organizer: None,
        table: None,
    };
    if !item_checks(&mut item, iname, t) {
        return None;
    }
    if !objective_check(
        (&item.answer_format, &item.prompt, &item.answer),
        iname,
        copy,
        t,
    ) {
        return None;
    }
    // A template may be in Chinese; a revision (no organizer in its schema) keeps the stored one.
    item.organizer = organizer_of(
        &item.answer_format,
        it.organizer.as_ref(),
        iname,
        (false, false, false),
        t,
    );
    // The revision's schema has no table (asked: false); a template section's has one.
    item.table = table_of(
        &item.answer_format,
        it.table.as_ref(),
        &item.prompt,
        iname,
        (ctx.english_tables, ctx.tables_asked),
        t,
    );
    if ctx.needs_external {
        let texts = std::iter::once(&item.prompt).chain(item.options.iter());
        if texts.into_iter().any(|x| names_a_resource(x)) {
            t.fail(
                "no_invented_material",
                format!(
                    "{iname} 寫出了外部素材（網址或影片網站）；題目只能留空位給教師提供的素材。"
                ),
                "拿掉這一題",
            );
            return None;
        }
    } else {
        item.evidence = verbatim_piece(&item.answer, ctx.passage);
    }
    let about_syllables = syllable_section || syllables::mentions_syllables(&item.prompt);
    if about_syllables && !syllable_answer_from_dictionary(&mut item, iname, t) {
        return None;
    }
    Some(item)
}
