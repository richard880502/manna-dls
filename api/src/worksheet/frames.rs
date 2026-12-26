//! Sentence-frame helpers shared by the checks and the assembly.

use crate::text::norm;
use crate::worksheet::sharing::{manners_beside_share_frames, middle_only, share_task};
use crate::worksheet::{BlockKind, Content};
// ---------------------------------------------------------------- 填空題: a blank to write in

/// The blank the prompts ask a fill-in item to show where the answer goes.
pub const BLANK: &str = "______";

/// A place to write in a prompt: three underscores or more (「______」, what every prompt asks
/// for; full-width 「＿＿＿」 too) or empty brackets 「( )」「（　）」「（）」.
pub(crate) static BLANK_MARKER: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| {
        regex::Regex::new(r"_{3,}|＿{3,}|\([ \t\x{3000}]+\)|（[ \t\x{3000}]*）")
            .expect("valid regex")
    });

/// Whether a prompt has a blank for the student to write in.
pub(crate) fn has_blank_marker(prompt: &str) -> bool {
    BLANK_MARKER.is_match(prompt)
}

// ---------------------------------------------------------------- 句型框架 written as a question

/// Words a sentence starts with when it asks the student to do something (an instruction or a
/// question word): a prompt with such a sentence is a question, even when it carries a frame.
const INSTRUCTION_WORDS: [&str; 64] = [
    "add",
    "answer",
    "ask",
    "change",
    "check",
    "choose",
    "circle",
    "compare",
    "complete",
    "copy",
    "correct",
    "create",
    "decide",
    "describe",
    "design",
    "discuss",
    "draw",
    "explain",
    "fill",
    "find",
    "finish",
    "give",
    "highlight",
    "how",
    "identify",
    "imagine",
    "introduce",
    "label",
    "list",
    "look",
    "make",
    "mark",
    "match",
    "name",
    "note",
    "number",
    "order",
    "pick",
    "practice",
    "predict",
    "present",
    "put",
    "read",
    "report",
    "respond",
    "retell",
    "rewrite",
    "say",
    "select",
    "share",
    "show",
    "sort",
    "state",
    "summarize",
    "talk",
    "tell",
    "think",
    "underline",
    "use",
    "what",
    "when",
    "where",
    "why",
    "write",
];

/// Whether `prompt` is written in the student's voice ("I …", "my …", "we …").
fn first_person(prompt: &str) -> bool {
    prompt
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’'))
        .any(|w| {
            let w = w.replace('’', "'");
            matches!(w.as_str(), "I" | "I'm" | "I've" | "I'd" | "I'll")
                || matches!(
                    w.to_lowercase().as_str(),
                    "my" | "me" | "myself" | "we" | "our"
                )
        })
}

/// Whether a sentence of `prompt` starts with an instruction or a question word.
fn gives_instruction(prompt: &str) -> bool {
    prompt
        .split(['.', '!', '?', ':', ';', '\n', '：', '。'])
        .filter_map(|sentence| {
            sentence
                .split(|c: char| !c.is_alphabetic())
                .find(|w| !w.is_empty())
                .map(str::to_lowercase)
        })
        .any(|w| INSTRUCTION_WORDS.contains(&w.as_str()))
}

/// Whether the text between the blanks of `prompt` is quoted from the material (three words or
/// more word for word): a cloze of the text, not a frame written for the student.
fn quotes_material(prompt: &str, passage: &str) -> bool {
    let passage = norm(passage).to_lowercase();
    BLANK_MARKER.split(prompt).any(|piece| {
        let piece = piece.trim_matches(|c: char| !c.is_alphanumeric());
        word_count(piece) >= 3 && passage.contains(&norm(piece).to_lowercase())
    })
}

