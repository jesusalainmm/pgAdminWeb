import clsx from 'clsx';
import { lazy, Suspense } from 'react';

const SqlEditor = lazy(() => import('./SqlEditor'));

interface Props {
    /** The text it starts with. To show another one, give it a new `key`. */
    value: string;
    onChange: (value: string) => void;
    /** What Ctrl+Enter does. */
    onSubmit: () => void;
    hint?: string;
    className?: string;
}

/** The SQL editor on its own, for a definition or a query. It is loaded when first shown. */
export default function CodeBox({ value, onChange, onSubmit, hint, className = 'h-80' }: Props) {
    return (
        <div
            className={clsx(
                'overflow-hidden rounded border border-gray-300 bg-white dark:border-gray-600 dark:bg-gray-900',
                className,
            )}
        >
            <Suspense fallback={<p className="p-3 text-sm text-gray-500">Cargando el editor…</p>}>
                <SqlEditor value={value} onChange={onChange} onRun={onSubmit} hint={hint} completion={null} />
            </Suspense>
        </div>
    );
}
