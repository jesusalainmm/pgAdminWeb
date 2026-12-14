# Guía de usuario de PostgreAdmin

PostgreAdmin administra servidores PostgreSQL 17, 18 y 19 desde el navegador. Todo lo que hagas lo hace PostgreSQL con **tu rol**: si no tienes un permiso, la operación se rechaza y verás el motivo.

## Entrar

En la pantalla de acceso escribe **Host**, **Puerto**, **Usuario** y **Contraseña** de PostgreSQL. En **Opciones avanzadas** puedes indicar la **Base de datos** y el **Modo SSL**. Sin base de datos se usa la primera a la que puedas entrar.

Tras varios intentos fallidos hay que esperar un minuto.

## Usuarios root y conexiones

Si tu rol es superusuario (o pertenece a un rol que el administrador haya marcado como root), tienes además la vista de **Conexiones**:

- **Nueva conexión**: servidor local o remoto, con nombre, color y carpeta. La contraseña se guarda cifrada, o se pide al conectar.
- **SSL**: elige el modo y, si hace falta, el certificado de la autoridad y el de cliente.
- **TCP/IP sobre SSH**: escribe los datos del servidor SSH y pulsa **Leer del servidor** para obtener su huella. Confírmala solo si coincide con la que te dio quien administra ese servidor.

Al conectar, **la sesión cambia a esa conexión**: siempre trabajas con una sola. La conexión *Principal* es la tuya de acceso.

## Moverse

El panel izquierdo es un árbol: bases de datos, esquemas y objetos. En pantallas pequeñas se abre con el botón de menú. Arriba aparecen la ruta en la que estás y las pestañas de ese nivel:

| Nivel | Pestañas principales |
|---|---|
| Servidor | Bases de datos, SQL, Actividad, Roles, Configuración, Extensiones, Tablespaces, Codificaciones, Exportar, Importar |
| Base de datos | Estructura, SQL, Exportar, Importar, Operaciones, Privilegios, Rutinas, Tipos, Replicación, Datos externos, Diseñador, Constructor |
| Esquema | Estructura, SQL, Exportar, Privilegios, Operaciones |
| Tabla o vista | Examinar, Estructura, SQL, Buscar, Insertar, Exportar, Importar, Operaciones |

El botón de tema permite claro, oscuro o el del sistema.

## Trabajar con filas

- **Examinar** muestra las filas, con paginación, orden (con Mayús se añaden criterios) y filtros.
- **Editar en la celda**: doble clic o F2; Enter guarda y Esc cancela. Hace falta que la tabla tenga clave primaria o una clave única sin nulos.
- **Claves foráneas**: el campo ofrece los valores de la tabla referenciada. Si son más de 10, escribe para buscar; al confirmar se comprueba que el valor existe.
- **Buscar** arma un filtro por columnas y te lleva a Examinar.

## Cambiar la estructura

En **Estructura** de una tabla se añaden, modifican y eliminan columnas, índices y restricciones. **Nueva tabla** está en la página del esquema. Las vistas, secuencias, triggers, políticas y particiones tienen su sección en la página del objeto.

Las acciones destructivas piden confirmación, a menudo escribiendo el nombre. **CASCADE** elimina también lo que dependa del objeto: léelo antes de marcarlo.

## Editor SQL

- **Ctrl+Enter** ejecuta lo seleccionado, o todo el texto.
- Cada pestaña del navegador tiene su propia conexión, así que puedes abrir una transacción con `BEGIN` y seguirla. El indicador dice si hay transacción abierta o con error. Una transacción olvidada se cierra a los 15 minutos.
- **Explicar** muestra el plan; **Analizar** ejecuta la consulta para medirla y después lo deshace.
- **Filas** y **Tiempo límite** acotan lo que se trae y lo que puede tardar.
- **Historial** y **Marcadores** guardan tus consultas. Las contraseñas se quitan del historial.
- Los resultados de una sola tabla con su clave se pueden editar.

`DROP`, `TRUNCATE` y `DELETE` o `UPDATE` sin `WHERE` piden confirmación. Es una ayuda para evitar descuidos, no un control de permisos.

## Exportar e importar

- **Exportar**: CSV, JSON, sentencias `INSERT` o volcado completo con `pg_dump`. En el servidor también los roles y tablespaces. En el editor, el botón **Exportar** de un resultado vuelve a ejecutar la consulta: no incluye cambios sin confirmar.
- **Importar SQL**: admite los volcados de texto de `pg_dump`, no su formato `custom`.
- **Importar CSV** (en tablas): asigna las columnas; entra todo o nada. Vaciar la tabla antes pide escribir su nombre.

Una importación sigue aunque cambies de página, y se puede cancelar.

## Vigilar y diseñar

- **Actividad**: sesiones, bloqueos, estadísticas y replicación. Puedes cancelar la consulta de una sesión o terminarla si tu rol lo permite.
- **Diseñador**: diagrama de tablas y relaciones. Las posiciones que elijas se recuerdan, y arrastrando entre columnas se crea una clave foránea.
- **Constructor**: eliges tablas, columnas, filtros y orden, y genera la consulta en el editor. No la ejecuta por ti.

## Auditoría

Si el administrador la activa, los usuarios root ven la pestaña **Auditoría**: accesos, intentos fallidos y operaciones que modifican o exportan datos en el servidor con el que entraron, con la opción de filtrar por usuario y por fallos. No guarda contraseñas, valores de filas ni el texto de las consultas.

## Sesión

Tras un rato sin uso se cierran las conexiones y se vuelven a abrir solas en la siguiente acción. Si otra pestaña cambió de conexión, esta se recarga para no mezclar servidores. Al terminar en un equipo compartido, usa **Cerrar sesión**, en el menú de la conexión.
