use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::Client;
use pg_engine::browse::{self, Condition, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE, Request, Rows, Sort, Table};
use pg_engine::edit::{self, Change, Fetched, Value};
use serde::Deserialize;
use serde_json::json;

use super::relations::find;
use crate::connections::Connections;
use crate::http::postgres::{filled, message, refused};
use crate::http::{toast, urls};

#[laravel::query]
pub struct Listing {
    /// A JSON array of `{column, operator, value}`: the rows have to meet all of them.
    filter: Option<String>,
    /// A JSON array of `{column, descending}`.
    sort: Option<String>,
    #[default = 1]
    page: i64,
    #[default = 50]
    size: i64,
}

/// A query string the page itself writes. Anything else isn't a page worth rendering.
fn parse<T: serde::de::DeserializeOwned>(text: &Option<String>) -> laravel::Result<Vec<T>> {
    match filled(text) {
        Some(text) => serde_json::from_str(&text).map_err(|_| laravel::abort(400)),
        None => Ok(Vec::new()),
    }
}

/// The columns and key of the relation, which has to have rows to read: a sequence is a 404.
pub(super) async fn describe(client: &Client, schema: &str, name: &str) -> laravel::Result<Table> {
    browse::describe(client, schema, name)
        .await?
        .ok_or_else(|| laravel::abort(404))
}

/// Examinar: one page of the rows of a table, view, materialized view or foreign table.
pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Query(listing): Query<Listing>,
) -> laravel::Result<Page> {
    let mut client = connections.database_client(&session, &database).await?;
    let relation = find(&client, &schema, &kind, &name).await?;
    let table = describe(&client, &schema, &name).await?;
    let conditions: Vec<Condition> = parse(&listing.filter)?;
    let sort: Vec<Sort> = parse(&listing.sort)?;
    let size = if listing.size < 1 {
        DEFAULT_PAGE_SIZE
    } else {
        listing.size.min(MAX_PAGE_SIZE)
    };
    let mut page = listing.page.max(1);
    let request = |page: i64| Request {
        offset: (page - 1).saturating_mul(size),
        limit: size,
        conditions: conditions.clone(),
        sort: sort.clone(),
    };
    let mut result = browse::rows(&mut client, &schema, &name, &table, &request(page)).await;

    // A page past the end, after deleting the last rows of the last page, falls back to the last one.
    if page > 1 && matches!(&result, Ok(rows) if rows.rows.is_empty()) {
        let probe = browse::rows(&mut client, &schema, &name, &table, &Request { limit: 1, ..request(1) }).await;

        page = match probe {
            Ok(Rows {
                total,
                total_exact: true,
                ..
            }) => ((total - 1).max(0) / size) + 1,
            _ => 1,
        };
        result = browse::rows(&mut client, &schema, &name, &table, &request(page)).await;
    }

    // What PostgreSQL refuses about this read (no privilege, a value of the wrong type) is the page's to show.
    let (rows, error) = match result {
        Ok(rows) => (Some(rows), None),
        Err(error) => (None, Some(message(error)?)),
    };

    Ok(inertia::render(
        "Relations/Browse",
        props! {
            nav => json!({ "database": database, "schema": schema, "kind": kind, "object": name }),
            relation,
            table,
            rows,
            error,
            query => json!({ "filter": conditions, "sort": sort, "page": page, "size": size }),
        },
    ))
}

/// What a form sends about rows. The values travel as one JSON text because the framework trims every string of
/// the input and turns an empty one into `null`, which would change what a person typed: it only trims the ends
/// of the whole text, and a JSON document starts and ends with a bracket.
fn payload<T: serde::de::DeserializeOwned>(text: &str) -> laravel::Result<T> {
    serde_json::from_str(text).map_err(|_| laravel::abort(400))
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyRowsForm {
    /// JSON: an array with the key of each row, itself an array of the values of the table's key columns.
    pub rows: String,
}

/// Deletes the rows picked on the page, identified by the table's key. All of them or none.
pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<DestroyRowsForm>,
) -> laravel::Result<Redirect> {
    let client = connections.database_client(&session, &database).await?;

    find(&client, &schema, &kind, &name).await?;

    let table = describe(&client, &schema, &name).await?;

    if !table.editable() {
        invalid!(confirm => "Esta tabla no tiene una clave que identifique sus filas, así que no se puede borrar desde aquí.");
    }

    let keys: Vec<Vec<String>> = payload(&form.rows)?;
    let deleted = browse::delete(&client, &schema, &name, &table, &keys)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&match deleted {
        0 => "Esas filas ya no existían.".to_owned(),
        1 => "Fila eliminada.".to_owned(),
        many => format!("{many} filas eliminadas."),
    })?;

    Ok(Redirect::back())
}

#[laravel::query]
pub struct RowAddress {
    /// A JSON array: the values of the key columns of the row to change, in order.
    key: Option<String>,
    /// The same, for the row a new one starts as a copy of.
    copy: Option<String>,
}

