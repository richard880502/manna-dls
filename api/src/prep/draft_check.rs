//! Teacher-draft SIOP checks. The model can select positions and ratings only: where the
//! evidence is, what is missing, and where the teacher would make the change, never the text.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{PgExecutor, PgPool};

use super::selfcheck::{self, Rating, SiopItem};
use crate::ai::schema::{enum_of, obj};
use crate::application::generation::{call_in, nothing, prep_snapshot, Call, CallFailure, Checked};
use crate::audit::log_usage;
use crate::error::AppResult;
use crate::queue::handlers::REF_DRAFT_REVIEW_CHECK;
use crate::worksheet::assemble::letter;
use crate::worksheet::Material;
use crate::AppState;

pub(crate) const KEY: &str = "siop_draft_check";
pub(crate) const MSG_FAILED: &str = "初稿檢核沒有完成，請再試一次。";
pub(crate) const MAX_DRAFT_CHARS: usize = selfcheck::OUTPUT_CHARS;
const CORE_ITEMS: [&str; 3] = ["1-2", "23-24", "30"];

fn gaps(id: &str) -> &'static [&'static str] {
    match id {
        "1-2" => &[
            "內容目標",
            "語言目標",
            "可觀察的表現",
            "語言目標與內容目標的連結",
        ],
        "3" => &["符合程度的概念", "完整的核心概念"],
        "4" => &["與任務搭配的輔助教材"],
        "5" => &[
            "程度分層",
            "各版本共同的目標與思考層次",
            "各版本不同的支持程度",
        ],
        "6" => &["生活經驗或真實用途", "與任務相連的語言練習"],
        "7-8" => &["與生活經驗的連結", "與先前學習內容的連結"],
        "9" => &["關鍵字彙", "關鍵字彙在任務中的複現"],
        "11" => &["逐步作答指示"],
        "12" => &["讓概念更清楚的書面視覺輔助"],
        "13" => &["可實際使用的學習策略"],
        "14" => &["任務中的鷹架", "從示範到獨立完成的安排"],
        "15" => &["分析、評鑑或創造的問題", "各版本都有高層次問題"],
        "16" => &["學生之間的討論或合作任務"],
        "17" => &["明確的分組方式", "兩種以上的分組方式"],
        "19" => &["需要處的母語說明或提示"],
        "20" => &["學生動手操作的任務"],
        "21" => &["新學內容的應用", "新學語言的應用"],
        "22" => &["聽的活動", "說的活動", "讀的活動", "寫的活動"],
        "23-24" => &["流程對應內容目標", "流程對應語言目標"],
        "27-28" => &["關鍵字彙複習", "核心概念複習"],
        "29" => &["給學生回饋的時機"],
        "30" => &["結尾評量", "評量對應內容目標", "評量對應語言目標"],
        _ => &[],
    }
}

pub(crate) fn fake(context: &Value, invalid: bool) -> Value {
    let items: Vec<_> = context["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|id| {
            let rating = match id.as_str() {
                Some("1-2" | "4") => Rating::Partial,
                Some("3") => Rating::Met,
                _ => Rating::NotSeen,
            };
            let location = if rating == Rating::NotSeen {
                json!([])
            } else {
                json!([context["location"]])
            };
            let gap = if rating == Rating::Met {
                ""
            } else {
                gaps(id.as_str().unwrap_or_default())[0]
            };
            // One of each kind of position: a new block before the first, a change in the first,
            // a new block after the last.
            let first = context["blocks"][0].as_str().unwrap_or("A");
            let last = context["blocks"]
                .as_array()
                .and_then(|blocks| blocks.last())
                .and_then(Value::as_str)
                .unwrap_or(first);
            let fix_at = match (rating, id.as_str()) {
                (Rating::Met, _) => String::new(),
                (Rating::NotSeen, _) => format!("after:{last}"),
                (_, Some("1-2")) => format!("before:{first}"),
                _ => first.to_string(),
            };
            json!({
                "id": id, "location": location, "rating": rating.label(), "gap": gap, "fix_at": fix_at,
            })
        })
        .collect();
    let mut output = json!({ "items": items });
    if invalid {
        output["items"][0]["replacement_question"] = json!("請用三句話寫出故事的結尾。");
    }
    output
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct DraftBlock {
    pub text: String,
    pub page: Option<i32>,
    /// Position of this block in the version it was edited from; lets a check of an earlier
    /// version find its blocks again (`draft_carry`). Absent for new blocks and for versions
    /// saved before this existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<usize>,
}

