import {
    faAngleLeft,
    faAngleRight,
    faAnglesLeft,
    faAnglesRight,
    faArrowDown,
    faArrowUp,
    faArrowUpRightFromSquare,
    faClone,
    faCopy,
    faFilter,
    faPen,
    faPlus,
    faTrash,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, Link, router } from '@inertiajs/react';
import clsx from 'clsx';
import { useState } from 'react';
import Cell from '../../components/rows/Cell';
import CellEditor from '../../components/rows/CellEditor';
import FilterPanel from '../../components/rows/FilterPanel';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button } from '../../components/ui/form';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { Badge, EmptyRow } from '../../components/ui/Table';
import { urls } from '../../lib/navigation';
import { referenceOf } from '../../lib/references';
import { useVisit } from '../../lib/useVisit';
import {
    KIND_SINGULAR,
    type BrowseQuery,
    type BrowseRows,
    type BrowseTable,
    type Condition,
    type ForeignKeyLink,
    type Nav,
    type RelationInfo,
    type SortKey,
} from '../../types';

const SIZES = [25, 50, 100, 250, 500];
const DEFAULT_SIZE = 50;

interface Props {
    nav: Nav;
    relation: RelationInfo;
    table: BrowseTable;
    rows: BrowseRows | null;
    error: string | null;
    query: BrowseQuery;
}

const number = (value: number) => value.toLocaleString('es');