/// Whether a question is nothing but a sentence frame: a language scaffold in the student's voice
/// with blanks to complete (「I think ___ because ___.」, 「Hi! In the 3rd paragraph, the author
/// describes ______. … I identified ______ as …」), with no question or instruction of its own,
/// and not quoted from the material (a cloze of a first-person text is a real question). On the
/// sheet a frame supports a task; numbered as a question of its own it reads as one (SIOP Q2, T4).
pub(crate) fn sentence_frame_only(prompt: &str, passage: &str) -> bool {
    has_blank_marker(prompt)
        && !prompt.contains(['?', '？'])
        && first_person(prompt)
        && !gives_instruction(prompt)
        && !quotes_material(prompt, passage)
}

/// A greeting that opens a frame for sharing aloud: 「Hi!」「Hello,」「Hey」「Good morning」.
static GREETING: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"(?i)^(?:hi|hello|hey|greetings|good\s+(?:morning|afternoon|evening)|dear\s+(?:classmates|friends|everyone|all|class|teacher))\b",
    )
    .expect("valid regex")
});

/// The greeting-led fill-in frame in `prompt`, if it is one: a frame for sharing aloud
/// (「Hi! In Paragraph 2, the author describes ______. … I identified ______ as …」), at the start
/// of the prompt or wrapped in a task after a colon (「Write a short analysis paragraph using the
/// frame: Hi! …」, 「Complete the analysis paragraph: Hi! …」). The frame must have a blank and
/// not be quoted from the material (a cloze of a letter in the text is a real question). Returns
/// the frame without the wrapper. A frame like this is a support, never a numbered question.
pub(crate) fn greeting_frame(prompt: &str, passage: &str) -> Option<String> {
    let prompt = prompt.trim();
    if !has_blank_marker(prompt) {
        return None;
    }
    let starts = std::iter::once(0).chain(
        prompt
            .char_indices()
            .filter(|(_, c)| matches!(c, ':' | '：' | '\n'))
            .map(|(i, c)| i + c.len_utf8()),
    );
    for start in starts {
        let rest = prompt[start..]
            .trim_start()
            .trim_start_matches(['"', '“', '\'', '‘'])
            .trim_start();
        if GREETING.is_match(rest) && has_blank_marker(rest) && !quotes_material(rest, passage) {
            let frame = rest.trim_end().trim_end_matches(['"', '”']).trim_end();
            return Some(frame.to_string());
        }
    }
    None
}

/// Verbs a direction (an imperative step written for the student) starts with.
const DIRECTION_VERBS: [&str; 70] = [
    "add",
    "answer",
    "ask",
    "begin",
    "check",
    "choose",
    "circle",
    "cite",
    "compare",
    "complete",
    "connect",
    "consider",
    "copy",
    "count",
    "cross",
    "decide",
    "describe",
    "discuss",
    "draw",
    "explain",
    "fill",
    "find",
    "focus",
    "follow",
    "give",
    "go",
    "highlight",
    "identify",
    "include",
    "jot",
    "label",
    "list",
    "listen",
    "look",
    "make",
    "mark",
    "match",
    "mention",
    "name",
    "note",
    "notice",
    "number",
    "pay",
    "pick",
    "point",
    "put",
    "quote",
    "read",
    "refer",
    "remember",
    "reread",
    "retell",
    "review",
    "rewrite",
    "say",
    "scan",
    "search",
    "select",
    "share",
    "show",
    "skim",
    "sort",
    "start",
    "state",
    "summarize",
    "support",
    "take",
    "talk",
    "underline",
    "use",
];

/// A leading bullet, number or 「Step 1:」 before a line of a support box.
static LINE_BULLET: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"(?i)^\s*(?:[-•*·▪]\s*|\(?\d{1,2}[.)]\s+|step\s*\d{1,2}\s*[:.)\-–]?\s*)")
        .expect("valid regex")
});

/// A lead that only points at the frame after it (「Use this frame:」「Complete the sentence
/// frame:」): in a box of sentence frames it says nothing the heading does not.
static FRAME_LEAD: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"(?i)^\s*(?:please\s+)?(?:use|try|complete|fill\s+in|follow)\s+(?:this|these|the|the\s+following|a)\s+(?:sentence\s+)?(?:frames?|starters?|sentence\s+starters?|patterns?)(?:\s+below)?\s*[:：]\s*",
    )
    .expect("valid regex")
});

