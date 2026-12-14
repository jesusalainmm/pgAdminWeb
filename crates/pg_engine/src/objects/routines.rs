//! Functions and procedures. One is named by its OID, since several may share a name.

use serde::Serialize;
use tokio_postgres::Row;

use super::{Changes, alter_statements, body};
use crate::catalog::{MAX_PAGE, contains_pattern};
use crate::connect::Client;
use crate::design::run;
use crate::error::{Error, Result};
use crate::quoting::quote_qualified;
use crate::sql::split;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RoutineKind {
    Function,
    Procedure,
    Aggregate,
    Window,
}

impl RoutineKind {
    fn from_code(code: &str) -> Self {
        match code {
            "p" => Self::Procedure,
            "a" => Self::Aggregate,
            "w" => Self::Window,
            _ => Self::Function,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutineSummary {
    pub oid: u32,
    pub schema: String,
    pub name: String,
    /// The identity arguments, which tell overloads apart.
    pub arguments: String,
    /// `None` for a procedure.
    pub returns: Option<String>,
    pub kind: RoutineKind,
    pub language: String,
    pub owner: String,
    /// The extension that installed it, which also owns its definition.
    pub extension: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutinePage {
    pub items: Vec<RoutineSummary>,
    /// How many match, not how many are in `items`.
    pub total: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Routine {
    #[serde(flatten)]
    pub summary: RoutineSummary,
    /// `CREATE OR REPLACE …`. An aggregate has none.
    pub definition: Option<String>,
    /// With the defaults and the output arguments.
    pub signature: String,
    /// `immutable`, `stable` or `volatile`.
    pub volatility: &'static str,
    /// Returns `NULL` without running when an argument is `NULL`.
    pub strict: bool,
    /// Runs with the rights of its owner rather than of the caller.
    pub security_definer: bool,
    /// `safe`, `restricted` or `unsafe`.
    pub parallel: &'static str,
    pub returns_set: bool,
    /// The `SET` clauses, such as `search_path=public`.
    pub settings: Vec<String>,
    pub comment: Option<String>,
}

const SUMMARY: &str = "
    p.oid,
    n.nspname::text,
    p.proname::text,
    pg_catalog.pg_get_function_identity_arguments(p.oid),
    pg_catalog.pg_get_function_result(p.oid),
    p.prokind::text,
    l.lanname::text,
    pg_catalog.pg_get_userbyid(p.proowner)::text,
    (SELECT e.extname::text
       FROM pg_catalog.pg_depend d
       JOIN pg_catalog.pg_extension e ON e.oid = d.refobjid
      WHERE d.classid = 'pg_catalog.pg_proc'::regclass AND d.objid = p.oid AND d.deptype = 'e'
        AND d.refclassid = 'pg_catalog.pg_extension'::regclass
      LIMIT 1)";

const FROM: &str = "
    FROM pg_catalog.pg_proc p
    JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace
    JOIN pg_catalog.pg_language l ON l.oid = p.prolang";

/// Without a schema, every one but the system's own.
const MATCHING: &str = "
    WHERE CASE WHEN $1::text IS NULL THEN n.nspname NOT IN ('pg_catalog', 'information_schema')
                                     ELSE n.nspname = $1 END
      AND pg_catalog.has_schema_privilege(n.oid, 'USAGE')
      AND ($2::text IS NULL OR p.proname ILIKE $2)";

fn summary(row: &Row) -> RoutineSummary {
    RoutineSummary {
        oid: row.get(0),
        schema: row.get(1),
        name: row.get(2),
        arguments: row.get(3),
        returns: row.get(4),
        kind: RoutineKind::from_code(&row.get::<_, String>(5)),
        language: row.get(6),
        owner: row.get(7),
        extension: row.get(8),
    }
}

/// One page of the functions and procedures of a schema, or of all of them, whose name contains `filter`.
pub async fn list(
    client: &Client,
    schema: Option<&str>,
    filter: Option<&str>,
    offset: i64,
    limit: i64,
) -> Result<RoutinePage> {
    let pattern = filter.filter(|text| !text.is_empty()).map(contains_pattern);
    let sql = format!("SELECT {SUMMARY} {FROM} {MATCHING} ORDER BY n.nspname, p.proname, 4 OFFSET $3 LIMIT $4");
    let count = format!("SELECT count(*) {FROM} {MATCHING}");
    let offset = offset.max(0);
    let limit = limit.clamp(1, MAX_PAGE);
    let rows = client.query(&sql, &[&schema, &pattern, &offset, &limit]).await?;
    let total = client.query_one(&count, &[&schema, &pattern]).await?;

    Ok(RoutinePage {
        items: rows.iter().map(summary).collect(),
        total: total.get(0),
    })
}

pub async fn get(client: &Client, oid: u32) -> Result<Option<Routine>> {
    let sql = format!(
        "SELECT {SUMMARY},
                CASE WHEN p.prokind <> 'a' THEN pg_catalog.pg_get_functiondef(p.oid) END,
                pg_catalog.pg_get_function_arguments(p.oid),
                p.provolatile::text, p.proisstrict, p.prosecdef, p.proparallel::text, p.proretset, p.proconfig,
                pg_catalog.obj_description(p.oid, 'pg_proc')
         {FROM} WHERE p.oid = $1"
    );

    Ok(client.query_opt(&sql, &[&oid]).await?.map(|row| Routine {
        summary: summary(&row),
        definition: row.get(9),
        signature: row.get(10),
        volatility: match row.get::<_, String>(11).as_str() {
            "i" => "immutable",
            "s" => "stable",
            _ => "volatile",
        },
        strict: row.get(12),
        security_definer: row.get(13),
        parallel: match row.get::<_, String>(14).as_str() {
            "s" => "safe",
            "r" => "restricted",
            _ => "unsafe",
        },
        returns_set: row.get(15),
        settings: row.get::<_, Option<Vec<String>>>(16).unwrap_or_default(),
        comment: row.get(17),
    }))
}

/// Whether the text starts the way a statement that writes a function or a procedure does.
fn writes_a_routine(definition: &str) -> bool {
    split(definition, false).first().is_some_and(|statement| {
        ["function", "procedure"].iter().any(|what| {
            statement.starts_with(&["create", what]) || statement.starts_with(&["create", "or", "replace", what])
        })
    })
}

/// Runs a `CREATE [OR REPLACE] FUNCTION|PROCEDURE` and says which routine it wrote. It takes nothing else: this is
/// for saving a definition, not for running whatever was pasted into it.
pub async fn save(client: &mut Client, definition: &str) -> Result<Option<u32>> {
    let definition = body(definition, "definition")?;

    if !writes_a_routine(definition) {
        return Err(Error::Invalid(
            "the definition must be a single CREATE FUNCTION or CREATE PROCEDURE".to_owned(),
        ));
    }

    let transaction = client.build_transaction().start().await?;

    transaction.batch_execute("SET LOCAL lock_timeout = '5s'").await?;
    transaction.execute(definition, &[]).await?;

    let written = transaction
        .query_opt(
            "SELECT p.oid FROM pg_catalog.pg_proc p WHERE p.xmin = pg_catalog.pg_current_xact_id()::xid LIMIT 1",
            &[],
        )
        .await?
        .map(|row| row.get(0));

    transaction.commit().await?;

    Ok(written)
}

/// How `ALTER ROUTINE` and `DROP ROUTINE` name one: by the types of its input arguments.
struct Named {
    schema: String,
    name: String,
    types: String,
}

impl Named {
    fn signature(&self, name: &str) -> Result<String> {
        Ok(format!("{}({})", quote_qualified(&self.schema, name)?, self.types))
    }
}

async fn named(client: &Client, oid: u32) -> Result<Named> {
    let row = client
        .query_opt(
            "SELECT n.nspname::text, p.proname::text, pg_catalog.oidvectortypes(p.proargtypes)
               FROM pg_catalog.pg_proc p
               JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace
              WHERE p.oid = $1",
            &[&oid],
        )
        .await?
        .ok_or_else(|| Error::Invalid("that routine no longer exists".to_owned()))?;

    Ok(Named {
        schema: row.get(0),
        name: row.get(1),
        types: row.get(2),
    })
}

/// Renames, moves, gives away and comments a routine, all in one transaction.
pub async fn alter(client: &mut Client, oid: u32, changes: &Changes) -> Result<()> {
    let routine = named(client, oid).await?;
    let statements = alter_statements("ROUTINE", &routine.signature(&routine.name)?, changes, |name| {
        routine.signature(name)
    })?;

    run(client, &statements).await
}

pub async fn remove(client: &mut Client, oid: u32, cascade: bool) -> Result<()> {
    let routine = named(client, oid).await?;
    let cascade = if cascade { " CASCADE" } else { "" };

    run(
        client,
        &[format!("DROP ROUTINE {}{cascade}", routine.signature(&routine.name)?)],
    )
    .await
}

/// A statement that calls the routine, for the person to fill in its arguments.
pub fn call(routine: &Routine) -> Result<String> {
    let name = quote_qualified(&routine.summary.schema, &routine.summary.name)?;
    let arguments = if routine.signature.is_empty() {
        String::new()
    } else {
        format!("-- Argumentos: {}\n", routine.signature.replace('\n', " "))
    };
    let statement = match routine.summary.kind {
        RoutineKind::Procedure => format!("CALL {name}();"),
        _ if routine.returns_set => format!("SELECT * FROM {name}();"),
        _ => format!("SELECT {name}();"),
    };

    Ok(format!("{arguments}{statement}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_statement_that_writes_a_routine_is_saved() {
        assert!(writes_a_routine(
            "CREATE FUNCTION f() RETURNS int LANGUAGE sql AS 'SELECT 1'"
        ));
        assert!(writes_a_routine(
            "-- note\ncreate or replace PROCEDURE p() LANGUAGE sql AS $$ $$"
        ));
        assert!(!writes_a_routine("DROP FUNCTION f()"));
        assert!(!writes_a_routine("CREATE TABLE t ()"));
        assert!(!writes_a_routine(
            "SELECT 1; CREATE FUNCTION f() RETURNS int LANGUAGE sql AS 'SELECT 1'"
        ));
        assert!(!writes_a_routine(
            "/* CREATE FUNCTION */ GRANT ALL ON SCHEMA s TO public"
        ));
    }
}
