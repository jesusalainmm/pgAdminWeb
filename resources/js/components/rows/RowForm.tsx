import { Link } from '@inertiajs/react';
import clsx from 'clsx';
import { useState } from 'react';
import { urls } from '../../lib/navigation';
import { referenceOf } from '../../lib/references';
import { useVisit } from '../../lib/useVisit';
import type { BrowseColumn, BrowseTable, FetchedRow, Nav } from '../../types';
import { Button, inputClass } from '../ui/form';
import { Card } from '../ui/PageHeader';
import { Badge } from '../ui/Table';
import ReferencePicker from './ReferencePicker';

type Mode = 'text' | 'null' | 'default';

interface Entry {
    mode: Mode;
    value: string;
}

interface Props {
    nav: Nav;
    table: BrowseTable;
    /** The row being changed, or the row a new one is copied from. */
    row: FetchedRow | null;
    /** The key of the row being changed. Not set when inserting. */
    editing: string[] | null;
}

/** PostgreSQL decides its value: all a row can do is leave it at `DEFAULT`. */
const locked = (column: BrowseColumn) => column.generated || column.identity === 'always';

const hasDefault = (column: BrowseColumn) => column.default !== null || column.identity !== null || column.generated;

/** Where each column starts: what the row holds, or what the column would be given if the row left it out. */
function initial(column: BrowseColumn, position: number, table: BrowseTable, row: FetchedRow | null, editing: boolean) {
    const held = row ? row.values[position] : undefined;

    if (editing) {
        return held === null || held === undefined ? { mode: 'null', value: '' } : { mode: 'text', value: held };
    }

    // A copy gets its own next number, not the original's.
    if (locked(column) || (hasDefault(column) && (!row || table.key.includes(column.name)))) {
        return { mode: 'default', value: '' };
    }

    if (row) {
        return held === null || held === undefined ? { mode: 'null', value: '' } : { mode: 'text', value: held };
    }

    return column.notNull ? { mode: 'text', value: '' } : { mode: 'null', value: '' };
}

const PLACEHOLDERS: Record<string, string> = {
    date: 'AAAA-MM-DD',
    time: 'HH:MM:SS',
    timetz: 'HH:MM:SS+00',
    timestamp: 'AAAA-MM-DD HH:MM:SS',
    timestamptz: 'AAAA-MM-DD HH:MM:SS+00',
    uuid: '00000000-0000-0000-0000-000000000000',
    json: '{"clave": "valor"}',
    jsonb: '{"clave": "valor"}',
    bytea: '\\xdeadbeef',
    inet: '192.168.0.1',
    interval: '1 day 2 hours',
};

function placeholder(column: BrowseColumn): string | undefined {
    if (column.category === 'A') {
        return '{uno,dos,tres}';
    }

    return PLACEHOLDERS[column.typeName];
}

const MULTILINE = ['text', 'json', 'jsonb', 'xml', 'bytea'];

interface ControlProps {
    id: string;
    column: BrowseColumn;
    entry: Entry;
    disabled: boolean;
    /** The `references` URL of a column that is a foreign key by itself. */
    reference?: string;
    /** What the row being changed holds in this column. */
    held?: string | null;
    onChange: (value: string) => void;
}

/**
 * The field for a column's value: a choice where the values are a few, the other table's where it is a foreign key,
 * a box where they are text.
 */
