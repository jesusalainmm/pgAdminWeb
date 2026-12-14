//! What the server-level handlers share when PostgreSQL refuses a statement.

use laravel::validation::InvalidInput;
use pg_engine::{DbError, Error};

/// A blank text field is "not given", and the form's own spaces around a name are not part of it.
pub fn filled(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// What a person types to confirm acting on `names`: the name itself when it is one, `word` when there are several.
pub fn confirmation<'a>(names: &'a [String], word: &'a str) -> &'a str {
    match names {
        [only] => only,
        _ => word,
    }
}

/// The server's refusal, in Spanish where the cause is common, with its own words after.
fn explain(db: &DbError) -> String {
    // Ours, not the server's: `privileges::apply` found the grant untouched. Its words are English filler.
    if db.code == "01007" {
        return "No se cambiaron todos los privilegios: solo el propietario, un superusuario o un rol con la opción \
                de conceder puede modificarlos."
            .to_owned();
    }

    let headline = match db.code.as_str() {
        "42501" => Some("No tienes permiso para hacer esto en PostgreSQL."),
        "42P04" => Some("Ya existe una base de datos con ese nombre."),
        "42710" | "42P07" => Some("Ya existe un objeto con ese nombre."),
        "42P06" => Some("Ya existe un esquema con ese nombre."),
        "3F000" => Some("El esquema no existe."),
        "42P01" => Some("La tabla o vista no existe."),
        "42704" => Some("PostgreSQL no encuentra uno de los objetos indicados."),
        "42809" => Some("El objeto no es del tipo que esperaba la operación."),
        "55006" => {
            Some("La base de datos tiene sesiones conectadas. Pídeles que salgan o desconecta a los demás usuarios.")
        }
        "2BP01" => Some("No se puede eliminar porque otros objetos dependen de él."),
        "3D000" => Some("La base de datos no existe."),
        "0A000" => Some("PostgreSQL no admite esta operación."),
        "22023" => Some("PostgreSQL no acepta ese valor."),
        "22P02" => Some("Un valor no tiene el formato del tipo de su columna."),
        "22003" => Some("Un valor está fuera del rango de su tipo."),
        "22007" | "22008" => Some("Una fecha u hora no es válida."),
        "42883" => Some("PostgreSQL no puede aplicar esa comparación a ese tipo de columna."),
        "57014" => Some("La consulta tardó demasiado y PostgreSQL la canceló."),
        // The same code for both ends of a foreign key; only the server's own words say which end refused.
        "23503" if db.message.starts_with("insert or update on table") => {
            Some("Ese valor no existe en la tabla a la que apunta la clave foránea.")
        }
        "23503" => Some("Otras filas, u otra tabla, dependen de esto (clave foránea)."),
        "23502" => Some("Una columna obligatoria (NOT NULL) se quedó sin valor."),
        "23505" => Some("Ya existe una fila con ese valor, que debe ser único."),
        // Partitions and domains refuse with the CHECK code too, over rows nobody is writing.
        "23514"
            if db
                .message
                .starts_with("updated partition constraint for default partition") =>
        {
            Some("La partición por defecto tiene filas que caen en ese límite: muévelas antes de crear la partición.")
        }
        "23514" if db.message.starts_with("partition constraint of relation") => {
            Some("La tabla tiene filas fuera del límite indicado.")
        }
        "23514" if db.message.contains("contains values that violate the new constraint") => {
            Some("Hay datos guardados que no cumplen esa restricción.")
        }
        "23514" => Some("La fila no cumple una restricción CHECK."),
        "23P01" => Some("La fila choca con otra por una restricción de exclusión."),
        "22001" => Some("Un texto es más largo de lo que admite su columna."),
        "428C9" | "42P17" => Some("PostgreSQL decide el valor de esa columna, no se le puede dar uno."),
        "55P03" => Some("La tabla está ocupada: otra sesión la tiene bloqueada. Inténtalo de nuevo cuando termine."),
        "42701" => Some("Ya existe una columna con ese nombre."),
        "42703" => Some("Una de las columnas indicadas no existe."),
        "42804" | "42846" => Some(
            "Los tipos no coinciden y PostgreSQL no sabe convertir uno en otro. Al cambiar el tipo de una columna, \
             indica cómo en la conversión (USING).",
        ),
        "42830" => Some("La columna referenciada no es clave primaria ni tiene una restricción única."),
        "42601" => Some("La expresión tiene un error de sintaxis."),
        _ => None,
    };

    let mut parts = Vec::new();

    if let Some(headline) = headline {
        parts.push(headline.to_owned());
    }

    parts.push(if headline.is_some() {
        format!("PostgreSQL dice: {}.", db.message.trim_end_matches('.'))
    } else {
        db.message.clone()
    });

    if let Some(detail) = &db.detail {
        parts.push(format!("Detalle: {detail}"));
    }

    if let Some(hint) = &db.hint {
        parts.push(format!("Sugerencia: {hint}"));
    }

    parts.join(" ")
}

/// A statement PostgreSQL refused, shown on the form where the person can correct it. A failure that isn't
/// the statement's fault, such as a lost connection, stays an error.
pub fn refused(error: Error, field: &str) -> laravel::Error {
    let message = match &error {
        Error::Db(db) => explain(db),
        Error::Invalid(message) => format!("Valor no válido: {message}."),
        _ => return error.into(),
    };
    let mut errors = InvalidInput::new();

    errors.add(field, message);

    errors.into()
}

/// What went wrong, as a sentence for the page that couldn't show what it was asked for. A failure that isn't
/// the statement's fault, such as a lost connection, stays an error.
pub fn message(error: Error) -> Result<String, laravel::Error> {
    match &error {
        Error::Db(db) => Ok(explain(db)),
        Error::Invalid(message) => Ok(format!("Valor no válido: {message}.")),
        _ => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(code: &str, message: &str) -> DbError {
        DbError {
            message: message.to_owned(),
            code: code.to_owned(),
            detail: None,
            hint: None,
            position: None,
        }
    }

    #[test]
    fn one_object_is_confirmed_by_its_name_and_several_by_a_word() {
        let one = vec!["orders".to_owned()];
        let two = vec!["a".to_owned(), "b".to_owned()];

        assert_eq!(confirmation(&one, "vaciar"), "orders");
        assert_eq!(confirmation(&two, "vaciar"), "vaciar");
        assert_eq!(confirmation(&[], "vaciar"), "vaciar");
    }

    #[test]
    fn blank_fields_are_not_given() {
        assert_eq!(filled(&None), None);
        assert_eq!(filled(&Some("  ".to_owned())), None);
        assert_eq!(filled(&Some(" app ".to_owned())), Some("app".to_owned()));
    }

    #[test]
    fn known_causes_get_a_spanish_headline_and_the_servers_words() {
        let text = explain(&db("42P04", "database \"x\" already exists"));

        assert!(
            text.starts_with("Ya existe una base de datos con ese nombre."),
            "{text}"
        );
        assert!(text.contains("database \"x\" already exists"), "{text}");
    }

    #[test]
    fn a_foreign_key_says_which_end_refused() {
        let referencing = explain(&db(
            "23503",
            "insert or update on table \"visits\" violates foreign key constraint \"visits_city_id_fkey\"",
        ));
        let referenced = explain(&db(
            "23503",
            "update or delete on table \"cities\" violates foreign key constraint \"visits_city_id_fkey\" on table \"visits\"",
        ));

        assert!(referencing.starts_with("Ese valor no existe"), "{referencing}");
        assert!(referenced.starts_with("Otras filas"), "{referenced}");
    }

    #[test]
    fn a_check_refusal_says_whether_it_was_about_stored_rows() {
        let headline = |message: &str| explain(&db("23514", message));

        assert!(
            headline("updated partition constraint for default partition \"o\" would be violated by some row")
                .starts_with("La partición por defecto")
        );
        assert!(
            headline("partition constraint of relation \"p\" is violated by some row").starts_with("La tabla tiene")
        );
        assert!(
            headline("column \"email\" of table \"c\" contains values that violate the new constraint")
                .starts_with("Hay datos guardados")
        );
        assert!(headline("new row for relation \"c\" violates check constraint \"c_check\"").starts_with("La fila"));
    }

    #[test]
    fn unknown_causes_keep_the_servers_message_with_detail_and_hint() {
        let error = DbError {
            detail: Some("1 other session".to_owned()),
            hint: Some("use template0".to_owned()),
            ..db("XX000", "boom")
        };

        assert_eq!(
            explain(&error),
            "boom Detalle: 1 other session Sugerencia: use template0"
        );
    }
}
