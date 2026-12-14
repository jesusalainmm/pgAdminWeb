//! The record of who signed in and what they changed, kept while `PGWEB_AUDIT` is on. It takes names of objects and
//! the first keyword of statements, never passwords, SQL text or row values.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use laravel::prelude::*;

use crate::config::pgweb::Pgweb;
use crate::connections::{self, Connections};
use crate::models::{AuditEntry, AuditEvent};

const PRUNE_EVERY_SECONDS: u64 = 3_600;

static PRUNED_AT: AtomicU64 = AtomicU64::new(0);

/// Who is signed in on a session, and the connection they are working on.
pub struct Actor {
    /// "host:port" of the login's server.
    pub server: String,
    pub username: String,
    pub connection: String,
}

impl Actor {
    pub fn of(session: &Session, connections: &Connections) -> Option<Self> {
        let login = connections.principal(session).ok()?;
        let connection = connections::view(session)
            .map(|view| format!("{}@{}:{}", view.user, view.host, view.port))
            .unwrap_or_default();

        Some(Self {
            server: format!("{}:{}", login.host, login.port),
            username: login.user,
            connection,
        })
    }

    pub fn did(self, ip: impl ToString, action: impl Into<String>, succeeded: bool) -> AuditEvent {
        AuditEvent {
            server: self.server,
            username: self.username,
            ip: ip.to_string(),
            connection: self.connection,
            action: action.into(),
            succeeded,
            ..AuditEvent::default()
        }
    }
}

