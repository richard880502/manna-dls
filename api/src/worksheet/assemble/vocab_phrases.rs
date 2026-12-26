//! 「Words That Go Together」 of the 單字學習單 (#687): the phrases with a sentence each, then
//! the matching sets, put together from what [`crate::worksheet::ai`] found and checked.

use super::real_examples::sources_note;
use super::vocab_sheet::{block, block_id, item, quoted, shuffled, support};
use crate::worksheet::checks::phrases::Pair;
use crate::worksheet::{AnswerFormat, Block, Item, RealExample, WordStep, MAX_NOTES_CHARS};

/// A phrase of one word, and a sentence that has it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WordPhrase {
    pub word: String,
    /// The form a student can use again: 「devote oneself to」.
    pub form: String,
    pub sentence: String,
    /// The corpus sentence that is `sentence`, when the material has no phrase.
    pub real: Option<RealExample>,
}

/// What the step is made from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WordPhrases {
    /// In the teacher's order.
    pub list: Vec<WordPhrase>,
    /// The matching sets: every gap takes one word of its set.
    pub sets: Vec<Vec<Pair>>,
    /// Words without a phrase.
    pub without: Vec<String>,
    /// Words whose gap takes another word of the set too.
    pub open: Vec<String>,
    /// The check of the pairs did not come through: there are none.
    pub unchecked: bool,
}

/// Between a phrase and its sentence.
const DASH: &str = " — ";
/// A box of the list is not longer than this, so that a long list can be edited and saved.
const BOX_CHARS: usize = 3000;

impl WordPhrase {
    fn line(&self) -> String {
        let mark = self.real.as_ref().map(RealExample::mark);
        let mark = mark.unwrap_or_default();
        format!("{}{DASH}{}{mark}", self.form, self.sentence)
    }
}

/// The lines in as few boxes as hold them.
fn boxes(lines: impl Iterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        match out.last_mut() {
            Some(last) if last.chars().count() + line.chars().count() < BOX_CHARS => {
                last.push('\n');
                last.push_str(&line);
            }
            _ => out.push(line),
        }
    }
    out
}

/// One 配對題: the gaps in the list's order, the words in another.
fn matching(seed: i64, n: usize, set: &[Pair]) -> Item {
    let gaps: Vec<String> = (1..)
        .zip(set)
        .map(|(i, p)| format!("{i}. {}", p.gap))
        .collect();
    let answers: Vec<String> = (1..)
        .zip(set)
        .map(|(i, p)| format!("{i} → {}", p.answer))
        .collect();
    let in_order: Vec<String> = set.iter().map(|p| p.answer.clone()).collect();
    let mut options = shuffled(seed, &format!("phrases:{n}"), in_order.clone());
    if options == in_order {
        options.rotate_left(1);
    }
    let prompt = format!(
        "Which word goes in each gap? Write its letter.\n{}",
        gaps.join("\n")
    );
    let mut it = item(
        block_id(WordStep::Chunks),
        n,
        AnswerFormat::Matching,
        prompt,
    );
    it.options = options;
    // By the words, not the letters: these stay right when the teacher takes a word out.
    it.answer = answers.join(", ");
    it
}

impl WordPhrases {
    pub(super) fn block(&self, seed: i64) -> Option<Block> {
        if self.list.is_empty() {
            return None;
        }
        let step = WordStep::Chunks;
        let items: Vec<Item> = (1..)
            .zip(&self.sets)
            .map(|(n, set)| matching(seed, n, set))
            .collect();
        let instructions = if items.is_empty() {
            "Read each phrase aloud with your partner."
        } else {
            "Read the phrases and their sentences. Then match the words with the phrases."
        };
        let mut b = block(step, instructions, items);
        b.scaffolds = (1..)
            .zip(boxes(self.list.iter().map(WordPhrase::line)))
            .map(|(n, lines)| {
                let heading = if n == 1 { "Phrases" } else { "More phrases" };
                let mut s = support(step, heading, lines);
                s.id = format!("{}-s{n}", block_id(step));
                s
            })
            .collect();
        b.teacher_notes = self.teacher_notes();
        Some(b)
    }

    /// Which phrases are not the material's, and where each is from.
    fn teacher_notes(&self) -> String {
        let (words, sources): (Vec<&str>, Vec<&RealExample>) = self
            .list
            .iter()
            .filter_map(|p| Some((p.word.as_str(), p.real.as_ref()?)))
            .unzip();
        if words.is_empty() {
            return String::new();
        }
        let first = format!("{}的片語和例句不是出自教材。", quoted(&words));
        let all = format!("{first}\n{}", sources_note(&sources));
        // Every sentence has its source beside it: the list of them may go, the sheet may not.
        if all.chars().count() > MAX_NOTES_CHARS {
            first
        } else {
            all
        }
    }

    /// What the teacher is told once the step is made.
    pub fn notices(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.without.is_empty() {
            out.push(format!(
                "{}沒有找到常用的片語，沒有放進 {}，可以自己補。",
                quoted(&self.without),
                super::vocab_sheet::step_name(WordStep::Chunks)
            ));
        }
        if !self.open.is_empty() {
            out.push(format!(
                "{}的片語也可以填別的字，所以只列在片語清單裡，沒有拿來配對。",
                quoted(&self.open)
            ));
        }
        if self.unchecked {
            out.push(
                "片語的配對沒有檢查成功，所以只列出片語。可以按這一區的「重新產生」。".to_string(),
            );
        }
        out
    }
}

