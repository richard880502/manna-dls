use super::{
    clean_text, code, evaluate_revision, index_of, index_with, occurs_in, revised_frame,
    scaffold_code, valid_word, word_code, AnswerFormat, Block, Bloom, CleanSectionItem, Gloss,
    HashMap, HashSet, Item, Level, Lexicon, Origin, Paragraph, RawBlockRevision, RawGlossEdit,
    RawOutItem, RawRevisedItem, RawScaffoldEdit, RawWordEdit, RevisionDraft, Scaffold,
    ScaffoldType, Scope, SectionCtx, Vocab, ADDABLE_KINDS, KIND_EXAMPLE, KIND_FRAMES, KIND_GUIDING,
    KIND_STEPS, KIND_WORD_LIST, MAX_ADDED, MAX_ID_CHARS, MAX_LIST, MAX_STEPS, MEANING_CHARS,
    MSG_EXTERNAL, NEW, REPLY_CHARS, SCAFFOLD_CONTENT_CHARS, SCAFFOLD_STEP_CHARS,
};

// ---------------------------------------------------------------- merge

/// Words a teacher uses to ask for sentence frames (「加句型」「句首」 "sentence starters").
const FRAME_WORDS: [&str; 4] = ["句型", "句首", "frame", "starter"];

/// Whether `text` (the teacher's words for a revision) asks for sentence frames.
pub fn asks_for_frames(text: &str) -> bool {
    let lower = text.to_lowercase();
    FRAME_WORDS.iter().any(|w| lower.contains(w))
}

/// [`MergeCtx::frames_ok`]: the teacher wanted frames when the worksheet was made (`wanted`),
/// the block already has some (a frame under a question or a 句型框架 box), or the teacher's
/// words for this revision ask for them.
pub fn frames_ok(wanted: bool, block: &Block, words: &[&str]) -> bool {
    wanted
        || block.items.iter().any(|i| !i.frame.trim().is_empty())
        || block.scaffolds.iter().any(|s| s.kind == KIND_FRAMES)
        || words.iter().any(|w| asks_for_frames(w))
}

pub struct MergeCtx<'a> {
    pub old: &'a Block,
    pub scope: &'a Scope,
    pub section: &'a SectionCtx<'a>,
    /// The worksheet's versions (a new question appears in all of them; a 差異化學習單 has every
    /// question in all three).
    pub levels: &'a [Level],
    /// A block made for one Bloom level keeps every question at that level.
    pub block_bloom: Option<Bloom>,
    /// Question ids used anywhere in the worksheet.
    pub taken: &'a HashSet<String>,
    /// Unique per proposal, e.g. `b3-p17`; new question ids are `<prefix>n<k>`.
    pub new_prefix: &'a str,
    /// The question's number on the student sheet (id → no), for what the teacher is told.
    pub printed: &'a HashMap<String, usize>,
    pub max_items: usize,
    /// The word list, for the level of a word added to the word table (the model never writes it).
    pub lexicon: Option<&'a Lexicon>,
    /// The material, for the words that may be added to the word table.
    pub paragraphs: &'a [Paragraph],
    /// Whether a question that has no sentence frame may be given one: the teacher wanted frames
    /// when the worksheet was made, this block already has one, or the teacher's words for this
    /// revision ask for one. Otherwise a frame the model writes for such a question is not taken
    /// (a frame already there may still change or go).
    pub frames_ok: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Merged {
    pub block: Block,
    pub reply: String,
    pub changed: bool,
    /// Changes left out because they failed the checks (「第 5 題的修改」), as the teacher is told.
    pub failed: Vec<String>,
    /// The reply said the block has no X while it has (the reply is dropped, and it is a problem
    /// for the retry).
    pub false_claim: bool,
}

enum Entry {
    Keep(usize),
    /// (question, draft index)
    Modify(usize, usize),
    New(usize),
}

fn raw_out(it: &RawRevisedItem) -> RawOutItem {
    RawOutItem {
        answer_format: it.answer_format.clone(),
        prompt: it.prompt.clone(),
        options: it.options.clone(),
        answer: it.answer.clone(),
        bloom: Some(it.bloom.clone()),
        organizer: None,
        table: None,
    }
}

