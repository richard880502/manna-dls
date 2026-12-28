//! What the author can tick: her own records of one worksheet, read each time the dialog opens
//! and again when she saves. A `ref` is made of the record's id, so it stays the same from one
//! reading to the next.

use std::collections::HashMap;

use sqlx::types::Json;
use sqlx::PgConnection;

use super::{Candidate, Item, Part};
use crate::error::AppResult;
use crate::prep::is_bare_label;
use crate::unit_core::{self, questions};
use crate::worksheet::assemble::project;
use crate::worksheet::export::{block_text, heading};
use crate::worksheet::revise::{ORIGIN_TEACHER, STATUS_FAILED, STATUS_RUNNING};
use crate::worksheet::{Audience, Content, Level};

/// Small changes that follow one another are one item (web `FOLDED_CAUSES`).
const FOLDED_CAUSES: [&str; 3] = ["edit", "vocabulary", "pictures"];

/// Every record of the teacher's worksheet she can share, in the order of the dialog. `shared` is
/// not known here.
pub(super) async fn of_worksheet(
    conn: &mut PgConnection,
    teacher_id: i64,
    worksheet_id: i64,
) -> AppResult<Vec<Candidate>> {
    let unit = unit_core::unit_of_worksheet(&mut *conn, worksheet_id).await?;
    let mut out = core(conn, teacher_id, unit).await?;
    // The versions first: a request about one block is shown with the block's printed heading.
    let (versions, headings) = versions(conn, worksheet_id).await?;
    out.extend(chat(conn, teacher_id, worksheet_id, &headings).await?);
    out.extend(versions);
    out.extend(records(conn, teacher_id, worksheet_id).await?);
    out.extend(reflections(conn, teacher_id, unit).await?);
    Ok(out)
}

fn candidate(
    reference: String,
    kind: &str,
    group: &str,
    label: String,
    own: bool,
    parts: Vec<Part>,
) -> Candidate {
    Candidate {
        reference,
        shared: false,
        item: Item {
            kind: kind.to_string(),
            group: group.to_string(),
            label,
            own,
            parts,
        },
    }
}

/// A text about the whole worksheet.
fn whole(text: String) -> Vec<Part> {
    vec![Part {
        block_id: None,
        heading: None,
        text,
    }]
}

/// 「5. 學生可能怎麼想或誤解？」
fn question_label(id: &str) -> String {
    let prompt = questions::find(id).map_or("", |q| q.prompt);
    format!("{}. {prompt}", id.trim_start_matches('Q'))
}

/// 單元想法: the answers of the newest version written before teaching.
async fn core(
    conn: &mut PgConnection,
    teacher_id: i64,
    unit: Option<i64>,
) -> AppResult<Vec<Candidate>> {
    let answers = unit_core::answers(conn, teacher_id, unit, &questions::QUESTION_IDS).await?;
    let mut focuses: Vec<i64> = Vec::new();
    let mut out = Vec::new();
    for a in answers {
        if focuses.last() != Some(&a.focus_id) {
            focuses.push(a.focus_id);
        }
        let (Some(question), Some(answer)) = (a.question_id, a.answer) else {
            continue;
        };
        out.push(candidate(
            format!("core:{}:{question}", a.focus_id),
            "core",
            &format!("單元想法｜{}", focus_name(&a.big_idea, focuses.len())),
            question_label(&question),
            true,
            whole(answer),
        ));
    }
    Ok(out)
}

fn focus_name(big_idea: &str, position: usize) -> String {
    if big_idea.trim().is_empty() {
        format!("學習重點 {position}")
    } else {
        big_idea.trim().to_string()
    }
}

/// What Manna did in a turn whose result is not a text; `kind` is `prep_turns.kind`.
fn made(kind: &str) -> &'static str {
    match kind {
        "assessment" => "設計了一份評量",
        "activity" => "規劃了教學活動",
        "resources" => "找了教學資源",
        "comprehension" => "做了一份閱讀理解題",
        "tiered" => "做了一份差異化學習單",
        "kit" => "做了一套教學活動和學習單",
        "vocabulary" => "做了一份單字學習單",
        "pattern" => "做了一份句型學習單",
        _ => "做了一份學習單",
    }
}

