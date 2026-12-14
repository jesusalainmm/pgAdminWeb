//! What the navigation tree and the level pages read from `pg_catalog`. Values are always parameters:
//! no identifier or user text is ever spliced into these statements.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::connect::Client;
use crate::error::Result;

/// The most objects one request may return, so a schema with thousands of tables is read in pages.
pub const MAX_PAGE: i64 = 500;

/// A kind of object a schema holds, as the tree groups them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Tables,
    Views,
    MaterializedViews,
    ForeignTables,
    Sequences,
    Functions,
    Procedures,
    Types,
    Domains,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Tables,
        Kind::Views,
        Kind::MaterializedViews,
        Kind::ForeignTables,
        Kind::Sequences,
        Kind::Functions,
        Kind::Procedures,
        Kind::Types,
        Kind::Domains,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Tables => "tables",
            Kind::Views => "views",
            Kind::MaterializedViews => "materialized-views",
            Kind::ForeignTables => "foreign-tables",
            Kind::Sequences => "sequences",
            Kind::Functions => "functions",
            Kind::Procedures => "procedures",
            Kind::Types => "types",
            Kind::Domains => "domains",
        }
    }

    /// Whether the objects of this kind are rows of `pg_class`, which are the ones with a page of their own.
    pub fn is_relation(self) -> bool {
        matches!(
            self,
            Kind::Tables | Kind::Views | Kind::MaterializedViews | Kind::ForeignTables | Kind::Sequences
        )
    }

    /// The kind a `pg_class.relkind` belongs to. Anything that isn't a view, materialized view, foreign table or
    /// sequence is a table, which covers plain and partitioned ones.
    pub(crate) fn from_relkind(code: &str) -> Self {
        match code {
            "v" => Kind::Views,
            "m" => Kind::MaterializedViews,
            "f" => Kind::ForeignTables,
            "S" => Kind::Sequences,
            _ => Kind::Tables,
        }
    }

    /// `relkind`, `prokind` or `typtype` values, depending on the kind.
    pub(crate) fn codes(self) -> &'static [&'static str] {
        match self {
            Kind::Tables => &["r", "p"],
            Kind::Views => &["v"],
            Kind::MaterializedViews => &["m"],
            Kind::ForeignTables => &["f"],
            Kind::Sequences => &["S"],
            Kind::Functions => &["f", "a", "w"],
            Kind::Procedures => &["p"],
            Kind::Types => &["e", "r", "m", "c"],
            Kind::Domains => &["d"],
        }
    }
}

impl FromStr for Kind {
    type Err = ();

