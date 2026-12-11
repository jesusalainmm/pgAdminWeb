use serde::Serialize;

use crate::connect::Client;
use crate::error::Result;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TablespaceEntry {
    pub name: String,
    pub owner: String,
    /// Empty for `pg_default` and `pg_global`, which live inside the data directory.
    pub location: String,
    /// `None` when this login may not measure it.
    pub size: Option<i64>,
    pub options: Vec<String>,
    pub comment: Option<String>,
}

pub async fn list(client: &Client) -> Result<Vec<TablespaceEntry>> {
    let rows = client
        .query(
            "SELECT t.spcname::text,
                    pg_catalog.pg_get_userbyid(t.spcowner)::text,
                    pg_catalog.pg_tablespace_location(t.oid),
                    CASE WHEN pg_catalog.has_tablespace_privilege(t.oid, 'CREATE')
                           OR pg_catalog.pg_has_role(session_user, 'pg_read_all_stats', 'USAGE')
                         THEN pg_catalog.pg_tablespace_size(t.oid) END,
                    COALESCE(t.spcoptions, '{}'::text[]),
                    pg_catalog.shobj_description(t.oid, 'pg_tablespace')
               FROM pg_catalog.pg_tablespace t
              ORDER BY t.spcname",
            &[],
        )
        .await?;

    Ok(rows
        .iter()
        .map(|row| TablespaceEntry {
            name: row.get(0),
            owner: row.get(1),
            location: row.get(2),
            size: row.get(3),
            options: row.get(4),
            comment: row.get(5),
        })
        .collect())
}
