use serde::Serialize;

use crate::connect::Client;
use crate::error::Result;
use crate::sql::redact;

/// How much of another session's statement is shown.
const QUERY_CHARS: usize = 4_000;

/// How many locks are listed; on a server holding more, the first ones already show what is wrong.
pub const LOCK_LIMIT: usize = 500;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub pid: i32,
    /// The process whose parallel query this one works for.
    pub leader_pid: Option<i32>,
    pub database: Option<String>,
    pub user: Option<String>,
    pub application: Option<String>,
    /// `None` for a local socket, or when hidden.
    pub client: Option<String>,
    pub backend_type: Option<String>,
    pub state: Option<String>,
    pub wait_type: Option<String>,
    pub wait_event: Option<String>,
    pub connected_seconds: Option<f64>,
    pub transaction_seconds: Option<f64>,
    /// Since the last statement started, whether or not it is still running.
    pub query_seconds: Option<f64>,
    pub state_seconds: Option<f64>,
    /// The running statement, or the last one. Passwords written in it are blanked out.
    pub query: Option<String>,
    pub query_truncated: bool,
    /// The processes holding what this one waits for. A 0 stands for a prepared transaction, which has none.
    pub blocked_by: Vec<i32>,
    /// The connection this list was read with.
    pub own: bool,
}

/// An ordinary role is not told the kind of another role's process, so a `NULL` with a role and a database
/// counts as a client.
const SESSIONS_SQL: &str = "
    SELECT a.pid,
           a.leader_pid,
           a.datname,
           a.usename,
           NULLIF(a.application_name, ''),
           pg_catalog.host(a.client_addr),
           a.backend_type,
           a.state,
           a.wait_event_type,
           a.wait_event,
           EXTRACT(EPOCH FROM pg_catalog.clock_timestamp() - a.backend_start)::float8,
           EXTRACT(EPOCH FROM pg_catalog.clock_timestamp() - a.xact_start)::float8,
           EXTRACT(EPOCH FROM pg_catalog.clock_timestamp() - a.query_start)::float8,
           EXTRACT(EPOCH FROM pg_catalog.clock_timestamp() - a.state_change)::float8,
           pg_catalog.left(NULLIF(a.query, ''), 20000),
           CASE WHEN a.wait_event_type = 'Lock' THEN pg_catalog.pg_blocking_pids(a.pid) ELSE '{}'::int4[] END,
           a.pid = pg_catalog.pg_backend_pid()
      FROM pg_catalog.pg_stat_activity a
     WHERE $1
        OR a.backend_type = 'client backend'
        OR (a.backend_type IS NULL AND a.usesysid IS NOT NULL AND a.datid IS NOT NULL)
     ORDER BY a.state IS NOT DISTINCT FROM 'active' DESC, a.xact_start, a.backend_start, a.pid";

/// The sessions of clients, or with `background` every process of the server.
pub async fn sessions(client: &Client, background: bool) -> Result<Vec<Session>> {
    let rows = client.query(SESSIONS_SQL, &[&background]).await?;

    Ok(rows
        .iter()
        .map(|row| {
            let (query, query_truncated) = shown(row.get(14));

            Session {
                pid: row.get(0),
                leader_pid: row.get(1),
                database: row.get(2),
                user: row.get(3),
                application: row.get(4),
                client: row.get(5),
                backend_type: row.get(6),
                state: row.get(7),
                wait_type: row.get(8),
                wait_event: row.get(9),
                connected_seconds: row.get(10),
                transaction_seconds: row.get(11),
                query_seconds: row.get(12),
                state_seconds: row.get(13),
                query,
                query_truncated,
                blocked_by: row.get(15),
                own: row.get(16),
            }
        })
        .collect())
}

