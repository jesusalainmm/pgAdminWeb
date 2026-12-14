import {
    faCircleExclamation,
    faFileExport,
    faLocationArrow,
    faTriangleExclamation,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import clsx from 'clsx';
import { useState, type ReactNode } from 'react';
import { urls } from '../../lib/navigation';
import { tabId, type DbError, type DoneReply, type Notice, type StatementResult } from '../../lib/sql';
import type { TransactionState, Workspace } from '../../lib/sql';
import ExportForm from '../transfer/ExportForm';
import Modal, { ModalBody } from '../ui/Modal';
import ExplainTree from './ExplainTree';
import ResultGrid from './ResultGrid';

const count = (value: number) => value.toLocaleString('es');
const rows = (value: number) => `${count(value)} ${value === 1 ? 'fila' : 'filas'}`;

function Alert({ tone, children }: { tone: 'error' | 'warning'; children: ReactNode }) {
    return (
        <div
            role="alert"
            className={clsx(
                'flex gap-2 rounded border p-3 text-sm break-words',
                tone === 'error'
                    ? 'border-red-300 bg-red-50 text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200'
                    : 'border-amber-300 bg-amber-50 text-amber-900 dark:border-amber-800 dark:bg-amber-950 dark:text-amber-200',
            )}
        >
            <FontAwesomeIcon
                icon={tone === 'error' ? faCircleExclamation : faTriangleExclamation}
                className="mt-0.5 shrink-0"
            />
            <div className="min-w-0 space-y-1">{children}</div>
        </div>
    );
}

function Failure({ error, onGoTo }: { error: DbError; onGoTo: (position: number) => void }) {
    const position = error.position;

    return (
        <Alert tone="error">
            <p className="font-medium whitespace-pre-wrap">{error.message}</p>
            {error.detail && <p className="whitespace-pre-wrap">Detalle: {error.detail}</p>}
            {error.hint && <p className="whitespace-pre-wrap">Sugerencia: {error.hint}</p>}
            <p className="text-xs opacity-75">SQLSTATE {error.code}</p>
            {position !== null && (
                <button
                    type="button"
                    onClick={() => onGoTo(position)}
                    className="inline-flex items-center gap-1.5 font-medium underline"
                >
                    <FontAwesomeIcon icon={faLocationArrow} />
                    Ir al error
                </button>
            )}
        </Alert>
    );
}

function summary(result: StatementResult): string {
    if (result.error) {
        return 'Error';
    }

    if (result.columns.length > 0) {
        if (!result.hasMore) {
            return rows(result.rows.length);
        }

        return result.total === null
            ? `Primeras ${rows(result.rows.length)}; hay más`
            : `Primeras ${count(result.rows.length)} de ${rows(result.total)}`;
    }

    if (result.affected !== null) {
        return `${rows(result.affected)} ${result.affected === 1 ? 'afectada' : 'afectadas'}`;
    }

    return 'Listo';
}

function Notices({ notices }: { notices: Notice[] }) {
    if (notices.length === 0) {
        return null;
    }

    return (
        <ul className="space-y-1 rounded border border-gray-200 bg-gray-50 p-3 text-xs dark:border-gray-700 dark:bg-gray-800/60">
            {notices.map((notice, position) => (
                <li key={position} className="break-words whitespace-pre-wrap">
                    <span className="font-semibold">{notice.severity}:</span> {notice.message}
                    {notice.detail && ` — ${notice.detail}`}
                </li>
            ))}
        </ul>
    );
}

function Lost() {
    return (
        <Alert tone="warning">
            La conexión de esta pestaña se cerró y su transacción se perdió: lo que no habías confirmado se deshizo.
            Esto se ejecutó en una conexión nueva.
        </Alert>
    );
}

/** The statements whose rows can be asked for again, whole. */
const QUERIES = ['SELECT', 'WITH', 'VALUES', 'TABLE'];

/** The result to open on: the one that failed, or else the last with something to read. */
function preferred(results: StatementResult[]): number {
    const failed = results.findIndex((result) => result.error);

    if (failed >= 0) {
        return failed;
    }

    const read = results.findLastIndex((result) => result.columns.length > 0);

    return read >= 0 ? read : results.length - 1;
}

interface Props {
    database: string;
    reply: Workspace['reply'];
    /** The script that was run for `reply`. */
    script: string | null;
    onGoTo: (position: number) => void;
    /** A cell was saved: `next` is `reply` with the row as it is now. */
    onSaved: (reply: DoneReply, next: DoneReply, transaction: TransactionState) => void;
}

export default function Results({ database, reply, script, onGoTo, onSaved }: Props) {
    const [choice, setChoice] = useState<{ reply: Workspace['reply']; index: number }>({ reply, index: -1 });
    // The result being exported, as long as it is still the one of its reply.
    const [exporting, setExporting] = useState<StatementResult | null>(null);

    if (!reply) {
        return (
            <p className="text-sm text-gray-500 dark:text-gray-400">
                Los resultados de lo que ejecutes aparecerán aquí.
            </p>
        );
    }

    if (reply.status === 'busy') {
        return <Alert tone="warning">Esta pestaña todavía está ejecutando un script.</Alert>;
    }

    if (reply.status === 'refused') {
        return <Alert tone="error">{reply.error}</Alert>;
    }

    if (reply.status === 'plan') {
        return (
            <div className="space-y-3">
                {reply.lostTransaction && <Lost />}
                <Notices notices={reply.notices} />
                {reply.error && <Failure error={reply.error} onGoTo={onGoTo} />}
                {reply.plan !== null && <ExplainTree key={reply.plan} plan={reply.plan} analyzed={reply.analyzed} />}
            </div>
        );
    }

    const { results } = reply;
    // A choice made on an earlier reply says nothing about this one.
    const index = choice.reply === reply && choice.index >= 0 ? choice.index : preferred(results);
    const result = results[index];

    return (
        <div className="space-y-3">
            {reply.lostTransaction && <Lost />}

            {results.length > 1 && (
                <div role="tablist" aria-label="Resultados" className="flex gap-1 overflow-x-auto pb-1">
                    {results.map((item, position) => (
                        <button
                            key={position}
                            type="button"
                            role="tab"
                            aria-selected={position === index}
                            onClick={() => setChoice({ reply, index: position })}
                            title={item.sql}
                            className={clsx(
                                'shrink-0 rounded border px-2.5 py-1 text-xs whitespace-nowrap',
                                position === index
                                    ? 'bg-blue-50 font-medium dark:bg-blue-950'
                                    : 'hover:bg-gray-100 dark:hover:bg-gray-700',
                                item.error
                                    ? 'border-red-500 text-red-700 dark:text-red-300'
                                    : position === index
                                      ? 'border-blue-600 text-blue-800 dark:border-blue-400 dark:text-blue-200'
                                      : 'border-gray-300 text-gray-700 dark:border-gray-600 dark:text-gray-300',
                            )}
                        >
                            {position + 1}. {item.verb} · {summary(item)}
                        </button>
                    ))}
                </div>
            )}

            {reply.skipped > 0 && (
                <Alert tone="warning">
                    {reply.skipped === 1
                        ? 'La sentencia que seguía al error no se ejecutó.'
                        : `Las ${reply.skipped} sentencias que seguían al error no se ejecutaron.`}
                </Alert>
            )}

            {result === undefined ? (
                <p className="text-sm text-gray-500 dark:text-gray-400">No había ninguna sentencia que ejecutar.</p>
            ) : (
                <>
                    <p className="flex flex-wrap items-baseline gap-x-3 text-sm text-gray-600 dark:text-gray-300">
                        <code className="max-w-full truncate font-mono text-xs">{result.sql}</code>
                        <span className="font-medium">{summary(result)}</span>
                        <span className="text-xs text-gray-400">{count(result.durationMs)} ms</span>
                        {!result.error && result.columns.length > 0 && QUERIES.includes(result.verb) && script && (
                            <button
                                type="button"
                                onClick={() => setExporting(result)}
                                className="inline-flex items-center gap-1.5 text-xs font-medium text-blue-700 underline dark:text-blue-400"
                            >
                                <FontAwesomeIcon icon={faFileExport} />
                                Exportar
                            </button>
                        )}
                    </p>

                    <Modal open={exporting === result} onClose={() => setExporting(null)} title="Exportar el resultado">
                        <ModalBody>
                            <ExportForm
                                url={urls.sqlExports(database)}
                                formats={['csv', 'json']}
                                extra={{ tab: tabId(), script, statement: index }}
                                note={
                                    <p className="text-sm text-gray-500 dark:text-gray-400">
                                        La consulta se vuelve a ejecutar y se exportan todas sus filas. No ve los
                                        cambios que esta pestaña no haya confirmado.
                                    </p>
                                }
                            />
                        </ModalBody>
                    </Modal>

                    <Notices notices={result.notices} />

                    {result.error && <Failure error={result.error} onGoTo={onGoTo} />}
                    {!result.error && result.columns.length > 0 && (
                        <ResultGrid
                            key={index}
                            database={database}
                            result={result}
                            onSaved={(patched, transaction) => {
                                const next = {
                                    ...reply,
                                    results: results.map((item, position) => (position === index ? patched : item)),
                                };

                                // The result being looked at stays the one in view.
                                setChoice({ reply: next, index });
                                onSaved(reply, next, transaction);
                            }}
                        />
                    )}
                </>
            )}
        </div>
    );
}
