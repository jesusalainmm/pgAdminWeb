use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::server::roles::{self, Membership, Password, RoleSpec};

use crate::connections::{Connections, identifier};
use crate::http::postgres::{filled, refused};
use crate::http::toast;

pub async fn index(session: Session, connections: Inject<Connections>) -> laravel::Result<Page> {
    let client = connections.current(&session).await?.client(None).await?;

    Ok(inertia::render(
        "Roles/Index",
        props! { roles => roles::list(&client).await? },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct RoleForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    #[serde(default)]
    pub superuser: bool,
    #[serde(default)]
    pub create_db: bool,
    #[serde(default)]
    pub create_role: bool,
    #[serde(default)]
    pub inherit: bool,
    #[serde(default)]
    pub login: bool,
    #[serde(default)]
    pub replication: bool,
    #[serde(default)]
    pub bypass_rls: bool,
    #[validate(min_value(-1), max_value(1000000), label = "límite de conexiones")]
    pub connection_limit: Option<i32>,
    /// Left blank, the password stays as it is.
    #[validate(max_length(200), label = "contraseña")]
    pub password: Option<String>,
    #[serde(default)]
    pub clear_password: bool,
    /// A moment PostgreSQL can parse, in UTC. Blank for a role that never expires.
    #[validate(max_length(40), label = "caducidad")]
    pub valid_until: Option<String>,
    /// The roles this one belongs to.
    #[serde(default)]
    pub member_of: Vec<String>,
    /// Those of `member_of` it may also grant to others.
    #[serde(default)]
    pub admin_of: Vec<String>,
}

impl RoleForm {
    fn spec(&self) -> RoleSpec {
        // A password is taken as typed: spaces at its ends belong to it.
        let password = match (&self.password, self.clear_password) {
            (Some(plain), _) if !plain.is_empty() => Password::Set(plain.clone()),
            (_, true) => Password::Remove,
            _ => Password::Keep,
        };
        let mut member_of: Vec<Membership> = Vec::new();

        for role in self
            .member_of
            .iter()
            .map(|role| role.trim())
            .filter(|role| !role.is_empty())
        {
            if member_of.iter().all(|known| known.role != role) {
                member_of.push(Membership {
                    role: role.to_owned(),
                    admin: self.admin_of.iter().any(|admin| admin == role),
                });
            }
        }

        RoleSpec {
            name: self.name.trim().to_owned(),
            superuser: self.superuser,
            create_db: self.create_db,
            create_role: self.create_role,
            inherit: self.inherit,
            login: self.login,
            replication: self.replication,
            bypass_rls: self.bypass_rls,
            connection_limit: self.connection_limit.filter(|limit| *limit >= 0),
            password,
            valid_until: filled(&self.valid_until),
            member_of,
        }
    }
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Valid(form): Valid<RoleForm>,
) -> laravel::Result<Redirect> {
    let spec = form.spec();
    let client = connections.current(&session).await?.client(None).await?;

    roles::create(&client, &spec)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Rol «{}» creado.", spec.name))?;

    Ok(Redirect::back())
}

pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params(name): Params<String>,
    Valid(form): Valid<RoleForm>,
) -> laravel::Result<Redirect> {
    identifier(&name)?;

    let client = connections.current(&session).await?.client(None).await?;

    // A role can't be renamed here: the name in the form is the one in the address.
    roles::update(&client, &name, &form.spec())
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Rol «{name}» actualizado."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyRoleForm {
    /// The role's name, typed again.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params(name): Params<String>,
    Valid(form): Valid<DestroyRoleForm>,
) -> laravel::Result<Redirect> {
    identifier(&name)?;

    if form.confirm != name {
        invalid!(confirm => "Escribe el nombre exacto del rol para confirmar.");
    }

    let active = connections.current(&session).await?;

    if name == active.info().session_user {
        invalid!(confirm => "Es el rol con el que iniciaste sesión: no puedes eliminarlo.");
    }

    let client = active.client(None).await?;

    roles::remove(&client, &name)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Rol «{name}» eliminado."))?;

    Ok(Redirect::back())
}
