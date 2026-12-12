import clsx from 'clsx';
import { useState } from 'react';
import { sendJson } from '../../lib/api';
import { urls } from '../../lib/navigation';
import { referenceOf } from '../../lib/references';
import { tabId, type ChangeReply, type StatementResult, type TransactionState } from '../../lib/sql';
import type { BrowseColumn } from '../../types';
import Cell from '../rows/Cell';
import CellEditor from '../rows/CellEditor';

/** How `Cell` should lay out a value of this type. */
function category(type: string | null): string {
    if (type === null) {
        return 'S';
    }

    if (/^(int[248]|float[48]|numeric|oid|money)$/.test(type)) {
        return 'N';
    }

    if (type === 'bool') {
        return 'B';
    }

    return type.endsWith('[]') || type === 'uuid' ? 'A' : 'S';
}

/** A query writes a boolean as `t` or `f`; the editor offers `true` and `false`. */
function written(value: string | null, column: BrowseColumn): string | null {
    if (value === null || column.category !== 'B') {
        return value;
    }

    return value === 't' ? 'true' : value === 'f' ? 'false' : value;
}

interface Editing {
    /** The result the editor was opened on: a new run closes it. */
    of: StatementResult;
    row: number;
    column: number;
    saving: boolean;
    error?: string;
}

interface Props {
    database: string;
    result: StatementResult;
    onSaved: (result: StatementResult, transaction: TransactionState) => void;
}

