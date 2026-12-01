//! Where the worksheet of a chat turn came from, when the conversation was opened for a worksheet
//! made outside one (用對話修改, `prep_sessions.source_worksheet_id`): 逐步設計's unit and lesson,
//! or the latest completed SIOP check of the 初稿檢核 draft the worksheet was converted from.
//!
//! It is context, not a tool: it is short, it is the same for every turn of the conversation (so
//! it sits in the fixed prefix, after the prompt's own part, and the prompt cache covers it), and
//! the model needs it for the very questions it is there for (「照 SIOP 1-2 的缺項，建議我改哪一
//! 區、怎麼改」) without spending a call to fetch it. The check's evidence points at the draft's
//! blocks (「B:2」); a converted worksheet's blocks are the draft's in order (`b1`, `b2`, …), so
//! each place is named as the worksheet names that block now (「C 區（block_id: b2）」), which is
//! also what the editing tools take.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;

use super::tools::Work;
use crate::error::AppResult;
use crate::prep::selfcheck::{Rating, ITEMS};
use crate::text::clip_chars;
use crate::worksheet::store::Worksheet;

/// What a turn adds to its fixed prefix.
pub struct Origin {
    /// What the model reads.
    pub text: String,
    /// What the interaction's snapshot records (ids and counts, no teacher text).
    pub record: Value,
}

/// The origin of `ws` when the conversation `source_worksheet_id` was opened for it; `None` for
/// any other worksheet (one the conversation made) or one with nothing to tell.
pub async fn read(
    db: &PgPool,
    source_worksheet_id: Option<i64>,
    ws: &Worksheet,
    work: &Work<'_>,
) -> AppResult<Option<Origin>> {
    if source_worksheet_id != Some(ws.id) {
        return Ok(None);
    }
    let entry: Option<String> = sqlx::query_scalar("SELECT entry FROM worksheets WHERE id = $1")
        .bind(ws.id)
        .fetch_optional(db)
        .await?
        .flatten();
    match entry.as_deref() {
        Some("lesson") => stepwise(db, ws).await,
        Some("draft_review") => draft_review(db, ws, work).await,
        _ => Ok(None),
    }
}

/// 逐步設計: the unit and the lesson the worksheet was made from.
async fn stepwise(db: &PgPool, ws: &Worksheet) -> AppResult<Option<Origin>> {
    let Some(lesson_id) = ws.lesson_id else {
        return Ok(None);
    };
    let names: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT u.id, u.title, l.title FROM lessons l JOIN units u ON u.id = l.unit_id
          WHERE l.id = $1 AND l.deleted_at IS NULL AND u.deleted_at IS NULL",
    )
    .bind(lesson_id)
    .fetch_optional(db)
    .await?;
    let Some((unit_id, unit, lesson)) = names else {
        return Ok(None);
    };
    Ok(Some(Origin {
        text: format!(
            "這份學習單的來源：老師在「逐步設計」裡做的（單元「{}」，課例「{}」）。學習目標、各段的任務、暖身與 Exit ticket 是老師在七個步驟裡自己決定的。",
            clip_chars(unit.trim(), 80),
            clip_chars(lesson.trim(), 80)
        ),
        record: json!({ "source": "stepwise", "lesson_id": lesson_id, "unit_id": unit_id }),
    }))
}

/// One judged item of a draft check (`draft_review_checks.items`), read as stored.
#[derive(Deserialize)]
struct CheckItem {
    id: String,
    rating: Rating,
    #[serde(default)]
    evidence: Vec<CheckEvidence>,
    #[serde(default)]
    gap: String,
    /// Where the teacher would make the change (checks before #203 have none).
    #[serde(default)]
    fix_at: Option<CheckFixAt>,
}

/// `fix_at` as stored: a draft block, and `in` it or a new block `before`／`after` it.
#[derive(Deserialize)]
struct CheckFixAt {
    block: String,
    place: String,
}

#[derive(Deserialize)]
struct CheckEvidence {
    /// The draft block's letter (「B」, 「A2」 after 26 blocks).
    block: String,
    line: usize,
    #[serde(default)]
    quote: String,
}

