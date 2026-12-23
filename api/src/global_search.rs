//! The ⌘K search over everything that is the teacher's own: units, worksheets, prep sessions,
//! materials and worksheet templates (docs/SEARCH.md「全站搜尋」). Same parsing and scoring as
//! every other search box ([`crate::search`]); only the teacher's own, not deleted rows. A
//! worksheet result also carries `worksheet` facts — the kind of sheet, its newest version, the
//! prep conversation it was made in and the turn number (第 N 則) — so that two worksheets of the
//! same title can be told apart (issue #546).

use serde::Serialize;
use sqlx::{PgPool, Postgres, QueryBuilder};

use crate::search::{tidy_snippet, weight, Field, Query};

/// Results a request may ask for.
pub const MAX_LIMIT: i64 = 30;
pub const DEFAULT_LIMIT: i64 = 12;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Unit,
    Worksheet,
    PrepSession,
    Material,
    Template,
}

impl Kind {
    fn url(self, id: i64) -> String {
        match self {
            Self::Unit => format!("/units/{id}"),
            Self::Worksheet => format!("/worksheets/{id}"),
            Self::PrepSession => format!("/prep/{id}"),
            Self::Material => format!("/materials?open={id}"),
            Self::Template => format!("/templates/{id}"),
        }
    }
}

/// What tells two worksheets of the same title apart (issue #546): the kind of sheet, its newest
/// version and the prep conversation it was made in.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct WorksheetFacts {
    /// `worksheet`, `comprehension`, `tiered`, `vocabulary` or `pattern` (`settings.output`; `worksheet` when unset or empty).
    pub output: String,
    /// The newest version (`MAX(worksheet_versions.version_no)`); `None` before the first one.
    pub version_no: Option<i32>,
    /// The prep conversation it was made in or opened in (not deleted); absent when none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prep: Option<PrepFacts>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PrepFacts {
    pub session_id: i64,
    /// `prep_sessions.title` as stored (may be empty: the page says 未命名的備課).
    pub title: String,
    /// The number (`prep_turns.seq`) of the turn that made the worksheet: 第 N 則. `None` when the
    /// worksheet was not made by a turn but opened in the conversation (`prep_sessions.source_worksheet_id`).
    pub seq: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub kind: Kind,
    pub id: i64,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worksheet: Option<WorksheetFacts>,
    pub url: String,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    #[serde(skip)]
    score: i32,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    title: String,
    snippet: Option<String>,
    updated_at: chrono::DateTime<chrono::Utc>,
    score: i32,
}

#[derive(sqlx::FromRow)]
struct FactsRow {
    id: i64,
    output: String,
    version_no: Option<i32>,
    session_id: Option<i64>,
    session_title: Option<String>,
    seq: Option<i32>,
}

/// One kind's SQL: `from` is the table with its own-and-not-deleted condition (`WHERE ...`).
struct Source<'a> {
    kind: Kind,
    /// Expression for the title shown.
    title: &'a str,
    updated: &'a str,
    from: &'a str,
    fields: Vec<Field<'a>>,
    body: Option<&'static str>,
}

async fn run(
    db: &PgPool,
    teacher_id: i64,
    query: &Query,
    source: &Source<'_>,
    limit: i64,
) -> sqlx::Result<Vec<Item>> {
    let mut qb: QueryBuilder<'_, Postgres> = QueryBuilder::new(format!(
        "SELECT id, {} AS title, {} AS updated_at, ",
        source.title, source.updated
    ));
    qb.push("(");
    query.push_score(&mut qb, &source.fields);
    qb.push(") AS score, ");
    match source.body {
        Some(body) => query.push_snippet(&mut qb, &source.fields, body),
        None => {
            qb.push("NULL::text");
        }
    }
    qb.push(format!(
        " AS snippet FROM {} AND teacher_id = ",
        source.from
    ));
    qb.push_bind(teacher_id);
    query.push_filter(&mut qb, &source.fields);
    qb.push(" ORDER BY score DESC, updated_at DESC, id DESC LIMIT ");
    qb.push_bind(limit);
    let rows: Vec<Row> = qb.build_query_as().fetch_all(db).await?;
    Ok(rows
        .into_iter()
        .map(|r| Item {
            kind: source.kind,
            id: r.id,
            title: r.title,
            snippet: tidy_snippet(r.snippet),
            worksheet: None,
            url: source.kind.url(r.id),
            updated_at: r.updated_at,
            score: r.score,
        })
        .collect())
}

