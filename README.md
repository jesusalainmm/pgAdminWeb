# PostgreAdmin

Gestor web de PostgreSQL 17, 18 y 19, con la forma de trabajar de phpMyAdmin y parte de lo que ofrece pgAdmin.

Se entra con un usuario de PostgreSQL: no hay cuentas propias de la aplicación. Los permisos son los que ese rol tiene en el servidor.

## Qué hace

- Árbol de bases, esquemas y objetos; estructura, datos y operaciones de cada nivel.
- Examinar, insertar, editar (también en la propia celda) y buscar filas, con ayuda para las claves foráneas.
- Editor SQL con autocompletado, transacciones, `EXPLAIN`, historial y marcadores.
- Importar CSV y SQL; exportar a CSV, JSON, `INSERT` y `pg_dump`.
- Vistas, funciones, secuencias, tipos, triggers, seguridad por filas, particiones, replicación y datos externos.
- Actividad del servidor, diagrama de relaciones y constructor de consultas.
- Conexiones guardadas a otros servidores, con SSL y túnel SSH (usuarios root).
- Auditoría opcional, tema claro u oscuro y uso desde móvil.

## Documentación

- [Guía de usuario](docs/guia-de-usuario.md)
- [Despliegue en producción](docs/despliegue.md)

## Desarrollo

Requisitos: Rust 1.99 o superior, Node 22.18 o superior, Docker (para los servidores de prueba) y, para los volcados completos, `pg_dump` 19.

```bash
cp .env.example .env
cargo run -- key:generate
npm ci
cargo run -- migrate
docker compose -f docker/compose.yml up -d --wait
npm run dev
```

La aplicación queda en <http://localhost:8081>. Los servidores de prueba escuchan solo en la propia máquina; sus puertos y usuarios están en [docker/compose.yml](docker/compose.yml).

| Orden | Qué comprueba |
|---|---|
| `cargo test --workspace` | Motor y aplicación contra los servidores de prueba |
| `cargo test --workspace --lib` | Solo las pruebas unitarias, sin servidores |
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

Las decisiones de diseño y las reglas que sorprenden están en [CLAUDE.md](CLAUDE.md). El framework es [Laravel para Rust](https://laravel.com/rust/docs).

## Licencia

[Apache 2.0](LICENSE).

### Marcas

PostgreSQL y el logotipo del elefante (Slonik) son marcas registradas de la PostgreSQL Community Association of Canada ([política de marcas](https://www.postgresql.org/about/policies/trademarks/)). El elefante se usa como icono de la aplicación ([public/favicon.ico](public/favicon.ico)) y no está cubierto por la licencia Apache 2.0 de este proyecto. PostgreAdmin es un proyecto independiente, sin afiliación ni respaldo de esa asociación.
