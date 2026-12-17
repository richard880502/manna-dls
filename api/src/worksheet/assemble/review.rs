//! Steps the teacher is asked to confirm (issue #584).

use crate::text::clip_chars;
use crate::worksheet::{AnswerFormat, Content};

/// The steps the teacher is asked to confirm (#584), after the saved steps are final: review
/// entries no longer among a scaffold's steps go. When at least two steps would remain after
/// removing the flagged steps, those steps are dropped without notice; otherwise each block
/// with any left gets one line in `content.notices`. Returns how many steps are left to
/// confirm. A block that is switched off prints nothing, so it asks nothing.
pub fn settle_review(content: &mut Content) -> usize {
    let mut total = 0;
    let mut notices: Vec<String> = Vec::new();
    for (i, block) in content.blocks.iter_mut().enumerate() {
        let mut flagged: Vec<String> = Vec::new();
        for s in &mut block.scaffolds {
            let steps = s.steps.clone();
            s.review.retain(|r| steps.contains(r));
            if steps.len().saturating_sub(s.review.len()) >= 2 {
                let to_remove: Vec<String> = s.review.clone();
                s.steps.retain(|st| !to_remove.contains(st));
                s.review.clear();
            } else {
                for r in &s.review {
                    if !flagged.contains(r) {
                        flagged.push(r.clone());
                    }
                }
            }
        }
        if flagged.is_empty() || !block.enabled {
            continue;
        }
        total += flagged.len();
        let title = block.title.trim();
        let name = if title.is_empty() {
            format!("第 {} 區", i + 1)
        } else {
            title.to_string()
        };
        let more = if flagged.len() > 1 {
            format!("等 {} 步", flagged.len())
        } else {
            String::new()
        };
        notices.push(format!(
            "「{name}」的步驟用到這一區題目裡沒有的細節，請確認：「{}」{more}。",
            clip_chars(&flagged[0], 60)
        ));
    }
    content.notices.extend(notices);
    total
}

/// The answer formats the teacher ticked that no question of a block in use came out as: one
/// line in `content.notices` names them, so a missing 圖像組織 is not a surprise (#597).
pub fn note_missing_formats(content: &mut Content, ticked: &[String]) -> Vec<String> {
    let used: Vec<AnswerFormat> = content
        .blocks
        .iter()
        .filter(|b| b.enabled)
        .flat_map(|b| b.items.iter())
        .filter_map(|i| i.format())
        .collect();
    let missing: Vec<String> = ticked
        .iter()
        .filter(|f| !used.contains(&AnswerFormat::from(f.as_str())))
        .cloned()
        .collect();
    if !missing.is_empty() {
        content.notices.push(format!(
            "勾了「{}」，這次的學習單沒有這種題型。可以在對話請 Manna 加一題，或自己把一題改成這種作答方式。",
            missing.join("」「")
        ));
    }
    missing
}
