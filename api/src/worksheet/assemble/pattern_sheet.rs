//! 句型學習單 (#642): the fixed steps put together in code from the teacher's rule and what
//! passed the checks. With 自己找規則 the rule is the last block, printed as a page of its own.

use super::real_examples::{ask_question, sources_note};
use crate::worksheet::checks::pattern_sheet::{CleanPattern, Practice, Question, FEWEST_EXAMPLES};
use crate::worksheet::material::MaterialParagraph;
use crate::worksheet::{
    source_mark, AnswerFormat, Block, BlockKind, ExampleKind, ExampleSource, Item, ItemTable,
    Level, Origin, PatternApproach, PatternAsk, PatternExample, PatternMemo, PatternStep,
    RealExample, Scaffold, ScaffoldType,
};

/// Printed after a sentence Manna wrote, on both versions.
pub const AI_MARK: &str = "（AI 編寫）";
/// Said on a block the call delivered nothing for; such a block does not print.
const MSG_EMPTY: &str = "這一區沒有產生內容，可以按「重新產生」。";
/// The one line that sends the students to the rule.
pub const TURN_LINE: &str = "Turn to the last page. Compare your rule with it and correct yours.";
const SUPPORT_KIND: &str = "標示關鍵概念或字彙";
/// Sentences 「Read the Sentences」 asks about.
const READ_MOST: usize = 5;

/// What the blocks are built from.
pub struct PatternSheet<'a> {
    pub ask: &'a PatternAsk,
    /// The names, sentences and contrast the sheet shows.
    pub memo: &'a PatternMemo,
    pub clean: &'a CleanPattern,
    /// The article, for the sentences' paragraph numbers.
    pub paragraphs: &'a [MaterialParagraph],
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
        format!("When we use it: {}", ask.function),
    ]
}

/// The contrast sentence and why it differs, on the rule's page.
fn contrast_lines(memo: &PatternMemo) -> Vec<String> {
    vec![
        memo.contrast.clone(),
        format!("Why: {}", memo.contrast_point),
    ]
}

/// 「Look Closely」 made again has another contrast sentence: the rule's page follows it, unless
/// the teacher wrote her own there.
pub fn follow_contrast(blocks: &mut [Block], before: &PatternMemo, now: &PatternMemo) {
    let old = contrast_lines(before).join("\n");
    blocks
        .iter_mut()
        .filter(|b| b.pattern_step == Some(PatternStep::Rule))
        .flat_map(|b| &mut b.scaffolds)
        .filter(|s| s.content == old)
        .for_each(|s| s.content = contrast_lines(now).join("\n"));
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
        let of = |source| {
            self.memo
                .examples
                .iter()
                .filter(move |e| e.source == source)
        };
        let (shown, instructions): (Vec<&PatternExample>, &str) =
            if of(ExampleSource::Article).next().is_some() {
                (
                    of(ExampleSource::Article).collect(),
                    "Read the sentences from the text. What does each one say?",
                )
            } else if of(ExampleSource::Textbook).next().is_some() {
                (
                    of(ExampleSource::Textbook).collect(),
                    "Read the sentences from your textbook. What does each one say?",
                )
            } else if self.memo.examples.iter().any(|e| e.source.is_picked()) {
                let examples = self.memo.examples.iter();
                let picked: Vec<&PatternExample> =
                    examples.filter(|e| e.source.is_picked()).collect();
                let instructions = if picked.iter().any(|e| e.source == ExampleSource::Corpus) {
                    "Read these real sentences. What does each one say?"
                } else {
                    "Read these sentences from past exams. What does each one say?"
                };
                (picked, instructions)
            } else {
                (
                    of(ExampleSource::Ai).collect(),
                    "Read these new sentences. What does each one say?",
                )
            };
        if shown.is_empty() {
            return self.empty(PatternStep::Read);
        }
        let mut paragraph_ids: Vec<String> = Vec::new();
        let note = self.sources(shown.iter().copied().take(READ_MOST));
        let items = shown
            .into_iter()
            .take(READ_MOST)
            .enumerate()
            .map(|(i, e)| {
                let found = e.paragraph_id.as_ref().and_then(|id| {
                    let n = self.paragraphs.iter().position(|p| &p.id == id)?;
                    Some((n + 1, id))
                });
                if let Some((_, id)) = found.filter(|(_, id)| !paragraph_ids.contains(id)) {
                    paragraph_ids.push(id.clone());
                }
                let at = found.map_or(String::new(), |(n, _)| format!(" (Paragraph {n})"));
                let sentence = marked(e, format!("\"{}\"", e.text));
                item(
                    PatternStep::Read,
                    i + 1,
                    AnswerFormat::Short,
                    format!("{sentence}{at} What does this sentence say?"),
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
        let mut instructions = "Look at these sentences. What is the same in them?";
        if !self.memo.contrast.is_empty() {
            lines.push(format!("Different: {}", self.memo.contrast));
            instructions = "Look at these sentences. What is the same in the numbered ones? The \
                            last one is different.";
        }
        let mut b = self.block_of(step, instructions, Vec::new());
        b.scaffolds = vec![support(step, 1, "Examples", lines)];
        let mut notes = Vec::new();
        if !self.memo.contrast_point.is_empty() {
            notes.push(format!("Different: {}", self.memo.contrast_point));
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
                    b.scaffolds
                        .push(support(step, 2, "Different", contrast_lines(self.memo)));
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
        let mut it = item(
            step,
            1,
            AnswerFormat::Blank,
            "Read one of your sentences to your partner. Say what it means.".to_string(),
        );
        it.frame = "My sentence is ______. It means ______.".to_string();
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
    it.answer = p.answer.clone();
    it
}