/** The rows of one result. When they are rows of a table, a double click (or F2) on a cell edits it. */
export default function ResultGrid({ database, result, onSaved }: Props) {
    const [editing, setEditing] = useState<Editing | null>(null);
    const { editable } = result;
    const cut = new Set(result.truncated.map(([row, column]) => `${row}:${column}`));
    const open = editing?.of === result ? editing : null;

    /** The column of the table behind a cell that can be edited. */
    const target = (row: number, position: number): BrowseColumn | null => {
        const column = editable?.columns[position];

        // PostgreSQL computes some, a value cut for the page isn't the whole value to put back, and a row is only
        // known by the whole of its key.
        if (
            !editable ||
            !column ||
            column.generated ||
            column.identity === 'always' ||
            cut.has(`${row}:${position}`) ||
            editable.key.some((at) => cut.has(`${row}:${at}`) || result.rows[row]?.[at] === null)
        ) {
            return null;
        }

        return column;
    };

    const start = (row: number, column: number) => {
        if (!open?.saving && target(row, column)) {
            window.getSelection()?.removeAllRanges();
            setEditing({ of: result, row, column, saving: false });
        }
    };

    const save = async (at: Editing, column: BrowseColumn, value: string | null) => {
        const row = result.rows[at.row];

        if (!editable || !row) {
            return;
        }

        const shown = editable.columns.flatMap((found, position) => (found ? [{ name: found.name, position }] : []));
        const refuse = (error: string) => setEditing({ ...at, saving: false, error });

        setEditing({ ...at, saving: true });

        try {
            const reply = await sendJson<ChangeReply>('POST', urls.sqlChanges(database), {
                // As one text: the server trims the strings of an input, and the blanks of a value are part of it.
                payload: JSON.stringify({
                    tab: tabId(),
                    schema: editable.schema,
                    table: editable.table,
                    key: editable.key.map((position) => row[position]),
                    column: column.name,
                    value,
                    returning: shown.map(({ name }) => name),
                }),
            });

            if (reply.status === 'refused') {
                refuse(reply.error);

                return;
            }

            if (reply.status === 'busy') {
                refuse('Esta pestaña está ejecutando otra cosa: espera a que termine.');

                return;
            }

            const next = [...row];
            const written = new Set(shown.map(({ position }) => position));
            const truncated = result.truncated.filter(([line, position]) => line !== at.row || !written.has(position));

            shown.forEach(({ position }, index) => {
                next[position] = reply.values[index] ?? null;

                if (reply.truncated.includes(index)) {
                    truncated.push([at.row, position]);
                }
            });

            setEditing(null);
            onSaved(
                { ...result, rows: result.rows.map((old, line) => (line === at.row ? next : old)), truncated },
                reply.transaction,
            );
        } catch (error) {
            refuse(error instanceof Error ? error.message : 'No se pudo guardar.');
        }
    };

    return (
        <div className="space-y-1.5">
            {editable && result.rows.length > 0 && (
                <p className="text-xs text-gray-500 dark:text-gray-400">
                    Filas de {editable.schema}.{editable.table}: doble clic en una celda (o F2) para editarla.
                    {editable.columns.includes(null) && ' Las columnas calculadas cambian al volver a ejecutar.'}
                </p>
            )}
            <div className="max-h-[60vh] overflow-auto rounded-lg border border-gray-200 bg-white dark:border-gray-700 dark:bg-gray-800">
                {/* As wide as its content: stretched, a few short columns drift apart from their headers. */}
                <table className="text-sm">
                    <thead className="sticky top-0 bg-gray-100 text-left text-xs text-gray-600 dark:bg-gray-700 dark:text-gray-300">
                        <tr>
                            <th scope="col" className="px-2 py-2 text-right font-normal text-gray-400">
                                #
                            </th>
                            {result.columns.map((column, index) => (
                                // Names repeat (two `?column?`), so the position is what tells them apart.
                                <th
                                    key={index}
                                    scope="col"
                                    className={clsx(
                                        'px-3 py-2 font-medium whitespace-nowrap',
                                        category(column.dataType) === 'N' && 'text-right',
                                    )}
                                >
                                    {column.name}
                                    {column.dataType && (
                                        <span className="ml-1.5 font-normal text-gray-400">{column.dataType}</span>
                                    )}
                                </th>
                            ))}
                        </tr>
                    </thead>
                    <tbody className="divide-y divide-gray-100 dark:divide-gray-700/60">
                        {result.rows.map((row, line) => (
                            <tr key={line} className="hover:bg-blue-50/60 dark:hover:bg-gray-700/40">
                                <td className="px-2 py-1.5 text-right align-top text-xs text-gray-400 tabular-nums">
                                    {line + 1}
                                </td>
                                {row.map((value, index) => {
                                    const column = target(line, index);
                                    const edited = open && open.row === line && open.column === index ? open : null;

                                    return (
                                        <td
                                            key={index}
                                            className="px-3 py-1.5 align-top"
                                            // A NULL has no button to focus, so the cell itself takes F2.
                                            tabIndex={column && value === null && !edited ? 0 : undefined}
                                            onDoubleClick={() => start(line, index)}
                                            onKeyDown={(event) => {
                                                if (event.key === 'F2' && !edited) {
                                                    start(line, index);
                                                }
                                            }}
                                        >
                                            {edited && editable && column ? (
                                                <CellEditor
                                                    column={column}
                                                    value={written(value, column)}
                                                    saving={edited.saving}
                                                    error={edited.error}
                                                    reference={
                                                        referenceOf(editable, column)
                                                            ? urls.relationReferences(
                                                                  database,
                                                                  editable.schema,
                                                                  'tables',
                                                                  editable.table,
                                                                  column.name,
                                                              )
                                                            : undefined
                                                    }
                                                    onSave={(typed) => void save(edited, column, typed)}
                                                    onCancel={() => setEditing(null)}
                                                />
                                            ) : (
                                                <Cell
                                                    value={value}
                                                    column={{
                                                        typeName: result.columns[index]?.dataType ?? 'text',
                                                        category: category(result.columns[index]?.dataType ?? null),
                                                    }}
                                                    cut={cut.has(`${line}:${index}`)}
                                                />
                                            )}
                                        </td>
                                    );
                                })}
                            </tr>
                        ))}
                        {result.rows.length === 0 && (
                            <tr>
                                <td
                                    colSpan={result.columns.length + 1}
                                    className="px-3 py-6 text-center text-gray-500 dark:text-gray-400"
                                >
                                    Sin filas.
                                </td>
                            </tr>
                        )}
                    </tbody>
                </table>
            </div>
        </div>
    );
}