/// The corpus sentences the lists of `block` show, read from the sheet itself: what Manna may
/// not reword while their source stands beside them.
pub fn shown_examples(block: &Block) -> Vec<RealExample> {
    if block.word_step != Some(WordStep::Chunks) {
        return Vec::new();
    }
    let lines = block.scaffolds.iter().flat_map(|s| s.content.lines());
    lines
        .filter_map(|line| {
            let (_, rest) = line.split_once(DASH)?;
            let (text, label) = rest.strip_suffix('）')?.rsplit_once('（')?;
            Some(RealExample {
                text: text.to_string(),
                label: label.to_string(),
                source: crate::worksheet::RealSource::Tatoeba,
                note: true,
                ..RealExample::default()
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::checks::vocab_sheet::BLANK;
    use crate::worksheet::{RealSource, MAX_SHEET_WORDS};

    fn phrase(word: &str, form: &str, real: bool) -> WordPhrase {
        let sentence = format!("They {word} it.");
        WordPhrase {
            word: word.to_string(),
            form: form.to_string(),
            real: real.then(|| RealExample {
                text: sentence.clone(),
                label: "CK, Tatoeba #1, CC BY 2.0 FR".to_string(),
                source: RealSource::Tatoeba,
                note: true,
                ..RealExample::default()
            }),
            sentence,
        }
    }

    fn pair(gap: &str, answer: &str) -> Pair {
        Pair {
            gap: gap.to_string(),
            answer: answer.to_string(),
        }
    }

    fn three() -> WordPhrases {
        WordPhrases {
            list: vec![
                phrase("devote", "devote oneself to", false),
                phrase("waste", "waste one's time", true),
                phrase("depend", "depend on", false),
            ],
            sets: vec![vec![
                pair("______ oneself to", "devote"),
                pair("______ one's time", "waste"),
                pair("______ on", "depend"),
            ]],
            ..WordPhrases::default()
        }
    }

    #[test]
    fn the_list_comes_before_the_matching() {
        let b = three().block(7).unwrap();
        assert_eq!(b.scaffolds.len(), 1);
        assert_eq!(b.scaffolds[0].heading.as_deref(), Some("Phrases"));
        assert_eq!(
            b.scaffolds[0].content,
            "devote oneself to — They devote it.\n\
             waste one's time — They waste it.（CK, Tatoeba #1, CC BY 2.0 FR）\n\
             depend on — They depend it."
        );
        assert_eq!(b.items.len(), 1);
        let it = &b.items[0];
        assert_eq!(it.answer_format, Some(AnswerFormat::Matching));
        assert!(it
            .prompt
            .ends_with("\n1. ______ oneself to\n2. ______ one's time\n3. ______ on"));
        assert_eq!(it.answer, "1 → devote, 2 → waste, 3 → depend");
        assert_ne!(it.options, ["devote", "waste", "depend"]);
        let mut options = it.options.clone();
        options.sort();
        assert_eq!(options, ["depend", "devote", "waste"]);
        assert!(b
            .teacher_notes
            .starts_with("「waste」的片語和例句不是出自教材。\n出處："));
    }

    #[test]
    fn without_pairs_the_phrases_are_read_aloud() {
        let phrases = WordPhrases {
            sets: Vec::new(),
            ..three()
        };
        let b = phrases.block(7).unwrap();
        assert!(b.items.is_empty());
        assert_eq!(b.instructions, "Read each phrase aloud with your partner.");
        assert_eq!(WordPhrases::default().block(7), None);
    }

    #[test]
    fn a_set_in_the_order_of_its_gaps_is_no_task() {
        for seed in 0..60 {
            let b = three().block(seed).unwrap();
            assert_ne!(b.items[0].options, ["devote", "waste", "depend"], "{seed}");
        }
    }

    /// The longest list a sheet can have is saved, and its notes fit.
    #[test]
    fn sixty_phrases_can_be_saved() {
        let list: Vec<WordPhrase> = (0..MAX_SHEET_WORDS)
            .map(|i| {
                let mut p = phrase(&format!("word{i}"), "be word enough to", true);
                p.sentence = "international ".repeat(20);
                let real = p.real.as_mut().unwrap();
                real.text = p.sentence.clone();
                real.label = "x".repeat(300);
                real.credit = Some(crate::worksheet::Credit {
                    url: "y".repeat(200),
                    ..Default::default()
                });
                p
            })
            .collect();
        let phrases = WordPhrases {
            list,
            ..WordPhrases::default()
        };
        let b = phrases.block(7).unwrap();
        let mut content = crate::worksheet::Content {
            blocks: vec![b],
            ..Default::default()
        };
        assert_eq!(content.normalise(), Ok(()));
        let headings: Vec<_> = content.blocks[0]
            .scaffolds
            .iter()
            .map(|s| s.heading.as_deref().unwrap())
            .collect();
        assert_eq!(headings[..2], ["Phrases", "More phrases"]);
    }

    #[test]
    fn the_sources_are_read_back_from_the_sheet() {
        let shown = shown_examples(&three().block(7).unwrap());
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].text, "They waste it.");
        assert_eq!(shown[0].mark(), "（CK, Tatoeba #1, CC BY 2.0 FR）");
    }

    #[test]
    fn the_teacher_is_told_in_one_sentence_each() {
        let phrases = WordPhrases {
            without: vec!["amateur".to_string()],
            open: vec!["insist".to_string()],
            ..three()
        };
        assert_eq!(
            phrases.notices(),
            [
                "「amateur」沒有找到常用的片語，沒有放進 Words That Go Together，可以自己補。",
                "「insist」的片語也可以填別的字，所以只列在片語清單裡，沒有拿來配對。",
            ]
        );
        assert!(three().notices().is_empty());
        assert!(phrases.block(7).unwrap().items[0].prompt.contains(BLANK));
    }
}
