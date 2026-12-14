import {
    faChevronDown,
    faLock,
    faLockOpen,
    faPlugCircleBolt,
    faRightFromBracket,
    faServer,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Menu, MenuButton, MenuItem, MenuItems } from '@headlessui/react';
import { Link, router, usePage } from '@inertiajs/react';

const itemClass =
    'flex w-full items-center gap-2 px-3 py-2 text-left text-gray-800 data-focus:bg-gray-100 dark:text-gray-100 dark:data-focus:bg-gray-700';

/** The active connection in the header, with its details and the way to change it or leave. */
export default function ConnectionChip() {
    const { connection, isRoot } = usePage().props;

    if (!connection) {
        return null;
    }

    return (
        <Menu as="div" className="relative min-w-0">
            <MenuButton
                className="flex max-w-full min-w-0 items-center gap-2 rounded bg-white/15 py-1 pr-2 pl-3 text-left text-white hover:bg-white/25 data-open:bg-white/25"
                style={connection.color ? { boxShadow: `inset 4px 0 0 ${connection.color}` } : undefined}
            >
                <FontAwesomeIcon icon={faServer} className="shrink-0" />
                <span className="min-w-0 leading-tight">
                    <span className="block truncate text-sm font-semibold">{connection.name}</span>
                    <span className="hidden truncate text-xs opacity-80 sm:block">
                        {connection.user}@{connection.host}:{connection.port} · PostgreSQL {connection.version}
                    </span>
                </span>
                {connection.readOnly && (
                    <span className="hidden shrink-0 rounded bg-yellow-400 px-1 text-xs font-medium text-gray-900 md:inline">
                        solo lectura
                    </span>
                )}
                <FontAwesomeIcon icon={faChevronDown} className="size-3 shrink-0 opacity-80" />
            </MenuButton>

            <MenuItems
                anchor="bottom start"
                className="z-50 mt-1 w-72 max-w-[calc(100vw-1rem)] rounded-md border border-gray-200 bg-white text-sm shadow-lg focus:outline-none dark:border-gray-700 dark:bg-gray-800"
            >
                <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 border-b border-gray-200 px-3 py-3 text-xs dark:border-gray-700">
                    <dt className="text-gray-500 dark:text-gray-400">Servidor</dt>
                    <dd className="break-all">
                        {connection.host}:{connection.port}
                    </dd>
                    {connection.via && (
                        <>
                            <dt className="text-gray-500 dark:text-gray-400">Túnel SSH</dt>
                            <dd className="break-all">{connection.via}</dd>
                        </>
                    )}
                    <dt className="text-gray-500 dark:text-gray-400">Usuario</dt>
                    <dd className="break-all">{connection.user}</dd>
                    <dt className="text-gray-500 dark:text-gray-400">Versión</dt>
                    <dd>PostgreSQL {connection.version}</dd>
                    <dt className="text-gray-500 dark:text-gray-400">Conexión</dt>
                    <dd>
                        <FontAwesomeIcon icon={connection.ssl ? faLock : faLockOpen} className="mr-1" />
                        {connection.ssl && 'Cifrada (SSL/TLS)'}
                        {!connection.ssl &&
                            (connection.via ? 'Sin SSL; cifrada solo hasta el servidor SSH' : 'Sin cifrar')}
                    </dd>
                    {connection.readOnly && (
                        <>
                            <dt className="text-gray-500 dark:text-gray-400">Modo</dt>
                            <dd>Solo lectura</dd>
                        </>
                    )}
                </dl>

                <div className="py-1">
                    {isRoot && (
                        <MenuItem>
                            <Link href="/connections" className={itemClass}>
                                <FontAwesomeIcon icon={faPlugCircleBolt} className="w-4 text-gray-500" />
                                Cambiar de conexión
                            </Link>
                        </MenuItem>
                    )}
                    <MenuItem>
                        <button type="button" onClick={() => router.post('/logout')} className={itemClass}>
                            <FontAwesomeIcon icon={faRightFromBracket} className="w-4 text-gray-500" />
                            Cerrar sesión
                        </button>
                    </MenuItem>
                </div>
            </MenuItems>
        </Menu>
    );
}