fn key_of(text: &Option<String>) -> laravel::Result<Option<Vec<String>>> {
    filled(text).map(|text| payload(&text)).transpose()
}

/// The row a form starts from, or what PostgreSQL said when it couldn't be read. A row that isn't there is a 404.
async fn fetch(
    client: &Client,
    schema: &str,
    name: &str,
    table: &Table,
    key: &[String],
) -> laravel::Result<(Option<Fetched>, Option<String>)> {
    match edit::row(client, schema, name, table, key).await {
        Ok(Some(row)) => Ok((Some(row), None)),
        Ok(None) => Err(laravel::abort(404)),
        Err(error) => Ok((None, Some(message(error)?))),
    }
}

/// Insertar: the form for a new row, empty or as a copy of another.
pub async fn create(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Query(address): Query<RowAddress>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let relation = find(&client, &schema, &kind, &name).await?;
    let table = describe(&client, &schema, &name).await?;

    if !table.writable {
        return Err(laravel::abort(404));
    }

    let (row, error) = match key_of(&address.copy)? {
        Some(_) if !table.editable() => (
            None,
            Some("Esta tabla no tiene una clave que identifique sus filas, así que no se puede copiar una.".to_owned()),
        ),
        Some(key) => fetch(&client, &schema, &name, &table, &key).await?,
        None => (None, None),
    };

    Ok(inertia::render(
        "Relations/Insert",
        props! {
            nav => json!({ "database": database, "schema": schema, "kind": kind, "object": name }),
            relation,
            table,
            row,
            error,
        },
    ))
}

/// Editar: the form for a row, filled with what it holds.
pub async fn edit(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Query(address): Query<RowAddress>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let relation = find(&client, &schema, &kind, &name).await?;
    let table = describe(&client, &schema, &name).await?;
    let key = key_of(&address.key)?.ok_or_else(|| laravel::abort(404))?;

    if !table.editable() {
        return Err(laravel::abort(404));
    }

    let (row, error) = fetch(&client, &schema, &name, &table, &key).await?;

    Ok(inertia::render(
        "Relations/Edit",
        props! {
            nav => json!({ "database": database, "schema": schema, "kind": kind, "object": name }),
            relation,
            table,
            original => key,
            row,
            error,
        },
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Text,
    Null,
    Default,
}

#[derive(Deserialize)]
struct Cell {
    column: String,
    mode: Mode,
    #[serde(default)]
    value: String,
}

#[derive(Deserialize)]
struct RowPayload {
    /// The key of the row to change, as it was before.
    #[serde(default)]
    key: Vec<String>,
    values: Vec<Cell>,
    /// Go to an empty form after saving, to insert the next row.
    #[serde(default)]
    again: bool,
    /// A cell changed in place on the page of rows: stay on that page, with its filter, order and page number.
    #[serde(default)]
    stay: bool,
}

fn changes(cells: Vec<Cell>) -> Vec<Change> {
    cells
        .into_iter()
        .map(|cell| Change {
            column: cell.column,
            value: match cell.mode {
                Mode::Default => Value::Default,
                Mode::Null => Value::Null,
                Mode::Text => Value::Text(cell.value),
            },
        })
        .collect()
}

#[laravel::input]
#[validate(anyone)]
pub struct RowForm {
    /// JSON: `{key, values: [{column, mode: "text" | "null" | "default", value}], again}`.
    pub payload: String,
}

/// Inserts the row and shows it, or, if asked, opens the form again.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<RowForm>,
) -> laravel::Result<Redirect> {
    let client = connections.database_client(&session, &database).await?;

    find(&client, &schema, &kind, &name).await?;

    let table = describe(&client, &schema, &name).await?;

    if !table.writable {
        return Err(laravel::abort(404));
    }

    let row: RowPayload = payload(&form.payload)?;
    let key = edit::insert(&client, &schema, &name, &table, &changes(row.values))
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success("Fila insertada.")?;

    Ok(Redirect::to(if row.again {
        format!("{}/create", urls::rows(&database, &schema, &kind, &name))
    } else {
        urls::row(&database, &schema, &kind, &name, &table.key, &key)
    }))
}

/// Changes the row and shows it.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<RowForm>,
) -> laravel::Result<Redirect> {
    let client = connections.database_client(&session, &database).await?;

    find(&client, &schema, &kind, &name).await?;

    let table = describe(&client, &schema, &name).await?;

    if !table.editable() {
        invalid!(form => "Esta tabla no tiene una clave que identifique sus filas, así que no se puede modificar desde aquí.");
    }

    let row: RowPayload = payload(&form.payload)?;
    let stay = row.stay;
    let Some(key) = edit::update(&client, &schema, &name, &table, &row.key, &changes(row.values))
        .await
        .map_err(|error| refused(error, "form"))?
    else {
        invalid!(form => "La fila ya no existe, o su clave cambió mientras la editabas.");
    };

    toast::success("Fila actualizada.")?;

    if stay {
        return Ok(Redirect::back());
    }

    Ok(Redirect::to(urls::row(
        &database, &schema, &kind, &name, &table.key, &key,
    )))
}
