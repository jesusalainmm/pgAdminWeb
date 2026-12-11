use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::connect::Client;
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_literal};

/// A role of which this one is a member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Membership {
    pub role: String,
    /// `WITH ADMIN OPTION`: may grant the role to others.
    pub admin: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleEntry {
    pub name: String,
    pub superuser: bool,
    pub create_db: bool,
    pub create_role: bool,
    pub inherit: bool,
    pub login: bool,
    pub replication: bool,
    pub bypass_rls: bool,
    /// `-1` means no limit.
    pub connection_limit: i32,
    /// ISO 8601 in UTC, or `infinity`. `None` when the role never expires.
    pub valid_until: Option<String>,
    pub comment: Option<String>,
    /// The `pg_*` roles PostgreSQL ships with, which can't be changed.
    pub system: bool,
    /// The role this connection is logged in as.
    pub current: bool,
    pub member_of: Vec<Membership>,
    /// Roles that are members of this one.
    pub members: Vec<String>,
}

const LIST_SQL: &str = "
    SELECT r.rolname::text, r.rolsuper, r.rolcreatedb, r.rolcreaterole, r.rolinherit, r.rolcanlogin,
           r.rolreplication, r.rolbypassrls, r.rolconnlimit,
           CASE WHEN r.rolvaliduntil IS NULL THEN NULL
                WHEN pg_catalog.isfinite(r.rolvaliduntil)
                THEN pg_catalog.to_char(r.rolvaliduntil AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')
                ELSE r.rolvaliduntil::text END,
           pg_catalog.shobj_description(r.oid, 'pg_authid'),
           r.rolname LIKE 'pg\\_%',
           r.rolname = session_user
      FROM pg_catalog.pg_roles r
     ORDER BY r.rolname";

const MEMBERSHIPS_SQL: &str = "
    SELECT g.rolname::text, m.rolname::text, bool_or(am.admin_option)
      FROM pg_catalog.pg_auth_members am
      JOIN pg_catalog.pg_roles g ON g.oid = am.roleid
      JOIN pg_catalog.pg_roles m ON m.oid = am.member
     GROUP BY g.rolname, m.rolname
     ORDER BY 1, 2";

/// Every role. `pg_roles` rather than `pg_authid`, which only superusers can read.
/// The names of the roles an object can be given to or privileges granted to, without the `pg_*` ones.
pub async fn names(client: &Client) -> Result<Vec<String>> {
    Ok(client
        .query(
            "SELECT rolname::text FROM pg_catalog.pg_roles WHERE rolname NOT LIKE 'pg\\_%' ORDER BY 1",
            &[],
        )
        .await?
        .iter()
        .map(|row| row.get(0))
        .collect())
}

pub async fn list(client: &Client) -> Result<Vec<RoleEntry>> {
    let mut roles: Vec<RoleEntry> = client
        .query(LIST_SQL, &[])
        .await?
        .iter()
        .map(|row| RoleEntry {
            name: row.get(0),
            superuser: row.get(1),
            create_db: row.get(2),
            create_role: row.get(3),
            inherit: row.get(4),
            login: row.get(5),
            replication: row.get(6),
            bypass_rls: row.get(7),
            connection_limit: row.get(8),
            valid_until: row.get(9),
            comment: row.get(10),
            system: row.get(11),
            current: row.get(12),
            member_of: Vec::new(),
            members: Vec::new(),
        })
        .collect();

    let positions: BTreeMap<String, usize> = roles
        .iter()
        .enumerate()
        .map(|(index, role)| (role.name.clone(), index))
        .collect();

    for row in client.query(MEMBERSHIPS_SQL, &[]).await? {
        let (group, member, admin): (String, String, bool) = (row.get(0), row.get(1), row.get(2));

        if let Some(&index) = positions.get(&member) {
            roles[index].member_of.push(Membership {
                role: group.clone(),
                admin,
            });
        }

        if let Some(&index) = positions.get(&group) {
            roles[index].members.push(member);
        }
    }

    Ok(roles)
}

/// What to do with the password of a role.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Password {
    /// Leave it as it is (a new role then has none).
    #[default]
    Keep,
    /// `PASSWORD NULL`: the role can't log in with a password.
    Remove,
    Set(String),
}

