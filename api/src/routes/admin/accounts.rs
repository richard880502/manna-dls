//! Invites, accounts, roles, Google binding and disabling (PI only).

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::auth::{self, AuthTeacher, Capability};
use crate::error::{ApiJson, ApiPath, AppError, AppResult};
use crate::identity::{self, IdentityKey};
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

/// An account as the PI's「帳號與角色」list shows it. The Emails come from `identity_map`,
/// decrypted for the PI only (this whole module is PI-only); nothing else personal is sent.
#[derive(Debug, Serialize)]
pub struct Account {
    pub id: i64,
    pub research_id: String,
    pub school_track: String,
    pub role: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// The signed-in PI's own row (read-only in the interface).
    pub is_self: bool,
    /// The bound Google account's Email; None when not bound (or `IDENTITY_KEY` cannot read it).
    pub email: Option<String>,
    /// An Email the PI assigned that nobody has signed in with yet.
    pub assigned_email: Option<String>,
    pub google_linked: bool,
    pub disabled: bool,
}

#[derive(sqlx::FromRow)]
struct AccountRow {
    id: i64,
    research_id: String,
    school_track: String,
    role: String,
    created_at: chrono::DateTime<chrono::Utc>,
    is_self: bool,
    email_enc: Option<Vec<u8>>,
    assigned_email_enc: Option<Vec<u8>>,
    google_linked: bool,
    disabled: bool,
}

impl AccountRow {
    fn into_account(self, key: Option<&IdentityKey>) -> Account {
        let open = |enc: Option<Vec<u8>>| enc.and_then(|e| key.and_then(|k| k.decrypt(&e)));
        Account {
            id: self.id,
            research_id: self.research_id,
            school_track: self.school_track,
            role: self.role,
            created_at: self.created_at,
            is_self: self.is_self,
            email: open(self.email_enc),
            assigned_email: open(self.assigned_email_enc),
            google_linked: self.google_linked,
            disabled: self.disabled,
        }
    }
}

/// `$1` is the signed-in PI's id.
const ACCOUNT_SELECT: &str = "SELECT t.id, t.research_id, t.school_track, t.role, t.created_at,
        t.id = $1 AS is_self, i.email_enc, i.assigned_email_enc,
        i.google_sub_hash IS NOT NULL AS google_linked, t.disabled_at IS NOT NULL AS disabled
   FROM teachers t LEFT JOIN identity_map i ON i.research_id = t.research_id";

async fn load_account<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    actor_id: i64,
    id: i64,
) -> AppResult<AccountRow> {
    let row: Option<AccountRow> = sqlx::query_as(&format!(
        "{ACCOUNT_SELECT} WHERE t.id = $2 AND t.deleted_at IS NULL"
    ))
    .bind(actor_id)
    .bind(id)
    .fetch_optional(executor)
    .await?;
    row.ok_or_else(|| AppError::not_found("找不到這個帳號。"))
}

/// Accounts that are not deleted, oldest first.
pub async fn list_accounts(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Vec<Account>>> {
    teacher.require_pi()?;
    let rows: Vec<AccountRow> = sqlx::query_as(&format!(
        "{ACCOUNT_SELECT} WHERE t.deleted_at IS NULL ORDER BY t.created_at, t.id"
    ))
    .bind(teacher.id())
    .fetch_all(&state.db)
    .await?;
    let key = state.config.identity_key.as_ref();
    Ok(Json(
        rows.into_iter().map(|r| r.into_account(key)).collect(),
    ))
}

/// One account change at a time (roles, Google, disabling): two PIs changing each other at once
/// must not both succeed. The caller's standing is read again inside the lock: a PI demoted or
/// disabled by a change that committed while this one waited may no longer change accounts.
async fn lock_accounts(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor_id: i64,
) -> AppResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('teachers.role'))")
        .execute(&mut **tx)
        .await?;
    let actor_role: Option<String> = sqlx::query_scalar(
        "SELECT role FROM teachers WHERE id = $1 AND deleted_at IS NULL AND disabled_at IS NULL",
    )
    .bind(actor_id)
    .fetch_optional(&mut **tx)
    .await?;
    auth::require_role(
        actor_role.as_deref().unwrap_or_default(),
        Capability::Administer,
    )
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleChangeRequest {
    pub role: String,
}

