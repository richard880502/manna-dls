//! Invites, accounts and roles (PI only).

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::auth::{self, AuthTeacher, Capability};
use crate::error::{ApiJson, ApiPath, AppError, AppResult};
use crate::AppState;

// ---------------------------------------------------------------- invites

#[derive(Debug, Deserialize)]
pub struct InviteRequest {
    pub research_id: String,
    pub school_track: String,
    pub role: Option<String>,
}

pub async fn create_invite(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<InviteRequest>,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    let research_id = req.research_id.trim();
    if research_id.is_empty() {
        return Err(AppError::bad_request("請輸入研究編號。"));
    }
    if !auth::valid_track(&req.school_track) {
        return Err(AppError::bad_request(
            "學校類型需為 general、vocational 或 comprehensive。",
        ));
    }
    let role = req.role.unwrap_or_else(|| "teacher".into());
    if !auth::valid_role(&role) {
        return Err(AppError::bad_request("角色不正確。"));
    }
    let code = auth::new_invite_code();
    sqlx::query(
        "INSERT INTO invite_codes (code_hash, research_id, school_track, role, created_by)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(auth::sha256_hex(&code))
    .bind(research_id)
    .bind(&req.school_track)
    .bind(&role)
    .bind(teacher.id())
    .execute(&state.db)
    .await?;
    // The clear-text code is returned only once; the database keeps its hash.
    Ok(Json(json!({ "code": code })))
}

// ---------------------------------------------------------------- accounts and roles

/// An account as the PI's「帳號與角色」list shows it: the pseudonymous research id and nothing
/// else personal (`identity_map` is never read here).
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Account {
    pub id: i64,
    pub research_id: String,
    pub school_track: String,
    pub role: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// The signed-in PI's own row (read-only in the interface).
    pub is_self: bool,
}

const ACCOUNT_COLUMNS: &str = "id, research_id, school_track, role, created_at, id = $1 AS is_self";

/// Accounts that are not deleted, oldest first.
pub async fn list_accounts(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Vec<Account>>> {
    teacher.require_pi()?;
    let rows = sqlx::query_as(&format!(
        "SELECT {ACCOUNT_COLUMNS} FROM teachers
          WHERE deleted_at IS NULL ORDER BY created_at, id"
    ))
    .bind(teacher.id())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleChangeRequest {
    pub role: String,
}

const SELF_ROLE_CHANGE: &str =
    "不能變更自己的角色：請另一位主持人幫你變更，以免你失去後台的使用權限。";
const LAST_PI: &str = "平台至少要有一位主持人：這是最後一位主持人，不能改成其他角色。";

/// Why changing `target`'s role from `from` to `to` is refused (409), if it is. `other_pis` is
/// the number of active `pi` accounts besides `target`.
fn role_change_conflict(
    actor_id: i64,
    target_id: i64,
    from: &str,
    to: &str,
    other_pis: i64,
) -> Option<&'static str> {
    if from == to {
        return None;
    }
    if target_id == actor_id {
        return Some(SELF_ROLE_CHANGE);
    }
    if from == "pi" && other_pis == 0 {
        return Some(LAST_PI);
    }
    None
}

/// Changes an account's role. It applies from the account's next request (sessions read the role
/// from `teachers` every time), so nobody has to sign in again. Setting the role an account
/// already has changes nothing and is not an error.
pub async fn update_account_role(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<RoleChangeRequest>,
) -> AppResult<Json<Account>> {
    teacher.require_pi()?;
    if !auth::valid_role(&req.role) {
        return Err(AppError::bad_request("角色不正確。"));
    }
    let mut tx = state.db.begin().await?;
    // One role change at a time: two PIs demoting each other at once must not both succeed.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('teachers.role'))")
        .execute(&mut *tx)
        .await?;
    // The caller's role as of now, not as of the start of the request: a PI demoted by a change
    // that committed while this one waited for the lock may no longer change roles.
    let actor_role: Option<String> =
        sqlx::query_scalar("SELECT role FROM teachers WHERE id = $1 AND deleted_at IS NULL")
            .bind(teacher.id())
            .fetch_optional(&mut *tx)
            .await?;
    auth::require_role(
        actor_role.as_deref().unwrap_or_default(),
        Capability::Administer,
    )?;

    let account: Option<Account> = sqlx::query_as(&format!(
        "SELECT {ACCOUNT_COLUMNS} FROM teachers WHERE id = $2 AND deleted_at IS NULL"
    ))
    .bind(teacher.id())
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let account = account.ok_or_else(|| AppError::not_found("找不到這個帳號。"))?;
    if account.role == req.role {
        return Ok(Json(account));
    }
    let other_pis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM teachers WHERE role = 'pi' AND deleted_at IS NULL AND id <> $1",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if let Some(message) =
        role_change_conflict(teacher.id(), id, &account.role, &req.role, other_pis)
    {
        return Err(AppError::Conflict(message.into()));
    }
    let updated: Account = sqlx::query_as(&format!(
        "UPDATE teachers SET role = $3 WHERE id = $2 RETURNING {ACCOUNT_COLUMNS}"
    ))
    .bind(teacher.id())
    .bind(id)
    .bind(&req.role)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    tracing::info!(
        actor_id = teacher.id(),
        account_id = id,
        from = %account.role,
        to = %updated.role,
        "account role changed"
    );
    Ok(Json(updated))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_change_conflicts() {
        // (actor, target, from, to, other active PIs)
        assert_eq!(role_change_conflict(1, 2, "teacher", "kb_manager", 1), None);
        assert_eq!(role_change_conflict(1, 2, "pi", "teacher", 1), None);
        assert_eq!(role_change_conflict(1, 2, "teacher", "pi", 0), None);
        // setting the role it already has is never a conflict, not even on one's own account
        assert_eq!(role_change_conflict(1, 1, "pi", "pi", 0), None);
        assert_eq!(
            role_change_conflict(1, 1, "pi", "kb_manager", 3),
            Some(SELF_ROLE_CHANGE)
        );
        assert_eq!(
            role_change_conflict(1, 2, "pi", "teacher", 0),
            Some(LAST_PI)
        );
    }
}
