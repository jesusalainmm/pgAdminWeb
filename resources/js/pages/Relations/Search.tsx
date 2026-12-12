import { Head, router } from '@inertiajs/react';
import clsx from 'clsx';
import { useState } from 'react';
import { OPERATORS } from '../../components/rows/FilterPanel';
import { Button, inputClass } from '../../components/ui/form';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import type { BrowseColumn, BrowseTable, Condition, Nav, Operator, RelationInfo } from '../../types';

interface Props {
    nav: Nav;
    relation: RelationInfo;
    table: BrowseTable;
}

const ORDERED: Operator[] = ['eq', 'ne', 'lt', 'le', 'gt', 'ge'];
const NULLS: Operator[] = ['null', 'not_null'];

/** What can be asked of a column, by what its values are. The first is what the row starts with. */
function operatorsOf(column: BrowseColumn): Operator[] {
    switch (column.category) {
        case 'N':
        case 'D':
        case 'T':
            return [...ORDERED, ...NULLS];
        case 'B':
        case 'E':
            return ['eq', 'ne', ...NULLS];
        case 'S':
            return ['contains', 'begins', 'ends', 'eq', 'ne', ...NULLS];
        default:
            return ['contains', 'eq', 'ne', ...NULLS];
    }
}

interface Entry {
    operator: Operator;
    value: string;
}

const takesValue = (operator: Operator) => !NULLS.includes(operator);

/** Buscar: ask each column what it should hold. What is left empty is not asked, and the answer is the rows page. */
export default function Search({ nav, table }: Props) {
    const [entries, setEntries] = useState<Entry[]>(() =>
        table.columns.map((column) => ({ operator: operatorsOf(column)[0], value: '' })),
    );
    const database = nav.database;
    const schema = nav.schema ?? '';
    const kind = nav.kind ?? '';
    const name = nav.object ?? '';

    const change = (position: number, patch: Partial<Entry>) =>
        setEntries((current) => current.map((entry, at) => (at === position ? { ...entry, ...patch } : entry)));

    const conditions: Condition[] = table.columns.flatMap((column, position) => {
        const { operator, value } = entries[position];

        return !takesValue(operator) || value !== ''
            ? [{ column: column.name, operator, value: takesValue(operator) ? value : '' }]
            : [];
    });

    const submit = () => {
        const base = urls.relationRows(database, schema, kind, name);

        router.get(base, conditions.length > 0 ? { filter: JSON.stringify(conditions) } : {});
    };

    return (
        <>
            <Head title={`Buscar · ${name}`} />
            <PageHeader
                title={`Buscar en ${name}`}
                subtitle="Todas las condiciones que rellenes tienen que cumplirse. Lo que dejes vacío no se pregunta."
            />

            <form
                onSubmit={(event) => {
                    event.preventDefault();
                    submit();
                }}
            >
                <Card className="!p-0">
                    <ul className="divide-y divide-gray-100 dark:divide-gray-700/60">
                        {table.columns.map((column, position) => {
                            const entry = entries[position];
                            const id = `search-${position}`;
                            const options = column.category === 'B' ? ['true', 'false'] : column.enumValues;

                            return (
                                <li
                                    key={column.name}
                                    className="grid gap-2 px-4 py-3 md:grid-cols-[minmax(10rem,14rem)_12rem_minmax(0,1fr)] md:items-center md:gap-4"
                                >
                                    <div className="min-w-0">
                                        <label htmlFor={id} className="block text-sm font-medium break-words">
                                            {column.name}
                                        </label>
                                        <span className="font-mono text-xs text-gray-500 dark:text-gray-400">
                                            {column.dataType}
                                        </span>
                                    </div>

                                    <select
                                        aria-label={`Condición sobre ${column.name}`}
                                        value={entry.operator}
                                        onChange={(event) =>
                                            change(position, { operator: event.target.value as Operator })
                                        }
                                        className={inputClass}
                                    >
                                        {operatorsOf(column).map((operator) => (
                                            <option key={operator} value={operator}>
                                                {OPERATORS.find((candidate) => candidate.value === operator)?.label}
                                            </option>
                                        ))}
                                    </select>

                                    {!takesValue(entry.operator) ? (
                                        <span className="text-sm text-gray-400">—</span>
                                    ) : options ? (
                                        <select
                                            id={id}
                                            value={entry.value}
                                            onChange={(event) => change(position, { value: event.target.value })}
                                            className={inputClass}
                                        >
                                            <option value="">(sin condición)</option>
                                            {options.map((option) => (
                                                <option key={option}>{option}</option>
                                            ))}
                                        </select>
                                    ) : (
                                        <input
                                            id={id}
                                            value={entry.value}
                                            maxLength={2000}
                                            autoComplete="off"
                                            spellCheck={false}
                                            onChange={(event) => change(position, { value: event.target.value })}
                                            className={clsx(inputClass, column.category === 'N' && 'font-mono text-xs')}
                                        />
                                    )}
                                </li>
                            );
                        })}
                    </ul>
                </Card>

                <div className="mt-4 flex flex-wrap items-center gap-2">
                    <Button type="submit">Buscar</Button>
                    <Button
                        variant="secondary"
                        onClick={() =>
                            setEntries(table.columns.map((column) => ({ operator: operatorsOf(column)[0], value: '' })))
                        }
                    >
                        Vaciar el formulario
                    </Button>
                    <span className="text-sm text-gray-500 dark:text-gray-400">
                        {conditions.length === 0
                            ? 'Sin condiciones: se mostrarán todas las filas.'
                            : `${conditions.length} ${conditions.length === 1 ? 'condición' : 'condiciones'}`}
                    </span>
                </div>
            </form>
        </>
    );
}