/// A role as the form describes it.
#[derive(Debug, Clone, Default)]
pub struct RoleSpec {
    pub name: String,
    pub superuser: bool,
    pub create_db: bool,
    pub create_role: bool,
    pub inherit: bool,
    pub login: bool,
    pub replication: bool,
    pub bypass_rls: bool,
    /// `None` for no limit.
    pub connection_limit: Option<i32>,
    pub password: Password,
    /// A moment PostgreSQL can parse, such as `2030-01-01T00:00:00Z`; `None` for never.
    pub valid_until: Option<String>,
    pub member_of: Vec<Membership>,
}

/// The `SCRAM-SHA-256` verifier of a password. The server stores a ready-made verifier as it is, so
/// the password itself never reaches the statement, the server log or `pg_stat_activity`.
fn verifier(password: &str) -> Result<String> {
    if password.is_empty() {
        return Err(Error::Invalid("the password can't be empty".to_owned()));
    }

    if password.contains('\0') {
        return Err(Error::Invalid("the password can't contain a NUL byte".to_owned()));
    }

    Ok(postgres_protocol::password::scram_sha_256(password.as_bytes()))
}

fn flag(on: bool, keyword: &str) -> String {
    if on { keyword.to_owned() } else { format!("NO{keyword}") }
}

fn limit(connection_limit: Option<i32>) -> Result<i32> {
    match connection_limit {
        None => Ok(-1),
        Some(value) if value >= -1 => Ok(value),
        Some(_) => Err(Error::Invalid("the connection limit can't be below -1".to_owned())),
    }
}

fn password_clause(password: &Password) -> Result<Option<String>> {
    Ok(match password {
        Password::Keep => None,
        Password::Remove => Some("PASSWORD NULL".to_owned()),
        Password::Set(plain) => Some(format!("PASSWORD {}", quote_literal(&verifier(plain)?)?)),
    })
}

fn grant_sql(role: &str, member: &str, admin: bool) -> Result<String> {
    Ok(format!(
        "GRANT {} TO {}{};",
        quote_ident(role)?,
        quote_ident(member)?,
        if admin { " WITH ADMIN OPTION" } else { "" }
    ))
}

fn create_sql(spec: &RoleSpec) -> Result<String> {
    let mut options = vec![
        flag(spec.superuser, "SUPERUSER"),
        flag(spec.create_db, "CREATEDB"),
        flag(spec.create_role, "CREATEROLE"),
        flag(spec.inherit, "INHERIT"),
        flag(spec.login, "LOGIN"),
        flag(spec.replication, "REPLICATION"),
        flag(spec.bypass_rls, "BYPASSRLS"),
        format!("CONNECTION LIMIT {}", limit(spec.connection_limit)?),
    ];

    options.extend(password_clause(&spec.password)?);

    if let Some(until) = &spec.valid_until {
        options.push(format!("VALID UNTIL {}", quote_literal(until)?));
    }

    let mut sql = format!("CREATE ROLE {} WITH {};", quote_ident(&spec.name)?, options.join(" "));

    for grant in &spec.member_of {
        sql.push_str(&grant_sql(&grant.role, &spec.name, grant.admin)?);
    }

    Ok(sql)
}

/// The role and its memberships are created together or not at all: the statements run as one transaction.
pub async fn create(client: &Client, spec: &RoleSpec) -> Result<()> {
    client.batch_execute(&create_sql(spec)?).await?;

    Ok(())
}

