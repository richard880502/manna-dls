//! 句型學習單 (#642): the fixed steps put together in code from the teacher's rule and what
//! passed the checks. With 自己找規則 the rule is the last block, printed as a page of its own.

use super::real_examples::{ask_question, sources_note};
use crate::worksheet::checks::pattern_rule::use_sentence;
use crate::worksheet::checks::pattern_sheet::{CleanPattern, Practice, Question, FEWEST_EXAMPLES};
use crate::worksheet::sharing::share_frame;
use crate::worksheet::{
    source_mark, AnswerFormat, Block, BlockKind, ExampleKind, ExampleSource, Item, ItemTable,
    Level, Material, Origin, PatternApproach, PatternAsk, PatternExample, PatternMemo, PatternStep,
    RealExample, Scaffold, ScaffoldType,
};

/// Printed after a sentence Manna wrote, on both versions.
pub const AI_MARK: &str = "（AI 編寫）";
/// Said on a block the call delivered nothing for; such a block does not print.
const MSG_EMPTY: &str = "這一區沒有產生內容，可以按「重新產生」。";
/// The one line that sends the students to the rule.
pub const TURN_LINE: &str = "Turn to the last page. Compare your rule with it and correct yours.";
/// What 「Read the Sentences」 asks of each sentence.
pub const READ_QUESTION: &str = "What does this sentence say?";
const SUPPORT_KIND: &str = "標示關鍵概念或字彙";
/// Before a right and a wrong sentence: the tick and cross the PDF's own font has (it has no ✓
/// and ✗).
const RIGHT: char = '✔';
const WRONG: char = '✘';
/// The box of both on the rule's page, and what an older sheet's is called.
const BOTH_HEADING: &str = "Correct and Not Correct";
const OLD_HEADING: &str = "Different";
/// Sentences 「Read the Sentences」 asks about.
const READ_MOST: usize = 5;

/// What the blocks are built from.
pub struct PatternSheet<'a> {
    pub ask: &'a PatternAsk,
    /// The names, sentences and contrast the sheet shows.
    pub memo: &'a PatternMemo,
    pub clean: &'a CleanPattern,
    /// The article, for the sentences' paragraph numbers.
    pub material: &'a Material,
    /// The exam sentences and questions the teacher picked.
    pub picks: &'a [RealExample],
}

/// The steps of a sheet, in order. 自己找規則 ends with the rule.
pub fn steps(approach: PatternApproach) -> &'static [PatternStep] {
    use PatternStep::{Check, Find, Look, Practice, Read, Rule, Share, Use};
    match approach {
        PatternApproach::Discover => &[Read, Look, Find, Check, Practice, Use, Share, Rule],
        PatternApproach::RuleFirst => &[Read, Rule, Check, Practice, Use, Share],
    }
}

fn block_id(step: PatternStep) -> &'static str {
    match step {
        PatternStep::Read => "ps-read",
        PatternStep::Look => "ps-look",
        PatternStep::Find => "ps-find",
        PatternStep::Rule => "ps-rule",
        PatternStep::Check => "ps-check",
        PatternStep::Practice => "ps-practice",
        PatternStep::Use => "ps-use",
        PatternStep::Share => "ps-share",
    }
}

/// The English name of a step, after 「Part A · 」.
pub fn step_name(step: PatternStep, approach: PatternApproach) -> &'static str {
    match step {
        PatternStep::Read => "Read the Sentences",
        PatternStep::Look => "Look Closely",
        PatternStep::Find => "Find the Rule",
        PatternStep::Rule => "The Rule",
        PatternStep::Check => "Check Your Understanding",
        PatternStep::Practice if approach == PatternApproach::Discover => "Compare and Practice",
        PatternStep::Practice => "Practice",
        PatternStep::Use => "Use It",
        PatternStep::Share => "Share with a Partner",
    }
}

fn item(step: PatternStep, n: usize, format: AnswerFormat, prompt: String) -> Item {
    Item {
        id: format!("{}-i{n}", block_id(step)),
        answer_format: Some(format),
        prompt,
        levels: vec![Level::Standard],
        origin: Origin::Ai,
        ..Item::default()
    }
}

fn support(step: PatternStep, n: usize, heading: &str, lines: Vec<String>) -> Scaffold {
    Scaffold {
        heading: Some(heading.to_string()),
        ..Scaffold::support(
            format!("{}-s{n}", block_id(step)),
            ScaffoldType::Instructional,
            SUPPORT_KIND,
            lines.join("\n"),
            vec![Level::Standard],
        )
    }
}

