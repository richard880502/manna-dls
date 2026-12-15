//! Steps the teacher is asked to confirm (issue #584).

use crate::text::clip_chars;
use crate::worksheet::Content;

/// The steps the teacher is asked to confirm (#584), after the saved steps are final: review
/// entries no longer among a scaffold's steps go, and each block with any left gets one line in
/// `content.notices`. Returns how many steps are left to confirm. A block that is switched off
/// prints nothing, so it asks nothing.
pub fn settle_review(content: &mut Content) -> usize {
    let mut total = 0;
    let mut notices: Vec<String> = Vec::new();
    for (i, block) in content.blocks.iter_mut().enumerate() {
        let mut flagged: Vec<String> = Vec::new();
        for s in &mut block.scaffolds {
            let steps = s.steps.clone();
            s.review.retain(|r| steps.contains(r));
            for r in &s.review {
                if !flagged.contains(r) {
                    flagged.push(r.clone());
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
