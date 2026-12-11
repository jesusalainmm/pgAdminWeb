use std::collections::HashMap;

use serde::Serialize;

use crate::connect::Client;
use crate::error::{DbError, Error, Result};
use crate::quoting::{quote_ident, quote_literal};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    pub name: String,
    /// The value in force, in the unit `unit` names (`pg_settings.setting`).
    pub value: Option<String>,
    pub unit: Option<String>,
    pub category: String,
    pub description: String,
    pub details: Option<String>,
    /// When a change takes effect: `internal`, `postmaster`, `sighup`, `superuser-backend`, `backend`, `superuser` or `user`.
    pub context: String,
    /// `bool`, `enum`, `integer`, `real` or `string`.
    pub kind: String,
    pub source: String,
    pub min: Option<String>,
    pub max: Option<String>,
    pub options: Option<Vec<String>>,
    pub boot_value: Option<String>,
    pub reset_value: Option<String>,
    /// Changed in the configuration, but waiting for a restart.
    pub pending_restart: bool,
    pub file: Option<String>,
    pub line: Option<i32>,
    /// What `postgresql.auto.conf` says, if `ALTER SYSTEM` has set it.
    pub auto_value: Option<String>,
}

const LIST_SQL: &str = "
    SELECT name, setting, unit, category, short_desc, extra_desc, context, vartype, source,
           min_val, max_val, enumvals, boot_val, reset_val, pending_restart, sourcefile, sourceline
      FROM pg_catalog.pg_settings
     ORDER BY category, name";

const AUTO_CONF_SQL: &str = "
    SELECT DISTINCT ON (name) name, setting
      FROM pg_catalog.pg_file_settings
     WHERE sourcefile LIKE '%postgresql.auto.conf'
     ORDER BY name, seqno DESC";

/// Every parameter. What `ALTER SYSTEM` wrote is read from `pg_file_settings`, which only some logins may see.
pub async fn list(client: &Client) -> Result<Vec<Setting>> {
    let rows = client.query(LIST_SQL, &[]).await?;
    let auto: HashMap<String, Option<String>> = match client.query(AUTO_CONF_SQL, &[]).await.map_err(Error::from) {
        Ok(rows) => rows.iter().map(|row| (row.get(0), row.get(1))).collect(),
        Err(Error::Db(DbError { code, .. })) if code == "42501" => HashMap::new(),
        Err(error) => return Err(error),
    };

    Ok(rows
        .iter()
        .map(|row| {
            let name: String = row.get(0);

            Setting {
                auto_value: auto.get(&name).cloned().flatten(),
                name,
                value: row.get(1),
                unit: row.get(2),
                category: row.get(3),
                description: row.get(4),
                details: row.get(5),
                context: row.get(6),
                kind: row.get(7),
                source: row.get(8),
                min: row.get(9),
                max: row.get(10),
                options: row.get(11),
                boot_value: row.get(12),
                reset_value: row.get(13),
                pending_restart: row.get(14),
                file: row.get(15),
                line: row.get(16),
            }
        })
        .collect())
}

/// Parameters whose value is a list of names. `ALTER SYSTEM` quotes a single literal as one identifier,
/// so `'a,b'` would be stored as `"a,b"`; each element has to be its own literal.
const NAME_LISTS: [&str; 6] = [
    "search_path",
    "temp_tablespaces",
    "shared_preload_libraries",
    "session_preload_libraries",
    "local_preload_libraries",
    "unix_socket_directories",
];