/// The best `limit` of the teacher's own items for `raw`, highest score first, then newest.
/// An empty search finds nothing. `can_use_materials` says whether the caller's role holds
/// [`crate::auth::Capability::UseMaterials`], which every materials route requires: without it the
/// materials and templates sections are left out rather than failing the whole search.
pub async fn search(
    db: &PgPool,
    teacher_id: i64,
    raw: &str,
    limit: i64,
    can_use_materials: bool,
) -> sqlx::Result<Vec<Item>> {
    let query = Query::parse(raw);
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let limit = limit.clamp(1, MAX_LIMIT);
    let sources = [
        Source {
            kind: Kind::Unit,
            title: "title",
            updated: "created_at",
            from: "units WHERE deleted_at IS NULL",
            fields: vec![Field::text("title", "title", weight::TITLE)],
            body: None,
        },
        Source {
            kind: Kind::Worksheet,
            title: "title",
            updated: "updated_at",
            from: "worksheets WHERE deleted_at IS NULL",
            fields: vec![Field::text("title", "title", weight::TITLE)],
            body: None,
        },
        Source {
            kind: Kind::PrepSession,
            title: "title",
            updated: "updated_at",
            from: "prep_sessions WHERE deleted_at IS NULL",
            fields: vec![
                Field::text("title", "title", weight::TITLE),
                Field::text("topic", "COALESCE(topic, '')", weight::SUMMARY),
            ],
            body: None,
        },
        Source {
            kind: Kind::Material,
            title: "title",
            updated: "updated_at",
            from: "materials WHERE scope = 'personal' AND purpose = 'material'",
            fields: vec![
                Field::text("title", "title", weight::TITLE),
                Field::text("category", "category", weight::LABEL),
                Field::tags("tags", "tags", weight::LABEL),
                Field::text("note", "source_note", weight::SUMMARY),
                Field::text("text", "text", weight::BODY),
            ],
            body: Some("text"),
        },
        Source {
            kind: Kind::Template,
            title: "title",
            updated: "updated_at",
            from: "worksheet_templates WHERE scope = 'personal'",
            fields: vec![Field::text("title", "title", weight::TITLE)],
            body: None,
        },
    ];
    let mut items = Vec::new();
    for source in &sources {
        if !can_use_materials && matches!(source.kind, Kind::Material | Kind::Template) {
            continue;
        }
        items.extend(run(db, teacher_id, &query, source, limit).await?);
    }
    items.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then(b.updated_at.cmp(&a.updated_at))
            .then(b.id.cmp(&a.id))
    });
    items.truncate(limit as usize);
    add_worksheet_facts(db, teacher_id, &mut items).await?;
    Ok(items)
}

/// Fill in `worksheet` for every worksheet result (issue #546) with one query: the kind of sheet,
/// its newest version and the prep conversation (and turn) it was made in or opened in.
async fn add_worksheet_facts(db: &PgPool, teacher_id: i64, items: &mut [Item]) -> sqlx::Result<()> {
    let ids: Vec<i64> = items
        .iter()
        .filter(|item| item.kind == Kind::Worksheet)
        .map(|item| item.id)
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    let rows: Vec<FactsRow> = sqlx::query_as::<_, FactsRow>(
        "SELECT w.id,
       COALESCE(NULLIF(w.settings->>'output', ''), 'worksheet') AS output,
       (SELECT MAX(v.version_no) FROM worksheet_versions v WHERE v.worksheet_id = w.id) AS version_no,
       p.session_id, p.session_title, p.seq
  FROM worksheets w
  LEFT JOIN LATERAL (
        SELECT session_id, session_title, seq FROM (
            SELECT s.id AS session_id, s.title AS session_title, t.seq AS seq
              FROM prep_turns t
              JOIN prep_sessions s ON s.id = t.session_id AND s.deleted_at IS NULL
             WHERE t.worksheet_id = w.id
            UNION ALL
            SELECT s.id, s.title, NULL::int
              FROM prep_sessions s
             WHERE s.source_worksheet_id = w.id AND s.deleted_at IS NULL
        ) found
         ORDER BY seq NULLS LAST, session_id
         LIMIT 1
  ) p ON true
 WHERE w.id = ANY($1) AND w.teacher_id = $2",
    )
    .bind(&ids)
    .bind(teacher_id)
    .fetch_all(db)
    .await?;
    for row in rows {
        let FactsRow {
            id,
            output,
            version_no,
            session_id,
            session_title,
            seq,
        } = row;
        if let Some(item) = items
            .iter_mut()
            .find(|item| item.kind == Kind::Worksheet && item.id == id)
        {
            item.worksheet = Some(WorksheetFacts {
                output,
                version_no,
                prep: session_id.map(|session_id| PrepFacts {
                    session_id,
                    title: session_title.unwrap_or_default(),
                    seq,
                }),
            });
        }
    }
    Ok(())
}