/// Writes `event` down when auditing is on. A record that can't be written is only warned about: what it describes
/// already happened.
pub async fn record(config: &Pgweb, event: AuditEvent) {
    if !config.audit {
        return;
    }

    if let Err(error) = AuditEntry::write(event).await {
        tracing::warn!(%error, "Could not write an audit entry");
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let last = PRUNED_AT.load(Ordering::Relaxed);

    if now.saturating_sub(last) >= PRUNE_EVERY_SECONDS
        && PRUNED_AT
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        && let Err(error) = AuditEntry::prune(config.audit_days).await
    {
        tracing::warn!(%error, "Could not prune the audit log");
    }
}

/// What a script did, as the first keyword of each statement and how many times: `SELECT ×2, UPDATE`.
pub fn statements<'a>(verbs: impl IntoIterator<Item = &'a str>) -> String {
    let mut counted: Vec<(&str, usize)> = Vec::new();

    for verb in verbs {
        match counted.iter_mut().find(|(seen, _)| *seen == verb) {
            Some((_, times)) => *times += 1,
            None => counted.push((verb, 1)),
        }
    }

    counted
        .into_iter()
        .map(|(verb, times)| match times {
            1 => verb.to_owned(),
            _ => format!("{verb} ×{times}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a request that changes something is called.
pub fn action(method: &str, path: &str) -> String {
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let relation = |part: &str| match (part, method) {
        ("rows", "POST") => Some("Insertar filas"),
        ("rows", "PUT") => Some("Editar filas"),
        ("rows", "DELETE") => Some("Borrar filas"),
        ("columns", "POST") => Some("Añadir columna"),
        ("columns", "PUT") => Some("Modificar columna"),
        ("columns", "DELETE") => Some("Eliminar columna"),
        ("indexes", "POST") => Some("Crear índice"),
        ("indexes", "PUT") => Some("Modificar índice"),
        ("indexes", "DELETE") => Some("Eliminar índice"),
        ("constraints", "POST") => Some("Añadir restricción"),
        ("constraints", "PUT") => Some("Modificar restricción"),
        ("constraints", "DELETE") => Some("Eliminar restricción"),
        ("triggers", "POST") => Some("Crear trigger"),
        ("triggers", "PUT") => Some("Modificar trigger"),
        ("triggers", "DELETE") => Some("Eliminar trigger"),
        ("policies", "POST") => Some("Crear política"),
        ("policies", "PUT") => Some("Modificar política"),
        ("policies", "DELETE") => Some("Eliminar política"),
        ("partitions", "POST") => Some("Añadir partición"),
        ("partitions", "DELETE") => Some("Quitar partición"),
        ("maintenance", _) => Some("Mantenimiento de tabla"),
        ("definition", _) => Some("Cambiar definición de vista"),
        ("refreshes", _) => Some("Refrescar vista materializada"),
        ("sequence", _) => Some("Cambiar secuencia"),
        ("security", _) => Some("Cambiar seguridad por filas"),
        ("exports", _) => Some("Exportar datos"),
        ("imports", _) => Some("Importar datos"),
        _ => None,
    };
    let verb = match method {
        "POST" => "Crear",
        "DELETE" => "Eliminar",
        _ => "Modificar",
    };
    let of = |noun: &str| format!("{verb} {noun}");

    match segments.as_slice() {
        ["logout"] => "Cerró la sesión".to_owned(),
        ["active-connection"] => "Cambiar de conexión".to_owned(),
        ["connections"] | ["connections", _] => of("conexión guardada"),
        ["connections", _, "copy"] => "Duplicar conexión guardada".to_owned(),
        ["activity", _, "cancellation"] => "Cancelar consulta de una sesión".to_owned(),
        ["activity", _] => "Terminar sesión".to_owned(),
        ["roles"] | ["roles", _] => of("rol"),
        ["settings", "reload"] => "Recargar configuración".to_owned(),
        ["settings", _] if method == "DELETE" => "Restablecer parámetro".to_owned(),
        ["settings", _] => "Cambiar parámetro".to_owned(),
        ["extensions"] | ["extensions", _] => of("extensión"),
        ["exports"] => "Exportar datos".to_owned(),
        ["imports", _] => "Cancelar importación".to_owned(),
        ["databases"] | ["databases", _] => of("base de datos"),
        ["databases", _, "copies"] => "Copiar base de datos".to_owned(),
        ["databases", _, "privileges"] | ["databases", _, "schemas", _, "privileges"] => {
            "Cambiar privilegios".to_owned()
        }
        ["databases", _, "exports"] => "Exportar datos".to_owned(),
        ["databases", _, "imports"] => "Importar datos".to_owned(),
        ["databases", _, "sql", "changes"] => "Editar un resultado".to_owned(),
        ["databases", _, "sql", "exports"] => "Exportar resultado".to_owned(),
        ["databases", _, "schemas"] | ["databases", _, "schemas", _] => of("esquema"),
        ["databases", _, "schemas", _, "truncations"] => "Vaciar tablas".to_owned(),
        ["databases", _, "schemas", _, "relations"] => "Eliminar objetos".to_owned(),
        ["databases", _, "schemas", _, "tables"] => "Crear tabla".to_owned(),
        ["databases", _, "schemas", _, "views"] => "Crear vista".to_owned(),
        ["databases", _, "schemas", _, "sequences"] => "Crear secuencia".to_owned(),
        ["databases", _, "schemas", _, _, _] => of("tabla u objeto"),
        ["databases", _, "schemas", _, _, _, part, ..] => match relation(part) {
            Some(named) => named.to_owned(),
            None => of("objeto de tabla"),
        },
        ["databases", _, "routines"] | ["databases", _, "routines", ..] => of("rutina"),
        ["databases", _, "types"] | ["databases", _, "types", ..] => of("tipo o dominio"),
        ["databases", _, "publications", ..] => of("publicación"),
        ["databases", _, "subscriptions", ..] => of("suscripción"),
        ["databases", _, "foreign-servers", _, "mappings"] => of("mapeo de usuario"),
        ["databases", _, "foreign-servers", _, "imports"] => "Importar tablas foráneas".to_owned(),
        ["databases", _, "foreign-servers", ..] => of("servidor externo"),
        _ => format!("{method} {path}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_named_by_what_they_change() {
        assert_eq!(action("POST", "/databases"), "Crear base de datos");
        assert_eq!(action("DELETE", "/databases/sales"), "Eliminar base de datos");
        assert_eq!(action("PUT", "/databases/a/schemas/b/tables/c/rows"), "Editar filas");
        assert_eq!(
            action("DELETE", "/databases/a/schemas/b/tables/c"),
            "Eliminar tabla u objeto"
        );
        assert_eq!(
            action("POST", "/databases/a/schemas/b/tables/c/columns"),
            "Añadir columna"
        );
        // A relation named like an action is still a relation.
        assert_eq!(
            action("PUT", "/databases/a/schemas/b/tables/rows"),
            "Modificar tabla u objeto"
        );
        assert_eq!(action("POST", "/something/new"), "POST /something/new");
    }

    #[test]
    fn statements_are_counted_by_their_keyword() {
        assert_eq!(statements(["SELECT", "UPDATE", "SELECT"]), "SELECT ×2, UPDATE");
        assert_eq!(statements([]), "");
    }
}
