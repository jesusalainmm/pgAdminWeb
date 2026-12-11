//! Who may do what on a database or a schema, read from its ACL and changed with `GRANT` and `REVOKE`.
//!
//! The privilege names go into the statement as text, so they are checked against the fixed list of the object
//! type first; the role and object names are quoted with `quote_ident`.

use serde::{Deserialize, Serialize};

use crate::connect::Client;
use crate::error::{DbError, Error, Result};
use crate::quoting::quote_ident;

/// The grantee that stands for every role. PostgreSQL doesn't allow a role with this name.
pub const PUBLIC: &str = "public";

/// What privileges are managed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
    Database(&'a str),
    Schema(&'a str),
}

impl Target<'_> {
    /// The privileges that apply to this kind of object, in the order PostgreSQL's documentation lists them.
    pub fn applicable(&self) -> &'static [&'static str] {
        match self {
            Target::Database(_) => &["CONNECT", "CREATE", "TEMPORARY"],
            Target::Schema(_) => &["USAGE", "CREATE"],
        }
    }

    fn name(&self) -> &str {
        match self {
            Target::Database(name) | Target::Schema(name) => name,
        }
    }

    /// `DATABASE "x"` or `SCHEMA "x"`, as `GRANT ... ON` takes it.
    fn object_sql(&self) -> Result<String> {
        Ok(match self {
            Target::Database(name) => format!("DATABASE {}", quote_ident(name)?),
            Target::Schema(name) => format!("SCHEMA {}", quote_ident(name)?),
        })
    }

    fn owner_sql(&self) -> &'static str {
        match self {
            Target::Database(_) => {
                "SELECT pg_catalog.pg_get_userbyid(datdba)::text FROM pg_catalog.pg_database WHERE datname = $1"
            }
            Target::Schema(_) => {
                "SELECT pg_catalog.pg_get_userbyid(nspowner)::text FROM pg_catalog.pg_namespace WHERE nspname = $1"
            }
        }
    }

    /// One row per privilege of each grantee. An object nobody has changed has no ACL, and PostgreSQL
    /// means the default one then (`acldefault`): the owner can do everything, and `PUBLIC` a little.
    fn acl_sql(&self) -> &'static str {
        match self {
            Target::Database(_) => {
                "SELECT CASE WHEN a.grantee = 0 THEN 'public' ELSE r.rolname::text END,
                        a.privilege_type::text, a.is_grantable
                   FROM pg_catalog.pg_database d
                  CROSS JOIN LATERAL pg_catalog.aclexplode(COALESCE(d.datacl, pg_catalog.acldefault('d', d.datdba))) a
                   LEFT JOIN pg_catalog.pg_roles r ON r.oid = a.grantee
                  WHERE d.datname = $1"
            }
            Target::Schema(_) => {
                "SELECT CASE WHEN a.grantee = 0 THEN 'public' ELSE r.rolname::text END,
                        a.privilege_type::text, a.is_grantable
                   FROM pg_catalog.pg_namespace n
                  CROSS JOIN LATERAL pg_catalog.aclexplode(COALESCE(n.nspacl, pg_catalog.acldefault('n', n.nspowner))) a
                   LEFT JOIN pg_catalog.pg_roles r ON r.oid = a.grantee
                  WHERE n.nspname = $1"
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub privilege: String,
    /// Whether the grantee may pass the privilege on (`WITH GRANT OPTION`).
    pub grant_option: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// A role name, or `public`.
    pub grantee: String,
    pub grants: Vec<Grant>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Privileges {
    pub owner: String,
    pub applicable: Vec<&'static str>,
    /// `public` first, then the roles by name. A role with no privilege isn't listed.
    pub entries: Vec<Entry>,
}

impl Privileges {
    fn grants_of(&self, grantee: &str) -> Vec<Grant> {
        self.entries
            .iter()
            .find(|entry| entry.grantee == grantee)
            .map(|entry| entry.grants.clone())
            .unwrap_or_default()
    }
}

/// The privileges on the object, or `None` if it doesn't exist.
pub async fn list(client: &Client, target: Target<'_>) -> Result<Option<Privileges>> {
    let name = target.name();
    let Some(owner) = client.query_opt(target.owner_sql(), &[&name]).await? else {
        return Ok(None);
    };
    let applicable = target.applicable();
    let mut entries: Vec<Entry> = Vec::new();

    for row in client.query(target.acl_sql(), &[&name]).await? {
        // A grantee whose role was dropped has no name left to show.
        let Some(grantee) = row.get::<_, Option<String>>(0) else {
            continue;
        };
        let privilege: String = row.get(1);
        let grant_option: bool = row.get(2);

        if !applicable.contains(&privilege.as_str()) {
            continue;
        }

        // Two grantors can give the same privilege to the same role; the role has it, with the option if either gave it.
        match entries.iter_mut().find(|entry| entry.grantee == grantee) {
            Some(entry) => match entry.grants.iter_mut().find(|grant| grant.privilege == privilege) {
                Some(grant) => grant.grant_option |= grant_option,
                None => entry.grants.push(Grant {
                    privilege,
                    grant_option,
                }),
            },
            None => entries.push(Entry {
                grantee,
                grants: vec![Grant {
                    privilege,
                    grant_option,
                }],
            }),
        }
    }

    for entry in &mut entries {
        entry
            .grants
            .sort_by_key(|grant| applicable.iter().position(|known| *known == grant.privilege));
    }

    entries.sort_by(|a, b| (a.grantee != PUBLIC, &a.grantee).cmp(&(b.grantee != PUBLIC, &b.grantee)));

    Ok(Some(Privileges {
        owner: owner.get(0),
        applicable: applicable.to_vec(),
        entries,
    }))
}

/// `wanted` in its canonical form: upper case, each privilege once, and only the ones the object type has.
fn normalized(target: Target<'_>, wanted: &[Grant]) -> Result<Vec<Grant>> {
    let applicable = target.applicable();
    let mut result: Vec<Grant> = Vec::new();

    for grant in wanted {
        let privilege = grant.privilege.trim().to_ascii_uppercase();

        if !applicable.contains(&privilege.as_str()) {
            return Err(Error::Invalid(format!(
                "`{}` isn't a privilege of this object; use {}",
                grant.privilege,
                applicable.join(", ")
            )));
        }

        match result.iter_mut().find(|known| known.privilege == privilege) {
            Some(known) => known.grant_option |= grant.grant_option,
            None => result.push(Grant {
                privilege,
                grant_option: grant.grant_option,
            }),
        }
    }

    result.sort_by_key(|grant| applicable.iter().position(|known| *known == grant.privilege));

    Ok(result)
}

fn grantee_sql(grantee: &str) -> Result<String> {
    if grantee == PUBLIC {
        Ok("PUBLIC".to_owned())
    } else {
        quote_ident(grantee)
    }
}

/// The statements that take `grantee` from `current` to `wanted`, touching only what differs.
fn statements(target: Target<'_>, grantee: &str, current: &[Grant], wanted: &[Grant]) -> Result<Vec<String>> {
    let object = target.object_sql()?;
    let who = grantee_sql(grantee)?;
    let (mut plain, mut with_option, mut revoke, mut revoke_option) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());

    for grant in current {
        if !wanted.iter().any(|want| want.privilege == grant.privilege) {
            revoke.push(grant.privilege.as_str());
        }
    }

    for want in wanted {
        match current.iter().find(|grant| grant.privilege == want.privilege) {
            None if want.grant_option => with_option.push(want.privilege.as_str()),
            None => plain.push(want.privilege.as_str()),
            Some(grant) if want.grant_option && !grant.grant_option => with_option.push(want.privilege.as_str()),
            Some(grant) if !want.grant_option && grant.grant_option => revoke_option.push(want.privilege.as_str()),
            Some(_) => {}
        }
    }

    let mut result = Vec::new();

    if !revoke.is_empty() {
        result.push(format!("REVOKE {} ON {object} FROM {who}", revoke.join(", ")));
    }

    if !revoke_option.is_empty() {
        result.push(format!(
            "REVOKE GRANT OPTION FOR {} ON {object} FROM {who}",
            revoke_option.join(", ")
        ));
    }

    if !plain.is_empty() {
        result.push(format!("GRANT {} ON {object} TO {who}", plain.join(", ")));
    }

    if !with_option.is_empty() {
        result.push(format!(
            "GRANT {} ON {object} TO {who} WITH GRANT OPTION",
            with_option.join(", ")
        ));
    }

    Ok(result)
}

/// Leaves `grantee` with exactly the privileges in `wanted` (none revokes them all).
///
/// `GRANT` and `REVOKE` by a role that may not do it only raise a warning, which would look like success. So the
/// result is read back, and a difference is reported as `01007`, "privilege not granted".
pub async fn apply(client: &Client, target: Target<'_>, grantee: &str, wanted: &[Grant]) -> Result<()> {
    let wanted = normalized(target, wanted)?;
    let Some(before) = list(client, target).await? else {
        return Err(Error::Invalid(format!("`{}` doesn't exist", target.name())));
    };
    let sql = statements(target, grantee, &before.grants_of(grantee), &wanted)?;

    if sql.is_empty() {
        return Ok(());
    }

    client.batch_execute(&sql.join(";\n")).await?;

    let after = list(client, target)
        .await?
        .map(|privileges| privileges.grants_of(grantee));

    if after.as_deref() != Some(wanted.as_slice()) {
        return Err(Error::Db(DbError {
            message: "not every privilege was changed".to_owned(),
            code: "01007".to_owned(),
            detail: Some(
                "Only the owner, a superuser, or a role with the grant option can change these privileges.".to_owned(),
            ),
            hint: None,
            position: None,
        }));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grant(privilege: &str, grant_option: bool) -> Grant {
        Grant {
            privilege: privilege.to_owned(),
            grant_option,
        }
    }

    const DB: Target<'static> = Target::Database("shop");

    #[test]
    fn a_new_grantee_gets_what_is_asked() {
        let sql = statements(
            DB,
            "app",
            &[],
            &[
                grant("CONNECT", false),
                grant("CREATE", true),
                grant("TEMPORARY", false),
            ],
        )
        .unwrap();

        assert_eq!(
            sql,
            [
                "GRANT CONNECT, TEMPORARY ON DATABASE \"shop\" TO \"app\"",
                "GRANT CREATE ON DATABASE \"shop\" TO \"app\" WITH GRANT OPTION"
            ]
        );
    }

    #[test]
    fn only_the_difference_is_sent() {
        let current = [
            grant("CONNECT", false),
            grant("CREATE", true),
            grant("TEMPORARY", false),
        ];
        let wanted = [grant("CONNECT", true), grant("CREATE", false)];

        assert_eq!(
            statements(DB, "app", &current, &wanted).unwrap(),
            [
                "REVOKE TEMPORARY ON DATABASE \"shop\" FROM \"app\"",
                "REVOKE GRANT OPTION FOR CREATE ON DATABASE \"shop\" FROM \"app\"",
                "GRANT CONNECT ON DATABASE \"shop\" TO \"app\" WITH GRANT OPTION"
            ]
        );
        assert!(statements(DB, "app", &current, &current).unwrap().is_empty());
    }

    #[test]
    fn public_is_a_keyword_not_a_role() {
        assert_eq!(
            statements(Target::Schema("s"), PUBLIC, &[grant("USAGE", false)], &[]).unwrap(),
            ["REVOKE USAGE ON SCHEMA \"s\" FROM PUBLIC"]
        );
        assert_eq!(
            statements(Target::Schema("s"), "Public", &[], &[grant("USAGE", false)]).unwrap(),
            ["GRANT USAGE ON SCHEMA \"s\" TO \"Public\""]
        );
    }

    #[test]
    fn names_are_quoted_whatever_they_hold() {
        let sql = statements(Target::Schema("a\"b"), "x; DROP", &[], &[grant("USAGE", false)]).unwrap();

        assert_eq!(sql, ["GRANT USAGE ON SCHEMA \"a\"\"b\" TO \"x; DROP\""]);
    }

    #[test]
    fn privileges_are_checked_against_the_object_type() {
        assert!(normalized(DB, &[grant("usage", false)]).is_err());
        assert!(normalized(DB, &[grant("ALL; DROP DATABASE x", false)]).is_err());
        assert!(normalized(Target::Schema("s"), &[grant("TEMPORARY", false)]).is_err());

        let canonical = normalized(
            DB,
            &[
                grant("temporary", false),
                grant("connect", false),
                grant("CONNECT", true),
            ],
        );

        assert_eq!(
            canonical.unwrap(),
            [grant("CONNECT", true), grant("TEMPORARY", false)],
            "upper case, once each, in the documented order"
        );
    }
}