    fn from_str(value: &str) -> std::result::Result<Self, ()> {
        Kind::ALL.into_iter().find(|kind| kind.as_str() == value).ok_or(())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaEntry {
    pub name: String,
    /// `pg_catalog` and `information_schema`: the tree lists them last.
    pub system: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KindCount {
    pub kind: Kind,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectEntry {
    pub name: String,
    /// The argument list of a function or procedure, which tells overloads apart.
    pub detail: Option<String>,
    /// The OID of a routine or a type, which is what its page is named by.
    pub id: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectPage {
    pub items: Vec<ObjectEntry>,
    /// How many objects match, not how many are in `items`.
    pub total: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationInfo {
    pub kind: Kind,
    pub owner: String,
    /// The planner's estimate: `None` until the first `ANALYZE` or `VACUUM`.
    pub estimated_rows: Option<i64>,
    pub comment: Option<String>,
}

const CONNECTABLE: &str =
    "d.datallowconn AND NOT d.datistemplate AND pg_catalog.has_database_privilege(d.oid, 'CONNECT')";

/// The databases a user can open, without templates.
pub async fn databases(client: &Client) -> Result<Vec<String>> {
    let sql = format!("SELECT d.datname::text FROM pg_catalog.pg_database d WHERE {CONNECTABLE} ORDER BY d.datname");

    Ok(client.query(&sql, &[]).await?.iter().map(|row| row.get(0)).collect())
}

pub async fn database_exists(client: &Client, name: &str) -> Result<bool> {
    let sql = format!("SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_database d WHERE d.datname = $1 AND {CONNECTABLE})");

    Ok(client.query_one(&sql, &[&name]).await?.get(0))
}

/// The schemas the login can use, with the system ones last.
pub async fn schemas(client: &Client) -> Result<Vec<SchemaEntry>> {
    let rows = client
        .query(
            "SELECT n.nspname::text, n.nspname IN ('pg_catalog', 'information_schema') AS system
               FROM pg_catalog.pg_namespace n
              WHERE n.nspname !~ '^pg_(toast|temp)'
                AND pg_catalog.has_schema_privilege(n.oid, 'USAGE')
              ORDER BY system, n.nspname",
            &[],
        )
        .await?;

    Ok(rows
        .iter()
        .map(|row| SchemaEntry {
            name: row.get(0),
            system: row.get(1),
        })
        .collect())
}

pub async fn schema_exists(client: &Client, name: &str) -> Result<bool> {
    let row = client
        .query_one(
            "SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_namespace n
                             WHERE n.nspname = $1
                               AND n.nspname !~ '^pg_(toast|temp)'
                               AND pg_catalog.has_schema_privilege(n.oid, 'USAGE'))",
            &[&name],
        )
        .await?;

    Ok(row.get(0))
}

/// How many objects of each kind a schema holds, in the tree's order.
pub async fn counts(client: &Client, schema: &str) -> Result<Vec<KindCount>> {
    let row = client
        .query_one(
            "WITH ns AS (SELECT oid FROM pg_catalog.pg_namespace WHERE nspname = $1),
                  rel AS (SELECT c.relkind::text AS code FROM pg_catalog.pg_class c WHERE c.relnamespace IN (SELECT oid FROM ns)),
                  fn  AS (SELECT p.prokind::text AS code FROM pg_catalog.pg_proc p WHERE p.pronamespace IN (SELECT oid FROM ns)),
                  ty  AS (SELECT t.typtype::text AS code
                            FROM pg_catalog.pg_type t
                           WHERE t.typnamespace IN (SELECT oid FROM ns)
                             AND (t.typtype <> 'c'
                                  OR EXISTS (SELECT 1 FROM pg_catalog.pg_class c WHERE c.oid = t.typrelid AND c.relkind = 'c')))
             SELECT (SELECT count(*) FROM rel WHERE code IN ('r', 'p')),
                    (SELECT count(*) FROM rel WHERE code = 'v'),
                    (SELECT count(*) FROM rel WHERE code = 'm'),
                    (SELECT count(*) FROM rel WHERE code = 'f'),
                    (SELECT count(*) FROM rel WHERE code = 'S'),
                    (SELECT count(*) FROM fn WHERE code IN ('f', 'a', 'w')),
                    (SELECT count(*) FROM fn WHERE code = 'p'),
                    (SELECT count(*) FROM ty WHERE code IN ('e', 'r', 'm', 'c')),
                    (SELECT count(*) FROM ty WHERE code = 'd')",
            &[&schema],
        )
        .await?;

    Ok(Kind::ALL
        .into_iter()
        .enumerate()
        .map(|(index, kind)| KindCount {
            kind,
            count: row.get(index),
        })
        .collect())
}

const RELATIONS: &str = "SELECT c.relname::text, NULL::text, count(*) OVER (), NULL::oid
       FROM pg_catalog.pg_class c
       JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
      WHERE n.nspname = $1 AND c.relkind::text = ANY($2) AND ($3::text IS NULL OR c.relname ILIKE $3)
      ORDER BY c.relname OFFSET $4 LIMIT $5";

const ROUTINES: &str =
    "SELECT p.proname::text, pg_catalog.pg_get_function_identity_arguments(p.oid), count(*) OVER (), p.oid
       FROM pg_catalog.pg_proc p
       JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace
      WHERE n.nspname = $1 AND p.prokind::text = ANY($2) AND ($3::text IS NULL OR p.proname ILIKE $3)
      ORDER BY p.proname, 2 OFFSET $4 LIMIT $5";

const TYPES: &str = "SELECT t.typname::text, NULL::text, count(*) OVER (), t.oid
       FROM pg_catalog.pg_type t
       JOIN pg_catalog.pg_namespace n ON n.oid = t.typnamespace
      WHERE n.nspname = $1 AND t.typtype::text = ANY($2) AND ($3::text IS NULL OR t.typname ILIKE $3)
        AND (t.typtype <> 'c' OR EXISTS (SELECT 1 FROM pg_catalog.pg_class c WHERE c.oid = t.typrelid AND c.relkind = 'c'))
      ORDER BY t.typname OFFSET $4 LIMIT $5";

/// One page of the objects of a kind, optionally only those whose name contains `filter`.
pub async fn objects(
    client: &Client,
    schema: &str,
    kind: Kind,
    filter: Option<&str>,
    offset: i64,
    limit: i64,
) -> Result<ObjectPage> {
    let sql = match kind {
        Kind::Tables | Kind::Views | Kind::MaterializedViews | Kind::ForeignTables | Kind::Sequences => RELATIONS,
        Kind::Functions | Kind::Procedures => ROUTINES,
        Kind::Types | Kind::Domains => TYPES,
    };
    let codes: Vec<&str> = kind.codes().to_vec();
    let pattern = filter.filter(|text| !text.is_empty()).map(contains_pattern);
    let rows = client
        .query(
            sql,
            &[&schema, &codes, &pattern, &offset.max(0), &limit.clamp(1, MAX_PAGE)],
        )
        .await?;

    Ok(ObjectPage {
        total: rows.first().map_or(0, |row| row.get(2)),
        items: rows
            .iter()
            .map(|row| ObjectEntry {
                name: row.get(0),
                detail: row.get(1),
                id: row.get(3),
            })
            .collect(),
    })
}

/// Facts about a table, view, materialized view, foreign table or sequence, or `None` if it doesn't exist.
pub async fn relation(client: &Client, schema: &str, name: &str) -> Result<Option<RelationInfo>> {
    let row = client
        .query_opt(
            "SELECT c.relkind::text,
                    pg_catalog.pg_get_userbyid(c.relowner)::text,
                    CASE WHEN c.reltuples < 0 THEN NULL ELSE c.reltuples::int8 END,
                    pg_catalog.obj_description(c.oid, 'pg_class')
               FROM pg_catalog.pg_class c
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
              WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p', 'v', 'm', 'f', 'S')",
            &[&schema, &name],
        )
        .await?;

    Ok(row.map(|row| {
        let code: String = row.get(0);

        RelationInfo {
            kind: Kind::from_relkind(&code),
            owner: row.get(1),
            estimated_rows: row.get(2),
            comment: row.get(3),
        }
    }))
}

/// `%text%` for `ILIKE`, with the characters that mean something to `LIKE` escaped.
pub(crate) fn contains_pattern(text: &str) -> String {
    let mut pattern = String::with_capacity(text.len() + 2);

    pattern.push('%');

    for character in text.chars() {
        if matches!(character, '\\' | '%' | '_') {
            pattern.push('\\');
        }

        pattern.push(character);
    }

    pattern.push('%');
    pattern
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filter_matches_text_not_patterns() {
        assert_eq!(contains_pattern("user"), "%user%");
        assert_eq!(contains_pattern("100%_off\\"), "%100\\%\\_off\\\\%");
    }

    #[test]
    fn kinds_round_trip_through_their_names() {
        for kind in Kind::ALL {
            assert_eq!(kind.as_str().parse::<Kind>(), Ok(kind));
            assert_eq!(serde_json::to_value(kind).unwrap(), kind.as_str());
        }

        assert!("nonsense".parse::<Kind>().is_err());
    }
}
