//! The ⌘K search over everything that is the teacher's own: units, worksheets, prep sessions,
//! materials and worksheet templates (docs/SEARCH.md「全站搜尋」). Same parsing and scoring as
//! every other search box ([`crate::search`]); only the teacher's own, not deleted rows.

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

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub kind: Kind,
    pub id: i64,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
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
    Ok(items)
}
