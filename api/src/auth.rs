//! Bearer sessions and role checks. Signing in is Google's ([`crate::google_login`]), which
//! creates these sessions; invite codes were removed with issue #267.
//!
//! Session tokens are never stored in clear text: only their SHA-256 hex.

use axum::extract::{FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::HeaderMap;
use axum::Json;
use rand::RngCore;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::error::{AppError, AppResult};
use crate::AppState;

/// How long a session lasts after it was last renewed.
pub const SESSION_DAYS: i64 = 30;
/// A session in use is pushed back to [`SESSION_DAYS`] from now at most this often.
pub const SESSION_RENEW_AFTER_HOURS: i64 = 24;
/// However much it is used, renewal never takes a session past this long after its login.
pub const SESSION_MAX_DAYS: i64 = 180;
pub const BOOTSTRAP_RESEARCH_ID: &str = "PI-001";
/// The columns of [`Teacher`], for `SELECT {TEACHER_COLUMNS} FROM teachers` (the table is not
/// aliased: the 大頭貼 is looked up by `teachers.id`).
pub const TEACHER_COLUMNS: &str = "id, research_id, school_track, role, display_name, public_name,
    avatar_preset,
    (SELECT left(a.sha256, 16) FROM teacher_avatars a WHERE a.teacher_id = teachers.id) AS avatar_image";
/// Why a disabled account cannot sign in.
pub const DISABLED: &str = "這個帳號已停用，請聯絡計畫團隊。";

pub fn sha256_hex(data: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(data.as_ref()))
}

/// 32 random bytes from the OS, hex encoded (64 chars).
pub fn new_token() -> String {
    let mut buf = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    hex::encode(buf)
}

pub fn valid_track(s: &str) -> bool {
    matches!(s, "general" | "vocational" | "comprehensive")
}

pub fn valid_role(s: &str) -> bool {
    matches!(
        s,
        "teacher" | "pi" | "kb_manager" | "ra" | "rater" | "engineer"
    )
}

/// What an account may do beyond its own lesson preparation. Handlers ask for a capability
/// ([`AuthTeacher::require`]); which roles hold it is decided only in [`role_can`], so a new
/// capability (e.g. material management) is one enum variant and one match arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    /// Accounts, prompt versions, platform settings, teacher-case import: anything touching
    /// identities, research data or AI behaviour.
    Administer,
    /// Import, retire and browse the knowledge base (curriculum items) and the vocabulary list.
    ManageKnowledge,
    /// The account's own material library: upload, paste, annotate, delete. Held by every role
    /// today (everyone can prepare lessons); kept as a capability so it can be narrowed, for
    /// example during a pilot, in one place.
    UseMaterials,
}

impl Capability {
    pub const ALL: [Capability; 3] = [
        Capability::Administer,
        Capability::ManageKnowledge,
        Capability::UseMaterials,
    ];

    /// Name used in `GET /api/me` (`capabilities`).
    pub fn name(self) -> &'static str {
        match self {
            Capability::Administer => "administer",
            Capability::ManageKnowledge => "manage_knowledge",
            Capability::UseMaterials => "use_materials",
        }
    }

    fn denied(self) -> &'static str {
        match self {
            Capability::Administer => "只有計畫主持人可以使用這個功能。",
            Capability::ManageKnowledge => "只有計畫主持人或知識庫管理員可以使用這個功能。",
            Capability::UseMaterials => "這個帳號不能使用教材庫。",
        }
    }
}

/// The permission table (docs/API.md「角色與權限」).
pub fn role_can(role: &str, capability: Capability) -> bool {
    match capability {
        Capability::Administer => role == "pi",
        Capability::ManageKnowledge => matches!(role, "pi" | "kb_manager"),
        Capability::UseMaterials => valid_role(role),
    }
}

