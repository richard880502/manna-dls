//! The account rows behind Google sign-in and the PI's account list (issue #383): bound
//! identities, login tickets, new accounts and assigned Emails. Only the SQL lives here; the order
//! of the checks stays in `routes::google_login` and `routes::admin::accounts`.

use sqlx::PgPool;

use crate::auth::{self, Teacher, BOOTSTRAP_RESEARCH_ID};
use crate::error::{AppError, AppResult};
use crate::identity::IdentityKey;

// ---------------------------------------------------------------- finding the account

#[derive(sqlx::FromRow)]
pub(crate) struct Bound {
    pub(crate) id: i64,
    pub(crate) research_id: String,
    pub(crate) unusable: bool,
    pub(crate) email_enc: Option<Vec<u8>>,
}

/// The account a Google `sub` hash is bound to, with whether it can still sign in.
pub(crate) async fn bound_account(db: &PgPool, sub_hash: &str) -> sqlx::Result<Option<Bound>> {
    let bound: Option<Bound> = sqlx::query_as(
        "SELECT t.id, t.research_id,
                (t.disabled_at IS NOT NULL OR t.deleted_at IS NOT NULL) AS unusable, i.email_enc
           FROM identity_map i JOIN teachers t ON t.research_id = i.research_id
          WHERE i.google_sub_hash = $1",
    )
    .bind(sub_hash)
    .fetch_optional(db)
    .await?;
    Ok(bound)
}

/// Keeps the Email Google has now for a bound account.
pub(crate) async fn update_email(
    db: &PgPool,
    research_id: &str,
    email_enc: &[u8],
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE identity_map SET email_enc = $2, updated_at = now() WHERE research_id = $1",
    )
    .bind(research_id)
    .bind(email_enc)
    .execute(db)
    .await?;
    Ok(())
}

/// Accounts a PI assigned an Email to that nobody has signed in with yet.
pub(crate) async fn unclaimed_assignments(
    db: &PgPool,
) -> sqlx::Result<Vec<(String, Vec<u8>, bool)>> {
    let assigned: Vec<(String, Vec<u8>, bool)> = sqlx::query_as(
        "SELECT i.research_id, i.assigned_email_enc, t.disabled_at IS NOT NULL
           FROM identity_map i JOIN teachers t ON t.research_id = i.research_id
          WHERE i.assigned_email_enc IS NOT NULL AND i.google_sub_hash IS NULL
            AND t.deleted_at IS NULL",
    )
    .fetch_all(db)
    .await?;
    Ok(assigned)
}

/// Binds a Google account to an assigned account that is still unbound; the account's id.
pub(crate) async fn bind_assigned(
    db: &PgPool,
    research_id: &str,
    sub_hash: &str,
    email_enc: &[u8],
) -> sqlx::Result<Option<i64>> {
    let id: Option<i64> = sqlx::query_scalar(
        "WITH bound AS (
           UPDATE identity_map
              SET google_sub_hash = $2, email_enc = $3, assigned_email_enc = NULL,
                  updated_at = now()
            WHERE research_id = $1 AND google_sub_hash IS NULL
            RETURNING research_id)
         SELECT t.id FROM teachers t JOIN bound b ON b.research_id = t.research_id",
    )
    .bind(research_id)
    .bind(sub_hash)
    .bind(email_enc)
    .fetch_optional(db)
    .await?;
    Ok(id)
}

/// `PI-001` (pi, general) for the bootstrap Email, unless any `PI-001` row exists already.
pub(crate) async fn create_bootstrap_pi(
    db: &PgPool,
    key: &IdentityKey,
    sub_hash: &str,
    email: &str,
) -> sqlx::Result<Option<i64>> {
    let mut tx = db.begin().await?;
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO teachers (research_id, school_track, role) VALUES ($1, 'general', 'pi')
         ON CONFLICT (research_id) DO NOTHING RETURNING id",
    )
    .bind(BOOTSTRAP_RESEARCH_ID)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(id) = id else {
        return Ok(None);
    };
    sqlx::query(
        "INSERT INTO identity_map (research_id, google_sub_hash, email_enc) VALUES ($1, $2, $3)",
    )
    .bind(BOOTSTRAP_RESEARCH_ID)
    .bind(sub_hash)
    .bind(key.encrypt(email))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(id))
}

// ---------------------------------------------------------------- tickets

/// A ticket the callback leaves for finish / register.
pub(crate) enum Ticket {
    Login(i64),
    Register {
        sub_hash: String,
        email_enc: Vec<u8>,
    },
}

