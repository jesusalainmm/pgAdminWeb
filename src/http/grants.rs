//! The form that changes what one role may do on a database or a schema, shared by both pages.

use pg_engine::Client;
use pg_engine::privileges::{self, Grant, Target};

use super::postgres::refused;

#[laravel::input]
pub struct GrantInput {
    #[validate(required, max_length(20), label = "privilegio")]
    pub privilege: String,
    #[serde(default)]
    pub grant_option: bool,
}

#[laravel::input]
#[validate(anyone)]
pub struct GrantsForm {
    /// A role, or `public` for every role.
    #[validate(required, max_length(63), label = "rol")]
    pub grantee: String,
    /// What the role is left with. None at all revokes everything it had.
    #[serde(default)]
    pub grants: Vec<GrantInput>,
}

impl GrantsForm {
    fn wanted(&self) -> Vec<Grant> {
        self.grants
            .iter()
            .map(|grant| Grant {
                privilege: grant.privilege.clone(),
                grant_option: grant.grant_option,
            })
            .collect()
    }
}

/// Leaves the grantee with the privileges of the form. PostgreSQL's refusal shows on the form.
pub async fn apply(client: &Client, target: Target<'_>, form: &GrantsForm) -> laravel::Result<()> {
    privileges::apply(client, target, form.grantee.trim(), &form.wanted())
        .await
        .map_err(|error| refused(error, "form"))
}
