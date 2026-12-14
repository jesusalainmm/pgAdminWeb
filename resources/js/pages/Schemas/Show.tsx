import { faCode, faEraser, faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, Link, router } from '@inertiajs/react';
import clsx from 'clsx';
import { useRef, useState } from 'react';
import NewViewDialog from '../../components/objects/NewViewDialog';
import SequenceDialog from '../../components/objects/SequenceDialog';
import { KIND_ICONS } from '../../components/tree/icons';
import DdlDialog from '../../components/structure/DdlDialog';
import NewTableDialog from '../../components/structure/NewTableDialog';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Checkbox } from '../../components/ui/form';
import { PageHeader } from '../../components/ui/PageHeader';
import { Badge, EmptyRow, SearchBox, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { formatBytes } from '../../lib/format';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import {
    KIND_LABELS,
    KIND_SINGULAR,
    RELATION_KINDS,
    type Kind,
    type KindCount,
    type Nav,
    type RelationEntry,
    type RelationPage,
    type RelationQuery,
    type SchemaDetail,
} from '../../types';

interface Props {
    nav: Nav;
    details: SchemaDetail;
    counts: KindCount[];
    objects: RelationPage;
    query: RelationQuery;
}

const selectionKey = (entry: RelationEntry) => `${entry.kind}:${entry.name}`;

export default function Show({ nav, details, counts, objects, query }: Props) {
    const database = nav.database;
    const schema = details.name;
    const [filter, setFilter] = useState(query.filter ?? '');
    const [selected, setSelected] = useState<Set<string>>(new Set());
    const [ddl, setDdl] = useState<string[] | 'schema' | null>(null);
    const [creating, setCreating] = useState<'table' | 'view' | 'sequence' | null>(null);
    const [truncating, setTruncating] = useState(false);
    const [dropping, setDropping] = useState(false);
    const [restartIdentity, setRestartIdentity] = useState(false);
    const [cascade, setCascade] = useState(false);
    const timer = useRef<number | undefined>(undefined);
    const truncate = useVisit();
    const drop = useVisit();

    const countOf = (kind: Kind) => counts.find((entry) => entry.kind === kind)?.count ?? 0;
    const total = RELATION_KINDS.reduce((sum, kind) => sum + countOf(kind), 0);
    const chosen = objects.items.filter((entry) => selected.has(selectionKey(entry)));
    const allChosen = objects.items.length > 0 && chosen.length === objects.items.length;
    const onlyTables = chosen.length > 0 && chosen.every((entry) => entry.kind === 'tables');
    const first = objects.total === 0 ? 0 : (query.page - 1) * query.pageSize + 1;
    const last = Math.min(query.page * query.pageSize, objects.total);

    const visit = (next: { kind?: Kind | null; filter?: string; page?: number }) => {
        const data: Record<string, string | number> = {};
        const kind = next.kind === undefined ? query.kind : next.kind;
        const text = next.filter === undefined ? query.filter : next.filter;

        if (kind) {
            data.kind = kind;
        }

        if (text) {
            data.filter = text;
        }

        if ((next.page ?? 1) > 1) {
            data.page = next.page ?? 1;
        }

        setSelected(new Set());
        router.get(urls.schema(database, schema), data, { preserveState: true, preserveScroll: true, replace: true });
    };

    const search = (text: string) => {
        setFilter(text);
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(() => visit({ filter: text.trim() }), 300);
    };

    const toggle = (entry: RelationEntry, on: boolean) =>
        setSelected((current) => {
            const next = new Set(current);

            if (on) {
                next.add(selectionKey(entry));
            } else {
                next.delete(selectionKey(entry));
            }

            return next;
        });

    const confirmTruncate = chosen.length === 1 ? chosen[0].name : 'vaciar';
    const confirmDrop = chosen.length === 1 ? chosen[0].name : 'eliminar';

    const closeTruncate = () => {
        setTruncating(false);
        setRestartIdentity(false);
        setCascade(false);
        truncate.clear();
    };
    const closeDrop = () => {
        setDropping(false);
        setCascade(false);
        drop.clear();
    };

    return (
        <>
            <Head title={`${schema} · ${database}`} />
            <PageHeader
                title={`Esquema ${schema}`}
                subtitle={
                    <>
                        En <strong>{database}</strong> · propietario <strong>{details.owner}</strong> ·{' '}
                        {formatBytes(details.size)}
                        {details.system && ' · del sistema'}
                        {details.comment && <span className="block">{details.comment}</span>}
                    </>
                }
            >
                <div className="flex flex-wrap gap-2">
                    {(
                        [
                            ['table', 'Nueva tabla'],
                            ['view', 'Nueva vista'],
                            ['sequence', 'Nueva secuencia'],
                        ] as const
                    ).map(([what, label]) => (
                        <Button
                            key={what}
                            variant={what === 'table' ? 'primary' : 'secondary'}
                            onClick={() => setCreating(what)}
                            disabled={!details.canCreate}
                            title={
                                details.canCreate ? undefined : 'No tienes permiso para crear objetos en este esquema.'
                            }
                        >
                            <FontAwesomeIcon icon={faPlus} />
                            {label}
                        </Button>
                    ))}
                    <Button variant="secondary" onClick={() => setDdl('schema')} disabled={total === 0}>
                        <FontAwesomeIcon icon={faCode} />
                        Mostrar CREATE del esquema
                    </Button>
                </div>
            </PageHeader>

            <div className="mb-3 flex flex-wrap gap-2" role="group" aria-label="Tipo de objeto">
                {[null, ...RELATION_KINDS].map((kind) => {
                    const active = (query.kind ?? null) === kind;

                    return (
                        <button
                            key={kind ?? 'all'}
                            type="button"
                            onClick={() => visit({ kind })}
                            aria-pressed={active}
                            className={clsx(
                                'inline-flex items-center gap-2 rounded-full border px-3 py-1 text-sm transition',
                                active
                                    ? 'border-blue-700 bg-blue-700 text-white'
                                    : 'border-gray-300 bg-white text-gray-700 hover:bg-gray-50 dark:border-gray-600 dark:bg-gray-800 dark:text-gray-200 dark:hover:bg-gray-700',
                            )}
                        >
                            {kind && <FontAwesomeIcon icon={KIND_ICONS[kind]} className="size-3" />}
                            {kind ? KIND_LABELS[kind] : 'Todos'}
                            <span className="tabular-nums opacity-80">{kind ? countOf(kind) : total}</span>
                        </button>
                    );
                })}
            </div>

            <div className="mb-3 flex flex-wrap items-center gap-x-4 gap-y-2">
                <SearchBox value={filter} onChange={search} label="Filtrar por nombre" />
                <span className="text-sm text-gray-500 dark:text-gray-400">
                    {objects.total === 0 ? '0 objetos' : `${first}–${last} de ${objects.total}`}
                </span>
            </div>

            {chosen.length > 0 && (
                <div
                    role="toolbar"
                    aria-label="Acciones sobre lo seleccionado"
                    className="mb-3 flex flex-wrap items-center gap-2 rounded-lg border border-blue-200 bg-blue-50 p-2 dark:border-blue-900 dark:bg-blue-950"
                >
                    <span className="px-2 text-sm font-medium">
                        {chosen.length} {chosen.length === 1 ? 'seleccionado' : 'seleccionados'}
                    </span>
                    <Button variant="secondary" onClick={() => setDdl(chosen.map((entry) => entry.name))}>
                        <FontAwesomeIcon icon={faCode} />
                        Mostrar CREATE
                    </Button>
                    <Button
                        variant="secondary"
                        onClick={() => setTruncating(true)}
                        disabled={!onlyTables}
                        title={onlyTables ? undefined : 'Solo se pueden vaciar tablas'}
                    >
                        <FontAwesomeIcon icon={faEraser} />
                        Vaciar
                    </Button>
                    <Button variant="danger" onClick={() => setDropping(true)}>
                        <FontAwesomeIcon icon={faTrash} />
                        Eliminar
                    </Button>
                </div>
            )}

            <Table>
                <Thead>
                    <Th className="w-10">
                        <input
                            type="checkbox"
                            checked={allChosen}
                            disabled={objects.items.length === 0}
                            onChange={(event) =>
                                setSelected(event.target.checked ? new Set(objects.items.map(selectionKey)) : new Set())
                            }
                            aria-label="Seleccionar todos los de esta página"
                            className="size-4 rounded border-gray-300 text-blue-700 dark:border-gray-600 dark:bg-gray-700"
                        />
                    </Th>
                    <Th>Nombre</Th>
                    <Th className="hidden sm:table-cell">Tipo</Th>
                    <Th className="text-right">Filas (aprox.)</Th>
                    <Th className="text-right">Tamaño</Th>
                    <Th className="hidden md:table-cell">Propietario</Th>
                    <Th className="hidden lg:table-cell">Comentario</Th>
                </Thead>
                <Tbody>
                    {objects.items.map((entry) => (
                        <tr
                            key={selectionKey(entry)}
                            className={clsx(
                                'hover:bg-gray-50 dark:hover:bg-gray-700/40',
                                selected.has(selectionKey(entry)) && 'bg-blue-50/60 dark:bg-blue-950/40',
                            )}
                        >
                            <Td>
                                <input
                                    type="checkbox"
                                    checked={selected.has(selectionKey(entry))}
                                    onChange={(event) => toggle(entry, event.target.checked)}
                                    aria-label={`Seleccionar ${entry.name}`}
                                    className="size-4 rounded border-gray-300 text-blue-700 dark:border-gray-600 dark:bg-gray-700"
                                />
                            </Td>
                            <Td>
                                <Link
                                    href={urls.relationHome(database, schema, entry.kind, entry.name)}
                                    className="inline-flex items-center gap-2 text-blue-700 hover:underline dark:text-blue-300"
                                >
                                    <FontAwesomeIcon icon={KIND_ICONS[entry.kind]} className="size-3.5 text-gray-500" />
                                    {entry.name}
                                </Link>
                                {entry.partitionOf && (
                                    <>
                                        {' '}
                                        <Badge tone="blue">partición de {entry.partitionOf}</Badge>
                                    </>
                                )}
                            </Td>
                            <Td className="hidden sm:table-cell">{KIND_SINGULAR[entry.kind]}</Td>
                            <Td className="text-right tabular-nums">
                                {entry.estimatedRows === null ? '—' : entry.estimatedRows.toLocaleString('es')}
                            </Td>
                            <Td className="text-right tabular-nums">{formatBytes(entry.size)}</Td>
                            <Td className="hidden md:table-cell">{entry.owner}</Td>
                            <Td className="hidden max-w-xs truncate text-gray-500 lg:table-cell dark:text-gray-400">
                                {entry.comment}
                            </Td>
                        </tr>
                    ))}
                    {objects.items.length === 0 && (
                        <EmptyRow columns={7}>
                            {query.filter || query.kind
                                ? 'Ningún objeto coincide con el filtro.'
                                : 'Este esquema no tiene tablas, vistas ni secuencias.'}
                        </EmptyRow>
                    )}
                </Tbody>
            </Table>

            {objects.total > query.pageSize && (
                <nav aria-label="Paginación" className="mt-3 flex items-center justify-between gap-2">
                    <Button
                        variant="secondary"
                        disabled={query.page <= 1}
                        onClick={() => visit({ page: query.page - 1 })}
                    >
                        Anterior
                    </Button>
                    <span className="text-sm text-gray-500 dark:text-gray-400">
                        Página {query.page} de {Math.ceil(objects.total / query.pageSize)}
                    </span>
                    <Button
                        variant="secondary"
                        disabled={last >= objects.total}
                        onClick={() => visit({ page: query.page + 1 })}
                    >
                        Siguiente
                    </Button>
                </nav>
            )}

            {creating === 'table' && (
                <NewTableDialog database={database} schema={schema} onClose={() => setCreating(null)} />
            )}
            {creating === 'view' && (
                <NewViewDialog database={database} schema={schema} onClose={() => setCreating(null)} />
            )}
            {creating === 'sequence' && (
                <SequenceDialog database={database} schema={schema} onClose={() => setCreating(null)} />
            )}

            {ddl && (
                <DdlDialog
                    database={database}
                    schema={schema}
                    names={ddl === 'schema' ? undefined : ddl}
                    onClose={() => setDdl(null)}
                />
            )}

            <ConfirmDialog
                open={truncating}
                title="Vaciar tablas"
                confirmLabel="Vaciar"
                requireText={confirmTruncate}
                error={truncate.errors.confirm}
                busy={truncate.processing}
                onClose={closeTruncate}
                onConfirm={() =>
                    truncate.send(
                        'post',
                        urls.schemaTruncations(database, schema),
                        {
                            tables: chosen.map((entry) => entry.name),
                            confirm: confirmTruncate,
                            restart_identity: restartIdentity,
                            cascade,
                        },
                        () => {
                            closeTruncate();
                            setSelected(new Set());
                        },
                    )
                }
            >
                <p>
                    {chosen.length === 1 ? (
                        <>
                            Se borrarán todas las filas de la tabla{' '}
                            <strong className="break-all">{chosen[0].name}</strong>
                        </>
                    ) : (
                        <>Se borrarán todas las filas de {chosen.length} tablas</>
                    )}
                    , y no se puede deshacer.
                </p>
                <Checkbox
                    id="restart-identity"
                    checked={restartIdentity}
                    onChange={setRestartIdentity}
                    label="Reiniciar las secuencias"
                    hint="Equivale a RESTART IDENTITY: las secuencias de las tablas vuelven a empezar."
                />
                <Checkbox
                    id="truncate-cascade"
                    checked={cascade}
                    onChange={setCascade}
                    label="Vaciar también las tablas que las referencian"
                    hint="Equivale a CASCADE. Sin esto, PostgreSQL se niega mientras otra tabla apunte a estas."
                />
            </ConfirmDialog>

            <ConfirmDialog
                open={dropping}
                title="Eliminar objetos"
                confirmLabel="Eliminar para siempre"
                requireText={confirmDrop}
                error={drop.errors.confirm}
                busy={drop.processing}
                onClose={closeDrop}
                onConfirm={() =>
                    drop.send(
                        'delete',
                        urls.schemaRelations(database, schema),
                        {
                            objects: chosen.map((entry) => ({ kind: entry.kind, name: entry.name })),
                            confirm: confirmDrop,
                            cascade,
                        },
                        () => {
                            closeDrop();
                            setSelected(new Set());
                        },
                    )
                }
            >
                <p>
                    {chosen.length === 1 ? (
                        <>
                            Se eliminará <strong className="break-all">{chosen[0].name}</strong>
                        </>
                    ) : (
                        <>Se eliminarán {chosen.length} objetos</>
                    )}{' '}
                    con todos sus datos, y no se puede deshacer.
                </p>
                <Checkbox
                    id="drop-cascade"
                    checked={cascade}
                    onChange={setCascade}
                    label="Eliminar también lo que dependa de ellos"
                    hint="Equivale a CASCADE: vistas y restricciones de otras tablas que los usen."
                />
            </ConfirmDialog>
        </>
    );
}
