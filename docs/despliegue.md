# Despliegue de PostgreAdmin

Guía para poner PostgreAdmin en producción con Docker, en Linux o en Windows (Docker Desktop).

**Se despliega una sola instancia.** Las conexiones abiertas con los servidores viven en la memoria del proceso y los datos propios de la aplicación en SQLite, así que no admite varias réplicas detrás de un balanceador sin sesiones fijas.

## Qué contiene la imagen

- El binario de la aplicación, sus recursos (`public/`) y la vista raíz (`resources/views/`).
- `pg_dump` y `pg_dumpall` de PostgreSQL 19, que sirven para volcar servidores 17, 18 y 19.
- Un usuario sin privilegios (`pgweb`) y un volumen en `/app/storage` para la base interna SQLite.

Al arrancar, el contenedor aplica las migraciones pendientes y sirve en el puerto 8000. No hace falta un worker de colas ni tareas programadas.

## Primera puesta en marcha

Desde la raíz del repositorio:

```bash
cp docker/production/env.example docker/production/.env
docker build -t pgadminweb .
docker run --rm pgadminweb key:generate --show
```

Pega la clave en `APP_KEY` dentro de `docker/production/.env`, ajusta el resto y arranca:

```bash
docker compose -f docker/production/compose.yml up -d
docker compose -f docker/production/compose.yml ps
```

El servicio debe quedar en estado `healthy`. Con la configuración por defecto se entra en <http://localhost:8000> y solo desde la propia máquina.

Guarda una copia de `APP_KEY` en un lugar aparte. Con ella se cifran las contraseñas guardadas: si se pierde, no se pueden recuperar.

## Variables

| Variable | Para qué | Por defecto |
|---|---|---|
| `APP_KEY` | Clave de cifrado. Obligatoria. | — |
| `APP_URL` | Dirección que se escribe en el navegador. La aplicación solo responde a ese nombre (y a sus subdominios). | `http://localhost:8000` en el ejemplo |
| `PGWEB_DEFAULT_HOST`, `PGWEB_DEFAULT_PORT` | Servidor propuesto en la pantalla de acceso. | `host.docker.internal`, `5432` en el ejemplo |
| `PGWEB_ALLOWED_LOGIN_HOSTS` | Servidores a los que se puede entrar desde la pantalla de acceso (nombres, `*.ejemplo.com` o `*`). | Solo el servidor por defecto |
| `PGWEB_ALLOWED_PROFILE_HOSTS` | Servidores que un usuario root puede guardar como conexiones. Por SSH se comprueba el servidor SSH. | Cualquiera |
| `PGWEB_ROOT_ROLES` | Roles que cuentan como root además de los superusuarios, p. ej. `rds_superuser`. | — |
| `PGWEB_IDLE_MINUTES` | Minutos sin uso tras los que se cierran las conexiones de una sesión. | `30` |
| `PGWEB_MAX_IMPORT_MB` | Archivo más grande que se puede importar (máximo 256). Se carga entero en memoria. | `64` |
| `PGWEB_AUDIT` | Activa el registro de auditoría. | `false` |
| `PGWEB_AUDIT_DAYS` | Días que se conserva. | `90` |
| `PGWEB_TRUSTED_PROXIES` | Direcciones de tu proxy inverso, separadas por comas. | — |
| `PGWEB_BIND`, `PGWEB_PORT` | Dónde publica el puerto `compose.yml`. | `127.0.0.1`, `8000` |
| `PGWEB_DOMAIN` | Dominio para `compose.https.yml`. | — |

Después de cambiar `.env`: `docker compose -f docker/production/compose.yml up -d`.

## Llegar a los servidores PostgreSQL

La aplicación corre dentro de un contenedor, así que **`localhost` y `127.0.0.1` apuntan al propio contenedor**, no a tu máquina. Se configura en `docker/production/.env`:

```ini
# El que aparece escrito en la pantalla de acceso.
PGWEB_DEFAULT_HOST=host.docker.internal
PGWEB_DEFAULT_PORT=5432
# Todos los que se pueden escribir ahí, separados por comas.
PGWEB_ALLOWED_LOGIN_HOSTS=host.docker.internal,192.168.1.50,db.ejemplo.com
```

Se aplica con `docker compose -f docker/production/compose.yml up -d`.

| Dónde está PostgreSQL | Host que se escribe |
|---|---|
| En la misma máquina que Docker, sin contenedor | `host.docker.internal` |
| En otro equipo de la red o en Internet | Su IP o su nombre |
| En otro contenedor | El nombre del servicio, con ambos en una misma red de Docker |

`PGWEB_ALLOWED_LOGIN_HOSTS` solo limita la pantalla de acceso. Un usuario root puede además guardar servidores en **Conexiones → Nueva conexión**, limitados por `PGWEB_ALLOWED_PROFILE_HOSTS` (vacío: cualquiera).

### En el servidor PostgreSQL

Para aceptar conexiones que no vienen de su propia máquina:

- `postgresql.conf`: `listen_addresses` con una dirección alcanzable (`'*'` o la IP de la red).
- `pg_hba.conf`: una línea para la dirección de quien conecta, con `scram-sha-256`. Si falta, el error «no pg_hba.conf entry» indica qué dirección ve el servidor.
- El cortafuegos debe permitir el puerto.