function Control({ id, column, entry, disabled, reference, held, onChange }: ControlProps) {
    const shown = entry.mode === 'text' ? entry.value : '';
    const hint =
        entry.mode === 'null' ? 'NULL' : entry.mode === 'default' ? (column.default ?? 'Valor predeterminado') : '';
    const options = column.category === 'B' ? ['true', 'false'] : column.enumValues;

    if (reference) {
        return (
            <ReferencePicker
                endpoint={reference}
                label={`Valor de ${column.name}`}
                id={id}
                value={shown}
                held={held}
                disabled={disabled}
                placeholder={hint || undefined}
                onChange={onChange}
                className={clsx(
                    inputClass,
                    column.category === 'N' && 'font-mono text-xs',
                    entry.mode !== 'text' && 'placeholder:italic',
                )}
            />
        );
    }

    if (options) {
        return (
            <select
                id={id}
                value={shown}
                disabled={disabled}
                onChange={(event) => onChange(event.target.value)}
                className={inputClass}
            >
                <option value="">{hint || 'Elige un valor…'}</option>
                {options.map((option) => (
                    <option key={option}>{option}</option>
                ))}
                {shown !== '' && !options.includes(shown) && <option>{shown}</option>}
            </select>
        );
    }

    const common = {
        id,
        value: shown,
        disabled,
        placeholder: hint || placeholder(column),
        spellCheck: false,
        autoComplete: 'off',
        onChange: (event: { target: { value: string } }) => onChange(event.target.value),
        className: clsx(
            inputClass,
            (column.category === 'N' || column.category === 'A' || MULTILINE.includes(column.typeName)) &&
                'font-mono text-xs',
            entry.mode !== 'text' && 'placeholder:italic',
        ),
    };

    return MULTILINE.includes(column.typeName) ? (
        <textarea {...common} rows={3} />
    ) : (
        <input {...common} type="text" inputMode={column.category === 'N' ? 'decimal' : undefined} />
    );
}