fn same_question(a: &Item, b: &Item) -> bool {
    a.format() == b.format()
        && a.prompt.trim() == b.prompt.trim()
        && a.options == b.options
        && a.answer.trim() == b.answer.trim()
        && a.bloom == b.bloom
}

/// The stored question with what the model changed: format, prompt, options and Bloom level;
/// the answer (with its evidence) only when it changed. Id, versions, hint and purpose stay. A
/// 差異化學習單 question keeps its versions' support and answers only while its prompt is
/// unchanged: a cloze cut from the old answer would not fit a new question.
fn modified(old: &Item, c: &CleanSectionItem, block_bloom: Option<Bloom>) -> Item {
    let mut item = old.clone();
    item.answer_format = Some(AnswerFormat::from(c.answer_format.as_str()));
    item.prompt = c.prompt.clone();
    item.options = c.options.clone();
    if c.answer.trim() != old.answer.trim() {
        item.answer = c.answer.clone();
        item.evidence = c.evidence.clone().unwrap_or_default();
    }
    item.bloom = block_bloom.or(c.bloom).or(old.bloom);
    if same_question(&item, old) {
        return old.clone();
    }
    if item.prompt.trim() != old.prompt.trim() {
        // A new prompt: the old versions' support and the old table (a new prompt names its own
        // columns) no longer fit.
        item.tiers.clear();
        item.table = None;
    }
    // The revision's schema has no organizer: the stored one stays.
    if c.organizer.is_some() {
        item.organizer = c.organizer.clone();
    }
    item.origin = Origin::Ai;
    item
}

/// A question id that is not used anywhere in the worksheet.
fn fresh_id(prefix: &str, k: usize, taken: &HashSet<String>, made: &HashSet<String>) -> String {
    let base = format!("{prefix}n{k}");
    let mut id = base.clone();
    let mut extra = 1;
    while taken.contains(&id) || made.contains(&id) {
        id = format!("{base}x{extra}");
        extra += 1;
    }
    id.chars().take(MAX_ID_CHARS).collect()
}

// ---------------------------------------------------------------- scaffolds, word table, Glossary

/// What the scaffolds, the word table and the Glossary became.
struct ExtrasOut {
    scaffolds: Vec<Scaffold>,
    vocabulary: Vec<Vocab>,
    glosses: Vec<Gloss>,
    /// Changes left out because they failed the checks, as the teacher is told.
    failed: Vec<String>,
    /// What to tell the model when it tries again.
    problems: Vec<String>,
}

/// The first entry for each stored code (a code used twice counts once), and the entries for
/// new ones.
fn by_source<T>(
    entries: &[T],
    source: impl Fn(&T) -> &str,
    letter: char,
    n: usize,
) -> (Vec<Option<&T>>, Vec<&T>) {
    let mut stored: Vec<Option<&T>> = vec![None; n];
    let mut new = Vec::new();
    for e in entries {
        match index_with(letter, source(e), n) {
            Some(i) if stored[i].is_none() => stored[i] = Some(e),
            Some(_) => {}
            None if source(e).trim() == NEW => new.push(e),
            None => {}
        }
    }
    (stored, new)
}

fn plain(s: &str, max: usize) -> String {
    clean_text(s, max).trim().to_string()
}

/// The stored scaffold with what the model wrote: a procedural one takes its steps, any other
/// its text; kind, versions and heading stay.
fn modified_scaffold(old: &Scaffold, e: &RawScaffoldEdit) -> Result<Scaffold, String> {
    let mut s = old.clone();
    if old.kind_type == ScaffoldType::Procedural {
        let steps: Vec<String> = e
            .steps
            .iter()
            .map(|t| plain(t, SCAFFOLD_STEP_CHARS))
            .filter(|t| !t.is_empty())
            .collect();
        if steps.is_empty() || steps.len() > MAX_STEPS {
            return Err(format!("步驟要有 1 到 {MAX_STEPS} 步"));
        }
        s.steps = steps;
    } else {
        let content = plain(&e.content, SCAFFOLD_CONTENT_CHARS);
        if content.is_empty() {
            return Err("鷹架的內容不可以是空的（要拿掉就用 remove）".to_string());
        }
        s.set_text(&content);
    }
    if s == *old {
        return Ok(old.clone());
    }
    s.origin = Origin::Ai;
    Ok(s)
}