/// Stores the ticket's hash and returns the ticket. Old tickets are swept on the way.
pub(crate) async fn issue_ticket(
    db: &PgPool,
    ticket: &Ticket,
    minutes: i64,
) -> sqlx::Result<String> {
    sqlx::query("DELETE FROM login_tickets WHERE expires_at < now() - interval '1 day'")
        .execute(db)
        .await?;
    let value = auth::new_token();
    let (kind, teacher_id, sub_hash, email_enc) = match ticket {
        Ticket::Login(id) => ("login", Some(*id), None, None),
        Ticket::Register {
            sub_hash,
            email_enc,
        } => (
            "register",
            None,
            Some(sub_hash.as_str()),
            Some(email_enc.as_slice()),
        ),
    };
    sqlx::query(
        "INSERT INTO login_tickets (token_hash, kind, teacher_id, google_sub_hash, email_enc,
                                    expires_at)
         VALUES ($1, $2, $3, $4, $5, now() + make_interval(mins => $6))",
    )
    .bind(auth::sha256_hex(&value))
    .bind(kind)
    .bind(teacher_id)
    .bind(sub_hash)
    .bind(email_enc)
    .bind(minutes as i32)
    .execute(db)
    .await?;
    Ok(value)
}

/// The kind of a ticket that is still usable (`login` or `register`).
pub(crate) async fn ticket_kind(db: &PgPool, token_hash: &str) -> sqlx::Result<Option<String>> {
    let kind: Option<String> = sqlx::query_scalar(
        "SELECT kind FROM login_tickets
          WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now()",
    )
    .bind(token_hash)
    .fetch_optional(db)
    .await?;
    Ok(kind)
}

/// Uses up a login ticket; the teacher it signs in.
pub(crate) async fn take_ticket(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    token_hash: &str,
) -> sqlx::Result<Option<i64>> {
    let teacher_id: Option<i64> = sqlx::query_scalar(
        "UPDATE login_tickets SET used_at = now()
          WHERE token_hash = $1 AND kind = 'login' AND used_at IS NULL
            AND expires_at > now()
          RETURNING teacher_id",
    )
    .bind(token_hash)
    .fetch_optional(&mut **tx)
    .await?
    .flatten();
    Ok(teacher_id)
}

/// Uses up a registration ticket; the Google `sub` hash and sealed Email it carries.
pub(crate) async fn claim_ticket(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    token_hash: &str,
) -> sqlx::Result<Option<(String, Vec<u8>)>> {
    let claimed: Option<(String, Vec<u8>)> = sqlx::query_as(
        "UPDATE login_tickets SET used_at = now()
          WHERE token_hash = $1 AND kind = 'register' AND used_at IS NULL AND expires_at > now()
          RETURNING google_sub_hash, email_enc",
    )
    .bind(token_hash)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(claimed)
}

// ---------------------------------------------------------------- inside the sign-in transaction

/// The teacher, unless the account is deleted or disabled.
pub(crate) async fn usable_teacher(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    teacher_id: i64,
) -> sqlx::Result<Option<Teacher>> {
    let teacher: Option<Teacher> = sqlx::query_as(&format!(
        "SELECT {} FROM teachers
          WHERE id = $1 AND deleted_at IS NULL AND disabled_at IS NULL",
        auth::TEACHER_COLUMNS
    ))
    .bind(teacher_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(teacher)
}

/// One registration at a time (held until the transaction ends).
pub(crate) async fn lock_registration(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('teachers.research_id'))")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Whether a Google `sub` hash already has an account.
pub(crate) async fn sub_hash_taken(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    sub_hash: &str,
) -> sqlx::Result<bool> {
    let taken: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM identity_map WHERE google_sub_hash = $1)")
            .bind(sub_hash)
            .fetch_one(&mut **tx)
            .await?;
    Ok(taken)
}

/// A new teacher account; `terms_version` is the 服務條款 it was registered with.
pub(crate) async fn insert_teacher(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    research_id: &str,
    track: &str,
    display_name: Option<&str>,
    public_name: Option<&str>,
    terms_version: &str,
) -> sqlx::Result<Teacher> {
    let teacher: Teacher = sqlx::query_as(&format!(
        "INSERT INTO teachers (research_id, school_track, role, display_name, public_name,
                               terms_version, terms_accepted_at)
         VALUES ($1, $2, 'teacher', $3, $4, $5, now()) RETURNING {}",
        auth::TEACHER_COLUMNS
    ))
    .bind(research_id)
    .bind(track)
    .bind(display_name)
    .bind(public_name)
    .bind(terms_version)
    .fetch_one(&mut **tx)
    .await?;
    Ok(teacher)
}