fn marked(e: &PatternExample, text: String) -> String {
    match (&e.source, &e.label) {
        (ExampleSource::Ai, _) => format!("{text}{AI_MARK}"),
        (ExampleSource::Exam | ExampleSource::Corpus, Some(label)) => {
            format!("{text}{}", source_mark(label))
        }
        _ => text,
    }
}

/// The teacher's rule, one line a field.
fn rule_lines(ask: &PatternAsk) -> Vec<String> {
    vec![
        format!("Form: {}", ask.form),
        format!("Meaning: {}", ask.meaning),
        format!("When we use it: {}", use_sentence(&ask.function)),
    ]
}

/// The right and the wrong sentence and why, on the rule's page: the box's heading and lines.
/// The contrast of an older sheet, made from no example, stands alone.
fn contrast_box(memo: &PatternMemo) -> (&'static str, Vec<String>) {
    let why = format!("Why: {}", memo.contrast_point);
    match &memo.contrast_from {
        Some(e) => (
            BOTH_HEADING,
            vec![
                marked(e, format!("{RIGHT} {}", e.text)),
                format!("{WRONG} {}{AI_MARK}", memo.contrast),
                why,
            ],
        ),
        None => (OLD_HEADING, vec![memo.contrast.clone(), why]),
    }
}

/// 「Look Closely」 made again has another wrong sentence: the rule's page follows it, unless the
/// teacher wrote her own there. A sheet that had none gets the box.
pub fn follow_contrast(blocks: &mut [Block], before: &PatternMemo, now: &PatternMemo) {
    if now.contrast.is_empty() {
        return;
    }
    let (heading, lines) = contrast_box(now);
    // The page may still be as an older program printed it.
    let older = PatternMemo {
        contrast_from: None,
        ..before.clone()
    };
    let old = [before, &older].map(|memo| contrast_box(memo).1.join("\n"));
    for b in blocks
        .iter_mut()
        .filter(|b| b.pattern_step == Some(PatternStep::Rule))
    {
        if before.contrast.is_empty() {
            let mut added = support(PatternStep::Rule, 2, heading, lines.clone());
            if let Some(first) = b.scaffolds.first() {
                added.levels = first.levels.clone();
            }
            b.scaffolds.push(added);
            continue;
        }
        for s in b.scaffolds.iter_mut().filter(|s| old.contains(&s.content)) {
            s.content = lines.join("\n");
            if s.heading.as_deref() == Some(OLD_HEADING) {
                s.heading = Some(heading.to_string());
            }
        }
    }
}

/// What 「Read the Sentences」 asks, by where its sentences came from and how many there are.
fn read_instructions(source: ExampleSource, one: bool) -> &'static str {
    match (source, one) {
        (ExampleSource::Article, true) => "Read the sentence from the text. What does it say?",
        (ExampleSource::Article, false) => {
            "Read the sentences from the text. What does each one say?"
        }
        (ExampleSource::Textbook, true) => {
            "Read the sentence from your textbook. What does it say?"
        }
        (ExampleSource::Textbook, false) => {
            "Read the sentences from your textbook. What does each one say?"
        }
        (ExampleSource::Exam, true) => "Read this sentence from a past exam. What does it say?",
        (ExampleSource::Exam, false) => {
            "Read these sentences from past exams. What does each one say?"
        }
        (ExampleSource::Corpus, true) => "Read this real sentence. What does it say?",
        (ExampleSource::Corpus, false) => "Read these real sentences. What does each one say?",
        (ExampleSource::Ai, true) => "Read this new sentence. What does it say?",
        (ExampleSource::Ai, false) => "Read these new sentences. What does each one say?",
    }
}