/// `ALTER ROLE` and the membership changes that take `current` to `spec`. Only the attributes that
/// differ are named: a role with `CREATEROLE` may not mention `SUPERUSER`, even to leave it as it is.
fn update_sql(current: &RoleEntry, spec: &RoleSpec) -> Result<String> {
    let mut options = Vec::new();

    for (before, after, keyword) in [
        (current.superuser, spec.superuser, "SUPERUSER"),
        (current.create_db, spec.create_db, "CREATEDB"),
        (current.create_role, spec.create_role, "CREATEROLE"),
        (current.inherit, spec.inherit, "INHERIT"),
        (current.login, spec.login, "LOGIN"),
        (current.replication, spec.replication, "REPLICATION"),
        (current.bypass_rls, spec.bypass_rls, "BYPASSRLS"),
    ] {
        if before != after {
            options.push(flag(after, keyword));
        }
    }

    let wanted_limit = limit(spec.connection_limit)?;

    if wanted_limit != current.connection_limit {
        options.push(format!("CONNECTION LIMIT {wanted_limit}"));
    }

    options.extend(password_clause(&spec.password)?);

    // PostgreSQL reports a role that never expires as `infinity` when it was set that way, and as null otherwise.
    if spec.valid_until.as_deref() != current.valid_until.as_deref().filter(|until| *until != "infinity") {
        options.push(format!(
            "VALID UNTIL {}",
            quote_literal(spec.valid_until.as_deref().unwrap_or("infinity"))?
        ));
    }

    let name = quote_ident(&current.name)?;
    let mut sql = String::new();

    if !options.is_empty() {
        sql.push_str(&format!("ALTER ROLE {name} WITH {};", options.join(" ")));
    }

    let wanted: BTreeMap<&str, bool> = spec.member_of.iter().map(|m| (m.role.as_str(), m.admin)).collect();
    let held: BTreeMap<&str, bool> = current.member_of.iter().map(|m| (m.role.as_str(), m.admin)).collect();
    let all: BTreeSet<&str> = wanted.keys().chain(held.keys()).copied().collect();

    for role in all {
        match (wanted.get(role), held.get(role)) {
            (Some(&admin), None) => sql.push_str(&grant_sql(role, &current.name, admin)?),
            (Some(true), Some(false)) => sql.push_str(&grant_sql(role, &current.name, true)?),
            (Some(false), Some(true)) => {
                sql.push_str(&format!("REVOKE ADMIN OPTION FOR {} FROM {name};", quote_ident(role)?))
            }
            (None, Some(_)) => sql.push_str(&format!("REVOKE {} FROM {name};", quote_ident(role)?)),
            _ => {}
        }
    }

    Ok(sql)
}

/// Applies `spec` to the role called `name`, in one transaction. Renaming isn't part of it.
pub async fn update(client: &Client, name: &str, spec: &RoleSpec) -> Result<()> {
    let current = list(client)
        .await?
        .into_iter()
        .find(|role| role.name == name)
        .ok_or_else(|| Error::Invalid(format!("the role `{name}` doesn't exist")))?;

    let sql = update_sql(&current, spec)?;

    if !sql.is_empty() {
        client.batch_execute(&sql).await?;
    }

    Ok(())
}

