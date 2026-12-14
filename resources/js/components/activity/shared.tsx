import { useState } from 'react';

/** What the person is about to do to a process, pending their confirmation. */
export interface SignalRequest {
    signal: 'cancel' | 'terminate';
    pid: number;
    user: string | null;
    database: string | null;
}

/** A statement in two lines, opened on demand. */
export function Statement({ text, truncated }: { text: string | null; truncated?: boolean }) {
    const [open, setOpen] = useState(false);

    if (text === null) {
        return <span className="text-gray-400">—</span>;
    }

    const long = text.length > 90 || text.includes('\n');

    return (
        <div className="max-w-xl min-w-56">
            {/* `line-clamp` sets the display itself, so the collapsed one must not also be `block`. */}
            <code
                className={`font-mono text-xs break-words ${open ? 'block max-h-64 overflow-y-auto whitespace-pre-wrap' : 'line-clamp-2'}`}
            >
                {open ? text : text.replace(/\s+/g, ' ').trim()}
                {open && truncated && '…'}
            </code>
            {long && (
                <button
                    type="button"
                    onClick={() => setOpen(!open)}
                    aria-expanded={open}
                    className="mt-0.5 text-xs text-blue-700 hover:underline dark:text-blue-300"
                >
                    {open ? 'Menos' : 'Ver completa'}
                </button>
            )}
        </div>
    );
}

export function SignalButtons({
    request,
    cancellable,
    onAsk,
}: {
    request: Omit<SignalRequest, 'signal'>;
    /** Whether it is running something that could be stopped. */
    cancellable: boolean;
    onAsk: (request: SignalRequest) => void;
}) {
    const style = 'rounded px-2 py-1 text-xs font-semibold whitespace-nowrap';

    return (
        <div className="flex justify-end gap-1">
            {cancellable && (
                <button
                    type="button"
                    onClick={() => onAsk({ ...request, signal: 'cancel' })}
                    aria-label={`Cancelar la consulta del proceso ${request.pid}`}
                    className={`${style} text-amber-800 hover:bg-amber-50 dark:text-amber-300 dark:hover:bg-amber-950`}
                >
                    Cancelar
                </button>
            )}
            <button
                type="button"
                onClick={() => onAsk({ ...request, signal: 'terminate' })}
                aria-label={`Terminar la sesión del proceso ${request.pid}`}
                className={`${style} text-red-700 hover:bg-red-50 dark:text-red-300 dark:hover:bg-red-950`}
            >
                Terminar
            </button>
        </div>
    );
}

export const blockers = (pids: number[]) =>
    pids.map((pid) => (pid === 0 ? 'una transacción preparada' : pid)).join(', ');