impl PatternSheet<'_> {
    fn block_of(&self, step: PatternStep, instructions: &str, items: Vec<Item>) -> Block {
        Block {
            id: block_id(step).to_string(),
            kind: BlockKind::Activity,
            title: step_name(step, self.ask.approach).to_string(),
            instructions: instructions.to_string(),
            items,
            origin: Origin::Ai,
            pattern_step: Some(step),
            ..Block::default()
        }
    }

    /// A block with nothing to print yet.
    fn empty(&self, step: PatternStep) -> Block {
        Block {
            message: Some(MSG_EMPTY.to_string()),
            ..self.block_of(step, "", Vec::new())
        }
    }

    /// The teacher's note on where the picked sentences among `shown` are from.
    fn sources<'e>(&self, shown: impl IntoIterator<Item = &'e PatternExample>) -> String {
        let picked: Vec<&RealExample> = shown
            .into_iter()
            .filter(|e| e.source.is_picked())
            .filter_map(|e| self.picks.iter().find(|p| p.text == e.text))
            .collect();
        sources_note(&picked)
    }

    fn numbered_examples(&self) -> Vec<String> {
        self.memo
            .examples
            .iter()
            .enumerate()
            .map(|(i, e)| marked(e, format!("{}. {}", i + 1, e.text)))
            .collect()
    }

    fn read(&self) -> Block {
        use ExampleSource::{Ai, Article, Corpus, Exam, Textbook};
        // The first of these the sheet has sentences from.
        let kinds: [&[ExampleSource]; 4] = [&[Article], &[Textbook], &[Exam, Corpus], &[Ai]];
        let of = |kind: &[ExampleSource]| -> Vec<&PatternExample> {
            let examples = self.memo.examples.iter();
            examples.filter(|e| kind.contains(&e.source)).collect()
        };
        let Some(shown) = kinds.map(of).into_iter().find(|list| !list.is_empty()) else {
            return self.empty(PatternStep::Read);
        };
        // One sentence of a corpus among the picked ones: they are not all from exams.
        let corpus = shown.iter().find(|e| e.source == Corpus);
        let source = corpus.unwrap_or(&shown[0]).source;
        let instructions = read_instructions(source, shown.len() == 1);
        let mut paragraph_ids: Vec<String> = Vec::new();
        let note = self.sources(shown.iter().copied().take(READ_MOST));
        let items = shown
            .into_iter()
            .take(READ_MOST)
            .enumerate()
            .map(|(i, e)| {
                let known = |id: &&String| self.material.paragraphs.iter().any(|p| p.id == **id);
                let mut at = String::new();
                if let Some(id) = e.paragraph_id.as_ref().filter(known) {
                    if !paragraph_ids.contains(id) {
                        paragraph_ids.push(id.clone());
                    }
                    if let Some(n) = self.material.countable_no(id) {
                        at = format!(" (Paragraph {n})");
                    }
                }
                let sentence = marked(e, format!("\"{}\"", e.text));
                item(
                    PatternStep::Read,
                    i + 1,
                    AnswerFormat::Short,
                    format!("{sentence}{at} {READ_QUESTION}"),
                )
            })
            .collect();
        let mut b = self.block_of(PatternStep::Read, instructions, items);
        b.paragraph_ids = paragraph_ids;
        b.teacher_notes = note;
        b
    }

    fn look(&self) -> Block {
        let step = PatternStep::Look;
        if self.memo.examples.is_empty() {
            return self.empty(step);
        }
        let mut lines = self.numbered_examples();
        let mut instructions = "Look at these sentences. What is the same in them?".to_string();
        let mut label = OLD_HEADING;
        if self.memo.contrast_from.is_some() {
            label = "Not correct";
            lines.push(format!("{WRONG} {label}: {}{AI_MARK}", self.memo.contrast));
            let right = match self.memo.examples.len() {
                1 => "Sentence 1 is correct.".to_string(),
                n => format!("Sentences 1–{n} are correct."),
            };
            instructions = format!("{right} The last one is not. What is missing?");
        } else if !self.memo.contrast.is_empty() {
            lines.push(format!("{label}: {}", self.memo.contrast));
            instructions = "Look at these sentences. What is the same in the numbered ones? The \
                            last one is different."
                .to_string();
        }
        let mut b = self.block_of(step, &instructions, Vec::new());
        b.scaffolds = vec![support(step, 1, "Examples", lines)];
        let mut notes = Vec::new();
        if !self.memo.contrast_point.is_empty() {
            notes.push(format!("{label}: {}", self.memo.contrast_point));
        }
        notes.push(self.sources(&self.memo.examples));
        notes.retain(|n| !n.is_empty());
        b.teacher_notes = notes.join("\n");
        b
    }

    fn questions(&self, step: PatternStep, list: &[Question]) -> Vec<Item> {
        list.iter()
            .enumerate()
            .map(|(i, q)| {
                let mut it = item(step, i + 1, AnswerFormat::Short, q.prompt.clone());
                if !q.options.is_empty() {
                    it.answer_format = Some(AnswerFormat::Choice);
                    it.options = q.options.clone();
                    it.suggested_option_indices = (0..it.options.len()).collect();
                }
                it.answer = q.answer.clone();
                it
            })
            .collect()
    }

    fn find(&self) -> Block {
        let step = PatternStep::Find;
        let mut items = self.questions(step, &self.clean.questions);
        let mut table = item(
            step,
            items.len() + 1,
            AnswerFormat::Table,
            "Write the rule in your own words.".to_string(),
        );
        table.table = Some(ItemTable {
            columns: vec!["Your rule".to_string()],
            rows: 3,
            label_heading: String::new(),
            row_labels: ["Form", "Meaning", "When we use it"]
                .map(str::to_string)
                .to_vec(),
        });
        table.answer = rule_lines(self.ask).join(" / ");
        items.push(table);
        self.block_of(
            step,
            "Look at the sentences again. Answer the questions, then write the rule.",
            items,
        )
    }

    fn rule(&self) -> Block {
        let step = PatternStep::Rule;
        let mut b = self.block_of(step, "", Vec::new());
        b.scaffolds = vec![support(step, 1, "The rule", rule_lines(self.ask))];
        match self.ask.approach {
            PatternApproach::Discover => {
                if !self.memo.contrast.is_empty() {
                    let (heading, lines) = contrast_box(self.memo);
                    b.scaffolds.push(support(step, 2, heading, lines));
                }
            }
            PatternApproach::RuleFirst => {
                b.teacher_notes = self.sources(&self.memo.examples);
                if !self.memo.examples.is_empty() {
                    b.scaffolds
                        .push(support(step, 2, "Examples", self.numbered_examples()));
                }
            }
        }
        b
    }

    fn check(&self) -> Block {
        let step = PatternStep::Check;
        if self.clean.checks.is_empty() {
            return self.empty(step);
        }
        let items = self.questions(step, &self.clean.checks);
        self.block_of(step, "Answer each question. Be ready to say why.", items)
    }

    fn practice(&self) -> Block {
        let step = PatternStep::Practice;
        let discover = self.ask.approach == PatternApproach::Discover;
        let mut items: Vec<Item> = self
            .clean
            .practice
            .iter()
            .enumerate()
            .map(|(i, p)| practice_item(i + 1, p))
            .collect();
        // The picked questions come last.
        let mut asked = Vec::new();
        for pick in self
            .picks
            .iter()
            .filter(|p| p.kind == ExampleKind::Question)
        {
            let n = items.len() + 1;
            let mut it = item(step, n, AnswerFormat::Short, String::new());
            ask_question(&mut it, pick);
            items.push(it);
            asked.push(pick);
        }
        if items.is_empty() && !discover {
            return self.empty(step);
        }
        let empty = items.is_empty();
        let instructions = if discover {
            TURN_LINE
        } else {
            "Use the rule to answer these questions."
        };
        let mut b = self.block_of(step, instructions, items);
        b.message = empty.then(|| MSG_EMPTY.to_string());
        b.teacher_notes = sources_note(&asked);
        b
    }

    fn use_it(&self) -> Block {
        let step = PatternStep::Use;
        let tasks: Vec<&Question> = [&self.clean.about_text, &self.clean.about_me]
            .into_iter()
            .flatten()
            .collect();
        if tasks.is_empty() {
            return self.empty(step);
        }
        let items = tasks
            .into_iter()
            .enumerate()
            .map(|(i, q)| {
                let mut it = item(step, i + 1, AnswerFormat::Short, q.prompt.clone());
                it.answer = q.answer.clone();
                it
            })
            .collect();
        self.block_of(
            step,
            "Now use what you learned in your own sentences.",
            items,
        )
    }

    fn share(&self) -> Block {
        let step = PatternStep::Share;
        let task = "Read one of your sentences to your partner. Say what it means and why you \
                    wrote it.";
        let mut it = item(step, 1, AnswerFormat::Blank, task.to_string());
        it.frame = share_frame(0, task, "");
        self.block_of(
            step,
            "Work with a partner. Speak, do not write. Then listen to your partner.",
            vec![it],
        )
    }

    /// The block of one step, without its 「Part A · 」.
    pub fn block(&self, step: PatternStep) -> Block {
        match step {
            PatternStep::Read => self.read(),
            PatternStep::Look => self.look(),
            PatternStep::Find => self.find(),
            PatternStep::Rule => self.rule(),
            PatternStep::Check => self.check(),
            PatternStep::Practice => self.practice(),
            PatternStep::Use => self.use_it(),
            PatternStep::Share => self.share(),
        }
    }

    /// The whole sheet, lettered Part A, B, C … (the rule on its own last page has no letter).
    pub fn blocks(&self, objective_id: &str) -> Vec<Block> {
        let discover = self.ask.approach == PatternApproach::Discover;
        let mut blocks: Vec<Block> = steps(self.ask.approach)
            .iter()
            .map(|s| self.block(*s))
            .collect();
        for (i, b) in blocks.iter_mut().enumerate() {
            if !(discover && b.pattern_step == Some(PatternStep::Rule)) {
                let letter = char::from(b'A' + (i % 26) as u8);
                b.title = format!("Part {letter} · {}", b.title);
            }
            b.objective_ids = vec![objective_id.to_string()];
        }
        blocks
    }

    /// What the teacher is told about what is missing.
    pub fn notices(&self) -> Vec<String> {
        let mut out = Vec::new();
        let examples = &self.memo.examples;
        if !examples.iter().any(|e| e.source == ExampleSource::Article) {
            out.push("沒有找到文章裡用到這個句型的句子，讀句子的部分用的是其他例句。".to_string());
        }
        if examples.len() < FEWEST_EXAMPLES {
            out.push(format!("例句只有 {} 句，可以自己補。", examples.len()));
        }
        let mut missing = Vec::new();
        if self.ask.approach == PatternApproach::Discover && self.memo.contrast.is_empty() {
            missing.push("對照句");
        }
        if self.clean.checks.len() < 2 {
            missing.push("檢查理解題");
        }
        if self.clean.practice.is_empty() {
            missing.push("練習題");
        }
        if self.clean.about_text.is_none() || self.clean.about_me.is_none() {
            missing.push("應用任務");
        }
        if !missing.is_empty() {
            out.push(format!(
                "沒有產生{}，可以按那一區的「重新產生」，或自己補。",
                missing.join("、")
            ));
        }
        out
    }
}

