import { faFolder, faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, Link } from '@inertiajs/react';
import { useState } from 'react';
import NewSchemaDialog from '../../components/structure/NewSchemaDialog';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Checkbox } from '../../components/ui/form';
import { PageHeader } from '../../components/ui/PageHeader';
import { Badge, EmptyRow, SearchBox, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { formatBytes } from '../../lib/format';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { DatabaseEntry, Nav, SchemaDetail } from '../../types';

interface Props {
    nav: Nav;
    details: DatabaseEntry;
    schemas: SchemaDetail[];
    owners: string[];
}

export default function Show({ nav, details, schemas, owners }: Props) {
    const [filter, setFilter] = useState('');
    const [system, setSystem] = useState(false);
    const [creating, setCreating] = useState(false);
    const [dropping, setDropping] = useState<SchemaDetail | null>(null);
    const [cascade, setCascade] = useState(false);
    const drop = useVisit();

    const needle = filter.trim().toLowerCase();
    const shown = schemas.filter((schema) => (system || !schema.system) && schema.name.toLowerCase().includes(needle));
    const hidden = schemas.filter((schema) => schema.system).length;

    const close = () => {
        setDropping(null);
        setCascade(false);
        drop.clear();
    };

    return (
        <>
            <Head title={nav.database} />
            <PageHeader
                title={`Base de datos ${nav.database}`}
                subtitle={
                    <>
                        Propietario <strong>{details.owner}</strong> · {details.encoding} · {formatBytes(details.size)}
                        {details.comment && <span className="block">{details.comment}</span>}
                    </>
                }
            >
                <Button onClick={() => setCreating(true)}>
                    <FontAwesomeIcon icon={faPlus} />
                    Nuevo esquema
                </Button>
            </PageHeader>

            <div className="mb-3 flex flex-wrap items-center gap-x-4 gap-y-2">
                <SearchBox value={filter} onChange={setFilter} label="Filtrar esquemas" />
                <Checkbox
                    id="system-schemas"
                    label={`Mostrar esquemas del sistema (${hidden})`}
                    checked={system}
                    onChange={setSystem}
                />
                <span className="text-sm text-gray-500 dark:text-gray-400">
                    {shown.length} de {schemas.length}
                </span>
            </div>

            <Table>
                <Thead>
                    <Th>Esquema</Th>
                    <Th className="hidden sm:table-cell">Propietario</Th>
                    <Th className="text-right">Tablas</Th>
                    <Th className="hidden text-right md:table-cell">Vistas</Th>
                    <Th className="hidden text-right md:table-cell">Secuencias</Th>
                    <Th className="text-right">Tamaño</Th>
                    <Th>
                        <span className="sr-only">Acciones</span>
                    </Th>
                </Thead>
                <Tbody>
                    {shown.map((schema) => (
                        <tr key={schema.name} className="hover:bg-gray-50 dark:hover:bg-gray-700/40">
                            <Td>
                                {schema.canUse ? (
                                    <Link
                                        href={urls.schema(nav.database, schema.name)}
                                        className="inline-flex items-center gap-2 text-blue-700 hover:underline dark:text-blue-300"
                                    >
                                        <FontAwesomeIcon icon={faFolder} className="text-amber-500" />
                                        {schema.name}
                                    </Link>
                                ) : (
                                    <span className="inline-flex items-center gap-2 text-gray-500">
                                        <FontAwesomeIcon icon={faFolder} />
                                        {schema.name}
                                    </span>
                                )}{' '}
                                {schema.system && <Badge>sistema</Badge>}
                                {!schema.canUse && <Badge tone="amber">sin acceso</Badge>}
                                {schema.comment && (
                                    <span className="block text-xs text-gray-500 dark:text-gray-400">
                                        {schema.comment}
                                    </span>
                                )}
                            </Td>
                            <Td className="hidden sm:table-cell">{schema.owner}</Td>
                            <Td className="text-right tabular-nums">{schema.tables}</Td>
                            <Td className="hidden text-right tabular-nums md:table-cell">{schema.views}</Td>
                            <Td className="hidden text-right tabular-nums md:table-cell">{schema.sequences}</Td>
                            <Td className="text-right tabular-nums">{formatBytes(schema.size)}</Td>
                            <Td className="text-right">
                                <button
                                    type="button"
                                    onClick={() => setDropping(schema)}
                                    disabled={schema.system}
                                    aria-label={`Eliminar el esquema ${schema.name}`}
                                    title={schema.system ? 'Un esquema del sistema no se puede eliminar' : 'Eliminar'}
                                    className="rounded p-2 text-gray-500 hover:bg-red-50 hover:text-red-700 disabled:cursor-not-allowed disabled:opacity-30 disabled:hover:bg-transparent disabled:hover:text-gray-500 dark:hover:bg-red-950"
                                >
                                    <FontAwesomeIcon icon={faTrash} />
                                </button>
                            </Td>
                        </tr>
                    ))}
                    {shown.length === 0 && (
                        <EmptyRow columns={7}>
                            {schemas.length === 0
                                ? 'Este usuario no puede ver ningún esquema de la base de datos.'
                                : 'Ningún esquema coincide.'}
                        </EmptyRow>
                    )}
                </Tbody>
            </Table>

            {creating && <NewSchemaDialog database={nav.database} owners={owners} onClose={() => setCreating(false)} />}

            <ConfirmDialog
                open={dropping !== null}
                title="Eliminar esquema"
                confirmLabel="Eliminar para siempre"
                requireText={dropping?.name}
                error={drop.errors.confirm}
                busy={drop.processing}
                onClose={close}
                onConfirm={() => {
                    if (dropping) {
                        drop.send(
                            'delete',
                            urls.schema(nav.database, dropping.name),
                            { confirm: dropping.name, cascade },
                            close,
                        );
                    }
                }}
            >
                <p>
                    Se eliminará el esquema <strong className="break-all">{dropping?.name}</strong>, y no se puede
                    deshacer.
                </p>
                {dropping && dropping.tables + dropping.views + dropping.sequences > 0 && (
                    <p className="text-amber-700 dark:text-amber-300">
                        Contiene {dropping.tables} {dropping.tables === 1 ? 'tabla' : 'tablas'}, {dropping.views}{' '}
                        {dropping.views === 1 ? 'vista' : 'vistas'} y {dropping.sequences}{' '}
                        {dropping.sequences === 1 ? 'secuencia' : 'secuencias'}. PostgreSQL se negará mientras no elijas
                        eliminarlas también.
                    </p>
                )}
                <Checkbox
                    id="cascade"
                    checked={cascade}
                    onChange={setCascade}
                    label="Eliminar también todo lo que contiene"
                    hint="Equivale a CASCADE: borra sus objetos y lo que dependa de ellos, aunque esté en otros esquemas."
                />
            </ConfirmDialog>
        </>
    );
}
