import {
    faBookmark,
    faBroom,
    faClockRotateLeft,
    faDiagramProject,
    faFloppyDisk,
    faPlay,
    faStop,
    faStopwatch,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { usePage } from '@inertiajs/react';
import clsx from 'clsx';
import { useEffect, useEffectEvent, useRef, useState } from 'react';
import { getJson, sendJson } from '../../lib/api';
import { urls } from '../../lib/navigation';
import {
    changed,
    saveDraft,
    setTransaction,
    tabId,
    RISK_LABELS,
    TREE_STALE,
    updateWorkspace,
    useTransaction,
    useWorkspace,
    type Completion,
    type DoneReply,
    type ExplainReply,
    type RiskyStatement,
    type RunReply,
    type TransactionState,
    workspace,
} from '../../lib/sql';
import ConfirmDialog from '../ui/ConfirmDialog';
import { Button } from '../ui/form';
import { Badge } from '../ui/Table';
import Library, { type LibraryView } from './Library';
import Results from './Results';
import SqlEditor, { type SqlEditorHandle } from './SqlEditor';

const LIMITS = [50, 200, 500, 1000];
/** Seconds; empty leaves whatever the server, the role or the connection profile says. */
const TIMEOUTS: [string, string][] = [
    ['', 'Del servidor'],
    ['10', '10 s'],
    ['30', '30 s'],
    ['60', '1 min'],
    ['300', '5 min'],
    ['600', '10 min'],
];

const selectClass =
    'rounded border border-gray-300 bg-white px-2 py-1.5 text-sm dark:border-gray-600 dark:bg-gray-700 dark:text-white';

function remembered(key: string, fallback: string): string {
    try {
        return localStorage.getItem(key) ?? fallback;
    } catch {
        return fallback;
    }
}

function remember(key: string, value: string): void {
    try {
        localStorage.setItem(key, value);
    } catch {
        // Private mode: the choice lasts until the page closes.
    }
}

function TransactionBadge({ state }: { state: TransactionState }) {
    if (state === 'idle') {
        return <Badge>Sin transacción</Badge>;
    }

    return state === 'active' ? (
        <Badge tone="amber">En transacción</Badge>
    ) : (
        <Badge tone="red">Transacción con error</Badge>
    );
}

interface Props {
    database: string;
    schema?: string;
    /** The script an empty editor starts with. */
    initial: string;
    /** Tells this page's script and results apart from those of other pages. */
    place: string;
    /** A shorter editor, for the console at the foot of a page. */
    compact?: boolean;
    /** A script wrote something that is now committed. */
    onWrite?: () => void;
    /** Goes into the editor, over what it had, every time a new one is given. */
    script?: { sql: string };
}

export default function SqlWorkspace({ database, schema, initial, place, compact, onWrite, script }: Props) {
    const epoch = usePage().props.epoch;
    const key = `${epoch}:${place}`;
    const transactionKey = `${epoch}:${database}`;
    const work = useWorkspace(key, initial);
    const transaction = useTransaction(transactionKey);
    const editor = useRef<SqlEditorHandle>(null);
    const [completion, setCompletion] = useState<Completion | null>(null);
    const [limit, setLimit] = useState(() => Number(remembered('sql:limit', '200')));
    const [timeout, setTimeoutChoice] = useState(() => remembered('sql:timeout', ''));
    const [pending, setPending] = useState<{ sql: string; from: number; statements: RiskyStatement[] } | null>(null);
    const [notice, setNotice] = useState('');
    const [tab] = useState(tabId);
    const [library, setLibrary] = useState<LibraryView | null>(null);
    // Counts the changes of structure, to ask again for the names to complete.
    const [revision, setRevision] = useState(0);
    // Cells were edited inside the transaction that is open, which a ROLLBACK would take back.
    const uncommitted = useRef(false);

    const load = useEffectEvent((signal: AbortSignal) => {
        // Without the names the editor still completes keywords.
        getJson<Completion>(urls.sqlCompletion(database), signal)
            .then(setCompletion)
            .catch(() => {});

        // The server says where the transaction stands: it may have timed out, or the app restarted.
        getJson<{ transaction: TransactionState }>(urls.sqlSession(database, tab), signal)
            .then((current) => setTransaction(transactionKey, current.transaction))
            .catch(() => {});
    });

    useEffect(() => {
        if (script) {
            editor.current?.replace(script.sql);
        }
    }, [script]);

    useEffect(() => {
        const controller = new AbortController();

        load(controller.signal);

        return () => controller.abort();
    }, [database, revision]);

    // Closing the tab with a transaction open loses what it did.
    useEffect(() => {
        if (transaction === 'idle') {
            return;
        }

        const warn = (event: BeforeUnloadEvent) => event.preventDefault();

        window.addEventListener('beforeunload', warn);

        return () => window.removeEventListener('beforeunload', warn);
    }, [transaction]);

    const send = async (sql: string, from: number, confirmed: boolean, keepResults = false) => {
        setNotice('');
        updateWorkspace(key, { running: true });

        try {
            const reply = await sendJson<RunReply>('POST', urls.sql(database), {
                payload: JSON.stringify({
                    tab,
                    sql,
                    limit,
                    timeout: timeout === '' ? null : Number(timeout),
                    confirmed,
                }),
            });

            if (reply.status === 'confirm') {
                setPending({ sql, from, statements: reply.statements });

                return;
            }

            if (reply.status === 'done') {
                setTransaction(transactionKey, reply.transaction);

                if (reply.transaction === 'idle') {
                    // The grid can't tell what a ROLLBACK took back: say so rather than show it as saved.
                    if (uncommitted.current && reply.results.some((result) => result.verb === 'ROLLBACK')) {
                        setNotice('El ROLLBACK deshizo cambios hechos en la tabla: vuelve a ejecutar la consulta.');
                    }

                    uncommitted.current = false;
                }

                const effects = changed(reply.results);

                if (effects.structure) {
                    setRevision((current) => current + 1);
                    window.dispatchEvent(new Event(TREE_STALE));
                }

                // Inside a transaction nothing is visible to the page yet.
                if (effects.data && reply.transaction === 'idle') {
                    onWrite?.();
                }
            }

            // COMMIT and ROLLBACK from the toolbar leave the results being read, unless they have something to say.
            const quiet = keepResults && reply.status === 'done' && !reply.results.some((result) => result.error);

            if (!quiet) {
                updateWorkspace(key, { reply, ran: { sql, from } });
            }
        } catch (error) {
            const message = error instanceof Error ? error.message : 'No se pudo ejecutar.';

            updateWorkspace(key, { reply: { status: 'refused', error: message }, ran: null });
        } finally {
            updateWorkspace(key, { running: false });
        }
    };

    const saved = (previous: DoneReply, next: DoneReply, state: TransactionState) => {
        setTransaction(transactionKey, state);

        // Another run may have answered while the cell was being saved.
        if (workspace(key, initial).reply === previous) {
            updateWorkspace(key, { reply: next });
        }

        if (state === 'idle') {
            onWrite?.();
        } else {
            uncommitted.current = true;
        }
    };

    const run = () => {
        const target = editor.current?.target();

        if (target && target.sql.trim() !== '' && !work.running) {
            void send(target.sql, target.from, false);
        }
    };

    const explain = async (analyze: boolean) => {
        const target = editor.current?.target();

        if (!target || target.sql.trim() === '' || work.running) {
            return;
        }

        setNotice('');
        updateWorkspace(key, { running: true });

        try {
            const reply = await sendJson<ExplainReply>('POST', urls.sqlExplanations(database), {
                payload: JSON.stringify({
                    tab,
                    sql: target.sql,
                    analyze,
                    timeout: timeout === '' ? null : Number(timeout),
                }),
            });

            if (reply.status === 'plan') {
                setTransaction(transactionKey, reply.transaction);
            }

            updateWorkspace(key, { reply, ran: target });
        } catch (error) {
            const message = error instanceof Error ? error.message : 'No se pudo explicar.';

            updateWorkspace(key, { reply: { status: 'refused', error: message }, ran: null });
        } finally {
            updateWorkspace(key, { running: false });
        }
    };

    const cancel = async () => {
        try {
            await sendJson('POST', urls.sqlCancellations(database), { tab });
        } catch (error) {
            setNotice(error instanceof Error ? error.message : 'No se pudo cancelar.');
        }
    };

    const format = () => {
        setNotice(editor.current?.format() === false ? 'No se pudo formatear: revisa la sintaxis.' : '');
    };

    const bookmark = () => {
        const target = editor.current?.target();

        if (target && target.sql.trim() !== '') {
            setLibrary({ view: 'save', sql: target.sql });
        } else {
            setNotice('No hay ninguna consulta que guardar.');
        }
    };

    /** PostgreSQL counts characters of what ran; the editor counts UTF-16 units from its own start. */
    const goTo = (position: number) => {
        if (work.ran) {
            const before = Array.from(work.ran.sql)
                .slice(0, position - 1)
                .join('');

            editor.current?.goTo(work.ran.from + before.length);
        }
    };

    return (
        <div className="space-y-3">
            <div className="flex flex-wrap items-center gap-2">
                <Button onClick={run} disabled={work.running} title="Ejecuta la selección, o todo (Ctrl+Enter)">
                    <FontAwesomeIcon icon={faPlay} />
                    {work.running ? 'Ejecutando…' : 'Ejecutar'}
                </Button>
                {work.running && (
                    <Button variant="danger" onClick={() => void cancel()}>
                        <FontAwesomeIcon icon={faStop} />
                        Cancelar
                    </Button>
                )}
                <Button
                    variant="secondary"
                    onClick={() => void explain(false)}
                    disabled={work.running}
                    title="EXPLAIN: el plan que usaría PostgreSQL, sin ejecutar nada"
                >
                    <FontAwesomeIcon icon={faDiagramProject} />
                    Explicar
                </Button>
                <Button
                    variant="secondary"
                    onClick={() => void explain(true)}
                    disabled={work.running}
                    title="EXPLAIN ANALYZE: ejecuta la sentencia para medirla y deshace sus cambios"
                >
                    <FontAwesomeIcon icon={faStopwatch} />
                    Analizar
                </Button>
                <Button variant="secondary" onClick={format}>
                    <FontAwesomeIcon icon={faBroom} />
                    Formatear
                </Button>
                <Button variant="secondary" onClick={() => setLibrary({ view: 'history' })}>
                    <FontAwesomeIcon icon={faClockRotateLeft} />
                    Historial
                </Button>
                <Button variant="secondary" onClick={() => setLibrary({ view: 'bookmarks' })}>
                    <FontAwesomeIcon icon={faBookmark} />
                    Marcadores
                </Button>
                <Button variant="secondary" onClick={bookmark} title="Guarda la selección, o todo, como marcador">
                    <FontAwesomeIcon icon={faFloppyDisk} />
                    Guardar
                </Button>

                <label className="flex items-center gap-1.5 text-sm text-gray-600 dark:text-gray-300">
                    Filas
                    <select
                        className={selectClass}
                        value={limit}
                        onChange={(event) => {
                            setLimit(Number(event.target.value));
                            remember('sql:limit', event.target.value);
                        }}
                    >
                        {LIMITS.map((value) => (
                            <option key={value} value={value}>
                                {value.toLocaleString('es')}
                            </option>
                        ))}
                    </select>
                </label>
                <label className="flex items-center gap-1.5 text-sm text-gray-600 dark:text-gray-300">
                    Tiempo límite
                    <select
                        className={selectClass}
                        value={timeout}
                        onChange={(event) => {
                            setTimeoutChoice(event.target.value);
                            remember('sql:timeout', event.target.value);
                        }}
                    >
                        {TIMEOUTS.map(([value, label]) => (
                            <option key={value} value={value}>
                                {label}
                            </option>
                        ))}
                    </select>
                </label>

                <div className="ml-auto flex items-center gap-2" aria-live="polite">
                    <TransactionBadge state={transaction} />
                    {transaction === 'active' && (
                        <Button
                            variant="secondary"
                            disabled={work.running}
                            onClick={() => void send('COMMIT', 0, false, true)}
                        >
                            COMMIT
                        </Button>
                    )}
                    {transaction !== 'idle' && (
                        <Button
                            variant="secondary"
                            disabled={work.running}
                            onClick={() => void send('ROLLBACK', 0, false, true)}
                        >
                            ROLLBACK
                        </Button>
                    )}
                </div>
            </div>

            {notice && (
                <p role="alert" className="text-sm text-red-700 dark:text-red-400">
                    {notice}
                </p>
            )}

            <div
                className={clsx(
                    'resize-y overflow-hidden rounded-lg border border-gray-300 bg-white dark:border-gray-600 dark:bg-[#282c34]',
                    compact ? 'h-28 min-h-20' : 'h-56 min-h-32 sm:h-72',
                )}
            >
                <SqlEditor
                    ref={editor}
                    value={work.draft}
                    onChange={(draft) => saveDraft(key, draft)}
                    onRun={run}
                    completion={completion}
                    defaultSchema={schema}
                />
            </div>

            {/* What is still shown from the run before is dimmed, so it doesn't pass for the answer to this one. */}
            <div aria-busy={work.running} className={work.running ? 'opacity-50' : undefined}>
                <Results
                    database={database}
                    reply={work.reply}
                    script={work.ran?.sql ?? null}
                    onGoTo={goTo}
                    onSaved={saved}
                />
            </div>

            <Library
                open={library}
                database={database}
                onUse={(sql) => editor.current?.replace(sql)}
                onClose={() => setLibrary(null)}
            />

            <ConfirmDialog
                open={pending !== null}
                title="¿Ejecutar sentencias que destruyen datos?"
                confirmLabel="Ejecutar"
                onClose={() => setPending(null)}
                onConfirm={() => {
                    if (pending) {
                        setPending(null);
                        void send(pending.sql, pending.from, true);
                    }
                }}
            >
                <p>Todavía no se ha ejecutado nada. Revisa estas sentencias:</p>
                <ul className="max-h-60 space-y-2 overflow-y-auto">
                    {pending?.statements.map((statement) => (
                        <li key={statement.number}>
                            <code className="block rounded bg-gray-100 px-2 py-1 font-mono text-xs break-all dark:bg-gray-900">
                                {statement.sql}
                            </code>
                            {statement.reasons.map((reason) => (
                                <span key={reason} className="block text-xs text-red-700 dark:text-red-400">
                                    {RISK_LABELS[reason]}
                                </span>
                            ))}
                        </li>
                    ))}
                </ul>
            </ConfirmDialog>
        </div>
    );
}