/// Another session's statement as it may be shown, and whether it was cut.
fn shown(query: Option<String>) -> (Option<String>, bool) {
    let Some(query) = query else {
        return (None, false);
    };
    // Redacted whole first: cutting inside a password would leave its start in sight.
    let mut query = redact(&query, false);
    let cut = query.char_indices().nth(QUERY_CHARS).map(|(end, _)| end);

    if let Some(end) = cut {
        query.truncate(end);
    }

    (Some(query), cut.is_some())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lock {
    /// `None` for a lock a prepared transaction holds.
    pub pid: Option<i32>,
    pub user: Option<String>,
    /// `None` for what is shared by every database, such as a role.
    pub database: Option<String>,
    /// `relation`, `transactionid`, `tuple`, `advisory`...
    pub kind: String,
    pub mode: String,
    pub granted: bool,
    /// `schema.name`, or only the OID for a relation of another database.
    pub relation: Option<String>,
    /// What else names the locked thing: a transaction, a page, a tuple or the advisory key.
    pub target: Option<String>,
    pub waiting_seconds: Option<f64>,
    pub blocked_by: Vec<i32>,
    pub state: Option<String>,
    pub query: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Locks {
    /// The ones being waited for come first.
    pub locks: Vec<Lock>,
    pub truncated: bool,
}

/// Every transaction holds a lock on its own virtual id, which says nothing until somebody waits for it.
const LOCKS_SQL: &str = "
    SELECT l.pid,
           a.usename,
           d.datname,
           l.locktype,
           l.mode,
           l.granted,
           CASE
               WHEN c.oid IS NOT NULL THEN pg_catalog.format('%I.%I', n.nspname, c.relname)
               WHEN l.relation IS NOT NULL THEN 'OID ' || l.relation
           END,
           CASE l.locktype
               WHEN 'transactionid' THEN l.transactionid::text
               WHEN 'virtualxid' THEN l.virtualxid
               WHEN 'tuple' THEN pg_catalog.format('(%s,%s)', l.page, l.tuple)
               WHEN 'page' THEN l.page::text
               WHEN 'advisory' THEN pg_catalog.format('%s, %s', l.classid, l.objid)
           END,
           EXTRACT(EPOCH FROM pg_catalog.clock_timestamp() - l.waitstart)::float8,
           COALESCE(CASE WHEN NOT l.granted THEN pg_catalog.pg_blocking_pids(l.pid) END, '{}'::int4[]),
           a.state,
           pg_catalog.left(NULLIF(a.query, ''), 20000)
      FROM pg_catalog.pg_locks l
      LEFT JOIN pg_catalog.pg_database d ON d.oid = l.database
      LEFT JOIN pg_catalog.pg_stat_activity a ON a.pid = l.pid
      LEFT JOIN pg_catalog.pg_class c
        ON c.oid = l.relation AND (l.database = 0 OR d.datname = pg_catalog.current_database())
      LEFT JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
     WHERE l.pid IS DISTINCT FROM pg_catalog.pg_backend_pid()
       AND NOT (l.locktype = 'virtualxid' AND l.granted)
     ORDER BY l.granted, l.waitstart, l.pid, l.locktype, l.mode
     LIMIT $1";

pub async fn locks(client: &Client) -> Result<Locks> {
    let limit = i64::try_from(LOCK_LIMIT + 1).unwrap_or(i64::MAX);
    let rows = client.query(LOCKS_SQL, &[&limit]).await?;
    let truncated = rows.len() > LOCK_LIMIT;
    let locks = rows
        .iter()
        .take(LOCK_LIMIT)
        .map(|row| Lock {
            pid: row.get(0),
            user: row.get(1),
            database: row.get(2),
            kind: row.get(3),
            mode: row.get(4),
            granted: row.get(5),
            relation: row.get(6),
            target: row.get(7),
            waiting_seconds: row.get(8),
            blocked_by: row.get(9),
            state: row.get(10),
            query: shown(row.get(11)).0,
        })
        .collect();

    Ok(Locks { locks, truncated })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// `pg_cancel_backend`: stops the statement and keeps the session.
    Cancel,
    /// `pg_terminate_backend`: closes the session.
    Terminate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    /// There is no such process any more.
    Gone,
    /// It is the connection asking, which would only interrupt the request.
    Own,
}

/// Signals another process. PostgreSQL decides who may: its refusal comes back as `42501`.
pub async fn signal(client: &Client, pid: i32, signal: Signal) -> Result<Outcome> {
    let function = match signal {
        Signal::Cancel => "pg_cancel_backend",
        Signal::Terminate => "pg_terminate_backend",
    };
    let sql = format!("SELECT CASE WHEN $1 <> pg_catalog.pg_backend_pid() THEN pg_catalog.{function}($1) END");
    let row = client.query_one(&sql, &[&pid]).await?;

    Ok(match row.get::<_, Option<bool>>(0) {
        Some(true) => Outcome::Sent,
        Some(false) => Outcome::Gone,
        None => Outcome::Own,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_statement_is_shown_without_its_password_and_cut_at_a_character() {
        assert_eq!(shown(None), (None, false));
        assert_eq!(
            shown(Some("ALTER ROLE a PASSWORD 'hunter2'".to_owned())),
            (Some("ALTER ROLE a PASSWORD '***'".to_owned()), false)
        );

        let long = format!("SELECT '{}'", "ñ".repeat(QUERY_CHARS));
        let (query, truncated) = shown(Some(long));

        assert!(truncated);
        assert_eq!(query.unwrap().chars().count(), QUERY_CHARS);
    }

    #[test]
    fn a_password_that_reaches_past_the_cut_is_not_shown_in_part() {
        let long = format!("{}ALTER ROLE a PASSWORD 'hunter2'", " ".repeat(QUERY_CHARS - 26));
        let (query, _) = shown(Some(long));

        assert!(!query.unwrap().contains("hun"));
    }
}