fn new_scaffold(e: &RawScaffoldEdit, id: String, levels: &[Level]) -> Result<Scaffold, String> {
    let kind = e.kind.trim();
    if !ADDABLE_KINDS.contains(&kind) {
        return Err(format!(
            "新增鷹架的 kind 只能是 {}",
            ADDABLE_KINDS.join("、")
        ));
    }
    let procedural = kind == KIND_STEPS;
    let mut s = Scaffold {
        id,
        kind_type: if procedural {
            ScaffoldType::Procedural
        } else {
            ScaffoldType::Verbal
        },
        kind: kind.to_string(),
        levels: levels.to_vec(),
        origin: Origin::Ai,
        ..Scaffold::default()
    };
    if procedural {
        s.steps = e
            .steps
            .iter()
            .map(|t| plain(t, SCAFFOLD_STEP_CHARS))
            .filter(|t| !t.is_empty())
            .collect();
        if s.steps.is_empty() || s.steps.len() > MAX_STEPS {
            return Err(format!("步驟要有 1 到 {MAX_STEPS} 步"));
        }
    } else {
        let text = plain(&e.content, SCAFFOLD_CONTENT_CHARS);
        if text.is_empty() {
            return Err("新增鷹架的內容是空的".to_string());
        }
        s.set_text(&text);
    }
    Ok(s)
}

fn merge_scaffolds(raw: &[RawScaffoldEdit], m: &MergeCtx<'_>, out: &mut ExtrasOut) {
    let old = &m.old.scaffolds;
    let (stored, new) = by_source(raw, |e| &e.source, 'S', old.len());
    for (i, s) in old.iter().enumerate() {
        let name = || format!("鷹架 {}", scaffold_code(i));
        match stored[i].map(|e| (e, e.action.trim())) {
            Some((_, "remove")) => {}
            Some((e, "change")) => match modified_scaffold(s, e) {
                Ok(next) => out.scaffolds.push(next),
                Err(why) => {
                    out.failed.push(format!("{}的修改", name()));
                    out.problems.push(format!("{}：{why}", name()));
                    out.scaffolds.push(s.clone());
                }
            },
            _ => out.scaffolds.push(s.clone()),
        }
    }
    let mut made: HashSet<String> = old.iter().map(|s| s.id.clone()).collect();
    let mut added = 0;
    for e in new.into_iter().filter(|e| e.action.trim() == "change") {
        let name = format!("新增的第 {} 個鷹架", added + 1);
        if added >= MAX_ADDED || out.scaffolds.len() >= MAX_LIST {
            out.failed.push(name);
            continue;
        }
        let mut id = format!("{}s{}", m.new_prefix, added + 1);
        let mut extra = 1;
        while made.contains(&id) {
            id = format!("{}s{}x{extra}", m.new_prefix, added + 1);
            extra += 1;
        }
        let id: String = id.chars().take(MAX_ID_CHARS).collect();
        match new_scaffold(e, id.clone(), m.levels) {
            Ok(s) => {
                made.insert(id);
                added += 1;
                out.scaffolds.push(s);
            }
            Err(why) => {
                out.failed.push(name.clone());
                out.problems.push(format!("{name}：{why}"));
            }
        }
    }
}

/// Everything in the block the students read, for telling whether a word is really in it.
fn block_text(b: &Block) -> String {
    let mut t = vec![b.title.clone(), b.instructions.clone()];
    for i in &b.items {
        t.push(i.prompt.clone());
        t.extend(i.options.iter().cloned());
    }
    for s in &b.scaffolds {
        t.push(s.content.clone());
        t.extend(s.steps.iter().cloned());
    }
    t.join("\n")
}