const SELF_ROLE_CHANGE: &str =
    "不能變更自己的角色：請另一位主持人幫你變更，以免你失去後台的使用權限。";
const LAST_PI: &str = "平台至少要有一位主持人：這是最後一位主持人，不能改成其他角色。";
const SELF_UNBIND: &str = "不能解除自己的 Google 綁定：請另一位主持人幫你處理，以免你無法再登入。";
const SELF_DISABLE: &str = "不能停用自己的帳號。";
const ALREADY_LINKED: &str = "這個帳號已經綁定 Google 帳戶；要換成另一個帳戶，請先解除綁定。";
const EMAIL_BOUND_ELSEWHERE: &str = "這個 Email 已經綁定另一個帳號。";
const EMAIL_ASSIGNED_ELSEWHERE: &str = "這個 Email 已經指定給另一個帳號。";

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
    let key = state.config.identity_key.as_ref();
    let mut tx = state.db.begin().await?;
    lock_accounts(&mut tx, teacher.id()).await?;
    let account = load_account(&mut *tx, teacher.id(), id).await?;
    if account.role == req.role {
        return Ok(Json(account.into_account(key)));
    }
    // A disabled PI cannot sign in, so it does not count.
    let other_pis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM teachers
          WHERE role = 'pi' AND deleted_at IS NULL AND disabled_at IS NULL AND id <> $1",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if let Some(message) =
        role_change_conflict(teacher.id(), id, &account.role, &req.role, other_pis)
    {
        return Err(AppError::Conflict(message.into()));
    }
    sqlx::query("UPDATE teachers SET role = $2 WHERE id = $1")
        .bind(id)
        .bind(&req.role)
        .execute(&mut *tx)
        .await?;
    let updated = load_account(&mut *tx, teacher.id(), id).await?;
    tx.commit().await?;
    tracing::info!(
        actor_id = teacher.id(),
        account_id = id,
        from = %account.role,
        to = %updated.role,
        "account role changed"
    );
    Ok(Json(updated.into_account(key)))
}

fn identity_key(state: &AppState) -> AppResult<&IdentityKey> {
    state.config.identity_key.as_ref().ok_or_else(|| {
        AppError::Unavailable("伺服器尚未設定 IDENTITY_KEY，無法指定或讀取 Email。".into())
    })
}