/// The draft block a letter of [`crate::worksheet::assemble::letter`] stands for (0-based).
fn draft_index(letter: &str) -> Option<usize> {
    let mut chars = letter.chars();
    let c = chars.next().filter(char::is_ascii_uppercase)?;
    let rest = chars.as_str();
    let round = if rest.is_empty() {
        1
    } else {
        rest.parse::<usize>().ok().filter(|n| *n >= 2)?
    };
    Some((round - 1) * 26 + usize::from(c as u8 - b'A'))
}

/// How the worksheet names its block `block_id` now: its letter, else its title, else its place;
/// with the id the tools take. A block that is gone or switched off says so.
fn block_name(work: &Work<'_>, block_id: &str) -> String {
    let Some((pos, b)) = work
        .content
        .blocks
        .iter()
        .enumerate()
        .find(|(_, b)| b.id == block_id)
    else {
        return "（學習單裡已經沒有這一區）".to_string();
    };
    let name = match work.labels.get(block_id).filter(|l| !l.is_empty()) {
        Some(l) => format!("{l} 區"),
        None if !b.title.trim().is_empty() => format!("「{}」", clip_chars(b.title.trim(), 30)),
        None => format!("第 {} 區", pos + 1),
    };
    if b.enabled {
        format!("{name}（block_id: {block_id}）")
    } else {
        format!("{name}（block_id: {block_id}，已關閉）")
    }
}

fn decision_text(choice: &str, reason: &str) -> Option<String> {
    match choice {
        "revise" => Some("老師選了「我會修改」".to_string()),
        "keep" => Some(format!(
            "老師選了「保留原設計」，理由：{}",
            clip_chars(reason.trim(), 240)
        )),
        "not_applicable" => Some("老師選了「不適用」".to_string()),
        _ => None,
    }
}

