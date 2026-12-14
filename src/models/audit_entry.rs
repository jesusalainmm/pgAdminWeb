use laravel::model::{create, model};
use laravel::time::{Dates, Timestamp, ToSpan};

/// Entries kept whatever their age, so sign-in attempts can't fill the disk.
const MAX_ENTRIES: i64 = 100_000;
/// The longest target or detail kept, in characters.
const MAX_TEXT: usize = 1_000;

#[model(table = "audit_log")]
pub struct AuditEntry {
    pub id: i64,
    #[serde(skip)]
    pub server: String,
    pub username: String,
    pub ip: String,
    pub connection: String,
    pub action: String,
    pub target: String,
    pub detail: String,
    pub succeeded: bool,
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,
}

/// What happened, as it is written down.
#[derive(Debug, Default)]
pub struct Event {
    pub server: String,
    pub username: String,
    pub ip: String,
    pub connection: String,
    pub action: String,
    pub target: String,
    pub detail: String,
    pub succeeded: bool,
}

/// Which entries of a server to show.
#[derive(Debug, Default)]
pub struct Wanted<'a> {
    pub server: &'a str,
    pub username: Option<&'a str>,
    pub failed_only: bool,
}

fn cut(text: String) -> String {
    match text.char_indices().nth(MAX_TEXT) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

impl AuditEntry {
    pub async fn write(event: Event) -> laravel::Result<()> {
        create!(AuditEntry {
            server: event.server,
            username: event.username,
            ip: event.ip,
            connection: event.connection,
            action: event.action,
            target: cut(event.target),
            detail: cut(event.detail),
            succeeded: event.succeeded,
        })
        .await?;

        Ok(())
    }

    /// The latest first, `per_page` of them and one more when there are older ones.
    pub async fn page(wanted: &Wanted<'_>, page: u64, per_page: u64) -> laravel::Result<Vec<AuditEntry>> {
        let mut query = AuditEntry::query().filter(AuditEntry::server.eq(wanted.server));

        if let Some(username) = wanted.username {
            query = query.filter(AuditEntry::username.eq(username));
        }

        if wanted.failed_only {
            query = query.filter(AuditEntry::succeeded.eq(false));
        }

        query
            .order_by(AuditEntry::id.desc())
            .offset(page.saturating_sub(1).saturating_mul(per_page))
            .limit(per_page + 1)
            .get()
            .await
            .map(|entries| entries.into_iter().collect())
    }

    /// Drops what is older than `days`, and the oldest past the most that are kept.
    pub async fn prune(days: u64) -> laravel::Result<()> {
        let days = i64::try_from(days.clamp(1, 36_500)).unwrap_or(90);
        let limit = laravel::now().minus(days.days()).timestamp();

        AuditEntry::query()
            .filter(AuditEntry::created_at.lt(limit))
            .delete()
            .await?;

        if let Some(newest) = AuditEntry::query().order_by(AuditEntry::id.desc()).first().await? {
            AuditEntry::query()
                .filter(AuditEntry::id.lt(newest.id - MAX_ENTRIES + 1))
                .delete()
                .await?;
        }

        Ok(())
    }
}
