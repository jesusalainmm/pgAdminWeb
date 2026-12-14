//! Data that lives elsewhere: foreign servers, who connects to them as whom, and the import of their tables.
//!
//! The options of a server or a user mapping hold passwords. Those go in but never come back out.

use serde::Serialize;

use crate::connect::Client;
use crate::design::run;
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_literal};

const MAX_OPTIONS: usize = 50;
const MAX_IMPORTED: usize = 500;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wrapper {
    pub name: String,
    /// A wrapper without a handler can't read anything.
    pub usable: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    pub name: String,
    /// `None` for one that holds a secret.
    pub value: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mapping {
    /// `public` stands for every role without a mapping of its own.
    pub user: String,
    pub options: Vec<Setting>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub name: String,
    pub wrapper: String,
    pub owner: String,
    pub comment: Option<String>,
    pub options: Vec<Setting>,
    pub mappings: Vec<Mapping>,
    /// How many foreign tables read from it.
    pub tables: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub wrappers: Vec<Wrapper>,
    pub servers: Vec<Server>,
}

fn secret(name: &str) -> bool {
    let name = name.to_lowercase();

    ["password", "passwd", "secret", "token", "key"]
        .iter()
        .any(|word| name.contains(word))
}

/// `name=value` entries of an `options` column, without the values of secrets.
fn settings(options: Option<Vec<String>>) -> Vec<Setting> {
    options
        .unwrap_or_default()
        .iter()
        .map(|option| {
            let (name, value) = option.split_once('=').unwrap_or((option, ""));

            Setting {
                name: name.to_owned(),
                value: (!secret(name)).then(|| value.to_owned()),
            }
        })
        .collect()
}

pub async fn overview(client: &Client) -> Result<Overview> {
    let (wrappers, servers, mappings) = tokio::try_join!(
        client.query(
            "SELECT w.fdwname::text, w.fdwhandler <> 0 FROM pg_catalog.pg_foreign_data_wrapper w ORDER BY w.fdwname",
            &[],
        ),
        client.query(
            "SELECT s.srvname::text, w.fdwname::text, pg_catalog.pg_get_userbyid(s.srvowner)::text,
                    pg_catalog.obj_description(s.oid, 'pg_foreign_server'), s.srvoptions,
                    (SELECT count(*) FROM pg_catalog.pg_foreign_table f WHERE f.ftserver = s.oid)
               FROM pg_catalog.pg_foreign_server s
               JOIN pg_catalog.pg_foreign_data_wrapper w ON w.oid = s.srvfdw
              ORDER BY s.srvname",
            &[],
        ),
        client.query(
            "SELECT m.srvname::text, CASE WHEN m.umuser = 0 THEN 'public' ELSE m.usename::text END, m.umoptions
               FROM pg_catalog.pg_user_mappings m
              ORDER BY 1, 2",
            &[],
        ),
    )?;

    Ok(Overview {
        wrappers: wrappers
            .iter()
            .map(|row| Wrapper {
                name: row.get(0),
                usable: row.get(1),
            })
            .collect(),
        servers: servers
            .iter()
            .map(|row| {
                let name: String = row.get(0);
                let mappings = mappings
                    .iter()
                    .filter(|mapping| mapping.get::<_, &str>(0) == name)
                    .map(|mapping| Mapping {
                        user: mapping.get(1),
                        options: settings(mapping.get(2)),
                    })
                    .collect();

                Server {
                    name,
                    wrapper: row.get(1),
                    owner: row.get(2),
                    comment: row.get(3),
                    options: settings(row.get(4)),
                    mappings,
                    tables: row.get(5),
                }
            })
            .collect(),
    })
}

/// ` OPTIONS (…)`, or nothing.
fn options_sql(options: &[(String, String)]) -> Result<String> {
    if options.is_empty() {
        return Ok(String::new());
    }

    if options.len() > MAX_OPTIONS {
        return Err(Error::Invalid("there are too many options".to_owned()));
    }

    let options = options
        .iter()
        .map(|(name, value)| Ok(format!("{} {}", quote_ident(name)?, quote_literal(value)?)))
        .collect::<Result<Vec<_>>>()?;

    Ok(format!(" OPTIONS ({})", options.join(", ")))
}

/// PostgreSQL could repeat in a message what it was given.
fn without_secrets(error: Error, options: &[(String, String)]) -> Error {
    let Error::Db(mut db) = error else {
        return error;
    };

    for (_, value) in options.iter().filter(|(name, _)| secret(name)) {
        db.redact(value);
    }

    Error::Db(db)
}

/// A role, or `PUBLIC` for `None`.
fn grantee(user: Option<&str>) -> Result<String> {
    match user {
        None | Some("public") => Ok("PUBLIC".to_owned()),
        Some(user) => quote_ident(user),
    }
}

pub async fn create_server(client: &mut Client, name: &str, wrapper: &str, options: &[(String, String)]) -> Result<()> {
    let statement = format!(
        "CREATE SERVER {} FOREIGN DATA WRAPPER {}{}",
        quote_ident(name)?,
        quote_ident(wrapper)?,
        options_sql(options)?
    );

    run(client, &[statement])
        .await
        .map_err(|error| without_secrets(error, options))
}

pub async fn drop_server(client: &mut Client, name: &str, cascade: bool) -> Result<()> {
    let cascade = if cascade { " CASCADE" } else { "" };

    run(client, &[format!("DROP SERVER {}{cascade}", quote_ident(name)?)]).await
}

pub async fn create_mapping(
    client: &mut Client,
    server: &str,
    user: Option<&str>,
    options: &[(String, String)],
) -> Result<()> {
    let statement = format!(
        "CREATE USER MAPPING FOR {} SERVER {}{}",
        grantee(user)?,
        quote_ident(server)?,
        options_sql(options)?
    );

    run(client, &[statement])
        .await
        .map_err(|error| without_secrets(error, options))
}

pub async fn drop_mapping(client: &mut Client, server: &str, user: Option<&str>) -> Result<()> {
    let statement = format!(
        "DROP USER MAPPING FOR {} SERVER {}",
        grantee(user)?,
        quote_ident(server)?
    );

    run(client, &[statement]).await
}

/// Creates in `local` a foreign table for each table of the `remote` schema of the server, or only for `only`.
pub async fn import_schema(
    client: &mut Client,
    server: &str,
    remote: &str,
    local: &str,
    only: &[String],
) -> Result<()> {
    if only.len() > MAX_IMPORTED {
        return Err(Error::Invalid("there are too many tables".to_owned()));
    }

    let limit = if only.is_empty() {
        String::new()
    } else {
        let tables = only
            .iter()
            .map(|table| quote_ident(table))
            .collect::<Result<Vec<_>>>()?;

        format!(" LIMIT TO ({})", tables.join(", "))
    };
    let statement = format!(
        "IMPORT FOREIGN SCHEMA {}{limit} FROM SERVER {} INTO {}",
        quote_ident(remote)?,
        quote_ident(server)?,
        quote_ident(local)?
    );

    run(client, &[statement]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_never_read_back() {
        let read = settings(Some(vec![
            "host=db".into(),
            "password=hunter2".into(),
            "sslkey=/k".into(),
            "Access_Token=t".into(),
        ]));

        assert_eq!(read[0].value.as_deref(), Some("db"));
        assert!(read[1..].iter().all(|setting| setting.value.is_none()));
    }

    #[test]
    fn options_are_quoted_and_public_is_a_keyword() {
        assert_eq!(options_sql(&[]).unwrap(), "");
        assert_eq!(
            options_sql(&[("host".into(), "a'b".into())]).unwrap(),
            " OPTIONS (\"host\" 'a''b')"
        );
        assert_eq!(grantee(None).unwrap(), "PUBLIC");
        assert_eq!(grantee(Some("public")).unwrap(), "PUBLIC");
        assert_eq!(grantee(Some("App")).unwrap(), "\"App\"");
    }
}