/// 備課對話: what she asked for in the finished turns about this worksheet and on its blocks, and
/// what Manna answered, oldest first. The label of a chip she pressed without typing is not a
/// request of hers ([`is_bare_label`]), so it is no 說明 either. `headings`: each block's printed heading now.
async fn chat(
    conn: &mut PgConnection,
    teacher_id: i64,
    worksheet_id: i64,
    headings: &HashMap<String, String>,
) -> AppResult<Vec<Candidate>> {
    #[derive(sqlx::FromRow)]
    struct Exchange {
        /// `chat` for a turn, `block` for a request about one block.
        origin: String,
        id: i64,
        /// `prep_turns.kind`; NULL for a block.
        turn: Option<String>,
        asked: String,
        answered: Option<String>,
        block_id: Option<String>,
        block_title: Option<String>,
    }
    // A deleted conversation keeps its turns, so it is left out by its own mark.
    let exchanges: Vec<Exchange> = sqlx::query_as(
        "SELECT 'chat' AS origin, t.id, t.kind AS turn, t.request AS asked,
                CASE WHEN t.kind = 'revise' THEN t.result ->> 'reply'
                     WHEN t.kind IN ('chat', 'ask') THEN t.result ->> 'answer' END AS answered,
                NULL AS block_id, NULL AS block_title, t.created_at
           FROM prep_turns t
           JOIN prep_sessions s ON s.id = t.session_id
           JOIN worksheets w ON w.id = $1
          WHERE s.teacher_id = $2 AND s.deleted_at IS NULL AND t.status = 'done'
            AND (COALESCE(t.worksheet_id, t.chat_worksheet_id) = w.id
                 OR (t.worksheet_id IS NULL AND t.chat_worksheet_id IS NULL
                     AND s.id = w.prep_session_id))
         UNION ALL
         SELECT 'block', p.id, NULL, p.instruction, p.reply, p.block_id,
                p.base_block ->> 'title', p.created_at
           FROM worksheet_block_proposals p
          WHERE p.worksheet_id = $1 AND p.teacher_id = $2 AND p.origin = $3
            AND p.status NOT IN ($4, $5)
          ORDER BY created_at, origin, id",
    )
    .bind(worksheet_id)
    .bind(teacher_id)
    .bind(ORIGIN_TEACHER)
    .bind(STATUS_RUNNING)
    .bind(STATUS_FAILED)
    .fetch_all(conn)
    .await?;
    let mut out = Vec::new();
    for e in exchanges {
        let answered = match e.turn.as_deref() {
            Some("chat" | "ask" | "revise") | None => e.answered.unwrap_or_default(),
            Some(kind) => made(kind).to_string(),
        };
        let heading = e.block_id.as_ref().and_then(|id| {
            headings
                .get(id)
                .cloned()
                .or(e.block_title.clone())
                .filter(|h| !h.trim().is_empty())
        });
        for (what, who, own, text) in [
            ("ask", "老師的要求", true, e.asked),
            ("reply", "Manna 的回應", false, answered),
        ] {
            if text.trim().is_empty() || (own && is_bare_label(&text)) {
                continue;
            }
            out.push(candidate(
                format!("{}:{}:{what}", e.origin, e.id),
                "chat",
                "備課對話",
                format!("第 {} 則｜{who}", out.len() + 1),
                own,
                vec![Part {
                    block_id: e.block_id.clone(),
                    heading: heading.clone(),
                    text: text.trim().to_string(),
                }],
            ));
        }
    }
    Ok(out)
}

/// One block of a version as the student sheet prints it.
struct Printed {
    part: Part,
    /// What tells whether the block changed: without the letter and the question numbers, which
    /// another block that comes or goes before this one moves.
    compared: String,
}