fn merge_words(raw: &[RawWordEdit], m: &MergeCtx<'_>, out: &mut ExtrasOut) {
    let old = &m.old.vocabulary;
    let (stored, new) = by_source(raw, |e| &e.source, 'W', old.len());
    for (i, v) in old.iter().enumerate() {
        match stored[i].map(|e| (e, e.action.trim())) {
            Some((_, "remove")) => {}
            // The hint of an 指示用語 is fixed by the code: it stays whatever the model wrote.
            Some((e, "change")) if !v.task_word => {
                let meaning = plain(&e.meaning, MEANING_CHARS);
                if meaning.is_empty() {
                    out.failed.push(format!("字詞表 {} 的修改", word_code(i)));
                    out.problems.push(format!(
                        "字詞表 {}（{}）的解釋不可以是空的（要拿掉就用 remove）",
                        word_code(i),
                        v.word
                    ));
                    out.vocabulary.push(v.clone());
                } else if meaning == v.definition.trim() {
                    out.vocabulary.push(v.clone());
                } else {
                    let mut next = v.clone();
                    next.definition = meaning;
                    // The Chinese meaning was written for the old English one: it is written
                    // again when the table is switched to Chinese.
                    next.meaning_zh = String::new();
                    out.vocabulary.push(next);
                }
            }
            _ => out.vocabulary.push(v.clone()),
        }
    }
    let passage: String = m
        .paragraphs
        .iter()
        .map(|p| p.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let corpus = format!("{passage}\n{}", block_text(m.old));
    let mut added = 0;
    for e in new.into_iter().filter(|e| e.action.trim() == "change") {
        let word = e.word.trim().to_string();
        let name = format!("新增的字詞「{}」", crate::text::clip_chars(&word, 30));
        let meaning = plain(&e.meaning, MEANING_CHARS);
        let listed = out
            .vocabulary
            .iter()
            .any(|v| v.word.trim().eq_ignore_ascii_case(&word));
        let problem = if !valid_word(&word) {
            Some("要是英文字或片語")
        } else if meaning.is_empty() {
            Some("缺少解釋")
        } else if !occurs_in(&word, &corpus) {
            Some("這個字沒有出現在教材或這一區裡，字詞表只能列出教材裡真的有的字")
        } else if listed {
            Some("字詞表已經有這個字了")
        } else {
            None
        };
        if added >= MAX_ADDED || out.vocabulary.len() >= MAX_LIST {
            out.failed.push(name);
            continue;
        }
        if let Some(why) = problem {
            out.failed.push(name.clone());
            out.problems.push(format!("{name}：{why}"));
            continue;
        }
        added += 1;
        out.vocabulary.push(Vocab::from_material(
            word,
            meaning,
            String::new(),
            "",
            None,
            m.paragraphs,
            m.lexicon,
        ));
    }
}

fn merge_glosses(raw: &[RawGlossEdit], old: &[Gloss], out: &mut ExtrasOut) {
    let (stored, _) = by_source(raw, |e| &e.source, 'G', old.len());
    for (i, g) in old.iter().enumerate() {
        if !matches!(stored[i], Some(e) if e.action.trim() == "remove") {
            out.glosses.push(g.clone());
        }
    }
}

fn merge_extras(raw: &RawBlockRevision, m: &MergeCtx<'_>) -> ExtrasOut {
    let old = m.old;
    let mut out = ExtrasOut {
        scaffolds: Vec::new(),
        vocabulary: Vec::new(),
        glosses: Vec::new(),
        failed: Vec::new(),
        problems: Vec::new(),
    };
    if !m.scope.extras() {
        out.scaffolds = old.scaffolds.clone();
        out.vocabulary = old.vocabulary.clone();
        out.glosses = old.glosses.clone();
        return out;
    }
    merge_scaffolds(&raw.scaffolds, m, &mut out);
    merge_words(&raw.words, m, &mut out);
    merge_glosses(&raw.glossary, &old.glosses, &mut out);
    out
}

// ---------------------------------------------------------------- 「這一區沒有 X」

/// A part of the block the reply may talk about: what it is called to the teacher, whether the
/// block has it, and the words a reply uses for it.
struct Part {
    name: &'static str,
    present: bool,
    nouns: Vec<&'static str>,
}

fn parts_of(b: &Block) -> Vec<Part> {
    let kind = |k: &str| b.scaffolds.iter().any(|s| s.kind == k);
    let table_question = b
        .items
        .iter()
        .any(|i| i.format() == Some(AnswerFormat::Table));
    let mut words = vec![
        "單字表",
        "字詞表",
        "字彙表",
        "詞彙表",
        "生字表",
        "單字列表",
        "單字清單",
        "字詞列表",
        "word table",
        "word list",
        "vocabulary table",
        "vocabulary list",
    ];
    if !table_question {
        words.push("表格");
    }
    vec![
        Part {
            name: "字詞表",
            present: !b.vocabulary.is_empty() || kind(KIND_WORD_LIST),
            nouns: words,
        },
        Part {
            name: "Glossary",
            present: !b.glosses.is_empty(),
            nouns: vec!["glossary", "字義註解", "字義表", "字彙補充"],
        },
        Part {
            name: "程序鷹架（步驟）",
            present: b
                .scaffolds
                .iter()
                .any(|s| s.kind_type == ScaffoldType::Procedural),
            nouns: vec!["程序鷹架", "分步", "步驟"],
        },
        Part {
            name: "句型框架",
            present: kind(KIND_FRAMES) || b.items.iter().any(|i| !i.frame.trim().is_empty()),
            nouns: vec!["句型", "sentence frame", "句首"],
        },
        Part {
            name: "引導問題",
            present: kind(KIND_GUIDING),
            nouns: vec!["引導問題"],
        },
        Part {
            name: "作答示例",
            present: kind(KIND_EXAMPLE),
            nouns: vec!["作答示例", "示例", "範例"],
        },
        Part {
            name: "鷹架",
            present: !b.scaffolds.is_empty(),
            nouns: vec!["鷹架", "scaffold"],
        },
    ]
}

const NEGATORS: [&str; 9] = [
    "沒有",
    "没有",
    "找不到",
    "看不到",
    "沒看到",
    "不存在",
    "並無",
    "目前無",
    "未見",
];
/// Characters that make 「沒有改動鷹架」 a statement about what was done, not about what is there.
const ACTION_CHARS: &str = "改動修刪更換調變新增加換";
const STOPS: [char; 9] = ['。', '；', ';', '！', '!', '？', '?', '，', '\n'];

/// The parts of the block (`b`, as it will be) that the reply says are not there: a negation
/// right before the name of one the block has (「目前這一區沒有單字表格」). The teacher reads
/// the reply next to the block, so such a reply is wrong, not careful.
pub fn false_absences(reply: &str, b: &Block) -> Vec<&'static str> {
    let text = reply.to_lowercase();
    let mut said: Vec<&'static str> = Vec::new();
    for part in parts_of(b).into_iter().filter(|p| p.present) {
        let hit = NEGATORS.iter().any(|neg| {
            text.match_indices(neg).any(|(at, _)| {
                let rest = &text[at + neg.len()..];
                let rest: String = rest.chars().take_while(|c| !STOPS.contains(c)).collect();
                part.nouns.iter().any(|noun| {
                    rest.find(noun).is_some_and(|k| {
                        let gap = &rest[..k];
                        gap.chars().count() <= 6 && !gap.chars().any(|c| ACTION_CHARS.contains(c))
                    })
                })
            })
        }) || english_no(&text, &part.nouns);
        if hit {
            said.push(part.name);
        }
    }
    said
}