/// 403 unless `role` holds `capability`. For a role read again inside a transaction; requests
/// normally use [`AuthTeacher::require`].
pub fn require_role(role: &str, capability: Capability) -> AppResult<()> {
    if role_can(role, capability) {
        Ok(())
    } else {
        Err(AppError::Forbidden(capability.denied().into()))
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Teacher {
    pub id: i64,
    pub research_id: String,
    pub school_track: String,
    pub role: String,
    /// 稱呼: what the teacher asked the home page to call her. Only she sees it (`GET /api/me`).
    pub display_name: Option<String>,
    /// 公開名稱: the name she shares under ([`crate::community::OWNER_CODE`]) and her card shows.
    pub public_name: Option<String>,
    /// 大頭貼: one of the platform's pictures (`crate::avatars::PRESETS`) ...
    pub avatar_preset: Option<String>,
    /// ... or the version (a hash prefix) of the picture she uploaded (`GET /api/me/avatar`).
    pub avatar_image: Option<String>,
}

/// The authenticated teacher. Extracting it from a request enforces a valid bearer session.
#[derive(Debug, Clone)]
pub struct AuthTeacher(pub Teacher);

impl AuthTeacher {
    pub fn id(&self) -> i64 {
        self.0.id
    }
    pub fn track(&self) -> &str {
        &self.0.school_track
    }
    pub fn can(&self, capability: Capability) -> bool {
        role_can(&self.0.role, capability)
    }
    /// 403 unless this account's role holds `capability`.
    pub fn require(&self, capability: Capability) -> AppResult<()> {
        require_role(&self.0.role, capability)
    }
    pub fn require_pi(&self) -> AppResult<()> {
        self.require(Capability::Administer)
    }
}

/// The token from an `Authorization: Bearer <token>` header.
pub fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let v = headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    let (scheme, token) = v.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = token.trim();
    (!token.is_empty()).then(|| token.to_string())
}

impl FromRequestParts<AppState> for AuthTeacher {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let unauthorized = || AppError::Unauthorized("請先登入。".into());
        let token = bearer_token(&parts.headers).ok_or_else(unauthorized)?;
        authenticate(&state.db, &token).await
    }
}

#[derive(sqlx::FromRow)]
struct SessionRow {
    #[sqlx(flatten)]
    teacher: Teacher,
    renewal_due: bool,
}

/// The teacher a session token belongs to; 401 when it is unknown, revoked or expired, or the
/// account is disabled. Using a session renews it ([`renew_session`]).
pub async fn authenticate(db: &PgPool, token: &str) -> AppResult<AuthTeacher> {
    let token_hash = sha256_hex(token);
    // Due: a day or more of its term used up and still short of the cap. A disabled account
    // never gets here (its sessions are revoked, and the WHERE refuses it anyway).
    let session: Option<SessionRow> = sqlx::query_as(
        "SELECT t.id, t.research_id, t.school_track, t.role, t.display_name, t.public_name,
                t.avatar_preset,
                (SELECT left(a.sha256, 16) FROM teacher_avatars a WHERE a.teacher_id = t.id)
                    AS avatar_image,
                (s.expires_at < now() + make_interval(days => $2) - make_interval(hours => $3)
                 AND s.expires_at < s.created_at + make_interval(days => $4)) AS renewal_due
           FROM sessions s JOIN teachers t ON t.id = s.teacher_id
          WHERE s.token_hash = $1 AND s.revoked_at IS NULL AND s.expires_at > now()
            AND t.deleted_at IS NULL AND t.disabled_at IS NULL",
    )
    .bind(&token_hash)
    .bind(SESSION_DAYS as i32)
    .bind(SESSION_RENEW_AFTER_HOURS as i32)
    .bind(SESSION_MAX_DAYS as i32)
    .fetch_optional(db)
    .await?;
    let session =
        session.ok_or_else(|| AppError::Unauthorized("登入已失效，請重新登入。".into()))?;
    if session.renewal_due {
        // The request is already allowed: a failed renewal only means the next one tries again.
        if let Err(error) = renew_session(db, &token_hash).await {
            tracing::warn!(%error, "session renewal failed");
        }
    }
    Ok(AuthTeacher(session.teacher))
}

/// Sliding expiry, so a teacher who keeps using the app (the installed one above all) stays
/// signed in, up to [`SESSION_MAX_DAYS`] after the login. Never revives an expired or logged-out
/// session.
async fn renew_session(db: &PgPool, token_hash: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE sessions
            SET expires_at = LEAST(now() + make_interval(days => $2),
                                   created_at + make_interval(days => $4))
          WHERE token_hash = $1 AND revoked_at IS NULL AND expires_at > now()
            AND expires_at < now() + make_interval(days => $2) - make_interval(hours => $3)
            AND expires_at < created_at + make_interval(days => $4)",
    )
    .bind(token_hash)
    .bind(SESSION_DAYS as i32)
    .bind(SESSION_RENEW_AFTER_HOURS as i32)
    .bind(SESSION_MAX_DAYS as i32)
    .execute(db)
    .await?;
    Ok(())
}

