@AGENTS.md

# PostgreAdmin: gestor web de PostgreSQL 17, 18 y 19

Clon web de phpMyAdmin para PostgreSQL (con lo útil de pgAdmin). Stack: **Laravel Rust 0.3 (beta)** + Inertia 3 + React 19 + TypeScript + Tailwind 4 + Headless UI. Referencias de solo lectura: `D:\www\phpMyAdmin` (funciones y UX; es GPL-2.0, no copiar código) y `D:\www\postgresqlweb` (MVP anterior en PHP: login, árbol, editor SQL).

## Decisiones de producto

- **Login con credenciales de PostgreSQL** (host, puerto, usuario, contraseña), no hay cuentas propias de la app.
- **La base de datos es opcional** en el login y en los perfiles de conexión. Vacía, `ActiveConnection::open` prueba `postgres`, `template1` y la que se llame como el usuario, y se queda con la primera a la que el rol pueda entrar (solo salta con `3D000`, `42501` o `28000`; una contraseña errónea no se reintenta). Una base escrita a mano nunca se sustituye. En la SQLite un perfil sin base guarda `""`.
- **Root** = superusuario (`rolsuper`) o miembro de un rol de `PGWEB_ROOT_ROLES`. Entra por defecto con su propia conexión y es el único que ve la **vista general de conexiones** (estilo Workbench/WordPress): crea perfiles locales o remotos y al elegir uno **la sesión cambia a esa conexión**. Solo hay una conexión activa a la vez.
- **No root**: solo su propia conexión; sin vista general ni acceso a otras sesiones (403).
- Los perfiles viven en la **SQLite interna** (`storage/app/database.sqlite`), con contraseñas y claves privadas SSL cifradas con `APP_KEY` (los certificados públicos van en claro, como texto PEM en la misma tabla, no en disco). Nunca se guardan en claro ni se escriben en logs. Un perfil sin contraseña guardada la pide al abrirlo y la conserva cifrada en la sesión solo para reconectar.
- Conexiones remotas: TCP/IP + SSL/TLS (`disable`, `allow`, `prefer`, `require`, `verify-ca`, `verify-full`). Túnel SSH en la Fase 9.
- Tema claro / oscuro / sistema, sin parpadeo al cargar. Interfaz responsive (móvil, tableta y escritorio).

## Arquitectura