/// 「there is no word table」, 「no scaffolds」.
fn english_no(text: &str, nouns: &[&str]) -> bool {
    text.match_indices("no ").any(|(at, _)| {
        let word_start = !text[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphabetic());
        let rest: String = text[at + 3..]
            .chars()
            .take_while(|c| !STOPS.contains(c) && *c != '.')
            .collect();
        word_start
            && nouns
                .iter()
                .any(|n| n.is_ascii() && rest.find(n).is_some_and(|k| k <= 12))
    })
}

/// Builds the revised block from the stored one and what the model wrote, and returns the
/// problems for the retry (the checks the changed questions failed). A change that fails the
/// checks is not taken: the question stays as it was (a new one is left out) and the reply
/// says so.
pub fn merge(raw: &RawBlockRevision, m: &MergeCtx<'_>) -> (Merged, Vec<String>) {
    let old = m.old;
    let n = old.items.len();
    let mut used = vec![false; n];
    let mut drafts: Vec<(String, RawOutItem)> = Vec::new();
    // What the model wrote in `frame` of each draft, in the same order.
    let mut frames: Vec<&str> = Vec::new();
    let mut entries: Vec<Entry> = Vec::new();
    let mut added = 0;
    for it in &raw.items {
        match index_of(&it.source, n).filter(|i| !used[*i]) {
            Some(i) => {
                used[i] = true;
                if it.keep || !m.scope.item(&old.items[i].id) {
                    entries.push(Entry::Keep(i));
                } else {
                    drafts.push((code(i), raw_out(it)));
                    frames.push(&it.frame);
                    entries.push(Entry::Modify(i, drafts.len() - 1));
                }
            }
            // A kept "new" question has nothing in it.
            None if it.keep => {}
            None => {
                added += 1;
                drafts.push((format!("新增的第 {added} 題"), raw_out(it)));
                frames.push(&it.frame);
                entries.push(Entry::New(drafts.len() - 1));
            }
        }
    }
    if !m.scope.open {
        // The questions stay in their order; one the model left out comes back unless the
        // teacher's note was on it; a new one follows the question it came after.
        let mut after: Vec<Vec<usize>> = vec![Vec::new(); n + 1];
        let mut slot: Vec<Option<Entry>> = (0..n).map(|_| None).collect();
        let mut last = 0;
        for e in entries {
            match e {
                Entry::Keep(i) | Entry::Modify(i, _) => {
                    last = i + 1;
                    slot[i] = Some(e);
                }
                Entry::New(d) => after[last].push(d),
            }
        }
        let mut ordered: Vec<Entry> = after[0].iter().map(|d| Entry::New(*d)).collect();
        for (i, s) in slot.into_iter().enumerate() {
            match s {
                Some(e) => ordered.push(e),
                None if !m.scope.item(&old.items[i].id) => ordered.push(Entry::Keep(i)),
                None => {}
            }
            ordered.extend(after[i + 1].iter().map(|d| Entry::New(*d)));
        }
        entries = ordered;
    }

    let changed_text = |allowed: bool, new: &str, old: &str| -> Option<String> {
        let new = new.trim();
        (allowed && !new.is_empty() && new != old.trim()).then(|| new.to_string())
    };
    let title = changed_text(m.scope.title(), &raw.title, &old.title);
    let instructions = changed_text(m.scope.instructions(), &raw.instructions, &old.instructions);
    let draft = RevisionDraft {
        title: title.as_deref(),
        instructions: instructions.as_deref(),
        effective_title: title.as_deref().unwrap_or(&old.title),
        effective_instructions: instructions.as_deref().unwrap_or(&old.instructions),
        items: drafts.iter().map(|(name, it)| (name.clone(), it)).collect(),
    };
    let e = evaluate_revision(&draft, m.section);
    let clean = e
        .output
        .unwrap_or_else(|| super::super::super::checks::CleanRevision {
            title: None,
            instructions: None,
            items: vec![None; drafts.len()],
        });

    let name = |i: usize| match m.printed.get(&old.items[i].id) {
        Some(no) => format!("第 {no} 題"),
        None => format!("這一區的第 {} 題", i + 1),
    };
    let mut notes: Vec<String> = Vec::new();
    let mut block = old.clone();
    if let Some(t) = clean.title.filter(|t| !t.trim().is_empty()) {
        block.title = t;
    }
    if let Some(i) = clean.instructions.filter(|i| !i.trim().is_empty()) {
        block.instructions = i;
    }
    let mut made: HashSet<String> = HashSet::new();
    let mut items: Vec<Item> = Vec::new();
    let mut dropped_new = 0;
    for e in entries {
        match e {
            Entry::Keep(i) => items.push(old.items[i].clone()),
            Entry::Modify(i, d) => match &clean.items[d] {
                Some(c) => {
                    let mut item = modified(&old.items[i], c, m.block_bloom);
                    // Every question may have a frame (issue #272), whatever its format: the
                    // frame changes only as the model says.
                    match revised_frame(frames[d], &item.frame, &item.answer) {
                        Ok(Some(f))
                            if m.frames_ok
                                || !old.items[i].frame.trim().is_empty()
                                || f.is_empty() =>
                        {
                            item.frame = f;
                            item.origin = Origin::Ai;
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => {}
                        Err(why) if m.frames_ok || !old.items[i].frame.trim().is_empty() => {
                            notes.push(format!("{}的句型框架（{why}）", name(i)))
                        }
                        Err(_) => {}
                    }
                    items.push(if item == old.items[i] {
                        old.items[i].clone()
                    } else {
                        item
                    });
                }
                None => {
                    notes.push(format!("{}的修改", name(i)));
                    items.push(old.items[i].clone());
                }
            },
            Entry::New(d) => match &clean.items[d] {
                Some(c) => {
                    let bloom = m.block_bloom.or(c.bloom);
                    let id = fresh_id(m.new_prefix, made.len() + 1, m.taken, &made);
                    made.insert(id.clone());
                    let new_frame = match revised_frame(frames[d], "", &c.answer) {
                        Ok(Some(f)) if m.frames_ok => f,
                        Ok(_) => String::new(),
                        Err(why) if m.frames_ok => {
                            notes.push(format!("新增的題目的句型框架（{why}）"));
                            String::new()
                        }
                        Err(_) => String::new(),
                    };
                    items.push(Item {
                        id,
                        answer_format: Some(AnswerFormat::from(c.answer_format.as_str())),
                        prompt: c.prompt.clone(),
                        options: c.options.clone(),
                        answer: c.answer.clone(),
                        evidence: c.evidence.clone().unwrap_or_default(),
                        purpose: None,
                        levels: m.levels.to_vec(),
                        origin: Origin::Ai,
                        bloom,
                        hint: String::new(),
                        frame: new_frame.clone(),
                        suggested_start: String::new(),
                        suggested_share: String::new(),
                        tiers: Vec::new(),
                        table: c.table.as_ref().map(|t| t.to_item_table()),
                        kept_options: Vec::new(),
                        suggested_option_indices: Vec::new(),
                        organizer: c.organizer.clone(),
                    });
                }
                None => dropped_new += 1,
            },
        }
    }
    if dropped_new > 0 {
        notes.push(format!("{dropped_new} 題新增的題目"));
    }
    if items.len() > m.max_items {
        items.truncate(m.max_items);
    }
    block.items = items;
    if old.items.is_empty()
        && !block.items.is_empty()
        && old.message.as_deref() != Some(MSG_EXTERNAL)
    {
        block.message = None;
    }
    let extras = merge_extras(raw, m);
    block.scaffolds = extras.scaffolds;
    block.vocabulary = extras.vocabulary;
    // Taking every row out keeps them, so 「恢復字詞表」 can bring the table back.
    if block.vocabulary.is_empty() && !old.vocabulary.is_empty() {
        block.vocabulary_removed = old.vocabulary.clone();
    }
    block.glosses = extras.glosses;
    notes.extend(extras.failed);
    let mut problems = e.problems;
    problems.extend(extras.problems);
    let changed = block.title != old.title
        || block.instructions != old.instructions
        || block.items != old.items
        || block.scaffolds != old.scaffolds
        || block.vocabulary != old.vocabulary
        || block.glosses != old.glosses;
    let mut reply = clean_text(&raw.reply, REPLY_CHARS);
    // A reply that says the block has no X while it has X (the block as it will be) is wrong:
    // the model is told once, and the teacher never reads it.
    let absent = false_absences(&reply, &block);
    let false_claim = !absent.is_empty();
    if false_claim {
        problems.push(format!(
            "回覆說這一區沒有{}，但這一區有（內容裡有列出代號）。請對照「這一區目前的內容」，依教師的要求處理它（要拿掉就在 scaffolds／words／glossary 寫 action: remove），不要說它不存在。",
            absent.join("、")
        ));
        reply.clear();
    }
    if !notes.is_empty() && changed {
        reply = format!(
            "{}（{}沒有通過學習單的檢查，維持原樣。）",
            reply.trim(),
            notes.join("、")
        );
    }
    (
        Merged {
            block,
            reply: reply.trim().to_string(),
            changed,
            failed: notes,
            false_claim,
        },
        problems,
    )
}
