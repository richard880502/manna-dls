//! Steps that repeat from one block to the next (issue #544).

use crate::text::norm;
use crate::worksheet::{Content, KIND_STEPS};

fn step_key(step: &str) -> String {
    norm(step)
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|piece| piece.trim_matches('\''))
        .filter(|piece| !piece.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Takes out of every enabled block the steps (its `KIND_STEPS` scaffolds)
/// that the enabled block right before it still has, compared by words
/// (case, quotes, punctuation and spacing ignored; disabled blocks are
/// skipped). A block whose steps would all go keeps them all. Returns how
/// many steps were taken out. Called once on a generated worksheet before
/// it is saved (issue #544).
pub fn drop_repeated_steps(content: &mut Content) -> usize {
    let mut prev: Vec<String> = Vec::new();
    let mut total = 0;

    for block in content.blocks.iter_mut() {
        if !block.enabled {
            continue;
        }

        let keys: Vec<String> = block
            .scaffolds
            .iter()
            .filter(|s| s.kind == KIND_STEPS)
            .flat_map(|s| s.steps.iter())
            .map(|step| step_key(step))
            .collect();

        let non_empty_count = keys.iter().filter(|k| !k.is_empty()).count();
        let repeated_count = keys
            .iter()
            .filter(|k| !k.is_empty() && prev.contains(k))
            .count();

        if repeated_count > 0 && repeated_count < non_empty_count {
            for scaffold in block.scaffolds.iter_mut().filter(|s| s.kind == KIND_STEPS) {
                scaffold.steps.retain(|step| {
                    let key = step_key(step);
                    key.is_empty() || !prev.contains(&key)
                });
            }
            total += repeated_count;
        }

        prev = block
            .scaffolds
            .iter()
            .filter(|s| s.kind == KIND_STEPS)
            .flat_map(|s| s.steps.iter())
            .map(|step| step_key(step))
            .collect();
    }

    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::{Block, Scaffold};

    fn block(steps: &[&str]) -> Block {
        Block {
            scaffolds: vec![Scaffold {
                kind: KIND_STEPS.into(),
                steps: steps.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn steps(b: &Block) -> Vec<String> {
        b.scaffolds
            .iter()
            .filter(|s| s.kind == KIND_STEPS)
            .flat_map(|s| s.steps.iter().cloned())
            .collect()
    }

    #[test]
    fn a_step_of_the_block_before_is_taken_out() {
        let mut content = Content {
            blocks: vec![
                block(&[
                    "Read the question.",
                    "Circle \"At first\" and \"By the end of the night\" in the story.",
                    "Write your answer.",
                ]),
                block(&[
                    "Circle “At first” and “By the end of the night” in the story",
                    "Find two clues in paragraph 3.",
                    "read the question",
                ]),
                block(&[
                    "Circle \"At first\" and \"By the end of the night\" in the story.",
                    "Underline the verbs.",
                ]),
            ],
            ..Default::default()
        };

        let removed = drop_repeated_steps(&mut content);

        assert_eq!(removed, 2);
        assert_eq!(
            steps(&content.blocks[0]),
            vec![
                "Read the question.".to_string(),
                "Circle \"At first\" and \"By the end of the night\" in the story.".to_string(),
                "Write your answer.".to_string(),
            ]
        );
        assert_eq!(
            steps(&content.blocks[1]),
            vec!["Find two clues in paragraph 3.".to_string()]
        );
        assert_eq!(
            steps(&content.blocks[2]),
            vec![
                "Circle \"At first\" and \"By the end of the night\" in the story.".to_string(),
                "Underline the verbs.".to_string(),
            ]
        );
    }

    #[test]
    fn a_block_whose_steps_all_repeat_keeps_them() {
        let mut content = Content {
            blocks: vec![
                block(&["Read the question.", "Write your answer."]),
                block(&["Write your answer.", "Read the question."]),
            ],
            ..Default::default()
        };

        let removed = drop_repeated_steps(&mut content);

        assert_eq!(removed, 0);
        assert_eq!(
            steps(&content.blocks[1]),
            vec![
                "Write your answer.".to_string(),
                "Read the question.".to_string(),
            ]
        );
    }

    #[test]
    fn disabled_blocks_are_skipped() {
        let mut content = Content {
            blocks: vec![
                block(&["Read the text.", "Mark the clues."]),
                {
                    let mut d = block(&["Draw a map."]);
                    d.enabled = false;
                    d
                },
                block(&["Mark the clues.", "Explain your choice."]),
            ],
            ..Default::default()
        };

        let removed = drop_repeated_steps(&mut content);

        assert_eq!(removed, 1);
        assert_eq!(steps(&content.blocks[1]), vec!["Draw a map.".to_string()]);
        assert_eq!(
            steps(&content.blocks[2]),
            vec!["Explain your choice.".to_string()]
        );
    }

    #[test]
    fn a_block_without_steps_breaks_the_chain() {
        let mut content = Content {
            blocks: vec![
                block(&["Read the text.", "Mark the clues."]),
                Block::default(),
                block(&["Mark the clues.", "Explain."]),
            ],
            ..Default::default()
        };

        let removed = drop_repeated_steps(&mut content);

        assert_eq!(removed, 0);
    }
}
