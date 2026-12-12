use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::sql_runs::RunForm;
use crate::connections::Connections;
use crate::models::{MAX_BOOKMARKS, SqlBookmark};

#[derive(Serialize)]
pub struct Bookmark {
    id: i64,
    name: String,
    database: String,
    sql: String,
}

#[derive(Deserialize)]
struct Request {
    name: String,
    database: String,
    sql: String,
}

pub async fn index(session: Session, connections: Inject<Connections>) -> laravel::Result<Json<Vec<Bookmark>>> {
    let bookmarks = SqlBookmark::of(&connections.owner(&session)?)
        .await?
        .into_iter()
        .map(|bookmark| Bookmark {
            id: bookmark.id,
            name: bookmark.name,
            database: bookmark.database_name,
            sql: bookmark.script.to_string(),
        })
        .collect();

    Ok(Json(bookmarks))
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Valid(form): Valid<RunForm>,
) -> laravel::Result<Json<Value>> {
    let request: Request = serde_json::from_str(&form.payload).map_err(|_| laravel::abort(422))?;
    let owner = connections.owner(&session)?;
    let name = request.name.trim();

    if name.is_empty() || name.chars().count() > 80 {
        invalid!(payload => "Escribe un nombre de hasta 80 caracteres.");
    }

    if request.sql.trim().is_empty() || request.sql.len() > 100_000 || request.database.len() > 63 {
        invalid!(payload => "No hay ninguna consulta que guardar, o es demasiado larga.");
    }

    let saved = SqlBookmark::of(&owner).await?;

    if saved.iter().any(|bookmark| bookmark.name == name) {
        invalid!(payload => "Ya tienes un marcador con ese nombre.");
    }

    if saved.len() >= MAX_BOOKMARKS {
        invalid!(payload => "Has llegado al máximo de marcadores: elimina alguno.");
    }

    create!(SqlBookmark {
        owner: owner,
        name: name.to_owned(),
        database_name: request.database,
        script: request.sql,
    })
    .await?;

    Ok(Json(json!({})))
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params(id): Params<i64>,
) -> laravel::Result<Json<Value>> {
    // Another login's bookmark is a 404, so ids can't be probed.
    let bookmark = SqlBookmark::query()
        .filter(SqlBookmark::id.eq(id) & SqlBookmark::owner.eq(connections.owner(&session)?.as_str()))
        .first_or_fail()
        .await?;

    bookmark.delete().await?;

    Ok(Json(json!({})))
}