export default function Browse({ nav, relation, table, rows, error, query }: Props) {
    const database = nav.database;
    const schema = nav.schema ?? '';
    const kind = nav.kind ?? '';
    const name = nav.object ?? '';
    const base = urls.relationRows(database, schema, kind, name);
    const editable = table.key.length > 0;
    const keyAt = table.key.map((key) => table.columns.findIndex((column) => column.name === key));
    const [selected, setSelected] = useState<Set<number>>(new Set());
    const [filtering, setFiltering] = useState(query.filter.length > 0);
    const [deleting, setDeleting] = useState(false);
    const [copied, setCopied] = useState(false);
    const drop = useVisit();
    // The cell open for editing, if any, and what came of storing it.
    const [editing, setEditing] = useState<{ row: number; column: number } | null>(null);
    const store = useVisit();
    // A view has no key, and a materialized or foreign table can't be written by a key: only these change in place.
    const inPlace = editable && table.writable;

    const visit = (next: Partial<BrowseQuery>) => {
        const filter = next.filter ?? query.filter;
        const sort = next.sort ?? query.sort;
        const size = next.size ?? query.size;
        const page = next.page ?? 1;
        const data: Record<string, string | number> = {};

        if (filter.length > 0) {
            data.filter = JSON.stringify(filter);
        }

        if (sort.length > 0) {
            data.sort = JSON.stringify(sort);
        }

        if (page > 1) {
            data.page = page;
        }

        if (size !== DEFAULT_SIZE) {
            data.size = size;
        }

        setSelected(new Set());
        setEditing(null);
        router.get(base, data, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
    };

    // Click: this column alone, ascending, then descending, then none. With Shift it joins the others.
    const sortBy = (column: string, add: boolean) => {
        const current = query.sort.find((key) => key.column === column);
        const others = add ? query.sort.filter((key) => key.column !== column) : [];
        const next: SortKey[] = !current
            ? [...others, { column, descending: false }]
            : !current.descending
              ? [...others, { column, descending: true }]
              : others;

        visit({ sort: next });
    };

    const rowAddress = (row: (string | null)[]) => encodeURIComponent(JSON.stringify(keyAt.map((at) => row[at])));

    const link = (fk: ForeignKeyLink, row: (string | null)[]): string | null => {
        const conditions: Condition[] = [];

        for (const [position, column] of fk.columns.entries()) {
            const value = row[table.columns.findIndex((candidate) => candidate.name === column)];

            if (value === null || value === undefined) {
                return null;
            }

            conditions.push({
                column: fk.referencedColumns[position],
                operator: 'eq',
                value,
            });
        }

        return `${urls.relationRows(database, fk.schema, 'tables', fk.table)}?filter=${encodeURIComponent(JSON.stringify(conditions))}`;
    };

    const shown = rows?.rows ?? [];
    const first = rows && shown.length > 0 ? rows.offset + 1 : 0;
    const last = rows ? rows.offset + shown.length : 0;
    const lastPage = rows?.totalExact ? Math.max(1, Math.ceil(rows.total / query.size)) : null;
    const everyRowChosen = shown.length > 0 && selected.size === shown.length;
    const total = rows ? `${number(rows.total)}${rows.totalExact ? '' : '+'}` : '';
    const approximate = rows && !rows.totalExact && query.filter.length === 0 && table.estimate;
    const copy = async () => {
        if (rows) {
            await navigator.clipboard.writeText(rows.sql);
            setCopied(true);
            window.setTimeout(() => setCopied(false), 2000);
        }
    };

    const startEditing = (row: number, column: number, cut: boolean) => {
        const target = table.columns[column];

        // PostgreSQL computes these, and a value cut for the page isn't the whole value to put back.
        if (!inPlace || target.generated || target.identity === 'always' || cut) {
            return;
        }

        window.getSelection()?.removeAllRanges();
        store.clear();
        setEditing({ row, column });
    };

    const stopEditing = () => {
        store.clear();
        setEditing(null);
    };

    const storeCell = (row: (string | null)[], column: string, value: string | null) =>
        store.send(
            'put',
            base,
            {
                // As one text, like every row form: the server trims the strings of an input.
                payload: JSON.stringify({
                    key: keyAt.map((at) => row[at]),
                    values: [value === null ? { column, mode: 'null' } : { column, mode: 'text', value }],
                    stay: true,
                }),
            },
            () => {
                // The page came back from the server: rows may have moved, so a ticked row may not be the same one.
                setSelected(new Set());
                stopEditing();
            },
        );

    const closeDelete = () => {
        setDeleting(false);
        drop.clear();
    };

    return (
        <>
            <Head title={`${name} · ${schema}`} />
            <PageHeader
                title={`${KIND_SINGULAR[relation.kind]} ${name}`}
                subtitle={`${schema}, en la base de datos ${database}`}
            >
                <Button
                    variant="secondary"
                    onClick={() => setFiltering((current) => !current)}
                    aria-expanded={filtering}
                >
                    <FontAwesomeIcon icon={faFilter} />
                    Filtrar filas
                    {query.filter.length > 0 && <Badge tone="blue">{query.filter.length}</Badge>}
                </Button>
                {table.writable && (
                    <Link
                        href={urls.relationNewRow(database, schema, kind, name)}
                        className="inline-flex items-center justify-center gap-2 rounded bg-blue-700 px-4 py-2 text-sm font-semibold text-white transition hover:bg-blue-800"
                    >
                        <FontAwesomeIcon icon={faPlus} />
                        Insertar fila
                    </Link>
                )}
            </PageHeader>

            {filtering && (
                <Card className="mb-4">
                    <FilterPanel
                        key={JSON.stringify(query.filter)}
                        columns={table.columns}
                        applied={query.filter}
                        onApply={(filter) => visit({ filter })}
                    />
                </Card>
            )}

            {error && (
                <p
                    role="alert"
                    className="mb-4 rounded border border-red-300 bg-red-50 p-3 text-sm break-words text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200"
                >
                    {error}
                </p>
            )}

            {rows && (
                <>
                    <div className="mb-2 flex flex-wrap items-center justify-between gap-2 text-sm text-gray-600 dark:text-gray-300">
                        <p>
                            {shown.length === 0 ? (
                                'Sin filas.'
                            ) : (
                                <>
                                    Filas {number(first)}–{number(last)} de {total}
                                    {approximate ? ` (aprox. ${number(table.estimate ?? 0)} en total)` : ''}
                                </>
                            )}
                        </p>
                        <label className="flex items-center gap-2">
                            Filas por página
                            <select
                                value={query.size}
                                onChange={(event) => visit({ size: Number(event.target.value) })}
                                className="rounded border border-gray-300 bg-white px-2 py-1 text-sm dark:border-gray-600 dark:bg-gray-700"
                            >
                                {SIZES.map((size) => (
                                    <option key={size}>{size}</option>
                                ))}
                            </select>
                        </label>
                    </div>

                    <Card className="overflow-x-auto !p-0">
                        <table className="w-full text-sm">
                            <thead className="border-b border-gray-200 text-left text-xs text-gray-500 dark:border-gray-700 dark:text-gray-400">
                                <tr>
                                    {editable && (
                                        <th scope="col" className="w-10 px-3 py-2">
                                            <input
                                                type="checkbox"
                                                aria-label="Seleccionar todas las filas de la página"
                                                checked={everyRowChosen}
                                                disabled={shown.length === 0}
                                                onChange={(event) =>
                                                    setSelected(
                                                        event.target.checked
                                                            ? new Set(shown.map((_, index) => index))
                                                            : new Set(),
                                                    )
                                                }
                                                className="size-4 rounded border-gray-300 text-blue-700 dark:border-gray-600 dark:bg-gray-700"
                                            />
                                        </th>
                                    )}
                                    {editable && (
                                        <th scope="col" className="px-1 py-2">
                                            <span className="sr-only">Acciones</span>
                                        </th>
                                    )}
                                    {table.columns.map((column) => {
                                        const position = query.sort.findIndex((key) => key.column === column.name);
                                        const key = query.sort[position];
                                        const isKey = table.key.includes(column.name);

                                        return (
                                            <th
                                                key={column.name}
                                                scope="col"
                                                aria-sort={
                                                    key ? (key.descending ? 'descending' : 'ascending') : undefined
                                                }
                                                className="px-3 py-2 font-medium whitespace-nowrap"
                                            >
                                                <button
                                                    type="button"
                                                    onClick={(event) => sortBy(column.name, event.shiftKey)}
                                                    title="Ordenar (con Mayús, añade el criterio)"
                                                    className="flex w-full items-center gap-1 text-left hover:text-gray-900 dark:hover:text-white"
                                                >
                                                    <span className="text-sm text-gray-900 dark:text-gray-100">
                                                        {column.name}
                                                    </span>
                                                    {isKey && <Badge tone="amber">PK</Badge>}
                                                    {key && (
                                                        <span className="inline-flex items-center gap-0.5 text-blue-700 dark:text-blue-300">
                                                            <FontAwesomeIcon
                                                                icon={key.descending ? faArrowDown : faArrowUp}
                                                                className="size-3"
                                                            />
                                                            {query.sort.length > 1 && position + 1}
                                                        </span>
                                                    )}
                                                </button>
                                                <span className="block font-normal">{column.dataType}</span>
                                            </th>
                                        );
                                    })}
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-gray-100 dark:divide-gray-700/60">
                                {shown.length === 0 && (
                                    <EmptyRow columns={table.columns.length + (editable ? 2 : 0)}>
                                        {query.filter.length > 0
                                            ? 'Ninguna fila cumple el filtro.'
                                            : 'La relación no tiene filas.'}
                                    </EmptyRow>
                                )}
                                {shown.map((row, index) => (
                                    <tr
                                        key={rows.offset + index}
                                        className={clsx(selected.has(index) && 'bg-blue-50 dark:bg-blue-950/40')}
                                    >
                                        {editable && (
                                            <td className="px-3 py-2 align-top">
                                                <input
                                                    type="checkbox"
                                                    aria-label={`Seleccionar la fila ${rows.offset + index + 1}`}
                                                    checked={selected.has(index)}
                                                    onChange={(event) =>
                                                        setSelected((current) => {
                                                            const next = new Set(current);

                                                            if (event.target.checked) {
                                                                next.add(index);
                                                            } else {
                                                                next.delete(index);
                                                            }

                                                            return next;
                                                        })
                                                    }
                                                    className="size-4 rounded border-gray-300 text-blue-700 dark:border-gray-600 dark:bg-gray-700"
                                                />
                                            </td>
                                        )}
                                        {editable && (
                                            <td className="px-1 py-2 align-top whitespace-nowrap">
                                                <Link
                                                    href={`${base}/edit?key=${rowAddress(row)}`}
                                                    aria-label={`Editar la fila ${rows.offset + index + 1}`}
                                                    title="Editar la fila"
                                                    className="rounded p-1.5 text-gray-500 hover:bg-gray-100 hover:text-blue-700 dark:text-gray-400 dark:hover:bg-gray-700 dark:hover:text-blue-300"
                                                >
                                                    <FontAwesomeIcon icon={faPen} />
                                                </Link>
                                                {table.writable && (
                                                    <Link
                                                        href={`${base}/create?copy=${rowAddress(row)}`}
                                                        aria-label={`Copiar la fila ${rows.offset + index + 1}`}
                                                        title="Copiar la fila en una nueva"
                                                        className="rounded p-1.5 text-gray-500 hover:bg-gray-100 hover:text-blue-700 dark:text-gray-400 dark:hover:bg-gray-700 dark:hover:text-blue-300"
                                                    >
                                                        <FontAwesomeIcon icon={faClone} />
                                                    </Link>
                                                )}
                                            </td>
                                        )}
                                        {table.columns.map((column, position) => {
                                            const fk = table.foreignKeys.find((candidate) =>
                                                candidate.columns.includes(column.name),
                                            );
                                            const target = fk && row[position] !== null ? link(fk, row) : null;
                                            const cut = rows.truncated.some(
                                                ([at, inColumn]) => at === index && inColumn === position,
                                            );

                                            const open = editing?.row === index && editing.column === position;
                                            const cell = <Cell value={row[position]} column={column} cut={cut} />;

                                            return (
                                                <td
                                                    key={column.name}
                                                    className="px-3 py-2 align-top"
                                                    onDoubleClick={() => startEditing(index, position, cut)}
                                                    onKeyDown={(event) => {
                                                        if (
                                                            event.key === 'F2' &&
                                                            event.target === event.currentTarget.querySelector('button')
                                                        ) {
                                                            startEditing(index, position, cut);
                                                        }
                                                    }}
                                                >
                                                    {open ? (
                                                        <CellEditor
                                                            column={column}
                                                            value={row[position]}
                                                            saving={store.processing}
                                                            error={store.errors.form}
                                                            reference={
                                                                referenceOf(table, column)
                                                                    ? urls.relationReferences(
                                                                          database,
                                                                          schema,
                                                                          kind,
                                                                          name,
                                                                          column.name,
                                                                      )
                                                                    : undefined
                                                            }
                                                            onSave={(value) => storeCell(row, column.name, value)}
                                                            onCancel={stopEditing}
                                                        />
                                                    ) : target && inPlace ? (
                                                        <span className="inline-flex items-start gap-1.5">
                                                            {cell}
                                                            <Link
                                                                href={target}
                                                                aria-label={`Ir a ${fk?.schema}.${fk?.table}`}
                                                                title={`Ir a ${fk?.schema}.${fk?.table}`}
                                                                className="text-blue-700 hover:text-blue-900 dark:text-blue-300 dark:hover:text-blue-100"
                                                            >
                                                                <FontAwesomeIcon
                                                                    icon={faArrowUpRightFromSquare}
                                                                    className="size-3"
                                                                />
                                                            </Link>
                                                        </span>
                                                    ) : target ? (
                                                        <Link
                                                            href={target}
                                                            title={`Ir a ${fk?.schema}.${fk?.table}`}
                                                            className="text-blue-700 hover:underline dark:text-blue-300"
                                                        >
                                                            {cell}
                                                        </Link>
                                                    ) : (
                                                        cell
                                                    )}
                                                </td>
                                            );
                                        })}
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </Card>

                    <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
                        <nav aria-label="Páginas" className="flex items-center gap-1">
                            <PageButton
                                label="Primera página"
                                disabled={query.page <= 1}
                                onClick={() => visit({ page: 1 })}
                            >
                                <FontAwesomeIcon icon={faAnglesLeft} />
                            </PageButton>
                            <PageButton
                                label="Página anterior"
                                disabled={query.page <= 1}
                                onClick={() => visit({ page: query.page - 1 })}
                            >
                                <FontAwesomeIcon icon={faAngleLeft} />
                            </PageButton>
                            <span className="px-2 text-sm tabular-nums">
                                Página {number(query.page)}
                                {lastPage !== null && ` de ${number(lastPage)}`}
                            </span>
                            <PageButton
                                label="Página siguiente"
                                disabled={!rows.hasMore}
                                onClick={() => visit({ page: query.page + 1 })}
                            >
                                <FontAwesomeIcon icon={faAngleRight} />
                            </PageButton>
                            <PageButton
                                label="Última página"
                                disabled={lastPage === null || query.page >= lastPage}
                                onClick={() => visit({ page: lastPage ?? 1 })}
                            >
                                <FontAwesomeIcon icon={faAnglesRight} />
                            </PageButton>
                        </nav>

                        {editable && (
                            <Button variant="danger" disabled={selected.size === 0} onClick={() => setDeleting(true)}>
                                <FontAwesomeIcon icon={faTrash} />
                                Eliminar{selected.size > 0 ? ` (${selected.size})` : ''}
                            </Button>
                        )}
                    </div>

                    {inPlace && (
                        <p className="mt-3 text-sm text-gray-500 dark:text-gray-400">
                            Doble clic en una celda para modificarla: Enter la guarda y Esc cancela. También se puede
                            abrir con F2.
                        </p>
                    )}

                    {!editable && relation.kind === 'tables' && (
                        <p className="mt-3 text-sm text-gray-500 dark:text-gray-400">
                            Esta tabla no tiene clave primaria ni un índice único sin nulos que identifique sus filas,
                            así que se muestran solo para lectura.
                        </p>
                    )}

                    <details className="mt-4 text-sm">
                        <summary className="cursor-pointer text-gray-600 dark:text-gray-300">Consulta</summary>
                        <div className="mt-2 flex items-start gap-2">
                            <pre className="min-w-0 flex-1 overflow-x-auto rounded border border-gray-200 bg-white p-3 font-mono text-xs break-all whitespace-pre-wrap dark:border-gray-700 dark:bg-gray-800">
                                {rows.sql}
                            </pre>
                            <Button variant="secondary" onClick={copy} aria-label="Copiar la consulta">
                                <FontAwesomeIcon icon={faCopy} />
                                {copied ? 'Copiada' : 'Copiar'}
                            </Button>
                        </div>
                    </details>
                </>
            )}

            <ConfirmDialog
                open={deleting}
                title="Eliminar filas"
                confirmLabel="Eliminar para siempre"
                error={drop.errors.confirm}
                busy={drop.processing}
                onClose={closeDelete}
                onConfirm={() =>
                    drop.send(
                        'delete',
                        base,
                        {
                            // As one text: the server trims every string of a form, and a key may have spaces.
                            rows: JSON.stringify([...selected].map((index) => keyAt.map((at) => shown[index][at]))),
                        },
                        () => {
                            setSelected(new Set());
                            closeDelete();
                        },
                    )
                }
            >
                <p>
                    Se{' '}
                    {selected.size === 1
                        ? 'eliminará la fila elegida'
                        : `eliminarán las ${selected.size} filas elegidas`}{' '}
                    de <strong className="break-all">{name}</strong>, y no se puede deshacer.
                </p>
            </ConfirmDialog>
        </>
    );
}

function PageButton({
    label,
    disabled,
    onClick,
    children,
}: {
    label: string;
    disabled: boolean;
    onClick: () => void;
    children: React.ReactNode;
}) {
    return (
        <button
            type="button"
            aria-label={label}
            title={label}
            disabled={disabled}
            onClick={onClick}
            className="rounded border border-gray-300 bg-white px-2.5 py-1.5 text-sm text-gray-700 hover:bg-gray-50 disabled:opacity-40 dark:border-gray-600 dark:bg-gray-800 dark:text-gray-200 dark:hover:bg-gray-700"
        >
            {children}
        </button>
    );
}
