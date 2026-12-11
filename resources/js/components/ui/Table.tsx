import clsx from 'clsx';
import type { ReactNode, ThHTMLAttributes, TdHTMLAttributes } from 'react';
import { Card } from './PageHeader';

/** A table in a card that scrolls sideways when the screen is too narrow for it. */
export function Table({ children, className }: { children: ReactNode; className?: string }) {
    return (
        <Card className={clsx('overflow-x-auto !p-0', className)}>
            <table className="w-full text-sm">{children}</table>
        </Card>
    );
}

export function Thead({ children }: { children: ReactNode }) {
    return (
        <thead className="border-b border-gray-200 text-left text-xs text-gray-500 uppercase dark:border-gray-700 dark:text-gray-400">
            <tr>{children}</tr>
        </thead>
    );
}

export function Th({ className, ...props }: ThHTMLAttributes<HTMLTableCellElement>) {
    return <th scope="col" className={clsx('px-3 py-2 font-medium whitespace-nowrap', className)} {...props} />;
}

export function Tbody({ children }: { children: ReactNode }) {
    return <tbody className="divide-y divide-gray-100 dark:divide-gray-700/60">{children}</tbody>;
}

export function Td({ className, ...props }: TdHTMLAttributes<HTMLTableCellElement>) {
    return <td className={clsx('px-3 py-2 align-top', className)} {...props} />;
}

export function EmptyRow({ columns, children }: { columns: number; children: ReactNode }) {
    return (
        <tr>
            <td colSpan={columns} className="px-3 py-8 text-center text-gray-500 dark:text-gray-400">
                {children}
            </td>
        </tr>
    );
}

export function Badge({
    children,
    tone = 'gray',
}: {
    children: ReactNode;
    tone?: 'gray' | 'blue' | 'amber' | 'red' | 'green';
}) {
    return (
        <span
            className={clsx(
                'inline-block rounded px-1.5 py-0.5 text-xs whitespace-nowrap',
                tone === 'gray' && 'bg-gray-200 text-gray-700 dark:bg-gray-700 dark:text-gray-200',
                tone === 'blue' && 'bg-blue-100 text-blue-800 dark:bg-blue-900/50 dark:text-blue-200',
                tone === 'amber' && 'bg-amber-100 text-amber-900 dark:bg-amber-900/40 dark:text-amber-200',
                tone === 'red' && 'bg-red-100 text-red-800 dark:bg-red-900/40 dark:text-red-200',
                tone === 'green' && 'bg-green-100 text-green-800 dark:bg-green-900/40 dark:text-green-200',
            )}
        >
            {children}
        </span>
    );
}

/** The search box above a table. */
export function SearchBox({
    value,
    onChange,
    label,
}: {
    value: string;
    onChange: (value: string) => void;
    label: string;
}) {
    return (
        <input
            type="search"
            value={value}
            onChange={(event) => onChange(event.target.value)}
            placeholder={`${label}…`}
            aria-label={label}
            className="w-full rounded border border-gray-300 bg-white px-3 py-2 text-sm sm:w-72 dark:border-gray-600 dark:bg-gray-700"
        />
    );
}
