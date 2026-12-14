//! Logical replication: what a database publishes and what it subscribes to.
//!
//! A subscription keeps the password of the server it reads from. It goes in but never comes back out: what is
//! shown of a connection string is rebuilt from the parts known to be harmless.

use serde::Serialize;

use crate::connect::Client;
use crate::design::{run, run_alone};
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_literal, quote_qualified};
use crate::secret::Secret;

/// The most tables or schemas one publication is given at once.
const MAX_MEMBERS: usize = 1000;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TableName {
    pub schema: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Publication {
    pub name: String,
    pub owner: String,
    pub all_tables: bool,
    pub tables: Vec<TableName>,
    /// Whole schemas, whose tables are published as they appear.
    pub schemas: Vec<String>,
    pub insert: bool,
    pub update: bool,
    pub delete: bool,
    pub truncate: bool,
    /// Changes of a partitioned table are published as its own, not as the partition's.
    pub via_root: bool,
}

pub async fn publications(client: &Client) -> Result<Vec<Publication>> {
    let rows = client
        .query(
            "SELECT p.pubname::text, pg_catalog.pg_get_userbyid(p.pubowner)::text, p.puballtables,
                    ARRAY(SELECT n.nspname::text
                            FROM pg_catalog.pg_publication_rel r
                            JOIN pg_catalog.pg_class c ON c.oid = r.prrelid
                            JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
                           WHERE r.prpubid = p.oid
                           ORDER BY n.nspname, c.relname),
                    ARRAY(SELECT c.relname::text
                            FROM pg_catalog.pg_publication_rel r
                            JOIN pg_catalog.pg_class c ON c.oid = r.prrelid
                            JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
                           WHERE r.prpubid = p.oid
                           ORDER BY n.nspname, c.relname),
                    ARRAY(SELECT n.nspname::text
                            FROM pg_catalog.pg_publication_namespace pn
                            JOIN pg_catalog.pg_namespace n ON n.oid = pn.pnnspid
                           WHERE pn.pnpubid = p.oid
                           ORDER BY n.nspname),
                    p.pubinsert, p.pubupdate, p.pubdelete, p.pubtruncate, p.pubviaroot
               FROM pg_catalog.pg_publication p
              ORDER BY p.pubname",
            &[],
        )
        .await?;

    Ok(rows
        .iter()
        .map(|row| {
            let schemas: Vec<String> = row.get(3);
            let names: Vec<String> = row.get(4);

            Publication {
                name: row.get(0),
                owner: row.get(1),
                all_tables: row.get(2),
                tables: schemas
                    .into_iter()
                    .zip(names)
                    .map(|(schema, name)| TableName { schema, name })
                    .collect(),
                schemas: row.get(5),
                insert: row.get(6),
                update: row.get(7),
                delete: row.get(8),
                truncate: row.get(9),
                via_root: row.get(10),
            }
        })
        .collect())
}

/// The tables a publication can be given: permanent ones of the database's own schemas. Partitions are left to the
/// table they belong to.
pub async fn publishable(client: &Client) -> Result<Vec<TableName>> {
    let rows = client
        .query(
            "SELECT n.nspname::text, c.relname::text
               FROM pg_catalog.pg_class c
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
              WHERE c.relkind IN ('r', 'p') AND c.relpersistence = 'p' AND NOT c.relispartition
                AND n.nspname !~ '^pg_' AND n.nspname <> 'information_schema'
              ORDER BY n.nspname, c.relname
              LIMIT 2000",
            &[],
        )
        .await?;

    Ok(rows
        .iter()
        .map(|row| TableName {
            schema: row.get(0),
            name: row.get(1),
        })
        .collect())
}

/// What a publication publishes.
#[derive(Debug, Clone, Default)]
pub struct Members {
    pub tables: Vec<TableName>,
    pub schemas: Vec<String>,
}

impl Members {
    fn is_empty(&self) -> bool {
        self.tables.is_empty() && self.schemas.is_empty()
    }

    /// `TABLE "s"."t", TABLES IN SCHEMA "s"`, or nothing.
    fn sql(&self) -> Result<String> {
        if self.tables.len() + self.schemas.len() > MAX_MEMBERS {
            return Err(Error::Invalid("there are too many tables".to_owned()));
        }

        let mut parts = Vec::new();

        if !self.tables.is_empty() {
            let tables = self
                .tables
                .iter()
                .map(|table| quote_qualified(&table.schema, &table.name))
                .collect::<Result<Vec<_>>>()?;

            parts.push(format!("TABLE {}", tables.join(", ")));
        }

        if !self.schemas.is_empty() {
            let schemas = self
                .schemas
                .iter()
                .map(|schema| quote_ident(schema))
                .collect::<Result<Vec<_>>>()?;

            parts.push(format!("TABLES IN SCHEMA {}", schemas.join(", ")));
        }

        Ok(parts.join(", "))
    }
}

/// Which changes are sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operations {
    pub insert: bool,
    pub update: bool,
    pub delete: bool,
    pub truncate: bool,
    pub via_root: bool,
}