/// Splits `"$user", public` at the commas outside quotes, and takes the quotes off each element.
fn split_list(value: &str) -> Vec<String> {
    let mut elements = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut characters = value.chars().peekable();

    while let Some(character) = characters.next() {
        match character {
            '"' if quoted && characters.peek() == Some(&'"') => {
                current.push('"');
                characters.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => elements.push(std::mem::take(&mut current)),
            other => current.push(other),
        }
    }

    elements.push(current);

    elements
        .into_iter()
        .map(|element| element.trim().to_owned())
        .filter(|element| !element.is_empty())
        .collect()
}

/// `a.b` is two identifiers to the grammar, not one with a dot in it.
fn parameter(name: &str) -> Result<String> {
    Ok(name.split('.').map(quote_ident).collect::<Result<Vec<_>>>()?.join("."))
}

fn value_sql(name: &str, value: &str) -> Result<String> {
    if NAME_LISTS.contains(&name) {
        let elements = split_list(value);

        if elements.len() > 1 {
            return Ok(elements
                .iter()
                .map(|element| quote_literal(element))
                .collect::<Result<Vec<_>>>()?
                .join(", "));
        }
    }

    quote_literal(value.trim())
}

/// The parameter's name as the grammar wants it, and when a change to it takes effect.
async fn checked_name(client: &Client, name: &str) -> Result<(String, String)> {
    let row = client
        .query_opt("SELECT context FROM pg_catalog.pg_settings WHERE name = $1", &[&name])
        .await?
        .ok_or_else(|| Error::Invalid(format!("`{name}` is not a configuration parameter")))?;
    let context: String = row.get(0);

    if context == "internal" {
        return Err(Error::Invalid(format!("`{name}` is fixed when the server is built")));
    }

    Ok((parameter(name)?, context))
}

/// `ALTER SYSTEM SET`: writes `postgresql.auto.conf`. Nothing changes until the configuration is reloaded
/// (or, for the parameters that say so, the server restarted). Returns the parameter's context, which tells which.
pub async fn set_system(client: &Client, name: &str, value: &str) -> Result<String> {
    let (target, context) = checked_name(client, name).await?;

    client
        .batch_execute(&format!("ALTER SYSTEM SET {target} = {}", value_sql(name, value)?))
        .await?;

    Ok(context)
}

/// `ALTER SYSTEM RESET`: removes the line from `postgresql.auto.conf`.
pub async fn reset_system(client: &Client, name: &str) -> Result<String> {
    let (target, context) = checked_name(client, name).await?;

    client.batch_execute(&format!("ALTER SYSTEM RESET {target}")).await?;

    Ok(context)
}

/// `pg_reload_conf()`: signals the server to read its configuration again.
pub async fn reload(client: &Client) -> Result<bool> {
    Ok(client
        .query_one("SELECT pg_catalog.pg_reload_conf()", &[])
        .await?
        .get(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_split_at_commas_outside_quotes() {
        assert_eq!(split_list("a, b ,c"), ["a", "b", "c"]);
        assert_eq!(split_list("\"$user\", public"), ["$user", "public"]);
        assert_eq!(split_list("\"a,b\", c"), ["a,b", "c"]);
        assert_eq!(split_list("\"say \"\"hi\"\"\""), ["say \"hi\""]);
        assert!(split_list("").is_empty());
        assert_eq!(split_list("one"), ["one"]);
    }

    #[test]
    fn a_name_list_becomes_one_literal_per_element() {
        assert_eq!(
            value_sql("search_path", "\"$user\", public").unwrap(),
            "'$user', 'public'"
        );
        assert_eq!(
            value_sql("shared_preload_libraries", "pg_stat_statements,auto_explain").unwrap(),
            "'pg_stat_statements', 'auto_explain'"
        );
    }

    #[test]
    fn other_values_stay_one_literal() {
        assert_eq!(value_sql("work_mem", " 64MB ").unwrap(), "'64MB'");
        assert_eq!(value_sql("log_line_prefix", "%m [%p], x").unwrap(), "'%m [%p], x'");
        assert_eq!(value_sql("shared_preload_libraries", "").unwrap(), "''");
        assert_eq!(value_sql("search_path", "public").unwrap(), "'public'");
        assert_eq!(value_sql("application_name", "it's").unwrap(), "'it''s'");
    }

    #[test]
    fn parameter_names_are_quoted_part_by_part() {
        assert_eq!(parameter("work_mem").unwrap(), "\"work_mem\"");
        assert_eq!(
            parameter("pg_stat_statements.max").unwrap(),
            "\"pg_stat_statements\".\"max\""
        );
        assert!(parameter("a..b").is_err());
    }
}
