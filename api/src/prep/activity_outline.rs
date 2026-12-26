//! The worksheet a 課堂活動 is planned around (#351), as the model reads it: its title, its 學習目標,
//! then each block by its printed letter (kind, title, 作答指示, questions without answers,
//! scaffolds, Key Vocabulary). The plan's steps then name the blocks the way the sheet prints
//! them (「B 區」).

use std::collections::HashMap;

use crate::text::clip_chars;
use crate::worksheet::AnswerFormat;
use crate::worksheet::{Block, Content, PatternStep, ScaffoldType};

/// The rule a 句型學習單 teaches, as its page prints it: the script asks about the pattern the way
/// the rule does, since a question about anything else misleads the students (#702).
fn rule_lines(b: &Block) -> Vec<String> {
    if b.pattern_step != Some(PatternStep::Rule) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for s in b.scaffolds.iter().filter(|s| !s.content.trim().is_empty()) {
        if out.is_empty() {
            out.push("  這份學習單教的句型規則（問句型時照這裡寫的問）：".to_string());
        }
        out.push(format!("  {}：", s.heading.as_deref().unwrap_or(&s.kind)));
        out.extend(
            s.content
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(|line| format!("    {}", clip_chars(line, 300))),
        );
    }
    out
}

/// Summarize scaffolds without including any reference answers.
pub(crate) fn scaffolds_line(b: &Block) -> Option<String> {
    let scaffolds: Vec<String> = b
        .scaffolds
        .iter()
        .map(|s| match s.kind_type {
            ScaffoldType::Procedural => format!("{}（{} 步）", s.kind, s.steps.len()),
            _ => match &s.bank {
                Some(bank) => format!(
                    "{}：{}",
                    s.kind,
                    bank.words
                        .iter()
                        .map(|w| w.word.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                None => s.kind.clone(),
            },
        })
        .collect();
    (!scaffolds.is_empty()).then(|| format!("  鷹架：{}", scaffolds.join("；")))
}

/// The worksheet `title` with `content`, its blocks named by `labels` (block id → printed letter).
/// No answers and no ids: the model only plans the lesson around it.
pub fn outline(title: &str, content: &Content, labels: &HashMap<String, String>) -> String {
    let mut out = vec![format!("學習單標題：{}", clip_chars(title.trim(), 80))];
    let goals: Vec<String> = content
        .objectives
        .iter()
        .filter(|o| !o.text.trim().is_empty())
        .enumerate()
        .map(|(i, o)| {
            let mut line = format!(
                "{}. （{}）{}",
                i + 1,
                o.kind.label(),
                clip_chars(o.text.trim(), 160)
            );
            if !o.student_facing_en.trim().is_empty() {
                line.push_str(&format!(
                    " / {}",
                    clip_chars(o.student_facing_en.trim(), 160)
                ));
            }
            line
        })
        .collect();
    if !goals.is_empty() {
        out.push("學習單的學習目標：".to_string());
        out.extend(goals);
    }
    out.push("各區：".to_string());
    let mut any = false;
    for b in content.blocks.iter().filter(|b| b.enabled) {
        any = true;
        let head = match labels
            .get(&b.id)
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
        {
            Some(l) => format!("【{l} 區，學習單上印 Part {l}】"),
            None => "【沒有字母】".to_string(),
        };
        out.push(format!(
            "{head}{}｜標題：{}",
            b.kind.label(),
            clip_chars(b.title.trim(), 80)
        ));
        if !b.instructions.trim().is_empty() {
            out.push(format!(
                "  作答指示：{}",
                clip_chars(b.instructions.trim(), 200)
            ));
        }
        for (k, i) in b.items.iter().enumerate() {
            out.push(format!(
                "  第 {} 題（{}）：{}",
                k + 1,
                i.format()
                    .as_ref()
                    .map(AnswerFormat::as_str)
                    .unwrap_or("未指定"),
                clip_chars(i.prompt.trim(), 120)
            ));
        }
        if let Some(line) = scaffolds_line(b) {
            out.push(line);
        }
        let framed: Vec<String> = b
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| !i.frame.trim().is_empty())
            .map(|(k, _)| (k + 1).to_string())
            .collect();
        if !framed.is_empty() {
            out.push(format!("  有句型框架的題目：第 {} 題", framed.join("、")));
        }
        if !b.vocabulary.is_empty() {
            out.push(format!(
                "  Key Vocabulary：{}",
                b.vocabulary
                    .iter()
                    .map(|v| v.word.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        out.extend(rule_lines(b));
    }
    if !any {
        out.push("（學習單還沒有區塊）".to_string());
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::{BlockKind, Item, Objective, Scaffold};

    fn block(id: &str, kind: BlockKind, title: &str, items: Vec<Item>) -> Block {
        Block {
            id: id.into(),
            kind,
            title: title.into(),
            enabled: true,
            items,
            ..Block::default()
        }
    }

    fn item(prompt: &str, answer: &str) -> Item {
        Item {
            id: format!("i-{prompt}"),
            prompt: prompt.into(),
            answer: answer.into(),
            answer_format: Some("簡答題".into()),
            ..Item::default()
        }
    }

    fn labels(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn blocks_are_named_by_letter_and_disabled_ones_are_left_out() {
        let mut off = block("b3", BlockKind::Activity, "Hidden", vec![]);
        off.enabled = false;
        let content = Content {
            blocks: vec![
                block("b1", BlockKind::Warmup, "Think of a store", vec![]),
                block("b2", BlockKind::Activity, "Plan and result", vec![]),
                off,
            ],
            ..Content::default()
        };
        let text = outline(
            "L8",
            &content,
            &labels(&[("b1", "A"), ("b2", "B"), ("b3", "C")]),
        );
        assert!(text.starts_with("學習單標題：L8\n各區：\n"), "{text}");
        assert!(
            text.contains("【A 區，學習單上印 Part A】暖身｜標題：Think of a store"),
            "{text}"
        );
        assert!(
            text.contains("【B 區，學習單上印 Part B】活動｜標題：Plan and result"),
            "{text}"
        );
        assert!(!text.contains("Hidden"), "{text}");
    }

    #[test]
    fn a_rule_block_shows_the_rule_it_teaches() {
        let scaffold = |heading: &str, content: &str| Scaffold {
            kind: "Rule".into(),
            heading: Some(heading.into()),
            content: content.into(),
            ..Scaffold::default()
        };
        let mut b = block("b1", BlockKind::Activity, "Rule", vec![]);
        b.pattern_step = Some(PatternStep::Rule);
        b.scaffolds = vec![
            scaffold(
                "The rule",
                "Form: A is almost identical to that/those of B.\nMeaning: Two things are nearly the same.\nWhen we use it: We use this pattern to compare two things without repeating the noun.",
            ),
            scaffold(
                "Right and wrong",
                "✓ The ears of a hare are longer than those of a rabbit.\n✗ The ears of a hare are longer than a rabbit.",
            ),
        ];
        let content = Content {
            blocks: vec![b],
            ..Content::default()
        };
        let text = outline("L8", &content, &labels(&[("b1", "A")]));
        let rule =
            "\n  這份學習單教的句型規則（問句型時照這裡寫的問）：\n  The rule：\n    Form: A is \
                    almost identical to that/those of B.\n    Meaning: Two things are nearly the \
                    same.\n    When we use it: We use this pattern to compare two things without \
                    repeating the noun.\n  Right and wrong：\n    ✓ The ears of a hare are longer \
                    than those of a rabbit.\n    ✗ The ears of a hare are longer than a rabbit.";
        assert!(text.ends_with(rule), "{text}");

        // Another block's support is named, not printed.
        let mut other = content.clone();
        other.blocks[0].pattern_step = None;
        let text = outline("L8", &other, &labels(&[("b1", "A")]));
        assert!(!text.contains("句型規則"), "{text}");
        assert!(!text.contains("almost identical"), "{text}");
    }

    #[test]
    fn answers_are_never_shown() {
        let mut b = block(
            "b1",
            BlockKind::Activity,
            "Clues",
            vec![item("What did the shopper plan to buy?", "SECRET-ANSWER")],
        );
        b.items[0].frame = "The shopper planned to buy ___.".into();
        b.instructions = "Circle the clues.".into();
        let content = Content {
            blocks: vec![b],
            ..Content::default()
        };
        let text = outline("L8", &content, &labels(&[("b1", "A")]));
        assert!(!text.contains("SECRET-ANSWER"), "{text}");
        assert!(text.contains("  作答指示：Circle the clues."), "{text}");
        assert!(
            text.contains("  第 1 題（簡答題）：What did the shopper plan to buy?"),
            "{text}"
        );
        assert!(text.contains("  有句型框架的題目：第 1 題"), "{text}");
    }

    #[test]
    fn only_written_objectives_are_listed() {
        let goal = |id: &str, text: &str| -> Objective {
            serde_json::from_value(serde_json::json!({
                "id": id, "type": "content", "text": text,
                "student_facing_en": if text.is_empty() { "" } else { "I can compare." },
            }))
            .unwrap()
        };
        let content = Content {
            objectives: vec![goal("o1", "學生能比較計畫與結果"), goal("o2", "  ")],
            ..Content::default()
        };
        let text = outline("L8", &content, &HashMap::new());
        assert!(
            text.contains(
                "學習單的學習目標：\n1. （內容目標）學生能比較計畫與結果 / I can compare."
            ),
            "{text}"
        );
        assert!(!text.contains("2. "), "{text}");
    }

    #[test]
    fn an_empty_sheet_and_a_block_without_a_letter() {
        let empty = outline("L8", &Content::default(), &HashMap::new());
        assert!(empty.ends_with("各區：\n（學習單還沒有區塊）"), "{empty}");
        let content = Content {
            blocks: vec![block("b9", BlockKind::ExitTicket, "Exit", vec![])],
            ..Content::default()
        };
        let text = outline("L8", &content, &HashMap::new());
        assert!(
            text.contains("【沒有字母】Exit ticket｜標題：Exit"),
            "{text}"
        );
    }
}