- `crates/pg_engine`: todo lo que habla con los PostgreSQL gestionados (conexión, TLS, catálogo, DDL, ejecución, COPY). **No depende del framework web**; así la beta de Laravel Rust no la arrastra.
- `src/`: capa web (rutas, handlers, middleware, modelos de la SQLite interna). La capa `db` del framework se usa solo para la SQLite interna.
- Catálogo siempre por `pg_catalog`, nunca `information_schema`. Las diferencias entre 17, 18 y 19 se aíslan en `capabilities` (según `server_version_num`).
- El registro de conexiones vive en memoria del proceso: se despliega **una sola instancia** (o sticky sessions). La sesión guarda las credenciales cifradas, así que tras un reinicio o una limpieza por inactividad (`PGWEB_IDLE_MINUTES`) la siguiente petición reconecta sola (`Connections::current`).
- `src/connections.rs` es el servicio de conexiones por sesión; los middleware `ensure_connected`, `ensure_root` y `redirect_if_connected` están en `src/http/middleware/connection.rs`. Un `connection epoch` en las props compartidas hace que una pestaña que quedó en la conexión anterior reciba 409 y recargue.
- **Navegación (Fase 2)**: `pg_engine::catalog` lista bases, esquemas, conteos por tipo y objetos (paginados y filtrables en el servidor). Los endpoints JSON del árbol viven bajo `/tree/databases/...` y las páginas de nivel en `/databases/{db}`, `/databases/{db}/schemas/{schema}` y `/databases/{db}/schemas/{schema}/{kind}/{name}`; cada página manda una prop `nav` (`database`, `schema`, `kind`, `object`) que usan el árbol, las migas y las pestañas. El registro limita a 12 pools por conexión (LRU).
- **Nivel servidor (Fase 3)**: `pg_engine::server` (`databases`, `roles`, `settings`, `extensions`, `tablespaces`, `encodings`) y las páginas `/` (bases de datos), `/roles`, `/settings`, `/extensions?database=`, `/tablespaces` y `/encodings`. No usan `ensure_root`: PostgreSQL aplica los permisos y su rechazo se muestra dentro del diálogo (`http::postgres::refused` lo convierte en error de validación del campo `form`/`confirm`/`value`; `explain` lo traduce). Las contraseñas de roles viajan como verificador SCRAM-SHA-256 calculado en el cliente (`postgres-protocol`), nunca en claro en la sentencia ni en los logs del servidor. Eliminar bases, roles y extensiones exige escribir el nombre (`ConfirmDialog requireText`; el servidor vuelve a comprobar `confirm`). `ALTER SYSTEM` divide los parámetros de lista (`search_path`, `shared_preload_libraries`…) en un literal por elemento. Tests: `crates/pg_engine/tests/server_admin.rs` (PG 17/18/19) y `tests/server_level.rs`. Un `DROP DATABASE` con sesiones ajenas tarda ~5 s en fallar (`55006`): no reintentar. Tras cualquier petición que modifica datos el árbol vuelve a pedir la lista de bases (`useNavTree`); cuando lleguen DDL de esquemas y tablas (Fase 4–5) habrá que refrescar también esas ramas.
- **Nivel base de datos y esquema (Fase 4)**: `pg_engine::{schemas, relations, privileges, ddl}` y `server::databases::{get, rename, set_owner, set_comment}`. Páginas: `/databases/{db}` (esquemas con dueño, conteos y tamaño; alta y baja con confirmación escrita y `CASCADE` opcional), `…/operations` y `…/privileges` en base y esquema, y `…/schemas/{schema}` (estructura: tablas, vistas, vistas materializadas, tablas foráneas y secuencias, con filtro por tipo y nombre, paginación de 50 y selección múltiple). Las acciones masivas van por `POST …/truncations` y `DELETE …/relations` (todo o nada en una sola transacción; se confirma con el nombre si es uno y con la palabra `vaciar` / `eliminar` si son varios, y el servidor lo vuelve a comprobar) y el script CREATE por `GET …/ddl?names=[…]` (JSON; sin `names`, todo el esquema; incluye las secuencias de las columnas `serial`). Reglas que sorprenden: renombrar una base se hace desde otra conexión del pool (`active.client(None)`) tras `release_database`, y se rechaza para la base con la que inició la sesión; copiar una base (`CREATE DATABASE … TEMPLATE`) falla tras ~5 s con `55006` si hay otras sesiones en ella; `GRANT`/`REVOKE` de quien no puede solo avisa, así que `privileges::apply` relee y devuelve `01007` si no cambió todo; el DDL generado (`ddl::Script::combine`) ordena secuencias → tablas → particiones → vistas → vistas materializadas y se prueba con una ida y vuelta (borrar y volver a ejecutar) en PG 17/18/19. Tests: `crates/pg_engine/tests/structure.rs` y `tests/database_level.rs`. Tras cualquier escritura el árbol recarga las ramas que tenía abiertas (`refreshLoaded` en `useNavTree`).
- **Frontend**: `AppShell` es el layout persistente de todas las páginas salvo `Auth/*` (se asigna en `resources/js/app.tsx`); se remonta cuando cambia el `epoch`, así el árbol no muestra datos de la conexión anterior. El árbol es perezoso (`components/tree/useNavTree.ts`) y las pestañas por nivel están en `lib/navigation.ts` (las que no tienen `href` son fases futuras). Tema claro/oscuro/sistema en `localStorage` (`appearance`), aplicado antes del primer pintado por el script de `resources/views/app.html`; fuentes del sistema (sin CDN). React Compiler activo en `vite.config.ts`.
- Plan completo y fases: `C:\Users\jesus\.claude\plans\vamos-a-crear-un-enchanted-widget-of-69a56fbe-1ca1-477b-9dab-55e326c2d71c.md`.

