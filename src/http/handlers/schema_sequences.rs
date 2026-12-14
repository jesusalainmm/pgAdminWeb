use laravel::prelude::*;
use laravel::validation::InvalidInput;
use pg_engine::catalog;
use pg_engine::objects::sequences::{self, SequenceType, Settings};

use crate::connections::{Connections, identifier};
use crate::http::postgres::{filled, refused};
use crate::http::{toast, urls};

/// The numbers travel as text: a `bigint` doesn't fit in the numbers of the browser.
#[laravel::input]
pub struct SequenceFields {
    /// `smallint`, `integer` or `bigint`.
    pub data_type: Option<String>,
    pub increment: Option<String>,
    pub min: Option<String>,
    pub max: Option<String>,
    pub start: Option<String>,
    pub cache: Option<String>,
    pub cycle: Option<bool>,
}

/// A whole number, `None` for a blank field, or an error on that field.
pub(super) fn number(field: &str, value: &Option<String>) -> laravel::Result<Option<i64>> {
    let Some(text) = filled(value) else {
        return Ok(None);
    };

    text.parse().map(Some).map_err(|_| {
        let mut errors = InvalidInput::new();

        errors.add(field, "Escribe un número entero.".to_owned());

        errors.into()
    })
}

impl SequenceFields {
    pub(super) fn settings(&self) -> laravel::Result<Settings> {
        Ok(Settings {
            data_type: match filled(&self.data_type).as_deref() {
                None => None,
                Some("smallint") => Some(SequenceType::SmallInt),
                Some("integer") => Some(SequenceType::Integer),
                Some("bigint") => Some(SequenceType::BigInt),
                Some(_) => return Err(laravel::abort(400)),
            },
            increment: number("increment", &self.increment)?,
            min: number("min", &self.min)?,
            max: number("max", &self.max)?,
            start: number("start", &self.start)?,
            cache: number("cache", &self.cache)?,
            cycle: self.cycle,
        })
    }
}

#[laravel::input]
#[validate(anyone)]
pub struct NewSequenceForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    pub settings: SequenceFields,
}

/// Creates a sequence and opens it.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
    Valid(form): Valid<NewSequenceForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    laravel::abort_unless(catalog::schema_exists(&client, identifier(&schema)?).await?, 404)?;

    let name = form.name.trim().to_owned();

    sequences::create(&mut client, &schema, &name, &form.settings.settings()?)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Secuencia «{name}» creada."))?;

    Ok(Redirect::to(urls::relation(&database, &schema, "sequences", &name)))
}
