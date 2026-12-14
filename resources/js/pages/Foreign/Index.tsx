import { faPlus } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, Link } from '@inertiajs/react';
import { useState } from 'react';
import { ImportSchemaDialog, MappingDialog, NewServerDialog } from '../../components/objects/ForeignDialogs';
import { DropDialog } from '../../components/structure/DesignDialogs';
import { Button } from '../../components/ui/form';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { EmptyRow, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { urls } from '../../lib/navigation';
import type { ForeignServer, ForeignSetting, Nav } from '../../types';

interface Props {
    nav: Nav;
    wrappers: { name: string; usable: boolean }[];
    servers: ForeignServer[];
    roles: string[];
    schemas: string[];
}

type Dialog =
    | { type: 'server' }
    | { type: 'mapping'; server: string }
    | { type: 'import'; server: string }
    | { type: 'drop-server'; server: string }
    | { type: 'drop-mapping'; server: string; user: string };

const danger = 'text-sm text-red-700 hover:underline dark:text-red-400';

/** `host=db port=5432`, with the secrets blotted out as the server never sends them. */
function Options({ options }: { options: ForeignSetting[] }) {
    return (
        <span className="font-mono text-xs break-all">
            {options.length === 0 ? '—' : options.map((option) => `${option.name}=${option.value ?? '•••'}`).join(' ')}
        </span>
    );
}

export default function Index({ nav, wrappers, servers, roles, schemas }: Props) {
    const database = nav.database;
    const [dialog, setDialog] = useState<Dialog | null>(null);
    const usable = wrappers.filter((wrapper) => wrapper.usable).map((wrapper) => wrapper.name);
    const close = () => setDialog(null);

    return (
        <>
            <Head title={`Datos externos · ${database}`} />
            <PageHeader title="Datos externos" subtitle={`Tablas de otros servidores leídas desde ${database}`}>
                <Button onClick={() => setDialog({ type: 'server' })} disabled={usable.length === 0}>
                    <FontAwesomeIcon icon={faPlus} />
                    Nuevo servidor
                </Button>
            </PageHeader>

            {usable.length === 0 && (
                <p className="mb-4 text-sm text-gray-600 dark:text-gray-300">
                    Falta un envoltorio de datos externos. Instala <code>postgres_fdw</code> (otro PostgreSQL) o{' '}
                    <code>file_fdw</code> (archivos) desde{' '}
                    <Link href="/extensions" className="text-blue-700 underline dark:text-blue-300">
                        Extensiones
                    </Link>
                    .
                </p>
            )}

            {servers.length === 0 && usable.length > 0 && (
                <p className="text-sm text-gray-500 dark:text-gray-400">Todavía no hay servidores externos.</p>
            )}

            <div className="space-y-4">
                {servers.map((server) => (
                    <Card key={server.name}>
                        <div className="flex flex-wrap items-start justify-between gap-2">
                            <div className="min-w-0">
                                <h2 className="text-base font-semibold break-all">{server.name}</h2>
                                <p className="text-sm text-gray-500 dark:text-gray-400">
                                    {server.wrapper} · propietario {server.owner} ·{' '}
                                    {server.tables === 1 ? '1 tabla foránea' : `${server.tables} tablas foráneas`}
                                </p>
                                <p className="mt-1">
                                    <Options options={server.options} />
                                </p>
                                {server.comment && <p className="mt-1 text-sm">{server.comment}</p>}
                            </div>
                            <div className="flex flex-wrap gap-2">
                                <Button
                                    variant="secondary"
                                    onClick={() => setDialog({ type: 'import', server: server.name })}
                                >
                                    Importar tablas
                                </Button>
                                <Button
                                    variant="secondary"
                                    onClick={() => setDialog({ type: 'mapping', server: server.name })}
                                >
                                    Añadir mapeo
                                </Button>
                                <Button
                                    variant="danger"
                                    onClick={() => setDialog({ type: 'drop-server', server: server.name })}
                                >
                                    Eliminar
                                </Button>
                            </div>
                        </div>

                        <div className="mt-3">
                            <Table>
                                <Thead>
                                    <Th>Rol</Th>
                                    <Th>Se conecta con</Th>
                                    <Th className="text-right">Acciones</Th>
                                </Thead>
                                <Tbody>
                                    {server.mappings.length === 0 && (
                                        <EmptyRow columns={3}>Sin mapeos: nadie puede leer a través de él.</EmptyRow>
                                    )}
                                    {server.mappings.map((mapping) => (
                                        <tr key={mapping.user}>
                                            <Td className="break-all">{mapping.user}</Td>
                                            <Td>
                                                <Options options={mapping.options} />
                                            </Td>
                                            <Td className="text-right">
                                                <button
                                                    type="button"
                                                    className={danger}
                                                    onClick={() =>
                                                        setDialog({
                                                            type: 'drop-mapping',
                                                            server: server.name,
                                                            user: mapping.user,
                                                        })
                                                    }
                                                >
                                                    Eliminar
                                                </button>
                                            </Td>
                                        </tr>
                                    ))}
                                </Tbody>
                            </Table>
                        </div>
                    </Card>
                ))}
            </div>

            {dialog?.type === 'server' && <NewServerDialog database={database} wrappers={usable} onClose={close} />}
            {dialog?.type === 'mapping' && (
                <MappingDialog database={database} server={dialog.server} roles={roles} onClose={close} />
            )}
            {dialog?.type === 'import' && (
                <ImportSchemaDialog database={database} server={dialog.server} schemas={schemas} onClose={close} />
            )}
            {dialog?.type === 'drop-server' && (
                <DropDialog
                    title="Eliminar servidor externo"
                    name={dialog.server}
                    url={urls.foreignServer(database, dialog.server)}
                    warning={
                        <>
                            Se eliminará <strong>{dialog.server}</strong>. Los datos del otro servidor no cambian.
                        </>
                    }
                    options={{ cascade: 'Eliminar también sus mapeos y tablas foráneas' }}
                    onClose={close}
                />
            )}
            {dialog?.type === 'drop-mapping' && (
                <DropDialog
                    title="Eliminar mapeo de usuario"
                    name={dialog.user}
                    url={urls.foreignMappings(database, dialog.server)}
                    extra={{ user: dialog.user }}
                    warning={
                        <>
                            <strong>{dialog.user}</strong> dejará de poder leer a través de{' '}
                            <strong>{dialog.server}</strong>.
                        </>
                    }
                    onClose={close}
                />
            )}
        </>
    );
}
