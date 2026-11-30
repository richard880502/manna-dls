use manna_api::db;
use sha2::{Digest, Sha256};
use sqlx::postgres::{PgConnectOptions, PgConnection};
use tokio::sync::OnceCell;

const TEMPLATE_PREFIX: &str = "manna_tpl_";
const OWNER_MARK: &str = "manna-api integration-test template";
const LOCK: i64 = 0x4d41_4e4e_4154_504c;
static TEMPLATE_NAME: OnceCell<String> = OnceCell::const_new();

fn migration_key() -> String {
    let mut digest = Sha256::new();
    for migration in db::MIGRATOR.iter() {
        digest.update(migration.version.to_be_bytes());
        digest.update(&migration.checksum);
    }
    format!("{TEMPLATE_PREFIX}{}", hex::encode(&digest.finalize()[..16]))
}

async fn exists(admin: &mut PgConnection, template: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_database
           WHERE datname = $1 AND NOT datallowconn
             AND pg_get_userbyid(datdba) = current_user
             AND shobj_description(oid, 'pg_database') = $2)",
    )
    .bind(template)
    .bind(OWNER_MARK)
    .fetch_one(admin)
    .await
}

/// The caller closes its dedicated connection after the clone, releasing its advisory lock.
/// Normal clones can run concurrently. Creation and removal need the exclusive lock so another
/// test binary (including one built from different migrations) cannot drop a source in use.
pub async fn clone_database(
    admin: &mut PgConnection,
    opts: &PgConnectOptions,
    name: &str,
) -> anyhow::Result<()> {
    let template = TEMPLATE_NAME
        .get_or_try_init(|| async {
            let template = migration_key();
            if !exists(admin, &template).await? {
                prepare_template_locked(admin, opts, name, &template).await?;
                sqlx::query("SELECT pg_advisory_unlock($1)")
                    .bind(LOCK)
                    .execute(&mut *admin)
                    .await?;
            }
            Ok::<_, anyhow::Error>(template)
        })
        .await?;
    sqlx::query("SELECT pg_advisory_lock_shared($1)")
        .bind(LOCK)
        .execute(&mut *admin)
        .await?;
    if !exists(admin, template).await? {
        sqlx::query("SELECT pg_advisory_unlock_shared($1)")
            .bind(LOCK)
            .execute(&mut *admin)
            .await?;
        // A different checkout can replace the cached template between tests. In that
        // case keep the exclusive lock through this clone so it cannot be replaced again.
        prepare_template_locked(admin, opts, name, template).await?;
    }

    sqlx::query(&format!(
        "CREATE DATABASE \"{name}\" TEMPLATE \"{template}\""
    ))
    .execute(admin)
    .await?;
    Ok(())
}

// Leaves the exclusive lock held on this dedicated connection.
async fn prepare_template_locked(
    admin: &mut PgConnection,
    opts: &PgConnectOptions,
    name: &str,
    template: &str,
) -> anyhow::Result<()> {
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(LOCK)
        .execute(&mut *admin)
        .await?;
    // Another binary may have created it while we waited for the exclusive lock.
    if !exists(admin, template).await? {
        create_template(admin, opts, name, template).await?;
        remove_stale_templates(admin, template).await?;
    }
    Ok(())
}

async fn create_template(
    admin: &mut PgConnection,
    opts: &PgConnectOptions,
    name: &str,
    template: &str,
) -> anyhow::Result<()> {
    // Publish the checksum name only after every migration succeeded and the pool has closed.
    let staging = format!("manna_build_{name}");
    sqlx::query(&format!("CREATE DATABASE \"{staging}\""))
        .execute(&mut *admin)
        .await?;
    let result = async {
        let pool = db::connect_with(opts.clone().database(&staging), 1).await?;
        let migrated = db::migrate(&pool).await;
        pool.close().await;
        migrated?;
        sqlx::query(&format!(
            "ALTER DATABASE \"{staging}\" WITH ALLOW_CONNECTIONS false"
        ))
        .execute(&mut *admin)
        .await?;
        sqlx::query(&format!(
            "COMMENT ON DATABASE \"{staging}\" IS '{OWNER_MARK}'"
        ))
        .execute(&mut *admin)
        .await?;
        sqlx::query(&format!(
            "ALTER DATABASE \"{staging}\" RENAME TO \"{template}\""
        ))
        .execute(&mut *admin)
        .await?;
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = sqlx::query(&format!("DROP DATABASE \"{staging}\""))
            .execute(admin)
            .await;
    }
    result
}

async fn remove_stale_templates(admin: &mut PgConnection, keep: &str) -> Result<(), sqlx::Error> {
    let stale: Vec<String> = sqlx::query_scalar(
        "SELECT datname FROM pg_database
          WHERE datname ~ '^manna_tpl_[0-9a-f]{32}$' AND datname <> $1 AND NOT datallowconn
            AND pg_get_userbyid(datdba) = current_user
            AND shobj_description(oid, 'pg_database') = $2",
    )
    .bind(keep)
    .bind(OWNER_MARK)
    .fetch_all(&mut *admin)
    .await?;
    for name in stale {
        sqlx::query(&format!("DROP DATABASE \"{name}\""))
            .execute(&mut *admin)
            .await?;
    }
    Ok(())
}