pub async fn remove(client: &Client, name: &str) -> Result<()> {
    client
        .batch_execute(&format!("DROP ROLE {}", quote_ident(name)?))
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str) -> RoleEntry {
        RoleEntry {
            name: name.to_owned(),
            superuser: false,
            create_db: false,
            create_role: false,
            inherit: true,
            login: false,
            replication: false,
            bypass_rls: false,
            connection_limit: -1,
            valid_until: None,
            comment: None,
            system: false,
            current: false,
            member_of: Vec::new(),
            members: Vec::new(),
        }
    }

    fn same_as(role: &RoleEntry) -> RoleSpec {
        RoleSpec {
            name: role.name.clone(),
            superuser: role.superuser,
            create_db: role.create_db,
            create_role: role.create_role,
            inherit: role.inherit,
            login: role.login,
            replication: role.replication,
            bypass_rls: role.bypass_rls,
            connection_limit: (role.connection_limit >= 0).then_some(role.connection_limit),
            password: Password::Keep,
            valid_until: role.valid_until.clone(),
            member_of: role.member_of.clone(),
        }
    }

    #[test]
    fn creating_names_every_attribute() {
        let spec = RoleSpec {
            name: "app".to_owned(),
            login: true,
            inherit: true,
            connection_limit: Some(5),
            valid_until: Some("2030-01-01T00:00:00Z".to_owned()),
            member_of: vec![Membership {
                role: "readers".to_owned(),
                admin: true,
            }],
            ..RoleSpec::default()
        };

        assert_eq!(
            create_sql(&spec).unwrap(),
            "CREATE ROLE \"app\" WITH NOSUPERUSER NOCREATEDB NOCREATEROLE INHERIT LOGIN NOREPLICATION NOBYPASSRLS \
             CONNECTION LIMIT 5 VALID UNTIL '2030-01-01T00:00:00Z';GRANT \"readers\" TO \"app\" WITH ADMIN OPTION;"
        );
    }

    #[test]
    fn the_plain_password_never_reaches_the_statement() {
        let spec = RoleSpec {
            name: "app".to_owned(),
            password: Password::Set("hunter2 it's".to_owned()),
            ..RoleSpec::default()
        };
        let sql = create_sql(&spec).unwrap();

        assert!(sql.contains("PASSWORD 'SCRAM-SHA-256$4096:"), "{sql}");
        assert!(!sql.contains("hunter2"), "{sql}");
    }

    #[test]
    fn empty_passwords_and_bad_limits_are_refused() {
        let empty = RoleSpec {
            name: "a".to_owned(),
            password: Password::Set(String::new()),
            ..RoleSpec::default()
        };
        let low = RoleSpec {
            name: "a".to_owned(),
            connection_limit: Some(-5),
            ..RoleSpec::default()
        };

        assert!(create_sql(&empty).is_err());
        assert!(create_sql(&low).is_err());
        assert!(create_sql(&RoleSpec::default()).is_err());
    }

    #[test]
    fn updating_without_changes_does_nothing() {
        let role = entry("app");

        assert_eq!(update_sql(&role, &same_as(&role)).unwrap(), "");
    }

    #[test]
    fn updating_mentions_only_what_changed() {
        let role = entry("app");
        let spec = RoleSpec {
            login: true,
            connection_limit: Some(3),
            ..same_as(&role)
        };

        assert_eq!(
            update_sql(&role, &spec).unwrap(),
            "ALTER ROLE \"app\" WITH LOGIN CONNECTION LIMIT 3;"
        );
    }

    #[test]
    fn a_removed_expiry_becomes_infinity() {
        let role = RoleEntry {
            valid_until: Some("2030-01-01T00:00:00Z".to_owned()),
            ..entry("app")
        };
        let spec = RoleSpec {
            valid_until: None,
            ..same_as(&role)
        };

        assert_eq!(
            update_sql(&role, &spec).unwrap(),
            "ALTER ROLE \"app\" WITH VALID UNTIL 'infinity';"
        );
    }

    #[test]
    fn infinity_and_no_expiry_are_the_same() {
        let role = RoleEntry {
            valid_until: Some("infinity".to_owned()),
            ..entry("app")
        };
        let spec = RoleSpec {
            valid_until: None,
            ..same_as(&role)
        };

        assert_eq!(update_sql(&role, &spec).unwrap(), "");
    }

    #[test]
    fn memberships_are_granted_revoked_and_downgraded() {
        let role = RoleEntry {
            member_of: vec![
                Membership {
                    role: "old".to_owned(),
                    admin: false,
                },
                Membership {
                    role: "boss".to_owned(),
                    admin: true,
                },
                Membership {
                    role: "kept".to_owned(),
                    admin: false,
                },
            ],
            ..entry("app")
        };
        let spec = RoleSpec {
            member_of: vec![
                Membership {
                    role: "boss".to_owned(),
                    admin: false,
                },
                Membership {
                    role: "kept".to_owned(),
                    admin: false,
                },
                Membership {
                    role: "new".to_owned(),
                    admin: true,
                },
            ],
            ..same_as(&role)
        };

        assert_eq!(
            update_sql(&role, &spec).unwrap(),
            "REVOKE ADMIN OPTION FOR \"boss\" FROM \"app\";GRANT \"new\" TO \"app\" WITH ADMIN OPTION;REVOKE \"old\" FROM \"app\";"
        );
    }
}