Con Docker Desktop (Windows, Mac), un PostgreSQL local suele responder en `host.docker.internal` sin cambios. En Linux las conexiones llegan desde la red de Docker (normalmente dentro de `172.16.0.0/12`).

Hacia servidores de otra máquina usa SSL (`verify-full` siempre que puedas) o, en las conexiones guardadas, un túnel SSH.

## HTTPS

No publiques la aplicación fuera de la máquina sin HTTPS: por ella viajan contraseñas de PostgreSQL.

### Con Caddy (certificado automático)

El dominio debe apuntar a la máquina y los puertos 80 y 443 estar abiertos. En `.env`:

```ini
APP_URL=https://pgadmin.ejemplo.com
PGWEB_DOMAIN=pgadmin.ejemplo.com
```

```bash
docker compose -f docker/production/compose.yml -f docker/production/compose.https.yml up -d
```

El puerto 8000 deja de publicarse y solo se entra por Caddy.

### Con tu propio proxy inverso

- `APP_URL` con `https://` y el mismo nombre que usa el navegador.
- `PGWEB_TRUSTED_PROXIES` con la dirección desde la que el proxy llama a la aplicación; sin ella, el límite de intentos de acceso y la auditoría ven la IP del proxy.
- El proxy debe reenviar la cabecera `Host`.
- Permite cuerpos tan grandes como `PGWEB_MAX_IMPORT_MB` y peticiones de hasta 10 minutos (en nginx, `client_max_body_size` y `proxy_read_timeout`).

## Copias de seguridad

Todo lo propio de la aplicación (conexiones guardadas, historial, marcadores, posiciones del diseñador, auditoría y sesiones) está en el volumen `storage`. Los datos de tus servidores PostgreSQL no se guardan ahí.

Copiar, con la aplicación parada para que SQLite quede coherente:

```bash
docker compose -f docker/production/compose.yml stop app
docker compose -f docker/production/compose.yml cp app:/app/storage ./copia-storage
docker compose -f docker/production/compose.yml start app
```

Restaurar:

```bash
docker compose -f docker/production/compose.yml stop app
docker run --rm --user root --entrypoint sh -v pgadminweb-prod_storage:/datos -v ./copia-storage:/copia:ro pgadminweb -c "rm -f /datos/app/database.sqlite-wal /datos/app/database.sqlite-shm && cp -a /copia/. /datos/ && chown -R pgweb:pgweb /datos && chmod -R u=rwX,go= /datos"
docker compose -f docker/production/compose.yml start app
```

La copia solo sirve junto con la misma `APP_KEY`.

## Actualizar

```bash
git pull
docker compose -f docker/production/compose.yml up -d --build
```

Si usas Caddy, añade el segundo `-f`. Las migraciones se aplican al arrancar. Haz antes una copia del volumen.

## Lista de seguridad

- HTTPS, y a ser posible accesible solo desde la red interna o una VPN.
- `PGWEB_ALLOWED_LOGIN_HOSTS` y `PGWEB_ALLOWED_PROFILE_HOSTS` con los servidores que de verdad se administran.
- Quien entra con un superusuario tiene control total del servidor PostgreSQL: usa roles con los permisos justos para el trabajo diario.
- Activa `PGWEB_AUDIT=true` si necesitas saber quién cambió qué.
- Reconstruye la imagen de vez en cuando para recibir los parches de Debian y de PostgreSQL (`docker build --pull --no-cache -t pgadminweb .`).

## Problemas frecuentes

| Síntoma | Causa habitual |
|---|---|
| Todas las páginas responden `400 Bad request` | La dirección del navegador no coincide con `APP_URL`. |
| El contenedor termina con «Falta APP_KEY» | No se rellenó `APP_KEY` en `.env`. |
| Tras iniciar sesión vuelve a la pantalla de acceso | `APP_URL` empieza por `https://` pero se entra por `http://`: la cookie solo viaja cifrada. |
| No conecta con un PostgreSQL de la misma máquina | `listen_addresses`, `pg_hba.conf` o el cortafuegos no admiten la red de Docker. |
| El acceso rechaza el servidor | Falta en `PGWEB_ALLOWED_LOGIN_HOSTS`. |

Los registros salen por la salida del contenedor: `docker compose -f docker/production/compose.yml logs -f app`.

## Sin Docker

Compila en la misma plataforma del servidor:

```bash
npm ci && npm run build
cargo build --release
```

En el servidor, en una misma carpeta: el binario `target/release/pgadminweb`, `public/` (sin el archivo `hot`), `resources/views/` y una carpeta `storage/app/` con permiso de escritura. Instala `pg_dump` 19 (o indica su ruta en `PGWEB_PG_DUMP`).

Define al menos `APP_ENV=production`, `APP_DEBUG=false`, `APP_KEY`, `APP_URL`, `DATABASE_URL=sqlite://storage/app/database.sqlite?mode=rwc&journal_mode=wal&busy_timeout=5000`, `SESSION_DRIVER=database`, `CACHE_STORE=database` y `LOG_CHANNEL=stderr`, además de las variables `PGWEB_*`. El binario escucha en `127.0.0.1:8000` (`SERVER_HOST`, `SERVER_PORT`).

```bash
./pgadminweb migrate --force
./pgadminweb
```

Ejecútalo bajo un gestor de procesos (systemd, o un servicio de Windows) con esa carpeta como directorio de trabajo.
