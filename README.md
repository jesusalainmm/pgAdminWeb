# PostgreAdmin

[![CI](https://github.com/jesusalainmm/pgAdminWeb/actions/workflows/ci.yml/badge.svg)](https://github.com/jesusalainmm/pgAdminWeb/actions/workflows/ci.yml)

Gestor web de bases de datos **PostgreSQL 17, 18 y 19**. Toma la forma de trabajar de phpMyAdmin, muy conocida por quienes vienen de MySQL, y añade parte de lo que ofrece pgAdmin. Se usa desde el navegador, sin instalar nada en el equipo del usuario.

## Contenido

- [Qué hace](#qué-hace)
- [Instalación con Docker](#instalación-con-docker)
- [Instalación sin Docker](#instalación-sin-docker)
- [Cómo se usa](#cómo-se-usa)
- [Seguridad](#seguridad)
- [Desarrollo](#desarrollo)
- [Tecnologías](#tecnologías)
- [Comparación con pgAdmin](#comparación-con-pgadmin)
- [Limitaciones actuales](#limitaciones-actuales)
- [Contribuir](#contribuir)
- [Licencia y marcas](#licencia-y-marcas)

## Qué hace

- **Acceso:** se entra con un usuario de PostgreSQL; no hay cuentas propias de la aplicación. Cada persona puede hacer lo que su rol permita.
- **Navegación:** árbol de bases, esquemas y objetos, con pestañas por nivel (servidor, base, esquema y tabla).
- **Datos:** examinar, filtrar, insertar, copiar, editar (también en la propia celda) y eliminar filas. Las claves foráneas simples se eligen de la tabla referenciada.
- **Estructura:** gestión de bases, esquemas, tablas, columnas, índices, restricciones, vistas, funciones, secuencias, tipos, triggers, particiones y seguridad por filas.
- **SQL:** editor con autocompletado, transacciones, `EXPLAIN`, cancelación, historial y marcadores, además de un constructor de consultas.
- **Importar y exportar:** importa CSV y SQL; exporta a CSV, JSON, `INSERT` y `pg_dump`.
- **Administración:** roles, permisos, configuración, extensiones, tablespaces, replicación, datos externos, mantenimiento (`VACUUM`, `ANALYZE`, `REINDEX`) y actividad en vivo.
- **Diseño:** diagrama de relaciones en el que se crean claves foráneas arrastrando.
- **Conexiones:** los usuarios root (superusuarios) guardan perfiles de otros servidores, con SSL/TLS y túnel SSH.
- **Comodidad:** tema claro, oscuro o del sistema, uso desde móvil y auditoría opcional de cambios.

## Instalación con Docker

Es la forma recomendada, en Linux o en Windows (Docker Desktop).

**Requisitos:** Docker con Compose (`docker compose`), Git y un servidor PostgreSQL 17, 18 o 19 al que conectarse. La imagen no incluye ningún servidor.

### 1. Descargar y construir

```bash
git clone https://github.com/jesusalainmm/pgAdminWeb.git
cd pgAdminWeb
cp docker/production/env.example docker/production/.env
docker build -t pgadminweb .
docker run --rm pgadminweb key:generate --show
```

La primera construcción tarda varios minutos, porque compila la aplicación. El último comando muestra una clave que empieza por `base64:`.

### 2. Configurar

Edita `docker/production/.env` y completa al menos la clave:

```ini
APP_KEY=base64:la-clave-generada
APP_URL=http://localhost:8000
PGWEB_DEFAULT_HOST=host.docker.internal
PGWEB_DEFAULT_PORT=5432
```

Guarda una copia de `APP_KEY` en un lugar aparte: cifra las contraseñas guardadas y, si se pierde, no se pueden recuperar.

Si el puerto 8000 está ocupado, cambia a la vez `PGWEB_PORT` y `APP_URL` (por ejemplo, `8082` y `http://localhost:8082`).

### 3. Arrancar

```bash
docker compose -f docker/production/compose.yml up -d
docker compose -f docker/production/compose.yml ps
```

Cuando el servicio aparezca como `healthy`, abre <http://localhost:8000>. Con esta configuración solo se puede entrar desde la propia máquina. Las migraciones de la base interna se aplican solas al arrancar.

### Conectar con tu PostgreSQL

Dentro del contenedor, `localhost` y `127.0.0.1` son el propio contenedor, no tu equipo.

| Dónde está PostgreSQL | Host que se escribe |
|---|---|
| En la misma máquina que Docker, sin contenedor | `host.docker.internal` |
| En otro equipo de la red o en Internet | Su IP o su nombre |
| En otro contenedor | El nombre del servicio, con ambos en la misma red de Docker |

Para poder entrar en otros servidores además del propuesto, inclúyelos todos en `.env` y vuelve a ejecutar `up -d`:

```ini
PGWEB_ALLOWED_LOGIN_HOSTS=host.docker.internal,192.168.1.50,db.ejemplo.com
```

El servidor PostgreSQL también debe admitir la conexión (`listen_addresses`, `pg_hba.conf` y cortafuegos). Los detalles están en [Llegar a los servidores PostgreSQL](docs/despliegue.md#llegar-a-los-servidores-postgresql).

### Configuración principal

| Variable | Para qué | Valor inicial |
|---|---|---|
| `APP_KEY` | Clave de cifrado. Obligatoria. | vacío |
| `APP_URL` | Dirección que se escribe en el navegador; solo se responde a ese nombre | `http://localhost:8000` |
| `PGWEB_BIND`, `PGWEB_PORT` | Dónde se publica el puerto | `127.0.0.1`, `8000` |
| `PGWEB_DEFAULT_HOST`, `PGWEB_DEFAULT_PORT` | Servidor propuesto en la pantalla de acceso | `host.docker.internal`, `5432` |
| `PGWEB_ALLOWED_LOGIN_HOSTS` | Servidores permitidos en la pantalla de acceso | solo el propuesto |
| `PGWEB_ALLOWED_PROFILE_HOSTS` | Servidores que un usuario root puede guardar | cualquiera |
| `PGWEB_ROOT_ROLES` | Roles que cuentan como root además de los superusuarios | vacío |
| `PGWEB_AUDIT` | Registro de auditoría | `false` |

La lista completa está en [Variables](docs/despliegue.md#variables).

### Publicar con HTTPS

No publiques la aplicación fuera de la máquina sin HTTPS: por ella viajan contraseñas de PostgreSQL. El repositorio incluye Caddy, que obtiene el certificado automáticamente. El dominio debe apuntar a la máquina y los puertos 80 y 443 estar abiertos.

```ini
APP_URL=https://pgadmin.ejemplo.com
PGWEB_DOMAIN=pgadmin.ejemplo.com
```

```bash
docker compose -f docker/production/compose.yml -f docker/production/compose.https.yml up -d
```

Para usar tu propio proxy inverso, consulta [HTTPS](docs/despliegue.md#https).

### Actualizar, ver registros y detener

```bash
# Actualizar a la última versión
git pull
docker compose -f docker/production/compose.yml up -d --build

# Ver los registros
docker compose -f docker/production/compose.yml logs -f app

# Detener, conservando los datos
docker compose -f docker/production/compose.yml down
```

Si usas Caddy, añade el segundo `-f` a estos comandos. Antes de actualizar, haz una [copia de seguridad](docs/despliegue.md#copias-de-seguridad). Ten cuidado con `down -v`: borra también las conexiones guardadas, el historial y la auditoría.

Se despliega **una sola instancia**, porque las conexiones abiertas viven en la memoria del proceso.

### Problemas frecuentes

| Síntoma | Causa habitual |
|---|---|
| Todas las páginas responden `400 Bad request` | La dirección del navegador no coincide con `APP_URL`. |
| El contenedor termina con «Falta APP_KEY» | No se rellenó `APP_KEY` en `.env`. |
| Tras iniciar sesión vuelve a la pantalla de acceso | `APP_URL` empieza por `https://` pero se entra por `http://`. |
| No conecta con un PostgreSQL de la misma máquina | `listen_addresses`, `pg_hba.conf` o el cortafuegos no admiten la red de Docker. |
| El acceso rechaza el servidor | Falta en `PGWEB_ALLOWED_LOGIN_HOSTS`. |

## Instalación sin Docker

Se compila en la misma plataforma que el servidor, con Rust 1.99 o superior y Node 22.18 o superior:

```bash
npm ci && npm run build
cargo build --release
```

Los archivos que hay que copiar, las variables de entorno y el arranque están en [Sin Docker](docs/despliegue.md#sin-docker).

## Cómo se usa

### Entrar

Escribe **Host**, **Puerto**, **Usuario** y **Contraseña** de PostgreSQL. En **Opciones avanzadas** puedes indicar la base de datos y el modo SSL; sin base de datos se usa la primera a la que puedas entrar. Tras varios intentos fallidos hay que esperar un minuto.

### Moverse

El panel izquierdo es un árbol de bases, esquemas y objetos (en pantallas pequeñas se abre con el botón de menú). Arriba aparecen la ruta actual y las pestañas de ese nivel:

| Nivel | Pestañas |
|---|---|
| Servidor | Bases de datos, SQL, Actividad, Roles, Configuración, Extensiones, Tablespaces, Codificaciones, Exportar, Importar |
| Base de datos | Estructura, SQL, Exportar, Importar, Operaciones, Privilegios, Rutinas, Tipos, Replicación, Datos externos, Diseñador, Constructor |
| Esquema | Estructura, SQL, Exportar, Privilegios, Operaciones |
| Tabla o vista | Examinar, Estructura, SQL, Buscar, Insertar, Exportar, Importar, Operaciones |

### Trabajar con datos y estructura

- **Examinar** muestra las filas con paginación, orden y filtros.
- Para **editar en la celda**, haz doble clic o pulsa F2; Enter guarda y Esc cancela. La tabla necesita clave primaria o una clave única sin nulos.
- **Buscar** arma un filtro por columnas y te lleva a Examinar.
- En **Estructura** se añaden, modifican y eliminan columnas, índices y restricciones. **Nueva tabla** está en la página del esquema.
- Las acciones destructivas piden confirmación. **CASCADE** elimina también lo que dependa del objeto.

### Editor SQL

- **Ctrl+Enter** ejecuta lo seleccionado, o todo el texto.
- Cada pestaña del navegador tiene su propia conexión, así que puedes abrir una transacción con `BEGIN` y continuarla. Una transacción olvidada se cierra a los 15 minutos.
- **Explicar** muestra el plan; **Analizar** ejecuta la consulta para medirla y después la deshace.
- **Historial** y **Marcadores** guardan tus consultas.

### Exportar e importar

- **Exportar:** CSV, JSON, sentencias `INSERT` o volcado completo con `pg_dump`.
- **Importar SQL:** admite los volcados de texto de `pg_dump`, no su formato `custom`.
- **Importar CSV:** en una tabla, asignando columnas. Entra todo o nada.

### Otras conexiones (usuarios root)

En **Conexiones → Nueva conexión** se guarda un servidor local o remoto, con nombre, color, carpeta y SSL. Para llegar por **TCP/IP sobre SSH**, escribe los datos del servidor SSH, pulsa **Leer del servidor** y confirma la huella solo si coincide con la que te dio quien lo administra. Al conectar, la sesión cambia a esa conexión: siempre se trabaja con una sola.

La explicación de cada pantalla está en la [Guía de usuario](docs/guia-de-usuario.md).

## Seguridad

- Los permisos los aplica PostgreSQL según el rol con el que se entra.
- Las credenciales guardadas van cifradas con `APP_KEY`, y las contraseñas se quitan del historial de consultas.
- Hay límite de intentos de acceso, protección CSRF, política de contenido (CSP) y cabeceras de seguridad.
- Las operaciones destructivas piden confirmación; para eliminar bases, roles o columnas hay que escribir su nombre.
- La auditoría opcional registra accesos y cambios, sin guardar contraseñas, valores ni el texto de las consultas.
- El contenedor se ejecuta sin privilegios y con el sistema de archivos en solo lectura.

Recomendaciones para producción:

1. Usa HTTPS y, a ser posible, deja el acceso solo para la red interna o una VPN.
2. Limita `PGWEB_ALLOWED_LOGIN_HOSTS` y `PGWEB_ALLOWED_PROFILE_HOSTS` a los servidores que de verdad administras.
3. Para el trabajo diario usa roles con los permisos justos, no superusuarios.
4. Activa `PGWEB_AUDIT=true` si necesitas saber quién cambió qué.
5. Reconstruye la imagen periódicamente para recibir parches: `docker build --pull --no-cache -t pgadminweb .`

## Desarrollo

**Requisitos:** Rust 1.99 o superior, Node 22.18 o superior, Docker (para los servidores de prueba) y, para los volcados completos, `pg_dump` 19.

```bash
cp .env.example .env
cargo run -- key:generate
npm ci
cargo run -- migrate
docker compose -f docker/compose.yml up -d --wait
npm run dev
```

La aplicación queda en <http://localhost:8081>. Los servidores de prueba escuchan solo en la propia máquina; sus puertos y usuarios están en [docker/compose.yml](docker/compose.yml).

| Comando | Qué comprueba |
|---|---|
| `cargo test --workspace` | Motor y aplicación contra los servidores de prueba |
| `cargo test --workspace --lib` | Solo las pruebas unitarias, sin servidores |
| `cargo test -p pg_engine --test ssl -- --ignored` | Conexiones con TLS |
| `cargo clippy --workspace --all-targets -- -D warnings` | Lint de Rust |
| `cargo fmt` | Formato de Rust |
| `npm run check` y `npm run types:check` | Lint, formato y tipos del frontend |
| `npm run build` | Recursos de producción |

Con `PGWEB_TEST_PG_URL=postgres://…` las pruebas se ejecutan contra un solo servidor.

### Organización

| Carpeta | Contenido |
|---|---|
| `crates/pg_engine` | Todo lo que habla con los PostgreSQL administrados. No depende del framework web. |
| `src` | Capa web: rutas, handlers, middleware y modelos de la base interna |
| `resources/js` | Interfaz (Inertia, React, TypeScript, Tailwind) |
| `database/migrations` | Base interna SQLite |
| `docker` | Servidores de prueba y despliegue |
| `docs` | Guía de usuario y guía de despliegue |

Las decisiones de diseño y las reglas que sorprenden están en [CLAUDE.md](CLAUDE.md). El framework es [Laravel para Rust](https://laravel.com/rust/docs).

## Tecnologías

| Área | Herramientas |
|---|---|
| Servidor | Rust, Laravel para Rust 0.3 (beta) y Tokio |
| Conexión con PostgreSQL | tokio-postgres, deadpool, rustls (SSL) y russh (SSH) |
| Base interna | SQLite |
| Interfaz | Inertia 3, React 19, TypeScript, Tailwind CSS 4, Headless UI y Font Awesome |
| Editor y diagramas | CodeMirror 6, sql-formatter y React Flow |
| Construcción y calidad | Vite Plus, Cargo (pruebas, Clippy, rustfmt) y GitHub Actions |
| Despliegue | Docker, Docker Compose y Caddy (HTTPS opcional) |
| Desarrollo | Visual Studio Code y Claude Code (asistente de IA de Anthropic) |

Cuenta con más de 390 pruebas automatizadas, que la integración continua ejecuta contra PostgreSQL 17, 18 y 19.

## Comparación con pgAdmin

### Ventajas de PostgreAdmin

1. **Un solo acceso.** En modo servidor, pgAdmin pide primero una cuenta propia y después registrar cada servidor. En PostgreAdmin basta el usuario de PostgreSQL: no hay cuentas adicionales que crear ni mantener.
2. **Fácil de aprender** para quien conoce phpMyAdmin: mantiene las ideas de «Examinar», «Estructura», «Insertar» y «Operaciones».
3. **Pensado también para móvil y tableta**, mientras que pgAdmin está orientado a pantallas de escritorio.
4. **Despliegue sencillo:** el servidor es un único programa compilado en Rust con una base SQLite, en lugar de una aplicación Python. La imagen de Docker ya incluye `pg_dump` 19.

### Dónde pgAdmin sigue por delante

- Admite PostgreSQL 14 en adelante; PostgreAdmin, solo 17, 18 y 19.
- Tiene depurador de PL/pgSQL, comparador de esquemas, tareas programadas (pgAgent) y restauración de copias con `pg_restore`.
- Ofrece más formas de autenticación, como LDAP, OAuth2 y Kerberos.
- Es un producto maduro. PostgreAdmin es reciente y depende de un framework en beta.

## Limitaciones actuales

- Una sola instancia, sin réplicas.
- El túnel SSH está disponible en las conexiones guardadas, no en la pantalla de acceso.
- Todavía no se pueden crear restricciones `EXCLUDE`, cambiar la identidad o la expresión de una columna existente, copiar tablas, gestionar *event triggers* ni eliminar slots de replicación.
- Aún no existen la pestaña «Buscar» de una base de datos ni la pestaña «Privilegios» de una tabla.
- La importación de SQL no admite el formato `custom` de `pg_dump`.

## Contribuir

Para informar de un fallo o proponer una mejora, abre una [incidencia](https://github.com/jesusalainmm/pgAdminWeb/issues) con la versión de PostgreSQL y los pasos para reproducirlo. No incluyas contraseñas ni datos reales.

Antes de enviar un cambio, comprueba que pasan `cargo fmt`, `cargo clippy`, `cargo test --workspace`, `npm run check` y `npm run types:check`.

## Licencia y marcas

El código se distribuye bajo la licencia [Apache 2.0](LICENSE).

PostgreSQL y el logotipo del elefante (Slonik) son marcas registradas de la PostgreSQL Community Association of Canada ([política de marcas](https://www.postgresql.org/about/policies/trademarks/)). El elefante se usa como icono de la aplicación ([public/favicon.ico](public/favicon.ico)) y no está cubierto por la licencia Apache 2.0 de este proyecto. PostgreAdmin es un proyecto independiente, sin afiliación ni respaldo de esa asociación.