/// Words that send the student to a sentence frame (「Use the frame」「Try this sentence
/// starter」), anywhere in the text. A bare 「pattern」 is a clue, not a frame (「Follow the
/// pattern in the table」).
static FRAME_POINTER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"(?i)\b(?:use|try|complete|fill\s+in|follow)\s+(?:this|these|the|the\s+following|a)\s+(?:sentence\s+(?:frames?|starters?|patterns?)|frames?|starters?)\b",
    )
    .expect("valid regex")
});

/// Whether `text` points the student at a sentence frame (「Use the frame: The three risks are
/// …」): a hint that does is a frame written in the wrong place (issue #272).
pub(crate) fn mentions_frame(text: &str) -> bool {
    FRAME_POINTER.is_match(text)
}

/// A hint that is really a sentence starter (「Start with: The writer …」「Begin with "In
/// paragraph 2, …"」「Sentence starter: …」): the lead and the text after it.
static STARTER_HINT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r#"(?is)^\s*(?:(?:you\s+(?:can|could|may)|try\s+to)\s+)?(?:(?:start|begin)(?:\s+your\s+(?:answer|sentence|response))?\s+with(?:\s*[:：]\s*(?P<text>.+)|\s+(?P<quoted>["“'‘].+?["”'’])\s*[.!]?)|(?:sentence\s+)?(?:starters?|frames?)\s*[:：]\s*(?P<named>.+))$"#,
    )
    .expect("valid regex")
});

/// Dots that stand for the part the student fills in.
static TRAILING_DOTS: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"\s*(?:…|\.{3,})\s*").expect("valid regex"));

/// The sentence frame a hint really is, when the model wrote a sentence starter as the hint
/// (「Start with: The writer …」, issue #597): the text after the lead, every 「…」 a `___`
/// blank (one is added at the end when there is none) and a full stop at the end. `None` for a
/// hint that only says where to begin (「Start with the first paragraph.」).
pub(crate) fn starter_frame(hint: &str) -> Option<String> {
    let caps = STARTER_HINT.captures(hint.trim())?;
    let rest = ["text", "quoted", "named"]
        .iter()
        .find_map(|name| caps.name(name))?
        .as_str();
    let rest = rest.trim().trim_matches(['"', '“', '”', '\'', '‘', '’']);
    let rest = TRAILING_DOTS.replace_all(rest, " ___ ");
    let mut frame = rest.split_whitespace().collect::<Vec<_>>().join(" ");
    if frame.is_empty() {
        return None;
    }
    if !has_blank_marker(&frame) {
        frame.push_str(" ___");
    }
    if !frame.ends_with(['.', '!', '?']) {
        frame.push('.');
    }
    Some(frame)
}

/// The opening or closing sentence that more than half of these frames share (three frames or
/// more), as the first of them wrote it: 「Hello, everyone. … Thank you.」 under every question,
/// where each question should open and close in its own natural way (issue #272). A sentence
/// with a blank is the answer itself, not an opening or closing.
pub(crate) fn repeated_frame_end(frames: &[&str]) -> Option<String> {
    if frames.len() < 3 {
        return None;
    }
    for opening in [true, false] {
        let mut seen: Vec<(String, String, usize)> = Vec::new();
        for frame in frames {
            let flat = frame.split_whitespace().collect::<Vec<_>>().join(" ");
            let all = sentences(&flat);
            let end = if opening { all.first() } else { all.last() };
            let Some(said) = end.filter(|s| !has_blank_marker(s)) else {
                continue;
            };
            let key = said
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            match seen.iter_mut().find(|(k, _, _)| *k == key) {
                Some((_, _, n)) => *n += 1,
                None => seen.push((key, (*said).to_string(), 1)),
            }
        }
        if let Some((_, said, _)) = seen.into_iter().find(|(_, _, n)| n * 2 > frames.len()) {
            return Some(said);
        }
    }
    None
}

