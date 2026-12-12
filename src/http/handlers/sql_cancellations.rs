use laravel::prelude::*;
use serde_json::{Value, json};

use crate::connections::{Connections, tab_id};

#[laravel::input]
#[validate(anyone)]
pub struct CancelForm {
    #[validate(required)]
    pub tab: String,
}

/// Asks PostgreSQL to stop what a tab is running. The run itself then answers with the error.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<CancelForm>,
) -> laravel::Result<Json<Value>> {
    let active = connections.current(&session).await?;

    if let Some(editor) = active.open_editor(tab_id(&form.tab)?, &database) {
        editor.cancel().await?;
    }

    Ok(Json(json!({})))
}