impl Operations {
    fn parameters(self) -> Result<String> {
        let publish: Vec<&str> = [
            (self.insert, "insert"),
            (self.update, "update"),
            (self.delete, "delete"),
            (self.truncate, "truncate"),
        ]
        .into_iter()
        .filter_map(|(on, word)| on.then_some(word))
        .collect();

        if publish.is_empty() {
            return Err(Error::Invalid("choose what to publish".to_owned()));
        }

        Ok(format!(
            "publish = '{}', publish_via_partition_root = {}",
            publish.join(", "),
            self.via_root
        ))
    }
}

pub async fn create_publication(
    client: &mut Client,
    name: &str,
    all_tables: bool,
    members: &Members,
    operations: Operations,
) -> Result<()> {
    let target = if all_tables {
        " FOR ALL TABLES".to_owned()
    } else if members.is_empty() {
        String::new()
    } else {
        format!(" FOR {}", members.sql()?)
    };
    let statement = format!(
        "CREATE PUBLICATION {}{target} WITH ({})",
        quote_ident(name)?,
        operations.parameters()?
    );

    run(client, &[statement]).await
}

/// Changes what a publication sends and, unless it covers every table, which tables and schemas.
pub async fn alter_publication(
    client: &mut Client,
    name: &str,
    members: &Members,
    operations: Operations,
) -> Result<()> {
    let current = publications(client)
        .await?
        .into_iter()
        .find(|publication| publication.name == name)
        .ok_or_else(|| Error::Invalid("that publication no longer exists".to_owned()))?;
    let publication = quote_ident(name)?;
    let mut statements = vec![format!(
        "ALTER PUBLICATION {publication} SET ({})",
        operations.parameters()?
    )];

    if !current.all_tables {
        if members.is_empty() {
            // `SET` needs something to set: emptying it is dropping what it has, one kind at a time.
            let has_tables = Members {
                tables: current.tables,
                schemas: Vec::new(),
            };
            let has_schemas = Members {
                tables: Vec::new(),
                schemas: current.schemas,
            };

            for has in [has_tables, has_schemas] {
                if !has.is_empty() {
                    statements.push(format!("ALTER PUBLICATION {publication} DROP {}", has.sql()?));
                }
            }
        } else {
            statements.push(format!("ALTER PUBLICATION {publication} SET {}", members.sql()?));
        }
    }

    run(client, &statements).await
}

pub async fn drop_publication(client: &mut Client, name: &str) -> Result<()> {
    run(client, &[format!("DROP PUBLICATION {}", quote_ident(name)?)]).await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub name: String,
    pub owner: String,
    pub enabled: bool,
    pub publications: Vec<String>,
    pub slot_name: Option<String>,
    /// Host, port, database, user and TLS mode. `None` when the login may not read it (only superusers may).
    pub connection: Option<String>,
}

