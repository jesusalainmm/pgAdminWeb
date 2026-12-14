import { faCircleCheck, faCircleExclamation, faSpinner } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useEffect, useEffectEvent, useState } from 'react';
import { getJson, sendJson } from '../../lib/api';
import { urls } from '../../lib/navigation';
import { TREE_STALE } from '../../lib/sql';
import { Button } from '../ui/form';

interface Failure {
    message: string;
    line: number | null;
    statement: number | null;
    /** Statements that ran and stayed. */
    kept: number;
    cancelled: boolean;
}

interface Status {
    state: 'running' | 'done' | 'failed';
    progress: { total: number; done: number; statements: number; rows: number };
    failure: Failure | null;
}

const count = (value: number, one: string, many: string) => `${value.toLocaleString('es')} ${value === 1 ? one : many}`;

function outcome({ statements, rows }: Status['progress']): string {
    const parts = [];

    if (statements > 0) {
        parts.push(count(statements, 'sentencia', 'sentencias'));
    }

    if (rows > 0) {
        parts.push(count(rows, 'fila', 'filas'));
    }

    return parts.length > 0 ? `Importación terminada: ${parts.join(' y ')}.` : 'Importación terminada.';
}

/** How an import goes, asked again until it ends. It runs on the server: leaving the page doesn't stop it. */
export default function ImportProgress({ id, onEnd }: { id: string; onEnd: () => void }) {
    const [status, setStatus] = useState<Status | null>(null);
    const [error, setError] = useState('');
    const [cancelling, setCancelling] = useState(false);

    const ended = useEffectEvent(() => {
        // A script may have created or dropped anything.
        window.dispatchEvent(new Event(TREE_STALE));
        onEnd();
    });

    useEffect(() => {
        const controller = new AbortController();
        let timer = 0;

        const poll = async () => {
            try {
                const next = await getJson<Status>(urls.importStatus(id), controller.signal);

                setStatus(next);

                if (next.state !== 'running') {
                    ended();

                    return;
                }
            } catch (failure) {
                if (!controller.signal.aborted) {
                    setError(failure instanceof Error ? failure.message : 'No se pudo consultar el avance.');
                    ended();
                }

                return;
            }

            timer = window.setTimeout(poll, 700);
        };

        void poll();

        return () => {
            controller.abort();
            window.clearTimeout(timer);
        };
    }, [id]);

    const cancel = async () => {
        setCancelling(true);

        try {
            await sendJson('DELETE', urls.importStatus(id));
        } catch (failure) {
            setError(failure instanceof Error ? failure.message : 'No se pudo cancelar.');
        }
    };

    const running = !error && (status === null || status.state === 'running');
    const percent =
        status && status.progress.total > 0 ? Math.round((status.progress.done / status.progress.total) * 100) : 0;
    const failure = status?.failure;

    return (
        <div className="space-y-3" aria-live="polite">
            {running && (
                <>
                    <p className="flex items-center gap-2 text-sm font-medium">
                        <FontAwesomeIcon icon={faSpinner} spin />
                        {cancelling ? 'Cancelando…' : 'Importando…'}
                    </p>
                    <progress className="h-2 w-full" max={100} value={percent} />
                    <p className="text-xs text-gray-500 dark:text-gray-400">
                        {percent}%
                        {status !== null &&
                            status.progress.statements > 0 &&
                            ` · ${count(status.progress.statements, 'sentencia', 'sentencias')}`}
                    </p>
                    <Button variant="secondary" onClick={() => void cancel()} disabled={cancelling}>
                        Cancelar
                    </Button>
                </>
            )}

            {error && (
                <p role="alert" className="text-sm text-red-700 dark:text-red-400">
                    {error}
                </p>
            )}

            {status?.state === 'done' && (
                <p className="flex gap-2 rounded border border-green-300 bg-green-50 p-3 text-sm text-green-900 dark:border-green-800 dark:bg-green-950 dark:text-green-200">
                    <FontAwesomeIcon icon={faCircleCheck} className="mt-0.5" />
                    <span>{outcome(status.progress)}</span>
                </p>
            )}

            {failure && (
                <div
                    role="alert"
                    className="flex gap-2 rounded border border-red-300 bg-red-50 p-3 text-sm break-words text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200"
                >
                    <FontAwesomeIcon icon={faCircleExclamation} className="mt-0.5 shrink-0" />
                    <div className="min-w-0 space-y-1">
                        <p className="font-medium whitespace-pre-wrap">{failure.message}</p>
                        {failure.line !== null && (
                            <p>
                                Línea {failure.line.toLocaleString('es')} del archivo
                                {failure.statement !== null && ` (sentencia ${failure.statement})`}.
                            </p>
                        )}
                        <p>
                            {failure.kept === 0
                                ? 'No quedó nada aplicado.'
                                : failure.kept === 1
                                  ? 'La sentencia anterior quedó aplicada.'
                                  : `Las ${failure.kept.toLocaleString('es')} sentencias anteriores quedaron aplicadas.`}
                        </p>
                    </div>
                </div>
            )}
        </div>
    );
}