## Entorno de desarrollo

- App en `http://localhost:8081` (`SERVER_PORT` en `.env`; el 8000 lo usa el Apache de XAMPP). Vite elige solo un puerto libre (el 5173 también suele estar ocupado).
- Servidores de prueba con `docker compose -f docker/compose.yml up -d --wait`: pg17 `:5417`, pg18 `:5418`, pg19 `:5419` y pgssl `:5420` (usuario `postgres` / `postgres`; roles `app_user` y `certuser`). El PostgreSQL 19 local del sistema (`:5432`) no se usa en los tests.
- Configuración propia en `.env` (sección `Pgweb`, `src/config/pgweb.rs`): `PGWEB_DEFAULT_HOST`, `PGWEB_DEFAULT_PORT`, `PGWEB_ALLOWED_LOGIN_HOSTS` (vacío = solo el host por defecto), `PGWEB_ALLOWED_PROFILE_HOSTS` (vacío = cualquiera), `PGWEB_ROOT_ROLES`, `PGWEB_IDLE_MINUTES`.
- Las pruebas de `tests/` y `crates/pg_engine/tests/` necesitan los servidores Docker; `cargo test --workspace --lib` corre solo las unitarias. Con `PGWEB_TEST_PG_URL=postgres://postgres:postgres@127.0.0.1:5418/postgres` se prueba contra una sola versión.
- Comandos: `npm run dev` (servidor + cola + Vite), `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt`, `npm run types:check`, `npm run check`, `npm run build`.
- Node 22.14 muestra avisos `EBADENGINE` (el proyecto pide ≥ 22.18) pero funciona; conviene actualizarlo.
- Antes de usar una API del framework, leer sus docs exactos: `node .agents/skills/writing-laravel-rust-apps/scripts/docs-path.mjs`.

## Calidad del código

- Todo código nuevo debe ser eficiente, robusto y libre de errores predecibles.
- Comentar solo lo no obvio: restricciones ocultas, workarounds o comportamientos sorpresivos.
- Cada fase termina con pruebas en verde (`cargo test`, `npm run check`) y una demo navegable. Probar contra PG 17, 18 y 19, no solo contra uno.

## Seguridad

- Los valores siempre van como parámetros (`$n`); los identificadores siempre pasan por `quote_ident` en el servidor. Nunca concatenar SQL con datos del usuario ni armar identificadores en el cliente.
- Sentencias destructivas (`DROP`, `TRUNCATE`, `DELETE`/`UPDATE` sin `WHERE`) piden confirmación explícita.
- Validar y limitar toda entrada: host y puerto de las conexiones (`PGWEB_ALLOWED_LOGIN_HOSTS`), tamaños de subida, límites de filas y tiempos de espera.
- Cifrar con `APP_KEY` las credenciales guardadas; redactar contraseñas en errores y logs; regenerar la sesión al iniciar sesión y al cambiar de conexión.
- Limitar intentos de login (`Throttle`) y mantener CSRF, cabeceras de seguridad y CSP.
- No incluir secretos reales en el repositorio: `.env` y `docker/certs/` están ignorados; los de `docker/` son de prueba y solo escuchan en loopback.

## Cómo trabajar

- Si algo no está claro, **preguntar antes de generar código**; es mejor aclarar que entregar algo incorrecto.
- Si lo pedido es inseguro, no es posible o va contra buenas prácticas, explicarlo y proponer alternativas.
- Dar siempre recomendaciones de implementación y seguridad, aunque no se pidan.
