use super::*;

// ---------------------------------------------------------------- links

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkTarget {
    Lesson(i64),
    /// For the worksheet generator: it checks that the worksheet is the teacher's.
    Worksheet(i64),
}

impl LinkTarget {
    fn parts(self) -> (&'static str, i64) {
        match self {
            Self::Lesson(id) => ("lesson", id),
            Self::Worksheet(id) => ("worksheet", id),
        }
    }
}

/// Records that `target` uses the material (idempotent). The caller has checked that both
/// belong to the same teacher.
pub async fn link<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    material_id: i64,
    target: LinkTarget,
) -> sqlx::Result<()> {
    let (kind, id) = target.parts();
    sqlx::query(
        "INSERT INTO material_links (material_id, target_kind, target_id) VALUES ($1, $2, $3)
         ON CONFLICT (material_id, target_kind, target_id) DO NOTHING",
    )
    .bind(material_id)
    .bind(kind)
    .bind(id)
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn unlink<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    material_id: i64,
    target: LinkTarget,
) -> sqlx::Result<()> {
    let (kind, id) = target.parts();
    sqlx::query(
        "DELETE FROM material_links WHERE material_id = $1 AND target_kind = $2 AND target_id = $3",
    )
    .bind(material_id)
    .bind(kind)
    .bind(id)
    .execute(executor)
    .await?;
    Ok(())
}

/// Whether anything other than `except` uses the material.
pub async fn used_elsewhere(
    tx: &mut Transaction<'_, Postgres>,
    material_id: i64,
    except: LinkTarget,
) -> sqlx::Result<bool> {
    let (kind, id) = except.parts();
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM material_links
                         WHERE material_id = $1 AND NOT (target_kind = $2 AND target_id = $3))",
    )
    .bind(material_id)
    .bind(kind)
    .bind(id)
    .fetch_one(&mut **tx)
    .await
}