/// Another account's sealed Emails, compared with the one being assigned.
#[derive(sqlx::FromRow)]
struct StoredEmails {
    email_enc: Option<Vec<u8>>,
    assigned_email_enc: Option<Vec<u8>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignEmailRequest {
    pub email: String,
}

/// `PUT /api/admin/accounts/:id/google-email { email }`: the first sign-in of the Google account
/// with this Email binds to this account (an existing account moving to Google, or a teacher
/// who changed Google accounts). Assigning again replaces the earlier Email.
pub async fn assign_google_email(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<AssignEmailRequest>,
) -> AppResult<Json<Account>> {
    teacher.require_pi()?;
    let key = identity_key(&state)?;
    let email = identity::clean_email(&req.email)
        .ok_or_else(|| AppError::bad_request("請輸入正確的 Email。"))?;
    let mut tx = state.db.begin().await?;
    lock_accounts(&mut tx, teacher.id()).await?;
    let account = load_account(&mut *tx, teacher.id(), id).await?;
    if account.google_linked {
        return Err(AppError::Conflict(ALREADY_LINKED.into()));
    }
    // The same Email may not wait on, or already belong to, another account.
    let others: Vec<StoredEmails> = sqlx::query_as(
        "SELECT i.email_enc, i.assigned_email_enc
           FROM identity_map i JOIN teachers t ON t.research_id = i.research_id
          WHERE t.id <> $1 AND t.deleted_at IS NULL
            AND (i.email_enc IS NOT NULL OR i.assigned_email_enc IS NOT NULL)",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let matches = |enc: &Option<Vec<u8>>| {
        enc.as_deref()
            .and_then(|e| key.decrypt(e))
            .is_some_and(|e| e == email)
    };
    if others.iter().any(|o| matches(&o.email_enc)) {
        return Err(AppError::Conflict(EMAIL_BOUND_ELSEWHERE.into()));
    }
    if others.iter().any(|o| matches(&o.assigned_email_enc)) {
        return Err(AppError::Conflict(EMAIL_ASSIGNED_ELSEWHERE.into()));
    }
    sqlx::query(
        "INSERT INTO identity_map (research_id, assigned_email_enc) VALUES ($1, $2)
         ON CONFLICT (research_id) DO UPDATE
           SET assigned_email_enc = EXCLUDED.assigned_email_enc, updated_at = now()",
    )
    .bind(&account.research_id)
    .bind(key.encrypt(&email))
    .execute(&mut *tx)
    .await?;
    let updated = load_account(&mut *tx, teacher.id(), id).await?;
    tx.commit().await?;
    tracing::info!(
        actor_id = teacher.id(),
        account_id = id,
        "account Google Email assigned"
    );
    Ok(Json(updated.into_account(Some(key))))
}

/// `DELETE /api/admin/accounts/:id/google`: forgets the bound Google account and its Email (and
/// an assigned Email), and ends the account's sessions if it was bound. A new Email can then be
/// assigned. Not on one's own account.
pub async fn unbind_google(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Account>> {
    teacher.require_pi()?;
    if id == teacher.id() {
        return Err(AppError::Conflict(SELF_UNBIND.into()));
    }
    let key = state.config.identity_key.as_ref();
    let mut tx = state.db.begin().await?;
    lock_accounts(&mut tx, teacher.id()).await?;
    let account = load_account(&mut *tx, teacher.id(), id).await?;
    sqlx::query(
        "UPDATE identity_map
            SET google_sub_hash = NULL, email_enc = NULL, assigned_email_enc = NULL,
                updated_at = now()
          WHERE research_id = $1",
    )
    .bind(&account.research_id)
    .execute(&mut *tx)
    .await?;
    if account.google_linked {
        auth::revoke_sessions(&mut *tx, id).await?;
    }
    let updated = load_account(&mut *tx, teacher.id(), id).await?;
    tx.commit().await?;
    tracing::info!(
        actor_id = teacher.id(),
        account_id = id,
        "account Google sign-in unbound"
    );
    Ok(Json(updated.into_account(key)))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisabledRequest {
    pub disabled: bool,
}

/// `PUT /api/admin/accounts/:id/disabled { disabled }`: a disabled account's sessions end at
/// once and it cannot sign in again (invite or Google) until restored. Its content stays. Not on
/// one's own account.
pub async fn set_disabled(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<DisabledRequest>,
) -> AppResult<Json<Account>> {
    teacher.require_pi()?;
    if id == teacher.id() && req.disabled {
        return Err(AppError::Conflict(SELF_DISABLE.into()));
    }
    let key = state.config.identity_key.as_ref();
    let mut tx = state.db.begin().await?;
    lock_accounts(&mut tx, teacher.id()).await?;
    let account = load_account(&mut *tx, teacher.id(), id).await?;
    if account.disabled == req.disabled {
        return Ok(Json(account.into_account(key)));
    }
    if req.disabled {
        sqlx::query("UPDATE teachers SET disabled_at = now() WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        auth::revoke_sessions(&mut *tx, id).await?;
    } else {
        sqlx::query("UPDATE teachers SET disabled_at = NULL WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    let updated = load_account(&mut *tx, teacher.id(), id).await?;
    tx.commit().await?;
    tracing::info!(
        actor_id = teacher.id(),
        account_id = id,
        action = if req.disabled { "disabled" } else { "restored" },
        "account disabled state changed"
    );
    Ok(Json(updated.into_account(key)))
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