/// A line of a support box without its bullet or step number.
fn without_bullet(line: &str) -> &str {
    let line = line.trim();
    match LINE_BULLET.find(line) {
        Some(m) if m.end() < line.len() => line[m.end()..].trim(),
        _ => line,
    }
}

/// Whether `text` is a direction: an imperative step with no blank to write in and no question
/// (「Identify the common idea about bees in the first sentence.」).
pub(crate) fn direction_line(text: &str) -> bool {
    let text = without_bullet(text);
    if has_blank_marker(text) || text.contains(['?', '？']) {
        return false;
    }
    text.split(|c: char| !c.is_alphabetic())
        .find(|w| !w.is_empty())
        .is_some_and(|w| DIRECTION_VERBS.contains(&w.to_lowercase().as_str()))
}

/// The sentences of one line: cut after 「.」「!」「?」 followed by a space and a capital letter or a
/// quote. 「Hi! In Paragraph 2, …」 is two sentences that stay together in a frame.
fn sentences(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        if !matches!(c, '.' | '!' | '?') {
            continue;
        }
        let next = chars[k + 1..].iter().find(|(_, c)| !c.is_whitespace());
        let spaced = chars.get(k + 1).is_some_and(|(_, c)| c.is_whitespace());
        if spaced && next.is_some_and(|(_, c)| c.is_uppercase() || "\"“'‘".contains(*c)) {
            let end = i + c.len_utf8();
            out.push(line[start..end].trim());
            start = end;
        }
    }
    out.push(line[start..].trim());
    out.retain(|s| !s.is_empty());
    out
}

/// A box of sentence frames, sorted: the frames (without a 「Use this frame:」 lead) and the
/// directions written among them (imperative steps without a blank, whole lines or sentences of
/// a line), which belong in a Directions box. Lines that are neither stay with the frames.
pub(crate) fn split_frames(lines: &[String]) -> (Vec<String>, Vec<String>) {
    let mut frames = Vec::new();
    let mut directions = Vec::new();
    for line in lines.iter().flat_map(|l| l.lines()) {
        let body = without_bullet(line);
        if body.is_empty() {
            continue;
        }
        if direction_line(body) {
            // One step per sentence.
            directions.extend(sentences(body).into_iter().map(str::to_string));
            continue;
        }
        let mut kept: Vec<&str> = Vec::new();
        for s in sentences(body) {
            if direction_line(s) {
                directions.push(s.to_string());
            } else {
                kept.push(s);
            }
        }
        let frame = kept.join(" ");
        let frame = FRAME_LEAD.replace(&frame, "").trim().to_string();
        if !frame.is_empty() {
            frames.push(frame);
        }
    }
    (frames, directions)
}

/// A box of directions, sorted: the steps and the frames written among them (lines with a
/// blank, without a 「Use this frame:」 lead).
pub(crate) fn split_directions(lines: &[String]) -> (Vec<String>, Vec<String>) {
    let mut directions = Vec::new();
    let mut frames = Vec::new();
    for line in lines.iter().flat_map(|l| l.lines()) {
        let body = without_bullet(line);
        if body.is_empty() {
            continue;
        }
        if has_blank_marker(body) {
            frames.push(FRAME_LEAD.replace(body, "").trim().to_string());
        } else {
            directions.push(body.to_string());
        }
    }
    (directions, frames)
}

/// Whether a question of this format is answered in the student's own words: 簡答題 and 段落寫作
/// (a choice, a table or a cloze is not). A question written as nothing but a sentence frame
/// becomes one of these. Every question may have a sentence frame of its own (issue #272).
pub fn open_format(format: Option<&str>) -> bool {
    matches!(format, Some(f) if f == crate::worksheet::FMT_SHORT || f == crate::worksheet::FMT_PARAGRAPH)
}

