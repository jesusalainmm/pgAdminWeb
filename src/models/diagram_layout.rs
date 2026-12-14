use std::collections::BTreeMap;

use laravel::model::{create, model, update};
use laravel::time::Timestamp;

/// The point of each table, by `schema/name`, both percent-encoded.
pub type Positions = BTreeMap<String, [f64; 2]>;

#[model]
pub struct DiagramLayout {
    pub id: i64,
    pub owner: String,
    pub server: String,
    pub database_name: String,
    pub positions: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Whose drawing it is: a login, on one server's database.
pub struct Drawing<'a> {
    pub owner: &'a str,
    pub server: &'a str,
    pub database: &'a str,
}

impl DiagramLayout {
    async fn find_drawing(drawing: &Drawing<'_>) -> laravel::Result<Option<DiagramLayout>> {
        DiagramLayout::query()
            .filter(
                DiagramLayout::owner.eq(drawing.owner)
                    & DiagramLayout::server.eq(drawing.server)
                    & DiagramLayout::database_name.eq(drawing.database),
            )
            .first()
            .await
    }

    /// Empty when nothing was saved.
    pub async fn positions_of(drawing: &Drawing<'_>) -> laravel::Result<Positions> {
        Ok(Self::find_drawing(drawing)
            .await?
            .and_then(|layout| serde_json::from_str(&layout.positions).ok())
            .unwrap_or_default())
    }

    pub async fn save(drawing: &Drawing<'_>, positions: &Positions) -> laravel::Result<()> {
        let positions = serde_json::to_string(positions)?;

        match Self::find_drawing(drawing).await? {
            Some(mut layout) => {
                update!(layout { positions: positions }).await?;
            }
            None => {
                create!(DiagramLayout {
                    owner: drawing.owner.to_owned(),
                    server: drawing.server.to_owned(),
                    database_name: drawing.database.to_owned(),
                    positions: positions,
                })
                .await?;
            }
        }

        Ok(())
    }

    pub async fn forget(drawing: &Drawing<'_>) -> laravel::Result<()> {
        DiagramLayout::query()
            .filter(
                DiagramLayout::owner.eq(drawing.owner)
                    & DiagramLayout::server.eq(drawing.server)
                    & DiagramLayout::database_name.eq(drawing.database),
            )
            .delete()
            .await?;

        Ok(())
    }
}
