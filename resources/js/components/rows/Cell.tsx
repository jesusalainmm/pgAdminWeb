import clsx from 'clsx';
import { useState } from 'react';
import type { BrowseColumn } from '../../types';

/** A JSON value laid out for reading, or the text as it is if it isn't JSON after all. */
function pretty(value: string, column: Pick<BrowseColumn, 'typeName'>): string {
    if (column.typeName !== 'json' && column.typeName !== 'jsonb') {
        return value;
    }

    try {
        return JSON.stringify(JSON.parse(value), null, 2);
    } catch {
        return value;
    }
}

interface Props {
    value: string | null;
    column: Pick<BrowseColumn, 'typeName' | 'category'>;
    /** The value was cut where it was too long to send. */
    cut: boolean;
}

/** One value of a row: clipped to the line, and a click opens it in full. */
export default function Cell({ value, column, cut }: Props) {
    const [open, setOpen] = useState(false);

    if (value === null) {
        return <span className="text-gray-400 italic dark:text-gray-500">NULL</span>;
    }

    const numeric = column.category === 'N';
    const monospace = column.category === 'U' || column.category === 'A' || column.typeName === 'bytea';
    const long = open || value.length > 60 || value.includes('\n');

    return (
        <button
            type="button"
            onClick={() => setOpen((current) => !current)}
            title={open ? undefined : cut ? `${value}…` : value}
            aria-expanded={long ? open : undefined}
            className={clsx(
                'block max-w-full cursor-default text-left',
                numeric && 'ml-auto text-right tabular-nums',
                monospace && 'font-mono text-xs',
                column.category === 'B' &&
                    (value.startsWith('t') ? 'text-green-700 dark:text-green-400' : 'text-red-700 dark:text-red-400'),
                open ? 'break-all whitespace-pre-wrap' : 'max-w-xs truncate sm:max-w-sm',
                long && 'cursor-pointer',
            )}
        >
            {open ? pretty(value, column) : value}
            {cut && (
                <span className="ml-1 rounded bg-amber-100 px-1 text-xs text-amber-900 dark:bg-amber-900/40 dark:text-amber-200">
                    …cortado
                </span>
            )}
        </button>
    );
}