/// What a question that was only a sentence frame asks once the frame is in the block's box.
pub const FRAME_TASK: &str = "Use the sentence frame above to write your answer.";

static OWN_NUMBER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"^\s*(?:[(（]\s*[0-9]{1,3}\s*[)）]|[0-9]{1,3}\s*[.)．、）])")
        .expect("valid regex")
});

/// The prompt without a question number of its own at the start (「1. ______(n.) 峰會」,
/// 「(2) Why …」, 「3) …」, 「4、…」): the sheet numbers its questions itself, so the paper
/// printed 「1. 1. ______」 (template sheets, where the model copied the sample's numbers). A
/// number that starts the sentence (「3.5 million …」) or a prompt that is only a number stays.
pub fn without_own_number(prompt: &str) -> &str {
    let Some(m) = OWN_NUMBER.find(prompt) else {
        return prompt;
    };
    let rest = &prompt[m.end()..];
    if rest.starts_with(|c: char| c.is_ascii_digit()) {
        return prompt;
    }
    match rest.trim_start() {
        "" => prompt,
        rest => rest,
    }
}

pub(crate) fn word_count(s: &str) -> usize {
    s.split_whitespace().count()
}

/// One of the five share frames (issue #543): `text` as the PI wrote it, `lead` the words it
/// starts with (its opening) and `close` its thank-you (the sentences after the last blank).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareFrame {
    pub text: &'static str,
    pub lead: &'static str,
    pub close: &'static str,
}

/// The five share frames, in the order they take turns down a worksheet.
pub const SHARE_FRAMES: [ShareFrame; 5] = [
    ShareFrame {
        text: "Hello, everyone. My answer is ___ because ___. Thank you.",
        lead: "Hello, everyone.",
        close: "Thank you.",
    },
    ShareFrame {
        text: "I'd like to share my answer. I think ___. The story says ___. Thanks for listening.",
        lead: "I'd like to share my answer.",
        close: "Thanks for listening.",
    },
    ShareFrame {
        text: "My idea is ___. One reason is ___. Thank you for listening.",
        lead: "My idea is",
        close: "Thank you for listening.",
    },
    ShareFrame {
        text: "I chose ___. In the text, ___, so ___. That's all. Thank you.",
        lead: "I chose",
        close: "That's all. Thank you.",
    },
    ShareFrame {
        text: "Let me tell you what I found. ___, because ___. Thanks, everyone.",
        lead: "Let me tell you what I found.",
        close: "Thanks, everyone.",
    },
];

/// The words of `s` once normalised: lowercased, split on every character that is neither
/// alphanumeric nor `'`, with `'` trimmed off both ends of each piece and empty pieces dropped.
/// "That's all. Thank you." → ["that's", "all", "thank", "you"].
fn share_words(s: &str) -> Vec<String> {
    let flat: String = norm(s)
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '\'' {
                c
            } else {
                ' '
            }
        })
        .collect();
    flat.split(' ')
        .map(|piece| piece.trim_matches('\''))
        .filter(|piece| !piece.is_empty())
        .map(|piece| piece.to_string())
        .collect()
}

/// True when `frame` keeps the opening and thank-you of its slot and has a blank between them;
/// the answer and reason in the middle may be adapted to the question.
pub fn fits_share_frame(frame: &str, slot: usize) -> bool {
    let f = SHARE_FRAMES[slot % 5];
    if !has_blank_marker(frame) {
        return false;
    }
    let words = share_words(frame);
    let lead = share_words(f.lead);
    let close = share_words(f.close);
    if words.len() <= lead.len() + close.len() {
        return false;
    }
    if !words.starts_with(&lead) {
        return false;
    }
    let mut tail: Vec<&str> = Vec::new();
    for sentence in sentences(frame).iter().rev().copied() {
        if has_blank_marker(sentence) {
            break;
        }
        tail.push(sentence);
    }
    tail.reverse();
    share_words(&tail.join(" ")) == close
}

