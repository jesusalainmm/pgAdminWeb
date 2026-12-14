//! Row-level security: whether a table filters the rows each role sees, and the policies that say how.

use serde::Serialize;

use crate::connect::Client;
use crate::design::{expression, run};
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_qualified};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Command {
    All,
    Select,
    Insert,
    Update,
    Delete,
}

impl Command {
    fn sql(self) -> &'static str {
        match self {
            Self::All => "ALL",
            Self::Select => "SELECT",
            Self::Insert => "INSERT",
            Self::Update => "UPDATE",
            Self::Delete => "DELETE",
        }
    }

    fn from_sql(word: &str) -> Self {
        match word {
            "SELECT" => Self::Select,
            "INSERT" => Self::Insert,
            "UPDATE" => Self::Update,
            "DELETE" => Self::Delete,
            _ => Self::All,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    pub name: String,
    /// A restrictive one narrows what the permissive ones let through.
    pub permissive: bool,
    pub command: Command,
    /// `public` stands for every role.
    pub roles: Vec<String>,
    /// Which existing rows are visible.
    pub using: Option<String>,
    /// Which new rows may be written.
    pub check: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowSecurity {
    pub enabled: bool,
    /// Applies the policies to the table's owner too.
    pub forced: bool,
    pub policies: Vec<Policy>,
}

pub async fn get(client: &Client, schema: &str, table: &str) -> Result<Option<RowSecurity>> {
    let Some(flags) = client
        .query_opt(
            "SELECT c.relrowsecurity, c.relforcerowsecurity
               FROM pg_catalog.pg_class c
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
              WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p')",
            &[&schema, &table],
        )
        .await?
    else {
        return Ok(None);
    };
    let policies = client
        .query(
            "SELECT p.policyname::text, p.permissive = 'PERMISSIVE', p.cmd, p.roles::text[], p.qual, p.with_check
               FROM pg_catalog.pg_policies p
              WHERE p.schemaname = $1 AND p.tablename = $2
              ORDER BY p.policyname",
            &[&schema, &table],
        )
        .await?;

    Ok(Some(RowSecurity {
        enabled: flags.get(0),
        forced: flags.get(1),
        policies: policies
            .iter()
            .map(|row| Policy {
                name: row.get(0),
                permissive: row.get(1),
                command: Command::from_sql(&row.get::<_, String>(2)),
                roles: row.get(3),
                using: row.get(4),
                check: row.get(5),
            })
            .collect(),
    }))
}

pub async fn set_security(client: &mut Client, schema: &str, table: &str, enabled: bool, forced: bool) -> Result<()> {
    let table = quote_qualified(schema, table)?;
    let enable = if enabled { "ENABLE" } else { "DISABLE" };
    let force = if forced { "FORCE" } else { "NO FORCE" };

    run(
        client,
        &[
            format!("ALTER TABLE {table} {enable} ROW LEVEL SECURITY"),
            format!("ALTER TABLE {table} {force} ROW LEVEL SECURITY"),
        ],
    )
    .await
}

/// What can be set of a policy when it is made or changed. The command and whether it is permissive are fixed once
/// it exists.
#[derive(Debug, Clone, Default)]
pub struct Rules {
    /// Empty stands for every role, as does `public`.
    pub roles: Vec<String>,
    pub using: Option<String>,
    pub check: Option<String>,
}

fn roles_sql(roles: &[String]) -> Result<String> {
    if roles.is_empty() || roles.iter().any(|role| role == "public") {
        return Ok("PUBLIC".to_owned());
    }

    let roles = roles.iter().map(|role| quote_ident(role)).collect::<Result<Vec<_>>>()?;

    Ok(roles.join(", "))
}

fn conditions_sql(rules: &Rules) -> Result<String> {
    let mut sql = String::new();

    if let Some(using) = &rules.using {
        sql.push_str(&format!(" USING {}", expression(using, "condition")?));
    }

    if let Some(check) = &rules.check {
        sql.push_str(&format!(" WITH CHECK {}", expression(check, "condition")?));
    }

    Ok(sql)
}

pub async fn create(
    client: &mut Client,
    schema: &str,
    table: &str,
    name: &str,
    permissive: bool,
    command: Command,
    rules: &Rules,
) -> Result<()> {
    // PostgreSQL would say as much, in words about syntax: an insert has no existing row to look at, and a select
    // or a delete writes none.
    if command == Command::Insert && rules.using.is_some() {
        return Err(Error::Invalid("an INSERT policy only takes WITH CHECK".to_owned()));
    }

    if matches!(command, Command::Select | Command::Delete) && rules.check.is_some() {
        return Err(Error::Invalid("a SELECT or DELETE policy only takes USING".to_owned()));
    }

    let statement = format!(
        "CREATE POLICY {} ON {} AS {} FOR {} TO {}{}",
        quote_ident(name)?,
        quote_qualified(schema, table)?,
        if permissive { "PERMISSIVE" } else { "RESTRICTIVE" },
        command.sql(),
        roles_sql(&rules.roles)?,
        conditions_sql(rules)?
    );

    run(client, &[statement]).await
}

/// Changes the roles and conditions of a policy, and its name if `new_name` differs. A condition left out stays.
pub async fn alter(
    client: &mut Client,
    schema: &str,
    table: &str,
    name: &str,
    new_name: &str,
    rules: &Rules,
) -> Result<()> {
    let table = quote_qualified(schema, table)?;
    let policy = quote_ident(name)?;
    let mut statements = vec![format!(
        "ALTER POLICY {policy} ON {table} TO {}{}",
        roles_sql(&rules.roles)?,
        conditions_sql(rules)?
    )];

    if new_name != name {
        statements.push(format!(
            "ALTER POLICY {policy} ON {table} RENAME TO {}",
            quote_ident(new_name)?
        ));
    }

    run(client, &statements).await
}

pub async fn remove(client: &mut Client, schema: &str, table: &str, name: &str) -> Result<()> {
    let statement = format!(
        "DROP POLICY {} ON {}",
        quote_ident(name)?,
        quote_qualified(schema, table)?
    );

    run(client, &[statement]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_roles_means_every_role() {
        assert_eq!(roles_sql(&[]).unwrap(), "PUBLIC");
        assert_eq!(roles_sql(&["public".into(), "app".into()]).unwrap(), "PUBLIC");
        assert_eq!(roles_sql(&["app".into(), "Web".into()]).unwrap(), "\"app\", \"Web\"");
    }
}
