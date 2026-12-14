use serde::Serialize;

use crate::connect::Client;
use crate::error::Result;

/// The counters of one database since `since`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseStats {
    pub name: String,
    pub connections: i32,
    pub commits: i64,
    pub rollbacks: i64,
    pub blocks_read: i64,
    pub blocks_hit: i64,
    pub rows_returned: i64,
    pub rows_fetched: i64,
    pub rows_inserted: i64,
    pub rows_updated: i64,
    pub rows_deleted: i64,
    pub conflicts: i64,
    pub temp_files: i64,
    pub temp_bytes: i64,
    pub deadlocks: i64,
    pub since: Option<f64>,
}

const DATABASES_SQL: &str = "
    SELECT datname, numbackends, xact_commit, xact_rollback, blks_read, blks_hit,
           tup_returned, tup_fetched, tup_inserted, tup_updated, tup_deleted,
           conflicts, temp_files, temp_bytes, deadlocks,
           EXTRACT(EPOCH FROM stats_reset)::float8
      FROM pg_catalog.pg_stat_database
     WHERE datname IS NOT NULL
     ORDER BY datname";

pub async fn databases(client: &Client) -> Result<Vec<DatabaseStats>> {
    let rows = client.query(DATABASES_SQL, &[]).await?;

    Ok(rows
        .iter()
        .map(|row| DatabaseStats {
            name: row.get(0),
            connections: row.get(1),
            commits: row.get(2),
            rollbacks: row.get(3),
            blocks_read: row.get(4),
            blocks_hit: row.get(5),
            rows_returned: row.get(6),
            rows_fetched: row.get(7),
            rows_inserted: row.get(8),
            rows_updated: row.get(9),
            rows_deleted: row.get(10),
            conflicts: row.get(11),
            temp_files: row.get(12),
            temp_bytes: row.get(13),
            deadlocks: row.get(14),
            since: row.get(15),
        })
        .collect())
}

/// One line of `pg_stat_io`: who did it, to what and in which context. `None` is an operation that
/// combination never does.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IoRow {
    pub backend_type: String,
    pub object: String,
    pub context: String,
    pub reads: Option<i64>,
    pub read_bytes: Option<f64>,
    /// Milliseconds, counted only with `track_io_timing`.
    pub read_time: Option<f64>,
    pub writes: Option<i64>,
    pub write_bytes: Option<f64>,
    pub write_time: Option<f64>,
    pub extends: Option<i64>,
    pub extend_bytes: Option<f64>,
    pub hits: Option<i64>,
    pub evictions: Option<i64>,
    pub fsyncs: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Io {
    /// `pg_stat_io` exists since PostgreSQL 16.
    pub available: bool,
    /// Whether `track_io_timing` is on.
    pub timing: bool,
    /// Only what has done something.
    pub rows: Vec<IoRow>,
}