/// The student sheet of a version, block by block: the first level only, and never an answer,
/// evidence or a teacher note ([`block_text`]).
fn printed(mut content: Content) -> Vec<Printed> {
    let level = content.levels.first().copied().unwrap_or(Level::Standard);
    // Each block keeps its own word list instead of the worksheet's list on the last page.
    content.vocabulary_at_end = false;
    project("", &content, level, Audience::Student)
        .blocks
        .into_iter()
        .map(|mut b| {
            let part = Part {
                block_id: Some(b.id.clone()),
                heading: Some(heading(&b)),
                text: block_text(&b),
            };
            for (item, no) in b.items.iter_mut().zip(1..) {
                item.no = no;
            }
            Printed {
                part,
                compared: format!("{}\n{}", b.title, block_text(&b)),
            }
        })
        .collect()
}

#[derive(sqlx::FromRow)]
struct VersionRow {
    version_no: i32,
    cause: String,
    source: Option<serde_json::Value>,
    empty: bool,
}

/// The versions with small changes that follow one another put together, oldest first.
fn runs(rows: Vec<VersionRow>) -> Vec<Vec<VersionRow>> {
    let small = |r: &VersionRow| FOLDED_CAUSES.contains(&r.cause.as_str());
    let mut out: Vec<Vec<VersionRow>> = Vec::new();
    for row in rows {
        match out.last_mut() {
            Some(run) if small(&run[0]) && small(&row) => run.push(row),
            _ => out.push(vec![row]),
        }
    }
    out
}

/// What the version list calls a version (web `versionLabel`). `oldest`: it is the first one with
/// blocks.
fn cause_label(row: &VersionRow, oldest: bool) -> String {
    let source = |key: &str| row.source.as_ref().map(|s| &s[key]);
    let cause = source("cause").and_then(|c| c.as_str());
    match cause.unwrap_or(&row.cause) {
        "created" => "建立",
        "generate" if !oldest => "整份重新產生",
        "differentiate" => "差異化學習單",
        "regenerate" => "重新產生一區",
        "add_activities" => "加入活動",
        "block_proposal" | "block_proposal_pictures" => "Manna 修改一區",
        "prep_turn" | "revise" => "對話修改",
        "edit" => "手動編輯",
        "undo" => "復原",
        "vocabulary" => "字詞",
        "pictures" => "圖片",
        "restore" => {
            let whole = source("adopted_kind").is_some_and(|k| k == "worksheet");
            match source("adopted_version_no").and_then(|n| n.as_i64()) {
                Some(n) if whole => return format!("還原成第 {n} 版"),
                _ => "採用一區的過往版本",
            }
        }
        _ if oldest => "Manna 產生",
        _ => "修改",
    }
    .to_string()
}

fn run_label(run: &[VersionRow], oldest: bool) -> String {
    let first = run[0].version_no;
    if let [one] = run {
        return format!("第 {first} 版｜{}", cause_label(one, oldest));
    }
    let what = if run.iter().all(|r| r.cause == "edit") {
        "手動編輯"
    } else {
        "小修改（手動編輯、字詞、圖片）"
    };
    format!("第 {first}–{} 版｜{what}", run[run.len() - 1].version_no)
}

/// 學習單版本: the blocks each version changed, as its student sheet prints them. Also the heading
/// of every block of the newest version.
async fn versions(
    conn: &mut PgConnection,
    worksheet_id: i64,
) -> AppResult<(Vec<Candidate>, HashMap<String, String>)> {
    let rows: Vec<VersionRow> = sqlx::query_as(
        "SELECT version_no, cause, source,
                COALESCE(jsonb_array_length(content -> 'blocks'), 0) = 0 AS empty
           FROM worksheet_versions WHERE worksheet_id = $1 ORDER BY version_no",
    )
    .bind(worksheet_id)
    .fetch_all(&mut *conn)
    .await?;
    let first_filled = rows.iter().find(|r| !r.empty).map(|r| r.version_no);
    let runs = runs(rows);
    let last_of = |run: &[VersionRow]| run[run.len() - 1].version_no;
    let contents: Vec<(Json<Content>,)> = sqlx::query_as(
        "SELECT content FROM worksheet_versions
          WHERE worksheet_id = $1 AND version_no = ANY($2) ORDER BY version_no",
    )
    .bind(worksheet_id)
    .bind(runs.iter().map(|r| last_of(r)).collect::<Vec<i32>>())
    .fetch_all(conn)
    .await?;

    let mut out = Vec::new();
    let mut before: Vec<Printed> = Vec::new();
    for (run, (Json(content),)) in runs.iter().zip(contents) {
        let now = printed(content);
        let changed: Vec<Part> = now
            .iter()
            .filter(|b| {
                !b.part.text.is_empty()
                    && !before
                        .iter()
                        .any(|o| o.part.block_id == b.part.block_id && o.compared == b.compared)
            })
            .map(|b| b.part.clone())
            .collect();
        if !changed.is_empty() {
            let oldest = run.iter().any(|r| Some(r.version_no) == first_filled);
            out.push(candidate(
                format!("version:{}", run[0].version_no),
                "version",
                "學習單版本",
                run_label(run, oldest),
                false,
                changed,
            ));
        }
        before = now;
    }
    let headings = before
        .into_iter()
        .filter_map(|b| Some((b.part.block_id?, b.part.heading?)))
        .collect();
    Ok((out, headings))
}