/// Makes a freshly generated worksheet's frames take turns through the five share frames
/// (issue #543), and gives the questions that are shared aloud their whole frame (#687); called
/// once on a generated worksheet before it is saved, never on the teacher's edits. `wanted`: a
/// question shared aloud gets a frame when the model wrote none. Returns how many changed.
pub fn rotate_share_frames(content: &mut Content, wanted: bool) -> usize {
    take_turns(content, None, wanted)
}

/// The questions shared aloud of the block `id`, made again, get their whole frame (#687); its
/// other frames stay as the model wrote them.
pub fn frame_shared_again(content: &mut Content, id: &str, wanted: bool) -> usize {
    take_turns(content, Some(id), wanted)
}

fn take_turns(content: &mut Content, only: Option<&str>, wanted: bool) -> usize {
    let mut replaced = 0;
    // Of the five frames the warm-up takes none; the places are those of the other versions
    // (`differentiate::with_versions`).
    let (mut slot, mut place) = (0, 0);
    // Manners advance only for spoken items, seeded by the first spoken item's
    // original `place`. Counting preceding unchosen blocks too keeps regeneration
    // stable. meta-models/Muse-Glimmer-1.5-30B
    let mut next_spoken = None;
    for block in content.blocks.iter_mut().filter(|b| b.enabled) {
        if block.kind == BlockKind::Warmup {
            place += block.items.len();
            continue;
        }
        let exit = block.kind == BlockKind::ExitTicket;
        // A sheet made from a template has the supports the template has.
        let adds = wanted && block.template_section_id.is_none();
        let chosen = only.is_none_or(|id| id == block.id);
        for item in &mut block.items {
            place += 1;
            slot += 1;
            let framed = !item.frame.trim().is_empty();
            let share = share_task(&item.prompt);
            let task = share
                .filter(|_| framed || adds)
                .or_else(|| (exit && framed).then(Default::default));
            let manners_place = next_spoken.unwrap_or(place);
            if task.is_some() {
                next_spoken = Some(manners_place + 1);
            }
            if !chosen {
                continue;
            }
            let turn = (slot - 1) % SHARE_FRAMES.len();
            let frame = if let Some(task) = task {
                manners_beside_share_frames(manners_place)
                    .around_task(task, &middle_only(&item.frame))
            } else if only.is_none() && framed && !fits_share_frame(&item.frame, turn) {
                SHARE_FRAMES[turn].text.to_string()
            } else {
                continue;
            };
            if item.frame != frame {
                item.frame = frame;
                replaced += 1;
            }
        }
    }
    replaced
}

#[cfg(test)]
mod share_frame_tests {
    use super::*;
    use crate::worksheet::{Block, BlockKind, Content, Item};

    fn item(frame: &str) -> Item {
        Item {
            frame: frame.to_string(),
            ..Default::default()
        }
    }