/// The pairs of a `keyword=value` connection string, as libpq reads it. A URI has none.
fn pairs(text: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    let mut characters = text.chars().peekable();

    if text.starts_with("postgres://") || text.starts_with("postgresql://") {
        return pairs;
    }

    loop {
        while characters.next_if(|c| c.is_whitespace()).is_some() {}

        let mut key = String::new();

        while let Some(character) = characters.next_if(|&c| c != '=' && !c.is_whitespace()) {
            key.push(character);
        }

        while characters.next_if(|c| c.is_whitespace()).is_some() {}

        if key.is_empty() || characters.next_if_eq(&'=').is_none() {
            return pairs;
        }

        while characters.next_if(|c| c.is_whitespace()).is_some() {}

        let quoted = characters.next_if_eq(&'\'').is_some();
        let mut value = String::new();

        while let Some(&character) = characters.peek() {
            if (quoted && character == '\'') || (!quoted && character.is_whitespace()) {
                break;
            }

            characters.next();

            if character == '\\' {
                value.extend(characters.next());
            } else {
                value.push(character);
            }
        }

        if quoted {
            characters.next();
        }

        pairs.push((key, value));
    }
}

/// What of a connection string can be shown: only the settings that name a place, never a secret.
fn shown(connection: &str) -> String {
    let parts: Vec<String> = pairs(connection)
        .into_iter()
        .filter(|(key, _)| {
            matches!(
                key.as_str(),
                "host" | "hostaddr" | "port" | "dbname" | "user" | "sslmode"
            )
        })
        .map(|(key, value)| format!("{key}={value}"))
        .collect();

    if parts.is_empty() {
        "(oculta)".to_owned()
    } else {
        parts.join(" ")
    }
}

/// The subscriptions of the database the client is on.
pub async fn subscriptions(client: &Client) -> Result<Vec<Subscription>> {
    // Asking for a column without the privilege fails even where a `CASE` would never read it.
    let readable: bool = client
        .query_one(
            "SELECT pg_catalog.has_column_privilege('pg_catalog.pg_subscription', 'subconninfo', 'SELECT')",
            &[],
        )
        .await?
        .get(0);
    let connection = if readable { "s.subconninfo" } else { "NULL::text" };
    let sql = format!(
        "SELECT s.subname::text, pg_catalog.pg_get_userbyid(s.subowner)::text, s.subenabled,
                s.subpublications::text[], s.subslotname::text, {connection}
           FROM pg_catalog.pg_subscription s
          WHERE s.subdbid = (SELECT d.oid FROM pg_catalog.pg_database d WHERE d.datname = pg_catalog.current_database())
          ORDER BY s.subname"
    );

    Ok(client
        .query(&sql, &[])
        .await?
        .iter()
        .map(|row| Subscription {
            name: row.get(0),
            owner: row.get(1),
            enabled: row.get(2),
            publications: row.get(3),
            slot_name: row.get(4),
            connection: row.get::<_, Option<String>>(5).map(|text| shown(&text)),
        })
        .collect())
}

/// The server a subscription reads from. The connection is made by PostgreSQL, not by this program.
#[derive(Debug, Clone)]
pub struct Remote {
    pub host: String,
    pub port: u16,
    pub dbname: String,
    pub user: String,
    pub password: Secret,
    /// `disable`, `allow`, `prefer`, `require`, `verify-ca` or `verify-full`.
    pub ssl_mode: String,
}

fn connection_string(remote: &Remote) -> Result<String> {
    if !matches!(
        remote.ssl_mode.as_str(),
        "disable" | "allow" | "prefer" | "require" | "verify-ca" | "verify-full"
    ) {
        return Err(Error::Invalid("that TLS mode doesn't exist".to_owned()));
    }

    let quoted = |value: &str| format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"));
    let mut parts = vec![
        format!("host={}", quoted(&remote.host)),
        format!("port={}", remote.port),
        format!("dbname={}", quoted(&remote.dbname)),
        format!("user={}", quoted(&remote.user)),
        format!("sslmode={}", remote.ssl_mode),
        // An address that answers nothing would otherwise hold the statement for as long as the system waits.
        "connect_timeout=10".to_owned(),
    ];

    if !remote.password.expose().is_empty() {
        parts.push(format!("password={}", quoted(remote.password.expose())));
    }

    Ok(parts.join(" "))
}

#[derive(Debug, Clone)]
pub struct NewSubscription {
    pub name: String,
    pub remote: Remote,
    pub publications: Vec<String>,
    /// Without it nothing is contacted: no slot is made, no rows are copied and it starts disabled.
    pub connect: bool,
    pub copy_data: bool,
    pub enabled: bool,
}