/// 課堂書籤 and 課後補寫 of the lesson the worksheet belongs to. No class is ever named.
async fn records(
    conn: &mut PgConnection,
    teacher_id: i64,
    worksheet_id: i64,
) -> AppResult<Vec<Candidate>> {
    #[derive(sqlx::FromRow)]
    struct Event {
        id: i64,
        good: bool,
        day: String,
        note: String,
        followup: String,
        handling: Option<String>,
    }
    let events: Vec<Event> = sqlx::query_as(
        "SELECT e.id, e.polarity = 'good' AS good,
                to_char(e.device_ts AT TIME ZONE 'Asia/Taipei', 'FMMM\" 月 \"FMDD\" 日\"') AS day,
                btrim(e.note) AS note, btrim(COALESCE(e.followup_text, '')) AS followup, e.handling
           FROM worksheets w
           JOIN lessons l ON l.id = w.lesson_id AND l.deleted_at IS NULL
           JOIN units u ON u.id = l.unit_id AND u.teacher_id = $2 AND u.deleted_at IS NULL
           JOIN lesson_runs r ON r.lesson_id = l.id
           JOIN record_events e ON e.lesson_run_id = r.id AND e.deleted_at IS NULL
          WHERE w.id = $1
          ORDER BY e.device_ts, e.id",
    )
    .bind(worksheet_id)
    .bind(teacher_id)
    .fetch_all(conn)
    .await?;
    let label = |e: &Event| format!("{}｜{}", if e.good { "有好事" } else { "有問題" }, e.day);
    let notes = events.iter().filter(|e| !e.note.is_empty()).map(|e| {
        candidate(
            format!("bookmark:{}", e.id),
            "bookmark",
            "課堂書籤",
            label(e),
            true,
            whole(e.note.clone()),
        )
    });
    let followups = events.iter().filter(|e| !e.followup.is_empty()).map(|e| {
        let handling = e
            .handling
            .as_deref()
            .and_then(crate::record::handling_label);
        candidate(
            format!("followup:{}", e.id),
            "followup",
            "課後補寫",
            label(e),
            true,
            whole(match handling {
                Some(h) => format!("{h}：{}", e.followup),
                None => e.followup.clone(),
            }),
        )
    });
    Ok(notes.chain(followups).collect())
}