    fn block(kind: BlockKind, enabled: bool, frames: &[&str]) -> Block {
        Block {
            kind,
            enabled,
            items: frames.iter().map(|frame| item(frame)).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn every_share_frame_fits_its_own_slot_only() {
        for (i, frame) in SHARE_FRAMES.iter().enumerate() {
            assert!(
                fits_share_frame(frame.text, i),
                "frame {} rejected by its own slot {}",
                i,
                i
            );
            assert!(
                fits_share_frame(frame.text, i + 5),
                "frame {} rejected by the wrapped slot {}",
                i,
                i + 5
            );
            for j in 0..5 {
                if j != i {
                    assert!(
                        !fits_share_frame(frame.text, j),
                        "frame {} wrongly accepted by slot {}",
                        i,
                        j
                    );
                }
            }
        }
    }

    #[test]
    fn an_adapted_middle_fits_but_a_changed_opening_or_closing_does_not() {
        assert!(fits_share_frame(
            "Hello, everyone. The three risks are ___, ___, and ___ because ___. Thank you.",
            0
        ));
        assert!(fits_share_frame(
            "Hello, everyone. I think the map was a better choice because ___. / I don't think the map was a better choice because ___. Thank you.",
            0
        ));
        assert!(!fits_share_frame(
            "Hi, everyone. My answer is ___ because ___. Thank you.",
            0
        ));
        assert!(!fits_share_frame(
            "Hello, everyone. My answer is ___ because ___. Thank you very much.",
            0
        ));
        assert!(!fits_share_frame(
            "Hello, everyone. My answer is ___ because ___. That's all. Thank you.",
            0
        ));
        assert!(!fits_share_frame(
            "Hello, everyone. My answer is clear. Thank you.",
            0
        ));
        assert!(fits_share_frame(
            "I chose ___. In the text, ___, so ___. That’s all. Thank you.",
            3
        ));
    }

    #[test]
    fn rotate_share_frames_takes_turns_over_the_worksheet() {
        let mut content = Content {
            blocks: vec![
                block(BlockKind::Warmup, true, &["Warm up with ___."]),
                block(
                    BlockKind::Activity,
                    true,
                    &[
                        "Hello, everyone. The main idea is ___ because ___. Thank you.",
                        "Hi, everyone. I think ___. Thanks for listening.",
                        "",
                        SHARE_FRAMES[3].text,
                    ],
                ),
                block(BlockKind::Activity, false, &["Skip ___ here."]),
                block(
                    BlockKind::Activity,
                    true,
                    &[
                        SHARE_FRAMES[0].text,
                        "Hello, everyone. My answer is ___ because ___. Thank you.",
                    ],
                ),
                block(BlockKind::ExitTicket, true, &[SHARE_FRAMES[4].text]),
            ],
            ..Default::default()
        };
        let replaced = rotate_share_frames(&mut content, true);
        assert_eq!(replaced, 3);
        let frames: Vec<&str> = content
            .blocks
            .iter()
            .flat_map(|b| b.items.iter().map(|i| i.frame.as_str()))
            .collect();
        assert_eq!(
            frames,
            vec![
                "Warm up with ___.",
                "Hello, everyone. The main idea is ___ because ___. Thank you.",
                SHARE_FRAMES[1].text,
                "",
                SHARE_FRAMES[3].text,
                "Skip ___ here.",
                SHARE_FRAMES[4].text,
                "Hello, everyone. My answer is ___ because ___. Thank you.",
                concat!(
                    "Hello, ______. I'd like to share my answer with you.\n",
                    "______, because ______.\n",
                    "Thank you for your time.\n",
                    "Now you try. What's your answer?\n",
                    "Partner: Nice work. My answer is ______.",
                ),
            ]
        );
    }

    #[test]
    fn take_turns_advances_manners_only_for_spoken_items() {
        // Regression for spoken items at places 1, 5 and 8: non-spoken items
        // between them must not advance greetings, thanks or invitations.
        // meta-models/Muse-Glimmer-1.5-30B
        let mut content = Content {
            blocks: vec![block(
                BlockKind::Activity,
                true,
                &["", "", "", "", "", "", "", ""],
            )],
            ..Default::default()
        };
        content.blocks[0].id = "activity".into();
        for index in [0, 4, 7] {
            content.blocks[0].items[index].prompt = "Tell your partner one idea.".into();
        }
        for index in [1, 2, 3, 5, 6] {
            content.blocks[0].items[index].prompt = "Write one sentence.".into();
        }

        assert_eq!(super::take_turns(&mut content, None, true), 3);
        for index in [1, 2, 3, 5, 6] {
            assert!(content.blocks[0].items[index].frame.is_empty());
        }
        let spoken: Vec<&str> = [0, 4, 7]
            .into_iter()
            .map(|index| content.blocks[0].items[index].frame.as_str())
            .collect();
        assert!(spoken.iter().all(|frame| !frame.is_empty()));
        assert_ne!(spoken[0], spoken[1]);
        assert_ne!(spoken[0], spoken[2]);
        assert_ne!(spoken[1], spoken[2]);

        let greetings: Vec<&str> = spoken
            .iter()
            .map(|frame| frame.lines().next().unwrap())
            .collect();
        assert_ne!(greetings[0], greetings[1]);
        assert_ne!(greetings[0], greetings[2]);
        assert_ne!(greetings[1], greetings[2]);

        let thanks: Vec<&str> = spoken
            .iter()
            .map(|frame| frame.lines().nth(2).unwrap())
            .collect();
        assert_ne!(thanks[0], thanks[1]);
        assert_ne!(thanks[0], thanks[2]);
        assert_ne!(thanks[1], thanks[2]);

        let before = content.clone();
        assert_eq!(super::take_turns(&mut content, None, true), 0);
        assert_eq!(content.blocks, before.blocks);
        assert_eq!(super::take_turns(&mut content, Some("activity"), true), 0);
        assert_eq!(content.blocks, before.blocks);
    }

    #[test]
    fn only_what_is_shared_aloud_gets_an_invitation() {
        let mut content = Content {
            blocks: vec![
                block(BlockKind::Activity, true, &["", SHARE_FRAMES[1].text, ""]),
                block(BlockKind::ExitTicket, true, &["", "", ""]),
            ],
            ..Default::default()
        };
        content.blocks[0].id = "b1".into();
        content.blocks[1].id = "exit".into();
        content.blocks[0].items[1].prompt = "Share one idea with your partner.".into();
        content.blocks[1].items[1].prompt = "Tell your partner two things you learned.".into();
        let before = content.clone();
        // The teacher wants no frames: only the one the model wrote changes.
        assert_eq!(rotate_share_frames(&mut content, false), 1);
        let frame = &content.blocks[0].items[1].frame;
        assert_eq!(
            frame,
            "Hi there, ______. I'd like to share an idea with you.\nI think ______. The story says \
             ______.\nThank you very much.\nPlease tell me yours. What's your idea?\nPartner: \
             That was interesting. My idea is ______."
        );
        assert_eq!(content.blocks[1], before.blocks[1]);
        // One block made again: the other stays as it is.
        let mut content = before.clone();
        assert_eq!(frame_shared_again(&mut content, "exit", true), 1);
        assert_eq!(content.blocks[0], before.blocks[0]);
        let items = &content.blocks[1].items;
        assert!(items[1].frame.contains("\nMy second idea is ______."));
        assert!(items[0].frame.is_empty() && items[2].frame.is_empty());
        // A sheet made from a template has the supports the template has.
        let mut content = before.clone();
        content.blocks[1].template_section_id = Some("s1".into());
        assert_eq!(frame_shared_again(&mut content, "exit", true), 0);
    }
}

#[cfg(test)]
mod starter_frame_tests {
    use super::starter_frame;

    #[test]
    fn a_starter_written_as_a_hint_becomes_a_frame() {
        for (hint, frame) in [
            ("Start with: The writer …", "The writer ___."),
            (
                "Begin with \"In paragraph 2, the author...\"",
                "In paragraph 2, the author ___.",
            ),
            (
                "Sentence starter: The main idea is ___ because ___.",
                "The main idea is ___ because ___.",
            ),
            ("You can start with: I think", "I think ___."),
            ("Start with: First, ___", "First, ___."),
            (
                "start your answer with：“The text says …”",
                "The text says ___.",
            ),
            ("Try to begin with 'I notice …'", "I notice ___."),
        ] {
            assert_eq!(starter_frame(hint).as_deref(), Some(frame), "{hint}");
        }
    }

    #[test]
    fn a_clue_about_where_to_begin_is_not_a_starter() {
        for hint in [
            "Start with the first paragraph.",
            "Begin with the title, then read paragraph 2.",
            "Look at paragraph 2.",
            "Start with:",
            // A quoted opening with more directions after it is not a frame on its own.
            "Start with \"The writer\" and explain why.",
        ] {
            assert_eq!(starter_frame(hint), None, "{hint}");
        }
    }
}