/// Looks up a teacher by id for requests authenticated another way (a signed file link).
pub async fn teacher_by_id(db: &PgPool, id: i64) -> AppResult<AuthTeacher> {
    let teacher: Option<Teacher> = sqlx::query_as(&format!(
        "SELECT {TEACHER_COLUMNS} FROM teachers WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_optional(db)
    .await?;
    teacher
        .map(AuthTeacher)
        .ok_or_else(|| AppError::Unauthorized("登入已失效，請重新登入。".into()))
}

#[derive(Serialize)]
pub struct Me {
    #[serde(flatten)]
    teacher: Teacher,
    capabilities: Vec<&'static str>,
}

impl From<Teacher> for Me {
    fn from(teacher: Teacher) -> Self {
        let capabilities = Capability::ALL
            .into_iter()
            .filter(|capability| role_can(&teacher.role, *capability))
            .map(Capability::name)
            .collect();
        Self {
            teacher,
            capabilities,
        }
    }
}

#[derive(Serialize)]
pub struct LoginResponse {
    token: String,
    teacher: Me,
}

impl LoginResponse {
    pub fn new(token: String, teacher: Teacher) -> Self {
        Self {
            token,
            teacher: teacher.into(),
        }
    }
}

/// A new session for `teacher_id`, valid for [`SESSION_DAYS`]; returns the clear-text token
/// (the database keeps its hash).
pub async fn create_session<'e, E>(executor: E, teacher_id: i64) -> sqlx::Result<String>
where
    E: sqlx::PgExecutor<'e>,
{
    let token = new_token();
    sqlx::query(
        "INSERT INTO sessions (token_hash, teacher_id, expires_at)
         VALUES ($1, $2, now() + make_interval(days => $3))",
    )
    .bind(sha256_hex(&token))
    .bind(teacher_id)
    .bind(SESSION_DAYS as i32)
    .execute(executor)
    .await?;
    Ok(token)
}

/// Ends every session of an account (disabled, or its Google account unbound).
pub async fn revoke_sessions<'e, E>(executor: E, teacher_id: i64) -> sqlx::Result<u64>
where
    E: sqlx::PgExecutor<'e>,
{
    Ok(sqlx::query(
        "UPDATE sessions SET revoked_at = now() WHERE teacher_id = $1 AND revoked_at IS NULL",
    )
    .bind(teacher_id)
    .execute(executor)
    .await?
    .rows_affected())
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Json<Value>> {
    if let Some(token) = bearer_token(&headers) {
        sqlx::query(
            "UPDATE sessions SET revoked_at = now() WHERE token_hash = $1 AND revoked_at IS NULL",
        )
        .bind(sha256_hex(&token))
        .execute(&state.db)
        .await?;
    }
    Ok(Json(json!({ "ok": true })))
}

/// The signed-in account plus the capabilities its role holds.
pub async fn me(teacher: AuthTeacher) -> Json<Me> {
    Json(teacher.0.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_table() {
        use Capability::*;
        for role in ["teacher", "ra", "rater", "engineer", "unknown"] {
            assert!(
                !role_can(role, Administer) && !role_can(role, ManageKnowledge),
                "{role}"
            );
        }
        for role in ["teacher", "pi", "kb_manager", "ra", "rater", "engineer"] {
            assert!(role_can(role, UseMaterials), "{role}");
        }
        assert!(!role_can("unknown", UseMaterials));
        assert!(role_can("pi", Administer) && role_can("pi", ManageKnowledge));
        assert!(role_can("kb_manager", ManageKnowledge));
        assert!(!role_can("kb_manager", Administer));
        assert!(valid_role("kb_manager") && !valid_role("admin"));
    }

    #[test]
    fn sha256_is_hex_of_digest() {
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn tokens_are_64_hex_chars_and_unique() {
        let a = new_token();
        let b = new_token();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn bearer_parsing() {
        let mut h = HeaderMap::new();
        assert!(bearer_token(&h).is_none());
        h.insert("authorization", "Bearer abc".parse().unwrap());
        assert_eq!(bearer_token(&h).as_deref(), Some("abc"));
        h.insert("authorization", "Basic abc".parse().unwrap());
        assert!(bearer_token(&h).is_none());
    }
}
