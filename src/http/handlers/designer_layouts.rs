//! Where the tables of a diagram were left.

use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use super::designer;
use crate::connections::Connections;
use crate::models::{DiagramLayout, Drawing, Positions};

/// Room for the tables of several schemas, each drawn a few times over.
const MAX_TABLES: usize = 2_000;
/// Two names of 63 bytes with every byte percent-encoded, and the slash.
const MAX_KEY: usize = 2 * 63 * 3 + 1;
const MAX_COORDINATE: f64 = 1_000_000.0;

#[laravel::input]
#[validate(anyone)]
pub struct LayoutForm {
    /// The positions as one JSON text, keyed by each table's percent-encoded `schema/name`.
    #[validate(required, max_length(400000))]
    pub payload: String,
}

fn parse(payload: &str) -> Option<Positions> {
    let positions: Positions = serde_json::from_str(payload).ok()?;
    let fits = positions.len() <= MAX_TABLES
        && positions.iter().all(|(table, point)| {
            table.len() <= MAX_KEY && point.iter().all(|at| at.is_finite() && at.abs() <= MAX_COORDINATE)
        });

    fits.then_some(positions)
}

/// Saves the positions sent over the ones already kept, so the tables of other schemas stay where they were.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<LayoutForm>,
) -> laravel::Result<Json<Value>> {
    connections.on_database(&session, &database).await?;

    let Some(moved) = parse(&form.payload) else {
        invalid!(payload => "Las posiciones no son válidas.");
    };
    let owner = connections.owner(&session)?;
    let server = designer::server(&session);
    let drawing = Drawing {
        owner: &owner,
        server: &server,
        database: &database,
    };
    let mut positions = DiagramLayout::positions_of(&drawing).await?;

    positions.extend(moved);

    if positions.len() > MAX_TABLES {
        invalid!(payload => "Hay demasiadas tablas guardadas: restablece la disposición.");
    }

    DiagramLayout::save(&drawing, &positions).await?;

    Ok(Json(json!({})))
}

/// Forgets the positions, so the tables are laid out again.
pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
) -> laravel::Result<Json<Value>> {
    connections.on_database(&session, &database).await?;
    DiagramLayout::forget(&Drawing {
        owner: &connections.owner(&session)?,
        server: &designer::server(&session),
        database: &database,
    })
    .await?;

    Ok(Json(json!({})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sensible_positions_are_taken() {
        let parsed = parse(r#"{"public/a":[10,-20.5]}"#).unwrap();

        assert_eq!(parsed["public/a"], [10.0, -20.5]);
        assert!(parse("[]").is_none());
        assert!(parse(r#"{"a":[1]}"#).is_none());
        assert!(parse(r#"{"a":[1,1e9]}"#).is_none());
        assert!(parse(&format!(r#"{{"{}":[0,0]}}"#, "x".repeat(MAX_KEY + 1))).is_none());
    }
}