/// 課後反思: what each finished revision of the 單元想法 after teaching says and added.
async fn reflections(
    conn: &mut PgConnection,
    teacher_id: i64,
    unit: Option<i64>,
) -> AppResult<Vec<Candidate>> {
    #[derive(sqlx::FromRow)]
    struct Cell {
        version_id: i64,
        round: i64,
        headline: String,
        focus_id: Option<i64>,
        focus_no: Option<i32>,
        big_idea: Option<String>,
        question_id: Option<String>,
        after_text: Option<String>,
    }
    let cells: Vec<Cell> = sqlx::query_as(
        "SELECT v.id AS version_id, v.round, btrim(v.headline) AS headline,
                f.id AS focus_id, f.position AS focus_no, f.big_idea, c.question_id,
                btrim(c.after_text) AS after_text
           FROM (SELECT v.id, v.headline, row_number() OVER (ORDER BY v.version_no) AS round
                   FROM core_versions v JOIN units u ON u.id = v.unit_id
                  WHERE u.id = $1 AND u.teacher_id = $2 AND u.deleted_at IS NULL
                    AND v.phase = 'post' AND v.completed_at IS NOT NULL) v
           LEFT JOIN core_revision_cells c ON c.core_version_id = v.id AND c.added_chars > 0
                                          AND btrim(c.after_text) <> ''
           LEFT JOIN core_focuses f ON f.id = c.core_focus_id
          ORDER BY v.round, f.position, f.id, c.question_id",
    )
    .bind(unit)
    .bind(teacher_id)
    .fetch_all(conn)
    .await?;
    let mut out = Vec::new();
    let mut last = None;
    for c in cells {
        if last != Some(c.version_id) && !c.headline.is_empty() {
            out.push(candidate(
                format!("reflection:{}", c.version_id),
                "reflection",
                "課後反思",
                format!("第 {} 次修訂｜這次你多想到了什麼？", c.round),
                true,
                whole(c.headline),
            ));
        }
        last = Some(c.version_id);
        let (Some(focus), Some(question), Some(text)) = (c.focus_id, c.question_id, c.after_text)
        else {
            continue;
        };
        let big_idea = focus_name(
            &c.big_idea.unwrap_or_default(),
            c.focus_no.unwrap_or(1) as usize,
        );
        out.push(candidate(
            format!("reflection:{}:{focus}:{question}", c.version_id),
            "reflection",
            "課後反思",
            format!(
                "第 {} 次修訂｜{big_idea}｜{}",
                c.round,
                question_label(&question)
            ),
            true,
            whole(text),
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::{Block, Item};
    use serde_json::json;

    fn row(version_no: i32, cause: &str, source: serde_json::Value) -> VersionRow {
        VersionRow {
            version_no,
            cause: cause.into(),
            source: Some(source).filter(|s| !s.is_null()),
            empty: false,
        }
    }

    #[test]
    fn small_changes_in_a_row_are_one_item() {
        let none = || serde_json::Value::Null;
        let rows = vec![
            row(1, "generate", none()),
            row(2, "edit", none()),
            row(3, "edit", none()),
            row(4, "revise", json!({"cause": "block_proposal"})),
            row(5, "edit", none()),
            row(6, "vocabulary", none()),
            row(
                7,
                "restore",
                json!({"cause": "restore", "adopted_kind": "worksheet", "adopted_version_no": 3}),
            ),
            row(8, "edit", none()),
        ];
        let labels: Vec<String> = runs(rows)
            .iter()
            .map(|r| run_label(r, r[0].version_no == 1))
            .collect();
        assert_eq!(
            labels,
            [
                "第 1 版｜Manna 產生",
                "第 2–3 版｜手動編輯",
                "第 4 版｜Manna 修改一區",
                "第 5–6 版｜小修改（手動編輯、字詞、圖片）",
                "第 7 版｜還原成第 3 版",
                "第 8 版｜手動編輯",
            ]
        );
    }

    #[test]
    fn a_block_that_only_moves_down_has_not_changed() {
        let block = |id: &str, prompt: &str| Block {
            id: id.into(),
            title: "Look".into(),
            items: vec![Item {
                id: format!("{id}-i1"),
                answer_format: Some("簡答題".into()),
                prompt: prompt.into(),
                levels: vec![Level::Standard],
                ..Item::default()
            }],
            ..Block::default()
        };
        let sheet = |blocks: Vec<Block>| {
            printed(Content {
                levels: vec![Level::Standard],
                blocks,
                ..Content::default()
            })
        };
        let before = sheet(vec![block("b1", "Who lost the kite?")]);
        let after = sheet(vec![
            block("b2", "What is a kite?"),
            block("b1", "Who lost the kite?"),
        ]);
        assert_eq!(after[1].compared, before[0].compared);
        assert_eq!(after[1].part.heading.as_deref(), Some("B. Look"));
        assert_eq!(after[1].part.text, "2. Who lost the kite?");
    }
}