impl DraftBlock {
    /// Same text and page; where the block came from is history, not content.
    pub fn same_content(&self, other: &Self) -> bool {
        self.text == other.text && self.page == other.page
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub(crate) struct CoreAnswer {
    version_id: i64,
    focus_id: i64,
    big_idea: String,
    question_id: Option<String>,
    answer: Option<String>,
}

pub(crate) async fn core_context(
    db: impl PgExecutor<'_>,
    unit_id: Option<i64>,
) -> sqlx::Result<Vec<CoreAnswer>> {
    let Some(unit_id) = unit_id else {
        return Ok(Vec::new());
    };
    sqlx::query_as(
        "SELECT f.core_version_id AS version_id, f.id AS focus_id, btrim(f.big_idea) AS big_idea,
                r.question_id, btrim(r.answer) AS answer
           FROM core_focuses f
           LEFT JOIN core_responses r ON r.core_focus_id = f.id
             AND r.question_id IN ('Q1', 'Q5', 'Q7', 'Q8')
             AND btrim(r.answer) <> ''
          WHERE f.core_version_id = (
              SELECT v.id FROM core_versions v JOIN units u ON u.id = v.unit_id
               WHERE u.id = $1 AND u.deleted_at IS NULL AND v.phase = 'pre'
               ORDER BY v.version_no DESC LIMIT 1
          ) AND f.deleted_at IS NULL AND (btrim(f.big_idea) <> '' OR r.answer IS NOT NULL)
          ORDER BY f.position, f.id, r.question_id",
    )
    .bind(unit_id)
    .fetch_all(db)
    .await
}

fn render_core(answers: &[CoreAnswer]) -> String {
    let mut text = Vec::new();
    let mut last = None;
    for row in answers {
        if last != Some(row.focus_id) {
            text.push(format!("學習重點：{}", row.big_idea));
            last = Some(row.focus_id);
        }
        if let (Some(question), Some(answer)) = (&row.question_id, &row.answer) {
            text.push(format!("{question}：{answer}"));
        }
    }
    text.join("\n")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Evidence {
    pub(crate) block: String,
    pub(crate) line: usize,
    pub(crate) page: Option<i32>,
    pub(crate) quote: String,
    /// Only set when the check is shown on a later version of the draft (`draft_carry`), never
    /// stored: the quoted line is no longer at that place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) changed: Option<bool>,
    /// Only set the same way: the block the evidence was in is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) gone: Option<bool>,
}

/// Where the teacher would make the change for an item: in a block of the draft, or in a new
/// block before or after one. Only a position, never what to write there (#130).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Place {
    In,
    Before,
    After,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FixAt {
    pub(crate) block: String,
    pub(crate) place: Place,
}

impl FixAt {
    /// The model's choice (「B」, 「before:B」 or 「after:B」), if it names a block of the draft.
    fn parse(choice: &str, blocks: &BTreeSet<&str>) -> Option<Self> {
        let (place, block) = match choice.split_once(':') {
            None => (Place::In, choice),
            Some(("before", block)) => (Place::Before, block),
            Some(("after", block)) => (Place::After, block),
            Some(_) => return None,
        };
        blocks.contains(block).then(|| FixAt {
            block: block.to_string(),
            place,
        })
    }
}

/// The positions the model can choose for `fix_at`: every block of the draft, and a new block
/// before or after each one.
fn fix_choices(blocks: &[String]) -> Vec<String> {
    blocks
        .iter()
        .flat_map(|block| {
            [
                block.clone(),
                format!("before:{block}"),
                format!("after:{block}"),
            ]
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Judgement {
    pub id: String,
    pub rating: Rating,
    pub evidence: Vec<Evidence>,
    pub(crate) gap: String,
    /// Checks finished before this was asked for have none.
    #[serde(default)]
    pub(crate) fix_at: Option<FixAt>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelOutput {
    items: Vec<ModelItem>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelItem {
    id: String,
    location: Vec<String>,
    rating: String,
    gap: String,
    fix_at: String,
}

pub(crate) fn schema(ids: &[&str], blocks: &[String]) -> Value {
    let ratings = Rating::ALL.map(Rating::label);
    let gaps: Vec<_> = std::iter::once("")
        .chain(ids.iter().flat_map(|id| gaps(id).iter().copied()))
        .collect();
    let fixes = fix_choices(blocks);
    let fixes: Vec<_> = std::iter::once("")
        .chain(fixes.iter().map(String::as_str))
        .collect();
    obj(vec![(
        "items",
        json!({
            "type": "array", "minItems": ids.len(), "maxItems": ids.len(),
            "items": obj(vec![
                ("id", enum_of(ids)),
                ("location", json!({
                    "type": "array", "maxItems": 2, "items": {
                        "type": "string", "pattern": "^[A-Z][23]?:[1-9][0-9]*$", "maxLength": 8
                    }
                })),
                ("rating", enum_of(&ratings)),
                ("gap", enum_of(&gaps)),
                ("fix_at", enum_of(&fixes)),
            ])
        }),
    )])
}

fn evaluate(
    raw: &ModelOutput,
    ids: &[&str],
    locations: &BTreeMap<String, Evidence>,
) -> Checked<Vec<Judgement>> {
    let blocks: BTreeSet<&str> = locations
        .values()
        .map(|entry| entry.block.as_str())
        .collect();
    let mut accepted = BTreeMap::new();
    let mut problems = Vec::new();
    for item in &raw.items {
        if !ids.contains(&item.id.as_str()) || accepted.contains_key(item.id.as_str()) {
            problems.push("請逐一輸出指定的項目，每項只能出現一次。".into());
            continue;
        }
        let Some(rating) = Rating::from_label(&item.rating) else {
            problems.push(format!("項目 {}：判斷只能用指定的三種標籤。", item.id));
            continue;
        };
        if (rating == Rating::Met && !item.gap.is_empty())
            || (rating != Rating::Met && !gaps(&item.id).contains(&item.gap.as_str()))
        {
            problems.push(format!(
                "項目 {}：符合請將 gap 留空，其餘請從該項的缺項選單選一個。",
                item.id
            ));
            continue;
        }
        let fix_at = if rating == Rating::Met {
            item.fix_at.is_empty().then_some(None)
        } else {
            FixAt::parse(&item.fix_at, &blocks).map(Some)
        };
        let Some(fix_at) = fix_at else {
            problems.push(format!(
                "項目 {}：符合請將 fix_at 留空，其餘請填教師該動手的位置：要改的區塊代號，或用 before:／after: 加區塊代號表示在那一塊前後新增一塊。",
                item.id
            ));
            continue;
        };
        let evidence: Option<Vec<_>> = item
            .location
            .iter()
            .map(|key| locations.get(key).cloned())
            .collect();
        let evidence = evidence.filter(|entries| {
            entries.is_empty() == (rating == Rating::NotSeen)
                && entries.len() <= 2
                && (entries.len() < 2 || item.location[0] != item.location[1])
        });
        let Some(evidence) = evidence else {
            problems.push(format!(
                "項目 {}：只能引用初稿已有且不重複的位置。未見填空陣列，其餘填一至兩個位置。",
                item.id
            ));
            continue;
        };
        accepted.insert(
            item.id.as_str(),
            Judgement {
                id: item.id.clone(),
                rating,
                evidence,
                gap: item.gap.clone(),
                fix_at,
            },
        );
    }
    if accepted.len() != ids.len() && problems.is_empty() {
        problems.push("請逐一輸出所有指定項目。".into());
    }
    // Never pass through part of a response that violated the closed schema or grounding rules.
    let output = problems
        .is_empty()
        .then(|| ids.iter().filter_map(|id| accepted.remove(id)).collect());
    Checked { output, problems }
}

/// The draft as the model reads it, every line keyed 「B:3」 (block letter, line in the block,
/// the way the page shows 「區塊 B · 第 3 行」), and what each key points to.
fn numbered(blocks: &[DraftBlock]) -> (String, BTreeMap<String, Evidence>) {
    let mut locations = BTreeMap::new();
    let mut draft = String::new();
    for (index, block) in blocks.iter().enumerate() {
        let name = letter(index);
        for (index, quote) in block.text.lines().enumerate() {
            let quote = quote.trim();
            if quote.is_empty() {
                continue;
            }
            let line = index + 1;
            let key = format!("{name}:{line}");
            draft.push_str(&format!("{key} {quote}\n"));
            locations.insert(
                key,
                Evidence {
                    block: name.clone(),
                    line,
                    page: block.page,
                    quote: crate::text::clip_chars(quote, 180),
                    changed: None,
                    gone: None,
                },
            );
        }
    }
    (draft, locations)
}

#[derive(sqlx::FromRow)]
struct Input {
    review_id: i64,
    teacher_id: i64,
    unit_id: Option<i64>,
    version_no: i32,
    passage: sqlx::types::Json<Material>,
    class_profile: String,
    blocks: sqlx::types::Json<Vec<DraftBlock>>,
    core_context: sqlx::types::Json<Vec<CoreAnswer>>,
}

type ResultItems = (Vec<Judgement>, Vec<i64>);

async fn judge(
    state: &AppState,
    check_id: i64,
    input: &Input,
) -> AppResult<Result<ResultItems, String>> {
    let (draft, locations) = numbered(&input.blocks.0);
    // The blocks the model sees (a block with no text has no line to read).
    let blocks: Vec<String> = input
        .blocks
        .0
        .iter()
        .enumerate()
        .filter(|(_, block)| block.text.lines().any(|line| !line.trim().is_empty()))
        .map(|(index, _)| letter(index))
        .collect();
    let passage = crate::text::clip_chars(
        &input
            .passage
            .paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        selfcheck::OUTPUT_CHARS,
    );
    let core = render_core(&input.core_context);
    let items = selfcheck::judged_items();
    // Physically omit CoRe from the model request for unrelated items.
    let groups: Vec<(&str, Vec<&SiopItem>)> = if core.is_empty() {
        vec![("", items)]
    } else {
        let (with_core, rest) = items
            .into_iter()
            .partition(|item| CORE_ITEMS.contains(&item.id));
        vec![("", rest), (&core, with_core)]
    };
    let mut judgements = BTreeMap::new();
    let mut interactions = Vec::new();
    for (core, items) in groups {
        let ids: Vec<_> = items.iter().map(|item| item.id).collect();
        let c = Call {
            key: KEY,
            scaffold: "SC-SIOP-DRAFT-CHECK",
            schema_name: KEY,
            schema: schema(&ids, &blocks),
            vars: HashMap::from([
                ("passage", passage.clone()),
                ("class_profile", input.class_profile.clone()),
                ("draft", draft.clone()),
                ("core", core.to_string()),
                (
                    "items",
                    format!(
                        "{}\n\n各項允許的缺項：\n{}",
                        selfcheck::format_items(&items),
                        items
                            .iter()
                            .map(|item| format!("{}｜{}", item.id, gaps(item.id).join("／")))
                            .collect::<Vec<_>>()
                            .join("\n")
                    ),
                ),
            ]),
            required: vec![
                ("passage", "課文"),
                ("draft", "教師初稿"),
                ("core", "單元 CoRe"),
                ("items", "SIOP 項目"),
                ("class_profile", "班級特性"),
            ],
            redact: vec![
                ("passage", "課文"),
                ("class_profile", "班級特性"),
                ("draft", "教師初稿"),
                ("core", "單元 CoRe"),
            ],
            fake_context: json!({
                "task": KEY, "items": ids, "location": locations.keys().next(), "blocks": blocks,
            }),
            max_tokens: selfcheck::MAX_TOKENS,
            temperature: 0.2,
            snapshot: prep_snapshot(json!({
                "draft_review_id": input.review_id,
                "check_id": check_id,
                "version_no": input.version_no,
                "core_used": !core.is_empty(),
                "items": ids,
            })),
            check_name: None,
            progress: None,
            images: Vec::new(),
            links: Default::default(),
        };
        let result = call_in(
            state,
            input.teacher_id,
            (input.unit_id, None),
            c,
            |_| Vec::new(),
            |raw| evaluate(raw, &ids, &locations),
            nothing,
        )
        .await?
        .map_err(CallFailure::into_message);
        let (items, id) = match result {
            Ok(result) => result,
            Err(message) => return Ok(Err(message)),
        };
        interactions.push(id);
        judgements.extend(items.into_iter().map(|item| (item.id.clone(), item)));
    }
    let items = selfcheck::judged_items()
        .into_iter()
        .filter_map(|item| judgements.remove(item.id))
        .collect();
    Ok(Ok((items, interactions)))
}

pub(crate) async fn run(state: &AppState, check_id: i64) -> AppResult<()> {
    let input: Option<Input> = sqlx::query_as(
        "SELECT c.review_id, r.teacher_id, r.unit_id, c.version_no, r.passage, r.class_profile, v.blocks, c.core_context
           FROM draft_review_checks c
           JOIN draft_reviews r ON r.id = c.review_id
           JOIN draft_review_versions v ON (v.review_id, v.version_no) = (c.review_id, c.version_no)
          WHERE c.id = $1 AND c.status = 'running'",
    )
    .bind(check_id)
    .fetch_optional(&state.db)
    .await?;
    let Some(input) = input else { return Ok(()) };
    let result = state.ai.pinned(judge(state, check_id, &input)).await;
    let mut tx = state.db.begin().await?;
    let changed = match result {
        Ok(Ok((items, interactions))) => sqlx::query(
            "UPDATE draft_review_checks SET status = 'done', items = $2, interaction_ids = $3,
                    finished_at = now() WHERE id = $1 AND status = 'running'",
        )
        .bind(check_id)
        .bind(sqlx::types::Json(items))
        .bind(interactions)
        .execute(&mut *tx)
        .await?
        .rows_affected(),
        Ok(Err(message)) => close_failed(&mut *tx, check_id, &message).await?,
        Err(error) => {
            tracing::error!(check_id, %error, "draft review failed");
            close_failed(&mut *tx, check_id, MSG_FAILED).await?
        }
    };
    if changed > 0 {
        log_usage(
            &mut *tx,
            input.teacher_id,
            "draft_review_check_finished",
            json!({ "review_id": input.review_id, "version_no": input.version_no, "check_id": check_id }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub(crate) async fn close_failed(
    db: impl PgExecutor<'_>,
    check_id: i64,
    message: &str,
) -> sqlx::Result<u64> {
    Ok(sqlx::query(
        "UPDATE draft_review_checks SET status = 'failed', error = $2, finished_at = now()
          WHERE id = $1 AND status = 'running'",
    )
    .bind(check_id)
    .bind(message)
    .execute(db)
    .await?
    .rows_affected())
}

pub(crate) fn spawn(state: &AppState, check_id: i64) {
    let pin = state.ai.active();
    let state = state.clone();
    tokio::spawn(async move {
        let worker = state.clone();
        let work = pin.scope(async move { run(&worker, check_id).await });
        if let Err(error) = crate::jobs::run(KEY, check_id, work).await {
            tracing::error!(check_id, %error, "could not finish draft review");
            if let Err(error) = close_failed(&state.db, check_id, MSG_FAILED).await {
                tracing::error!(check_id, %error, "could not close failed draft review");
            }
        }
    });
}

pub(crate) async fn expire_stale(db: &PgPool, review_id: i64, seconds: f64) -> sqlx::Result<()> {
    sqlx::query(&format!(
        "UPDATE draft_review_checks c SET status = 'failed', error = $3, finished_at = now()
          WHERE c.review_id = $1 AND c.status = 'running'
            AND c.created_at < now() - make_interval(secs => $2)
            AND NOT EXISTS (
                SELECT 1 FROM ai_jobs j WHERE j.ref_kind = '{REF_DRAFT_REVIEW_CHECK}' AND j.ref_id = c.id
                  AND j.status IN ('queued', 'running')
            )"
    ))
    .bind(review_id)
    .bind(seconds)
    .bind(crate::queue::MSG_LOST)
    .execute(db)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_schema_and_validator_accept_only_grounded_ratings_and_closed_fields() {
        let ids = ["1-2"];
        let item = &schema(&ids, &["A".into()])["properties"]["items"]["items"];
        assert_eq!(item["additionalProperties"], false);
        assert_eq!(
            item["required"],
            json!(["id", "location", "rating", "gap", "fix_at"])
        );
        let data = json!({ "items": [{
            "id": "1-2", "location": ["C:1"], "rating": "部分符合", "gap": "語言目標", "fix_at": "A",
        }] });
        let locations = BTreeMap::from([(
            "A:1".to_string(),
            Evidence {
                block: "A".into(),
                line: 1,
                page: None,
                quote: "老師的原始內容".into(),
                changed: None,
                gone: None,
            },
        )]);
        let raw = serde_json::from_value(data.clone()).unwrap();
        assert!(evaluate(&raw, &ids, &locations).output.is_none());
        let mut anchored = data.clone();
        anchored["items"][0]["location"] = json!(["A:1"]);
        let raw = serde_json::from_value(anchored.clone()).unwrap();
        assert_eq!(
            evaluate(&raw, &ids, &locations).output.unwrap()[0].evidence[0].quote,
            "老師的原始內容"
        );
        anchored["items"][0]["gap"] = json!("請用三句話改寫結尾。");
        let raw = serde_json::from_value(anchored).unwrap();
        assert!(evaluate(&raw, &ids, &locations).output.is_none());
        let mut rewritten = data;
        rewritten["items"][0]["replacement"] = json!("請用三句話改寫結尾。");
        assert!(serde_json::from_value::<ModelOutput>(rewritten).is_err());
    }

    #[test]
    fn locations_point_into_merged_task_blocks() {
        use crate::prep::draft_blocks::{blocks, Piece};
        let piece = |text: &str, page: i32| Piece {
            text: text.into(),
            page: Some(page),
            ..Piece::default()
        };
        let blocks = blocks(vec![
            piece("一、Warm-up", 1),
            piece("Look at the picture.", 1),
            piece("二、Reading", 1),
            piece("1. Who put out the stand?", 1),
            piece("2. Why did the neighbors laugh?", 2),
            piece("三、Exit ticket", 2),
        ]);
        let (draft, locations) = numbered(&blocks);
        assert_eq!(
            draft,
            "A:1 一、Warm-up\nA:2 Look at the picture.\nB:1 二、Reading\n\
             B:2 1. Who put out the stand?\nC:1 2. Why did the neighbors laugh?\nD:1 三、Exit ticket\n"
        );
        let at = |key: &str| {
            let e = &locations[key];
            (e.block.as_str(), e.line, e.page, e.quote.as_str())
        };
        assert_eq!(at("B:2"), ("B", 2, Some(1), "1. Who put out the stand?"));
        // The question on the next page starts a block of its own, so its page is right.
        assert_eq!(
            at("C:1"),
            ("C", 1, Some(2), "2. Why did the neighbors laugh?")
        );
        // Every block of a full draft has a key the schema accepts.
        let full: Vec<DraftBlock> = (0..crate::worksheet::MAX_BLOCKS)
            .map(|i| DraftBlock {
                text: format!("Task {i}"),
                page: None,
                from: None,
            })
            .collect();
        let pattern = regex::Regex::new(
            schema(&["1-2"], &[])["properties"]["items"]["items"]["properties"]["location"]
                ["items"]["pattern"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        let (_, locations) = numbered(&full);
        assert_eq!(locations.len(), crate::worksheet::MAX_BLOCKS);
        assert!(
            locations.keys().all(|key| pattern.is_match(key)),
            "{locations:?}"
        );
    }
    #[test]
    fn fix_at_names_only_a_block_of_the_draft_or_a_new_block_beside_one() {
        let ids = ["1-2", "3", "5"];
        let blocks = ["A".to_string(), "B".to_string()];
        assert_eq!(
            schema(&ids, &blocks)["properties"]["items"]["items"]["properties"]["fix_at"]["enum"],
            json!(["", "A", "before:A", "after:A", "B", "before:B", "after:B"])
        );
        let locations: BTreeMap<_, _> = ["A:1", "B:1"]
            .into_iter()
            .map(|key| {
                let evidence = Evidence {
                    block: key[..1].into(),
                    line: 1,
                    page: None,
                    quote: format!("line {key}"),
                    changed: None,
                    gone: None,
                };
                (key.to_string(), evidence)
            })
            .collect();
        let run = |fixes: [&str; 3]| {
            let raw = serde_json::from_value(json!({ "items": [
                { "id": "1-2", "location": ["B:1"], "rating": "部分符合", "gap": "語言目標", "fix_at": fixes[0] },
                { "id": "3", "location": ["A:1"], "rating": "符合", "gap": "", "fix_at": fixes[1] },
                { "id": "5", "location": [], "rating": "未見", "gap": "程度分層", "fix_at": fixes[2] },
            ] }))
            .unwrap();
            evaluate(&raw, &ids, &locations)
        };
        let checked = run(["before:A", "", "after:B"]);
        let fixes: Vec<_> = checked
            .output
            .unwrap()
            .into_iter()
            .map(|item| item.fix_at)
            .collect();
        let at = |block: &str, place| {
            Some(FixAt {
                block: block.into(),
                place,
            })
        };
        // The evidence of 1-2 is in B, but the change belongs before A: the two are kept apart.
        assert_eq!(fixes, [at("A", Place::Before), None, at("B", Place::After)]);
        assert_eq!(
            run(["B", "", "A"]).output.unwrap()[0].fix_at,
            at("B", Place::In)
        );
        // A block the draft does not have, a sentence, a position on a 符合 item or none on a
        // 未見 one is sent back to the model.
        for fixes in [
            ["C", "", "A"],
            ["before:C", "", "A"],
            ["inside:A", "", "A"],
            ["請在區塊 A 前加上語言目標", "", "A"],
            ["A", "B", "A"],
            ["A", "", ""],
        ] {
            let checked = run(fixes);
            assert!(checked.output.is_none(), "{fixes:?}");
            assert!(
                checked.problems.iter().any(|p| p.contains("fix_at")),
                "{fixes:?}"
            );
        }
    }

    #[test]
    fn checks_saved_before_fix_at_still_read() {
        let old = json!({
            "id": "1-2", "rating": "partial", "gap": "語言目標",
            "evidence": [{ "block": "A", "line": 1, "page": null, "quote": "Objectives" }],
        });
        let item: Judgement = serde_json::from_value(old).unwrap();
        assert_eq!(item.fix_at, None);
        assert_eq!(serde_json::to_value(&item).unwrap()["fix_at"], Value::Null);
    }
}
