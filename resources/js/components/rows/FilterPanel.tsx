import { faPlus, faXmark } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useState } from 'react';
import type { BrowseColumn, Condition, Operator } from '../../types';
import { Button, inputClass } from '../ui/form';

export const OPERATORS: {
    value: Operator;
    label: string;
    needsValue: boolean;
}[] = [
    { value: 'eq', label: 'es igual a', needsValue: true },
    { value: 'ne', label: 'es distinto de', needsValue: true },
    { value: 'lt', label: 'es menor que', needsValue: true },
    { value: 'le', label: 'es menor o igual que', needsValue: true },
    { value: 'gt', label: 'es mayor que', needsValue: true },
    { value: 'ge', label: 'es mayor o igual que', needsValue: true },
    { value: 'contains', label: 'contiene', needsValue: true },
    { value: 'begins', label: 'empieza por', needsValue: true },
    { value: 'ends', label: 'termina en', needsValue: true },
    { value: 'null', label: 'es nulo', needsValue: false },
    { value: 'not_null', label: 'no es nulo', needsValue: false },
];

const MAX_CONDITIONS = 12;

interface Props {
    columns: BrowseColumn[];
    applied: Condition[];
    onApply: (conditions: Condition[]) => void;
}

/** The conditions the rows have to meet, all of them. It is applied only when the person says so. */
export default function FilterPanel({ columns, applied, onApply }: Props) {
    const [draft, setDraft] = useState<Condition[]>(applied);
    const blank = (): Condition => ({
        column: columns[0]?.name ?? '',
        operator: 'eq',
        value: '',
    });
    const change = (index: number, patch: Partial<Condition>) =>
        setDraft((current) => current.map((condition, at) => (at === index ? { ...condition, ...patch } : condition)));
    const needsValue = (condition: Condition) => OPERATORS.find((o) => o.value === condition.operator)?.needsValue;
    const same = JSON.stringify(draft) === JSON.stringify(applied);

    return (
        <form
            className="space-y-2"
            onSubmit={(event) => {
                event.preventDefault();
                onApply(draft.map((c) => (needsValue(c) ? c : { ...c, value: '' })));
            }}
        >
            {draft.length === 0 && (
                <p className="text-sm text-gray-500 dark:text-gray-400">
                    Sin condiciones: se muestran todas las filas.
                </p>
            )}

            {draft.map((condition, index) => (
                <div key={index} className="flex flex-wrap items-center gap-2">
                    <select
                        aria-label="Columna"
                        className={`${inputClass} !w-auto min-w-36`}
                        value={condition.column}
                        onChange={(event) => change(index, { column: event.target.value })}
                    >
                        {columns.map((column) => (
                            <option key={column.name}>{column.name}</option>
                        ))}
                    </select>
                    <select
                        aria-label="Operador"
                        className={`${inputClass} !w-auto`}
                        value={condition.operator}
                        onChange={(event) => change(index, { operator: event.target.value as Operator })}
                    >
                        {OPERATORS.map((operator) => (
                            <option key={operator.value} value={operator.value}>
                                {operator.label}
                            </option>
                        ))}
                    </select>
                    {needsValue(condition) && (
                        <input
                            aria-label="Valor"
                            className={`${inputClass} min-w-40 flex-1`}
                            value={condition.value}
                            maxLength={2000}
                            onChange={(event) => change(index, { value: event.target.value })}
                            autoComplete="off"
                        />
                    )}
                    <button
                        type="button"
                        aria-label="Quitar condición"
                        title="Quitar condición"
                        onClick={() => setDraft((current) => current.filter((_, at) => at !== index))}
                        className="rounded p-2 text-gray-500 hover:bg-gray-100 hover:text-red-600 dark:hover:bg-gray-700"
                    >
                        <FontAwesomeIcon icon={faXmark} />
                    </button>
                </div>
            ))}

            <div className="flex flex-wrap gap-2 pt-1">
                <Button
                    variant="secondary"
                    disabled={draft.length >= MAX_CONDITIONS || columns.length === 0}
                    onClick={() => setDraft((current) => [...current, blank()])}
                >
                    <FontAwesomeIcon icon={faPlus} />
                    Añadir condición
                </Button>
                <Button type="submit" disabled={same}>
                    Aplicar
                </Button>
                {(draft.length > 0 || applied.length > 0) && (
                    <Button
                        variant="secondary"
                        onClick={() => {
                            setDraft([]);
                            onApply([]);
                        }}
                    >
                        Quitar el filtro
                    </Button>
                )}
            </div>
        </form>
    );
}