/** The form of a row: one field per column, each of them a value, `NULL` or the column's default. */
export default function RowForm({ nav, table, row, editing }: Props) {
    const database = nav.database;
    const schema = nav.schema ?? '';
    const kind = nav.kind ?? '';
    const name = nav.object ?? '';
    const base = urls.relationRows(database, schema, kind, name);
    const [start] = useState(() =>
        table.columns.map((column, position) => initial(column, position, table, row, editing !== null) as Entry),
    );
    const [entries, setEntries] = useState<Entry[]>(start);
    const blank = table.columns.map((column, position) => initial(column, position, table, null, false) as Entry);
    const visit = useVisit();

    const tooLong = (position: number) => row?.tooLong.includes(position) ?? false;
    const fixed = (column: BrowseColumn, position: number) => locked(column) || (editing !== null && tooLong(position));

    const set = (position: number, change: Partial<Entry>) =>
        setEntries((current) => current.map((entry, at) => (at === position ? { ...entry, ...change } : entry)));

    // Changing a row sends what differs from what it held; a new one sends what was filled in.
    const cells = table.columns.flatMap((column, position) => {
        const entry = entries[position];
        const before = start[position];

        if (fixed(column, position)) {
            return [];
        }

        if (editing !== null) {
            const changed = entry.mode !== before.mode || (entry.mode === 'text' && entry.value !== before.value);

            return changed ? [{ column: column.name, mode: entry.mode, value: entry.value }] : [];
        }

        return entry.mode === 'default' ? [] : [{ column: column.name, mode: entry.mode, value: entry.value }];
    });

    const submit = (again: boolean) =>
        visit.send(
            editing !== null ? 'put' : 'post',
            base,
            // One text, so what was typed reaches PostgreSQL as it is typed (the server trims form fields).
            { payload: JSON.stringify({ key: editing ?? [], values: cells, again }) },
            // The next row starts from an empty form: the page is the same one, so its state stays unless reset.
            () => {
                if (again) {
                    setEntries(blank);
                }
            },
        );

    const unchanged = editing !== null && cells.length === 0;
    const error = visit.errors.form ?? visit.errors.payload;

    return (
        <form
            onSubmit={(event) => {
                event.preventDefault();
                submit(false);
            }}
        >
            {error && (
                <p
                    role="alert"
                    className="mb-4 rounded border border-red-300 bg-red-50 p-3 text-sm break-words text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200"
                >
                    {error}
                </p>
            )}

            <Card className="!p-0">
                <ul className="divide-y divide-gray-100 dark:divide-gray-700/60">
                    {table.columns.map((column, position) => {
                        const entry = entries[position];
                        const id = `column-${position}`;
                        const frozen = fixed(column, position);
                        const isKey = table.key.includes(column.name);

                        return (
                            <li
                                key={column.name}
                                className="grid gap-2 px-4 py-3 md:grid-cols-[minmax(10rem,14rem)_minmax(0,1fr)_9.5rem] md:items-start md:gap-4"
                            >
                                <div className="min-w-0">
                                    <label htmlFor={id} className="block text-sm font-medium break-words">
                                        {column.name}
                                    </label>
                                    <p className="mt-0.5 flex flex-wrap items-center gap-1 text-xs text-gray-500 dark:text-gray-400">
                                        <span className="font-mono">{column.dataType}</span>
                                        {isKey && <Badge tone="amber">PK</Badge>}
                                        {column.notNull && <Badge tone="gray">obligatoria</Badge>}
                                        {column.generated && <Badge tone="blue">generada</Badge>}
                                        {column.identity && <Badge tone="blue">identidad</Badge>}
                                    </p>
                                </div>

                                <div className="min-w-0">
                                    <Control
                                        id={id}
                                        column={column}
                                        entry={entry}
                                        disabled={frozen}
                                        reference={
                                            referenceOf(table, column)
                                                ? urls.relationReferences(database, schema, kind, name, column.name)
                                                : undefined
                                        }
                                        held={
                                            editing !== null && start[position].mode === 'text'
                                                ? start[position].value
                                                : null
                                        }
                                        onChange={(value) => set(position, { mode: 'text', value })}
                                    />
                                    {column.generated && (
                                        <p className="mt-1 text-xs text-gray-500 dark:text-gray-400">
                                            PostgreSQL la calcula a partir de otras columnas.
                                        </p>
                                    )}
                                    {column.identity === 'always' && (
                                        <p className="mt-1 text-xs text-gray-500 dark:text-gray-400">
                                            La numera PostgreSQL siempre; no admite un valor propio.
                                        </p>
                                    )}
                                    {editing !== null && tooLong(position) && (
                                        <p className="mt-1 text-xs text-amber-700 dark:text-amber-300">
                                            El valor es demasiado largo para editarlo aquí, y se conserva como está.
                                        </p>
                                    )}
                                </div>

                                {frozen ? (
                                    <span className="text-xs text-gray-400 md:pt-2">
                                        {column.identity === 'always' || column.generated ? '—' : ''}
                                    </span>
                                ) : (
                                    <select
                                        aria-label={`Qué se guarda en ${column.name}`}
                                        value={entry.mode}
                                        onChange={(event) => set(position, { mode: event.target.value as Mode })}
                                        className={clsx(inputClass, 'md:w-auto')}
                                    >
                                        <option value="text">Valor</option>
                                        <option value="null" disabled={column.notNull}>
                                            NULL
                                        </option>
                                        {hasDefault(column) && <option value="default">Predeterminado</option>}
                                    </select>
                                )}
                            </li>
                        );
                    })}
                </ul>
            </Card>

            <div className="mt-4 flex flex-wrap items-center gap-2">
                <Button type="submit" disabled={visit.processing || unchanged}>
                    {editing !== null ? 'Guardar los cambios' : 'Insertar la fila'}
                </Button>
                {editing === null && (
                    <Button variant="secondary" disabled={visit.processing} onClick={() => submit(true)}>
                        Insertar y añadir otra
                    </Button>
                )}
                <Link
                    href={base}
                    className="rounded border border-gray-300 bg-white px-4 py-2 text-sm font-semibold text-gray-700 hover:bg-gray-50 dark:border-gray-600 dark:bg-gray-800 dark:text-gray-200 dark:hover:bg-gray-700"
                >
                    Cancelar
                </Link>
                {unchanged && <span className="text-sm text-gray-500 dark:text-gray-400">No hay cambios.</span>}
            </div>
        </form>
    );
}