/// Binds a new account to its Google account and Email.
pub(crate) async fn insert_identity(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    research_id: &str,
    sub_hash: &str,
    email_enc: &[u8],
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO identity_map (research_id, google_sub_hash, email_enc) VALUES ($1, $2, $3)",
    )
    .bind(research_id)
    .bind(sub_hash)
    .bind(email_enc)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// `T-{year}-{nnn}`: this year's (Taiwan time) largest number plus one, three digits at least.
/// The caller holds the registration lock.
pub(crate) async fn next_research_id(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> sqlx::Result<String> {
    let year: i32 =
        sqlx::query_scalar("SELECT EXTRACT(YEAR FROM now() AT TIME ZONE 'Asia/Taipei')::int")
            .fetch_one(&mut **tx)
            .await?;
    let prefix = format!("T-{year}-");
    let largest: Option<i32> = sqlx::query_scalar(
        "SELECT max(substring(research_id FROM length($1) + 1)::int) FROM teachers
          WHERE starts_with(research_id, $1)
            AND substring(research_id FROM length($1) + 1) ~ '^[0-9]{1,9}$'",
    )
    .bind(&prefix)
    .fetch_one(&mut **tx)
    .await?;
    Ok(format!("{prefix}{:03}", largest.unwrap_or(0) + 1))
}

// ---------------------------------------------------------------- the PI's account list

/// `$1` is the signed-in PI's id.
const ACCOUNT_SELECT: &str = "SELECT t.id, t.research_id, t.school_track, t.role, t.created_at,
        t.id = $1 AS is_self, i.email_enc, i.assigned_email_enc,
        i.google_sub_hash IS NOT NULL AS google_linked, t.disabled_at IS NOT NULL AS disabled
   FROM teachers t LEFT JOIN identity_map i ON i.research_id = t.research_id";

#[derive(sqlx::FromRow)]
pub(crate) struct AccountRow {
    pub(crate) id: i64,
    pub(crate) research_id: String,
    pub(crate) school_track: String,
    pub(crate) role: String,
    pub(crate) created_at: chrono::DateTime<chrono::Utc>,
    pub(crate) is_self: bool,
    pub(crate) email_enc: Option<Vec<u8>>,
    pub(crate) assigned_email_enc: Option<Vec<u8>>,
    pub(crate) google_linked: bool,
    pub(crate) disabled: bool,
}

pub(crate) async fn load_account<'e, E: sqlx::PgExecutor<'e>>(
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

/// The accounts that are not deleted, oldest first; `actor_id` is the signed-in PI.
pub(crate) async fn account_rows(db: &PgPool, actor_id: i64) -> sqlx::Result<Vec<AccountRow>> {
    let rows: Vec<AccountRow> = sqlx::query_as(&format!(
        "{ACCOUNT_SELECT} WHERE t.deleted_at IS NULL ORDER BY t.created_at, t.id"
    ))
    .bind(actor_id)
    .fetch_all(db)
    .await?;
    Ok(rows)
}

/// Another account's sealed Emails, compared with the one being assigned.
#[derive(sqlx::FromRow)]
pub(crate) struct StoredEmails {
    pub(crate) email_enc: Option<Vec<u8>>,
    pub(crate) assigned_email_enc: Option<Vec<u8>>,
}

/// The Emails of every other account that has one, bound or assigned.
pub(crate) async fn other_emails(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: i64,
) -> sqlx::Result<Vec<StoredEmails>> {
    let others: Vec<StoredEmails> = sqlx::query_as(
        "SELECT i.email_enc, i.assigned_email_enc
           FROM identity_map i JOIN teachers t ON t.research_id = i.research_id
          WHERE t.id <> $1 AND t.deleted_at IS NULL
            AND (i.email_enc IS NOT NULL OR i.assigned_email_enc IS NOT NULL)",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(others)
}

/// Assigns an Email to an account (replacing an earlier assignment).
pub(crate) async fn assign_email(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    research_id: &str,
    email_enc: &[u8],
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO identity_map (research_id, assigned_email_enc) VALUES ($1, $2)
         ON CONFLICT (research_id) DO UPDATE
           SET assigned_email_enc = EXCLUDED.assigned_email_enc, updated_at = now()",
    )
    .bind(research_id)
    .bind(email_enc)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Forgets an account's Google binding and its Emails.
pub(crate) async fn unbind_identity(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    research_id: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE identity_map
            SET google_sub_hash = NULL, email_enc = NULL, assigned_email_enc = NULL,
                updated_at = now()
          WHERE research_id = $1",
    )
    .bind(research_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
