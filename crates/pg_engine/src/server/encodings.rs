use serde::Serialize;

use crate::catalog::{MAX_PAGE, contains_pattern};
use crate::connect::Client;
use crate::error::Result;

/// Encodings a client can use but a database can't be created in.
const CLIENT_ONLY: [&str; 7] = ["BIG5", "GBK", "GB18030", "JOHAB", "SJIS", "SHIFT_JIS_2004", "UHC"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EncodingEntry {
    pub name: String,
    /// Whether a database can be created with it, or it is only for clients.
    pub server: bool,
    /// How many databases use it.
    pub databases: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollationEntry {
    pub name: String,
    pub schema: String,
    /// `libc`, `icu`, `builtin` or `default`.
    pub provider: String,
    /// `None` when it works with any encoding.
    pub encoding: Option<String>,
    pub collate: Option<String>,
    pub ctype: Option<String>,
    pub locale: Option<String>,
    pub deterministic: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollationPage {
    pub items: Vec<CollationEntry>,
    /// How many collations match, not how many are in `items`.
    pub total: i64,
}

/// Every encoding the server knows, with how many databases use each.
pub async fn list(client: &Client) -> Result<Vec<EncodingEntry>> {
    let rows = client
        .query(
            "SELECT e.name,
                    COALESCE((SELECT count(*) FROM pg_catalog.pg_database d
                               WHERE pg_catalog.pg_encoding_to_char(d.encoding) = e.name), 0)
               FROM (SELECT pg_catalog.pg_encoding_to_char(i)::text AS name
                       FROM pg_catalog.generate_series(0, 63) AS i) e
              WHERE e.name <> ''
              ORDER BY e.name",
            &[],
        )
        .await?;

    Ok(rows
        .iter()
        .map(|row| {
            let name: String = row.get(0);

            EncodingEntry {
                server: !CLIENT_ONLY.contains(&name.as_str()),
                name,
                databases: row.get(1),
            }
        })
        .collect())
}

/// The encodings a new database can use.
pub async fn server_encodings(client: &Client) -> Result<Vec<String>> {
    Ok(list(client)
        .await?
        .into_iter()
        .filter(|encoding| encoding.server)
        .map(|encoding| encoding.name)
        .collect())
}

/// One page of the collations, optionally only those whose name contains `filter`.
pub async fn collations(client: &Client, filter: Option<&str>, offset: i64, limit: i64) -> Result<CollationPage> {
    let pattern = filter.filter(|text| !text.is_empty()).map(contains_pattern);
    let rows = client
        .query(
            "SELECT c.collname::text,
                    n.nspname::text,
                    CASE c.collprovider WHEN 'c' THEN 'libc' WHEN 'i' THEN 'icu' WHEN 'b' THEN 'builtin' ELSE 'default' END,
                    CASE WHEN c.collencoding = -1 THEN NULL ELSE pg_catalog.pg_encoding_to_char(c.collencoding)::text END,
                    c.collcollate::text,
                    c.collctype::text,
                    c.colllocale::text,
                    c.collisdeterministic,
                    count(*) OVER ()
               FROM pg_catalog.pg_collation c
               JOIN pg_catalog.pg_namespace n ON n.oid = c.collnamespace
              WHERE $1::text IS NULL OR c.collname ILIKE $1 ESCAPE '\\'
              ORDER BY c.collname, c.oid
              LIMIT $2 OFFSET $3",
            &[&pattern, &limit.clamp(1, MAX_PAGE), &offset.max(0)],
        )
        .await?;

    Ok(CollationPage {
        total: rows.first().map_or(0, |row| row.get(8)),
        items: rows
            .iter()
            .map(|row| CollationEntry {
                name: row.get(0),
                schema: row.get(1),
                provider: row.get(2),
                encoding: row.get(3),
                collate: row.get(4),
                ctype: row.get(5),
                locale: row.get(6),
                deterministic: row.get(7),
            })
            .collect(),
    })
}
