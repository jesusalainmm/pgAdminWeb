use laravel::crypt::Encrypted;
use laravel::model::{create, model};
use laravel::time::Timestamp;

/// Entries kept per login; older ones are dropped.
const KEPT: u64 = 100;
/// The longest script kept, in characters.
const MAX_SCRIPT: usize = 100_000;

/// A script that ran in the SQL editor. The text is encrypted and its passwords are taken out before it gets here.
#[model(table = "query_history")]
pub struct QueryHistory {
    pub id: i64,
    pub owner: String,
    pub connection: String,
    pub database_name: String,
    #[serde(skip)]
    pub script: Encrypted<String>,
    pub succeeded: bool,
    pub duration_ms: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What ran, where, and how it went.
pub struct Run<'a> {
    pub connection: String,
    pub database: &'a str,
    /// Already without passwords.
    pub script: String,
    pub succeeded: bool,
    pub duration_ms: u64,
}

impl QueryHistory {
    pub async fn record(owner: &str, run: Run<'_>) -> laravel::Result<()> {
        let script = match run.script.char_indices().nth(MAX_SCRIPT) {
            Some((end, _)) => format!("{}\n-- (cortado)", &run.script[..end]),
            None => run.script,
        };

        create!(QueryHistory {
            owner: owner.to_owned(),
            connection: run.connection,
            database_name: run.database.to_owned(),
            script: script,
            succeeded: run.succeeded,
            duration_ms: i32::try_from(run.duration_ms).unwrap_or(i32::MAX),
        })
        .await?;

        let oldest_dropped = QueryHistory::query()
            .filter(QueryHistory::owner.eq(owner))
            .order_by(QueryHistory::id.desc())
            .offset(KEPT)
            .limit(1)
            .first()
            .await?;

        if let Some(entry) = oldest_dropped {
            QueryHistory::query()
                .filter(QueryHistory::owner.eq(owner) & QueryHistory::id.lt(entry.id + 1))
                .delete()
                .await?;
        }

        Ok(())
    }

    /// The latest first.
    pub async fn of(owner: &str) -> laravel::Result<Vec<QueryHistory>> {
        QueryHistory::query()
            .filter(QueryHistory::owner.eq(owner))
            .order_by(QueryHistory::id.desc())
            .get()
            .await
            .map(|entries| entries.into_iter().collect())
    }

    pub async fn forget(owner: &str) -> laravel::Result<()> {
        QueryHistory::query()
            .filter(QueryHistory::owner.eq(owner))
            .delete()
            .await?;

        Ok(())
    }
}