fn practice_item(n: usize, p: &Practice) -> Item {
    let format = if p.options.is_empty() {
        AnswerFormat::Short
    } else {
        AnswerFormat::Choice
    };
    let mut it = item(PatternStep::Practice, n, format, p.prompt.clone());
    it.options = p.options.clone();
    it.suggested_option_indices = (0..it.options.len()).collect();
    it.answer = p.answer.clone();
    it
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::material::MaterialParagraph;

    const PHONE: &str = "The price of this phone is similar to that of a bike.";
    const WRONG_PHONE: &str = "The price of this phone is similar to a bike.";

    fn example(text: &str, source: ExampleSource) -> PatternExample {
        PatternExample {
            text: text.to_string(),
            source,
            ..PatternExample::default()
        }
    }

    fn memo() -> PatternMemo {
        let exam = PatternExample {
            label: Some("114 統測".to_string()),
            ..example(PHONE, ExampleSource::Exam)
        };
        PatternMemo {
            names: Vec::new(),
            examples: vec![
                exam.clone(),
                example(
                    "My room is similar to that of my sister.",
                    ExampleSource::Ai,
                ),
            ],
            contrast: WRONG_PHONE.to_string(),
            contrast_point: "It compares a price with a bike. Compare two prices.".to_string(),
            contrast_from: Some(exam),
        }
    }

    fn block(memo: &PatternMemo, step: PatternStep) -> Block {
        let material = Material {
            paragraphs: vec![MaterialParagraph {
                id: "p7".to_string(),
                text: "The two shops sold the same phone at the same price.".to_string(),
            }],
            ..Material::default()
        };
        PatternSheet {
            ask: &PatternAsk {
                form: "be similar to that of".to_string(),
                meaning: "two things are alike".to_string(),
                function: "say how two things are alike".to_string(),
                ..PatternAsk::default()
            },
            memo,
            clean: &CleanPattern::default(),
            material: &material,
            picks: &[],
        }
        .block(step)
    }

    fn rule_box(b: &Block) -> (&str, &str) {
        let s = &b.scaffolds[1];
        (s.heading.as_deref().unwrap(), &s.content)
    }

    #[test]
    fn the_wrong_sentence_is_marked_on_both_pages() {
        let look = block(&memo(), PatternStep::Look);
        assert_eq!(
            look.instructions,
            "Sentences 1–2 are correct. The last one is not. What is missing?"
        );
        let last = look.scaffolds[0].content.lines().last().unwrap();
        assert_eq!(last, format!("✘ Not correct: {WRONG_PHONE}（AI 編寫）"));
        assert!(look.teacher_notes.starts_with("Not correct: It compares"));
        let rule = block(&memo(), PatternStep::Rule);
        assert_eq!(
            rule_box(&rule),
            (
                "Correct and Not Correct",
                format!(
                    "✔ {PHONE}（114 統測）\n✘ {WRONG_PHONE}（AI 編寫）\nWhy: It compares a price \
                     with a bike. Compare two prices."
                )
                .as_str()
            )
        );
        // The use is a sentence; the form and meaning print as the teacher has them.
        assert_eq!(
            rule.scaffolds[0].content,
            "Form: be similar to that of\nMeaning: two things are alike\nWhen we use it: We use \
             this pattern to say how two things are alike."
        );
        let mut one = memo();
        one.examples.truncate(1);
        let look = block(&one, PatternStep::Look);
        assert!(look.instructions.starts_with("Sentence 1 is correct. The"));
    }

    #[test]
    fn an_older_contrast_made_from_no_example_prints_as_before() {
        let mut old = memo();
        old.contrast_from = None;
        let look = block(&old, PatternStep::Look);
        assert!(look.instructions.ends_with("The last one is different."));
        assert!(look.scaffolds[0]
            .content
            .ends_with(&format!("\nDifferent: {WRONG_PHONE}")));
        let rule = block(&old, PatternStep::Rule);
        assert_eq!(rule_box(&rule).0, "Different");
        assert!(rule_box(&rule).1.starts_with(WRONG_PHONE));
    }

    #[test]
    fn the_rule_page_follows_a_new_wrong_sentence() {
        let mut now = memo();
        now.contrast = "My room is similar to my sister.".to_string();
        now.contrast_from = Some(now.examples[1].clone());
        let expected = block(&now, PatternStep::Rule).scaffolds[1].content.clone();
        let mut unmarked = memo();
        unmarked.contrast_from = None;
        // As it prints now, and as an older program printed it.
        for printed in [memo(), unmarked] {
            let mut blocks = [block(&printed, PatternStep::Rule)];
            follow_contrast(&mut blocks, &memo(), &now);
            assert_eq!(
                rule_box(&blocks[0]),
                ("Correct and Not Correct", expected.as_str())
            );
        }
        // What the teacher wrote stays.
        let mut blocks = [block(&memo(), PatternStep::Rule)];
        blocks[0].scaffolds[1].content = "My own words.".to_string();
        follow_contrast(&mut blocks, &memo(), &now);
        assert_eq!(rule_box(&blocks[0]).1, "My own words.");
        // A page without one gets the box.
        let none = PatternMemo::default();
        let mut blocks = [block(&none, PatternStep::Rule)];
        follow_contrast(&mut blocks, &none, &now);
        assert_eq!(rule_box(&blocks[0]).1, expected);
    }

    #[test]
    fn reading_one_sentence_is_asked_about_as_one() {
        let read = |sources: &[ExampleSource]| {
            let mut m = memo();
            let of = |s: &ExampleSource| PatternExample {
                paragraph_id: Some("p7".to_string()),
                ..example(PHONE, *s)
            };
            m.examples = sources.iter().map(of).collect();
            block(&m, PatternStep::Read)
        };
        use ExampleSource::{Ai, Article, Corpus, Exam, Textbook};
        for (sources, asked) in [
            (
                vec![Article, Ai],
                "Read the sentence from the text. What does it say?",
            ),
            (
                vec![Article, Article],
                "Read the sentences from the text. What does each one say?",
            ),
            (
                vec![Textbook],
                "Read the sentence from your textbook. What does it say?",
            ),
            (
                vec![Exam, Ai],
                "Read this sentence from a past exam. What does it say?",
            ),
            (vec![Corpus], "Read this real sentence. What does it say?"),
            (
                vec![Exam, Corpus],
                "Read these real sentences. What does each one say?",
            ),
            (vec![Ai], "Read this new sentence. What does it say?"),
        ] {
            assert_eq!(read(&sources).instructions, asked);
        }
        let b = read(&[Article]);
        assert_eq!(b.paragraph_ids, ["p7"]);
        assert!(b.items[0].prompt.contains("(Paragraph 1)"), "{:?}", b.items);
    }
}
