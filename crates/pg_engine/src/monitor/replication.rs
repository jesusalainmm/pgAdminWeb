use serde::Serialize;

use crate::connect::Client;
use crate::error::Result;

/// A process sending WAL: a physical standby, a logical subscriber or `pg_basebackup`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sender {
    pub pid: i32,
    pub user: Option<String>,
    pub application: Option<String>,
    pub client: Option<String>,
    pub state: Option<String>,
    /// `sync`, `async`, `potential` or `quorum`.
    pub sync_state: Option<String>,
    pub sent_lsn: Option<String>,
    pub replayed_lsn: Option<String>,
    /// How far what it has applied is behind this server.
    pub lag_bytes: Option<f64>,
    pub write_lag_seconds: Option<f64>,
    pub flush_lag_seconds: Option<f64>,
    pub replay_lag_seconds: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    pub name: String,
    /// `physical` or `logical`.
    pub kind: String,
    pub plugin: Option<String>,
    pub database: Option<String>,
    pub temporary: bool,
    pub active: bool,
    pub active_pid: Option<i32>,
    /// `reserved`, `extended`, `unreserved` or `lost`.
    pub wal_status: Option<String>,
    /// What the slot keeps this server from recycling, which grows without end while nobody reads it.
    pub retained_bytes: Option<f64>,
    /// How much more WAL can be written before the slot is lost, with `max_slot_wal_keep_size`.
    pub safe_bytes: Option<i64>,
    pub restart_lsn: Option<String>,
    pub confirmed_lsn: Option<String>,
    /// `None` while somebody holds the slot; the server keeps the old moment on a slot it has just been given.
    pub inactive_since: Option<f64>,
    pub invalidation_reason: Option<String>,
}

/// What this server receives, when it is a standby.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standby {
    pub received_lsn: Option<String>,
    pub replayed_lsn: Option<String>,
    /// Since the last transaction applied was committed on the primary, which also grows while the primary is idle.
    pub replay_delay_seconds: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Replication {
    pub wal_level: String,
    pub standby: Option<Standby>,
    pub senders: Vec<Sender>,
    pub slots: Vec<Slot>,
}

/// Where this server is in the WAL. A standby has no current position of its own, and asking for it fails.
const POSITION: &str = "CASE WHEN pg_catalog.pg_is_in_recovery() THEN pg_catalog.pg_last_wal_receive_lsn() \
                        ELSE pg_catalog.pg_current_wal_lsn() END";

pub async fn replication(client: &Client) -> Result<Replication> {
    let state = client
        .query_one(
            "SELECT pg_catalog.current_setting('wal_level'), pg_catalog.pg_is_in_recovery()",
            &[],
        )
        .await?;
    let standby = if state.get(1) {
        let row = client
            .query_one(
                "SELECT pg_catalog.pg_last_wal_receive_lsn()::text, pg_catalog.pg_last_wal_replay_lsn()::text,
                        EXTRACT(EPOCH FROM pg_catalog.clock_timestamp()
                                - pg_catalog.pg_last_xact_replay_timestamp())::float8",
                &[],
            )
            .await?;

        Some(Standby {
            received_lsn: row.get(0),
            replayed_lsn: row.get(1),
            replay_delay_seconds: row.get(2),
        })
    } else {
        None
    };

    Ok(Replication {
        wal_level: state.get(0),
        standby,
        senders: senders(client).await?,
        slots: slots(client).await?,
    })
}

async fn senders(client: &Client) -> Result<Vec<Sender>> {
    let sql = format!(
        "SELECT pid, usename, NULLIF(application_name, ''), pg_catalog.host(client_addr), state, sync_state,
                sent_lsn::text, replay_lsn::text,
                pg_catalog.pg_wal_lsn_diff({POSITION}, replay_lsn)::float8,
                EXTRACT(EPOCH FROM write_lag)::float8,
                EXTRACT(EPOCH FROM flush_lag)::float8,
                EXTRACT(EPOCH FROM replay_lag)::float8
           FROM pg_catalog.pg_stat_replication
          ORDER BY application_name, pid"
    );
    let rows = client.query(&sql, &[]).await?;

    Ok(rows
        .iter()
        .map(|row| Sender {
            pid: row.get(0),
            user: row.get(1),
            application: row.get(2),
            client: row.get(3),
            state: row.get(4),
            sync_state: row.get(5),
            sent_lsn: row.get(6),
            replayed_lsn: row.get(7),
            lag_bytes: row.get(8),
            write_lag_seconds: row.get(9),
            flush_lag_seconds: row.get(10),
            replay_lag_seconds: row.get(11),
        })
        .collect())
}

async fn slots(client: &Client) -> Result<Vec<Slot>> {
    let invalidation = if client.info().capabilities.slot_invalidation {
        "CASE WHEN NOT active THEN EXTRACT(EPOCH FROM inactive_since)::float8 END, invalidation_reason"
    } else {
        "NULL::float8, NULL::text"
    };
    let sql = format!(
        "SELECT slot_name, slot_type, plugin, database, temporary, active, active_pid, wal_status,
                pg_catalog.pg_wal_lsn_diff({POSITION}, restart_lsn)::float8,
                safe_wal_size, restart_lsn::text, confirmed_flush_lsn::text, {invalidation}
           FROM pg_catalog.pg_replication_slots
          ORDER BY slot_name"
    );
    let rows = client.query(&sql, &[]).await?;

    Ok(rows
        .iter()
        .map(|row| Slot {
            name: row.get(0),
            kind: row.get(1),
            plugin: row.get(2),
            database: row.get(3),
            temporary: row.get(4),
            active: row.get(5),
            active_pid: row.get(6),
            wal_status: row.get(7),
            retained_bytes: row.get(8),
            safe_bytes: row.get(9),
            restart_lsn: row.get(10),
            confirmed_lsn: row.get(11),
            inactive_since: row.get(12),
            invalidation_reason: row.get(13),
        })
        .collect())
}