pub async fn io(client: &Client) -> Result<Io> {
    let capabilities = client.info().capabilities;
    let timing = client
        .query_one("SELECT pg_catalog.current_setting('track_io_timing') = 'on'", &[])
        .await?
        .get(0);

    if !capabilities.stat_io {
        return Ok(Io {
            available: false,
            timing,
            rows: Vec::new(),
        });
    }

    let bytes = if capabilities.stat_io_bytes {
        "read_bytes::float8, write_bytes::float8, extend_bytes::float8"
    } else {
        "(reads * op_bytes)::float8, (writes * op_bytes)::float8, (extends * op_bytes)::float8"
    };
    let sql = format!(
        "SELECT backend_type, object, context, reads, read_time, writes, write_time, extends, hits, evictions, fsyncs,
                {bytes}
           FROM pg_catalog.pg_stat_io
          WHERE COALESCE(reads, 0) + COALESCE(writes, 0) + COALESCE(extends, 0) + COALESCE(hits, 0)
                + COALESCE(fsyncs, 0) > 0
          ORDER BY backend_type, object, context"
    );
    let rows = client.query(&sql, &[]).await?;

    Ok(Io {
        available: true,
        timing,
        rows: rows
            .iter()
            .map(|row| IoRow {
                backend_type: row.get(0),
                object: row.get(1),
                context: row.get(2),
                reads: row.get(3),
                read_time: row.get(4),
                writes: row.get(5),
                write_time: row.get(6),
                extends: row.get(7),
                hits: row.get(8),
                evictions: row.get(9),
                fsyncs: row.get(10),
                read_bytes: row.get(11),
                write_bytes: row.get(12),
                extend_bytes: row.get(13),
            })
            .collect(),
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkpointer {
    /// Checkpoints started because `checkpoint_timeout` passed.
    pub timed: i64,
    /// Checkpoints asked for, by a command or because the WAL reached `max_wal_size`.
    pub requested: i64,
    /// Since PostgreSQL 18; a skipped one is counted as timed but not as done.
    pub done: Option<i64>,
    /// Milliseconds.
    pub write_time: f64,
    pub sync_time: f64,
    pub buffers_written: i64,
    pub since: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWriter {
    pub buffers_cleaned: i64,
    /// Times it stopped a round for having written `bgwriter_lru_maxpages`.
    pub stopped_at_limit: i64,
    pub buffers_allocated: i64,
    pub since: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wal {
    pub records: i64,
    pub full_page_images: i64,
    pub bytes: f64,
    /// Times a backend had to write the WAL itself because `wal_buffers` was full.
    pub buffers_full: i64,
    pub since: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStats {
    pub started: f64,
    pub uptime_seconds: f64,
    pub standby: bool,
    pub connections: i64,
    pub max_connections: i32,
    /// `pg_stat_checkpointer` exists since PostgreSQL 17.
    pub checkpointer: Option<Checkpointer>,
    pub background_writer: BackgroundWriter,
    pub wal: Wal,
}

/// A role that can't tell the kind of another role's process counts the ones with a role and a database.
const SERVER_SQL: &str = "
    SELECT EXTRACT(EPOCH FROM pg_catalog.pg_postmaster_start_time())::float8,
           EXTRACT(EPOCH FROM pg_catalog.clock_timestamp() - pg_catalog.pg_postmaster_start_time())::float8,
           pg_catalog.pg_is_in_recovery(),
           (SELECT pg_catalog.count(*) FROM pg_catalog.pg_stat_activity
             WHERE backend_type = 'client backend'
                OR (backend_type IS NULL AND usesysid IS NOT NULL AND datid IS NOT NULL)),
           pg_catalog.current_setting('max_connections')::int4";

const WRITER_SQL: &str = "
    SELECT buffers_clean, maxwritten_clean, buffers_alloc, EXTRACT(EPOCH FROM stats_reset)::float8
      FROM pg_catalog.pg_stat_bgwriter";

const WAL_SQL: &str = "
    SELECT wal_records, wal_fpi, wal_bytes::float8, wal_buffers_full, EXTRACT(EPOCH FROM stats_reset)::float8
      FROM pg_catalog.pg_stat_wal";

pub async fn server(client: &Client) -> Result<ServerStats> {
    let capabilities = client.info().capabilities;
    let state = client.query_one(SERVER_SQL, &[]).await?;
    let writer = client.query_one(WRITER_SQL, &[]).await?;
    let wal = client.query_one(WAL_SQL, &[]).await?;
    let checkpointer = if capabilities.stat_checkpointer {
        let done = if capabilities.checkpoints_done {
            "num_done"
        } else {
            "NULL::int8"
        };
        let sql = format!(
            "SELECT num_timed, num_requested, {done}, write_time, sync_time, buffers_written,
                    EXTRACT(EPOCH FROM stats_reset)::float8
               FROM pg_catalog.pg_stat_checkpointer"
        );
        let row = client.query_one(&sql, &[]).await?;

        Some(Checkpointer {
            timed: row.get(0),
            requested: row.get(1),
            done: row.get(2),
            write_time: row.get(3),
            sync_time: row.get(4),
            buffers_written: row.get(5),
            since: row.get(6),
        })
    } else {
        None
    };

    Ok(ServerStats {
        started: state.get(0),
        uptime_seconds: state.get(1),
        standby: state.get(2),
        connections: state.get(3),
        max_connections: state.get(4),
        checkpointer,
        background_writer: BackgroundWriter {
            buffers_cleaned: writer.get(0),
            stopped_at_limit: writer.get(1),
            buffers_allocated: writer.get(2),
            since: writer.get(3),
        },
        wal: Wal {
            records: wal.get(0),
            full_page_images: wal.get(1),
            bytes: wal.get(2),
            buffers_full: wal.get(3),
            since: wal.get(4),
        },
    })
}