/// PostgreSQL could repeat in a message what it was given.
fn without(mut error: Error, password: &Secret) -> Error {
    if let Error::Db(db) = &mut error {
        db.redact(password.expose());
    }

    error
}

pub async fn create_subscription(client: &Client, new: &NewSubscription) -> Result<()> {
    if new.publications.is_empty() || new.publications.len() > MAX_MEMBERS {
        return Err(Error::Invalid("name the publications to subscribe to".to_owned()));
    }

    let publications = new
        .publications
        .iter()
        .map(|publication| quote_ident(publication))
        .collect::<Result<Vec<_>>>()?;
    let options = if new.connect {
        format!("copy_data = {}, enabled = {}", new.copy_data, new.enabled)
    } else {
        "connect = false".to_owned()
    };
    let statement = format!(
        "CREATE SUBSCRIPTION {} CONNECTION {} PUBLICATION {} WITH ({options})",
        quote_ident(&new.name)?,
        quote_literal(&connection_string(&new.remote)?)?,
        publications.join(", ")
    );

    // Making the slot on the other server can't be undone by a rollback, so it can't run inside a transaction.
    run_alone(client, &statement)
        .await
        .map_err(|error| without(error, &new.remote.password))
}

pub async fn set_enabled(client: &mut Client, name: &str, enabled: bool) -> Result<()> {
    let action = if enabled { "ENABLE" } else { "DISABLE" };

    run(client, &[format!("ALTER SUBSCRIPTION {} {action}", quote_ident(name)?)]).await
}

/// Takes in the tables added to the publications since. It asks the other server.
pub async fn refresh(client: &Client, name: &str) -> Result<()> {
    let statement = format!("ALTER SUBSCRIPTION {} REFRESH PUBLICATION", quote_ident(name)?);

    run_alone(client, &statement).await
}

/// Drops a subscription. Dropping it also removes its slot on the other server, unless `keep_slot` leaves that
/// server alone, which is the only way out when it can't be reached.
pub async fn drop_subscription(client: &mut Client, name: &str, keep_slot: bool) -> Result<()> {
    let name = quote_ident(name)?;
    let drop = format!("DROP SUBSCRIPTION {name}");

    if keep_slot {
        run(
            client,
            &[
                format!("ALTER SUBSCRIPTION {name} DISABLE"),
                format!("ALTER SUBSCRIPTION {name} SET (slot_name = NONE)"),
                drop,
            ],
        )
        .await
    } else {
        run_alone(client, &drop).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(password: &str) -> Remote {
        Remote {
            host: "db.example".into(),
            port: 5432,
            dbname: "my db".into(),
            user: "o'neil".into(),
            password: Secret::new(password),
            ssl_mode: "require".into(),
        }
    }

    #[test]
    fn a_connection_string_quotes_every_value_and_is_read_back_without_the_secret() {
        let text = connection_string(&remote("pa'ss\\ word")).unwrap();

        assert_eq!(
            text,
            "host='db.example' port=5432 dbname='my db' user='o\\'neil' sslmode=require connect_timeout=10 password='pa\\'ss\\\\ word'"
        );
        assert_eq!(
            shown(&text),
            "host=db.example port=5432 dbname=my db user=o'neil sslmode=require"
        );
        assert!(!shown(&text).contains("word"));
    }

    #[test]
    fn what_cannot_be_read_is_not_shown_at_all() {
        assert_eq!(shown("postgresql://user:secret@host/db"), "(oculta)");
        assert_eq!(shown("password=secret"), "(oculta)");
        assert_eq!(shown("host = h  password = 'a b'  sslkey=/x"), "host=h");
    }

    #[test]
    fn an_unknown_tls_mode_is_refused() {
        let wrong = Remote {
            ssl_mode: "off password=x".into(),
            ..remote("")
        };

        assert!(connection_string(&wrong).is_err());
    }

    #[test]
    fn members_name_tables_and_schemas() {
        let members = Members {
            tables: vec![TableName {
                schema: "s".into(),
                name: "t".into(),
            }],
            schemas: vec!["other".into()],
        };

        assert_eq!(members.sql().unwrap(), "TABLE \"s\".\"t\", TABLES IN SCHEMA \"other\"");
        assert_eq!(Members::default().sql().unwrap(), "");
    }
}