/// 初稿檢核: the latest completed check of the draft version the worksheet was converted from (or,
/// when that version was never checked, of the latest earlier version that was).
async fn draft_review(db: &PgPool, ws: &Worksheet, work: &Work<'_>) -> AppResult<Option<Origin>> {
    let conversion: Option<(i64, i32)> = sqlx::query_as(
        "SELECT c.review_id, c.version_no
           FROM draft_review_conversions c JOIN draft_reviews r ON r.id = c.review_id
          WHERE c.worksheet_id = $1 AND r.teacher_id = $2
          ORDER BY c.id DESC LIMIT 1",
    )
    .bind(ws.id)
    .bind(ws.teacher_id)
    .fetch_optional(db)
    .await?;
    let Some((review_id, converted)) = conversion else {
        return Ok(None);
    };
    // Checks only ever run on the latest version, so the newest id is also the newest version.
    let check: Option<(i64, i32, sqlx::types::Json<Vec<CheckItem>>)> = sqlx::query_as(
        "SELECT id, version_no, items FROM draft_review_checks
          WHERE review_id = $1 AND status = 'done' AND version_no <= $2
          ORDER BY id DESC LIMIT 1",
    )
    .bind(review_id)
    .bind(converted)
    .fetch_optional(db)
    .await?;
    let Some((check_id, checked, items)) = check else {
        return Ok(Some(Origin {
            text: "這份學習單的來源：老師的初稿從「初稿檢核」轉入。這份初稿轉入前沒有完成的 SIOP 檢核。".to_string(),
            record: json!({ "source": "draft_review", "review_id": review_id,
                            "converted_version_no": converted, "check_id": null }),
        }));
    };
    let decisions: HashMap<String, (String, String)> =
        sqlx::query_as::<_, (String, String, String)>(
            "SELECT DISTINCT ON (item_id) item_id, choice, reason FROM draft_review_decisions
          WHERE check_id = $1 ORDER BY item_id, id DESC",
        )
        .bind(check_id)
        .fetch_all(db)
        .await?
        .into_iter()
        .map(|(item, choice, reason)| (item, (choice, reason)))
        .collect();
    let same_version = checked == converted;
    // A draft block as the worksheet names it now (the draft's letter when the versions differ).
    let named = |letter: &str| -> String {
        match (same_version, draft_index(letter)) {
            (true, Some(i)) => block_name(work, &format!("b{}", i + 1)),
            _ => format!("初稿 {letter} 區"),
        }
    };
    let place = |e: &CheckEvidence| -> String {
        let block = named(&e.block);
        let quote = e.quote.trim();
        if quote.is_empty() {
            format!("{block}第 {} 行", e.line)
        } else {
            format!("{block}第 {} 行「{}」", e.line, clip_chars(quote, 180))
        }
    };
    let name_of = |id: &str| ITEMS.iter().find(|i| i.id == id).map_or("", |i| i.name);
    let mut lines: Vec<String> = Vec::new();
    let mut met: Vec<&str> = Vec::new();
    for item in &items.0 {
        if item.rating == Rating::Met {
            met.push(item.id.as_str());
            continue;
        }
        let mut line = format!(
            "- {} {}：{}",
            item.id,
            name_of(&item.id),
            item.rating.label()
        );
        if !item.gap.trim().is_empty() {
            line.push_str(&format!("；缺項：{}", item.gap.trim()));
        }
        if item.evidence.is_empty() {
            line.push_str("；依據：初稿上沒有可引用的位置");
        } else {
            let places: Vec<String> = item.evidence.iter().map(place).collect();
            line.push_str(&format!("；依據：{}", places.join("、")));
        }
        if let Some(fix) = &item.fix_at {
            let block = named(&fix.block);
            match fix.place.as_str() {
                "before" => line.push_str(&format!("；檢核建議在{block}前面新增一區")),
                "after" => line.push_str(&format!("；檢核建議在{block}後面新增一區")),
                _ => line.push_str(&format!("；檢核建議修改{block}")),
            }
        }
        if let Some(d) = decisions
            .get(&item.id)
            .and_then(|(choice, reason)| decision_text(choice, reason))
        {
            line.push_str(&format!("；{d}"));
        }
        lines.push(line);
    }
    let version_note = if same_version {
        format!("（第 {checked} 版初稿，就是轉入的那一版）")
    } else {
        format!(
            "（第 {checked} 版初稿；轉入的是第 {converted} 版，轉入的那一版沒有檢核，所以依據只寫初稿的區塊代號，對應到學習單時請看引文）"
        )
    };
    let mut text = format!(
        "這份學習單的來源：老師的初稿從「初稿檢核」轉入。以下是這份初稿最近一次完成的 SIOP 檢核{version_note}。檢核只指出缺項，不替老師寫改寫內容；老師問要怎麼改時，再依學習單目前的內容建議改哪一區、怎麼改。依據與檢核建議的位置都是檢核當時的初稿，已換成這份學習單對應的區塊；學習單之後可能又改過。\n"
    );
    if lines.is_empty() {
        text.push_str("部分符合或未見的項目：沒有。\n");
    } else {
        text.push_str("部分符合或未見的項目：\n");
        text.push_str(&lines.join("\n"));
        text.push('\n');
    }
    if !met.is_empty() {
        text.push_str(&format!("符合的項目：{}\n", met.join("、")));
    }
    Ok(Some(Origin {
        text: text.trim_end().to_string(),
        record: json!({
            "source": "draft_review", "review_id": review_id, "converted_version_no": converted,
            "check_id": check_id, "check_version_no": checked, "items": items.0.len(),
            "listed": lines.len(), "decisions": decisions.len(),
        }),
    }))
}

#[cfg(test)]
mod tests {
    use super::draft_index;
    use crate::worksheet::assemble::letter;

    #[test]
    fn a_draft_letter_is_the_block_it_was_given_to() {
        for i in 0..78 {
            assert_eq!(draft_index(&letter(i)), Some(i), "{}", letter(i));
        }
        for bad in ["", "a", "1", "B1", "Bx", "AA"] {
            assert_eq!(draft_index(bad), None, "{bad}");
        }
    }
}
