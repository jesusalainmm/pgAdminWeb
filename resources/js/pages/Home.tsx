import { faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, Link, usePage } from '@inertiajs/react';
import { useState } from 'react';
import NewDatabaseDialog from '../components/server/NewDatabaseDialog';
import ConfirmDialog from '../components/ui/ConfirmDialog';
import { Button, Checkbox } from '../components/ui/form';
import { Card, PageHeader } from '../components/ui/PageHeader';
import { Badge, EmptyRow, SearchBox, Table, Tbody, Td, Th, Thead } from '../components/ui/Table';
import { formatBytes } from '../lib/format';
import { urls } from '../lib/navigation';
import { useVisit } from '../lib/useVisit';
import type { DatabaseEntry, DatabaseOptions, ServerInfo } from '../types';

interface Props {
    server: ServerInfo;
    databases: DatabaseEntry[];
    options: DatabaseOptions;
}

function localeOf(database: DatabaseEntry): string {
    if (database.localeProvider !== 'libc') {
        return `${database.localeProvider}: ${database.locale ?? '—'}`;
    }

    return database.collation === database.ctype || !database.ctype
        ? (database.collation ?? '—')
        : `${database.collation} / ${database.ctype}`;
}

export default function Home({ server, databases, options }: Props) {
    const via = usePage().props.connection?.via;
    const [filter, setFilter] = useState('');
    const [templates, setTemplates] = useState(false);
    const [creating, setCreating] = useState(false);
    const [dropping, setDropping] = useState<DatabaseEntry | null>(null);
    const [force, setForce] = useState(false);
    const drop = useVisit();

    const needle = filter.trim().toLowerCase();
    const shown = databases.filter(
        (database) => (templates || !database.isTemplate) && database.name.toLowerCase().includes(needle),
    );
    const capabilities = Object.entries(server.capabilities).filter(
        (entry): entry is [string, boolean] => typeof entry[1] === 'boolean',
    );

    const close = () => {
        setDropping(null);
        setForce(false);
        drop.clear();
    };

    return (
        <>
            <Head title="Servidor" />
            <PageHeader
                title={`Servidor PostgreSQL ${server.versionText}`}
                subtitle={
                    <>
                        Sesión como <strong>{server.sessionUser}</strong> en la base <strong>{server.database}</strong>
                        {server.isSuperuser && ' (superusuario)'}. Conexión{' '}
                        {server.ssl ? 'cifrada' : via ? 'por túnel SSH, sin SSL' : 'sin cifrar'}.
                    </>
                }
            >
                <Button
                    onClick={() => setCreating(true)}
                    disabled={!options.canCreate}
                    title={options.canCreate ? undefined : 'Tu rol no tiene el atributo CREATEDB'}
                >
                    <FontAwesomeIcon icon={faPlus} />
                    Nueva base de datos
                </Button>
            </PageHeader>

            <div className="mb-3 flex flex-wrap items-center gap-x-4 gap-y-2">
                <SearchBox value={filter} onChange={setFilter} label="Filtrar bases de datos" />
                <Checkbox id="templates" label="Mostrar plantillas" checked={templates} onChange={setTemplates} />
                <span className="text-sm text-gray-500 dark:text-gray-400">
                    {shown.length} de {databases.length}
                </span>
            </div>

            <Table>
                <Thead>
                    <Th>Base de datos</Th>
                    <Th>Propietario</Th>
                    <Th className="hidden sm:table-cell">Codificación</Th>
                    <Th className="hidden lg:table-cell">Collation</Th>
                    <Th className="hidden xl:table-cell">Tablespace</Th>
                    <Th className="text-right">Tamaño</Th>
                    <Th className="hidden text-right md:table-cell">Sesiones</Th>
                    <Th>
                        <span className="sr-only">Acciones</span>
                    </Th>
                </Thead>
                <Tbody>
                    {shown.map((database) => {
                        const own = database.name === server.database;

                        return (
                            <tr key={database.name} className="hover:bg-gray-50 dark:hover:bg-gray-700/40">
                                <Td>
                                    {database.canConnect && database.allowConnections ? (
                                        <Link
                                            href={urls.database(database.name)}
                                            className="text-blue-700 hover:underline dark:text-blue-300"
                                        >
                                            {database.name}
                                        </Link>
                                    ) : (
                                        <span className="text-gray-500">{database.name}</span>
                                    )}{' '}
                                    {database.isTemplate && <Badge>plantilla</Badge>}
                                    {!database.canConnect && <Badge tone="amber">sin acceso</Badge>}
                                    {own && <Badge tone="blue">tu sesión</Badge>}
                                    {database.comment && (
                                        <span className="block text-xs text-gray-500 dark:text-gray-400">
                                            {database.comment}
                                        </span>
                                    )}
                                </Td>
                                <Td>{database.owner}</Td>
                                <Td className="hidden sm:table-cell">{database.encoding}</Td>
                                <Td className="hidden font-mono text-xs lg:table-cell">{localeOf(database)}</Td>
                                <Td className="hidden xl:table-cell">{database.tablespace}</Td>
                                <Td className="text-right tabular-nums">{formatBytes(database.size)}</Td>
                                <Td className="hidden text-right tabular-nums md:table-cell">
                                    {database.connections}
                                    {database.connectionLimit >= 0 && ` / ${database.connectionLimit}`}
                                </Td>
                                <Td className="text-right">
                                    <button
                                        type="button"
                                        onClick={() => setDropping(database)}
                                        disabled={own || database.isTemplate}
                                        aria-label={`Eliminar la base de datos ${database.name}`}
                                        title={
                                            own
                                                ? 'Es la base de datos de esta sesión'
                                                : database.isTemplate
                                                  ? 'Una plantilla no se puede eliminar'
                                                  : 'Eliminar'
                                        }
                                        className="rounded p-2 text-gray-500 hover:bg-red-50 hover:text-red-700 disabled:cursor-not-allowed disabled:opacity-30 disabled:hover:bg-transparent disabled:hover:text-gray-500 dark:hover:bg-red-950"
                                    >
                                        <FontAwesomeIcon icon={faTrash} />
                                    </button>
                                </Td>
                            </tr>
                        );
                    })}
                    {shown.length === 0 && <EmptyRow columns={8}>Ninguna base de datos coincide.</EmptyRow>}
                </Tbody>
            </Table>

            <details className="mt-4 max-w-4xl">
                <summary className="cursor-pointer text-sm text-gray-600 dark:text-gray-300">
                    Capacidades de esta versión
                </summary>
                <Card className="mt-2">
                    <ul className="grid grid-cols-1 gap-1 text-sm sm:grid-cols-2">
                        {capabilities.map(([name, enabled]) => (
                            <li key={name} className={enabled ? '' : 'text-gray-400 line-through dark:text-gray-500'}>
                                {name}
                            </li>
                        ))}
                    </ul>
                </Card>
            </details>

            {creating && <NewDatabaseDialog options={options} onClose={() => setCreating(false)} />}

            <ConfirmDialog
                open={dropping !== null}
                title="Eliminar base de datos"
                confirmLabel="Eliminar para siempre"
                requireText={dropping?.name}
                error={drop.errors.confirm}
                busy={drop.processing}
                onClose={close}
                onConfirm={() => {
                    if (dropping) {
                        drop.send(
                            'delete',
                            `/databases/${encodeURIComponent(dropping.name)}`,
                            {
                                confirm: dropping.name,
                                force,
                            },
                            close,
                        );
                    }
                }}
            >
                <p>
                    Se eliminará la base de datos <strong className="break-all">{dropping?.name}</strong> con todos sus
                    datos, y no se puede deshacer.
                </p>
                {dropping && dropping.connections > 0 && (
                    <p className="text-amber-700 dark:text-amber-300">
                        Hay {dropping.connections}{' '}
                        {dropping.connections === 1 ? 'sesión conectada' : 'sesiones conectadas'}. PostgreSQL se negará
                        a eliminarla mientras sigan ahí.
                    </p>
                )}
                <Checkbox
                    id="force"
                    checked={force}
                    onChange={setForce}
                    label="Desconectar a los demás usuarios"
                    hint="Equivale a WITH (FORCE): termina sus sesiones sin avisar."
                />
            </ConfirmDialog>
        </>
    );
}
